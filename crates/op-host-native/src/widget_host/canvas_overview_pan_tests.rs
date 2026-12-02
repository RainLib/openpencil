use super::{projected_texture, Point2D, Rect, WidgetHostNative};
use crate::backend::NativeBackend;
use crate::widget_host::pan_cache_scroll_tests::{diff_report, paint_frame, H, W};
use op_editor_core::{agent_indicators, EditorState};
use serde_json::json;

fn compact_scene() -> EditorState {
    let shapes: Vec<_> = (0..1_020)
        .map(|i| {
            let fill = ["#d1334c", "#18b488", "#7d6af7"][i % 3];
            json!({
                "id": format!("shape-{i}"), "type": "rectangle",
                "x": 16 + (i % 17) * 64, "y": 16 + (i / 17) * 96,
                "width": 48, "height": 64, "fill": [{"type": "solid", "color": fill}]
            })
        })
        .collect();
    let doc = json!({
        "version": "1.0.0",
        "children": [{
            "type": "frame", "id": "board", "name": "Editable test board",
            "width": 1120, "height": 5840, "fill": [{"type": "solid", "color": "#f6f3ef"}],
            "children": shapes
        }]
    });
    let document = jian_ops_schema::load_str(&doc.to_string()).unwrap().value;
    let mut state = EditorState::from_document(document);
    state.editor_ui.home.hide();
    state.editor_ui.sidebar_open = false;
    state.editor_ui.reduced_motion = true;
    state.chat.minimize();
    state.viewport.zoom = 0.125;
    state.viewport.pan_x = 320.0;
    state.viewport.pan_y = -80.0;
    state
}

fn install(host: &mut WidgetHostNative) {
    assert!(host.replace_editor_state(compact_scene()));
    host.set_now_ms(1_000);
}

#[test]
fn overview_matches_direct_paint_across_large_captured_drags_and_reversals() {
    let _guard = crate::agent_indicator_test_support::read();
    let dpi = 2.0;
    let mut host = WidgetHostNative::new();
    let mut direct = WidgetHostNative::new();
    install(&mut host);
    install(&mut direct);
    let mut backend = NativeBackend::with_dpi(dpi);
    let mut direct_backend = NativeBackend::with_dpi(dpi);
    let _ = paint_frame(&mut host, &mut backend, dpi);
    let builds = host.pan_cache_builds_for_test();
    assert!(host.apply_cursor_move(362.0, 219.0));
    assert!(host.editor_state().editor_ui.canvas_hover_node.is_some());
    let _ = paint_frame(&mut host, &mut backend, dpi);
    assert!(host.overview_pan_retained());
    let generation = host.editor_state().document_generation();
    let start = host.editor_state().viewport;
    host.set_space_pan(true);
    host.apply_press(362.0, 219.0, W as f32, H as f32);
    assert!(host.canvas_pan_captured());

    for (tick, (dx, dy)) in [(310.0, 136.0), (-240.0, -202.0), (120.0, 318.0), (0.0, 0.0)]
        .into_iter()
        .enumerate()
    {
        let ms = 1_100 + tick as u64 * 16;
        host.set_now_ms(ms);
        assert!(host.apply_cursor_move(362.0 + dx, 219.0 + dy));
        let camera = host.editor_state().viewport;
        assert_eq!(camera.pan_x, start.pan_x + dx);
        assert_eq!(camera.pan_y, start.pan_y + dy);
        let actual = paint_frame(&mut host, &mut backend, dpi);

        direct.editor_state_mut().viewport = camera;
        let _ = direct.layout_scene();
        direct.overview_pan.extent = Some(None);
        direct.set_now_ms(ms);
        let expected = paint_frame(&mut direct, &mut direct_backend, dpi);
        if let Some(diff) = diff_report(&actual, &expected, dpi) {
            panic!("overview differs at gesture step {tick}: {diff}");
        }
    }
    assert_eq!(host.pan_cache_builds_for_test(), builds);
    assert_eq!(host.pan_cache_scrolls_for_test(), 0);
    assert!(host.overview_pan.raster.is_some());
    assert!(host.apply_release_with_viewport(W as f32, H as f32));
    assert!(!host.canvas_pan_captured());
    assert_eq!(host.editor_state().document_generation(), generation);
}

#[test]
fn planning_cursor_is_live_without_invalidating_artwork_but_reveals_are_not_baked() {
    let _guard = crate::agent_indicator_test_support::write();
    let dpi = 2.0;
    let mut host = WidgetHostNative::new();
    install(&mut host);
    let mut backend = NativeBackend::with_dpi(dpi);
    let quiet = paint_frame(&mut host, &mut backend, dpi);
    let builds = host.pan_cache_builds_for_test();
    let epoch = agent_indicators::begin();
    agent_indicators::confirm_cursor_agent(epoch, "#3b82f6", "Agent");
    host.set_now_ms(1_200);
    let planning = paint_frame(&mut host, &mut backend, dpi);
    // Same camera & content, different pixels because the cursor still paints.
    let has_live_chrome = quiet != planning;
    let reused_art =
        builds == host.pan_cache_builds_for_test() && host.overview_pan.raster.is_some();

    agent_indicators::add_reveal(epoch, "shape-3", 1_200);
    let _ = paint_frame(&mut host, &mut backend, dpi);
    let reveal_stayed_live = host.overview_pan.raster.is_none();
    agent_indicators::end_if_epoch(epoch);
    assert!(has_live_chrome);
    assert!(reused_art);
    assert!(reveal_stayed_live);
}

#[test]
fn overview_rejects_large_or_invalid_backings() {
    let viewport = Rect::xywh(0.0, 0.0, 900.0, 700.0);
    let extent = |w, h| Rect::xywh(0.0, 0.0, w, h);
    let plan = |bounds| projected_texture(bounds, Point2D::ZERO, 0.125, viewport, 2.0);
    assert!(plan(extent(1000.0, 5300.0)).is_some());
    assert!(plan(extent(2800.0, 55_000.0)).is_none());
    assert!(plan(extent(7100.0, 7100.0)).is_none());
    assert!(plan(extent(f32::INFINITY, 1000.0)).is_none());
}
