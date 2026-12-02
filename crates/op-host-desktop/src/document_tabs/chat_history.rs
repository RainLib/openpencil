//! The New Chat landing refers to retained conversations by stable document and chat IDs.
//! Named documents retain their text and drafts in the current profile after their tabs close.
use super::*;
use op_editor_core::editor_ui_state::onboarding::{HistoryEntry, HistoryTarget};

pub(super) fn workspace_name(path: Option<&Path>) -> Option<&str> {
    path?.parent()?.file_name()?.to_str()
}

fn history_is_today(visible: &[(u64, HistoryEntry)]) -> bool {
    let Some(((newest, _), (oldest, _))) = visible.first().zip(visible.last()) else {
        return false;
    };
    let today = chrono::Local::now().date_naive();
    [oldest, newest].into_iter().all(|&order| {
        i64::try_from(order)
            .ok()
            .and_then(chrono::DateTime::from_timestamp_micros)
            .is_some_and(|date| date.with_timezone(&chrono::Local).date_naive() == today)
    })
}

impl DesktopApp {
    pub(crate) fn flush_chat_history_on_exit(&mut self) {
        let tabs: Vec<_> = self
            .document_tabs
            .slots
            .iter()
            .map(|slot| slot.id)
            .collect();
        for id in tabs {
            self.save_document_chats(id);
        }
    }

    pub(super) fn save_document_chats(&mut self, id: DocumentTabId) {
        let Some(slot) = self.document_tabs.slots.iter().find(|slot| slot.id == id) else {
            return;
        };
        let path = match &slot.parked {
            Some(doc) => doc.path.as_deref(),
            None => self.current_path.as_deref(),
        };
        if let Some(path) = path {
            self.document_tabs
                .archive
                .capture(path, slot.state(self.host.editor_state()));
        }
    }

    pub(crate) fn forget_chat_history_tab(&mut self, index: usize) {
        if let Some(chat) = self.host.editor_state().chat.tabs().get(index) {
            self.document_tabs.archive.forget(chat.instance_id());
        }
    }

    pub(crate) fn prune_reset_chat_history(&mut self) {
        if let Some(path) = self.current_path.as_deref() {
            self.document_tabs
                .archive
                .prune(path, self.host.editor_state());
        }
    }

    fn open_archived_chat(&mut self, key: u64) -> bool {
        let Some(path) = self.document_tabs.archive.path(key).map(Path::to_path_buf) else {
            return false;
        };
        if !path.is_file() {
            self.host.editor_state_mut().editor_ui.welcome.history_error = Some(format!(
                "The source file {} has moved or was removed.",
                path.file_name().unwrap_or_default().to_string_lossy()
            ));
            self.host.mark_editor_state_dirty();
            return true;
        }
        if !self.open_document_tab(path) {
            return false;
        }
        let index = self
            .host
            .editor_state()
            .chat
            .tabs()
            .iter()
            .position(|chat| self.document_tabs.archive.key(chat.instance_id()) == Some(key));
        if let Some(index) = index {
            self.host.open_landing_conversation(index);
            return true;
        }
        false
    }

    pub(super) fn sync_welcome_history(&mut self) {
        let live = self.host.editor_state();
        if !live.editor_ui.welcome.landing {
            return;
        }
        let mut rows = Vec::new();
        for slot in &self.document_tabs.slots {
            let state = slot.state(live);
            let path = match &slot.parked {
                Some(doc) => doc.path.as_deref(),
                None => self.current_path.as_deref(),
            };
            let filename = path
                .and_then(Path::file_name)
                .and_then(|name| name.to_str())
                .unwrap_or_else(|| file_title(state, live.editor_ui.locale));
            for tab in state
                .chat
                .tabs()
                .iter()
                .filter(|tab| chat_archive::has_history(tab))
            {
                rows.push((
                    tab.last_user_turn_order,
                    HistoryEntry {
                        target: HistoryTarget {
                            document: Some(slot.id.0),
                            conversation: tab.instance_id(),
                        },
                        title: chat_archive::title(tab),
                        source: workspace_name(path).map_or_else(
                            || filename.to_owned(),
                            |name| format!("{name} · {filename}"),
                        ),
                    },
                ));
            }
        }
        self.document_tabs.archive.append_closed_rows(&mut rows);
        rows.sort_unstable_by_key(|(order, row)| {
            std::cmp::Reverse((*order, row.target.conversation))
        });
        let visible = if live.editor_ui.welcome.history_expanded {
            rows.len()
        } else {
            rows.len().min(5)
        };
        let today = history_is_today(&rows[..visible]);
        let rows: Vec<_> = rows.into_iter().map(|(_, row)| row).collect();
        let workspace = workspace_name(self.current_path.as_deref());
        let ui = &mut self.host.editor_state_mut().editor_ui.welcome;
        if rows != ui.history
            || ui.history_today != today
            || ui.workspace_name.as_deref() != workspace
        {
            ui.history_today = today;
            ui.history = rows;
            ui.workspace_name = workspace.map(str::to_owned);
            self.host.mark_editor_state_dirty();
            self.redraw_dirty = true;
        }
    }

    pub(super) fn open_chat_history(&mut self, target: HistoryTarget) -> bool {
        self.host.editor_state_mut().editor_ui.welcome.history_error = None;
        let Some(doc) = target.document.map(DocumentTabId) else {
            return self.open_archived_chat(target.conversation);
        };
        let Some(index) = self
            .document_tabs
            .slots
            .iter()
            .find(|slot| slot.id == doc)
            .and_then(|slot| {
                slot.state(self.host.editor_state())
                    .chat
                    .tabs()
                    .iter()
                    .position(|tab| {
                        tab.instance_id() == target.conversation && chat_archive::has_history(tab)
                    })
            })
        else {
            self.sync_welcome_history();
            return false;
        };
        if self.document_tabs.active != Some(doc) && !self.activate_document_tab(doc) {
            return false;
        }
        self.host.open_landing_conversation(index);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_ui::widgets::welcome::{controls, Action};
    const W: f32 = 1579.;
    const H: f32 = 1130.;

    fn fixture(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            path,
            include_bytes!("../../../op-pen-loader/fixtures/linked-pen/kits/alt.lib.pen"),
        )
        .unwrap();
    }

    fn send(app: &mut DesktopApp, prompt: &str) -> u64 {
        let chat = &mut app.host.editor_state_mut().chat;
        chat.set_input_text(prompt);
        assert!(chat.begin_send());
        assert!(chat.take_pending_turn().is_some());
        chat.messages.last_mut().unwrap().streaming = false;
        chat.instance_id()
    }

    fn press(app: &mut DesktopApp, action: Action) {
        let row = controls(app.host.editor_state(), W, H)
            .into_iter()
            .find(|row| row.action == action)
            .unwrap();
        let p = row.rect.origin + row.rect.size * 0.5;
        assert!(app.host.apply_press(p.x, p.y, W, H));
        app.host.apply_release_with_viewport(W, H);
    }

    #[test]
    fn welcome_history_opens_parked_document_and_exact_conversation() {
        crate::test_config_root::guard_user_config();
        crate::bundled_fonts::register();
        let tmp = tempfile::tempdir().unwrap();
        let first = tmp
            .path()
            .join("chat-choreography/Pen-Default-Camera-Scratch.pen");
        let second = tmp.path().join("pen/Parity-Chat.pen");
        fixture(&first);
        fixture(&second);
        let mut app = DesktopApp::new(Some(first.clone()));
        assert!(app.apply_initial_file());
        app.viewport_width = W;
        app.viewport_height = H;
        let first_tab = app.document_tabs.active.unwrap();
        let original = send(&mut app, "Create checkpoint rectangles");
        app.host
            .editor_state_mut()
            .chat
            .set_input_text("original unsent draft");
        app.new_chat_tab();
        let later = send(&mut app, "Create two frames");
        let later_title = app.host.editor_state().chat.title.clone();
        app.host
            .editor_state_mut()
            .chat
            .set_input_text("retained camera draft");
        assert!(app.open_document_tab(second.clone()));
        for name in [
            "Explore components",
            "Compare color themes",
            "Create Pulse Board",
            "Create geometric tiles",
            "Test canvas rollback",
        ] {
            send(&mut app, name);
            app.new_chat_tab();
        }
        app.sync_document_tab_view();
        let history = &app.host.editor_state().editor_ui.welcome.history;
        assert_eq!(history.len(), 7);
        assert_eq!(
            history[0].title,
            op_editor_core::suggest_chat_title("Test canvas rollback").unwrap()
        );
        assert_eq!(history[0].source, "pen · Parity-Chat.pen");
        let target = history
            .iter()
            .find(|row| row.target.conversation == later)
            .unwrap()
            .target;
        assert_eq!(target.document, Some(first_tab.0));
        let visible = controls(app.host.editor_state(), W, H);
        assert_eq!(
            visible
                .iter()
                .filter(|row| matches!(row.action, Action::History(_)))
                .count(),
            5
        );
        assert!(!visible
            .iter()
            .any(|row| row.action == Action::History(target)));
        super::super::strip_input_tests::read_only_capture(
            &mut app,
            "OPENPENCIL_WELCOME_QA_DIR",
            "08-new-chat-history.png",
        );
        press(&mut app, Action::MoreHistory);
        let tree = app.host.accessibility_tree_update(W, H);
        assert!(tree
            .nodes
            .iter()
            .any(|(_, node)| node.label() == Some(later_title.as_str())
                && node.description()
                    == Some("chat-choreography · Pen-Default-Camera-Scratch.pen")));
        press(&mut app, Action::History(target));
        assert!(app.drain_editor_file_action());
        assert_eq!(app.current_path.as_ref(), Some(&first));
        assert_eq!(app.host.editor_state().chat.instance_id(), later);
        assert_eq!(
            app.host.editor_state().chat.input.text(),
            "retained camera draft"
        );
        assert_eq!(
            app.host.editor_state().chat.messages[0].content,
            "Create two frames"
        );
        assert!(!app.host.editor_state().editor_ui.welcome.landing);

        // A turn in an older conversation brings that conversation to the top.
        app.host.editor_state_mut().chat.switch_to(0);
        assert_eq!(send(&mut app, "Continue with the checkpoints"), original);
        app.new_chat_tab();
        app.sync_document_tab_view();
        assert_eq!(
            app.host.editor_state().editor_ui.welcome.history[0]
                .target
                .conversation,
            original
        );
        // A closed or reset conversation cannot reopen a different tab reusing its former index.
        app.host.editor_state_mut().chat.close_tab(1);
        assert!(!app.open_chat_history(target));
        assert!(app.host.editor_state().editor_ui.welcome.landing);
        assert!(!app
            .host
            .editor_state()
            .editor_ui
            .welcome
            .history
            .iter()
            .any(|row| row.target == target));
    }
    fn verify_restored_send(app: &mut DesktopApp) {
        use op_editor_core::{
            AgentProvider, BuiltinAgentConfig, BuiltinAgentKind, BuiltinAgentPresetKey, ModelEntry,
        };
        use std::time::{Duration, Instant};
        let sse = concat!(
            "data: {\"choices\":[{\"delta\":{\"content\":\"The table shows daily usage.\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
            "data: [DONE]\n\n",
        );
        let (url, request) = crate::image_generate_host::test_support::capture_http_request(
            "text/event-stream",
            sse,
        );
        let state = app.host.editor_state_mut();
        state
            .editor_ui
            .agent_settings
            .builtin_agents
            .push(BuiltinAgentConfig {
                id: "history-local".into(),
                preset: BuiltinAgentPresetKey::Custom,
                display_name: "Local history test".into(),
                kind: BuiltinAgentKind::OpenAiCompat,
                api_key: "local-only".into(),
                models: vec!["history-model".into()],
                base_url: url,
                enabled: true,
            });
        state.chat.available_models = vec![ModelEntry::builtin(
            AgentProvider::ClaudeCode,
            "history-local",
            "builtin:history-local:history-model",
            "Local history test",
        )];
        state.chat.selected_model = 0;
        state.chat.focus_input_at_end(100);
        assert!(app.host.apply_send());
        let (mut chat, mut design) = (None, None);
        assert!(crate::chat_session::launch_if_pending(
            &mut app.host,
            &mut chat,
            &mut design
        ));
        assert!(
            chat.is_some() && design.is_none(),
            "expected the ordinary conversation route"
        );
        let deadline = Instant::now() + Duration::from_secs(10);
        while chat.is_some() {
            crate::chat_session::pump(&mut app.host, &mut chat, None, None, (W, H));
            assert!(
                Instant::now() < deadline,
                "local streamed response timed out"
            );
            std::thread::sleep(Duration::from_millis(3));
        }
        let request = request
            .recv_timeout(Duration::from_secs(1))
            .expect("model received the HTTP request");
        let sent = request["messages"].as_array().unwrap();
        let conversation: Vec<_> = sent
            .iter()
            .filter(|m| matches!(m["role"].as_str(), Some("user" | "assistant")))
            .collect();
        assert_eq!(conversation.len(), 3);
        for (message, expected) in conversation.iter().zip([
            "Review the dashboard",
            "The overview uses three cards.",
            "What does the usage table show?",
        ]) {
            assert!(
                message["content"].to_string().contains(expected),
                "{message}"
            );
        }
        let answer = app.host.editor_state().chat.messages.last().unwrap();
        assert_eq!(answer.content, "The table shows daily usage.");
        assert!(!answer.streaming);
    }

    #[test]
    fn welcome_archived_chat_reopens_after_close_and_restart_with_original_draft() {
        let tmp = tempfile::tempdir().unwrap();
        let profile = tmp.path().join("private-profile");
        let a = tmp.path().join("chat-choreography/Camera.pen");
        let b = tmp.path().join("pen/Overview.pen");
        fixture(&a);
        fixture(&b);
        let original = std::fs::read(&a).unwrap();
        let selected;
        let older;
        {
            let mut first = DesktopApp::new_with_history_root(Some(a.clone()), Some(&profile));
            assert!(first.apply_initial_file());
            older = send(&mut first, "Keep these original notes");
            first.new_chat_tab();
            send(&mut first, "Review the dashboard");
            first
                .host
                .editor_state_mut()
                .chat
                .messages
                .last_mut()
                .unwrap()
                .content = "The overview uses three cards.".into();
            first
                .host
                .editor_state_mut()
                .chat
                .set_input_text("What does the usage table show?");
            assert!(first.open_document_tab(b.clone()));
            send(&mut first, "Check the overview");
            assert!(first.close_document_tab(first.document_tabs.parked_path(&a).unwrap()));
            first.new_chat_tab();
            first.sync_document_tab_view();
            selected = first
                .host
                .editor_state()
                .editor_ui
                .welcome
                .history
                .iter()
                .find(|row| {
                    row.title == "Review the dashboard" || row.title.starts_with("Review the dash")
                })
                .unwrap()
                .target;
            assert!(selected.document.is_none());
            press(&mut first, Action::History(selected));
            assert!(first.drain_editor_file_action());
            assert!(same_path(first.current_path.as_deref().unwrap(), &a));
            assert_eq!(
                first.host.editor_state().chat.input.text(),
                "What does the usage table show?"
            );
            first.flush_chat_history_on_exit();
        }
        assert_eq!(std::fs::read(&a).unwrap(), original);
        let mut again = DesktopApp::new_with_history_root(None, Some(&profile));
        again.viewport_width = W;
        again.viewport_height = H;
        again.host.show_new_chat_landing();
        again.sync_document_tab_view();
        let history = &again.host.editor_state().editor_ui.welcome.history;
        assert_eq!(history.len(), 3);
        assert!(again.host.editor_state().editor_ui.welcome.history_today);
        assert!(history.iter().all(|row| row.target.document.is_none()));
        assert!(history.iter().any(|row| row.source == "pen · Overview.pen"));
        assert!(history
            .iter()
            .any(|row| row.target == selected && row.source == "chat-choreography · Camera.pen"));
        super::super::strip_input_tests::read_only_capture(
            &mut again,
            "OPENPENCIL_WELCOME_QA_DIR",
            "08-new-chat-restarted.png",
        );
        press(&mut again, Action::History(selected));
        assert!(again.drain_editor_file_action());
        assert!(same_path(again.current_path.as_deref().unwrap(), &a));
        let state = again.host.editor_state_mut();
        assert_ne!(state.chat.instance_id(), older);
        assert_eq!(state.chat.messages[0].content, "Review the dashboard");
        assert_eq!(
            state.chat.messages[1].content,
            "The overview uses three cards."
        );
        assert_eq!(state.chat.input.text(), "What does the usage table show?");
        verify_restored_send(&mut again);
        let index = again.host.editor_state().chat.active_index();
        again.close_chat_tab(index);
        again.flush_chat_history_on_exit();
        drop(again);
        let mut third = DesktopApp::new_with_history_root(None, Some(&profile));
        third.host.show_new_chat_landing();
        third.sync_document_tab_view();
        let remaining = &third.host.editor_state().editor_ui.welcome.history;
        assert_eq!(remaining.len(), 2);
        assert!(!remaining.iter().any(|row| row.target == selected));
        assert_eq!(std::fs::read(&a).unwrap(), original);
    }

    #[test]
    fn welcome_archived_missing_file_and_unsaved_documents_do_not_open_another_document() {
        let tmp = tempfile::tempdir().unwrap();
        let profile = tmp.path().join("profile");
        let file = tmp.path().join("original/Design.pen");
        let moved = tmp.path().join("relocated/Renamed.pen");
        fixture(&file);
        let mut empty = DesktopApp::new_with_history_root(None, Some(&profile));
        empty.host.show_new_chat_landing();
        empty.sync_document_tab_view();
        assert!(empty
            .host
            .editor_state()
            .editor_ui
            .welcome
            .history
            .is_empty());
        assert!(!empty.host.editor_state().editor_ui.welcome.history_today);
        drop(empty);
        let mut app = DesktopApp::new_with_history_root(Some(file.clone()), Some(&profile));
        assert!(app.apply_initial_file());
        send(&mut app, "Review original colors");
        app.host.editor_state_mut().chat.last_user_turn_order =
            (chrono::Utc::now() - chrono::TimeDelta::days(3)).timestamp_micros() as u64;
        assert!(app.new_document_tab());
        send(&mut app, "An untitled conversation");
        app.flush_chat_history_on_exit();
        drop(app);
        std::fs::create_dir_all(moved.parent().unwrap()).unwrap();
        std::fs::rename(&file, &moved).unwrap();
        let mut app = DesktopApp::new_with_history_root(None, Some(&profile));
        app.host.show_new_chat_landing();
        app.sync_document_tab_view();
        let rows = &app.host.editor_state().editor_ui.welcome.history;
        assert_eq!(rows.len(), 1);
        assert!(!app.host.editor_state().editor_ui.welcome.history_today);
        let target = rows[0].target;
        press(&mut app, Action::History(target));
        assert!(app.drain_editor_file_action());
        assert!(app.host.editor_state().editor_ui.welcome.landing);
        assert!(app.current_path.is_none());
        assert!(app
            .host
            .editor_state()
            .editor_ui
            .welcome
            .history_error
            .as_deref()
            .is_some_and(|msg| msg.contains("Design.pen")));
        #[cfg(unix)]
        {
            // The CLI accepts a relative path. It must share a single history
            // entry with the same source subsequently selected from a file dialog.
            let cwd = std::env::current_dir().unwrap();
            let mut relative = PathBuf::new();
            for _ in cwd.ancestors().skip(1) {
                relative.push("..");
            }
            relative.push(moved.strip_prefix("/").unwrap());
            assert!(app.open_document_tab(relative));
            assert_eq!(
                app.host.editor_state().chat.messages[0].content,
                "Review original colors"
            );
            app.new_chat_tab();
            app.sync_document_tab_view();
            let rows = &app.host.editor_state().editor_ui.welcome.history;
            assert_eq!(
                rows.len(),
                1,
                "relative and saved path refer to one conversation"
            );
            let target = rows[0].target;
            assert!(target.document.is_some());
            press(&mut app, Action::History(target));
            assert!(app.drain_editor_file_action());
            app.host.editor_state_mut().chat.new_chat();
            assert!(app.drain_new_chat());
            app.flush_chat_history_on_exit();
            assert!(std::fs::read_dir(profile.join("chat-history"))
                .unwrap()
                .next()
                .is_none());
        }
    }
}
