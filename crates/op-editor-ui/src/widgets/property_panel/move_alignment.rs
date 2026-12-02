//! Inspector placement for the measured Move multi-selection. Keep the
//! floating fallback for selections whose authored bounds are not equivalent.

use super::{alignment::AlignmentSection, alignment_input, shape, shape_paint, PropertyPanel};
use crate::layout_scene::LayoutScene;
use crate::widgets::property_panel_inputs::{HEADER_HEIGHT, TAB_HEIGHT};
use crate::widgets::property_panel_layout::VisibleSections;
use crate::widgets::PaintCx;
use crate::Rect;
use jian_ops_schema::node::{text::TextGrowth, PenNode};
use op_editor_core::{
    geometry::DocRect, AlignAction, EditorState, NodeId, PenNodeExt, PropertyTab, Tool,
};

const SECTION_TOP: f32 = 41.0;

pub(crate) fn supported(state: &EditorState) -> bool {
    let ui = &state.editor_ui;
    ui.effective_property_tab() == PropertyTab::Design
        && !ui.inspector_suppressed_by_chrome()
        && editable_move_roots(state)
}

fn editable_move_roots(state: &EditorState) -> bool {
    if state.tool != Tool::Select
        || state.selection_count() < 2
        || state.editor_ui.preserve_authored_geometry
        || !crate::widgets::editor_workspace::active(state)
        || !alignment_input::mutation_allowed(state)
    {
        return false;
    }
    state.selection.set.iter().all(|id| {
        state.active_children().iter().any(|node| {
            node.id_str() == id.as_str()
                && state.is_editable(id)
                && state.components.find_by_id(id).is_none()
                && plain_root(node)
        })
    })
}

fn plain_root(node: &PenNode) -> bool {
    let base = node.base();
    let positive = |v: f64| v.is_finite() && v > 0.0;
    let fixed_box =
        || node.width_px().is_some_and(positive) && node.height_px().is_some_and(positive);
    base.x.is_none_or(f64::is_finite)
        && base.y.is_none_or(f64::is_finite)
        && base.rotation.is_none_or(|v| v == 0.0)
        && base.flip_x != Some(true)
        && base.flip_y != Some(true)
        && node.children().is_none_or(|children| children.is_empty())
        && match node {
            PenNode::Rectangle(_) => fixed_box(),
            PenNode::Ellipse(n) => {
                fixed_box() && n.sweep_angle.is_none_or(|sweep| sweep.abs() == 360.0)
            }
            PenNode::Text(_) => intrinsic_text(node) || fixed_box(),
            _ => false,
        }
}

fn intrinsic_text(node: &PenNode) -> bool {
    matches!(node, PenNode::Text(text) if text.text_growth != Some(TextGrowth::FixedWidthHeight))
}

/// Use the real layout before moving automatic text. Keep the authored
/// fast path for the already verified fixed-box and single-Path cases.
pub(crate) fn uses_scene(state: &EditorState) -> bool {
    editable_move_roots(state)
        && state.active_children().iter().any(|node| {
            intrinsic_text(node)
                && state
                    .selection
                    .set
                    .iter()
                    .any(|id| id.as_str() == node.id_str())
        })
}

pub(super) fn scene_boxes(
    state: &EditorState,
    scene: &LayoutScene,
) -> Option<Vec<(NodeId, DocRect)>> {
    let page = scene.active_page()?;
    state
        .selection
        .set
        .iter()
        .map(|id| {
            let rect = page
                .children
                .iter()
                .find(|node| node.id == id.as_str())?
                .aggregate_bounds();
            Some((
                id.clone(),
                DocRect {
                    x: rect.origin.x.into(),
                    y: rect.origin.y.into(),
                    w: rect.size.x.into(),
                    h: rect.size.y.into(),
                },
            ))
        })
        .collect()
}

pub(crate) fn distribution_available(state: &EditorState) -> bool {
    state.selection_count() >= 3 && supported(state)
}

pub(super) fn section_top(panel: Rect) -> f32 {
    panel.origin.y + SECTION_TOP
}

pub(crate) fn aggregate_section(panel: Rect, visible: VisibleSections) -> Option<AlignmentSection> {
    (visible.move_alignment && visible.shape.is_none())
        .then(|| AlignmentSection::new(panel, section_top(panel)))
}

pub(crate) fn aggregate_body_y(panel: Rect, alignment: Option<AlignmentSection>) -> f32 {
    alignment.map_or(
        panel.origin.y + TAB_HEIGHT + HEADER_HEIGHT,
        AlignmentSection::bottom,
    )
}

pub(super) fn code_rect(panel: Rect) -> Rect {
    Rect::xywh(
        panel.origin.x + panel.size.x - 91.0,
        panel.origin.y + 8.0,
        46.0,
        shape::ROW,
    )
}

impl PropertyPanel {
    pub(super) fn aggregate_move_alignment(&self) -> bool {
        self.move_alignment && self.shape.is_none()
    }

    pub(super) fn paint_aggregate_start(
        &self,
        cx: &mut PaintCx<'_>,
        panel: Rect,
        y: f32,
        edit: &crate::widgets::property_panel_sections::EditContext<'_>,
    ) -> f32 {
        if let Some(section) = aggregate_section(panel, self.visible_sections()) {
            self.paint_move_alignment(cx, section);
            section.bottom()
        } else if self.primary_linear_editor
            && edit.focus == Some(op_editor_core::PropertyFocus::NodeName)
        {
            use crate::widgets::primary_gradient;
            primary_gradient::paint_field(
                cx,
                &self.theme,
                edit,
                op_editor_core::PropertyFocus::NodeName,
                primary_gradient::name_rect(panel, y),
                &self.snapshot.name,
                7.0,
                "",
            );
            y + HEADER_HEIGHT
        } else {
            crate::widgets::property_panel_sections::paint_node_header(
                cx,
                &self.theme,
                &self.snapshot,
                panel.origin.x,
                y,
                panel.size.x,
            )
        }
    }

    pub(super) fn paint_alignment_code_button(&self, cx: &mut PaintCx<'_>, panel: Rect) {
        if self.code_tab_available {
            shape_paint::button(
                cx,
                &self.theme,
                code_rect(panel),
                self.labels.tab_code,
                None,
            );
        }
    }

    pub(super) fn paint_move_alignment(&self, cx: &mut PaintCx<'_>, section: AlignmentSection) {
        section.paint_move(cx, &self.theme, self.locale, self.move_alignment_focus);
    }

    pub(super) fn alignment_section(
        &self,
        panel: Rect,
    ) -> Option<(AlignmentSection, bool, Option<AlignAction>)> {
        let visible = self.visible_sections();
        if self.move_alignment {
            let section = shape::ShapeLayout::new(panel, visible)
                .map(|layout| layout.alignment_section())
                .or_else(|| aggregate_section(panel, visible))?;
            return Some((section, true, self.move_alignment_focus));
        }
        let path = self.path_alignment?;
        Some((
            super::path_alignment::section(panel, visible)?,
            path.enabled,
            path.focus,
        ))
    }
}

#[cfg(test)]
#[path = "move_alignment_tests.rs"]
mod tests;
