//! Shared Linear canvas overlay. Color stops sample the actual paint ramp.
//! Explicit box-space fills also expose two independent white grips.

use crate::layout_scene::{
    LayoutScene, LinearBoxGradient, NodeKind, SceneFillLayer, SceneGradient, SceneNode,
};
use crate::widgets::{
    host_canvas_geometry as canvas, rotation_corner_at_point, selection_handle_at_point, PaintCx,
};
use crate::{Color, Point2D, Rect, Theme};
use jian_ops_schema::node::PenNode;
use op_editor_core::primary_gradient::{self as model, GradientDragKind};
use op_editor_core::{EditorState, PropertyTab, Tool, Viewport};

#[path = "canvas_endpoint.rs"]
mod endpoint;
pub use endpoint::{
    cursor as endpoint_cursor, press as press_endpoint, EndpointPointer, EndpointPress,
};
pub use jian_core::CursorHint as EndpointCursor;

const CONNECTOR: f32 = 18.0;
const GRIP_RADIUS: f32 = 7.0;

#[derive(Clone, Copy, Debug)]
struct Ramp {
    start: Point2D,
    end: Point2D,
    // The authored guide and the actual shader line can differ on an
    // explicit non-square box. Pointer positions sample the latter.
    projection: [Point2D; 2],
    box_endpoints: Option<[[f64; 2]; 2]>,
}

impl Ramp {
    fn from_bounds(bounds: Rect, angle: f32) -> Option<Self> {
        if !bounds.origin.is_finite()
            || !bounds.size.is_finite()
            || bounds.size.min_element() <= 0.0
            || !angle.is_finite()
        {
            return None;
        }
        // The legacy CanvasKit and Skia shaders both use the same
        // centered ellipse. Project onto its *physical* displacement,
        // not onto the normalized coordinates of Pen's different form.
        let (sin, cos) = (angle - 90.0).to_radians().sin_cos();
        let center = bounds.origin + bounds.size * 0.5;
        let half = Point2D::new(cos, sin) * bounds.size * 0.5;
        let start = center - half;
        let end = center + half;
        Self::with_projection(start, end, [start, end])
    }

    fn from_box(bounds: Rect, ramp: LinearBoxGradient) -> Option<Self> {
        let points = ramp.box_endpoints()?;
        let [start, end] = Self::box_to_doc(bounds, points);
        let projection = ramp
            .shader_endpoints(bounds)?
            .map(|[x, y]| Point2D::new(x as f32, y as f32));
        let mut rendered = Self::with_projection(start, end, projection)?;
        rendered.box_endpoints = Some(points);
        Some(rendered)
    }

    fn box_to_doc(bounds: Rect, points: [[f64; 2]; 2]) -> [Point2D; 2] {
        points.map(|[x, y]| {
            Point2D::new(
                (f64::from(bounds.origin.x) + x * f64::from(bounds.size.x)) as f32,
                (f64::from(bounds.origin.y) + y * f64::from(bounds.size.y)) as f32,
            )
        })
    }

    fn with_projection(start: Point2D, end: Point2D, projection: [Point2D; 2]) -> Option<Self> {
        let present = |len: f32| len.is_finite() && len > 0.0;
        (present((end - start).length_squared())
            && present((projection[1] - projection[0]).length_squared()))
        .then_some(Self {
            start,
            end,
            projection,
            box_endpoints: None,
        })
    }

    fn project(self, origin: Point2D, zoom: f32) -> Self {
        Self {
            start: origin + self.start * zoom,
            end: origin + self.end * zoom,
            projection: self.projection.map(|p| origin + p * zoom),
            box_endpoints: self.box_endpoints,
        }
    }

    fn fraction(self, point: Point2D) -> f32 {
        let [start, end] = self.projection;
        let direction = end - start;
        (point - start).dot(direction) / direction.length_squared()
    }

    fn anchor(self, fraction: f32) -> Point2D {
        self.start.lerp(self.end, fraction.clamp(0.0, 1.0))
    }

    fn grip(self, fraction: f32) -> Point2D {
        let d = (self.end - self.start).normalize_or_zero();
        self.anchor(fraction) + Point2D::new(-d.y, d.x) * CONNECTOR
    }
}

fn on_canvas(state: &EditorState) -> bool {
    let ui = &state.editor_ui;
    model::session(state).is_some()
        && state.tool == Tool::Select
        && ui.professional_canvas_visible()
        && ui.property_tab == PropertyTab::Design
        && !ui.comments.mode
        && ui.image_crop_editing.is_none()
        && state.ui.text_editing.is_none()
        && state.ui.pen_in_progress.is_none()
        && matches!(state.selected_node(), Some(PenNode::Path(_)))
}

/// Capture before the host's press ladder. Dismissing a picker must not
/// send the *same* press through to a newly exposed canvas stop.
pub fn allows_input(state: &EditorState, now: u64) -> bool {
    on_canvas(state)
        && model::session(state).is_some_and(|ui| {
            ui.nested_stop.is_none() && ui.format_menu.is_none() && !ui.type_menu_open
        })
        && !crate::widgets::editor_menus::higher_surface(state, now)
        && state.editor_ui.layer_context_menu.is_none()
        && state.ui.path_anchor_menu.is_none()
}

fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let origin = a.origin.max(b.origin);
    let end = (a.origin + a.size).min(b.origin + b.size);
    let size = end - origin;
    (size.min_element() > 0.0).then_some(Rect { origin, size })
}

fn resolve_path<'a>(
    siblings: &'a [SceneNode],
    id: &str,
    clip: Option<Rect>,
) -> Option<(&'a SceneNode, Option<Rect>)> {
    // A sibling mask can suppress arbitrary parts of the ramp. Don't
    // present editable chrome over a potentially unpainted selection.
    if siblings
        .iter()
        .any(|node| !node.hidden && node.mask_type.is_some())
    {
        return None;
    }
    for node in siblings {
        if node.hidden
            || node.locked
            || node.rotation.abs() > f32::EPSILON
            || node.flip_x
            || node.flip_y
            || node.opacity <= 0.0
            || node.composite_opacity <= 0.0
        {
            continue;
        }
        if node.id == id {
            if clip.is_none_or(|parent| intersect(parent, node.bounds).is_some()) {
                return Some((node, clip));
            }
            return None;
        }
        let clip = if node.clip_content {
            // The first slice clips to rectangular ancestor bounds only.
            if node.corner_radius > 0.0
                || node
                    .corner_radii
                    .is_some_and(|r| r.into_iter().any(|v| v > 0.0))
            {
                continue;
            }
            let Some(next) = clip.map_or(Some(node.bounds), |c| intersect(c, node.bounds)) else {
                continue;
            };
            Some(next)
        } else {
            clip
        };
        if let Some(hit) = resolve_path(node.visible_children(), id, clip) {
            return Some(hit);
        }
    }
    None
}

fn resolved<'a>(
    state: &EditorState,
    scene: &'a LayoutScene,
) -> Option<(&'a SceneNode, Ramp, Option<Rect>, bool)> {
    if !on_canvas(state) {
        return None;
    }
    let (node, clip) = resolve_path(
        &scene.active_page()?.children,
        state.selection.anchor.as_str(),
        None,
    )?;
    if !matches!(node.kind, NodeKind::Path) {
        return None;
    }
    let gradient = match node.fill_layers.first() {
        Some(SceneFillLayer::Gradient { gradient, .. }) => gradient,
        None => node.gradient.as_ref()?,
        _ => return None,
    };
    let (ramp, opacity, stops) = match gradient {
        SceneGradient::Linear {
            angle_deg,
            opacity,
            stops,
        } => (Ramp::from_bounds(node.bounds, *angle_deg), opacity, stops),
        SceneGradient::BoxLinear {
            ramp,
            opacity,
            stops,
        } => (Ramp::from_box(node.bounds, *ramp), opacity, stops),
        _ => return None,
    };
    if *opacity <= 0.0 || stops.len() < 2 || !stops.iter().any(|stop| stop.color.a > 0.0) {
        return None;
    }
    let ramp = ramp?;
    let authored = model::stops(state)?;
    let colors = model::canvas_stops_supported(authored)
        && (model::drag_kind(state) == Some(GradientDragKind::CanvasPosition)
            || authored.len() == stops.len());
    (colors || endpoint::pair(state, ramp).is_some()).then_some((node, ramp, clip, colors))
}

/// True fill containment, without the general Path hit-test's stroke
/// padding. The imported SVG contours live in normalized bounds space.
fn winding(points: &[Point2D], p: Point2D) -> i32 {
    points
        .iter()
        .copied()
        .zip(points.iter().copied().cycle().skip(1))
        .filter(|(a, b)| {
            (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y)
        })
        .map(|(a, b)| if b.y > a.y { 1 } else { -1 })
        .sum()
}

fn contains_fill(node: &SceneNode, point: Point2D) -> bool {
    let offset = point - node.bounds.origin;
    if !node.bounds.contains(point)
        || offset.min_element() <= 0.0
        || (node.bounds.size - offset).min_element() <= 0.0
    {
        return false;
    }
    if let Some(contours) = node.svg_hit_contours.as_deref() {
        let q = offset / node.bounds.size;
        let n = contours.iter().map(|c| winding(&c.points, q)).sum::<i32>();
        return if node.even_odd_fill {
            n & 1 != 0
        } else {
            n != 0
        };
    }
    let path = jian_scene::path_geometry::flatten_path_points(node);
    node.path_closed && winding(path.as_slice(), point) & 1 != 0
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Grip(usize),
    Insert(f32),
}

fn hit(
    state: &EditorState,
    scene: &LayoutScene,
    size: (f32, f32),
    point: Point2D,
    now: u64,
) -> Option<(Hit, f32)> {
    if !allows_input(state, now)
        || model::drag_kind(state).is_some()
        || model::endpoint_drag_kind(state).is_some()
    {
        return None;
    }
    let doc = canvas::canvas_doc_point(state, point.x, point.y, size.0, size.1)?;
    let (node, ramp, clip, colors) = resolved(state, scene)?;
    if !colors || clip.is_some_and(|c| !c.contains(doc)) {
        return None;
    }
    let fraction = ramp.fraction(doc);
    if !fraction.is_finite() {
        return None;
    }
    let zoom = state.viewport.zoom;
    let page = canvas::canvas_rect(state, size.0, size.1);
    let origin = page.origin + Point2D::new(state.viewport.pan_x, state.viewport.pan_y);
    let screen = ramp.project(origin, zoom);
    if endpoint::pair(state, ramp).is_some() && endpoint::target(screen, point).is_some() {
        return None;
    }
    let stops = model::stops(state)?;
    let active = model::session(state)?.active_stop;
    let grip_at = |i: usize| {
        stops.get(i).is_some_and(|s| {
            screen.grip(s.offset).distance_squared(point) <= GRIP_RADIUS * GRIP_RADIUS
        })
    };
    if let Some(i) = active
        .filter(|i| grip_at(*i))
        .or_else(|| (0..stops.len()).rev().find(|i| grip_at(*i)))
    {
        return Some((Hit::Grip(i), fraction));
    }
    (contains_fill(node, doc)
        && selection_handle_at_point(page, scene, state, point).is_none()
        && rotation_corner_at_point(page, scene, state, point).is_none()
        && scene.node_at_doc_point(doc, zoom).as_deref() == Some(node.id.as_str()))
    .then_some((Hit::Insert(fraction.clamp(0.0, 1.0)), fraction))
}

pub fn press(
    state: &mut EditorState,
    scene: &LayoutScene,
    size: (f32, f32),
    point: Point2D,
    now: u64,
    grips_only: bool,
) -> bool {
    press_with_anchor(state, scene, size, (point, point), now, grips_only)
}

/// On Web the physical hit can be fractional, while the existing drag
/// bridge measures precise travel relative to the compatibility down event.
pub fn press_with_anchor(
    state: &mut EditorState,
    scene: &LayoutScene,
    size: (f32, f32),
    points: (Point2D, Point2D),
    now: u64,
    grips_only: bool,
) -> bool {
    let (point, travel_anchor) = points;
    let Some((candidate, _)) = hit(state, scene, size, point, now) else {
        return false;
    };
    if grips_only != matches!(candidate, Hit::Grip(_)) {
        return false;
    }
    // Reuse the existing focus commit rule, before capturing history so
    // the drag cannot merge with an unrelated Inspector text edit.
    super::flow::commit(state);
    let Some((hit, mut origin)) = hit(state, scene, size, point, now) else {
        return true;
    };
    if grips_only != matches!(hit, Hit::Grip(_)) {
        return true;
    }
    if travel_anchor != point {
        let Some((_, ramp, _, _)) = resolved(state, scene) else {
            return true;
        };
        let anchor = canvas::canvas_doc_point_unclamped(state, travel_anchor.x, travel_anchor.y);
        origin = ramp.fraction(anchor);
    }
    let started = match hit {
        Hit::Grip(i) => model::begin_drag(state, GradientDragKind::CanvasPosition, i),
        Hit::Insert(t) => model::begin_canvas_insert(state, t),
    };
    if started {
        let ui = state.ui.gradient_inspector.as_mut().unwrap();
        ui.canvas_drag_origin = origin;
        ui.swatch_focus = None;
        state.editor_ui.last_canvas_click = None;
    }
    started
}

pub fn take_hover(state: &mut EditorState) -> Option<f32> {
    state.ui.gradient_inspector.as_mut()?.canvas_hover.take()
}

pub fn hover(
    state: &mut EditorState,
    scene: &LayoutScene,
    size: (f32, f32),
    point: Point2D,
    now: u64,
) {
    if let Some((Hit::Insert(fraction), _)) = hit(state, scene, size, point, now) {
        state.ui.gradient_inspector.as_mut().unwrap().canvas_hover = Some(fraction);
    }
}

pub fn drag(state: &mut EditorState, scene: &LayoutScene, point: Point2D, now: u64) -> bool {
    let Some((_, ramp, _, true)) = resolved(state, scene).filter(|_| allows_input(state, now))
    else {
        return model::cancel_drag(state);
    };
    let p = canvas::canvas_doc_point_unclamped(state, point.x, point.y);
    let delta = ramp.fraction(p) - model::session(state).unwrap().canvas_drag_origin;
    model::update_drag(state, delta, 0.0)
}

pub fn can_finish(state: &EditorState, scene: &LayoutScene, now: u64) -> bool {
    allows_input(state, now) && resolved(state, scene).is_some_and(|(_, _, _, colors)| colors)
}

pub(crate) struct Overlay {
    ramp: Ramp,
    clip: Option<Rect>,
    stops: Vec<(f32, Color)>,
    active: Option<usize>,
    preview: Option<(f32, Color)>,
    white_endpoints: bool,
}

fn color([r, g, b, a]: [u8; 4]) -> Color {
    Color::rgb_u8(r, g, b).with_alpha(f32::from(a) / 255.0)
}

impl Overlay {
    pub(crate) fn from_editor(state: &EditorState, scene: &LayoutScene) -> Option<Self> {
        let (node, mut ramp, clip, colors) = resolved(state, scene)?;
        let ui = model::session(state)?;
        let white_endpoints = endpoint::pair(state, ramp).is_some();
        if let Some(held) = model::endpoint_preview(state).filter(|_| white_endpoints) {
            [ramp.start, ramp.end] = Ramp::box_to_doc(node.bounds, held.endpoints);
        }
        Some(Self {
            ramp,
            clip,
            stops: if colors {
                model::stops(state)?
                    .iter()
                    .map(|s| (s.offset, color(model::rgba(&s.color))))
                    .collect()
            } else {
                Vec::new()
            },
            active: ui.active_stop,
            preview: ui
                .canvas_hover
                .filter(|_| colors && ui.nested_stop.is_none() && !ui.type_menu_open)
                .and_then(|t| model::sample_stop_color(state, t).map(|c| (t, color(c)))),
            white_endpoints,
        })
    }

    pub(crate) fn paint(&self, cx: &mut PaintCx<'_>, rect: Rect, camera: &Viewport, theme: &Theme) {
        let origin = rect.origin + Point2D::new(camera.pan_x, camera.pan_y);
        let ramp = self.ramp.project(origin, camera.zoom);
        cx.backend.save();
        if let Some(clip) = self.clip {
            cx.backend.clip_rect(Rect {
                origin: origin + clip.origin * camera.zoom,
                size: clip.size * camera.zoom,
            });
        }
        const GUIDE: Color = Color::rgb_u8(233, 239, 246);
        cx.backend
            .stroke_line(ramp.start, ramp.end, Color::BLACK, 2.0);
        cx.backend.stroke_line(ramp.start, ramp.end, GUIDE, 1.0);
        let mut stop = |t, swatch, selected, preview| {
            let point = ramp.grip(t);
            let outer = Rect::xywh(
                point.x - GRIP_RADIUS,
                point.y - GRIP_RADIUS,
                2.0 * GRIP_RADIUS,
                2.0 * GRIP_RADIUS,
            );
            let inner = Rect::xywh(point.x - 5.0, point.y - 5.0, 10.0, 10.0);
            let ring = if selected { theme.primary } else { GUIDE };
            let opacity = if preview { 0.68 } else { 1.0 };
            cx.backend
                .stroke_line(ramp.anchor(t), point, ring.with_alpha(opacity), 1.0);
            cx.backend.fill_oval(outer, ring.with_alpha(opacity));
            cx.backend.fill_oval(inner, swatch);
        };
        for (i, &(t, swatch)) in self.stops.iter().enumerate() {
            if Some(i) != self.active {
                stop(t, swatch, false, false);
            }
        }
        if let Some(&(t, swatch)) = self.active.and_then(|i| self.stops.get(i)) {
            stop(t, swatch, true, false);
        }
        if let Some((t, swatch)) = self.preview {
            stop(t, swatch, false, true);
        }
        if self.white_endpoints {
            endpoint::paint_controls(cx, ramp.start, ramp.end);
        }
        cx.backend.restore();
    }
}

#[cfg(test)]
#[path = "canvas_tests.rs"]
mod tests;
