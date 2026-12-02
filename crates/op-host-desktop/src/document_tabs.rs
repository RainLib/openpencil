//! Own live document sessions in one desktop window. Inactive tabs keep an
//! EditorState, not a saved path, a recent-file entry or a second renderer.

use std::path::{Path, PathBuf};

use op_editor_core::editor_ui_state::document_tabs::{
    DocumentTab, DocumentTabId, DocumentTabStrip,
};
use op_editor_core::{EditorState, FileAction};
use op_host_services::doc_io::linked_pen::{LinkedPenSession, LinkedPenSessionError};
use op_host_services::doc_io::{preserve_app_preferences, set_file_name_display, ErrorKind};

use crate::{message_dialog, persistence, DesktopApp};

#[path = "document_tabs/bundled_comment_file.rs"]
mod bundled_comment_file;
#[path = "document_tabs/bundled_comments.rs"]
mod bundled_comments;
#[path = "bundled_library.rs"]
mod bundled_library;
#[path = "document_tabs/chat_archive.rs"]
mod chat_archive;
#[path = "document_tabs/chat_history.rs"]
mod chat_history;
#[path = "document_tabs/linked_library_picker.rs"]
mod linked_library_picker;
#[path = "document_tabs/linked_pen.rs"]
mod linked_pen;
#[path = "document_tabs/strip_input.rs"]
mod strip_input;
#[cfg(test)]
#[path = "document_tabs/strip_input_tests.rs"]
mod strip_input_tests;
#[path = "document_tabs/strip_motion.rs"]
mod strip_motion;

struct ParkedDocument {
    state: Box<EditorState>,
    path: Option<PathBuf>,
}

struct DocumentSlot {
    id: DocumentTabId,
    /// Empty for the active slot, whose state and binding live in DesktopApp.
    parked: Option<ParkedDocument>,
    /// Native bytes and library bindings never enter editor state or history.
    linked_pen: Option<LinkedPenSession>,
    bundled_comments: Option<bundled_comment_file::FileBinding>,
}

impl DocumentSlot {
    fn state<'a>(&'a self, live: &'a EditorState) -> &'a EditorState {
        self.parked.as_ref().map_or(live, |tab| tab.state.as_ref())
    }

    fn is_dirty(&self, live: &EditorState, path: Option<&Path>) -> bool {
        let path = self.parked.as_ref().map_or(path, |tab| tab.path.as_deref());
        self.state(live).is_dirty()
            || self.linked_pen.as_ref().is_some_and(|session| {
                Some(session.path()) == path && session.has_pending_library_links()
            })
    }

    fn edited_in_tab(&self, live: &EditorState, path: Option<&Path>) -> bool {
        self.is_dirty(live, path)
            || self
                .state(live)
                .bundled_comment_status()
                .is_some_and(op_editor_core::BundledCommentStatus::has_unsaved_edits)
    }
}

pub(crate) struct DesktopDocumentTabs {
    archive: chat_archive::ChatArchive,
    slots: Vec<DocumentSlot>,
    active: Option<DocumentTabId>,
    next_id: u32,
    link_picker: linked_library_picker::LinkPicker,
    interaction: Option<strip_motion::TabStripInteraction>,
    middle_pressed: Option<DocumentTabId>,
}

impl DesktopDocumentTabs {
    pub(crate) fn new(has_document: bool, history_root: Option<&Path>) -> Self {
        let mut tabs = Self {
            archive: history_root.map_or_else(
                chat_archive::ChatArchive::user,
                chat_archive::ChatArchive::load,
            ),
            slots: Vec::new(),
            active: None,
            next_id: 1,
            link_picker: Default::default(),
            interaction: None,
            middle_pressed: None,
        };
        if has_document {
            tabs.add_active();
        }
        tabs
    }

    fn add_active(&mut self) {
        let id = DocumentTabId(self.next_id);
        self.next_id = self
            .next_id
            .checked_add(1)
            .expect("document tab identity exhausted");
        self.slots.push(DocumentSlot {
            id,
            parked: None,
            linked_pen: None,
            bundled_comments: None,
        });
        self.active = Some(id);
    }

    fn slot(&mut self, id: DocumentTabId) -> Option<&mut DocumentSlot> {
        self.slots.iter_mut().find(|slot| slot.id == id)
    }

    fn park_active(&mut self, state: Box<EditorState>, path: Option<PathBuf>) {
        if let Some(slot) = self.active.and_then(|id| self.slot(id)) {
            debug_assert!(slot.parked.is_none());
            // Other document-replacement routes can leave this slot mounted
            // while detaching its path (e.g. an import into the workspace).
            if slot
                .linked_pen
                .as_ref()
                .is_some_and(|pen| Some(pen.path()) != path.as_deref())
            {
                slot.linked_pen = None;
            }
            slot.parked = Some(ParkedDocument { state, path });
        }
    }

    fn parked_path(&self, path: &Path) -> Option<DocumentTabId> {
        self.slots.iter().find_map(|slot| {
            slot.parked
                .as_ref()
                .and_then(|tab| tab.path.as_deref())
                .filter(|other| same_path(path, other))
                .map(|_| slot.id)
        })
    }
}

fn same_path(a: &Path, b: &Path) -> bool {
    a == b
        || a.canonicalize()
            .ok()
            .zip(b.canonicalize().ok())
            .is_some_and(|(a, b)| a == b)
}

fn file_title(state: &EditorState, locale: op_i18n::Locale) -> &str {
    state
        .editor_ui
        .file_name_display
        .as_deref()
        .unwrap_or_else(|| op_i18n::translate(locale, "common.untitled"))
}

/// Home and native modal focus belong to the window, not an inactive tab.
fn clear_departed_chrome(state: &mut EditorState) {
    let ui = &mut state.editor_ui;
    ui.welcome.landing = false;
    ui.welcome.history.clear();
    ui.welcome.history_scroll = 0.;
    ui.welcome.workspace_name = None;
    ui.document_tabs = None;
    ui.document_tab_scroll_x = 0.0;
    ui.document_tab_presentation = None;
    ui.home.hide();
    ui.left_assets.cancel_component_placement();
    ui.left_assets.set_link_picker(None);
    ui.slides_panel.clear_pointer();
    ui.editor_navigation.browser_presentation.clear_request();
    ui.home.dashboard = Default::default();
    ui.file_menu_open = false;
    ui.file_menu_return_focus = false;
    ui.pending_file_action = None;
    ui.pressed_button = None;
    ui.topbar_button_hover = None;
    ui.dismiss_top_bar_tip();
    ui.comments.list_menu_open = false;
    ui.comments.clear_hit_cache();
    state.chat.focused = false;
}

impl DesktopApp {
    /// The saved bindings OpenPencil already owns. This does not enumerate
    /// the filesystem, and untitled/library tabs do not invent file paths.
    pub(crate) fn chat_document_bindings(&self) -> impl Iterator<Item = (u32, &Path)> {
        self.document_tabs.slots.iter().filter_map(|slot| {
            let path = if self.document_tabs.active == Some(slot.id) {
                self.current_path.as_deref()
            } else {
                slot.parked.as_ref().and_then(|tab| tab.path.as_deref())
            }?;
            Some((slot.id.0, path))
        })
    }

    /// Publish actual tab identities only. A clean redraw with the same
    /// names and dirty bits does not allocate or invalidate any scene.
    pub(crate) fn sync_document_tab_view(&mut self) {
        if self.document_tabs.active.is_none() && !self.host.home_visible() {
            self.document_tabs.add_active();
        }
        self.sync_linked_library_picker();
        crate::chat_attachment::sync_mention_sources(self);
        self.sync_welcome_history();
        let state = self.host.editor_state();
        let active = self.document_tabs.active;
        let slots = &self.document_tabs.slots;
        let path = self.current_path.as_deref();
        let locale = state.editor_ui.locale;
        let old = &state.editor_ui.document_tabs;
        let active_changed = active != old.as_ref().map(|strip| strip.active);
        if let Some(active) = active {
            if old.as_ref().is_some_and(|old| {
                old.active == active
                    && old.tabs.len() == slots.len()
                    && old.tabs.iter().zip(slots).all(|(view, slot)| {
                        let data = slot.state(state);
                        view.id == slot.id
                            && view.title == file_title(data, locale)
                            && view.edited == slot.edited_in_tab(state, path)
                    })
            }) {
                return;
            }
            let tabs = slots
                .iter()
                .map(|slot| {
                    let data = slot.state(state);
                    DocumentTab {
                        id: slot.id,
                        title: file_title(data, locale).to_owned(),
                        edited: slot.edited_in_tab(state, path),
                    }
                })
                .collect();
            self.host.editor_state_mut().editor_ui.document_tabs =
                Some(DocumentTabStrip { active, tabs });
        } else if old.is_some() {
            let ui = &mut self.host.editor_state_mut().editor_ui;
            ui.document_tabs = None;
            ui.document_tab_scroll_x = 0.0;
        } else {
            return;
        }
        self.reconcile_document_tab_motion();
        if let Some(id) = active.filter(|_| active_changed) {
            self.reveal_document_tab(id);
        }
        self.redraw_dirty = true;
    }

    pub(crate) fn dispatch_document_tab_action(&mut self, action: FileAction) -> Option<bool> {
        Some(match action {
            FileAction::New => self.new_document_tab(),
            FileAction::Open => self.pick_document_tab(),
            FileAction::OpenBundledLibrary => self.open_bundled_library(),
            FileAction::OpenRecent(i) => self.open_recent_document_tab(i),
            FileAction::ActivateDocumentTab(id) => self.activate_document_tab(id),
            FileAction::CloseDocumentTab(id) => self.close_document_tab(id),
            FileAction::OpenChatHistory(target) => self.open_chat_history(target),
            _ => return None,
        })
    }

    /// Current desktop worker owners are scoped to the mounted host. Do not
    /// leave a generation session displaying Running in a parked document
    /// while its host-epoch guard drops every result after the switch.
    fn prepare_document_tab_exchange(&mut self) -> bool {
        if !self.host.gate_document_tab_exchange() {
            return false;
        }
        if self.active_tab_has_background_work() {
            message_dialog::alert(
                op_editor_ui::PRODUCT_NAME,
                "Finish or stop this document's background operation before switching tabs.",
                rfd::MessageLevel::Info,
            );
            return false;
        }
        self.finish_document_tab_input();
        self.pump_bundled_comments();
        !self.save_session.is_active() || self.finish_background_saves()
    }

    fn active_tab_has_background_work(&self) -> bool {
        self.current_chat.is_some()
            || self.current_design.is_some()
            || self.current_codegen.is_some()
            || self.current_design_md.is_some()
            || self.current_figma_import.is_some()
            || self.current_html_import.is_some()
            || self.voiceover_job.is_some()
    }

    pub(crate) fn finish_document_tab_input(&mut self) {
        self.host.commit_pending_input_pub();
        let state = self.host.editor_state_mut();
        if state.rename_commit() | state.text_edit_commit() {
            self.host.mark_editor_state_dirty();
        }
    }

    /// A Home brief has already mounted a new design. Keep the replaced
    /// linked document in its real tab with its native binding rather than
    /// serializing the outgoing canonical shadow into a rescue `.op`.
    pub(crate) fn park_linked_pen_from_home(&mut self, mut previous: Box<EditorState>) {
        debug_assert!(self.active_linked_pen().is_some());
        self.interrupt_document_tab_strip();
        clear_departed_chrome(&mut previous);
        self.document_tabs
            .park_active(previous, self.current_path.take());
        self.document_tabs.add_active();
        self.image_search.reset();
        self.rebind_git_session_for_current_path();
        self.sync_document_tab_view();
    }

    fn install_new_document_tab(
        &mut self,
        in_state: EditorState,
        path: Option<PathBuf>,
        linked_pen: Option<LinkedPenSession>,
    ) -> bool {
        self.interrupt_document_tab_strip();
        let Ok(mut previous) = self.host.exchange_document_tab_state(Box::new(in_state)) else {
            return false;
        };
        clear_departed_chrome(&mut previous);
        let previous_path = std::mem::replace(&mut self.current_path, path);
        self.document_tabs.park_active(previous, previous_path);
        self.document_tabs.add_active();
        self.set_active_linked_pen(linked_pen);
        self.pending_initial_blank_frame_fit = false;
        true
    }

    pub(crate) fn new_document_tab(&mut self) -> bool {
        if !self.prepare_document_tab_exchange() {
            return false;
        }
        let mut state = EditorState::starter();
        preserve_app_preferences(self.host.editor_state(), &mut state);
        state.editor_ui.window_fullscreen = self.host.editor_state().editor_ui.window_fullscreen;
        state.editor_ui.home.hide();
        if !self.install_new_document_tab(state, None, None) {
            return false;
        }
        self.host
            .fit_content_to_viewport(self.viewport_width, self.viewport_height);
        self.mark_document_saved();
        self.sync_document_tab_view();
        true
    }

    pub(crate) fn pick_document_tab(&mut self) -> bool {
        persistence::pick_open_path(self.host.editor_state(), self.current_path.as_deref())
            .is_some_and(|path| self.open_document_tab(path))
    }

    fn open_recent_document_tab(&mut self, index: usize) -> bool {
        let Some(path) = self
            .host
            .editor_state()
            .editor_ui
            .recent_files
            .get(index)
            .map(|entry| PathBuf::from(&entry.path))
        else {
            return false;
        };
        self.open_document_tab_impl(path, true)
    }

    pub(crate) fn open_document_tab(&mut self, path: PathBuf) -> bool {
        self.open_document_tab_impl(path, false)
    }

    /// Apply the startup path after window setup. A linked file needs a real
    /// tab binding here, too. Do not leave behind the unedited boot placeholder.
    pub(crate) fn apply_initial_file(&mut self) -> bool {
        let Some(path) = self.initial_file.take() else {
            return false;
        };
        if op_host_services::doc_io::is_supported_figma_import(&path) {
            return self.begin_figma_import(path);
        }
        if op_host_services::doc_io::is_supported_html_import(&path) {
            return self.begin_html_import(path);
        }
        let placeholder = self.document_tabs.active.filter(|_| {
            self.document_tabs.slots.len() == 1
                && self.current_path.is_none()
                && !self.host.editor_state().is_dirty()
        });
        let opened = self.open_document_tab(path);
        if let Some(id) = placeholder.filter(|&id| opened && self.document_tabs.active != Some(id))
        {
            self.document_tabs.slots.retain(|slot| slot.id != id);
            self.sync_document_tab_view();
        }
        opened
    }

    fn open_document_tab_impl(&mut self, path: PathBuf, prune_recent: bool) -> bool {
        if self.path_is_active(&path) {
            self.close_document_home();
            return true;
        }
        if !self.prepare_document_tab_exchange() {
            return false;
        }
        if let Some(opened) = self.reactivate_open_path(&path) {
            return opened;
        }
        let opened = match persistence::prepare_document_open(&self.host, &path) {
            Ok(opened) => opened,
            Err(error) => {
                use crate::persistence_error::DocumentOpenError;
                if prune_recent && (!path.is_file() || matches!(error, DocumentOpenError::Load(_)))
                {
                    self.host
                        .editor_state_mut()
                        .editor_ui
                        .recent_files
                        .retain(|entry| Path::new(&entry.path) != path);
                    self.host.mark_editor_state_dirty();
                }
                persistence::show_error_dialog_public(
                    &self.host,
                    ErrorKind::Open,
                    Some(&path),
                    &error.to_string(),
                );
                return false;
            }
        };
        if let Some(already_open) = self.reactivate_open_path(&opened.path) {
            return already_open;
        }
        if !self.install_new_document_tab(
            opened.state,
            Some(opened.path.clone()),
            opened.linked_pen,
        ) {
            return false;
        }
        self.finish_tab_open(
            &opened.path,
            opened.normal_workspace,
            opened.pending_project_assets,
        );
        true
    }

    fn finish_tab_open(
        &mut self,
        path: &Path,
        normal_workspace: bool,
        pending_project_assets: bool,
    ) {
        persistence::finish_document_open(&mut self.host, normal_workspace, pending_project_assets);
        persistence::fit_loaded_document(&mut self.host, self.window.as_ref());
        self.document_tabs
            .archive
            .restore_document(path, self.host.editor_state_mut());
        crate::settings_io::touch_recent(&mut self.host, path);
        self.mark_document_saved();
        self.sync_document_tab_view();
        self.report_linked_open_issues();
    }

    fn path_is_active(&self, path: &Path) -> bool {
        self.current_path
            .as_deref()
            .is_some_and(|active| same_path(active, path))
    }

    fn reactivate_open_path(&mut self, path: &Path) -> Option<bool> {
        if self.path_is_active(path) {
            self.close_document_home();
            return Some(true);
        }
        let id = self.document_tabs.parked_path(path)?;
        Some(self.exchange_with_parked_document(id))
    }

    fn close_document_home(&mut self) -> bool {
        let ui = &mut self.host.editor_state_mut().editor_ui;
        let changed = ui.home.dashboard.interactive() || ui.home.visible;
        if changed {
            ui.home.hide();
            ui.home.dashboard = Default::default();
            self.host.mark_editor_state_dirty();
        }
        changed
    }

    fn activate_document_tab(&mut self, id: DocumentTabId) -> bool {
        self.cancel_other_document_tab_drag(id);
        if self.document_tabs.active == Some(id) {
            return self.close_document_home();
        }
        if !self.document_tabs.slots.iter().any(|slot| slot.id == id)
            || !self.prepare_document_tab_exchange()
        {
            return false;
        }
        self.exchange_with_parked_document(id)
    }

    fn exchange_with_parked_document(&mut self, id: DocumentTabId) -> bool {
        let Some(ParkedDocument { mut state, path }) = self
            .document_tabs
            .slot(id)
            .and_then(|slot| slot.parked.take())
        else {
            return false;
        };
        op_host_services::doc_io::refresh_parked_document_preferences(
            self.host.editor_state(),
            &mut state,
        );
        match self.host.exchange_document_tab_state(state) {
            Ok(mut previous) => {
                clear_departed_chrome(&mut previous);
                let previous_path = std::mem::replace(&mut self.current_path, path);
                self.document_tabs.park_active(previous, previous_path);
                self.document_tabs.active = Some(id);
                self.mount_active_linked_projection();
                self.image_search.reset();
                self.rebind_git_session_for_current_path();
                self.sync_document_tab_view();
                true
            }
            Err(state) => {
                if let Some(slot) = self.document_tabs.slot(id) {
                    slot.parked = Some(ParkedDocument { state, path });
                }
                false
            }
        }
    }

    pub(crate) fn close_current_document_tab(&mut self) -> bool {
        self.document_tabs
            .active
            .is_some_and(|id| self.close_document_tab(id))
    }

    fn close_document_tab(&mut self, id: DocumentTabId) -> bool {
        self.interrupt_document_tab_strip();
        let Some(index) = self
            .document_tabs
            .slots
            .iter()
            .position(|slot| slot.id == id)
        else {
            return false;
        };
        if self.document_tabs.active == Some(id) {
            if !self.prepare_document_tab_exchange() || !self.confirm_active_document_close() {
                return false;
            }
            self.save_document_chats(id);
            let slots = &self.document_tabs.slots;
            let neighbour = slots
                .get(index + 1)
                .or_else(|| index.checked_sub(1).and_then(|i| slots.get(i)))
                .map(|slot| slot.id);
            if let Some(neighbour) = neighbour {
                if !self.exchange_with_parked_document(neighbour) {
                    return false;
                }
            } else {
                let mut home = EditorState::starter();
                preserve_app_preferences(self.host.editor_state(), &mut home);
                home.editor_ui.home.visible = true;
                if self
                    .host
                    .exchange_document_tab_state(Box::new(home))
                    .is_err()
                {
                    return false;
                }
                self.current_path = None;
                self.document_tabs.active = None;
                self.rebind_git_session_for_current_path();
            }
        } else {
            if !self.confirm_parked_document_close(id) {
                return false;
            }
            self.save_document_chats(id);
        }
        self.document_tabs.slots.remove(index);
        self.sync_document_tab_view();
        self.host.mark_editor_state_dirty();
        true
    }

    pub(crate) fn confirm_parked_document_closes(&mut self) -> bool {
        let ids: Vec<_> = self
            .document_tabs
            .slots
            .iter()
            .filter(|slot| slot.parked.is_some())
            .map(|slot| slot.id)
            .collect();
        ids.into_iter()
            .all(|id| self.confirm_parked_document_close(id))
    }

    fn confirm_parked_document_close(&mut self, id: DocumentTabId) -> bool {
        if !self.confirm_bundled_comments_close(id) {
            return false;
        }
        self.confirm_parked_document_close_with(
            id,
            |locale, name| {
                let body = op_i18n::translate(locale, "dialog.closeBody").replace("{{name}}", name);
                message_dialog::ask_yes_no_cancel(
                    op_i18n::translate(locale, "dialog.unsavedTitle"),
                    &body,
                    rfd::MessageLevel::Warning,
                )
            },
            persistence::pick_save_as_path,
        )
    }

    fn confirm_parked_document_close_with(
        &mut self,
        id: DocumentTabId,
        ask: impl FnOnce(op_i18n::Locale, &str) -> Option<message_dialog::Choice>,
        pick: impl FnOnce(&EditorState) -> Option<PathBuf>,
    ) -> bool {
        let Some(slot) = self.document_tabs.slots.iter().find(|slot| slot.id == id) else {
            return true;
        };
        let Some(tab) = &slot.parked else {
            return true;
        };
        if !slot.is_dirty(&tab.state, None) {
            return true;
        }
        let locale = self.host.editor_state().editor_ui.locale;
        match ask(locale, file_title(&tab.state, locale)) {
            Some(message_dialog::Choice::Cancel) => return false,
            Some(message_dialog::Choice::No) => return true,
            Some(message_dialog::Choice::Yes) | None => {}
        }
        let Some(path) = tab.path.clone().or_else(|| pick(&tab.state)) else {
            return false;
        };
        if self
            .current_path
            .as_deref()
            .is_some_and(|active| same_path(active, &path))
            || self
                .document_tabs
                .parked_path(&path)
                .is_some_and(|open| open != id)
        {
            self.report_other_tab_save_target(&path);
            return false;
        }
        let written = self.guard_linked_library_target(&path).and_then(|()| {
            let slot = self.document_tabs.slot(id).expect("closing known tab");
            let tab = slot.parked.as_ref().expect("closing parked tab");
            if let Some(session) = &mut slot.linked_pen {
                session.save(&tab.state, &path)
            } else {
                persistence::save_canonical_target(&tab.state, &path)
            }
        });
        if let Err(error) = written {
            self.report_linked_save_error(Some(&path), &error);
            return false;
        }
        if let Some(tab) = self
            .document_tabs
            .slot(id)
            .and_then(|slot| slot.parked.as_mut())
        {
            set_file_name_display(&mut tab.state, Some(&path));
            tab.state.mark_saved_revision();
            tab.path = Some(path.clone());
        }
        crate::settings_io::touch_recent(&mut self.host, &path);
        self.sync_document_tab_view();
        true
    }

    pub(crate) fn save_target_belongs_to_other_tab(&self, path: &Path) -> bool {
        if self.document_tabs.parked_path(path).is_some() {
            self.report_other_tab_save_target(path);
            true
        } else {
            false
        }
    }

    fn report_other_tab_save_target(&self, path: &Path) {
        let detail =
            "This file is already open in another tab. Choose a different file or close that tab.";
        eprintln!("[save] {}: {detail}", path.display());
        if self.window.is_some() {
            persistence::show_error_dialog_public(&self.host, ErrorKind::Save, Some(path), detail);
        }
    }
}

#[cfg(test)]
#[path = "document_tabs_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "document_tabs/linked_pen_tests.rs"]
mod linked_pen_tests;
