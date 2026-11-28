//! One anti-aliased fill for a straight, open, constant-width stroke.
//! Paint hosts and File SVG share the same oriented contour and origin.

use jian_ops_schema::{
    node::PenNode,
    style::{PenFill, PenStroke, StrokeAlign, StrokeCap, StrokeThickness},
};
use jian_scene::layout_scene::{NodeKind, SceneNode, SceneStrokeAlign};
use op_editor_core::{ImageBlendMode, Point2D, Rect};

pub struct OpenSegmentOutline {
    /// Starting point relative to the resolved node origin. The contour
    /// uses document units, with a uniformly scaled viewport at paint time.
    pub start: Point2D,
    pub path: String,
    extent: Rect,
    size: Point2D,
    width: f32,
}

impl OpenSegmentOutline {
    pub(super) fn compile(cap: &StrokeCap, node: &SceneNode) -> Option<Self> {
        let body = SegmentBody::from_scene(node)?;
        let ([p, q, s, t], extent) = body.contour(cap)?;
        let [p, q, s, t] = [p, q, s, t].map(xy);
        let r = body.width / 2.0;
        let path = if *cap == StrokeCap::Round {
            format!("M{p}L{q}A{r} {r} 0 0 0 {s}L{t}A{r} {r} 0 0 0 {p}Z")
        } else {
            format!("M{p}L{q}L{s}L{t}Z")
        };
        Some(Self {
            start: body.start,
            path,
            extent,
            size: node.bounds.size,
            width: body.width,
        })
    }

    pub(super) fn supports_all_caps(node: &SceneNode) -> bool {
        SegmentBody::from_scene(node).is_some_and(|body| {
            [StrokeCap::None, StrokeCap::Round, StrokeCap::Square]
                .iter()
                .all(|cap| body.contour(cap).is_some())
        })
    }

    pub(super) fn is_current(&self, node: &SceneNode) -> bool {
        self.size == node.bounds.size && plain_node_width(node) == Some(self.width)
    }

    pub(super) fn stays_inside(&self, node: &SceneNode, frame: Rect) -> bool {
        // The existing Frame already owns the File bounds. Do not change
        // SVG viewBox / PNG crop (or admit a leaf needing a new crop).
        let min = node.bounds.origin + self.extent.origin;
        let max = min + self.extent.size;
        let outer = frame.origin + frame.size;
        node.rotation == 0.0
            && !node.flip_x
            && !node.flip_y
            && min.x >= frame.origin.x
            && min.y >= frame.origin.y
            && max.x <= outer.x
            && max.y <= outer.y
    }
}

struct SegmentBody {
    start: Point2D,
    delta: Point2D,
    tangent: Point2D,
    width: f32,
}

impl SegmentBody {
    fn from_scene(node: &SceneNode) -> Option<Self> {
        let width = plain_node_width(node)?;
        let [start, end] = segment(node)?;
        let delta = end - start;
        let len = delta.length();
        if !len.is_finite() || len <= 0.0 {
            return None;
        }
        Some(Self {
            start,
            delta,
            tangent: delta / len,
            width,
        })
    }

    fn contour(&self, cap: &StrokeCap) -> Option<([Point2D; 4], Rect)> {
        let r = self.width / 2.0;
        let normal = Point2D::new(-self.tangent.y, self.tangent.x) * r;
        let along = if *cap == StrokeCap::Square {
            self.tangent * r
        } else {
            Point2D::ZERO
        };
        let (a, b) = (-along, self.delta + along);
        let points = [a + normal, b + normal, b - normal, a - normal];
        if !points.iter().all(|p| p.is_finite()) {
            return None;
        }
        let (min, max) = if *cap == StrokeCap::Round {
            (
                Point2D::ZERO.min(self.delta) - Point2D::splat(r),
                Point2D::ZERO.max(self.delta) + Point2D::splat(r),
            )
        } else {
            (
                (a - normal.abs()).min(b - normal.abs()),
                (a + normal.abs()).max(b + normal.abs()),
            )
        };
        let extent = Rect {
            origin: self.start + min,
            size: max - min,
        };
        (extent.origin.is_finite() && extent.size.is_finite()).then_some((points, extent))
    }
}

pub(super) fn authored_stroke(node: &PenNode) -> Option<&PenStroke> {
    let stroke = match node {
        PenNode::Line(line) => {
            let (x, y) = (line.x2.unwrap_or(0.0), line.y2.unwrap_or(0.0));
            if !x.is_finite() || !y.is_finite() || (x == 0.0 && y == 0.0) {
                return None;
            }
            line.stroke.as_ref()?
        }
        PenNode::Path(path)
            if !path.closed.unwrap_or(false)
                && path.icon_id.is_none()
                && path.fill.as_ref().is_none_or(Vec::is_empty)
                && !path.mask.unwrap_or(false) =>
        {
            path.stroke.as_ref()?
        }
        _ => return None,
    };
    let StrokeThickness::Uniform(width) = stroke.thickness else {
        return None;
    };
    let [PenFill::Solid(paint)] = stroke.fill.as_deref()? else {
        return None;
    };
    if !width.is_finite()
        || width <= 0.0
        || paint.blend_mode.is_some()
        || stroke
            .dash_pattern
            .as_ref()
            .is_some_and(|dash| !dash.is_empty())
        || !matches!(stroke.align, None | Some(StrokeAlign::Center))
    {
        return None;
    }
    Some(stroke)
}

fn plain_node_width(node: &SceneNode) -> Option<f32> {
    let stroke = node.stroke?;
    (matches!(node.kind, NodeKind::Line | NodeKind::Path)
        && node.bounds.origin.is_finite()
        && !node.path_closed
        && node.children.is_empty()
        && !node.hidden
        && node.fill.is_none()
        && node.gradient.is_none()
        && node.fill_layers.is_empty()
        && node.widget.is_none()
        && node.image_src.is_none()
        && node.video.is_none()
        && node.effects.is_empty()
        && node.effect_stack.is_empty()
        && !node.is_mask
        && node.mask_type.is_none()
        && node.composite_opacity == 1.0
        && node.blend_mode == ImageBlendMode::Normal
        && stroke.align == SceneStrokeAlign::Center
        && stroke.sides.is_none()
        && stroke.width.is_finite()
        && stroke.width / 2.0 > 0.0)
        .then_some(stroke.width)
}

fn segment(node: &SceneNode) -> Option<[Point2D; 2]> {
    match node.kind {
        NodeKind::Line => Some([Point2D::ZERO, node.bounds.size]),
        NodeKind::Path => {
            if let Some(d) = node.svg_path.as_deref() {
                // Keep the same fitted endpoints as the existing M/L
                // painter on both hosts. Defer ambiguous or degenerate
                // target boxes (their old renderer uses translation only).
                let [a, b] = op_editor_core::svg_path_single_segment(d)?;
                let span = (b - a).abs();
                let size = node.bounds.size;
                if !size.is_finite()
                    || size.min_element() <= 0.0
                    || [span.x, span.y].into_iter().any(|s| s > 0.0 && s <= 0.01)
                {
                    return None;
                }
                let min = a.min(b);
                return Some([a, b].map(|p| {
                    Point2D::new(
                        if p.x > min.x { size.x } else { 0.0 },
                        if p.y > min.y { size.y } else { 0.0 },
                    )
                }));
            }
            if node
                .path_anchors
                .iter()
                .any(|a| a.handle_in.is_some() || a.handle_out.is_some())
            {
                return None;
            }
            let [a, b] = node.points.as_slice() else {
                return None;
            };
            Some([*a, *b].map(|p| p - node.bounds.origin))
        }
        _ => None,
    }
}

fn xy(p: Point2D) -> String {
    format!("{} {}", p.x, p.y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_core::{EditorState, PenNodeExt};
    use serde_json::{json, Value};

    fn projected(edit: impl FnOnce(&mut Value)) -> Option<(Point2D, Rect)> {
        let mut source: Value = serde_json::from_str(include_str!(
            "../../../docs/testing/fixtures/editor-open-cap-geometry.op"
        ))
        .unwrap();
        edit(&mut source["pages"][0]["children"][0]["children"][0]);
        let state =
            EditorState::from_document(crate::load_canonical(&source.to_string()).unwrap().value);
        let scene = crate::editor_state_to_active_page_layout_scene(&state);
        let page = scene.active_page().unwrap();
        let projected = crate::CanvasStrokeGeometry::for_whole_page_output(&state.doc, 0, page);
        let node = page.find("r56-path").unwrap();
        projected
            .open_segment(node)
            .map(|outline| (outline.start, outline.extent))
    }

    #[test]
    fn a_reversed_fitted_segment_keeps_its_real_start_and_body() {
        let (start, extent) = projected(|n| n["d"] = json!("M154 -5L12 -5")).unwrap();
        assert_eq!(start, Point2D::new(142.0, 0.0));
        assert_eq!(extent, Rect::xywh(0.0, -12.0, 142.0, 24.0));
    }

    #[test]
    fn two_editable_straight_anchors_are_eligible_but_handles_and_extra_anchors_are_not() {
        let anchors = |n: &mut Value| {
            n.as_object_mut().unwrap().remove("d");
            n["anchors"] = json!([
                {"x":0,"y":0,"handleIn":null,"handleOut":null},
                {"x":142,"y":0,"handleIn":null,"handleOut":null},
            ]);
        };
        let (_, extent) = projected(anchors).unwrap();
        assert_eq!(extent, Rect::xywh(0.0, -12.0, 142.0, 24.0));
        assert!(projected(|n| {
            anchors(n);
            n["anchors"][0]["handleOut"] = json!({"x":20,"y":30});
        })
        .is_none());
        assert!(projected(|n| {
            anchors(n);
            n["anchors"]
                .as_array_mut()
                .unwrap()
                .push(json!({"x":150,"y":6}));
        })
        .is_none());
    }

    #[test]
    fn inspector_eligibility_tracks_actual_canvas_scope_and_leaves_unset_alone() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../../docs/testing/fixtures/editor-open-cap-geometry.op"
        ))
        .unwrap();
        let inspect = |source: &Value| {
            let state = EditorState::from_document(
                crate::load_canonical(&source.to_string()).unwrap().value,
            );
            let scene = crate::editor_state_to_active_page_layout_scene(&state);
            let page = scene.active_page().unwrap();
            let nodes = state.active_children()[0].children().unwrap();
            nodes
                .iter()
                .map(|n| {
                    crate::CanvasStrokeGeometry::editable_open_segment_stroke(n, page)
                        .map(|stroke| stroke.cap.clone())
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            inspect(&fixture),
            [
                Some(Some(StrokeCap::None)), // explicit None has no overhang
                Some(Some(StrokeCap::None)),
                Some(None), // can author, but must never normalize the document
                None,
                None,
                None,
                None,
            ]
        );
        fn board(doc: &mut Value) -> &mut Value {
            &mut doc["pages"][0]["children"][0]
        }
        let mut masked = fixture.clone();
        board(&mut masked)["children"][6]["maskType"] = json!("alpha");
        assert_eq!(inspect(&masked), vec![None; 7]);
        let mut opacity = fixture.clone();
        board(&mut opacity)["opacity"] = json!(0.5);
        assert_eq!(inspect(&opacity), vec![None; 7]);
        let mut backdrop = fixture.clone();
        board(&mut backdrop)["children"][6]["effects"] =
            json!([{ "type":"background_blur", "radius":5 }]);
        assert_eq!(inspect(&backdrop), vec![None; 7]);

        for patch in [
            json!({"dashPattern":[8,4]}),
            json!({"align":"inside"}),
            json!({"thickness":0}),
            json!({"fill":[]}),
        ] {
            let mut source = fixture.clone();
            let stroke = board(&mut source)["children"][0]["stroke"]
                .as_object_mut()
                .unwrap();
            stroke.extend(patch.as_object().unwrap().clone());
            let supported = inspect(&source);
            assert_eq!(supported[0], None);
            assert_eq!(supported[1], Some(Some(StrokeCap::None)));
        }
    }
}
