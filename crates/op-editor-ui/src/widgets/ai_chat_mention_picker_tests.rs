use super::*;
use op_editor_core::chat::composer_mentions::{BundledChatSkill, ChatDocumentFile};
use std::sync::Arc;

const DOCK: Rect = Rect::xywh(12.0, 355.0, 360.0, 340.0);
const VIEWPORT_H: f32 = 710.0;

fn editor() -> EditorState {
    let mut state = EditorState::new();
    state.chat.expand();
    state.chat.focus_input_at_end(1);
    state.editor_ui.chat_mention_sources.attach_file = true;
    state
}

#[test]
fn arrows_and_enter_choose_only_a_filtered_skill_and_not_send() {
    let mut state = editor();
    state.editor_ui.chat_mention_sources.bundled_skills = Some(Arc::new(vec![
        BundledChatSkill {
            name: "alpha".into(),
            description: "shared synthetic tag".into(),
        },
        BundledChatSkill {
            name: "beta".into(),
            description: "shared synthetic tag".into(),
        },
        BundledChatSkill {
            name: "unrelated".into(),
            description: "other".into(),
        },
    ]));
    state.chat.insert_input_text("draft ", 2);
    state.chat.insert_input_text("/", 3);
    state.chat.insert_input_text("shared", 4);
    assert_eq!(
        key(
            &mut state,
            DOCK,
            VIEWPORT_H,
            "ArrowDown",
            (false, false, false),
            5
        ),
        Some(true)
    );
    assert_eq!(
        key(
            &mut state,
            DOCK,
            VIEWPORT_H,
            "Enter",
            (false, false, false),
            6
        ),
        Some(true)
    );
    assert_eq!(
        state.chat.draft_context.skill,
        Some(ChatSkillRef::Bundled("beta".into()))
    );
    assert_eq!(state.chat.input.text(), "draft ");
    assert!(state.chat.pending_send.is_none() && state.chat.focused);
    assert_eq!(
        key(
            &mut state,
            DOCK,
            VIEWPORT_H,
            "Enter",
            (false, false, false),
            7
        ),
        None
    );
}

#[test]
fn web_context_lists_real_fonts_and_honestly_hides_local_document_rows() {
    let mut state = editor();
    state.editor_ui.system_font_families = Arc::new(vec!["Fixture Sans".into()]);
    state.editor_ui.imported_font_families = Arc::new(vec!["Fixture Sans".into()]);
    state.chat.insert_input_text("@", 2);
    let point = {
        let panel = AIChatPlaceholder::from_editor(&state);
        let view = View::new(&panel, DOCK, VIEWPORT_H).unwrap();
        assert!(view.rows.iter().any(|row| matches!(row, Row::Attach)));
        assert!(view
            .rows
            .iter()
            .any(|row| matches!(row, Row::Note(s) if s.contains("desktop-only"))));
        assert!(!view.rows.iter().any(|row| matches!(row, Row::File(..))));
        let fonts: Vec<_> = view
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| matches!(row, Row::Font(_)))
            .collect();
        assert_eq!(fonts.len(), 1);
        assert_eq!(fonts[0].1.label(), "Fixture Sans");
        let rect = view.row(fonts[0].0);
        rect.origin + rect.size * 0.5
    };
    assert!(press(&mut state, DOCK, VIEWPORT_H, point, 3));
    assert_eq!(state.chat.draft_context.font_families, ["Fixture Sans"]);
    let panel = AIChatPlaceholder::from_editor(&state);
    let row = panel.mention_row_bounds(DOCK).unwrap();
    let (chip, _, _) = panel.mention_chips(row).next().unwrap();
    assert_eq!(
        panel.hit_test(DOCK, chip.origin + chip.size * 0.5),
        Some(AIChatHit::RemoveMentionFont(0))
    );
}

#[test]
fn desktop_document_option_queues_only_the_host_owned_file_identity() {
    let mut state = editor();
    state.editor_ui.chat_mention_sources.documents = Some(Arc::new(vec![ChatDocumentFile {
        id: 73,
        name: "fixture.op".into(),
    }]));
    state.chat.insert_input_text("@", 2);
    state.chat.insert_input_text("fixture", 3);
    assert_eq!(
        key(
            &mut state,
            DOCK,
            VIEWPORT_H,
            "Enter",
            (false, false, false),
            4
        ),
        Some(true)
    );
    assert_eq!(state.chat.pending_chat_document_file, Some(73));
    assert!(!state.chat.pending_attachment_pick);
    assert!(state.chat.input.text().is_empty());
}
