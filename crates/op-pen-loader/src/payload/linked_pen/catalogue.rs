//! Metadata for declared source libraries, not component templates.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::projection::{layers, probe_component, Budget};
use super::styles::{ScopedStyles, StyleScope};
use super::{
    decode_paint_body, default_theme, qualified_target, valid_id, LinkedPenDocument,
    LinkedPenError, LinkedPenInsertionIdentity, LinkedReferenceProblem,
};

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LinkedPenLibraryAsset {
    pub alias: String,
    pub relative_uri: String,
    pub available: bool,
    pub components: Vec<LinkedPenComponentAsset>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LinkedPenComponentAsset {
    /// The authored alias and source ID, never a virtual scene ID.
    pub target: String,
    pub name: String,
    pub width: f64,
    pub height: f64,
}

/// Insertion allowlist produced from bound source bytes. UI metadata is a
/// view, so fabricated asset rows cannot authorize a native edit.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct LinkedPenCatalogue {
    libraries: Vec<LinkedPenLibraryAsset>,
    // Native refs already admitted by this editing session, not placeable
    // assets. A relocated file need not still contain all their origins.
    replay: BTreeMap<String, (String, String)>,
}

impl LinkedPenCatalogue {
    pub fn libraries(&self) -> &[LinkedPenLibraryAsset] {
        &self.libraries
    }

    /// Transfer existing replay rights and admit specific, previously
    /// validated reference IDs for a replaced binding. Use only accepted
    /// editor revisions here. The old catalogue still has to know the
    /// authored target and label. No old component is exposed for placement.
    pub fn retain_insertion_history<'a>(
        &mut self,
        previous: &Self,
        relocated: Option<&str>,
        admitted: impl IntoIterator<Item = LinkedPenInsertionIdentity<'a>>,
    ) {
        self.replay = previous.replay.clone();
        let Some(alias) = relocated else { return };
        let old = previous
            .libraries
            .iter()
            .find(|library| library.available && library.alias == alias);
        let targets: BTreeMap<_, _> = old
            .into_iter()
            .flat_map(|library| &library.components)
            .map(|asset| (asset.target.as_str(), asset.name.as_str()))
            .collect();
        for row in admitted {
            if qualified_target(row.target).is_some_and(|(owner, _)| owner == alias)
                && (targets.get(row.target) == Some(&row.name) || previous.permits_replay(row))
            {
                self.replay
                    .insert(row.instance_id.into(), (row.target.into(), row.name.into()));
            }
        }
    }

    /// Allows a fully-authored historical insert to keep its reference
    /// even if its new source no longer supplies the origin on canvas.
    pub fn permits_replay(&self, row: LinkedPenInsertionIdentity<'_>) -> bool {
        self.replay
            .get(row.instance_id)
            .is_some_and(|(target, name)| target == row.target && name == row.name)
    }
}

pub(super) fn unique_layers(root: &Map<String, Value>) -> impl Iterator<Item = (&str, &Value)> {
    // Count every ID, including nonmasters and pages, because the real
    // instance resolver rejects multiple matches across the source.
    let mut by_id = BTreeMap::new();
    for layer in layers(root) {
        if let Some(id) = layer
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| valid_id(id))
        {
            by_id
                .entry(id)
                .and_modify(|candidate| *candidate = None)
                .or_insert(Some(layer));
        }
    }
    by_id
        .into_iter()
        .filter_map(|(id, layer)| layer.map(|layer| (id, layer)))
}

pub(super) fn component_name<'a>(id: &'a str, node: &'a Value) -> &'a str {
    node.get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.trim().is_empty())
        .unwrap_or(id)
}

impl LinkedPenDocument<'_> {
    /// Enumerate supported plain instances under the default themes using the
    /// supplied bindings only. Hosts should cache the result for the lifespan
    /// of those bindings. The same bounded native parser and total source
    /// quota as projection apply. Candidate work also uses the projection
    /// budget, so excessive libraries can have an incomplete component list.
    pub fn library_catalogue(
        &self,
        source_bytes: &BTreeMap<&str, &[u8]>,
    ) -> Result<LinkedPenCatalogue, LinkedPenError> {
        let sources = self.bound_sources(source_bytes, &mut Vec::new())?;
        let consumer = StyleScope::parse(&self.body)?;
        let theme = default_theme(&consumer, &sources);
        let styles = ScopedStyles {
            sources: &sources,
            consumer: &consumer,
        };
        let mut budget = Budget::new();
        let mut exhausted = false;
        let mut libraries = Vec::new();
        for (alias, uri) in self.imports.declarations() {
            let source = sources.get(alias);
            let mut library = LinkedPenLibraryAsset {
                alias: alias.into(),
                relative_uri: uri.into(),
                available: source.is_some(),
                components: Vec::new(),
            };
            if let Some(source) = source.filter(|_| !exhausted) {
                for (id, layer) in unique_layers(&source.wire.body) {
                    if layer.get("reusable").and_then(Value::as_bool) != Some(true) {
                        continue;
                    }
                    let name = component_name(id, layer);
                    let materialized =
                        match probe_component(layer, alias, name, &styles, &theme, &mut budget) {
                            Ok(value) => value,
                            Err(LinkedReferenceProblem::ProjectionBudget) => {
                                exhausted = true;
                                break;
                            }
                            Err(_) => continue,
                        };
                    // Materialization checks linked-only rules. Also apply
                    // the same schema and normalization as real canvas roots.
                    let body = Map::from_iter([
                        ("version".into(), self.body["version"].clone()),
                        ("children".into(), Value::Array(vec![materialized])),
                    ]);
                    if decode_paint_body(body, Vec::new()).is_err() {
                        continue;
                    }
                    let extent = |key| {
                        layer
                            .get(key)
                            .and_then(Value::as_f64)
                            .filter(|extent| extent.is_finite())
                            .unwrap_or(0.0)
                    };
                    library.components.push(LinkedPenComponentAsset {
                        target: format!("{alias}:{id}"),
                        name: name.to_owned(),
                        width: extent("width"),
                        height: extent("height"),
                    });
                }
            }
            libraries.push(library);
        }
        Ok(LinkedPenCatalogue {
            libraries,
            replay: BTreeMap::new(),
        })
    }
}
