//! File-backed sessions for native Pen consumers with declared libraries.
//! The canonical document is a shadow for editor commands and undo, never a
//! serializer for the consumer or storage for the projected library nodes.

mod edits;
mod files;
mod stage;
#[cfg(test)]
mod tests;

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use jian_ops_schema::PenDocument;
use op_editor_core::EditorState;
use op_pen_loader::payload::linked_pen::{
    LinkedPenCatalogue, LinkedPenDocument, LinkedPenEditError, LinkedPenError, LinkedPenIssue,
    LinkedPenProjection, LinkedPenReferenceInsertion, LinkedReferenceProblem,
};

use super::DocIoError;

pub use files::guard_canonical_target;
pub use op_pen_loader::payload::linked_pen::{LinkedPenComponentAsset, LinkedPenLibraryAsset};
pub use stage::{stage_library_link, stage_library_relocation};

pub struct LinkedPenSession {
    path: PathBuf,
    canvas: Rc<CanvasInputs>,
    /// The mounted canvas can show the last saved revision when the current
    /// draft cannot be projected. Only the synchronous desktop Save updates it.
    last_written: Rc<RefCell<SavedRevision>>,
    issues: Vec<LinkedPenIssue>,
    pending_library_links: bool,
}

impl LinkedPenSession {
    /// Probe a desktop Pen file before canonical Open can drop its manifest.
    /// Native consumers retain the exact bytes used to construct the shadow.
    /// A malformed or oversized candidate is an error, not a canonical fallback.
    pub fn open_if_linked(
        path: &Path,
        locale: op_editor_core::Locale,
    ) -> Result<Option<(EditorState, Self)>, LinkedPenSessionError> {
        let Some((path, bytes)) = files::read_pen_candidate(path)? else {
            return Ok(None);
        };
        let Some(authored) = files::parse_linked_consumer(&bytes)? else {
            return Ok(None);
        };

        let src = std::str::from_utf8(authored.authored_bytes())
            .map_err(|error| DocIoError::InvalidUtf8Document(error.to_string()))?;
        let bindings = files::bind_libraries(&path, authored.imports());
        let (catalogue, issues) = inspect_bindings(&authored, &bindings)?;
        let state = super::load::load_linked_editor_shadow(src, locale)?;
        let raw: Rc<[u8]> = bytes.into();
        let canvas = Rc::new(CanvasInputs {
            raw: Rc::clone(&raw),
            baseline: Rc::new(state.doc.clone()),
            bindings,
            catalogue,
            admitted_layout: Default::default(),
        });
        Ok(Some((
            state,
            Self {
                path,
                canvas,
                last_written: Rc::new(RefCell::new(SavedRevision {
                    bytes: raw,
                    layout: Default::default(),
                })),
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

    /// Metadata cached for this consumer's bound source bytes. Browsing has
    /// no disk effects and the caller cannot alter the insertion allowlist.
    pub fn library_catalogue(&self) -> Vec<LinkedPenLibraryAsset> {
        self.canvas.catalogue.libraries().to_vec()
    }

    pub fn protects_library_target(&self, path: &Path) -> bool {
        let target = files::path_identity(path);
        self.canvas.bindings.paths.values().flatten().any(|source| {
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
        let canvas = Rc::clone(&self.canvas);
        let saved = Rc::clone(&self.last_written);
        move |state| {
            let theme = &state.ui.variables.active_theme;
            match canvas
                .authored_revision(&state.doc, &saved.borrow().layout)
                .and_then(|revision| {
                    let projection = canvas.project_revision(&revision, theme)?;
                    canvas
                        .admitted_layout
                        .replace(edits::InsertLayout::record(&revision.insertions));
                    Ok(projection)
                }) {
                Ok(projection) => (Some(projection), false),
                Err(error) => {
                    eprintln!("[linked Pen] draft not projected: {error}");
                    let fallback = LinkedPenDocument::parse(&saved.borrow().bytes)
                        .and_then(|authored| project(&authored, &canvas.bindings.sources, theme))
                        .map_err(|error| eprintln!("[linked Pen] {error}"))
                        .ok();
                    (fallback, true)
                }
            }
        }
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
        let mut last_written = self.last_written.borrow_mut();
        let revision = self
            .canvas
            .authored_revision(&state.doc, &last_written.layout)?;
        if !revision.insertions.is_empty() {
            self.canvas
                .project_revision(&revision, &state.ui.variables.active_theme)?;
        }
        files::replace_consumer(&self.path, &last_written.bytes, &revision.bytes)?;
        if revision.bytes.as_ref() != last_written.bytes.as_ref() {
            last_written.bytes = revision.bytes.into_owned().into();
        }
        last_written.layout = edits::InsertLayout::record(&revision.insertions);
        self.canvas
            .admitted_layout
            .replace(edits::InsertLayout::record(&revision.insertions));
        self.pending_library_links = false;
        Ok(())
    }
}

#[derive(Clone)]
struct SavedRevision {
    bytes: Rc<[u8]>,
    layout: edits::InsertLayout,
}

struct AuthoredRevision<'a, 'doc> {
    bytes: Cow<'a, [u8]>,
    insertions: Vec<LinkedPenReferenceInsertion<'doc>>,
}

struct CanvasInputs {
    raw: Rc<[u8]>,
    baseline: Rc<PenDocument>,
    bindings: files::Bindings,
    catalogue: LinkedPenCatalogue,
    admitted_layout: RefCell<edits::InsertLayout>,
}

impl CanvasInputs {
    fn authored_revision<'a, 'doc>(
        &'a self,
        doc: &'doc PenDocument,
        saved_layout: &edits::InsertLayout,
    ) -> Result<AuthoredRevision<'a, 'doc>, LinkedPenSessionError> {
        if doc == self.baseline.as_ref() {
            return Ok(AuthoredRevision {
                bytes: Cow::Borrowed(&self.raw),
                insertions: Vec::new(),
            });
        }
        let patch = edits::authored_diff(&self.baseline, doc)?;
        saved_layout.validate(&patch.insertions)?;
        self.admitted_layout.borrow().validate(&patch.insertions)?;
        let authored = LinkedPenDocument::parse(&self.raw)?;
        let bytes =
            authored.apply_authored_changes(&patch.fields, &patch.insertions, &self.catalogue)?;
        if !patch.insertions.is_empty() {
            // Verify the inverse source order and native page mapping against
            // the actual canonical importer, not merely the authored splice.
            let source = std::str::from_utf8(&bytes)
                .map_err(|error| DocIoError::InvalidUtf8Document(error.to_string()))?;
            let shadow = op_pen_loader::load_canonical(source).map_err(LinkedPenError::Schema)?;
            if &shadow.value != doc {
                return Err(LinkedPenSessionError::UnsupportedEdit);
            }
        }
        Ok(AuthoredRevision {
            bytes,
            insertions: patch.insertions,
        })
    }

    fn project_revision(
        &self,
        revision: &AuthoredRevision<'_, '_>,
        theme: &BTreeMap<String, String>,
    ) -> Result<LinkedPenProjection, LinkedPenSessionError> {
        let mut projection = project(
            &LinkedPenDocument::parse(&revision.bytes)?,
            &self.bindings.sources,
            theme,
        )?;
        if !revision.insertions.is_empty() {
            let inserted: HashSet<_> = revision
                .insertions
                .iter()
                .filter(|row| !self.catalogue.permits_replay(row.identity()))
                .map(|row| row.instance_id)
                .collect();
            let blocking = projection.diagnostics.iter().position(|issue| {
                let LinkedPenIssue::UnresolvedReference {
                    instance_id,
                    reason,
                    ..
                } = issue
                else {
                    return false;
                };
                // Adding an instance must not exhaust the shared budget or
                // introduce a collision that would hide an existing one.
                inserted.contains(instance_id.as_str())
                    || matches!(
                        reason,
                        LinkedReferenceProblem::ProjectionBudget
                            | LinkedReferenceProblem::DuplicatePaintId(_)
                    )
            });
            if let Some(index) = blocking {
                if let LinkedPenIssue::UnresolvedReference {
                    instance_id,
                    reason,
                    ..
                } = projection.diagnostics.swap_remove(index)
                {
                    return Err(LinkedPenSessionError::InsertionProjection {
                        instance_id,
                        reason,
                    });
                }
            }
        }
        Ok(projection)
    }
}

fn project(
    authored: &LinkedPenDocument<'_>,
    sources: &files::Sources,
    theme: &BTreeMap<String, String>,
) -> Result<LinkedPenProjection, LinkedPenError> {
    authored.project_for_canvas(&source_slices(sources), theme)
}

fn source_slices(sources: &files::Sources) -> BTreeMap<&str, &[u8]> {
    sources
        .iter()
        .map(|(alias, bytes)| (alias.as_str(), bytes.as_ref()))
        .collect()
}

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
            Self::UnsupportedEdit => f.write_str(
                "Linked Pen Save supports plain component insertion, moving or renaming linked instances and editing plain local text. Undo unsupported changes before saving.",
            ),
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
                "Save As is not available for linked Pen documents. Save to the original consumer to keep its relative library links.",
            ),
            Self::SessionRequired(path) => write!(
                f,
                "Open {} in a desktop document tab to edit and save its native Pen links.",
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
