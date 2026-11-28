//! Real WidgetHost and 2× Skia, driven at the host event boundary.
#![cfg(all(feature = "gl-host", not(target_os = "windows")))]

use op_editor_core::{EditorState, LeftPanelTab, ThemeMode, Viewport};
use op_editor_ui::{
    layout_scene::LayoutScene,
    widgets::{host_canvas_geometry, slides_panel_flow},
};
use op_host_native::{NativeBackend, NativeFrameBackend, WidgetHostNative};
use skia_safe::{surfaces, AlphaType, ColorType, EncodedImageFormat, ImageInfo, Surface};

const WEST: &str = include_str!("../../../docs/testing/r48-deck-fallback/west.op");
const EAST: &str = include_str!("../../../docs/testing/r48-deck-fallback/east.op");
const VIEWS: [(f32, f32); 2] = [(1298.0, 1029.0), (820.0, 900.0)];

fn host(fixture: &str, view: (f32, f32), zoom: f32, rail: bool) -> WidgetHostNative {
    let mut state = EditorState::from_document(jian_ops_schema::load_str(fixture).unwrap().value);
    state.editor_ui.scenario = Some(op_editor_core::scene_template_catalog::TemplateScene::Slides);
    state.editor_ui.home.hide();
    state.viewport = Viewport {
        pan_x: view.0 * 0.5,
        pan_y: view.1 * 0.5,
        zoom,
    };
    let mut host = WidgetHostNative::new();
    host.install_imported_state(state);
    let ui = &mut host.editor_state_mut().editor_ui;
    ui.sidebar_open = rail;
    ui.slides_panel.tab = LeftPanelTab::Slides;
    ui.theme_mode = ThemeMode::Dark;
    host.set_now_ms(1_000);
    paint(&mut host, view, "");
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
    if let Some(out) = std::env::var_os("OPENPENCIL_R48_NATIVE_OUT").filter(|_| !tag.is_empty()) {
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

const INK: [[u8; 3]; 3] = [[242, 114, 100], [69, 187, 137], [112, 169, 248]];

fn visible_plates(surface: &mut Surface, (w, h): (f32, f32)) -> [bool; 3] {
    let width = ((w - 229.0 - 442.0) * 2.0) as i32;
    let height = ((h - 59.0) * 2.0) as i32;
    let info = ImageInfo::new(
        (width, height),
        ColorType::RGBA8888,
        AlphaType::Unpremul,
        None,
    );
    let row_bytes = width as usize * 4;
    let mut rgba = vec![0; row_bytes * height as usize];
    assert!(surface.read_pixels(&info, &mut rgba, row_bytes, (884, 112)));
    INK.map(|color| {
        rgba.chunks_exact(4)
            .filter(|pixel| pixel[..3] == color)
            .take(16)
            .count()
            == 16
    })
}

fn pan_to(host: &mut WidgetHostNative, view: (f32, f32), center: (f32, f32)) {
    let zoom = host.editor_state().viewport.zoom;
    assert!(host.apply_pan_gesture(
        536.0,
        136.0,
        -center.0 * zoom,
        -center.1 * zoom,
        view.0,
        view.1
    ));
    assert_eq!(
        host.editor_state().viewport,
        Viewport {
            pan_x: view.0 * 0.5 - center.0 * zoom,
            pan_y: view.1 * 0.5 - center.1 * zoom,
            zoom,
        }
    );
    assert!(host.editor_state().selection.set.is_empty());
}

fn rail_present(host: &mut WidgetHostNative, (w, h): (f32, f32)) {
    let state = host.editor_state();
    let panel = host_canvas_geometry::layer_panel_rect_at(state, w, h);
    let layout = slides_panel_flow::layout(
        state,
        &slides_panel_flow::slides(state),
        &LayoutScene::default(),
        panel,
        h,
    )
    .unwrap();
    let p = layout.actions.present.origin + layout.actions.present.size * 0.5;
    assert!(host.apply_press(p.x, p.y, w, h));
    assert!(host.apply_release_with_viewport(w, h));
}

fn stage(host: &mut WidgetHostNative, view: (f32, f32), id: &str, rgb: [u8; 3], tag: &str) {
    let mut surface = paint(host, view, tag);
    assert_eq!(
        host.editor_state()
            .preview_slideshow()
            .unwrap()
            .current_board(),
        Some(id)
    );
    assert_eq!(pixel(&mut surface, view.0 * 0.5, view.1 * 0.5), rgb);
}

fn undo_one_edit(host: &mut WidgetHostNative, board: &str) {
    assert_eq!(host.editor_state().selection.anchor.as_str(), board);
    let doc = host.editor_state().doc.clone();
    assert!(host.apply_nudge(1.0, 0.0));
    assert_ne!(host.editor_state().doc, doc);
    assert!(host.apply_undo());
    assert_eq!(host.editor_state().doc, doc);
}

#[test]
fn mirrored_deck_open_rail_and_no_rail_choose_differently_at_the_same_camera() {
    for (w, h) in VIEWS {
        let view = (w, h);
        for (rail, zoom, id, rgb, board_center) in [
            (true, 1.0, "r48-a", [242, 114, 100], (1285.0, 265.0)),
            (false, 1.0, "r48-b", [69, 187, 137], (770.0, 315.0)),
            (true, 0.5, "r48-a", [242, 114, 100], (1285.0, 265.0)),
        ] {
            let mut host = host(EAST, view, zoom, rail);
            let tag = if rail {
                if zoom == 1.0 {
                    "open"
                } else {
                    "half"
                }
            } else {
                "closed"
            };
            pan_to(&mut host, view, (943.0, 295.0));
            let before = host.editor_state().viewport;
            let doc = host.editor_state().doc.clone();
            paint(&mut host, view, &format!("{tag}-before"));
            if rail {
                rail_present(&mut host, view);
            } else {
                assert!(host.enter_preview(view));
            }
            host.set_now_ms(1_480);
            stage(&mut host, view, id, rgb, &format!("{tag}-stage"));
            assert!(host.apply_escape());
            assert!(!host.preview_active());
            assert_eq!(host.editor_state().doc, doc);
            let after = host.editor_state().viewport;
            let left = if rail { 438.0 } else { 52.0 };
            let factor = (w - left - 229.0) / (w - left);
            assert!((after.zoom - zoom * factor).abs() < 0.001);
            assert!((after.pan_x - (left + (before.pan_x - left) * factor)).abs() < 0.01);
            assert!((after.pan_y - (h * 0.5 + (before.pan_y - h * 0.5) * factor)).abs() < 0.01);
            host.set_now_ms(1_970);
            let mut surface = paint(&mut host, view, &format!("{tag}-return"));
            assert_eq!(
                pixel(
                    &mut surface,
                    after.pan_x + board_center.0 * after.zoom,
                    after.pan_y + board_center.1 * after.zoom
                ),
                rgb
            );
            assert!(host.editor_state().editor_ui.preview.deck_handoff.is_none());
            undo_one_edit(&mut host, id);
        }
    }
}

#[test]
fn unselected_same_board_return_keeps_blank_composition_and_the_offscreen_edit_target() {
    for (w, h) in VIEWS {
        let wide = w == 1298.0;
        for (tag, fixture, center, zoom, id, color, visible) in [
            (
                "west-split",
                WEST,
                (1650.0, 280.0),
                1.0,
                "r48-c",
                INK[2],
                [false, false, wide],
            ),
            (
                "east-split",
                EAST,
                (-50.0, 335.0),
                1.0,
                "r48-b",
                INK[1],
                [false, false, true],
            ),
            (
                "west-above",
                WEST,
                (400.0, -810.0),
                1.0,
                "r48-a",
                INK[0],
                [!wide, !wide, false],
            ),
            (
                "east-above",
                EAST,
                (1200.0, -755.0),
                1.0,
                "r48-a",
                INK[0],
                [!wide, false, false],
            ),
            (
                "west-half",
                WEST,
                (2370.0, 200.0),
                0.5,
                "r48-c",
                INK[2],
                [false, false, false],
            ),
        ] {
            let view = (w, h);
            let mut host = host(fixture, view, zoom, true);
            host.editor_state_mut().editor_ui.reduced_motion = true;
            pan_to(&mut host, view, center);
            let doc = host.editor_state().doc.clone();
            let before = host.editor_state().viewport;
            let mut blank = paint(&mut host, view, &format!("{tag}-before"));
            assert_eq!(pixel(&mut blank, (438.0 + w) * 0.5, h * 0.5), [24, 24, 27]);
            rail_present(&mut host, view);
            stage(&mut host, view, id, color, &format!("{tag}-stage"));
            assert!(host.editor_state().editor_ui.preview.deck_handoff.is_none());
            assert!(host.apply_escape());
            assert!(host.editor_state().editor_ui.preview.deck_handoff.is_none());
            assert_eq!(host.editor_state().doc, doc);
            let after_pose = host.editor_state().viewport;
            let factor = (w - 438.0 - 229.0) / (w - 438.0);
            assert!((after_pose.zoom - zoom * factor).abs() < 0.001);
            assert!((after_pose.pan_x - (438.0 + (before.pan_x - 438.0) * factor)).abs() < 0.01);
            assert!(
                (after_pose.pan_y - (h * 0.5 + (before.pan_y - h * 0.5) * factor)).abs() < 0.01
            );
            let mut after = paint(&mut host, view, &format!("{tag}-return"));
            assert_eq!(visible_plates(&mut after, view), visible, "{tag} at {w}");
            undo_one_edit(&mut host, id);
            assert_eq!(host.editor_state().viewport, after_pose);
        }
    }
}

#[test]
fn changing_slide_from_a_blank_launch_still_fits_the_new_edit_target() {
    for (w, h) in VIEWS {
        let view = (w, h);
        let mut host = host(EAST, view, 1.0, true);
        pan_to(&mut host, view, (-50.0, 335.0));
        let doc = host.editor_state().doc.clone();
        rail_present(&mut host, view);
        host.set_now_ms(1_480);
        stage(&mut host, view, "r48-b", INK[1], "");
        assert!(host.preview_dispatch_key("ArrowRight", false));
        stage(&mut host, view, "r48-a", INK[0], "");
        assert!(host.apply_escape());
        host.set_now_ms(2_000);
        let after = host.editor_state().viewport;
        let mut surface = paint(&mut host, view, "changed-slide-fit");
        assert!(after.zoom < 0.95 && after.zoom > 0.15);
        assert_eq!(
            pixel(
                &mut surface,
                after.pan_x + 1285.0 * after.zoom,
                after.pan_y + 265.0 * after.zoom
            ),
            INK[0]
        );
        assert_eq!(host.editor_state().doc, doc);
        undo_one_edit(&mut host, "r48-a");
    }
}
