//! Scoped edits to the authored stroke of one Path.

use jian_ops_schema::{
    node::{PathNode, PenNode},
    style::{
        PenFill, PenStroke, SolidFillBody, StrokeAlign, StrokeCap, StrokeJoin, StrokeThickness,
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
}

pub fn authorable_path(node: &PenNode) -> Option<&PathNode> {
    let PenNode::Path(path) = node else {
        return None;
    };
    if path.icon_id.is_some()
        || path.mask == Some(true)
        || path.base.mask_type.is_some()
        || path.stroke.as_ref().is_some_and(|stroke| {
            !matches!(
                stroke.thickness, StrokeThickness::Uniform(w) if w.is_finite() && w >= 0.0
            )
        })
    {
        return None;
    }
    let has_geometry = if let Some(d) = path.d.as_deref() {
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
    };
    has_geometry.then_some(path)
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
                fill: Some(vec![PenFill::Solid(SolidFillBody {
                    color: "#000000".into(),
                    explain: None,
                    opacity: None,
                    blend_mode: None,
                })]),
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
        Edit::Opacity(value) if value.is_finite() => {
            let Some(paint) = solid_paint_mut(stroke) else {
                return false;
            };
            let value = value.clamp(0.0, 1.0);
            if paint.opacity.unwrap_or(1.0) == value {
                return false;
            }
            paint.opacity = Some(value);
        }
        Edit::ToggleVisibility => {
            let Some(paint) = solid_paint_mut(stroke) else {
                return false;
            };
            let Some([r, g, b, alpha]) = literal_rgba(paint) else {
                return false;
            };
            // The schema stores no separate visibility flag. Use only the
            // reversible opaque/transparent colour lane, leaving paint
            // opacity and all geometry intact. Partial colour alpha is not
            // a visibility control because we could not restore it exactly.
            paint.color = match alpha {
                0 => format!("#{r:02x}{g:02x}{b:02x}"),
                255 => format!("#{r:02x}{g:02x}{b:02x}00"),
                _ => return false,
            };
        }
        _ => return false,
    }
    true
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
    pub fn edit_selected_path_stroke(&mut self, edit: Edit) -> bool {
        let id = self.selection.anchor.clone();
        if self.selection_count() != 1
            || !self.is_editable(&id)
            || self
                .gate_document_action(
                    CollabGateAction::Document(CollabDocumentMutation::NodeProperty(
                        CollabNodeField::Stroke,
                    )),
                    CollabEditSource::User,
                )
                .is_err()
        {
            return false;
        }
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
}

#[cfg(test)]
#[path = "path_stroke_tests.rs"]
mod tests;
