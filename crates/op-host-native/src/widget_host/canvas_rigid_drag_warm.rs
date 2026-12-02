//! Speculative raster work for the likely next move target. Only idle
//! frames with a retained canvas advance it, one device tile at a time.

use super::{intersection, project, projected_extent, projected_texture, Key, MovingRaster};
use crate::widget_host::canvas_damage_tiles::damage_tiles_with_device_size;
use crate::{NativeFrameBackend, WidgetHostNative};
use op_editor_core::NodeId;
use op_editor_ui::layout_scene::SceneNode;
use op_editor_ui::widgets::{
    canvas_viewport_paint::cached_subtree_visual_bounds, CanvasViewport, PaintCx,
};
use op_editor_ui::{Point2D, Rect};

const DWELL_MS: u64 = 45;
const TILE_WAKE_MS: u64 = 16;

#[derive(Default)]
pub(in crate::widget_host) struct MovingRasterWarmup {
    entry: Option<Entry>,
    pub(super) completed_tiles: u64,
    pub(super) consumed: u64,
}

struct Entry {
    key: Key,
    /// The active layer that predicted this move target before the first hover.
    predicted_for: Option<NodeId>,
    document: (u64, u64),
    fonts: u64,
    work: Option<Work>,
    wake: Option<u64>,
}

struct Work {
    moving: MovingRaster,
    origin: Point2D,
    size: Point2D,
    clips_children: bool,
    surface: skia_safe::Surface,
    window: Rect,
    tiles: Vec<Rect>,
    next: usize,
    coverage: Option<Rect>,
}

pub(super) struct PreparedMovingRaster {
    pub(super) key: Key,
    pub(super) document: (u64, u64),
    pub(super) size: Point2D,
    pub(super) clips_children: bool,
    pub(super) origin: Point2D,
    surface: skia_safe::Surface,
    window: Rect,
    moving: MovingRaster,
    coverage: Rect,
}

impl PreparedMovingRaster {
    pub(super) fn into_raster(mut self) -> MovingRaster {
        self.moving
            .install_prepared_surface(self.surface, self.window, self.coverage);
        self.moving
    }
}

impl MovingRasterWarmup {
    pub(in crate::widget_host) fn clear(&mut self) {
        self.entry = None;
    }

    pub(super) fn take(
        &mut self,
        id: &NodeId,
        document: (u64, u64),
        fonts: u64,
    ) -> Option<PreparedMovingRaster> {
        let entry = self.entry.take()?;
        if &entry.key.id != id || entry.document != document || entry.fonts != fonts {
            return None;
        }
        let work = entry.work?;
        Some(PreparedMovingRaster {
            key: entry.key,
            document,
            size: work.size,
            clips_children: work.clips_children,
            origin: work.origin,
            surface: work.surface,
            window: work.window,
            moving: work.moving,
            coverage: work.coverage?,
        })
    }
}

impl WidgetHostNative {
    fn moving_raster_interest(&self) -> Option<(&NodeId, bool)> {
        let state = &self.editor_state;
        if state.selection_count() != 1
            || state.editor_ui.home.visible
            || !state.tool.is_selection()
            || self.editor_state_dirty
            || self.space_pan
            || self.alt_held
            || self.drag.is_some()
            || self.canvas_fast_interaction_active()
            || self.scale_gesture.is_some()
            || self.has_linked_pen_projection()
            || !self.pan_cache_content_static()
        {
            return None;
        }
        if let Some(hover) = &state.editor_ui.canvas_hover_node {
            return Some((hover, false));
        }
        let anchor = &state.selection.anchor;
        // A selected wrapper owns an ordinary body press until its scope is entered.
        Some((
            anchor,
            state.editor_ui.entered_container.as_ref() == Some(anchor),
        ))
    }

    fn predicted_move_target(&self, selected: &NodeId) -> NodeId {
        // A plain press inside an entered board targets a direct child. Website
        // imports often have one content frame covering the board. Warm
        // that child separately so its transparency and ancestor clip are
        // intact. A press on the board edge or another layer checks the
        // actual resolved ID before it can consume any of these pixels.
        let child = self.layout_scene.active_page().and_then(|page| {
            let root = page
                .children
                .iter()
                .find(|root| root.id == selected.as_str())?;
            let [child] = root.visible_children() else {
                return None;
            };
            let center = root.bounds.origin + root.bounds.size * 0.5;
            (!child.hidden && child.bounds.contains(center)).then_some(child)
        });
        child.map_or_else(|| selected.clone(), |node| NodeId::new(&node.id))
    }

    pub(in crate::widget_host) fn moving_raster_wake(&self) -> Option<u64> {
        let entry = self.moving_raster_warmup.entry.as_ref()?;
        let (id, predict) = self.moving_raster_interest()?;
        let matches = if predict {
            entry.predicted_for.as_ref() == Some(id)
        } else {
            &entry.key.id == id
        };
        matches.then_some(entry.wake?)
    }

    pub(in crate::widget_host) fn prepare_moving_raster(
        &mut self,
        frame: &mut NativeFrameBackend<'_>,
        rect: Rect,
        dpi: f32,
    ) {
        if self.degraded_canvas_on_screen {
            self.moving_raster_warmup.clear();
            return;
        }
        let Some((source, predict)) = self.moving_raster_interest() else {
            self.moving_raster_warmup.clear();
            return;
        };
        let state = &self.editor_state;
        let document = (state.document_generation(), state.document_revision());
        let predicted_for = predict.then(|| source.clone());
        let id = if predict {
            self.moving_raster_warmup
                .entry
                .as_ref()
                .filter(|entry| entry.document == document && entry.predicted_for == predicted_for)
                .map_or_else(
                    || self.predicted_move_target(source),
                    |entry| entry.key.id.clone(),
                )
        } else {
            source.clone()
        };
        let camera = state.viewport;
        let key = Key {
            id,
            rect,
            scene_origin: rect.origin + Point2D::new(camera.pan_x, camera.pan_y),
            zoom: camera.zoom,
            dpi,
            assets: frame.raster_generation(),
        };
        let fonts = self.layout_scene_font_generation;
        let completed = &mut self.moving_raster_warmup.completed_tiles;
        let entry = &mut self.moving_raster_warmup.entry;
        if !entry.as_ref().is_some_and(|entry| {
            entry.key == key && entry.document == document && entry.fonts == fonts
        }) {
            let expensive = self
                .layout_scene
                .active_page()
                .and_then(|page| page.find(key.id.as_str()))
                .is_some_and(|node| consume_visible(node, &mut 160));
            *entry = Some(Entry {
                key,
                predicted_for,
                document,
                fonts,
                work: None,
                wake: expensive.then_some(self.now_ms.saturating_add(DWELL_MS)),
            });
            return;
        }
        let entry = entry.as_mut().unwrap();
        if predicted_for.is_some() {
            entry.predicted_for = predicted_for;
        }
        if entry.wake.is_none_or(|at| at > self.now_ms) {
            return;
        }
        entry.wake = None;
        let mut canvas = CanvasViewport::from_editor(state, &self.layout_scene);
        canvas.now_ms = self.now_ms;
        canvas.fast_interaction = true;
        canvas.set_professional_paint_details(&self.scene_cache);
        if !canvas.can_prepare_rigid_drag_artwork() {
            entry.work = None;
            return;
        }
        if entry.work.is_none() {
            entry.work = begin(frame, &canvas, &entry.key);
        }
        let Some(work) = entry.work.as_mut() else {
            return;
        };
        let Some(node) = self
            .layout_scene
            .active_page()
            .and_then(|page| page.find(entry.key.id.as_str()))
        else {
            entry.work = None;
            return;
        };
        work.paint_tile(frame, &canvas, node, entry.key.scene_origin);
        *completed = completed.wrapping_add(1);
        if entry.key.assets != frame.raster_generation() {
            self.moving_raster_warmup.clear();
        } else if work.next < work.tiles.len() {
            entry.wake = Some(self.now_ms.saturating_add(TILE_WAKE_MS));
        }
    }

    pub(in crate::widget_host) fn prepare_moving_raster_from_pan(
        &mut self,
        frame: &mut NativeFrameBackend<'_>,
        rect: Rect,
        dpi: f32,
    ) {
        if self
            .pan_cache
            .as_ref()
            .is_some_and(|c| c.artwork.is_some() && c.sharp)
        {
            self.prepare_moving_raster(frame, rect, dpi);
        } else {
            self.moving_raster_warmup.clear();
        }
    }

    /// Raster work completed before an input gesture, and prepared surfaces
    /// actually taken by a compatible moving pass.
    pub fn moving_raster_preparation_stats(&self) -> (u64, u64) {
        (
            self.moving_raster_warmup.completed_tiles,
            self.moving_raster_warmup.consumed,
        )
    }
}

fn consume_visible(node: &SceneNode, remaining: &mut usize) -> bool {
    if node.hidden {
        return false;
    }
    *remaining -= 1;
    *remaining == 0
        || node
            .visible_children()
            .iter()
            .any(|child| consume_visible(child, remaining))
}

fn begin(
    frame: &mut NativeFrameBackend<'_>,
    canvas: &CanvasViewport<'_>,
    key: &Key,
) -> Option<Work> {
    let plan = canvas.rigid_drag_plan_for(key.id.as_str())?;
    let node = plan.moving;
    let bounds = cached_subtree_visual_bounds(node)?;
    let clip = match plan.moving_clip {
        Some(clip) => intersection(project(clip, key.scene_origin, key.zoom), key.rect)?,
        None => key.rect,
    };
    let (extent, _) = projected_extent(bounds, key.scene_origin, key.zoom, key.dpi)?;
    let whole_fits =
        projected_texture(bounds, key.scene_origin, key.zoom, key.rect, key.dpi).is_some();
    let moving = MovingRaster::new(extent, key.rect, key.dpi, whole_fits);
    let window = moving.idle_window(clip)?;
    // Speculation competes with pointer delivery. Use half the area
    // of a normal quality-recovery tile while staying device aligned.
    let tiles = damage_tiles_with_device_size(
        window,
        key.dpi,
        Point2D::new(512.0, 256.0),
        std::iter::once(window),
    );
    (!tiles.is_empty()).then_some(())?;
    let surface = frame.render_offscreen_layer(window, 0.0, |_| {})?;
    Some(Work {
        origin: node.aggregate_bounds().origin,
        size: node.bounds.size,
        clips_children: node.clip_content,
        moving,
        surface,
        window,
        tiles,
        next: 0,
        coverage: None,
    })
}

impl Work {
    fn paint_tile<'a>(
        &mut self,
        frame: &mut NativeFrameBackend<'_>,
        canvas: &CanvasViewport<'a>,
        node: &'a SceneNode,
        origin: Point2D,
    ) {
        let tile = self.tiles[self.next];
        frame.paint_offscreen_region(&mut self.surface, self.window, 0.0, Some(tile), |off| {
            canvas.paint_rigid_drag_moving(
                &mut PaintCx { backend: off },
                node,
                origin,
                tile,
                false,
            );
        });
        self.next += 1;
        if self
            .tiles
            .get(self.next)
            .is_none_or(|next| next.origin.y != tile.origin.y)
        {
            self.coverage = Some(Rect {
                origin: self.window.origin,
                size: Point2D::new(
                    self.window.size.x,
                    tile.origin.y + tile.size.y - self.window.origin.y,
                ),
            });
        }
    }
}
