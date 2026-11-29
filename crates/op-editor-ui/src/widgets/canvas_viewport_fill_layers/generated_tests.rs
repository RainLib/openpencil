use super::*;
use crate::layout_scene::{
    GeneratedShaderInput, NodeKind, SceneGeneratedShaderTexture, SceneShaderTexture, SceneTextRun,
};
use crate::pen_sdf::ScaleTranslate;
use crate::pen_sdf_painter::{
    with_generated_fill_painter, FillShaderInput, GeneratedFill, GeneratedFillPainter,
};
use crate::render_backend::{TextureInput, TextureShader};
use crate::widgets::canvas_viewport_paint::paint_node;
use crate::widgets::canvas_viewport_text::paint_text_node;
use crate::{Color, Point2D, RenderBackend, TextLayout};
use std::{cell::RefCell, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Root,
    Layer,
    Coverage,
}

#[derive(Debug, PartialEq)]
enum Event {
    Capture(bool, f32),
    Fill(Target, Color),
    PolygonClip(Target),
    SvgClip(String, Rect, bool),
    SvgCoverage(String, Rect, bool, Color),
    Mask,
    Glyph(Target, String, jian_core::scene::Color),
    Attempt(Attempt),
    Analytic,
    Commit(Target),
    ReleaseField(Target),
    RawShader,
}

#[derive(Debug, PartialEq)]
struct Attempt {
    target: Target,
    bounds: Rect,
    zoom: f32,
    logical: [f32; 2],
    pixels: [u32; 2],
    coverage_map: ScaleTranslate,
    slots: Vec<(String, &'static str)>,
    extent: Option<Vec<f32>>,
    opacity: f32,
    blend: ImageBlendMode,
}

type Trace = Rc<RefCell<Vec<Event>>>;

#[derive(Clone, Copy)]
struct Faults {
    allocate_layer: bool,
    port_on_layer: bool,
    missing_backdrop: bool,
    missing_image: bool,
}

impl Default for Faults {
    fn default() -> Self {
        Self {
            allocate_layer: true,
            port_on_layer: true,
            missing_backdrop: false,
            missing_image: false,
        }
    }
}

#[derive(Clone)]
struct FakePainter {
    target: Target,
    trace: Trace,
    faults: Faults,
    save_depth: usize,
}

impl FakePainter {
    fn new(faults: Faults) -> Self {
        Self {
            trace: Trace::default(),
            target: Target::Root,
            faults,
            save_depth: 0,
        }
    }

    fn port(&self) -> Rc<dyn GeneratedFillPainter> {
        Rc::new(FakePort(self.clone()))
    }

    fn push(&self, event: Event) {
        self.trace.borrow_mut().push(event);
    }

    fn paint(&mut self, draw: impl FnOnce(&mut PaintCx<'_>)) {
        let port = self.port();
        let saved = self.save_depth;
        with_generated_fill_painter(self, 2.0, port, |backend| draw(&mut PaintCx { backend }));
        assert_eq!(
            self.save_depth, saved,
            "the generated draw restores the target state"
        );
    }
}

impl RenderBackend for FakePainter {
    fn begin_frame(&mut self) {}
    fn end_frame(&mut self) {}
    fn with_texture_layer(
        &mut self,
        layer: TextureLayer,
        draw: &mut dyn FnMut(&mut dyn RenderBackend),
    ) -> bool {
        let TextureComposite::Color { opacity, .. } = layer.composite else {
            panic!("expected color capture")
        };
        self.push(Event::Capture(layer.backdrop, opacity));
        if !self.faults.allocate_layer {
            return false;
        }
        let mut child = Self {
            target: Target::Layer,
            save_depth: 0,
            ..self.clone()
        };
        if self.faults.port_on_layer {
            child.paint(|cx| draw(cx.backend));
        } else {
            draw(&mut child);
        }
        assert_eq!(child.save_depth, 0);
        true
    }
    fn draw_texture_shader(&mut self, _: &TextureShader<'_>) -> bool {
        self.push(Event::RawShader);
        false
    }
    fn fill_round_rect_shader(
        &mut self,
        _: Rect,
        _: f32,
        _: &str,
        _: &[(&str, &[f32])],
        _: f32,
        _: Color,
    ) {
        self.push(Event::RawShader);
    }
    fn fill_rect(&mut self, _: Rect, color: Color) {
        self.push(Event::Fill(self.target, color));
    }
    fn draw_text(&mut self, layout: &TextLayout, _: Point2D) {
        for run in layout.runs() {
            self.push(Event::Glyph(self.target, run.content.clone(), run.color));
        }
    }
    fn supports_pixel_masks(&self) -> bool {
        true
    }
    fn push_mask_source_layer(&mut self, luminance: bool) {
        assert!(!luminance);
        self.push(Event::Mask);
        self.save();
    }
    fn clip_polygon(&mut self, _: &[Point2D]) {
        self.push(Event::PolygonClip(self.target));
    }
    fn clip_svg_path_in_rect(&mut self, d: &str, fit: Rect, even_odd: bool) {
        self.push(Event::SvgClip(d.to_owned(), fit, even_odd));
    }
    fn fill_svg_path_in_rect_with_fill_rule(
        &mut self,
        d: &str,
        fit: Rect,
        color: Color,
        even_odd: bool,
    ) {
        assert_eq!(self.target, Target::Coverage);
        self.push(Event::SvgCoverage(d.to_owned(), fit, even_odd, color));
    }
    fn stroke_rect(&mut self, _: Rect, _: Color, _: f32) {}
    fn clip_rect(&mut self, _: Rect) {}
    fn stroke_line(&mut self, _: Point2D, _: Point2D, _: Color, _: f32) {}
    fn fill_round_rect(&mut self, _: Rect, _: f32, _: Color) {}
    fn stroke_round_rect(&mut self, _: Rect, _: f32, _: Color, _: f32) {}
    fn stroke_svg_path(&mut self, _: &str, _: Point2D, _: f32, _: Color, _: f32) {}
    fn save(&mut self) {
        self.save_depth += 1;
    }
    fn restore(&mut self) {
        self.save_depth = self
            .save_depth
            .checked_sub(1)
            .expect("restore without save");
    }
    fn translate(&mut self, _: Point2D) {}
    fn resize(&mut self, _: u32, _: u32) {}
    // The field must use the scope's camera DPR, not a target's scale.
    fn dpi_scale(&self) -> f32 {
        1.0
    }
    fn measure_text_weighted(&mut self, text: &str, _: f32, _: u16) -> f32 {
        text.chars().count() as f32 * 8.0
    }
}

struct FakePort(FakePainter);

/// Test-only stand-in for the host-owned context image, not an authored child.
struct Field(FakePainter);

impl Drop for Field {
    fn drop(&mut self) {
        self.0.push(Event::ReleaseField(self.0.target));
    }
}

impl GeneratedFillPainter for FakePort {
    fn draw_generated_fill(&self, _: &mut dyn RenderBackend, draw: &GeneratedFill<'_, '_>) -> bool {
        let get_uniform = |name| {
            draw.uniforms
                .iter()
                .find_map(|(key, values)| (*key == name).then_some(*values))
        };
        let logical: [f32; 2] = get_uniform("size").unwrap().try_into().unwrap();
        assert_eq!(get_uniform("resolution").unwrap(), logical);
        let slots = draw
            .children
            .iter()
            .map(|child| {
                let input = match child.input {
                    FillShaderInput::GeometrySdf => "field",
                    FillShaderInput::Authored(TextureInput::Source) => "source",
                    FillShaderInput::Authored(TextureInput::Backdrop) => "backdrop",
                    FillShaderInput::Authored(TextureInput::Image(_)) => "image",
                };
                (child.name.to_owned(), input)
            })
            .collect();
        self.0.push(Event::Attempt(Attempt {
            target: self.0.target,
            bounds: draw.bounds,
            zoom: draw.zoom,
            logical,
            pixels: draw.plan.binding().tile().pixels(),
            coverage_map: draw.plan.coverage_to_pixels(),
            slots,
            extent: get_uniform("field_texelExtent").map(|values| values.to_vec()),
            opacity: draw.opacity,
            blend: draw.blend,
        }));
        if draw.plan.analytic().is_some() {
            self.0.push(Event::Analytic);
        } else {
            draw.plan.paint_coverage(&mut FakePainter {
                target: Target::Coverage,
                save_depth: 0,
                ..self.0.clone()
            });
        }
        let _field = Field(self.0.clone());
        for child in draw.children {
            match child.input {
                FillShaderInput::Authored(TextureInput::Backdrop)
                    if self.0.faults.missing_backdrop =>
                {
                    return false
                }
                FillShaderInput::Authored(TextureInput::Image(_))
                    if self.0.faults.missing_image =>
                {
                    return false
                }
                _ => {}
            }
        }
        self.0.push(Event::Commit(self.0.target));
        true
    }
}

fn child(name: &str, input: ShaderTexture) -> SceneShaderTexture {
    SceneShaderTexture {
        name: name.into(),
        input,
        image_id: 44,
    }
}

fn generated(position: usize, name: &str) -> SceneGeneratedShaderTexture {
    SceneGeneratedShaderTexture {
        position,
        name: name.into(),
        input: GeneratedShaderInput::GeometrySdf,
    }
}

fn shader(
    textures: Vec<SceneShaderTexture>,
    generated_textures: Vec<SceneGeneratedShaderTexture>,
) -> SceneFillLayer {
    SceneFillLayer::Shader {
        shader: SceneShader {
            sample_time: Some(3.0),
            sksl: "// openpencil:pen-texture-extents-v1\nuniform float2 field_texelExtent;\n"
                .into(),
            uniforms: Vec::new(),
            textures,
            generated_textures,
            opacity: 0.75,
            fallback: Color::BLUE,
        },
        blend_mode: ImageBlendMode::Multiply,
    }
}

fn solid(color: Color) -> SceneFillLayer {
    SceneFillLayer::Solid {
        color,
        blend_mode: ImageBlendMode::Normal,
    }
}

fn mixed_path() -> SceneNode {
    let mut node = SceneNode::leaf("even-odd", NodeKind::Path);
    node.bounds = Rect::xywh(20.0, 30.0, 64.25, 48.5);
    node.opacity = 0.5;
    node.path_closed = true;
    node.even_odd_fill = true;
    node.points = [[23.0, 34.0], [41.0, 54.0], [23.0, 54.0], [41.0, 34.0]]
        .map(|[x, y]| Point2D::new(x, y))
        .to_vec();
    node.fill_layers = vec![
        solid(Color::GREEN),
        shader(
            vec![
                child("source", ShaderTexture::PreviousFill),
                child("back", ShaderTexture::Backdrop),
            ],
            vec![generated(1, "field"), generated(3, "alsoField")],
        ),
        solid(Color::RED),
    ];
    node
}

#[test]
fn generated_fill_is_in_order_in_an_independent_capture_with_the_same_even_odd_outline() {
    let node = mixed_path();
    let mut backend = FakePainter::new(Faults::default());
    backend.paint(|cx| {
        paint_node(
            cx,
            &node,
            Point2D::new(5.0, 7.0),
            3.0,
            Rect::xywh(0.0, 0.0, 400.0, 400.0),
        )
    });
    let relative = "M0 0 L18 20 L0 20 L18 0 L0 0 Z";
    let bounds = Rect::xywh(65.0, 97.0, 192.75, 145.5);
    assert_eq!(
        backend.trace.borrow().as_slice(),
        [
            Event::Capture(true, 0.5),
            Event::PolygonClip(Target::Layer),
            Event::Fill(Target::Layer, Color::RED),
            Event::SvgClip(relative.into(), Rect::xywh(74.0, 109.0, 54.0, 60.0), true),
            Event::Attempt(Attempt {
                target: Target::Layer,
                bounds,
                zoom: 3.0,
                logical: [64.25, 48.5],
                pixels: [129, 97],
                coverage_map: ScaleTranslate {
                    scale: [129.0 / 64.25, 2.0],
                    translate: [0.0; 2]
                },
                slots: [
                    ("source", "source"),
                    ("field", "field"),
                    ("back", "backdrop"),
                    ("alsoField", "field")
                ]
                .map(|(name, input)| (name.into(), input))
                .to_vec(),
                extent: Some(vec![129.0, 97.0]),
                opacity: 0.75,
                blend: ImageBlendMode::Multiply,
            }),
            Event::SvgCoverage(
                relative.into(),
                Rect::xywh(3.0, 4.0, 18.0, 20.0),
                true,
                Color::WHITE
            ),
            Event::Commit(Target::Layer),
            Event::ReleaseField(Target::Layer),
            Event::PolygonClip(Target::Layer),
            Event::Fill(Target::Layer, Color::GREEN),
        ]
    );
}

#[test]
fn a_missing_backdrop_after_field_preparation_aborts_only_the_generated_stage() {
    let node = mixed_path();
    let mut backend = FakePainter::new(Faults {
        missing_backdrop: true,
        ..Default::default()
    });
    backend.paint(|cx| {
        paint_node(
            cx,
            &node,
            Point2D::ZERO,
            1.0,
            Rect::xywh(0.0, 0.0, 200.0, 200.0),
        )
    });
    let trace = backend.trace.borrow();
    assert!(!trace
        .iter()
        .any(|event| matches!(event, Event::Commit(_) | Event::RawShader)));
    let transactions: Vec<_> = trace
        .iter()
        .filter_map(|event| match event {
            Event::Fill(Target::Layer, color) if *color == Color::RED => Some("lower"),
            Event::Attempt(_) => Some("attempt"),
            Event::ReleaseField(Target::Layer) => Some("release"),
            Event::Fill(Target::Layer, color) if *color == Color::GREEN => Some("upper"),
            _ => None,
        })
        .collect();
    assert_eq!(transactions, ["lower", "attempt", "release", "upper"]);
}

#[test]
fn allocation_failure_or_missing_layer_capability_never_samples_the_root() {
    for (allocate_layer, port_on_layer, target) in
        [(false, true, Target::Root), (true, false, Target::Layer)]
    {
        let mut node = SceneNode::leaf("rect", NodeKind::Rect);
        node.bounds = Rect::xywh(14.0, 20.0, 20.0, 30.0);
        node.fill_layers = vec![
            shader(
                vec![child("source", ShaderTexture::PreviousFill)],
                vec![generated(1, "field")],
            ),
            solid(Color::RED),
        ];
        let mut backend = FakePainter::new(Faults {
            allocate_layer,
            port_on_layer,
            ..Default::default()
        });
        backend.paint(|cx| assert!(paint_fill_layers(cx, &node, node.bounds, 1.0)));
        assert_eq!(
            backend.trace.borrow().as_slice(),
            [Event::Capture(false, 1.0), Event::Fill(target, Color::RED)]
        );
    }
}

#[test]
fn analytic_only_fill_has_no_ordinary_capture() {
    let mut node = SceneNode::leaf("rect", NodeKind::Rect);
    node.bounds = Rect::xywh(14.0, 20.0, 20.0, 30.0);
    node.corner_radius = 2.0;
    node.fill_layers = vec![shader(vec![], vec![generated(0, "field")])];
    let mut backend = FakePainter::new(Faults::default());
    backend.paint(|cx| assert!(paint_fill_layers(cx, &node, node.bounds, 1.0)));
    let trace = backend.trace.borrow();
    assert!(matches!(
        trace.as_slice(),
        [
            Event::Attempt(Attempt {
                target: Target::Root,
                pixels: [40, 60],
                ..
            }),
            Event::Analytic,
            Event::Commit(Target::Root),
            Event::ReleaseField(Target::Root)
        ]
    ));
}

#[test]
fn capability_is_scoped_to_one_painter_and_does_not_enable_other_targets() {
    let mut active = FakePainter::new(Faults::default());
    let foreign = FakePainter::new(Faults::default());
    active.paint(|cx| {
        assert!(pen_sdf_painter::current(cx.backend).is_some());
        assert!(pen_sdf_painter::current(&foreign).is_none());
    });
    assert!(pen_sdf_painter::current(&active).is_none());
}

#[test]
fn glyph_coverage_is_detached_and_a_failed_generated_fill_draws_only_the_normal_glyphs() {
    for missing_image in [false, true] {
        let mut node = SceneNode::leaf("text", NodeKind::Text);
        node.bounds = Rect::xywh(7.0, 11.0, 120.0, 48.0);
        node.text = Some("OX".into());
        node.font_size = 20.0;
        node.fill = Some(Color::GREEN);
        node.text_runs = vec![SceneTextRun {
            start: 0,
            end: 1,
            fill: Some(Color::BLUE),
            font_size: 20.0,
            font_weight: 400,
            italic: false,
            underline: false,
            strikethrough: false,
        }];
        node.fill_layers = vec![shader(
            vec![child(
                "image",
                ShaderTexture::Image {
                    url: "fixture.png".into(),
                },
            )],
            vec![generated(0, "field")],
        )];
        let mut backend = FakePainter::new(Faults {
            missing_image,
            ..Default::default()
        });
        backend.paint(|cx| paint_text_node(cx, &node, node.bounds, 3.0, &None));
        let trace = backend.trace.borrow();
        let [Event::Attempt(attempt), detached_o, detached_x, tail @ ..] = trace.as_slice() else {
            panic!("expected one attempt and actual glyph commands")
        };
        assert_eq!(
            (attempt.target, attempt.zoom, attempt.pixels),
            (Target::Root, 1.0, [240, 96])
        );
        assert_eq!(
            *detached_o,
            Event::Glyph(Target::Coverage, "O".into(), Color::WHITE.to_jian())
        );
        assert_eq!(
            *detached_x,
            Event::Glyph(Target::Coverage, "X".into(), Color::WHITE.to_jian())
        );
        if missing_image {
            assert_eq!(
                tail,
                [
                    Event::ReleaseField(Target::Root),
                    Event::Glyph(Target::Root, "O".into(), Color::BLUE.to_jian()),
                    Event::Glyph(Target::Root, "X".into(), Color::GREEN.to_jian())
                ]
            );
        } else {
            assert_eq!(
                tail,
                [
                    Event::Commit(Target::Root),
                    Event::ReleaseField(Target::Root),
                    Event::Mask,
                    Event::Glyph(Target::Root, "X".into(), Color::WHITE.to_jian()),
                    Event::Glyph(Target::Root, "O".into(), Color::BLUE.to_jian())
                ]
            );
        }
    }
}
