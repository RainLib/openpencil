//! Background (backdrop) blur save-layer tests for `canvas_viewport_paint.rs`.
//!
//! Split out of `canvas_viewport_paint_tests.rs` to keep every file
//! under the repository's 800-line cap.

use crate::layout_scene::{Effect, NodeKind, SceneNode};
use crate::render_backend::{TextureFilter, TextureInput, TextureLayer, TextureShader};
use crate::widgets::canvas_viewport_paint::paint_node;
use crate::widgets::PaintCx;
use crate::{Color, Point2D, Rect, RenderBackend, TextLayout};

#[derive(Default)]
struct BackdropCaptureBackend {
    ops: Vec<&'static str>,
    inputs: Vec<TextureInput>,
    time: Option<f32>,
}

impl RenderBackend for BackdropCaptureBackend {
    fn begin_frame(&mut self) {}
    fn end_frame(&mut self) {}
    fn fill_rect(&mut self, _: Rect, _: Color) {
        self.ops.push("fill");
    }
    fn stroke_rect(&mut self, _: Rect, _: Color, _: f32) {}
    fn draw_text(&mut self, _: &TextLayout, _: Point2D) {}
    fn clip_rect(&mut self, _: Rect) {
        self.ops.push("clip");
    }
    fn clip_round_rect(&mut self, _: Rect, _: f32) {
        self.ops.push("clip_round");
    }
    fn save(&mut self) {
        self.ops.push("save");
    }
    fn restore(&mut self) {
        self.ops.push("restore");
    }
    fn push_backdrop_blur_layer(&mut self, _: f32) {
        self.ops.push("backdrop");
    }
    fn with_texture_layer(
        &mut self,
        layer: TextureLayer,
        paint: &mut dyn FnMut(&mut dyn RenderBackend),
    ) -> bool {
        self.ops.push(if layer.backdrop {
            "lower-scene snapshot"
        } else {
            "capture"
        });
        paint(self);
        self.ops.push("composite");
        true
    }
    fn draw_texture_shader(&mut self, pass: &TextureShader<'_>) -> bool {
        self.ops.push("shader");
        self.inputs = pass.children.iter().map(|(_, input)| *input).collect();
        self.time = pass
            .uniforms
            .iter()
            .find(|(name, _)| *name == "time")
            .map(|(_, value)| value[0]);
        true
    }
    fn apply_texture_filter(&mut self, _: Rect, filter: TextureFilter) {
        if matches!(filter, TextureFilter::Shadow { .. }) {
            self.ops.push("shadow");
        }
    }
    fn translate(&mut self, _: Point2D) {}
    fn stroke_line(&mut self, _: Point2D, _: Point2D, _: Color, _: f32) {}
    fn fill_round_rect(&mut self, _: Rect, _: f32, _: Color) {
        self.ops.push("fill");
    }
    fn stroke_round_rect(&mut self, _: Rect, _: f32, _: Color, _: f32) {}
    fn stroke_svg_path(&mut self, _: &str, _: Point2D, _: f32, _: Color, _: f32) {}
    fn resize(&mut self, _: u32, _: u32) {}
    fn dpi_scale(&self) -> f32 {
        1.0
    }
}

#[test]
fn ascii_background_captures_nested_lower_scene_without_reclipping_object_alpha() {
    let doc = jian_ops_schema::load_str(r##"{"version":"1.1","children":[{
      "type":"frame","id":"crop","width":150,"height":142,"layout":"none",
      "clipContent":true,"cornerRadius":12,
      "children":[
        {"type":"rectangle","id":"ascii","x":20,"y":18,"width":142,"height":131,"cornerRadius":4,
         "fill":[{"type":"solid","color":"#DDDDAA95"}],
         "effects":[{"type":"shadow","offsetX":3,"offsetY":4,"blur":3,"spread":0,"color":"#00000080"},
                    {"type":"shader","preset":"ascii_motion","uniforms":{"speed":0}}]},
        {"type":"rectangle","id":"lower","width":178,"height":170,
         "fill":[{"type":"solid","color":"#CA4487B0"}]}
      ]}]}"##).unwrap().value;
    let state = op_editor_core::EditorState::from_document(doc);
    let scene = op_pen_loader::editor_state_to_active_page_layout_scene(&state);
    let node = &scene.active_page().unwrap().children[0];
    assert!(node.needs_shader_backdrop);
    let mut backend = BackdropCaptureBackend::default();
    crate::shader_clock::with_sample_time(2180, || {
        paint_node(
            &mut PaintCx {
                backend: &mut backend,
            },
            node,
            Point2D::ZERO,
            1.0,
            Rect::xywh(-10.0, -10.0, 250.0, 250.0),
        )
    });
    let index = |event| backend.ops.iter().position(|op| *op == event).unwrap();
    assert_eq!(
        backend.ops.iter().filter(|op| **op == "clip_round").count(),
        1,
        "retain only the existing ancestor crop"
    );
    assert!(index("clip_round") < index("lower-scene snapshot"));
    assert!(index("lower-scene snapshot") < index("shadow"));
    assert!(index("shadow") < index("shader"));
    assert!(matches!(
        backend.inputs.as_slice(),
        [TextureInput::Source, TextureInput::Backdrop]
    ));
    assert_eq!(
        backend.time,
        Some(2.18),
        "Speed zero consumes the same explicit export clock"
    );
}

#[test]
fn background_blur_clips_and_filters_before_node_fill() {
    let mut node = SceneNode::leaf("glass", NodeKind::Rect);
    node.bounds = Rect::xywh(0.0, 0.0, 100.0, 60.0);
    node.corner_radius = 8.0;
    node.fill = Some(Color::BLACK);
    node.effects = vec![Effect::BackgroundBlur { radius: 12.0 }];
    let mut backend = BackdropCaptureBackend::default();
    paint_node(
        &mut PaintCx {
            backend: &mut backend,
        },
        &node,
        Point2D::ZERO,
        1.0,
        Rect::xywh(-100.0, -100.0, 1000.0, 1000.0),
    );
    assert_eq!(
        backend.ops,
        vec![
            "save",
            "clip_round",
            "backdrop",
            "fill",
            "restore",
            "restore"
        ]
    );
}
