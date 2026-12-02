//! Retain raster slices while a single shape or free-layout subtree moves.
//! Camera, layer order, clipping, snap guides and drop policy stay live.

use super::{
    canvas_overview_pan::{
        agent_changes_artwork, projected_extent, projected_texture, Raster, MAX_TEXTURE_EDGE,
        MAX_TEXTURE_PIXELS,
    },
    WidgetHostNative,
};
use crate::NativeFrameBackend;
use op_editor_core::{agent_indicators, NodeId};
use op_editor_ui::widgets::{
    browser_canvas::intersection,
    canvas_viewport::rigid_drag::{project, RigidDragPlan},
    canvas_viewport_paint::cached_subtree_visual_bounds,
    drag_flow::FixedFrameLift,
    host_canvas_geometry::motion_timeline_shown,
    CanvasViewport, PaintCx,
};
use op_editor_ui::{Color, Point2D, Rect, RenderBackend};
use settle::stationary_geometry_stamp;

#[path = "canvas_rigid_drag_moving.rs"]
mod moving;
use moving::MovingRaster;
#[path = "canvas_rigid_drag_settle.rs"]
mod settle;
#[path = "canvas_rigid_drag_warm.rs"]
mod warm;
pub(super) use warm::MovingRasterWarmup;
use warm::PreparedMovingRaster;

#[cfg(test)]
#[path = "canvas_rigid_drag_tests.rs"]
mod tests;

#[derive(Default)]
pub(super) struct DragRasterCache {
    // Remember unsupported scene inputs until the scene or gesture changes.
    key: Option<Key>,
    artwork: Option<Artwork>,
    seed: Option<BackdropSeed>,
    prepared: Option<PreparedMovingRaster>,
    lift: Option<FixedFrameLift>,
    settled_document: Option<(u64, u64)>,
}

struct BackdropSeed {
    atlas: Raster,
    id: NodeId,
    start_position: Point2D,
    document: (u64, u64),
}
#[derive(PartialEq)]
struct Key {
    id: NodeId,
    rect: Rect,
    scene_origin: Point2D,
    zoom: f32,
    dpi: f32,
    assets: u64,
}

struct Slice {
    image: skia_safe::Image,
    rect: Rect,
}

struct Backdrop {
    image: Slice,
    /// When a copy of the whole viewport would exceed the backing budget,
    /// keep the original atlas and repair only the damaged source pixels.
    repair: Option<Slice>,
    /// The only area not taken from the sharp settled backing.
    dirty: Option<Rect>,
}

impl From<Slice> for Backdrop {
    fn from(image: Slice) -> Self {
        Self {
            image,
            repair: None,
            dirty: None,
        }
    }
}

struct Artwork {
    below: Option<Backdrop>,
    moving: MovingRaster,
    above: Option<Slice>,
    origin: Point2D,
    moving_clip: Option<Rect>,
    source_clips_children: bool,
    moving_size: Point2D,
    stationary_geometry: u64,
    lifted: bool,
    reused_backdrop: bool,
    overflow: bool,
    own_paint: bool,
    prepared: bool,
}

impl DragRasterCache {
    pub(super) fn artwork_source_for(&self, id: &NodeId) -> Option<Option<&NodeId>> {
        (self.key.as_ref().is_some_and(|key| &key.id == id) && self.artwork.is_some())
            .then(|| self.lift.as_ref().map(|lift| &lift.parent_id))
    }

    pub(super) fn can_lift_artwork_for(&self, id: &NodeId) -> bool {
        self.key.as_ref().is_some_and(|key| &key.id == id)
            // The new root clip only clips children, not the frame's own
            // paint. If those can't be separated in the existing texture,
            // keep the standard rebuild on reparent.
            && self.artwork.as_ref().is_some_and(|art| !art.overflow || !art.own_paint)
    }

    pub(super) fn record_lift(&mut self, lift: FixedFrameLift) {
        if let Some(artwork) = &mut self.artwork {
            artwork.lifted = true;
            self.lift = Some(lift);
        }
    }
}

impl WidgetHostNative {
    pub(super) fn remember_drag_backdrop(&mut self) {
        if self.rigid_drag_raster.settled_document.is_some() {
            // A new press can beat the previous release's first paint.
            self.rigid_drag_raster = Default::default();
        }
        let state = &self.editor_state;
        let document = (state.document_generation(), state.document_revision());
        self.rigid_drag_raster.prepared =
            if state.selection_count() == 1 && !self.editor_state_dirty {
                self.moving_raster_warmup.take(
                    &state.selection.anchor,
                    document,
                    self.layout_scene_font_generation,
                )
            } else {
                self.moving_raster_warmup.clear();
                None
            };
        self.rigid_drag_raster.seed = (state.selection_count() == 1 && !self.editor_state_dirty)
            .then(|| {
                let id = state.selection.anchor.clone();
                let atlas = self
                    .overview_pan
                    .stationary_drag_source(document)
                    .or_else(|| {
                        Raster::settled_viewport(
                            self.pan_cache.as_mut()?,
                            document,
                            &state.viewport,
                        )
                    })?;
                let start_position = self
                    .layout_scene
                    .active_page()?
                    .find(id.as_str())?
                    .aggregate_bounds()
                    .origin;
                Some(BackdropSeed {
                    atlas,
                    id,
                    start_position,
                    document,
                })
            })
            .flatten();
    }

    pub(super) fn reconcile_drag_backdrop(&mut self) {
        let state = &self.editor_state;
        if self.rigid_drag_raster.seed.as_ref().is_some_and(|seed| {
            self.alt_held
                || seed.id != state.selection.anchor
                || seed.document != (state.document_generation(), state.document_revision())
        }) {
            self.rigid_drag_raster.seed = None;
        }
        if self
            .rigid_drag_raster
            .prepared
            .as_ref()
            .is_some_and(|prepared| {
                self.alt_held
                    || prepared.key.id != state.selection.anchor
                    || prepared.document != (state.document_generation(), state.document_revision())
            })
        {
            self.rigid_drag_raster.prepared = None;
        }
    }

    pub(super) fn paint_cached_rigid_drag(
        &mut self,
        frame: &mut NativeFrameBackend<'_>,
        rect: Rect,
        dpi: f32,
    ) -> bool {
        let Some(drag) = self.node_drag else {
            return self.paint_settled_rigid_drop(frame, rect, dpi);
        };
        if !drag.moved {
            return false;
        }
        if self
            .node_drag
            .as_ref()
            .is_some_and(|drag| drag.overlay_bounds.is_some())
            || self.scale_gesture.is_some()
            || self.handle_drag.is_some()
            || self.rotate_drag.is_some()
            || self.create_drag.is_some()
            || self.preview.is_some()
            || op_editor_ui::widgets::editor_pixel_grid_active(&self.editor_state)
            || self
                .layout_transition
                .as_ref()
                .is_some_and(|tr| tr.is_active(self.now_ms))
            || motion_timeline_shown(&self.editor_state)
        {
            self.rigid_drag_raster = Default::default();
            return false;
        }
        let indicators = agent_indicators::snapshot_at_if_active(self.now_ms);
        if indicators.as_ref().is_some_and(agent_changes_artwork) {
            self.rigid_drag_raster = Default::default();
            return false;
        }
        let camera = self.editor_state.viewport;
        let key = Key {
            id: self.editor_state.selection.anchor.clone(),
            rect,
            scene_origin: rect.origin + Point2D::new(camera.pan_x, camera.pan_y),
            zoom: camera.zoom,
            dpi,
            assets: frame.raster_generation(),
        };
        if self.rigid_drag_raster.key.as_ref() == Some(&key)
            && self.rigid_drag_raster.artwork.is_none()
        {
            return false;
        }
        let mut canvas = CanvasViewport::from_editor(&self.editor_state, &self.layout_scene);
        canvas.now_ms = self.now_ms;
        canvas.fast_interaction = true;
        canvas.set_node_drag_active(true);
        canvas.set_professional_paint_details(&self.scene_cache);
        if !canvas.can_cache_rigid_drag() {
            self.rigid_drag_raster = Default::default();
            return false;
        }
        if self.rigid_drag_raster.key.as_ref() != Some(&key) {
            let prepared = self.rigid_drag_raster.prepared.take();
            let artwork = self
                .layout_scene
                .active_page()
                .filter(|_| self.pan_scene_worth_caching())
                .and_then(|page| {
                    build_artwork(
                        frame,
                        &canvas,
                        &key,
                        self.rigid_drag_raster.seed.as_ref(),
                        &page.children,
                        prepared,
                    )
                });
            if let Some(artwork) = artwork.as_ref() {
                self.pan_cache_builds = self.pan_cache_builds.wrapping_add(1);
                if artwork.prepared {
                    self.moving_raster_warmup.consumed =
                        self.moving_raster_warmup.consumed.wrapping_add(1);
                }
                // Its canvas+chrome backing is not compatible with the
                // drag, and must not coexist with the expanded source.
                self.pan_cache = None;
                self.pan_cache_restore = None;
            }
            self.rigid_drag_raster = DragRasterCache {
                artwork,
                key: Some(Key {
                    assets: frame.raster_generation(),
                    ..key
                }),
                seed: None,
                prepared: None,
                lift: None,
                settled_document: None,
            };
            self.overview_pan = Default::default();
        }
        let Some(artwork) = &mut self.rigid_drag_raster.artwork else {
            return false;
        };
        let Some(node) = self
            .layout_scene
            .active_page()
            .and_then(|page| page.find(self.editor_state.selection.anchor.as_str()))
        else {
            return false;
        };
        let delta = (node.aggregate_bounds().origin - artwork.origin) * camera.zoom;
        if !delta.is_finite() {
            return false;
        }
        let newly_clipped = artwork.lifted && node.clip_content && !artwork.source_clips_children;
        let ancestor_clip = if artwork.lifted {
            (newly_clipped && artwork.overflow)
                .then(|| project(node.bounds, key.scene_origin, camera.zoom))
        } else {
            artwork.moving_clip
        };
        let moving_clip = match ancestor_clip {
            Some(clip) => intersection(clip, rect),
            None => Some(rect),
        };
        if let Some(clip) = moving_clip {
            let Some(extended) = artwork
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
            else {
                return false;
            };
            if extended {
                self.pan_cache_scrolls = self.pan_cache_scrolls.wrapping_add(1);
            }
        }
        artwork.draw(frame, rect, moving_clip, delta, canvas.canvas_background);
        self.pan_cache_blits = self.pan_cache_blits.wrapping_add(1);
        self.degraded_canvas_on_screen = true;
        canvas.paint_rigid_drag_chrome(&mut PaintCx { backend: frame }, rect, indicators.as_ref());
        true
    }
}

impl Artwork {
    fn draw(
        &mut self,
        frame: &mut NativeFrameBackend<'_>,
        rect: Rect,
        moving_clip: Option<Rect>,
        delta: Point2D,
        background: Color,
    ) {
        frame.fill_rect(rect, background);
        if let Some(below) = &self.below {
            frame.draw_offscreen_layer_to(&below.image.image, rect, below.image.rect);
            if let Some(repair) = &below.repair {
                frame.draw_offscreen_layer_to(&repair.image, rect, repair.rect);
            }
        }
        if let Some(above) = self.above.as_ref().filter(|_| self.lifted) {
            frame.draw_offscreen_layer_to(&above.image, rect, above.rect);
        }
        if let Some(clip) = moving_clip {
            self.moving.draw(frame, clip, delta);
        }
        if let Some(above) = self.above.as_ref().filter(|_| !self.lifted) {
            frame.draw_offscreen_layer_to(&above.image, rect, above.rect);
        }
    }
}

fn build_artwork(
    frame: &mut NativeFrameBackend<'_>,
    canvas: &CanvasViewport<'_>,
    key: &Key,
    seed: Option<&BackdropSeed>,
    roots: &[op_editor_ui::layout_scene::SceneNode],
    prepared: Option<PreparedMovingRaster>,
) -> Option<Artwork> {
    let plan = canvas.rigid_drag_plan()?;
    let moving_bounds = cached_subtree_visual_bounds(plan.moving)?;
    let current_origin = plan.moving.aggregate_bounds().origin;
    let prepared = prepared.filter(|source| {
        source.key == *key
            && source.size == plan.moving.bounds.size
            && source.clips_children == plan.moving.clip_content
    });
    let used_preparation = prepared.is_some();
    let (mut moving, origin) = if let Some(prepared) = prepared {
        let origin = prepared.origin;
        (prepared.into_raster(), origin)
    } else {
        let (extent, _) = projected_extent(moving_bounds, key.scene_origin, key.zoom, key.dpi)?;
        let whole_fits =
            projected_texture(moving_bounds, key.scene_origin, key.zoom, key.rect, key.dpi)
                .is_some();
        (
            MovingRaster::new(extent, key.rect, key.dpi, whole_fits),
            current_origin,
        )
    };
    let moving_clip = plan
        .moving_clip
        .map(|clip| project(clip, key.scene_origin, key.zoom));
    let visible_clip = match moving_clip {
        Some(clip) => intersection(clip, key.rect),
        None => Some(key.rect),
    };
    let delta = (current_origin - origin) * key.zoom;
    if let Some(clip) = visible_clip {
        moving.ensure_visible(frame, clip, delta, |cx, patch| {
            canvas.paint_rigid_drag_moving(cx, plan.moving, key.scene_origin - delta, patch, false);
        })?;
    }
    let reused = seed
        .filter(|seed| seed.id == key.id)
        .and_then(|seed| reuse_backdrop(frame, canvas, &plan, key, seed, moving_bounds));
    let mut stationary = |above| -> Option<Option<Slice>> {
        let doc_viewport = Rect {
            origin: (key.rect.origin - key.scene_origin) / key.zoom,
            size: key.rect.size / key.zoom,
        };
        let Some(bounds) = canvas.rigid_drag_static_bounds(&plan, above, doc_viewport) else {
            return Some(None);
        };
        let projected = project(bounds, key.scene_origin, key.zoom);
        let padded = Rect {
            origin: projected.origin - Point2D::splat(2.0),
            size: projected.size + Point2D::splat(4.0),
        };
        let Some(visible) = intersection(padded, key.rect) else {
            return Some(None);
        };
        let capture_bounds = align_device_rect(visible, key.dpi)?;
        capture(frame, capture_bounds, |cx| {
            canvas.paint_rigid_drag_static(cx, &plan, above, key.scene_origin, capture_bounds);
        })
        .map(Some)
    };
    let reused_backdrop = reused.is_some();
    let below = match reused {
        Some(backdrop) => Some(backdrop),
        None => stationary(false)?.map(Backdrop::from),
    };
    let above = stationary(true)?;
    Some(Artwork {
        below,
        moving,
        above,
        origin,
        moving_clip,
        source_clips_children: plan.moving.clip_content,
        moving_size: plan.moving.bounds.size,
        stationary_geometry: stationary_geometry_stamp(roots, key.id.as_str()),
        lifted: false,
        reused_backdrop,
        overflow: (moving_bounds.origin - plan.moving.bounds.origin).min_element() < 0.0
            || (moving_bounds.origin + moving_bounds.size
                - plan.moving.bounds.origin
                - plan.moving.bounds.size)
                .max_element()
                > 0.0,
        own_paint: plan.moving.fill.is_some()
            || !plan.moving.fill_layers.is_empty()
            || plan.moving.image_src.is_some(),
        prepared: used_preparation,
    })
}

fn reuse_backdrop(
    frame: &mut NativeFrameBackend<'_>,
    canvas: &CanvasViewport<'_>,
    plan: &RigidDragPlan<'_>,
    key: &Key,
    seed: &BackdropSeed,
    current_bounds: Rect,
) -> Option<Backdrop> {
    let (image, rect) = seed.atlas.stationary_drag_view(
        key.rect,
        key.scene_origin,
        key.zoom,
        key.dpi,
        frame.raster_generation(),
        canvas.canvas_background,
    )?;
    let delta = plan.moving.aggregate_bounds().origin - seed.start_position;
    let previous = Rect {
        origin: current_bounds.origin - delta,
        ..current_bounds
    };
    let previous = match plan.moving_clip {
        Some(clip) => intersection(previous, clip),
        None => Some(previous),
    };
    // Include antialiased edges in the hole, and only patch complete
    // device pixels so two blits cannot expose the old source at a seam.
    let hole = previous
        .map(|bounds| project(bounds, key.scene_origin, key.zoom))
        .and_then(|bounds| {
            let outset = Point2D::splat(2.0 / key.dpi);
            intersection(
                Rect {
                    origin: bounds.origin - outset,
                    size: bounds.size + outset * 2.0,
                },
                key.rect,
            )
        });
    let repair_rect = match hole {
        Some(hole) => Some(align_device_rect(hole, key.dpi)?),
        None => None,
    };
    let doc_hole = repair_rect.map(|bounds| Rect {
        origin: (bounds.origin - key.scene_origin) / key.zoom,
        size: bounds.size / key.zoom,
    });
    if !canvas.can_reuse_drag_backdrop(plan, doc_hole) {
        return None;
    }
    // Bake the hole correction into a single visible-region snapshot.
    // Subsequent pointer samples pay for one underlay blit, not an extra
    // texture and a fill beneath every ghost frame.
    let canvas_view = intersection(rect, key.rect)?;
    let Some(visible) = align_device_rect(canvas_view, key.dpi) else {
        let repair = match repair_rect {
            Some(hole) => Some(capture(frame, hole, |cx| {
                canvas.repair_drag_backdrop(cx, plan, key.scene_origin, hole);
            })?),
            None => None,
        };
        return Some(Backdrop {
            image: Slice {
                image: image.clone(),
                rect,
            },
            repair,
            dirty: repair_rect,
        });
    };
    let mut surface = frame.render_offscreen_layer(visible, 0.0, |off| {
        off.draw_offscreen_layer_to(image, visible, rect);
        if let Some(hole) = repair_rect {
            off.save();
            off.clip_rect(hole);
            canvas.repair_drag_backdrop(
                &mut PaintCx { backend: off },
                plan,
                key.scene_origin,
                hole,
            );
            off.restore();
        }
    })?;
    Some(Backdrop {
        image: Slice {
            image: surface.image_snapshot(),
            rect: visible,
        },
        repair: None,
        dirty: repair_rect,
    })
}

fn capture(
    frame: &mut NativeFrameBackend<'_>,
    rect: Rect,
    paint: impl FnOnce(&mut PaintCx<'_>),
) -> Option<Slice> {
    let mut surface = frame.render_offscreen_layer(rect, 0.0, |off| {
        paint(&mut PaintCx { backend: off });
    })?;
    Some(Slice {
        image: surface.image_snapshot(),
        rect,
    })
}

fn align_device_rect(rect: Rect, dpi: f32) -> Option<Rect> {
    let aligned = aligned_rect(rect, dpi);
    surface_fits(aligned, dpi, MAX_TEXTURE_PIXELS).then_some(aligned)
}

fn surface_fits(aligned: Rect, dpi: f32, budget: f32) -> bool {
    let size = aligned.size * dpi;
    size.is_finite()
        && size.min_element() > 0.0
        && size.max_element() <= MAX_TEXTURE_EDGE
        && size.x * size.y <= budget
}

fn aligned_rect(rect: Rect, dpi: f32) -> Rect {
    let lo = (rect.origin * dpi).floor();
    let hi = ((rect.origin + rect.size) * dpi).ceil();
    Rect {
        origin: lo / dpi,
        size: (hi - lo) / dpi,
    }
}
