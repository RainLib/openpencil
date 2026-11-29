//! Authored edits and a separate in-memory canvas projection for linked
//! native Pen libraries. This does not change normal File Open/Save.

mod authoring;
mod canvas;
mod canvas_edits;
mod catalogue;
mod insertion;
mod projection;
mod styles;

pub use authoring::{LinkedPenEdit, LinkedPenEditError, LinkedPenImportAddition};
pub use canvas::{
    linked_asset_libraries, source_slices, LinkedPenCanvas, LinkedPenCanvasError,
    LinkedPenCanvasRevision, LinkedPenCanvasSnapshot, LinkedPenSavedRevision, LinkedPenSources,
};
pub use catalogue::{LinkedPenCatalogue, LinkedPenComponentAsset, LinkedPenLibraryAsset};
pub use insertion::{LinkedPenInsertionIdentity, LinkedPenReferenceInsertion, LinkedPenRootList};

use std::collections::BTreeMap;
use std::fmt;

use jian_ops_schema::{OpsSchemaError, PenDocument};
use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value};

use super::PenDevImportDiagnostic;
use styles::{StyleScope, Theme};

/// Maximum bytes per linked native consumer or library document.
pub const MAX_DOCUMENT_BYTES: usize = 4 * 1024 * 1024;
const MAX_IMPORTS: usize = 32;
/// Maximum combined bytes a host may bind for one consumer.
pub const MAX_BOUND_BYTES: usize = 16 * 1024 * 1024;

/// A browser-only picker cannot supply a linked consumer's filesystem
/// binding. Detect declarations (including malformed nonempty manifests)
/// before falling back to loading a canonical shadow.
pub fn declares_library_imports(src: &str) -> bool {
    struct Probe;
    impl<'de> Visitor<'de> for Probe {
        type Value = bool;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a document object")
        }

        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<bool, M::Error> {
            let mut found = false;
            while let Some(key) = map.next_key::<String>()? {
                if key == "imports" {
                    let raw = map.next_value::<&serde_json::value::RawValue>()?.get();
                    let empty = raw
                        .strip_prefix('{')
                        .and_then(|rest| rest.strip_suffix('}'))
                        .is_some_and(|inner| inner.trim().is_empty());
                    found |= !empty && raw != "null";
                } else {
                    map.next_value::<de::IgnoredAny>()?;
                }
            }
            Ok(found)
        }
    }
    serde_json::Deserializer::from_str(src)
        .deserialize_map(Probe)
        .unwrap_or(false)
}

/// Exact authored alias-to-relative-URI declarations. URIs are not accessed,
/// joined, decoded, or normalized by the loader.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct PenImportManifest(BTreeMap<String, String>);

impl PenImportManifest {
    pub fn declarations(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0
            .iter()
            .map(|(alias, uri)| (alias.as_str(), uri.as_str()))
    }

    pub fn source(&self, alias: &str) -> Option<&str> {
        self.0.get(alias).map(String::as_str)
    }
}

impl<'de> Deserialize<'de> for PenImportManifest {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct ManifestVisitor;

        impl<'de> Visitor<'de> for ManifestVisitor {
            type Value = PenImportManifest;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object mapping library aliases to relative Pen URIs")
            }

            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let mut imports = BTreeMap::new();
                while let Some((alias, uri)) = map.next_entry::<String, String>()? {
                    if imports.len() == MAX_IMPORTS {
                        return Err(de::Error::custom("too many Pen library declarations"));
                    }
                    if !valid_id(&alias) {
                        return Err(de::Error::custom(format!(
                            "invalid Pen library alias {alias:?}"
                        )));
                    }
                    if !portable_uri(&uri) {
                        return Err(de::Error::custom(format!(
                            "unsupported relative Pen library URI for {alias:?}: {uri:?}"
                        )));
                    }
                    if imports.insert(alias.clone(), uri).is_some() {
                        return Err(de::Error::custom(format!(
                            "duplicate Pen library alias {alias:?}"
                        )));
                    }
                }
                Ok(PenImportManifest(imports))
            }
        }

        deserializer.deserialize_map(ManifestVisitor)
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 256
        && !id.contains([':', '/', '\\'])
        && !id.chars().any(|ch| ch.is_whitespace() || ch.is_control())
}

fn qualified_target(target: &str) -> Option<(&str, &str)> {
    target
        .split_once(':')
        .filter(|(alias, component)| valid_id(alias) && valid_id(component))
}

/// The native manifest and local hosts accept literal downward paths only.
pub fn portable_uri(uri: &str) -> bool {
    // Accept a literal downward relative path with optional `./`. Do not
    // guess at URI decoding, Windows paths, or parent-directory grants.
    let path = uri.strip_prefix("./").unwrap_or(uri);
    !path.contains(['\\', ':', '%', '?', '#'])
        && !path.chars().any(char::is_control)
        && path
            .split('/')
            .all(|part| !part.is_empty() && part.trim() == part && !matches!(part, "." | ".."))
}

#[derive(Debug, Deserialize)]
struct PenWire {
    #[serde(default)]
    imports: PenImportManifest,
    #[serde(flatten)]
    body: Map<String, Value>,
}

/// An authored Pen file and its import manifest. Edit this source with
/// [`Self::apply_authored_edits`] or [`Self::apply_authored_changes`], not by
/// serializing a `PenDocument`.
pub struct LinkedPenDocument<'a> {
    authored: &'a [u8],
    imports: PenImportManifest,
    body: Map<String, Value>,
}

impl<'a> LinkedPenDocument<'a> {
    /// Read a bounded native Pen 2.x JSON object without resolving any URI.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, LinkedPenError> {
        if bytes.len() > MAX_DOCUMENT_BYTES {
            return Err(LinkedPenError::SizeLimit("one Pen document"));
        }
        // The flattened wire struct uses serde_json's normal depth limit.
        let wire: PenWire = serde_json::from_slice(bytes).map_err(LinkedPenError::Json)?;
        let body = Value::Object(wire.body);
        if !super::pen_dev_compat::is_pen_dev_document(&body) {
            return Err(LinkedPenError::NotNativePen);
        }
        let Value::Object(body) = body else {
            unreachable!()
        };
        Ok(Self {
            authored: bytes,
            imports: wire.imports,
            body,
        })
    }

    pub fn imports(&self) -> &PenImportManifest {
        &self.imports
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn has_variant_sets(&self) -> bool {
        projection::layers(&self.body)
            .any(|node| node.get("type").and_then(Value::as_str) == Some("variants"))
    }

    /// Exact no-edit round trip, including whitespace, imported links, and
    /// unrecognized authoring fields. Never serialize the paint projection in
    /// place of these bytes.
    pub fn authored_bytes(&self) -> &'a [u8] {
        self.authored
    }

    /// Resolve only explicitly supplied bytes, keyed by exact declared alias.
    /// An undeclared input is ignored. Re-project with updated bytes to refresh
    /// inheritance. This core neither opens files nor looks up assets.
    pub fn project_for_canvas(
        &self,
        source_bytes: &BTreeMap<&str, &[u8]>,
        active_theme: &BTreeMap<String, String>,
    ) -> Result<LinkedPenProjection, LinkedPenError> {
        let mut diagnostics = Vec::new();
        let sources = self.bound_sources(source_bytes, &mut diagnostics)?;
        let consumer_styles = StyleScope::parse(&self.body)?;
        let mut theme = default_theme(&consumer_styles, &sources);
        theme.extend(
            active_theme
                .iter()
                .map(|(key, value)| (key.clone(), value.clone())),
        );

        let mut body = self.body.clone();
        projection::project(
            &mut body,
            &self.imports,
            &sources,
            &consumer_styles,
            &theme,
            &mut diagnostics,
        )?;
        decode_paint_body(body, diagnostics)
    }

    fn bound_sources<'manifest, 'bytes>(
        &'manifest self,
        source_bytes: &BTreeMap<&str, &'bytes [u8]>,
        diagnostics: &mut Vec<LinkedPenIssue>,
    ) -> Result<BTreeMap<&'manifest str, Source<'bytes>>, LinkedPenError> {
        let mut sources = BTreeMap::new();
        let mut bound_bytes = 0;
        for (alias, uri) in self.imports.declarations() {
            let Some(bytes) = source_bytes.get(alias).copied() else {
                diagnostics.push(LinkedPenIssue::MissingSource {
                    alias: alias.to_owned(),
                    relative_uri: uri.to_owned(),
                });
                continue;
            };
            bound_bytes += bytes.len().min(MAX_BOUND_BYTES + 1);
            if bound_bytes > MAX_BOUND_BYTES {
                return Err(LinkedPenError::SizeLimit("total bound library bytes"));
            }
            match Source::parse(bytes) {
                Ok(source) => {
                    sources.insert(alias, source);
                }
                Err(error) => diagnostics.push(LinkedPenIssue::InvalidSource {
                    alias: alias.to_owned(),
                    relative_uri: uri.to_owned(),
                    error: error.to_string(),
                }),
            }
        }

        Ok(sources)
    }
}

fn default_theme(consumer_styles: &StyleScope, sources: &BTreeMap<&str, Source<'_>>) -> Theme {
    let mut theme = Theme::new();
    consumer_styles.add_defaults(None, &mut theme);
    for (&alias, source) in sources {
        source.styles.add_defaults(Some(alias), &mut theme);
    }
    theme
}

fn decode_paint_body(
    body: Map<String, Value>,
    diagnostics: Vec<LinkedPenIssue>,
) -> Result<LinkedPenProjection, LinkedPenError> {
    let source = serde_json::to_string(&body).map_err(LinkedPenError::Json)?;
    let mut pen_dev_diagnostics = Vec::new();
    // The same canonical compatibility pass as ordinary Open, without its
    // version logging. Conversion happens on the final layer ordering.
    let loaded = super::load_str_with_preprocess(&source, |value| {
        super::normalize_legacy_value(value, &mut pen_dev_diagnostics);
        super::patch_unsupported_version(value);
    })
    .map_err(LinkedPenError::Schema)?;

    Ok(LinkedPenProjection {
        document: loaded.value,
        diagnostics,
        pen_dev_diagnostics,
        schema_warnings: loaded.warnings,
    })
}

struct Source<'a> {
    wire: LinkedPenDocument<'a>,
    styles: StyleScope,
}

impl<'a> Source<'a> {
    fn parse(bytes: &'a [u8]) -> Result<Self, LinkedPenError> {
        let wire = LinkedPenDocument::parse(bytes)?;
        if !wire.imports.0.is_empty() {
            return Err(LinkedPenError::TransitiveImports);
        }
        for key in ["children", "pages"] {
            if wire.body.get(key).is_some_and(|value| {
                !value.is_null()
                    && value
                        .as_array()
                        .is_none_or(|rows| rows.iter().any(|row| !row.is_object()))
            }) {
                return Err(LinkedPenError::InvalidSourceLayers(key));
            }
        }
        let styles = StyleScope::parse(&wire.body)?;
        Ok(Self { wire, styles })
    }
}

/// Transient data for layout/render, separate from the authored consumer.
pub struct LinkedPenProjection {
    document: PenDocument,
    pub diagnostics: Vec<LinkedPenIssue>,
    pub pen_dev_diagnostics: Vec<PenDevImportDiagnostic>,
    pub schema_warnings: Vec<jian_ops_schema::LoadWarning>,
}

impl LinkedPenProjection {
    /// For the normal scene adapter, never for Save or editor state mutation.
    ///
    /// The regular layout path resolves flow and intrinsic sizes and may
    /// round positions through Taffy. When the projection already has the
    /// required numeric geometry, pass this to
    /// [`crate::pen_document_to_layout_scene_with_geometry_mode`] with
    /// `preserve_authored_geometry = true` to retain subpixel placement.
    /// This bypasses layout for the whole scene, not just linked instances.
    pub fn paint_document(&self) -> &PenDocument {
        &self.document
    }
}

#[derive(Debug)]
pub enum LinkedPenError {
    Json(serde_json::Error),
    NotNativePen,
    SizeLimit(&'static str),
    InvalidTheme,
    InvalidSourceLayers(&'static str),
    TransitiveImports,
    Schema(OpsSchemaError),
}

impl fmt::Display for LinkedPenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(err) => write!(f, "invalid Pen JSON: {err}"),
            Self::NotNativePen => f.write_str("expected a native Pen 2.x document"),
            Self::SizeLimit(scope) => write!(f, "linked Pen size limit exceeded for {scope}"),
            Self::InvalidTheme => f.write_str("expected a Pen layer theme map of axis to string"),
            Self::InvalidSourceLayers(key) => {
                write!(f, "expected a Pen library {key} array of layers")
            }
            Self::TransitiveImports => {
                f.write_str("transitive Pen library imports are not supported")
            }
            Self::Schema(err) => write!(f, "invalid projected Pen schema: {err}"),
        }
    }
}

impl std::error::Error for LinkedPenError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkedPenIssue {
    MissingSource {
        alias: String,
        relative_uri: String,
    },
    InvalidSource {
        alias: String,
        relative_uri: String,
        error: String,
    },
    UnresolvedReference {
        instance_id: String,
        target: String,
        reason: LinkedReferenceProblem,
    },
    UnmatchedOverride {
        instance_id: String,
        target: String,
        key: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkedReferenceProblem {
    InvalidTarget,
    UndeclaredAlias,
    SourceUnavailable,
    MissingReusableComponent,
    AmbiguousComponentId,
    UnsupportedLayer(String),
    UnsupportedOverride(String),
    InvalidLayerId,
    DuplicatePaintId(String),
    InvalidTheme,
    UnresolvedToken(String),
    UnsupportedProperty(String),
    ProjectionBudget,
}
