//! File and Zoom through the native input host and a real Skia raster surface.
#![cfg(feature = "widget-host")]

use accesskit::{Node, NodeId, Role, TreeUpdate};
use op_editor_core::{editor_ui_state::FileAction, NodeId as LayerId};
use op_editor_ui::{
    accessibility_regions::{CANVAS_WIDGET_ID, ZOOM_MENU_ID, ZOOM_TRIGGER_ID},
    widgets::{
        editor_navigation_host::NavigationHost,
        file_menu::{FILE_MENU_ID, FILE_MENU_TRIGGER_ID},
    },
};
use op_host_native::{
    backend::{NativeBackend, NativeFrameBackend},
    WidgetHostNative,
};

const WIDE: (f32, f32) = (1298.0, 1029.0);
const NARROW: (f32, f32) = (820.0, 760.0);

fn node(tree: &TreeUpdate, target: u64) -> &Node {
    &tree.nodes.iter().find(|(id, _)| id.0 == target).unwrap().1
}

fn press(host: &mut WidgetHostNative, target: u64, (w, h): (f32, f32)) {
    let tree = host.accessibility_tree_update(w, h);
    let bounds = node(&tree, target).bounds().unwrap();
    assert!(host.apply_press(
        (bounds.x0 + bounds.x1) as f32 / 2.0,
        (bounds.y0 + bounds.y1) as f32 / 2.0,
        w,
        h
    ));
}

fn key(host: &mut WidgetHostNative, key: &str) {
    assert_eq!(
        host.apply_editor_navigation_key(key, "", None, (false, false, false), false),
        Some(true)
    );
}

#[test]
fn native_file_and_zoom_move_only_through_real_actions() {
    let mut host = WidgetHostNative::new();
    let state = host.editor_state_mut();
    state.doc = serde_json::from_str(include_str!(
        "../../../docs/testing/fixtures/editor-ux-pair.op"
    ))
    .unwrap();
    state.editor_ui.home.hide();
    state.editor_ui.locale = op_editor_core::Locale::EnUs;
    state.viewport.zoom = 0.73;
    state.viewport.pan(36.0, 82.0);
    let original = state.doc.clone();
    let camera = state.viewport;
    let mut skia = skia_safe::surfaces::raster_n32_premul((2596, 2058)).unwrap();
    let mut backend = NativeBackend::with_dpi(2.0);
    let mut frame = |host: &mut WidgetHostNative, (w, h): (f32, f32), t| {
        host.set_now_ms(t);
        let canvas = skia.canvas();
        canvas.save();
        canvas.scale((2.0, 2.0));
        host.paint(&mut NativeFrameBackend::new(&mut backend, canvas), w, h);
        canvas.restore();
        skia.image_snapshot()
            .encode(None, skia_safe::EncodedImageFormat::PNG, 100)
            .unwrap()
    };
    let (w, h) = WIDE;
    frame(&mut host, WIDE, 1000);
    press(&mut host, ZOOM_TRIGGER_ID, WIDE);
    let start = frame(&mut host, WIDE, 1010);
    let starting = host.accessibility_tree_update(w, h);
    let start_rect = node(&starting, ZOOM_MENU_ID).bounds().unwrap();
    assert_eq!(starting.focus, NodeId(ZOOM_MENU_ID));
    let mid = frame(&mut host, WIDE, 1050);
    let steady = frame(&mut host, WIDE, 1160);
    let tree = host.accessibility_tree_update(w, h);
    let zoom = node(&tree, ZOOM_MENU_ID);
    assert_eq!(zoom.role(), Role::Menu);
    let stable = zoom.bounds().unwrap();
    assert_eq!(
        (stable.x0, stable.y0, stable.x1, stable.y1),
        (1102.0, 749.0, 1290.0, 985.0)
    );
    assert!((start_rect.y1 - stable.y1 - 8.0).abs() < 0.02);
    assert!((start_rect.width() / stable.width() - 0.95).abs() < 0.001);
    assert!(node(&tree, 43_523).is_disabled());
    key(&mut host, "Escape");
    frame(&mut host, WIDE, 1170);
    let exit = frame(&mut host, WIDE, 1220);
    let rect = node(&host.accessibility_tree_update(w, h), ZOOM_MENU_ID)
        .bounds()
        .unwrap();
    assert!(rect.width() < stable.width());
    assert!((rect.y1 - stable.y1).abs() < 0.01);
    frame(&mut host, WIDE, 1320);
    assert_eq!(
        host.accessibility_tree_update(w, h).focus,
        NodeId(CANVAS_WIDGET_ID)
    );
    assert_eq!(host.editor_state().viewport, camera);
    assert_ne!(start.as_bytes(), mid.as_bytes());
    assert_ne!(mid.as_bytes(), steady.as_bytes());
    assert_ne!(steady.as_bytes(), exit.as_bytes());

    press(&mut host, ZOOM_TRIGGER_ID, WIDE);
    frame(&mut host, WIDE, 1330);
    frame(&mut host, WIDE, 1480);
    press(&mut host, 43_525, WIDE);
    assert_eq!(host.editor_state().viewport.zoom, 1.0);
    let actual_size = host.editor_state().viewport;
    press(&mut host, ZOOM_TRIGGER_ID, WIDE);
    for _ in 0..3 {
        key(&mut host, "ArrowDown");
    }
    key(&mut host, "Enter");
    assert_ne!(host.editor_state().viewport, actual_size);

    host.editor_state_mut()
        .set_single_selection(LayerId::new("square-card"));
    frame(&mut host, NARROW, 1800);
    press(&mut host, ZOOM_TRIGGER_ID, NARROW);
    for _ in 0..3 {
        key(&mut host, "ArrowDown");
    }
    key(&mut host, "Enter");
    let fit = host.editor_state().viewport;
    press(&mut host, ZOOM_TRIGGER_ID, NARROW);
    frame(&mut host, NARROW, 1810);
    frame(&mut host, NARROW, 1960);
    let tree = host.accessibility_tree_update(NARROW.0, NARROW.1);
    let rect = node(&tree, ZOOM_MENU_ID).bounds().unwrap();
    assert!(rect.x1 < f64::from(NARROW.0 - 100.0));
    assert!(!node(&tree, 43_523).is_disabled());
    for _ in 0..4 {
        key(&mut host, "ArrowDown");
    }
    key(&mut host, "Enter");
    assert!(host.editor_state().viewport.zoom > fit.zoom);
    let selected_camera = host.editor_state().viewport;
    let selected = host.editor_state().selection.clone();
    frame(&mut host, NARROW, 2100);
    frame(&mut host, NARROW, 2250);

    press(&mut host, FILE_MENU_TRIGGER_ID, NARROW);
    let file = frame(&mut host, NARROW, 2251);
    let tree = host.accessibility_tree_update(NARROW.0, NARROW.1);
    assert_eq!(tree.focus, NodeId(FILE_MENU_ID));
    let bounds = node(&tree, FILE_MENU_ID).bounds().unwrap();
    assert_eq!((bounds.width(), bounds.height()), (208.0, 222.0));
    key(&mut host, "Escape");
    let closed = frame(&mut host, NARROW, 2252);
    assert_ne!(file.as_bytes(), closed.as_bytes());
    let tree = host.accessibility_tree_update(NARROW.0, NARROW.1);
    assert_eq!(tree.focus, NodeId(FILE_MENU_TRIGGER_ID));
    assert!(!tree.nodes.iter().any(|(id, _)| id.0 == FILE_MENU_ID));
    assert_eq!(host.editor_state().viewport, selected_camera);
    assert_eq!(host.editor_state().selection, selected);

    assert!(host.apply_a11y_action(FILE_MENU_TRIGGER_ID, false));
    for _ in 0..5 {
        key(&mut host, "ArrowDown");
    }
    key(&mut host, "Enter");
    assert_eq!(
        host.editor_state_mut().editor_ui.pending_file_action.take(),
        Some(FileAction::Save)
    );
    assert!(host.apply_a11y_action(FILE_MENU_TRIGGER_ID, false));
    assert!(host.apply_a11y_action(43_563, false));
    assert_eq!(
        host.editor_state().editor_ui.pending_file_action,
        Some(FileAction::Open)
    );
    assert_eq!(host.editor_state().doc, original);

    if let Some(dir) = std::env::var_os("OPENPENCIL_EDITOR_MENU_SHOT_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (name, image) in [
            ("01-zoom-open-start", start),
            ("02-zoom-open-mid", mid),
            ("03-zoom-stable", steady),
            ("04-zoom-exit", exit),
            ("05-file-stable", file),
            ("06-file-closed", closed),
        ] {
            std::fs::write(dir.join(format!("{name}.png")), image.as_bytes()).unwrap();
        }
    }
}
