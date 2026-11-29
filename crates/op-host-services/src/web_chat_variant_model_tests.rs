use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use op_editor_core::agent_team::{StopMemberRequest, TeamEvent, TeamKind, TeamOutcome, TeamUpdate};
use op_editor_core::variant_wire::VariantEventWire;
use op_editor_core::{EditorState, Locale};
use serde_json::{json, Value};

use super::connection::serve_one_in_mode;
use super::{handle_web_canvas_request, ServeMode, SseHub, WebCanvasState};
use crate::web_chat_standard::{parse_standard_turn_body, stream_standard_turn};

#[path = "../tests/support/variant_models.rs"]
mod mock;
use mock::{evidence_path, LoopbackModel, AZURE, BRIEF, EMBER, WAIT};

const AZURE_ID: &str = "test:azure";
const EMBER_ID: &str = "test:ember";

fn model(id: &str, model: &str) -> Value {
    json!({"provider":"codex-cli","builtinProviderId":id,"model":model})
}

fn request() -> Value {
    json!({
        "user": BRIEF, "provider": "codex-cli", "builtinProviderId": AZURE_ID,
        "model": format!("builtin:{AZURE_ID}:{AZURE}"), "launchRoute": "variants",
        "variantCount": 2, "agent_team_size": 2, "locale": "en-US",
        "variantModels": [null, model(EMBER_ID, EMBER)]
    })
}

fn setup(mode: ServeMode) -> (LoopbackModel, LoopbackModel, Mutex<WebCanvasState>) {
    let azure = LoopbackModel::new("Azure Library", "#37538C");
    let ember = LoopbackModel::new("Ember Library", "#8C4937");
    let mut editor = EditorState::new();
    editor.editor_ui.agent_settings.builtin_agents =
        vec![azure.config(AZURE_ID, AZURE), ember.config(EMBER_ID, EMBER)];
    let mut state = WebCanvasState::new(editor, 0);
    state.mode = mode;
    (azure, ember, Mutex::new(state))
}

#[derive(Default, Clone)]
struct Stream(Arc<Mutex<Vec<u8>>>);

impl Write for Stream {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Stream {
    fn events(&self) -> Vec<Value> {
        self.text()
            .lines()
            .filter_map(|line| serde_json::from_str(line.strip_prefix("data: ")?).ok())
            .collect()
    }

    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }

    fn team(&self) -> Vec<TeamEvent> {
        self.events()
            .iter()
            .filter_map(|frame| TeamEvent::decode(&frame["team"]))
            .collect()
    }
    fn safe_events(&self) -> Vec<Value> {
        self.events()
            .into_iter()
            .filter(|frame| frame.get("teamControl").is_none())
            .collect()
    }
}

fn http_exchange(state: &Mutex<WebCanvasState>, method: &str, path: &str, body: &str) -> Stream {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let mode = state.lock().unwrap().mode;
    let bytes = thread::scope(|scope| {
        scope.spawn(move || {
            let (mut server, _) = listener.accept().unwrap();
            server.set_read_timeout(Some(WAIT)).unwrap();
            server.set_write_timeout(Some(WAIT)).unwrap();
            serve_one_in_mode(&mut server, state, &SseHub::default(), mode).unwrap();
        });
        let mut client = TcpStream::connect(addr).unwrap();
        client.set_read_timeout(Some(WAIT)).unwrap();
        write!(client, "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nOrigin: http://{addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        let mut response = Vec::new();
        client.read_to_end(&mut response).unwrap();
        response
    });
    Stream(Arc::new(Mutex::new(bytes)))
}

fn stream(request: Value, state: &Mutex<WebCanvasState>) -> Stream {
    let mut stream = Stream::default();
    stream_standard_turn(
        &mut stream,
        parse_standard_turn_body(&request.to_string()).expect("valid standard body"),
        state,
        &SseHub::default(),
        None,
        None,
    )
    .unwrap();
    stream
}

fn document(state: &Mutex<WebCanvasState>) -> Value {
    let response =
        handle_web_canvas_request("GET", "/api/mcp/document", "", &mut state.lock().unwrap());
    assert_eq!(response.status, "200 OK");
    serde_json::from_str(&response.body).unwrap()
}

#[test]
fn variant_models_cross_route_local_and_managed_through_real_planner_and_generation() {
    for (mode, choices, expected) in [
        (
            ServeMode::Local,
            json!([null, model(EMBER_ID, EMBER)]),
            [AZURE, EMBER],
        ),
        (
            ServeMode::Managed,
            json!([model(EMBER_ID, EMBER), null]),
            [EMBER, AZURE],
        ),
    ] {
        let (azure, ember, state) = setup(mode);
        let catalog_response = http_exchange(&state, "GET", "/api/ai/models", "").text();
        let catalog: Value =
            serde_json::from_str(catalog_response.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert!(catalog.as_array().unwrap().iter().any(|row| {
            row["builtinProviderId"] == EMBER_ID
                && row["value"] == format!("builtin:{EMBER_ID}:{EMBER}")
        }));
        let mut body = request();
        body["variantModels"] = choices;
        let output = http_exchange(&state, "POST", "/api/ai/standard", &body.to_string());
        let events = output.team();
        let variants = output
            .events()
            .iter()
            .filter_map(|frame| VariantEventWire::decode(&frame["variant"]))
            .filter_map(|variant| variant.to_workspace_variant())
            .collect::<Vec<_>>();
        assert_eq!(variants.len(), 2, "{:?}", output.safe_events());
        let response = http_exchange(&state, "GET", "/api/mcp/document", "").text();
        let doc: Value = serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap();
        for (slot, model) in expected.into_iter().enumerate() {
            let (mark, color) = if model == AZURE {
                ("Azure Library", "#37538C")
            } else {
                ("Ember Library", "#8C4937")
            };
            let variant = variants
                .iter()
                .find(|variant| variant.index == slot)
                .unwrap();
            let queued = events.iter().find(|event| {
                event.kind == TeamKind::WholeDesignVariants && event.member.index == slot
                    && matches!(&event.update, TeamUpdate::Queued { assignment }
                        if assignment.model.as_deref() == Some(model) && assignment.tasks == [BRIEF])
            }).expect("reported model and brief");
            assert!(events.iter().any(|event| event.member == queued.member
                && matches!(&event.update, TeamUpdate::Staged { node_count, .. } if *node_count > 0)));
            assert!(events.iter().any(|event| event.member == queued.member
                && matches!(&event.update, TeamUpdate::Committed { node_ids, .. }
                    if *node_ids == variant.root_ids)));
            let roots = state.lock().unwrap();
            let root = roots
                .editor
                .active_children()
                .iter()
                .find(|node| {
                    use op_editor_core::PenNodeExt;
                    variant.root_ids.iter().any(|id| id == node.id_str())
                })
                .unwrap();
            let canonical = serde_json::to_string(root).unwrap();
            assert!(
                canonical.contains(mark) && canonical.contains(color),
                "{canonical}"
            );
            let exported = doc["document"]["children"].as_array().unwrap();
            assert!(exported.contains(&serde_json::to_value(root).unwrap()));
            eprintln!(
                "{mode:?} direction {slot} {} model={model} roots={:?} title={mark} color={color}",
                queued.member.session_id, variant.root_ids
            );
        }
        azure.assert_transport(AZURE);
        ember.assert_transport(EMBER);
        if let Some(file) = evidence_path(&format!("web-{}.op", mode.wire_name())) {
            let locked = state.lock().unwrap();
            crate::doc_io::save_to_path_without_thumbnails(&locked.editor, &file).unwrap();
            let reopened =
                crate::doc_io::load_editor_state_without_thumbnails(&file, Locale::EnUs).unwrap();
            assert_eq!(reopened.active_children(), locked.editor.active_children());
        }
    }
}

#[test]
fn stopping_a_version_over_the_stream_capability_keeps_a_running_sibling_and_prior_commits() {
    let (azure, ember, state) = setup(ServeMode::Local);
    let first = stream(request(), &state);
    assert_eq!(
        first
            .team()
            .iter()
            .filter(|event| event.parent.is_none()
                && matches!(&event.update, TeamUpdate::Committed { .. }))
            .count(),
        2
    );
    let previous_roots = state.lock().unwrap().editor.active_children().to_vec();
    let azure_calls = azure.calls().len();
    let ember_calls = ember.calls().len();
    azure.hold_generation(true);
    ember.hold_generation(true);
    let output = Stream::default();
    thread::scope(|scope| {
        let mut writer = output.clone();
        let state_ref = &state;
        let run = scope.spawn(move || {
            stream_standard_turn(
                &mut writer,
                parse_standard_turn_body(&request().to_string()).unwrap(),
                state_ref,
                &SseHub::default(),
                None,
                None,
            )
            .unwrap()
        });
        wait_for(|| {
            azure
                .calls()
                .iter()
                .skip(azure_calls)
                .any(|call| !call.planner)
                && ember
                    .calls()
                    .iter()
                    .skip(ember_calls)
                    .any(|call| !call.planner)
        });
        let target = output
            .team()
            .into_iter()
            .find(|event| {
                event.kind == TeamKind::WholeDesignVariants
                    && event.member.index == 1
                    && matches!(event.update, TeamUpdate::Started)
            })
            .unwrap()
            .member;
        let token = output
            .events()
            .into_iter()
            .find_map(|frame| frame["teamControl"].as_str().map(str::to_owned))
            .unwrap();
        let stop = serde_json::to_string(&StopMemberRequest {
            control_token: token,
            member: target.clone(),
        })
        .unwrap();
        let path = op_editor_core::agent_team::STOP_TEAM_MEMBER_ROUTE;
        assert!(http_exchange(&state, "POST", path, &stop)
            .text()
            .starts_with("HTTP/1.1 202 Accepted"));
        wait_for(|| {
            output.team().iter().any(|event| {
                event.member == target
                    && matches!(
                        event.update,
                        TeamUpdate::Finished {
                            outcome: TeamOutcome::Stopped,
                            ..
                        }
                    )
            })
        });
        assert!(!output
            .team()
            .iter()
            .any(|event| event.kind == TeamKind::WholeDesignVariants
                && event.member.index == 0
                && matches!(event.update, TeamUpdate::Finished { .. })));
        azure.hold_generation(false);
        run.join().unwrap();
        assert!(http_exchange(&state, "POST", path, &stop)
            .text()
            .starts_with("HTTP/1.1 404 Not Found"));
        ember.hold_generation(false);
    });
    let events = output.team();
    assert!(events
        .iter()
        .any(|event| event.kind == TeamKind::WholeDesignVariants
            && event.member.index == 0
            && matches!(event.update, TeamUpdate::Committed { .. })));
    assert!(!events
        .iter()
        .any(|event| event.kind == TeamKind::WholeDesignVariants
            && event.member.index == 1
            && matches!(event.update, TeamUpdate::Committed { .. })));
    let locked = state.lock().unwrap();
    assert_eq!(
        locked.editor.active_children().len(),
        previous_roots.len() + 1
    );
    for root in previous_roots {
        assert!(locked.editor.active_children().contains(&root));
    }
    eprintln!(
        "Web Stop direction 1 released direction 0, leaving {} roots.",
        locked.editor.active_children().len()
    );
}

fn wait_for(mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !condition() {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for the variant"
        );
        thread::sleep(Duration::from_millis(4));
    }
}

fn serial_request(count: u8) -> Value {
    let mut body = request();
    body["launchRoute"] = json!("sequentialVariants");
    body["variantCount"] = json!(count);
    body
}

fn direction_events(stream: &Stream) -> Vec<TeamEvent> {
    stream
        .team()
        .into_iter()
        .filter(|event| event.kind == TeamKind::WholeDesignVariants)
        .collect()
}

#[test]
fn sequential_real_standard_route_keeps_models_and_lands_before_starting_next() {
    for (mode, slots, expected) in [
        (
            ServeMode::Local,
            json!([null, model(EMBER_ID, EMBER)]),
            [AZURE, EMBER],
        ),
        (
            ServeMode::Managed,
            json!([model(EMBER_ID, EMBER), null]),
            [EMBER, AZURE],
        ),
    ] {
        let (azure, ember, state) = setup(mode);
        let models = http_exchange(&state, "GET", "/api/ai/models", "").text();
        assert_eq!(models.matches("\"localSequential\":true").count(), 2);
        let mut body = serial_request(2);
        body["variantModels"] = slots;
        let output = http_exchange(&state, "POST", "/api/ai/standard", &body.to_string());
        azure.assert_transport(AZURE);
        ember.assert_transport(EMBER);
        let (first_model, next_model) = if mode == ServeMode::Local {
            (&azure, &ember)
        } else {
            (&ember, &azure)
        };
        assert!(first_model
            .calls()
            .iter()
            .all(|call| !call.uses_predecessor));
        assert!(next_model.calls().iter().all(|call| {
            call.uses_predecessor && call.inherits_azure_content == (mode == ServeMode::Local)
        }));
        let events = direction_events(&output);
        let find = |index, test: fn(&TeamUpdate) -> bool| {
            events
                .iter()
                .position(|e| e.member.index == index && test(&e.update))
                .unwrap()
        };
        let commit_a = find(0, |u| matches!(u, TeamUpdate::Committed { .. }));
        let finish_a = find(0, |u| {
            matches!(
                u,
                TeamUpdate::Finished {
                    outcome: TeamOutcome::Completed,
                    ..
                }
            )
        });
        let start_b = find(1, |u| matches!(u, TeamUpdate::Started));
        assert!(commit_a < finish_a && finish_a < start_b, "{events:?}");
        let models = events
            .iter()
            .filter_map(|event| match &event.update {
                TeamUpdate::Queued { assignment } => assignment.model.as_deref(),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(models, expected);
        assert_eq!(state.lock().unwrap().editor.active_children().len(), 2);
        if let Some(path) = evidence_path(&format!("serial-{}.json", mode.wire_name())) {
            std::fs::write(
                path,
                serde_json::to_vec_pretty(&output.safe_events()).unwrap(),
            )
            .unwrap();
        }
    }
}

#[test]
fn sequential_control_skips_one_queue_member_or_cancels_the_whole_queue() {
    for stop_whole in [false, true] {
        let (azure, ember, state) = setup(ServeMode::Managed);
        let model_to_hold = if stop_whole { &ember } else { &azure };
        model_to_hold.hold_generation(true);
        let output = Stream::default();
        thread::scope(|scope| {
            let mut writer = output.clone();
            let state_ref = &state;
            let run = scope.spawn(move || {
                stream_standard_turn(
                    &mut writer,
                    parse_standard_turn_body(&serial_request(3).to_string()).unwrap(),
                    state_ref,
                    &SseHub::default(),
                    None,
                    None,
                )
                .unwrap()
            });
            wait_for(|| model_to_hold.calls().iter().any(|call| !call.planner));
            let token = output
                .events()
                .iter()
                .find_map(|e| e["teamControl"].as_str().map(str::to_owned))
                .unwrap();
            let queued = direction_events(&output)
                .into_iter()
                .find(|e| e.member.index == 1 && matches!(e.update, TeamUpdate::Queued { .. }))
                .unwrap();
            let body = if stop_whole {
                json!({"controlToken":token,"scope":"run"})
            } else {
                assert!(ember.calls().is_empty());
                json!(StopMemberRequest {
                    control_token: token,
                    member: queued.member
                })
            };
            let path = op_editor_core::agent_team::STOP_TEAM_MEMBER_ROUTE;
            let reply = http_exchange(&state, "POST", path, &body.to_string()).text();
            assert!(reply.starts_with("HTTP/1.1 202 Accepted"), "{reply}");
            if !stop_whole {
                model_to_hold.hold_generation(false);
            }
            run.join().unwrap();
            assert!(http_exchange(&state, "POST", path, &body.to_string())
                .text()
                .starts_with("HTTP/1.1 404"));
            model_to_hold.hold_generation(false);
        });
        let events = direction_events(&output);
        let slots = |test: fn(&TeamUpdate) -> bool| {
            events
                .iter()
                .filter(move |e| test(&e.update))
                .map(|e| e.member.index)
                .collect::<Vec<_>>()
        };
        let started = slots(|u| matches!(u, TeamUpdate::Started));
        let committed = slots(|u| matches!(u, TeamUpdate::Committed { .. }));
        let stopped = slots(|u| {
            matches!(
                u,
                TeamUpdate::Finished {
                    outcome: TeamOutcome::Stopped,
                    ..
                }
            )
        });
        if stop_whole {
            assert_eq!(
                (started, committed, stopped),
                (vec![0, 1], vec![0], vec![1, 2])
            );
            assert_eq!(azure.calls().iter().filter(|call| call.planner).count(), 1);
        } else {
            assert_eq!(
                (started, committed, stopped),
                (vec![0, 2], vec![0, 2], vec![1])
            );
            assert!(ember.calls().is_empty());
        }
        if let Some(path) = evidence_path(if stop_whole {
            "serial-stop-run.json"
        } else {
            "serial-stop-member.json"
        }) {
            std::fs::write(
                path,
                serde_json::to_vec_pretty(&output.safe_events()).unwrap(),
            )
            .unwrap();
        }
    }
}

#[test]
fn sequential_rejects_online_and_non_loopback_models_before_mutating_the_document() {
    for mode in [ServeMode::Local, ServeMode::Managed, ServeMode::Online] {
        let (azure, ember, state) = setup(mode);
        let original = state.lock().unwrap().editor.doc.clone();
        let mut body = serial_request(2);
        body["document"] = json!({"version":"1.1","children":[]});
        if !mode.is_online() {
            state
                .lock()
                .unwrap()
                .editor
                .editor_ui
                .agent_settings
                .builtin_agents[1]
                .base_url = "https://invalid.example.invalid/v1".into();
        }
        let output = stream(body, &state);
        assert!(
            output.text().contains("Sequential exploration requires"),
            "{:?}",
            output.safe_events()
        );
        assert!(direction_events(&output).is_empty());
        assert!(azure.calls().is_empty() && ember.calls().is_empty());
        assert_eq!(state.lock().unwrap().editor.doc, original);
    }
}

#[test]
fn variant_request_shape_is_bounded_and_accepts_only_catalog_ids() {
    let slots = |value| {
        let mut body = request();
        body["variantModels"] = value;
        parse_standard_turn_body(&body.to_string())
    };
    assert!(slots(json!([null, model(EMBER_ID, EMBER)])).is_some());
    assert!(slots(json!([null, null, null])).is_none());
    assert!(slots(json!({"model":"x"})).is_none());
    assert!(slots(json!([model(EMBER_ID, &"x".repeat(257))])).is_none());
    assert!(slots(json!([model(EMBER_ID, " ")])).is_none());
    let mut with_secret_field = model(EMBER_ID, EMBER);
    with_secret_field["credential"] = json!({});
    assert!(slots(json!([with_secret_field])).is_none());
    let mut wrong_route = request();
    wrong_route["launchRoute"] = json!("orchestrator");
    assert!(parse_standard_turn_body(&wrong_route.to_string()).is_none());
}

#[test]
fn version_models_reject_stale_or_foreign_scope_before_document_writes() {
    let (azure, ember, state) = setup(ServeMode::Local);
    let incoming = EditorState::starter().doc;
    let before = document(&state);
    let mut browser_main = request();
    browser_main["credential"] = json!({
        "id":"browser-only", "display_name":"Browser", "kind":"openai-compat",
        "preset":"custom", "enabled":true, "model":AZURE, "api_key":"not-a-real-key",
        "base_url":"https://api.openai.com/v1"
    });
    let mut vanished = request();
    vanished["variantModels"] = json!([model("outside-catalog", EMBER)]);
    let mut mismatched_model = request();
    mismatched_model["variantModels"] = json!([model(AZURE_ID, EMBER)]);
    let mut mismatched_provider = request();
    mismatched_provider["variantModels"][1]["provider"] = json!("claude-code");
    let mut mirrored_browser = request();
    let mirror = "web-credential:builtin:foreign";
    state
        .lock()
        .unwrap()
        .editor
        .editor_ui
        .agent_settings
        .builtin_agents
        .push(ember.config(mirror, EMBER));
    mirrored_browser["variantModels"] = json!([model(mirror, EMBER)]);

    for mut body in [
        browser_main,
        vanished,
        mismatched_model,
        mismatched_provider,
        mirrored_browser,
    ] {
        body["document"] = serde_json::to_value(&incoming).unwrap();
        let out = stream(body, &state);
        assert!(
            out.text().contains("model is unavailable in this session"),
            "{:?}",
            out.safe_events()
        );
        assert_eq!(document(&state), before);
    }
    assert!(azure.calls().is_empty());
    assert!(ember.calls().is_empty());
}

#[test]
fn online_rejects_explicit_models_and_preserves_one_design_fallback_without_them() {
    let (azure, ember, state) = setup(ServeMode::Online);
    let before = document(&state);
    let out = stream(request(), &state);
    assert!(out.text().contains("Per-version models are not available"));
    assert_eq!(document(&state), before);
    assert!(azure.calls().is_empty());
    assert!(ember.calls().is_empty());

    let mut legacy = request();
    legacy.as_object_mut().unwrap().remove("variantModels");
    let out = stream(legacy, &state);
    assert!(!out.text().contains("\"error\""), "{:?}", out.safe_events());
    assert!(out
        .team()
        .iter()
        .all(|event| event.kind != TeamKind::WholeDesignVariants));
    assert_eq!(state.lock().unwrap().editor.active_children().len(), 1);
    azure.assert_transport(AZURE);
    assert!(ember.calls().is_empty());
}
