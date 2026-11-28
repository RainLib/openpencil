//! Authored Play screen markers and their path allocation.

use crate::{EditorCommand, EditorState, PenNodeExt};
use jian_ops_schema::{node::PenNode, PenDocument};
use std::collections::BTreeSet;

fn document_roots(doc: &PenDocument) -> impl Iterator<Item = &PenNode> {
    let pages = doc.pages.as_deref().filter(|pages| !pages.is_empty());
    let roots = if pages.is_some() {
        &[]
    } else {
        &doc.children[..]
    };
    roots
        .iter()
        .chain(pages.into_iter().flatten().flat_map(|page| &page.children))
}

/// An explicit Play path, provided the caller is inspecting a top-level
/// node. Matches the screen projection's frame and leading-slash rules.
pub fn screen_path(node: &PenNode) -> Option<&str> {
    node.screen().filter(|path| path.starts_with('/'))
}

/// Only explicit, top-level routes count. Nested frames and obsolete root
/// children on a paged document are not mounted by Play.
pub fn has_authored_screens(doc: &PenDocument) -> bool {
    document_roots(doc).any(|root| screen_path(root).is_some())
}

/// Whether a top-level node can be marked by the Inspector.
pub fn can_mark_screen(node: &PenNode) -> bool {
    matches!(node, PenNode::Frame(_))
        && screen_path(node).is_none()
        && node.base().visible != Some(false)
        && node.base().locked != Some(true)
}

/// Lowercase ASCII-alnum slug with single hyphens between runs. Punctuation
/// and non-ASCII characters act as separators rather than transliteration.
pub fn screen_slug(name: &str) -> String {
    let mut out = String::new();
    let mut pending_sep = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            if pending_sep && !out.is_empty() {
                out.push('-');
            }
            out.push(ch.to_ascii_lowercase());
            pending_sep = false;
        } else {
            pending_sep = true;
        }
    }
    out
}

/// Reserve a fresh route without rewriting any previously authored path.
pub fn allocate_screen_path(
    slug: &str,
    fallback_index: usize,
    used: &mut BTreeSet<String>,
) -> String {
    let base = if slug.is_empty() {
        format!("screen-{fallback_index}")
    } else {
        slug.to_string()
    };
    let mut path = format!("/{base}");
    let mut suffix = 2;
    while used.contains(&path) {
        path = format!("/{base}-{suffix}");
        suffix += 1;
    }
    used.insert(path.clone());
    path
}

impl EditorState {
    /// Register the selected document-page root as a Play screen in one
    /// undo step. Marking later pages first does not consume the entry
    /// path reserved for the document's first top-level frame.
    pub fn mark_selected_frame_as_screen(&mut self) -> bool {
        let node_id = self.selection.anchor.clone();
        if !node_id.is_real() || self.selection_count() != 1 {
            return false;
        }
        let Some(node) = self
            .active_children()
            .iter()
            .find(|node| node.id_str() == node_id.as_str() && can_mark_screen(node))
        else {
            return false;
        };
        let mut used: BTreeSet<_> = document_roots(&self.doc)
            .filter_map(screen_path)
            .map(str::to_owned)
            .collect();
        let first_frame = document_roots(&self.doc).find(|root| matches!(root, PenNode::Frame(_)));
        let path = if !used.contains("/")
            && first_frame.is_some_and(|root| root.id_str() == node.id_str())
        {
            "/".into()
        } else {
            let slug = screen_slug(node.base().name.as_deref().unwrap_or_default());
            allocate_screen_path(&slug, used.len().max(1), &mut used)
        };
        self.commit_history();
        self.apply(EditorCommand::PatchNodeData {
            node_id,
            patch_json: serde_json::json!({ "screen": path }).to_string(),
            page_id: None,
        })
    }
}

#[cfg(test)]
#[path = "prototype_screens_tests.rs"]
mod tests;
