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
        assert!(!view
            .rows
            .iter()
            .any(|row| matches!(row, Row::ProjectFile(_) | Row::ProjectFolder)));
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
    let chips = panel.pinned_context_chips(DOCK);
    let (chip, _, _) = &chips[0];
    assert!(chip.origin.y + chip.size.y < panel.input_text_rect(DOCK).origin.y);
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

#[test]
fn project_group_filters_relative_paths_and_uses_stable_ax_ids() {
    let mut state = editor();
    state.editor_ui.chat_mention_sources.documents = Some(Arc::new(vec![ChatDocumentFile {
        id: 73,
        name: "fixture.op".into(),
    }]));
    state.editor_ui.system_font_families = Arc::new(vec!["Fixture Sans".into()]);
    state.editor_ui.chat_mention_sources.project_files = Some(ChatProjectFiles::Ready {
        files: Arc::new(vec![
            ChatProjectFile {
                id: 90,
                name: "Brief.md".into(),
                relative_path: "refs/Brief.md".into(),
            },
            ChatProjectFile {
                id: 91,
                name: "Brief.md".into(),
                relative_path: "src/Brief.md".into(),
            },
        ]),
        limited: false,
    });
    state.chat.insert_input_text("@", 2);
    {
        let panel = AIChatPlaceholder::from_editor(&state);
        let view = View::new(&panel, DOCK, VIEWPORT_H).unwrap();
        let groups: Vec<_> = view
            .rows
            .iter()
            .filter_map(|row| match row {
                Row::Heading(group) => Some(*group),
                _ => None,
            })
            .collect();
        assert_eq!(groups, ["Open editors", "Workspace files", "Fonts"]);
        assert!(view
            .rows
            .iter()
            .any(|row| matches!(row, Row::ProjectFolder)));
    }
    state.chat.insert_input_text("SRC/bri", 3);
    {
        let panel = AIChatPlaceholder::from_editor(&state);
        let view = View::new(&panel, DOCK, VIEWPORT_H).unwrap();
        assert_eq!(view.rows.len(), 2);
        assert_eq!(view.rows[1].choice(), Some(MentionChoice::ProjectFile(91)));
        let row = view.row(1);
        assert!(view.bounds.contains(row.origin + row.size));
        let root = NodeId(1);
        let mut tree = TreeUpdate {
            nodes: vec![(root, Node::new(Role::Window))],
            tree: Some(accesskit::Tree::new(root)),
            tree_id: accesskit::TreeId::ROOT,
            focus: root,
        };
        extend(&mut tree, &panel, DOCK, VIEWPORT_H);
        let id = PROJECT_ROW_ID | 91;
        assert!(is_suggestion(id));
        let node = tree.nodes.iter().find(|(n, _)| n.0 == id).unwrap();
        assert_eq!(node.1.role(), Role::ListBoxOption);
        assert_eq!(node.1.label(), Some("Brief.md"));
        assert_eq!(node.1.description(), Some("src/Brief.md"));
        assert_eq!(tree.focus, root);
    }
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
    assert_eq!(state.chat.pending_chat_project_file, Some(91));
    assert!(state.chat.pending_send.is_none() && state.chat.pending_attachments.is_empty());
}
