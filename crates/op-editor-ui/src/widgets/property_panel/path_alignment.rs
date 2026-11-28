//! The measured horizontal Path subset, without changing the generic inspector.

use super::alignment::AlignmentSection;
use super::{alignment_input, PropertyPanel};
use crate::widgets::PaintCx;
use crate::{Rect, Theme};
use jian_ops_schema::node::{path::PathNode, PenNode};
use op_editor_core::{AlignAction, EditorState, PenNodeExt, PropertyTab};

pub(super) use alignment_input::available;

#[derive(Clone, Copy, Debug)]
pub(crate) struct PathAlignment {
    pub(crate) enabled: bool,
    pub(super) focus: Option<AlignAction>,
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
    let enabled = nested && state.is_editable(anchor) && alignment_input::mutation_allowed(state);
    let focus = if enabled {
        alignment_input::focused(state)
    } else {
        None
    };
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

pub(crate) fn section(
    panel: Rect,
    visible: crate::widgets::property_panel_layout::VisibleSections,
) -> Option<AlignmentSection> {
    visible.path_alignment?;
    Some(AlignmentSection::new(
        panel,
        super::path_context::section(panel, visible)?.bottom(),
    ))
}

pub(super) fn paint(cx: &mut PaintCx<'_>, panel: &PropertyPanel, section: AlignmentSection) {
    let profile = panel
        .path_alignment
        .expect("paired with a Path alignment section");
    let mut theme: Theme = panel.theme;
    super::shape_paint::style_theme(&mut theme);
    section.paint(cx, &theme, panel.locale, profile.enabled, profile.focus);
}

#[cfg(test)]
#[path = "path_alignment_tests.rs"]
mod tests;
