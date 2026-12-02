//! Structural compatibility for native pen.dev documents. Visit the source
//! tree before page lifting so diagnostics retain the original locations and
//! flat strokes can be interpreted using the original layer kind.

use super::compatibility::drop_json_value_iteratively;
use super::pen_dev_variants;
use super::{PenDevImportDiagnostic, PenDevImportIssue};
use op_editor_core::component_variants::ComponentVariantSet;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

pub(super) fn prepare_document(
    root: &mut Map<String, Value>,
    diagnostics: &mut Vec<PenDevImportDiagnostic>,
) -> bool {
    let mut repair = LayerRepair {
        variants: variant_sets(root),
        imports: root
            .get("imports")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .filter_map(|(alias, uri)| Some((alias.clone(), uri.as_str()?.to_owned())))
            .collect(),
        diagnostics,
        changed: false,
    };
    if let Some(Value::Array(children)) = root.get_mut("children") {
        repair.visit_layers(children, "", LayerScope::Root);
    }
    if let Some(Value::Array(pages)) = root.get_mut("pages") {
        for (i, page) in pages.iter_mut().enumerate() {
            if let Some(Value::Array(children)) = page.get_mut("children") {
                repair.visit_layers(children, &format!("/pages/{i}"), LayerScope::Other);
            }
        }
    }
    lift_pages(root) | repair.changed
}

fn is_page(value: &Value) -> bool {
    value.get("type").and_then(Value::as_str) == Some("page")
}

/// Pages are ordered canvases, not overlapping layers. Move page nodes to the
/// schema's `pages` field before the paint pass reverses any sibling lists.
/// A hybrid keeps existing pages first, then the lifted pages in source order.
/// Loose layers in that hybrid get their own last page: the editor does not
/// show root `children` once `pages` is populated.
fn lift_pages(root: &mut Map<String, Value>) -> bool {
    if root
        .get("pages")
        .is_some_and(|pages| !pages.is_null() && !pages.is_array())
    {
        // Leave malformed canonical pages for the schema to reject.
        return false;
    }
    let Some(Value::Array(children)) = root.get_mut("children") else {
        return false;
    };
    if !children.iter().any(is_page) {
        return false;
    }
    let children = std::mem::take(children);
    let mut pages = match root.remove("pages") {
        Some(Value::Array(pages)) => pages,
        _ => Vec::new(),
    };
    let mut loose = Vec::new();
    for mut child in children {
        if is_page(&child) {
            let page = child.as_object_mut().expect("page is a JSON object");
            page.remove("type");
            if page.get("name").is_none_or(Value::is_null) {
                page.insert("name".into(), json!(format!("Page {}", pages.len() + 1)));
            }
            if page.get("children").is_none_or(Value::is_null) {
                page.insert("children".into(), json!([]));
            }
            pages.push(child);
        } else {
            loose.push(child);
        }
    }
    if !loose.is_empty() {
        let id = loose_page_id(&pages, &loose);
        pages.push(Value::Object(Map::from_iter([
            ("id".into(), Value::String(id)),
            ("name".into(), json!("Imported Layers")),
            ("children".into(), Value::Array(loose)),
        ])));
    }
    root.insert("pages".into(), Value::Array(pages));
    true
}

fn loose_page_id(pages: &[Value], loose: &[Value]) -> String {
    const STEM: &str = "pen-import-layers";
    let ids: HashSet<_> = layer_tree(pages.iter().chain(loose))
        .filter_map(|node| node.get("id").and_then(Value::as_str))
        .collect();
    if !ids.contains(STEM) {
        return STEM.to_owned();
    }
    (2..)
        .map(|n| format!("{STEM}-{n}"))
        .find(|id| !ids.contains(id.as_str()))
        .expect("finite set of authored ids")
}

/// Include unnamed selections: a ref to a variant set with no `variant`
/// field would still select a default in pen.dev, not show the whole frame.
fn variant_sets(root: &Map<String, Value>) -> HashMap<String, Option<ComponentVariantSet>> {
    let root_list = |key| {
        root.get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
    };
    layer_tree(root_list("children").chain(root_list("pages")))
        .filter(|node| node.get("type").and_then(Value::as_str) == Some("variants"))
        .filter_map(|node| {
            Some((
                node.get("id")?.as_str()?.to_owned(),
                pen_dev_variants::decode(node),
            ))
        })
        .collect()
}

fn layer_tree<'a>(roots: impl Iterator<Item = &'a Value>) -> impl Iterator<Item = &'a Value> {
    let mut stack: Vec<_> = roots.collect();
    std::iter::from_fn(move || {
        let node = stack.pop()?;
        if let Some(Value::Array(children)) = node.get("children") {
            stack.extend(children);
        }
        Some(node)
    })
}

struct LayerRepair<'a> {
    variants: HashMap<String, Option<ComponentVariantSet>>,
    imports: HashMap<String, String>,
    diagnostics: &'a mut Vec<PenDevImportDiagnostic>,
    changed: bool,
}

enum Step<'a> {
    Layer(&'a mut Value, Edge<'a>, LayerScope),
    RestorePath(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LayerScope {
    Root,
    LiftedPage,
    Other,
}

enum Edge<'a> {
    Child(usize),
    Descendant(&'a str),
}

fn enqueue_children<'a>(stack: &mut Vec<Step<'a>>, children: &'a mut [Value], scope: LayerScope) {
    for (i, child) in children.iter_mut().enumerate().rev() {
        stack.push(Step::Layer(child, Edge::Child(i), scope));
    }
}

impl LayerRepair<'_> {
    fn visit_layers(&mut self, children: &mut [Value], base: &str, scope: LayerScope) {
        let mut stack = Vec::new();
        enqueue_children(&mut stack, children, scope);
        // A single mutable pointer avoids copying every ancestor for every
        // visited node, even on the loader's deeply nested path.
        let mut path = base.to_owned();
        while let Some(step) = stack.pop() {
            let (map, edge, scope) = match step {
                Step::RestorePath(len) => {
                    path.truncate(len);
                    continue;
                }
                Step::Layer(Value::Object(map), edge, scope) => (map, edge, scope),
                Step::Layer(..) => continue,
            };
            stack.push(Step::RestorePath(path.len()));
            match edge {
                Edge::Child(i) => write!(path, "/children/{i}").expect("write to String"),
                Edge::Descendant(id) => {
                    path.push_str("/descendants/");
                    for ch in id.chars() {
                        match ch {
                            '/' => path.push_str("~1"),
                            '~' => path.push_str("~0"),
                            _ => path.push(ch),
                        }
                    }
                }
            }
            let kind = map.get("type").and_then(Value::as_str);
            let source_page = scope == LayerScope::Root && kind == Some("page");
            let inspect_overrides = kind == Some("ref");
            if !source_page {
                self.repair_layer(map, &path, scope);
            }
            let child_scope = if source_page || scope == LayerScope::LiftedPage {
                LayerScope::LiftedPage
            } else {
                LayerScope::Other
            };
            for (key, value) in map.iter_mut() {
                match (key.as_str(), value) {
                    ("children", Value::Array(children)) => {
                        enqueue_children(&mut stack, children, child_scope);
                    }
                    ("descendants", Value::Object(overrides)) if inspect_overrides => {
                        for (id, replacement) in overrides.iter_mut().rev() {
                            stack.push(Step::Layer(replacement, Edge::Descendant(id), child_scope));
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn repair_layer(&mut self, map: &mut Map<String, Value>, path: &str, scope: LayerScope) {
        let native_group = map.get("type").and_then(Value::as_str) == Some("variants")
            && map
                .get("id")
                .and_then(Value::as_str)
                .and_then(|id| self.variants.get(id))
                .and_then(Option::as_ref)
                .is_some_and(|set| pen_dev_variants::convert_group(map, set));
        self.changed |= native_group;
        let kind = map.get("type").and_then(Value::as_str);
        if kind == Some("browser") {
            let issue = super::pen_dev_browser::project(map);
            self.warn(map, path, issue);
            self.changed = true;
            self.changed |= super::pen_dev_compat::convert_stroke(map, true);
            return;
        }
        // Keep the native kind, not a Frame synthesized for an unsupported
        // layer. Linked overrides arrive here after the component is resolved.
        let fit_box = native_group || matches!(kind, Some("rectangle" | "frame"));
        let issue = match kind {
            Some("script") => Some(PenDevImportIssue::ScriptFrame),
            Some("variants") => Some(PenDevImportIssue::VariantsFrame),
            Some(node_type) if !is_supported_layer(node_type) => {
                Some(PenDevImportIssue::UnsupportedNodeFrame {
                    node_type: node_type.to_owned(),
                })
            }
            _ => None,
        };
        if let Some(issue) = issue {
            let variant_set = matches!(issue, PenDevImportIssue::VariantsFrame);
            let script = matches!(issue, PenDevImportIssue::ScriptFrame).then(|| {
                op_editor_core::generator::PenScriptFallback {
                    script_uri: map
                        .get("scriptUri")
                        .and_then(Value::as_str)
                        .filter(|uri| !uri.trim().is_empty())
                        .map(str::to_owned),
                }
            });
            self.warn(map, path, issue);
            make_static_frame(map, variant_set);
            if let Some(script) = script {
                map.insert("explain".into(), Value::String(script.to_explain()));
            }
            self.changed = true;
        }
        let kind = map.get("type").and_then(Value::as_str);
        if kind == Some("ref") {
            let retargeted = map
                .get("ref")
                .and_then(Value::as_str)
                .and_then(|target| self.variants.get(target))
                .and_then(Option::as_ref)
                .is_some_and(|set| pen_dev_variants::retarget(map, set).is_some());
            if retargeted {
                self.changed = true;
            } else if let Some(target) = map.get("ref").and_then(Value::as_str) {
                if map.contains_key("variant") || self.variants.contains_key(target) {
                    self.warn(
                        map,
                        path,
                        PenDevImportIssue::VariantSelectionIgnored {
                            target: target.to_owned(),
                        },
                    );
                }
                if let Some(library_uri) = target
                    .split_once(':')
                    .and_then(|(alias, _)| self.imports.get(alias))
                {
                    self.warn(
                        map,
                        path,
                        PenDevImportIssue::ExternalComponentNotLoaded {
                            target: target.to_owned(),
                            library_uri: library_uri.clone(),
                        },
                    );
                }
            }
            if let Some(selection) = map.remove("variant") {
                drop_json_value_iteratively(selection);
                self.changed = true;
            }
        } else if map.get("reusable").is_some_and(Value::is_object) {
            self.warn(map, path, PenDevImportIssue::VariantMemberAxesIgnored);
            let frame = kind == Some("frame");
            drop_json_value_iteratively(map.remove("reusable").expect("checked axis object"));
            if frame {
                map.insert("reusable".into(), json!(true));
            }
            self.changed = true;
        }
        if scope == LayerScope::LiftedPage
            && map.get("type").and_then(Value::as_str) == Some("group")
            && !map.contains_key("layout")
        {
            // pen.dev groups position children freely unless a layout was
            // supplied. Canonical groups without layout default to row.
            map.insert("layout".into(), json!("none"));
            self.changed = true;
        }
        self.changed |= super::pen_dev_compat::convert_stroke(map, fit_box);
    }

    fn warn(&mut self, map: &Map<String, Value>, path: &str, issue: PenDevImportIssue) {
        self.diagnostics.push(PenDevImportDiagnostic {
            path: path.to_owned(),
            node_id: map.get("id").and_then(Value::as_str).map(str::to_owned),
            issue,
        });
    }
}

/// Preserve layer identity, placement, and any authored static children. Do
/// not reinterpret an unknown type's properties (e.g. `url` or `events`) as
/// frame features, and do not let a foreign leaf's fields fail the whole load.
fn make_static_frame(map: &mut Map<String, Value>, variant_set: bool) {
    for (key, value) in std::mem::take(map) {
        let keep = match key.as_str() {
            "id" | "name" | "layoutPosition" => value.is_string(),
            "x" | "y" | "rotation" => value.is_number(),
            "width" | "height" | "opacity" => value.is_number() || value.is_string(),
            "enabled" => value.is_boolean() || value.is_string(),
            "visible" | "locked" | "flipX" | "flipY" | "clip" | "clipContent" => value.is_boolean(),
            "reusable" => !variant_set && (value.is_boolean() || value.is_object()),
            "children" => value.is_array(),
            // A pen.dev variant set has the same static styling and layout
            // as a frame. Its axis object, unlike those fields, is not a
            // canonical reusable component marker.
            "layout" | "gap" | "padding" | "justifyContent" | "alignItems" | "cornerRadius"
            | "fill" | "stroke" | "strokeWidth" | "strokeAlignment" | "strokeLinecap"
            | "strokeLinejoin" | "strokeDash" | "effect" | "effects" => variant_set,
            _ => false,
        };
        if keep {
            map.insert(key, value);
        } else {
            drop_json_value_iteratively(value);
        }
    }
    map.insert("type".into(), json!("frame"));
    if !variant_set {
        map.insert("layout".into(), json!("none"));
    }
    if !map.contains_key("clip") && !map.contains_key("clipContent") {
        map.insert("clipContent".into(), json!(false));
    }
}

/// Native pen.dev layer tags we already translate, plus the tags the
/// canonical loader accepts in older compatibility files.
fn is_supported_layer(kind: &str) -> bool {
    matches!(
        kind,
        "frame"
            | "group"
            | "rectangle"
            | "ellipse"
            | "line"
            | "polygon"
            | "path"
            | "text"
            | "text_input"
            | "image"
            | "icon_font"
            | "text_area"
            | "select"
            | "switch"
            | "checkbox"
            | "slider"
            | "radio_group"
            | "number_input"
            | "progress"
            | "tabs"
            | "ref"
            | "note"
            | "prompt"
            | "icon"
            | "video"
    )
}
