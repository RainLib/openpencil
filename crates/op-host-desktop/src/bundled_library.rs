//! Explicit desktop entry for a compiled-in, editable-format pattern library.

use op_editor_core::{EditorState, Locale};
use op_host_services::doc_io::{
    load_editor_state_from_source, preserve_app_preferences, DocIoError,
};

use super::bundled_comment_file::FileBinding;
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
        self.open_bundled_library_with(FileBinding::new)
    }

    fn open_bundled_library_with(
        &mut self,
        bind: impl FnOnce(op_editor_core::BundledLibraryId) -> FileBinding,
    ) -> bool {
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
        let id = state
            .bundled_library_id()
            .expect("catalogue source has trusted identity");
        let mut comments = bind(id);
        super::bundled_comments::load(&mut state, &mut comments);
        // The source is embedded bytes, not a file-system binding. A
        // saved copy can never overwrite it or masquerade as the library.
        if !self.install_new_document_tab(state, None, None) {
            return false;
        }
        let tab = self
            .document_tabs
            .active
            .expect("just installed the library tab");
        self.document_tabs
            .slot(tab)
            .expect("active library slot")
            .bundled_comments = Some(comments);
        crate::persistence::finish_document_open(&mut self.host, false, false);
        if !self
            .host
            .focus_bundled_catalog(self.viewport_width, self.viewport_height)
        {
            self.host
                .fit_content_to_viewport(self.viewport_width, self.viewport_height);
        }
        self.mark_document_saved();
        self.sync_document_tab_view();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jian_ops_schema::node::{PenNode, RefNode};
    use op_config_store::ConfigStore;
    use op_editor_core::{
        comment_ui, comments::CommentLookup, component_variants::ComponentVariantSet, walkers,
        BundledCommentStatus, CollabConnectionPhase, EditorCommand, FileAction, NodeId, PenNodeExt,
    };

    fn open_in_profile(app: &mut DesktopApp, root: &std::path::Path) -> bool {
        app.open_bundled_library_with(|id| FileBinding::for_test(id, ConfigStore::at(root)))
    }

    fn post_library_note(app: &mut DesktopApp, text: &str) {
        let state = app.host.editor_state_mut();
        let anchor = comment_ui::comment_anchor_at(state, None, [40.0, 60.0]);
        comment_ui::begin_comment_draft(state, anchor);
        comment_ui::comment_insert_str(state, text, 1);
        assert_eq!(comment_ui::comment_submit(state, 1), Some(Ok(true)));
    }

    fn catalog_button(state: &EditorState) -> &RefNode {
        let node =
            walkers::find_node(state.active_children(), &NodeId::new("cat-action-demo")).unwrap();
        let PenNode::Ref(reference) = node else {
            panic!("the editable demonstration must remain a Ref");
        };
        assert!(reference.children.is_none());
        reference
    }

    #[test]
    fn bundled_catalog_exposes_document_masters_and_resolves_real_instances() {
        let library = load_starter_library(Locale::EnUs).unwrap();
        assert!(library.validate().is_ok());
        assert_eq!(library.active_page_background_color(), Some("#F5F5F5"));
        assert_eq!(library.active_children()[0].id_str(), "starter-overview");
        assert_eq!(library.active_children()[1].id_str(), "starter-catalog");
        assert_eq!(library.comment_page_of_node("starter-row-harbor"), Some(0));

        let origins: Vec<_> = library.components.document_origins(&library.doc).collect();
        assert_eq!(origins.len(), 27);
        for (id, name) in [
            ("cat-table", "Tables / Records table"),
            ("cat-card", "Cards / Record summary"),
            ("cat-field", "Forms / Text field"),
            ("cat-modal", "Dialogs / Form modal"),
        ] {
            assert!(origins.iter().any(|(origin, node)| {
                origin.as_str() == id
                    && node.base().name.as_deref() == Some(name)
                    && matches!(node, PenNode::Frame(frame) if frame.reusable == Some(true))
            }));
        }
        for (id, axis) in [
            ("cat-surface-set", "Treatment"),
            ("cat-alert-set", "Tone"),
            ("cat-action-set", "Style"),
        ] {
            let group = walkers::find_node(library.active_children(), &NodeId::new(id)).unwrap();
            let set = ComponentVariantSet::from_group(group).unwrap();
            assert_eq!(set.axes[0].name, axis);
            assert!(set.members.iter().all(|member| library
                .components
                .is_document_backed(&NodeId::new(&member.component_id))));
        }

        let map =
            walkers::find_node(library.active_children(), &NodeId::new("cat-record-map")).unwrap();
        assert!(matches!(map, PenNode::Ref(reference) if reference.target == "cat-record-row"));
        let resolved = op_editor_core::ref_resolve::resolve_refs_for_canvas_roots_with_components(
            library.active_children(),
            &library.components,
            &library.doc,
        );
        for (id, expected) in [
            ("cat-record-map", ["Route map", "Review"]),
            ("cat-record-row", ["Dock survey", "Ready"]),
        ] {
            let node = walkers::find_node(&resolved, &NodeId::new(id)).unwrap();
            let json = serde_json::to_value(node).unwrap();
            assert_eq!(json["children"][0]["content"], expected[0]);
            assert_eq!(json["children"][1]["content"], expected[1]);
        }
        assert_eq!(catalog_button(&library).target, "cat-action-primary");
        assert!(!library.is_editable(&NodeId::new("cat-action-demo")));
    }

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
    fn bundled_catalog_camera_frames_the_lane_and_keeps_parked_navigation() {
        crate::test_config_root::guard_user_config();
        let profile = tempfile::tempdir().unwrap();
        let mut app = DesktopApp::new(None);
        app.viewport_width = 1280.0;
        app.viewport_height = 1130.0;
        assert!(open_in_profile(&mut app, profile.path()));
        let opened = app.host.editor_state().viewport;
        assert_eq!(opened.zoom, 0.4);
        assert!((opened.pan_x - 438.4).abs() < 0.01, "{opened:?}");
        assert!((opened.pan_y + 339.1).abs() < 0.01, "{opened:?}");
        assert!(!app.host.editor_state().is_dirty());
        let navigated = op_editor_core::Viewport {
            pan_x: 275.0,
            pan_y: -528.0,
            zoom: 0.55,
        };
        app.host.editor_state_mut().viewport = navigated;
        app.host.mark_editor_state_dirty();
        assert!(app.new_document_tab());
        assert!(open_in_profile(&mut app, profile.path()));
        assert_eq!(app.host.editor_state().viewport, navigated);

        let other_profile = tempfile::tempdir().unwrap();
        let mut narrow = DesktopApp::new(None);
        narrow.viewport_width = 640.0;
        narrow.viewport_height = 760.0;
        assert!(open_in_profile(&mut narrow, other_profile.path()));
        let small = narrow.host.editor_state().viewport;
        assert!((0.20..0.4).contains(&small.zoom), "{small:?}");
        assert!((small.pan_x + 740.0 * small.zoom - 628.0).abs() < 0.02);
    }

    #[test]
    fn bundled_comments_stay_with_library_tab_and_out_of_save_as_copy() {
        crate::test_config_root::guard_user_config();
        let scratch = tempfile::tempdir().unwrap();
        let copy = scratch.path().join("library-copy.op");
        let profile = scratch.path().join("profile");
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
        // The real File action invokes this same mount path with the app profile.
        assert!(open_in_profile(&mut app, &profile));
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

        const LOCAL_NOTE: &str = "Profile-local starter feedback";
        post_library_note(&mut app, LOCAL_NOTE);
        assert!(app.pump_bundled_comments());
        assert_eq!(
            app.host.editor_state().bundled_comment_status(),
            Some(BundledCommentStatus::Saved)
        );
        assert_eq!(app.host.editor_state().doc, pristine);
        assert!(!app.host.editor_state().is_dirty());
        comment_ui::comment_insert_str(app.host.editor_state_mut(), "A parked, unsent reply", 2);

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
        let saved = std::fs::read_to_string(&copy).unwrap();
        assert!(!saved.contains(LOCAL_NOTE));
        assert!(!saved.contains("A parked, unsent reply"));
        assert!(!saved.contains("openpencil-starter"));
        let state = app.host.editor_state_mut();
        assert!(!state.is_bundled_library());
        assert!(state.review_comments().is_empty());
        assert!(state.editor_ui.comments.input.text().is_empty());
        assert_eq!(state.doc.comments, pristine.comments);
        // Only the mounted copy can switch the authored variant. Its label
        // override should follow the paired descendant into the new master.
        assert!(state
            .components
            .is_document_backed(&NodeId::new("cat-action-primary")));
        assert_eq!(catalog_button(state).target, "cat-action-primary");
        state.set_single_selection(NodeId::new("cat-action-demo"));
        assert!(state.set_instance_variant_axis(0, 1));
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
        assert_eq!(reopened.active_page_background_color(), Some("#F5F5F5"));
        let button = catalog_button(&reopened);
        assert_eq!(button.target, "cat-action-outline");
        let overrides = button.descendants.as_ref().unwrap();
        assert_eq!(
            overrides["cat-action-outline-label"]["content"],
            "Add record"
        );
        assert!(!overrides.contains_key("cat-action-primary-label"));

        assert_eq!(
            app.dispatch_document_tab_action(FileAction::OpenBundledLibrary),
            Some(true)
        );
        assert_eq!(app.document_tabs.active, Some(library_tab));
        assert_eq!(app.host.editor_state().doc, pristine);
        assert!(app.host.editor_state().is_bundled_library());
        assert_eq!(
            app.host.editor_state().review_comments()[0].messages[0].text,
            LOCAL_NOTE
        );
        assert_eq!(
            app.host.editor_state().editor_ui.comments.input.text(),
            "A parked, unsent reply"
        );
        assert!(app.current_path.is_none());
        assert_eq!(
            app.dispatch_document_tab_action(FileAction::ActivateDocumentTab(original_tab)),
            Some(true)
        );
        assert_eq!(app.host.editor_state().doc, original);
        assert!(app.host.editor_state().review_comments().is_empty());
        assert!(app.close_document_tab(library_tab));
        assert!(open_in_profile(&mut app, &profile));
        assert_ne!(app.document_tabs.active, Some(library_tab));
        let library = app.host.editor_state();
        assert_eq!(library.review_comments()[0].messages[0].text, LOCAL_NOTE);
        assert!(library.editor_ui.comments.input.text().is_empty());
        assert_eq!(library.doc, pristine);
    }

    #[test]
    fn bundled_comments_report_load_and_save_failure_and_keep_a_parked_dirty_buffer() {
        crate::test_config_root::guard_user_config();
        let scratch = tempfile::tempdir().unwrap();
        let sidecar = scratch.path().join("bundled-comments-starter.json");
        let mut app = DesktopApp::new(None);
        assert!(app.new_document_tab());
        let other = app.document_tabs.active.unwrap();
        std::fs::write(&sidecar, b"{").unwrap();
        assert!(open_in_profile(&mut app, scratch.path()));
        let library = app.document_tabs.active.unwrap();
        assert_eq!(
            app.host.editor_state().bundled_comment_status(),
            Some(BundledCommentStatus::LoadFailed)
        );
        assert!(!app.pump_bundled_comments());
        assert_eq!(std::fs::read(&sidecar).unwrap(), b"{");

        std::fs::remove_file(&sidecar).unwrap();
        app.host
            .editor_state_mut()
            .request_bundled_comment_refresh();
        assert!(app.pump_bundled_comments());
        assert_eq!(
            app.host.editor_state().bundled_comment_status(),
            Some(BundledCommentStatus::Saved)
        );
        post_library_note(&mut app, "Do not discard this");
        std::fs::write(&sidecar, b"{").unwrap();
        assert!(app.pump_bundled_comments());
        assert_eq!(
            app.host.editor_state().bundled_comment_status(),
            Some(BundledCommentStatus::SaveFailed)
        );
        assert!(!app.pump_bundled_comments(), "do not retry every redraw");
        assert!(!app.host.editor_state().is_dirty());
        let tab_edited = |app: &DesktopApp| {
            app.host
                .editor_state()
                .editor_ui
                .document_tabs
                .as_ref()
                .unwrap()
                .tabs
                .iter()
                .find(|tab| tab.id == library)
                .unwrap()
                .edited
        };
        assert!(tab_edited(&app));
        assert_eq!(
            app.dispatch_document_tab_action(FileAction::ActivateDocumentTab(other)),
            Some(true)
        );
        assert!(!app.confirm_bundled_comments_close_with(library, |_| false));
        assert!(app.host.editor_state().review_comments().is_empty());
        assert!(tab_edited(&app));
        assert_eq!(std::fs::read(&sidecar).unwrap(), b"{");

        assert_eq!(
            app.dispatch_document_tab_action(FileAction::OpenBundledLibrary),
            Some(true)
        );
        assert_eq!(app.document_tabs.active, Some(library));
        assert_eq!(
            app.host.editor_state().review_comments()[0].messages[0].text,
            "Do not discard this"
        );
        std::fs::remove_file(&sidecar).unwrap();
        app.host
            .editor_state_mut()
            .request_bundled_comment_refresh();
        assert!(app.pump_bundled_comments());
        assert_eq!(
            app.host.editor_state().bundled_comment_status(),
            Some(BundledCommentStatus::Saved)
        );
        assert!(!tab_edited(&app));
        assert!(sidecar.is_file());
    }
}
