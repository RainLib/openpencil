//! Desktop editor canvas chrome for one captured prototype-link gesture.
//! All coordinates are logical screen pixels, shared by paint and input.

use crate::layout_scene::{LayoutScene, SceneNode};
use crate::{Point2D, Rect};
use op_editor_core::prototype_link::{self as model, Draft, LinkContext, ScreenTarget};
use op_editor_core::{EditorState, PropertyTab, Tool};

use super::{editor_menus, host_canvas_geometry as canvas};

mod host;
mod paint;
pub(crate) use paint::extend;

const GRIP: f32 = 16.0;
const GRIP_GAP: f32 = 20.0;
const EDGE_MARGIN: f32 = 12.0;
const TITLE_HEIGHT: f32 = 22.0;
const ROW_HEIGHT: f32 = 40.0;
const ROW_STEP: f32 = 44.0;
const ROW_RADIUS: f32 = 5.0;

pub fn available(state: &EditorState, now: u64) -> bool {
    let ui = &state.editor_ui;
    state.tool == Tool::Select
        && ui.professional_canvas_visible()
        && state.viewport.zoom.is_finite()
        && state.viewport.zoom > 0.0
        && ui.effective_property_tab() == PropertyTab::Design
        && !ui.canvas_direct_select_held
        && !ui.comments.mode
        && ui.image_crop_editing.is_none()
        && ui.slide_camera.is_none()
        && state.ui.text_editing.is_none()
        && state.ui.layer_rename.is_none()
        && state.ui.property_focus.is_none()
        && state.ui.pen_in_progress.is_none()
        && state.ui.path_anchor_menu.is_none()
        && state.ui.gradient_inspector.is_none()
        && state.ui.color_picker.is_none()
        && ui.layer_context_menu.is_none()
        && !ui.interaction_menu_open
        && !ui.git_panel.open
        && !ui.chat_model_picker.open
        && !ui.shape_picker.open
        && !ui.editor_menus.move_tools_open
        && !ui.font_picker.open
        && !ui.image_fill_popover_open
        && !ui.image_panel.search_open
        && !ui.image_panel.generate_open
        && !editor_menus::higher_surface(state, now)
}

#[derive(Clone, Copy, Debug)]
struct Edge {
    anchor: Point2D,
    direction: Point2D,
}

impl Edge {
    fn grip(self) -> Point2D {
        self.anchor + self.direction * GRIP_GAP
    }

    fn transformed(self, pivot: Point2D, sign: Point2D, rotation: Point2D) -> Self {
        let rotate = |p: Point2D| {
            let p = p * sign;
            Point2D::new(
                p.x * rotation.x - p.y * rotation.y,
                p.x * rotation.y + p.y * rotation.x,
            )
        };
        Self {
            anchor: pivot + rotate(self.anchor - pivot),
            direction: rotate(self.direction),
        }
    }
}

/// Use the same resolved bounds, paint pivots, active tab children and
/// ancestor transforms as canvas selection, never raw authored x/y.
fn source_edges(nodes: &[SceneNode], id: &str) -> Option<[Option<Edge>; 4]> {
    nodes.iter().find_map(|node| {
        if node.hidden || node.locked || node.opacity <= 0.0 || node.composite_opacity <= 0.0 {
            return None;
        }
        let bounds = node.aggregate_bounds();
        let pivot = bounds.origin + bounds.size * 0.5;
        let mut edges = if node.id == id {
            if !bounds.origin.is_finite()
                || !bounds.size.is_finite()
                || bounds.size.max_element() <= 0.0
            {
                return None;
            }
            [Point2D::X, -Point2D::X, Point2D::Y, -Point2D::Y].map(|direction| {
                Some(Edge {
                    anchor: pivot + bounds.size * direction * 0.5,
                    direction,
                })
            })
        } else {
            let mut edges = source_edges(node.visible_children(), id)?;
            if node.clip_content {
                for edge in &mut edges {
                    if edge.is_some_and(|edge| !node.bounds.contains(edge.anchor)) {
                        *edge = None;
                    }
                }
            }
            edges
        };
        let (sin, cos) = node.rotation.sin_cos();
        let sign = Point2D::new(
            if node.flip_x { -1.0 } else { 1.0 },
            if node.flip_y { -1.0 } else { 1.0 },
        );
        for edge in edges.iter_mut().flatten() {
            *edge = edge.transformed(pivot, sign, Point2D::new(cos, sin));
        }
        Some(edges)
    })
}

struct Aperture {
    work: Rect,
    tools: Option<Rect>,
    status: Option<Rect>,
    inspector_header: Option<Rect>,
    composer: Option<Rect>,
}

impl Aperture {
    fn new(state: &EditorState, (w, h): (f32, f32)) -> Self {
        let work = canvas::usable_canvas_rect(state, w, h);
        Self {
            work,
            tools: canvas::toolbar_fits(work.size.x).then(|| canvas::toolbar_rect_for(state, w, h)),
            status: canvas::status_bar_rect(state, w, h),
            inspector_header: super::editor_panel_chrome::collapsed_inspector_header(state, w, h),
            composer: super::editor_workspace::canvas_composer_rect(state, w, h),
        }
    }

    fn fits(&self, rect: Rect) -> bool {
        let end = rect.origin + rect.size;
        self.work.contains(rect.origin)
            && self.work.contains(end)
            && [
                self.tools,
                self.status,
                self.inspector_header,
                self.composer,
            ]
            .into_iter()
            .flatten()
            .all(|other| {
                let lo = rect.origin.max(other.origin);
                let hi = end.min(other.origin + other.size);
                (hi - lo).min_element() < 0.0
            })
    }
}

#[derive(Clone, Copy, Debug)]
struct Tray {
    rect: Rect,
    capacity: usize,
}

impl Tray {
    fn place(aperture: &Aperture, handle: Rect, count: usize) -> Option<Self> {
        let work = aperture.work;
        let top = aperture
            .inspector_header
            .map_or(work.origin.y, |r| work.origin.y.max(r.origin.y + r.size.y))
            + EDGE_MARGIN;
        let width = (work.size.x - EDGE_MARGIN * 2.0).min(232.0);
        let right = work.origin.x + work.size.x - EDGE_MARGIN;
        if width < 72.0 {
            return None;
        }
        // The held list is bounded, and the wheel can reach any remaining rows.
        // A committed chip keeps the same top anchor as the first tray row.
        let bottom = work.origin.y + work.size.y - EDGE_MARGIN;
        let mut capacity = (((bottom - top).min(288.0) - TITLE_HEIGHT) / ROW_STEP).floor() as usize;
        capacity = capacity.min(count);
        let x = right - width;
        // Where possible keep the list above the handle. Otherwise leave a
        // gap and place it below. This prevents a held row stealing the grip.
        let variants = [
            (top, (handle.origin.y - EDGE_MARGIN).min(bottom)),
            (
                (handle.origin.y + handle.size.y + EDGE_MARGIN).max(top),
                bottom,
            ),
            (top, bottom),
        ];
        for (y, stop) in variants {
            let fits = (((stop - y) - TITLE_HEIGHT) / ROW_STEP).floor() as usize;
            for n in (1..=capacity.min(fits)).rev() {
                let rect = Rect::xywh(x, y, width, TITLE_HEIGHT + n as f32 * ROW_STEP + 4.0);
                if aperture.fits(rect) {
                    return Some(Self { rect, capacity: n });
                }
            }
        }
        None
    }

    fn row(self, slot: usize) -> Rect {
        Rect::xywh(
            self.rect.origin.x + 4.0,
            self.rect.origin.y + TITLE_HEIGHT + slot as f32 * ROW_STEP,
            self.rect.size.x - 8.0,
            ROW_HEIGHT,
        )
    }
}

pub struct Layout {
    pub context: LinkContext,
    anchor: Point2D,
    pub handle: Rect,
    clip: Rect,
    tray: Tray,
    start_row: usize,
    held: bool,
}

impl Layout {
    pub fn from_editor(
        state: &EditorState,
        scene: &LayoutScene,
        size: (f32, f32),
        now: u64,
    ) -> Option<Self> {
        if !available(state, now) {
            return None;
        }
        let context = model::context(state)?;
        let draft = state.editor_ui.prototype_link.draft();
        if draft.is_some_and(|draft| draft.context != context) {
            return None;
        }
        let page = scene
            .active_page()
            .filter(|page| page.id == context.page_id())?;
        let aperture = Aperture::new(state, size);
        let (x, y) = canvas::canvas_origin(state);
        let origin = Point2D::new(x, y) + Point2D::new(state.viewport.pan_x, state.viewport.pan_y);
        let (anchor, handle, tray) = source_edges(&page.children, context.source.node.as_str())?
            .into_iter()
            .flatten()
            .find_map(|edge| {
                let anchor = origin + edge.anchor * state.viewport.zoom;
                let center = Edge { anchor, ..edge }.grip();
                let handle = Rect::xywh(center.x - GRIP / 2.0, center.y - GRIP / 2.0, GRIP, GRIP);
                if !aperture.fits(Rect {
                    origin: anchor,
                    size: Point2D::ZERO,
                }) || !aperture.fits(handle)
                {
                    return None;
                }
                let tray = Tray::place(&aperture, handle, context.targets.len())?;
                Some((anchor, handle, tray))
            })?;
        let start_row = draft
            .map_or(0, |draft| (draft.scroll / ROW_STEP).round() as usize)
            .min(context.targets.len() - tray.capacity);
        Some(Self {
            context,
            anchor,
            handle,
            clip: aperture.work,
            tray,
            start_row,
            held: draft.is_some(),
        })
    }

    pub fn handle_hit(&self, point: Point2D) -> bool {
        (point - center(self.handle)).length_squared() <= (GRIP / 2.0).powi(2)
    }

    fn shown_rows(&self) -> impl Iterator<Item = (usize, &ScreenTarget, Rect)> {
        let range = if self.held {
            self.start_row..self.start_row + self.tray.capacity
        } else if let Some(index) = self.context.committed_target() {
            index..index + 1
        } else {
            0..0
        };
        range
            .enumerate()
            .map(|(slot, index)| (index, &self.context.targets[index], self.tray.row(slot)))
    }

    pub fn target_at(&self, point: Point2D) -> Option<&ScreenTarget> {
        if !self.held || self.handle_hit(point) {
            return None;
        }
        self.shown_rows().find_map(|(_, target, rect)| {
            let inset = Point2D::splat(ROW_RADIUS);
            let nearest = point.clamp(rect.origin + inset, rect.origin + rect.size - inset);
            ((nearest - point).length_squared() <= ROW_RADIUS * ROW_RADIUS).then_some(target)
        })
    }

    pub fn target_for_release(&self, draft: &Draft) -> Option<&ScreenTarget> {
        draft.moved.then(|| self.target_at(draft.point)).flatten()
    }

    pub fn tray_contains(&self, point: Point2D) -> bool {
        self.held && self.tray.rect.contains(point)
    }

    pub fn scroll_limit(&self) -> f32 {
        (self.context.targets.len() - self.tray.capacity) as f32 * ROW_STEP
    }
}

fn center(rect: Rect) -> Point2D {
    rect.origin + rect.size * 0.5
}

#[cfg(test)]
mod tests;
