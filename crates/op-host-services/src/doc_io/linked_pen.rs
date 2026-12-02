//! File-backed sessions for native Pen variants and library consumers.
//! The canonical document is a shadow for editor commands and undo, never a
//! serializer for the consumer or storage for the projected library nodes.

mod files;
mod native_copy;
mod stage;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use op_editor_core::EditorState;
use op_pen_loader::payload::linked_pen::{
    source_slices, LinkedPenCanvas, LinkedPenCanvasError, LinkedPenCanvasSnapshot,
    LinkedPenCatalogue, LinkedPenDocument, LinkedPenEditError, LinkedPenError, LinkedPenIssue,
    LinkedPenProjection, LinkedPenSavedRevision, LinkedReferenceProblem,
};

use super::DocIoError;

pub use files::guard_canonical_target;
pub use op_pen_loader::payload::linked_pen::{LinkedPenComponentAsset, LinkedPenLibraryAsset};
pub use stage::{stage_library_link, stage_library_relocation};

pub struct LinkedPenSession {
    path: PathBuf,
    canvas: Arc<LinkedPenCanvas>,
    bindings: files::Bindings,
    /// The mounted canvas can show the last saved revision when the current
    /// draft cannot be projected. Only a successful file Save updates it.
    last_written: Arc<Mutex<LinkedPenSavedRevision>>,
    issues: Vec<LinkedPenIssue>,
    pending_library_links: bool,
}

impl LinkedPenSession {
    /// Probe a desktop Pen file before canonical Open can drop its wire data.
    /// Consumers with a library manifest or variant set retain their exact
    /// authored bytes and open an editable canonical shadow.
    /// A malformed or oversized candidate is an error, not a canonical fallback.
    pub fn open_if_linked(
        path: &Path,
        locale: op_editor_core::Locale,
    ) -> Result<Option<(EditorState, Self)>, LinkedPenSessionError> {
        let Some((path, bytes)) = files::read_pen_candidate(path)? else {
            return Ok(None);
        };
        Self::open_candidate(path, bytes, locale)
    }

    fn open_candidate(
        path: PathBuf,
        bytes: Vec<u8>,
        locale: op_editor_core::Locale,
    ) -> Result<Option<(EditorState, Self)>, LinkedPenSessionError> {
        let Some(authored) = files::parse_linked_consumer(&bytes)? else {
            return Ok(None);
        };

        let src = std::str::from_utf8(authored.authored_bytes())
            .map_err(|error| DocIoError::InvalidUtf8Document(error.to_string()))?;
        let bindings = files::bind_libraries(&path, authored.imports());
        let (catalogue, issues) = inspect_bindings(&authored, &bindings)?;
        let state = super::load::load_linked_editor_shadow(
            src,
            locale,
            authored
                .imports()
                .declarations()
                .next()
                .is_none()
                .then_some(path.as_path()),
        )?;
        let raw: Arc<[u8]> = bytes.into();
        let canvas = Arc::new(LinkedPenCanvas::new(
            Arc::clone(&raw),
            Arc::new(state.doc.clone()),
            bindings.sources.clone(),
            catalogue,
            None,
        ));
        Ok(Some((
            state,
            Self {
                path,
                canvas,
                bindings,
                last_written: Arc::new(Mutex::new(LinkedPenSavedRevision::opening(raw))),
                issues,
                pending_library_links: false,
            },
        )))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn issues(&self) -> &[LinkedPenIssue] {
        &self.issues
    }

    /// The manifest is not part of canonical undo. A tab should include this
    /// flag in its dirty check even if canvas Undo restores a saved revision.
    pub fn has_pending_library_links(&self) -> bool {
        self.pending_library_links
    }

    pub fn has_external_libraries(&self) -> bool {
        !self.canvas.catalogue.libraries().is_empty()
    }

    /// Metadata cached for this consumer's bound source bytes. Browsing has
    /// no disk effects and the caller cannot alter the insertion allowlist.
    pub fn library_catalogue(&self) -> Vec<LinkedPenLibraryAsset> {
        self.canvas.catalogue.libraries().to_vec()
    }

    pub fn protects_library_target(&self, path: &Path) -> bool {
        let target = files::path_identity(path);
        self.bindings.paths.values().flatten().any(|source| {
            source == path
                || target.as_deref() == Some(source.as_path())
                || target
                    .as_ref()
                    .is_some_and(|target| files::path_identity(source).as_ref() == Some(target))
        })
    }

    /// Build a detached render tree from the current representable draft. The
    /// closure captures only this tab's in-memory sources and never reads disk.
    /// An unsupported draft stays in editor history but is not painted as
    /// authored data or accepted by Save. The flag lets the host disclose the
    /// staged-draft state while it paints the last saved authored bytes.
    pub fn canvas_projector(
        &self,
    ) -> impl Fn(&EditorState) -> (Option<LinkedPenProjection>, bool) + 'static {
        let canvas = Arc::clone(&self.canvas);
        let saved = Arc::clone(&self.last_written);
        move |state| {
            let saved = saved.lock().unwrap_or_else(|e| e.into_inner());
            canvas.project_state(state, &saved)
        }
    }

    /// Build the browser's detached paint input on an authorized connection.
    pub(crate) fn canvas_snapshot(&self) -> LinkedPenCanvasSnapshot {
        let saved = self.last_written.lock().unwrap_or_else(|e| e.into_inner());
        self.canvas.snapshot(&saved)
    }

    /// Save only the original consumer at its bound path. Compare the exact
    /// last on-disk bytes immediately before replacing the destination.
    /// Original coordinates and names remain the edit baseline across saves,
    /// so undo can restore both the data and the absence of optional fields.
    pub fn save(
        &mut self,
        state: &EditorState,
        target: &Path,
    ) -> Result<(), LinkedPenSessionError> {
        if files::is_library_name(target) || self.protects_library_target(target) {
            return Err(LinkedPenSessionError::LibraryTarget(target.to_owned()));
        }
        if target != self.path.as_path() {
            return Err(LinkedPenSessionError::SaveAsUnsupported);
        }
        let mut last_written = self.last_written.lock().unwrap_or_else(|e| e.into_inner());
        let revision = self.canvas.authored_revision(&state.doc, &last_written)?;
        if revision.has_insertions() {
            self.canvas
                .project_revision(&revision, &state.ui.variables.active_theme)?;
        }
        files::replace_consumer(&self.path, &last_written.bytes, &revision.bytes)?;
        self.canvas.admit(&revision);
        *last_written = revision.into_saved(&last_written);
        self.pending_library_links = false;
        Ok(())
    }
}

/// Probe an operator-bound Web document, not a path supplied by a browser.
/// The returned path is the canonical anchor for later sibling selection.
pub(crate) fn open_managed_consumer(
    path: &Path,
    locale: op_editor_core::Locale,
) -> Result<Option<(PathBuf, Option<(EditorState, LinkedPenSession)>)>, LinkedPenSessionError> {
    if files::is_library_name(path) {
        return Ok(None);
    }
    let Some((path, bytes)) = files::read_pen_candidate(path)? else {
        return Ok(None);
    };
    if files::is_library_name(&path) || !files::pen_extension(&path) {
        return Ok(None);
    }
    match LinkedPenDocument::parse(&bytes) {
        Ok(_) => Ok(Some((
            path.clone(),
            LinkedPenSession::open_candidate(path, bytes, locale)?,
        ))),
        Err(LinkedPenError::NotNativePen) => {
            // Refuse an unsupported version with a manifest, rather than
            // making it look like a writable canonical document.
            files::parse_linked_consumer(&bytes)?;
            Ok(None)
        }
        Err(error) => Err(error.into()),
    }
}

#[cfg(unix)]
pub(crate) use files::selectable_libraries;

fn inspect_bindings(
    authored: &LinkedPenDocument<'_>,
    bindings: &files::Bindings,
) -> Result<(LinkedPenCatalogue, Vec<LinkedPenIssue>), LinkedPenError> {
    let sources = source_slices(&bindings.sources);
    let catalogue = authored.library_catalogue(&sources)?;
    let diagnostics = authored
        .project_for_canvas(&sources, &BTreeMap::new())?
        .diagnostics;
    Ok((catalogue, binding_issues(bindings, diagnostics)))
}

fn binding_issues(
    bindings: &files::Bindings,
    mut diagnostics: Vec<LinkedPenIssue>,
) -> Vec<LinkedPenIssue> {
    diagnostics.retain(|issue| {
        !matches!(issue, LinkedPenIssue::MissingSource { alias, .. }
            if bindings.invalid_aliases.contains(alias))
    });
    let mut issues = bindings.issues.clone();
    issues.extend(diagnostics);
    issues
}

#[derive(Debug)]
pub enum LinkedPenSessionError {
    File {
        path: PathBuf,
        error: io::Error,
    },
    Document(DocIoError),
    Parse(LinkedPenError),
    Edit(LinkedPenEditError),
    UnsupportedEdit,
    InsertionProjection {
        instance_id: String,
        reason: LinkedReferenceProblem,
    },
    ExternalChange(PathBuf),
    LibraryTarget(PathBuf),
    SaveAsUnsupported,
    NativeCopyTarget(PathBuf),
    NativeCopyDependency {
        path: PathBuf,
        dependency: String,
    },
    SessionRequired(PathBuf),
    UnlinkableConsumer(PathBuf),
    ConsumerEdited(PathBuf),
    LibrarySessionPathMismatch {
        expected: PathBuf,
        selected: PathBuf,
    },
    LibraryAlreadyLinked(PathBuf),
    InvalidLibrarySelection {
        path: PathBuf,
        reason: String,
    },
}

impl fmt::Display for LinkedPenSessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File { path, error } => write!(f, "{}: {error}", path.display()),
            Self::Document(error) => error.fmt(f),
            Self::Parse(error) => error.fmt(f),
            Self::Edit(error) => error.fmt(f),
            Self::UnsupportedEdit => fmt::Display::fmt(&LinkedPenCanvasError::UnsupportedEdit, f),
            Self::InsertionProjection { instance_id, reason } => write!(f, "linked Pen insertion cannot preserve the canvas at {instance_id:?} ({reason:?})"),
            Self::ExternalChange(path) => write!(
                f,
                "{} changed on disk. Reopen it before saving.",
                path.display()
            ),
            Self::LibraryTarget(path) => write!(
                f,
                "Saving here would overwrite a Pen library: {}",
                path.display()
            ),
            Self::SaveAsUnsupported => f.write_str(
                "This route needs the original file-bound Pen session.",
            ),
            Self::NativeCopyTarget(path) => write!(
                f,
                "Choose a different regular .pen file for the native copy: {}",
                path.display()
            ),
            Self::NativeCopyDependency { path, dependency } => write!(
                f,
                "Saving at {} would change the referenced Pen resource {dependency:?}. Keep the original resource accessible from the new folder.",
                path.display()
            ),
            Self::SessionRequired(path) => write!(
                f,
                "Open {} in a file-bound Pen session to edit and save its native Pen links.",
                path.display()
            ),
            Self::UnlinkableConsumer(path) => write!(f,
                "Link a library from a saved native .pen consumer, not {}.", path.display()),
            Self::ConsumerEdited(path) => write!(f,
                "The open editor does not match the saved Pen document at {}. Reopen the native file before linking a library.", path.display()),
            Self::LibrarySessionPathMismatch { expected, selected } => write!(f,
                "The current Pen session belongs to {}, not {}.", expected.display(), selected.display()),
            Self::LibraryAlreadyLinked(path) => write!(f, "This Pen library is already linked: {}", path.display()),
            Self::InvalidLibrarySelection { path, reason } => write!(f, "{} is not an available Pen library: {reason}", path.display()),
        }
    }
}

impl std::error::Error for LinkedPenSessionError {}

impl From<DocIoError> for LinkedPenSessionError {
    fn from(error: DocIoError) -> Self {
        Self::Document(error)
    }
}

impl From<LinkedPenError> for LinkedPenSessionError {
    fn from(error: LinkedPenError) -> Self {
        Self::Parse(error)
    }
}

impl From<LinkedPenEditError> for LinkedPenSessionError {
    fn from(error: LinkedPenEditError) -> Self {
        Self::Edit(error)
    }
}

impl From<LinkedPenCanvasError> for LinkedPenSessionError {
    fn from(error: LinkedPenCanvasError) -> Self {
        match error {
            LinkedPenCanvasError::Parse(error) => Self::Parse(error),
            LinkedPenCanvasError::Edit(error) => Self::Edit(error),
            LinkedPenCanvasError::UnsupportedEdit => Self::UnsupportedEdit,
            LinkedPenCanvasError::InsertionProjection {
                instance_id,
                reason,
            } => Self::InsertionProjection {
                instance_id,
                reason,
            },
        }
    }
}
