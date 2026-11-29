//! The ASCII Shader-only card uses the real object-sampling preset and the
//! same effect stack as the canvas. It has no pretend shader-fill variant.

use std::{cell::LazyCell, collections::BTreeMap};

use jian_ops_schema::{node::PenNode, PenDocument};
use op_editor_core::{
    editor_ui_state::{AssetCenterFocus as Focus, SceneTemplateCenterState},
    EditorState, NodeId,
};

use super::{goodies_shaders, SceneTemplateHit, SceneTemplatePanel};
use crate::layout_scene::SceneNode;
use crate::widgets::canvas_viewport_paint::paint_node;
use crate::widgets::PaintCx;
use crate::{Color, Point2D, Rect};

pub(super) const SAMPLE: usize = 1;
const WIDTH: f32 = 512.0;
const HEIGHT: f32 = 288.0;
const INSET: f32 = 4.0;
const GAP: f32 = 2.0;
const RADIUS: f32 = 6.0;
const EXAMPLE_HOVER: usize = 100_050;
const EFFECT_HOVER: usize = 100_051;

const ROWS: [(Focus, &'static str, usize); 2] = [
    (Focus::AsciiExample, "Use Shader Example", EXAMPLE_HOVER),
    (Focus::AsciiEffect, "Apply Shader Effect", EFFECT_HOVER),
];

pub(super) fn action_label(focus: Focus) -> Option<&'static str> {
    ROWS.iter().find(|row| row.0 == focus).map(|row| row.1)
}

pub(super) fn is_focus(focus: Focus) -> bool {
    focus == Focus::AsciiPreview || action_label(focus).is_some()
}

fn writable(state: &EditorState) -> bool {
    let phase = state.editor_ui.collab.phase;
    !phase.is_authenticated() && !phase.freezes_document()
}

pub(super) fn can_apply(state: &EditorState) -> bool {
    if let Some(scope) = &state.editor_ui.scene_template_center.shader_effect_scope {
        return scope.is_current(state);
    }
    let anchor = &state.selection.anchor;
    writable(state)
        && state.selection_count() == 1
        && state.selection.set.last() == Some(anchor)
        && state.is_editable(anchor)
        && matches!(
            goodies_shaders::unlocked_shader_target(state.active_children(), anchor),
            Some(PenNode::Frame(_) | PenNode::Text(_))
        )
}

pub(crate) fn apply(state: &mut EditorState) -> bool {
    if state
        .editor_ui
        .scene_template_center
        .shader_effect_scope
        .is_some()
    {
        return op_editor_core::inner_shadow::apply_shader_gallery_sample(
            state,
            op_editor_core::inner_shadow::ShaderSample::AsciiEchoShaderOnly,
        );
    }
    can_apply(state) && state.add_selected_shader_effect("shader_ascii")
}

pub(crate) fn insert(state: &mut EditorState, viewport: (f32, f32)) -> bool {
    if !writable(state) {
        return false;
    }
    let Some(center) = goodies_shaders::example_center(state, viewport) else {
        return false;
    };
    let Some(frame) = example(center - Point2D::new(WIDTH * 0.5, HEIGHT * 0.5)) else {
        return false;
    };
    let before = state.snapshot_for_history();
    let Some(ids) = state.insert_subtree_preserving_roots(vec![frame], &NodeId::NONE) else {
        return false;
    };
    state.set_single_selection(NodeId::new(ids[0].as_str()));
    state.history_push_past(before);
    true
}

fn example(origin: Point2D) -> Option<PenNode> {
    serde_json::from_value(serde_json::json!({
        "type": "frame", "id": "goodies-ascii", "name": "ASCII — Shader Example",
        "x": origin.x, "y": origin.y, "width": WIDTH, "height": HEIGHT,
        "layout": "none", "clipContent": true,
        "fill": [{"type": "solid", "color": "#232B46"}],
        "effects": [{"type": "shader", "preset": "ascii"}],
        "children": [
            {
                "type": "rectangle", "id": "goodies-ascii-band", "name": "Color band",
                "x": 272, "y": 0, "width": 240, "height": HEIGHT,
                "fill": [{"type": "solid", "color": "#369578"}]
            },
            {
                "type": "text", "id": "goodies-ascii-type", "name": "ASCII",
                "x": 36, "y": 35, "content": "ASCII", "fontFamily": "Inter",
                "fontSize": 140, "fontWeight": "700",
                "fill": [{"type": "solid", "color": "#FDF1BA"}]
            },
            {
                "type": "rectangle", "id": "goodies-ascii-rule", "name": "Rule",
                "x": 40, "y": 240, "width": 430, "height": 8,
                "fill": [{"type": "solid", "color": "#FDF1BA"}]
            }
        ],
    }))
    .ok()
}

fn preview_scene() -> Option<SceneNode> {
    let doc: PenDocument = serde_json::from_value(serde_json::json!({
        "version": "1.0", "children": [example(Point2D::ZERO)?],
    }))
    .ok()?;
    op_pen_loader::pen_document_to_layout_scene(&doc, &BTreeMap::new(), 0)
        .active_page()?
        .children
        .first()
        .cloned()
}

thread_local! {
    static PREVIEW: LazyCell<Option<SceneNode>> = LazyCell::new(preview_scene);
}

pub(super) fn thumbnail_size(panel_width: f32, available_width: f32) -> Point2D {
    // The reference's 760 and 1298 CSS px windows have 728 and 1266 px
    // dialogs. Keep this sample 16:9, interpolating between those sizes.
    let proportion = ((panel_width - 728.0) / (1266.0 - 728.0)).clamp(0.0, 1.0);
    let width = (154.203 + proportion * (277.5 - 154.203)).min(available_width);
    Point2D::new(width, width * HEIGHT / WIDTH)
}

pub(crate) fn revealed(center: &SceneTemplateCenterState) -> bool {
    is_focus(center.chrome_focus)
        || matches!(center.hover, Some(EXAMPLE_HOVER | EFFECT_HOVER))
        || center.hover
            == Some(goodies_shaders::preview_hover(
                goodies_shaders::ASCII,
                SAMPLE,
            ))
}

#[derive(Clone, Copy)]
pub(crate) struct Menu {
    pub(super) bounds: Rect,
    rows: [Option<(Focus, Rect, &'static str, usize)>; 2],
}

impl Menu {
    pub(crate) fn new(state: &EditorState, preview: Rect, panel_width: f32) -> Self {
        let row_h = if panel_width <= 728.0 { 16.0 } else { 20.0 };
        let enabled = [
            state
                .editor_ui
                .scene_template_center
                .shader_effect_scope
                .is_none()
                && writable(state),
            can_apply(state),
        ];
        let count = enabled.iter().filter(|&&on| on).count() as f32;
        let height = if count > 0.0 {
            INSET * 2.0 + row_h * count + GAP * (count - 1.0)
        } else {
            0.0
        };
        let bounds = Rect::xywh(
            preview.origin.x + INSET,
            preview.origin.y + preview.size.y - INSET - height,
            (preview.size.x - INSET * 2.0).max(0.0),
            height,
        );
        let mut y = bounds.origin.y + INSET;
        let rows = std::array::from_fn(|i| {
            let (focus, label, hover) = ROWS[i];
            if !enabled[i] || bounds.size.x < 98.0 || height + INSET * 2.0 > preview.size.y {
                return None;
            }
            let rect = Rect::xywh(
                bounds.origin.x + INSET,
                y,
                bounds.size.x - INSET * 2.0,
                row_h,
            );
            y += row_h + GAP;
            Some((focus, rect, label, hover))
        });
        Self { bounds, rows }
    }

    pub(crate) fn controls(self) -> impl Iterator<Item = (Focus, Rect)> {
        self.rows
            .into_iter()
            .flatten()
            .map(|(focus, rect, _, _)| (focus, rect))
    }

    pub(crate) fn hover(self, point: Point2D) -> Option<usize> {
        self.rows
            .into_iter()
            .flatten()
            .find(|(_, rect, _, _)| rect.contains(point))
            .map(|(_, _, _, hover)| hover)
    }

    pub(crate) fn row_hit(self, point: Point2D) -> Option<SceneTemplateHit> {
        let (focus, _) = self.controls().find(|(_, rect)| rect.contains(point))?;
        Some(match focus {
            Focus::AsciiExample => SceneTemplateHit::InsertAsciiExample,
            Focus::AsciiEffect => SceneTemplateHit::ApplyAsciiEffect,
            _ => return None,
        })
    }
}

pub(super) fn paint(
    view: &SceneTemplatePanel<'_>,
    cx: &mut PaintCx<'_>,
    preview: Rect,
    panel_width: f32,
) {
    cx.backend
        .fill_round_rect(preview, RADIUS, Color::rgb_u8(18, 19, 23));
    cx.backend.save();
    cx.backend.clip_round_rect(preview, RADIUS);
    PREVIEW.with(|sample| {
        if let Some(node) = sample.as_ref() {
            paint_node(cx, node, preview.origin, preview.size.x / WIDTH, preview);
        }
    });
    cx.backend.restore();
    let center = &view.state.editor_ui.scene_template_center;
    if center.chrome_focus == Focus::AsciiPreview {
        cx.backend
            .stroke_round_rect(preview, RADIUS, view.theme.ring, 1.0);
    }
    if !revealed(center) {
        return;
    }
    let menu = Menu::new(view.state, preview, panel_width);
    if menu.controls().next().is_none() {
        return;
    }
    cx.backend
        .fill_round_rect(menu.bounds, RADIUS, Color::BLACK.with_alpha(0.8));
    for (focus, rect, label, hover) in menu.rows.into_iter().flatten() {
        let focus_row = center.chrome_focus == focus;
        if focus_row || center.hover == Some(hover) || view.is_pressed(hover) {
            cx.backend.fill_round_rect(
                rect,
                RADIUS,
                Color::WHITE.with_alpha(if focus_row { 0.15 } else { 0.1 }),
            );
        }
        view.paint_text(
            cx,
            label,
            rect.origin + Point2D::new(6.0, rect.size.y * 0.5 + 3.8),
            if rect.size.y == 16.0 { 10.0 } else { 11.0 },
            Color::WHITE,
        );
    }
}

#[cfg(test)]
#[path = "goodies_shader_effect_tests.rs"]
mod tests;
