//! Events for the Inspector's Stroke selectors.
use super::{
    accessibility::{self, Target},
    available, commit, contains_rect, current_menu, focus, rects, value, Edge, PropertyPanel,
    CHOICES,
};
use crate::{
    widgets::{
        editor_navigation_host::NavigationHost,
        host_canvas_geometry,
        property_panel_commit::{step_workspace_stop, InspectorTabStop},
    },
    Point2D, Rect,
};
use jian_ops_schema::node::PenNode;

fn panel_at(
    host: &(impl NavigationHost + ?Sized),
    w: f32,
    h: f32,
) -> Option<(PropertyPanel, Rect)> {
    let (state, scene) = host.navigation_cached_scene();
    if !available(state)
        || (state.selection_count() == 1
            && !matches!(
                state.selected_node(),
                Some(PenNode::Path(_) | PenNode::Line(_))
            ))
    {
        return None;
    }
    let panel = PropertyPanel::for_selection_with_scene(state, scene)?;
    if !panel.stroke_edges_enabled {
        return None;
    }
    let rect = host_canvas_geometry::property_panel_rect(state, w, h);
    Some((panel, rect))
}

fn can_open(panel: &PropertyPanel, physical: Rect, edge: Edge) -> bool {
    let rect = panel.logical_rect(physical);
    rects(panel, rect, true)
        .any(|(e, trigger)| e == edge && contains_rect(panel.scrolling_viewport(rect), trigger))
}

fn opening_option(panel: &PropertyPanel, edge: Edge) -> Option<usize> {
    Some(value(panel, edge)?.selected().unwrap_or(0))
}

pub(in crate::widgets::property_panel) fn escape_open_menu(
    state: &mut op_editor_core::EditorState,
    edge: Edge,
    inline_path: bool,
) {
    if inline_path {
        state.editor_ui.mixed_stroke_edge = None;
        state.clear_selection();
    } else {
        focus(state, edge, None);
    }
}

fn apply_choice(host: &mut (impl NavigationHost + ?Sized), edge: Edge, index: usize) {
    // Revalidate after refresh, including ancestry and scope changes that
    // may have arrived while the list was open.
    let (state, scene) = host.navigation_scene();
    if let Some(panel) = PropertyPanel::for_selection_with_scene(state, scene).filter(|p| {
        p.stroke_edge_focus
            .is_some_and(|(e, o)| e == edge && o.is_some())
    }) {
        commit(state, &panel, edge, index);
        focus(state, edge, None);
    } else {
        state.editor_ui.mixed_stroke_edge = None;
    }
    host.navigation_invalidate();
}

pub(crate) fn press(
    host: &mut (impl NavigationHost + ?Sized),
    point: Point2D,
    w: f32,
    h: f32,
) -> bool {
    let (state, _) = host.navigation_cached_scene();
    let focused = state.editor_ui.mixed_stroke_edge.is_some();
    let physical = host_canvas_geometry::property_panel_rect(state, w, h);
    if !focused && !physical.contains(point) {
        return false;
    }
    let target = panel_at(host, w, h).and_then(|(panel, physical)| {
        let logical = panel.logical_rect(physical);
        let p = panel.logical_point(physical, point);
        if let Some(menu) = current_menu(&panel, logical) {
            return Some(
                match (0..CHOICES).find(|&index| menu.row(index).contains(p)) {
                    Some(index) => Target::Option(menu.edge, index),
                    None if menu.rect.contains(p) => Target::List,
                    None => Target::Dismiss,
                },
            );
        }
        rects(&panel, logical, true).find_map(|(edge, trigger)| {
            (trigger.contains(p) && contains_rect(panel.scrolling_viewport(logical), trigger))
                .then_some(Target::Trigger(edge))
        })
    });
    match target {
        Some(Target::Option(edge, index)) => apply_choice(host, edge, index),
        Some(Target::List) => (),
        Some(Target::Trigger(edge)) => {
            host.navigation_blur();
            // A blur can commit a pending edit, so recheck the live selection.
            let Some((panel, rect)) = panel_at(host, w, h) else {
                return false;
            };
            if !can_open(&panel, rect, edge) {
                return false;
            }
            focus(host.navigation_state(), edge, opening_option(&panel, edge));
            host.navigation_invalidate();
        }
        Some(Target::Dismiss) => {
            host.navigation_state().editor_ui.mixed_stroke_edge = None;
            host.navigation_invalidate();
        }
        None => {
            if focused {
                host.navigation_state().editor_ui.mixed_stroke_edge = None;
                host.navigation_invalidate();
            }
            return false;
        }
    }
    true
}

pub(crate) fn key(
    host: &mut (impl NavigationHost + ?Sized),
    key: &str,
    (modified, backward, alt): (bool, bool, bool),
    w: f32,
    h: f32,
    now: u64,
) -> Option<bool> {
    host.navigation_state()
        .editor_ui
        .mixed_stroke_edge
        .as_ref()?;
    let Some((panel, physical)) = panel_at(host, w, h) else {
        host.navigation_state().editor_ui.mixed_stroke_edge = None;
        return None;
    };
    let Some((edge, option)) = panel.stroke_edge_focus else {
        host.navigation_state().editor_ui.mixed_stroke_edge = None;
        return None;
    };
    let option = if option.is_some() && current_menu(&panel, panel.logical_rect(physical)).is_none()
    {
        if key == "Escape" {
            escape_open_menu(host.navigation_state(), edge, panel.path_stroke.is_some());
        } else {
            focus(host.navigation_state(), edge, None);
        }
        host.navigation_invalidate();
        if key == "Escape" {
            return Some(true);
        }
        None
    } else {
        option
    };
    if modified || alt {
        return option.map(|_| true);
    }
    match (option, key) {
        (_, "Tab") => {
            let (state, scene) = host.navigation_scene();
            if step_workspace_stop(
                state,
                scene,
                physical,
                InspectorTabStop::StrokeEdge(edge),
                backward,
                now,
            )
            .is_none()
            {
                state.editor_ui.mixed_stroke_edge = None;
                host.navigation_invalidate();
                return None;
            }
        }
        (Some(index), "Enter" | " " | "Space") => apply_choice(host, edge, index),
        (Some(_), "Escape") => {
            escape_open_menu(host.navigation_state(), edge, panel.path_stroke.is_some())
        }
        (Some(current), "ArrowDown" | "ArrowUp" | "Home" | "End") => {
            let index = match key {
                "ArrowDown" => (current + 1).min(CHOICES - 1),
                "ArrowUp" => current.saturating_sub(1),
                "Home" => 0,
                _ => CHOICES - 1,
            };
            focus(host.navigation_state(), edge, Some(index));
        }
        (Some(_), _) => return Some(true),
        (None, "Enter" | " " | "Space") if edge == Edge::EffectsAdd => {
            host.navigation_state().editor_ui.mixed_stroke_edge = None;
            host.navigation_property_action(
                crate::widgets::PropertyPanelAction::ToggleEffectAddPicker,
            );
        }
        (None, "Enter" | " " | "Space" | "ArrowDown" | "ArrowUp")
            if can_open(&panel, physical, edge) =>
        {
            focus(host.navigation_state(), edge, opening_option(&panel, edge));
        }
        (None, "Escape") => {
            host.navigation_state().editor_ui.mixed_stroke_edge = None;
            host.navigation_invalidate();
            return None;
        }
        (None, _) => return None,
    }
    host.navigation_invalidate();
    Some(true)
}

pub(crate) fn access_action(
    host: &mut (impl NavigationHost + ?Sized),
    id: u64,
    focus_only: bool,
) -> Option<bool> {
    if let Some(changed) =
        super::super::path_stroke::accessibility::access_action(host, id, focus_only)
    {
        return Some(changed);
    }
    let target = accessibility::target(id)?;
    let (w, h, _) = host.navigation_metrics();
    let Some((panel, physical)) = panel_at(host, w, h) else {
        return Some(false);
    };
    let logical = panel.logical_rect(physical);
    match target {
        Target::Trigger(edge) if can_open(&panel, physical, edge) => {
            if focus_only && panel.stroke_edge_focus.is_some_and(|(e, _)| e == edge) {
                // The Web mirror's focus event must not close the freshly
                // opened selector or trigger another edit.
                return Some(false);
            }
            host.navigation_blur();
            let Some((panel, rect)) = panel_at(host, w, h) else {
                return Some(false);
            };
            if !can_open(&panel, rect, edge) {
                return Some(false);
            }
            let option = if focus_only {
                None
            } else {
                opening_option(&panel, edge)
            };
            focus(host.navigation_state(), edge, option);
            host.navigation_invalidate();
        }
        Target::Option(edge, index)
            if current_menu(&panel, logical).is_some_and(|m| m.edge == edge) =>
        {
            if focus_only {
                if panel.stroke_edge_focus == Some((edge, Some(index))) {
                    return Some(false);
                }
                focus(host.navigation_state(), edge, Some(index));
                host.navigation_invalidate();
            } else {
                apply_choice(host, edge, index);
            }
        }
        _ => return Some(false),
    }
    Some(true)
}
