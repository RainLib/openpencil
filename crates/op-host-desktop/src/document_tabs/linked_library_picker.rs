//! Native-only picker for a saved .pen consumer. The shared rail owns all
//! hit testing and queues a scoped intent; this module alone opens the dialog.

use std::fs::File;
use std::io::Read;

use op_editor_core::editor_ui_state::left_assets::{
    linked_library_pick_allowed, LinkedLibraryPickScope,
};
use op_editor_core::LeftPanelTab;
use op_host_services::doc_io::linked_pen::stage_library_link;
use op_pen_loader::payload::linked_pen::{LinkedPenDocument, MAX_DOCUMENT_BYTES};

use super::*;

#[derive(Default)]
pub(super) struct LinkPicker {
    // A distinct ticket prevents a queued AX action for a previous document
    // from operating the control at the same coordinates in this one.
    next_ticket: u64,
    probe: Option<Probe>,
}

struct Probe {
    scope: LinkedLibraryPickScope,
    tab: DocumentTabId,
    path: PathBuf,
    saved_revision: u64,
    consumer: Option<PathBuf>,
}

impl Probe {
    fn matches(&self, app: &DesktopApp, tab: DocumentTabId, path: &Path) -> bool {
        let state = app.host.editor_state();
        self.tab == tab
            && self.path == path
            && self.scope.document_epoch == app.host.document_epoch()
            && self.scope.generation == state.document_generation()
            && self.saved_revision == state.saved_revision()
    }
}

impl DesktopApp {
    fn linked_library_picker_available(&self) -> bool {
        let state = self.host.editor_state();
        state.editor_ui.professional_canvas_visible()
            && linked_library_pick_allowed(state)
            && !self.save_session.is_active()
            && self.current_figma_import.is_none()
            && self.current_html_import.is_none()
            && self.active_linked_pen().is_some() == self.host.has_linked_pen_projection()
    }

    pub(super) fn sync_linked_library_picker(&mut self) {
        let state = self.host.editor_state();
        let owner = self
            .document_tabs
            .active
            .zip(self.current_path.as_deref())
            .filter(|_| self.linked_library_picker_available());
        let scope = if let Some((tab, path)) = owner {
            // Cache on binding/save changes, not on paint or canvas edits.
            if !self
                .document_tabs
                .link_picker
                .probe
                .as_ref()
                .is_some_and(|probe| probe.matches(self, tab, path))
            {
                let consumer = if let Some(session) = self.active_linked_pen() {
                    consumer_name(session.path()).then(|| session.path().to_owned())
                } else {
                    saved_native_consumer(path)
                };
                let picker = &mut self.document_tabs.link_picker;
                picker.next_ticket += 1;
                picker.probe = Some(Probe {
                    scope: LinkedLibraryPickScope {
                        document_epoch: self.host.document_epoch(),
                        generation: state.document_generation(),
                        ticket: picker.next_ticket,
                    },
                    tab,
                    path: path.to_owned(),
                    saved_revision: state.saved_revision(),
                    consumer,
                });
            }
            self.document_tabs
                .link_picker
                .probe
                .as_ref()
                .filter(|probe| probe.consumer.is_some())
                .map(|probe| probe.scope)
        } else {
            self.document_tabs.link_picker.probe = None;
            None
        };
        if self
            .host
            .editor_state_mut()
            .editor_ui
            .left_assets
            .set_link_picker(scope)
        {
            self.host.mark_editor_state_dirty();
            self.redraw_dirty = true;
        }
    }

    fn current_link_picker(&self, scope: LinkedLibraryPickScope) -> Option<&Path> {
        let state = self.host.editor_state();
        let ui = &state.editor_ui;
        let tab = self.document_tabs.active?;
        let path = self.current_path.as_deref()?;
        let probe = self.document_tabs.link_picker.probe.as_ref()?;
        let consumer = probe.consumer.as_deref()?;
        (probe.scope == scope
            && probe.matches(self, tab, path)
            && ui.left_assets.link_picker(state.document_generation()) == Some(scope)
            && ui.sidebar_open
            && ui.slides_panel.tab == LeftPanelTab::Libraries
            && self.linked_library_picker_available()
            && path.canonicalize().ok().as_deref() == Some(consumer))
        .then_some(consumer)
    }

    pub(crate) fn drain_linked_library_pick(&mut self) -> bool {
        self.drain_linked_library_pick_with(|dir, locale| {
            rfd::FileDialog::new()
                .set_title(op_i18n::translate(locale, "leftAssets.importLinkedPen"))
                .set_directory(dir)
                // Native filters match the final extension. The staging
                // service requires the compound .lib.pen suffix and wire.
                .add_filter("Pen library (*.lib.pen)", &["pen"])
                .pick_file()
        })
        .unwrap_or_else(|(path, error)| {
            eprintln!("[linked Pen] {error}");
            if self.window.is_some() {
                persistence::show_error_dialog_public(
                    &self.host,
                    ErrorKind::Open,
                    Some(&path),
                    &error.to_string(),
                );
            }
            false
        })
    }

    fn drain_linked_library_pick_with(
        &mut self,
        pick: impl FnOnce(&Path, op_i18n::Locale) -> Option<PathBuf>,
    ) -> Result<bool, (PathBuf, LinkedPenSessionError)> {
        let Some(scope) = self
            .host
            .editor_state_mut()
            .editor_ui
            .left_assets
            .take_link_pick_request()
        else {
            return Ok(false);
        };
        let Some(consumer) = self.current_link_picker(scope) else {
            return Ok(false);
        };
        let Some(source) = pick(
            parent_dir(consumer),
            self.host.editor_state().editor_ui.locale,
        ) else {
            return Ok(false);
        };
        let Some(consumer) = self.current_link_picker(scope) else {
            return Ok(false);
        };
        let staged = stage_library_link(
            consumer,
            &source,
            self.host.editor_state(),
            self.active_linked_pen(),
        )
        .map_err(|error| (source, error))?;
        if self.current_path.as_deref() != Some(staged.path()) {
            self.current_path = Some(staged.path().to_owned());
            self.rebind_git_session_for_current_path();
        }
        self.set_active_linked_pen(Some(staged));
        self.sync_document_tab_view();
        Ok(true)
    }
}

fn parent_dir(path: &Path) -> &Path {
    path.parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

fn consumer_name(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pen"))
        && !path.file_name().is_some_and(|name| {
            name.to_string_lossy()
                .to_ascii_lowercase()
                .ends_with(".lib.pen")
        })
}

fn saved_native_consumer(path: &Path) -> Option<PathBuf> {
    // A .pen suffix alone would also expose the button on canonical OP wire
    // saved into that name. Staging repeats the authoritative service checks.
    if !consumer_name(path) {
        return None;
    }
    let dir = parent_dir(path).canonicalize().ok()?;
    let canonical = path.canonicalize().ok()?;
    let meta = canonical.metadata().ok()?;
    if canonical.parent() != Some(dir.as_path())
        || !consumer_name(&canonical)
        || !meta.is_file()
        || meta.len() > MAX_DOCUMENT_BYTES as u64
    {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(&canonical)
        .ok()?
        .take(MAX_DOCUMENT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    LinkedPenDocument::parse(&bytes).ok()?;
    Some(canonical)
}

#[cfg(test)]
#[path = "linked_library_picker_tests.rs"]
mod tests;
