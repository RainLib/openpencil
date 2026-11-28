//! Independent, detached geometry preview for an explicit box-space ramp.
//! Scene may render the draft roots, but Save and history see authored data.

use super::session;
use crate::walkers::find_node_mut;
use crate::{EditorState, NodeId};
use jian_ops_schema::node::{PathNode, PenNode};
use jian_ops_schema::style::{LinearBoxGeometry, LinearGradientBody, PenFill};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinearEndpoint {
    Start,
    End,
}

impl LinearEndpoint {
    fn index(self) -> usize {
        match self {
            Self::Start => 0,
            Self::End => 1,
        }
    }
}

/// Normalized geometry for paint, along with the exact input grip positions
/// in start/end order. The captured opposite grip is never reprojected
/// during drag. Reopening a file reconstructs it up to f64 round-off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinearEndpointPreview {
    pub endpoints: [[f64; 2]; 2],
    pub angle_deg: f64,
    pub geometry: LinearBoxGeometry,
}

#[derive(Clone, Debug)]
pub(super) struct EndpointDrag {
    endpoint: LinearEndpoint,
    start_end: [[f64; 2]; 2],
    revision: u64,
    original: Box<PathNode>,
    preview: Option<LinearEndpointPreview>,
}

fn path_and_fill(state: &EditorState) -> Option<(&PathNode, &LinearGradientBody)> {
    let PenNode::Path(path) = state.selected_node()? else {
        return None;
    };
    let PenFill::LinearGradient(fill) = path.fill.as_ref()?.first()? else {
        return None;
    };
    let geometry = fill.box_geometry?;
    (fill.angle.is_none_or(f64::is_finite)
        && geometry.center.into_iter().all(f64::is_finite)
        && geometry.length.is_finite()
        && geometry.length > 0.0)
        .then_some((path, fill))
}

/// The selected Path and its explicit first Linear fill belong to the
/// current Inspector session. Scene still decides where it can be hit.
pub fn endpoints_available(state: &EditorState) -> bool {
    session(state).is_some() && path_and_fill(state).is_some()
}

/// Capture the geometric pair in start/end order from the **live authored**
/// first fill's `LinearBoxGradient::box_endpoints`. Do not pass shader or
/// document-space endpoints, a held preview, or a pair from a stale scene.
/// Core validates the pair but leaves projection, pointer anchoring and
/// snapping to the caller. Starting does not write or normalize the fill.
pub fn begin_endpoint_drag(
    state: &mut EditorState,
    endpoint: LinearEndpoint,
    start_end: [[f64; 2]; 2],
) -> bool {
    if session(state).is_none_or(|ui| ui.drag.is_some() || ui.endpoint_drag.is_some())
        || invert(start_end).is_none()
    {
        return false;
    }
    let Some((path, _)) = path_and_fill(state) else {
        return false;
    };
    let drag = EndpointDrag {
        endpoint,
        start_end,
        revision: state.document_revision(),
        original: Box::new(path.clone()),
        preview: None,
    };
    let ui = state.ui.gradient_inspector.as_mut().unwrap();
    ui.canvas_hover = None;
    ui.endpoint_drag = Some(drag);
    true
}

/// The captured grip, even if selection or document changes have since made
/// it stale. This lets a host route move/release before ordinary selection
/// actions. `endpoint_preview` only exposes geometry while it still owns it.
pub fn endpoint_drag_kind(state: &EditorState) -> Option<LinearEndpoint> {
    let drag = state
        .ui
        .gradient_inspector
        .as_ref()?
        .endpoint_drag
        .as_ref()?;
    Some(drag.endpoint)
}

fn current(state: &EditorState) -> Option<(&EndpointDrag, &LinearGradientBody)> {
    // The session already checks generation, page, target and editability.
    let drag = session(state)?.endpoint_drag.as_ref()?;
    if drag.revision != state.document_revision() {
        return None;
    }
    let (path, fill) = path_and_fill(state)?;
    // Also reject raw same-ID Path/fill replacement without a revision.
    (path == drag.original.as_ref()).then_some((drag, fill))
}

/// Stage the moving grip's absolute normalized position. `true` means the
/// presentation changed (including discarding a stale capture). Invalid or
/// coincident points leave the last valid preview alone. Returning to the
/// exact captured point clears the draft and preserves the original fields.
pub fn update_endpoint_drag(state: &mut EditorState, point: [f64; 2]) -> bool {
    let Some((drag, fill)) = current(state) else {
        return cancel_endpoint_drag(state);
    };
    let index = drag.endpoint.index();
    let next = if point == drag.start_end[index] {
        None
    } else {
        let mut pair = drag.start_end;
        pair[index] = point;
        let Some(preview) = invert(pair) else {
            return false;
        };
        (fill.angle != Some(preview.angle_deg) || fill.box_geometry != Some(preview.geometry))
            .then_some(preview)
    };
    if drag.preview == next {
        return false;
    }
    state
        .ui
        .gradient_inspector
        .as_mut()
        .and_then(|ui| ui.endpoint_drag.as_mut())
        .unwrap()
        .preview = next;
    true
}

/// Read a changed, live draft only. A stationary grip uses the authored pose.
pub fn endpoint_preview(state: &EditorState) -> Option<LinearEndpointPreview> {
    current(state)?.0.preview
}

/// Forest for the existing Scene draft/preview path. Never install these
/// roots as the authored document. `None` means paint the authored scene.
pub fn endpoint_preview_roots(state: &EditorState) -> Option<Vec<PenNode>> {
    let preview = endpoint_preview(state)?;
    let mut roots = state.active_children().to_vec();
    write_pose(&mut roots, &state.selection.anchor, preview)?;
    Some(roots)
}

/// Settle the gesture and, if the changed draft still owns its target, write
/// only the two pose fields with one history entry. Returns whether there was
/// a captured gesture to end, not whether it wrote a revision. Call this
/// before closing the session when the input policy is commit-on-close.
pub fn finish_endpoint_drag(state: &mut EditorState) -> bool {
    let preview = endpoint_preview(state);
    if take_drag(state).is_none() {
        return false;
    }
    if let Some(preview) = preview {
        let before = state.snapshot_for_history();
        let target = state.selection.anchor.clone();
        if write_pose(state.active_children_mut(), &target, preview).is_some() {
            state.ui.gradient_inspector.as_mut().unwrap().inserted = None;
            state.history_push_past(before);
        }
    }
    true
}

/// Drop the draft, even if the owner is now stale. Nothing to restore into
/// the live document, its replacement, or a different selected layer.
pub fn cancel_endpoint_drag(state: &mut EditorState) -> bool {
    take_drag(state).is_some()
}

fn take_drag(state: &mut EditorState) -> Option<EndpointDrag> {
    state.ui.gradient_inspector.as_mut()?.endpoint_drag.take()
}

fn write_pose(
    roots: &mut [PenNode],
    target: &NodeId,
    preview: LinearEndpointPreview,
) -> Option<()> {
    let PenNode::Path(path) = find_node_mut(roots, target)? else {
        return None;
    };
    let PenFill::LinearGradient(fill) = path.fill.as_mut()?.first_mut()? else {
        return None;
    };
    fill.box_geometry?;
    fill.angle = Some(preview.angle_deg);
    fill.box_geometry = Some(preview.geometry);
    Some(())
}

fn invert(endpoints: [[f64; 2]; 2]) -> Option<LinearEndpointPreview> {
    if !endpoints.into_iter().flatten().all(f64::is_finite) {
        return None;
    }
    let [a, b] = endpoints;
    let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
    let length = dx.hypot(dy);
    if !length.is_finite() || length * 0.5 == 0.0 {
        return None;
    }
    let center = [a[0].midpoint(b[0]), a[1].midpoint(b[1])];
    // A positive distance can still collapse to one representable point
    // when neither half-displacement survives rounding at the midpoint.
    let [x, y] = center;
    if x - dx * 0.5 == x + dx * 0.5 && y - dy * 0.5 == y + dy * 0.5 {
        return None;
    }
    let angle = dx.atan2(-dy).to_degrees().rem_euclid(360.0);
    // Floating-point rem_euclid can round a very small negative angle up
    // to 360. Use an ordinary positive zero for the canonical wire value.
    let angle_deg = if angle == 360.0 || angle == 0.0 {
        0.0
    } else {
        angle
    };
    Some(LinearEndpointPreview {
        endpoints,
        angle_deg,
        geometry: LinearBoxGeometry { center, length },
    })
}

#[cfg(test)]
#[path = "endpoints_tests.rs"]
mod tests;
