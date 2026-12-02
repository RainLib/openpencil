use std::sync::Mutex;

use super::*;

#[derive(Default)]
struct RecordingProvider(Mutex<Vec<ChatRequest>>);

impl ChatProvider for RecordingProvider {
    fn provider_label(&self) -> &str {
        "fixture provider"
    }
    fn send(&self, request: ChatRequest) -> Deltas {
        self.0.lock().unwrap().push(request);
        Box::new(std::iter::empty())
    }
}

#[test]
fn user_selected_skill_body_and_font_reach_runtime_and_file_bytes_survive() {
    let context = ChatTurnContext {
        skill: Some(ChatSkillRef::Installed {
            id: "test-id".into(),
            name: "test-skill".into(),
        }),
        font_families: vec!["Fixture Sans".into()],
        ..Default::default()
    };
    let file = ChatAttachment {
        name: "fixture.md".into(),
        media_type: "text/markdown".into(),
        data: b"fixture bytes".to_vec(),
    };
    let context = ResolvedChatContext::resolve(&context, |id, name| {
        assert_eq!((id, name), ("test-id", "test-skill"));
        Some("Actual synthetic skill instructions".into())
    })
    .unwrap()
    .with_files(vec![file.clone()]);
    let capture = Arc::new(RecordingProvider::default());
    let provider = context.wrap_shared(capture.clone());
    let _ = provider
        .send_cancellable(
            ChatRequest {
                user_message: "Draft text only".into(),
                system_prompt: "Existing contract".into(),
                ..Default::default()
            },
            Arc::new(AtomicBool::new(false)),
        )
        .count();
    let requests = capture.0.lock().unwrap();
    let request = &requests[0];
    assert_eq!(request.user_message, "Draft text only");
    assert!(request.system_prompt.starts_with("Existing contract"));
    assert!(request
        .system_prompt
        .contains("Actual synthetic skill instructions"));
    assert!(request.system_prompt.contains(r#"["Fixture Sans"]"#));
    assert_eq!(request.attachments, [file]);
}

#[test]
fn web_catalog_names_resolve_body_without_installed_or_path_fallback() {
    let entry = op_ai_skills::loader::get_skill_registry()
        .first()
        .expect("native skill corpus");
    let context = ChatTurnContext {
        skill: Some(ChatSkillRef::Bundled(entry.meta.name.clone())),
        ..Default::default()
    };
    let resolved = ResolvedChatContext::resolve(&context, |_, _| {
        panic!("built-in lookup must not read local files")
    })
    .unwrap();
    let mut request = ChatRequest::default();
    resolved.apply(&mut request);
    assert!(request.system_prompt.contains(entry.content.trim()));
    assert!(bundled_catalog()
        .iter()
        .any(|row| row.name == entry.meta.name));
    let missing = ChatTurnContext {
        skill: Some(ChatSkillRef::Bundled("../SKILL.md".into())),
        ..Default::default()
    };
    assert!(ResolvedChatContext::resolve(&missing, |_, _| panic!(
        "Web skill id must never be a path"
    ))
    .is_err());
}

#[test]
fn canvas_note_source_reaches_the_provider_alongside_the_authored_instruction() {
    let context = ResolvedChatContext::resolve(
        &ChatTurnContext {
            canvas_note_id: Some("memo".into()),
            ..Default::default()
        },
        |_, _| None,
    )
    .unwrap();
    let mut request = ChatRequest {
        user_message: "Update \"frame\"".into(),
        ..Default::default()
    };
    context.apply(&mut request);
    assert_eq!(
        request.user_message,
        "Update \"frame\"\n\nSource canvas note ID (instruction reference): \"memo\""
    );
    assert!(request.system_prompt.is_empty());
}

#[test]
fn browser_element_reaches_the_provider_as_user_reference_data() {
    let reference = op_editor_core::chat::BrowserElementReference {
        page: Some("https://example.test/setup".into()),
        selectors: vec!["#shell".into(), "button:nth-child(2)".into()],
        label: "FixtureCard · button".into(),
    };
    let next = op_editor_core::chat::BrowserElementReference {
        selectors: vec!["#shell".into(), "button:nth-child(5)".into()],
        ..reference.clone()
    };
    let context = ResolvedChatContext::resolve(
        &ChatTurnContext {
            browser_elements: vec![reference.clone(), next.clone()],
            ..Default::default()
        },
        |_, _| None,
    )
    .unwrap();
    let capture = Arc::new(RecordingProvider::default());
    context
        .wrap_shared(capture.clone())
        .send(ChatRequest {
            user_message: "Use the selected reference".into(),
            system_prompt: "Existing contract".into(),
            ..Default::default()
        })
        .count();
    let requests = capture.0.lock().unwrap();
    let request = &requests[0];
    assert_eq!(request.system_prompt, "Existing contract");
    assert_eq!(
        request.user_message,
        format!(
            "Use the selected reference\n\nSelected Browser element (reference data):\n{}\n\nSelected Browser element (reference data):\n{}",
            serde_json::to_string(&reference).unwrap(),
            serde_json::to_string(&next).unwrap(),
        )
    );
    assert!(request.attachments.is_empty());
}

#[test]
fn remote_text_attachment_uses_actual_utf8_data_and_rejects_binary() {
    let mut prompt = "Draft".to_string();
    let file = ChatAttachment {
        name: "fixture.md".into(),
        media_type: "text/markdown".into(),
        data: "# 字体\nTest".as_bytes().to_vec(),
    };
    assert!(crate::chat_attachment::append_text_file(&mut prompt, &file));
    assert!(prompt.contains("# 字体\nTest"));
    assert!(!crate::chat_attachment::append_text_file(
        &mut prompt,
        &ChatAttachment {
            data: vec![0, 255],
            ..file
        }
    ));
}
