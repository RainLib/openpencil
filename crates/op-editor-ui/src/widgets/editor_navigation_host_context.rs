//! Route canvas and Layers context menus without rebuilding for chrome input.

use op_editor_core::editor_ui_state::editor_menus::MenuKind;

use super::NavigationHost;
use crate::widgets::{editor_menus, press_flow, LayerPanelHit};
use crate::Point2D;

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
    let target = hit.or_else(|| {
        let (state, scene) = host.navigation_scene();
        press_flow::canvas_context_target(state, scene, point, w, h)
    });
    // Canvas context menus claim focus even when the node was already selected.
    if (is_canvas && target.is_some()) || row.is_some() {
        host.navigation_blur();
    }
    let state = host.navigation_state();
    if target.is_some() {
        state.editor_ui.editor_menus.reset_move_tools();
    }
    if row.is_some() {
        op_editor_core::host_press_transitions::close_shape_picker(&mut state.editor_ui);
        let _ = state.rename_commit();
    }
    state.editor_ui.editor_menus.layer_row = row;
    let outcome = press_flow::open_context_menu_in_viewport(state, target, point, w, h);
    if outcome == press_flow::LayerContextMenuPress::Opened
        && state.editor_ui.editor_menus.layer_row.is_some()
    {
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
