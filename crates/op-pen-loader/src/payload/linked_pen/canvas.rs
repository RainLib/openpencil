//! Shared authored-draft verification and paint-only projection. Hosts supply
//! already bound bytes and own all file authority, including the Save receipt.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::sync::{Arc, Mutex};

use jian_ops_schema::PenDocument;
use op_editor_core::editor_ui_state::left_assets::{LinkedAssetComponent, LinkedAssetLibrary};
use op_editor_core::EditorState;
use serde::{Deserialize, Serialize};

use super::canvas_edits::{self, InsertLayout};
use super::{
    LinkedPenCatalogue, LinkedPenDocument, LinkedPenEditError, LinkedPenError,
    LinkedPenInsertionIdentity, LinkedPenLibraryAsset, LinkedPenProjection,
    LinkedPenReferenceInsertion, LinkedReferenceProblem, MAX_BOUND_BYTES, MAX_DOCUMENT_BYTES,
};

pub type LinkedPenSources = BTreeMap<String, Arc<[u8]>>;

pub fn source_slices(sources: &LinkedPenSources) -> BTreeMap<&str, &[u8]> {
    sources
        .iter()
        .map(|(alias, bytes)| (alias.as_str(), bytes.as_ref()))
        .collect()
}

pub fn linked_asset_libraries(libraries: &[LinkedPenLibraryAsset]) -> Vec<LinkedAssetLibrary> {
    libraries
        .iter()
        .map(|library| LinkedAssetLibrary {
            alias: library.alias.clone(),
            relative_uri: library.relative_uri.clone(),
            available: library.available,
            components: library
                .components
                .iter()
                .map(|asset| LinkedAssetComponent {
                    target: asset.target.clone(),
                    name: asset.name.clone(),
                    width: asset.width,
                    height: asset.height,
                })
                .collect(),
        })
        .collect()
}

#[derive(Clone)]
pub struct LinkedPenSavedRevision {
    pub bytes: Arc<[u8]>,
    layout: InsertLayout,
}

impl LinkedPenSavedRevision {
    pub fn opening(bytes: Arc<[u8]>) -> Self {
        Self {
            bytes,
            layout: InsertLayout::default(),
        }
    }

    pub fn identities(&self) -> impl Iterator<Item = LinkedPenInsertionIdentity<'_>> {
        self.layout.identities()
    }
}

pub struct LinkedPenCanvasRevision<'a, 'doc> {
    pub bytes: Cow<'a, [u8]>,
    insertions: Vec<LinkedPenReferenceInsertion<'doc>>,
}

impl LinkedPenCanvasRevision<'_, '_> {
    pub fn identities(&self) -> impl Iterator<Item = LinkedPenInsertionIdentity<'_>> {
        self.insertions.iter().map(|row| row.identity())
    }

    pub fn has_insertions(&self) -> bool {
        !self.insertions.is_empty()
    }

    pub fn into_saved(self, previous: &LinkedPenSavedRevision) -> LinkedPenSavedRevision {
        let layout = InsertLayout::record(&self.insertions);
        let bytes = if self.bytes.as_ref() == previous.bytes.as_ref() {
            Arc::clone(&previous.bytes)
        } else {
            self.bytes.into_owned().into()
        };
        LinkedPenSavedRevision { bytes, layout }
    }
}

pub struct LinkedPenCanvas {
    pub raw: Arc<[u8]>,
    pub baseline: Arc<PenDocument>,
    pub catalogue: LinkedPenCatalogue,
    sources: LinkedPenSources,
    admitted: Mutex<InsertLayout>,
}

impl LinkedPenCanvas {
    pub fn new(
        raw: Arc<[u8]>,
        baseline: Arc<PenDocument>,
        sources: LinkedPenSources,
        catalogue: LinkedPenCatalogue,
        previous: Option<&Self>,
    ) -> Self {
        Self {
            raw,
            baseline,
            sources,
            catalogue,
            admitted: Mutex::new(previous.map_or_else(InsertLayout::default, Self::admitted)),
        }
    }

    fn admitted(&self) -> InsertLayout {
        self.admitted
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn admitted_revision(&self, bytes: Arc<[u8]>) -> LinkedPenSavedRevision {
        LinkedPenSavedRevision {
            bytes,
            layout: self.admitted(),
        }
    }

    pub fn authored_revision<'a, 'doc>(
        &'a self,
        doc: &'doc PenDocument,
        saved: &LinkedPenSavedRevision,
    ) -> Result<LinkedPenCanvasRevision<'a, 'doc>, LinkedPenCanvasError> {
        if doc == self.baseline.as_ref() {
            return Ok(LinkedPenCanvasRevision {
                bytes: Cow::Borrowed(&self.raw),
                insertions: Vec::new(),
            });
        }
        let authored = LinkedPenDocument::parse(&self.raw)?;
        #[cfg(not(target_arch = "wasm32"))]
        let patch = canvas_edits::authored_diff(
            &self.baseline,
            doc,
            authored.imports().declarations().next().is_none() && authored.has_variant_sets(),
        )?;
        #[cfg(target_arch = "wasm32")]
        let patch = canvas_edits::authored_diff(&self.baseline, doc)?;
        saved.layout.validate(&patch.insertions)?;
        self.admitted
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .validate(&patch.insertions)?;
        let bytes =
            authored.apply_authored_changes(&patch.fields, &patch.insertions, &self.catalogue)?;
        #[cfg(not(target_arch = "wasm32"))]
        let (bytes, edited_variants) = if patch.variant_edits.is_empty() {
            (bytes, false)
        } else {
            let raw = LinkedPenDocument::parse(bytes.as_ref())?;
            (
                Cow::Owned(raw.apply_native_variant_edits(&patch.variant_edits)?),
                true,
            )
        };
        #[cfg(not(target_arch = "wasm32"))]
        let (bytes, edited_variants) = if patch.variant_members.is_empty() {
            (bytes, edited_variants)
        } else {
            let raw = LinkedPenDocument::parse(bytes.as_ref())?;
            (
                Cow::Owned(
                    raw.apply_native_variant_members(&self.baseline, &patch.variant_members)?,
                ),
                true,
            )
        };
        #[cfg(not(target_arch = "wasm32"))]
        let (bytes, edited_variants) = if patch.variant_insertions.is_empty() {
            (bytes, edited_variants)
        } else {
            let raw = LinkedPenDocument::parse(bytes.as_ref())?;
            (
                Cow::Owned(raw.apply_native_variant_insertions(&patch.variant_insertions)?),
                true,
            )
        };
        #[cfg(target_arch = "wasm32")]
        let edited_variants = false;
        if edited_variants || !patch.insertions.is_empty() {
            // Verify root order and native page mapping against the importer.
            let source =
                std::str::from_utf8(&bytes).map_err(|_| LinkedPenCanvasError::UnsupportedEdit)?;
            let shadow = crate::load_canonical(source)
                .map_err(LinkedPenError::Schema)?
                .value;
            #[cfg(not(target_arch = "wasm32"))]
            let shadow = {
                let mut shadow = shadow;
                if edited_variants {
                    super::authoring::variant_authoring::align_authoring_markers(&mut shadow, doc);
                }
                shadow
            };
            if &shadow != doc {
                return Err(LinkedPenCanvasError::UnsupportedEdit);
            }
        }
        Ok(LinkedPenCanvasRevision {
            bytes,
            insertions: patch.insertions,
        })
    }

    pub fn project_revision(
        &self,
        revision: &LinkedPenCanvasRevision<'_, '_>,
        theme: &BTreeMap<String, String>,
    ) -> Result<LinkedPenProjection, LinkedPenCanvasError> {
        let mut projection = self.project_bytes(&revision.bytes, theme)?;
        if revision.has_insertions() {
            let inserted: HashSet<_> = revision
                .insertions
                .iter()
                .filter(|row| !self.catalogue.permits_replay(row.identity()))
                .map(|row| row.instance_id)
                .collect();
            let blocking = projection.diagnostics.iter().position(|issue| {
                let super::LinkedPenIssue::UnresolvedReference {
                    instance_id,
                    reason,
                    ..
                } = issue
                else {
                    return false;
                };
                inserted.contains(instance_id.as_str())
                    || matches!(
                        reason,
                        LinkedReferenceProblem::ProjectionBudget
                            | LinkedReferenceProblem::DuplicatePaintId(_)
                    )
            });
            if let Some(index) = blocking {
                if let super::LinkedPenIssue::UnresolvedReference {
                    instance_id,
                    reason,
                    ..
                } = projection.diagnostics.swap_remove(index)
                {
                    return Err(LinkedPenCanvasError::InsertionProjection {
                        instance_id,
                        reason,
                    });
                }
            }
        }
        Ok(projection)
    }

    pub fn admit(&self, revision: &LinkedPenCanvasRevision<'_, '_>) {
        *self.admitted.lock().unwrap_or_else(|e| e.into_inner()) =
            InsertLayout::record(&revision.insertions);
    }

    pub fn project_state(
        &self,
        state: &EditorState,
        saved: &LinkedPenSavedRevision,
    ) -> (Option<LinkedPenProjection>, bool) {
        let theme = &state.ui.variables.active_theme;
        match self
            .authored_revision(&state.doc, saved)
            .and_then(|revision| {
                let projection = self.project_revision(&revision, theme)?;
                self.admit(&revision);
                Ok(projection)
            }) {
            Ok(projection) => (Some(projection), false),
            Err(error) => {
                eprintln!("[linked Pen] draft not projected: {error}");
                let fallback = self.project_bytes(&saved.bytes, theme).ok();
                (fallback, true)
            }
        }
    }

    fn project_bytes(
        &self,
        authored: &[u8],
        theme: &BTreeMap<String, String>,
    ) -> Result<LinkedPenProjection, LinkedPenError> {
        LinkedPenDocument::parse(authored)?.project_for_canvas(&source_slices(&self.sources), theme)
    }

    /// File-relative inputs for the already authorized browser renderer.
    /// No paths or file capabilities live in this payload. Invalid UTF-8
    /// sources cannot be parsed by either canvas and need not be sent.
    pub fn snapshot(&self, saved: &LinkedPenSavedRevision) -> LinkedPenCanvasSnapshot {
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        LinkedPenCanvasSnapshot {
            authored: text(&self.raw),
            saved: (self.raw != saved.bytes).then(|| text(&saved.bytes)),
            sources: self
                .sources
                .iter()
                .filter_map(|(alias, bytes)| {
                    Some((alias.clone(), std::str::from_utf8(bytes).ok()?.into()))
                })
                .collect(),
            catalogue: self.catalogue.clone(),
            saved_layout: saved.layout.clone(),
            admitted_layout: self.admitted(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkedPenCanvasSnapshot {
    authored: String,
    saved: Option<String>,
    sources: BTreeMap<String, String>,
    catalogue: LinkedPenCatalogue,
    saved_layout: InsertLayout,
    admitted_layout: InsertLayout,
}

impl LinkedPenCanvasSnapshot {
    pub fn mount(self) -> Result<(LinkedPenCanvas, LinkedPenSavedRevision), LinkedPenCanvasError> {
        LinkedPenDocument::parse(self.authored.as_bytes())?;
        if self
            .saved
            .as_ref()
            .is_some_and(|s| s.len() > MAX_DOCUMENT_BYTES)
            || self.sources.values().any(|s| s.len() > MAX_DOCUMENT_BYTES)
            || self.sources.values().map(String::len).sum::<usize>() > MAX_BOUND_BYTES
        {
            return Err(LinkedPenError::SizeLimit("linked canvas snapshot").into());
        }
        let baseline = crate::load_canonical(&self.authored)
            .map_err(LinkedPenError::Schema)?
            .value;
        let raw: Arc<[u8]> = self.authored.into_bytes().into();
        let saved = LinkedPenSavedRevision {
            bytes: self
                .saved
                .map_or_else(|| Arc::clone(&raw), |s| s.into_bytes().into()),
            layout: self.saved_layout,
        };
        let canvas = LinkedPenCanvas {
            raw,
            baseline: Arc::new(baseline),
            catalogue: self.catalogue,
            sources: self
                .sources
                .into_iter()
                .map(|(key, text)| (key, text.into_bytes().into()))
                .collect(),
            admitted: Mutex::new(self.admitted_layout),
        };
        Ok((canvas, saved))
    }
}

#[derive(Debug)]
pub enum LinkedPenCanvasError {
    Parse(LinkedPenError),
    Edit(LinkedPenEditError),
    UnsupportedEdit,
    InsertionProjection {
        instance_id: String,
        reason: LinkedReferenceProblem,
    },
}

impl fmt::Display for LinkedPenCanvasError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(error) => error.fmt(f),
            Self::Edit(error) => error.fmt(f),
            Self::UnsupportedEdit => f.write_str(
                "Linked Pen Save supports plain component insertion, moving or renaming linked instances and editing plain local text. Undo unsupported changes before saving.",
            ),
            Self::InsertionProjection { instance_id, reason } => write!(
                f, "linked Pen insertion cannot preserve the canvas at {instance_id:?} ({reason:?})"
            ),
        }
    }
}

impl std::error::Error for LinkedPenCanvasError {}

impl From<LinkedPenError> for LinkedPenCanvasError {
    fn from(error: LinkedPenError) -> Self {
        Self::Parse(error)
    }
}

impl From<LinkedPenEditError> for LinkedPenCanvasError {
    fn from(error: LinkedPenEditError) -> Self {
        Self::Edit(error)
    }
}
