//! Real native WidgetHost + Skia pixel sampling with explicit host-clock
//! steps. No OS window, physical input, fullscreen, or display timing.
#![cfg(all(feature = "gl-host", not(target_os = "windows")))]

use op_editor_core::scene_template_catalog::TemplateScene;
use op_editor_core::{EditorState, LeftPanelTab, NodeId, ThemeMode, Viewport};
use op_host_native::{NativeBackend, NativeFrameBackend, WidgetHostNative};
use op_preview_core::presentation_host::PresentationHost;
use skia_safe::{surfaces, AlphaType, ColorType, EncodedImageFormat, ImageInfo, Surface};

const FIXTURE: &str = include_str!("../../../docs/testing/r27-presentation/two-slides.op");
const WIDE: (f32, f32) = (1298.0, 1029.0);
const NARROW: (f32, f32) = (820.0, 900.0);
const DPR: f32 = 2.0;

fn rgb(surface: &mut Surface, x: f32, y: f32) -> [u8; 3] {
    let info = ImageInfo::new((1, 1), ColorType::RGBA8888, AlphaType::Unpremul, None);
    let mut pixel = [0; 4];
    assert!(surface.read_pixels(&info, &mut pixel, 4, ((x * DPR) as i32, (y * DPR) as i32)));
    [pixel[0], pixel[1], pixel[2]]
}

fn render(host: &mut WidgetHostNative, view: (f32, f32), name: &str) -> Surface {
    let mut backend = NativeBackend::with_dpi(DPR);
    let mut surface = surfaces::raster_n32_premul(((view.0 * DPR) as i32, (view.1 * DPR) as i32))
        .expect("Skia raster surface at 2x");
    surface.canvas().scale((DPR, DPR));
    host.paint(
        &mut NativeFrameBackend::new(&mut backend, surface.canvas()),
        view.0,
        view.1,
    );
    if let Some(path) = std::env::var_os("OPENPENCIL_R32_NATIVE_OUT").filter(|_| !name.is_empty()) {
        let dir = std::path::PathBuf::from(path);
        std::fs::create_dir_all(&dir).unwrap();
        let png = surface
            .image_snapshot()
            .encode(None, EncodedImageFormat::PNG, 100)
            .unwrap();
        std::fs::write(dir.join(format!("{name}.png")), png.as_bytes()).unwrap();
    }
    surface
}

fn board(host: &mut WidgetHostNative, view: (f32, f32), zoom: f32, b: bool, name: &str) {
    let mut surface = render(host, view, name);
    let (w, h) = view;
    let (x, y) = ((w - 640.0 * zoom) * 0.5, (h - 420.0 * zoom) * 0.5);
    for (sx, sy) in [
        (x, h * 0.5),
        (w - x, h * 0.5),
        (w * 0.5, y),
        (w * 0.5, h - y),
    ] {
        let ix = (w * 0.5 - sx).signum() * 2.0;
        let iy = (h * 0.5 - sy).signum() * 2.0;
        assert_eq!(rgb(&mut surface, sx + ix, sy + iy), [255; 3], "{name}");
        assert_eq!(rgb(&mut surface, sx - ix, sy - iy), [24, 24, 27], "{name}");
    }
    for (dx, dy, ink) in [
        (168.0, 140.0, if b { 255 } else { 204 }),
        (472.0, 255.0, if b { 204 } else { 255 }),
    ] {
        assert_eq!(
            rgb(&mut surface, x + dx * zoom, y + dy * zoom),
            [ink; 3],
            "{name}"
        );
    }
    println!(
        "{name}: {} ms, {w}x{h}@2x, center ({}, {}), scale {zoom}",
        host.now_ms(),
        w / 2.0,
        h / 2.0
    );
}

#[test]
fn zoom_uses_the_deck_camera_and_native_wake_chain_without_touching_editor_state() {
    let doc = jian_ops_schema::load_str(FIXTURE).unwrap().value;
    let mut state = EditorState::from_document(doc.clone());
    state.editor_ui.home.hide();
    state.editor_ui.theme_mode = ThemeMode::Dark;
    state.editor_ui.scenario = Some(TemplateScene::Slides);
    state.viewport = Viewport {
        pan_x: 390.0,
        pan_y: 72.0,
        zoom: 1.0,
    };
    let editor_view = state.viewport;
    let selected = NodeId::new("r27-card-a");
    state.set_single_selection(selected.clone());
    let mut host = WidgetHostNative::new();
    host.install_imported_state(state);
    host.editor_state_mut().editor_ui.slides_panel.tab = LeftPanelTab::Slides;
    // Finish the Slides thumbnail budget before checking the isolated
    // presentation deadline. The hidden editor rail is a different owner.
    for t in [600, 800, 850, 900] {
        host.set_now_ms(t);
        render(&mut host, WIDE, "");
    }
    host.set_now_ms(1_000);
    render(&mut host, WIDE, "editor-before");
    assert_eq!(host.next_animation_deadline_ms(), None);
    assert!(host.enter_preview(WIDE));
    let zoom_start = 1_500;
    host.set_now_ms(zoom_start);
    let fit_wide = (WIDE.0 - 80.0) / 640.0;
    let fit_narrow = (NARROW.0 - 80.0) / 640.0;
    board(&mut host, WIDE, fit_wide, false, "wide-fit");
    assert!(host.slideshow_zoom_deadline_ms().is_none());

    // Start with a real host press/release on the same zoom icon as Web.
    host.apply_cursor_move(1208.0, 1003.0);
    assert!(host.apply_press(1208.0, 1003.0, WIDE.0, WIDE.1));
    assert!(host.apply_release_with_viewport(WIDE.0, WIDE.1));
    assert_eq!(host.next_animation_deadline_ms(), Some(zoom_start + 16));
    board(&mut host, WIDE, fit_wide, false, "toggle-start");
    host.set_now_ms(zoom_start + 95);
    let fraction = 1.0 - 0.75_f32.powi(4);
    board(
        &mut host,
        WIDE,
        fit_wide + (1.0 - fit_wide) * fraction,
        false,
        "wide-in-flight",
    );
    board(
        &mut host,
        NARROW,
        fit_narrow + (1.0 - fit_narrow) * fraction,
        false,
        "narrow-resized-in-flight",
    );

    // Reverse on the same board without a discontinuity. A clamped stage
    // gesture must not end the reversal because the visible board did not change.
    assert!(host.preview_dispatch_key("0", false));
    board(
        &mut host,
        NARROW,
        fit_narrow + (1.0 - fit_narrow) * fraction,
        false,
        "reversal-start",
    );
    assert!(!host.preview_slideshow_step(-1));
    host.set_now_ms(zoom_start + 185);
    let reverse = fraction * 0.8_f32.powi(4);
    board(
        &mut host,
        NARROW,
        fit_narrow + (1.0 - fit_narrow) * reverse,
        false,
        "reverse-on-a",
    );
    host.set_now_ms(zoom_start + 570);
    assert_eq!(
        host.next_animation_deadline_ms(),
        Some(zoom_start + 571),
        "late timer still owes final paint"
    );
    board(&mut host, NARROW, fit_narrow, false, "narrow-fit-terminal");
    assert_eq!(host.next_animation_deadline_ms(), None);

    // An actual page change presents the incoming board at the requested
    // preset on its first paint, even with the departing board still moving.
    for (view, fit) in [(WIDE, fit_wide), (NARROW, fit_narrow)] {
        let t = host.now_ms();
        assert!(host.preview_dispatch_key("1", false));
        host.set_now_ms(t + 146);
        let moving = host.slideshow_camera(view.0, view.1).unwrap().0.zoom;
        assert!(moving > 1.0 && moving < fit);
        assert!(host.preview_dispatch_key("ArrowRight", false));
        assert_eq!(host.slideshow_zoom_deadline_ms(), None);
        board(&mut host, view, 1.0, true, "");

        let t = host.now_ms();
        assert!(host.preview_dispatch_key("0", false));
        host.set_now_ms(t + 146);
        let moving = host.slideshow_camera(view.0, view.1).unwrap().0.zoom;
        assert!(moving > 1.0 && moving < fit);
        let (x, y) = (view.0 - 58.0, view.1 - 26.0);
        host.apply_cursor_move(x, y);
        assert!(host.apply_press(x, y, view.0, view.1));
        assert!(host.apply_release_with_viewport(view.0, view.1));
        assert_eq!(host.slideshow_zoom_deadline_ms(), None);
        board(&mut host, view, fit, false, "");
    }

    host.editor_state_mut().editor_ui.reduced_motion = true;
    assert!(host.preview_dispatch_key("1", false));
    board(&mut host, NARROW, 1.0, false, "reduced-actual");
    assert_eq!(host.next_animation_deadline_ms(), None);
    host.editor_state_mut().editor_ui.reduced_motion = false;
    assert!(host.preview_dispatch_key("0", false));
    host.set_now_ms(host.now_ms() + 90);
    assert!(host.slideshow_zoom_deadline_ms().is_some());
    assert!(host.apply_escape());
    assert_eq!(host.slideshow_zoom_deadline_ms(), None);
    assert_eq!(host.editor_state().viewport, editor_view);
    assert_eq!(host.editor_state().selection.anchor, selected);
    assert_eq!(
        host.editor_state().editor_ui.slides_panel.tab,
        LeftPanelTab::Slides
    );
    assert_eq!(host.editor_state().doc, doc);
    host.set_now_ms(host.now_ms() + 500);
    render(&mut host, WIDE, "editor-returned");
    assert!(host.apply_nudge(1.0, 0.0) && host.apply_undo());
    assert_eq!(host.editor_state().doc, doc);
    assert!(host.enter_preview(WIDE));
    host.set_now_ms(host.now_ms() + 500);
    board(&mut host, WIDE, fit_wide, false, "reopened-fit");
}
