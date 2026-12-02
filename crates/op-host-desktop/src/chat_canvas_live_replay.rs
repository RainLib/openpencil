//! Opt-in real-provider replay of the same native chat entry point used by the window.
use crate::{chat_session, design_session};
use op_editor_core::{AgentProvider, ModelEntry, PenNodeExt};
use op_host_native::WidgetHostNative;
use std::{
    fs,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

#[test]
#[ignore = "requires an explicit scratch output directory and a connected Codex CLI"]
fn editable_page_through_native_chat() {
    let out = PathBuf::from(
        std::env::var_os("OPENPENCIL_CANVAS_REPLAY_DIR").expect("scratch replay directory"),
    );
    let prompt = fs::read_to_string(out.join("prompt.txt")).unwrap();
    let model = std::env::var("OPENPENCIL_REPLAY_MODEL").unwrap_or_else(|_| "gpt-6.2-sol".into());
    let mut host = WidgetHostNative::new();
    let state = host.editor_state_mut();
    state.doc.children.clear();
    state.editor_ui.workspace.visible = false;
    state.editor_ui.home.visible = false;
    state.chat.available_models = vec![ModelEntry::new(AgentProvider::CodexCli, &model, &model)];
    state.select_chat_model(0);
    state.chat.agent_team_size = 1;
    state.chat.set_input_text(prompt.trim());
    assert!(state.chat.begin_send());
    const W: f32 = 1579.0;
    const H: f32 = 1130.0;
    let mut backend = op_host_native::NativeBackend::with_dpi(1.0);
    let mut surface = skia_safe::surfaces::raster_n32_premul((W as i32, H as i32)).unwrap();
    let mut paint = |host: &mut WidgetHostNative, screenshot: Option<&str>| {
        let until = Instant::now();
        host.set_now_ms(super::canvas::now_millis());
        host.paint(
            &mut op_host_native::NativeFrameBackend::new(&mut backend, surface.canvas()),
            W,
            H,
        );
        let duration = until.elapsed();
        if let Some(name) = screenshot {
            let image = surface
                .image_snapshot()
                .encode(None, skia_safe::EncodedImageFormat::PNG, 100)
                .unwrap();
            fs::write(out.join(name), image.as_bytes()).unwrap();
        }
        duration.as_micros()
    };
    paint(&mut host, None);
    let start = Instant::now();
    let (mut chat, mut design) = (None, None);
    assert!(chat_session::launch_if_pending(
        &mut host,
        &mut chat,
        &mut design
    ));
    assert!(
        design
            .as_ref()
            .is_some_and(|s| s.canvas_document_epoch().is_some()),
        "canvas route"
    );
    let mut timeline = Vec::new();
    let mut last = 0;
    let launch_us = start.elapsed().as_micros();
    let mut paints = Vec::new();
    let mut pumps = Vec::new();
    let mut last_paint = Instant::now();
    let mut manual_camera = None;
    while design.is_some() || chat.is_some() {
        assert!(
            start.elapsed() < Duration::from_secs(300),
            "provider timeout"
        );
        let event_start = Instant::now();
        design_session::pump_commands(&mut host, &mut design, W, H);
        design_session::pump_progress(&mut host, &mut design, None);
        chat_session::pump(&mut host, &mut chat, None, None, (W, H));
        pumps.push(event_start.elapsed().as_micros());
        fn count(nodes: &[jian_ops_schema::node::PenNode]) -> usize {
            nodes
                .iter()
                .map(|n| 1 + n.children().map_or(0, |kids| count(kids)))
                .sum()
        }
        let n = count(host.editor_state().active_children());
        let changed = n != last;
        if let Some(expected) = manual_camera {
            assert_eq!(
                host.editor_state().viewport,
                expected,
                "writer moved the user's camera"
            );
        } else if start.elapsed() > Duration::from_millis(380) {
            let before = host.editor_state().viewport;
            host.apply_pinch_gesture(W * 0.49, H * 0.40, -16.0, W, H);
            let after = host.editor_state().viewport;
            assert_ne!(
                before, after,
                "manual canvas input while the provider is running"
            );
            manual_camera = Some(after);
            paint(&mut host, Some("planning.png"));
        }
        if n != last {
            timeline.push(serde_json::json!({"elapsedMs":start.elapsed().as_millis(), "nodes":n}));
            last = n;
        }
        if changed || last_paint.elapsed() >= Duration::from_millis(120) {
            let shot = if changed && timeline.len() == 2 {
                Some("drawing.png")
            } else {
                None
            };
            paints.push(paint(&mut host, shot));
            last_paint = Instant::now();
        }
        thread::sleep(Duration::from_millis(8));
    }
    let state = host.editor_state_mut();
    let message = state
        .chat
        .messages
        .last()
        .map(|m| m.content.as_str())
        .unwrap_or("");
    fn stats(times: &mut [u128]) -> serde_json::Value {
        times.sort_unstable();
        serde_json::json!({"samples":times.len(),"p50Us":times[times.len()/2],
            "p95Us":times[(times.len()-1)*95/100],"maxUs":times.last()})
    }
    let evidence = serde_json::json!({"model":model,"completedMs":start.elapsed().as_millis(),"writes":timeline,"result":message,
        "nativeLaunchUs":launch_us,"eventPump":stats(&mut pumps),"rasterPaint":stats(&mut paints),"manualCameraPreserved":manual_camera.is_some()});
    fs::write(
        out.join("timeline.json"),
        serde_json::to_vec_pretty(&evidence).unwrap(),
    )
    .unwrap();
    let scene = op_pen_loader::editor_state_to_active_page_export_layout_scene(state);
    let png =
        op_host_services::export::render_file_page_png(state, scene.active_page().unwrap(), 1.0)
            .unwrap();
    fs::write(out.join("Field-Notes.png"), png).unwrap();
    let doc = serde_json::to_value(&state.doc).unwrap();
    fs::write(
        out.join("Field-Notes.op"),
        serde_json::to_vec_pretty(&doc).unwrap(),
    )
    .unwrap();
    assert_eq!(state.active_children().len(), 1, "{evidence}");
    let page = serde_json::to_value(&state.active_children()[0]).unwrap();
    assert_eq!(page["name"], "Field Notes");
    assert_eq!(page["width"].as_f64(), Some(960.0));
    assert_eq!(page["height"].as_f64(), Some(720.0));
    fn content(n: &serde_json::Value, label: &str) -> bool {
        n["content"].as_str() == Some(label)
            || n["children"]
                .as_array()
                .is_some_and(|c| c.iter().any(|n| content(n, label)))
    }
    for label in [
        "Field Notes",
        "Alpine",
        "Coast",
        "Forest",
        "Explore the collection",
    ] {
        assert!(content(&page, label), "missing editable {label}");
    }
    assert!(timeline.len() >= 2);
    assert!(state.undo());
    assert!(state.redo());
    assert_eq!(serde_json::to_value(&state.doc).unwrap(), doc);
}

#[path = "canvas_note_live_replay.rs"]
mod canvas_note_live_replay;
