//! Opt-in replay with a real provider. Drive native pointer/keyboard entry points
//! and capture the unmodified Skia composition in a private scratch directory.

use crate::{chat_session, design_session};
use op_editor_core::canvas_write_activity::CursorMode;
use op_editor_core::{AgentProvider, EditorState, Locale, ModelEntry, NodeId, PenNodeExt};
use op_editor_ui::widgets::{host_canvas_geometry as geometry, AIChatPlaceholder};
use op_editor_ui::{Point2D, Rect};
use op_host_native::{
    backend::{NativeBackend, NativeFrameBackend},
    WidgetHostNative,
};
use serde_json::json;
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

const W: f32 = 1579.;
const H: f32 = 1130.;
const FOLLOWUP: &str = "Keep the daily usage column.";

fn layer<'a>(state: &'a EditorState, id: &str) -> &'a jian_ops_schema::node::PenNode {
    op_editor_core::walkers::find_node(state.active_children(), &NodeId::new(id))
        .unwrap_or_else(|| panic!("missing canvas layer {id}"))
}

fn descendant_count(node: &jian_ops_schema::node::PenNode) -> usize {
    node.children().map_or(0, |children| {
        children
            .iter()
            .map(|child| 1 + descendant_count(child))
            .sum()
    })
}

fn paint(host: &mut WidgetHostNative, name: &Path) {
    let mut backend = NativeBackend::with_dpi(1.);
    let mut surface = skia_safe::surfaces::raster_n32_premul((W as i32, H as i32)).unwrap();
    host.paint(
        &mut NativeFrameBackend::new(&mut backend, surface.canvas()),
        W,
        H,
    );
    let png = surface
        .image_snapshot()
        .encode(None, skia_safe::EncodedImageFormat::PNG, 100)
        .unwrap();
    fs::write(name, png.as_bytes()).unwrap();
}

fn camera(host: &mut WidgetHostNative, zoom: f32, desired_top_left: Point2D) {
    let state = host.editor_state_mut();
    let origin = geometry::canvas_rect(state, W, H).origin;
    state.viewport.zoom = zoom;
    let pan = desired_top_left - origin - Point2D::new(3828., 893.) * zoom;
    state.viewport.pan_x = pan.x;
    state.viewport.pan_y = pan.y;
    host.mark_editor_state_dirty();
}

fn click(host: &mut WidgetHostNative, point: Point2D) {
    assert!(
        host.apply_press(point.x, point.y, W, H),
        "pointer at {point:?}"
    );
    let _ = host.apply_release_with_viewport(W, H);
}

fn button(host: &mut WidgetHostNative, label: &str) -> Rect {
    let tree = host.accessibility_tree_update(W, H);
    let (_, node) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.role() == accesskit::Role::Button && node.label() == Some(label))
        .unwrap_or_else(|| panic!("missing native button {label:?}"));
    let r = node.bounds().expect("actionable bounds");
    Rect::xywh(
        r.x0 as f32,
        r.y0 as f32,
        (r.x1 - r.x0) as f32,
        (r.y1 - r.y0) as f32,
    )
}

fn click_button(host: &mut WidgetHostNative, label: &str) {
    let r = button(host, label);
    click(host, r.origin + r.size * 0.5);
}

#[path = "canvas_note_motion_capture.rs"]
mod motion_capture;
use motion_capture::MotionFrames;

#[test]
#[ignore = "requires a connected Codex CLI and a scratch directory containing utility-note.pen"]
fn canvas_note_pointer_to_real_chat_and_cancel() {
    let folder =
        std::env::var_os("OPENPENCIL_NOTE_REPLAY_DIR").expect("explicit scratch destination");
    let out = Path::new(&folder);
    let model = std::env::var("OPENPENCIL_REPLAY_MODEL").unwrap_or_else(|_| "gpt-6.2-sol".into());
    let source = std::env::var("OPENPENCIL_NOTE_REPLAY_SOURCE")
        .unwrap_or_else(|_| "utility-note.pen".into());
    let raw = fs::read_to_string(out.join(&source)).unwrap();
    let parsed = op_pen_loader::load_canonical(&raw).unwrap().value;
    let mut state = EditorState::from_document(parsed);
    state.editor_ui.home.hide();
    state.editor_ui.workspace.enter_professional();
    state.editor_ui.set_host_locale_override(Some(Locale::EnUs));
    state.editor_ui.sidebar_open = false;
    state.editor_ui.file_name_display = Some(source);
    let provider = AgentProvider::CodexCli;
    state.chat.discovered_models = vec![ModelEntry::new(provider, &model, &model)];
    state.editor_ui.agent_settings.connected[provider.index()] = true;
    state.editor_ui.agent_settings.provider_connection[provider.index()].phase =
        op_editor_core::agent_settings::ProviderConnectPhase::Connected;
    state.rebuild_chat_models();
    state.select_chat_model(0);
    state.chat.agent_team_size = 1;
    // A real draft, left in its own tab for the switch-away/back check.
    state.chat.title = "Usage review".into();
    state.chat.set_input_text("Compare weekly consumption.");
    state.chat.new_tab();
    state.chat.title = "Utility dashboard".into();
    let note_id = state
        .active_children()
        .iter()
        .find(|n| op_editor_core::canvas_note::body(n).is_some())
        .unwrap()
        .base()
        .id
        .clone();
    let target_id = state
        .active_children()
        .iter()
        .find(|n| n.base().name.as_deref() == Some("dashboard-utility"))
        .unwrap()
        .base()
        .id
        .clone();
    let original_note = layer(&state, &note_id).clone();
    let original_target = layer(&state, &target_id).clone();
    let mut host = WidgetHostNative::new();
    assert!(host.replace_editor_state(state));
    camera(&mut host, 1.45, Point2D::new(307., 226.));
    click(&mut host, Point2D::new(575., 390.));
    assert_eq!(
        host.editor_state().selection.anchor.as_str(),
        note_id.as_str()
    );
    host.set_now_ms(500);
    paint(&mut host, &out.join("01-note-145.png"));
    let large = button(&mut host, "Send to Agent");
    let overview = if note_id == "yepMW" {
        Point2D::new(1095., 96.)
    } else {
        Point2D::new(652., 270.)
    };
    camera(&mut host, 0.23, overview);
    paint(&mut host, &out.join("02-note-023.png"));
    let small = button(&mut host, "Send to Agent");
    assert_eq!(large.size, small.size);
    click_button(&mut host, "Send to Agent");
    let staged = host
        .editor_state()
        .chat
        .clone()
        .take_pending_turn()
        .expect("note submitted");
    let target = staged.layer_targets.as_ref().unwrap();
    assert_eq!(target, &[NodeId::new(&target_id)]);
    assert!(staged.prompt.contains("showing current usage"));
    assert_eq!(
        staged.context.canvas_note_id.as_deref(),
        Some(note_id.as_str())
    );
    assert_eq!(
        host.editor_state().selection.anchor.as_str(),
        note_id.as_str()
    );
    let (mut chat, mut design) = (None, None);
    assert!(chat_session::launch_if_pending(
        &mut host,
        &mut chat,
        &mut design
    ));
    assert!(
        chat.is_some() || design.is_some(),
        "connected provider worker"
    );
    let started = Instant::now();
    let mut motion = MotionFrames::requested(out);
    let binding = Some(host.editor_state().chat.active_index());
    let mut observed_activity = false;
    let mut inspection = None;
    let mut inspection_at = None;
    while started.elapsed() < Duration::from_secs(50) {
        host.set_now_ms(505 + started.elapsed().as_millis() as u64);
        design_session::pump_commands(&mut host, &mut design, W, H);
        design_session::pump_progress(&mut host, &mut design, binding);
        chat_session::pump(&mut host, &mut chat, binding, None, (W, H));
        observed_activity = host.editor_state().chat.messages.last().is_some_and(|m| {
            !m.activities.is_empty() || !m.content.is_empty() || !m.tool_calls.is_empty()
        });
        inspection = host
            .editor_state()
            .canvas_write_activity()
            .and_then(|a| a.cursor(host.now_ms()))
            .filter(|cursor| cursor.mode == CursorMode::Inspect)
            .map(|cursor| {
                (
                    cursor.target.clone(),
                    cursor.name.clone(),
                    cursor.color.clone(),
                )
            });
        if inspection.is_some() {
            inspection_at.get_or_insert_with(|| started.elapsed());
        }
        if let Some(frames) = &mut motion {
            frames.capture("inspect", started, &mut host);
        }
        if inspection_at.is_some_and(|at| {
            motion.is_none() || started.elapsed().saturating_sub(at) >= Duration::from_millis(1400)
        }) || (chat.is_none() && design.is_none())
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(14));
    }
    assert!(
        host.editor_state().chat.has_streaming_turn(),
        "provider ended before rehearsal"
    );
    let (inspected, name, color) = inspection.expect("actual inspection checkpoint");
    assert_eq!(inspected, target_id);
    let assistant = host.editor_state().chat.messages.last().unwrap();
    assert_eq!(assistant.agent_name.as_ref(), Some(&name));
    assert_eq!(assistant.agent_color.as_ref(), Some(&color));
    paint(&mut host, &out.join("03-live.png"));
    let state = host.editor_state();
    let panel = AIChatPlaceholder::from_editor(state);
    let Some(geometry::PinnedChat::EditorComposer(dock)) = geometry::pinned_chat(state, W, H)
    else {
        panic!("expected floating canvas composer")
    };
    let draft = panel.input_text_rect(dock.rect(&panel));
    click(&mut host, draft.origin + draft.size * 0.5);
    assert!(host.apply_input_paste(FOLLOWUP));
    assert_eq!(host.editor_state().chat.input.text(), FOLLOWUP);
    let running_title = host.editor_state().chat.title.clone();
    click_button(&mut host, "Usage review");
    assert_eq!(
        host.editor_state().chat.input.text(),
        "Compare weekly consumption."
    );
    assert!(host.editor_state().chat.tabs()[binding.unwrap()].has_streaming_turn());
    paint(&mut host, &out.join("04-other-draft.png"));
    click_button(&mut host, &running_title);
    assert_eq!(host.editor_state().chat.input.text(), FOLLOWUP);
    assert_eq!(
        host.editor_state()
            .chat
            .selected_model_entry()
            .unwrap()
            .value,
        model
    );
    paint(&mut host, &out.join("05-live-followup.png"));
    // The CLI modification route applies validated edits at the end of its response.
    // Poll beyond its initial local progress step so the evidence distinguishes a
    // provider-applied change from launching or cancelling a live worker.
    let mut first_edit_ms = None;
    let mut committed_target = None;
    while (chat.is_some()
        || design.is_some()
        || (motion.is_some()
            && first_edit_ms.is_some_and(|at| started.elapsed().as_millis() < at + 1750)))
        && started.elapsed() < Duration::from_secs(180)
    {
        host.set_now_ms(505 + started.elapsed().as_millis() as u64);
        design_session::pump_commands(&mut host, &mut design, W, H);
        design_session::pump_progress(&mut host, &mut design, binding);
        chat_session::pump(&mut host, &mut chat, binding, None, (W, H));
        if first_edit_ms.is_none() && layer(host.editor_state(), &target_id) != &original_target {
            first_edit_ms = Some(started.elapsed().as_millis());
            let cursor = host
                .editor_state()
                .canvas_write_activity()
                .and_then(|a| a.cursor(host.now_ms()))
                .expect("committed modification cursor");
            assert_eq!(cursor.mode, CursorMode::Write);
            assert_eq!(cursor.name, name);
            let _ = layer(host.editor_state(), &cursor.target);
            committed_target = Some(cursor.target.clone());
            if let Some(frames) = &mut motion {
                frames.capture("write", started, &mut host);
            }
            paint(&mut host, &out.join("06-target-edit.png"));
        }
        if let (Some(frames), Some(at)) = (&mut motion, first_edit_ms) {
            frames.capture("write", started, &mut host);
            if started.elapsed().as_millis() >= at + 280 && !out.join("06-placement.png").exists() {
                paint(&mut host, &out.join("06-placement.png"));
            }
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    if let Some(ms) = first_edit_ms.filter(|_| motion.is_none()) {
        let settled = Duration::from_millis(ms as u64 + 280);
        if let Some(remaining) = settled.checked_sub(started.elapsed()) {
            std::thread::sleep(remaining);
        }
        host.set_now_ms(505 + started.elapsed().as_millis() as u64);
        paint(&mut host, &out.join("06-placement.png"));
    }
    if let Some(frames) = motion {
        frames.save();
    }
    let stopped = host.editor_state().chat.has_streaming_turn();
    if stopped {
        click_button(&mut host, "Stop generating");
        assert!(chat_session::drain_stop_request(
            &mut host,
            &mut chat,
            &mut design,
            binding
        ));
    }
    let target_now = layer(host.editor_state(), &target_id);
    let changed = target_now != &original_target;
    let final_descendants = descendant_count(target_now);
    assert!(
        layer(host.editor_state(), &note_id) == &original_note,
        "source note changed"
    );
    if !stopped {
        assert!(
            changed,
            "provider finished without editing the named frame: {:?}",
            host.editor_state().chat.messages.last().map(|m| m
                .content
                .lines()
                .last()
                .unwrap_or(""))
        );
    }
    assert!(chat.is_none() && design.is_none());
    assert_eq!(host.editor_state().chat.input.text(), FOLLOWUP);
    assert!(!host.editor_state().chat.has_streaming_turn());
    let terminal_shot = if stopped {
        "06-stopped.png"
    } else {
        "06-completed.png"
    };
    paint(&mut host, &out.join(terminal_shot));
    let report = json!({
        "render":"WidgetHostNative / Skia raster", "viewport":[W,H],
        "zoom":[1.45,0.23], "sendBadgeLogical":[small.size.x,small.size.y],
        "inspectionLayer":inspected,"agentName":name,"agentColor":color,"committedCursorLayer":committed_target,
        "sourceNote":note_id,"editableTarget":target.iter().map(NodeId::as_str).collect::<Vec<_>>(),
        "sent":staged.prompt,"provider":model,"workerStarted":true,"activityOrTextObserved":observed_activity,
        "retainedOtherDraft":"Compare weekly consumption.", "retainedFollowup":FOLLOWUP,
        "stopped":stopped,"targetEditedBeforeStopOrCompletion":first_edit_ms.is_some(),
        "firstEditMs":first_edit_ms,"targetChangedInSavedDocument":changed,
        "targetDescendantsBefore":descendant_count(&original_target),"targetDescendantsAfter":final_descendants,
        "sourceNotePreserved":true,"terminalScreenshot":terminal_shot,"elapsedMs":started.elapsed().as_millis()
    });
    fs::write(
        out.join("state.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
    fs::write(
        out.join("document-after.op"),
        serde_json::to_vec_pretty(&host.editor_state().doc).unwrap(),
    )
    .unwrap();
}
