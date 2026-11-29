//! File-backed sessions for native Pen consumers with declared libraries.
//! The canonical document is a shadow for editor commands and undo, never a
//! serializer for the consumer or storage for the projected library nodes.

mod edits;
mod files;

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use jian_ops_schema::PenDocument;
use op_editor_core::EditorState;
use op_pen_loader::payload::linked_pen::{
    LinkedPenDocument, LinkedPenEditError, LinkedPenError, LinkedPenIssue, LinkedPenProjection,
};

use super::DocIoError;

pub use files::guard_canonical_target;

pub struct LinkedPenSession {
    path: PathBuf,
    canvas: Rc<CanvasInputs>,
    /// The mounted canvas can show the last saved revision when the current
    /// draft cannot be projected. Only the synchronous desktop Save updates it.
    last_written: Rc<RefCell<Rc<[u8]>>>,
    library_paths: Vec<PathBuf>,
    issues: Vec<LinkedPenIssue>,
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
        let mut projection = project(&authored, &bindings.sources, &BTreeMap::new())?;
        projection.diagnostics.retain(|issue| {
            !matches!(issue, LinkedPenIssue::MissingSource { alias, .. }
                if bindings.invalid_aliases.contains(alias))
        });
        let mut issues = bindings.issues;
        issues.extend(projection.diagnostics);
        let state = super::load::load_linked_editor_shadow(src, locale)?;
        let raw: Rc<[u8]> = bytes.into();
        let canvas = Rc::new(CanvasInputs {
            raw: Rc::clone(&raw),
            baseline: state.doc.clone(),
            sources: bindings.sources,
        });
        Ok(Some((
            state,
            Self {
                path,
                canvas,
                last_written: Rc::new(RefCell::new(raw)),
                library_paths: bindings.paths,
                issues,
            },
        )))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn issues(&self) -> &[LinkedPenIssue] {
        &self.issues
    }

    pub fn protects_library_target(&self, path: &Path) -> bool {
        let target = files::path_identity(path);
        self.library_paths.iter().any(|source| {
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
            let project_revision = |bytes: &[u8]| {
                LinkedPenDocument::parse(bytes).and_then(|authored| {
                    project(&authored, &canvas.sources, &state.ui.variables.active_theme)
                })
            };
            match canvas
                .authored_revision(&state.doc)
                .and_then(|bytes| Ok(project_revision(&bytes)?))
            {
                Ok(projection) => (Some(projection), false),
                Err(error) => {
                    eprintln!("[linked Pen] draft not projected: {error}");
                    let fallback = project_revision(&saved.borrow())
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
        let bytes = self.canvas.authored_revision(&state.doc)?;
        let mut last_written = self.last_written.borrow_mut();
        files::replace_consumer(&self.path, &last_written, &bytes)?;
        if bytes.as_ref() != last_written.as_ref() {
            *last_written = bytes.into_owned().into();
        }
        Ok(())
    }
}

struct CanvasInputs {
    raw: Rc<[u8]>,
    baseline: PenDocument,
    sources: BTreeMap<String, Vec<u8>>,
}

impl CanvasInputs {
    fn authored_revision<'a>(
        &'a self,
        doc: &PenDocument,
    ) -> Result<Cow<'a, [u8]>, LinkedPenSessionError> {
        if doc == &self.baseline {
            return Ok(Cow::Borrowed(&self.raw));
        }
        let edits = edits::authored_diff(&self.baseline, doc)?;
        let authored = LinkedPenDocument::parse(&self.raw)?;
        Ok(authored.apply_authored_edits(&edits)?)
    }
}

fn project(
    authored: &LinkedPenDocument<'_>,
    sources: &BTreeMap<String, Vec<u8>>,
    theme: &BTreeMap<String, String>,
) -> Result<LinkedPenProjection, LinkedPenError> {
    let bytes = sources
        .iter()
        .map(|(alias, bytes)| (alias.as_str(), bytes.as_slice()))
        .collect();
    authored.project_for_canvas(&bytes, theme)
}

#[derive(Debug)]
pub enum LinkedPenSessionError {
    File { path: PathBuf, error: io::Error },
    Document(DocIoError),
    Parse(LinkedPenError),
    Edit(LinkedPenEditError),
    UnsupportedEdit,
    ExternalChange(PathBuf),
    LibraryTarget(PathBuf),
    SaveAsUnsupported,
    SessionRequired(PathBuf),
}

impl fmt::Display for LinkedPenSessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File { path, error } => write!(f, "{}: {error}", path.display()),
            Self::Document(error) => error.fmt(f),
            Self::Parse(error) => error.fmt(f),
            Self::Edit(error) => error.fmt(f),
            Self::UnsupportedEdit => f.write_str(
                "Linked Pen Save supports moving or renaming linked instances and editing plain local text. Undo unsupported changes before saving.",
            ),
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
