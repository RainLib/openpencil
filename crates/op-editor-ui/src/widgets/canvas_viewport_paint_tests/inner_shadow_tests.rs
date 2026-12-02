//! Shared RenderBackend traces. Neither physical backend needs a separate
//! shape or effect path for these nodes.

use std::collections::BTreeMap;

use crate::layout_scene::{
    regular_polygon_points, DropShadow, Effect, MaskType, NodeKind, SceneNode, SceneStroke,
    SceneStrokeAlign,
};
use crate::render_backend::{TextureLayer, TextureShader};
use crate::widgets::canvas_viewport_paint::{paint_node, paint_scene_nodes, paint_scene_page};
use crate::widgets::PaintCx;
use crate::{Color, Point2D, Rect, RenderBackend, TextLayout};
use op_pen_loader::payload::linked_pen::LinkedPenDocument;

const CULL: Rect = Rect::xywh(-100.0, -100.0, 1000.0, 1000.0);

#[derive(Debug)]
struct Inset {
    path: String,
    bounds: Rect,
    offset: (f32, f32),
    blur: f32,
    color: Color,
    even_odd: bool,
}

#[derive(Default)]
struct Trace {
    ops: Vec<&'static str>,
    insets: Vec<Inset>,
    outer: Vec<(Rect, f32, f32)>,
}

impl RenderBackend for Trace {
    fn begin_frame(&mut self) {}
    fn end_frame(&mut self) {}
    fn fill_rect(&mut self, _: Rect, _: Color) {
        self.ops.push("fill rect");
    }
    fn stroke_rect(&mut self, _: Rect, _: Color, _: f32) {
        self.ops.push("stroke rect");
    }
    fn fill_oval(&mut self, _: Rect, _: Color) {
        self.ops.push("fill oval");
    }
    fn stroke_oval(&mut self, _: Rect, _: Color, _: f32) {
        self.ops.push("stroke oval");
    }
    fn fill_polygon(&mut self, _: &[Point2D], _: Color) {
        self.ops.push("fill polygon");
    }
    fn stroke_polygon(&mut self, _: &[Point2D], _: Color, _: f32) {
        self.ops.push("stroke polygon");
    }
    fn fill_round_rect(&mut self, _: Rect, _: f32, _: Color) {
        self.ops.push("round fill");
    }
    fn stroke_round_rect(&mut self, _: Rect, _: f32, _: Color, _: f32) {
        self.ops.push("round stroke");
    }
    fn fill_round_rect_per_corner(&mut self, _: Rect, _: [f32; 4], _: Color) {
        self.ops.push("uneven fill");
    }
    fn stroke_round_rect_per_corner(&mut self, _: Rect, _: [f32; 4], _: Color, _: f32) {
        self.ops.push("uneven stroke");
    }
    fn fill_svg_path_in_rect_with_fill_rule(&mut self, _: &str, _: Rect, _: Color, _: bool) {
        self.ops.push("svg fill");
    }
    fn stroke_svg_path_in_rect(&mut self, _: &str, _: Rect, _: Color, _: f32) {
        self.ops.push("svg stroke");
    }
    fn fill_inner_shadow_svg_path_with_fill_rule(
        &mut self,
        path: &str,
        bounds: Rect,
        dx: f32,
        dy: f32,
        blur: f32,
        color: Color,
        even_odd: bool,
    ) {
        self.ops.push("inset");
        self.insets.push(Inset {
            path: path.into(),
            bounds,
            offset: (dx, dy),
            blur,
            color,
            even_odd,
        });
    }
    fn fill_drop_shadow(&mut self, rect: Rect, radius: f32, blur: f32, _: Color) {
        self.ops.push("outer");
        self.outer.push((rect, radius, blur));
    }
    fn draw_text(&mut self, _: &TextLayout, _: Point2D) {}
    fn clip_rect(&mut self, _: Rect) {
        self.ops.push("clip rect");
    }
    fn clip_round_rect_per_corner(&mut self, _: Rect, _: [f32; 4]) {
        self.ops.push("clip uneven");
    }
    fn save(&mut self) {
        self.ops.push("save");
    }
    fn restore(&mut self) {
        self.ops.push("restore");
    }
    fn translate(&mut self, _: Point2D) {}
    fn rotate(&mut self, _: f32, _: Point2D) {
        self.ops.push("rotate");
    }
    fn scale(&mut self, _: Point2D, _: Point2D) {
        self.ops.push("scale");
    }
    fn stroke_line(&mut self, _: Point2D, _: Point2D, _: Color, _: f32) {
        self.ops.push("stroke line");
    }
    fn stroke_svg_path(&mut self, _: &str, _: Point2D, _: f32, _: Color, _: f32) {}
    fn with_texture_layer(
        &mut self,
        _: TextureLayer,
        paint: &mut dyn FnMut(&mut dyn RenderBackend),
    ) -> bool {
        self.ops.push("capture");
        paint(self);
        self.ops.push("composite");
        true
    }
    fn draw_texture_shader(&mut self, _: &TextureShader<'_>) -> bool {
        self.ops.push("shader");
        true
    }
    fn supports_pixel_masks(&self) -> bool {
        true
    }
    fn push_mask_source_layer(&mut self, _: bool) {
        self.ops.push("mask source");
    }
    fn resize(&mut self, _: u32, _: u32) {}
    fn dpi_scale(&self) -> f32 {
        1.0
    }
}

fn inset() -> Effect {
    Effect::DropShadow(DropShadow {
        offset_x: 3.0,
        offset_y: -2.0,
        blur: 6.0,
        color: Color::BLACK.with_alpha(0.5),
        inner: true,
        blend_mode: Default::default(),
    })
}

fn shape(id: &str, kind: NodeKind) -> SceneNode {
    let mut node = SceneNode::leaf(id, kind);
    node.bounds = Rect::xywh(10.0, 6.0, 80.0, 30.0);
    node.fill = Some(Color::WHITE);
    node.stroke = Some(SceneStroke {
        color: Color::RED,
        width: 2.0,
        align: SceneStrokeAlign::Center,
        sides: None,
    });
    node.effects.push(inset());
    node
}

fn trace(node: &SceneNode, zoom: f32) -> Trace {
    let mut backend = Trace::default();
    paint_node(
        &mut PaintCx {
            backend: &mut backend,
        },
        node,
        Point2D::ZERO,
        zoom,
        CULL,
    );
    backend
}

#[test]
fn linked_native_rectangle_reaches_the_shared_fill_inset_stroke_pass() {
    let consumer = LinkedPenDocument::parse(
        br#"{
      "version":"2.26","imports":{"kit":"kit.lib.pen"},"children":[
        {"type":"ref","id":"instance","ref":"kit:master","x":10,"y":6}
      ]}"#,
    )
    .unwrap();
    let library = br##"{
      "version":"2.26","children":[
        {"type":"rectangle","id":"master","reusable":true,"width":80,"height":30,
         "cornerRadius":5,"fill":"#ffffff","stroke":{"thickness":2,"fill":"#ff0000"},
         "effect":[
           {"type":"shadow","shadowType":"inner","offset":{"x":3,"y":-2},"blur":6,"color":"#00000080"},
           {"type":"shadow","shadowType":"inner","enabled":false,"offset":{"x":10,"y":10},"blur":30,"color":"#ff9900"}
         ]}
      ]}"##;
    let projection = consumer
        .project_for_canvas(
            &BTreeMap::from([("kit", library.as_slice())]),
            &BTreeMap::new(),
        )
        .unwrap();
    assert!(
        projection.diagnostics.is_empty(),
        "{:?}",
        projection.diagnostics
    );
    let scene = op_pen_loader::pen_document_to_layout_scene(
        projection.paint_document(),
        &BTreeMap::new(),
        0,
    );
    let mut backend = Trace::default();
    paint_scene_page(
        &mut PaintCx {
            backend: &mut backend,
        },
        scene.active_page().unwrap(),
        Point2D::new(4.0, 20.0),
        2.0,
        CULL,
    );
    assert_eq!(backend.ops, ["round fill", "inset", "round stroke"]);
    let [inset] = backend.insets.as_slice() else {
        panic!("{:?}", backend.insets)
    };
    assert_eq!(inset.bounds, Rect::xywh(24.0, 32.0, 160.0, 60.0));
    assert_eq!(inset.offset, (6.0, -4.0));
    assert_eq!(inset.blur, 12.0);
    assert!((inset.color.a - 128.0 / 255.0).abs() < 1e-6);
    assert!(
        inset.path.starts_with("M0.0625 0 H0.9375 A"),
        "{}",
        inset.path
    );
}

#[test]
fn frame_inset_fits_uneven_corners_and_keeps_children_under_the_existing_clip() {
    let mut frame = shape("frame", NodeKind::Frame);
    frame.corner_radii = Some([40.0, 10.0, 20.0, 0.0]);
    frame.corner_radius = 40.0;
    frame.clip_content = true;
    let mut child = shape("child", NodeKind::Rect);
    child.effects.clear();
    child.stroke = None;
    frame.children.push(child);
    let backend = trace(&frame, 1.0);
    assert_eq!(
        backend.ops,
        [
            "uneven fill",
            "inset",
            "save",
            "clip uneven",
            "fill rect",
            "restore",
            "uneven stroke"
        ],
    );
    let d = &backend.insets[0].path;
    assert!(d.starts_with("M0.375 0"), "{d}");
    assert!(d.ends_with("V1 A0.375 1 0 0 1 0.375 0 Z"), "{d}");
}

#[test]
fn ellipse_inset_uses_full_oval_geometry_inside_node_transform() {
    let mut node = shape("oval", NodeKind::Ellipse);
    node.rotation = 27.0;
    node.flip_x = true;
    let backend = trace(&node, 2.0);
    assert_eq!(
        backend.ops,
        [
            "save",
            "scale",
            "rotate",
            "fill oval",
            "inset",
            "stroke oval",
            "restore"
        ],
    );
    let inset = &backend.insets[0];
    assert_eq!(inset.path, "M0 .5 A.5 .5 0 1 0 1 .5 A.5 .5 0 1 0 0 .5 Z");
    assert_eq!(inset.bounds, Rect::xywh(20.0, 12.0, 160.0, 60.0));
    assert_eq!((inset.offset, inset.blur), ((6.0, -4.0), 12.0));

    node.arc_sweep_angle = Some(200.0);
    assert!(
        trace(&node, 2.0).insets.is_empty(),
        "no full-oval fallback for arcs"
    );
}

#[test]
fn polygon_and_closed_path_insets_do_not_expand_to_the_node_box() {
    let mut triangle = shape("tri", NodeKind::Polygon);
    triangle.polygon_sides = 3;
    let backend = trace(&triangle, 1.0);
    assert_eq!(backend.ops, ["fill polygon", "inset", "stroke polygon"]);
    let points = regular_polygon_points(triangle.bounds, 3);
    let expected_left = points.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
    assert_eq!(backend.insets[0].bounds.origin.x, expected_left);
    assert_ne!(backend.insets[0].bounds, triangle.bounds);
    assert!(backend.insets[0].path.ends_with('Z'));

    let mut path = shape("closed", NodeKind::Path);
    path.points = vec![
        Point2D::new(20.0, 8.0),
        Point2D::new(50.0, 8.0),
        Point2D::new(40.0, 30.0),
    ];
    path.path_closed = true;
    let backend = trace(&path, 1.0);
    assert_eq!(&backend.ops[..2], &["fill polygon", "inset"]);
    assert_eq!(backend.insets[0].bounds, Rect::xywh(20.0, 8.0, 30.0, 22.0));
    assert!(backend.insets[0].path.starts_with("M0 0L1 0"));
    path.path_closed = false;
    assert!(trace(&path, 1.0).insets.is_empty());
}

#[test]
fn ordinary_outer_shadow_and_legacy_svg_fill_rule_and_order_are_unchanged() {
    let mut node = shape("r", NodeKind::Rect);
    node.effects.push(Effect::DropShadow(DropShadow {
        offset_x: 4.0,
        offset_y: 1.0,
        blur: 8.0,
        color: Color::BLACK,
        inner: false,
        blend_mode: Default::default(),
    }));
    let backend = trace(&node, 1.0);
    assert_eq!(backend.ops, ["outer", "fill rect", "inset", "stroke rect"]);
    assert_eq!(
        backend.outer,
        [(Rect::xywh(14.0, 7.0, 80.0, 30.0), 0.0, 8.0)]
    );
    assert_eq!(backend.insets[0].path, "M0 0H1V1H0Z");

    let mut path = shape("svg", NodeKind::Path);
    let original = "M0 0H80V30H0Z M10 10H30V20H10Z";
    path.svg_path = Some(original.into());
    path.even_odd_fill = true;
    let backend = trace(&path, 1.0);
    assert_eq!(backend.ops, ["svg fill", "inset", "svg stroke"]);
    assert_eq!(backend.insets[0].path, original);
    assert!(backend.insets[0].even_odd);
    assert_eq!(backend.insets[0].bounds, path.bounds);
}

#[test]
fn invisible_shadows_and_geometry_only_masks_do_not_dispatch_inset_paint() {
    assert!(trace(&shape("text", NodeKind::Text), 1.0).insets.is_empty());
    assert!(trace(&shape("line", NodeKind::Line), 1.0).insets.is_empty());
    let mut box_node = shape("box", NodeKind::Rect);
    assert!(trace(&box_node, 0.01).insets.is_empty());
    let Effect::DropShadow(shadow) = &mut box_node.effects[0] else {
        unreachable!()
    };
    shadow.color = Color::BLACK.with_alpha(0.0);
    assert_eq!(trace(&box_node, 1.0).ops, ["fill rect", "stroke rect"]);

    let mut mask = shape("mask", NodeKind::Ellipse);
    mask.mask_type = Some(MaskType::Vector);
    let mut backend = Trace::default();
    paint_scene_nodes(
        &mut PaintCx {
            backend: &mut backend,
        },
        &[box_node.clone(), mask.clone()],
        Point2D::ZERO,
        1.0,
        CULL,
    );
    assert!(backend.ops.contains(&"mask source"));
    assert!(backend.ops.contains(&"fill oval"));
    assert!(
        backend.insets.is_empty(),
        "vector masks are shape coverage only"
    );

    mask.mask_type = Some(MaskType::Luminance);
    let mut backend = Trace::default();
    paint_scene_nodes(
        &mut PaintCx {
            backend: &mut backend,
        },
        &[box_node, mask],
        Point2D::ZERO,
        1.0,
        CULL,
    );
    assert_eq!(
        backend.insets.len(),
        1,
        "luminance masks retain authored paint"
    );
}

#[test]
fn native_and_canvaskit_override_the_shared_inset_dispatch() {
    // Source witnesses for the two production trait impls, separate from
    // the shared scene trace and CanvasKit raster gates.
    for (source, delegate) in [
        (
            include_str!("../../../../op-host-native/src/backend/frame_backend.rs"),
            "self.be.rw().fill_inner_shadow_svg_path_with_fill_rule(",
        ),
        (
            include_str!("../../../../op-host-web/src/canvaskit/backend.rs"),
            "ops::fill_inner_shadow_svg_path_with_fill_rule(",
        ),
    ] {
        let (_, method) = source
            .split_once("fn fill_inner_shadow_svg_path_with_fill_rule(")
            .unwrap();
        let body = method.split("\n    }").next().unwrap();
        assert!(
            body.contains(delegate),
            "shared paint must not hit a default no-op"
        );
    }
}

#[test]
fn ordered_shader_stages_see_the_inset_at_its_authored_stack_position() {
    let doc = jian_ops_schema::load_str(r##"{"version":"1.1","children":[
      {"type":"rectangle","id":"shaded","width":80,"height":30,
       "fill":[{"type":"solid","color":"#ffffff"}],
       "stroke":{"thickness":2,"fill":[{"type":"solid","color":"#ff0000"}]},
       "effects":[
         {"type":"shadow","inner":true,"offsetX":3,"offsetY":-2,"blur":6,"spread":0,"color":"#00000080"},
         {"type":"shader","preset":"ascii_motion","uniforms":{"speed":0}},
         {"type":"shadow","inner":true,"offsetX":-1,"offsetY":4,"blur":2,"spread":0,"color":"#ff000080"}
       ]}
    ]}"##).unwrap().value;
    let scene = op_pen_loader::pen_document_to_layout_scene(&doc, &BTreeMap::new(), 0);
    let backend = trace(&scene.active_page().unwrap().children[0], 1.0);
    // The page owns a capture for backdrop inputs. The node's nested
    // capture owns its ordered effects and is composited before the page.
    assert_eq!(
        backend.ops,
        [
            "capture",
            "capture",
            "fill rect",
            "stroke rect",
            "inset",
            "shader",
            "inset",
            "composite",
            "composite"
        ],
    );
    assert_eq!(backend.insets[0].offset, (3.0, -2.0));
    assert_eq!(backend.insets[1].offset, (-1.0, 4.0));
    assert_eq!(backend.insets[0].path, backend.insets[1].path);
}
