//! Geometry shared by the Rust canvas and the native/DOM Browser hosts.
//! All coordinates here are logical editor pixels, with a top-left origin.

use super::{editor_workspace, host_canvas_geometry as geometry};
use crate::{Point2D, Rect};
use op_editor_core::{browser_layer, EditorState};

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
    ui.file_menu_open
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
    let clip = intersection(projected, clear_area(state, w, h))?;
    (clip.size.min_element() >= 36.0).then_some(Placement {
        document: bounds,
        projected,
        clip,
    })
}

pub fn fit(state: &mut EditorState, bounds: Rect, w: f32, h: f32) -> bool {
    if !state.editor_ui.agent_settings.fit_browser_on_activate {
        return false;
    }
    let stage = geometry::canvas_rect(state, w, h);
    let Some(viewport) = browser_layer::viewport_for_activation(
        bounds,
        stage.origin,
        clear_area(state, w, h),
        state.viewport,
        state.canvas_zoom_range(),
    ) else {
        return false;
    };
    if state.viewport == viewport {
        return false;
    }
    state.editor_ui.slide_camera = None;
    state.viewport = viewport;
    true
}

pub fn entry(
    state: &EditorState,
    scene: &crate::layout_scene::LayoutScene,
    w: f32,
    h: f32,
) -> Option<(Rect, bool)> {
    if !browser_layer::interactive_canvas_available(state) || covered(state) {
        return None;
    }
    let browser =
        browser_layer::selected_browser(state).filter(|rect| browser_layer::is_authored(rect))?;
    let bounds = scene.active_page()?.find(&browser.base.id)?.bounds;
    let spot = placement(state, bounds, w, h)?.clip;
    (spot.size.x >= 156.0 && spot.size.y >= 48.0).then(|| {
        (
            Rect::xywh(spot.origin.x + 12.0, spot.origin.y + 12.0, 132.0, 26.0),
            browser_layer::can_preview_inline(state),
        )
    })
}

pub fn paint_native_entry(
    backend: &mut dyn crate::RenderBackend,
    state: &EditorState,
    scene: &crate::layout_scene::LayoutScene,
    w: f32,
    h: f32,
) {
    let Some((button, enabled)) = entry(state, scene, w, h) else {
        return;
    };
    let theme = super::editor_state_ext::theme_for(&state.editor_ui);
    backend.fill_round_rect(button, 6.0, theme.popover);
    backend.stroke_round_rect(button, 6.0, theme.border, 1.0);
    super::draw_icon(
        backend,
        super::Icon::Globe,
        button.origin + Point2D::new(8.0, 6.0),
        14.0,
        theme.foreground,
        1.4,
    );
    let label = if enabled {
        "Preview Browser"
    } else {
        "Browser layer"
    };
    let text = crate::TextLayout::single_run(
        label,
        "system-ui",
        11.0,
        theme.foreground.to_jian(),
        Point2D::ZERO,
    );
    backend.draw_text(&text, button.origin + Point2D::new(29.0, 17.0));
}
