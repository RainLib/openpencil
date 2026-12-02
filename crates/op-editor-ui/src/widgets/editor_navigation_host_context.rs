//! Route canvas and Layers context menus without rebuilding for chrome input.

use op_editor_core::editor_ui_state::{
    editor_menus::MenuKind, LayerContextMenuState, LayerContextTarget,
};

use super::{nav, NavigationHost};
use crate::widgets::{
    editor_menus, host_canvas_geometry as canvas, press_flow,
    property_panel_inner_shadow::blend_picker, LayerPanelHit,
};
use crate::Point2D;

pub(super) fn dismiss_before_context_or_escape(host: &mut (impl NavigationHost + ?Sized)) -> bool {
    let (w, h, now) = host.navigation_metrics();
    let state = host.navigation_state();
    if state.editor_ui.editor_navigation.view.is_none() {
        let closed = blend_picker::dismiss_open(state, (w, h), now);
        if closed {
            host.navigation_invalidate();
        }
        return closed;
    }
    let was_visible = nav::available(state);
    nav::dismiss(state, now);
    host.navigation_invalidate();
    was_visible
}

pub(super) fn open(
    host: &mut (impl NavigationHost + ?Sized),
    hit: Option<LayerPanelHit>,
    point: Point2D,
    w: f32,
    h: f32,
) -> press_flow::LayerContextMenuPress {
    let (_, _, now) = host.navigation_metrics();
    if editor_menus::higher_surface(host.navigation_state(), now) {
        return press_flow::LayerContextMenuPress::Dismissed;
    }
    let row = match &hit {
        Some(LayerPanelHit::Layer(id)) if !host.navigation_state().editor_ui.touch_chrome() => {
            Some(id.clone())
        }
        _ => None,
    };
    let is_canvas = hit.is_none();
    let composer = host.navigation_composer(w, h);
    let target = hit.or_else(|| {
        let (state, scene) = host.navigation_scene();
        press_flow::canvas_context_target(state, scene, point, w, h)
    });
    let state = host.navigation_state();
    let canvas_point = (is_canvas
        && target.is_none()
        && state.editor_ui.professional_canvas_visible()
        && !composer.is_some_and(|rect| rect.contains(point)))
    .then(|| canvas::canvas_doc_point(state, point.x, point.y, w, h))
    .flatten();
    let blank = canvas_point.is_some();
    // Canvas context menus claim focus even when the node was already selected.
    if (is_canvas && target.is_some()) || blank || row.is_some() {
        host.navigation_blur();
    }
    let state = host.navigation_state();
    if target.is_some() || blank {
        state.editor_ui.editor_menus.reset_move_tools();
    }
    if row.is_some() || blank {
        op_editor_core::host_press_transitions::close_shape_picker(&mut state.editor_ui);
        let _ = state.rename_commit();
    }
    state.editor_ui.editor_menus.layer_row = row;
    let outcome = if let Some(doc_point) = canvas_point {
        state.clear_selection();
        state.editor_ui.layer_context_menu = Some(LayerContextMenuState {
            target: LayerContextTarget::Canvas,
            canvas_paste_point: Some(doc_point),
            anchor_x: point.x,
            anchor_y: point.y,
            menu: Default::default(),
        });
        press_flow::anchor_context_menu(state, w, h);
        press_flow::LayerContextMenuPress::Opened
    } else {
        press_flow::open_context_menu_in_viewport(state, target, point, w, h)
    };
    if outcome == press_flow::LayerContextMenuPress::Opened && editor_menus::layer_open(state) {
        // The last painted scene is enough to advertise the option. The
        // clipboard action validates the current export scene again.
        let (state, scene) = host.navigation_cached_scene();
        let html = state
            .editor_ui
            .editor_menus
            .layer_row
            .as_ref()
            .is_some_and(|id| {
                editor_menus::can_copy_layer_svg(state, id)
                    && editor_menus::html_available(scene, id)
            });
        let ui = &mut host.navigation_state().editor_ui;
        ui.editor_menus
            .begin(MenuKind::Layer, now, ui.reduced_motion);
        ui.editor_menus.copy_as.html_available = html;
    }
    outcome
}
