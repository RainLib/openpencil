//! Routed Play navigation uses the presentation toolbar without a scene-name strip.

#![cfg(test)]

use super::WidgetHostNative;
use op_editor_core::preview_slideshow::SlideshowToolbarButton as Button;
use op_editor_core::EditorState;
use op_editor_ui::widgets::presentation_shell::accessibility;
use op_editor_ui::Rect;
use op_preview_core::presentation_host::PresentationHost;
use std::sync::{LazyLock, Mutex, MutexGuard};

static TEST_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

fn test_lock() -> MutexGuard<'static, ()> {
    TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner())
}

/// Two authored (already-marked) top-level screens, each named — the
/// editor-shape fixture `project_screens` normalizes on `enter`.
const TWO_SCREEN_DOC_JSON: &str = r##"{
    "version": "1.1",
    "formatVersion": "1.1",
    "id": "x",
    "app": { "name": "x", "version": "1", "id": "x" },
    "pages": [
        { "id": "canvas", "name": "Canvas", "children": [
            { "type": "frame", "id": "home", "name": "Home", "screen": "/",
              "x": 0, "y": 0, "width": 200, "height": 200, "children": [] },
            { "type": "frame", "id": "profile", "name": "Profile", "screen": "/profile",
              "x": 500, "y": 0, "width": 200, "height": 200, "children": [] }
        ] }
    ]
}"##;

const SINGLE_SCREEN_DOC_JSON: &str = r##"{
    "version": "1.1",
    "formatVersion": "1.1",
    "id": "x",
    "app": { "name": "x", "version": "1", "id": "x" },
    "pages": [
        { "id": "p0", "name": "P0", "children": [
            { "type": "frame", "id": "a", "width": 100, "height": 100 }
        ] }
    ]
}"##;

fn host_with_doc(json: &str) -> WidgetHostNative {
    let doc: jian_ops_schema::PenDocument = serde_json::from_str(json).expect("valid doc");
    let mut host = WidgetHostNative::new();
    host.install_imported_state(EditorState::from_document(doc));
    host
}

fn app_mode_host() -> WidgetHostNative {
    let mut host = host_with_doc(TWO_SCREEN_DOC_JSON);
    assert!(host.enter_preview((1200.0, 800.0)));
    assert!(
        host.preview.as_ref().unwrap().is_app_mode(),
        "two authored screens must enter APP MODE"
    );
    host
}

fn center(r: Rect) -> (f32, f32) {
    (r.origin.x + r.size.x / 2.0, r.origin.y + r.size.y / 2.0)
}

#[test]
fn single_screen_session_has_no_previous_or_next_control() {
    let _guard = test_lock();
    let mut host = host_with_doc(SINGLE_SCREEN_DOC_JSON);
    assert!(host.enter_preview((800.0, 600.0)));
    assert!(!host.preview.as_ref().unwrap().can_cycle_screens());
    assert!(!host
        .presentation_shell(800.0, 600.0)
        .button_rects()
        .any(|(button, _)| matches!(button, Button::Previous | Button::Next)));
}

fn button(host: &WidgetHostNative, button: Button) -> (f32, f32) {
    center(
        host.presentation_shell(1200.0, 800.0)
            .button_rects()
            .find(|(candidate, _)| *candidate == button)
            .unwrap()
            .1,
    )
}

#[test]
fn routed_chrome_exposes_controls_without_raw_scene_names() {
    let _guard = test_lock();
    let host = app_mode_host();
    let shell = host.presentation_shell(1200.0, 800.0);
    let tree = accessibility::tree(shell, &host.editor_state.editor_ui.preview, false);
    let labels: Vec<_> = tree
        .nodes
        .iter()
        .filter_map(|(_, node)| node.label())
        .collect();
    assert!(labels.contains(&"Next screen"));
    assert!(labels.contains(&"Previous screen"));
    assert!(labels.contains(&"Fullscreen"));
    assert!(!labels.contains(&"Home"));
    assert!(!labels.contains(&"Profile"));
}

#[test]
fn screen_navigation_uses_real_pointer_and_keyboard_actions_without_editor_changes() {
    let _guard = test_lock();
    let mut host = app_mode_host();
    let editor_doc = host.editor_state.doc.clone();
    let editor_selection = host.editor_state.selection.clone();
    let editor_viewport = host.editor_state.viewport;
    let (x, y) = button(&host, Button::Next);
    assert!(host.slideshow_toolbar_press(x, y, 1200.0, 800.0));
    assert!(host.slideshow_toolbar_release());
    assert!(host.preview.as_mut().unwrap().reconcile(1_000).switched);
    assert_eq!(
        host.preview.as_ref().unwrap().current_path_for_test(),
        "/profile"
    );

    host.preview.as_mut().unwrap().reconcile(1_400);
    assert!(host.preview_dispatch_key("PageUp", false));
    assert!(host.preview.as_mut().unwrap().reconcile(1_500).switched);
    assert_eq!(host.preview.as_ref().unwrap().current_path_for_test(), "/");
    assert_eq!(host.editor_state.doc, editor_doc);
    assert_eq!(host.editor_state.selection, editor_selection);
    assert_eq!(host.editor_state.viewport, editor_viewport);
}

#[test]
fn release_off_the_play_button_does_not_navigate() {
    let _guard = test_lock();
    let mut host = app_mode_host();
    let (x, y) = button(&host, Button::Next);
    assert!(host.slideshow_toolbar_press(x, y, 1200.0, 800.0));
    assert!(host.slideshow_toolbar_hover(1.0, 1.0, 1200.0, 800.0));
    assert!(host.slideshow_toolbar_release());
    assert!(!host.preview.as_mut().unwrap().reconcile(1_000).switched);
}
