use super::{ComponentVariant, PenNode, PenNodeExt};
use jian_ops_schema::node::DescendantOverrides;
use std::collections::{BTreeMap, HashMap};

pub(super) fn same_kind(left: &PenNode, right: &PenNode) -> bool {
    match (left, right) {
        (PenNode::Ref(a), PenNode::Ref(b)) => a.target == b.target,
        _ => std::mem::discriminant(left) == std::mem::discriminant(right),
    }
}

/// Pair an already-authored variant with the first selected origin.
/// An explicit name and kind must be unique among siblings on both
/// sides (an unnamed only child of its kind also pairs). Duplicate
/// names are never guessed. Persist IDs so subsequent renames and
/// layer reordering do not change the correspondence.
pub(super) fn authored_links(first: &PenNode, member: &PenNode) -> BTreeMap<String, String> {
    type Key<'a> = (
        std::mem::Discriminant<PenNode>,
        Option<&'a str>,
        Option<&'a str>,
    );
    fn by_role(nodes: &[PenNode]) -> HashMap<Key<'_>, Option<&PenNode>> {
        let mut roles = HashMap::with_capacity(nodes.len());
        for node in nodes {
            let target = match node {
                PenNode::Ref(reference) => Some(reference.target.as_str()),
                _ => None,
            };
            roles
                .entry((
                    std::mem::discriminant(node),
                    node.base().name.as_deref(),
                    target,
                ))
                .and_modify(|found| *found = None)
                .or_insert(Some(node));
        }
        roles
    }
    fn walk(first: &[PenNode], other: &[PenNode], links: &mut BTreeMap<String, String>) {
        let other = by_role(other);
        for (key, source) in by_role(first) {
            if let (Some(source), Some(Some(target))) = (source, other.get(&key)) {
                links.insert(source.id_str().into(), target.id_str().into());
                walk(
                    source.children().map(Vec::as_slice).unwrap_or_default(),
                    target.children().map(Vec::as_slice).unwrap_or_default(),
                    links,
                );
            }
        }
    }
    let mut links = BTreeMap::new();
    walk(
        first.children().map(Vec::as_slice).unwrap_or_default(),
        member.children().map(Vec::as_slice).unwrap_or_default(),
        &mut links,
    );
    links
}

/// Use the clone's exact correspondence rather than matching by name.
/// Even repeated labels in a single origin remain separate roles.
pub(super) fn cloned_links(
    original: &PenNode,
    clone: &PenNode,
    source: &mut ComponentVariant,
) -> BTreeMap<String, String> {
    fn walk(first: &PenNode, copy: &PenNode, ids: &mut BTreeMap<String, String>) {
        if let (Some(first), Some(copy)) = (first.children(), copy.children()) {
            for (a, b) in first.iter().zip(copy) {
                ids.insert(a.id_str().into(), b.id_str().into());
                walk(a, b, ids);
            }
        }
    }
    let mut ids = BTreeMap::new();
    walk(original, clone, &mut ids);
    // Register newly authored descendants too, so the source and the
    // new copy can share an override for them after the axis edit.
    let linked: std::collections::HashSet<_> = source.links.values().cloned().collect();
    for original in ids.keys().filter(|id| !linked.contains(*id)) {
        source
            .links
            .entry(original.clone())
            .or_insert_with(|| original.clone());
    }
    source
        .links
        .iter()
        .filter_map(|(role, id)| Some((role.clone(), ids.get(id)?.clone())))
        .collect()
}

pub(super) fn move_override(overrides: &mut DescendantOverrides, from: &str, to: &str) {
    if from == to {
        return;
    }
    if let Some(value) = overrides.remove(from) {
        // Authored overrides are partial property bags. In old files
        // with overrides for both origins, keep destination-only keys
        // but prefer the value from the currently selected origin.
        if let (Some(serde_json::Value::Object(destination)), Some(source)) =
            (overrides.get_mut(to), value.as_object())
        {
            destination.extend(source.clone());
        } else {
            overrides.insert(to.to_owned(), value);
        }
    }
}
