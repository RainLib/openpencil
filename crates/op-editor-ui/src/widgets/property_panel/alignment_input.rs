//! Shared keyboard and accessibility routing for Inspector alignment rows.

use super::alignment::{self, ACTIONS};
use super::{move_alignment, path_alignment, shape, PropertyPanel};
use crate::widgets::{editor_navigation_host::NavigationHost, host_canvas_geometry};
use crate::Rect;
use accesskit::{Action, Node, NodeId, Role, TreeUpdate};
use op_editor_core::{
    AlignAction, CollabDocumentMutation, CollabEditSource, CollabGateAction, EditorState,
};

const FIRST: u64 = 2030;

pub(super) fn mutation_allowed(state: &EditorState) -> bool {
    state
        .editor_ui
        .collab
        .gate(
            CollabGateAction::Document(CollabDocumentMutation::NodePropertyBatch),
            CollabEditSource::User,
        )
        .is_ok()
}

pub(super) fn available(state: &EditorState) -> bool {
    let ui = &state.editor_ui;
    crate::widgets::editor_navigation::search_available(state)
        && ui.editor_navigation.view.is_none()
        && !ui.file_menu_open
        && !ui.effect_add_picker_open
        && !ui.interaction_menu_open
        && !ui.compositing_picker.open
        && !ui.image_fill_popover_open
        && !crate::widgets::editor_menus::shape_open(state)
        && ui.layer_context_menu.is_none()
        && ui.mixed_stroke_edge.is_none()
        && state.property_panel_visible()
}

fn focus_available(state: &EditorState) -> bool {
    available(state) && state.ui.property_focus.is_none() && !state.chat.focused
}

pub(super) fn focused(state: &EditorState) -> Option<AlignAction> {
    let (selection, action) = state.editor_ui.inspector_alignment_focus.as_ref()?;
    (selection == &state.selection && focus_available(state)).then_some(*action)
}

pub(super) fn remember_focus(state: &mut EditorState, action: AlignAction) {
    if focus_available(state)
        && (move_alignment::supported(state)
            || path_alignment::for_selection(state).is_some_and(|p| p.enabled))
    {
        state.editor_ui.inspector_alignment_focus = Some((state.selection.clone(), action));
    }
}

fn index(id: u64) -> Option<usize> {
    let i = id.checked_sub(FIRST)?;
    (i < ACTIONS.len() as u64).then_some(i as usize)
}

pub fn owns_focus(id: u64) -> bool {
    index(id).is_some()
}

fn visible_cells(
    panel: &PropertyPanel,
    physical: Rect,
) -> impl Iterator<Item = (usize, Rect)> + '_ {
    let logical = panel.logical_rect(physical);
    let viewport = panel.scrolling_viewport(logical);
    panel
        .alignment_section(panel.scrolled_rect(logical))
        .into_iter()
        .flat_map(move |(s, _, _)| {
            s.cells().enumerate().filter_map(move |(i, cell)| {
                (viewport.contains(cell.origin) && viewport.contains(cell.origin + cell.size))
                    .then(|| (i, panel.physical_rect(logical, cell)))
            })
        })
}

pub(crate) fn extend(
    tree: &mut TreeUpdate,
    state: &EditorState,
    panel: &PropertyPanel,
    physical: Rect,
) {
    if !available(state) {
        return;
    }
    let Some((_, enabled, focus)) = panel.alignment_section(physical) else {
        return;
    };
    let mut children = Vec::with_capacity(ACTIONS.len());
    for (i, cell) in visible_cells(panel, physical) {
        let id = NodeId(FIRST + i as u64);
        let end = cell.origin + cell.size;
        let mut button = Node::new(Role::Button);
        button.set_label(alignment::label(panel.locale, i));
        button.set_bounds(accesskit::Rect::new(
            cell.origin.x.into(),
            cell.origin.y.into(),
            end.x.into(),
            end.y.into(),
        ));
        if enabled {
            button.add_action(Action::Focus);
            button.add_action(Action::Click);
            if focus == Some(ACTIONS[i]) {
                tree.focus = id;
            }
        } else {
            button.set_disabled();
        }
        tree.nodes.push((id, button));
        children.push(id);
    }
    if let Some((_, group)) = tree.nodes.iter_mut().find(|(id, _)| id.0 == panel.id.0) {
        children.extend_from_slice(group.children());
        group.set_children(children);
    }
}

pub(crate) fn access_action(
    host: &mut (impl NavigationHost + ?Sized),
    id: u64,
    focus: bool,
) -> Option<bool> {
    let Some(i) = index(id) else {
        if focus {
            blur(host);
        }
        return None;
    };
    if !access_enabled(host, i) {
        return Some(false);
    }
    host.navigation_blur();
    if !access_enabled(host, i) {
        return Some(false);
    }
    if focus {
        remember_focus(host.navigation_state(), ACTIONS[i]);
    } else {
        activate(host, ACTIONS[i], true);
    }
    host.navigation_invalidate();
    Some(true)
}

pub(crate) fn activate(
    host: &mut (impl NavigationHost + ?Sized),
    action: AlignAction,
    inspector: bool,
) {
    if !mutation_allowed(host.navigation_state()) {
        return;
    }
    if move_alignment::uses_scene(host.navigation_state()) {
        let (state, scene) = host.navigation_scene();
        if inspector {
            remember_focus(state, action);
        }
        if move_alignment::scene_boxes(state, scene)
            .is_some_and(|boxes| state.align_selected_root_layout(action, boxes))
        {
            state.mark_document_changed();
        }
    } else if inspector {
        shape::apply(host.navigation_state(), shape::ShapeAction::Align(action));
    } else {
        let state = host.navigation_state();
        if state.align_selected(action) {
            state.mark_document_changed();
        }
    }
    host.navigation_invalidate();
}

fn access_enabled(host: &(impl NavigationHost + ?Sized), i: usize) -> bool {
    let (state, scene) = host.navigation_cached_scene();
    if !available(state) {
        return false;
    }
    let (w, h, _) = host.navigation_metrics();
    let physical = host_canvas_geometry::property_panel_rect(state, w, h);
    PropertyPanel::for_selection_with_scene(state, scene).is_some_and(|panel| {
        panel
            .alignment_section(physical)
            .is_some_and(|(_, enabled, _)| enabled)
            && visible_cells(&panel, physical).any(|(cell, _)| cell == i)
    })
}

pub(crate) fn key(
    host: &mut (impl NavigationHost + ?Sized),
    key: &str,
    mods: (bool, bool, bool),
) -> Option<bool> {
    let action = focused(host.navigation_state())?;
    let i = ACTIONS.iter().position(|a| *a == action)?;
    let (modified, reverse, alt) = mods;
    if key == "Tab" && !modified && !alt && move_alignment::supported(host.navigation_state()) {
        let next = if reverse {
            i.checked_sub(1)
        } else {
            (i + 1 < ACTIONS.len()).then_some(i + 1)
        };
        if let Some(next) = next {
            return access_action(host, FIRST + next as u64, true);
        }
    }
    if matches!(key, "Tab" | "Escape") {
        blur(host);
        return None;
    }
    if mods != (false, false, false) || !matches!(key, "Enter" | " ") {
        return None;
    }
    access_action(host, FIRST + i as u64, false)
}

pub(crate) fn blur(host: &mut (impl NavigationHost + ?Sized)) {
    if host
        .navigation_state()
        .editor_ui
        .inspector_alignment_focus
        .take()
        .is_some()
    {
        host.navigation_invalidate();
    }
}
