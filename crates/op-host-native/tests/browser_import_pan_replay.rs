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
