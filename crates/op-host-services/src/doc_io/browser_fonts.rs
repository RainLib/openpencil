//! Single-file, versioned font assets for the macOS Desktop editor. No paths,
//! URLs, profile reads, or registry changes are part of opening this table.

mod format;

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use base64::{display::Base64Display, engine::general_purpose::STANDARD, Engine as _};
use jian_ops_schema::{image_table::SaveImageOrder, node::ImageSrc};
use op_editor_core::{
    browser_fonts::{self, BrowserFonts, MAX_FACES, MAX_FACE_BYTES, MAX_TOTAL_BYTES},
    EditorState,
};
use serde::{
    de::{Error, MapAccess, Visitor},
    ser::SerializeMap,
    Deserialize, Serialize, Serializer,
};
use sha2::{Digest, Sha256};

const FIELD: &str = "browserFontAssets";
const VERSION: u8 = 1;
const MAX_ENCODED_FACE: usize = MAX_FACE_BYTES.div_ceil(3) * 4;
const MAX_WIRE_BYTES: usize = MAX_TOTAL_BYTES.div_ceil(3) * 4 + 8 * 1024;

pub struct ValidatedFace {
    pub id: String,
    pub family: String,
    pub weight: u16,
    pub italic: bool,
    pub variable_weight: Option<[u16; 2]>,
}

/// The exact native parser used when building the document's render manager.
/// Do not claim synthesized weight/slant or a non-normal width was captured.
pub fn validate_face(bytes: &[u8]) -> Option<ValidatedFace> {
    let face = face_metadata(bytes)?;
    Some(ValidatedFace {
        id: format!("{:x}", Sha256::digest(bytes)),
        family: face.family,
        weight: face.weight,
        italic: face.italic,
        variable_weight: face.variable_weight,
    })
}

pub fn document_families(fonts: &BrowserFonts) -> Vec<String> {
    fonts
        .iter()
        .filter_map(|(_, bytes)| face_metadata(bytes).map(|face| face.family))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

struct FaceMetadata {
    family: String,
    weight: u16,
    italic: bool,
    variable_weight: Option<[u16; 2]>,
}

fn face_metadata(bytes: &[u8]) -> Option<FaceMetadata> {
    if bytes.len() > MAX_FACE_BYTES {
        return None;
    }
    format::font_extension(bytes)?;
    let face = jian_skia::with_font_lock(|| {
        use skia_safe::font_style::{Slant, Width};
        let face = skia_safe::FontMgr::new().new_from_data(bytes, None)?;
        let style = face.font_style();
        if style.width() != Width::NORMAL || style.slant() == Slant::Oblique {
            return None;
        }
        let variable_weight = face.variation_design_parameters().and_then(|axes| {
            let wght = skia_safe::FourByteTag::from_chars('w', 'g', 'h', 't');
            let axis = axes.iter().find(|axis| axis.tag == wght)?;
            let lo = axis.min.ceil().max(1.0);
            let hi = axis.max.floor().min(1000.0);
            (axis.min.is_finite() && axis.max.is_finite() && lo <= hi)
                .then_some([lo as u16, hi as u16])
        });
        Some(FaceMetadata {
            family: face.family_name(),
            weight: u16::try_from(*style.weight()).ok()?,
            italic: style.slant() == Slant::Italic,
            variable_weight,
        })
    })?;
    let family = &face.family;
    if family.len() > 512
        || family.trim().is_empty()
        || family.chars().any(char::is_control)
        || family
            .as_bytes()
            .get(..browser_fonts::ALIAS_PREFIX.len())
            .is_some_and(|prefix| {
                prefix.eq_ignore_ascii_case(browser_fonts::ALIAS_PREFIX.as_bytes())
            })
        || !(1..=1000).contains(&face.weight)
    {
        return None;
    }
    Some(face)
}

pub(crate) fn is_op(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("op"))
}

pub fn has_missing_assets(state: &EditorState) -> bool {
    let mut missing = false;
    browser_fonts::visit_references(&state.doc, |id| {
        missing |= !state.browser_fonts.contains(id)
    });
    missing
}

/// Read only referenced blobs from the mapped .op being opened. A failure
/// leaves the alias and CSS fallback untouched so the editor can warn on open.
pub(super) fn load(src: &str, state: &mut EditorState) {
    if !has_missing_assets(state) {
        return;
    }
    let Some(raw) =
        op_pen_loader::top_level_source_field(src, FIELD).filter(|s| s.len() <= MAX_WIRE_BYTES)
    else {
        return;
    };
    let Ok(wire) = serde_json::from_str::<Wire<'_>>(raw) else {
        return;
    };
    if wire.version != VERSION {
        return;
    }
    let mut used = BTreeSet::new();
    browser_fonts::visit_references(&state.doc, |id| {
        if let Some((&key, _)) = wire.assets.0.get_key_value(id) {
            used.insert(key);
        }
    });
    let mut read_bytes = 0;
    for id in used {
        let encoded = wire.assets.0[id];
        if encoded.len() > MAX_ENCODED_FACE {
            continue;
        }
        let Ok(bytes) = STANDARD.decode(encoded) else {
            continue;
        };
        if read_bytes + bytes.len() > MAX_TOTAL_BYTES {
            continue;
        }
        read_bytes += bytes.len();
        if format!("{:x}", Sha256::digest(&bytes)) != id {
            continue;
        }
        if let Some(face) = face_metadata(&bytes) {
            state
                .browser_fonts
                .insert_validated(id.to_owned(), bytes, face.variable_weight);
        }
    }
    browser_fonts::visit_weighted_references(&state.doc, |id, weight| {
        state.browser_fonts.track_variable_weight(id, weight);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_font_manifest_bounds_and_names() {
        let id = "0".repeat(64);
        let duplicate = format!(r#"{{"version":1,"assets":{{"{id}":"AA==","{id}":"AA=="}}}}"#);
        assert!(serde_json::from_str::<Wire<'_>>(&duplicate).is_err());
        let path = r#"{"version":1,"assets":{"../outside.ttf":"AA=="}}"#;
        assert!(serde_json::from_str::<Wire<'_>>(path).is_err());
        let mut assets = BTreeMap::new();
        for i in 0..MAX_FACES {
            assets.insert(format!("{i:064x}"), "AA==");
        }
        let wire = |assets: &BTreeMap<_, _>| {
            serde_json::json!({"version": VERSION, "assets": assets}).to_string()
        };
        assert!(serde_json::from_str::<Wire<'_>>(&wire(&assets)).is_ok());
        assets.insert("f".repeat(64), "AA==");
        assert!(serde_json::from_str::<Wire<'_>>(&wire(&assets)).is_err());
    }

    #[test]
    fn browser_font_manifest_does_not_follow_a_path_or_accept_wrong_bytes() {
        let id = format!("{:x}", Sha256::digest(b"not a font"));
        let font_family = format!("{}{id}, serif", browser_fonts::ALIAS_PREFIX);
        let mut wire = serde_json::json!({
            "version": "1.0",
            "children": [{"type":"text", "id":"label", "fontFamily": font_family, "content":"hi"}],
            "browserFontAssets": {"version": VERSION, "assets": {(id.clone()): STANDARD.encode(b"wrong digest")}}
        });
        let mut state = EditorState::from_document(serde_json::from_value(wire.clone()).unwrap());
        load(&wire.to_string(), &mut state);
        assert!(state.browser_fonts.is_empty());
        wire[FIELD]["assets"][id.as_str()] = STANDARD.encode(b"not a font").into();
        load(&wire.to_string(), &mut state);
        assert!(has_missing_assets(&state));
        wire[FIELD]["assets"][id.as_str()] = "file:///private/font.ttf".into();
        load(&wire.to_string(), &mut state);
        assert!(state.browser_fonts.is_empty());
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire<'a> {
    version: u8,
    #[serde(borrow)]
    assets: EncodedAssets<'a>,
}

struct EncodedAssets<'a>(BTreeMap<&'a str, &'a str>);

impl<'de: 'a, 'a> Deserialize<'de> for EncodedAssets<'a> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct BoundedAssets;
        impl<'de> Visitor<'de> for BoundedAssets {
            type Value = EncodedAssets<'de>;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a bounded map of SHA-256 font assets")
            }

            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
                let mut entries = BTreeMap::new();
                while let Some(id) = map.next_key::<&str>()? {
                    if entries.len() == MAX_FACES
                        || !browser_fonts::valid_id(id)
                        || entries.contains_key(id)
                    {
                        return Err(M::Error::custom(
                            "invalid, duplicate or excess font asset id",
                        ));
                    }
                    entries.insert(id, map.next_value::<&str>()?);
                }
                Ok(EncodedAssets(entries))
            }
        }
        deserializer
            .deserialize_map(BoundedAssets)
            .map(|entries| EncodedAssets(entries.0))
    }
}

/// Add one top-level extension to the already-streamed typed document.
/// Delegate the image-source prepass so font assets never perturb image IO.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct DocumentWithFonts<'a, D: ?Sized> {
    #[serde(flatten)]
    document: &'a D,
    browser_font_assets: Manifest<'a>,
}

impl<'a, D: ?Sized> DocumentWithFonts<'a, D> {
    pub(super) fn new(document: &'a D, fonts: &'a BrowserFonts) -> Self {
        Self {
            document,
            browser_font_assets: Manifest {
                version: VERSION,
                assets: AssetBytes(fonts),
            },
        }
    }
}

impl<D: SaveImageOrder + ?Sized> SaveImageOrder for DocumentWithFonts<'_, D> {
    fn visit_save_image_sources(&self, visit: &mut dyn FnMut(&ImageSrc)) {
        self.document.visit_save_image_sources(visit);
    }
}

#[derive(Serialize)]
struct Manifest<'a> {
    version: u8,
    assets: AssetBytes<'a>,
}

struct AssetBytes<'a>(&'a BrowserFonts);

impl Serialize for AssetBytes<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        struct Encoded<'a>(&'a [u8]);
        impl Serialize for Encoded<'_> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_str(&Base64Display::new(self.0, &STANDARD))
            }
        }
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (id, bytes) in self.0.iter() {
            map.serialize_entry(id, &Encoded(bytes))?;
        }
        map.end()
    }
}
