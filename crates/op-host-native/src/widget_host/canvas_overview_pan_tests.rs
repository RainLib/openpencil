use super::{projected_texture, Point2D, Rect, WidgetHostNative};
use crate::backend::NativeBackend;
use crate::widget_host::pan_cache_scroll_tests::{diff_report, paint_frame, H, W};
use op_editor_core::{agent_indicators, EditorState, NodeId};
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
fn a_low_zoom_drop_restores_tiles_without_building_a_whole_overview() {
    let _guard = crate::agent_indicator_test_support::read();
    let dpi = 2.0;
    let mut host = WidgetHostNative::new();
    install(&mut host);
    host.editor_state.set_single_selection(NodeId::new("board"));
    let mut backend = NativeBackend::with_dpi(dpi);
    let _ = paint_frame(&mut host, &mut backend, dpi);
    assert!(host.overview_pan_retained());
    host.start_node_drag(362.0, 219.0);
    host.set_now_ms(1017);
    assert!(host.apply_cursor_move(374.0, 224.0));
    let _ = paint_frame(&mut host, &mut backend, dpi);
    assert!(host.apply_release_with_viewport(W as f32, H as f32));
    host.set_now_ms(1034);
    let _ = paint_frame(&mut host, &mut backend, dpi);
    assert!(host
        .pan_cache
        .as_ref()
        .is_some_and(|cache| cache.from_rigid_drop));
    let builds = host.pan_cache_builds_for_test();
    for tick in 0..20 {
        host.set_now_ms(1051 + tick * 17);
        let _ = paint_frame(&mut host, &mut backend, dpi);
        assert!(!host.overview_pan_retained());
        assert_eq!(host.pan_cache_builds_for_test(), builds);
    }
    assert!(host.pan_cache_sharp_for_test());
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
        // Bypassing the overview alone still leaves the viewport bitmap
        // from the previous direct-reference frame.
        direct.drop_pan_cache();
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
fn selected_nested_layer_keeps_live_handles_during_cached_pan() {
    let _guard = crate::agent_indicator_test_support::read();
    let id = NodeId::new("shape-480");
    let mut host = WidgetHostNative::new();
    let mut direct = WidgetHostNative::new();
    for candidate in [&mut host, &mut direct] {
        install(candidate);
        candidate.editor_state.set_single_selection(id.clone());
    }
    let mut cached_backend = NativeBackend::with_dpi(2.0);
    let mut direct_backend = NativeBackend::with_dpi(2.0);
    let _ = paint_frame(&mut host, &mut cached_backend, 2.0);
    assert!(host.overview_pan_retained());
    let builds = host.pan_cache_builds_for_test();
    assert!(host.apply_pan_gesture(450.0, 240.0, 203.0, -72.0, W as f32, H as f32));
    assert_eq!(host.editor_state().selection.anchor, id);
    let actual = paint_frame(&mut host, &mut cached_backend, 2.0);
    direct.editor_state.viewport = host.editor_state.viewport;
    direct.overview_pan.extent = Some(None);
    let expected = paint_frame(&mut direct, &mut direct_backend, 2.0);
    if let Some(diff) = diff_report(&actual, &expected, 2.0) {
        panic!("selected pan chrome diverged from the live painter: {diff}");
    }
    assert_eq!(host.pan_cache_builds_for_test(), builds);
}

#[test]
fn arriving_rasters_share_one_bounded_overview_refresh() {
    let _guard = crate::agent_indicator_test_support::read();
    let dpi = 2.0;
    let mut host = WidgetHostNative::new();
    install(&mut host);
    let mut backend = NativeBackend::with_dpi(dpi);
    let _ = paint_frame(&mut host, &mut backend, dpi);
    let builds = host.pan_cache_builds_for_test();
    let stamped = host.overview_pan.raster.as_ref().unwrap().assets;
    let mut pixel = skia_safe::surfaces::raster_n32_premul((4, 4)).unwrap();
    pixel.canvas().clear(skia_safe::Color::WHITE);
    let sample = pixel.image_snapshot();
    for (i, now, due) in [
        (0, 1_017, 1_089),
        (1, 1_040, 1_112),
        (2, 1_090, 1_162),
        (3, 1_140, 1_167),
    ] {
        backend.install_raster_image(i, sample.clone(), 4);
        host.set_now_ms(now);
        let _ = paint_frame(&mut host, &mut backend, dpi);
        assert_eq!(host.pan_cache_builds_for_test(), builds);
        assert_eq!(host.overview_pan.raster.as_ref().unwrap().assets, stamped);
        assert!(host.degraded_canvas_on_screen);
        assert_eq!(host.overview_asset_refresh_deadline(), Some(due));
        assert!(host.next_animation_deadline_ms().unwrap() <= due);
    }
    host.set_now_ms(1_167);
    let _ = paint_frame(&mut host, &mut backend, dpi);
    assert_eq!(host.pan_cache_builds_for_test(), builds + 1);
    assert_eq!(
        host.overview_pan.raster.as_ref().unwrap().assets,
        backend.raster_generation()
    );
    assert!(!host.degraded_canvas_on_screen);
    assert_eq!(host.overview_asset_refresh_deadline(), None);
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

#[test]
fn hierarchy_hover_keeps_the_artwork_and_matches_the_direct_outline() {
    use crate::NativeFrameBackend;
    use op_editor_core::PenNodeExt;
    use op_editor_ui::widgets::{CanvasViewport, PaintCx, Widget};

    fn sample(host: &mut WidgetHostNative, backend: &mut NativeBackend, retain: bool) -> Vec<u8> {
        let dpi = 2.0;
        let rect = Rect::xywh(0.0, 0.0, W as f32, H as f32);
        let mut surface = skia_safe::surfaces::raster_n32_premul((W * 2, H * 2)).unwrap();
        surface.canvas().scale((dpi, dpi));
        let mut frame = NativeFrameBackend::new(backend, surface.canvas());
        frame.with_editor_scene_painters(host.editor_state.viewport.zoom, |frame| {
            if retain {
                assert!(host.paint_overview_pan(frame, rect, dpi));
            } else {
                let canvas = CanvasViewport::from_editor(&host.editor_state, &host.layout_scene);
                canvas.paint(&mut PaintCx { backend: frame }, rect);
            }
        });
        let info = skia_safe::ImageInfo::new(
            (W * 2, H * 2),
            skia_safe::ColorType::RGBA8888,
            skia_safe::AlphaType::Premul,
            None,
        );
        let mut bytes = vec![0; (W * H * 16) as usize];
        assert!(surface.read_pixels(&info, &mut bytes, (W * 8) as usize, (0, 0)));
        bytes
    }

    let _guard = crate::agent_indicator_test_support::read();
    let mut state = compact_scene();
    let node = serde_json::from_value(json!({
        "type":"frame","id":"hover-focus","x":200,"y":1600,"width":530,"height":350,
        "layout":"none","rotation":-12,"children":[
            { "type":"rectangle","id":"hover-child","x":42,"y":45,"width":200,"height":150,
              "rotation":19,"fill":[{"type":"solid","color":"#6980aa"}] },
            { "type":"rectangle","id":"tiny-child","x":70,"y":45,"width":2,"height":1 },
            { "type":"rectangle","id":"not-drawn","x":56,"y":95,"width":150,"height":120,"enabled":false }
        ]
    })).unwrap();
    state.active_children_mut()[0]
        .children_mut()
        .unwrap()
        .push(node);
    let mut host = WidgetHostNative::new();
    assert!(host.replace_editor_state(state));
    host.refresh_layout_scene();
    let mut backend = NativeBackend::with_dpi(2.0);
    let quiet = sample(&mut host, &mut backend, true);
    let builds = host.pan_cache_builds_for_test();
    for id in ["hover-focus", "hover-child", "board"] {
        host.editor_state.editor_ui.canvas_hover_node = Some(NodeId::new(id));
        let cached = sample(&mut host, &mut backend, true);
        let direct = sample(&mut host, &mut backend, false);
        assert_ne!(&quiet, &cached, "the hover must be visible at {id}");
        if let Some(diff) = diff_report(&cached, &direct, 2.0) {
            panic!("cached hierarchy hover diverged at {id}: {diff}");
        }
        assert_eq!(host.pan_cache_builds_for_test(), builds);
    }
}
