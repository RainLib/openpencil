//! Resolve only the active Layers selection for either offline HTML format.

use crate::layout_scene::{LayoutScene, SceneNode, ScenePage};
use crate::Rect;
use op_codegen::{ClipboardVector, Html, ReactTailwind};
use op_editor_core::{EditorState, NodeId};

fn visible_node<'a>(nodes: &'a [SceneNode], id: &str) -> Option<&'a SceneNode> {
    nodes.iter().filter(|node| !node.hidden).find_map(|node| {
        if node.id == id {
            Some(node)
        } else {
            visible_node(&node.children, id)
        }
    })
}

pub(in crate::widgets) fn available(scene: &LayoutScene, id: &NodeId) -> bool {
    scene.active_page().is_some_and(|page| {
        visible_node(&page.children, id.as_str()).is_some_and(Html::supports_clipboard_layer)
    })
}

pub(super) fn serialize(scene: &LayoutScene, id: &NodeId, tailwind: bool) -> Option<String> {
    let page = scene.active_page()?;
    let node = visible_node(&page.children, id.as_str())?;
    if tailwind {
        ReactTailwind.generate_clipboard_layer(node, vector)
    } else {
        Html.generate_clipboard_layer(node, vector)
    }
}

pub(in crate::widgets) fn selected_markup(state: &EditorState, tailwind: bool) -> Option<String> {
    if state.selection_count() != 1 {
        return None;
    }
    let scene = op_pen_loader::editor_state_to_active_page_export_layout_scene(state);
    serialize(&scene, &state.selection.anchor, tailwind)
}

fn vector(node: &SceneNode) -> Option<ClipboardVector> {
    let scene = LayoutScene {
        pages: vec![ScenePage {
            id: String::new(),
            name: String::new(),
            children: vec![node.clone()],
        }],
        active_page_index: 0,
    };
    let svg = crate::svg_export::serialize_node_svg(&scene, &node.id).ok()?;
    // This attribute is emitted by our own SVG serializer. Use its actual
    // tight crop for CSS placement, including stroke / rotation outsets.
    let root = svg.split_once('>')?.0;
    let values = root
        .split_once(" viewBox=\"")?
        .1
        .split_once('"')?
        .0
        .split_whitespace()
        .map(str::parse::<f32>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let [x, y, w, h] = values.as_slice() else {
        return None;
    };
    Some(ClipboardVector {
        bounds: Rect::xywh(*x, *y, *w, *h),
        svg,
    })
}
