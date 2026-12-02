//! Authored horizontal viewport intent shared by preview and delivery checks.

use jian_ops_schema::node::{container::LayoutMode, PenNode};

use crate::PenNodeExt;

/// The typed counterpart used after parsing a document. No descendant
/// serialization is necessary to inspect a viewport's local properties.
pub fn is_typed_horizontal_scroll_viewport(node: &PenNode) -> bool {
    if node.container_props().and_then(|props| props.clip_content) != Some(true)
        || node
            .events()
            .and_then(|events| events.on_swipe.as_ref())
            .is_some_and(|actions| !actions.is_empty())
    {
        return false;
    }
    let horizontal = |node: &PenNode| {
        node.container_props()
            .is_some_and(|props| props.layout == Some(LayoutMode::Horizontal))
    };
    let lane = match node.children().map(Vec::as_slice) {
        Some([child]) if horizontal(child) => child,
        Some(_) => node,
        None => return false,
    };
    horizontal(lane)
        && lane.children().is_some_and(|kids| kids.len() >= 2)
        && [node, lane].into_iter().any(|node| {
            let base = node.base();
            has_scroll_name(base.name.as_deref(), base.role.as_deref())
        })
}

pub fn is_horizontal_scroll_viewport(value: &serde_json::Value) -> bool {
    if value["clipContent"] != true {
        return false;
    }
    if ["onDrag", "onSwipe"].iter().any(|hook| {
        value["events"][*hook]
            .as_array()
            .is_some_and(|actions| !actions.is_empty())
    }) {
        return false;
    }
    let Some(kids) = value["children"].as_array() else {
        return false;
    };
    let lane = if kids.len() == 1 && kids[0]["layout"] == "horizontal" {
        &kids[0]
    } else {
        value
    };
    if lane["layout"] != "horizontal"
        || lane["children"]
            .as_array()
            .is_none_or(|items| items.len() < 2)
    {
        return false;
    }
    [value, lane]
        .into_iter()
        .any(|v| has_scroll_name(v["name"].as_str(), v["role"].as_str()))
}

fn has_scroll_name(name: Option<&str>, role: Option<&str>) -> bool {
    [name, role].into_iter().flatten().any(|label| {
        let label = label.to_ascii_lowercase();
        [
            "scroll", "carousel", "viewport", "横向", "滚动", "轮播", "轨道", "视口",
        ]
        .iter()
        .any(|word| label.contains(word))
    })
}
