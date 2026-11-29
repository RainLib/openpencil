//! The mixed Stroke section targets only selected rectangles that already
//! carry a stroke. Text and unstyled rectangles are not write targets.

use super::mixed_stroke_edges::Edge;
use super::{
    mixed::{visit_existing_mut, Common},
    shape, shape_paint as paint, shape_style, PropertyPanel,
};
use crate::util::{format_panel_number, parse_hex_color};
use crate::widgets::{property_panel_sections::EditContext, PaintCx};
use crate::Rect;
use jian_ops_schema::{
    node::PenNode,
    style::{
        PenFill, PenStroke, SolidFillBody, StrokeAlign, StrokeCap, StrokeJoin, StrokeThickness,
    },
};
use op_editor_core::{walkers::find_node, EditorState, PenNodeExt, PropertyFocus};
use std::collections::HashMap;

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
    MixedPaint,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct StrokeFields {
    section: StrokeSection,
    width: bool,
    paint: bool,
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
                [PenFill::Solid(solid)] if solid.blend_mode.is_none() => StrokePaint::Solid(
                    normalized_rgb(&solid.color).unwrap_or_else(|| solid.color.clone()),
                    solid.opacity.unwrap_or(1.0),
                ),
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
            _ if matches!(self.paint, Common::Mixed) => StrokeSection::MixedPaint,
            _ => StrokeSection::Styled,
        }
    }

    pub(super) fn layout_fields(&self) -> StrokeFields {
        StrokeFields {
            section: self.section(),
            width: self.width_editable(),
            paint: self.paint_editable(),
        }
    }

    pub(super) fn width_editable(&self) -> bool {
        self.present > 0 && !self.locked && !self.per_side
    }

    pub(super) fn edge_editable(&self) -> bool {
        self.width_editable()
    }

    pub(super) fn edge_value(&self, edge: Edge) -> Option<usize> {
        if self.section() == StrokeSection::Partial {
            return None;
        }
        // Explicit and inherited values are distinct. An unspecified value
        // can be authored deliberately, without assuming a renderer default.
        match edge {
            Edge::Join => self.join.value()?.as_ref().map(|v| match v {
                StrokeJoin::Miter => 0,
                StrokeJoin::Round => 1,
                StrokeJoin::Bevel => 2,
            }),
            Edge::Cap => self
                .cap
                .value()?
                .as_ref()
                .map(super::mixed_stroke_edges::cap_index),
            _ => None,
        }
    }

    pub(super) fn edge_unspecified(&self, edge: Edge) -> bool {
        self.section() != StrokeSection::Partial
            && match edge {
                Edge::Join => self.join.value().is_some_and(Option::is_none),
                Edge::Cap => self.cap.value().is_some_and(Option::is_none),
                _ => false,
            }
    }

    pub(super) fn width_draft(&self) -> String {
        self.width
            .value()
            .map(|x| x.to_string())
            .unwrap_or_default()
    }

    pub(super) fn paint_editable(&self) -> bool {
        self.section() == StrokeSection::Styled
            && !self.locked
            && !self.per_side
            && matches!(self.paint.value(), Some(StrokePaint::Solid(hex, opacity))
                if is_rgb(hex) && (0.0..=1.0).contains(opacity))
    }

    pub(super) fn paint_draft(&self, field: PropertyFocus) -> String {
        if !self.paint_editable() {
            return String::new();
        }
        let Some(StrokePaint::Solid(hex, opacity)) = self.paint.value() else {
            return String::new();
        };
        match field {
            PropertyFocus::StrokeHex => hex.clone(),
            PropertyFocus::StrokeOpacity => {
                let concise = format_panel_number(*opacity * 100.0);
                if percent(&concise) == Some(*opacity) {
                    concise
                } else {
                    (f64::from(*opacity) * 100.0).to_string()
                }
            }
            _ => String::new(),
        }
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

fn is_rgb(value: &str) -> bool {
    let digits = value.strip_prefix('#').unwrap_or(value);
    digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit())
}

fn normalized_rgb(value: &str) -> Option<String> {
    let value = value.trim();
    is_rgb(value).then(|| format!("#{}", value.trim_start_matches('#').to_ascii_uppercase()))
}

fn percent(value: &str) -> Option<f32> {
    let value = value.trim().parse::<f64>().ok()?;
    (0.0..=100.0)
        .contains(&value)
        .then_some((value / 100.0) as f32)
}

pub(super) fn is_paint_field(field: PropertyFocus) -> bool {
    matches!(
        field,
        PropertyFocus::StrokeHex | PropertyFocus::StrokeOpacity
    )
}

fn solid_paint_mut(stroke: &mut PenStroke) -> Option<&mut SolidFillBody> {
    match stroke.fill.as_deref_mut()? {
        [PenFill::Solid(solid)] => Some(solid),
        _ => None,
    }
}

/// The mixed profile already checked that all targets carry matching single
/// solid paints. Stage only the requested paint channel, never layer opacity.
pub(super) fn commit_paint(state: &mut EditorState, field: PropertyFocus, draft: &str) {
    match field {
        PropertyFocus::StrokeHex => {
            let Some(hex) = normalized_rgb(draft) else {
                return;
            };
            edit_strokes(state, |stroke| {
                let Some(solid) = solid_paint_mut(stroke) else {
                    return false;
                };
                if normalized_rgb(&solid.color).as_deref() == Some(hex.as_str()) {
                    return false;
                }
                solid.color.clone_from(&hex);
                true
            });
        }
        PropertyFocus::StrokeOpacity => {
            let Some(opacity) = percent(draft) else {
                return;
            };
            edit_strokes(state, |stroke| {
                let Some(solid) = solid_paint_mut(stroke) else {
                    return false;
                };
                if solid.opacity.unwrap_or(1.0) == opacity {
                    return false;
                }
                solid.opacity = Some(opacity);
                true
            });
        }
        _ => unreachable!("mixed stroke paint fields only"),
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
    edit_strokes(state, |stroke| {
        let StrokeThickness::Uniform(old) = stroke.thickness else {
            return false;
        };
        if old == width {
            return false;
        }
        stroke.thickness = StrokeThickness::Uniform(width);
        true
    });
}

pub(super) fn edit_strokes(state: &mut EditorState, edit: impl Fn(&mut PenStroke) -> bool) {
    let mut edits: HashMap<String, PenStroke> = state
        .selection
        .set
        .iter()
        .filter_map(|id| {
            let PenNode::Rectangle(rect) = find_node(state.active_children(), id)? else {
                return None;
            };
            let mut stroke = rect.container.stroke.clone()?;
            edit(&mut stroke).then(|| (id.as_str().to_owned(), stroke))
        })
        .collect();
    if edits.is_empty() {
        return;
    }
    let before = state.snapshot_for_history();
    visit_existing_mut(state.active_children_mut(), &mut |node| {
        let Some(stroke) = edits.remove(node.id_str()) else {
            return;
        };
        let PenNode::Rectangle(rect) = node else {
            unreachable!("staged rectangles only")
        };
        rect.container.stroke = Some(stroke);
    });
    state.history_push_past(before);
}

/// Shared paint/input geometry. The partial mixed section lacks the paint
/// controls in the reference, but still exposes thickness for styled targets.
pub(super) struct MixedStrokeLayout {
    panel: Rect,
    top: f32,
    fields: StrokeFields,
}

impl MixedStrokeLayout {
    pub(super) fn new(panel: Rect, top: f32, fields: StrokeFields) -> Self {
        Self { panel, top, fields }
    }

    pub(super) fn bottom(&self) -> f32 {
        self.top
            + match self.fields.section {
                StrokeSection::Absent => 39.0,
                StrokeSection::Styled => 214.0,
                StrokeSection::Partial | StrokeSection::MixedPaint => 206.0,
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
            + if matches!(
                self.fields.section,
                StrokeSection::Partial | StrokeSection::MixedPaint
            ) {
                75.0
            } else {
                83.0
            }
    }

    fn width_rect(&self) -> Rect {
        self.columns(self.width_y())[1]
    }

    pub(super) fn edge_rects(&self) -> Option<[(Edge, Rect); 2]> {
        let [join, cap] = self.columns(self.width_y() + 46.0);
        (self.fields.section != StrokeSection::Absent)
            .then_some([(Edge::Join, join), (Edge::Cap, cap)])
    }

    fn paint_rects(&self) -> [Rect; 2] {
        let row = shape::row(self.panel, self.top + 37.0);
        [
            Rect::xywh(row.origin.x, row.origin.y, 90.0, row.size.y),
            Rect::xywh(row.origin.x + 91.0, row.origin.y, 48.0, row.size.y),
        ]
    }

    pub(super) fn push_inputs(&self, out: &mut Vec<(PropertyFocus, Rect)>) {
        if self.fields.paint {
            let [hex, opacity] = self.paint_rects();
            out.extend([
                (PropertyFocus::StrokeHex, hex),
                (PropertyFocus::StrokeOpacity, opacity),
            ]);
        }
        if self.fields.width {
            out.push((PropertyFocus::StrokeWidth, self.width_rect()));
        }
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
        match self.fields.section {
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
            StrokeSection::Styled => self.paint_color(cx, panel, &stroke.paint, edit),
            StrokeSection::Partial | StrokeSection::MixedPaint => paint::text(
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
            if self.fields.section == StrokeSection::Partial {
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

        for (edge, rect) in self.edge_rects().into_iter().flatten() {
            caption(
                cx,
                panel,
                rect,
                super::mixed_stroke_edges::label(panel, edge),
            );
            super::mixed_stroke_edges::paint_trigger(cx, panel, edge, rect);
        }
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
        edit: &EditContext<'_>,
    ) {
        let theme = &panel.theme;
        let local = |en, zh| shape_style::control_text(panel.locale, en, zh);
        let row = shape::row(self.panel, self.top + 37.0);
        let value = match colors.value() {
            Some(StrokePaint::Solid(hex, opacity)) => {
                let [color_cell, opacity_cell] = self.paint_rects();
                let digits = hex
                    .strip_prefix('#')
                    .filter(|d| matches!(d.len(), 3 | 6 | 8));
                let swatch = digits.and_then(|_| parse_hex_color(hex));
                let display_color = digits.unwrap_or(hex);
                let display_opacity = format_panel_number(opacity * 100.0);
                let color_pad = if swatch.is_some() { 24.0 } else { 0.0 };
                if self.fields.paint {
                    let group = Rect::xywh(
                        color_cell.origin.x,
                        color_cell.origin.y,
                        color_cell.size.x + 1.0 + opacity_cell.size.x,
                        color_cell.size.y,
                    );
                    paint::surface(cx, theme, group);
                    cx.backend.fill_rect(
                        Rect::xywh(
                            opacity_cell.origin.x - 1.0,
                            group.origin.y,
                            1.0,
                            group.size.y,
                        ),
                        theme.border,
                    );
                    if edit.focus.is_some_and(is_paint_field) {
                        cx.backend.stroke_round_rect(group, 6.0, theme.primary, 1.0);
                    }
                    paint::field_value(
                        cx,
                        theme,
                        edit,
                        PropertyFocus::StrokeHex,
                        color_cell,
                        display_color,
                        color_pad,
                    );
                    let mut numeric = opacity_cell;
                    numeric.size.x -= 14.0;
                    paint::field_value(
                        cx,
                        theme,
                        edit,
                        PropertyFocus::StrokeOpacity,
                        numeric,
                        &display_opacity,
                        7.0,
                    );
                    paint::text(
                        cx,
                        Rect::xywh(
                            numeric.origin.x + numeric.size.x,
                            opacity_cell.origin.y,
                            14.0,
                            opacity_cell.size.y,
                        ),
                        "%",
                        0.0,
                        11.0,
                        theme.muted_foreground,
                    );
                } else {
                    paint::text(
                        cx,
                        color_cell,
                        display_color,
                        color_pad,
                        11.0,
                        theme.muted_foreground,
                    );
                    paint::text(
                        cx,
                        opacity_cell,
                        &format!("{display_opacity} %"),
                        0.0,
                        11.0,
                        theme.muted_foreground,
                    );
                }
                if let Some(color) = swatch {
                    cx.backend.fill_round_rect(
                        Rect::xywh(row.origin.x + 4.0, row.origin.y + 4.0, 16.0, 16.0),
                        4.0,
                        color,
                    );
                }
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

    const HEX: PropertyFocus = PropertyFocus::StrokeHex;
    const OPACITY: PropertyFocus = PropertyFocus::StrokeOpacity;

    #[test]
    fn matching_paint_edits_only_the_requested_channel_and_keeps_zero_style() {
        let mut state = fixture(|nodes| nodes[1]["stroke"]["thickness"] = json!(0.0));
        state.toggle_selection(NodeId::new(PLAIN));
        let doc = state.doc.clone();
        let protected = [PLAIN, TEXT, OUTSIDE].map(|id| value(&state, id));
        let selection = state.selection.clone();
        let fields = MixedFields::from_state(&state).unwrap();
        assert_eq!(fields.initial_draft(HEX, Locale::EnUs), "#000000");
        assert_eq!(fields.initial_draft(OPACITY, Locale::EnUs), "100");
        for (focus, draft) in [
            (HEX, "GG1234"),
            (HEX, "11"),
            (OPACITY, "NaN"),
            (OPACITY, "101"),
        ] {
            mixed::commit(&mut state, focus, draft);
        }
        assert!(state.history.past.is_empty());
        let old = [A, B].map(|id| value(&state, id));
        let mut color = old.clone();
        for node in &mut color {
            node["stroke"]["fill"][0]["color"] = json!("#B53B6A");
        }
        mixed::commit(&mut state, HEX, "b53b6a");
        assert_eq!([A, B].map(|id| value(&state, id)), color);
        assert_eq!(state.history.past.len(), 1);
        let mut faded = color.clone();
        for node in &mut faded {
            node["stroke"]["fill"][0]["opacity"] = json!(f64::from(0.405_f32));
        }
        mixed::commit(&mut state, OPACITY, "40.5");
        assert_eq!([A, B].map(|id| value(&state, id)), faded);
        assert_eq!(
            [PLAIN, TEXT, OUTSIDE].map(|id| value(&state, id)),
            protected
        );
        assert_eq!(state.selection, selection);
        assert_eq!(state.history.past.len(), 2);
        assert!(state.undo());
        assert_eq!([A, B].map(|id| value(&state, id)), color);
        assert!(state.undo());
        assert_eq!(state.doc.pages, doc.pages);
    }

    #[test]
    fn unavailable_paint_never_retargets_a_partly_supported_batch() {
        let cases = [
            fixture(|_| {}),
            fixture(|nodes| nodes[2]["stroke"]["fill"][0]["color"] = json!("#197252")),
            fixture(|nodes| nodes[2]["stroke"]["fill"][0]["opacity"] = json!(0.47)),
            fixture(|nodes| nodes[2]["locked"] = json!(true)),
            fixture(|nodes| {
                for node in &mut nodes[1..3] {
                    node["stroke"]["fill"][0]["color"] = json!("$brand");
                }
            }),
            fixture(|nodes| {
                let fills = nodes[2]["stroke"]["fill"].as_array_mut().unwrap();
                fills.push(json!({"type":"solid","color":"#445566"}));
            }),
        ];
        for (i, mut state) in cases.into_iter().enumerate() {
            if i > 0 {
                state.toggle_selection(NodeId::new(PLAIN));
            }
            let doc = state.doc.clone();
            let fields = MixedFields::from_state(&state).unwrap();
            assert!(!fields.editable(HEX) && !fields.editable(OPACITY));
            if i == 1 || i == 2 {
                assert_eq!(fields.stroke.section(), StrokeSection::MixedPaint);
                assert!(fields.editable(PropertyFocus::StrokeWidth));
            }
            mixed::commit(&mut state, HEX, "B53B6A");
            mixed::commit(&mut state, OPACITY, "60");
            assert_eq!(state.doc.pages, doc.pages);
            assert!(state.history.past.is_empty());
        }
    }

    #[test]
    fn opacity_focus_and_blur_round_trip_fractional_authored_values() {
        let mut state = fixture(|nodes| {
            for node in &mut nodes[1..3] {
                node["stroke"]["fill"][0]["opacity"] = json!(0.34781337);
            }
        });
        state.toggle_selection(NodeId::new(PLAIN));
        let doc = state.doc.clone();
        let fields = MixedFields::from_state(&state).unwrap();
        let draft = fields.initial_draft(OPACITY, Locale::EnUs);
        mixed::commit(&mut state, OPACITY, &draft);
        assert!(state.history.past.is_empty());
        assert_eq!(state.doc.pages, doc.pages);
    }
}
