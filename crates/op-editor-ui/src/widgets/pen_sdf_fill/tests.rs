use super::*;
use crate::TextLayout;

#[derive(Debug, PartialEq)]
enum Op {
    Rect(Rect, Color),
    RoundRect(Rect, f32, Color),
    PerCorner(Rect, [f32; 4], Color),
    Oval(Rect, Color),
    Polygon(Vec<Point2D>, Color),
    Svg(String, Rect, bool, Color),
    SvgClip(String, Rect, bool),
    Save,
    Restore,
}

#[derive(Default)]
struct Recorder(Vec<Op>);

impl RenderBackend for Recorder {
    fn begin_frame(&mut self) {}
    fn end_frame(&mut self) {}
    fn fill_rect(&mut self, rect: Rect, color: Color) {
        self.0.push(Op::Rect(rect, color));
    }
    fn fill_round_rect(&mut self, rect: Rect, radius: f32, color: Color) {
        self.0.push(Op::RoundRect(rect, radius, color));
    }
    fn fill_round_rect_per_corner(&mut self, rect: Rect, radii: [f32; 4], color: Color) {
        self.0.push(Op::PerCorner(rect, radii, color));
    }
    fn fill_oval(&mut self, rect: Rect, color: Color) {
        self.0.push(Op::Oval(rect, color));
    }
    fn fill_polygon(&mut self, points: &[Point2D], color: Color) {
        self.0.push(Op::Polygon(points.to_vec(), color));
    }
    fn fill_svg_path_in_rect_with_fill_rule(
        &mut self,
        d: &str,
        rect: Rect,
        color: Color,
        even_odd: bool,
    ) {
        self.0.push(Op::Svg(d.into(), rect, even_odd, color));
    }
    fn clip_svg_path_in_rect(&mut self, d: &str, rect: Rect, even_odd: bool) {
        self.0.push(Op::SvgClip(d.into(), rect, even_odd));
    }
    fn save(&mut self) {
        self.0.push(Op::Save);
    }
    fn restore(&mut self) {
        self.0.push(Op::Restore);
    }
    fn stroke_rect(&mut self, _: Rect, _: Color, _: f32) {}
    fn stroke_round_rect(&mut self, _: Rect, _: f32, _: Color, _: f32) {}
    fn stroke_line(&mut self, _: Point2D, _: Point2D, _: Color, _: f32) {}
    fn stroke_svg_path(&mut self, _: &str, _: Point2D, _: f32, _: Color, _: f32) {}
    fn draw_text(&mut self, _: &TextLayout, _: Point2D) {}
    fn clip_rect(&mut self, _: Rect) {}
    fn translate(&mut self, _: Point2D) {}
    fn resize(&mut self, _: u32, _: u32) {}
    fn dpi_scale(&self) -> f32 {
        1.0
    }
}

const LOCAL: Rect = Rect::xywh(0.0, 0.0, 64.25, 48.5);

fn shape(kind: NodeKind) -> SceneNode {
    let mut n = SceneNode::leaf("shape", kind);
    n.bounds = Rect {
        origin: Point2D::new(91.0, -37.0),
        size: LOCAL.size,
    };
    n
}

fn coverage(plan: &FillSdfPlan<'_>) -> Vec<Op> {
    let mut out = Recorder::default();
    plan.paint_coverage(&mut out);
    out.0
}

#[test]
fn box_and_oval_analytics_are_local_and_camera_dpr_only() {
    let mut node = shape(NodeKind::Frame);
    // Root composition and child clipping are not fields of an own fill.
    node.clip_content = true;
    node.opacity = 0.0;
    node.composite_opacity = 0.0;
    node.fill = None;
    let mut child = shape(NodeKind::Rect);
    child.bounds = Rect::xywh(-600.0, -20.0, 82.0, 92.0);
    node.children.push(child);
    let dpr1 = FillSdfPlan::for_vector(&node, 1.0).unwrap().binding();
    assert_eq!(dpr1.tile().pixels(), [65, 49]);
    let dpr2 = FillSdfPlan::for_vector(&node, 2.0).unwrap();
    assert_eq!(dpr2.domain().resolution(), [64.25, 48.5]);
    assert_eq!(dpr2.domain().output().origin, [0.0; 2]);
    assert_eq!(dpr2.binding().tile().pixels(), [129, 97]);
    assert_eq!(dpr2.binding().virtual_extent(), [129, 97]);
    assert_eq!(
        dpr2.coverage_to_pixels(),
        ScaleTranslate {
            scale: [129.0 / 64.25, 2.0],
            translate: [0.0; 2]
        }
    );
    assert!(matches!(dpr2.analytic(), Some((Geometry::Rect(_), _))));
    assert_eq!(coverage(&dpr2), [Op::Rect(LOCAL, Color::WHITE)]);
    let binding = dpr2.binding();

    node.bounds.origin = Point2D::new(-110.0, 901.0);
    node.flip_x = true;
    node.rotation = 0.4;
    node.corner_radius = 0.25;
    node.corner_radii = Some([0.25; 4]);
    let rounded = FillSdfPlan::for_vector(&node, 2.0).unwrap();
    assert_eq!(rounded.binding(), binding);
    let Some((Geometry::RoundRect { radius, .. }, analytic)) = rounded.analytic() else {
        panic!("a subpixel authored radius is not a zoom-dependent rectangle")
    };
    assert_eq!(radius, 0.25);
    assert_eq!(analytic.uniforms()[6], 0.25);

    node.kind = NodeKind::Ellipse;
    node.arc_start_angle = Some(30.0);
    node.arc_sweep_angle = Some(360.0);
    assert!(matches!(
        FillSdfPlan::for_vector(&node, 2.0).unwrap().analytic(),
        Some((Geometry::Oval(_), _))
    ));
    node.bounds.size = Point2D::new(2048.0, 34.0);
    let bounded = FillSdfPlan::for_vector(&node, 4.0).unwrap().binding();
    assert_eq!(bounded.tile().pixels(), [1024, 17]);
    assert_eq!(bounded.tile().density(), 0.5);
}

#[test]
fn nonuniform_oversized_and_clipped_corners_replay_only_real_geometry() {
    let mut node = shape(NodeKind::Rect);
    node.corner_radius = 5.0;
    node.corner_radii = Some([2.0, 5.0, 0.0, 3.0]);
    let per_corner = FillSdfPlan::for_vector(&node, 2.0).unwrap();
    assert!(per_corner.analytic().is_none());
    assert_eq!(
        coverage(&per_corner),
        [Op::PerCorner(LOCAL, [2.0, 5.0, 0.0, 3.0], Color::WHITE)]
    );

    node.corner_radii = None;
    node.corner_radius = 300.0;
    let oversized = FillSdfPlan::for_vector(&node, 1.0).unwrap();
    assert!(oversized.analytic().is_none());
    assert_eq!(
        coverage(&oversized),
        [Op::RoundRect(LOCAL, 300.0, Color::WHITE)]
    );

    const HOLE_CLIP: &str = "M0 0 H64 V48 H0 Z M12 12 H24 V22 H12 Z";
    node.corner_radius = 5.0;
    let clip =
        |backend: &mut dyn RenderBackend| backend.clip_svg_path_in_rect(HOLE_CLIP, LOCAL, true);
    let clipped = FillSdfPlan::for_vector(&node, 1.0)
        .unwrap()
        .with_local_clip(&clip);
    assert!(clipped.analytic().is_none());
    assert_eq!(
        coverage(&clipped),
        [
            Op::Save,
            Op::SvgClip(HOLE_CLIP.into(), LOCAL, true),
            Op::RoundRect(LOCAL, 5.0, Color::WHITE),
            Op::Restore,
        ]
    );
}

#[test]
fn arcs_polygons_and_compound_paths_use_their_local_paths_and_fill_rule() {
    let mut node = shape(NodeKind::Ellipse);
    node.arc_start_angle = Some(25.0);
    node.arc_sweep_angle = Some(205.0);
    node.arc_inner_radius = Some(0.4);
    let ring = FillSdfPlan::for_vector(&node, 2.0).unwrap();
    assert!(ring.analytic().is_none());
    assert_eq!(
        coverage(&ring),
        [Op::Polygon(
            arc_polygon(LOCAL, 25.0, 205.0, 0.4),
            Color::WHITE
        )]
    );

    node.kind = NodeKind::Polygon;
    node.polygon_sides = 5;
    let pentagon = FillSdfPlan::for_vector(&node, 2.0).unwrap();
    assert!(pentagon.analytic().is_none());
    assert_eq!(
        coverage(&pentagon),
        [Op::Polygon(regular_polygon_points(LOCAL, 5), Color::WHITE)]
    );

    const COMPOUND: &str = "M0 0 H80 V60 H0 Z M24 10 H58 V48 H24 Z";
    node.kind = NodeKind::Path;
    node.svg_path = Some(COMPOUND.into());
    node.even_odd_fill = true;
    let path = FillSdfPlan::for_vector(&node, 1.0).unwrap();
    assert!(path.analytic().is_none());
    assert_eq!(
        coverage(&path),
        [Op::Svg(COMPOUND.into(), LOCAL, true, Color::WHITE)]
    );

    node.svg_path = None;
    node.path_closed = true;
    node.points = [[3.0, 4.0], [21.0, 24.0], [3.0, 24.0], [21.0, 4.0]]
        .map(|[x, y]| Point2D::new(x, y) + node.bounds.origin)
        .to_vec();
    let outline = FillSdfPlan::for_vector(&node, 2.0).unwrap();
    let expected_path = "M0 0 L18 20 L0 20 L18 0 L0 0 Z";
    let fit = Rect::xywh(3.0, 4.0, 18.0, 20.0);
    assert_eq!(outline.fitted_svg(), Some((expected_path, fit, true)));
    assert_eq!(
        coverage(&outline),
        [Op::Svg(expected_path.into(), fit, true, Color::WHITE)]
    );
    node.even_odd_fill = false;
    let winding = FillSdfPlan::for_vector(&node, 2.0).unwrap();
    assert_eq!(
        coverage(&winding),
        [Op::Polygon(
            [
                [3.0, 4.0],
                [21.0, 24.0],
                [3.0, 24.0],
                [21.0, 4.0],
                [3.0, 4.0]
            ]
            .map(|[x, y]| Point2D::new(x, y))
            .to_vec(),
            Color::WHITE,
        )]
    );
    node.path_closed = false;
    assert!(FillSdfPlan::for_vector(&node, 2.0).is_none());
}

#[test]
fn invalid_layout_dpr_and_analytic_ovals_do_not_invent_a_rect() {
    let mut node = shape(NodeKind::Ellipse);
    assert!(FillSdfPlan::for_vector(&node, f32::NAN).is_none());
    node.bounds.size.x = 0.0;
    assert!(FillSdfPlan::for_vector(&node, 1.0).is_none());
    node.bounds.size = Point2D::new(0.01, 40.0);
    let thin = FillSdfPlan::for_vector(&node, 1.0).unwrap();
    assert!(thin.analytic().is_none());
    assert_eq!(
        coverage(&thin),
        [Op::Oval(Rect::xywh(0.0, 0.0, 0.01, 40.0), Color::WHITE)]
    );
    node.arc_inner_radius = Some(f32::NAN);
    assert!(FillSdfPlan::for_vector(&node, 2.0).is_none());
}
