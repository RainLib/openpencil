use std::collections::{BTreeMap, BTreeSet};
use std::io;

use serde_json::{Map, Value};

use super::styles::{layer_theme, ScopedStyles, StyleScope, Theme};
use super::{
    qualified_target, valid_id, LinkedPenError, LinkedPenIssue, LinkedReferenceProblem as Problem,
    PenImportManifest, Source,
};

const MAX_PROJECTION_BYTES: usize = 32 * 1024 * 1024;

pub(super) struct Budget(usize);

impl Budget {
    pub(super) fn new() -> Self {
        Self(MAX_PROJECTION_BYTES)
    }

    pub(super) fn charge(&mut self, bytes: usize) -> Result<(), Problem> {
        self.0 = self.0.checked_sub(bytes).ok_or(Problem::ProjectionBudget)?;
        Ok(())
    }
}

impl io::Write for Budget {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.charge(bytes.len())
            .map_err(|_| io::Error::other("linked Pen projection budget"))?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) fn layers(root: &Map<String, Value>) -> impl Iterator<Item = &Value> {
    let entries = |key| {
        root.get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
    };
    let mut pending: Vec<_> = entries("children").chain(entries("pages")).collect();
    std::iter::from_fn(move || {
        let layer = pending.pop()?;
        if let Some(children) = layer.get("children").and_then(Value::as_array) {
            pending.extend(children);
        }
        Some(layer)
    })
}

pub(super) fn project(
    body: &mut Map<String, Value>,
    imports: &PenImportManifest,
    sources: &BTreeMap<&str, Source<'_>>,
    consumer: &StyleScope,
    theme: &Theme,
    diagnostics: &mut Vec<LinkedPenIssue>,
) -> Result<(), LinkedPenError> {
    let mut projector = Projector {
        imports,
        styles: ScopedStyles { sources, consumer },
        paint_ids: layers(body)
            .filter_map(|node| node.get("id").and_then(Value::as_str).map(str::to_owned))
            .collect(),
        budget: Budget::new(),
        diagnostics,
    };
    if let Some(children) = body.get_mut("children").and_then(Value::as_array_mut) {
        projector.project_children(children, theme)?;
    }
    if let Some(pages) = body.get_mut("pages").and_then(Value::as_array_mut) {
        for page in pages {
            if let Some(children) = page.get_mut("children").and_then(Value::as_array_mut) {
                projector.project_children(children, theme)?;
            }
        }
    }
    Ok(())
}

/// Probe exactly the subtree the normal projector would materialize for a
/// default root instance. There is no consumer virtual-ID namespace here.
pub(super) fn probe_component(
    component: &Value,
    alias: &str,
    name: &str,
    styles: &ScopedStyles<'_, '_>,
    theme: &Theme,
    budget: &mut Budget,
) -> Result<Value, Problem> {
    // Enumeration indexed the source once, so charge each attempted subtree
    // instead of paying for an entire source scan per candidate. Count even
    // rejected candidates before cloning properties or resolving tokens.
    serde_json::to_writer(&mut *budget, component).map_err(|_| Problem::ProjectionBudget)?;
    let reference = Map::from_iter([
        ("x".into(), Value::from(0.0)),
        ("y".into(), Value::from(0.0)),
        ("name".into(), Value::from(name)),
    ]);
    Instance {
        id: "catalogue-probe",
        alias,
        overrides: None,
        styles,
        budget,
        paint_ids: &BTreeSet::new(),
        new_ids: BTreeSet::new(),
        matched: BTreeSet::new(),
    }
    .materialize(component, Some(&reference), theme)
}

struct Projector<'a, 'bytes> {
    imports: &'a PenImportManifest,
    styles: ScopedStyles<'a, 'bytes>,
    paint_ids: BTreeSet<String>,
    budget: Budget,
    diagnostics: &'a mut Vec<LinkedPenIssue>,
}

impl Projector<'_, '_> {
    fn project_children(
        &mut self,
        children: &mut Vec<Value>,
        theme: &Theme,
    ) -> Result<(), LinkedPenError> {
        for mut node in std::mem::take(children) {
            let Some(layer) = node.as_object_mut() else {
                children.push(node);
                continue;
            };
            let target = (layer.get("type").and_then(Value::as_str) == Some("ref"))
                .then(|| layer.get("ref").and_then(Value::as_str))
                .flatten()
                .filter(|target| target.contains(':'));
            if let Some(target) = target {
                let id = layer.get("id").and_then(Value::as_str).unwrap_or_default();
                match self.expand(layer, id, target, theme) {
                    Ok(projected) => children.push(projected),
                    Err(reason) => self.diagnostics.push(LinkedPenIssue::UnresolvedReference {
                        instance_id: id.to_owned(),
                        target: target.to_owned(),
                        reason,
                    }),
                }
                // Never let a qualified miss fall through to local id lookup.
                continue;
            }

            let inherited = layer_theme(theme, None, layer.get("theme"))
                .map_err(|_| LinkedPenError::InvalidTheme)?;
            if let Some(nested) = layer.get_mut("children").and_then(Value::as_array_mut) {
                self.project_children(nested, &inherited)?;
            }
            children.push(node);
        }
        Ok(())
    }

    fn expand(
        &mut self,
        reference: &Map<String, Value>,
        id: &str,
        target: &str,
        theme: &Theme,
    ) -> Result<Value, Problem> {
        let (alias, component_id) = qualified_target(target).ok_or(Problem::InvalidTarget)?;
        if !valid_id(id) {
            return Err(Problem::InvalidLayerId);
        }
        if self.imports.source(alias).is_none() {
            return Err(Problem::UndeclaredAlias);
        }
        let source = self
            .styles
            .sources
            .get(alias)
            .ok_or(Problem::SourceUnavailable)?;
        // Bound repeated scans and materialization by the complete source size,
        // even when a particular component is small. Extra token strings and
        // virtual ids are charged separately before copying them.
        self.budget.charge(source.wire.authored.len())?;
        let mut matches = layers(&source.wire.body)
            .filter(|node| node.get("id").and_then(Value::as_str) == Some(component_id));
        let component = matches.next().ok_or(Problem::MissingReusableComponent)?;
        if matches.next().is_some() {
            return Err(Problem::AmbiguousComponentId);
        }
        if component.get("reusable").and_then(Value::as_bool) != Some(true) {
            return Err(Problem::MissingReusableComponent);
        }
        if reference.contains_key("variant")
            || reference
                .get("children")
                .is_some_and(|v| v.as_array().is_none_or(|v| !v.is_empty()))
        {
            return Err(Problem::UnsupportedOverride(
                "variant or inline children".into(),
            ));
        }
        let overrides = reference
            .get("descendants")
            .map(|value| {
                value.as_object().ok_or_else(|| {
                    Problem::UnsupportedOverride("descendants must be an object".into())
                })
            })
            .transpose()?;
        if let Some(key) = overrides
            .into_iter()
            .flat_map(|map| map.keys())
            .find(|key| {
                key.split_once(':')
                    .is_some_and(|(owner, suffix)| owner == alias && suffix.contains('/'))
            })
        {
            return Err(Problem::UnsupportedOverride(key.clone()));
        }

        let mut instance = Instance {
            id,
            alias,
            overrides,
            styles: &self.styles,
            budget: &mut self.budget,
            paint_ids: &self.paint_ids,
            new_ids: BTreeSet::new(),
            matched: BTreeSet::new(),
        };
        let projected = instance.materialize(component, Some(reference), theme)?;
        let Instance {
            new_ids, matched, ..
        } = instance;
        self.paint_ids.extend(new_ids);
        for key in overrides.into_iter().flat_map(|map| map.keys()) {
            if !matched.contains(key) {
                self.diagnostics.push(LinkedPenIssue::UnmatchedOverride {
                    instance_id: id.to_owned(),
                    target: target.to_owned(),
                    key: key.clone(),
                });
            }
        }
        Ok(projected)
    }
}

struct Instance<'a, 'b, 'bytes> {
    id: &'a str,
    alias: &'a str,
    overrides: Option<&'a Map<String, Value>>,
    styles: &'a ScopedStyles<'b, 'bytes>,
    budget: &'a mut Budget,
    paint_ids: &'a BTreeSet<String>,
    new_ids: BTreeSet<String>,
    matched: BTreeSet<String>,
}

impl Instance<'_, '_, '_> {
    fn materialize(
        &mut self,
        source: &Value,
        reference: Option<&Map<String, Value>>,
        inherited: &Theme,
    ) -> Result<Value, Problem> {
        let source = source.as_object().ok_or(Problem::InvalidLayerId)?;
        let id = source
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| valid_id(id))
            .ok_or(Problem::InvalidLayerId)?;
        let kind = source
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if source.contains_key("variant") || source.get("reusable").is_some_and(Value::is_object) {
            return Err(Problem::UnsupportedLayer("variant member".to_owned()));
        }
        if !matches!(
            kind,
            "frame"
                | "group"
                | "rectangle"
                | "ellipse"
                | "line"
                | "polygon"
                | "path"
                | "text"
                | "note"
                | "icon"
                | "icon_font"
        ) {
            return Err(Problem::UnsupportedLayer(kind.to_owned()));
        }
        let qualified_id = format!("{}:{id}", self.alias);
        let paint_id = if reference.is_some() {
            self.id.to_owned()
        } else {
            self.budget.charge(self.id.len() + 2 + qualified_id.len())?;
            let paint_id = format!("{}__{qualified_id}", self.id);
            if self.paint_ids.contains(&paint_id) || !self.new_ids.insert(paint_id.clone()) {
                return Err(Problem::DuplicatePaintId(paint_id));
            }
            paint_id
        };
        let changed = self.overrides.and_then(|map| map.get(&qualified_id));
        let changed = changed
            .map(|value| {
                let props = value
                    .as_object()
                    .ok_or_else(|| Problem::UnsupportedOverride(qualified_id.clone()))?;
                if props.keys().any(|key| {
                    matches!(
                        key.as_str(),
                        "id" | "type" | "ref" | "children" | "descendants" | "variant"
                    )
                }) {
                    return Err(Problem::UnsupportedOverride(qualified_id.clone()));
                }
                self.matched.insert(qualified_id);
                Ok(props)
            })
            .transpose()?;

        let inherited = layer_theme(inherited, Some(self.alias), source.get("theme"))?;
        let inherited = layer_theme(
            &inherited,
            None,
            changed.and_then(|props| props.get("theme")),
        )?;
        let theme = layer_theme(
            &inherited,
            None,
            reference.and_then(|props| props.get("theme")),
        )?;

        // Track ownership by property, not by the final node. Identically
        // spelled tokens from the library and consumer must not shadow each
        // other after an instance override.
        let mut props = BTreeMap::new();
        for (key, value) in source {
            if structural(key)
                || (reference.is_some() && matches!(key.as_str(), "x" | "y" | "layoutPosition"))
            {
                continue;
            }
            props.insert(key, (value, Some(self.alias)));
        }
        for (key, value) in changed
            .into_iter()
            .flatten()
            .filter(|(key, _)| !structural(key))
        {
            props.insert(key, (value, None));
        }
        for (key, value) in reference
            .into_iter()
            .flatten()
            .filter(|(key, value)| !structural(key) && !value.is_null())
        {
            props.insert(key, (value, None));
        }

        let mut paint = Map::new();
        for (key, (value, owner)) in props {
            paint.insert(
                key.clone(),
                self.styles
                    .bind_property(key, value, owner, &theme, self.budget)?,
            );
        }
        paint.insert("id".into(), Value::String(paint_id));
        paint.insert("type".into(), Value::String(kind.to_owned()));
        if let Some(children) = source.get("children") {
            let children = children
                .as_array()
                .ok_or_else(|| Problem::UnsupportedLayer(kind.to_owned()))?;
            if !children.is_empty() && !matches!(kind, "frame" | "group" | "rectangle") {
                return Err(Problem::UnsupportedLayer(kind.to_owned()));
            }
            let children = children
                .iter()
                .map(|child| self.materialize(child, None, &theme))
                .collect::<Result<Vec<_>, _>>()?;
            paint.insert("children".into(), Value::Array(children));
        }
        Ok(Value::Object(paint))
    }
}

fn structural(key: &str) -> bool {
    matches!(
        key,
        "id" | "type"
            | "ref"
            | "children"
            | "descendants"
            | "reusable"
            | "slot"
            | "theme"
            | "variant"
    )
}
