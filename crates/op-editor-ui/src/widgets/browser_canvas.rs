//! Geometry shared by the Rust canvas and the native/DOM Browser hosts.
//! All coordinates here are logical editor pixels, with a top-left origin.

use super::{editor_workspace, host_canvas_geometry as geometry};
use crate::{layout_scene::LayoutScene, Color, Point2D, Rect, RenderBackend};
use op_editor_core::{browser_layer, EditorState, NodeId, PenNodeExt, Tool};

mod chrome_mask;
pub use chrome_mask::{floating_chrome, ChromeCutout};

pub const HANDLE_SIZE: f32 = 36.0;
pub const PREVIEW_RADIUS: f32 = 8.0;
pub const PREVIEW_TOP: f32 = 33.0;
pub const PREVIEW_BOTTOM: f32 = 27.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub document: Rect,
    pub projected: Rect,
    pub clip: Rect,
}

pub fn project(bounds: Rect, origin: Point2D, zoom: f32) -> Rect {
    Rect {
        origin: origin + bounds.origin * zoom,
        size: bounds.size * zoom,
    }
}

pub fn intersection(a: Rect, b: Rect) -> Option<Rect> {
    let min = a.origin.max(b.origin);
    let max = (a.origin + a.size).min(b.origin + b.size);
    (min.is_finite() && max.is_finite() && (max - min).min_element() > 0.0).then_some(Rect {
        origin: min,
        size: max - min,
    })
}

pub fn clear_area(state: &EditorState, w: f32, h: f32) -> Rect {
    let band = geometry::usable_canvas_rect(state, w, h);
    let toolbar = geometry::toolbar_rect_for(state, w, h);
    let left = band.origin.x.max(toolbar.origin.x + toolbar.size.x + 8.0);
    let mut bottom = band.origin.y + band.size.y;
    if let Some(status) = geometry::status_bar_rect(state, w, h) {
        bottom = bottom.min(status.origin.y - 4.0);
    }
    if let Some(composer) = editor_workspace::canvas_composer_rect(state, w, h) {
        bottom = bottom.min(composer.origin.y - 4.0);
    }
    Rect::xywh(
        left,
        band.origin.y + 6.0,
        (band.origin.x + band.size.x - left).max(0.0),
        (bottom - band.origin.y - 6.0).max(0.0),
    )
}

pub fn covered(state: &EditorState) -> bool {
    let ui = &state.editor_ui;
    editor_workspace::chat_expanded(state)
        || ui.file_menu_open
        || ui.import_menu_open
        || ui.export_dialog_open
        || ui.export_quick_menu_open
        || ui.figma_import_open
        || ui.agent_settings_open
        || ui.login_modal_open
        || ui.account_menu_open
        || ui.locale_picker.open
        || ui.home.dashboard.interactive()
        || ui.scene_template_center.open
        || ui.prompt_center.open
        || ui.icon_picker.open
        || ui.component_browser_open
        || ui.shape_picker.open
        || ui.run_settings.visible(ui.parallel_agents_picker_open)
        || ui.editor_navigation.view.is_some()
        || ui.layer_context_menu.is_some()
        || ui.git_panel.open
        || ui.variables_panel_open
        || ui.save_name_dialog.open
        || ui.missing_fonts_modal_open
        || ui.image_panel.search_open
        || ui.image_panel.generate_open
        || browser_layer::draft(state).is_some()
}

pub fn placement(state: &EditorState, bounds: Rect, w: f32, h: f32) -> Option<Placement> {
    let stage = geometry::canvas_rect(state, w, h);
    let camera = state.viewport;
    let origin = stage.origin + Point2D::new(camera.pan_x, camera.pan_y);
    let projected = project(bounds, origin, camera.zoom);
    let clip = intersection(projected, geometry::usable_canvas_rect(state, w, h))?;
    (clip.size.min_element() >= 36.0).then_some(Placement {
        document: bounds,
        projected,
        clip,
    })
}

impl Placement {
    /// Original page corners still inside the editor, in CSS clockwise order.
    /// The edge of a dock or window cuts squarely through a page.
    pub fn visible_corners(self) -> [bool; 4] {
        let start = (self.projected.origin - self.clip.origin).abs();
        let end = (self.projected.origin + self.projected.size
            - (self.clip.origin + self.clip.size))
            .abs();
        let (left, top) = (start.x < 0.01, start.y < 0.01);
        let (right, bottom) = (end.x < 0.01, end.y < 0.01);
        [left && top, right && top, right && bottom, left && bottom]
    }

    /// The browser viewport and its screen-sized controls occupy separate planes.
    pub fn chrome_bounds(self, area: Rect) -> Rect {
        let top = (self.clip.origin.y - PREVIEW_TOP).max(area.origin.y);
        let bottom = (self.clip.origin.y + self.clip.size.y + PREVIEW_BOTTOM)
            .min(area.origin.y + area.size.y);
        Rect::xywh(self.clip.origin.x, top, self.clip.size.x, bottom - top)
    }
}

#[derive(Clone)]
pub struct CameraReturn {
    original: op_editor_core::Viewport,
    fitted: op_editor_core::Viewport,
    slide: Option<op_editor_core::editor_ui_state::slide_camera::SlideCamera>,
    generation: u64,
    page: usize,
}

pub fn fit(state: &mut EditorState, bounds: Rect, w: f32, h: f32) -> Option<CameraReturn> {
    if !state.editor_ui.agent_settings.fit_browser_on_activate {
        return None;
    }
    let stage = geometry::canvas_rect(state, w, h);
    let mut area = clear_area(state, w, h);
    if area.size.y > PREVIEW_TOP + PREVIEW_BOTTOM + 36.0 {
        area.origin.y += PREVIEW_TOP;
        area.size.y -= PREVIEW_TOP + PREVIEW_BOTTOM;
    }
    let fitted = browser_layer::viewport_for_activation(
        bounds,
        stage.origin,
        area,
        state.viewport,
        state.canvas_zoom_range(),
    )?;
    if state.viewport == fitted {
        return None;
    }
    let saved = CameraReturn {
        original: state.viewport,
        fitted,
        slide: state.editor_ui.slide_camera.take(),
        generation: state.document_generation(),
        page: state.ui.active_page_index,
    };
    state.viewport = fitted;
    Some(saved)
}

impl CameraReturn {
    pub fn restore(self, state: &mut EditorState) {
        // Roll back only a failed mount, and only if the editor still owns
        // the fitted pose. Escape from a successful mount keeps its camera.
        if self.generation == state.document_generation()
            && self.page == state.ui.active_page_index
            && self.fitted == state.viewport
        {
            state.viewport = self.original;
            state.editor_ui.slide_camera = self.slide;
        }
    }
}

pub fn selected_placement(
    state: &EditorState,
    scene: &LayoutScene,
    w: f32,
    h: f32,
) -> Option<Placement> {
    let slot = browser_layer::selected_slot(state)?;
    placement(
        state,
        scene.active_page()?.find(&slot.base.id)?.bounds,
        w,
        h,
    )
}

pub fn entry_pill(visible: Placement) -> Option<Rect> {
    let center = visible.projected.origin + visible.projected.size / 2.0;
    let end = visible.clip.origin + visible.clip.size;
    let half = (center - visible.clip.origin).min(end - center);
    let width = (visible.projected.size.x - 32.0)
        .max(128.0)
        .min(640.0)
        .min(half.x * 2.0 - 20.0);
    let height = 56.0_f32.min(half.y * 2.0 - 12.0);
    (width >= 94.0 && height >= 28.0).then(|| {
        let size = Point2D::new(width, height);
        Rect {
            origin: center - size / 2.0,
            size,
        }
    })
}

/// The inline editor uses the slot's fixed authored bounds to keep paint,
/// keyboard focus and pointer geometry identical without a layout pass.
pub fn input_pill(state: &EditorState, w: f32, h: f32) -> Option<Rect> {
    browser_layer::selected_slot(state).filter(|slot| browser_layer::is_authored(slot))?;
    let node = state.selected_node()?;
    let rect = op_editor_core::own_bounds(node);
    entry_pill(placement(
        state,
        Rect::xywh(rect.x as f32, rect.y as f32, rect.w as f32, rect.h as f32),
        w,
        h,
    )?)
}

pub fn move_handle_rect(visible: Placement) -> Option<Rect> {
    let center = visible.projected.origin + visible.projected.size / 2.0;
    let origin = center - Point2D::splat(HANDLE_SIZE / 2.0);
    let size = Point2D::splat(HANDLE_SIZE);
    (origin.cmpge(visible.clip.origin).all()
        && (origin + size)
            .cmple(visible.clip.origin + visible.clip.size)
            .all())
    .then_some(Rect { origin, size })
}

pub fn browsable_handle(
    state: &EditorState,
    scene: &LayoutScene,
    w: f32,
    h: f32,
) -> Option<(NodeId, Rect)> {
    if state.tool != Tool::Select || !browser_layer::design_available(state) || covered(state) {
        return None;
    }
    let page = scene.active_page()?;
    let handle = |id: &NodeId| {
        let slot = browser_layer::canvas_slot(state, id)?;
        (browser_layer::is_authored(slot)
            && browser_layer::has_source(slot)
            && state.is_editable(id))
        .then_some(())?;
        let visible = placement(state, page.find(id.as_str())?.bounds, w, h)?;
        Some((id.clone(), move_handle_rect(visible)?))
    };
    state
        .editor_ui
        .canvas_hover_node
        .as_ref()
        .and_then(handle)
        .or_else(|| {
            (state.selection_count() == 1)
                .then(|| handle(&state.selection.anchor))
                .flatten()
        })
}

pub fn preview_button(visible: Placement) -> Option<Rect> {
    let clip = visible.clip;
    (clip.size.min_element() >= 68.0).then(|| {
        Rect::xywh(
            clip.origin.x + clip.size.x - 39.0,
            clip.origin.y + 9.0,
            28.0,
            26.0,
        )
    })
}

pub fn canvas_cursor(
    state: &EditorState,
    scene: &LayoutScene,
    w: f32,
    h: f32,
    point: Point2D,
) -> Option<jian_core::CursorHint> {
    use jian_core::CursorHint;
    if state.tool != Tool::Select || covered(state) {
        return None;
    }
    if browsable_handle(state, scene, w, h).is_some_and(|(_, handle)| handle.contains(point)) {
        return Some(CursorHint::Grab);
    }
    let slot =
        browser_layer::selected_browser(state).filter(|slot| browser_layer::is_authored(slot))?;
    let visible = selected_placement(state, scene, w, h)?;
    if !browser_layer::has_source(slot)
        && browser_layer::authoring_available(state)
        && entry_pill(visible).is_some_and(|pill| pill.contains(point))
    {
        Some(CursorHint::Text)
    } else if browser_layer::can_preview_inline(state)
        && preview_button(visible).is_some_and(|button| button.contains(point))
    {
        Some(CursorHint::Pointer)
    } else {
        None
    }
}

pub fn prepare_body_press(
    state: &mut EditorState,
    scene: &LayoutScene,
    w: f32,
    h: f32,
    point: Point2D,
    path: &[String],
) -> Option<NodeId> {
    if state.tool != Tool::Select || covered(state) || !browser_layer::inline_capable(state) {
        return None;
    }
    let id = path.iter().rev().map(NodeId::new).find(|id| {
        browser_layer::canvas_slot(state, id).is_some_and(|slot| {
            browser_layer::is_authored(slot) && browser_layer::source(slot).is_some()
        })
    })?;
    let visible = placement(state, scene.active_page()?.find(id.as_str())?.bounds, w, h)?;
    if !visible.clip.contains(point) {
        return None;
    }
    if browsable_handle(state, scene, w, h)
        .is_some_and(|(handle_id, handle)| handle_id == id && handle.contains(point))
    {
        // The blue grip is a move affordance. Let the existing selection
        // gesture take it, but do not turn a second grip press into Browse.
        state.editor_ui.last_canvas_click = None;
        return None;
    }
    // The Browser body owns its double click even when a fallback child or
    // an editable rectangle sits under the pointer. Keep normal drag setup.
    state.editor_ui.last_canvas_click = None;
    Some(id)
}

pub fn press_entry(
    state: &mut EditorState,
    scene: &LayoutScene,
    w: f32,
    h: f32,
    point: Point2D,
    now: u64,
) -> bool {
    if state.tool != Tool::Select || covered(state) {
        return false;
    }
    let Some(visible) = selected_placement(state, scene, w, h) else {
        return false;
    };
    if browser_layer::selected_browser(state)
        .is_some_and(|slot| browser_layer::is_authored(slot) && !browser_layer::has_source(slot))
        && entry_pill(visible).is_some_and(|pill| pill.contains(point))
    {
        return state.begin_canvas_browser_entry(now);
    }
    preview_button(visible).is_some_and(|button| button.contains(point))
        && browser_layer::selected_browser(state).is_some_and(browser_layer::is_authored)
        && browser_layer::request_inline_preview(state)
}

pub fn paint_chrome(
    backend: &mut dyn RenderBackend,
    state: &EditorState,
    scene: &LayoutScene,
    w: f32,
    h: f32,
    cursor: Option<Point2D>,
) {
    if !browser_layer::design_available(state) {
        return;
    }
    let theme = super::editor_state_ext::theme_for(&state.editor_ui);
    let area = geometry::usable_canvas_rect(state, w, h);
    let blue = Color::rgba_u8(57, 152, 251, 1.0);
    let obstructed = covered(state);
    let live = browser_layer::inline_active(state);
    backend.save();
    backend.clip_rect(area);
    if state.tool == Tool::Browser && !obstructed && browser_layer::authoring_available(state) {
        if let Some(point) = cursor.filter(|point| area.contains(*point)) {
            let center = geometry::canvas_doc_point_unclamped(state, point.x, point.y);
            if let Some(visible) = placement(state, browser_layer::creation_bounds(center), w, h) {
                backend.stroke_round_rect(visible.projected, PREVIEW_RADIUS, blue, 1.0);
            }
        }
    }
    if let Some(page) = scene.active_page() {
        for node in state.active_children() {
            let id = node.id_str();
            let jian_ops_schema::node::PenNode::Rectangle(slot) = node else {
                continue;
            };
            if !browser_layer::is_authored(slot)
                || browser_layer::canvas_slot(state, &NodeId::new(id)).is_none()
            {
                continue;
            }
            let Some(visible) = page
                .find(id)
                .and_then(|node| placement(state, node.bounds, w, h))
            else {
                continue;
            };
            let selected = state.selection_count() == 1 && state.selection.anchor.as_str() == id;
            if selected && live {
                continue;
            }
            let hovered = state
                .editor_ui
                .canvas_hover_node
                .as_ref()
                .is_some_and(|hover| hover.as_str() == id);
            backend.stroke_round_rect(
                visible.projected,
                PREVIEW_RADIUS,
                if selected || hovered {
                    blue
                } else {
                    theme.border
                },
                1.0,
            );
        }
    }
    if !obstructed && !live && state.tool == Tool::Select {
        if let Some((_, handle)) = browsable_handle(state, scene, w, h) {
            paint_move_handle(backend, handle, blue);
        }
        if let Some(visible) = selected_placement(state, scene, w, h) {
            if browser_layer::can_preview_inline(state)
                && browser_layer::selected_browser(state).is_some_and(browser_layer::is_authored)
            {
                if let Some(button) = preview_button(visible) {
                    backend.fill_round_rect(button, 7.0, theme.popover);
                    backend.stroke_round_rect(button, 7.0, theme.border, 1.0);
                    super::draw_icon(
                        backend,
                        super::Icon::ArrowUpRight,
                        button.origin + Point2D::new(6.0, 5.0),
                        16.0,
                        theme.foreground,
                        1.5,
                    );
                }
            } else if browser_layer::selected_browser(state).is_some_and(|slot| {
                browser_layer::is_authored(slot) && !browser_layer::has_source(slot)
            }) && browser_layer::authoring_available(state)
            {
                if let Some(pill) = entry_pill(visible) {
                    super::browser_layer_ui::paint_entry_pill(backend, &theme, pill, None, 0);
                }
            }
        }
    }
    backend.restore();
}

fn paint_move_handle(backend: &mut dyn RenderBackend, handle: Rect, blue: Color) {
    let center = handle.origin + handle.size / 2.0;
    let white = Color::rgba_u8(255, 255, 255, 1.0);
    backend.fill_round_rect(handle, HANDLE_SIZE / 2.0, blue);
    backend.stroke_round_rect(handle, HANDLE_SIZE / 2.0, white.with_alpha(0.55), 1.0);
    for dir in [Point2D::X, -Point2D::X, Point2D::Y, -Point2D::Y] {
        let tip = center + dir * 8.0;
        let wing = Point2D::new(-dir.y, dir.x) * 3.5;
        backend.stroke_line(center, tip, white, 1.35);
        backend.stroke_line(tip, tip - dir * 3.5 + wing, white, 1.35);
        backend.stroke_line(tip, tip - dir * 3.5 - wing, white, 1.35);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_and_move_are_centered_on_slot_but_expansion_is_a_distinct_hit_target() {
        let projected = Rect::xywh(180.0, 120.0, 500.0, 400.0);
        let placement = Placement {
            document: projected,
            projected,
            clip: projected,
        };
        let center = projected.origin + projected.size / 2.0;
        assert!(entry_pill(placement).unwrap().contains(center));
        let handle = move_handle_rect(placement).unwrap();
        assert_eq!(handle.origin + handle.size / 2.0, center);
        assert!(intersection(handle, preview_button(placement).unwrap()).is_none());
        let clipped = Placement {
            clip: Rect::xywh(510.0, 120.0, 170.0, 400.0),
            ..placement
        };
        assert_eq!(placement.visible_corners(), [true; 4]);
        assert_eq!(clipped.visible_corners(), [false, true, true, false]);
        assert!(move_handle_rect(clipped).is_none());
        assert!(entry_pill(clipped).is_none());
        assert!(preview_button(clipped).is_some());
    }
}
