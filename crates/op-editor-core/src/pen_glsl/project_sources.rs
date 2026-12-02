//! Make an explicitly opened native .pen fragment portable in the next .op
//! save. Filesystem reach and byte limits are enforced by the caller.

use std::collections::BTreeMap;

use jian_ops_schema::{style::PenEffect, PenDocument};

use crate::{
    fills::{node_effects, node_effects_mut},
    PenNodeExt,
};

/// Keep unresolved references intact. The callback is document-scoped and
/// invoked at most once per distinct nonempty source URL.
pub fn materialize_project_sources(
    document: &mut PenDocument,
    mut read: impl FnMut(&str) -> Option<String>,
) {
    let mut seen = BTreeMap::new();
    let mut pending: Vec<_> = document.children.iter_mut().collect();
    for page in document.pages.iter_mut().flatten() {
        pending.extend(&mut page.children);
    }
    while let Some(node) = pending.pop() {
        // The mutable accessor initializes an absent list. Don't change
        // unrelated nodes merely because the document contains a shader.
        if !node_effects(node).is_empty() {
            let effects = node_effects_mut(node).expect("effect list already exists");
            for effect in effects {
                let PenEffect::Shader(effect) = effect else {
                    continue;
                };
                if let Some(source) = &mut effect.pen_shader {
                    if source.glsl.is_none() && !source.url.is_empty() {
                        let glsl = seen
                            .entry(source.url.clone())
                            .or_insert_with(|| read(&source.url))
                            .clone();
                        source.glsl = glsl;
                    }
                }
            }
        }
        if node.children().is_some_and(|children| !children.is_empty()) {
            pending.extend(node.children_mut().expect("child list already exists"));
        }
    }
}
