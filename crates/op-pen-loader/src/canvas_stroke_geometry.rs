//! Optional rectangle stroke geometry absent from the shared Jian scene types.
//! Only authored, centered, scalar, solid joins on sharp leaf rectangles
//! have a measured contour here. Nothing is written back to the document.

use std::{borrow::Cow, collections::HashMap, fmt::Write};

use jian_ops_schema::{
    node::PenNode,
    style::{PenFill, StrokeAlign, StrokeJoin, StrokeThickness},
    PenDocument,
};
use jian_scene::layout_scene::{NodeKind, SceneNode, ScenePage, SceneStrokeAlign};
use op_editor_core::render_backend::Rect;
use op_editor_core::PenNodeExt;

#[derive(Default)]
pub struct CanvasRectStrokes(HashMap<String, PreparedJoin>);

struct PreparedJoin {
    join: StrokeJoin,
    /// Authored-unit path baked at layout time, independent of pan, zoom,
    /// device scale, and the backend's own default stroke paint.
    shape: [f32; 3],
    path: String,
}

impl CanvasRectStrokes {
    pub(crate) fn compile(roots: &[PenNode], page: Option<&ScenePage>) -> Self {
        let Some(page) = page else {
            return Self::default();
        };
        Self::compile_page(roots, page, false)
    }

    /// Pair a static whole-page output with its original authored page.
    /// Presentation can project the active page to zero in the scene, so
    /// the caller supplies the index in the source document, not the scene.
    pub fn for_whole_page_output(doc: &PenDocument, page_index: usize, page: &ScenePage) -> Self {
        let roots = match doc.pages.as_deref() {
            Some(pages) if !pages.is_empty() => &pages[page_index.min(pages.len() - 1)].children,
            _ => &doc.children,
        };
        Self::compile_page(roots, page, true)
    }

    fn compile_page(roots: &[PenNode], page: &ScenePage, plain_output_only: bool) -> Self {
        let mut authored = HashMap::new();
        collect_authored(roots, &mut authored);
        let mut paths = HashMap::new();
        if !authored.is_empty() && (!plain_output_only || !page.children.iter().any(reads_backdrop))
        {
            compile_scene(&page.children, &authored, &mut paths, plain_output_only);
        }
        Self(paths)
    }

    /// Pair a cached authored join with the actual rectangle being painted.
    /// A transient layout interpolation can resize the scene node but must
    /// still use the same document-pixel stroke thickness.
    pub fn outline(&self, node: &SceneNode) -> Option<Cow<'_, str>> {
        let entry = self.0.get(node.id.as_str())?;
        let shape = simple_scene_rect(node)?;
        if shape == entry.shape {
            Some(Cow::Borrowed(&entry.path))
        } else {
            outline(&entry.join, shape).map(Cow::Owned)
        }
    }

    /// The shared path lives in a local box that includes its outside half
    /// stroke. Use the same placement when drawing and when writing SVG.
    pub fn placed_outline(
        &self,
        node: &SceneNode,
        rect: Rect,
        zoom: f32,
    ) -> Option<(Cow<'_, str>, Rect)> {
        let path = self.outline(node)?;
        let w = node.stroke?.width * zoom;
        if !w.is_finite() || w <= 0.0 {
            return None;
        }
        Some((
            path,
            Rect::xywh(
                rect.origin.x - w / 2.0,
                rect.origin.y - w / 2.0,
                rect.size.x + w,
                rect.size.y + w,
            ),
        ))
    }
}

fn collect_authored<'a>(nodes: &'a [PenNode], out: &mut HashMap<&'a str, &'a StrokeJoin>) {
    for node in nodes {
        if let PenNode::Rectangle(rect) = node {
            if let Some(stroke) = &rect.container.stroke {
                if let (
                    Some(join),
                    Some(StrokeAlign::Center),
                    StrokeThickness::Uniform(width),
                    [PenFill::Solid(paint)],
                ) = (
                    &stroke.join,
                    &stroke.align,
                    &stroke.thickness,
                    stroke.fill.as_deref().unwrap_or_default(),
                ) {
                    if width.is_finite()
                        && *width > 0.0
                        && paint.blend_mode.is_none()
                        && stroke.dash_pattern.as_ref().is_none_or(Vec::is_empty)
                    {
                        out.insert(node.id_str(), join);
                    }
                }
            }
        }
        if let Some(children) = node.children() {
            collect_authored(children, out);
        }
    }
}

fn compile_scene(
    nodes: &[SceneNode],
    authored: &HashMap<&str, &StrokeJoin>,
    out: &mut HashMap<String, PreparedJoin>,
    plain_output_only: bool,
) {
    // Leave sibling-mask stacks intact in static outputs.
    if plain_output_only
        && nodes
            .iter()
            .any(|node| !node.hidden && (node.is_mask || node.mask_type.is_some()))
    {
        return;
    }
    for node in nodes {
        if plain_output_only
            && (node.hidden || !node.effects.is_empty() || !node.effect_stack.is_empty())
        {
            continue;
        }
        if let Some(&join) = authored.get(node.id.as_str()) {
            if let Some(shape) = simple_scene_rect(node) {
                if let Some(path) = outline(join, shape) {
                    out.insert(
                        node.id.clone(),
                        PreparedJoin {
                            join: join.clone(),
                            shape,
                            path,
                        },
                    );
                }
            }
        }
        compile_scene(&node.children, authored, out, plain_output_only);
    }
}

fn reads_backdrop(node: &SceneNode) -> bool {
    use jian_scene::layout_scene::{Effect, SceneEffectStage};

    // A page-space backdrop may observe another branch's changed corner.
    !node.hidden
        && (node.needs_shader_backdrop
            || node
                .effect_stack
                .iter()
                .any(SceneEffectStage::reads_backdrop)
            || node
                .effects
                .iter()
                .any(|effect| matches!(effect, Effect::BackgroundBlur { .. }))
            || node.children.iter().any(reads_backdrop))
}

fn simple_scene_rect(node: &SceneNode) -> Option<[f32; 3]> {
    let stroke = node.stroke?;
    (node.kind == NodeKind::Rect
        && node.children.is_empty()
        && node.widget.is_none()
        && node.image_src.is_none()
        && node.video.is_none()
        && node.effects.is_empty()
        && node.effect_stack.is_empty()
        && node.mask_type.is_none()
        && !node.is_mask
        && node.corner_radius == 0.0
        && node.corner_radii.is_none_or(|radii| radii == [0.0; 4])
        && stroke.sides.is_none()
        && stroke.align == SceneStrokeAlign::Center)
        .then_some([node.bounds.size.x, node.bounds.size.y, stroke.width])
}

fn outline(join: &StrokeJoin, [w, h, thickness]: [f32; 3]) -> Option<String> {
    let r = thickness / 2.0;
    let (right, bottom) = (w + thickness, h + thickness);
    // Restrict this contour to ordinary, non-overlapping stroke bands.
    if thickness <= 0.0
        || w <= thickness
        || h <= thickness
        || ![r, right, bottom].into_iter().all(f32::is_finite)
    {
        return None;
    }
    let (x, y) = (right - r, bottom - r);
    let mut path = match join {
        StrokeJoin::Miter => format!("M0 0H{right}V{bottom}H0Z"),
        StrokeJoin::Bevel => format!("M{r} 0H{x}L{right} {r}V{y}L{x} {bottom}H{r}L0 {y}V{r}Z"),
        StrokeJoin::Round => format!(
            "M{r} 0H{x}A{r} {r} 0 0 1 {right} {r}V{y}A{r} {r} 0 0 1 {x} {bottom}H{r}A{r} {r} 0 0 1 0 {y}V{r}A{r} {r} 0 0 1 {r} 0Z"
        ),
    };
    // One even-odd draw for the entire shape prevents double alpha at
    // corners and preserves the renderer's normal path antialiasing.
    let _ = write!(path, "M{thickness} {thickness}H{w}V{h}H{thickness}Z");
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_core::EditorState;
    use serde_json::{json, Value};

    const SOURCE: &str =
        include_str!("../../../docs/testing/fixtures/editor-stroke-join-geometry.op");

    fn fixture(change: impl FnOnce(&mut Value)) -> EditorState {
        let mut value: Value = serde_json::from_str(SOURCE).unwrap();
        change(&mut value["pages"][0]["children"][0]["children"][1]);
        let doc = jian_ops_schema::load_str(&value.to_string()).unwrap().value;
        let mut state = EditorState::from_document(doc);
        state.editor_ui.workspace.visible = false;
        state
    }

    #[test]
    fn only_measured_explicit_joins_are_projected() {
        let state = fixture(|_| {});
        let mut cache = crate::SceneBuildCache::new();
        let scene = cache.maybe_rebuild(&state).unwrap();
        let page = scene.active_page().unwrap();
        assert!(cache
            .canvas_rect_strokes()
            .outline(page.find("r50-join").unwrap())
            .is_some());
        for id in ["r50-legacy", "r50-cap", "r50-board"] {
            assert!(cache
                .canvas_rect_strokes()
                .outline(page.find(id).unwrap())
                .is_none());
        }
        let changes = [
            ("/stroke/align", json!("inside")),
            ("/stroke/align", json!("outside")),
            ("/stroke/thickness", json!(0)),
            ("/stroke/thickness", json!([12, 18, 18, 12])),
            ("/width", json!(20)),
        ];
        for (field, value) in changes {
            let state = fixture(|node| *node.pointer_mut(field).unwrap() = value);
            let scene = crate::editor_state_to_active_page_layout_scene(&state);
            let page = scene.active_page();
            let paths = CanvasRectStrokes::compile(state.active_children(), page);
            assert!(
                paths
                    .outline(page.unwrap().find("r50-join").unwrap())
                    .is_none(),
                "old paint for {field}"
            );
        }
        let state = fixture(|node| node["stroke"]["dashPattern"] = json!([6, 2]));
        let scene = crate::editor_state_to_active_page_layout_scene(&state);
        let page = scene.active_page();
        assert!(CanvasRectStrokes::compile(state.active_children(), page)
            .outline(page.unwrap().find("r50-join").unwrap())
            .is_none());
    }

    #[test]
    fn active_page_and_preview_cannot_leak_stale_join_paths() {
        let mut state = fixture(|node| node["stroke"]["join"] = json!("round"));
        let mut cache = crate::SceneBuildCache::new();
        let scene = cache.maybe_rebuild(&state).unwrap();
        let n = scene.active_page().unwrap().find("r50-join").unwrap();
        assert!(cache
            .canvas_rect_strokes()
            .outline(n)
            .unwrap()
            .contains("A12 12"));
        assert!(cache.maybe_rebuild(&state).is_none());
        state.editor_ui.preview.mode = true;
        assert!(cache.maybe_rebuild(&state).is_some());
        assert!(cache.canvas_rect_strokes().outline(n).is_none());
        state.editor_ui.preview.mode = false;
        state.set_active_page(1);
        assert!(cache.maybe_rebuild(&state).is_some());
        assert!(cache.canvas_rect_strokes().outline(n).is_none());
        state.set_active_page(0);
        assert!(cache.maybe_rebuild(&state).is_some());
        assert!(cache.canvas_rect_strokes().outline(n).is_some());
    }
}
