//! Raster capture coverage for the Asset Center's phone and tablet layouts.
//!
//! Set `OPENPENCIL_ASSET_CENTER_SHOT_DIR` to keep the rendered PNGs. Without
//! it, the test still paints each viewport and verifies non-empty output.

#![cfg(all(feature = "gl-host", not(target_os = "windows")))]

use std::path::{Path, PathBuf};

use op_editor_core::size_class::EditorSizeClass;
use op_editor_core::AssetCenterTab;
use op_host_native::backend::{NativeBackend, NativeFrameBackend};
use op_host_native::WidgetHostNative;

#[test]
fn goodies_previews_use_skia_and_the_normal_history_path() {
    use op_editor_core::{EditorCommand, NodeId};
    use op_editor_ui::widgets::scene_template_panel::GOODIES_DIALOG_ID;

    let mut host = WidgetHostNative::new();
    let fixture = include_str!("../../../docs/testing/fixtures/goodies-shader-shape.op");
    host.editor_state_mut().doc = serde_json::from_str(fixture).unwrap();
    host.editor_state_mut().apply(EditorCommand::SetSelection {
        node_id: NodeId::new("goodies-shape"),
    });
    let before = op_editor_core::fills::node_fills(host.editor_state().selected_node().unwrap())
        .unwrap()
        .clone();
    let ui = &mut host.editor_state_mut().editor_ui;
    ui.open_goodies(1_000);
    ui.scene_template_center.select_tab(AssetCenterTab::Shaders);
    host.mark_editor_state_dirty();
    let tree = host.accessibility_tree_update(1298.0, 1029.0);
    let dialog = tree
        .nodes
        .iter()
        .find(|(id, _)| id.0 == GOODIES_DIALOG_ID)
        .unwrap();
    assert!(dialog.1.is_modal());
    let button = tree
        .nodes
        .iter()
        .find(|(_, n)| {
            n.label()
                .is_some_and(|s| s.starts_with("Add Shader Fill · Iridescent Glass"))
        })
        .unwrap()
        .1
        .bounds()
        .unwrap();
    let x = (button.x0 + button.x1) as f32 / 2.0;
    let y = (button.y0 + button.y1) as f32 / 2.0;
    let mut backend = NativeBackend::with_dpi(1.0);
    let mut surface = skia_safe::surfaces::raster_n32_premul((1298, 1029)).unwrap();
    let mut paint_frame = |host: &mut WidgetHostNative, time_ms| {
        host.set_now_ms(time_ms);
        let mut frame = NativeFrameBackend::new(&mut backend, surface.canvas());
        host.paint(&mut frame, 1298.0, 1029.0);
        surface
            .image_snapshot()
            .encode(None, skia_safe::EncodedImageFormat::PNG, 100)
            .unwrap()
    };
    let still = paint_frame(&mut host, 1_320);
    assert!(!op_editor_ui::shader_clock::animated_shader_on_screen());
    host.apply_cursor_move(x, y);
    let first = paint_frame(&mut host, 1_660);
    assert!(op_editor_ui::shader_clock::animated_shader_on_screen());
    let second = paint_frame(&mut host, 2_160);
    assert!(
        first.as_bytes() != second.as_bytes(),
        "visible RuntimeEffect frame changed"
    );
    assert!(host.apply_press(x, y, 1298.0, 1029.0));
    assert!(!host.editor_state().editor_ui.scene_template_center.open);
    let after = op_editor_core::fills::node_fills(host.editor_state().selected_node().unwrap())
        .unwrap()
        .clone();
    assert_eq!(&after[1..], before.as_slice());
    assert!(host.apply_undo());
    assert_eq!(
        op_editor_core::fills::node_fills(host.editor_state().selected_node().unwrap()).unwrap(),
        &before
    );
    assert!(host.apply_redo());
    assert_eq!(
        op_editor_core::fills::node_fills(host.editor_state().selected_node().unwrap()).unwrap(),
        &after
    );
    if let Some(dir) = std::env::var_os("OPENPENCIL_ASSET_CENTER_SHOT_DIR") {
        std::fs::create_dir_all(Path::new(&dir)).unwrap();
        for (name, data) in [
            ("skia-goodies-still.png", still),
            ("skia-goodies-live.png", second),
        ] {
            std::fs::write(Path::new(&dir).join(name), data.as_bytes()).unwrap();
        }
    }
}

const VIEWPORTS: [(&str, i32, i32, EditorSizeClass, AssetCenterTab); 2] = [
    (
        "compact-templates.png",
        390,
        844,
        EditorSizeClass::Compact,
        AssetCenterTab::Templates,
    ),
    (
        "medium-styles.png",
        834,
        1_112,
        EditorSizeClass::Medium,
        AssetCenterTab::Styles,
    ),
];

#[test]
fn asset_center_paints_non_empty_touch_frames() {
    let shot_dir = std::env::var_os("OPENPENCIL_ASSET_CENTER_SHOT_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    if let Some(dir) = shot_dir.as_deref() {
        std::fs::create_dir_all(dir).expect("create Asset Center shot directory");
    }

    for (file_name, width, height, size_class, tab) in VIEWPORTS {
        paint_viewport(
            file_name,
            width,
            height,
            size_class,
            tab,
            shot_dir.as_deref(),
        );
    }
}

fn paint_viewport(
    file_name: &str,
    width: i32,
    height: i32,
    size_class: EditorSizeClass,
    tab: AssetCenterTab,
    shot_dir: Option<&Path>,
) {
    let mut host = WidgetHostNative::new();
    {
        let ui = &mut host.editor_state_mut().editor_ui;
        ui.touch = true;
        ui.size_class = size_class;
        ui.sidebar_open = false;
        ui.open_scene_template_center(0);
        ui.scene_template_center.select_tab(tab);
    }
    host.mark_editor_state_dirty();
    assert!(host.editor_state().editor_ui.scene_template_center.open);
    assert_eq!(host.editor_state().editor_ui.scene_template_center.tab, tab);

    let mut backend = NativeBackend::with_dpi(1.0);
    let mut surface = skia_safe::surfaces::raster_n32_premul((width, height))
        .expect("allocate Asset Center raster surface");
    {
        let mut frame = NativeFrameBackend::new(&mut backend, surface.canvas());
        host.paint(&mut frame, width as f32, height as f32);
    }

    let stride = width as usize * 4;
    let mut pixels = vec![0u8; stride * height as usize];
    let info = skia_safe::ImageInfo::new(
        (width, height),
        skia_safe::ColorType::RGBA8888,
        skia_safe::AlphaType::Premul,
        None,
    );
    assert!(
        surface.read_pixels(&info, &mut pixels, stride, (0, 0)),
        "read {file_name} raster pixels"
    );
    assert!(
        pixels.chunks_exact(4).any(|pixel| pixel[3] != 0),
        "{file_name} must contain at least one non-transparent pixel"
    );

    if let Some(dir) = shot_dir {
        let data = surface
            .image_snapshot()
            .encode(None, skia_safe::EncodedImageFormat::PNG, 100)
            .expect("encode Asset Center PNG");
        let path = dir.join(file_name);
        std::fs::write(&path, data.as_bytes()).expect("write Asset Center PNG");
        eprintln!("Asset Center shot written to {}", path.display());
    }
}
