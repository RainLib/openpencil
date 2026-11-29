//! Dispatch inset shadows through the existing clipped SVG-path op on both
//! Skia and CanvasKit. These paths are paint geometry, never document data.

use std::borrow::Cow;
use std::cell::OnceCell;
use std::fmt::Write as _;

use super::{
    flatten_path_points, node_world_rect, regular_polygon_points, scaled_non_uniform_corner_radii,
    shapes, world_path_points, Effect, NodeKind, PaintCx, PaintNodeOptions, Point2D, Rect,
    SceneNode, MIN_VISIBLE_EFFECT_DEVICE_PX,
};
use crate::layout_scene::DropShadow;

const BOX: &str = "M0 0H1V1H0Z";
const OVAL: &str = "M0 .5 A.5 .5 0 1 0 1 .5 A.5 .5 0 1 0 0 .5 Z";

pub(super) struct Silhouette<'a> {
    path: Cow<'a, str>,
    bounds: Rect,
    even_odd: bool,
}

impl<'a> Silhouette<'a> {
    pub(super) fn svg(path: &'a str, bounds: Rect, even_odd: bool) -> Self {
        Self {
            path: Cow::Borrowed(path),
            bounds,
            even_odd,
        }
    }

    pub(super) fn oval(bounds: Rect) -> Option<Self> {
        finite_area(bounds).then(|| Self::svg(OVAL, bounds, false))
    }

    pub(super) fn box_shape(node: &SceneNode, bounds: Rect, zoom: f32) -> Option<Self> {
        if !finite_area(bounds) {
            return None;
        }
        let radius = node.corner_radius * zoom;
        // Solid legacy fills use a sharp rect below this threshold. Rich
        // fills and images still accept individual radii in that case.
        let corners = (radius > 0.5
            || !node.fill_layers.is_empty()
            || node.image_src.is_some()
            || node.gradient.is_some()
            || node.shader.is_some())
        .then(|| scaled_non_uniform_corner_radii(node, zoom))
        .flatten()
        .unwrap_or([if radius > 0.5 { radius } else { 0.0 }; 4]);
        let path = rounded_box_path(bounds.size, corners);
        Some(Self {
            path,
            bounds,
            even_odd: false,
        })
    }

    /// The fitted path op maps a path's tight bounds to the supplied rect.
    /// Use the actual point extrema, not the nominal node box, or a triangle
    /// or an offset path would be stretched past its authored silhouette.
    pub(super) fn polygon(points: &[Point2D]) -> Option<Self> {
        if points.len() < 3 {
            return None;
        }
        let (mut min, mut max) = (points[0], points[0]);
        for pt in points {
            if !pt.x.is_finite() || !pt.y.is_finite() {
                return None;
            }
            min.x = min.x.min(pt.x);
            min.y = min.y.min(pt.y);
            max.x = max.x.max(pt.x);
            max.y = max.y.max(pt.y);
        }
        let bounds = Rect {
            origin: min,
            size: max - min,
        };
        if !finite_area(bounds) {
            return None;
        }
        let mut path = String::new();
        for (index, pt) in points.iter().enumerate() {
            let command = if index == 0 { 'M' } else { 'L' };
            let x = (pt.x - min.x) / bounds.size.x;
            let y = (pt.y - min.y) / bounds.size.y;
            let _ = write!(path, "{command}{x} {y}");
        }
        path.push('Z');
        Some(Self {
            path: Cow::Owned(path),
            bounds,
            even_odd: false,
        })
    }

    fn paint(&self, cx: &mut PaintCx<'_>, shadow: &DropShadow, zoom: f32) {
        // The backend clips to this same silhouette and applies DstOut only
        // to a fresh shadow layer. Neither operation modifies the backdrop.
        cx.backend.fill_inner_shadow_svg_path_with_fill_rule(
            &self.path,
            self.bounds,
            shadow.offset_x * zoom,
            shadow.offset_y * zoom,
            shadow.blur * zoom,
            shadow.color,
            self.even_odd,
        );
    }
}

fn rounded_box_path(size: Point2D, radii: [f32; 4]) -> Cow<'static, str> {
    if radii.iter().any(|r| !r.is_finite()) || radii.iter().all(|r| *r <= 0.0) {
        return Cow::Borrowed(BOX);
    }
    let [tl, tr, br, bl] = radii.map(|r| r.max(0.0));
    // Match SkRRect's fit-to-sides rule. One scale for all four corners
    // retains their relative sizes and handles oversized authored radii.
    let scale = (size.x / (tl + tr))
        .min(size.x / (bl + br))
        .min(size.y / (tl + bl))
        .min(size.y / (tr + br))
        .min(1.0);
    let [tl_x, tr_x, br_x, bl_x] = [tl, tr, br, bl].map(|r| r * scale / size.x);
    let [tl_y, tr_y, br_y, bl_y] = [tl, tr, br, bl].map(|r| r * scale / size.y);
    let (right_top, right_bottom, bottom_right, bottom_left) =
        (1.0 - tr_x, 1.0 - br_y, 1.0 - br_x, 1.0 - bl_y);
    format!(
        "M{tl_x} 0 H{right_top} A{tr_x} {tr_y} 0 0 1 1 {tr_y} \
         V{right_bottom} A{br_x} {br_y} 0 0 1 {bottom_right} 1 \
         H{bl_x} A{bl_x} {bl_y} 0 0 1 0 {bottom_left} \
         V{tl_y} A{tl_x} {tl_y} 0 0 1 {tl_x} 0 Z"
    )
    .into()
}

fn finite_area(rect: Rect) -> bool {
    rect.origin.x.is_finite()
        && rect.origin.y.is_finite()
        && rect.size.x.is_finite()
        && rect.size.y.is_finite()
        && rect.size.x > 0.0
        && rect.size.y > 0.0
}

fn visible(shadow: &DropShadow, zoom: f32, device_zoom: f32) -> bool {
    zoom.is_finite()
        && zoom > 0.0
        && shadow.color.a.is_finite()
        && shadow.color.a > 0.0
        && (shadow.offset_x * zoom).is_finite()
        && (shadow.offset_y * zoom).is_finite()
        && (shadow.blur * zoom).is_finite()
        && shadow
            .blur
            .max(shadow.offset_x.abs())
            .max(shadow.offset_y.abs())
            * device_zoom
            >= MIN_VISIBLE_EFFECT_DEVICE_PX
}

fn inner(effect: &Effect) -> Option<&DropShadow> {
    match effect {
        Effect::DropShadow(shadow) if shadow.inner => Some(shadow),
        _ => None,
    }
}

/// Legacy ordinary effects paint between the node fill and its outline.
/// Retain the first visible position without allocating geometry or a list.
pub(super) struct ShadowPass<'a> {
    effects: &'a [Effect],
    zoom: f32,
    device_zoom: Option<f32>,
}

impl<'a> ShadowPass<'a> {
    pub(super) fn visible(effects: &'a [Effect], zoom: f32, dpi: f32) -> Option<Self> {
        let device_zoom = zoom * dpi;
        let start = effects.iter().position(|effect| {
            inner(effect).is_some_and(|shadow| visible(shadow, zoom, device_zoom))
        })?;
        Some(Self {
            effects: &effects[start..],
            zoom,
            device_zoom: Some(device_zoom),
        })
    }

    /// Preserve unconditional inset dispatch for pre-existing authored SVG
    /// paths, including the original fill rule, zoom and gesture behavior.
    pub(super) fn authored_svg(effects: &'a [Effect], zoom: f32) -> Self {
        Self {
            effects,
            zoom,
            device_zoom: None,
        }
    }

    pub(super) fn paint(&self, cx: &mut PaintCx<'_>, shape: Option<Silhouette<'_>>) {
        let Some(shape) = shape else { return };
        for shadow in self.effects.iter().filter_map(inner) {
            if self
                .device_zoom
                .is_none_or(|scale| visible(shadow, self.zoom, scale))
            {
                shape.paint(cx, shadow, self.zoom);
            }
        }
    }
}

pub(super) fn paint_ordered<'a>(
    cx: &mut PaintCx<'_>,
    node: &'a SceneNode,
    options: &PaintNodeOptions<'_, '_>,
    shadow: &DropShadow,
    silhouette: &OnceCell<Option<Silhouette<'a>>>,
) {
    let zoom = options.zoom;
    if node.svg_path.is_none()
        && (options.fast_interaction || !visible(shadow, zoom, zoom * cx.backend.dpi_scale()))
    {
        return;
    }
    let path = silhouette.get_or_init(|| {
        let rect = node_world_rect(node, options.viewport_origin, zoom);
        if let Some(path) = node.svg_path.as_deref() {
            return Some(Silhouette::svg(path, rect, node.even_odd_fill));
        }
        match node.kind {
            NodeKind::Frame | NodeKind::Rect if node.widget.is_none() => {
                Silhouette::box_shape(node, rect, zoom)
            }
            NodeKind::Ellipse if shapes::is_full_oval(node) => Silhouette::oval(rect),
            NodeKind::Polygon => {
                Silhouette::polygon(&regular_polygon_points(rect, node.polygon_sides))
            }
            NodeKind::Path if node.path_closed => {
                let polyline = flatten_path_points(node);
                let points = world_path_points(polyline.as_slice(), options.viewport_origin, zoom);
                Silhouette::polygon(points.as_slice())
            }
            _ => None,
        }
    });
    if let Some(path) = path {
        path.paint(cx, shadow, zoom);
    }
}
