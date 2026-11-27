//! In a Text + Rectangle selection, typography belongs to the selected
//! text nodes, not the anchor or the bounding box.

use super::{
    mixed::{visit_existing_mut, Common},
    shape, shape_paint as paint, shape_style, workspace_text_fields as text, FontWeightChoice,
    PropertyPanel,
};
use crate::util::format_panel_number;
use crate::widgets::property_panel_sections::EditContext;
use crate::widgets::{property_panel_typography::display_font_family, PaintCx};
use crate::Rect;
use jian_ops_schema::node::{PenNode, TextNode};
use op_editor_core::{walkers::find_node, EditorState, Locale, PenNodeExt, PropertyFocus as F};
use std::collections::HashMap;

#[derive(Debug, Default)]
pub(super) struct MixedTypography {
    size: Common<Option<f64>>,
    leading: Common<Option<f64>>,
    family: Common<String>,
    weight: Common<u16>,
    spacing: Common<f32>,
    count: usize,
    any_locked_text: bool,
    any_bound_size: bool,
}

impl MixedTypography {
    pub(super) fn add(&mut self, node: &PenNode, t: &TextNode, editable: bool) {
        let summary =
            crate::widgets::property_panel_snapshot::text_summary_of(node).expect("text subset");
        let font_size = text::font_px(t);
        self.count += 1;
        self.any_locked_text |= !editable;
        self.any_bound_size |= font_size.is_none();
        self.size.add(font_size);
        self.leading.add(t.line_height);
        self.family
            .add(display_font_family(&summary.font_family).to_owned());
        self.weight.add(summary.font_weight);
        self.spacing.add(summary.letter_spacing);
    }

    pub(super) fn editable(&self, field: F) -> bool {
        self.count > 0
            && !self.any_locked_text
            && match field {
                F::FontSize => !self.any_bound_size,
                F::LineHeight => true,
                _ => false,
            }
    }

    pub(super) fn uniform_size(&self) -> Option<f64> {
        self.size.value().copied().flatten()
    }

    pub(super) fn draft(&self, field: F, locale: Locale) -> String {
        match field {
            F::FontSize => self
                .uniform_size()
                .map(|v| v.to_string())
                .unwrap_or_default(),
            F::LineHeight => self.leading.value().map_or_else(
                || shape_style::control_text(locale, "Mixed", "混合").to_owned(),
                |r| text::line_height_draft(*r, locale),
            ),
            _ => unreachable!("not a mixed typography input"),
        }
    }

    fn display(&self, field: F, panel: &PropertyPanel) -> String {
        match field {
            F::FontSize => match self.size.value() {
                Some(Some(v)) => format_panel_number(*v as f32),
                Some(None) => {
                    shape_style::control_text(panel.locale, "Linked", "已绑定").to_owned()
                }
                None => panel.labels.mixed.to_owned(),
            },
            F::LineHeight => self.leading.value().map_or_else(
                || panel.labels.mixed.to_owned(),
                |ratio| text::line_height_label(*ratio, panel.locale),
            ),
            _ => unreachable!("not a mixed typography input"),
        }
    }
}

pub(super) fn handles(field: F) -> bool {
    matches!(field, F::FontSize | F::LineHeight)
}

#[derive(Clone, Copy)]
enum Edit {
    Size(f64),
    Leading(Option<f64>),
}

/// Parse *every* target before making one transaction. A pixel leading
/// token is resolved against each text's own font size, never the anchor's.
pub(super) fn commit(state: &mut EditorState, field: F, draft: &str) {
    let size = if field == F::FontSize {
        let Ok(size) = draft.trim().parse::<f64>() else {
            return;
        };
        if !size.is_finite() {
            return;
        }
        Some(size.clamp(1.0, 999.0))
    } else {
        None
    };
    let mut changes = HashMap::new();
    for id in &state.selection.set {
        let Some(PenNode::Text(t)) = find_node(state.active_children(), id) else {
            continue;
        };
        let px = text::font_px(t);
        let change = if let Some(size) = size {
            (px != Some(size)).then_some(Edit::Size(size))
        } else {
            let Some(ratio) = text::parsed_line_height(draft, px) else {
                return;
            };
            (!text::same_ratio(t.line_height, ratio)).then_some(Edit::Leading(ratio))
        };
        if let Some(change) = change {
            changes.insert(id.as_str().to_owned(), change);
        }
    }
    if changes.is_empty() {
        return;
    }
    let before = state.snapshot_for_history();
    visit_existing_mut(state.active_children_mut(), &mut |node| {
        let edit = changes.get(node.id_str()).copied();
        if let PenNode::Text(t) = node {
            match edit {
                Some(Edit::Size(size)) => text::set_font_size(t, size),
                Some(Edit::Leading(ratio)) => text::set_line_height(t, ratio),
                None => {}
            }
        }
    });
    state.history_push_past(before);
}

/// The mixed heading, non-interactive summaries, and the real focus
/// rectangles share one layout with wheel/clamp and IME placement.
pub(crate) struct MixedTypographyLayout {
    panel: Rect,
    top: f32,
}

impl MixedTypographyLayout {
    pub(super) fn new(panel: Rect, top: f32) -> Self {
        Self { panel, top }
    }

    pub(crate) fn bottom(&self) -> f32 {
        self.top + 152.0
    }

    pub(crate) fn inputs(&self) -> [(F, Rect); 2] {
        [
            (F::FontSize, shape::halves(self.panel, self.top + 67.0)[1]),
            (
                F::LineHeight,
                shape::halves(self.panel, self.top + 113.0)[0],
            ),
        ]
    }

    pub(super) fn paint(
        &self,
        cx: &mut PaintCx<'_>,
        panel: &PropertyPanel,
        mixed: &super::mixed::MixedFields,
        edit: &EditContext<'_>,
    ) {
        let typography = &mixed.typography;
        let t = &panel.theme;
        let translate = |key| op_i18n::translate(panel.locale, key);
        paint::header_label(cx, t, self.panel, self.top, translate("text.typography"));

        // No inert chevrons or alignment buttons. Unimplemented controls
        // remain a plain summary of the actual selected text styles.
        let family = typography
            .family
            .value()
            .map(String::as_str)
            .unwrap_or(panel.labels.mixed);
        let weight = typography.weight.value().map_or(panel.labels.mixed, |w| {
            translate(FontWeightChoice::nearest(*w).label_key())
        });
        paint::text(
            cx,
            shape::row(self.panel, self.top + 37.0),
            family,
            0.0,
            11.0,
            t.foreground,
        );
        paint::text(
            cx,
            shape::halves(self.panel, self.top + 67.0)[0],
            weight,
            0.0,
            11.0,
            t.foreground,
        );
        let [leading, tracking] = shape::halves(self.panel, self.top + 97.0);
        paint::text(
            cx,
            leading,
            translate("text.lineHeight"),
            0.0,
            10.0,
            t.muted_foreground,
        );
        paint::text(
            cx,
            tracking,
            translate("text.letterSpacing"),
            0.0,
            10.0,
            t.muted_foreground,
        );
        let tracking = typography.spacing.value().map_or_else(
            || panel.labels.mixed.to_owned(),
            |v| format_panel_number(*v),
        );
        paint::text(
            cx,
            shape::halves(self.panel, self.top + 113.0)[1],
            &tracking,
            0.0,
            11.0,
            t.muted_foreground,
        );
        for ((field, rect), prefix) in self.inputs().into_iter().zip(["Aɐ", "↕"]) {
            let value = typography.display(field, panel);
            if typography.editable(field) {
                paint::compact_field(cx, t, edit, field, rect, prefix, &value, 24.0);
            } else {
                paint::surface(cx, t, rect);
                paint::text(
                    cx,
                    rect,
                    &value,
                    8.0,
                    11.0,
                    t.muted_foreground.with_alpha(0.65),
                );
            }
        }
        paint::divider(cx, t, self.panel, self.bottom());
    }
}
