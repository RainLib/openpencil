//! Authored values behind the compact Text Inspector. These writers use
//! the existing schema; their caller owns the single history snapshot.

use super::{shape_style, TextGrowthValue};
use jian_ops_schema::{
    node::{NumberOrExpression, PenNode, TextGrowth, TextNode},
    sizing::SizingBehavior,
};
use op_editor_core::{walkers::find_node_mut, EditorState, Locale};

const DEFAULT_FONT_SIZE: f64 = 16.0;

pub(crate) fn line_height_draft(ratio: Option<f64>, locale: Locale) -> String {
    ratio.map_or_else(
        || shape_style::control_text(locale, "Auto", "自动").to_owned(),
        |ratio| format!("{}%", ratio * 100.0),
    )
}

pub(super) fn line_height_label(ratio: Option<f64>, locale: Locale) -> String {
    match ratio {
        None => line_height_draft(None, locale),
        Some(ratio) => {
            let value = format!("{:.2}", ratio * 100.0);
            format!("{}%", value.trim_end_matches('0').trim_end_matches('.'))
        }
    }
}

fn text_mut(state: &mut EditorState) -> Option<&mut TextNode> {
    let id = state.selection.anchor.clone();
    if state.selection_count() != 1 || !id.is_real() || !state.is_editable(&id) {
        return None;
    }
    match find_node_mut(state.active_children_mut(), &id)? {
        PenNode::Text(text) => Some(text),
        _ => None,
    }
}

pub(super) fn font_px(text: &TextNode) -> Option<f64> {
    match text.font_size.as_ref() {
        None => Some(DEFAULT_FONT_SIZE),
        Some(NumberOrExpression::Number(px)) if px.is_finite() && *px > 0.0 => Some(*px),
        // Do not assume a value for a bound type size. Auto and % do not
        // require it; a pixel conversion is only valid with a known size.
        _ => None,
    }
}

pub(super) fn parsed_line_height(draft: &str, font_px: Option<f64>) -> Option<Option<f64>> {
    let draft = draft.trim().to_ascii_lowercase();
    if draft.is_empty() || draft == "auto" || draft == "自动" {
        return Some(None);
    }
    let (digits, denominator) = match draft.strip_suffix('%') {
        Some(digits) => (digits, 100.0),
        None => (draft.strip_suffix("px").unwrap_or(&draft), font_px?),
    };
    let ratio = digits.trim().parse::<f64>().ok()? / denominator;
    (ratio.is_finite() && ratio > 0.0 && ratio <= f64::from(f32::MAX) / font_px.unwrap_or(999.0))
        .then_some(Some(ratio))
}

pub(super) fn same_ratio(old: Option<f64>, next: Option<f64>) -> bool {
    old == next
        || old
            .zip(next)
            .is_some_and(|(a, b)| (a - b).abs() <= f64::EPSILON * 4.0 * a.abs().max(b.abs()))
}

pub(crate) fn commit_line_height(state: &mut EditorState, draft: &str) {
    let Some(text) = text_mut(state) else { return };
    let Some(next) = parsed_line_height(draft, font_px(text)) else {
        return;
    };
    set_line_height(text, next);
}

pub(super) fn set_line_height(text: &mut TextNode, next: Option<f64>) {
    if !same_ratio(text.line_height, next) {
        text.line_height = next;
        release_auto_axes(text);
    }
}

/// Step a percent draft without changing the canvas. Auto remains Auto;
/// Enter/Tab/blur still share the only path that writes an undoable value.
pub fn step_workspace_line_height(state: &mut EditorState, delta: f32, now_ms: u64) -> bool {
    use op_editor_core::PropertyFocus;
    if state.ui.property_focus != Some(PropertyFocus::LineHeight)
        || !crate::widgets::editor_workspace::active(state)
    {
        return false;
    }
    let px = if state.selection_count() > 1 {
        let Some(fields) = super::mixed::MixedFields::from_state(state) else {
            return false;
        };
        if !fields.editable(PropertyFocus::LineHeight) {
            return false;
        }
        fields.typography.uniform_size()
    } else {
        let Some(PenNode::Text(text)) = state.selected_node() else {
            return false;
        };
        font_px(text)
    };
    let Some(Some(current)) = parsed_line_height(state.ui.property_input.text(), px) else {
        return true;
    };
    let percent = format!("{:.8}", current * 100.0 + f64::from(delta));
    let next = format!("{}%", percent.trim_end_matches('0').trim_end_matches('.'));
    if parsed_line_height(&next, px).is_some() {
        state.ui.property_input.set_text(next);
        state.ui.property_input.touch(now_ms);
        op_editor_core::host_keyboard_transitions::mirror_property_input_legacy(
            state, false, now_ms,
        );
    }
    true
}

pub(crate) fn commit_font_size(state: &mut EditorState, draft: &str) {
    let Some(text) = text_mut(state) else { return };
    let Ok(size) = draft.trim().parse::<f32>() else {
        return;
    };
    if !size.is_finite() {
        return;
    }
    let next = f64::from(size.clamp(1.0, 999.0));
    set_font_size(text, next);
}

pub(super) fn set_font_size(text: &mut TextNode, next: f64) {
    if font_px(text) != Some(next) {
        text.font_size = Some(NumberOrExpression::Number(next));
        release_auto_axes(text);
    }
}

fn release_numeric(axis: &mut Option<SizingBehavior>) {
    // A serialized numeric size can be a stale preview of an auto axis.
    // A Fill/Hug or variable binding is an independent authored control.
    if matches!(axis, Some(SizingBehavior::Number(_))) {
        *axis = None;
    }
}

fn release_auto_axes(text: &mut TextNode) {
    match text.text_growth.as_ref() {
        Some(TextGrowth::Auto) => {
            release_numeric(&mut text.width);
            release_numeric(&mut text.height);
        }
        Some(TextGrowth::FixedWidth) => release_numeric(&mut text.height),
        // An omitted mode is legacy content. Don't migrate it as a side
        // effect of an unrelated typography draft.
        _ => {}
    }
}

fn fixed_axis(existing: Option<SizingBehavior>, resolved: Option<f64>) -> Option<SizingBehavior> {
    match existing {
        Some(SizingBehavior::Keyword(_) | SizingBehavior::Expression(_)) => existing,
        _ => resolved
            .filter(|size| size.is_finite() && *size >= 0.0)
            .map(SizingBehavior::Number)
            .or(existing),
    }
}

pub(crate) fn resize_text(
    state: &mut EditorState,
    mode: TextGrowthValue,
    resolved: (Option<f64>, Option<f64>),
) {
    let Some(text) = text_mut(state) else { return };
    let next = match mode {
        TextGrowthValue::Auto => TextGrowth::Auto,
        TextGrowthValue::FixedWidth => TextGrowth::FixedWidth,
        TextGrowthValue::FixedWidthHeight => TextGrowth::FixedWidthHeight,
    };
    // Keep the legacy Inspector's interpretation of a missing growth key.
    let old = text.text_growth.as_ref().unwrap_or(&TextGrowth::FixedWidth);
    if *old == next {
        return;
    }
    let (mut width, mut height) = (text.width.clone(), text.height.clone());
    if next != TextGrowth::Auto && (*old == TextGrowth::Auto || width.is_none()) {
        width = fixed_axis(width, resolved.0);
        if width.is_none() {
            return;
        }
    }
    if next == TextGrowth::FixedWidthHeight {
        height = fixed_axis(height, resolved.1);
        if height.is_none() {
            return;
        }
    }
    text.width = width;
    text.height = height;
    text.text_growth = Some(next);
    release_auto_axes(text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observed_line_tokens_normalize_to_existing_optional_ratio() {
        for (input, expected) in [("150%", 1.5), ("32px", 2.0), ("28", 1.75), ("175", 10.9375)] {
            assert_eq!(parsed_line_height(input, Some(16.0)), Some(Some(expected)));
        }
        for input in ["", "Auto", "自动"] {
            assert_eq!(parsed_line_height(input, None), Some(None));
        }
        for input in ["10em", "10%%", "zero", "NaN", "-10%", "0%"] {
            assert_eq!(parsed_line_height(input, Some(16.0)), None);
        }
        assert_eq!(parsed_line_height("32px", None), None);
        assert_eq!(parsed_line_height("150%", None), Some(Some(1.5)));
    }

    #[test]
    fn opening_a_precise_ratio_is_not_a_rounded_write() {
        let before = Some(1.234_567_891_234_567);
        let draft = line_height_draft(before, Locale::EnUs);
        assert!(same_ratio(
            before,
            parsed_line_height(&draft, Some(16.0)).unwrap()
        ));
        assert_eq!(line_height_label(before, Locale::EnUs), "123.46%");
        assert_eq!(line_height_label(None, Locale::EnUs), "Auto");
    }
}
