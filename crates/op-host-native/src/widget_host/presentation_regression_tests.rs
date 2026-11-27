//! Native Skia integration for the shared presentation surface.

use super::WidgetHostNative;
use crate::backend::{NativeBackend, NativeFrameBackend};
use op_editor_core::{EditorState, LeftPanelTab, NodeId, ThemeMode, Viewport};
use op_editor_ui::{Point2D, Rect};
use op_preview_core::presentation_host::PresentationHost;
use skia_safe::{surfaces, AlphaType, ColorType, ImageInfo};

const DECK: &str = include_str!("../../../../docs/testing/fixtures/editor-ux-pair.op");
const PROTOTYPE: &str =
    include_str!("../../../op-preview-core/tests/fixtures/motion/routed_shader_clock.op");
const VIEW: (f32, f32) = (1298.0, 1029.0);

fn open(source: &str) -> WidgetHostNative {
    let doc = jian_ops_schema::load_str(source).unwrap().value;
    let mut state = EditorState::from_document(doc);
    state.editor_ui.theme_mode = ThemeMode::Dark;
    let mut host = WidgetHostNative::new();
    host.install_imported_state(state);
    host.last_viewport_w = VIEW.0;
    host.last_viewport_h = VIEW.1;
    host
}

fn raster(host: &mut WidgetHostNative, w: f32, h: f32) -> Vec<u8> {
    let size = (w as i32, h as i32);
    let mut backend = NativeBackend::with_dpi(1.0);
    let mut surface = surfaces::raster_n32_premul(size).unwrap();
    host.mark_paint_dirty_for_test();
    {
        let mut frame = NativeFrameBackend::new(&mut backend, surface.canvas());
        host.paint(&mut frame, w, h);
    }
    let mut pixels = vec![0; (w * h) as usize * 4];
    let info = ImageInfo::new(size, ColorType::RGBA8888, AlphaType::Unpremul, None);
    assert!(surface.read_pixels(&info, &mut pixels, w as usize * 4, (0, 0)));
    pixels
}

fn rgb(pixels: &[u8], width: f32, x: f32, y: f32) -> [u8; 3] {
    let i = (y as usize * width as usize + x as usize) * 4;
    pixels[i..i + 3].try_into().unwrap()
}

fn click(host: &mut WidgetHostNative, at: Point2D) {
    assert!(host.apply_press(at.x, at.y, VIEW.0, VIEW.1));
    assert!(host.apply_release_with_viewport(VIEW.0, VIEW.1));
}

#[test]
fn r6_deck_paints_both_slides_and_restores_editor_on_reentry() {
    let mut host = open(DECK);
    host.editor_state.editor_ui.scenario =
        Some(op_editor_core::scene_template_catalog::TemplateScene::Slides);
    host.editor_state.editor_ui.slides_panel.tab = LeftPanelTab::Slides;
    host.editor_state
        .set_single_selection(NodeId::new("square-card"));
    host.editor_state.viewport = Viewport {
        zoom: 0.73,
        pan_x: -24.0,
        pan_y: 91.0,
    };
    let camera = host.editor_state.viewport;
    let doc = host.editor_state.doc.clone();

    host.set_now_ms(1_000);
    assert!(host.enter_preview(VIEW));
    assert_eq!(
        host.presentation_shell(VIEW.0, VIEW.1).stage,
        Rect::xywh(0.0, 0.0, VIEW.0, VIEW.1)
    );
    // Stable stage pixels, after the separately tested editor handoff.
    host.set_now_ms(1_500);
    let first = raster(&mut host, VIEW.0, VIEW.1);
    assert_eq!(rgb(&first, VIEW.0, 50.0, 140.0), [255; 3]);
    assert_eq!(rgb(&first, VIEW.0, 8.0, 200.0), [24, 24, 27]);

    assert!(host.preview_dispatch_key("ArrowRight", false));
    let second = raster(&mut host, 390.0, 844.0);
    assert_eq!(rgb(&second, 390.0, 200.0, 430.0), [40, 55, 94]);
    assert_eq!(rgb(&second, 390.0, 50.0, 200.0), [24, 24, 27]);
    let a11y = host.accessibility_tree_update(390.0, 844.0);
    assert!(a11y
        .nodes
        .iter()
        .any(|(_, node)| node.label() == Some("Previous slide")));
    assert!(!a11y
        .nodes
        .iter()
        .any(|(_, node)| node.label() == Some("Title bar")));
    assert!(
        !host.apply_a11y_action(1010, false),
        "old editor node cannot be activated"
    );

    assert!(host.preview_dispatch_key("PageUp", false));
    assert!(host.apply_escape());
    assert_eq!(host.editor_state.ui.active_page_index, 0);
    assert_eq!(host.editor_state.viewport, camera);
    assert_eq!(
        host.editor_state.editor_ui.slides_panel.tab,
        LeftPanelTab::Slides
    );
    assert_eq!(host.editor_state.doc, doc);
    assert!(
        host.apply_nudge(1.0, 0.0),
        "the editor can nudge the original selection"
    );
    assert_ne!(host.editor_state.doc, doc);
    assert!(host.apply_undo());
    assert_eq!(host.editor_state.doc, doc);

    assert!(host.enter_preview(VIEW));
    assert_eq!(
        host.editor_state
            .preview_slideshow()
            .unwrap()
            .current_board(),
        Some("board-1")
    );
    assert_eq!(host.editor_state.viewport, camera);
}

#[test]
fn r6_prototype_clicks_keep_bound_state_and_animate_through_native_skia() {
    use jian_core::value::RuntimeValue;

    let mut host = open(PROTOTYPE);
    let authored = host.editor_state.doc.clone();
    let camera = host.editor_state.viewport;
    host.set_now_ms(1_000);
    assert!(host.enter_preview(VIEW));
    assert!(!host.preview_slideshow_active());
    host.set_now_ms(2_000);
    let _ = raster(&mut host, VIEW.0, VIEW.1);
    assert_eq!(
        host.preview.as_ref().unwrap().framed_root().unwrap().0,
        "screen-a"
    );

    fn at(host: &WidgetHostNative, x: f32, y: f32) -> Point2D {
        let frame = host
            .preview_device_frame
            .as_ref()
            .expect("phone Play geometry");
        frame.content_origin + Point2D::new(x, y) * frame.fit
    }

    let point = at(&host, 269.0, 312.0);
    click(&mut host, point);
    assert_eq!(
        host.preview
            .as_ref()
            .unwrap()
            .app_state_value_for_test("remembered"),
        Some(RuntimeValue::from_bool(true)),
    );
    let point = at(&host, 160.0, 432.0);
    click(&mut host, point);

    let mut phases = Vec::new();
    for dt in [0, 400, 600, 800] {
        host.set_now_ms(2_000 + dt);
        let frame = raster(&mut host, VIEW.0, VIEW.1);
        assert_eq!(
            host.preview.as_ref().unwrap().framed_root().unwrap().0,
            "screen-b"
        );
        let inner = at(&host, 160.0, 269.0);
        let outer = at(&host, 32.0, 124.0);
        phases.push(rgb(&frame, VIEW.0, inner.x, inner.y));
        if dt == 800 {
            assert_eq!(rgb(&frame, VIEW.0, outer.x, outer.y), [250, 246, 239]);
        }
    }
    assert!(
        phases.windows(2).all(|pair| pair[0] != pair[1]),
        "{phases:?}"
    );

    let point = at(&host, 160.0, 432.0);
    click(&mut host, point);
    let _ = raster(&mut host, VIEW.0, VIEW.1);
    host.set_now_ms(3_800);
    let _ = raster(&mut host, VIEW.0, VIEW.1);
    let preview = host.preview.as_ref().unwrap();
    assert_eq!(preview.framed_root().unwrap().0, "screen-a");
    assert_eq!(
        preview.app_state_value_for_test("remembered"),
        Some(RuntimeValue::from_bool(true))
    );

    assert!(host.apply_escape());
    host.set_now_ms(4_800);
    let _ = raster(&mut host, VIEW.0, VIEW.1);
    assert!(!host.preview_active());
    assert_eq!(host.editor_state.viewport, camera);
    assert_eq!(host.editor_state.doc, authored);
}
