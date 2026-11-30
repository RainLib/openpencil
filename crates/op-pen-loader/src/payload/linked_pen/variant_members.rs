//! Append native variant sources from their authored templates. Untouched
//! fields in a new source, including unknown fields, retain their wire values.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use jian_ops_schema::node::{PenNode, TextContent};
use jian_ops_schema::PenDocument;
use op_editor_core::component_variants::ComponentVariantSet;
use op_editor_core::{walkers, NodeId, PenNodeExt};
use serde::Serialize;
use serde_json::value::{to_raw_value, RawValue};
use serde_json::{Map, Value};

use super::super::insertion::{occupied_ids, splice_gap, valid_allocator_id};
use super::LinkedPenEditError as Error;
use super::{array, string, variant_authoring, EditOutput, LinkedPenDocument, RawLayer};

pub(in crate::payload::linked_pen) struct NativeMemberInsertion<'a> {
    wrapper: &'a str,
    template: String,
    order: usize,
    clone: &'a PenNode,
    rule: Map<String, Value>,
}

impl<'a> NativeMemberInsertion<'a> {
    pub(in crate::payload::linked_pen) fn from_node(
        doc: &PenDocument,
        parent: &'a str,
        clone: &'a PenNode,
    ) -> Option<Self> {
        let wrapper = in_document(doc, parent)?;
        let set =
            ComponentVariantSet::from_group(wrapper).filter(ComponentVariantSet::native_order)?;
        let (order, member) = set
            .members
            .iter()
            .enumerate()
            .find(|(_, member)| member.component_id == clone.id_str())?;
        Some(Self {
            wrapper: parent,
            template: member.native_template()?.into(),
            order,
            clone,
            rule: variant_authoring::selected_axes(&set, &member.choices, true),
        })
    }
}

impl LinkedPenDocument<'_> {
    pub(in crate::payload::linked_pen) fn apply_native_variant_members(
        &self,
        baseline: &PenDocument,
        members: &[NativeMemberInsertion<'_>],
    ) -> Result<Vec<u8>, Error> {
        let lookup: BTreeSet<_> = members
            .iter()
            .flat_map(|member| [member.wrapper, member.template.as_str()])
            .collect();
        let locations = self.find_layers(lookup)?;
        let mut occupied = occupied_ids(self);
        let reserved: BTreeSet<_> = occupied
            .iter()
            .copied()
            .filter_map(|id| id.split_once("__").map(|(root, _)| root))
            .collect();
        let mut groups: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for member in members {
            groups.entry(member.wrapper).or_default().push(member);
        }
        let mut output = EditOutput::new(self.authored);
        for (wrapper, mut additions) in groups {
            let unavailable = || unsupported(wrapper, "children");
            let layer = locations[wrapper];
            if string(layer.kind).as_deref() != Some("variants") {
                return Err(unavailable());
            }
            let children = layer
                .children
                .filter(|raw| raw.get().starts_with('['))
                .ok_or_else(unavailable)?;
            let rows = array(Some(children))?;
            additions.sort_by_key(|member| member.order);
            let mut tokens = Vec::with_capacity(additions.len());
            for entry in additions {
                let seed = locations[entry.template.as_str()];
                let raw = seed.object.ok_or_else(unavailable)?;
                // A source must already be a reusable direct child of this
                // exact native group. The draft never authorizes another tree.
                if !rows.iter().any(|row| std::ptr::eq(*row, raw))
                    || !seed
                        .reusable
                        .is_some_and(|v| v.get() == "true" || v.get().starts_with('{'))
                {
                    return Err(unavailable());
                }
                let source = in_document(baseline, &entry.template).ok_or_else(unavailable)?;
                let mut pairs = HashMap::new();
                pair_layers(source, entry.clone, &mut pairs, &mut occupied, &reserved)?;
                let mut clone = CloneEncoder {
                    pairs,
                    rule: &entry.rule,
                };
                let token = clone.encode(raw, true)?;
                if !clone.pairs.is_empty() {
                    return Err(unavailable());
                }
                tokens.push(Ok(token.get().as_bytes().to_vec()));
            }
            splice_gap(&mut output, children, &rows, rows.len(), tokens.into_iter())?;
        }
        Ok(output.finish()?.into_owned())
    }
}

fn unsupported(id: &str, key: &'static str) -> Error {
    Error::UnsupportedProperty { id: id.into(), key }
}

fn in_document<'a>(doc: &'a PenDocument, id: &str) -> Option<&'a PenNode> {
    let id = NodeId::new_opt(id)?;
    doc.pages
        .iter()
        .flatten()
        .find_map(|page| walkers::find_node(&page.children, &id))
        .or_else(|| walkers::find_node(&doc.children, &id))
}

type Pair<'a> = (&'a PenNode, &'a PenNode);

fn pair_layers<'a, 'ids>(
    source: &'a PenNode,
    new: &'a PenNode,
    pairs: &mut HashMap<&'a str, Pair<'a>>,
    occupied: &mut BTreeSet<&'ids str>,
    reserved: &BTreeSet<&str>,
) -> Result<(), Error>
where
    'a: 'ids,
{
    let id = new.id_str();
    if !valid_allocator_id(id) {
        return Err(Error::InvalidLayerId { id: id.into() });
    }
    if reserved.contains(id) || !occupied.insert(id) {
        return Err(Error::InsertIdInUse { id: id.into() });
    }
    if std::mem::discriminant(source) != std::mem::discriminant(new)
        || pairs.insert(source.id_str(), (source, new)).is_some()
    {
        return Err(unsupported(id, "type"));
    }
    match (source.children(), new.children()) {
        (None, None) => Ok(()),
        (Some(old), Some(next)) if old.len() == next.len() => {
            for (source, new) in old.iter().zip(next) {
                pair_layers(source, new, pairs, occupied, reserved)?;
            }
            Ok(())
        }
        _ => Err(unsupported(id, "children")),
    }
}

type Fields<'a> = BTreeMap<String, Cow<'a, RawValue>>;

fn write_optional<T: Serialize>(
    fields: &mut Fields<'_>,
    key: &str,
    value: Option<&T>,
) -> Result<(), Error> {
    if let Some(value) = value {
        fields.insert(key.into(), Cow::Owned(to_raw_value(value)?));
    } else {
        fields.remove(key);
    }
    Ok(())
}

struct CloneEncoder<'a> {
    pairs: HashMap<&'a str, Pair<'a>>,
    rule: &'a Map<String, Value>,
}

impl CloneEncoder<'_> {
    fn encode(&mut self, raw: &RawValue, root: bool) -> Result<Box<RawValue>, Error> {
        let layer: RawLayer<'_> = serde_json::from_str(raw.get())?;
        let id = string(layer.id).ok_or_else(|| unsupported("", "id"))?;
        let (old, new) = self
            .pairs
            .remove(id.as_str())
            .ok_or_else(|| unsupported(&id, "children"))?;
        // The object itself is new. Serialize only the new field map while
        // borrowing exact raw value tokens from the template for other keys.
        let objects: BTreeMap<String, &RawValue> = serde_json::from_str(raw.get())?;
        let mut fields: Fields<'_> = objects
            .into_iter()
            .map(|(k, v)| (k, Cow::Borrowed(v)))
            .collect();
        write_optional(&mut fields, "id", Some(&new.id_str()))?;
        if root {
            write_optional(&mut fields, "reusable", Some(self.rule))?;
        }
        let old_base = old.base();
        let base = new.base();
        if root || base.name != old_base.name {
            write_optional(&mut fields, "name", base.name.as_ref())?;
        }
        if root || base.x != old_base.x || base.y != old_base.y {
            if base.x.into_iter().chain(base.y).any(|v| !v.is_finite()) {
                return Err(Error::InvalidPosition {
                    id: base.id.clone(),
                });
            }
            write_optional(&mut fields, "x", base.x.as_ref())?;
            write_optional(&mut fields, "y", base.y.as_ref())?;
        }
        if let (PenNode::Frame(old), PenNode::Frame(new)) = (old, new) {
            if old.container.width != new.container.width {
                write_optional(&mut fields, "width", new.container.width.as_ref())?;
            }
            if old.container.height != new.container.height {
                write_optional(&mut fields, "height", new.container.height.as_ref())?;
            }
        }
        if let PenNode::Text(text) = new {
            if let TextContent::Plain(content) = &text.content {
                // A separate text edit to the original may have already
                // patched its raw row. A clone keeps its own captured text.
                if fields
                    .get("content")
                    .and_then(|raw| serde_json::from_str::<String>(raw.get()).ok())
                    .as_ref()
                    != Some(content)
                {
                    write_optional(&mut fields, "content", Some(content))?;
                }
            }
        }
        let rows = array(layer.children)?;
        if !rows.is_empty() {
            let mut children = Vec::with_capacity(rows.len());
            for child in rows {
                children.push(self.encode(child, false)?);
            }
            write_optional(&mut fields, "children", Some(&children))?;
        }
        Ok(to_raw_value(&fields)?)
    }
}
