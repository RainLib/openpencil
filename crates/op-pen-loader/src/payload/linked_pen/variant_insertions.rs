//! Write newly placed instances as native refs to the owning variant set.

use std::collections::{BTreeMap, BTreeSet};

use jian_ops_schema::node::{DescendantOverrides, PenNode, PenNodeBase, RefNode};
use jian_ops_schema::PenDocument;
use op_editor_core::component_variants::{set_for_component, ComponentVariantSet};
use op_editor_core::PenNodeExt;
use serde::Serialize;
use serde_json::{Map, Value};

use super::super::canvas::LinkedPenCanvasError;
use super::super::canvas_edits::EditList;
use super::super::insertion::{occupied_ids, splice_gap, valid_allocator_id, RawRootLists};
use super::super::LinkedPenRootList;
use super::{array, string, variant_authoring, variant_text, EditOutput, LinkedPenDocument};
use super::{LinkedPenEditError as Error, MAX_DOCUMENT_BYTES};

#[derive(Clone, Copy, Ord, PartialOrd, Eq, PartialEq)]
enum List<'a> {
    Root(LinkedPenRootList),
    Children(&'a str),
}

pub(in crate::payload::linked_pen) struct NativeVariantInsertion<'a> {
    list: List<'a>,
    before: usize,
    wire: NativeRef<'a>,
}

#[derive(Serialize)]
struct NativeRef<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    id: &'a str,
    #[serde(rename = "ref")]
    set: &'a str,
    name: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    y: Option<f64>,
    #[serde(skip_serializing_if = "Map::is_empty")]
    variant: Map<String, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    descendants: Option<&'a DescendantOverrides>,
}

impl<'a> NativeVariantInsertion<'a> {
    pub(in crate::payload::linked_pen) fn from_node(
        doc: &'a PenDocument,
        node: &'a PenNode,
        list: EditList<'a>,
        before: usize,
    ) -> Result<Option<Self>, LinkedPenCanvasError> {
        use LinkedPenCanvasError::UnsupportedEdit;
        let PenNode::Ref(reference) = node else {
            return Ok(None);
        };
        let Some((wrapper, set)) =
            set_for_component(doc, &reference.target).filter(|(_, set)| set.native_order())
        else {
            return Ok(None);
        };
        let list = match list {
            EditList::Root(root) => List::Root(root),
            EditList::Children(id) => List::Children(id),
            EditList::InactiveRoot => return Err(UnsupportedEdit),
        };
        let base = &reference.base;
        let values = set.instance_values(reference).ok_or(UnsupportedEdit)?;
        let member = set
            .matching(&values)
            .filter(|member| member.component_id == reference.target)
            .ok_or(UnsupportedEdit)?;
        let name = base.name.as_deref().ok_or(UnsupportedEdit)?;
        if name.len() > MAX_DOCUMENT_BYTES
            || base.x.is_some() != base.y.is_some()
            || base.x.into_iter().chain(base.y).any(|v| !v.is_finite())
            || matches!(list, List::Root(_)) && base.x.is_none()
        {
            return Err(UnsupportedEdit);
        }
        let descendants = reference.descendants.as_ref();
        variant_text::changes(None, descendants, wrapper, &set).ok_or(UnsupportedEdit)?;
        // Admit ordinary placed refs and the editable text fields above.
        // Other structural edits must be added together with their wire form.
        let supported = RefNode {
            base: PenNodeBase {
                id: base.id.clone(),
                name: Some(name.into()),
                x: base.x,
                y: base.y,
                explain: ComponentVariantSet::native_instance_marker(None, member, &values),
                ..Default::default()
            },
            target: reference.target.clone(),
            descendants: reference.descendants.clone(),
            children: None,
            state: None,
            bindings: None,
            events: None,
            lifecycle: None,
            semantics: None,
            gestures: None,
            route: None,
        };
        if reference != &supported {
            return Err(UnsupportedEdit);
        }
        Ok(Some(Self {
            list,
            before,
            wire: NativeRef {
                kind: "ref",
                id: &base.id,
                set: wrapper.id_str(),
                name,
                x: base.x,
                y: base.y,
                variant: variant_authoring::selected_axes(&set, &values, false),
                descendants,
            },
        }))
    }
}

impl LinkedPenDocument<'_> {
    pub(in crate::payload::linked_pen) fn apply_native_variant_insertions(
        &self,
        insertions: &[NativeVariantInsertion<'_>],
    ) -> Result<Vec<u8>, Error> {
        let mut ids = BTreeSet::new();
        let mut occupied = occupied_ids(self);
        let reserved: BTreeSet<_> = occupied
            .iter()
            .copied()
            .filter_map(|id| id.split_once("__").map(|(root, _)| root))
            .collect();
        let mut groups: BTreeMap<_, BTreeMap<usize, Vec<_>>> = BTreeMap::new();
        for insert in insertions {
            let id = insert.wire.id;
            if !valid_allocator_id(id) {
                return Err(Error::InvalidLayerId { id: id.into() });
            }
            if reserved.contains(id) || !occupied.insert(id) {
                return Err(Error::InsertIdInUse { id: id.into() });
            }
            ids.insert(insert.wire.set);
            if let List::Children(parent) = insert.list {
                ids.insert(parent);
            }
            groups
                .entry(insert.list)
                .or_default()
                .entry(insert.before)
                .or_default()
                .push(insert);
        }
        let layers = self.find_layers(ids)?;
        for insert in insertions {
            let set = insert.wire.set;
            if string(layers[set].kind).as_deref() != Some("variants") {
                return Err(Error::UnknownInsertTarget { target: set.into() });
            }
        }

        let roots = RawRootLists::read(self)?;
        let mut output = EditOutput::new(self.authored);
        for (list, gaps) in groups {
            let (children, reverse) = match list {
                List::Root(root) => (roots.children(root)?, true),
                List::Children(parent) => {
                    let layer = layers[parent];
                    let children = layer
                        .children
                        .filter(|raw| raw.get().starts_with('['))
                        .ok_or_else(|| Error::UnsupportedProperty {
                            id: parent.into(),
                            key: "children",
                        })?;
                    (children, string(layer.layout).as_deref() == Some("none"))
                }
            };
            let rows = array(Some(children))?;
            for (before, mut group) in gaps {
                if before > rows.len() {
                    return Err(match list {
                        List::Root(list) => Error::InvalidInsertionGap { list, before },
                        List::Children(id) => Error::UnsupportedProperty {
                            id: id.into(),
                            key: "children",
                        },
                    });
                }
                let slot = if reverse {
                    group.reverse();
                    rows.len() - before
                } else {
                    before
                };
                splice_gap(
                    &mut output,
                    children,
                    &rows,
                    slot,
                    group.iter().map(|insert| serde_json::to_vec(&insert.wire)),
                )?;
            }
        }
        Ok(output.finish()?.into_owned())
    }
}
