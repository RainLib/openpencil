//! Reconcile supported fields and placed refs without moving original rows.
//! Standalone variant refs may also occupy existing nested lists.
//! Everything else must still equal the opening canonical shadow.

use std::collections::{HashMap, HashSet};

use super::canvas::LinkedPenCanvasError as Error;
use super::{
    LinkedPenEdit, LinkedPenInsertionIdentity, LinkedPenReferenceInsertion, LinkedPenRootList,
};
use jian_ops_schema::node::{PenNode, PenNodeBase, RefNode, TextContent};
use jian_ops_schema::PenDocument;
use op_editor_core::{collect_document_ids, NodeId, PenNodeExt};

#[derive(Default)]
pub(super) struct Patch<'a> {
    pub(super) fields: Vec<LinkedPenEdit<'a>>,
    pub(super) insertions: Vec<LinkedPenReferenceInsertion<'a>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) variant_edits: Vec<super::authoring::variant_authoring::NativeVariantEdit<'a>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) variant_insertions:
        Vec<super::authoring::variant_insertions::NativeVariantInsertion<'a>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(super) variant_members: Vec<super::authoring::variant_members::NativeMemberInsertion<'a>>,
    #[cfg(not(target_arch = "wasm32"))]
    native_doc: Option<&'a PenDocument>,
}

#[derive(Clone, Copy)]
pub(super) enum EditList<'a> {
    Root(LinkedPenRootList),
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Children(&'a str),
    InactiveRoot,
}

pub(super) fn authored_diff<'a>(
    baseline: &PenDocument,
    live: &'a PenDocument,
    #[cfg(not(target_arch = "wasm32"))] standalone_variants: bool,
) -> Result<Patch<'a>, Error> {
    let mut expected = baseline.clone();
    let mut patch = Patch::default();
    #[cfg(not(target_arch = "wasm32"))]
    if standalone_variants {
        patch.native_doc = Some(live);
        patch.variant_edits = super::authoring::variant_authoring::reconcile(&mut expected, live);
    }
    let mut taken = collect_document_ids(baseline);
    // With explicit pages document children are not the active root lane.
    let root = if baseline.pages.as_ref().is_none_or(Vec::is_empty) {
        EditList::Root(LinkedPenRootList::Document)
    } else {
        EditList::InactiveRoot
    };
    reconcile_list(
        root,
        &mut expected.children,
        &live.children,
        &mut patch,
        &mut taken,
    )?;
    if let (Some(expected), Some(live)) = (&mut expected.pages, &live.pages) {
        if expected.len() != live.len() {
            return Err(Error::UnsupportedEdit);
        }
        for (index, (expected, live)) in expected.iter_mut().zip(live).enumerate() {
            reconcile_list(
                EditList::Root(LinkedPenRootList::Page(index)),
                &mut expected.children,
                &live.children,
                &mut patch,
                &mut taken,
            )?;
        }
    }
    if &expected != live {
        return Err(Error::UnsupportedEdit);
    }
    Ok(patch)
}

fn reconcile_list<'a>(
    list: EditList<'a>,
    expected: &mut Vec<PenNode>,
    live: &'a [PenNode],
    patch: &mut Patch<'a>,
    taken: &mut HashSet<NodeId>,
) -> Result<(), Error> {
    if expected.len() == live.len() {
        for (original, node) in expected.iter_mut().zip(live) {
            reconcile_layer(original, node, patch, taken)?;
        }
        return Ok(());
    }
    if expected.len() > live.len() || matches!(list, EditList::InactiveRoot) {
        return Err(Error::UnsupportedEdit);
    }
    let mut originals = std::mem::take(expected).into_iter().peekable();
    let mut before = 0;
    #[cfg(not(target_arch = "wasm32"))]
    let mut plain_inserts = 0;
    for node in live {
        if originals
            .peek()
            .is_some_and(|original| original.id_str() == node.id_str())
        {
            let mut original = originals.next().expect("peeked original row");
            reconcile_layer(&mut original, node, patch, taken)?;
            expected.push(original);
            before += 1;
        } else {
            // A pre-existing ID out of sequence is not an insertion. Nor
            // can a newly inserted ID appear in two pages or root slots.
            let id = NodeId::new_opt(node.id_str()).ok_or(Error::UnsupportedEdit)?;
            if !taken.insert(id) {
                return Err(Error::UnsupportedEdit);
            }
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(doc) = patch.native_doc {
                use super::authoring::variant_members::NativeMemberInsertion;
                if let EditList::Children(parent) = list {
                    if let Some(member) = NativeMemberInsertion::from_node(doc, parent, node) {
                        patch.variant_members.push(member);
                        expected.push(node.clone());
                        continue;
                    }
                }
                use super::authoring::variant_insertions::NativeVariantInsertion;
                // The native phase runs after the ordinary root insertions.
                if let Some(insert) =
                    NativeVariantInsertion::from_node(doc, node, list, before + plain_inserts)?
                {
                    patch.variant_insertions.push(insert);
                    expected.push(node.clone());
                    continue;
                }
            }
            let EditList::Root(root) = list else {
                return Err(Error::UnsupportedEdit);
            };
            expected.push(plain_ref_insertion(
                root,
                before,
                node,
                &mut patch.insertions,
            )?);
            #[cfg(not(target_arch = "wasm32"))]
            {
                plain_inserts += 1;
            }
        }
    }
    if originals.peek().is_some() {
        return Err(Error::UnsupportedEdit);
    }
    Ok(())
}

fn plain_ref_insertion<'a>(
    list: LinkedPenRootList,
    before: usize,
    node: &'a PenNode,
    insertions: &mut Vec<LinkedPenReferenceInsertion<'a>>,
) -> Result<PenNode, Error> {
    let PenNode::Ref(reference) = node else {
        return Err(Error::UnsupportedEdit);
    };
    let base = &reference.base;
    let position = base.x.zip(base.y).ok_or(Error::UnsupportedEdit)?;
    let name = base.name.as_deref().ok_or(Error::UnsupportedEdit)?;
    let plain = PenNode::Ref(RefNode {
        base: PenNodeBase {
            id: base.id.clone(),
            name: Some(name.into()),
            x: base.x,
            y: base.y,
            ..Default::default()
        },
        target: reference.target.clone(),
        descendants: None,
        children: None,
        state: None,
        bindings: None,
        events: None,
        lifecycle: None,
        semantics: None,
        gestures: None,
        route: None,
    });
    if &plain != node {
        return Err(Error::UnsupportedEdit);
    }
    insertions.push(LinkedPenReferenceInsertion {
        list,
        before,
        instance_id: &base.id,
        target: &reference.target,
        name,
        position,
    });
    Ok(plain)
}

fn reconcile_layer<'a>(
    expected: &mut PenNode,
    live: &'a PenNode,
    patch: &mut Patch<'a>,
    taken: &mut HashSet<NodeId>,
) -> Result<(), Error> {
    let node_id = live.id_str();
    if expected.id_str() != node_id {
        return Err(Error::UnsupportedEdit);
    }
    match (&mut *expected, live) {
        (PenNode::Ref(was), PenNode::Ref(now))
            if was.target == now.target && was.target.contains(':') =>
        {
            let position = if (was.base.x, was.base.y) != (now.base.x, now.base.y) {
                Some(now.base.x.zip(now.base.y).ok_or(Error::UnsupportedEdit)?)
            } else {
                None
            };
            let name = if was.base.name != now.base.name {
                Some(now.base.name.as_deref().ok_or(Error::UnsupportedEdit)?)
            } else {
                None
            };
            if position.is_some() || name.is_some() {
                was.base.x = now.base.x;
                was.base.y = now.base.y;
                was.base.name.clone_from(&now.base.name);
                patch.fields.push(LinkedPenEdit::UpdateReference {
                    instance_id: &now.base.id,
                    expected_target: &now.target,
                    position,
                    name,
                });
            }
        }
        (PenNode::Text(was), PenNode::Text(now)) if was.content != now.content => {
            let (TextContent::Plain(_), TextContent::Plain(content)) = (&was.content, &now.content)
            else {
                return Err(Error::UnsupportedEdit);
            };
            was.content.clone_from(&now.content);
            patch.fields.push(LinkedPenEdit::SetLocalText {
                node_id: &now.base.id,
                content,
            });
        }
        _ => {}
    }
    // Inline children of refs are override content, not edit targets.
    if !matches!(live, PenNode::Ref(_)) && expected.children().is_some() {
        if let (Some(expected), Some(live)) = (expected.children_mut(), live.children()) {
            reconcile_list(EditList::Children(node_id), expected, live, patch, taken)?;
        }
    }
    Ok(())
}

/// Order/location of previously accepted inserts, separate from original
/// rows that must never disappear. Undo can remove any subset of the new
/// rows, but rows retained across revisions cannot change parent or order.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct InsertLayout {
    rows: HashMap<String, AdmittedRow>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct AdmittedRow {
    list: LinkedPenRootList,
    before: usize,
    index: usize,
    target: String,
    name: String,
}

impl InsertLayout {
    pub(super) fn record(insertions: &[LinkedPenReferenceInsertion<'_>]) -> Self {
        Self {
            rows: insertions
                .iter()
                .enumerate()
                .map(|(index, insertion)| {
                    (
                        insertion.instance_id.into(),
                        AdmittedRow {
                            list: insertion.list,
                            before: insertion.before,
                            index,
                            target: insertion.target.into(),
                            name: insertion.name.into(),
                        },
                    )
                })
                .collect(),
        }
    }

    pub(super) fn identities(&self) -> impl Iterator<Item = LinkedPenInsertionIdentity<'_>> {
        self.rows
            .iter()
            .map(|(id, row)| LinkedPenInsertionIdentity {
                instance_id: id,
                target: &row.target,
                name: &row.name,
            })
    }

    pub(super) fn validate(
        &self,
        insertions: &[LinkedPenReferenceInsertion<'_>],
    ) -> Result<(), Error> {
        let mut previous = None;
        for insertion in insertions {
            let Some(row) = self.rows.get(insertion.instance_id) else {
                continue;
            };
            if insertion.list != row.list
                || insertion.before != row.before
                || insertion.target != row.target
                || insertion.name != row.name
                || previous.is_some_and(|previous| previous >= row.index)
            {
                return Err(Error::UnsupportedEdit);
            }
            previous = Some(row.index);
        }
        Ok(())
    }
}
