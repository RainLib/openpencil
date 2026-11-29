//! The per-editor sync controller and the identity pairs every gating
//! decision is keyed on.
//!
//! Split out of `live_sync_glue.rs` at the 800-line cap — pure code motion.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use op_editor_core::scene_template_catalog::TemplateScene;
use op_editor_core::sync_gate::SyncGate;
use op_editor_core::web_sync::WebSyncClient;

use crate::repaint_ctx::RepaintContext;

use super::ACTIVE_SYNC;

/// Shared sync state for one mounted editor.
///
/// The gate and the client must see the same document identity, so they live
/// in one struct rather than as two independently-owned pieces.
pub(crate) struct SyncController {
    pub gate: SyncGate,
    pub client: WebSyncClient,
    pub push_busy: bool,
    /// Host replacement epoch and editor generation of the last daemon
    /// snapshot that proved this browser is editing a bound file.
    pub(super) bound_file_identity: Option<(u64, u64)>,
    /// A document identity already measured above the periodic push limit.
    /// WASM linear memory does not shrink after a giant temporary JSON string,
    /// so do not rebuild the same oversized snapshot every two seconds.
    pub(super) oversize_identity: Option<(u64, u64, u64)>,
}

impl SyncController {
    pub(crate) fn new() -> Self {
        Self {
            gate: SyncGate::default(),
            client: WebSyncClient::new(),
            push_busy: false,
            bound_file_identity: None,
            oversize_identity: None,
        }
    }
}

pub(crate) type SharedSync = Rc<RefCell<SyncController>>;

/// The last acknowledged daemon version and whether the Save is an edit
/// of the established file. Before bootstrap there is no safe save base.
pub(crate) fn daemon_save_sync_context(identity: (u64, u64)) -> Option<(u64, bool)> {
    ACTIVE_SYNC.with(|slot| {
        let sync = slot.borrow().as_ref().and_then(Weak::upgrade)?;
        let sync = sync.borrow();
        sync.client.initialized().then(|| {
            (
                sync.client.last_version(),
                sync.bound_file_identity == Some(identity),
            )
        })
    })
}

pub(crate) fn daemon_pen_picker_version(identity: (u64, u64)) -> Option<u64> {
    ACTIVE_SYNC.with(|slot| {
        let sync = slot.borrow().as_ref().and_then(Weak::upgrade)?;
        let sync = sync.borrow();
        (sync.client.initialized()
            && sync.bound_file_identity == Some(identity)
            && !sync.push_busy
            && sync.gate.conflict().is_none())
        .then(|| sync.client.last_version())
    })
}

/// Staging changes the file capsule, not the browser's document or Undo
/// stack. Acknowledge just the version, leaving any pending canvas edit.
pub(crate) fn acknowledge_pen_stage(identity: (u64, u64), base: u64, version: u64) -> bool {
    ACTIVE_SYNC.with(|slot| {
        let Some(sync) = slot.borrow().as_ref().and_then(Weak::upgrade) else {
            return false;
        };
        let mut sync = sync.borrow_mut();
        if sync.bound_file_identity != Some(identity)
            || sync.client.last_version() != base
            || version <= base
        {
            return false;
        }
        sync.client.mark_applied(version);
        true
    })
}
/// Tag an already serialized request object, without re-parsing a large
/// document or storing this transport hint in the document itself.
pub(crate) fn mark_bound_file_edit(body: &mut String) {
    debug_assert!(body.ends_with('}'));
    body.insert_str(body.len() - 1, r#","fileBoundEdit":true"#);
}

/// Commit a successful daemon Save as a sync acknowledgement.
///
/// The daemon has already installed exactly the saved snapshot. Recording its
/// version prevents the next probe from downloading and replacing the same
/// potentially huge document, while the snapshot pair reopens the pull gate.
/// A later local edit still differs from this pair and remains eligible for a
/// normal push (or another explicit Save for oversized documents).
pub(crate) fn acknowledge_daemon_save(
    version: u64,
    generation: u64,
    revision: u64,
    active_page_index: usize,
    preserve_authored_geometry: bool,
    scenario: Option<TemplateScene>,
) {
    ACTIVE_SYNC.with(|slot| {
        let Some(sync) = slot.borrow().as_ref().and_then(Weak::upgrade) else {
            return;
        };
        let mut sync = sync.borrow_mut();
        sync.client.mark_applied(version);
        sync.client
            .note_applied_snapshot_without_hash(active_page_index, preserve_authored_geometry);
        sync.client.note_synced_scenario(scenario);
        sync.gate.note_synced(generation, revision);
    });
}

/// The document-identity pair every gating decision is keyed on. Read fresh
/// from the live editor state at each decision point — never cached — so an
/// edit that lands between a tick firing and its async response landing is
/// always observed.
pub(super) fn current_pair<C: RepaintContext>(b: &C) -> (u64, u64) {
    let s = b.host().editor_state();
    (s.document_generation(), s.document_revision())
}

pub(super) fn current_oversize_identity<C: RepaintContext>(b: &C) -> (u64, u64, u64) {
    let host = b.host();
    let state = host.editor_state();
    let doc = state;
    (
        host.document_epoch(),
        doc.document_generation(),
        doc.document_revision(),
    )
}
