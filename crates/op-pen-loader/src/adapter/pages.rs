//! Page assembly: per-page payload build, root-frame clip marking and
//! the taffy layout pass that harvests computed rects.

use super::*;
use crate::canvas_text_metrics::{self, CanvasTextMeasurements};
use jian_core::document::{NodeData, NodeKey};
use jian_core::layout::resolve::node_is_stack_container;
use op_editor_core::PenNodeExt;

/// Resolve one page into the paint payload used by the editor scene.
///
/// The full-document adapters above remain available to export/validation
/// callers. Interactive hosts use this focused entry point so switching pages
/// does not lay out every inactive page or retain their duplicate payloads.
pub(crate) fn pen_roots_to_page_payload(
    id: &str,
    name: &str,
    roots: &[PenNode],
    page_idx: usize,
    preserve_authored_geometry: bool,
) -> PagePayload {
    if preserve_authored_geometry {
        build_page_preserving_geometry(id, name, roots)
    } else {
        build_page(id, name, roots, page_idx)
    }
}

pub(super) fn build_page(id: &str, name: &str, roots: &[PenNode], page_idx: usize) -> PagePayload {
    let _ = page_idx;
    build_page_with_measure(id, name, roots, layout_measure_backend())
}

pub(super) fn build_page_with_measure(
    id: &str,
    name: &str,
    roots: &[PenNode],
    measure: Rc<dyn MeasureBackend>,
) -> PagePayload {
    build_page_with_canvas_text(id, name, roots, measure, None)
}

pub(crate) fn build_page_with_canvas_text(
    id: &str,
    name: &str,
    roots: &[PenNode],
    measure: Rc<dyn MeasureBackend>,
    canvas_text: Option<&CanvasTextMeasurements<'_>>,
) -> PagePayload {
    let mut layout_rects: BTreeMap<String, [f32; 4]> = BTreeMap::new();
    for root in roots {
        compute_layout(root, &mut layout_rects, Rc::clone(&measure), canvas_text);
    }
    let mut children: Vec<NodePayload> = roots
        .iter()
        .map(|n| node_to_payload(n, &layout_rects))
        .collect();
    mark_root_frame_clips(roots, &mut children);
    PagePayload {
        id: id.to_string(),
        name: name.to_string(),
        children,
    }
}

pub(super) fn build_page_preserving_geometry(
    id: &str,
    name: &str,
    roots: &[PenNode],
) -> PagePayload {
    let rects = crate::authored_geometry::rects_for_roots(roots);
    let mut children: Vec<NodePayload> = roots.iter().map(|n| node_to_payload(n, &rects)).collect();
    mark_root_frame_clips(roots, &mut children);
    PagePayload {
        id: id.to_string(),
        name: name.to_string(),
        children,
    }
}

/// Legacy TS flattener parity (`document-flattener.ts`): ROOT frames whose
/// canonical `clipContent` field is absent clip like artboards. An explicit
/// `clipContent: false` is authored geometry and must remain open. Pair the
/// source roots with their payloads so the DTO can keep its compact `bool`.
pub(super) fn mark_root_frame_clips(roots: &[PenNode], children: &mut [NodePayload]) {
    for (root, child) in roots.iter().zip(children) {
        if matches!(
            root,
            PenNode::Frame(frame) if frame.container.clip_content.is_none()
        ) && child.kind == "frame"
        {
            child.clip_content = true;
        }
    }
}

/// Run jian-core's `LayoutEngine` on `root` and harvest absolute
/// rects per schema id into `out`. Each page root gets its own
/// `LayoutEngine` instance — OpenPencil's canvas is infinite, so
/// roots don't share a coordinate frame.
///
/// Merge note (responsive-m1a into main): `LayoutEngine::node_rect`
/// now bakes a root's own authored `(base.x, base.y)` into its
/// returned absolute rect itself (`root_origins` / `is_origin_normalized`
/// in jian-core's `layout/mod.rs`, added for the responsive runtime's
/// multi-root canvas) — this used to be this function's OWN job (see
/// git history for the prior manual `+ root_ox + root_oy` add here).
/// Doing both doubled every harvested rect's origin (measured: a root
/// authored at doc (400, 60) resolved to scene (800, 120) — root_ox/
/// root_oy added on top of jian-core's own addition). `root_authored_
/// origin` stays exported for `op-host-native`'s Canvas Preview tap
/// translation, which still needs the authored origin as a standalone
/// value (not baked into a rect).
pub(super) fn compute_layout_with_measure(
    root: &PenNode,
    out: &mut BTreeMap<String, [f32; 4]>,
    measure: Rc<dyn MeasureBackend>,
) {
    compute_layout(root, out, measure, None);
}

fn compute_layout(
    root: &PenNode,
    out: &mut BTreeMap<String, [f32; 4]>,
    measure: Rc<dyn MeasureBackend>,
    canvas_text: Option<&CanvasTextMeasurements<'_>>,
) {
    let mut layout_node = root.clone();
    if let Some(measurements) = canvas_text {
        canvas_text_metrics::apply(&mut layout_node, measurements);
    }
    let tree = layout_only_tree(layout_node);
    collect_layout_rects(root, &tree, out, measure, canvas_text);
}

/// Layout needs the node's own schema and the indexed child links. Move
/// descendants out of the one owned schema copy rather than copying every
/// subtree into each ancestor's slot as the runtime document tree does.
fn layout_only_tree(root: PenNode) -> NodeTree {
    fn insert(tree: &mut NodeTree, mut schema: PenNode, parent: Option<NodeKey>) -> NodeKey {
        let children = if schema.children().is_some() {
            schema
                .children_mut()
                .map(std::mem::take)
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let id = schema.id_str().to_owned();
        let key = tree.nodes.insert(NodeData {
            schema,
            parent,
            children: Vec::with_capacity(children.len()),
        });
        tree.by_id.insert(id, key);
        for child in children {
            let child = insert(tree, child, Some(key));
            tree.nodes[key].children.push(child);
        }
        key
    }

    let mut tree = NodeTree::new();
    let root = insert(&mut tree, root, None);
    tree.roots.push(root);
    tree
}

fn collect_layout_rects(
    root: &PenNode,
    tree: &NodeTree,
    out: &mut BTreeMap<String, [f32; 4]>,
    measure: Rc<dyn MeasureBackend>,
    canvas_text: Option<&CanvasTextMeasurements<'_>>,
) {
    let (root_w, root_h) = root_available_size(root);
    // Preview must use its injected runtime backend for paint geometry too.
    let mut engine = LayoutEngine::with_backend(measure);
    let Ok(taffy_roots) = engine.build(tree) else {
        return;
    };
    let Some(root_id) = taffy_roots.first() else {
        return;
    };
    if engine.compute(*root_id, (root_w, root_h)).is_err() {
        return;
    }
    // Walk every node by SlotMap iteration, looking up its absolute
    // rect via `node_rect`. Keyed back by the schema id we stashed
    // in `tree.by_id` during insertion. `node_rect` already carries
    // the root's authored canvas offset (see the merge note above),
    // so each design sits where the file placed it without any
    // further adjustment here.
    let mut exact_paths = Vec::new();
    for (id_str, node_key) in tree.by_id.iter() {
        if uses_exact_svg_bounds(tree, *node_key) {
            exact_paths.push(*node_key);
        }
        if let Some(rect) = engine.node_rect(*node_key) {
            // Keep Taffy's placement, but preserve the dimensions measured
            // by the painter. A prepared break plan requires the same box
            // width for scene paint and caret, not Taffy's integer width.
            let exact_size = canvas_text
                .and_then(|measurements| measurements.get(id_str.as_str()))
                .and_then(|m| {
                    let width = m.width.or_else(|| m.line_box.as_ref()?.emergency_width())?;
                    Some((width, m.height))
                });
            let (width, height) = exact_size.unwrap_or((rect.size.width, rect.size.height));
            out.insert(
                id_str.clone(),
                [rect.origin.x, rect.origin.y, width, height],
            );
        }
    }
    if !exact_paths.is_empty() {
        for (key, rect) in engine.node_rects_unrounded(&exact_paths) {
            let id = &tree.nodes[key].schema.base().id;
            if let Some(bounds) = out.get_mut(id) {
                *bounds = [
                    rect.origin.x,
                    rect.origin.y,
                    rect.size.width,
                    rect.size.height,
                ];
            }
        }
    }
    crate::layout_repair::repair_fit_content_layout(root, out);
}

/// An imported SVG `d` and its box-relative paints share the solved box.
/// Integer Taffy bounds would stretch/shift the silhouette and its gradient
/// independently of the editable values. Keep flow and token-sized children
/// on their existing layout policy.
fn uses_exact_svg_bounds(tree: &NodeTree, key: NodeKey) -> bool {
    let data = &tree.nodes[key];
    let PenNode::Path(path) = &data.schema else {
        return false;
    };
    let numeric = |s: &Option<SizingBehavior>| matches!(s, Some(SizingBehavior::Number(v)) if v.is_finite() && *v > 0.0);
    path.d.is_some()
        && numeric(&path.width)
        && numeric(&path.height)
        // Taffy treats either coordinate as an absolute inset even when the
        // wrapping Frame omits `layout`, as the SVG picker does.
        && (path.base.x.is_some()
            || path.base.y.is_some()
            || data
                .parent
                .is_none_or(|parent| node_is_stack_container(&tree.nodes[parent].schema)))
}

/// The canvas's selected backend, also used by runtimes that share its geometry.
pub fn layout_measure_backend() -> Rc<dyn MeasureBackend> {
    LAYOUT_MEASURE_BACKEND.with(Rc::clone)
}

#[cfg(test)]
#[path = "pages_tests.rs"]
mod tests;
