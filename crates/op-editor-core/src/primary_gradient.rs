//! Selection-owned edits to the first Linear fill. Color stops and explicit
//! box-space endpoints are independent gestures in the same Inspector session.

use crate::collab_gate::{CollabEditSource, CollabGateAction, CollabGatePolicy};
use crate::fills::{node_fills, node_fills_mut};
use crate::walkers::find_node_mut;
use crate::{EditorSnapshot, EditorState, NodeId, PropertyFocus};
use jian_ops_schema::style::{GradientStop, PenFill};

mod endpoints;
mod formats;
pub use endpoints::{
    begin_endpoint_drag, cancel_endpoint_drag, endpoint_drag_kind, endpoint_preview,
    endpoint_preview_roots, endpoints_available, finish_endpoint_drag, update_endpoint_drag,
    LinearEndpoint, LinearEndpointPreview,
};
pub(crate) use formats::{color_value, edit_color};
pub use formats::{GradientField, StopColorFormat};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GradientDragKind {
    Position,
    CanvasPosition,
    SaturationValue,
    Hue,
    Alpha,
}

#[derive(Clone, Debug)]
pub struct GradientInspector {
    target: NodeId,
    generation: u64,
    page: usize,
    pub active_stop: Option<usize>,
    pub nested_stop: Option<usize>,
    pub swatch_focus: Option<usize>,
    pub color_format: StopColorFormat,
    pub format_focus: bool,
    pub format_menu: Option<StopColorFormat>,
    pub type_menu_open: bool,
    pub scroll: f32,
    pub drag_origin_x: f32,
    pub canvas_drag_origin: f32,
    /// Hover over the rendered ramp, never an authored stop.
    pub canvas_hover: Option<f32>,
    inserted: Option<(usize, u64)>,
    drag: Option<StopDrag>,
    endpoint_drag: Option<endpoints::EndpointDrag>,
}

#[derive(Clone, Debug)]
struct StopDrag {
    kind: GradientDragKind,
    index: usize,
    baseline: Vec<GradientStop>,
    preview: Vec<GradientStop>,
    before: EditorSnapshot,
    merge_insert: bool,
    /// Canvas insert + move is one provisional gesture, unlike the rail's
    /// independently committed press followed by an optional merged drag.
    pre_insert: Option<Vec<GradientStop>>,
    previous_active: Option<usize>,
}

/// The existing collaboration policy does not publish individual gradient
/// edits. Keep the old Inspector for instance-only and touch selections.
pub fn available(state: &EditorState) -> bool {
    !state.editor_ui.touch_chrome()
        && state.selection_count() == 1
        && state.property_panel_visible()
        && state.tool != crate::Tool::Scale
        && state.is_editable(&state.selection.anchor)
        && stops(state).is_some()
        && CollabGatePolicy::from(&state.editor_ui.collab)
            .check(
                CollabGateAction::Document(
                    PropertyFocus::LinearGradient(GradientField::Hex(0)).collab_document_mutation(),
                ),
                CollabEditSource::User,
            )
            .is_ok()
}

pub fn stops(state: &EditorState) -> Option<&[GradientStop]> {
    match node_fills(state.selected_node()?)?.first()? {
        PenFill::LinearGradient(body) => Some(&body.stops),
        _ => None,
    }
}

pub fn session(state: &EditorState) -> Option<&GradientInspector> {
    let ui = state.ui.gradient_inspector.as_ref()?;
    (ui.target == state.selection.anchor
        && ui.generation == state.document_generation()
        && ui.page == state.ui.active_page_index
        && available(state))
    .then_some(ui)
}

pub fn open(state: &mut EditorState) -> bool {
    if !available(state) {
        return false;
    }
    if session(state).is_some() {
        return close(state);
    }
    close(state);
    state.ui.gradient_inspector = Some(GradientInspector {
        target: state.selection.anchor.clone(),
        generation: state.document_generation(),
        page: state.ui.active_page_index,
        active_stop: None,
        nested_stop: None,
        swatch_focus: None,
        color_format: StopColorFormat::default(),
        format_focus: false,
        format_menu: None,
        type_menu_open: false,
        scroll: 0.0,
        drag_origin_x: 0.0,
        canvas_drag_origin: 0.0,
        canvas_hover: None,
        inserted: None,
        drag: None,
        endpoint_drag: None,
    });
    state.chat.focused = false;
    true
}

/// Presentation only. Do not reproject an existing stop into the document.
pub fn set_color_format(state: &mut EditorState, format: StopColorFormat) -> bool {
    if session(state).and_then(|ui| ui.nested_stop).is_none() {
        return false;
    }
    discard_draft(state);
    let ui = state.ui.gradient_inspector.as_mut().unwrap();
    ui.color_format = format;
    ui.format_focus = true;
    ui.format_menu = None;
    true
}

pub fn close(state: &mut EditorState) -> bool {
    cancel_drag(state);
    if state.ui.gradient_inspector.take().is_none() {
        return false;
    }
    discard_draft(state);
    true
}

pub fn discard_draft(state: &mut EditorState) {
    if matches!(
        state.ui.property_focus,
        Some(PropertyFocus::LinearGradient(_))
    ) {
        crate::host_escape_transitions::escape_property_focus(state);
    }
}

pub fn field_value(field: GradientField, stop: &GradientStop) -> String {
    if matches!(field, GradientField::Position(_)) {
        decimal(stop.offset.clamp(0.0, 1.0) * 100.0, 3)
    } else {
        formats::color_value(field, rgba(&stop.color))
    }
}

fn decimal(value: f32, precision: usize) -> String {
    format!("{value:.precision$}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

pub fn commit_field(state: &mut EditorState, field: GradientField, draft: &str) -> bool {
    let i = field.row();
    let Some(ui) = session(state) else {
        return false;
    };
    if field.nested()
        && (ui.nested_stop != Some(i) || !ui.color_format.fields(i).any(|f| f == field))
    {
        return false;
    }
    let mut next = stops(state).unwrap().to_vec();
    let Some(stop) = next.get_mut(i) else {
        return false;
    };
    let draft = draft.trim();
    if field_value(field, stop) == draft {
        return false;
    }
    let active = if matches!(field, GradientField::Position(_)) {
        let Ok(n) = draft.trim_end_matches('%').parse::<f32>() else {
            return false;
        };
        if !n.is_finite() {
            return false;
        }
        let at = (n / 100.0).clamp(0.0, 1.0);
        if (stop.offset - at).abs() <= f32::EPSILON {
            return false;
        }
        move_stop(&mut next, i, at)
    } else {
        let old = rgba(&stop.color);
        let Some(color) = formats::edit_color(field, old, draft) else {
            return false;
        };
        if old == color {
            return false;
        }
        stop.color = hex(color);
        i
    };
    edit(state, next, Some(active));
    true
}

pub fn insert(state: &mut EditorState, at: Option<f32>) -> bool {
    if session(state).is_none() || at.is_some_and(|x| !x.is_finite()) {
        return false;
    }
    let (next, index) = with_inserted_stop(stops(state).unwrap().to_vec(), at, false);
    edit(state, next, Some(index));
    if at.is_some() {
        let rev = state.document_revision();
        state.ui.gradient_inspector.as_mut().unwrap().inserted = Some((index, rev));
    }
    true
}

fn with_inserted_stop(
    mut next: Vec<GradientStop>,
    at: Option<f32>,
    premultiplied: bool,
) -> (Vec<GradientStop>, usize) {
    next.sort_by(|a, b| a.offset.total_cmp(&b.offset));
    let offset = at.unwrap_or_else(|| midpoint(&next)).clamp(0.0, 1.0);
    let color = color_at(&next, offset, premultiplied);
    let index = next.partition_point(|s| s.offset <= offset);
    next.insert(index, GradientStop { offset, color });
    (next, index)
}

/// Canvas sampling must not resolve or replace a token with fallback bytes.
pub fn canvas_stops_supported(stops: &[GradientStop]) -> bool {
    stops.len() >= 2
        && stops.iter().all(|stop| {
            (0.0..=1.0).contains(&stop.offset)
                && op_util::hex_color::parse_hex_rgba8(
                    &stop.color,
                    op_util::hex_color::HexOptions::LENIENT,
                )
                .is_some()
        })
}

/// Use the same premultiplied interpolation as CanvasKit/Skia and a canvas
/// insertion, without changing selection, history, or the authored ramp.
pub fn sample_stop_color(state: &EditorState, fraction: f32) -> Option<[u8; 4]> {
    session(state)?;
    if !fraction.is_finite() {
        return None;
    }
    let mut sorted = stops(state)?.to_vec();
    if !canvas_stops_supported(&sorted) {
        return None;
    }
    sorted.sort_by(|a, b| a.offset.total_cmp(&b.offset));
    Some(rgba(&color_at(&sorted, fraction.clamp(0.0, 1.0), true)))
}

pub fn remove(state: &mut EditorState, index: usize) -> bool {
    if session(state).is_none() {
        return false;
    }
    let mut next = stops(state).unwrap().to_vec();
    if next.len() <= 2 || index >= next.len() {
        return false;
    }
    next.remove(index);
    edit(state, next, None);
    true
}

pub fn begin_drag(state: &mut EditorState, kind: GradientDragKind, index: usize) -> bool {
    if session(state).is_none_or(|ui| ui.drag.is_some() || ui.endpoint_drag.is_some()) {
        return false;
    }
    let baseline = stops(state).unwrap().to_vec();
    if index >= baseline.len()
        || (kind == GradientDragKind::CanvasPosition && !canvas_stops_supported(&baseline))
    {
        return false;
    }
    begin_stop_drag(state, kind, index, baseline, None);
    true
}

/// Stage the insertion at pointer-down, then move that interpolated color.
/// Escape or loss of the session can restore the exact pre-insertion stops.
pub fn begin_canvas_insert(state: &mut EditorState, fraction: f32) -> bool {
    if !fraction.is_finite()
        || session(state).is_none_or(|ui| ui.drag.is_some() || ui.endpoint_drag.is_some())
    {
        return false;
    }
    let original = stops(state).unwrap().to_vec();
    if !canvas_stops_supported(&original) {
        return false;
    }
    let (seed, index) = with_inserted_stop(original.clone(), Some(fraction), true);
    begin_stop_drag(
        state,
        GradientDragKind::CanvasPosition,
        index,
        seed,
        Some(original),
    );
    true
}

fn begin_stop_drag(
    state: &mut EditorState,
    kind: GradientDragKind,
    index: usize,
    baseline: Vec<GradientStop>,
    pre_insert: Option<Vec<GradientStop>>,
) {
    let before = state.snapshot_for_history();
    if pre_insert.is_some() {
        write(state, baseline.clone());
    }
    let ui = state.ui.gradient_inspector.as_mut().unwrap();
    let merge_insert =
        kind == GradientDragKind::Position && ui.inserted == Some((index, before.revision));
    if !merge_insert {
        ui.inserted = None;
    }
    let previous_active = ui.active_stop;
    ui.active_stop = Some(index);
    ui.canvas_hover = None;
    ui.drag = Some(StopDrag {
        kind,
        index,
        preview: baseline.clone(),
        baseline,
        before,
        merge_insert,
        pre_insert,
        previous_active,
    });
}

pub fn drag_kind(state: &EditorState) -> Option<GradientDragKind> {
    state
        .ui
        .gradient_inspector
        .as_ref()?
        .drag
        .as_ref()
        .map(|drag| drag.kind)
}

/// Position receives a travel delta. The color surfaces receive normalized
/// absolute coordinates. Use the original slot, even if offsets cross.
pub fn update_drag(state: &mut EditorState, x: f32, y: f32) -> bool {
    let Some(ui) = session(state) else {
        return false;
    };
    let Some(drag) = ui.drag.as_ref() else {
        return false;
    };
    if state.document_revision() != drag.before.revision || !x.is_finite() || !y.is_finite() {
        return false;
    }
    let mut next = drag.baseline.clone();
    let i = drag.index;
    let active = match drag.kind {
        GradientDragKind::Position | GradientDragKind::CanvasPosition => {
            let raw = next[i].offset + x;
            let offset = if x.abs() <= f32::EPSILON {
                next[i].offset
            } else if drag.kind == GradientDragKind::CanvasPosition {
                raw.clamp(0.0, 1.0)
            } else {
                (raw.clamp(0.0, 1.0) * 100.0).round() / 100.0
            };
            if offset == next[i].offset {
                i
            } else {
                move_stop(&mut next, i, offset)
            }
        }
        kind => {
            let mut color = rgba(&next[i].color);
            if kind == GradientDragKind::Alpha {
                color[3] = unit_byte(x);
            } else {
                let [r, g, b, _] = color.map(|v| f32::from(v) / 255.0);
                let (h, s, v) = crate::rgb_to_hsv((r, g, b));
                let (r, g, b) = match kind {
                    GradientDragKind::SaturationValue => {
                        crate::hsv_to_rgb(h, x.clamp(0.0, 1.0), 1.0 - y.clamp(0.0, 1.0))
                    }
                    _ => crate::hsv_to_rgb(x.clamp(0.0, 1.0) * 360.0, s, v),
                };
                color[..3].copy_from_slice(&[unit_byte(r), unit_byte(g), unit_byte(b)]);
            }
            if color != rgba(&next[i].color) {
                next[i].color = hex(color);
            }
            i
        }
    };
    if next == drag.preview {
        return false;
    }
    write(state, next.clone());
    let ui = state.ui.gradient_inspector.as_mut().unwrap();
    ui.drag.as_mut().unwrap().preview = next;
    ui.active_stop = Some(active);
    true
}

pub fn finish_drag(state: &mut EditorState) -> bool {
    if session(state).is_none() {
        return cancel_drag(state);
    }
    let Some(drag) = state
        .ui
        .gradient_inspector
        .as_mut()
        .and_then(|ui| ui.drag.take())
    else {
        return false;
    };
    if state.document_revision() == drag.before.revision
        && (drag.pre_insert.is_some() || drag.preview != drag.baseline)
    {
        state.ui.gradient_inspector.as_mut().unwrap().inserted = None;
        if drag.merge_insert {
            state.mark_document_changed();
        } else {
            state.history_push_past(drag.before);
        }
    }
    true
}

pub fn cancel_canvas_drag(state: &mut EditorState) -> bool {
    if cancel_endpoint_drag(state) {
        return true;
    }
    let active = state
        .ui
        .gradient_inspector
        .as_ref()
        .and_then(|ui| ui.drag.as_ref());
    active.is_some_and(|drag| drag.kind == GradientDragKind::CanvasPosition) && cancel_drag(state)
}

pub fn cancel_drag(state: &mut EditorState) -> bool {
    if cancel_endpoint_drag(state) {
        return true;
    }
    let Some(ui) = state.ui.gradient_inspector.as_mut() else {
        return false;
    };
    let Some(drag) = ui.drag.take() else {
        return false;
    };
    ui.active_stop = if drag.pre_insert.is_some() {
        drag.previous_active
    } else {
        Some(drag.index)
    };
    let (generation, page, target) = (ui.generation, ui.page, ui.target.clone());
    // Do not restore into a replacement file or over a newer document edit.
    if state.document_generation() == generation
        && state.ui.active_page_index == page
        && state.document_revision() == drag.before.revision
    {
        if let Some(node) = find_node_mut(state.active_children_mut(), &target) {
            if let Some(PenFill::LinearGradient(body)) =
                node_fills_mut(node).and_then(|f| f.first_mut())
            {
                if body.stops == drag.preview {
                    body.stops = drag.pre_insert.unwrap_or(drag.baseline);
                }
            }
        }
    }
    true
}

fn edit(state: &mut EditorState, next: Vec<GradientStop>, selected: Option<usize>) {
    let before = state.snapshot_for_history();
    write(state, next);
    state.history_push_past(before);
    let ui = state.ui.gradient_inspector.as_mut().unwrap();
    ui.active_stop = selected;
    ui.inserted = None;
}

fn write(state: &mut EditorState, next: Vec<GradientStop>) {
    let target = state.selection.anchor.clone();
    if let Some(node) = find_node_mut(state.active_children_mut(), &target) {
        if let Some(PenFill::LinearGradient(body)) =
            node_fills_mut(node).and_then(|f| f.first_mut())
        {
            body.stops = next;
        }
    }
}

fn move_stop(stops: &mut Vec<GradientStop>, index: usize, offset: f32) -> usize {
    let mut stop = stops.remove(index);
    stop.offset = offset;
    stops.sort_by(|a, b| a.offset.total_cmp(&b.offset));
    let to = stops.partition_point(|s| s.offset <= offset);
    stops.insert(to, stop);
    to
}

fn midpoint(sorted: &[GradientStop]) -> f32 {
    let (a, b) = sorted
        .windows(2)
        .map(|pair| (pair[0].offset, pair[1].offset))
        .fold((0.5, 0.5), |best, pair| {
            if pair.1 - pair.0 > best.1 - best.0 {
                pair
            } else {
                best
            }
        });
    (a + b) / 2.0
}

fn unit_byte(n: f32) -> u8 {
    (n.clamp(0.0, 1.0) * 255.0).round() as u8
}

pub fn rgba(value: &str) -> [u8; 4] {
    op_util::hex_color::parse_hex_rgba8(value, op_util::hex_color::HexOptions::LENIENT)
        .unwrap_or([0, 0, 0, 255])
}

pub(crate) fn hex([r, g, b, a]: [u8; 4]) -> String {
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}

fn color_at(sorted: &[GradientStop], at: f32, premultiplied: bool) -> String {
    let i = sorted.partition_point(|s| s.offset <= at);
    match (i.checked_sub(1).and_then(|i| sorted.get(i)), sorted.get(i)) {
        (Some(left), Some(right)) => {
            let t = (at - left.offset) / (right.offset - left.offset);
            let l = rgba(&left.color);
            let r = rgba(&right.color);
            let (left_weight, right_weight) = (f32::from(l[3]) * (1.0 - t), f32::from(r[3]) * t);
            let alpha = left_weight + right_weight;
            hex(std::array::from_fn(|i| {
                let (left, right) = (f32::from(l[i]), f32::from(r[i]));
                if premultiplied && i < 3 && l[3] != r[3] && alpha > 0.0 {
                    ((left * left_weight + right * right_weight) / alpha).round() as u8
                } else {
                    (left + (right - left) * t).round() as u8
                }
            }))
        }
        (Some(stop), None) | (None, Some(stop)) => stop.color.clone(),
        (None, None) => "#888888".to_owned(),
    }
}

#[cfg(test)]
mod tests;
