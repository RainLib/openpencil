use std::collections::BTreeMap;

use super::*;
use crate::layout_scene::LayoutScene;
use crate::svg_export::serialize_node_svg;
use crate::widgets::canvas_viewport_paint::paint_node_with_options;
use crate::widgets::PaintCx;
use crate::TextLayout;
use serde_json::json;

const NATIVE: &str = include_str!("../../../op-pen-loader/fixtures/pen-dev-2.26-side-fit.pen");

fn load(src: &str) -> LayoutScene {
    let doc = op_pen_loader::load_canonical(src).unwrap().value;
    op_pen_loader::pen_document_to_layout_scene(&doc, &BTreeMap::new(), 0)
}

#[derive(Debug)]
struct StrokeOp {
    d: String,
    intervals: Vec<f32>,
    phase: f32,
    width: f32,
    cap: PathStrokeCap,
    join: PathStrokeJoin,
}

#[derive(Debug)]
enum Op {
    Fill,
    Clip,
    Restore,
    Stroke(StrokeOp),
}

#[derive(Debug, Default)]
struct Trace(Vec<Op>);

impl RenderBackend for Trace {
    fn begin_frame(&mut self) {}
    fn end_frame(&mut self) {}
    fn fill_rect(&mut self, _: Rect, _: Color) {
        self.0.push(Op::Fill);
    }
    fn stroke_rect(&mut self, _: Rect, _: Color, _: f32) {}
    fn draw_text(&mut self, _: &TextLayout, _: Point2D) {}
    fn clip_rect(&mut self, _: Rect) {
        self.0.push(Op::Clip);
    }
    fn save(&mut self) {}
    fn restore(&mut self) {
        self.0.push(Op::Restore);
    }
    fn translate(&mut self, _: Point2D) {}
    fn stroke_line(&mut self, _: Point2D, _: Point2D, _: Color, _: f32) {}
    fn fill_round_rect(&mut self, _: Rect, _: f32, _: Color) {
        self.0.push(Op::Fill);
    }
    fn stroke_round_rect(&mut self, _: Rect, _: f32, _: Color, _: f32) {}
    fn stroke_svg_path(&mut self, _: &str, _: Point2D, _: f32, _: Color, _: f32) {}
    fn stroke_patterned_path(&mut self, req: PatternedPath<'_>) {
        self.0.push(Op::Stroke(StrokeOp {
            d: req.d.to_owned(),
            intervals: req.pattern.intervals().to_vec(),
            phase: req.pattern.phase(),
            width: req.width,
            cap: req.pattern.cap,
            join: req.pattern.join,
        }));
    }
    fn resize(&mut self, _: u32, _: u32) {}
    fn dpi_scale(&self) -> f32 {
        1.0
    }
}

fn paint(scene: &LayoutScene, id: &str) -> Trace {
    let node = scene.active_page().unwrap().find(id).unwrap();
    let mut trace = Trace::default();
    let mut cx = PaintCx {
        backend: &mut trace,
    };
    let _ = paint_node_with_options(
        &mut cx,
        node,
        Point2D::ZERO,
        1.0,
        None,
        Rect::xywh(-1000.0, -1000.0, 3000.0, 3000.0),
        None,
        None,
        None,
        None,
    );
    trace
}

impl Trace {
    fn only_stroke(&self) -> &StrokeOp {
        let mut strokes = self.0.iter().filter_map(|op| match op {
            Op::Stroke(stroke) => Some(stroke),
            _ => None,
        });
        let stroke = strokes.next().expect("patterned stroke");
        assert!(strokes.next().is_none(), "{self:?}");
        stroke
    }
}

#[test]
fn native_box_painter_and_svg_use_the_same_presegmented_vectors() {
    let scene = load(NATIVE);
    for (id, dashes, arcs) in [
        ("r263-rect-137", 16, 0),
        ("r263-rect-154", 20, 0),
        ("r263-rect-rounded", 18, 4),
        ("r263-frame", 20, 0),
    ] {
        let trace = paint(&scene, id);
        let stroke = trace.only_stroke();
        assert_eq!(stroke.d.matches('M').count(), dashes, "{id}");
        assert_eq!(stroke.d.matches('A').count(), arcs, "{id}");
        assert!(stroke.intervals.is_empty(), "{id}");
        assert_eq!(
            (stroke.width, stroke.cap, stroke.join),
            (6.0, PathStrokeCap::Butt, PathStrokeJoin::Miter)
        );

        let svg = serialize_node_svg(&scene, id).unwrap();
        let overlay = svg.find(&format!(r#"<path d="{}""#, stroke.d)).expect(&svg);
        assert!(
            !svg.contains("stroke-dasharray") && !svg.contains("<image "),
            "{svg}"
        );
        assert!(
            svg.contains(r#"stroke-linecap="butt" stroke-linejoin="miter""#),
            "{svg}"
        );
        let fill = svg.find(&format!(r#"<rect id="{id}""#)).expect(&svg);
        assert!(fill < overlay);
        if id == "r263-frame" {
            let child = svg.find(r#"<rect id="r263-child""#).unwrap();
            assert!(fill < child && child < overlay && svg[..overlay].ends_with("</g>"));
            assert!(
                svg[fill..child].contains(r#"<g clip-path="url(#clip-"#),
                "{svg}"
            );
            let clip = trace
                .0
                .iter()
                .position(|op| matches!(op, Op::Clip))
                .unwrap();
            assert!(
                trace.0[..clip].iter().any(|op| matches!(op, Op::Fill)),
                "{trace:?}"
            );
            let stroke = trace
                .0
                .iter()
                .position(|op| matches!(op, Op::Stroke(_)))
                .unwrap();
            assert!(
                clip < stroke
                    && trace.0[clip + 1..stroke]
                        .iter()
                        .any(|op| matches!(op, Op::Fill)),
                "{trace:?}"
            );
            assert!(matches!(trace.0[stroke - 1], Op::Restore), "{trace:?}");
        }
    }
}

#[test]
fn nominal_painter_and_svg_keep_offsets_caps_and_unsupported_radii() {
    for (offset, cap, radius) in [
        (Some(0.0), "none", json!(13)),
        (Some(3.0), "none", json!(13)),
        (None, "round", json!(13)),
        (None, "none", json!([13, 8, 6, 8])),
    ] {
        let scene = load(
            &json!({"version":"1.0","children":[{
                "type":"rectangle","id":"fallback","width":154,"height":103,"cornerRadius":radius,
                "stroke":{"thickness":6,"dashPattern":[17,10],"dashPlacement":"boxSideFit",
                    "dashOffset":offset,"cap":cap,"join":"miter",
                    "fill":[{"type":"solid","color":"#f24919"}]}
            }]})
            .to_string(),
        );
        let trace = paint(&scene, "fallback");
        let stroke = trace.only_stroke();
        assert_eq!(stroke.intervals, [17.0, 10.0]);
        assert_eq!(stroke.phase, offset.unwrap_or(0.0));
        assert_eq!(stroke.d.matches('M').count(), 1);
        let (painter_cap, svg_cap) = if cap == "round" {
            (PathStrokeCap::Round, "round")
        } else {
            (PathStrokeCap::Butt, "butt")
        };
        assert_eq!(stroke.cap, painter_cap);

        let svg = serialize_node_svg(&scene, "fallback").unwrap();
        assert!(svg.contains(r#"<rect id="fallback""#), "{svg}");
        assert!(svg.contains(r#"stroke-dasharray="17 10""#), "{svg}");
        assert!(
            svg.contains(&format!(r#"stroke-linecap="{svg_cap}""#)),
            "{svg}"
        );
        assert_eq!(
            svg.contains(r#"stroke-dashoffset="3""#),
            offset == Some(3.0),
            "{svg}"
        );
        assert!(!svg.contains("<path "), "{svg}");
    }
}
