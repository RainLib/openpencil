//! R27 uses the real native WidgetHost and Skia raster surface. This is
//! not a winit window, physical keyboard, window-manager or fullscreen test.
#![cfg(all(feature = "gl-host", not(target_os = "windows")))]

use op_editor_core::{EditorState, LeftPanelTab, NodeId, ThemeMode, Viewport};
use op_host_native::{NativeBackend, NativeFrameBackend, WidgetHostNative};
use skia_safe::{surfaces, AlphaType, ColorType, EncodedImageFormat, ImageInfo, Surface};

const DECK: &str = include_str!("../../../docs/testing/r27-presentation/two-slides.op");
const W: f32 = 1298.0;
const H: f32 = 1029.0;
const DPR: f32 = 2.0;

fn sample(surface: &mut Surface, x: f32, y: f32) -> [u8; 3] {
    let info = ImageInfo::new((1, 1), ColorType::RGBA8888, AlphaType::Unpremul, None);
    let mut pixel = [0; 4];
    assert!(surface.read_pixels(&info, &mut pixel, 4, ((x * DPR) as i32, (y * DPR) as i32)));
    [pixel[0], pixel[1], pixel[2]]
}

fn paint(host: &mut WidgetHostNative, tag: &str) -> Surface {
    let mut backend = NativeBackend::with_dpi(DPR);
    let mut surface = surfaces::raster_n32_premul(((W * DPR) as i32, (H * DPR) as i32)).unwrap();
    surface.canvas().scale((DPR, DPR));
    host.paint(
        &mut NativeFrameBackend::new(&mut backend, surface.canvas()),
        W,
        H,
    );
    if let Some(dir) = std::env::var_os("OPENPENCIL_R27_NATIVE_OUT") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let image = surface
            .image_snapshot()
            .encode(None, EncodedImageFormat::PNG, 100)
            .unwrap();
        std::fs::write(dir.join(format!("{tag}.png")), image.as_bytes()).unwrap();
    }
    surface
}

fn present(host: &mut WidgetHostNative, second: bool, actual: bool, tag: &str) {
    let mut picture = paint(host, tag);
    let scale = if actual { 1.0 } else { (W - 80.0) / 640.0 };
    let (x, y) = ((W - 640.0 * scale) * 0.5, (H - 420.0 * scale) * 0.5);
    let first = sample(&mut picture, x + 168.0 * scale, y + 140.0 * scale);
    let last = sample(&mut picture, x + 472.0 * scale, y + 255.0 * scale);
    assert_eq!(first, [if second { 255 } else { 204 }; 3]);
    assert_eq!(last, [if second { 204 } else { 255 }; 3]);
    assert_eq!(sample(&mut picture, x - 3.0, H * 0.5), [24, 24, 27]);
    assert_eq!(sample(&mut picture, x + 3.0, H * 0.5), [255; 3]);
}

fn click(host: &mut WidgetHostNative, x: f32, y: f32) {
    host.apply_cursor_move(x, y);
    assert!(host.apply_press(x, y, W, H));
    assert!(host.apply_release_with_viewport(W, H));
}

#[test]
fn explicit_navigation_wraps_with_fixed_content_and_keeps_the_editor_undo_target() {
    let doc = jian_ops_schema::load_str(DECK).unwrap().value;
    let mut state = EditorState::from_document(doc.clone());
    state.editor_ui.home.hide();
    state.editor_ui.theme_mode = ThemeMode::Dark;
    state.editor_ui.scenario = Some(op_editor_core::scene_template_catalog::TemplateScene::Slides);
    state.viewport = Viewport {
        pan_x: 390.0,
        pan_y: 72.0,
        zoom: 1.0,
    };
    let camera = state.viewport;
    let selection = NodeId::new("r27-card-a");
    state.set_single_selection(selection.clone());
    let mut host = WidgetHostNative::new();
    host.install_imported_state(state);
    host.set_now_ms(1_000);
    // Installing a file resets editor chrome. Seed the panel on this host
    // before testing that real presentation input leaves it there.
    host.editor_state_mut().editor_ui.slides_panel.tab = LeftPanelTab::Slides;
    paint(&mut host, "editor-before");

    assert!(host.enter_preview((W, H)));
    host.set_now_ms(1_500);
    present(&mut host, false, false, "slide-a-fit");
    let tree = host.accessibility_tree_update(W, H);
    for label in ["Previous slide", "Next slide"] {
        let (_, node) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some(label))
            .unwrap();
        assert!(!node.is_disabled());
    }
    click(&mut host, 1240.0, 1003.0);
    present(&mut host, true, false, "slide-b-fit");
    click(&mut host, 1272.0, 1003.0);
    present(&mut host, false, false, "mouse-wrap-forward");
    assert!(host.preview_dispatch_key("ArrowLeft", false));
    present(&mut host, true, false, "key-wrap-back");
    assert!(host.preview_dispatch_key("ArrowRight", false));
    present(&mut host, false, false, "key-wrap-forward");

    click(&mut host, 1208.0, 1003.0);
    host.set_now_ms(host.now_ms() + 500);
    present(&mut host, false, true, "slide-a-actual");
    assert!(host.preview_dispatch_key("ArrowLeft", false));
    present(&mut host, true, true, "slide-b-actual");
    assert!(host.preview_dispatch_key("0", false));
    host.set_now_ms(host.now_ms() + 500);
    present(&mut host, true, false, "zoom-back-to-fit");
    assert!(
        !host.preview_slideshow_step(1),
        "unchanged clamped stage gesture path"
    );

    assert!(host.apply_escape());
    assert_eq!(host.editor_state().viewport, camera);
    assert_eq!(host.editor_state().selection.anchor, selection);
    assert_eq!(host.editor_state().ui.active_page_index, 0);
    assert_eq!(
        host.editor_state().editor_ui.slides_panel.tab,
        LeftPanelTab::Slides
    );
    assert_eq!(host.editor_state().doc, doc);
    host.set_now_ms(host.now_ms() + 500);
    paint(&mut host, "editor-returned");
    assert!(host.apply_nudge(1.0, 0.0));
    assert_ne!(host.editor_state().doc, doc);
    assert!(host.apply_undo());
    assert_eq!(host.editor_state().doc, doc);
    paint(&mut host, "editor-undone");
    assert!(host.enter_preview((W, H)));
    host.set_now_ms(host.now_ms() + 500);
    present(&mut host, false, false, "reentered");
}
