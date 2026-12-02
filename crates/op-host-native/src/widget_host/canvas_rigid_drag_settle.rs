//! Retain the last rigid presentation through release, then schedule sharp
//! repaint tiles without blocking the first frame of the settled geometry.

use super::{intersection, project, DragRasterCache, Key, WidgetHostNative};
use crate::widget_host::canvas_damage_tiles::damage_tiles;
use crate::widget_host::canvas_pan_cache::{settled_seed_margin, PanCacheRestore};
use crate::NativeFrameBackend;
use op_editor_ui::layout_scene::SceneNode;
use op_editor_ui::widgets::CanvasViewport;
use op_editor_ui::{Point2D, Rect};
use std::hash::{DefaultHasher, Hash, Hasher};

impl WidgetHostNative {
    pub(in crate::widget_host) fn retain_artwork_at_drop(
        &mut self,
        mut raster: DragRasterCache,
        returned_to_source: bool,
    ) {
        let (Some(key), Some(artwork)) = (&raster.key, &mut raster.artwork) else {
            return;
        };
        let Some(page) = self.layout_scene.active_page() else {
            return;
        };
        let node = if returned_to_source {
            if !artwork.lifted {
                return;
            }
            raster.lift.as_ref().and_then(|lift| {
                let parent = page.find(lift.parent_id.as_str())?;
                (parent.bounds == lift.parent_bounds)
                    .then(|| parent.children.get(lift.child_slot))
                    .flatten()
            })
        } else if artwork.lifted {
            // A live lift was authored as frontmost root. No layer should
            // unexpectedly end up painted below it or inside a parent.
            page.children.first()
        } else {
            page.find(key.id.as_str())
        };
        let Some(node) = node else {
            return;
        };
        let state = &self.editor_state;
        let keep_lifted = artwork.lifted && !returned_to_source;
        if state.selection_count() != 1
            || state.selection.anchor != key.id
            || node.id != key.id.as_str()
            || node.bounds.size != artwork.moving_size
            || (!keep_lifted && node.clip_content != artwork.source_clips_children)
            || (self.node_drag.is_none() && !self.pan_cache_content_static())
            // The exact scoped relayout may have reflowed neighbours. In
            // that case the pre-release backing is not the final artwork.
            || stationary_geometry_stamp(&page.children, key.id.as_str())
                != artwork.stationary_geometry
        {
            return;
        }
        artwork.lifted = keep_lifted;
        if returned_to_source {
            raster.lift = None;
        }
        raster.settled_document = self
            .node_drag
            .is_none()
            .then(|| (state.document_generation(), state.document_revision()));
        self.rigid_drag_raster = raster;
    }

    pub(super) fn paint_settled_rigid_drop(
        &mut self,
        frame: &mut NativeFrameBackend<'_>,
        rect: Rect,
        dpi: f32,
    ) -> bool {
        let raster = std::mem::take(&mut self.rigid_drag_raster);
        let (Some(document), Some(key), Some(mut artwork)) =
            (raster.settled_document, raster.key, raster.artwork)
        else {
            return false;
        };
        let state = &self.editor_state;
        let camera = state.viewport;
        if !self.pan_cache_content_static()
            || document != (state.document_generation(), state.document_revision())
            || key
                != (Key {
                    id: state.selection.anchor.clone(),
                    rect,
                    scene_origin: rect.origin + Point2D::new(camera.pan_x, camera.pan_y),
                    zoom: camera.zoom,
                    dpi,
                    assets: frame.raster_generation(),
                })
        {
            return false;
        }
        let Some(margin) = settled_seed_margin(rect, dpi) else {
            return false;
        };
        let mut canvas = CanvasViewport::from_editor(state, &self.layout_scene);
        if !canvas.can_cache_overview_artwork() {
            return false;
        }
        let Some(node) = self
            .layout_scene
            .active_page()
            .and_then(|p| p.find(key.id.as_str()))
        else {
            return false;
        };
        let delta = (node.aggregate_bounds().origin - artwork.origin) * key.zoom;
        if !delta.is_finite() {
            return false;
        }
        let newly_clipped = artwork.lifted && node.clip_content && !artwork.source_clips_children;
        let ancestor_clip = if artwork.lifted {
            (newly_clipped && artwork.overflow)
                .then(|| project(node.bounds, key.scene_origin, key.zoom))
        } else {
            artwork.moving_clip
        };
        let clip = ancestor_clip.map_or(Some(rect), |clip| intersection(clip, rect));
        canvas.now_ms = self.now_ms;
        canvas.fast_interaction = true;
        canvas.set_professional_paint_details(&self.scene_cache);
        if let Some(clip) = clip {
            if artwork
                .moving
                .ensure_visible(frame, clip, delta, |cx, patch| {
                    canvas.paint_rigid_drag_moving(
                        cx,
                        node,
                        key.scene_origin - delta,
                        patch,
                        newly_clipped,
                    );
                })
                .is_none()
            {
                return false;
            }
        }
        let background = canvas.canvas_background;
        let Some(surface) = frame.render_offscreen_layer(rect, margin, |off| {
            artwork.draw(off, rect, clip, delta, background);
        }) else {
            return false;
        };
        let tiles = if artwork.reused_backdrop {
            let old = artwork.below.as_ref().and_then(|below| below.dirty);
            let new =
                clip.and_then(|clip| intersection(artwork.moving.translated_extent(delta), clip));
            damage_tiles(rect, dpi, old.into_iter().chain(new))
        } else {
            // Without a sharp stationary seed, preserve the last visible
            // artwork but allow every tile to recover its full quality.
            damage_tiles(rect, dpi, std::iter::once(rect))
        };
        self.present_new_pan_cache(frame, surface, rect, margin, true, Some(background));
        self.pan_cache_blits = self.pan_cache_blits.wrapping_add(1);
        if let Some(cache) = self.pan_cache.as_mut() {
            cache.from_rigid_drop = true;
            cache.sharp = tiles.is_empty();
        }
        if !tiles.is_empty() {
            self.pan_cache_restore = Some(PanCacheRestore { tiles, next: 0 });
            self.degraded_canvas_on_screen = true;
        }
        true
    }
}

/// Compare only stationary geometry, skipping the moving subtree in its
/// old and new parents. Authored mutations and raster changes use their
/// existing invalidation paths rather than this relative-geometry check.
pub(super) fn stationary_geometry_stamp(roots: &[SceneNode], moving: &str) -> u64 {
    fn feed(nodes: &[SceneNode], moving: &str, stamp: &mut DefaultHasher) {
        for node in nodes.iter().filter(|node| node.id != moving) {
            true.hash(stamp);
            node.id.hash(stamp);
            for axis in [node.bounds.origin, node.bounds.size] {
                axis.x.to_bits().hash(stamp);
                axis.y.to_bits().hash(stamp);
            }
            node.clip_content.hash(stamp);
            node.hidden.hash(stamp);
            feed(&node.children, moving, stamp);
        }
        false.hash(stamp);
    }
    let mut stamp = DefaultHasher::new();
    feed(roots, moving, &mut stamp);
    stamp.finish()
}
