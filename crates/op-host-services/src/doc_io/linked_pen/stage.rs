//! Connect a selected source to an open native consumer without writing or
//! replacing the editor shadow.

use std::borrow::Cow;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use op_editor_core::EditorState;
use op_pen_loader::payload::linked_pen::{
    LinkedPenDocument, LinkedPenEditError, LinkedPenError, LinkedPenIssue,
};

use super::{
    binding_issues, edits, files, inspect_bindings, CanvasInputs, DocIoError, LinkedPenSession,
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
    stage(consumer, source, editor, current, None)
}

/// Stage a new path for an existing native import alias. Remount this
/// session without replacing the editor or its Undo history. Missing
/// origins in a valid selected library are diagnosed, not copied or
/// retargeted. No file is written until normal Save.
/// The returned session participates in the same pending-library dirty
/// check as a newly linked library, even when restoring the existing URI.
pub fn stage_library_relocation(
    consumer: &Path,
    alias: &str,
    source: &Path,
    editor: &EditorState,
    current: &LinkedPenSession,
) -> Result<LinkedPenSession, Error> {
    stage(consumer, source, editor, Some(current), Some(alias))
}

fn stage(
    consumer: &Path,
    source: &Path,
    editor: &EditorState,
    current: Option<&LinkedPenSession>,
    relocating: Option<&str>,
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
    if let Some(alias) = relocating.filter(|alias| authored.imports().source(alias).is_none()) {
        return Err(LinkedPenEditError::UnknownImportAlias(alias.into()).into());
    }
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

    let (source, relative_uri) = files::select_library(
        &path,
        source,
        authored.imports(),
        current.map(|session| &session.canvas.bindings),
        relocating,
    )?;
    let (alias, edited_raw) = if let Some(alias) = relocating {
        let bytes = match authored.relocate_library_import(alias, &relative_uri)? {
            Cow::Owned(bytes) => Rc::<[u8]>::from(bytes),
            Cow::Borrowed(_) => Rc::clone(&raw),
        };
        (Cow::Borrowed(alias), bytes)
    } else {
        let addition = authored.add_library_import(&relative_uri)?;
        (Cow::Owned(addition.alias), addition.bytes.into())
    };
    let mut bindings = current.map_or_else(
        || files::bind_libraries(&path, authored.imports()),
        |session| session.canvas.bindings.clone(),
    );
    bindings.bind_selected(&path, alias.to_string(), &source)?;
    let (mut catalogue, opening_issues) = {
        let staged = LinkedPenDocument::parse(&edited_raw)?;
        inspect_bindings(&staged, &bindings)?
    };
    if !catalogue
        .libraries()
        .iter()
        .any(|library| library.alias == alias.as_ref() && library.available)
    {
        let reason = opening_issues
            .iter()
            .find_map(|issue| match issue {
                LinkedPenIssue::InvalidSource {
                    alias: failed,
                    error,
                    ..
                } if failed == alias.as_ref() => Some(error.clone()),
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
    if let Some(current) = current {
        let previous = if relocating.is_some() {
            let revision = current
                .canvas
                .authored_revision(&editor.doc, &receipt.layout)?;
            current
                .canvas
                .project_revision(&revision, &editor.ui.variables.active_theme)?;
            Some(revision)
        } else {
            None
        };
        // Preserve saved and currently admitted rows by their exact identity.
        // They may remain valid consumer data when an origin has disappeared,
        // but must not show up as placeable assets in the new catalogue.
        catalogue.retain_insertion_history(
            &current.canvas.catalogue,
            relocating,
            receipt
                .layout
                .identities()
                .chain(admitted_layout.identities())
                .chain(
                    previous
                        .iter()
                        .flat_map(|revision| revision.insertions.iter().map(|row| row.identity())),
                ),
        );
    }
    let canvas = Rc::new(CanvasInputs {
        raw: edited_raw,
        baseline,
        bindings,
        catalogue,
        admitted_layout: RefCell::new(admitted_layout),
    });
    // Validate what the live editor would save, not just the empty-baseline
    // projection. Previously inserted rows and supported fields still replay
    // against the original baseline. Reject unrelated draft changes safely.
    let issues = {
        let revision = canvas.authored_revision(&editor.doc, &receipt.layout)?;
        let projection = canvas.project_revision(&revision, &editor.ui.variables.active_theme)?;
        canvas
            .admitted_layout
            .replace(edits::InsertLayout::record(&revision.insertions));
        binding_issues(&canvas.bindings, projection.diagnostics)
    };

    Ok(LinkedPenSession {
        path,
        canvas,
        last_written: Rc::new(RefCell::new(receipt)),
        issues,
        pending_library_links: true,
    })
}
