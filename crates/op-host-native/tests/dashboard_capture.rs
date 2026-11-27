//! Skia and native input coverage without taking over a desktop window.
#![cfg(feature = "widget-host")]

use accesskit::{NodeId, Role, TreeUpdate};
use op_editor_core::{editor_ui_state::FileAction, EditorCommand, NodeId as DocumentNodeId};
use op_editor_ui::widgets::{
    dashboard::{DASHBOARD_DIALOG_ID, DASHBOARD_TRIGGER_ID},
    editor_navigation_host::NavigationHost,
};
use op_host_native::{
    backend::{NativeBackend, NativeFrameBackend},
    WidgetHostNative,
};

fn control(update: &TreeUpdate, label: &str) -> (f32, f32) {
    let node = update
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some(label))
        .unwrap();
    let r = node.1.bounds().unwrap();
    ((r.x0 + r.x1) as f32 / 2.0, (r.y0 + r.y1) as f32 / 2.0)
}

#[test]
fn native_dashboard_keeps_the_document_and_reuses_its_home_action() {
    let mut host = WidgetHostNative::new();
    const W: f32 = 1298.0;
    const H: f32 = 1029.0;
    let state = host.editor_state_mut();
    state.doc = serde_json::from_str(include_str!(
        "../../../docs/testing/fixtures/goodies-shader-shape.op"
    ))
    .unwrap();
    state.apply(EditorCommand::SetSelection {
        node_id: DocumentNodeId::new("goodies-shape"),
    });
    state.mark_document_changed();
    state
        .editor_ui
        .touch_recent_file("/local/native-dashboard.op".into(), 1);
    let original = state.doc.clone();
    let selected = state.selection.clone();
    let viewport = state.viewport;
    host.set_now_ms(1000);
    let (x, y) = control(&host.accessibility_tree_update(W, H), "Dashboard");
    assert!(host.apply_press(x, y, W, H));
    let mut raster = skia_safe::surfaces::raster_n32_premul((W as i32, H as i32)).unwrap();
    let mut backend = NativeBackend::with_dpi(1.0);
    let mut sample = |host: &mut WidgetHostNative, now: u64| {
        host.set_now_ms(now);
        {
            let mut frame = NativeFrameBackend::new(&mut backend, raster.canvas());
            host.paint(&mut frame, W, H);
        }
        raster
            .image_snapshot()
            .encode(None, skia_safe::EncodedImageFormat::PNG, 100)
            .unwrap()
    };
    sample(&mut host, 1000);
    let entering = sample(&mut host, 1080);
    let settled = sample(&mut host, 1200);
    assert_ne!(entering.as_bytes(), settled.as_bytes());
    let tree = host.accessibility_tree_update(W, H);
    assert_eq!(tree.focus, NodeId(DASHBOARD_TRIGGER_ID));
    let (_, dialog) = tree
        .nodes
        .iter()
        .find(|(id, _)| id.0 == DASHBOARD_DIALOG_ID)
        .unwrap();
    assert_eq!(dialog.role(), Role::Dialog);
    assert!(dialog.is_modal());
    let bounds = dialog.bounds().unwrap();
    assert_eq!(
        (bounds.x0, bounds.y0, bounds.x1, bounds.y1),
        (99.0, 154.5, 1199.0, 874.5)
    );
    let tab = control(&tree, "Recents");
    assert!(host.apply_press(tab.0, tab.1, W, H));
    let unmodified = (false, false, false);
    assert_eq!(
        host.apply_editor_navigation_key("Tab", "", None, unmodified, false),
        Some(true)
    );
    let tree = host.accessibility_tree_update(W, H);
    let focused = &tree
        .nodes
        .iter()
        .find(|(id, _)| *id == tree.focus)
        .unwrap()
        .1;
    assert_eq!(focused.label(), Some("Drafts"));
    assert_eq!(focused.is_selected(), Some(false));
    assert_eq!(
        host.apply_editor_navigation_key("Escape", "", None, unmodified, false),
        Some(true)
    );
    sample(&mut host, 1200);
    let exiting = sample(&mut host, 1320);
    assert_ne!(exiting.as_bytes(), settled.as_bytes());
    sample(&mut host, 1400);
    let tree = host.accessibility_tree_update(W, H);
    assert!(!tree.nodes.iter().any(|(id, _)| id.0 == DASHBOARD_DIALOG_ID));
    assert_eq!(tree.focus, NodeId(DASHBOARD_TRIGGER_ID));
    let state = host.editor_state();
    assert_eq!(state.doc, original);
    assert_eq!(state.selection, selected);
    assert_eq!(state.viewport, viewport);
    assert!(state.is_dirty());

    host.set_now_ms(1600);
    assert!(host.apply_a11y_action(DASHBOARD_TRIGGER_ID, false));
    sample(&mut host, 1600);
    sample(&mut host, 1850);
    let (x, y) = control(&host.accessibility_tree_update(W, H), "Open Studio");
    assert!(host.apply_press(x, y, W, H));
    assert_eq!(
        host.editor_state().editor_ui.pending_file_action,
        Some(FileAction::Home)
    );

    if let Some(dir) = std::env::var_os("OPENPENCIL_DASHBOARD_SHOT_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (name, shot) in [
            ("skia-opening.png", entering),
            ("skia-dashboard.png", settled),
            ("skia-closing.png", exiting),
        ] {
            std::fs::write(dir.join(name), shot.as_bytes()).unwrap();
        }
    }
}
