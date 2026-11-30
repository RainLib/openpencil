//! Native-only, render-ready Browser assets owned by one editor document.
//!
//! The digest alias is a concrete first family in an ordinary CSS stack. Other
//! hosts can skip it and use the remaining authored families without a codec.

use std::{collections::BTreeMap, sync::Arc};

use jian_ops_schema::{
    node::{PenNode, TextContent},
    PenDocument,
};

use crate::PenNodeExt;

pub const ALIAS_PREFIX: &str = "op-browser-font-v1-";
pub const MAX_FACES: usize = 16;
pub const MAX_FACE_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: usize = 12 * 1024 * 1024;

type Assets = BTreeMap<String, Arc<[u8]>>;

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
        self.assets
            .iter()
            .flat_map(|assets| assets.iter())
            .map(|(id, bytes)| (id.as_str(), bytes.as_ref()))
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
    pub fn insert_validated(&mut self, id: String, bytes: Vec<u8>) -> bool {
        if !valid_id(&id) || bytes.is_empty() || bytes.len() > MAX_FACE_BYTES {
            return false;
        }
        if let Some(assets) = &self.assets {
            if let Some(existing) = assets.get(&id) {
                return existing.as_ref() == bytes.as_slice();
            }
            if assets.len() == MAX_FACES
                || assets.values().map(|asset| asset.len()).sum::<usize>() + bytes.len()
                    > MAX_TOTAL_BYTES
            {
                return false;
            }
        }
        let assets = self.assets.get_or_insert_with(|| Arc::new(Assets::new()));
        Arc::make_mut(assets).insert(id, bytes.into());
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
            if let Some((key, bytes)) = assets.get_key_value(id) {
                used.entry(key.clone()).or_insert_with(|| Arc::clone(bytes));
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
    let mut pending: Vec<_> = doc
        .children
        .iter()
        .chain(doc.pages.iter().flatten().flat_map(|page| &page.children))
        .collect();
    let mut stack = |family: Option<&str>| {
        if let Some((id, _)) = family.and_then(reference) {
            visit(id);
        }
    };
    while let Some(node) = pending.pop() {
        if let PenNode::Text(text) = node {
            stack(text.font_family.as_deref());
            if let TextContent::Styled(segments) = &text.content {
                for run in segments {
                    stack(run.font_family.as_deref());
                }
            }
        }
        if let Some(children) = node.children() {
            pending.extend(children);
        }
    }
}
