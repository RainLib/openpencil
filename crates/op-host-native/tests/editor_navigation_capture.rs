//! The real native input adapter and an offscreen Skia workspace.
#![cfg(feature = "widget-host")]

use accesskit::{NodeId, Role, TreeUpdate};
use op_editor_core::{toolbar_state::EditorNavigationView as View, NodeId as LayerId};
use op_editor_ui::{
    accessibility_regions::{
        CANVAS_WIDGET_ID, EDITOR_NAV_INPUT_ID, EDITOR_NAV_PANEL_ID, PROPERTY_PANEL_WIDGET_ID,
    },
    widgets::editor_navigation_host::NavigationHost,
};
use op_host_native::{
    backend::{NativeBackend, NativeFrameBackend},
    WidgetHostNative,
};

const W: f32 = 1298.0;
const H: f32 = 1029.0;
const PLAIN: (bool, bool, bool) = (false, false, false);

fn control(update: &TreeUpdate, label: &str, role: Role) -> (f32, f32) {
    let rect = update
        .nodes
        .iter()
        .find_map(|(_, node)| {
            (node.role() == role && node.label() == Some(label))
                .then(|| node.bounds())
                .flatten()
        })
        .unwrap_or_else(|| panic!("missing {role:?} named {label}"));
    (
        (rect.x0 + rect.x1) as f32 * 0.5,
        (rect.y0 + rect.y1) as f32 * 0.5,
    )
}

fn route(host: &mut WidgetHostNative, key: &str) -> Option<bool> {
    host.apply_editor_navigation_key(key, "", None, PLAIN, false)
}

#[test]
fn native_palette_and_find_share_real_actions_ime_and_focus() {
    let mut host = WidgetHostNative::new();
    let state = host.editor_state_mut();
    state.doc = serde_json::from_str(include_str!(
        "../../../docs/testing/fixtures/editor-ux-pair.op"
    ))
    .unwrap();
    state.editor_ui.home.hide();
    state.editor_ui.locale = op_editor_core::Locale::EnUs;
    state.set_single_selection(LayerId::new("square-card"));
    let original = state.doc.clone();
    let (w, h) = (W as i32 * 2, H as i32 * 2);
    let mut raster = skia_safe::surfaces::raster_n32_premul((w, h)).unwrap();
    let mut backend = NativeBackend::with_dpi(2.0);
    let mut paint = |host: &mut WidgetHostNative, now: u64| {
        host.set_now_ms(now);
        {
            let canvas = raster.canvas();
            canvas.save();
            canvas.scale((2.0, 2.0));
            let mut frame = NativeFrameBackend::new(&mut backend, canvas);
            host.paint(&mut frame, W, H);
            canvas.restore();
        }
        raster
            .image_snapshot()
            .encode(None, skia_safe::EncodedImageFormat::PNG, 100)
            .unwrap()
    };
    let before = paint(&mut host, 1_000);
    let (x, y) = control(
        &host.accessibility_tree_update(W, H),
        "Command palette",
        Role::Button,
    );
    assert!(host.apply_press(x, y, W, H));
    let start = paint(&mut host, 1_010);
    let entering = paint(&mut host, 1_040);
    let stable = paint(&mut host, 1_110);
    let tree = host.accessibility_tree_update(W, H);
    assert_eq!(tree.focus, NodeId(EDITOR_NAV_INPUT_ID));
    let panel = &tree
        .nodes
        .iter()
        .find(|(id, _)| id.0 == EDITOR_NAV_PANEL_ID)
        .unwrap()
        .1;
    assert!(panel.is_modal());
    let box_ = panel.bounds().unwrap();
    assert_eq!((box_.x0, box_.x1), (369.0, 929.0));
    assert!((box_.y0 - 144.05).abs() < 0.02);
    assert!(host.text_input_focus_active() && host.ime_anchor_rect(W, H).is_some());
    assert_eq!(route(&mut host, "Escape"), Some(true));
    paint(&mut host, 1_120);
    let exiting = paint(&mut host, 1_155);
    let closed = paint(&mut host, 1_220);
    assert!(!host.text_input_focus_active());
    assert_eq!(
        host.accessibility_tree_update(W, H).focus,
        NodeId(CANVAS_WIDGET_ID)
    );
    assert_eq!(
        host.editor_state().selection.anchor,
        LayerId::new("square-card")
    );
    assert_eq!(host.editor_state().doc, original);
    assert_ne!(start.as_bytes(), entering.as_bytes());
    assert_ne!(entering.as_bytes(), stable.as_bytes());
    assert_ne!(stable.as_bytes(), exiting.as_bytes());

    assert_eq!(
        host.apply_editor_navigation_key("p", "KeyP", None, (true, false, false), false),
        Some(true)
    );
    assert!(host.apply_ime_commit("Duplicate"));
    assert_eq!(route(&mut host, "Enter"), Some(true));
    assert_ne!(host.editor_state().doc, original);
    assert!(host.editor_state().history.can_undo());
    assert!(host.apply_undo());
    assert_eq!(host.editor_state().doc, original);

    host.editor_state_mut()
        .set_single_selection(LayerId::new("square-card"));
    paint(&mut host, 1_250);
    let (x, y) = control(
        &host.accessibility_tree_update(W, H),
        "Find layers",
        Role::Button,
    );
    assert!(host.apply_press(x, y, W, H));
    let find = paint(&mut host, 1_251);
    let tree = host.accessibility_tree_update(W, H);
    assert_eq!(tree.focus, NodeId(EDITOR_NAV_INPUT_ID));
    assert!(!tree
        .nodes
        .iter()
        .any(|(id, _)| id.0 == PROPERTY_PANEL_WIDGET_ID));
    assert!(host.editor_state().selection.is_empty());
    assert!(host.apply_ime_commit("Rectangle"));
    let results = paint(&mut host, 1_252);
    assert_eq!(route(&mut host, "Escape"), Some(true));
    assert_eq!(route(&mut host, "Escape"), None);
    assert!(host.editor_state().selection.is_empty());
    assert_eq!(host.editor_state().doc, original);

    host.toggle_editor_navigation(View::Layers);
    assert!(host.apply_ime_commit("画布样本"));
    assert_eq!(route(&mut host, "ArrowDown"), Some(true));
    assert_eq!(route(&mut host, "Enter"), Some(true));
    assert_eq!(
        host.editor_state().selection.anchor,
        LayerId::new("caption")
    );
    assert!(!host.text_input_focus_active());
    assert!(host.apply_nudge(1.0, 0.0));

    if let Some(dir) = std::env::var_os("OPENPENCIL_EDITOR_NAV_SHOT_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        for (name, png) in [
            ("01-editor", before),
            ("02-enter-start", start),
            ("03-enter-mid", entering),
            ("04-command-palette", stable),
            ("05-exit-mid", exiting),
            ("06-closed", closed),
            ("07-find-open", find),
            ("08-find-result", results),
        ] {
            std::fs::write(dir.join(format!("{name}.png")), png.as_bytes()).unwrap();
        }
    }
}
