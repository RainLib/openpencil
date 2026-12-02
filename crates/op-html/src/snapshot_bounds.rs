//! Geometry for captures without a CSS border box and for visible overflow
//! of an explicitly picked subtree. Coordinates remain in document space.

use super::{Map, PenNode, Rect, SnapshotCtx, Value};

fn style<'a>(node: &'a Map<String, Value>, key: &str) -> &'a str {
    node.get("styles")
        .and_then(|styles| styles.get(key))
        .and_then(Value::as_str)
        .unwrap_or("")
}

fn union(a: Rect, b: Rect) -> Rect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    Rect {
        x,
        y,
        w: (a.x + a.w).max(b.x + b.w) - x,
        h: (a.y + a.h).max(b.y + b.h) - y,
    }
}

fn clipped(value: &str) -> bool {
    matches!(value, "auto" | "scroll" | "hidden" | "clip" | "overlay")
}

fn visible_bounds(node: &Map<String, Value>) -> Option<Rect> {
    let rect = Rect::from_node(node)?;
    let mut extent = (rect.w > 0.0 && rect.h > 0.0).then_some(rect);
    let mut axes = style(node, "overflow").split_whitespace();
    let x = axes.next().unwrap_or("");
    let y = axes.next().unwrap_or(x);
    let clip_x = clipped(x) || clipped(style(node, "overflow-x"));
    let clip_y = clipped(y) || clipped(style(node, "overflow-y"));
    if clip_x && clip_y {
        return extent;
    }
    for child in node
        .get("children")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(mut next) = child.as_object().and_then(visible_bounds) else {
            continue;
        };
        if clip_x {
            let right = (next.x + next.w).min(rect.x + rect.w);
            next.x = next.x.max(rect.x);
            next.w = right - next.x;
        }
        if clip_y {
            let bottom = (next.y + next.h).min(rect.y + rect.h);
            next.y = next.y.max(rect.y);
            next.h = bottom - next.y;
        }
        if next.w > 0.0 && next.h > 0.0 {
            extent = Some(extent.map_or(next, |extent| union(extent, next)));
        }
    }
    extent
}

pub(super) fn element_rect(node: &Map<String, Value>, rect: Rect) -> Rect {
    // The browser returns 0,0,0,0 for display:contents even when its children
    // paint hundreds of pixels away. Never feed that fictitious origin to
    // layout or viewport culling. An explicitly clipped collapsed box stays empty.
    if rect.w > 0.0 && rect.h > 0.0 {
        return rect;
    }
    visible_bounds(node).unwrap_or(rect)
}

pub(super) fn map_root(
    ctx: &mut SnapshotCtx<'_>,
    node: &Map<String, Value>,
    rect: Rect,
    name: &str,
    picked: bool,
) -> Option<PenNode> {
    let rect = element_rect(node, rect);
    if picked {
        let bounds = visible_bounds(node).unwrap_or(rect);
        if (bounds.x - rect.x).abs() > 0.5
            || (bounds.y - rect.y).abs() > 0.5
            || bounds.w - rect.w > 0.5
            || bounds.h - rect.h > 0.5
        {
            // Keep the authored wrapper and its paint at their actual size.
            // The additional board is only the extent of the selected art.
            let mut board = ctx.map_element(&Map::new(), bounds, None, Some(name))?;
            if let PenNode::Frame(frame) = &mut board {
                frame.children = Some(vec![ctx.map_element(node, rect, Some(bounds), None)?]);
            }
            return Some(board);
        }
    }
    ctx.map_element(node, rect, None, Some(name))
}

#[cfg(test)]
mod tests {
    use super::super::{import_snapshot, HtmlImportOptions};
    use jian_ops_schema::node::PenNode;
    use jian_ops_schema::sizing::SizingBehavior;
    use serde_json::{json, Value};

    fn capture(root: Value) -> PenNode {
        let snapshot = json!({"version":1, "scope":"element", "root":root});
        import_snapshot(&snapshot.to_string(), &HtmlImportOptions::default())
            .nodes
            .remove(0)
    }

    fn element(x: i32, y: i32, w: i32, h: i32, styles: Value, children: Vec<Value>) -> Value {
        json!({"kind":"element","tag":"div","rect":{"x":x,"y":y,"w":w,"h":h},"styles":styles,"children":children})
    }

    #[test]
    fn picked_overflow_keeps_the_authored_box_inside_a_tight_board() {
        let child = element(39, 187, 92, 18, json!({}), vec![]);
        let root = element(
            50,
            192,
            2,
            2,
            json!({"background-color":"red"}),
            vec![child],
        );
        let PenNode::Frame(board) = capture(root) else {
            panic!()
        };
        assert_eq!(board.container.width, Some(SizingBehavior::Number(92.0)));
        assert_eq!(board.container.height, Some(SizingBehavior::Number(18.0)));
        let PenNode::Frame(source) = &board.children.unwrap()[0] else {
            panic!()
        };
        assert_eq!((source.base.x, source.base.y), (Some(11.0), Some(5.0)));
        assert_eq!(source.container.width, Some(SizingBehavior::Number(2.0)));
        let PenNode::Frame(child) = &source.children.as_ref().unwrap()[0] else {
            panic!()
        };
        assert_eq!((child.base.x, child.base.y), (Some(-11.0), Some(-5.0)));
    }

    #[test]
    fn a_boxless_wrapper_uses_its_descendants_and_an_actual_crop_stays_clipped() {
        let outside = element(340, 960, 100, 20, json!({}), vec![]);
        let crop = element(
            340,
            890,
            95,
            20,
            json!({"overflow":"hidden"}),
            vec![outside],
        );
        let group = element(0, 0, 0, 0, json!({"display":"contents"}), vec![crop]);
        let PenNode::Frame(group) = capture(group) else {
            panic!()
        };
        assert_eq!(group.container.width, Some(SizingBehavior::Number(95.0)));
        assert_eq!(group.container.height, Some(SizingBehavior::Number(20.0)));
        let PenNode::Frame(crop) = &group.children.unwrap()[0] else {
            panic!()
        };
        assert_eq!((crop.base.x, crop.base.y), (Some(0.0), Some(0.0)));
        assert_eq!(crop.container.clip_content, Some(true));
    }
}
