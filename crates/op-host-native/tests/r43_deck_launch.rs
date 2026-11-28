//! Real Native WidgetHost and 2× Skia. Host pointer/keyboard methods, not an
//! OS event loop, drive the recorded stage and editor pixels.
#![cfg(all(feature = "gl-host", not(target_os = "windows")))]

use op_editor_core::{EditorState, LeftPanelTab, NodeId, ThemeMode, Viewport};
use op_editor_ui::{
    layout_scene::LayoutScene,
    widgets::{host_canvas_geometry, slides_panel_flow},
};
use op_host_native::{NativeBackend, NativeFrameBackend, WidgetHostNative};
use op_preview_core::presentation_host::PresentationHost;
use skia_safe::{surfaces, AlphaType, ColorType, EncodedImageFormat, ImageInfo, Surface};

const DECK: &str = include_str!("../../../docs/testing/r43-deck-launch/two-positions.op");
const VIEWS: [(f32, f32); 2] = [(1298.0, 1029.0), (820.0, 900.0)];

fn host(board: Option<&str>) -> WidgetHostNative {
    let doc = jian_ops_schema::load_str(DECK).unwrap().value;
    let mut state = EditorState::from_document(doc);
    state.editor_ui.scenario = Some(op_editor_core::scene_template_catalog::TemplateScene::Slides);
    state.editor_ui.home.hide();
    state.editor_ui.theme_mode = ThemeMode::Dark;
    state.editor_ui.sidebar_open = true;
    state.editor_ui.slides_panel.tab = LeftPanelTab::Slides;
    state.viewport = Viewport {
        pan_x: 390.0,
        pan_y: 179.0,
        zoom: 1.0,
    };
    if let Some(board) = board {
        state.set_single_selection(NodeId::new(board));
    }
    let mut host = WidgetHostNative::new();
    host.install_imported_state(state);
    // Installing a document preserves the host's live chrome preferences.
    host.editor_state_mut().editor_ui.sidebar_open = true;
    host.editor_state_mut().editor_ui.slides_panel.tab = LeftPanelTab::Slides;
    host.set_now_ms(1_000);
    host
}

fn paint(host: &mut WidgetHostNative, (w, h): (f32, f32), tag: &str) -> Surface {
    let mut surface = surfaces::raster_n32_premul(((w * 2.0) as i32, (h * 2.0) as i32)).unwrap();
    let mut backend = NativeBackend::with_dpi(2.0);
    surface.canvas().scale((2.0, 2.0));
    host.paint(
        &mut NativeFrameBackend::new(&mut backend, surface.canvas()),
        w,
        h,
    );
    if let Some(out) = std::env::var_os("OPENPENCIL_R43_NATIVE_OUT").filter(|_| !tag.is_empty()) {
        let dir = std::path::PathBuf::from(out);
        std::fs::create_dir_all(&dir).unwrap();
        let png = surface
            .image_snapshot()
            .encode(None, EncodedImageFormat::PNG, 100)
            .unwrap();
        std::fs::write(dir.join(format!("{tag}-{w}.png")), png.as_bytes()).unwrap();
    }
    surface
}

fn pixel(surface: &mut Surface, x: f32, y: f32) -> [u8; 3] {
    let info = ImageInfo::new((1, 1), ColorType::RGBA8888, AlphaType::Unpremul, None);
    let mut bytes = [0; 4];
    assert!(surface.read_pixels(&info, &mut bytes, 4, ((x * 2.0) as i32, (y * 2.0) as i32)));
    bytes[..3].try_into().unwrap()
}

fn stage(host: &mut WidgetHostNative, (w, h): (f32, f32), board: &str, now: u64, tag: &str) {
    host.set_now_ms(now);
    let mut surface = paint(host, (w, h), tag);
    assert_eq!(
        host.editor_state()
            .preview_slideshow()
            .unwrap()
            .current_board(),
        Some(board)
    );
    let (cam, rect) = host.slideshow_camera(w, h).unwrap();
    let is_a = board == "r43-a";
    assert!((rect.size.y / cam.zoom - if is_a { 420.0 } else { 300.0 }).abs() < 0.01);
    assert_eq!(pixel(&mut surface, w * 0.5, h * 0.5), [255; 3]);
    let between = if w > 1000.0 { 160.0 } else { 235.0 };
    assert_eq!(
        pixel(&mut surface, w * 0.5, between),
        if is_a { [255; 3] } else { [24, 24, 27] }
    );
}

#[test]
fn selected_board_wins_from_ordinary_play_and_rail_even_when_the_other_is_in_view() {
    for view in VIEWS {
        let mut ordinary = host(Some("r43-b"));
        let original = ordinary.editor_state().doc.clone();
        let pose = ordinary.editor_state().viewport;
        paint(&mut ordinary, view, "");
        assert!(ordinary.enter_preview(view));
        stage(&mut ordinary, view, "r43-b", 1_480, "ordinary-selected-b");
        assert!(ordinary.apply_escape());
        assert_eq!(ordinary.editor_state().viewport, pose);
        assert_eq!(ordinary.editor_state().selection.anchor.as_str(), "r43-b");
        assert_eq!(ordinary.editor_state().doc, original);
        ordinary.set_now_ms(2_000);
        paint(&mut ordinary, view, "");

        assert!(ordinary.enter_preview(view));
        stage(&mut ordinary, view, "r43-b", 2_470, "");
        assert!(ordinary.preview_dispatch_key("ArrowRight", false));
        stage(&mut ordinary, view, "r43-a", 2_500, "");
        assert!(ordinary.apply_escape());
        assert!(!ordinary.preview_active());
        assert_eq!(ordinary.editor_state().selection.anchor.as_str(), "r43-a");
        assert_ne!(ordinary.editor_state().viewport, pose);
        assert_eq!(ordinary.editor_state().doc, original);
        ordinary.set_now_ms(2_920);
        paint(&mut ordinary, view, "ordinary-editable-a");
        assert!(ordinary.apply_nudge(1.0, 0.0));
        assert_ne!(ordinary.editor_state().doc, original);
        assert!(ordinary.apply_undo());
        assert_eq!(ordinary.editor_state().doc, original);

        let mut rail = host(Some("r43-a"));
        paint(&mut rail, view, "");
        assert!(rail.apply_pan_gesture(520.0, 160.0, 0.0, -960.0, view.0, view.1));
        assert_eq!(rail.editor_state().selection.anchor.as_str(), "r43-a");
        let b_pose = rail.editor_state().viewport;
        let panel = host_canvas_geometry::layer_panel_rect_at(rail.editor_state(), view.0, view.1);
        let layout = slides_panel_flow::layout(
            rail.editor_state(),
            &slides_panel_flow::slides(rail.editor_state()),
            &LayoutScene::default(),
            panel,
            view.1,
        )
        .expect("real Slides layout");
        let p = layout.actions.present.origin + layout.actions.present.size * 0.5;
        assert!(rail.apply_press(p.x, p.y, view.0, view.1));
        assert!(rail.apply_release_with_viewport(view.0, view.1));
        stage(&mut rail, view, "r43-a", 1_480, "rail-selected-a");
        assert!(rail.apply_escape());
        assert_eq!(rail.editor_state().selection.anchor.as_str(), "r43-a");
        assert_eq!(rail.editor_state().viewport, b_pose);
    }
}

#[test]
fn no_selection_uses_existing_camera_fallback_and_returns_a_real_edit_target() {
    for view in VIEWS {
        let mut host = host(None);
        let authored = host.editor_state().doc.clone();
        host.editor_state_mut().editor_ui.reduced_motion = true;
        paint(&mut host, view, "");
        assert!(host.apply_pan_gesture(520.0, 160.0, 0.0, -2_250.0, view.0, view.1));
        let blank = host.editor_state().viewport;
        let mut surface = paint(&mut host, view, "");
        assert_eq!(pixel(&mut surface, 520.0, 360.0), [24, 24, 27]);
        assert!(host.enter_preview(view));
        stage(&mut host, view, "r43-b", 1_000, "reduced-camera-b");
        assert!(host.editor_state().editor_ui.preview.deck_handoff.is_none());
        assert!(host.apply_escape());
        assert!(host.editor_state().editor_ui.preview.deck_handoff.is_none());
        assert_eq!(host.editor_state().selection.anchor.as_str(), "r43-b");
        assert_ne!(host.editor_state().viewport, blank);
        paint(&mut host, view, "reduced-editable-b");
        assert_eq!(host.editor_state().doc, authored);
        assert!(host.apply_nudge(1.0, 0.0));
        assert!(host.apply_undo());
        assert_eq!(host.editor_state().doc, authored);
    }
}
