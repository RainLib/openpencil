use std::collections::HashMap;

use jian_ops_schema::node::PenNode;
use op_editor_core::command::CanvasLayerIds;
use op_editor_core::id_allocator::{collect_document_ids, IdAllocator, SequentialIdAllocator};
use op_editor_core::walkers::find_node;
use op_editor_core::{EditorCommand, EditorState, NodeId};
use serde::Deserialize;
use serde_json::{json, Map, Value};

pub(super) const MAX_OUTPUT_BYTES: usize = 192 * 1024;
const MAX_STAGE_BYTES: usize = 24 * 1024;
const MAX_STAGES: usize = 32;
const MAX_LAYERS: usize = 96;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DrawingLine {
    layers: Vec<Layer>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Layer {
    key: String,
    parent: Option<String>,
    node: Map<String, Value>,
}

struct Binding {
    id: NodeId,
    container: bool,
}

#[derive(Default)]
pub(super) struct StageReader {
    bindings: HashMap<String, NodeId>,
    stages: usize,
    next_id: u64,
}

pub(super) struct Stage {
    pub(super) command: EditorCommand,
    pub(super) label: String,
    pub(super) ids: Vec<String>,
    pub(super) bindings: Vec<(String, NodeId)>,
}

impl StageReader {
    pub(super) fn prepare(
        &mut self,
        line: &str,
        state: &EditorState,
    ) -> Result<Option<Stage>, String> {
        let line = line.trim();
        if matches!(line, "" | "```" | "```jsonl" | "```json" | "```ndjson") {
            return Ok(None);
        }
        if line.len() > MAX_STAGE_BYTES || self.stages >= MAX_STAGES {
            return Err("Canvas drawing step limit exceeded".into());
        }
        let DrawingLine { layers } = serde_json::from_str(line)
            .map_err(|error| format!("Invalid drawing step {}: {error}", self.stages + 1))?;
        if layers.is_empty() || self.bindings.len() + layers.len() > MAX_LAYERS {
            return Err("A drawing step must contain layers within the drawing limit".into());
        }

        let mut taken = collect_document_ids(&state.doc);
        let mut ids =
            SequentialIdAllocator::for_ids(&taken, self.next_id).map_err(|e| e.to_string())?;
        let mut names = Vec::with_capacity(layers.len());
        let mut local: HashMap<String, Binding> = HashMap::with_capacity(layers.len());
        let mut bindings = Vec::with_capacity(layers.len());
        let mut commands = Vec::with_capacity(layers.len());
        for layer in layers {
            if !valid_key(&layer.key)
                || self.bindings.contains_key(&layer.key)
                || local.contains_key(&layer.key)
            {
                return Err("Canvas drawing keys must be distinct short identifiers".into());
            }
            let parent_id = self.parent_id(layer.parent.as_deref(), &local, state)?;
            let id = ids
                .allocate(&mut taken)
                .map_err(|error| error.to_string())?;
            let (node, name) = decode_node(layer.node, &id)?;
            local.insert(
                layer.key.clone(),
                Binding {
                    id: id.clone(),
                    container: is_container(&node),
                },
            );
            bindings.push((layer.key, id));
            commands.push(EditorCommand::InsertCanvasLayers {
                nodes: vec![node],
                parent_id,
                page_id: None,
                ids: CanvasLayerIds::Authored {
                    replace_empty_root: false,
                },
            });
            names.push(name);
        }
        // Even if a user undoes a step while the model is still working, its
        // keys can never end up referring to freshly minted layers in this run.
        self.next_id = ids.next_counter();
        let label = if names.len() <= 3 {
            names.join(" · ")
        } else {
            format!("{} · {} · …", names[0], names[1])
        };
        let ids = bindings
            .iter()
            .map(|(_, id)| id.as_str().to_owned())
            .collect();
        let command = if commands.len() == 1 {
            commands.pop().expect("one command")
        } else {
            EditorCommand::Batch { commands }
        };
        Ok(Some(Stage {
            command,
            label,
            ids,
            bindings,
        }))
    }

    pub(super) fn finish(&mut self, bindings: Vec<(String, NodeId)>) {
        self.bindings.extend(bindings);
        self.stages += 1;
    }

    fn parent_id(
        &self,
        parent: Option<&str>,
        local: &HashMap<String, Binding>,
        state: &EditorState,
    ) -> Result<NodeId, String> {
        let Some(parent) = parent else {
            return Ok(NodeId::NONE);
        };
        if parent.len() > 160 || parent.chars().any(char::is_control) {
            return Err("Canvas parent id is invalid".into());
        }
        let invalid = || format!("Canvas parent '{parent}' is missing or is not a frame or group");
        let id = if let Some(literal) = parent.strip_prefix("id:") {
            NodeId::new_opt(literal)
        } else if let Some(binding) = local.get(parent) {
            return binding
                .container
                .then(|| binding.id.clone())
                .ok_or_else(invalid);
        } else {
            self.bindings
                .get(parent)
                .cloned()
                .or_else(|| NodeId::new_opt(parent))
        }
        .ok_or_else(&invalid)?;
        if find_node(state.active_children(), &id).is_some_and(is_container) {
            Ok(id)
        } else {
            Err(invalid())
        }
    }
}

fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 48
        && key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

fn is_container(node: &PenNode) -> bool {
    matches!(node, PenNode::Frame(_) | PenNode::Group(_))
}

fn decode_node(mut node: Map<String, Value>, id: &NodeId) -> Result<(PenNode, String), String> {
    let kind = node.get("type").and_then(Value::as_str).unwrap_or_default();
    let allowed = match kind {
        "frame" => &[
            "fill",
            "layout",
            "cornerRadius",
            "gap",
            "padding",
            "justifyContent",
            "alignItems",
            "clipContent",
        ][..],
        "group" => &[
            "layout",
            "gap",
            "padding",
            "justifyContent",
            "alignItems",
            "clipContent",
        ],
        "rectangle" => &["fill", "cornerRadius"],
        "ellipse" => &["fill"],
        "polygon" => &["fill", "polygonCount"],
        "text" => &[
            "fill",
            "content",
            "fontFamily",
            "fontSize",
            "fontWeight",
            "textAlign",
            "letterSpacing",
            "lineHeight",
        ],
        _ => return Err("Unsupported canvas layer type".into()),
    };
    const COMMON: &[&str] = &[
        "type", "name", "x", "y", "width", "height", "rotation", "opacity",
    ];
    if node
        .keys()
        .any(|k| !COMMON.contains(&k.as_str()) && !allowed.contains(&k.as_str()))
    {
        return Err(format!("Unsupported property on {kind} layer"));
    }
    let name = node
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| {
            !name.trim().is_empty() && name.len() <= 256 && !name.chars().any(char::is_control)
        })
        .ok_or("Canvas layer needs a valid name")?
        .to_owned();
    for (key, min, max, required) in [
        ("x", -1e7, 1e7, true),
        ("y", -1e7, 1e7, true),
        ("width", 0.01, 1e6, kind != "text" && kind != "group"),
        ("height", 0.01, 1e6, kind != "text" && kind != "group"),
        ("rotation", -360.0, 360.0, false),
        ("opacity", 0.0, 1.0, false),
        ("cornerRadius", 0.0, 1e6, false),
        ("fontSize", 0.01, 4096.0, false),
        ("fontWeight", 1.0, 1000.0, false),
        ("letterSpacing", -256.0, 4096.0, false),
        ("lineHeight", 0.01, 4096.0, false),
        ("gap", 0.0, 1e6, false),
    ] {
        match node.get(key) {
            None if !required => {}
            Some(value) if value.as_f64().is_some_and(|v| (min..=max).contains(&v)) => {}
            _ => return Err(format!("Invalid {key} on canvas layer '{name}'")),
        }
    }
    if kind == "text"
        && !node
            .get("content")
            .and_then(Value::as_str)
            .is_some_and(|value| value.len() <= 4096)
    {
        return Err(format!(
            "Canvas text layer '{name}' needs plain string content"
        ));
    }
    if kind == "polygon"
        && !node
            .get("polygonCount")
            .and_then(Value::as_u64)
            .is_some_and(|n| (3..=32).contains(&n))
    {
        return Err(format!("Invalid polygonCount on canvas layer '{name}'"));
    }
    if matches!(kind, "frame" | "group") {
        node.entry("layout").or_insert_with(|| json!("none"));
        if let Some(padding) = node.get("padding") {
            let valid = |value: &Value| value.as_f64().is_some_and(|n| (0.0..=1e6).contains(&n));
            if !(valid(padding)
                || padding
                    .as_array()
                    .is_some_and(|v| matches!(v.len(), 2 | 4) && v.iter().all(valid)))
            {
                return Err(format!("Invalid padding on canvas layer '{name}'"));
            }
        }
    }
    if let Some(value) = node.remove("fill") {
        let fill = super::paint::drawing_fill(value)
            .ok_or_else(|| format!("Invalid fill on canvas layer '{name}'"))?;
        node.insert("fill".into(), json!([fill]));
    }
    node.insert("id".into(), json!(id.as_str()));
    let node = serde_json::from_value(Value::Object(node))
        .map_err(|error| format!("Invalid canvas layer '{name}': {error}"))?;
    Ok((node, name))
}
