use super::*;

fn assert_mcp_migration(previous: &[bool], expected: &[bool]) {
    let legacy = serde_json::json!({"version":1,"mcp_cli_enabled":previous}).to_string();
    let mut state = EditorState::new();
    let mut writes = Vec::new();
    let loaded = load_into_with(&mut state, Some(&legacy), None, |key, json| {
        writes.push((key.to_string(), json.to_string()));
        true
    });
    assert!(
        !loaded.loaded,
        "ordinary settings do not contain a credential payload"
    );
    assert_eq!(
        state.editor_ui.agent_settings.mcp_cli_enabled.as_slice(),
        expected
    );
    let rewritten = writes
        .iter()
        .find_map(|(key, json)| (*key == super::settings_storage_key()).then_some(json))
        .expect("legacy positional settings should be rewritten");
    let value: serde_json::Value = serde_json::from_str(rewritten).unwrap();
    assert_eq!(value["mcp_cli_enabled"], serde_json::json!(expected));
    let mut reloaded = EditorState::new();
    let load = load_into_with(&mut reloaded, Some(rewritten), None, |_, _| {
        panic!("A canonical layout should not be rewritten again")
    });
    assert!(!load.unsupported_version);
    assert_eq!(
        reloaded.editor_ui.agent_settings.mcp_cli_enabled.as_slice(),
        expected
    );
}

#[test]
fn legacy_mcp_flags_drop_gemini_without_shifting_google_antigravity() {
    assert_mcp_migration(
        &[true, false, true, false, true, false, true, true],
        &[
            true, false, false, true, false, true, true, false, false, false, false, false, false,
            false,
        ],
    );
}

#[test]
fn legacy_mcp_flags_preserve_all_thirteen_slots_and_leave_claude_desktop_off() {
    let previous = [
        true, false, true, false, true, true, false, true, false, true, false, true, true,
    ];
    let mut expected = previous.to_vec();
    expected.push(false);
    assert_mcp_migration(&previous, &expected);
}
