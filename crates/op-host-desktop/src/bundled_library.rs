//! Explicit desktop entry for a compiled-in, editable-format pattern library.

use op_editor_core::{EditorState, Locale};
use op_host_services::doc_io::{
    load_editor_state_from_source, preserve_app_preferences, DocIoError,
};

use crate::DesktopApp;

const STARTER_LIBRARY: &str = include_str!("../assets/starter-library.op");

fn load_starter_library(locale: Locale) -> Result<EditorState, DocIoError> {
    load_editor_state_from_source(STARTER_LIBRARY, locale).map(EditorState::into_bundled_library)
}

impl DesktopApp {
    /// Save As writes a separate ordinary document. Once the writer
    /// acknowledges that exact source lifetime, use the real Open path to
    /// mount the copy and leave this library and its transcript in its tab.
    pub(crate) fn finish_bundled_library_copy(
        &mut self,
        path: std::path::PathBuf,
        open_copy: bool,
    ) {
        if open_copy
            && !self.save_session.is_active()
            && !self.active_tab_has_background_work()
            && self.open_document_tab(path.clone())
        {
            return;
        }
        // Never cancel a legitimate running Chat turn just to change tabs.
        crate::settings_io::touch_recent(&mut self.host, &path);
        self.host.editor_state_mut().editor_ui.show_toast(
            "bundledLibrary.copySaved",
            Vec::new(),
            op_editor_core::editor_toast::EditorToastLevel::Info,
            self.clock_start.elapsed().as_millis() as u64,
        );
        self.sync_document_tab_view();
        self.host.mark_editor_state_dirty();
    }

    pub(crate) fn open_bundled_library(&mut self) -> bool {
        if self.host.editor_state().is_bundled_library() {
            return self.close_document_home();
        }
        if !self.prepare_document_tab_exchange() {
            return false;
        }
        let existing = self.document_tabs.slots.iter().find_map(|slot| {
            slot.parked
                .as_ref()
                .filter(|tab| tab.state.is_bundled_library())
                .map(|_| slot.id)
        });
        if let Some(id) = existing {
            return self.exchange_with_parked_document(id);
        }
        let previous = self.host.editor_state();
        let locale = previous.editor_ui.locale;
        let mut state = match load_starter_library(locale) {
            Ok(state) => state,
            Err(error) => {
                crate::persistence::show_error_dialog_public(
                    &self.host,
                    op_host_services::doc_io::ErrorKind::Open,
                    None,
                    &error.to_string(),
                );
                return false;
            }
        };
        preserve_app_preferences(previous, &mut state);
        state.editor_ui.window_fullscreen = previous.editor_ui.window_fullscreen;
        state.editor_ui.home.hide();
        state.editor_ui.enter_chat_tab();
        state.editor_ui.file_name_display =
            Some(op_i18n::translate(locale, "bundledLibrary.title").to_owned());
        // The source is embedded bytes, not a file-system binding. A
        // saved copy can never overwrite it or masquerade as the library.
        if !self.install_new_document_tab(state, None, None) {
            return false;
        }
        crate::persistence::finish_document_open(&mut self.host, false, false);
        self.host
            .fit_content_to_viewport(self.viewport_width, self.viewport_height);
        self.mark_document_saved();
        self.sync_document_tab_view();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_core::{CollabConnectionPhase, EditorCommand, FileAction, NodeId, PenNodeExt};

    #[test]
    fn bundled_source_has_real_components_but_a_normal_open_is_editable() {
        let library = load_starter_library(Locale::EnUs).expect("embedded library loads");
        let ordinary = load_editor_state_from_source(STARTER_LIBRARY, Locale::EnUs).unwrap();
        assert!(library.is_bundled_library());
        assert!(!ordinary.is_bundled_library());
        assert_eq!(library.doc, ordinary.doc);
        for id in [
            "starter-status",
            "starter-button",
            "starter-row",
            "starter-dialog",
        ] {
            assert!(
                library.components.find_by_id(&NodeId::new(id)).is_some(),
                "{id}"
            );
        }
        let instance = op_editor_core::walkers::find_node(
            library.active_children(),
            &NodeId::new("starter-row-harbor"),
        )
        .unwrap();
        let jian_ops_schema::node::PenNode::Ref(node) = instance else {
            panic!("the Harbor example must remain an instance");
        };
        assert_eq!(node.target, "starter-row");
    }

    #[test]
    fn bundled_file_action_parks_document_and_save_as_reopens_an_editable_copy() {
        crate::test_config_root::guard_user_config();
        let scratch = tempfile::tempdir().unwrap();
        let copy = scratch.path().join("library-copy.op");
        let mut app = DesktopApp::new(None);
        assert!(app.new_document_tab());
        let original = app.host.editor_state().doc.clone();
        let original_tab = app.document_tabs.active.unwrap();

        let file_menu = op_editor_ui::widgets::file_menu::FileMenu::from_editor_ui(
            &app.host.editor_state().editor_ui,
            0,
        );
        let action = file_menu
            .choice_for_row(4)
            .and_then(|choice| choice.file_action());
        assert_eq!(action, Some(FileAction::OpenBundledLibrary));
        assert_eq!(
            app.dispatch_document_tab_action(action.unwrap()),
            Some(true)
        );
        let library_tab = app.document_tabs.active.unwrap();
        assert_ne!(library_tab, original_tab);
        let library = app.host.editor_state();
        assert!(library.editor_ui.professional_canvas_visible());
        assert!(library.editor_ui.chat_tab_available());
        assert!(library.is_bundled_library());
        assert!(!library.is_dirty());
        assert_eq!(library.editor_ui.collab.phase, CollabConnectionPhase::Idle);
        let pristine = library.doc.clone();
        assert!(app.current_path.is_none());
        assert!(!app.request_background_save());
        assert!(!app.save_session.is_active());

        assert!(!app.request_background_save_as_with(|_| None));
        assert!(app.host.editor_state().is_bundled_library());
        assert!(app.request_background_save_as_with(|_| Some(copy.clone())));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !app.poll_background_save() {
            assert!(
                std::time::Instant::now() < deadline,
                "Save As did not settle"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(copy.is_file());
        assert_eq!(app.current_path.as_deref(), Some(copy.as_path()));
        assert_ne!(app.document_tabs.active, Some(library_tab));
        let state = app.host.editor_state_mut();
        assert!(!state.is_bundled_library());
        assert!(state.apply(EditorCommand::SetNodeName {
            node_id: NodeId::new("starter-overview"),
            name: "My field notes".into(),
        }));
        assert_eq!(
            state.active_children()[0].base().name.as_deref(),
            Some("My field notes")
        );
        assert!(app.request_background_save());
        assert!(app.finish_background_saves());
        let saved = std::fs::read_to_string(&copy).unwrap();
        let reopened = load_editor_state_from_source(&saved, Locale::EnUs).unwrap();
        assert!(!reopened.is_bundled_library());
        assert_eq!(
            reopened.active_children()[0].base().name.as_deref(),
            Some("My field notes")
        );

        assert_eq!(
            app.dispatch_document_tab_action(FileAction::OpenBundledLibrary),
            Some(true)
        );
        assert_eq!(app.document_tabs.active, Some(library_tab));
        assert_eq!(app.host.editor_state().doc, pristine);
        assert!(app.host.editor_state().is_bundled_library());
        assert!(app.current_path.is_none());
        assert_eq!(
            app.dispatch_document_tab_action(FileAction::ActivateDocumentTab(original_tab)),
            Some(true)
        );
        assert_eq!(app.host.editor_state().doc, original);
    }
}
