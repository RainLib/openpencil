//! The measured horizontal Path subset, without changing the generic inspector.

use super::alignment::{self, AlignmentSection, ACTIONS};
use super::{shape, PropertyPanel, PropertyPanelAction};
use crate::widgets::{editor_navigation_host::NavigationHost, host_canvas_geometry, PaintCx};
use crate::{Rect, Theme};
use accesskit::{Action, Node, NodeId, Role, TreeUpdate};
use jian_ops_schema::node::{path::PathNode, PenNode};
use op_editor_core::{AlignAction, EditorState, PenNodeExt, PropertyTab};

const FIRST: u64 = 2030;

#[derive(Clone, Copy, Debug)]
pub(crate) struct PathAlignment {
    pub(crate) enabled: bool,
    focus: Option<AlignAction>,
}

pub(super) fn for_selection(state: &EditorState) -> Option<PathAlignment> {
    let ui = &state.editor_ui;
    let anchor = &state.selection.anchor;
    if state.selection_count() != 1
        || !anchor.is_real()
        || !crate::widgets::editor_workspace::active(state)
        || ui.preserve_authored_geometry
        || ui.effective_property_tab() != PropertyTab::Design
    {
        return None;
    }
    let node = state.selected_node()?;
    let PenNode::Path(path) = node else {
        return None;
    };
    if !horizontal(path) || !fixed_box(node, true) || state.components.find_by_id(anchor).is_some()
    {
        return None;
    }
    let children = state.active_children();
    let nested = match op_editor_core::walkers::find_parent_and_index(children, anchor)?.0 {
        None => false,
        Some(parent) => {
            let frame = op_editor_core::walkers::find_node(children, &parent)?;
            if !matches!(frame, PenNode::Frame(_)) || !fixed_box(frame, false) {
                return None;
            }
            !frame.is_auto_layout_container()
        }
    };
    let action = PropertyPanelAction::Shape(shape::ShapeAction::Align(AlignAction::Left));
    let enabled = nested
        && state.is_editable(anchor)
        && ui
            .collab
            .gate(
                crate::widgets::property_panel_collab::collab_gate_action(&action),
                op_editor_core::CollabEditSource::User,
            )
            .is_ok();
    let focus = ui
        .path_alignment_focus
        .as_ref()
        .and_then(|(target, action)| {
            (enabled && target == anchor && focus_available(state)).then_some(*action)
        });
    Some(PathAlignment { enabled, focus })
}

fn fixed_box(node: &PenNode, allow_flat: bool) -> bool {
    let base = node.base();
    let valid_extent = |v: f64| v.is_finite() && v > 0.0;
    base.rotation.is_none_or(|angle| angle == 0.0)
        && base.flip_x != Some(true)
        && base.flip_y != Some(true)
        && node.width_px().is_some_and(valid_extent)
        // The Pen tool writes a real zero height for an exactly horizontal
        // path. Its width is still sufficient for the existing align command.
        && node.height_px().is_some_and(|height| valid_extent(height) || (allow_flat && height == 0.0))
}

fn horizontal(path: &PathNode) -> bool {
    if path.closed == Some(true) || path.icon_id.is_some() {
        return false;
    }
    if let Some(d) = path.d.as_deref() {
        return op_editor_core::svg_path_single_segment(d).is_some_and(|[a, b]| a.y == b.y);
    }
    let Some([a, b]) = path.anchors.as_deref() else {
        return false;
    };
    a.x.is_finite()
        && b.x.is_finite()
        && a.y.is_finite()
        && a.x != b.x
        && a.y == b.y
        && a.handle_in.is_none()
        && a.handle_out.is_none()
        && b.handle_in.is_none()
        && b.handle_out.is_none()
}

fn available(state: &EditorState) -> bool {
    let ui = &state.editor_ui;
    crate::widgets::editor_navigation::search_available(state)
        && ui.editor_navigation.view.is_none()
        && !ui.file_menu_open
        && !ui.effect_add_picker_open
        && !ui.interaction_menu_open
        && !ui.compositing_picker.open
        && !ui.image_fill_popover_open
        && !crate::widgets::editor_menus::shape_open(state)
        && !crate::widgets::editor_menus::layer_open(state)
        && ui.mixed_stroke_edge.is_none()
        && state.property_panel_visible()
}

fn focus_available(state: &EditorState) -> bool {
    available(state) && state.ui.property_focus.is_none() && !state.chat.focused
}

pub(crate) fn section(
    panel: Rect,
    visible: crate::widgets::property_panel_layout::VisibleSections,
) -> Option<AlignmentSection> {
    use crate::widgets::property_panel_inputs as inputs;
    visible.path_alignment?;
    let y = panel.origin.y
        + inputs::TAB_HEIGHT
        + inputs::HEADER_HEIGHT
        + if visible.create_component {
            inputs::create_component_block_height(visible.component_button)
        } else {
            0.0
        }
        + visible.variant_rows.height();
    Some(AlignmentSection::new(panel, y))
}

pub(super) fn paint(cx: &mut PaintCx<'_>, panel: &PropertyPanel, section: AlignmentSection) {
    let profile = panel
        .path_alignment
        .expect("paired with a Path alignment section");
    let mut theme: Theme = panel.theme;
    super::shape_paint::style_theme(&mut theme);
    section.paint(cx, &theme, panel.locale, profile.enabled, profile.focus);
}

pub(super) fn remember_focus(state: &mut EditorState, action: AlignAction) {
    if for_selection(state).is_some_and(|p| p.enabled) && focus_available(state) {
        state.editor_ui.path_alignment_focus = Some((state.selection.anchor.clone(), action));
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
    section(panel.scrolled_rect(logical), panel.visible_sections())
        .into_iter()
        .flat_map(move |s| {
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
    let Some(profile) = panel.path_alignment else {
        return;
    };
    let mut children = Vec::with_capacity(ACTIONS.len());
    for (i, cell) in visible_cells(panel, physical) {
        let id = NodeId(FIRST + i as u64);
        let mut button = Node::new(Role::Button);
        button.set_label(alignment::label(panel.locale, i));
        button.set_bounds(accesskit::Rect::new(
            cell.origin.x.into(),
            cell.origin.y.into(),
            (cell.origin.x + cell.size.x).into(),
            (cell.origin.y + cell.size.y).into(),
        ));
        if profile.enabled {
            button.add_action(Action::Focus);
            button.add_action(Action::Click);
            if profile.focus == Some(ACTIONS[i]) {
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
        shape::apply(
            host.navigation_state(),
            shape::ShapeAction::Align(ACTIONS[i]),
        );
    }
    host.navigation_invalidate();
    Some(true)
}

fn access_enabled(host: &(impl NavigationHost + ?Sized), i: usize) -> bool {
    let (state, scene) = host.navigation_cached_scene();
    if !available(state) {
        return false;
    }
    let (w, h, _) = host.navigation_metrics();
    let physical = host_canvas_geometry::property_panel_rect(state, w, h);
    PropertyPanel::for_selection_with_scene(state, scene).is_some_and(|panel| {
        panel.path_alignment.is_some_and(|p| p.enabled)
            && visible_cells(&panel, physical).any(|(cell, _)| cell == i)
    })
}

pub(crate) fn key(
    host: &mut (impl NavigationHost + ?Sized),
    key: &str,
    mods: (bool, bool, bool),
) -> Option<bool> {
    host.navigation_state()
        .editor_ui
        .path_alignment_focus
        .as_ref()?;
    let action = for_selection(host.navigation_state())?.focus?;
    if matches!(key, "Tab" | "Escape") {
        blur(host);
        return None;
    }
    if mods != (false, false, false) || !matches!(key, "Enter" | " ") {
        return None;
    }
    let i = ACTIONS.iter().position(|a| *a == action)?;
    access_action(host, FIRST + i as u64, false)
}

pub(crate) fn blur(host: &mut (impl NavigationHost + ?Sized)) {
    if host
        .navigation_state()
        .editor_ui
        .path_alignment_focus
        .take()
        .is_some()
    {
        host.navigation_invalidate();
    }
}

#[cfg(test)]
#[path = "path_alignment_tests.rs"]
mod tests;
