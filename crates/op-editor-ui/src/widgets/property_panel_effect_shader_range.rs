//! Absolute pointer track and readout for reflected Shader Effect scalars.

use op_editor_core::pen_glsl::{Parameter, ParameterKind};

use super::shader_geometry::{Element, Part};
use super::shader_loaded::View;
use super::{clear_header_focus, model, take_header_focus, EditorState, NavigationHost};
use crate::{Point2D, Rect};

const EDGE: f32 = 8.0;
// Pen's numeric inputs were 3ch (Rows) and 4ch (Gain/Source colour).
const DIGIT_WIDTH: f32 = 7.0;
const STOPS: f64 = 100.0;

#[derive(Clone, Copy)]
pub(super) struct Range {
    min: f64,
    max: f64,
    integer: bool,
}

impl Range {
    pub(super) fn new(parameter: &Parameter) -> Option<Self> {
        let [min, max] = parameter.range?.map(f64::from);
        let integer = parameter.kind == ParameterKind::Integer;
        (min.is_finite()
            && max.is_finite()
            && min < max
            && (parameter.kind == ParameterKind::Float || integer && min.ceil() <= max.floor()))
        .then_some(Self { min, max, integer })
    }

    pub(super) fn fraction(self, value: f64) -> f32 {
        ((value - self.min) / (self.max - self.min)).clamp(0.0, 1.0) as f32
    }

    pub(super) fn point_value(self, [left, width]: [f32; 2], x: f32) -> Option<f32> {
        let usable = f64::from(width - 2.0 * EDGE);
        if !x.is_finite() || usable <= 0.0 {
            return None;
        }
        let offset = f64::from(x) - f64::from(left) - f64::from(EDGE);
        // The guarded witness fits 100 steps in the normalized track, not
        // whole-number storage for the float uniforms that display like Rows.
        let fraction = (offset.clamp(0.0, usable) / usable * STOPS).round() / STOPS;
        let value = self.min + fraction * (self.max - self.min);
        Some(if self.integer {
            value.round().clamp(self.min.ceil(), self.max.floor()) as f32
        } else {
            value as f32
        })
    }

    pub(super) fn display(self, value: f64) -> String {
        if self.integer || self.max - self.min >= STOPS {
            format!("{value:.0}")
        } else {
            format!("{value:.2}")
        }
    }

    fn number_rect(self, row: Rect) -> Rect {
        let digits = self
            .display(self.min)
            .len()
            .max(self.display(self.max).len());
        let width = (digits as f32 * DIGIT_WIDTH).min(row.size.x * 0.37 - EDGE);
        Rect::xywh(
            row.origin.x + row.size.x - EDGE - width,
            row.origin.y,
            width,
            row.size.y,
        )
    }
}

pub(super) fn number_rect(view: &View, element: Element) -> Option<Rect> {
    let Element::Parameter(i, Part::Value) = element else {
        return None;
    };
    let range = Range::new(view.parameter(i))?;
    Some(range.number_rect(view.control(element)))
}

/// A press over the number follows the real draft path. The rest of the
/// track captures this parameter, not the row under subsequent motion.
pub(super) fn press(
    state: &mut EditorState,
    view: &View,
    element: Element,
    point: Point2D,
) -> bool {
    let Element::Parameter(i, Part::Value) = element else {
        return false;
    };
    let Some(range) = Range::new(view.parameter(i)) else {
        return false;
    };
    let rect = view.control(element);
    if range.number_rect(rect).contains(point) {
        return false;
    }
    let track = [rect.origin.x, rect.size.x];
    let Some(value) = range.point_value(track, point.x) else {
        return false;
    };
    if model::begin_shader_range(state, i, track, value) {
        clear_header_focus(state);
        take_header_focus(state);
        state
            .ui
            .inner_shadow_inspector
            .as_mut()
            .unwrap()
            .shader_picker
            .focus = Some(element.key());
    }
    true
}

pub fn moved(host: &mut (impl NavigationHost + ?Sized), x: f32) -> Option<bool> {
    let state = host.navigation_state();
    let (parameter, track) = model::shader_range_track(state)?;
    let value = Range::new(parameter)?.point_value(track, x)?;
    let changed = model::update_shader_range(state, value);
    if changed {
        host.navigation_invalidate();
    }
    Some(changed)
}

pub fn finish(host: &mut (impl NavigationHost + ?Sized)) -> bool {
    let finished = model::finish_shader_range(host.navigation_state());
    if finished {
        host.navigation_invalidate();
    }
    finished
}

pub fn cancel(host: &mut (impl NavigationHost + ?Sized)) -> bool {
    let cancelled = model::cancel_shader_range(host.navigation_state());
    if cancelled {
        host.navigation_invalidate();
    }
    cancelled
}
