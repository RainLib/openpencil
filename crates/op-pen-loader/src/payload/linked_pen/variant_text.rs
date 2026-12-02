//! Persist instance text on the authored Ref, not on the resolved source.

use std::collections::{BTreeMap, HashSet};

use jian_ops_schema::node::{DescendantOverrides, PenNode};
use op_editor_core::{component_variants::ComponentVariantSet, PenNodeExt};
use serde::Serialize;
use serde_json::{value::RawValue, Value};

use super::{EditOutput, LinkedPenEditError as Error, RawLayer, MAX_DOCUMENT_BYTES};

pub(super) type TextEdits<'a> = Vec<(&'a str, &'a str)>;

/// Take only plain content changes on real descendants of local members.
/// Different members' IDs remain separate, including dormant overrides.
pub(super) fn changes<'a>(
    before: Option<&DescendantOverrides>,
    after: Option<&'a DescendantOverrides>,
    wrapper: &PenNode,
    set: &ComponentVariantSet,
) -> Option<TextEdits<'a>> {
    if before == after {
        return Some(Vec::new());
    }
    let after = after?;
    if before.is_some_and(|prior| prior.keys().any(|id| !after.contains_key(id))) {
        return None;
    }
    let mut text_ids = HashSet::new();
    let mut pending = Vec::new();
    for member in wrapper
        .children()?
        .iter()
        .filter(|n| set.member(n.id_str()).is_some())
    {
        if !matches!(member, PenNode::Ref(_)) {
            pending.extend(member.children().into_iter().flatten());
        }
    }
    while let Some(layer) = pending.pop() {
        match layer {
            PenNode::Text(_) => {
                text_ids.insert(layer.id_str());
            }
            PenNode::Ref(_) => {}
            _ => pending.extend(layer.children().into_iter().flatten()),
        }
    }
    let mut edits = Vec::new();
    for (id, value) in after {
        let previous = before.and_then(|prior| prior.get(id));
        if previous == Some(value) {
            continue;
        }
        let object = value.as_object()?;
        let content = object.get("content")?.as_str()?;
        if !text_ids.contains(id.as_str()) || content.len() > MAX_DOCUMENT_BYTES {
            return None;
        }
        let prior = previous.and_then(Value::as_object);
        if previous.is_some() && prior.is_none() || object.contains_key("type") {
            return None;
        }
        let untouched = |key: &str| key != "content";
        if object.iter().filter(|(key, _)| untouched(key)).count()
            != prior
                .into_iter()
                .flatten()
                .filter(|(key, _)| untouched(key))
                .count()
            || object
                .iter()
                .filter(|(key, _)| untouched(key))
                .any(|(key, value)| prior.and_then(|fields| fields.get(key)) != Some(value))
        {
            return None;
        }
        edits.push((id.as_str(), content));
    }
    (!edits.is_empty()).then_some(edits)
}

#[derive(Serialize)]
struct Cell<'a> {
    content: &'a str,
}

fn add_fields<'a, V: Serialize>(
    output: &mut EditOutput<'a>,
    object: &'a RawValue,
    has_fields: bool,
    additions: &BTreeMap<&str, V>,
) -> Result<(), Error> {
    if additions.is_empty() {
        return Ok(());
    }
    let encoded = serde_json::to_vec(additions)?;
    let at = output.span(object).start + 1;
    let mut token = encoded[1..encoded.len() - 1].to_vec();
    if has_fields {
        token.push(b',');
    }
    output.push(at..at, token)
}

pub(super) fn splice<'a>(
    output: &mut EditOutput<'a>,
    id: &str,
    layer: RawLayer<'a>,
    edits: &TextEdits<'_>,
) -> Result<(), Error> {
    if edits.is_empty() {
        return Ok(());
    }
    let mut additions: BTreeMap<_, _> = edits
        .iter()
        .map(|&(id, content)| (id, Cell { content }))
        .collect();
    let Some(object) = layer.descendants.filter(|raw| raw.get() != "null") else {
        return output.set::<Value, _>(
            id,
            layer.id.expect("found Ref"),
            "descendants",
            layer.descendants,
            &serde_json::to_value(additions)?,
        );
    };
    let cells: BTreeMap<String, &'a RawValue> = serde_json::from_str(object.get())?;
    for &(child, content) in edits {
        let Some(&cell) = cells.get(child) else {
            continue;
        };
        let prior: BTreeMap<String, &'a RawValue> = serde_json::from_str(cell.get())?;
        if let Some(&current) = prior.get("content") {
            output.set::<String, _>(id, cell, "content", Some(current), content)?;
        } else {
            add_fields(
                output,
                cell,
                !prior.is_empty(),
                &BTreeMap::from([("content", content)]),
            )?;
        }
        additions.remove(child);
    }
    add_fields(output, object, !cells.is_empty(), &additions)
}
