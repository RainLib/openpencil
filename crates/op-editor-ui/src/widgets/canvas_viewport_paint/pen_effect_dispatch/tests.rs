use super::*;
use crate::{
    layout_scene::{BlurEffect, DropShadow, SceneGeneratedShaderTexture, SceneShaderTexture},
    pen_effect_painter::{with_pen_effect_painter, PenEffectPainter},
    pen_sdf::LocalRect,
    render_backend::TextureShader,
    widgets::canvas_viewport_paint::{paint_node_with_options_hiding, PenEffectScale},
    Color, Point2D, TextLayout,
};

const ORIGIN: Point2D = Point2D::new(5.0, 7.0);
const ROOT_BOUNDS: Rect = Rect::xywh(21.75, 34.25, 64.0, 48.0);
const SCISSOR: Rect = Rect::xywh(84.0, 138.0, 19.0, 31.0);
const SOURCE_MARK: Color = Color::rgb_u8(18, 231, 56);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Canvas,
    Texture(usize),
    Object(usize),
}

impl Target {
    fn depth(self) -> usize {
        match self {
            Self::Canvas => 0,
            Self::Texture(i) | Self::Object(i) => i,
        }
    }
}

#[derive(Debug, PartialEq)]
enum Event {
    Clip(Target, Rect),
    Fill(Target, Rect, Color),
    Stroke(Target, Color),
    Rotate(Target, f32),
    Scale(Target, Point2D),
    Composite(Target, f32, ImageBlendMode),
    OuterShadow(Target, Rect, f32, Color),
    Inset(Target, Color),
    Blur(Target, f32),
    OuterBackdrop(Target, f32),
    Layer(Target, Option<Rect>, bool, f32, ImageBlendMode),
    OldShader(Target, String),
    OldFilter(Target, Filter),
    Attempt(Box<Attempt>),
    Discard(Target, usize),
    Commit(Target, usize),
}

#[derive(Debug, PartialEq)]
enum Filter {
    Blur(f32),
    Backdrop(f32),
    Shadow,
}

#[derive(Debug, PartialEq)]
struct Attempt {
    target: Target,
    index: usize,
    outer: bool,
    bounds: Rect,
    logical_origin: Point2D,
    resolution: Vec<f32>,
    visual: LocalRect,
    pixels: [u32; 2],
    raster: ScaleTranslate,
    object_sample: ScaleTranslate,
    field_sample: Option<ScaleTranslate>,
    children: Vec<(String, PenEffectInput, Option<Vec<f32>>)>,
    has_source: bool,
    shader_opacity: f32,
}

#[derive(Clone, Copy)]
enum Failure {
    None,
    AfterSource(usize),
    SameTarget,
    Unbound,
}

#[derive(Clone)]
struct Fake {
    target: Target,
    saves: usize,
    nested_scope: bool,
    failure: Failure,
    trace: Rc<RefCell<Vec<Event>>>,
}

impl Fake {
    fn new(failure: Failure) -> Self {
        Self {
            target: Target::Canvas,
            saves: 0,
            nested_scope: true,
            failure,
            trace: Rc::default(),
        }
    }

    fn record(&self, event: Event) {
        self.trace.borrow_mut().push(event);
    }

    fn with_port<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let port = Rc::new(Port(self.clone()));
        with_pen_effect_painter(self, PenEffectScale::Raster(2.0), port, f)
    }

    fn object(&self) -> Self {
        Self {
            target: Target::Object(self.target.depth() + 1),
            saves: 0,
            ..self.clone()
        }
    }
}

impl RenderBackend for Fake {
    fn begin_frame(&mut self) {}
    fn end_frame(&mut self) {}
    fn fill_rect(&mut self, rect: Rect, color: Color) {
        self.record(Event::Fill(self.target, rect, color));
    }
    fn stroke_rect(&mut self, _: Rect, color: Color, _: f32) {
        self.record(Event::Stroke(self.target, color));
    }
    fn draw_text(&mut self, _: &TextLayout, _: Point2D) {}
    fn clip_rect(&mut self, bounds: Rect) {
        self.record(Event::Clip(self.target, bounds));
    }
    fn clip_round_rect(&mut self, bounds: Rect, _: f32) {
        self.clip_rect(bounds);
    }
    fn stroke_line(&mut self, _: Point2D, _: Point2D, _: Color, _: f32) {}
    fn fill_round_rect(&mut self, rect: Rect, _: f32, color: Color) {
        self.fill_rect(rect, color);
    }
    fn stroke_round_rect(&mut self, rect: Rect, _: f32, color: Color, width: f32) {
        self.stroke_rect(rect, color, width);
    }
    fn stroke_svg_path(&mut self, _: &str, _: Point2D, _: f32, _: Color, _: f32) {}
    fn save(&mut self) {
        self.saves += 1;
    }
    fn restore(&mut self) {
        self.saves = self.saves.checked_sub(1).expect("balanced painter stack");
    }
    fn translate(&mut self, _: Point2D) {}
    fn rotate(&mut self, radians: f32, _: Point2D) {
        self.record(Event::Rotate(self.target, radians));
    }
    fn scale(&mut self, scale: Point2D, _: Point2D) {
        self.record(Event::Scale(self.target, scale));
    }
    fn push_composite_layer(&mut self, _: Rect, opacity: f32, mode: ImageBlendMode) {
        self.record(Event::Composite(self.target, opacity, mode));
        self.save();
    }
    fn push_blur_layer(&mut self, sigma: f32) {
        self.record(Event::Blur(self.target, sigma));
        self.save();
    }
    fn fill_drop_shadow(&mut self, r: Rect, _: f32, blur: f32, ink: Color) {
        self.record(Event::OuterShadow(self.target, r, blur, ink));
    }
    fn fill_inner_shadow_svg_path_with_fill_rule(
        &mut self,
        _: &str,
        _: Rect,
        _: f32,
        _: f32,
        _: f32,
        color: Color,
        _: bool,
    ) {
        self.record(Event::Inset(self.target, color));
    }
    fn draw_texture_shader(&mut self, shader: &TextureShader<'_>) -> bool {
        self.record(Event::OldShader(self.target, label(shader.sksl).into()));
        true
    }
    fn apply_texture_filter(&mut self, _: Rect, filter: TextureFilter) {
        let filter = match filter {
            TextureFilter::Blur { sigma } => Filter::Blur(sigma),
            TextureFilter::BackdropBlur { sigma } => Filter::Backdrop(sigma),
            TextureFilter::Shadow { .. } => Filter::Shadow,
        };
        self.record(Event::OldFilter(self.target, filter));
    }
    fn with_texture_layer(
        &mut self,
        layer: TextureLayer,
        draw: &mut dyn FnMut(&mut dyn RenderBackend),
    ) -> bool {
        let TextureComposite::Color { opacity, mode } = layer.composite else {
            panic!("color only")
        };
        self.record(Event::Layer(
            self.target,
            layer.bounds,
            layer.backdrop,
            opacity,
            mode,
        ));
        // Reuse the wrapper object, as a CanvasKit-style backend can.
        // The scope must still be rebound to the actual texture target.
        let outer = self.target;
        let saves = std::mem::take(&mut self.saves);
        self.target = Target::Texture(outer.depth() + 1);
        if self.nested_scope {
            self.with_port(|inner| draw(inner));
        } else {
            draw(self);
        }
        assert_eq!(self.saves, 0);
        self.saves = saves;
        self.target = outer;
        true
    }
    fn image_resident(&mut self, _: u64) -> bool {
        true
    }
    fn resize(&mut self, _: u32, _: u32) {}
    fn dpi_scale(&self) -> f32 {
        1.0
    }
}

struct Port(Fake);

impl PenEffectPainter for Port {
    fn draw_pen_effect(
        &self,
        active: &mut dyn RenderBackend,
        draw: &PenEffectDraw<'_>,
        source: Option<PenEffectSource<'_>>,
    ) -> bool {
        let target = self.0.target;
        let uniform = |name: &str| {
            draw.uniforms
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.to_vec())
        };
        self.0.record(Event::Attempt(Box::new(Attempt {
            target,
            index: draw.cut_index,
            outer: matches!(&draw.composition, PenEffectComposition::Outer { .. }),
            bounds: draw.bounds,
            logical_origin: draw.logical_origin,
            resolution: uniform("size").unwrap(),
            visual: draw.capture.domain().output(),
            pixels: draw.capture.pixels(),
            raster: draw.painter_to_capture,
            object_sample: draw.capture.image_to_fragment(),
            field_sample: draw.field.map(|f| f.image_to_fragment()),
            children: draw
                .children
                .iter()
                .map(|child| {
                    (
                        child.name.into(),
                        child.input,
                        child.extent_uniform.as_deref().and_then(uniform),
                    )
                })
                .collect(),
            has_source: source.is_some(),
            shader_opacity: draw.shader_opacity,
        })));
        if let Some(source) = source {
            let mut detached = self.0.object();
            let succeeded = match self.0.failure {
                Failure::SameTarget => source.paint(active),
                Failure::Unbound => source.paint(&mut detached),
                _ => detached.with_port(|painter| source.paint(painter)),
            };
            assert_eq!(detached.saves, 0);
            if !succeeded {
                self.0.record(Event::Discard(target, draw.cut_index));
                return false;
            }
        }
        if matches!(self.0.failure, Failure::AfterSource(i) if i == draw.cut_index) {
            self.0.record(Event::Discard(target, draw.cut_index));
            return false;
        }
        if let PenEffectComposition::Outer {
            opacity,
            blend,
            backdrop,
        } = &draw.composition
        {
            active.push_composite_layer(draw.bounds, *opacity, *blend);
            if let Some(backdrop) = backdrop {
                active.save();
                (backdrop.clip)(active);
                self.0.record(Event::OuterBackdrop(target, backdrop.sigma));
                active.restore();
            }
        }
        active.fill_rect(draw.bounds, SOURCE_MARK);
        if matches!(&draw.composition, PenEffectComposition::Outer { .. }) {
            active.restore();
        }
        self.0.record(Event::Commit(target, draw.cut_index));
        true
    }
}

fn label(source: &str) -> &str {
    source.lines().last().unwrap()
}

fn stage(name: &str, inputs: &[(&str, PenEffectInput)]) -> SceneEffectStage {
    use std::fmt::Write as _;
    let mut sksl = String::from("// openpencil:pen-texture-extents-v1\n");
    let mut textures = vec![];
    let mut generated_textures = vec![];
    for (i, &(name, input)) in inputs.iter().enumerate() {
        writeln!(sksl, "uniform shader {name};").unwrap();
        writeln!(sksl, "uniform float2 {name}_texelExtent;").unwrap();
        let (input, image_id) = match input {
            PenEffectInput::SubtreeSdf => {
                generated_textures.push(SceneGeneratedShaderTexture {
                    position: i,
                    name: name.into(),
                    input: GeneratedShaderInput::SubtreeSdf,
                });
                continue;
            }
            PenEffectInput::Object => (ShaderTexture::Object, 0),
            PenEffectInput::Backdrop => (ShaderTexture::Backdrop, 0),
            PenEffectInput::Image(id) => (
                ShaderTexture::Image {
                    url: "synthetic.png".into(),
                },
                id,
            ),
        };
        textures.push(SceneShaderTexture {
            name: name.into(),
            input,
            image_id,
        });
    }
    writeln!(sksl, "// {name}").unwrap();
    SceneEffectStage::PenShader(SceneShader {
        sample_time: Some(3.25),
        sksl,
        uniforms: vec![],
        textures,
        generated_textures,
        opacity: 0.75,
        fallback: Color::WHITE,
    })
}

fn shape(id: &str, bounds: Rect, color: Color) -> SceneNode {
    let mut node = SceneNode::leaf(id, NodeKind::Rect);
    node.bounds = bounds;
    node.fill = Some(color);
    node
}

fn fixture() -> SceneNode {
    let mut root = shape("receiver", ROOT_BOUNDS, Color::RED);
    root.kind = NodeKind::Frame;
    root.uses_shader_textures = true;
    root.composite_opacity = 0.4;
    root.blend_mode = ImageBlendMode::Multiply;
    root
}

fn draw_node<'a>(
    backend: &mut Fake,
    node: &'a SceneNode,
    scoped: bool,
    cull: Rect,
) -> PaintNodeHits<'a> {
    let render = |backend: &mut Fake| {
        paint_node_with_options_hiding(
            &mut PaintCx { backend },
            node,
            ORIGIN,
            4.0,
            None,
            cull,
            None,
            Some("receiver"),
            Some("turn"),
            None,
            Some("filtered"),
            0,
            None,
            None,
            None,
        )
    };
    if scoped {
        backend.with_port(render)
    } else {
        render(backend)
    }
}

fn attempts(events: &[Event]) -> Vec<&Attempt> {
    events
        .iter()
        .filter_map(|event| match event {
            Event::Attempt(attempt) => Some(attempt.as_ref()),
            _ => None,
        })
        .collect()
}

const VIEW: Rect = Rect::xywh(-100.0, -100.0, 700.0, 700.0);

#[test]
fn pen_effect_dispatch_replays_strictly_previous_cuts_with_the_same_full_crop() {
    let mut node = fixture();
    node.needs_shader_backdrop = true;
    node.rotation = 0.5;
    node.children.push(shape(
        "overflow",
        Rect::xywh(10.75, 27.25, 80.0, 60.0),
        Color::BLUE,
    ));
    let mut turn = shape("turn", Rect::xywh(28.0, 40.0, 8.0, 6.0), Color::GREEN);
    turn.rotation = 0.25;
    turn.flip_y = true;
    turn.composite_opacity = 0.3;
    node.children.push(turn);
    let far = Rect::xywh(-2000.0, -2000.0, 4.0, 4.0);
    let mut hidden = shape("hidden", far, Color::WHITE);
    hidden.hidden = true;
    node.children
        .extend([hidden, shape("filtered", far, Color::WHITE)]);
    node.effect_stack = vec![
        stage("first", &[("object", PenEffectInput::Object)]),
        SceneEffectStage::Ordinary(Effect::BackgroundBlur { radius: 6.0 }),
        stage(
            "middle",
            &[
                ("field", PenEffectInput::SubtreeSdf),
                ("back", PenEffectInput::Backdrop),
            ],
        ),
        SceneEffectStage::Ordinary(Effect::BackgroundBlur { radius: 8.0 }),
        stage(
            "last",
            &[
                ("object", PenEffectInput::Object),
                ("field", PenEffectInput::SubtreeSdf),
                ("bitmap", PenEffectInput::Image(14)),
                ("back", PenEffectInput::Backdrop),
                ("again", PenEffectInput::SubtreeSdf),
            ],
        ),
    ];
    let mut backend = Fake::new(Failure::None);
    backend.clip_rect(SCISSOR);
    let hits = draw_node(&mut backend, &node, true, VIEW);
    assert_eq!(hits.selected_node.map(|n| n.id.as_str()), Some("turn"));
    assert_eq!(
        hits.selected_transforms
            .iter()
            .map(|t| t.rotation)
            .collect::<Vec<_>>(),
        [0.5, 0.25]
    );
    assert_eq!(
        hits.hover_child_rects.len(),
        2,
        "detached replays must not contribute hits"
    );
    assert_eq!(backend.saves, 0);
    let events = backend.trace.borrow();
    let attempts = attempts(&events);
    assert_eq!(
        attempts
            .iter()
            .map(|a| (a.index, a.target, a.outer))
            .collect::<Vec<_>>(),
        [
            (4, Target::Texture(1), true),
            (2, Target::Object(2), false),
            (0, Target::Object(3), false),
        ]
    );
    for attempt in &attempts {
        assert_eq!(attempt.bounds, Rect::xywh(48.0, 116.0, 320.0, 240.0));
        assert_eq!(attempt.logical_origin, Point2D::new(92.0, 144.0));
        assert_eq!(attempt.resolution, [64.0, 48.0]);
        assert_eq!(
            attempt.visual,
            LocalRect {
                origin: [-11.0, -7.0],
                size: [80.0, 60.0]
            }
        );
        assert_eq!(attempt.pixels, [160, 120]);
        assert_eq!(
            attempt.raster,
            ScaleTranslate {
                scale: [0.5; 2],
                translate: [-24.0, -58.0]
            }
        );
        assert_eq!(
            attempt.object_sample,
            ScaleTranslate {
                scale: [0.5; 2],
                translate: [-11.0, -7.0]
            }
        );
        assert!(attempt.has_source);
        assert_eq!(attempt.shader_opacity, 0.75);
    }
    assert_eq!(attempts[0].field_sample, Some(attempts[0].object_sample));
    let slots: Vec<_> = attempts[0]
        .children
        .iter()
        .map(|(name, input, extent)| (name.as_str(), *input, extent.as_deref()))
        .collect();
    assert_eq!(
        slots,
        [
            ("object", PenEffectInput::Object, Some(&[128.0, 96.0][..])),
            (
                "field",
                PenEffectInput::SubtreeSdf,
                Some(&[128.0, 96.0][..])
            ),
            ("bitmap", PenEffectInput::Image(14), None),
            ("back", PenEffectInput::Backdrop, None),
            (
                "again",
                PenEffectInput::SubtreeSdf,
                Some(&[128.0, 96.0][..])
            ),
        ]
    );
    assert_eq!(attempts[1].children[1].1, PenEffectInput::Backdrop);
    let commits: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            Event::Commit(_, index) => Some(*index),
            _ => None,
        })
        .collect();
    assert_eq!(commits, [0, 2, 4]);
    assert!(events.contains(&Event::Clip(Target::Canvas, SCISSOR)));
    assert!(events.contains(&Event::OuterBackdrop(Target::Texture(1), 20.0)));
    assert!(events.contains(&Event::Composite(
        Target::Texture(1),
        0.4,
        ImageBlendMode::Multiply
    )));
    assert!(events.contains(&Event::Composite(
        Target::Object(4),
        0.3,
        ImageBlendMode::Normal
    )));
    assert!(events.contains(&Event::Rotate(Target::Object(4), 0.25)));
    assert!(!events.iter().any(|e| matches!(
        e,
        Event::Clip(Target::Object(_), _)
            | Event::Composite(Target::Object(_), 0.4, _)
            | Event::Rotate(Target::Object(_), 0.5)
            | Event::OuterBackdrop(Target::Object(_), _)
            | Event::OldShader(_, _)
    )));
}

fn shadow(x: f32, y: f32, radius: f32, inner: bool, color: Color) -> SceneEffectStage {
    SceneEffectStage::Ordinary(Effect::DropShadow(DropShadow {
        offset_x: x,
        offset_y: y,
        blur: radius,
        inner,
        color,
        blend_mode: ImageBlendMode::Normal,
    }))
}

fn blur(radius: f32) -> SceneEffectStage {
    SceneEffectStage::Ordinary(Effect::Blur(BlurEffect { radius }))
}

#[test]
fn pen_effect_dispatch_ordinary_source_paints_own_shadows_and_real_children_under_combined_blur() {
    let mut node = fixture();
    node.clip_content = true;
    node.children.push(shape(
        "turn",
        Rect::xywh(20.0, 40.0, 12.0, 18.0),
        Color::BLUE,
    ));
    node.children[0].flip_x = true;
    node.children[0].rotation = 0.25;
    node.children[0].composite_opacity = 0.3;
    node.effect_stack = vec![
        blur(6.0),
        shadow(-7.0, 0.0, 4.0, false, Color::BLACK),
        stage("receiving", &[("sdf", PenEffectInput::SubtreeSdf)]),
        shadow(8.0, -3.0, 2.0, false, Color::GREEN),
        shadow(3.0, 1.0, 3.0, true, Color::BLACK),
        blur(8.0),
        SceneEffectStage::Ordinary(Effect::BackgroundBlur { radius: 30.0 }),
    ];
    let mut backend = Fake::new(Failure::None);
    draw_node(&mut backend, &node, true, VIEW);
    let events = backend.trace.borrow();
    let object = Target::Object(1);
    let actual: Vec<_> = events
        .iter()
        .filter(|e| {
            matches!(
                e,
                Event::Blur(Target::Object(_), _)
                    | Event::OuterShadow(Target::Object(_), _, _, _)
                    | Event::Fill(Target::Object(_), _, _)
                    | Event::Inset(Target::Object(_), _)
                    | Event::Clip(Target::Object(_), _)
                    | Event::Scale(Target::Object(_), _)
                    | Event::Rotate(Target::Object(_), _)
                    | Event::Composite(Target::Object(_), _, _)
            )
        })
        .collect();
    let expected = [
        Event::Blur(object, 20.0),
        Event::OuterShadow(
            object,
            Rect::xywh(64.0, 144.0, 256.0, 192.0),
            16.0,
            Color::BLACK,
        ),
        Event::OuterShadow(
            object,
            Rect::xywh(124.0, 132.0, 256.0, 192.0),
            8.0,
            Color::GREEN,
        ),
        Event::Fill(object, Rect::xywh(92.0, 144.0, 256.0, 192.0), Color::RED),
        Event::Inset(object, Color::BLACK),
        Event::Clip(object, Rect::xywh(92.0, 144.0, 256.0, 192.0)),
        Event::Scale(object, Point2D::new(-1.0, 1.0)),
        Event::Rotate(object, 0.25),
        Event::Composite(object, 0.3, ImageBlendMode::Normal),
        Event::Fill(object, Rect::xywh(85.0, 167.0, 48.0, 72.0), Color::BLUE),
    ];
    assert_eq!(actual, expected.iter().collect::<Vec<_>>());
    assert!(events.contains(&Event::OuterBackdrop(Target::Canvas, 60.0)));
    assert!(events.contains(&Event::Composite(
        Target::Canvas,
        0.4,
        ImageBlendMode::Multiply
    )));
    assert!(!events.iter().any(|e| matches!(e, Event::OldFilter(_, _))));
}

#[test]
fn pen_effect_dispatch_failure_matches_ordered_fallback_before_any_visible_commit() {
    let mut node = fixture();
    node.children.push(shape(
        "turn",
        Rect::xywh(22.0, 38.0, 14.0, 18.0),
        Color::BLUE,
    ));
    node.effect_stack = vec![
        stage("first", &[("object", PenEffectInput::Object)]),
        blur(8.0),
        stage("receiving", &[("sdf", PenEffectInput::SubtreeSdf)]),
    ];
    let mut unbound = Fake::new(Failure::None);
    draw_node(&mut unbound, &node, false, VIEW);
    let expected = unbound.trace.borrow();
    assert!(attempts(&expected).is_empty());
    assert!(expected.contains(&Event::OldShader(Target::Texture(1), "// first".into())));
    assert!(expected.contains(&Event::OldFilter(Target::Texture(1), Filter::Blur(16.0))));
    for (failure, scratch_committed) in [
        (Failure::AfterSource(0), false),
        (Failure::AfterSource(2), true),
        (Failure::SameTarget, false),
        (Failure::Unbound, false),
    ] {
        let mut backend = Fake::new(failure);
        let hits = draw_node(&mut backend, &node, true, VIEW);
        assert_eq!(hits.selected_node.map(|n| n.id.as_str()), Some("turn"));
        let events = backend.trace.borrow();
        assert!(events.contains(&Event::Discard(Target::Canvas, 2)));
        assert_eq!(
            events.contains(&Event::Commit(Target::Object(1), 0)),
            scratch_committed,
        );
        assert!(!events.contains(&Event::Commit(Target::Canvas, 2)));
        let fallback_start = events
            .iter()
            .position(|event| matches!(event, Event::Discard(Target::Canvas, 2)))
            .unwrap()
            + 1;
        assert_eq!(&events[fallback_start..], expected.as_slice());
    }
}

mod geometry;

#[test]
fn pen_effect_dispatch_mixed_stack_or_unbound_texture_stays_on_the_existing_path() {
    let mut node = fixture();
    let SceneEffectStage::PenShader(native) = stage("native", &[]) else {
        unreachable!()
    };
    node.effect_stack = vec![
        stage("pen", &[("object", PenEffectInput::Object)]),
        SceneEffectStage::Shader(native),
    ];
    let mut backend = Fake::new(Failure::None);
    draw_node(&mut backend, &node, true, VIEW);
    let events = backend.trace.borrow();
    assert!(attempts(&events).is_empty());
    let old: Vec<_> = events
        .iter()
        .filter_map(|e| match e {
            Event::OldShader(_, name) => Some(name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(old, ["// pen", "// native"]);
    drop(events);

    node.effect_stack.pop();
    node.needs_shader_backdrop = true;
    backend.trace.borrow_mut().clear();
    backend.nested_scope = false;
    draw_node(&mut backend, &node, true, VIEW);
    let events = backend.trace.borrow();
    assert!(
        attempts(&events).is_empty(),
        "same wrapper cannot inherit the root's port"
    );
    assert!(events.contains(&Event::OldShader(Target::Texture(2), "// pen".into())));
}

#[test]
fn pen_effect_dispatch_shader_without_object_keeps_editor_hits_without_replaying_content() {
    let mut node = fixture();
    let mut turn = shape("turn", Rect::xywh(28.0, 40.0, 8.0, 6.0), Color::BLUE);
    turn.rotation = 0.25;
    node.children.push(turn);
    node.effect_stack = vec![
        stage("before", &[("object", PenEffectInput::Object)]),
        stage("latest", &[]),
    ];
    let mut backend = Fake::new(Failure::None);
    let hits = draw_node(&mut backend, &node, true, VIEW);
    assert_eq!(hits.selected_node.map(|n| n.id.as_str()), Some("turn"));
    assert_eq!(hits.selected_transforms[0].rotation, 0.25);
    let events = backend.trace.borrow();
    let attempts = attempts(&events);
    assert_eq!(attempts.len(), 1);
    assert_eq!(attempts[0].index, 1);
    assert!(!attempts[0].has_source);
    assert!(!events
        .iter()
        .any(|e| matches!(e, Event::Fill(_, _, ink) if *ink == Color::BLUE)));
}
