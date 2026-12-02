//! Repeatable native host pan workload using a real saved Browser import.
//! CPU Skia timings include editor chrome and input, not OS/GPU scheduling.
#![cfg(feature = "gl-host")]

use std::time::Instant;

use op_host_native::{NativeBackend, NativeFrameBackend, WidgetHostNative};
use serde_json::{json, Value};

#[test]
#[ignore = "requires OP_BROWSER_PAN_DOCUMENT pointing to a saved website import"]
fn replay_pan_with_one_and_three_imported_boards() {
    let path = std::env::var_os("OP_BROWSER_PAN_DOCUMENT").expect("saved .op path");
    let original: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let dpr = 2.0;
    for copies in [1, 3] {
        let mut document = original.clone();
        let source = document["children"].as_array_mut().unwrap();
        assert_eq!(source.len(), 1, "supply a single imported board");
        let board = source[0].clone();
        let width = board["width"].as_f64().unwrap();
        for copy in 1..copies {
            let mut node = board.clone();
            suffix_ids(&mut node, copy);
            node["x"] = json!((width + 56.0) * copy as f64);
            source.push(node);
        }
        let loaded = jian_ops_schema::load_str(&document.to_string()).unwrap();
        let mut host = WidgetHostNative::new();
        // This measures the open editor, not the missing-font migration
        // modal that install_open_document can show on a headless host.
        let mut state = op_editor_core::EditorState::from_document(loaded.value);
        state.editor_ui.home.hide();
        state.editor_ui.reduced_motion = true;
        state.chat.minimize();
        state.viewport.zoom = 0.31;
        state.viewport.pan_x = 115.0;
        state.viewport.pan_y = -360.0;
        assert!(host.replace_editor_state(state));
        let w = 1440.0;
        let h = 960.0;
        let mut backend = NativeBackend::with_dpi(dpr);
        let mut surface =
            skia_safe::surfaces::raster_n32_premul(((w * dpr) as i32, (h * dpr) as i32)).unwrap();
        let mut paint = |host: &mut WidgetHostNative| {
            let canvas = surface.canvas();
            let saved = canvas.save();
            canvas.scale((dpr, dpr));
            host.paint(&mut NativeFrameBackend::new(&mut backend, canvas), w, h);
            canvas.restore_to_count(saved);
        };
        for tick in 0..6 {
            host.set_now_ms(1000 + tick * 40);
            paint(&mut host);
        }
        let starting_pan = host.editor_state().viewport.pan_y;
        let before = host.pan_cache_stats();
        let mut frames = Vec::new();
        for tick in 0..120 {
            host.set_now_ms(1500 + tick * 17);
            let start = Instant::now();
            assert!(host.apply_pan_gesture(730.0, 510.0, 0.5, -15.0, w, h));
            assert_eq!(
                host.editor_state().viewport.pan_y,
                starting_pan - (tick + 1) as f32 * 15.0
            );
            let input_ms = start.elapsed().as_secs_f64() * 1000.0;
            paint(&mut host);
            let frame_ms = start.elapsed().as_secs_f64() * 1000.0;
            frames.push((input_ms, frame_ms));
        }
        let after = host.pan_cache_stats();
        let slowest = frames
            .iter()
            .enumerate()
            .max_by(|(_, left), (_, right)| left.1.total_cmp(&right.1))
            .unwrap();
        let describe = |values: &mut [f64]| {
            values.sort_by(f64::total_cmp);
            json!({"p50":values[values.len() / 2], "p95":values[values.len() * 95 / 100 - 1], "max":values.last()})
        };
        eprintln!(
            "{}",
            json!({"boards":copies,"frames":frames.len(),"inputMs":describe(&mut frames.iter().map(|p|p.0).collect::<Vec<_>>()), "frameMs":describe(&mut frames.iter().map(|p|p.1).collect::<Vec<_>>()), "firstFrameMs":frames[0].1,"worstTick":slowest.0,"cacheBlits":after.0-before.0, "stripScrolls":after.1-before.1,"cacheBuilds":after.2-before.2})
        );
    }
}

fn suffix_ids(node: &mut Value, copy: usize) {
    if let Some(id) = node["id"].as_str() {
        node["id"] = json!(format!("{id}-copy-{copy}"));
    }
    if let Some(children) = node["children"].as_array_mut() {
        for child in children {
            suffix_ids(child, copy);
        }
    }
}

/// Unlike the small wheel increments above, this drives the captured
/// pointer path at the zoom and window size of the reported desktop hitch.
#[test]
#[ignore = "requires OP_BROWSER_PAN_DOCUMENT pointing to a saved website import"]
fn replay_fast_captured_drag_at_overview_zoom() {
    use op_editor_core::agent_indicators;

    let path = std::env::var_os("OP_BROWSER_PAN_DOCUMENT").expect("saved .op path");
    let original: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let (w, h, dpr) = (1800.0, 900.0, 2.0);
    let gesture = [
        (0.0, 0.0),
        (30.0, 26.0),
        (112.0, 105.0),
        (310.0, 276.0),
        (348.0, 320.0),
        (298.0, 250.0),
        (144.0, 76.0),
        (-116.0, -210.0),
        (-210.0, -256.0),
        (-255.0, -303.0),
        (-219.0, -220.0),
        (-76.0, -122.0),
    ];
    for (copies, planning) in [(1, false), (3, false), (1, true), (3, true)] {
        agent_indicators::clear();
        let mut document = original.clone();
        let roots = document["children"].as_array_mut().unwrap();
        assert_eq!(roots.len(), 1, "supply a single imported board");
        let board = roots[0].clone();
        let width = board["width"].as_f64().unwrap();
        for copy in 1..copies {
            let mut node = board.clone();
            suffix_ids(&mut node, copy);
            node["x"] = json!((width + 56.0) * copy as f64);
            roots.push(node);
        }
        let loaded = jian_ops_schema::load_str(&document.to_string()).unwrap();
        let mut state = op_editor_core::EditorState::from_document(loaded.value);
        state.editor_ui.home.hide();
        state.editor_ui.reduced_motion = true;
        state.viewport.zoom = 0.11;
        state.viewport.pan_x = 650.0;
        state.viewport.pan_y = -270.0;
        let mut host = WidgetHostNative::new();
        assert!(host.replace_editor_state(state));
        let mut backend = NativeBackend::with_dpi(dpr);
        let mut surface =
            skia_safe::surfaces::raster_n32_premul(((w * dpr) as i32, (h * dpr) as i32)).unwrap();
        let mut paint = |host: &mut WidgetHostNative| {
            let canvas = surface.canvas();
            let saved = canvas.save();
            canvas.scale((dpr, dpr));
            host.paint(&mut NativeFrameBackend::new(&mut backend, canvas), w, h);
            canvas.restore_to_count(saved);
        };
        for tick in 0..9 {
            host.set_now_ms(1000 + tick * 40);
            paint(&mut host);
        }
        let epoch = planning.then(|| {
            let epoch = agent_indicators::begin();
            agent_indicators::confirm_cursor_agent(epoch, "#3b82f6", "Agent");
            epoch
        });
        let start_camera = host.editor_state().viewport;
        assert!(host.apply_pan_press(1100.0, 440.0));
        let mut rows = Vec::new();
        for (tick, (dx, dy)) in gesture.into_iter().cycle().skip(1).take(96).enumerate() {
            host.set_now_ms(1500 + tick as u64 * 17);
            let before = host.pan_cache_stats();
            let start = Instant::now();
            assert!(host.apply_cursor_move(1100.0 + dx, 440.0 + dy));
            let input = start.elapsed().as_secs_f64() * 1000.0;
            let camera = host.editor_state().viewport;
            assert_eq!(camera.pan_x, start_camera.pan_x + dx);
            assert_eq!(camera.pan_y, start_camera.pan_y + dy);
            assert_eq!(camera.zoom, start_camera.zoom);
            paint(&mut host);
            let elapsed = start.elapsed().as_secs_f64() * 1000.0;
            let after = host.pan_cache_stats();
            rows.push((
                elapsed,
                input,
                after.0 - before.0,
                after.1 - before.1,
                after.2 - before.2,
                tick,
            ));
        }
        assert!(host.apply_release_with_viewport(w, h));
        if let Some(epoch) = epoch {
            agent_indicators::end_if_epoch(epoch);
        }
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        eprintln!(
            "{}",
            json!({
                "boards": copies, "planning": planning, "zoom": 0.11, "frames": rows.len(),
                "frameMs": {"p50": rows[47].0, "p95": rows[90].0, "p99": rows[94].0, "max": rows[95].0},
                "over16ms": rows.iter().filter(|r| r.0 > 16.67).count(),
                "over33ms": rows.iter().filter(|r| r.0 > 33.33).count(),
                "worst": &rows[rows.len()-5..],
                "cacheBlits": rows.iter().map(|r| r.2).sum::<u64>(),
                "stripScrolls": rows.iter().map(|r| r.3).sum::<u64>(),
                "cacheBuilds": rows.iter().map(|r| r.4).sum::<u64>(),
            })
        );
    }
}
