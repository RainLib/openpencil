//! The mixed Stroke section targets only selected rectangles that already
//! carry a stroke. Text and unstyled rectangles are not write targets.

use super::{
    mixed::{visit_existing_mut, Common},
    shape, shape_paint as paint, shape_style, PropertyPanel,
};
use crate::util::{format_panel_number, parse_hex_color};
use crate::widgets::{property_panel_sections::EditContext, PaintCx};
use crate::Rect;
use jian_ops_schema::{
    node::PenNode,
    style::{PenFill, PenStroke, StrokeAlign, StrokeCap, StrokeJoin, StrokeThickness},
};
use op_editor_core::{walkers::find_node, EditorState, PenNodeExt, PropertyFocus};
use std::collections::HashSet;

#[derive(Debug, PartialEq)]
enum StrokePaint {
    NoPaint,
    Solid(String, f32),
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum StrokeSection {
    #[default]
    Absent,
    Styled,
    Partial,
}

#[derive(Debug, Default)]
pub(super) struct MixedStroke {
    present: usize,
    has_unstyled: bool,
    locked: bool,
    per_side: bool,
    width: Common<f32>,
    paint: Common<StrokePaint>,
    align: Common<Option<StrokeAlign>>,
    join: Common<Option<StrokeJoin>>,
    cap: Common<Option<StrokeCap>>,
    dashed: Common<bool>,
}

impl MixedStroke {
    pub(super) fn add(&mut self, stroke: Option<&PenStroke>, editable: bool) {
        let Some(stroke) = stroke else {
            self.has_unstyled = true;
            return;
        };
        self.present += 1;
        self.locked |= !editable;
        match stroke.thickness {
            StrokeThickness::Uniform(width) => self.width.add(width),
            _ => self.per_side = true,
        }
        self.paint
            .add(match stroke.fill.as_deref().unwrap_or_default() {
                [] => StrokePaint::NoPaint,
                [PenFill::Solid(solid)] => {
                    StrokePaint::Solid(solid.color.clone(), solid.opacity.unwrap_or(1.0))
                }
                _ => StrokePaint::Other,
            });
        self.align.add(stroke.align.clone());
        self.join.add(stroke.join.clone());
        self.cap.add(stroke.cap.clone());
        self.dashed
            .add(stroke.dash_pattern.as_ref().is_some_and(|p| !p.is_empty()));
    }

    pub(super) fn section(&self) -> StrokeSection {
        match (self.present, self.has_unstyled) {
            (0, _) => StrokeSection::Absent,
            (_, true) => StrokeSection::Partial,
            _ => StrokeSection::Styled,
        }
    }

    pub(super) fn width_editable(&self) -> bool {
        self.present > 0 && !self.locked && !self.per_side
    }

    pub(super) fn width_draft(&self) -> String {
        self.width
            .value()
            .map(|x| x.to_string())
            .unwrap_or_default()
    }

    fn width_label(&self, panel: &PropertyPanel) -> String {
        if self.per_side {
            return shape_style::control_text(panel.locale, "Per side", "分边").to_owned();
        }
        self.width
            .value()
            .copied()
            .map_or_else(|| panel.labels.mixed.to_owned(), format_panel_number)
    }
}

/// The mixed profile has already validated the whole editable subset. Write
/// only its scalar thickness, including zero without dropping the style.
pub(super) fn commit_width(state: &mut EditorState, draft: &str) {
    let Ok(width) = draft.trim().parse::<f32>() else {
        return;
    };
    if !width.is_finite() || width < 0.0 {
        return;
    }
    let width = width.max(0.0);
    let edits: HashSet<String> = state
        .selection
        .set
        .iter()
        .filter_map(|id| {
            let PenNode::Rectangle(rect) = find_node(state.active_children(), id)? else {
                return None;
            };
            if let StrokeThickness::Uniform(old) = rect.container.stroke.as_ref()?.thickness {
                (old != width).then(|| id.as_str().to_owned())
            } else {
                None
            }
        })
        .collect();
    if edits.is_empty() {
        return;
    }
    let before = state.snapshot_for_history();
    visit_existing_mut(state.active_children_mut(), &mut |node| {
        if !edits.contains(node.id_str()) {
            return;
        }
        let PenNode::Rectangle(rect) = node else {
            unreachable!("staged rectangles only")
        };
        rect.container
            .stroke
            .as_mut()
            .expect("staged existing stroke")
            .thickness = StrokeThickness::Uniform(width);
    });
    state.history_push_past(before);
}

/// Shared paint/input geometry. The partial mixed section lacks the paint
/// controls in the reference, but still exposes thickness for styled targets.
pub(super) struct MixedStrokeLayout {
    panel: Rect,
    top: f32,
    section: StrokeSection,
}

impl MixedStrokeLayout {
    pub(super) fn new(panel: Rect, top: f32, section: StrokeSection) -> Self {
        Self {
            panel,
            top,
            section,
        }
    }

    pub(super) fn bottom(&self) -> f32 {
        self.top
            + match self.section {
                StrokeSection::Absent => 39.0,
                StrokeSection::Styled => 214.0,
                StrokeSection::Partial => 206.0,
            }
    }

    fn columns(&self, y: f32) -> [Rect; 2] {
        let row = shape::row(self.panel, y);
        // The measured stroke fields stop before the trailing action column.
        let width = (row.size.x - 28.0 - 6.0).max(0.0) * 0.5;
        [
            Rect::xywh(row.origin.x, y, width, row.size.y),
            Rect::xywh(row.origin.x + width + 6.0, y, width, row.size.y),
        ]
    }

    fn width_y(&self) -> f32 {
        self.top
            + if self.section == StrokeSection::Partial {
                75.0
            } else {
                83.0
            }
    }

    pub(super) fn width_rect(&self) -> Rect {
        self.columns(self.width_y())[1]
    }

    pub(super) fn paint(
        &self,
        cx: &mut PaintCx<'_>,
        panel: &PropertyPanel,
        stroke: &MixedStroke,
        edit: &EditContext<'_>,
    ) {
        let theme = &panel.theme;
        let local = |en, zh| shape_style::control_text(panel.locale, en, zh);
        paint::header_label(cx, theme, self.panel, self.top, panel.labels.stroke);
        paint::divider(cx, theme, self.panel, self.bottom());
        match self.section {
            StrokeSection::Absent => {
                paint::text(
                    cx,
                    shape::halves(self.panel, self.top + 7.0)[1],
                    local("None", "无"),
                    0.0,
                    11.0,
                    theme.muted_foreground,
                );
                return;
            }
            StrokeSection::Styled => self.paint_color(cx, panel, &stroke.paint),
            StrokeSection::Partial => paint::text(
                cx,
                shape::row(self.panel, self.top + 32.0),
                local("Mixed strokes", "混合描边"),
                0.0,
                11.0,
                theme.muted_foreground,
            ),
        }
        let default = local("Default", "默认");
        let mixed_summary = |display| {
            if self.section == StrokeSection::Partial {
                panel.labels.mixed
            } else {
                display
            }
        };
        let y = self.width_y();
        let align = match stroke.align.value() {
            Some(Some(StrokeAlign::Inside)) => local("Inside", "内部"),
            Some(Some(StrokeAlign::Center)) => local("Center", "居中"),
            Some(Some(StrokeAlign::Outside)) => local("Outside", "外部"),
            Some(None) => default,
            None => panel.labels.mixed,
        };
        summary(
            cx,
            panel,
            self.columns(y)[0],
            local("Position", "位置"),
            mixed_summary(align),
        );
        let field = self.width_rect();
        caption(cx, panel, field, local("Weight", "粗细"));
        let width = stroke.width_label(panel);
        if stroke.width_editable() {
            paint::compact_field(
                cx,
                theme,
                edit,
                PropertyFocus::StrokeWidth,
                field,
                "W",
                &width,
                24.0,
            );
        } else {
            paint::surface(cx, theme, field);
            paint::text(
                cx,
                field,
                &width,
                8.0,
                11.0,
                theme.muted_foreground.with_alpha(0.65),
            );
        }

        let join = match stroke.join.value() {
            Some(Some(StrokeJoin::Miter)) => local("Miter", "斜接"),
            Some(Some(StrokeJoin::Bevel)) => local("Bevel", "倒角"),
            Some(Some(StrokeJoin::Round)) => local("Round", "圆角"),
            Some(None) => default,
            None => panel.labels.mixed,
        };
        let cap = match stroke.cap.value() {
            Some(Some(StrokeCap::None)) => local("None", "无"),
            Some(Some(StrokeCap::Round)) => local("Round", "圆形"),
            Some(Some(StrokeCap::Square)) => local("Square", "方形"),
            Some(None) => default,
            None => panel.labels.mixed,
        };
        let [left, right] = self.columns(y + 46.0);
        summary(cx, panel, left, local("Join", "连接"), mixed_summary(join));
        summary(cx, panel, right, local("Cap", "端点"), mixed_summary(cap));
        let pattern = match stroke.dashed.value() {
            Some(true) => local("Dashed", "虚线"),
            Some(false) => local("Solid", "实线"),
            None => panel.labels.mixed,
        };
        summary(
            cx,
            panel,
            shape::row(self.panel, y + 92.0),
            local("Style", "样式"),
            pattern,
        );
    }

    fn paint_color(
        &self,
        cx: &mut PaintCx<'_>,
        panel: &PropertyPanel,
        colors: &Common<StrokePaint>,
    ) {
        let theme = &panel.theme;
        let local = |en, zh| shape_style::control_text(panel.locale, en, zh);
        let row = shape::row(self.panel, self.top + 37.0);
        let value = match colors.value() {
            Some(StrokePaint::Solid(hex, opacity)) => {
                let mut color_cell = row;
                color_cell.size.x = 90.0;
                let digits = hex
                    .strip_prefix('#')
                    .filter(|d| matches!(d.len(), 3 | 6 | 8));
                let swatch = digits.and_then(|_| parse_hex_color(hex));
                if let Some(color) = swatch {
                    cx.backend.fill_round_rect(
                        Rect::xywh(row.origin.x + 4.0, row.origin.y + 4.0, 16.0, 16.0),
                        4.0,
                        color,
                    );
                }
                paint::text(
                    cx,
                    color_cell,
                    digits.unwrap_or(hex),
                    if swatch.is_some() { 24.0 } else { 0.0 },
                    11.0,
                    theme.muted_foreground,
                );
                paint::text(
                    cx,
                    Rect::xywh(row.origin.x + 91.0, row.origin.y, 72.0, row.size.y),
                    &format!("{} %", format_panel_number(opacity * 100.0)),
                    0.0,
                    11.0,
                    theme.muted_foreground,
                );
                return;
            }
            Some(StrokePaint::NoPaint) => local("No stroke paint", "无描边填充"),
            Some(StrokePaint::Other) => local("See stroke paint per layer", "逐层查看描边填充"),
            None => panel.labels.mixed,
        };
        paint::text(cx, row, value, 0.0, 11.0, theme.muted_foreground);
    }
}

fn caption(cx: &mut PaintCx<'_>, panel: &PropertyPanel, mut rect: Rect, caption: &str) {
    rect.origin.y -= 16.0;
    rect.size.y = 12.0;
    paint::text(cx, rect, caption, 0.0, 10.0, panel.theme.muted_foreground);
}

fn summary(cx: &mut PaintCx<'_>, panel: &PropertyPanel, rect: Rect, title: &str, value: &str) {
    caption(cx, panel, rect, title);
    paint::text(cx, rect, value, 0.0, 11.0, panel.theme.muted_foreground);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::property_panel::mixed::{self, MixedFields};
    use op_editor_core::{Locale, NodeId};
    use serde_json::{json, Value};

    const SOURCE: &str =
        include_str!("../../../../../docs/testing/fixtures/editor-mixed-stroke.op");
    const A: &str = "studio-rect";
    const B: &str = "studio-outline-b";
    const PLAIN: &str = "studio-plain";
    const TEXT: &str = "studio-text";
    const OUTSIDE: &str = "studio-spare";
    const FIELD: PropertyFocus = PropertyFocus::StrokeWidth;

    fn fixture(modify: impl FnOnce(&mut Vec<Value>)) -> EditorState {
        let mut doc: Value = serde_json::from_str(SOURCE).unwrap();
        modify(
            doc["pages"][0]["children"][0]["children"]
                .as_array_mut()
                .unwrap(),
        );
        let mut state =
            EditorState::from_document(jian_ops_schema::load_str(&doc.to_string()).unwrap().value);
        state.editor_ui.home.hide();
        state.set_single_selection(NodeId::new(TEXT));
        for id in [A, B, PLAIN] {
            state.toggle_selection(NodeId::new(id));
        }
        state
    }

    fn value(state: &EditorState, id: &str) -> Value {
        serde_json::to_value(find_node(state.active_children(), &NodeId::new(id)).unwrap()).unwrap()
    }

    #[test]
    fn zero_is_undoable_and_keeps_style_of_only_existing_stroke_targets() {
        let mut state = fixture(|nodes| nodes[1]["stroke"]["dashPattern"] = json!([8, 4]));
        let doc = state.doc.clone();
        let selection = state.selection.clone();
        let fields = MixedFields::from_state(&state).unwrap();
        assert_eq!(fields.stroke.section(), StrokeSection::Partial);
        assert!(fields.editable(FIELD));
        assert!(fields.initial_draft(FIELD, Locale::EnUs).is_empty());
        let protected = [PLAIN, TEXT, OUTSIDE].map(|id| value(&state, id));
        let unchanged_blur = fields.initial_draft(FIELD, Locale::EnUs);
        mixed::commit(&mut state, FIELD, &unchanged_blur);
        mixed::commit(&mut state, FIELD, "-1");
        mixed::commit(&mut state, FIELD, "NaN");
        assert!(state.history.past.is_empty());
        let mut expected = [A, B].map(|id| value(&state, id));
        for node in &mut expected {
            node["stroke"]["thickness"] = json!(0.0);
        }
        mixed::commit(&mut state, FIELD, "0");
        assert_eq!([A, B].map(|id| value(&state, id)), expected);
        assert_eq!(
            [PLAIN, TEXT, OUTSIDE].map(|id| value(&state, id)),
            protected
        );
        assert_eq!(state.selection, selection);
        assert_eq!(state.history.past.len(), 1);
        mixed::commit(&mut state, FIELD, "0");
        assert_eq!(state.history.past.len(), 1);
        assert!(state.undo());
        assert_eq!(state.doc.pages, doc.pages);
        assert!(state.history.past.is_empty());
    }

    #[test]
    fn locked_or_per_side_targets_never_partially_edit() {
        let locked = fixture(|nodes| nodes[2]["locked"] = json!(true));
        let sided = fixture(|nodes| nodes[2]["stroke"]["thickness"] = json!([1, 2, 3, 4]));
        for mut state in [locked, sided] {
            let doc = state.doc.clone();
            let fields = MixedFields::from_state(&state).unwrap();
            assert!(!fields.editable(FIELD));
            assert!(fields.editable(PropertyFocus::FontSize));
            mixed::commit(&mut state, FIELD, "9");
            assert_eq!(state.doc.pages, doc.pages);
            assert!(state.history.past.is_empty());
        }
        let state = fixture(|nodes| nodes[3]["locked"] = json!(true));
        assert!(MixedFields::from_state(&state).unwrap().editable(FIELD));
    }
}
