use super::*;
use crate::backend::NativeBackend;
use crate::widget_host::pan_cache_scroll_tests::{diff_report, H, W};
use op_editor_core::{EditorState, PenNodeExt};
use op_editor_ui::widgets::Widget;
use serde_json::json;

fn fixture(rounded_clip: bool) -> EditorState {
    let filler = (0..920)
        .map(|i| {
            json!({"type":"rectangle","id":format!("offscreen-{i}"),
            "x":i,"y":8,"width":6,"height":6,"fill":[{"type":"solid","color":"#3974dc"}]})
        })
        .collect::<Vec<_>>();
    let doc = json!({"version":"1.0.0","children":[
        {"type":"frame","id":"parent","x":270,"y":150,"width":260,"height":190,"layout":"none",
         "cornerRadius":if rounded_clip { 12 } else { 0 },
         "fill":[{"type":"solid","color":"#282b40"}],"children":[
            {"type":"rectangle","id":"foreground","x":155,"y":70,"width":90,"height":18,
             "fill":[{"type":"solid","color":"#2757be"}]},
            {"type":"frame","id":"moving","x":95,"y":48,"width":100,"height":101,"layout":"none",
             "fill":[{"type":"solid","color":"#e64e61"}],"children":[
                {"type":"rectangle","id":"inside","x":14,"y":13,"width":22,"height":51,
                 "fill":[{"type":"solid","color":"#fef2b1"}]}]},
            {"type":"rectangle","id":"behind","x":161,"y":51,"width":79,"height":113,
             "fill":[{"type":"solid","color":"#189178"}]}
        ]},
        {"type":"frame","id":"offscreen", "layout":"none","x":5000,"y":2000,"width":1100,
         "height":100,"children":filler}
    ]});
    let mut state =
        EditorState::from_document(jian_ops_schema::load_str(&doc.to_string()).unwrap().value);
    state.editor_ui.home.hide();
    state.editor_ui.reduced_motion = true;
    state.editor_ui.sidebar_open = false;
    state.chat.minimize();
    state.viewport.zoom = 1.0;
    state.set_single_selection(NodeId::new("moving"));
    state
}

fn canvas_pixels(
    host: &mut WidgetHostNative,
    backend: &mut NativeBackend,
    retained: bool,
) -> Vec<u8> {
    canvas_pixels_with_size(host, backend, retained, W, H)
}

fn canvas_pixels_with_size(
    host: &mut WidgetHostNative,
    backend: &mut NativeBackend,
    retained: bool,
    width: i32,
    height: i32,
) -> Vec<u8> {
    let dpi = 2.0;
    let (w, h) = (width * 2, height * 2);
    let rect = Rect::xywh(0.0, 0.0, width as f32, height as f32);
    let mut surface = skia_safe::surfaces::raster_n32_premul((w, h)).unwrap();
    surface.canvas().scale((dpi, dpi));
    let mut frame = NativeFrameBackend::new(backend, surface.canvas());
    frame.with_editor_scene_painters(host.editor_state.viewport.zoom, |frame| {
        if retained {
            assert!(host.paint_cached_rigid_drag(frame, rect, dpi));
        } else {
            let mut canvas = CanvasViewport::from_editor(&host.editor_state, &host.layout_scene);
            canvas.now_ms = host.now_ms;
            canvas.fast_interaction = true;
            canvas.set_professional_paint_details(&host.scene_cache);
            canvas.set_node_drag_active(true);
            canvas.paint(&mut PaintCx { backend: frame }, rect);
        }
    });
    let info = skia_safe::ImageInfo::new(
        (w, h),
        skia_safe::ColorType::RGBA8888,
        skia_safe::AlphaType::Premul,
        None,
    );
    let mut pixels = vec![0; (w * h * 4) as usize];
    assert!(surface.read_pixels(&info, &mut pixels, (w * 4) as usize, (0, 0)));
    pixels
}

fn warm_overview(host: &mut WidgetHostNative, backend: &mut NativeBackend) {
    let dpi = 2.0;
    let rect = Rect::xywh(0.0, 0.0, W as f32, H as f32);
    let mut surface = skia_safe::surfaces::raster_n32_premul((W * 2, H * 2)).unwrap();
    surface.canvas().scale((dpi, dpi));
    let mut frame = NativeFrameBackend::new(backend, surface.canvas());
    frame.with_editor_scene_painters(host.editor_state.viewport.zoom, |frame| {
        assert!(host.paint_overview_pan(frame, rect, dpi));
    });
}

fn prepared_fixture() -> EditorState {
    let children = (0..992)
        .map(|i| {
            let x = (i % 31) * 18 + 4;
            let y = (i / 31) * 15 + 4;
            let color = ["#e64e61", "#294fc0", "#27a569", "#ffe6b2"][i % 4];
            json!({"type":"rectangle","id":format!("tile-{i}"),"x":x,"y":y,
                "width":11,"height":9,"fill":[{"type":"solid","color":color}]})
        })
        .collect::<Vec<_>>();
    let source = json!({"version":"1.0.0","children":[{
        "type":"frame","id":"tiles","x":91,"y":104,"width":568,"height":506,
        "layout":"none","children":children
    }]});
    let doc = jian_ops_schema::load_str(&source.to_string())
        .unwrap()
        .value;
    let mut state = EditorState::from_document(doc);
    state.editor_ui.home.hide();
    state.editor_ui.sidebar_open = false;
    state.editor_ui.reduced_motion = true;
    state.chat.minimize();
    state.set_single_selection(NodeId::new("tiles"));
    state
}

fn idle_prepare(
    host: &mut WidgetHostNative,
    backend: &mut NativeBackend,
    frames: u64,
    hover: bool,
) {
    let dpi = 2.0;
    let rect = Rect::xywh(0.0, 0.0, W as f32, H as f32);
    let mut surface = skia_safe::surfaces::raster_n32_premul((W * 2, H * 2)).unwrap();
    surface.canvas().scale((dpi, dpi));
    host.editor_state.editor_ui.canvas_hover_node =
        hover.then(|| host.editor_state.selection.anchor.clone());
    for frame_idx in 0..frames {
        host.set_now_ms(1100 + 16 * frame_idx);
        let mut frame = NativeFrameBackend::new(backend, surface.canvas());
        frame.with_editor_scene_painters(1.0, |frame| {
            host.prepare_moving_raster(frame, rect, dpi);
        });
    }
}

#[test]
fn selected_website_frame_prepares_its_content_before_the_first_hover() {
    let _guard = crate::agent_indicator_test_support::read();
    for (entered, expected) in [(false, "board"), (true, "tiles")] {
        let mut state = prepared_fixture();
        let content = std::mem::take(&mut state.doc.children);
        let mut doc = jian_ops_schema::load_str(
        r##"{"version":"1.0.0","children":[{"type":"frame","id":"board","layout":"none","width":720,"height":610,"fill":[{"type":"solid","color":"#111122"}]}]}"##,
    ).unwrap().value;
        *doc.children[0].children_mut().unwrap() = content;
        state.doc = doc;
        state.set_single_selection(NodeId::new("board"));
        if entered {
            state.editor_ui.entered_container = Some(NodeId::new("board"));
        }
        let mut host = WidgetHostNative::new();
        assert!(host.replace_editor_state(state));
        host.refresh_layout_scene();
        let mut backend = NativeBackend::with_dpi(2.0);
        idle_prepare(&mut host, &mut backend, 15, false);
        assert!(host.moving_raster_preparation_stats().0 > 3);
        assert!(host.editor_state.editor_ui.canvas_hover_node.is_none());
        host.set_now_ms(1400);
        assert!(host.apply_canvas_node_press(
            vec![
                NodeId::new("board"),
                NodeId::new("tiles"),
                NodeId::new("tile-0")
            ],
            342.0,
            340.0,
            false,
            W as f32,
            H as f32,
        ));
        assert_eq!(host.editor_state.selection.anchor.as_str(), expected);
        assert!(host.apply_cursor_move(374.0, 368.0));
        let _ = canvas_pixels(&mut host, &mut backend, true);
        assert_eq!(host.moving_raster_preparation_stats().1, 1);
        assert!(host.apply_release_with_viewport(W as f32, H as f32));
        assert!(host.editor_state.undo());
        assert_eq!(
            host.editor_state.active_children()[0].children().unwrap()[0]
                .base()
                .x,
            Some(91.0)
        );
    }
}

#[test]
fn partially_prepared_bands_match_a_cold_move_without_screen_seams() {
    let _guard = crate::agent_indicator_test_support::read();
    let mut warmed = WidgetHostNative::new();
    let mut cold = WidgetHostNative::new();
    let mut warm_backend = NativeBackend::with_dpi(2.0);
    let mut cold_backend = NativeBackend::with_dpi(2.0);
    for host in [&mut warmed, &mut cold] {
        assert!(host.replace_editor_state(prepared_fixture()));
        host.refresh_layout_scene();
    }
    // Three tiles finish the first row. The fourth leaves pixels from a
    // partial band that the moving pass must not blend on top of again.
    idle_prepare(&mut warmed, &mut warm_backend, 7, true);
    assert_eq!(warmed.moving_raster_preparation_stats(), (4, 0));
    assert!(warmed.moving_raster_wake().is_some());
    for host in [&mut warmed, &mut cold] {
        host.set_now_ms(1200);
        host.start_node_drag(332.0, 344.0);
        host.set_now_ms(1217);
        assert!(host.apply_cursor_move(364.0, 372.0));
    }
    let a = canvas_pixels(&mut warmed, &mut warm_backend, true);
    let b = canvas_pixels(&mut cold, &mut cold_backend, true);
    assert_eq!(warmed.moving_raster_preparation_stats(), (4, 1));
    if let Some(diff) = diff_report(&a, &b, 2.0) {
        panic!("the incomplete warm raster diverged from the cold paint: {diff}");
    }
    assert!(warmed.moving_raster_wake().is_none());
    assert!(warmed.apply_release_with_viewport(W as f32, H as f32));
    assert!(warmed.editor_state.undo());
    assert_eq!(
        warmed.editor_state.active_children()[0].base().x,
        Some(91.0)
    );
}

#[test]
fn prepared_raster_is_rejected_after_camera_change() {
    let _guard = crate::agent_indicator_test_support::read();
    let mut host = WidgetHostNative::new();
    assert!(host.replace_editor_state(prepared_fixture()));
    host.refresh_layout_scene();
    let mut backend = NativeBackend::with_dpi(2.0);
    idle_prepare(&mut host, &mut backend, 15, true);
    assert!(host.moving_raster_preparation_stats().0 > 3);
    host.editor_state.viewport.pan_x = 7.0;
    host.start_node_drag(333.0, 344.0);
    host.set_now_ms(1401);
    assert!(host.apply_cursor_move(365.0, 372.0));
    let _ = canvas_pixels(&mut host, &mut backend, true);
    assert_eq!(host.moving_raster_preparation_stats().1, 0);
}

#[test]
fn first_drag_reuses_settled_backdrop_without_leaving_the_old_source() {
    let _guard = crate::agent_indicator_test_support::read();
    let mut state = fixture(false);
    state.viewport.zoom = 0.125;
    state.viewport.pan_x = 150.0;
    state.doc.children[0]
        .children_mut()
        .unwrap()
        .retain(|node| node.id_str() == "moving");
    let mut host = WidgetHostNative::new();
    assert!(host.replace_editor_state(state));
    host.refresh_layout_scene();
    host.set_now_ms(1000);
    let mut cached = NativeBackend::with_dpi(2.0);
    let mut live = NativeBackend::with_dpi(2.0);
    warm_overview(&mut host, &mut cached);
    host.start_node_drag(200.0, 29.0);
    assert!(host.rigid_drag_raster.seed.is_some());
    for (index, (x, y)) in [(204.5, 35.0), (196.5, 33.0), (226.0, 35.0)]
        .into_iter()
        .enumerate()
    {
        host.set_now_ms(1050 + index as u64 * 16);
        assert!(host.apply_cursor_move(x, y));
        let actual = canvas_pixels(&mut host, &mut cached, true);
        assert!(
            host.rigid_drag_raster
                .artwork
                .as_ref()
                .unwrap()
                .reused_backdrop
        );
        let expected = canvas_pixels(&mut host, &mut live, false);
        if let Some(diff) = diff_report(&actual, &expected, 2.0) {
            panic!("previous overview art leaked at drag step {index}: {diff}");
        }
    }
}

#[test]
fn large_zoom_drag_reuses_a_chrome_free_viewport_backing() {
    let _guard = crate::agent_indicator_test_support::read();
    let mut state = fixture(false);
    state.doc.children[0]
        .children_mut()
        .unwrap()
        .retain(|node| node.id_str() == "moving");
    let mut host = WidgetHostNative::new();
    assert!(host.replace_editor_state(state));
    host.refresh_layout_scene();
    host.set_now_ms(1000);
    let dpi = 2.0;
    // The viewport itself exceeds the 6 MP backing copy budget.
    let (width, height) = (1800, 900);
    let rect = Rect::xywh(0.0, 0.0, width as f32, height as f32);
    let mut backend = NativeBackend::with_dpi(dpi);
    let mut surface = skia_safe::surfaces::raster_n32_premul((width * 2, height * 2)).unwrap();
    surface.canvas().scale((dpi, dpi));
    let mut frame = NativeFrameBackend::new(&mut backend, surface.canvas());
    frame.with_editor_scene_painters(1.0, |frame| {
        let mut canvas = CanvasViewport::from_editor(&host.editor_state, &host.layout_scene);
        assert!(canvas.can_cache_overview_artwork());
        canvas.set_professional_paint_details(&host.scene_cache);
        let margin = 256.0;
        let (art, stamp) = crate::widget_host::canvas_pan_cache::capture_pan_backing(
            frame,
            &mut canvas,
            rect,
            margin,
            false,
            true,
        );
        assert!(stamp.is_some());
        host.present_new_pan_cache(frame, art.unwrap(), rect, margin, true, stamp);
    });
    assert!(host
        .overview_pan
        .stationary_drag_source((
            host.editor_state.document_generation(),
            host.editor_state.document_revision(),
        ))
        .is_none());
    host.start_node_drag(380.0, 229.0);
    assert!(host.rigid_drag_raster.seed.is_some());
    let mut live = NativeBackend::with_dpi(dpi);
    for (step, (x, y)) in [(400.0, 245.5), (354.0, 249.0), (419.0, 232.0)]
        .into_iter()
        .enumerate()
    {
        host.set_now_ms(1020 + step as u64 * 17);
        assert!(host.apply_cursor_move(x, y));
        let actual = canvas_pixels_with_size(&mut host, &mut backend, true, width, height);
        assert!(
            host.rigid_drag_raster
                .artwork
                .as_ref()
                .unwrap()
                .reused_backdrop
        );
        assert!(host
            .rigid_drag_raster
            .artwork
            .as_ref()
            .unwrap()
            .below
            .as_ref()
            .unwrap()
            .repair
            .is_some());
        let expected = canvas_pixels_with_size(&mut host, &mut live, false, width, height);
        let differed = actual
            .chunks_exact(4)
            .zip(expected.chunks_exact(4))
            .filter(|(a, b)| a[..3].iter().zip(&b[..3]).any(|(&x, &y)| x.abs_diff(y) > 8))
            .count();
        assert!(
            differed <= 4,
            "settled viewport leaked old pixels or chrome at step {step}: {differed} pixels"
        );
    }
}

#[test]
fn retained_drag_preserves_clip_layer_order_and_undo() {
    let _guard = crate::agent_indicator_test_support::read();
    let mut host = WidgetHostNative::new();
    assert!(host.replace_editor_state(fixture(false)));
    host.refresh_layout_scene();
    let mut cached = NativeBackend::with_dpi(2.0);
    let mut live = NativeBackend::with_dpi(2.0);
    let camera = host.editor_state.viewport;
    host.start_node_drag(380.0, 229.0);
    let builds = host.pan_cache_builds_for_test();
    for (index, (dx, dy)) in [(22.0, 16.0), (75.0, -6.0), (-40.0, 22.0), (39.0, 12.0)]
        .into_iter()
        .enumerate()
    {
        host.set_now_ms(1000 + index as u64 * 17);
        assert!(host.apply_cursor_move(380.0 + dx, 229.0 + dy));
        assert_eq!(host.editor_state.viewport, camera);
        let after = canvas_pixels(&mut host, &mut cached, true);
        let expected = canvas_pixels(&mut host, &mut live, false);
        if let Some(diff) = diff_report(&after, &expected, 2.0) {
            panic!("retained drag differs at step {index}: {diff}");
        }
    }
    assert_eq!(host.pan_cache_builds_for_test() - builds, 1);
    assert!(host.apply_release_with_viewport(W as f32, H as f32));
    assert_eq!(host.editor_state.history.past.len(), 1);
    assert!(host.editor_state.undo());
    let position = host.editor_state.selected_node().unwrap().base();
    assert_eq!((position.x, position.y), (Some(95.0), Some(48.0)));
}

#[test]
fn fixed_frame_lift_preserves_pixels_without_rebuilding_the_backings() {
    let _guard = crate::agent_indicator_test_support::read();
    let mut host = WidgetHostNative::new();
    assert!(host.replace_editor_state(fixture(false)));
    host.refresh_layout_scene();
    let mut backend = NativeBackend::with_dpi(2.0);
    host.start_node_drag(380.0, 229.0);
    host.set_now_ms(1000);
    assert!(host.apply_cursor_move(398.0, 230.0));
    let _ = canvas_pixels(&mut host, &mut backend, true);
    let builds = host.pan_cache_builds_for_test();

    host.set_now_ms(1017);
    assert!(host.apply_cursor_move(554.0, 235.0));
    assert_eq!(host.editor_state.active_children()[0].id_str(), "moving");
    assert!(host.rigid_drag_raster.artwork.as_ref().unwrap().lifted);
    let pixels = canvas_pixels(&mut host, &mut backend, true);
    assert_eq!(host.pan_cache_builds_for_test(), builds);

    let mut fresh = WidgetHostNative::new();
    assert!(fresh.replace_editor_state(host.editor_state.clone()));
    fresh.set_now_ms(1017);
    fresh.refresh_layout_scene();
    let actual_roots = &host.layout_scene.active_page().unwrap().children;
    let rebuilt_roots = &fresh.layout_scene.active_page().unwrap().children;
    assert_eq!(actual_roots[0].bounds, rebuilt_roots[0].bounds);
    assert_eq!(actual_roots[0].clip_content, rebuilt_roots[0].clip_content);
    assert_eq!(
        actual_roots[0].children[0].bounds,
        rebuilt_roots[0].children[0].bounds
    );
    let expected = canvas_pixels(&mut fresh, &mut backend, false);
    if let Some(diff) = diff_report(&pixels, &expected, 2.0) {
        panic!("fixed-frame lift diverged from the fully rebuilt scene: {diff}");
    }
    assert!(host.apply_release_with_viewport(W as f32, H as f32));
    assert_eq!(host.editor_state.history.past.len(), 1);
    assert!(host.editor_state.undo());
    assert_eq!(host.editor_state.active_children()[0].id_str(), "parent");
}

#[test]
fn drop_back_into_the_same_child_slot_reuses_artwork_and_restores_sharp_pixels() {
    use jian_ops_schema::node::PenNode;

    fn artwork_pixels(host: &mut WidgetHostNative, backend: &mut NativeBackend) -> Vec<u8> {
        let rect = Rect::xywh(0.0, 0.0, W as f32, H as f32);
        let mut surface = skia_safe::surfaces::raster_n32_premul((W * 2, H * 2)).unwrap();
        surface.canvas().scale((2.0, 2.0));
        let mut frame = NativeFrameBackend::new(backend, surface.canvas());
        frame.with_editor_scene_painters(1.0, |frame| {
            let mut canvas = CanvasViewport::from_editor(&host.editor_state, &host.layout_scene);
            canvas.now_ms = host.now_ms;
            canvas.set_professional_paint_details(&host.scene_cache);
            let mut cx = PaintCx { backend: frame };
            canvas.paint_overview_artwork(&mut cx, rect);
            canvas.paint_overview_chrome(&mut cx, rect, None);
        });
        let info = skia_safe::ImageInfo::new(
            (W * 2, H * 2),
            skia_safe::ColorType::RGBA8888,
            skia_safe::AlphaType::Premul,
            None,
        );
        let mut pixels = vec![0; (W * H * 16) as usize];
        assert!(surface.read_pixels(&info, &mut pixels, (W * 8) as usize, (0, 0)));
        pixels
    }

    let _guard = crate::agent_indicator_test_support::read();
    let mut state = fixture(false);
    let PenNode::Frame(parent) = &mut state.active_children_mut()[0] else {
        unreachable!();
    };
    parent
        .children
        .as_mut()
        .unwrap()
        .retain(|node| node.id_str() == "moving");
    let mut host = WidgetHostNative::new();
    assert!(host.replace_editor_state(state));
    host.refresh_layout_scene();
    let mut backend = NativeBackend::with_dpi(2.0);
    host.start_node_drag(380.0, 229.0);
    let builds = host.pan_cache_stats().2;
    for (i, (x, y)) in [(398.0, 230.0), (554.0, 235.0), (438.0, 236.0)]
        .into_iter()
        .enumerate()
    {
        host.set_now_ms(1000 + i as u64 * 17);
        assert!(host.apply_cursor_move(x, y));
        let _ = canvas_pixels(&mut host, &mut backend, true);
    }
    assert_eq!(host.editor_state.active_children()[0].id_str(), "parent");
    assert!(!host.rigid_drag_raster.artwork.as_ref().unwrap().lifted);
    assert_eq!(host.pan_cache_stats().2, builds + 1);
    assert!(host.apply_release_with_viewport(W as f32, H as f32));
    assert_eq!(host.editor_state.active_children()[0].id_str(), "parent");
    assert!(host.rigid_drag_raster.settled_document.is_some());
    let first = canvas_pixels(&mut host, &mut backend, true);
    assert!(host.pan_cache_resident_for_test());
    assert!(!host.pan_cache_sharp_for_test());

    let mut reference = WidgetHostNative::new();
    assert!(reference.replace_editor_state(host.editor_state.clone()));
    reference.set_now_ms(host.now_ms);
    reference.refresh_layout_scene();
    let expected = artwork_pixels(&mut reference, &mut backend);
    assert!(diff_report(&first, &expected, 2.0).is_none());

    let rect = Rect::xywh(0.0, 0.0, W as f32, H as f32);
    let mut surface = skia_safe::surfaces::raster_n32_premul((W * 2, H * 2)).unwrap();
    surface.canvas().scale((2.0, 2.0));
    for tick in 0..20 {
        host.set_now_ms(1250 + tick * 17);
        let mut frame = NativeFrameBackend::new(&mut backend, surface.canvas());
        frame.with_editor_scene_painters(1.0, |frame| {
            assert!(host.serve_canvas_from_pan_cache(frame, rect));
        });
    }
    assert!(host.pan_cache_sharp_for_test());
    assert_eq!(host.editor_state.history.past.len(), 1);
    assert!(host.editor_state.undo());
}

#[test]
fn letting_go_of_a_lifted_frame_keeps_the_new_root_pixels_and_one_undo() {
    let _guard = crate::agent_indicator_test_support::read();
    let mut host = WidgetHostNative::new();
    assert!(host.replace_editor_state(fixture(false)));
    host.refresh_layout_scene();
    let mut backend = NativeBackend::with_dpi(2.0);
    host.start_node_drag(380.0, 229.0);
    host.set_now_ms(1000);
    assert!(host.apply_cursor_move(398.0, 230.0));
    let _ = canvas_pixels(&mut host, &mut backend, true);
    host.set_now_ms(1017);
    assert!(host.apply_cursor_move(554.0, 235.0));
    let _ = canvas_pixels(&mut host, &mut backend, true);
    assert_eq!(host.editor_state.active_children()[0].id_str(), "moving");
    assert!(host.apply_release_with_viewport(W as f32, H as f32));
    assert!(host.rigid_drag_raster.settled_document.is_some());
    let _ = canvas_pixels(&mut host, &mut backend, true);
    assert!(host.pan_cache_restore_active_for_test());
    assert_eq!(host.editor_state.active_children()[0].id_str(), "moving");
    assert_eq!(host.editor_state.history.past.len(), 1);
    assert!(host.editor_state.undo());
    assert_eq!(host.editor_state.active_children()[0].id_str(), "parent");
}

#[test]
fn oversized_moving_layer_adds_only_needed_coverage_and_matches_the_live_painter() {
    let _guard = crate::agent_indicator_test_support::read();
    let mut filler = Vec::new();
    for i in 0..920 {
        filler.push(json!({
            "type":"rectangle", "id":format!("filler-{i}"),
            "x":i, "y":8, "width":4, "height":4
        }));
    }
    let children = (0..24)
        .map(|i| {
            json!({
                "type":"rectangle", "id":format!("band-{i}"),
                "x":if i % 2 == 0 { 110 } else { 70 }, "y":70 + i * 165,
                "width":1550, "height":110, "opacity":0.68,
            "fill":[{"type":"solid","color":if i % 2 == 0 { "#f2b43a" } else { "#257ed9" }}]
            })
        })
        .collect::<Vec<_>>();
    let document = json!({"version":"1.0.0","children":[
        {"type":"frame","id":"parent","x":-1300,"y":-1200,"width":3200,"height":7400,
         "layout":"none","clipContent":true,"fill":[{"type":"solid","color":"#202844"}],"children":[
            {"type":"rectangle","id":"foreground","x":1500,"y":1360,"width":300,"height":80,
             "fill":[{"type":"solid","color":"#e94e63"}]},
            {"type":"frame","id":"moving","x":900,"y":900,"width":1700,"height":4700,
             "layout":"none","fill":[{"type":"solid","color":"#7252af33"}],"children":children}
         ]},
        {"type":"frame","id":"filler","x":5000,"y":2000,"width":1000,"height":100,
         "layout":"none","children":filler}
    ]});
    let mut state = EditorState::from_document(
        jian_ops_schema::load_str(&document.to_string())
            .unwrap()
            .value,
    );
    state.editor_ui.home.hide();
    state.editor_ui.reduced_motion = true;
    state.editor_ui.sidebar_open = false;
    state.chat.minimize();
    state.set_single_selection(NodeId::new("moving"));
    state.viewport.zoom = 1.0;
    let mut host = WidgetHostNative::new();
    assert!(host.replace_editor_state(state));
    host.refresh_layout_scene();
    let mut retained = NativeBackend::with_dpi(2.0);
    let mut live = NativeBackend::with_dpi(2.0);
    host.start_node_drag(320.0, 245.0);
    let counts = host.pan_cache_stats();
    for (step, (x, y)) in [
        (326.5, 251.0),
        (472.0, 17.5),
        (146.5, 601.5),
        (76.0, 34.0),
        (380.5, 385.5),
        (382.0, 389.5),
    ]
    .into_iter()
    .enumerate()
    {
        host.set_now_ms(1000 + step as u64 * 17);
        assert!(host.apply_cursor_move(x, y));
        let cached = canvas_pixels(&mut host, &mut retained, true);
        let expected = canvas_pixels(&mut host, &mut live, false);
        if let Some(diff) = diff_report(&cached, &expected, 2.0) {
            panic!("moving-coverage pixels differ at step {step}: {diff}");
        }
    }
    let after = host.pan_cache_stats();
    assert_eq!(after.0 - counts.0, 6);
    assert!(after.1 > counts.1, "the path must expose uncached pixels");
    assert_eq!(after.2 - counts.2, 1, "don't rebuild the static slices");
    assert!(host.apply_release_with_viewport(W as f32, H as f32));
    assert_eq!(host.editor_state.history.past.len(), 1);
    assert!(host.editor_state.undo());
    let initial = host.editor_state.selected_node().unwrap().base();
    assert_eq!((initial.x, initial.y), (Some(900.0), Some(900.0)));
}

#[test]
fn lifted_oversized_source_repaints_strips_without_double_applying_its_new_clip() {
    let _guard = crate::agent_indicator_test_support::read();
    let fillers = (0..920)
        .map(|i| {
            json!({
                "type":"rectangle","id":format!("filler-{i}"),"x":i,"y":0,
                "width":6,"height":6
            })
        })
        .collect::<Vec<_>>();
    let document = json!({"version":"1.0.0","children":[
        {"type":"frame","id":"parent","x":270,"y":100,"width":260,"height":5000,
         "layout":"none","clipContent":true,
         "fill":[{"type":"solid","color":"#343046"}],"children":[
            {"type":"frame","id":"moving","x":95,"y":48,"width":100,"height":4100,
             "layout":"none","children":[
                {"type":"rectangle","id":"overflow","x":4,"y":10,"width":92,"height":2200,
                 "stroke":{"align":"center","thickness":24,
                    "fill":[{"type":"solid","color":"#f2b43a"}]},
                 "fill":[{"type":"solid","color":"#f2b43a"}]}
             ]}
         ]},
        {"type":"frame","id":"filler","x":5000,"y":2000,"width":1000,"height":100,
         "layout":"none","children":fillers}
    ]});
    let mut state = EditorState::from_document(
        jian_ops_schema::load_str(&document.to_string())
            .unwrap()
            .value,
    );
    state.editor_ui.home.hide();
    state.editor_ui.reduced_motion = true;
    state.editor_ui.sidebar_open = false;
    state.chat.minimize();
    state.set_single_selection(NodeId::new("moving"));
    state.viewport.zoom = 1.0;
    state.viewport.pan_x = 0.25;
    let mut host = WidgetHostNative::new();
    assert!(host.replace_editor_state(state));
    host.refresh_layout_scene();
    let mut retained = NativeBackend::with_dpi(2.0);
    let mut live = NativeBackend::with_dpi(2.0);
    host.start_node_drag(380.0, 229.0);
    host.set_now_ms(1000);
    assert!(host.apply_cursor_move(398.0, 230.0));
    let _ = canvas_pixels(&mut host, &mut retained, true);
    let source = host.rigid_drag_raster.artwork.as_ref().unwrap();
    assert!(source.overflow && !source.source_clips_children);
    assert!(!source.own_paint);
    let counts = host.pan_cache_stats();
    host.set_now_ms(1017);
    assert!(host.apply_cursor_move(554.0, 29.0));
    let art = host.rigid_drag_raster.artwork.as_ref().unwrap();
    assert!(art.lifted && art.overflow && !art.source_clips_children);
    assert_eq!(host.editor_state.active_children()[0].id_str(), "moving");
    let cached = canvas_pixels(&mut host, &mut retained, true);
    let expected = canvas_pixels(&mut host, &mut live, false);
    if let Some(diff) = diff_report(&cached, &expected, 2.0) {
        panic!("lifted moving coverage differs: {diff}");
    }
    let after = host.pan_cache_stats();
    assert_eq!(after.1 - counts.1, 1);
    assert_eq!(after.2, counts.2);
}

#[test]
fn rounded_ancestor_clip_stays_on_the_live_painter() {
    let _guard = crate::agent_indicator_test_support::read();
    let mut host = WidgetHostNative::new();
    assert!(host.replace_editor_state(fixture(true)));
    host.refresh_layout_scene();
    let canvas = CanvasViewport::from_editor(&host.editor_state, &host.layout_scene);
    assert!(canvas.rigid_drag_plan().is_none());
}

#[test]
fn native_cross_root_drop_keeps_unaffected_resolved_roots_and_matches_a_full_rebuild() {
    let _guard = crate::agent_indicator_test_support::read();
    let doc = json!({"version":"1.0.0","children":[
        {"type":"frame","id":"moving","x":80,"y":180,"width":120,"height":100,"layout":"none",
         "fill":[{"type":"solid","color":"#e64c67"}],"children":[
           {"type":"rectangle","id":"moving-child","x":20,"y":18,"width":22,"height":55,
            "fill":[{"type":"solid","color":"#f0d687"}]}]},
        {"type":"frame","id":"target","x":340,"y":100,"width":360,"height":470,"layout":"none",
         "fill":[{"type":"solid","color":"#293746"}],"children":[]},
        {"type":"frame","id":"unaffected","x":720,"y":100,"width":180,"height":300,"layout":"none",
         "fill":[{"type":"solid","color":"#18a58c"}],"children":[
           {"type":"rectangle","id":"unaffected-child","x":10,"y":30,"width":42,"height":51,
            "fill":[{"type":"solid","color":"#4b9afd"}]}]}
    ]});
    let mut state =
        EditorState::from_document(jian_ops_schema::load_str(&doc.to_string()).unwrap().value);
    state.editor_ui.home.hide();
    state.editor_ui.sidebar_open = false;
    state.chat.minimize();
    state.viewport.zoom = 1.0;
    state.set_single_selection(NodeId::new("moving"));
    let mut host = WidgetHostNative::new();
    assert!(host.replace_editor_state(state));
    host.refresh_layout_scene();
    let untouched = host
        .layout_scene
        .active_page()
        .unwrap()
        .find("unaffected")
        .unwrap()
        .children
        .as_ptr();
    host.start_node_drag(120.0, 205.0);
    host.set_now_ms(1000);
    assert!(host.apply_cursor_move(500.0, 279.0));
    assert!(host.apply_release_with_viewport(W as f32, H as f32));
    let page = host.layout_scene.active_page().unwrap();
    assert_eq!(
        page.find("unaffected").unwrap().children.as_ptr(),
        untouched
    );
    assert_eq!(
        page.children
            .iter()
            .map(|n| n.id.as_str())
            .collect::<Vec<_>>(),
        ["target", "unaffected"]
    );
    assert_eq!(page.find("target").unwrap().children[0].id, "moving");
    assert!(!page.find("moving").unwrap().clip_content);
    let mut reference = WidgetHostNative::new();
    assert!(reference.replace_editor_state(host.editor_state.clone()));
    reference.set_now_ms(1000);
    reference.refresh_layout_scene();
    let mut a = NativeBackend::with_dpi(2.0);
    let mut b = NativeBackend::with_dpi(2.0);
    let actual = canvas_pixels(&mut host, &mut a, false);
    let expected = canvas_pixels(&mut reference, &mut b, false);
    assert!(diff_report(&actual, &expected, 2.0).is_none());
    assert_eq!(host.editor_state.history.past.len(), 1);
    assert!(host.editor_state.undo());
    assert_eq!(host.editor_state.active_children()[0].id_str(), "moving");
}
