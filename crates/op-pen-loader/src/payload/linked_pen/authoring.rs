//! Write a narrow set of authored changes to native Pen bytes. The typed
//! canvas projection and its imported state never enter this path.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::ops::Range;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::value::RawValue;

use super::{
    insertion, portable_uri, projection, qualified_target, valid_id, LinkedPenCatalogue,
    LinkedPenDocument, LinkedPenReferenceInsertion, MAX_DOCUMENT_BYTES, MAX_IMPORTS,
};

#[cfg(not(target_arch = "wasm32"))]
#[path = "variant_authoring.rs"]
pub(super) mod variant_authoring;
#[cfg(not(target_arch = "wasm32"))]
#[path = "variant_insertions.rs"]
pub(super) mod variant_insertions;
#[cfg(not(target_arch = "wasm32"))]
#[path = "variant_members.rs"]
pub(super) mod variant_members;
#[cfg(not(target_arch = "wasm32"))]
#[path = "variant_text.rs"]
mod variant_text;

/// A staged declaration and the original native bytes with only that
/// declaration inserted. No source file is opened or written here.
pub struct LinkedPenImportAddition {
    pub alias: String,
    pub bytes: Vec<u8>,
}

/// Edits to real consumer layers, addressed by their native, unqualified IDs.
/// One edit per layer is allowed in a batch.
#[derive(Clone, Copy, Debug)]
pub enum LinkedPenEdit<'a> {
    /// Move and/or rename an authored linked instance itself, not a descendant.
    /// Position writes native parent-local `x` and `y` without changing layout.
    /// The exact qualified target guards against a stale alias or component ID.
    UpdateReference {
        instance_id: &'a str,
        expected_target: &'a str,
        position: Option<(f64, f64)>,
        name: Option<&'a str>,
    },
    /// Replace a consumer-owned text layer's plain content, not rich text or
    /// content supplied through an instance.
    SetLocalText { node_id: &'a str, content: &'a str },
}

impl<'a> LinkedPenEdit<'a> {
    fn id(self) -> &'a str {
        match self {
            Self::UpdateReference { instance_id, .. } => instance_id,
            Self::SetLocalText { node_id, .. } => node_id,
        }
    }
}

impl<'a> LinkedPenDocument<'a> {
    /// Add one consumer-relative URI using the first free `lib`, `lib-2`,
    /// etc. Existing import spellings, unrelated fields and trivia are left
    /// intact. The host must separately authorize and bind the selected file.
    pub fn add_library_import(
        &self,
        relative_uri: &str,
    ) -> Result<LinkedPenImportAddition, LinkedPenEditError> {
        self.validate_import_uri(relative_uri, None)?;
        if self.imports.0.len() >= MAX_IMPORTS {
            return Err(LinkedPenEditError::ImportLimit);
        }
        // Do not accidentally give a previously unbound ref a target when
        // a user adds an unrelated library.
        let used: BTreeSet<_> = self
            .imports
            .declarations()
            .map(|(alias, _)| alias)
            .chain(projection::layers(&self.body).filter_map(|node| {
                if node.get("type").and_then(serde_json::Value::as_str) != Some("ref") {
                    return None;
                }
                let target = node.get("ref")?.as_str()?;
                qualified_target(target).map(|(alias, _)| alias)
            }))
            .collect();
        let alias = if !used.contains("lib") {
            "lib".to_owned()
        } else {
            (2..)
                .map(|number| format!("lib-{number}"))
                .find(|candidate| !used.contains(candidate.as_str()))
                .expect("a bounded document cannot use every alias")
        };

        let mut output = EditOutput::new(self.authored);
        let RawImports { imports } = serde_json::from_slice(self.authored)?;
        let mut token = Vec::new();
        let offset = if let Some(imports) = imports {
            output.span(imports).start + 1
        } else {
            let root: &RawValue = serde_json::from_slice(self.authored)?;
            token.extend_from_slice(b"\"imports\":{");
            output.span(root).start + 1
        };
        serde_json::to_writer(&mut token, &alias)?;
        token.push(b':');
        serde_json::to_writer(&mut token, relative_uri)?;
        if imports.is_none() {
            // A native root always has the version member to follow this.
            token.extend_from_slice(b"},");
        } else if !self.imports.0.is_empty() {
            token.push(b',');
        }
        output.push(offset..offset, token)?;
        Ok(LinkedPenImportAddition {
            alias,
            bytes: output.finish()?.into_owned(),
        })
    }

    /// Change one declared alias's URI, replacing only its top-level JSON
    /// string value. This neither opens the source nor changes any refs.
    pub fn relocate_library_import(
        &self,
        alias: &str,
        relative_uri: &str,
    ) -> Result<Cow<'a, [u8]>, LinkedPenEditError> {
        let unknown_alias = || LinkedPenEditError::UnknownImportAlias(alias.into());
        let old = self.imports.source(alias).ok_or_else(unknown_alias)?;
        self.validate_import_uri(relative_uri, Some(alias))?;
        if downward_uri(old) == downward_uri(relative_uri) {
            return Ok(Cow::Borrowed(self.authored));
        }
        let RawImports { imports } = serde_json::from_slice(self.authored)?;
        let raw = imports.ok_or_else(unknown_alias)?;
        let values: BTreeMap<String, &'a RawValue> = serde_json::from_str(raw.get())?;
        let value = values.get(alias).copied().ok_or_else(unknown_alias)?;
        let mut output = EditOutput::new(self.authored);
        output.push(output.span(value), serde_json::to_vec(relative_uri)?)?;
        output.finish()
    }

    fn validate_import_uri(
        &self,
        relative_uri: &str,
        relocating: Option<&str>,
    ) -> Result<(), LinkedPenEditError> {
        if relative_uri.len() > MAX_DOCUMENT_BYTES {
            return Err(LinkedPenEditError::SizeLimit);
        }
        if !portable_uri(relative_uri) {
            return Err(LinkedPenEditError::InvalidImportUri);
        }
        if self.imports.declarations().any(|(alias, previous)| {
            Some(alias) != relocating && downward_uri(previous) == downward_uri(relative_uri)
        }) {
            return Err(LinkedPenEditError::DuplicateImportUri(relative_uri.into()));
        }
        Ok(())
    }

    /// Read a unique authored instance's exact qualified target. This validates
    /// the declared alias, not the availability or contents of its library.
    pub fn authored_reference_target(
        &self,
        instance_id: &str,
    ) -> Result<String, LinkedPenEditError> {
        let layers = self.find_layers([instance_id])?;
        self.reference_target(instance_id, layers[instance_id])
    }

    /// Validate and serialize a batch against the original native consumer.
    /// All unedited bytes are copied verbatim. Empty and no-op batches borrow
    /// the input. On error there is no partial result and the input is unchanged.
    ///
    /// A host must start each batch from its current authored bytes, translate
    /// supported commands using authored IDs and parent-local coordinates, and
    /// use the result as its next authored revision. Reparse that revision to
    /// rebuild paint separately. There is deliberately no conversion from a
    /// canonical editor snapshot or a paint projection: both can lose native
    /// properties and the manifest. No source bindings are needed here.
    pub fn apply_authored_edits(
        &self,
        edits: &[LinkedPenEdit<'_>],
    ) -> Result<Cow<'a, [u8]>, LinkedPenEditError> {
        self.apply_authored_changes(edits, &[], &LinkedPenCatalogue::default())
    }

    /// Combine field edits with plain root insertions, using the catalogue
    /// from this consumer's bound sources to admit targets and original names.
    /// No catalogue data besides the reference address and name is written.
    pub fn apply_authored_changes(
        &self,
        edits: &[LinkedPenEdit<'_>],
        insertions: &[LinkedPenReferenceInsertion<'_>],
        catalogue: &LinkedPenCatalogue,
    ) -> Result<Cow<'a, [u8]>, LinkedPenEditError> {
        if edits.is_empty() && insertions.is_empty() {
            return Ok(Cow::Borrowed(self.authored));
        }
        if !self.has_authoring_session() {
            return Err(LinkedPenEditError::NotLinkedConsumer);
        }
        let layers = if edits.is_empty() {
            BTreeMap::new()
        } else {
            self.find_layers(edits.iter().map(|edit| edit.id()))?
        };
        let mut output = EditOutput::new(self.authored);
        for &edit in edits {
            let id = edit.id();
            let layer = layers[id];
            let anchor = layer.id.expect("matched layer has an authored id");
            match edit {
                LinkedPenEdit::UpdateReference {
                    expected_target,
                    position,
                    name,
                    ..
                } => {
                    let target = self.reference_target(id, layer)?;
                    if target != expected_target {
                        return Err(LinkedPenEditError::TargetChanged {
                            id: id.into(),
                            expected: expected_target.into(),
                            actual: target,
                        });
                    }
                    if let Some((x, y)) = position {
                        if !x.is_finite() || !y.is_finite() {
                            return Err(LinkedPenEditError::InvalidPosition { id: id.into() });
                        }
                        output.set::<f64, _>(id, anchor, "x", layer.x, &x)?;
                        output.set::<f64, _>(id, anchor, "y", layer.y, &y)?;
                    }
                    if let Some(name) = name {
                        output.set_text(id, anchor, "name", layer.name, name)?;
                    }
                }
                LinkedPenEdit::SetLocalText { content, .. } => {
                    if string(layer.kind).as_deref() != Some("text") {
                        return Err(LinkedPenEditError::NotLocalText { id: id.into() });
                    }
                    output.set_text(id, anchor, "content", layer.content, content)?;
                }
            }
        }
        if !insertions.is_empty() {
            insertion::splice_insertions(self, insertions, catalogue, &mut output)?;
        }
        output.finish()
    }

    fn reference_target(
        &self,
        id: &str,
        layer: RawLayer<'_>,
    ) -> Result<String, LinkedPenEditError> {
        let target = string(layer.target).unwrap_or_default();
        let (alias, _) = qualified_target(&target)
            .filter(|_| string(layer.kind).as_deref() == Some("ref"))
            .ok_or_else(|| LinkedPenEditError::NotLinkedReference { id: id.into() })?;
        if self.imports.source(alias).is_none() {
            return Err(LinkedPenEditError::UndeclaredAlias {
                id: id.into(),
                alias: alias.into(),
            });
        }
        Ok(target)
    }

    fn find_layers<'id>(
        &self,
        ids: impl IntoIterator<Item = &'id str>,
    ) -> Result<BTreeMap<&'id str, RawLayer<'a>>, LinkedPenEditError> {
        if !self.has_authoring_session() {
            return Err(LinkedPenEditError::NotLinkedConsumer);
        }
        let mut matches = BTreeMap::new();
        for id in ids {
            if !valid_id(id) {
                return Err(LinkedPenEditError::InvalidLayerId { id: id.into() });
            }
            if matches.insert(id, None).is_some() {
                return Err(LinkedPenEditError::DuplicateEdit { id: id.into() });
            }
        }

        let tree: RawTree<'a> = serde_json::from_slice(self.authored)?;
        let mut pending = array(tree.children)?;
        for page in array(tree.pages)? {
            if page.get().starts_with('{') {
                let page: RawTree<'a> = serde_json::from_str(page.get())?;
                pending.extend(array(page.children)?);
            }
        }
        while let Some(raw) = pending.pop() {
            if !raw.get().starts_with('{') {
                continue;
            }
            let layer: RawLayer<'a> = serde_json::from_str(raw.get())?;
            #[cfg(not(target_arch = "wasm32"))]
            let layer = RawLayer {
                object: Some(raw),
                ..layer
            };
            if let Some(id) = string(layer.id) {
                if let Some(found) = matches.get_mut(id.as_str()) {
                    if found.replace(layer).is_some() {
                        return Err(LinkedPenEditError::AmbiguousLayer { id });
                    }
                }
            }
            // Neither inline ref children nor descendants are authoring targets.
            if string(layer.kind).is_some_and(|kind| kind != "ref") {
                pending.extend(array(layer.children)?);
            }
        }
        matches
            .into_iter()
            .map(|(id, layer)| {
                layer
                    .map(|layer| (id, layer))
                    .ok_or_else(|| LinkedPenEditError::LayerNotFound { id: id.into() })
            })
            .collect()
    }

    fn has_authoring_session(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if self.imports.0.is_empty() && self.has_variant_sets() {
            return true;
        }
        !self.imports.0.is_empty()
    }
}

// Read only structural and editable fields. Keep values as borrowed slices
// so the writer does not have to round-trip even unknown JSON number spellings,
// escapes, key order, or fields inside an unsupported layer.
#[derive(Deserialize)]
pub(super) struct RawTree<'a> {
    #[serde(borrow)]
    pub(super) children: Option<&'a RawValue>,
    #[serde(borrow)]
    pub(super) pages: Option<&'a RawValue>,
}

#[derive(Deserialize)]
struct RawImports<'a> {
    #[serde(borrow)]
    imports: Option<&'a RawValue>,
}

#[derive(Clone, Copy, Deserialize)]
struct RawLayer<'a> {
    #[cfg(not(target_arch = "wasm32"))]
    #[serde(skip)]
    object: Option<&'a RawValue>,
    #[serde(borrow)]
    id: Option<&'a RawValue>,
    #[serde(borrow, rename = "type")]
    kind: Option<&'a RawValue>,
    #[serde(borrow, rename = "ref")]
    target: Option<&'a RawValue>,
    #[cfg(not(target_arch = "wasm32"))]
    #[serde(borrow, default, deserialize_with = "present")]
    variant: Option<&'a RawValue>,
    #[cfg(not(target_arch = "wasm32"))]
    #[serde(borrow, default, deserialize_with = "present")]
    reusable: Option<&'a RawValue>,
    #[cfg(not(target_arch = "wasm32"))]
    #[serde(borrow, default, deserialize_with = "present")]
    descendants: Option<&'a RawValue>,
    #[cfg(not(target_arch = "wasm32"))]
    #[serde(borrow)]
    layout: Option<&'a RawValue>,
    #[serde(borrow)]
    children: Option<&'a RawValue>,
    #[serde(borrow, default, deserialize_with = "present")]
    x: Option<&'a RawValue>,
    #[serde(borrow, default, deserialize_with = "present")]
    y: Option<&'a RawValue>,
    #[serde(borrow, default, deserialize_with = "present")]
    name: Option<&'a RawValue>,
    #[serde(borrow, default, deserialize_with = "present")]
    content: Option<&'a RawValue>,
}

fn present<'de: 'a, 'a, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<&'a RawValue>, D::Error> {
    // An explicit null still has a field to replace, not an insertion point.
    <&RawValue>::deserialize(deserializer).map(Some)
}

fn string(raw: Option<&RawValue>) -> Option<String> {
    serde_json::from_str(raw?.get()).ok()
}

fn downward_uri(uri: &str) -> &str {
    uri.strip_prefix("./").unwrap_or(uri)
}

pub(super) fn array(raw: Option<&RawValue>) -> Result<Vec<&RawValue>, serde_json::Error> {
    match raw {
        Some(raw) if raw.get().starts_with('[') => serde_json::from_str(raw.get()),
        _ => Ok(Vec::new()),
    }
}

pub(super) struct EditOutput<'a> {
    original: &'a [u8],
    splices: Vec<(Range<usize>, Vec<u8>)>,
    removed: usize,
    inserted: usize,
}

impl<'a> EditOutput<'a> {
    fn new(original: &'a [u8]) -> Self {
        Self {
            original,
            splices: Vec::new(),
            removed: 0,
            inserted: 0,
        }
    }

    fn set_text(
        &mut self,
        id: &str,
        anchor: &'a RawValue,
        key: &'static str,
        current: Option<&'a RawValue>,
        value: &str,
    ) -> Result<(), LinkedPenEditError> {
        if value.len() > MAX_DOCUMENT_BYTES {
            return Err(LinkedPenEditError::SizeLimit);
        }
        self.set::<String, _>(id, anchor, key, current, value)
    }

    fn set<T, U>(
        &mut self,
        id: &str,
        anchor: &'a RawValue,
        key: &'static str,
        current: Option<&'a RawValue>,
        value: &U,
    ) -> Result<(), LinkedPenEditError>
    where
        T: DeserializeOwned + PartialEq<U>,
        U: ?Sized + Serialize,
    {
        let mut encoded = Vec::new();
        let range = if let Some(raw) = current {
            let before: Option<T> = serde_json::from_str(raw.get())
                .map_err(|_| LinkedPenEditError::UnsupportedProperty { id: id.into(), key })?;
            if before.as_ref().is_some_and(|old| old == value) {
                return Ok(());
            }
            self.span(raw)
        } else {
            // Insert after the existing id value. There is already an object
            // member to precede the comma, even if id was the last member.
            let after_id = self.span(anchor).end;
            encoded = format!(",\"{key}\":").into_bytes();
            after_id..after_id
        };
        serde_json::to_writer(&mut encoded, value)?;
        self.push(range, encoded)
    }

    pub(super) fn push(
        &mut self,
        range: Range<usize>,
        encoded: Vec<u8>,
    ) -> Result<(), LinkedPenEditError> {
        self.inserted += encoded.len();
        if self.inserted > MAX_DOCUMENT_BYTES {
            return Err(LinkedPenEditError::SizeLimit);
        }
        self.removed += range.len();
        self.splices.push((range, encoded));
        Ok(())
    }

    pub(super) fn span(&self, raw: &'a RawValue) -> Range<usize> {
        // All RawValues come from serde's borrowed deserializer reading
        // original or a subslice of it. No offset is supplied by the caller.
        let literal = raw.get().as_bytes();
        let start = literal.as_ptr().addr() - self.original.as_ptr().addr();
        let end = start + literal.len();
        debug_assert_eq!(self.original.get(start..end), Some(literal));
        start..end
    }

    fn finish(mut self) -> Result<Cow<'a, [u8]>, LinkedPenEditError> {
        if self.splices.is_empty() {
            return Ok(Cow::Borrowed(self.original));
        }
        let size = self.original.len() - self.removed + self.inserted;
        if size > MAX_DOCUMENT_BYTES {
            return Err(LinkedPenEditError::SizeLimit);
        }

        // Stable ordering retains the order of several absent fields inserted
        // at one anchor. Existing values in different fields do not overlap.
        self.splices.sort_by_key(|(range, _)| range.start);
        let mut bytes = Vec::with_capacity(size);
        let mut cursor = 0;
        for (range, encoded) in self.splices {
            bytes.extend_from_slice(&self.original[cursor..range.start]);
            bytes.extend_from_slice(&encoded);
            cursor = range.end;
        }
        bytes.extend_from_slice(&self.original[cursor..]);
        Ok(Cow::Owned(bytes))
    }
}

#[derive(Debug)]
pub enum LinkedPenEditError {
    NotLinkedConsumer,
    InvalidImportUri,
    DuplicateImportUri(String),
    UnknownImportAlias(String),
    ImportLimit,
    InvalidLayerId {
        id: String,
    },
    DuplicateEdit {
        id: String,
    },
    LayerNotFound {
        id: String,
    },
    AmbiguousLayer {
        id: String,
    },
    NotLinkedReference {
        id: String,
    },
    UndeclaredAlias {
        id: String,
        alias: String,
    },
    TargetChanged {
        id: String,
        expected: String,
        actual: String,
    },
    NotLocalText {
        id: String,
    },
    InvalidPosition {
        id: String,
    },
    InsertIdInUse {
        id: String,
    },
    UnsupportedRootList {
        list: super::LinkedPenRootList,
    },
    InvalidInsertionGap {
        list: super::LinkedPenRootList,
        before: usize,
    },
    UnknownInsertTarget {
        target: String,
    },
    InvalidInsertName {
        id: String,
    },
    UnsupportedProperty {
        id: String,
        key: &'static str,
    },
    SizeLimit,
    Json(serde_json::Error),
}

impl fmt::Display for LinkedPenEditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotLinkedConsumer => f.write_str("expected a writable native Pen session"),
            Self::InvalidImportUri => f.write_str("expected a downward relative Pen library path"),
            Self::DuplicateImportUri(uri) => write!(f, "Pen library {uri:?} is already declared"),
            Self::UnknownImportAlias(alias) => {
                write!(f, "Pen library alias {alias:?} is not declared")
            }
            Self::ImportLimit => f.write_str("linked Pen library declaration limit exceeded"),
            Self::InvalidLayerId { id } => write!(f, "invalid authored layer id {id:?}"),
            Self::DuplicateEdit { id } => write!(f, "more than one edit for Pen layer {id:?}"),
            Self::LayerNotFound { id } => write!(f, "no authored Pen layer {id:?}"),
            Self::AmbiguousLayer { id } => write!(f, "ambiguous authored Pen layer {id:?}"),
            Self::NotLinkedReference { id } => write!(f, "{id:?} is not a qualified Pen reference"),
            Self::UndeclaredAlias { id, alias } => {
                write!(f, "Pen reference {id:?} uses undeclared alias {alias:?}")
            }
            Self::TargetChanged {
                id,
                expected,
                actual,
            } => {
                write!(
                    f,
                    "Pen reference {id:?} targets {actual:?}, not {expected:?}"
                )
            }
            Self::NotLocalText { id } => write!(f, "{id:?} is not a local Pen text layer"),
            Self::InvalidPosition { id } => write!(f, "position of {id:?} must be finite"),
            Self::InsertIdInUse { id } => {
                write!(f, "linked Pen insertion id {id:?} is already in use")
            }
            Self::UnsupportedRootList { list } => write!(
                f,
                "linked Pen insertion cannot address {list:?} in the native file"
            ),
            Self::InvalidInsertionGap { list, before } => {
                write!(f, "linked Pen insertion gap {before} is outside {list:?}")
            }
            Self::UnknownInsertTarget { target } => {
                write!(f, "{target:?} is not an available linked Pen component")
            }
            Self::InvalidInsertName { id } => write!(
                f,
                "new linked Pen instance {id:?} must use the source component name"
            ),
            Self::UnsupportedProperty { id, key } => {
                write!(f, "cannot overwrite the authored {key:?} value on {id:?}")
            }
            Self::SizeLimit => f.write_str("edited Pen document exceeds the byte limit"),
            Self::Json(err) => write!(f, "cannot edit the authored Pen JSON: {err}"),
        }
    }
}

impl std::error::Error for LinkedPenEditError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Json(err) => Some(err),
            _ => None,
        }
    }
}

impl From<serde_json::Error> for LinkedPenEditError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}
