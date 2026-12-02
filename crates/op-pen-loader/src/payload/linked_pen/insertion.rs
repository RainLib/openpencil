//! Invert native Pen's top-level paint ordering without rewriting the lists.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::Value;

use super::authoring::{array, EditOutput, RawTree};
use super::catalogue::{component_name, unique_layers};
use super::{
    qualified_target, LinkedPenCatalogue, LinkedPenDocument, LinkedPenEditError as Error,
    MAX_DOCUMENT_BYTES,
};

#[derive(
    Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, serde::Serialize, serde::Deserialize,
)]
pub enum LinkedPenRootList {
    Document,
    /// Index in canonical page order, after lifting native page nodes.
    Page(usize),
}

/// A new standalone allocator ID and its plain reference properties.
/// Multiple insertions at one gap are ordered front to back, like canonical
/// editor children. A gap is counted in original rows, not in added rows.
#[derive(Clone, Copy, Debug)]
pub struct LinkedPenReferenceInsertion<'a> {
    pub list: LinkedPenRootList,
    pub before: usize,
    pub instance_id: &'a str,
    pub target: &'a str,
    pub name: &'a str,
    pub position: (f64, f64),
}

#[derive(Clone, Copy)]
pub struct LinkedPenInsertionIdentity<'a> {
    pub instance_id: &'a str,
    pub target: &'a str,
    pub name: &'a str,
}

impl<'a> LinkedPenReferenceInsertion<'a> {
    pub fn identity(&self) -> LinkedPenInsertionIdentity<'a> {
        LinkedPenInsertionIdentity {
            instance_id: self.instance_id,
            target: self.target,
            name: self.name,
        }
    }
}

pub(super) fn splice_insertions<'a>(
    document: &LinkedPenDocument<'a>,
    insertions: &[LinkedPenReferenceInsertion<'_>],
    catalogue: &LinkedPenCatalogue,
    output: &mut EditOutput<'a>,
) -> Result<(), Error> {
    let mut targets = catalogue
        .libraries()
        .iter()
        .filter(|library| {
            library.available
                && document.imports.source(&library.alias) == Some(library.relative_uri.as_str())
        })
        .flat_map(|l| {
            l.components.iter().filter(move |c| {
                qualified_target(&c.target).is_some_and(|(alias, _)| alias == l.alias.as_str())
            })
        })
        .map(|component| (component.target.as_str(), component.name.as_str()))
        .collect::<BTreeMap<_, _>>();
    if insertions.iter().any(|entry| !entry.target.contains(':')) {
        // Match the existing document-backed Components picker, never its
        // transient kit registry or a nonreusable legacy lookup fallback.
        targets.extend(unique_layers(&document.body).filter_map(|(id, node)| {
            (node.get("type").and_then(Value::as_str) == Some("frame")
                && node.get("reusable").and_then(Value::as_bool) == Some(true)
                && node.get("variant").is_none())
            .then(|| (id, component_name(id, node)))
        }));
    }
    let mut occupied = occupied_ids(document);
    let reserved: BTreeSet<_> = occupied
        .iter()
        .copied()
        .filter_map(|id| id.split_once("__").map(|(root, _)| root))
        .collect();
    let mut groups: BTreeMap<_, BTreeMap<usize, Vec<_>>> = BTreeMap::new();
    for insertion in insertions {
        let id = insertion.instance_id;
        if !valid_allocator_id(id) {
            return Err(Error::InvalidLayerId { id: id.into() });
        }
        if reserved.contains(id) || !occupied.insert(id) {
            return Err(Error::InsertIdInUse { id: id.into() });
        }
        let replay = catalogue.permits_replay(insertion.identity())
            && qualified_target(insertion.target).is_some_and(|(alias, _)| {
                catalogue.libraries().iter().any(|library| {
                    library.alias == alias
                        && document.imports.source(alias) == Some(library.relative_uri.as_str())
                })
            });
        if !replay {
            let name = targets
                .get(insertion.target)
                .ok_or_else(|| Error::UnknownInsertTarget {
                    target: insertion.target.into(),
                })?;
            if *name != insertion.name {
                return Err(Error::InvalidInsertName { id: id.into() });
            }
        }
        if !insertion.position.0.is_finite() || !insertion.position.1.is_finite() {
            return Err(Error::InvalidPosition { id: id.into() });
        }
        if insertion.name.len() > MAX_DOCUMENT_BYTES {
            return Err(Error::SizeLimit);
        }
        groups
            .entry(insertion.list)
            .or_default()
            .entry(insertion.before)
            .or_default()
            .push(insertion);
    }

    let roots = RawRootLists::read(document)?;
    for (list, gaps) in groups {
        let children = roots.children(list)?;
        let rows = array(Some(children))?;
        for (before, group) in gaps {
            let native_before = rows
                .len()
                .checked_sub(before)
                .ok_or(Error::InvalidInsertionGap { list, before })?;
            splice_gap(
                output,
                children,
                &rows,
                native_before,
                group.into_iter().rev().map(|insertion| {
                    serde_json::to_vec(&PlainRef {
                        kind: "ref",
                        id: insertion.instance_id,
                        target: insertion.target,
                        name: insertion.name,
                        x: insertion.position.0,
                        y: insertion.position.1,
                    })
                }),
            )?;
        }
    }
    Ok(())
}

pub(super) struct RawRootLists<'a> {
    root: RawTree<'a>,
    explicit: Vec<&'a serde_json::value::RawValue>,
    lifted: Vec<&'a serde_json::value::RawValue>,
}

impl<'a> RawRootLists<'a> {
    pub(super) fn read(document: &LinkedPenDocument<'a>) -> Result<Self, Error> {
        let root: RawTree<'a> = serde_json::from_slice(document.authored)?;
        let explicit = array(root.pages)?;
        let lifted = array(root.children)?
            .into_iter()
            .zip(
                document
                    .body
                    .get("children")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten(),
            )
            .filter_map(|(raw, value)| {
                (value.get("type").and_then(Value::as_str) == Some("page")).then_some(raw)
            })
            .collect();
        Ok(Self {
            root,
            explicit,
            lifted,
        })
    }

    pub(super) fn children(
        &self,
        list: LinkedPenRootList,
    ) -> Result<&'a serde_json::value::RawValue, Error> {
        match list {
            LinkedPenRootList::Document if self.root.pages.is_none() && self.lifted.is_empty() => {
                self.root.children
            }
            LinkedPenRootList::Document => None,
            LinkedPenRootList::Page(index) => {
                // A synthetic "Imported Layers" page in a hybrid has no
                // contiguous native list. Never guess placement among pages.
                let page = if index < self.explicit.len() {
                    self.explicit.get(index)
                } else {
                    self.lifted.get(index - self.explicit.len())
                }
                .copied()
                .ok_or(Error::UnsupportedRootList { list })?;
                serde_json::from_str::<RawTree<'a>>(page.get())?.children
            }
        }
        .filter(|children| children.get().starts_with('['))
        .ok_or(Error::UnsupportedRootList { list })
    }
}

pub(super) fn splice_gap<'a>(
    output: &mut EditOutput<'a>,
    children: &'a serde_json::value::RawValue,
    rows: &[&'a serde_json::value::RawValue],
    before: usize,
    tokens: impl Iterator<Item = Result<Vec<u8>, serde_json::Error>>,
) -> Result<(), Error> {
    let (offset, prefix, suffix) = match rows.get(before).copied() {
        Some(next) => (output.span(next).start, false, true),
        None => match rows.last().copied() {
            Some(last) => (output.span(last).end, true, false),
            None => (output.span(children).start + 1, false, false),
        },
    };
    for (index, token) in tokens.enumerate() {
        let mut token = token?;
        if prefix || (rows.is_empty() && index != 0) {
            token.insert(0, b',');
        }
        if suffix {
            token.push(b',');
        }
        output.push(offset..offset, token)?;
    }
    Ok(())
}

pub(super) fn valid_allocator_id(id: &str) -> bool {
    id.strip_prefix('n').is_some_and(|number| {
        // The standalone allocator cannot mint zero, a padded number,
        // an ID in the virtual/namespace grammar, or the exhausted value.
        !number.starts_with('0')
            && number.bytes().all(|byte| byte.is_ascii_digit())
            && number.parse::<u64>().is_ok_and(|number| number < u64::MAX)
    })
}

pub(super) fn occupied_ids<'a>(document: &'a LinkedPenDocument<'_>) -> BTreeSet<&'a str> {
    let mut ids = BTreeSet::new();
    let mut pending: Vec<_> = ["children", "pages"]
        .into_iter()
        .flat_map(|key| {
            document
                .body
                .get(key)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
        })
        .collect();
    while let Some(node) = pending.pop() {
        if let Some(id) = node.get("id").and_then(Value::as_str) {
            ids.insert(id);
        }
        if let Some(children) = node.get("children").and_then(Value::as_array) {
            pending.extend(children);
        }
        if let Some(overrides) = node.get("descendants").and_then(Value::as_object) {
            pending.extend(overrides.values());
        }
    }
    ids
}

#[derive(Serialize)]
struct PlainRef<'a> {
    #[serde(rename = "type")]
    kind: &'static str,
    id: &'a str,
    #[serde(rename = "ref")]
    target: &'a str,
    name: &'a str,
    x: f64,
    y: f64,
}
