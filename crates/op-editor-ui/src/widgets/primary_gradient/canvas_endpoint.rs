//! Hit and drag policy for the explicit normalized Linear white grips.
//! R138 measures untransformed Paths at 100% at 1100 and 760 CSS px wide.
//! Each grip uses selected-box Y landmarks within a strict 5 CSS px with
//! object snapping enabled, including held Shift. There is no grid rounding,
//! X snap, midpoint translation, or inference about rotated hit slop.

use super::{allows_input, canvas, resolved, Ramp};
use crate::layout_scene::LayoutScene;
use crate::widgets::PaintCx;
use crate::{Color, Point2D, Rect};
use jian_core::CursorHint;
use op_editor_core::primary_gradient::{self as model, LinearEndpoint};
use op_editor_core::EditorState;

const WHITE_HIT_RADIUS: f32 = 10.0;
const GUIDE_HIT_RADIUS: f32 = 1.0;
const SNAP_Y_CSS: f64 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
    Grip(LinearEndpoint),
    Guide,
}

pub(super) fn pair(state: &EditorState, ramp: Ramp) -> Option<[[f64; 2]; 2]> {
    let pair = ramp.box_endpoints?;
    model::endpoints_available(state).then_some(pair)
}

pub(super) fn target(screen: Ramp, point: Point2D) -> Option<Target> {
    let start = point.distance_squared(screen.start);
    let end = point.distance_squared(screen.end);
    if start.min(end) <= WHITE_HIT_RADIUS * WHITE_HIT_RADIUS {
        return Some(Target::Grip(if start <= end {
            LinearEndpoint::Start
        } else {
            LinearEndpoint::End
        }));
    }
    let line = screen.end - screen.start;
    let t = (point - screen.start).dot(line) / line.length_squared();
    ((0.0..=1.0).contains(&t)
        && point.distance_squared(screen.start + line * t) <= GUIDE_HIT_RADIUS * GUIDE_HIT_RADIUS)
        .then_some(Target::Guide)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ScreenBox {
    origin: Point2D,
    size: Point2D,
}

impl ScreenBox {
    fn new(bounds: Rect, stage_with_pan: Point2D, zoom: f32) -> Option<Self> {
        let origin = stage_with_pan + bounds.origin * zoom;
        let size = bounds.size * zoom;
        (origin.is_finite() && size.is_finite() && size.min_element() > 0.0)
            .then_some(Self { origin, size })
    }
}

fn projection_origin(state: &EditorState, size: (f32, f32)) -> Point2D {
    canvas::canvas_rect(state, size.0, size.1).origin
        + Point2D::new(state.viewport.pan_x, state.viewport.pan_y)
}

#[derive(Clone, Copy, Debug)]
pub struct EndpointPointer {
    endpoint: LinearEndpoint,
    start_end: [[f64; 2]; 2],
    screen_box: ScreenBox,
    grip_y: f32,
    press: Point2D,
}

impl EndpointPointer {
    pub fn can_continue(
        self,
        state: &EditorState,
        scene: &LayoutScene,
        size: (f32, f32),
        now: u64,
    ) -> bool {
        if model::endpoint_drag_kind(state) != Some(self.endpoint) || !allows_input(state, now) {
            return false;
        }
        let Some((node, ramp, _, _)) = resolved(state, scene) else {
            return false;
        };
        // An unresolved or changed hit pose ends capture. Scene input comes
        // from the live authored layout, not the detached paint preview.
        pair(state, ramp) == Some(self.start_end)
            && ScreenBox::new(
                node.bounds,
                projection_origin(state, size),
                state.viewport.zoom,
            ) == Some(self.screen_box)
    }

    fn normalized_point(self, pointer: Point2D, snap_to_objects: bool) -> [f64; 2] {
        let origin = match self.endpoint {
            LinearEndpoint::Start => self.start_end[0],
            LinearEndpoint::End => self.start_end[1],
        };
        let dx = f64::from(pointer.x) - f64::from(self.press.x);
        let dy = f64::from(pointer.y) - f64::from(self.press.y);
        if dx == 0.0 && dy == 0.0 {
            // Keep an authored fractional endpoint exactly on a click or a
            // retrace, even when it already lies inside the snap radius.
            return origin;
        }
        let width = f64::from(self.screen_box.size.x);
        let height = f64::from(self.screen_box.size.y);
        let raw = [origin[0] + dx / width, origin[1] + dy / height];
        // Distances are from the painted grip's unsnapped CSS travel. Tiny
        // cos(90°) error in the authored normalized pair must not turn a
        // factual 5px event into a 4.999999px snap against the top edge.
        let local_y = f64::from(self.grip_y) - f64::from(self.screen_box.origin.y) + dy;
        [
            raw[0],
            if snap_to_objects {
                snap_y(raw[1], local_y, height)
            } else {
                raw[1]
            },
        ]
    }

    /// Hosts give this the same precise travel used for canvas Move on Web.
    /// The core keeps the opposite endpoint, revision and Path ownership.
    pub fn update(self, state: &mut EditorState, pointer: Point2D) -> bool {
        let point = self.normalized_point(pointer, state.editor_ui.agent_settings.snap_to_objects);
        model::update_endpoint_drag(state, point)
    }
}

fn snap_y(raw: f64, local_y_css: f64, height_css: f64) -> f64 {
    [0.0, 0.5, 1.0]
        .into_iter()
        .map(|landmark| ((local_y_css - landmark * height_css).abs(), landmark))
        .filter(|(distance, _)| *distance < SNAP_Y_CSS)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(raw, |(_, landmark)| landmark)
}

fn white_hit(
    state: &EditorState,
    scene: &LayoutScene,
    size: (f32, f32),
    point: Point2D,
    now: u64,
) -> Option<(Target, [[f64; 2]; 2], ScreenBox, Ramp)> {
    if !allows_input(state, now)
        || model::drag_kind(state).is_some()
        || model::endpoint_drag_kind(state).is_some()
    {
        return None;
    }
    let doc = canvas::canvas_doc_point(state, point.x, point.y, size.0, size.1)?;
    let (node, ramp, clip, _) = resolved(state, scene)?;
    let points = pair(state, ramp)?;
    if clip.is_some_and(|c| !c.contains(doc)) {
        return None;
    }
    let origin = projection_origin(state, size);
    let screen = ramp.project(origin, state.viewport.zoom);
    let bounds = ScreenBox::new(node.bounds, origin, state.viewport.zoom)?;
    Some((target(screen, point)?, points, bounds, screen))
}

pub fn cursor(
    state: &EditorState,
    scene: &LayoutScene,
    size: (f32, f32),
    point: Point2D,
    now: u64,
) -> Option<CursorHint> {
    Some(match white_hit(state, scene, size, point, now)?.0 {
        Target::Grip(_) => CursorHint::Grab,
        Target::Guide => CursorHint::Default,
    })
}

pub enum EndpointPress {
    Pass,
    Handled,
    Captured(EndpointPointer),
}

pub fn press(
    state: &mut EditorState,
    scene: &LayoutScene,
    size: (f32, f32),
    points: (Point2D, Point2D),
    now: u64,
    shift: bool,
) -> EndpointPress {
    let (point, travel_anchor) = points;
    let Some((hit, _, _, _)) = white_hit(state, scene, size, point, now) else {
        return EndpointPress::Pass;
    };
    if hit == Target::Guide && shift {
        return EndpointPress::Pass;
    }
    super::super::flow::commit(state);
    let Some((hit, start_end, screen_box, screen)) = white_hit(state, scene, size, point, now)
    else {
        return EndpointPress::Handled;
    };
    let Target::Grip(endpoint) = hit else {
        // Pen's white midpoint dismisses as a blank press. It must not be
        // passed down to the coincident top-edge node resize or insertion.
        model::close(state);
        op_editor_core::host_press_transitions::clear_selection_on_empty_canvas_press(state, shift);
        state.editor_ui.last_canvas_click = None;
        return EndpointPress::Handled;
    };
    if !model::begin_endpoint_drag(state, endpoint, start_end) {
        return EndpointPress::Handled;
    }
    state.ui.gradient_inspector.as_mut().unwrap().swatch_focus = None;
    state.editor_ui.last_canvas_click = None;
    EndpointPress::Captured(EndpointPointer {
        endpoint,
        start_end,
        screen_box,
        grip_y: match endpoint {
            LinearEndpoint::Start => screen.start.y,
            LinearEndpoint::End => screen.end.y,
        },
        press: travel_anchor,
    })
}

pub(super) fn paint_controls(cx: &mut PaintCx<'_>, start: Point2D, end: Point2D) {
    for p in [start, end] {
        let ring = |r: f32| Rect::xywh(p.x - r, p.y - r, 2.0 * r, 2.0 * r);
        cx.backend.fill_oval(ring(6.5), Color::rgb_u8(41, 41, 44));
        cx.backend.fill_oval(ring(5.75), Color::WHITE);
        cx.backend
            .stroke_oval(ring(4.4), Color::rgb_u8(162, 165, 167), 0.9);
    }
}

#[cfg(test)]
#[path = "canvas_endpoint_tests.rs"]
mod tests;
