//! Retain only thumbnails in the currently visible Components grid.

use jian_ops_schema::node::PenNode;
use jian_scene::layout_scene::{LayoutScene, SceneNode};
use op_editor_core::{canvas_line_box::CanvasLineBoxes, EditorState, PenNodeExt};

use super::SceneBuildCache;

#[derive(Default)]
pub struct ComponentPreviews {
    // Two columns for a single visible screen. A short list avoids
    // allocating hash tables for a handful of references every frame.
    nodes: Vec<(String, Option<SceneNode>)>,
    #[cfg(test)]
    built: usize,
}

impl ComponentPreviews {
    pub fn find(&self, id: &str) -> Option<&SceneNode> {
        self.nodes.iter().find(|(key, _)| key == id)?.1.as_ref()
    }

    pub(super) fn clear(&mut self) {
        self.nodes.clear();
    }
}

impl SceneBuildCache {
    /// Prepare only the visible sources not present in the live canvas scene.
    /// Keep parent layout context, but never materialize an entire off-page
    /// scene or retain unrelated branches from a preview build.
    pub fn component_previews<'a>(
        &mut self,
        state: &EditorState,
        scene: &LayoutScene,
        visible: impl Iterator<Item = &'a str>,
    ) -> &ComponentPreviews {
        let active = scene.active_page();
        let mut wanted = Vec::new();
        for id in visible {
            if !wanted.contains(&id) && active.and_then(|page| page.find(id)).is_none() {
                wanted.push(id);
            }
        }
        let previews = &mut self.component_previews.nodes;
        previews.retain(|(id, _)| wanted.contains(&id.as_str()));
        let mut pending: Vec<(&PenNode, Vec<&str>)> = Vec::new();
        for id in wanted {
            if previews.iter().any(|(key, _)| key == id) {
                continue;
            }
            if let Some(root) = state.components.document_layout_root(&state.doc, id) {
                if let Some((_, ids)) = pending
                    .iter_mut()
                    .find(|(r, _)| r.id_str() == root.id_str())
                {
                    ids.push(id);
                } else {
                    pending.push((root, vec![id]));
                }
            } else {
                previews.push((id.to_owned(), None));
            }
        }

        let measure = self.canvas_text_measure.as_deref();
        #[cfg(target_os = "macos")]
        let measure = self.browser_font_measure.canvas.as_deref().or(measure);
        let measure = measure.filter(|_| !state.editor_ui.preserve_authored_geometry);
        let mut line_boxes = CanvasLineBoxes::new();
        for (root, ids) in pending {
            #[cfg(test)]
            {
                self.component_previews.built += 1;
            }
            // The editor layout resolves each root independently. The active
            // page's metadata is harmless here, and this paint-only result
            // never replaces the editable canvas, selection, or viewport.
            let detached = crate::editor_scene::active_canvas_scene(
                state,
                measure,
                &mut line_boxes,
                Some(std::slice::from_ref(root)),
                #[cfg(target_os = "macos")]
                self.browser_font_measure.layout.as_ref(),
            );
            for id in ids {
                let node = detached.active_page().and_then(|page| page.find(id));
                previews.push((id.to_owned(), node.cloned()));
            }
            line_boxes.clear();
        }
        &self.component_previews
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str =
        include_str!("../../../../docs/testing/r272-cross-page-components/cross-page.op");

    fn state() -> EditorState {
        let mut state =
            EditorState::from_document(jian_ops_schema::load_str(FIXTURE).unwrap().value);
        state.editor_ui.sidebar_open = true;
        state.editor_ui.slides_panel.tab = op_editor_core::LeftPanelTab::Components;
        state
    }

    #[test]
    fn cold_off_page_component_matches_the_live_scene_with_parent_layout_and_nested_refs() {
        let mut state = state();
        let original = state.doc.clone();
        let mut cache = SceneBuildCache::new();
        let cold_scene = cache.maybe_rebuild(&state).unwrap();
        assert!(cold_scene.pages.iter().all(|page| page.children.is_empty()));
        let cold = cache.component_previews(
            &state,
            &cold_scene,
            ["default-body", "fill-width", "badge-source"].into_iter(),
        );
        let variant = cold.find("default-body").unwrap().clone();
        let flow = cold.find("fill-width").unwrap().clone();
        assert!(cold.find("badge-source").is_some());
        assert_eq!(
            flow.bounds.size.x, 200.0,
            "resolved against its padded parent"
        );
        assert!(variant
            .find("badge-ref")
            .and_then(|node| node.fill)
            .is_some());
        assert!(variant
            .find("art-tile")
            .and_then(|node| node.image_src.as_ref())
            .is_some());
        assert!(cold.find("alternate-body").is_none());
        assert!(cold.find("layout-parent").is_none());

        assert!(state.set_active_page(1));
        let actual = cache.maybe_rebuild(&state).unwrap();
        let live = actual.active_page().unwrap();
        assert_eq!(live.find("default-body"), Some(&variant));
        assert_eq!(live.find("fill-width"), Some(&flow));
        let remaining = cache.component_previews(
            &state,
            &actual,
            ["default-body", "fill-width", "badge-source"].into_iter(),
        );
        assert_eq!(
            remaining.nodes.len(),
            1,
            "live sources are reused, not cached twice"
        );
        assert_eq!(state.doc, original);
        assert!(state.selection.is_empty());
    }

    #[test]
    fn hover_reuses_visible_thumbnails_but_theme_scroll_and_document_changes_do_not_keep_stale_nodes(
    ) {
        let mut state = state();
        // Also exercise the fallback from a stale registry path.
        state.doc.pages.as_mut().unwrap()[1].children.swap(0, 1);
        state.mark_document_changed();
        let mut cache = SceneBuildCache::new();
        let mut scene = cache.maybe_rebuild(&state).unwrap();
        let prepare = |cache: &mut SceneBuildCache, state: &EditorState, scene: &LayoutScene| {
            cache
                .component_previews(state, scene, ["default-body"].into_iter())
                .find("default-body")
                .unwrap()
                .fill
        };
        let blue = prepare(&mut cache, &state, &scene);
        let first = cache.component_previews.built;
        assert_eq!(first, 1);
        assert!(cache.maybe_rebuild(&state).is_none());
        assert_eq!(prepare(&mut cache, &state, &scene), blue);
        assert_eq!(cache.component_previews.built, first);

        state
            .ui
            .variables
            .active_theme
            .insert("Appearance".into(), "Violet".into());
        scene = cache.maybe_rebuild(&state).unwrap();
        let violet = prepare(&mut cache, &state, &scene);
        assert_ne!(violet, blue);
        let themed = cache.component_previews.built;
        assert!(themed > first);
        assert!(cache
            .component_previews(&state, &scene, ["badge-source"].into_iter())
            .find("default-body")
            .is_none());
        assert_eq!(prepare(&mut cache, &state, &scene), violet);
        assert!(
            cache.component_previews.built > themed,
            "a scrolled-away preview is evicted"
        );

        state.replace_document(
            jian_ops_schema::load_str(r#"{"version":"1.0.0","children":[]}"#)
                .unwrap()
                .value,
        );
        scene = cache.maybe_rebuild(&state).unwrap();
        assert!(cache
            .component_previews(&state, &scene, ["default-body"].into_iter())
            .find("default-body")
            .is_none());
    }
}
