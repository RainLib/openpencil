//! Exact dirty-root layout after a canvas drop. The page adapter solves
//! each root in its own layout engine, so unaffected roots can stay live.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use jian_scene::layout_scene::{LayoutScene, SceneNode};
use op_editor_core::{EditorState, NodeId, PenNodeExt};

use super::{BuiltInputs, SceneBuildCache};

impl SceneBuildCache {
    /// A plain active page has a one-to-one correspondence between authored
    /// roots and resolved roots. Linked projections are checked by the host.
    pub fn can_patch_canvas_drop(&self, state: &EditorState, scene: &LayoutScene) -> bool {
        let roots = state.active_children();
        !state.editor_ui.workspace.visible
            && !state.editor_ui.preview.mode
            && !state.editor_ui.preserve_authored_geometry
            && op_editor_core::inner_shadow::shader_control_preview(state).is_none()
            && !op_editor_core::ref_resolve::roots_have_refs(roots)
            && scene.active_page().is_some_and(|page| {
                page.children.len() == roots.len()
                    && page
                        .children
                        .iter()
                        .zip(roots)
                        .all(|(a, b)| a.id == b.id_str())
            })
    }

    /// Replace only affected top-level roots using the normal scene builder,
    /// including its text shaping, flow, clipping and project images. The
    /// caller has just committed a synchronous drop on a certified page.
    /// A missing or projected root leaves the live cache unchanged.
    pub fn relayout_canvas_drop_roots(
        &mut self,
        state: &EditorState,
        scene: &mut LayoutScene,
        affected: &[NodeId],
    ) -> bool {
        let Some(old) = scene.active_page() else {
            return false;
        };
        let contains = |id: &str| affected.iter().any(|dirty| dirty.as_str() == id);
        let all_roots = state.active_children();
        let old_ids = old
            .children
            .iter()
            .map(|n| n.id.as_str())
            .collect::<HashSet<_>>();
        let new_ids = all_roots.iter().map(|n| n.id_str()).collect::<HashSet<_>>();
        if old_ids.len() != old.children.len()
            || new_ids.len() != all_roots.len()
            || old_ids
                .symmetric_difference(&new_ids)
                .any(|id| !contains(id))
        {
            return false;
        }
        // A moved board is usually the only dirty root. Keep the actual
        // authored slice through the canonical layout pass instead of
        // deep-cloning thousands of descendants just to make an input list.
        let mut indices = all_roots
            .iter()
            .enumerate()
            .filter(|(_, r)| contains(r.id_str()));
        let Some((first, _)) = indices.next() else {
            return false;
        };
        let last = indices.next_back().map_or(first, |(index, _)| index);
        let span = &all_roots[first..=last];
        let roots = if span.iter().all(|r| contains(r.id_str())) {
            Cow::Borrowed(span)
        } else {
            Cow::Owned(
                span.iter()
                    .filter(|r| contains(r.id_str()))
                    .cloned()
                    .collect::<Vec<_>>(),
            )
        };
        let canvas_measure = self.canvas_text_measure.as_deref();
        #[cfg(target_os = "macos")]
        let canvas_measure = self
            .browser_font_measure
            .canvas
            .as_deref()
            .or(canvas_measure);
        let mut updated_lines = op_editor_core::canvas_line_box::CanvasLineBoxes::new();
        let mut update = crate::editor_scene::active_canvas_scene(
            state,
            canvas_measure,
            &mut updated_lines,
            Some(&roots),
            #[cfg(target_os = "macos")]
            self.browser_font_measure.layout.as_ref(),
        );
        if update.active_page_index != scene.active_page_index {
            return false;
        }
        let Some(rebuilt) = update.pages.get_mut(update.active_page_index) else {
            return false;
        };
        if rebuilt.children.len() != roots.len()
            || rebuilt
                .children
                .iter()
                .zip(roots.iter())
                .any(|(a, b)| a.id != b.id_str())
        {
            return false;
        }
        let page = &mut scene.pages[scene.active_page_index];
        let mut nodes = HashMap::with_capacity(all_roots.len());
        for node in std::mem::take(&mut page.children) {
            if contains(&node.id) {
                forget_line_boxes(&node, &mut self.canvas_line_boxes);
            } else {
                nodes.insert(node.id.clone(), node);
            }
        }
        nodes.extend(
            std::mem::take(&mut rebuilt.children)
                .into_iter()
                .map(|n| (n.id.clone(), n)),
        );
        page.children = all_roots
            .iter()
            .map(|root| {
                nodes
                    .remove(root.id_str())
                    .expect("verified unchanged or rebuilt root")
            })
            .collect();
        self.canvas_line_boxes.extend(updated_lines);
        self.canvas_stroke_geometry = crate::CanvasStrokeGeometry::compile(all_roots, Some(page));
        self.component_previews.clear();
        self.last = Some(BuiltInputs {
            document_generation: state.document_generation(),
            document_revision: state.document_revision(),
            preserve_authored_geometry: false,
            normal_table_view: false,
            normal_presentation: false,
            professional_canvas: true,
            active_page_index: state.ui.active_page_index,
            var_table: crate::editor_state_var_table(state),
            font_generation: crate::current_font_generation(),
            project_images: state.project_images.clone(),
            shader_draft: None,
        });
        true
    }
}

fn forget_line_boxes(
    node: &SceneNode,
    boxes: &mut op_editor_core::canvas_line_box::CanvasLineBoxes,
) {
    boxes.remove(&node.id);
    for child in &node.children {
        forget_line_boxes(child, boxes);
    }
}
