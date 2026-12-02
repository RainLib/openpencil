use super::*;

#[test]
fn variant_models_are_sent_only_for_composer_versions_with_the_daemon_catalog() {
    let mut state = state_with_queued_send("Design one library dashboard");
    state.chat.available_models = parse_models_json(
        r#"[
        {"provider":"codex-cli","builtinProviderId":"d:a","value":"builtin:d:a:model"},
        {"provider":"claude-code","builtinProviderId":"d:b","value":"builtin:d:b:model"}
    ]"#,
    );
    state.chat.agent_team_size = 2;
    state.chat.team_build_separate = true;
    assert!(state.chat.set_version_model(1, Some(1), true));
    let body: serde_json::Value =
        serde_json::from_str(&prepare_turn(&mut state).unwrap().body_json).unwrap();
    assert_eq!(body["launchRoute"], "variants");
    assert_eq!(body["variantCount"], 2);
    assert_eq!(
        body["variantModels"],
        serde_json::json!([null, {
            "provider":"claude-code", "builtinProviderId":"d:b", "model":"model"
        }])
    );
    assert!(body["credential"].is_null());

    let prepare = |state: &mut EditorState| -> serde_json::Value {
        state.chat.pending_send = Some("Design one library dashboard".into());
        serde_json::from_str(&prepare_turn(state).unwrap().body_json).unwrap()
    };
    state.chat.team_build_separate = false;
    let body = prepare(&mut state);
    assert!(body.get("variantModels").is_none());
    assert!(body["launchRoute"].is_null());
    assert_eq!(body["agent_team_size"], 2);

    state.chat.team_build_separate = true;
    state.chat.launch_route = op_editor_core::LaunchRoute::Variants(2);
    let home = prepare(&mut state);
    assert_eq!(home["launchRoute"], "variants");
    assert!(home.get("variantModels").is_none());

    state.editor_ui.home.variants_unavailable = true;
    assert!(prepare(&mut state).get("variantModels").is_none());
    state.editor_ui.home.variants_unavailable = false;
    state.chat.reset_version_models();
    let reset = prepare(&mut state);
    assert_eq!(reset["launchRoute"], "variants");
    assert!(reset.get("variantModels").is_none());
}

#[test]
fn stale_version_model_terminates_the_browser_turn_without_falling_back() {
    let mut state = state_with_queued_send("Design one library dashboard");
    state.chat.available_models = parse_models_json(
        r#"[
        {"provider":"codex-cli","builtinProviderId":"a","value":"builtin:a:a"},
        {"provider":"codex-cli","builtinProviderId":"b","value":"builtin:b:b"}
    ]"#,
    );
    state.chat.team_build_separate = true;
    state.chat.agent_team_size = 2;
    assert!(state.chat.set_version_model(1, Some(1), true));
    state.chat.available_models.pop();
    assert!(prepare_turn(&mut state).is_none());
    let error = state.chat.messages.last().unwrap();
    assert!(!error.streaming && error.content.contains("unavailable in this session"));
}
use op_editor_core::chat::{AgentProvider, ModelEntry};

fn state_with_queued_send(text: &str) -> EditorState {
    let mut state = EditorState::new();
    state.chat.set_input_text(text);
    assert!(state.chat.begin_send());
    state
}

// Returns the whole `ChatSessions` (the `.chat` field is the multi-tab
// container since the multi-chat-tabs change); callers drive it through its
// `DerefMut<Target = ChatState>` so `&mut chat` still coerces to the
// `&mut ChatState` that `apply_event_to_chat` expects.
fn chat_with_queued_send(text: &str) -> op_editor_core::ChatSessions {
    state_with_queued_send(text).chat
}

#[test]
fn prepare_turn_carries_model_and_message() {
    let mut state = state_with_queued_send("design a login page");
    state.editor_ui.preserve_authored_geometry = true;
    state.chat.available_models = vec![ModelEntry::builtin_with_display_name(
        AgentProvider::ClaudeCode,
        "daemon-builtin:server-1",
        "Server API Key",
        "builtin:server-1:claude-sonnet-4-5",
        "Claude Sonnet 4.5",
    )];
    state.chat.selected_model = 0;
    state.chat.agent_team_size = 3;
    let prepared = prepare_turn(&mut state).expect("send was pending");
    assert_eq!(prepared.endpoint, "/api/ai/standard");
    let body: serde_json::Value = serde_json::from_str(&prepared.body_json).expect("body is JSON");
    assert_eq!(body["provider"], "claude-code");
    assert_eq!(body["model"], "builtin:server-1:claude-sonnet-4-5");
    assert_eq!(body["user"], "design a login page");
    assert_eq!(body["max_output_tokens"], 4096);
    assert_eq!(body["agent_team_size"], 3);
    assert!(body["document"].is_object());
    assert_eq!(body["editorMeta"]["activePageIndex"], 0);
    assert_eq!(body["editorMeta"]["preserveAuthoredGeometry"], true);
    assert!(body["skills"].as_array().is_some_and(Vec::is_empty));
    // The drain consumed the flag — a second drain is idle.
    assert!(prepare_turn(&mut state).is_none());
}

#[test]
fn r110_standard_serializes_only_staged_ids_and_plain_author_text() {
    use op_editor_core::NodeId;

    for (remove, expected) in [(false, vec!["n-one"]), (true, vec![])] {
        let mut state = EditorState::new();
        state.editor_ui.home.hide();
        state.editor_ui.sidebar_open = false;
        state.set_single_selection(NodeId::new("n-one"));
        state.sync_chat_draft_layers(0);
        state.chat.focus_input_at_end(1);
        if remove {
            assert!(state.chat.backspace_input(2));
        }
        assert!(state.chat.insert_input_text("make it 文", 3));
        assert!(state.chat.begin_send());
        // The queued draft is a snapshot, not a read of dispatch-time canvas.
        state.set_single_selection(NodeId::new("n-two"));
        state.sync_chat_draft_layers(4);
        let before = serde_json::to_value(&state.doc).unwrap();
        let prepared = prepare_turn(&mut state).unwrap();
        assert_eq!(prepared.endpoint, "/api/ai/standard");
        let body: serde_json::Value = serde_json::from_str(&prepared.body_json).unwrap();
        assert_eq!(body["selectedIds"], serde_json::json!(expected));
        assert_eq!(body["user"], "make it 文");
        assert_eq!(body["document"], before);
        assert_eq!(state.selection.set, [NodeId::new("n-two")]);
        assert_eq!(state.chat.messages[0].content, "make it 文");
    }

    let mut legacy = state_with_queued_send("ordinary legacy turn");
    legacy.set_single_selection(NodeId::new("legacy"));
    let body: serde_json::Value =
        serde_json::from_str(&prepare_turn(&mut legacy).unwrap().body_json).unwrap();
    assert_eq!(body["selectedIds"], serde_json::json!(["legacy"]));
}

#[test]
fn prepare_turn_carries_prior_history_without_current_turn() {
    let mut state = EditorState::new();
    state
        .chat
        .messages
        .push(op_editor_core::ChatMessage::user("previous request"));
    state
        .chat
        .messages
        .push(op_editor_core::ChatMessage::assistant("previous answer"));
    state.chat.set_input_text("current request");
    assert!(state.chat.begin_send());

    let prepared = prepare_turn(&mut state).expect("send was pending");
    let body: serde_json::Value = serde_json::from_str(&prepared.body_json).expect("body is JSON");
    let history = body["history"].as_array().expect("history array");

    assert_eq!(history.len(), 2, "{history:?}");
    assert_eq!(history[0]["role"], "user");
    assert_eq!(history[0]["content"], "previous request");
    assert_eq!(history[1]["role"], "assistant");
    assert_eq!(history[1]["content"], "previous answer");
    assert!(
        !history
            .iter()
            .any(|item| item["content"] == "current request"),
        "current user message rides `user`, not history: {history:?}"
    );
}

#[test]
fn prepare_turn_defaults_model_when_catalog_empty() {
    let mut state = state_with_queued_send("hi");
    let thinking = state.chat.thinking_mode;
    let effort = state.chat.effort_level;
    let prepared = prepare_turn(&mut state).expect("send was pending");
    let body: serde_json::Value = serde_json::from_str(&prepared.body_json).expect("body is JSON");
    assert!(body["provider"].is_null());
    assert_eq!(body["model"], "default");
    assert_eq!(body["thinking"], thinking.as_str());
    assert_eq!(body["effort"], effort.as_str());
}

#[test]
fn prepare_turn_clears_staged_attachments() {
    let mut state = EditorState::new();
    state.chat.set_input_text("look at this");
    state
        .chat
        .pending_attachments
        .push(op_editor_core::chat::ChatAttachment {
            name: "a.png".into(),
            media_type: "image/png".into(),
            data: vec![1, 2, 3],
        });
    assert!(state.chat.begin_send());
    let _ = prepare_turn(&mut state).expect("send was pending");
    assert!(state.chat.pending_attachments.is_empty());
}

#[test]
fn prepare_turn_carries_staged_attachments_on_the_wire() {
    let mut state = EditorState::new();
    state.chat.set_input_text("look at this");
    state
        .chat
        .pending_attachments
        .push(op_editor_core::chat::ChatAttachment {
            name: "a.png".into(),
            media_type: "image/png".into(),
            data: vec![1, 2, 3],
        });
    assert!(state.chat.begin_send());

    let prepared = prepare_turn(&mut state).expect("send was pending");
    let body: serde_json::Value = serde_json::from_str(&prepared.body_json).expect("body is JSON");
    let attachments = body["attachments"].as_array().expect("attachments array");

    assert_eq!(attachments.len(), 1, "{attachments:?}");
    assert_eq!(attachments[0]["name"], "a.png");
    assert_eq!(attachments[0]["media_type"], "image/png");
    assert_eq!(attachments[0]["data_base64"], "AQID");
    assert!(state.chat.pending_attachments.is_empty());
}

#[test]
fn r279_standard_carries_structured_skill_font_and_real_file_bytes() {
    use op_editor_core::chat::composer_mentions::{ChatSkillRef, MentionChoice};
    use op_editor_core::chat::ChatAttachment;

    let mut state = EditorState::new();
    let chat = &mut state.chat;
    chat.focus_input_at_end(0);
    chat.insert_input_text("/", 1);
    assert!(chat.accept_mention(
        MentionChoice::Skill(ChatSkillRef::Bundled("dashboard".into())),
        2
    ));
    chat.insert_input_text("@", 3);
    assert!(chat.accept_mention(MentionChoice::Font("Fixture Sans".into()), 4));
    chat.insert_input_text("Synthetic draft", 5);
    assert!(chat.add_attachment(ChatAttachment {
        name: "fixture.md".into(),
        media_type: "text/markdown".into(),
        data: vec![1, 2, 3]
    }));
    assert!(chat.begin_send());
    let prepared = prepare_turn(&mut state).expect("pending turn");
    let body: serde_json::Value = serde_json::from_str(&prepared.body_json).unwrap();
    assert_eq!(body["skills"], serde_json::json!(["dashboard"]));
    assert_eq!(body["fontFamilies"], serde_json::json!(["Fixture Sans"]));
    assert_eq!(body["user"], "Synthetic draft");
    assert_eq!(body["attachments"][0]["data_base64"], "AQID");
    assert_eq!(body["attachments"][0]["name"], "fixture.md");
    assert!(state.chat.pending_attachments.is_empty());
    assert!(state.chat.draft_context.skill.is_none());
    assert!(state.chat.draft_context.font_families.is_empty());
}

#[test]
fn streamed_events_fold_into_streaming_bubble() {
    let mut chat = chat_with_queued_send("hello");
    assert!(!apply_event_to_chat(
        &mut chat,
        &AiEvent::AgentIdentity {
            name: "Mochi".into(),
            color: "#4ECDC4".into(),
        }
    ));
    assert!(!apply_event_to_chat(
        &mut chat,
        &AiEvent::Delta("Hi ".into())
    ));
    assert!(!apply_event_to_chat(
        &mut chat,
        &AiEvent::Thinking("consider…".into())
    ));
    assert!(!apply_event_to_chat(
        &mut chat,
        &AiEvent::Delta("there".into())
    ));
    assert!(apply_event_to_chat(&mut chat, &AiEvent::Done));
    let msg = chat.messages.last().expect("assistant bubble");
    assert_eq!(msg.content, "Hi there");
    assert_eq!(msg.thinking, "consider…");
    assert_eq!(msg.agent_name.as_deref(), Some("Mochi"));
    assert_eq!(msg.agent_color.as_deref(), Some("#4ECDC4"));
    assert!(!msg.streaming, "Done clears the streaming flag");
}

#[test]
fn error_replaces_bubble_body_and_ends_turn() {
    let mut chat = chat_with_queued_send("hello");
    let _ = apply_event_to_chat(&mut chat, &AiEvent::Delta("partial".into()));
    assert!(apply_event_to_chat(
        &mut chat,
        &AiEvent::Error("no model configured".into())
    ));
    let msg = chat.messages.last().expect("assistant bubble");
    assert_eq!(msg.content, "error: no model configured");
    assert!(!msg.streaming);
}

#[test]
fn late_events_without_streaming_bubble_are_dropped() {
    let mut chat = chat_with_queued_send("hello");
    assert!(chat.stop_streaming());
    let before = chat.messages.clone();
    assert!(!apply_event_to_chat(
        &mut chat,
        &AiEvent::Delta("late".into())
    ));
    assert!(apply_event_to_chat(&mut chat, &AiEvent::Done));
    assert_eq!(chat.messages, before, "stopped transcript is untouched");
}
#[test]
fn parse_models_json_reads_string_arrays_leniently() {
    let models = parse_models_json(r#"["claude-sonnet-4-5","gpt-5.5"]"#);
    assert_eq!(models.len(), 2);
    assert_eq!(models[0].value, "claude-sonnet-4-5");
    assert_eq!(models[1].value, "gpt-5.5");
    let models = parse_models_json(r#"["", "  ", 3, "gemini-2.5-pro"]"#);
    assert_eq!(models.len(), 1);
    assert_eq!(models[0].value, "gemini-2.5-pro");
    assert!(parse_models_json("{}").is_empty());
    assert!(parse_models_json("not json").is_empty());
}

#[test]
fn structured_catalog_keeps_builtin_identity_and_drops_cli_rows() {
    let models = parse_models_json(
        r#"[
            {"provider":"codex-cli","value":"builtin:server-1:gpt-5.4","displayName":"GPT-5.4","providerDisplayName":"Server OpenAI","builtinProviderId":"server-1"},
            {"provider":"grok-build","value":"default","displayName":"Default"}
        ]"#,
    );
    assert_eq!(models.len(), 1);
    assert_eq!(models[0].provider, AgentProvider::CodexCli);
    assert_eq!(models[0].value, "builtin:server-1:gpt-5.4");
    assert_eq!(
        models[0].builtin_provider_id.as_deref(),
        Some("daemon-builtin:server-1")
    );
}

#[test]
fn structured_catalog_keeps_equal_models_and_colon_provider_ids_distinct() {
    let models = parse_models_json(
        r#"[
            {"provider":"codex-cli","value":"builtin:account:one:shared:model","displayName":"shared:model","providerDisplayName":"First","builtinProviderId":"account:one"},
            {"provider":"codex-cli","value":"builtin:account:two:shared:model","displayName":"shared:model","providerDisplayName":"Second","builtinProviderId":"account:two"}
        ]"#,
    );

    assert_eq!(models.len(), 2);
    assert_eq!(models[0].value, "builtin:account:one:shared:model");
    assert_eq!(models[1].value, "builtin:account:two:shared:model");
    assert_eq!(
        models[0].builtin_provider_id.as_deref(),
        Some("daemon-builtin:account:one")
    );
    assert_eq!(
        models[1].builtin_provider_id.as_deref(),
        Some("daemon-builtin:account:two")
    );
}

#[test]
fn apply_models_populates_picker_and_preserves_selection() {
    let mut state = EditorState::new();
    let ids = vec![
        "claude-sonnet-4-5".to_string(),
        "gemini-2.5-pro".to_string(),
    ];
    apply_models(&mut state, &ids);
    assert_eq!(state.chat.available_models.len(), 2);
    assert_eq!(state.chat.discovered_models.len(), 2);
    assert_eq!(state.chat.selected_model, 0);
    assert!(state
        .chat
        .available_models
        .iter()
        .all(|entry| entry.builtin_provider_id.is_some()));
    assert_eq!(
        state.chat.available_models[1].provider,
        AgentProvider::CodexCli
    );
    // Select the second model, then re-apply a re-ordered catalog — the
    // selection follows the entry by identity.
    state.chat.selected_model = 1;
    let ids2 = vec![
        "gemini-2.5-pro".to_string(),
        "claude-sonnet-4-5".to_string(),
    ];
    apply_models(&mut state, &ids2);
    assert_eq!(state.chat.selected_model, 0);
    assert_eq!(
        state.chat.selected_model_entry().map(|m| m.value.as_str()),
        Some("gemini-2.5-pro")
    );
}

#[test]
fn provider_heuristic_groups_known_id_shapes() {
    assert_eq!(
        provider_for_model_id("claude-sonnet-4-5"),
        AgentProvider::ClaudeCode
    );
    assert_eq!(provider_for_model_id("gpt-5.5"), AgentProvider::CodexCli);
    assert_eq!(
        provider_for_model_id("gemini-2.5-pro"),
        AgentProvider::CodexCli
    );
    assert_eq!(
        provider_for_model_id("copilot-fast"),
        AgentProvider::GithubCopilot
    );
    assert_eq!(
        provider_for_model_id("minimax-m2"),
        AgentProvider::ClaudeCode
    );
}

#[test]
fn modify_receipts_use_bound_chat_identity_and_existing_geometry() {
    use op_editor_core::canvas_write_activity::CursorMode;
    let mut state = EditorState::from_document(
        serde_json::from_value(serde_json::json!({
            "version":"2.8", "children":[{"type":"frame","id":"board"}]
        }))
        .unwrap(),
    );
    state.chat.set_input_text("Edit the board.");
    assert!(state.chat.begin_send());
    apply_event_to_chat(
        &mut state.chat,
        &AiEvent::AgentIdentity {
            name: "Nova".into(),
            color: "#91ccff".into(),
        },
    );
    state.chat.new_tab();
    let case = |state: &mut EditorState, phase: &str, now| {
        let event = crate::web_ai_transport::parse_event(phase).unwrap();
        let AiEvent::CanvasModify(receipt) = event else {
            panic!("expected structured modification event")
        };
        apply_canvas_modify_event(state, Some(0), receipt, now);
    };
    case(
        &mut state,
        r##"{"canvasModify":{"phase":"inspect","target":"board"}}"##,
        10,
    );
    let cursor = state.canvas_write_activity().unwrap().cursor(10).unwrap();
    assert_eq!(
        (cursor.mode, cursor.name.as_str(), cursor.color.as_str()),
        (CursorMode::Inspect, "Nova", "#91ccff")
    );
    case(
        &mut state,
        r##"{"canvasModify":{"phase":"committed","target":"board","added":[]}}"##,
        99,
    );
    assert_eq!(
        state
            .canvas_write_activity()
            .unwrap()
            .cursor(99)
            .unwrap()
            .mode,
        CursorMode::Write
    );
    state.cancel_canvas_modification();
    assert!(state.canvas_write_activity().is_none());
}
