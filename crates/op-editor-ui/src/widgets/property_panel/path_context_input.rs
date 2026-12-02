//! Pointer, keyboard and semantic controls for the Path note.

use super::{
    input_label, insert, path_alignment, remember_focus, section, shape, text_active,
    trigger_label, FIELD, FONT, PAD_X, ROWS,
};
use crate::widgets::{
    editor_navigation_host::NavigationHost, host_canvas_geometry, property_panel_commit,
    PropertyPanel,
};
use crate::{Point2D, Rect};
use accesskit::{Action, Node, NodeId, Role, TreeUpdate};
use op_editor_core::{property_panel_state::InspectorDisclosure, EditorState};

const TRIGGER: u64 = 2036;
const TEXT: u64 = 2037;
const TOGGLE: shape::ShapeAction = shape::ShapeAction::Toggle(InspectorDisclosure::Context);

pub fn owns_focus(id: u64) -> bool {
    matches!(id, TRIGGER | TEXT)
}
pub fn text_focus(id: u64) -> bool {
    id == TEXT
}

fn rects(panel: &PropertyPanel, physical: Rect) -> Option<(Option<Rect>, Option<Rect>)> {
    let logical = panel.logical_rect(physical);
    let layout = section(panel.scrolled_rect(logical), panel.visible_sections())?;
    let viewport = panel.scrolling_viewport(logical);
    let shown = |rect: Rect| panel.physical_rect(logical, rect);
    let fully_visible =
        |rect: Rect| viewport.contains(rect.origin) && viewport.contains(rect.origin + rect.size);
    // The trigger may scroll out before the editor. Keep their paint and
    // semantic clip checks independent.
    let trigger = layout.trigger();
    Some((
        fully_visible(trigger).then(|| shown(trigger)),
        layout.field().filter(|r| fully_visible(*r)).map(shown),
    ))
}

fn node(role: Role, name: &str, rect: Rect) -> Node {
    let mut n = Node::new(role);
    n.set_label(name);
    let a = rect.origin;
    let b = a + rect.size;
    n.set_bounds(accesskit::Rect::new(
        a.x.into(),
        a.y.into(),
        b.x.into(),
        b.y.into(),
    ));
    n
}

pub(crate) fn extend(
    tree: &mut TreeUpdate,
    state: &EditorState,
    panel: &PropertyPanel,
    physical: Rect,
) {
    if !path_alignment::available(state) {
        return;
    }
    let Some(profile) = panel.path_context else {
        return;
    };
    let Some((trigger, note)) = rects(panel, physical) else {
        return;
    };
    let mut children = Vec::with_capacity(2);
    if let Some(trigger) = trigger {
        let mut button = node(Role::Button, trigger_label(panel.locale), trigger);
        button.set_expanded(profile.expanded);
        button.add_action(Action::Focus);
        button.add_action(Action::Click);
        if note.is_some() {
            button.set_controls(vec![NodeId(TEXT)]);
        }
        if profile.focused {
            tree.focus = NodeId(TRIGGER);
        }
        tree.nodes.push((NodeId(TRIGGER), button));
        children.push(NodeId(TRIGGER));
    }
    if let Some(rect) = note {
        let active = profile.editable && state.ui.property_focus == Some(FIELD);
        let mut input = node(Role::MultilineTextInput, input_label(panel.locale), rect);
        input.set_value(if active {
            state.ui.property_input.text()
        } else {
            &panel.shape_context
        });
        if profile.editable {
            input.add_action(Action::Focus);
            input.add_action(Action::Click);
        } else {
            input.set_read_only();
        }
        if active {
            tree.focus = NodeId(TEXT);
        }
        tree.nodes.push((NodeId(TEXT), input));
        children.push(NodeId(TEXT));
    }
    if let Some((_, group)) = tree.nodes.iter_mut().find(|(id, _)| id.0 == panel.id.0) {
        children.extend_from_slice(group.children());
        group.set_children(children);
    }
}

fn target(host: &(impl NavigationHost + ?Sized), id: u64) -> Option<(PropertyPanel, Rect)> {
    let (state, scene) = host.navigation_cached_scene();
    if !path_alignment::available(state) {
        return None;
    }
    let (w, h, _) = host.navigation_metrics();
    let physical = host_canvas_geometry::property_panel_rect(state, w, h);
    let panel = PropertyPanel::for_selection_with_scene(state, scene)?;
    let profile = panel.path_context?;
    let (trigger, note) = rects(&panel, physical)?;
    match id {
        TRIGGER => Some((panel, trigger?)),
        TEXT if profile.editable => Some((panel, note?)),
        _ => None,
    }
}

pub(crate) fn press(host: &mut (impl NavigationHost + ?Sized), point: Point2D) -> bool {
    let (state, _) = host.navigation_cached_scene();
    let (w, h, now) = host.navigation_metrics();
    if !host_canvas_geometry::property_panel_rect(state, w, h).contains(point) {
        return false;
    }
    let Some((_, rect)) = target(host, TEXT).filter(|(_, rect)| rect.contains(point)) else {
        return false;
    };
    if !text_active(host.navigation_state()) && access_action(host, TEXT, true) != Some(true) {
        return false;
    }
    let state = host.navigation_state();
    if let Some(byte) = crate::widgets::text_input::multiline_byte_offset_at(
        &state.ui.property_input,
        rect,
        point,
        FONT,
        PAD_X,
        ROWS,
    ) {
        state.ui.property_input.set_caret(byte, now);
        op_editor_core::host_keyboard_transitions::mirror_property_input_legacy(state, false, now);
    }
    host.navigation_invalidate();
    true
}

pub(crate) fn access_action(
    host: &mut (impl NavigationHost + ?Sized),
    id: u64,
    focus: bool,
) -> Option<bool> {
    if !owns_focus(id) {
        if focus {
            blur(host);
        }
        return None;
    }
    if target(host, id).is_none() {
        return Some(false);
    }
    if id == TEXT && text_active(host.navigation_state()) {
        return Some(true);
    }
    host.navigation_blur();
    let Some((panel, _)) = target(host, id) else {
        return Some(false);
    };
    let (_, _, now) = host.navigation_metrics();
    let state = host.navigation_state();
    if id == TEXT {
        property_panel_commit::seed_workspace_input(state, FIELD, panel.shape_context, now);
    } else if focus {
        remember_focus(state);
    } else {
        shape::apply(state, TOGGLE);
    }
    host.navigation_invalidate();
    Some(true)
}

pub(crate) fn key(
    host: &mut (impl NavigationHost + ?Sized),
    key: &str,
    mods: (bool, bool, bool),
    now: u64,
) -> Option<bool> {
    let (modified, backward, alt) = mods;
    if alt {
        return None;
    }
    if text_active(host.navigation_state()) {
        match (key, modified, backward) {
            ("Enter", false, _) => {
                insert(host.navigation_state(), "\n", now);
            }
            ("Enter", true, false) => {
                host.navigation_blur();
                remember_focus(host.navigation_state());
            }
            ("Escape", false, false) => {
                op_editor_core::host_escape_transitions::escape_property_focus(
                    host.navigation_state(),
                );
                remember_focus(host.navigation_state());
            }
            ("Tab", false, true) if target(host, TRIGGER).is_some() => {
                return access_action(host, TRIGGER, true)
            }
            _ => return None,
        }
        host.navigation_invalidate();
        return Some(true);
    }
    let state = host.navigation_state();
    if state.editor_ui.path_context_focus.as_ref() != Some(&state.selection.anchor)
        || state.selection_count() != 1
        || modified
        || !path_alignment::available(state)
    {
        return None;
    }
    if !backward && matches!(key, "Enter" | " ") {
        return access_action(host, TRIGGER, false);
    }
    if !backward && key == "Tab" && target(host, TEXT).is_some() {
        return access_action(host, TEXT, true);
    }
    if matches!(key, "Tab" | "Escape") {
        blur(host);
    }
    None
}

pub(crate) fn blur(host: &mut (impl NavigationHost + ?Sized)) {
    if host
        .navigation_state()
        .editor_ui
        .path_context_focus
        .take()
        .is_some()
    {
        host.navigation_invalidate();
    }
}
