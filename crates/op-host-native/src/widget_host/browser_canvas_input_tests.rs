//! Pointer routing for a live Browser layer in Design mode.

use super::WidgetHostNative;
use op_editor_core::NodeId;

const W: f32 = 1440.0;
const H: f32 = 900.0;

use op_editor_core::browser_layer::{self, BrowserSource};

fn browser_host() -> WidgetHostNative {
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
    host
}

#[test]
fn inline_browser_chrome_invalidates_only_changed_pan_cache() {
    let mut host = browser_host();
    let rect = op_editor_ui::Rect::xywh(0.0, 0.0, W, H);
    for was_live in [false, true] {
        let surface = skia_safe::surfaces::raster_n32_premul((4, 4)).unwrap();
        host.store_pan_cache(
            surface,
            rect,
            1.0,
            crate::widget_host::canvas_pan_cache::PAN_CACHE_MARGIN,
            0,
        );
        host.sync_browser_canvas_chrome(was_live);
        assert!(host.pan_cache.is_some());
        host.sync_browser_canvas_chrome(!was_live);
        assert!(host.pan_cache.is_none());
    }
}

#[test]
fn stationary_double_click_activates_without_changing_document_or_camera() {
    let mut host = browser_host();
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
    assert!(browser_layer::take_inline_preview_activation(host.editor_state_mut()).is_none());
    host.set_now_ms(1_140);
    host.apply_press(x, y, W, H);
    host.apply_release_with_viewport(W, H);
    let activation =
        browser_layer::take_inline_preview_activation(host.editor_state_mut()).unwrap();
    assert_eq!(
        Some(activation.source),
        BrowserSource::parse("https://example.org/page")
    );
    assert!(!activation.fit);
    assert_eq!(host.editor_state().doc, doc);
    assert_eq!(host.editor_state().selection.anchor, NodeId::new("browser"));
    assert_eq!(host.editor_state().viewport, viewport);
}

#[test]
fn central_browser_handle_moves_without_activating_or_fitting() {
    let mut host = browser_host();
    let node = NodeId::new("browser");
    host.editor_state_mut().set_single_selection(node.clone());
    let (cx, cy, _, _) = host.canvas_region(W, H);
    let viewport = host.editor_state().viewport;
    let x = cx + viewport.pan_x + 550.0 * viewport.zoom;
    let y = cy + viewport.pan_y + 160.0 * viewport.zoom;
    for at in [1000, 1110] {
        host.set_now_ms(at);
        host.apply_press(x, y, W, H);
        host.apply_release_with_viewport(W, H);
        assert!(browser_layer::take_inline_preview_activation(host.editor_state_mut()).is_none());
    }
    host.set_now_ms(2000);
    host.apply_press(x, y, W, H);
    host.apply_cursor_move(x + 38.0, y + 22.0);
    host.apply_release_with_viewport(W, H);
    assert!(browser_layer::take_inline_preview_activation(host.editor_state_mut()).is_none());
    assert_ne!(
        host.editor_state()
            .selected_node()
            .map(op_editor_core::own_bounds)
            .unwrap()
            .x,
        400.0
    );
    assert_eq!(host.editor_state().viewport, viewport);
}

#[test]
fn passive_browser_tracks_each_grip_and_resize_move_before_release() {
    use op_editor_ui::{widgets::browser_canvas, Point2D, Rect};
    let mut host = browser_host();
    host.editor_state_mut()
        .set_single_selection(NodeId::new("browser"));
    let placement = |host: &mut WidgetHostNative| {
        let bounds = host
            .layout_scene()
            .active_page()
            .unwrap()
            .find("browser")
            .unwrap()
            .bounds;
        browser_canvas::placement(host.editor_state(), bounds, W, H).unwrap()
    };
    let initial = placement(&mut host);
    let grip = initial.projected.origin + initial.projected.size * 0.5;
    host.apply_press(grip.x, grip.y, W, H);
    for delta in [Point2D::new(20.0, 14.0), Point2D::new(52.0, 36.0)] {
        host.apply_cursor_move(grip.x + delta.x, grip.y + delta.y);
        let sample = placement(&mut host);
        assert_eq!(sample.projected.origin, initial.projected.origin + delta);
        assert_eq!(sample.document.size, initial.document.size);
    }
    host.apply_release_with_viewport(W, H);
    let moved = placement(&mut host);
    let corner = moved.projected.origin + moved.projected.size;
    host.apply_press(corner.x, corner.y, W, H);
    assert!(host.handle_drag.is_some());
    let zoom = host.editor_state().viewport.zoom;
    for delta in [Point2D::new(22.0, 10.0), Point2D::new(58.0, 32.0)] {
        host.apply_cursor_move(corner.x + delta.x, corner.y + delta.y);
        let sample = placement(&mut host);
        assert_eq!(
            sample.projected,
            Rect {
                origin: moved.projected.origin,
                size: moved.projected.size + delta
            }
        );
        assert_eq!(sample.document.size, moved.document.size + delta / zoom);
    }
    let last = placement(&mut host);
    host.apply_release_with_viewport(W, H);
    assert_eq!(placement(&mut host), last);
    assert!(browser_layer::take_inline_preview_activation(host.editor_state_mut()).is_none());
    assert!(browser_layer::take_presentation_request(host.editor_state_mut()).is_none());
}

#[test]
fn double_click_browser_descendant_with_sidebar_open_targets_its_own_guest() {
    let mut host = WidgetHostNative::new();
    let doc = jian_ops_schema::load_str(include_str!(
        "../../../../docs/testing/fixtures/browser-with-fallback.op"
    ))
    .unwrap()
    .value;
    *host.editor_state_mut() = op_editor_core::EditorState::from_document(doc);
    host.mark_paint_dirty_for_test();
    let state = host.editor_state_mut();
    state.editor_ui.home.hide();
    state.editor_ui.sidebar_open = false;
    browser_layer::set_sidebar_capability(state, true, true);
    browser_layer::set_inline_capability(state, true);
    state
        .editor_ui
        .editor_navigation
        .browser_presentation
        .available = true;
    state.set_single_selection(NodeId::new("other"));
    let document = state.doc.clone();
    let camera = state.viewport;
    host.refresh_layout_scene();
    let title = host
        .layout_scene
        .active_page()
        .unwrap()
        .find("guest-title")
        .unwrap()
        .bounds;
    let doc_point = title.origin + title.size * 0.5;
    assert_eq!(
        host.layout_scene
            .node_path_at_doc_point(doc_point, camera.zoom)
            .unwrap()
            .last()
            .map(String::as_str),
        Some("guest-title"),
    );
    let (cx, cy, _, _) = host.canvas_region(W, H);
    let x = cx + camera.pan_x + doc_point.x * camera.zoom;
    let y = cy + camera.pan_y + doc_point.y * camera.zoom;
    // Repeat on the already-selected Browser as after Escape. Opening on either
    // first release would deliver the second down to the live page.
    for start in [1_000, 2_000] {
        host.set_now_ms(start);
        host.apply_press(x, y, W, H);
        host.apply_release_with_viewport(W, H);
        assert_eq!(host.editor_state().selection.anchor, NodeId::new("browser"));
        assert!(browser_layer::take_presentation_request(host.editor_state_mut()).is_none());
        assert!(browser_layer::take_inline_preview_activation(host.editor_state_mut()).is_none());
        host.set_now_ms(start + 140);
        host.apply_press(x, y, W, H);
        assert!(browser_layer::take_presentation_request(host.editor_state_mut()).is_none());
        assert!(browser_layer::take_inline_preview_activation(host.editor_state_mut()).is_none());
        host.apply_release_with_viewport(W, H);
        assert!(browser_layer::take_inline_preview_activation(host.editor_state_mut()).is_none());
        let present = browser_layer::take_presentation_request(host.editor_state_mut()).unwrap();
        assert_eq!(present.url(), "https://example.org/desk");
    }
    assert_eq!(host.editor_state().selection.anchor, NodeId::new("browser"));
    assert_eq!(host.editor_state().doc, document);
    assert_eq!(host.editor_state().viewport, camera);
}
