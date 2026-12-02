//! Reproduce camera panning with a selection and moving an imported artboard.
//! A native-raster replay, optionally with accelerated macOS GL execution.
//! Neither mode includes a window compositor, vsync, or display scanout.
#[cfg(target_os = "macos")]
#[path = "selected_drag_gl.rs"]
mod selected_drag_gl;

use op_editor_core::{
    walkers::{find_node, find_parent_and_index},
    EditorState, NodeId, PenNodeExt,
};
use op_host_native::{NativeBackend, NativeFrameBackend, NativeFrameResources, WidgetHostNative};
use serde_json::{json, Value};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Instant;

pub fn replay(
    load: impl Fn(&Value) -> EditorState,
    settle_assets: impl Fn(&NativeFrameResources) -> usize,
    prime_overview: bool,
) {
    let path = std::env::var_os("OP_BROWSER_PAN_DOCUMENT").expect("saved .op path");
    let original: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let collapse_inspector = std::env::var_os("OP_REPLAY_COLLAPSE_INSPECTOR").is_some();
    let select_at_press = std::env::var_os("OP_REPLAY_SELECT_AT_PRESS").is_some();
    let selection_dwell = std::env::var("OP_REPLAY_SELECTION_DWELL_MS")
        .ok()
        .map(|s| s.parse::<u64>().expect("selection dwell in milliseconds"))
        .unwrap_or(0);
    assert!(
        !select_at_press || selection_dwell == 0,
        "an immediate selection cannot also have selection dwell"
    );
    let hover_dwell = std::env::var("OP_REPLAY_HOVER_DWELL_MS")
        .ok()
        .map(|s| s.parse::<u64>().expect("hover dwell in milliseconds"));
    let zoom = std::env::var("OP_SELECTED_DRAG_REPLAY_ZOOM")
        .ok()
        .map(|value| value.parse::<f32>().expect("valid replay zoom"))
        .unwrap_or(0.11);
    assert!(zoom.is_finite() && zoom > 0.0);
    let gpu_requested = std::env::var_os("OP_REPLAY_GL").is_some();
    #[cfg(target_os = "macos")]
    let mut gpu = gpu_requested.then(selected_drag_gl::GpuReplay::new);
    #[cfg(not(target_os = "macos"))]
    assert!(
        !gpu_requested,
        "accelerated replay currently requires macOS"
    );
    let screenshot_dir = std::env::var_os("OP_REPLAY_SCREENSHOTS").map(std::path::PathBuf::from);
    let (w, h, dpr) = (1800.0, 900.0, 2.0);
    let press = (712.0, 435.0);
    let offsets = [
        (0.0, 0.0),
        (32.0, 28.0),
        (113.0, 104.0),
        (313.0, 277.0),
        (348.0, 320.0),
        (298.0, 250.0),
        (144.0, 76.0),
        (-116.0, -210.0),
        (-210.0, -256.0),
        (-255.0, -303.0),
        (-219.0, -220.0),
        (-76.0, -122.0),
    ];
    for copies in [1, 3] {
        let mut document = original.clone();
        let roots = document["children"].as_array_mut().unwrap();
        assert_eq!(roots.len(), 1);
        let board = roots[0].clone();
        let id = NodeId::new(board["id"].as_str().unwrap());
        let width = board["width"].as_f64().unwrap();
        for index in 1..copies {
            let mut copy = board.clone();
            suffix(&mut copy, index);
            copy["x"] = json!((width + 56.0) * index as f64);
            copy["locked"] = json!(true);
            roots.push(copy);
        }
        for moving in [false, true] {
            let mut state = load(&document);
            state.editor_ui.home.hide();
            state.editor_ui.reduced_motion = true;
            state.editor_ui.property_panel_collapsed = collapse_inspector;
            state.chat.minimize();
            // Keep the pointer on the same authored point at every zoom.
            state.viewport.zoom = zoom;
            state.viewport.pan_x = press.0 - (press.0 - 650.0) * (zoom / 0.11);
            state.viewport.pan_y = press.1 - (press.1 + 270.0) * (zoom / 0.11);
            if !select_at_press {
                state.set_single_selection(id.clone());
            }
            let mut host = WidgetHostNative::new();
            assert!(host.replace_editor_state(state));
            let viewport = host.editor_state().viewport;
            let backend = NativeFrameResources::new(NativeBackend::with_dpi(dpr));
            let size = ((w * dpr) as i32, (h * dpr) as i32);
            let raster = || skia_safe::surfaces::raster_n32_premul(size).unwrap();
            #[cfg(target_os = "macos")]
            let mut surface = gpu
                .as_mut()
                .map_or_else(raster, |ctx| ctx.make_surface(size));
            #[cfg(not(target_os = "macos"))]
            let mut surface = raster();
            let mut paint = |host: &mut WidgetHostNative| {
                let canvas = surface.canvas();
                canvas.clear(skia_safe::Color::BLACK);
                let saved = canvas.save();
                canvas.scale((dpr, dpr));
                host.paint(
                    &mut NativeFrameBackend::from_surface(&backend, &mut surface),
                    w,
                    h,
                );
                surface.canvas().restore_to_count(saved);
                #[cfg(target_os = "macos")]
                if let Some(gpu) = gpu.as_mut() {
                    // Wait for executed rendering, not just enqueued draws.
                    gpu.context
                        .flush_and_submit_surface(&mut surface, skia_safe::gpu::SyncCpu::Yes);
                }
            };
            let mut installed = 0;
            if prime_overview {
                // Desktop normally opens the whole import fit-to-view. Feed
                // that view through real lazy decode before changing zoom,
                // so both gesture cases start with the same image working set.
                let camera = &mut host.editor_state_mut().viewport;
                camera.zoom = 0.11;
                camera.pan_x = 650.0;
                camera.pan_y = -270.0;
                for tick in 0..8 {
                    host.set_now_ms(500 + tick * 40);
                    paint(&mut host);
                    installed += settle_assets(&backend);
                }
                host.editor_state_mut().viewport = viewport;
            }
            for tick in 0..8 {
                host.set_now_ms(1000 + tick * 40);
                paint(&mut host);
                installed += settle_assets(&backend);
            }
            #[cfg(target_os = "macos")]
            let document_fonts = host.editor_state().browser_fonts.len();
            #[cfg(not(target_os = "macos"))]
            let document_fonts = 0;
            if select_at_press {
                host.editor_state_mut().set_single_selection(id.clone());
            }
            let canvas =
                op_editor_ui::widgets::host_canvas_geometry::canvas_rect(host.editor_state(), w, h);
            let point = (canvas.origin.x + press.0, canvas.origin.y + press.1);
            let mut pre_input_frames = Vec::new();
            let mut hover_target = None;
            // Allow an active Layers-panel selection to sit without moving
            // the pointer over the canvas. Record the cost of idle work too.
            for elapsed in (17..=selection_dwell).step_by(17) {
                host.set_now_ms(1280 + elapsed);
                let start = Instant::now();
                paint(&mut host);
                installed += settle_assets(&backend);
                pre_input_frames.push(start.elapsed().as_secs_f64() * 1000.0);
            }
            let mut gesture_at = 1500 + selection_dwell;
            if let Some(dwell) = hover_dwell.filter(|_| moving) {
                let hover_at = 1340 + selection_dwell;
                host.set_now_ms(hover_at);
                let _ = host.apply_cursor_move(point.0, point.1);
                hover_target = host.editor_state().editor_ui.canvas_hover_node.clone();
                for elapsed in (0..=dwell).step_by(17) {
                    host.set_now_ms(hover_at + elapsed);
                    let start = Instant::now();
                    paint(&mut host);
                    pre_input_frames.push(start.elapsed().as_secs_f64() * 1000.0);
                }
                host.set_now_ms(hover_at + dwell);
                gesture_at = hover_at + dwell + 17;
            }
            if !moving {
                host.set_space_pan(true);
            }
            let press_started = Instant::now();
            host.apply_press(point.0, point.1, w, h);
            let press_ms = press_started.elapsed().as_secs_f64() * 1000.0;
            if moving {
                assert!(
                    host.is_dragging_node(),
                    "fixture must grab the selected artboard"
                );
            } else {
                assert!(host.canvas_pan_captured());
            }
            // A press on an already selected frame can descend to a child.
            // Validate the node actually grabbed by the real hit test.
            let anchor = host.editor_state().selection.anchor.clone();
            let position = |host: &WidgetHostNative| {
                let base = find_node(host.editor_state().active_children(), &anchor)
                    .expect("grabbed layer is still present")
                    .base();
                (base.x, base.y)
            };
            let parent = |host: &WidgetHostNative| {
                find_parent_and_index(host.editor_state().active_children(), &anchor)
                    .expect("grabbed layer has an authored location")
                    .0
            };
            let original_position = position(&host);
            let original_parent = parent(&host);
            let before = host.pan_cache_stats();
            let prepared_before = host.moving_raster_preparation_stats();
            let mut frames = Vec::new();
            for (tick, (dx, dy)) in offsets.into_iter().cycle().skip(1).take(48).enumerate() {
                // End away from the starting point so the result proves translation.
                if tick == 47 {
                    break;
                }
                host.set_now_ms(gesture_at + tick as u64 * 17);
                let start = Instant::now();
                assert!(host.apply_cursor_move(point.0 + dx, point.1 + dy));
                let input = start.elapsed().as_secs_f64() * 1000.0;
                if !moving {
                    let camera = host.editor_state().viewport;
                    assert_eq!(
                        (camera.pan_x, camera.pan_y),
                        (viewport.pan_x + dx, viewport.pan_y + dy)
                    );
                }
                paint(&mut host);
                let frame = start.elapsed().as_secs_f64() * 1000.0;
                frames.push((frame, input, tick));
            }
            let after = host.pan_cache_stats();
            let held_parent = parent(&host);
            let release_started = Instant::now();
            assert!(host.apply_release_with_viewport(w, h));
            let release_ms = release_started.elapsed().as_secs_f64() * 1000.0;
            let released_parent = parent(&host);
            // Measure the first frame the user can see after the drop, not
            // just the input callback. Later samples include gesture-end
            // full-quality restoration and any transition work it schedules.
            let mut settled_frames = Vec::new();
            let mut settled_blits = Vec::new();
            // A Retina pan can restore a full 2D tile grid after the
            // interaction cooldown, so include the late frames, too.
            let tail = (!moving).then_some(1..=34).into_iter().flatten();
            for delta_ms in [17, 34, 51, 68, 85, 102, 260, 280]
                .into_iter()
                .chain(tail.map(|i| 280 + i * 17))
            {
                host.set_now_ms(gesture_at + 46 * 17 + delta_ms);
                let blits = host.pan_cache_stats().0;
                let start = Instant::now();
                paint(&mut host);
                settled_frames.push(start.elapsed().as_secs_f64() * 1000.0);
                settled_blits.push(host.pan_cache_stats().0 != blits);
            }
            if let Some(dir) = &screenshot_dir {
                std::fs::create_dir_all(dir).unwrap();
                let image = surface.image_snapshot();
                #[cfg(target_os = "macos")]
                let context = gpu.as_mut().map(|gpu| &mut gpu.context);
                #[cfg(not(target_os = "macos"))]
                let context = None;
                let png = image
                    .encode(context, skia_safe::EncodedImageFormat::PNG, 100)
                    .expect("encode settled replay");
                let action = if moving { "move" } else { "pan" };
                std::fs::write(
                    dir.join(format!("{copies}-boards-{zoom}-{action}.png")),
                    png.as_bytes(),
                )
                .unwrap();
            }
            let layout = layout_fingerprint(&mut host);
            if moving {
                assert_eq!(host.editor_state().viewport, viewport);
                assert_ne!(position(&host), original_position);
                assert!(host.editor_state_mut().undo());
                assert_eq!(position(&host), original_position);
                assert_eq!(parent(&host), original_parent);
            } else {
                assert_eq!(host.editor_state().selection.anchor, id);
                assert_eq!(position(&host), original_position);
            }
            let first_ms = frames[0].0;
            let first_input_ms = frames[0].1;
            frames.sort_by(|a, b| a.0.total_cmp(&b.0));
            let count = frames.len();
            let p95 = (count * 95).div_ceil(100) - 1;
            let inputs = frames.iter().map(|sample| sample.1).collect::<Vec<_>>();
            let mut inputs = inputs;
            inputs.sort_by(f64::total_cmp);
            eprintln!(
                "{}",
                json!({
                    "mode": if moving {"selected-element-move"} else {"selected-camera-pan"},
                    "backend": if gpu_requested {"ganesh-gl-sync"} else {"native-cpu-raster"},
                    "rasterInstallsBeforePress": installed, "documentFonts": document_fonts,
                    "boards": copies, "zoom": zoom, "frames": count,
                    "anchor": anchor.as_str(), "inspectorCollapsed": collapse_inspector,
                    "selectedImmediatelyBeforePress": select_at_press,
                    "selectionDwellMs": selection_dwell,
                    "pressMs": press_ms, "firstMs": first_ms, "firstInputMs": first_input_ms, "releaseMs": release_ms,
                    "hoverTarget": hover_target.as_ref().map(NodeId::as_str),
                    "preInputFramesMs": pre_input_frames,
                    "preparedBeforePress": prepared_before.0,
                    "preparedReused": host.moving_raster_preparation_stats().1 - prepared_before.1,
                    "releaseToPaintMs": release_ms + settled_frames[0],
                    "postReleasePaintMs": settled_frames,
                    "postReleaseBlit": settled_blits,
                    "parentBefore": original_parent.as_ref().map(NodeId::as_str),
                    "parentAtRelease": held_parent.as_ref().map(NodeId::as_str),
                    "parentAfter": released_parent.as_ref().map(NodeId::as_str),
                    "settledLayout": layout,
                    "worstFrames": &frames[count - 3..],
                    "inputP95Ms": inputs[p95],
                    "p50Ms": frames[count / 2].0, "p95Ms": frames[p95].0,
                    "maxMs": frames[count - 1].0, "over16Ms": frames.iter().filter(|f| f.0 > 16.67).count(),
                    "cacheBlits": after.0 - before.0, "stripCopies": after.1 - before.1,
                    "cacheBuilds": after.2 - before.2,
                })
            );
        }
    }
}

fn layout_fingerprint(host: &mut WidgetHostNative) -> (usize, String) {
    use op_editor_ui::layout_scene::SceneNode;
    fn visit(nodes: &[SceneNode], hasher: &mut DefaultHasher, count: &mut usize) {
        nodes.len().hash(hasher);
        for node in nodes {
            *count += 1;
            node.id.hash(hasher);
            node.clip_content.hash(hasher);
            for v in [node.bounds.origin, node.bounds.size] {
                v.x.to_bits().hash(hasher);
                v.y.to_bits().hash(hasher);
            }
            visit(&node.children, hasher, count);
        }
    }
    let mut hasher = DefaultHasher::new();
    let mut count = 0;
    if let Some(page) = host.layout_scene().active_page() {
        visit(&page.children, &mut hasher, &mut count);
    }
    (count, format!("{:016x}", hasher.finish()))
}

fn suffix(node: &mut Value, index: usize) {
    if let Some(id) = node["id"].as_str() {
        node["id"] = json!(format!("{id}-copy-{index}"));
    }
    if let Some(children) = node["children"].as_array_mut() {
        for child in children {
            suffix(child, index);
        }
    }
}
