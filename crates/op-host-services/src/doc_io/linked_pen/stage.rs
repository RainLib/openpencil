//! Connect a selected source to an open native consumer without writing or
//! replacing the editor shadow.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use op_editor_core::EditorState;
use op_pen_loader::payload::linked_pen::{LinkedPenDocument, LinkedPenError, LinkedPenIssue};

use super::{
    edits, files, inspect_bindings, CanvasInputs, DocIoError, LinkedPenSession,
    LinkedPenSessionError as Error, SavedRevision,
};

/// Stage one explicitly selected, consumer-relative `.lib.pen` connection.
/// The returned session replaces `current` in the tab, not its `EditorState`.
/// Bind the tab to `session.path()`, mount its projector and catalogue, and
/// mark the tab dirty on success.
/// Ordinary editors must still match the saved native document. An existing
/// linked editor can have unsaved edits supported by its native Save path.
///
/// No file is written until [`LinkedPenSession::save`]. The newly added import
/// itself is not a canonical Undo action. Preserve that pending edit in tab
/// dirty checks via [`LinkedPenSession::has_pending_library_links`].
pub fn stage_library_link(
    consumer: &Path,
    source: &Path,
    editor: &EditorState,
    current: Option<&LinkedPenSession>,
) -> Result<LinkedPenSession, Error> {
    if files::is_library_name(consumer) {
        return Err(Error::UnlinkableConsumer(consumer.to_owned()));
    }
    let (path, disk) = files::read_pen_candidate(consumer)?
        .ok_or_else(|| Error::UnlinkableConsumer(consumer.to_owned()))?;
    if !files::pen_extension(&path) || files::is_library_name(&path) {
        return Err(Error::UnlinkableConsumer(path));
    }

    let (raw, receipt) = if let Some(current) = current {
        if current.path != path {
            return Err(Error::LibrarySessionPathMismatch {
                expected: current.path.clone(),
                selected: path,
            });
        }
        // Fork the receipt instead of mutating the old session. Two sessions
        // staged from the same bytes cannot bless each other's later writes.
        let receipt = current.last_written.borrow().clone();
        if receipt.bytes.as_ref() != disk.as_slice() {
            return Err(Error::ExternalChange(path));
        }
        (Rc::clone(&current.canvas.raw), receipt)
    } else {
        let bytes: Rc<[u8]> = disk.into();
        let receipt = SavedRevision {
            bytes: Rc::clone(&bytes),
            layout: Default::default(),
        };
        (bytes, receipt)
    };
    let authored = LinkedPenDocument::parse(&raw)?;
    let baseline = if let Some(current) = current {
        Rc::clone(&current.canvas.baseline)
    } else {
        // Compare to the same importer as Open, without creating a new
        // EditorState or replacing its history or transient view data.
        let native = std::str::from_utf8(authored.authored_bytes())
            .map_err(|error| DocIoError::InvalidUtf8Document(error.to_string()))?;
        let shadow = op_pen_loader::load_canonical(native)
            .map_err(LinkedPenError::Schema)?
            .value;
        if shadow != editor.doc {
            return Err(Error::ConsumerEdited(path));
        }
        Rc::new(shadow)
    };

    let bound_paths = current.map_or(&[][..], |session| session.canvas.bindings.paths.as_slice());
    let (source, relative_uri) =
        files::select_library(&path, source, authored.imports(), bound_paths)?;
    let addition = authored.add_library_import(&relative_uri)?;
    let mut bindings = current.map_or_else(
        || files::bind_libraries(&path, authored.imports()),
        |session| session.canvas.bindings.clone(),
    );
    bindings.bind_selected(&path, addition.alias.clone(), &source)?;
    let (catalogue, issues) = {
        let staged = LinkedPenDocument::parse(&addition.bytes)?;
        inspect_bindings(&staged, &bindings)?
    };
    if !catalogue
        .libraries()
        .iter()
        .any(|library| library.alias == addition.alias && library.available)
    {
        let reason = issues
            .iter()
            .find_map(|issue| match issue {
                LinkedPenIssue::InvalidSource { alias, error, .. } if alias == &addition.alias => {
                    Some(error.clone())
                }
                _ => None,
            })
            .unwrap_or_else(|| "the selected source could not be bound".into());
        return Err(Error::InvalidLibrarySelection {
            path: source,
            reason,
        });
    }

    let admitted_layout = current
        .map(|session| session.canvas.admitted_layout.borrow().clone())
        .unwrap_or_default();
    let canvas = Rc::new(CanvasInputs {
        raw: addition.bytes.into(),
        baseline,
        bindings,
        catalogue,
        admitted_layout: RefCell::new(admitted_layout),
    });
    // Validate what the live editor would save, not just the empty-baseline
    // projection. Previously inserted rows and supported fields still replay
    // against the original baseline. Reject unrelated draft changes safely.
    {
        let revision = canvas.authored_revision(&editor.doc, &receipt.layout)?;
        canvas.project_revision(&revision, &editor.ui.variables.active_theme)?;
        canvas
            .admitted_layout
            .replace(edits::InsertLayout::record(&revision.insertions));
    }

    Ok(LinkedPenSession {
        path,
        canvas,
        last_written: Rc::new(RefCell::new(receipt)),
        issues,
        pending_library_links: true,
    })
}
