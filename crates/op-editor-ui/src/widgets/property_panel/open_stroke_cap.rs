//! The single open-segment Stroke row, shared by paint and layout walkers.

use super::{mixed_stroke_edges as edges, shape_paint as paint, PropertyPanel};
use crate::layout_scene::LayoutScene;
use crate::widgets::{
    property_panel_inputs::{INPUT_HEIGHT, PAD_X},
    PaintCx,
};
use crate::{Color, Point2D, Rect};
use jian_ops_schema::node::PenNode;
use op_editor_core::{
    editor_ui_state::mixed_stroke_edges::OpenStrokeCapLayout, EditorState, PaddingEditMode,
    PropertyTab,
};

const WIDTH_TO_CAP: f32 = 46.0;
const HEIGHT: f32 = 24.0;
const LABEL_OFFSET: f32 = 16.0;
const LABEL_HEIGHT: f32 = 12.0;
const COLUMN_GAP: f32 = 6.0;
const TRAILING_RAIL: f32 = 26.0;
pub(super) const ICON_SIZE: f32 = 24.0;

pub(crate) struct OpenCapRow {
    pub trigger: Rect,
    label: Rect,
}

impl OpenCapRow {
    pub(crate) const EXTRA_BODY: f32 = WIDTH_TO_CAP + HEIGHT - INPUT_HEIGHT;

    /// The measured Cap column starts one row step below the Width control.
    /// The left column has no control in this supported subset.
    pub(crate) fn new(panel: Rect, width_top: f32) -> Self {
        let right = panel.origin.x + panel.size.x - PAD_X - TRAILING_RAIL;
        let width = ((panel.size.x - 2.0 * PAD_X - TRAILING_RAIL - COLUMN_GAP) * 0.5).max(0.0);
        let x = right - width;
        let y = width_top + WIDTH_TO_CAP;
        Self {
            trigger: Rect::xywh(x, y, width, HEIGHT),
            label: Rect::xywh(x, y - LABEL_OFFSET, width, LABEL_HEIGHT),
        }
    }

    pub(super) fn paint(self, cx: &mut PaintCx<'_>, panel: &PropertyPanel) {
        paint::text(
            cx,
            self.label,
            edges::label(panel, edges::Edge::Cap),
            0.0,
            10.0,
            panel.theme.muted_foreground,
        );
        edges::paint_trigger(cx, panel, edges::Edge::Cap, self.trigger);
    }
}

pub(super) fn paint_icon(cx: &mut PaintCx<'_>, index: usize, origin: Point2D, color: Color) {
    // The circle marks the unextended endpoint, surrounded by the actual
    // butt, rounded or square edge. The two rails continue into the stroke.
    let path = match index {
        0 => "M23 7H5V10 M5 14V17H23 M7 12H23 M7 12a2 2 0 1 0 -4 0a2 2 0 1 0 4 0",
        1 => "M23 7H6a5 5 0 0 0 0 10H23 M8 12H23 M8 12a2 2 0 1 0 -4 0a2 2 0 1 0 4 0",
        2 => "M23 7H1V17H23 M8 12H23 M8 12a2 2 0 1 0 -4 0a2 2 0 1 0 4 0",
        _ => return,
    };
    cx.backend
        .stroke_svg_path(path, origin, ICON_SIZE, color, 1.0);
}

fn professional(state: &EditorState) -> bool {
    crate::widgets::editor_workspace::active(state) && !state.editor_ui.preserve_authored_geometry
}

fn resolved_support(node: &PenNode, scene: &LayoutScene) -> bool {
    scene.active_page().is_some_and(|page| {
        op_pen_loader::CanvasStrokeGeometry::editable_open_segment_stroke(node, page).is_some()
    })
}

pub(super) fn sync_layout(state: &mut EditorState, scene: &LayoutScene, scene_rebuilt: bool) {
    if state.selection_count() != 1 || !professional(state) {
        state.editor_ui.open_stroke_cap_layout = None;
        return;
    }
    if !scene_rebuilt
        && state
            .editor_ui
            .open_stroke_cap_layout
            .as_ref()
            .and_then(|layout| layout.for_selection(state))
            .is_some()
    {
        return;
    }
    let supported = state
        .selected_node()
        .is_some_and(|node| resolved_support(node, scene));
    state.editor_ui.open_stroke_cap_layout = Some(OpenStrokeCapLayout::new(state, supported));
}

pub(super) fn attach(
    panel: &mut PropertyPanel,
    state: &EditorState,
    node: &PenNode,
    scene: Option<&LayoutScene>,
) {
    if panel.tab != PropertyTab::Design
        || panel.stroke_edit_mode != PaddingEditMode::Single
        || !professional(state)
    {
        return;
    }
    let stroke = match node {
        PenNode::Line(line) => line.stroke.as_ref(),
        PenNode::Path(path) => path.stroke.as_ref(),
        _ => None,
    };
    let Some(stroke) = stroke else { return };
    let supported = match scene {
        Some(scene) => resolved_support(node, scene),
        None => {
            state
                .editor_ui
                .open_stroke_cap_layout
                .as_ref()
                .and_then(|layout| layout.for_selection(state))
                == Some(true)
        }
    };
    if !supported {
        return;
    }
    panel.open_stroke_cap = Some(
        stroke
            .cap
            .as_ref()
            .map_or(edges::CurrentValue::Unset, |value| {
                edges::CurrentValue::Explicit(edges::cap_index(value))
            }),
    );
    panel.stroke_edges_enabled =
        state.is_editable(&state.selection.anchor) && edges::allowed(state);
    if panel.stroke_edges_enabled {
        panel.stroke_edge_focus =
            edges::current_focus(state).filter(|(edge, _)| *edge == edges::Edge::Cap);
    }
}

#[cfg(test)]
#[path = "open_stroke_cap_tests.rs"]
mod tests;
