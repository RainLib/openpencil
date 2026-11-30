//! Pointer routing for a live Browser layer in Design mode.

use super::WidgetHostNative;
use op_editor_core::NodeId;

const W: f32 = 1440.0;
const H: f32 = 900.0;

#[test]
fn browser_body_first_click_selects_and_drags_but_double_click_requests_preview() {
    use op_editor_core::browser_layer::{self, BrowserSource};
    let mut host = WidgetHostNative::new();
    let doc = serde_json::from_str(
        r#"{"version":"1.0.0","children":[
      {"type":"rectangle","id":"browser","role":"openpencil:browser-layer:v1",
       "explain":"{\"url\":\"https://example.org/page\"}","x":400,"y":60,"width":300,"height":200}
    ]}"#,
    )
    .unwrap();
    *host.editor_state_mut() = op_editor_core::EditorState::from_document(doc);
    host.mark_paint_dirty_for_test();
    host.editor_state_mut().editor_ui.home.hide();
    browser_layer::set_inline_capability(host.editor_state_mut(), true);
    let doc = host.editor_state().doc.clone();
    let (cx, cy, _, _) = host.canvas_region(W, H);
    let viewport = host.editor_state().viewport;
    let x = cx + viewport.pan_x + 610.0 * viewport.zoom;
    let y = cy + viewport.pan_y + 150.0 * viewport.zoom;
    host.set_now_ms(1_000);
    host.apply_press(x, y, W, H);
    assert_eq!(host.editor_state().selection.anchor, NodeId::new("browser"));
    assert!(host.node_drag.is_some());
    assert_eq!(
        browser_layer::take_inline_preview_request(host.editor_state_mut()),
        None
    );
    host.apply_release_with_viewport(W, H);
    host.set_now_ms(1_200);
    host.apply_press(x, y, W, H);
    assert!(host.node_drag.is_none());
    assert_eq!(
        browser_layer::take_inline_preview_request(host.editor_state_mut()),
        BrowserSource::parse("https://example.org/page")
    );
    assert_eq!(host.editor_state().doc, doc);
    assert_eq!(host.editor_state().selection.anchor, NodeId::new("browser"));
}
