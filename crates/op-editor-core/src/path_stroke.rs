//! Scoped edits to the authored stroke of one Path.

use jian_ops_schema::{
    node::{PathNode, PenNode},
    style::{
        BlendMode, PenFill, PenStroke, SolidFillBody, StrokeAlign, StrokeCap, StrokeJoin,
        StrokeThickness,
    },
};
use op_util::hex_color::{parse_hex_rgba8, HexOptions};

use crate::{
    walkers::find_node_mut, CollabDocumentMutation, CollabEditSource, CollabGateAction,
    CollabNodeField, EditorState,
};

const MAX_EDIT_INTERVALS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Solid,
    Dashed,
    Custom,
}

impl Style {
    pub fn of(stroke: &PenStroke) -> Self {
        match stroke.dash_pattern.as_deref().unwrap_or_default() {
            [] => Self::Solid,
            pair @ [_, _] if valid_pattern(pair) => Self::Dashed,
            _ => Self::Custom,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interval {
    Dash,
    Gap,
}

pub enum Edit {
    Add,
    Remove,
    Weight(f32),
    Position(StrokeAlign),
    Join(StrokeJoin),
    Cap(StrokeCap),
    Style(Style),
    Interval(Interval, f32),
    Pattern(Vec<f32>),
    Opacity(f32),
    ToggleVisibility,
    Paint(usize, PaintEdit),
}

pub enum PaintEdit {
    Color(String),
    Opacity(f32),
    ToggleVisibility,
    Remove,
}

pub fn authorable_path(node: &PenNode) -> Option<&PathNode> {
    let PenNode::Path(path) = node else {
        return None;
    };
    supports_stroke(path).then_some(path)
}

pub fn supports_stroke(path: &PathNode) -> bool {
    if path.icon_id.is_some()
        || path.mask == Some(true)
        || path.base.mask_type.is_some()
        || path.stroke.as_ref().is_some_and(|stroke| {
            !matches!(
                stroke.thickness, StrokeThickness::Uniform(w) if w.is_finite() && w >= 0.0
            )
        })
    {
        return false;
    }
    if let Some(d) = path.d.as_deref() {
        if d.contains(['z', 'Z']) {
            crate::svg_path_has_closed_contours(d)
        } else {
            path.closed != Some(true) && !d.trim().is_empty()
        }
    } else {
        let minimum = if path.closed == Some(true) { 3 } else { 2 };
        path.anchors
            .as_ref()
            .is_some_and(|anchors| anchors.len() >= minimum)
    }
}

pub fn solid_paint(stroke: &PenStroke) -> Option<&SolidFillBody> {
    let [PenFill::Solid(paint)] = stroke.fill.as_deref()? else {
        return None;
    };
    literal_rgba(paint)?;
    Some(paint)
}

pub fn literal_rgba(paint: &SolidFillBody) -> Option<[u8; 4]> {
    parse_hex_rgba8(&paint.color, HexOptions::LENIENT)
}

/// Solid Normal paints that can share one stroke mask. Use the loader's
/// established stroke hex forms so accepting a stack cannot change a lone paint.
pub fn literal_normal_paint(fill: &PenFill) -> Option<(&SolidFillBody, [u8; 4])> {
    let PenFill::Solid(paint) = fill else {
        return None;
    };
    if !matches!(paint.blend_mode, None | Some(BlendMode::Normal))
        || !paint.opacity.is_none_or(f32::is_finite)
    {
        return None;
    }
    const HEX: HexOptions = HexOptions {
        allow_rgba_shorthand: false,
        ..HexOptions::LENIENT
    };
    Some((paint, parse_hex_rgba8(&paint.color, HEX)?))
}

pub fn literal_normal_paints(stroke: &PenStroke) -> Option<&[PenFill]> {
    let fills = stroke.fill.as_deref()?;
    (!fills.is_empty()
        && fills
            .iter()
            .all(|fill| literal_normal_paint(fill).is_some()))
    .then_some(fills)
}

fn black_paint(opacity: Option<f32>) -> PenFill {
    PenFill::Solid(SolidFillBody {
        color: "#000000".into(),
        explain: None,
        opacity,
        blend_mode: None,
    })
}

pub fn parse_pattern(draft: &str) -> Option<Vec<f32>> {
    let values: Vec<f32> = draft
        .split(|ch: char| ch == ',' || ch.is_ascii_whitespace())
        .filter(|part| !part.is_empty())
        .take(MAX_EDIT_INTERVALS + 1)
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    valid_pattern(&values).then_some(values)
}

fn valid_pattern(values: &[f32]) -> bool {
    let length: f32 = values.iter().sum();
    let period = if values.len() % 2 == 0 {
        length
    } else {
        length * 2.0
    };
    values.len() <= MAX_EDIT_INTERVALS
        && period.is_finite()
        && period > 0.0
        && values.iter().all(|v| v.is_finite() && *v >= 0.0)
}

fn default_pattern(style: Style, width: f32) -> Option<Vec<f32>> {
    // R261's Pen probes scale the first two intervals by 4W and 2W. The
    // Custom preset continues with W and 2W. Keep a usable seed at zero weight.
    let width = if width > 0.0 { width } else { 1.0 };
    match style {
        Style::Solid => None,
        Style::Dashed => Some(vec![4.0 * width, 2.0 * width]),
        Style::Custom => Some(vec![4.0 * width, 2.0 * width, width, 2.0 * width]),
    }
}

fn edit_slot(slot: &mut Option<PenStroke>, edit: Edit) -> bool {
    let edit = match edit {
        Edit::Add if slot.is_none() => {
            *slot = Some(PenStroke {
                thickness: StrokeThickness::Uniform(1.0),
                align: None,
                join: None,
                cap: None,
                dash_pattern: None,
                dash_offset: None,
                dash_placement: None,
                fill: Some(vec![black_paint(None)]),
            });
            return true;
        }
        Edit::Remove => return slot.take().is_some(),
        edit => edit,
    };
    let Some(stroke) = slot.as_mut() else {
        return false;
    };
    match edit {
        Edit::Add if literal_normal_paints(stroke).is_some() => {
            stroke
                .fill
                .as_mut()
                .unwrap()
                .insert(0, black_paint(Some(0.2)));
        }
        Edit::Paint(index, edit) => return edit_paint(stroke, index, edit),
        Edit::Position(align) => stroke.align = Some(align),
        Edit::Join(join) => stroke.join = Some(join),
        Edit::Cap(cap) => stroke.cap = Some(cap),
        Edit::Weight(value) if value.is_finite() && value >= 0.0 => {
            stroke.thickness = StrokeThickness::Uniform(value);
        }
        Edit::Style(style) if style != Style::of(stroke) => {
            let StrokeThickness::Uniform(width) = stroke.thickness else {
                return false;
            };
            let pattern = default_pattern(style, width);
            if pattern
                .as_deref()
                .is_some_and(|values| !valid_pattern(values))
            {
                return false;
            }
            // An explicit style switch replaces only the active intervals.
            stroke.dash_pattern = pattern;
        }
        Edit::Interval(interval, value) if Style::of(stroke) == Style::Dashed => {
            let Some(values) = stroke.dash_pattern.as_mut() else {
                return false;
            };
            values[usize::from(interval == Interval::Gap)] = value;
            if !valid_pattern(values) {
                return false;
            }
        }
        Edit::Pattern(values) if Style::of(stroke) == Style::Custom && valid_pattern(&values) => {
            stroke.dash_pattern = Some(values);
        }
        Edit::Opacity(value) => {
            return solid_paint_mut(stroke).is_some_and(|p| set_opacity(p, value))
        }
        Edit::ToggleVisibility => return solid_paint_mut(stroke).is_some_and(toggle_visibility),
        _ => return false,
    }
    true
}

fn set_opacity(paint: &mut SolidFillBody, value: f32) -> bool {
    if !value.is_finite() {
        return false;
    }
    let value = value.clamp(0.0, 1.0);
    if paint.opacity.unwrap_or(1.0) == value {
        return false;
    }
    paint.opacity = Some(value);
    true
}

fn toggle_visibility(paint: &mut SolidFillBody) -> bool {
    let Some([r, g, b, alpha]) = literal_rgba(paint) else {
        return false;
    };
    // No separate visibility flag: do not destroy a partial colour alpha.
    paint.color = match alpha {
        0 => format!("#{r:02x}{g:02x}{b:02x}"),
        255 => format!("#{r:02x}{g:02x}{b:02x}00"),
        _ => return false,
    };
    true
}

fn set_rgb(paint: &mut SolidFillBody, rgb: &str) -> bool {
    let Some([r, g, b, _]) = parse_hex_rgba8(rgb, HexOptions::LENIENT) else {
        return false;
    };
    let Some([old_r, old_g, old_b, alpha]) = literal_rgba(paint) else {
        return false;
    };
    if [r, g, b] == [old_r, old_g, old_b] {
        return false;
    }
    paint.color = if alpha == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{alpha:02x}")
    };
    true
}

fn has_paint_row(stroke: &PenStroke, index: usize) -> bool {
    literal_normal_paints(stroke).is_some_and(|fills| fills.len() > 1 && index < fills.len())
}

fn edit_paint(stroke: &mut PenStroke, index: usize, edit: PaintEdit) -> bool {
    if !has_paint_row(stroke, index) {
        return false;
    }
    let paints = stroke.fill.as_mut().unwrap();
    if matches!(edit, PaintEdit::Remove) {
        paints.remove(index);
        return true;
    }
    let PenFill::Solid(paint) = &mut paints[index] else {
        return false;
    };
    match edit {
        PaintEdit::Color(rgb) => set_rgb(paint, &rgb),
        PaintEdit::Opacity(value) => set_opacity(paint, value),
        PaintEdit::ToggleVisibility => toggle_visibility(paint),
        PaintEdit::Remove => unreachable!(),
    }
}

pub(crate) fn indexed_paint_hex(node: &PenNode, index: usize) -> Option<&str> {
    let stroke = authorable_path(node)?.stroke.as_ref()?;
    let fills = literal_normal_paints(stroke)?;
    let PenFill::Solid(paint) = fills.get(index)? else {
        return None;
    };
    (fills.len() > 1).then_some(paint.color.as_str())
}

fn solid_paint_mut(stroke: &mut PenStroke) -> Option<&mut SolidFillBody> {
    let [PenFill::Solid(paint)] = stroke.fill.as_deref_mut()? else {
        return None;
    };
    literal_rgba(paint)?;
    Some(paint)
}

/// Hex and swatch edits carry RGB only, so keep the selected Path's
/// existing colour alpha (including the reversible hidden state).
pub(crate) fn retained_rgb_alpha(node: &PenNode, rgb: &str) -> Option<String> {
    if !matches!(rgb.strip_prefix('#').unwrap_or(rgb).len(), 3 | 6) {
        return None;
    }
    let paint = solid_paint(authorable_path(node)?.stroke.as_ref()?)?;
    let alpha = literal_rgba(paint)?[3];
    if alpha == 255 {
        return None;
    }
    let [r, g, b, _] = parse_hex_rgba8(rgb, HexOptions::LENIENT)?;
    Some(format!("#{r:02x}{g:02x}{b:02x}{alpha:02x}"))
}

impl EditorState {
    pub(crate) fn can_edit_path_stroke(&self) -> bool {
        self.selection_count() == 1
            && self.is_editable(&self.selection.anchor)
            && self
                .gate_document_action(
                    CollabGateAction::Document(CollabDocumentMutation::NodeProperty(
                        CollabNodeField::Stroke,
                    )),
                    CollabEditSource::User,
                )
                .is_ok()
    }

    pub fn edit_selected_path_stroke(&mut self, edit: Edit) -> bool {
        if !self.can_edit_path_stroke() {
            return false;
        }
        self.finish_path_stroke_picker();
        let id = self.selection.anchor.clone();
        let Some(path) = self.selected_node().and_then(authorable_path) else {
            return false;
        };
        if matches!(edit, Edit::Opacity(_) | Edit::ToggleVisibility)
            && self
                .selected_color_variable_name(crate::ColorTarget::Stroke)
                .is_some()
        {
            return false;
        }
        let mut replacement = path.stroke.clone();
        if !edit_slot(&mut replacement, edit) || replacement == path.stroke {
            return false;
        }
        let before = self.snapshot_for_history();
        let Some(PenNode::Path(path)) = find_node_mut(self.active_children_mut(), &id) else {
            return false;
        };
        path.stroke = replacement;
        self.history_push_past(before);
        true
    }

    /// Indexed picker drags use the picker's one history snapshot, not the
    /// transactional Inspector writer on every intermediate RGB update.
    pub(crate) fn set_path_stroke_paint_rgb_live(&mut self, index: usize, rgb: String) -> bool {
        if !self.can_edit_path_stroke() {
            return false;
        }
        let id = self.selection.anchor.clone();
        let Some(PenNode::Path(path)) = find_node_mut(self.active_children_mut(), &id) else {
            return false;
        };
        if !supports_stroke(path) {
            return false;
        }
        path.stroke
            .as_mut()
            .is_some_and(|stroke| edit_paint(stroke, index, PaintEdit::Color(rgb)))
    }
}

#[cfg(test)]
#[path = "path_stroke_tests.rs"]
mod tests;
