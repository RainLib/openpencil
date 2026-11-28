//! AccessKit and keyboard routing for the same painted Path Appearance.

use super::super::path_alignment;
use super::{details_label, remember_focus, shape, shape_style, PropertyPanel, Section, OPACITY};
use crate::widgets::{
    editor_navigation_host::NavigationHost, host_canvas_geometry, property_panel_commit as commit,
};
use crate::Rect;
use accesskit::{Action, Node, NodeId, Role, TreeUpdate};
use op_editor_core::{
    property_panel_state::{InspectorDisclosure, PathAppearanceButton as Button},
    EditorState,
};

const EYE: u64 = 2038;
const TEXT: u64 = 2039;
const DETAILS: u64 = 2040;

pub fn owns_focus(id: u64) -> bool {
    matches!(id, EYE | TEXT | DETAILS)
}

pub fn text_focus(id: u64) -> bool {
    id == TEXT
}

impl Section {
    fn bounds(self, id: u64) -> Option<Rect> {
        match id {
            EYE => Some(self.eye()),
            TEXT => Some(self.fields()[0]),
            DETAILS => Some(self.fields()[1]),
            _ => None,
        }
    }

    fn enabled(self, id: u64) -> bool {
        match id {
            EYE => self.profile.visibility_editable,
            TEXT => self.profile.opacity_editable,
            DETAILS => true,
            _ => false,
        }
    }
}

fn geometry(panel: &PropertyPanel, physical: Rect) -> Option<(Rect, Section)> {
    let logical = panel.logical_rect(physical);
    Some((
        logical,
        Section::for_panel(panel, panel.scrolled_rect(logical))?,
    ))
}

fn visible(panel: &PropertyPanel, logical: Rect, rect: Rect) -> Option<Rect> {
    let viewport = panel.scrolling_viewport(logical);
    (viewport.contains(rect.origin) && viewport.contains(rect.origin + rect.size))
        .then(|| panel.physical_rect(logical, rect))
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
    let Some((logical, section)) = geometry(panel, physical) else {
        return;
    };
    let mut children = Vec::with_capacity(3);
    for id in [EYE, TEXT, DETAILS] {
        let Some(rect) = section.bounds(id).and_then(|r| visible(panel, logical, r)) else {
            continue;
        };
        let profile = section.profile;
        let enabled = section.enabled(id);
        let mut node = Node::new(if id == TEXT {
            Role::TextInput
        } else {
            Role::Button
        });
        let focused = match id {
            EYE => {
                let (en, zh) = if profile.hidden {
                    ("Show layer", "显示图层")
                } else {
                    ("Hide layer", "隐藏图层")
                };
                node.set_label(shape_style::control_text(panel.locale, en, zh));
                profile.focus == Some(Button::Visibility)
            }
            TEXT => {
                node.set_label(panel.labels.opacity);
                let active = enabled && state.ui.property_focus == Some(OPACITY);
                node.set_value(if active {
                    state.ui.property_input.text().to_owned()
                } else {
                    commit::property_focus_initial(OPACITY, panel)
                });
                active
            }
            _ => {
                node.set_label(details_label(panel, " / "));
                node.set_expanded(profile.compositing_open);
                profile.focus == Some(Button::Compositing)
            }
        };
        if enabled {
            node.add_action(Action::Focus);
            node.add_action(Action::Click);
            if focused {
                tree.focus = NodeId(id);
            }
        } else if id == TEXT {
            node.set_read_only();
        } else {
            node.set_disabled();
        }
        let [a, b] = [rect.origin, rect.origin + rect.size];
        node.set_bounds(accesskit::Rect::new(
            a.x.into(),
            a.y.into(),
            b.x.into(),
            b.y.into(),
        ));
        tree.nodes.push((NodeId(id), node));
        children.push(NodeId(id));
    }
    if let Some((_, group)) = tree.nodes.iter_mut().find(|(id, _)| id.0 == panel.id.0) {
        let mut order = group.children().to_vec();
        order.extend(children);
        group.set_children(order);
    }
}

fn target(host: &(impl NavigationHost + ?Sized), id: u64) -> Option<PropertyPanel> {
    let (state, scene) = host.navigation_cached_scene();
    if !path_alignment::available(state) {
        return None;
    }
    let (w, h, _) = host.navigation_metrics();
    let physical = host_canvas_geometry::property_panel_rect(state, w, h);
    let panel = PropertyPanel::for_selection_with_scene(state, scene)?;
    let (logical, section) = geometry(&panel, physical)?;
    section.enabled(id).then_some(())?;
    visible(&panel, logical, section.bounds(id)?)?;
    Some(panel)
}

pub(crate) fn access_action(
    host: &mut (impl NavigationHost + ?Sized),
    id: u64,
    focus: bool,
) -> Option<bool> {
    if !owns_focus(id) {
        return None;
    }
    if target(host, id).is_none() {
        return Some(false);
    }
    if id == TEXT && host.navigation_state().ui.property_focus == Some(OPACITY) {
        return Some(true);
    }
    host.navigation_blur();
    let Some(panel) = target(host, id) else {
        return Some(false);
    };
    let (_, _, now) = host.navigation_metrics();
    let state = host.navigation_state();
    match id {
        TEXT => {
            state.editor_ui.path_appearance_focus = None;
            commit::seed_workspace_input(
                state,
                OPACITY,
                commit::property_focus_initial(OPACITY, &panel),
                now,
            );
        }
        EYE if focus => remember_focus(state, Button::Visibility),
        EYE => shape::apply(state, shape::ShapeAction::ToggleVisibility),
        DETAILS if focus => remember_focus(state, Button::Compositing),
        _ => shape::apply(
            state,
            shape::ShapeAction::Toggle(InspectorDisclosure::Compositing),
        ),
    }
    host.navigation_invalidate();
    Some(true)
}

pub(crate) fn key(
    host: &mut (impl NavigationHost + ?Sized),
    key: &str,
    (modified, backward, alt): (bool, bool, bool),
    now: u64,
) -> Option<bool> {
    if modified || alt {
        return None;
    }
    let state = host.navigation_state();
    if !path_alignment::available(state) {
        return None;
    }
    let profile = super::for_selection(state)?;
    if state.ui.property_focus == Some(OPACITY) && key == "Tab" {
        return focus_visible(host, if backward { EYE } else { DETAILS });
    }
    let button = profile.focus?;
    match (key, backward, button) {
        ("Enter" | " ", false, Button::Visibility) => access_action(host, EYE, false),
        ("Enter" | " ", false, Button::Compositing) => access_action(host, DETAILS, false),
        ("Tab", false, Button::Visibility) | ("Tab", true, Button::Compositing) => focus_visible(
            host,
            if profile.opacity_editable {
                TEXT
            } else if backward {
                EYE
            } else {
                DETAILS
            },
        ),
        ("Tab", true, Button::Visibility) | ("Tab", false, Button::Compositing) => {
            blur(host);
            let (w, h, _) = host.navigation_metrics();
            let (state, scene) = host.navigation_scene();
            let rect = host_canvas_geometry::property_panel_rect(state, w, h);
            commit::step_workspace_input(state, scene, rect, OPACITY, backward, now)?;
            host.navigation_invalidate();
            Some(true)
        }
        ("Escape", false, _) => {
            blur(host);
            Some(true)
        }
        _ => None,
    }
}

fn focus_visible(host: &mut (impl NavigationHost + ?Sized), id: u64) -> Option<bool> {
    access_action(host, id, true).filter(|handled| *handled)
}

pub(crate) fn blur(host: &mut (impl NavigationHost + ?Sized)) {
    if host
        .navigation_state()
        .editor_ui
        .path_appearance_focus
        .take()
        .is_some()
    {
        host.navigation_invalidate();
    }
}
