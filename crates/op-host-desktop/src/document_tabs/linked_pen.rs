//! Desktop ownership and persistence routing for linked Pen tab bindings.

use super::*;

impl DesktopApp {
    pub(super) fn set_active_linked_pen(&mut self, session: Option<LinkedPenSession>) {
        if let Some(slot) = self
            .document_tabs
            .active
            .and_then(|id| self.document_tabs.slot(id))
        {
            slot.linked_pen = session;
        }
        self.mount_active_linked_projection();
    }

    pub(super) fn mount_active_linked_projection(&mut self) {
        let Some(session) = self
            .active_linked_pen()
            .filter(|session| session.has_external_libraries())
        else {
            return;
        };
        let project = session.canvas_projector();
        let libraries = op_pen_loader::payload::linked_pen::linked_asset_libraries(
            &session.library_catalogue(),
        );
        self.host.bind_linked_pen_projection(project, libraries);
    }

    pub(super) fn active_linked_pen(&self) -> Option<&LinkedPenSession> {
        let id = self.document_tabs.active?;
        let path = self.current_path.as_deref()?;
        self.document_tabs
            .slots
            .iter()
            .find(|slot| slot.id == id)?
            .linked_pen
            .as_ref()
            .filter(|session| session.path() == path)
    }

    pub(crate) fn has_active_linked_pen(&self) -> bool {
        self.active_linked_pen().is_some() || self.host.has_linked_pen_projection()
    }

    /// Standalone native variants have a file binding but no detached
    /// library projection. Only consumers with external sources need it.
    fn native_save_session(
        &self,
        target: &Path,
    ) -> Result<&LinkedPenSession, LinkedPenSessionError> {
        self.active_linked_pen()
            .filter(|session| {
                !session.has_external_libraries() || self.host.has_linked_pen_projection()
            })
            .ok_or_else(|| LinkedPenSessionError::SessionRequired(target.to_owned()))
    }

    pub(crate) fn has_pending_active_library_links(&self) -> bool {
        self.active_linked_pen()
            .is_some_and(LinkedPenSession::has_pending_library_links)
    }

    pub(crate) fn guard_linked_library_target(
        &self,
        target: &Path,
    ) -> Result<(), LinkedPenSessionError> {
        if self
            .document_tabs
            .slots
            .iter()
            .filter_map(|slot| slot.linked_pen.as_ref())
            .any(|session| session.protects_library_target(target))
        {
            return Err(LinkedPenSessionError::LibraryTarget(target.to_owned()));
        }
        Ok(())
    }

    /// None means an ordinary document. A linked failure is always Some(Err)
    /// so callers cannot accidentally continue into canonical serialization.
    pub(crate) fn save_active_linked_pen_at(
        &mut self,
        target: &Path,
    ) -> Option<Result<(), LinkedPenSessionError>> {
        if !self.has_active_linked_pen() {
            return None;
        }
        if let Err(error) = self.guard_linked_library_target(target) {
            return Some(Err(error));
        }
        if let Err(error) = self.native_save_session(target) {
            return Some(Err(error));
        }
        self.finish_document_tab_input();
        let session = self
            .document_tabs
            .active
            .and_then(|id| self.document_tabs.slot(id))
            .and_then(|slot| slot.linked_pen.as_mut())
            .expect("the active consumer has a linked tab binding");
        Some(session.save(self.host.editor_state(), target))
    }

    pub(crate) fn save_current_linked_pen(&mut self) -> Option<bool> {
        if !self.has_active_linked_pen() {
            return None;
        }
        let Some(path) = self.current_path.clone() else {
            self.report_linked_save_error(None, &LinkedPenSessionError::SaveAsUnsupported);
            return Some(false);
        };
        let saved = self
            .save_active_linked_pen_at(&path)
            .expect("linked save requested");
        Some(match saved {
            Ok(()) => {
                crate::settings_io::touch_recent(&mut self.host, &path);
                self.mark_document_saved();
                self.sync_document_tab_view();
                true
            }
            Err(error) => {
                self.report_linked_save_error(Some(&path), &error);
                false
            }
        })
    }

    pub(crate) fn pick_native_pen_copy_path(
        state: &EditorState,
        source: Option<&Path>,
    ) -> Option<PathBuf> {
        let mut dialog = rfd::FileDialog::new()
            .set_title(op_i18n::translate(
                state.editor_ui.locale,
                "dialog.pickerSaveTitle",
            ))
            .add_filter("Pen", &["pen"])
            .set_file_name(format!(
                "{}.pen",
                op_editor_core::export_name::document_export_stem(state)
            ));
        if let Some(parent) = source.and_then(Path::parent) {
            dialog = dialog.set_directory(parent);
        }
        dialog.save_file()
    }

    pub(crate) fn save_current_linked_pen_as(
        &mut self,
        path: &Path,
        collaboration_bound: bool,
    ) -> bool {
        if collaboration_bound {
            self.report_linked_save_error(Some(path), &LinkedPenSessionError::SaveAsUnsupported);
            return false;
        }
        if self
            .current_path
            .as_deref()
            .is_some_and(|current| same_path(current, path))
        {
            return self.save_current_linked_pen().unwrap_or(false);
        }
        self.finish_document_tab_input();
        let result = self
            .native_save_session(path)
            .and_then(|session| session.save_as_native(self.host.editor_state(), path));
        let session = match result {
            Ok(session) => session,
            Err(error) => {
                self.report_linked_save_error(Some(path), &error);
                return false;
            }
        };
        let path = session.path().to_owned();
        self.current_path = Some(path.clone());
        self.set_active_linked_pen(Some(session));
        crate::settings_io::touch_recent(&mut self.host, &path);
        set_file_name_display(self.host.editor_state_mut(), Some(&path));
        self.mark_document_saved();
        persistence::refresh_title(&self.current_path, self.window.as_ref());
        self.sync_document_tab_view();
        true
    }

    pub(crate) fn report_linked_save_error(
        &self,
        path: Option<&Path>,
        error: &LinkedPenSessionError,
    ) {
        eprintln!("[save] {error}");
        if self.window.is_some() {
            persistence::show_error_dialog_public(
                &self.host,
                ErrorKind::Save,
                path,
                &error.to_string(),
            );
        }
    }

    pub(super) fn report_linked_open_issues(&self) {
        let Some(session) = self.active_linked_pen() else {
            return;
        };
        let issues = session.issues();
        if issues.is_empty() {
            return;
        }
        for issue in issues {
            eprintln!("[linked Pen] {issue:?}");
        }
        if self.window.is_some() {
            let mut body = String::from("Some Pen library content could not be loaded.\n\n");
            for issue in issues.iter().take(8) {
                use op_pen_loader::payload::linked_pen::LinkedPenIssue::*;
                use std::fmt::Write as _;
                match issue {
                    MissingSource {
                        alias,
                        relative_uri,
                    } => {
                        let _ = writeln!(body, "Missing library {alias} ({relative_uri}).");
                    }
                    InvalidSource {
                        alias,
                        relative_uri,
                        error,
                    } => {
                        let _ = writeln!(body, "Invalid library {alias} ({relative_uri}): {error}");
                    }
                    UnresolvedReference {
                        instance_id,
                        target,
                        reason,
                    } => {
                        let _ =
                            writeln!(body, "{instance_id} cannot resolve {target} ({reason:?}).");
                    }
                    UnmatchedOverride {
                        instance_id, key, ..
                    } => {
                        let _ = writeln!(body, "{instance_id} has no linked child {key}.");
                    }
                }
            }
            if issues.len() > 8 {
                body.push_str("\nAdditional details are in the OpenPencil log.");
            }
            message_dialog::alert(
                op_editor_ui::PRODUCT_NAME,
                &body,
                rfd::MessageLevel::Warning,
            );
        }
    }

    /// Explicit reload, such as the post-Git-reload path, rebinds from disk.
    /// Activating an already-open tab instead keeps its original session.
    pub(crate) fn reload_active_linked_pen(&mut self, path: &Path) -> Option<bool> {
        if !self.has_active_linked_pen() {
            return None;
        }
        let opened = match persistence::prepare_document_open(&self.host, path) {
            Ok(opened) => opened,
            Err(error) => {
                persistence::show_error_dialog_public(
                    &self.host,
                    ErrorKind::Open,
                    Some(path),
                    &error.to_string(),
                );
                return Some(false);
            }
        };
        if !self.host.replace_editor_state(opened.state) {
            return Some(false);
        }
        self.current_path = Some(opened.path.clone());
        self.set_active_linked_pen(opened.linked_pen);
        self.finish_tab_open(
            &opened.path,
            opened.normal_workspace,
            opened.pending_project_assets,
        );
        Some(true)
    }
}
