use crate::{test_measure, PlayCanvasSceneTarget, PreviewSession};
use jian_core::widget_state::WidgetState;
use jian_ops_schema::motion::MotionPreference;
use op_editor_core::Viewport;
use op_editor_ui::shader_clock::{animated_shader_on_screen, begin_frame};
use op_editor_ui::{Color, ImageBlendMode, Point2D, Rect, RenderBackend, TextLayout};

const DOCUMENT: &str = include_str!("../tests/fixtures/motion/routed_shader_clock.op");
const VIEWPORT: Rect = Rect::xywh(0.0, 0.0, 320.0, 480.0);

#[derive(Default, Debug, PartialEq)]
struct PaintSample {
    shaders: Vec<f32>,
    fades: Vec<f32>,
    wakes: bool,
}

impl RenderBackend for PaintSample {
    fn begin_frame(&mut self) {}
    fn end_frame(&mut self) {}
    fn fill_rect(&mut self, _: Rect, _: Color) {}
    fn stroke_rect(&mut self, _: Rect, _: Color, _: f32) {}
    fn draw_text(&mut self, _: &TextLayout, _: Point2D) {}
    fn clip_rect(&mut self, _: Rect) {}
    fn save(&mut self) {}
    fn push_composite_layer(&mut self, _: Rect, alpha: f32, _: ImageBlendMode) {
        self.fades.push(alpha);
    }
    fn restore(&mut self) {}
    fn translate(&mut self, _: Point2D) {}
    fn stroke_line(&mut self, _: Point2D, _: Point2D, _: Color, _: f32) {}
    fn fill_round_rect(&mut self, _: Rect, _: f32, _: Color) {}
    fn stroke_round_rect(&mut self, _: Rect, _: f32, _: Color, _: f32) {}
    fn stroke_svg_path(&mut self, _: &str, _: Point2D, _: f32, _: Color, _: f32) {}
    fn resize(&mut self, _: u32, _: u32) {}
    fn dpi_scale(&self) -> f32 {
        1.0
    }
    fn fill_round_rect_shader(
        &mut self,
        _: Rect,
        _: f32,
        _: &str,
        uniforms: &[(&str, &[f32])],
        _: f32,
        _: Color,
    ) {
        let (_, [time]) = uniforms
            .iter()
            .copied()
            .find(|(name, _)| *name == "time")
            .unwrap()
        else {
            panic!("time must be bound as a scalar");
        };
        self.shaders.push(*time);
    }
}

fn enter(doc: &jian_ops_schema::PenDocument) -> PreviewSession {
    PreviewSession::enter(
        doc,
        (320.0, 480.0),
        &Default::default(),
        0,
        false,
        false,
        test_measure(),
        50_000,
    )
    .unwrap()
}

fn paint(session: &PreviewSession, now_ms: u64, framed: bool) -> PaintSample {
    let mut sample = PaintSample::default();
    {
        let _frame = begin_frame(now_ms);
        if framed {
            let (root, _) = session.framed_root().unwrap();
            session.paint_framed_animated(
                &mut sample,
                &root,
                VIEWPORT,
                Point2D::ZERO,
                1.0,
                None,
                None,
                now_ms,
            );
        } else {
            session.paint_scene(&mut sample, VIEWPORT, (0.0, 0.0), 1.0, now_ms);
        }
    }
    sample.wakes = animated_shader_on_screen();
    sample
}

fn tap(session: &mut PreviewSession, id: &str, time: u64) {
    session.set_now_ms(time);
    let (x, y, w, h) = session.node_rect(id).unwrap();
    assert!(session.dispatch_tap(x + w / 2.0, y + h / 2.0), "{id}");
}

fn vector_x(session: &PreviewSession, id: &str) -> f32 {
    session
        .preview_scene_for_test()
        .active_page()
        .and_then(|page| page.find(id))
        .unwrap()
        .bounds
        .origin
        .x
}

fn switch_is_on(session: &PreviewSession, id: &str) -> bool {
    matches!(
        session.runtime().widget_states.get(id),
        Some(WidgetState::Toggle { on: true })
    )
}

#[test]
fn route_mount_shares_its_clock_with_shader_and_transition_and_reseeds_state_on_back() {
    let doc = jian_ops_schema::load_str(DOCUMENT).unwrap().value;
    let authored = serde_json::to_vec(&doc).unwrap();
    for framed in [true, false] {
        let mut play = enter(&doc);
        let before_mount = paint(&play, 50_200, framed);
        assert_eq!(before_mount.shaders, [0.0]);
        assert!(!before_mount.wakes);

        play.begin_lifecycle(50_220);
        tap(&mut play, "remember-switch", 50_400);
        tap(&mut play, "local-switch", 50_500);
        assert!(switch_is_on(&play, "remember-switch"));
        assert!(switch_is_on(&play, "local-switch"));

        tap(&mut play, "go-b", 50_720);
        assert!(play.reconcile(50_720).switched);
        assert_eq!(play.current_path_for_test(), "/b");
        assert!(play.transition_active());
        assert_eq!(vector_x(&play, "b-vector"), 34.0);

        play.set_now_ms(50_920);
        let mid = paint(&play, 50_920, framed);
        assert_eq!(mid.shaders, [0.5, 0.2], "outgoing holds, B advances");
        assert_eq!(mid.fades, [0.75, 0.25], "800 ms linear fade");
        assert_eq!(vector_x(&play, "b-vector"), 67.5);
        assert!(mid.wakes);
        assert_eq!(
            paint(&play, 51_920, framed),
            mid,
            "paint must not outrun the last vector sample"
        );

        play.pause();
        play.pump(53_920);
        assert_eq!(play.next_wake_deadline_ms(), None);
        let paused = paint(&play, 53_920, framed);
        assert_eq!(paused.shaders, mid.shaders);
        assert_eq!(paused.fades, mid.fades);
        assert_eq!(vector_x(&play, "b-vector"), 67.5);
        assert!(!paused.wakes);

        play.resume();
        play.set_now_ms(54_120);
        let resumed = paint(&play, 54_120, framed);
        assert_eq!(resumed.shaders, [0.5, 0.4]);
        assert_eq!(resumed.fades, [0.5, 0.5]);
        assert_eq!(vector_x(&play, "b-vector"), 101.0);

        tap(&mut play, "back-a", 54_540);
        assert!(play.reconcile(54_540).switched);
        assert_eq!(play.current_path_for_test(), "/");
        assert_eq!(vector_x(&play, "a-vector"), 24.0, "mount restarts on Pop");
        assert!(
            switch_is_on(&play, "remember-switch"),
            "app state is retained"
        );
        assert!(!switch_is_on(&play, "local-switch"), "unbound state resets");
        play.set_now_ms(54_740);
        let back = paint(&play, 54_740, framed);
        assert_eq!(back.shaders, [0.82, 0.2]);
        assert_eq!(back.fades, [0.75, 0.25]);
        assert_eq!(vector_x(&play, "a-vector"), 54.0);

        play.reset().unwrap();
        assert!(!switch_is_on(&play, "remember-switch"));
        assert_eq!(play.current_path_for_test(), "/");
        play.set_now_ms(54_940);
        assert_eq!(paint(&play, 54_940, framed).shaders, [0.2]);
        assert_eq!(
            vector_x(&play, "a-vector"),
            54.0,
            "reset drops the paused gap"
        );
    }
    assert_eq!(serde_json::to_vec(&doc).unwrap(), authored);

    let fresh_play = enter(&doc);
    assert!(!switch_is_on(&fresh_play, "remember-switch"));
    assert_eq!(fresh_play.current_path_for_test(), "/");
}

#[test]
fn reduced_motion_uses_the_shader_poster_and_skips_the_route_transition() {
    let doc = jian_ops_schema::load_str(DOCUMENT).unwrap().value;
    let mut play = enter(&doc);
    play.set_motion_preference(MotionPreference::Reduced);
    play.begin_lifecycle(50_220);
    tap(&mut play, "go-b", 50_720);
    assert!(play.reconcile(50_720).switched);
    assert!(!play.transition_active());
    play.set_now_ms(51_040);
    let frame = paint(&play, 51_040, true);
    assert_eq!(frame.shaders, [0.0]);
    assert!(!frame.wakes);
    assert_eq!(
        vector_x(&play, "b-vector"),
        168.0,
        "vector uses its terminal pose"
    );
}

#[derive(Default)]
struct PlainCanvasTarget {
    pixels: PaintSample,
    settled_zooms: Vec<f32>,
}

impl PlayCanvasSceneTarget for PlainCanvasTarget {
    fn backend_mut(&mut self) -> &mut dyn RenderBackend {
        &mut self.pixels
    }

    fn paint_scene_content(&mut self, zoom: f32, paint: &mut dyn FnMut(&mut dyn RenderBackend)) {
        self.settled_zooms.push(zoom);
        paint(&mut self.pixels);
    }
}

#[derive(Default)]
struct FadeCanvasTarget {
    canvas: PlainCanvasTarget,
    layers: Vec<(f32, Vec<f32>, Vec<f32>)>,
}

impl PlayCanvasSceneTarget for FadeCanvasTarget {
    fn backend_mut(&mut self) -> &mut dyn RenderBackend {
        self.canvas.backend_mut()
    }

    fn paint_scene_content(&mut self, zoom: f32, paint: &mut dyn FnMut(&mut dyn RenderBackend)) {
        self.canvas.paint_scene_content(zoom, paint);
    }

    fn paint_fade_scene_content(
        &mut self,
        zoom: f32,
        paint: &mut dyn FnMut(&mut dyn RenderBackend),
    ) {
        let pixels = &mut self.canvas.pixels;
        let (shader_start, fade_start) = (pixels.shaders.len(), pixels.fades.len());
        paint(pixels);
        self.layers.push((
            zoom,
            pixels.shaders[shader_start..].to_vec(),
            pixels.fades[fade_start..].to_vec(),
        ));
    }
}

#[test]
fn routed_shader_clock_canvas_fade_scope_is_per_layer_and_opt_in() {
    let camera = Viewport {
        pan_x: 19.0,
        pan_y: 11.0,
        zoom: 0.75,
    };
    for kind in ["fade", "slideLeft", "none"] {
        let fixture = DOCUMENT.replace(r#""kind": "fade""#, &format!(r#""kind": "{kind}""#));
        let doc = jian_ops_schema::load_str(&fixture).unwrap().value;
        let mut play = enter(&doc);
        play.begin_lifecycle(50_220);
        tap(&mut play, "go-b", 50_720);
        assert!(play.reconcile(50_720).switched);
        play.set_now_ms(50_920);
        assert_eq!(play.transition_active(), kind != "none", "{kind}");

        let _frame = begin_frame(50_920);
        let mut scoped = FadeCanvasTarget::default();
        play.paint_editor_canvas_scene(&mut scoped, VIEWPORT, camera, 50_920);
        let mut bare = PlainCanvasTarget::default();
        play.paint_editor_canvas_scene(&mut bare, VIEWPORT, camera, 50_920);
        let settled: &[f32] = if kind == "none" { &[0.75] } else { &[] };
        assert_eq!(scoped.canvas.settled_zooms.as_slice(), settled);
        assert_eq!(bare.settled_zooms.as_slice(), settled, "no implicit opt-in");
        assert_eq!(scoped.canvas.pixels, bare.pixels);
        match kind {
            "fade" => assert_eq!(
                scoped.layers,
                [(0.75, vec![0.5], vec![0.75]), (0.75, vec![0.2], vec![0.25])]
            ),
            "slideLeft" => assert!(scoped.layers.is_empty(), "Slide remains bare"),
            "none" => {
                assert!(scoped.layers.is_empty(), "Cut has no Fade layer");
                assert!(scoped.canvas.pixels.fades.is_empty());
                assert_eq!(scoped.canvas.pixels.shaders, [0.2], "only settled B paints");
            }
            _ => unreachable!(),
        }
    }
}
