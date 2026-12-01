//! Native-only, render-ready Browser assets owned by one editor document.
//!
//! The digest alias is a concrete first family in an ordinary CSS stack. Other
//! hosts can skip it and use the remaining authored families without a codec.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use jian_ops_schema::{
    node::{text::FontWeight, PenNode, TextContent},
    PenDocument,
};

use crate::PenNodeExt;

pub const ALIAS_PREFIX: &str = "op-browser-font-v1-";
pub const MAX_FACES: usize = 16;
pub const MAX_FACE_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: usize = 12 * 1024 * 1024;

const MAX_CUSTOM_WEIGHTS: usize = 16;

#[derive(Clone)]
struct Asset {
    bytes: Arc<[u8]>,
    variable: Option<VariableWeights>,
}

type Assets = BTreeMap<String, Asset>;

/// The renderer can use the common editor weights and the exact nonstandard
/// weights seen at import. These are derived runtime data, not extra blobs
/// in the saved file.
#[derive(Clone)]
pub struct VariableWeights {
    range: [u16; 2],
    custom: BTreeSet<u16>,
}

impl VariableWeights {
    pub fn instances(&self) -> impl Iterator<Item = u16> + '_ {
        (100..=900)
            .step_by(100)
            .filter(|weight| self.contains(*weight))
            .chain(self.custom.iter().copied())
    }

    fn contains(&self, weight: u16) -> bool {
        (self.range[0]..=self.range[1]).contains(&weight)
    }
}

#[derive(Clone, Default)]
pub struct BrowserFonts {
    assets: Option<Arc<Assets>>,
}

impl std::fmt::Debug for BrowserFonts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BrowserFonts")
            .field("len", &self.len())
            .finish()
    }
}

impl BrowserFonts {
    pub fn len(&self) -> usize {
        self.assets.as_deref().map_or(0, Assets::len)
    }

    pub fn is_empty(&self) -> bool {
        self.assets.is_none()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &[u8])> {
        self.faces().map(|(id, bytes, _)| (id, bytes))
    }

    pub fn faces(&self) -> impl Iterator<Item = (&str, &[u8], Option<&VariableWeights>)> {
        self.assets
            .iter()
            .flat_map(|assets| assets.iter())
            .map(|(id, asset)| (id.as_str(), asset.bytes.as_ref(), asset.variable.as_ref()))
    }

    pub fn contains(&self, id: &str) -> bool {
        self.assets
            .as_ref()
            .is_some_and(|assets| assets.contains_key(id))
    }

    pub fn same_snapshot(&self, other: &Self) -> bool {
        match (&self.assets, &other.assets) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }

    /// Store renderer-validated bytes. The host verifies the actual digest
    /// and container before calling this, including on reopen of untrusted files.
    pub fn insert_validated(
        &mut self,
        id: String,
        bytes: Vec<u8>,
        variable_range: Option<[u16; 2]>,
    ) -> bool {
        if !valid_id(&id) || bytes.is_empty() || bytes.len() > MAX_FACE_BYTES {
            return false;
        }
        if let Some(assets) = &self.assets {
            if let Some(existing) = assets.get(&id) {
                return existing.bytes.as_ref() == bytes.as_slice();
            }
            if assets.len() == MAX_FACES
                || assets
                    .values()
                    .map(|asset| asset.bytes.len())
                    .sum::<usize>()
                    + bytes.len()
                    > MAX_TOTAL_BYTES
            {
                return false;
            }
        }
        let assets = self.assets.get_or_insert_with(|| Arc::new(Assets::new()));
        Arc::make_mut(assets).insert(
            id,
            Asset {
                bytes: bytes.into(),
                variable: variable_range.map(|range| VariableWeights {
                    range,
                    custom: BTreeSet::new(),
                }),
            },
        );
        true
    }

    /// A bound request may not silently resolve to a nearby weight. The
    /// capture falls back if another exact custom instance would exceed the
    /// per-face bound. Standard weights need no extra state.
    pub fn track_variable_weight(&mut self, id: &str, weight: u16) -> bool {
        let Some(assets) = self.assets.as_mut() else {
            return false;
        };
        let Some(variants) = assets.get(id).and_then(|asset| asset.variable.as_ref()) else {
            return false;
        };
        if !variants.contains(weight) {
            return false;
        }
        if ((100..=900).contains(&weight) && weight % 100 == 0) || variants.custom.contains(&weight)
        {
            return true;
        }
        if variants.custom.len() == MAX_CUSTOM_WEIGHTS {
            return false;
        }
        Arc::make_mut(assets)
            .get_mut(id)
            .and_then(|asset| asset.variable.as_mut())
            .expect("validated variable face")
            .custom
            .insert(weight);
        true
    }

    /// Save only assets named by the current authored text. Undo/redo retains
    /// the bounded in-memory set, even when today's save uses a subset.
    pub fn referenced_in(&self, doc: &PenDocument) -> Self {
        let Some(assets) = &self.assets else {
            return Self::default();
        };
        let mut used = Assets::new();
        visit_references(doc, |id| {
            if let Some((key, asset)) = assets.get_key_value(id) {
                used.entry(key.clone()).or_insert_with(|| asset.clone());
            }
        });
        Self {
            assets: (!used.is_empty()).then(|| Arc::new(used)),
        }
    }
}

pub fn valid_id(id: &str) -> bool {
    id.len() == 64
        && id
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

/// An exact reserved alias followed by the human-readable fallback stack.
pub fn reference(stack: &str) -> Option<(&str, &str)> {
    let (alias, rest) = stack.split_once(',')?;
    let id = alias.trim().strip_prefix(ALIAS_PREFIX)?;
    (valid_id(id) && !rest.trim().is_empty()).then(|| (id, rest.trim_start()))
}

/// Only authored Text and its styled segments can refer to Browser assets.
/// This also visits component definitions stored in the document tree and
/// inactive pages. Arbitrary metadata, URLs, and linked documents never opt in.
pub fn visit_references(doc: &PenDocument, mut visit: impl FnMut(&str)) {
    visit_weighted_references(doc, |id, _| visit(id));
}

/// Rehydrate the instances used by the saved editable text from ordinary
/// node/run weights. The digest continues to name only the original bytes.
pub fn visit_weighted_references(doc: &PenDocument, mut visit: impl FnMut(&str, u16)) {
    let mut pending: Vec<_> = doc
        .children
        .iter()
        .chain(doc.pages.iter().flatten().flat_map(|page| &page.children))
        .collect();
    let mut stack = |family: Option<&str>, weight| {
        if let Some((id, _)) = family.and_then(reference) {
            visit(id, weight);
        }
    };
    while let Some(node) = pending.pop() {
        if let PenNode::Text(text) = node {
            let family = text.font_family.as_deref();
            let weight = match text.font_weight.as_ref() {
                Some(FontWeight::Number(value)) => u16::try_from(*value).unwrap_or(400),
                Some(FontWeight::Keyword(value)) => value.parse().unwrap_or(400),
                None => 400,
            };
            stack(family, weight);
            if let TextContent::Styled(segments) = &text.content {
                for run in segments {
                    stack(
                        run.font_family.as_deref().or(family),
                        run.font_weight
                            .and_then(|n| u16::try_from(n).ok())
                            .unwrap_or(weight),
                    );
                }
            }
        }
        if let Some(children) = node.children() {
            pending.extend(children);
        }
    }
}
