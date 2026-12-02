//! Canvas selection semantics (one-level drill on double-click) + the
//! node-drag release commit (auto-layout reorder / cross-container
//! reparenting).
//!
//! The pure selection transitions live in
//! `op_editor_core::host_drag_transitions` and the drop-policy /
//! preview pipeline in `op_editor_ui::widgets::drag_flow`; this module
//! is the native platform glue (scene refresh + cache invalidation +
//! layout transitions + layer-panel scrolling + the hover-probe cache).
//!
//! TS sources: `skia-interaction.ts:1182-1256` (`handleDragEnd`),
//! `:1262-1294` (double-click enter-group) and
//! `op_editor_core::selection_resolve`.

use super::{NodeDragState, WidgetHostNative};
use op_editor_core::host_drag_transitions as core_drag;
use op_editor_core::{NodeId, PenNodeExt};
use op_editor_ui::widgets::drag_flow;
use op_editor_ui::widgets::svg_path_point_controls as vector_edit;
use op_editor_ui::widgets::CanvasNodeDragOverlay;

#[cfg(test)]
thread_local! {
    static DROP_INDEX_BUILD_COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(in crate::widget_host) fn reset_drop_index_build_count() {
    DROP_INDEX_BUILD_COUNT.with(|count| count.set(0));
}

#[cfg(test)]
pub(in crate::widget_host) fn drop_index_build_count() -> usize {
    DROP_INDEX_BUILD_COUNT.with(std::cell::Cell::get)
}

impl WidgetHostNative {
    /// Select-tool press over a resolved root-to-deepest hit path.
    /// A plain click selects the current level's primary node; a
    /// double-click drills exactly one level to the child under the
    /// pointer. The primary then becomes the entered sibling scope.
    /// This is the same hierarchy Pencil exposes with a solid primary
    /// hover outline and dashed direct-child guides.
    pub(in crate::widget_host) fn apply_canvas_node_press(
        &mut self,
        mut hit_path: Vec<NodeId>,
        x: f32,
        y: f32,
        text_edit_was_active: bool,
        viewport_width: f32,
        viewport_height: f32,
    ) -> bool {
        if self.has_linked_pen_projection() {
            // Stop drilling at the real consumer Ref. Its projected children
            // have no editable source nodes in this document's editor state.
            if let Some(index) = hit_path.iter().position(|id| {
                matches!(
                    op_editor_core::walkers::find_node(self.editor_state.active_children(), id),
                    Some(jian_ops_schema::node::PenNode::Ref(node)) if node.target.contains(':')
                )
            }) {
                hit_path.truncate(index + 1);
            }
        }
        let Some(resolved) = core_drag::resolve_canvas_press(
            &mut self.editor_state,
            &hit_path,
            self.now_ms,
            self.shift_held,
        ) else {
            return false;
        };
        if let Some(editing) = self.editor_state.editor_ui.image_crop_editing.clone() {
            // A crop can be selected directly from the Layer panel while its
            // ancestors remain the canvas depth resolver's primary target.
            // The rendered hit path is authoritative: any descendant hit
            // inside the editing node should pan that node's bitmap.
            if hit_path.contains(&editing)
                && self.start_active_image_crop_drag(&editing, &hit_path, x, y)
            {
                return true;
            }
            // A press on another node exits the dedicated crop editor, then
            // continues through ordinary selection/drag routing.
            self.exit_image_crop_edit();
        }
        if vector_edit::double_click(&resolved, text_edit_was_active || self.alt_held, self) {
            return true;
        }
        if resolved.is_double && !text_edit_was_active {
            if !self.alt_held
                && op_editor_core::browser_layer::request_inline_for_canvas_hit(
                    &mut self.editor_state,
                    &resolved.primary,
                )
            {
                self.mark_dirty();
                return true;
            }
            if resolved.selected_crop_is_deepest && self.enter_selected_image_crop_edit() {
                return true;
            }
            if core_drag::jump_to_deepest_text_edit(&mut self.editor_state, &hit_path) {
                self.editor_state.ui.text_edit_input.touch(self.now_ms);
                self.last_hover_probe = None;
                self.scroll_layer_panel_selection_into_view(viewport_width, viewport_height);
                self.mark_dirty();
                return true;
            }
            if let Some(secondary) = resolved.targets.secondary_under_pointer {
                core_drag::enter_child_scope(
                    &mut self.editor_state,
                    resolved.targets.primary,
                    secondary,
                );
                // The native 3 px probe cache would otherwise retain the old
                // level until the mouse moved again.
                self.last_hover_probe = None;
                self.scroll_layer_panel_selection_into_view(viewport_width, viewport_height);
                self.mark_dirty();
                return true;
            }
            if self
                .editor_state
                .start_text_edit(resolved.targets.primary.clone())
            {
                self.editor_state.ui.text_edit_input.touch(self.now_ms);
                self.mark_dirty();
                return true;
            }
        }
        let should_start_drag = core_drag::apply_canvas_press_selection(
            &mut self.editor_state,
            resolved.primary,
            self.shift_held,
            &hit_path,
        );
        self.scroll_layer_panel_selection_into_view(viewport_width, viewport_height);
        if should_start_drag {
            self.start_node_drag(x, y);
        }
        // Native deliberately does not `mark_dirty()` on a plain selection
        // press (web does): the desktop runner already repaints off this
        // `true` return and the selection wash needs no scene rebuild.
        true
    }

    /// Arm a possible drag. A canvas click only selects; the first drag
    /// movement past the threshold owns the undo snapshot.
    pub(in crate::widget_host) fn start_node_drag(&mut self, x: f32, y: f32) {
        if self.editor_state.is_bundled_library() {
            return;
        }
        self.canvas_drop_index = None;
        self.option_drag_source_ids.clear();
        self.remember_drag_backdrop();
        self.node_drag = Some(NodeDragState {
            last_screen_x: x,
            last_screen_y: y,
            press_screen_x: x,
            press_screen_y: y,
            moved: false,
            total_dx: 0.0,
            total_dy: 0.0,
            overlay_bounds: None,
        });
    }

    pub(in crate::widget_host) fn update_node_drag_preview(&mut self, drag: &NodeDragState) {
        drag_flow::refresh_drop_indicator(
            &mut self.editor_state,
            &self.layout_scene,
            drag.total_dx,
            drag.total_dy,
            &self.option_drag_source_ids,
        );
    }

    pub(in crate::widget_host) fn apply_live_node_drag_preview(
        &mut self,
        drag: &NodeDragState,
        step: (f64, f64),
    ) -> bool {
        if !self.collab_allows_document_mutation(op_editor_core::CollabDocumentMutation::NodeMove) {
            return false;
        }
        if self.editor_state.selection_count() != 1 {
            self.update_node_drag_preview(drag);
            return false;
        }
        self.refresh_layout_scene();
        let id = self.editor_state.selection.anchor.clone();
        if self.ensure_canvas_drop_index(&id).is_none() {
            self.editor_state.editor_ui.canvas_drop_indicator = None;
            return false;
        }
        if let Some(lift) = (self.rigid_drag_raster.can_lift_artwork_for(&id)
            && !self.has_linked_pen_projection())
        .then(|| {
            drag_flow::try_lift_fixed_frame_to_root(
                &mut self.editor_state,
                &mut self.layout_scene,
                self.canvas_drop_index.as_mut()?,
                (drag.total_dx, drag.total_dy),
            )
        })
        .flatten()
        {
            // The normal sibling order becomes background to the new
            // page root. Keep the detached artwork and the live drop guide.
            self.rigid_drag_raster.record_lift(lift);
            self.force_rotate_layer_panel_owner();
            self.scene_cache.invalidate();
            self.layout_transition = None;
            return true;
        }
        let Some(index) = self.canvas_drop_index.as_ref() else {
            return false;
        };
        let (dx, dy) = drag_flow::drop_delta(
            &self.layout_scene,
            &id,
            drag.overlay_bounds,
            step,
            (drag.total_dx, drag.total_dy),
        );
        let Some(plan) = drag_flow::plan_drag_commit_indexed(&self.layout_scene, index, dx, dy)
        else {
            self.editor_state.editor_ui.canvas_drop_indicator = None;
            return false;
        };
        // Free-positioned destinations attach immediately. Resolve the same
        // affected roots as a release, preserving every unrelated scene node.
        if plan.indicator.is_none() && self.apply_scoped_container_drop(&id, &plan) {
            self.canvas_drop_index = None;
            self.editor_state.editor_ui.canvas_drop_indicator = None;
            if let Some(active) = &mut self.node_drag {
                active.overlay_bounds = None;
            }
            return true;
        }
        let Some(index) = self.canvas_drop_index.as_ref() else {
            return false;
        };
        let preview = drag_flow::apply_indexed_drag_plan(
            &mut self.editor_state,
            &self.layout_scene,
            index,
            &id,
            plan,
        );
        if preview.mutated {
            self.canvas_drop_index = None;
            self.force_rotate_layer_panel_owner();
            // Drag history advances the document revision when the gesture
            // starts, before this live reorder mutates the tree. Invalidate the
            // revision-keyed scene cache so sibling reflow observes the new
            // order instead of reusing the pre-mutation scene.
            self.scene_cache.invalidate();
            self.mark_dirty();
            if let Some(before_scene) = preview.before_scene {
                self.start_layout_transition_from_scene_excluding(before_scene, &id);
            }
        }
        if let Some(active_drag) = self.node_drag.as_mut() {
            active_drag.overlay_bounds = preview.overlay_bounds;
        }
        preview.mutated
    }

    /// Keep the resolved scene aligned with a rigid document translation.
    /// Unsupported or stale nodes leave the normal layout refresh pending.
    pub(super) fn patch_node_drag_scene(
        &mut self,
        (dx, dy): (f64, f64),
        previous_revision: u64,
    ) -> bool {
        if self.editor_state_dirty {
            self.mark_dirty();
            return false;
        }
        let single = self.editor_state.selection_count() == 1;
        let patched = if single {
            drag_flow::translate_drag_anchor(
                &mut self.layout_scene,
                &self.editor_state.selection.anchor,
                dx as f32,
                dy as f32,
            )
        } else {
            let ids = drag_flow::drag_scene_translate_ids(&self.editor_state);
            self.layout_scene
                .translate_nodes(&ids, dx as f32, dy as f32)
        };
        if patched && single {
            if let Some(index) = self.canvas_drop_index.as_mut() {
                index.advance_source_translation(
                    &self.editor_state,
                    &self.layout_scene,
                    previous_revision,
                );
            }
        }
        // The live scene is now ahead of its last full build. A future
        // ordinary dirty refresh (including undo) must reconcile it.
        self.scene_cache.invalidate();
        if !patched {
            self.mark_dirty();
        }
        patched
    }

    pub(in crate::widget_host) fn node_drag_overlay_for_paint(
        &self,
    ) -> Option<CanvasNodeDragOverlay> {
        let drag = self.node_drag?;
        let overlay_bounds = drag.overlay_bounds?;
        let node_id = self.editor_state.selection.anchor.clone();
        Some(CanvasNodeDragOverlay {
            node_id: node_id.as_str().to_string(),
            target_origin_doc: overlay_bounds.origin,
        })
    }

    /// Node-drag release commit: a node dropped into another container
    /// reparents there; a node dropped outside every container becomes
    /// a page root; a child dropped within an auto-layout parent
    /// re-inserts at the midpoint-derived sibling index. Free-layout
    /// children were already translated live.
    pub(in crate::widget_host) fn commit_node_drag(&mut self, drag: &NodeDragState) -> bool {
        if !drag.moved {
            return false;
        }
        if !self.collab_allows_document_mutation(op_editor_core::CollabDocumentMutation::NodeMove) {
            return false;
        }
        // Free-node translations were committed live into the doc;
        // re-derive the scene so the policy reads dropped positions.
        self.refresh_layout_scene();
        let (dx, dy) = drag_flow::drop_delta(
            &self.layout_scene,
            &self.editor_state.selection.anchor,
            drag.overlay_bounds,
            (0.0, 0.0),
            (drag.total_dx, drag.total_dy),
        );
        let mutated = drag_flow::commit_node_drag(
            &mut self.editor_state,
            &self.layout_scene,
            dx,
            dy,
            &self.option_drag_source_ids,
        );
        if mutated {
            self.canvas_drop_index = None;
            self.force_rotate_layer_panel_owner();
            // The drag snapshot already consumed this gesture's document
            // revision, so the final tree mutation must invalidate the scene
            // cache explicitly.
            self.scene_cache.invalidate();
            self.mark_dirty();
        }
        mutated
    }

    /// Commit an ordinary, single cross-container drop and resolve only the
    /// affected canvas roots. Other native and linked projections use the
    /// existing full rebuild.
    pub(super) fn commit_node_drag_scoped(&mut self, drag: &NodeDragState) -> bool {
        if !drag.moved
            || self.editor_state.selection_count() != 1
            || !self
                .collab_allows_document_mutation(op_editor_core::CollabDocumentMutation::NodeMove)
        {
            return false;
        }
        self.refresh_layout_scene();
        let id = self.editor_state.selection.anchor.clone();
        let (dx, dy) = drag_flow::drop_delta(
            &self.layout_scene,
            &id,
            drag.overlay_bounds,
            (0.0, 0.0),
            (drag.total_dx, drag.total_dy),
        );
        let Some(plan) = drag_flow::plan_drag_commit(
            &self.editor_state,
            &self.layout_scene,
            &id,
            dx,
            dy,
            &self.option_drag_source_ids,
        ) else {
            return false;
        };
        self.apply_scoped_container_drop(&id, &plan)
    }

    fn apply_scoped_container_drop(
        &mut self,
        id: &NodeId,
        plan: &drag_flow::DragCommitPlan,
    ) -> bool {
        use op_editor_core::{drag_mutators::DragDropTarget, walkers::descendant_contains};
        use op_editor_ui::layout_scene::{LayoutScene, ScenePage};
        let Some(DragDropTarget::Container { parent_id, .. }) = plan.target.as_ref() else {
            return false;
        };
        let state = &self.editor_state;
        if self.has_linked_pen_projection()
            || !self
                .scene_cache
                .can_patch_canvas_drop(state, &self.layout_scene)
        {
            return false;
        }
        let mut affected = Vec::new();
        for target in [id, parent_id] {
            let Some(root) = state
                .active_children()
                .iter()
                .find(|node| descendant_contains(node, target))
            else {
                return false;
            };
            let root = op_editor_core::NodeId::new(root.id_str());
            if !affected.contains(&root) {
                affected.push(root);
            }
        }
        let Some(active) = self.layout_scene.active_page() else {
            return false;
        };
        let before = LayoutScene {
            active_page_index: 0,
            pages: vec![ScenePage {
                id: active.id.clone(),
                name: active.name.clone(),
                children: active
                    .children
                    .iter()
                    .filter(|root| affected.iter().any(|id| id.as_str() == root.id))
                    .cloned()
                    .collect(),
            }],
        };
        if !drag_flow::apply_drag_commit(&mut self.editor_state, id, plan.clone()) {
            return false;
        }
        self.force_rotate_layer_panel_owner();
        let patched = self.scene_cache.relayout_canvas_drop_roots(
            &self.editor_state,
            &mut self.layout_scene,
            &affected,
        );
        let drop_artwork = patched.then(|| std::mem::take(&mut self.rigid_drag_raster));
        if patched {
            self.drop_pan_cache();
        } else {
            self.scene_cache.invalidate();
            self.mark_dirty();
        }
        if self.node_drag.is_some() {
            self.start_layout_transition_from_scene_excluding(before, id);
        } else {
            self.start_layout_transition_from_scene(before);
        }
        if let Some(raster) = drop_artwork {
            self.retain_artwork_at_drop(raster, true);
        }
        true
    }

    /// A rigid translation was already visible at the last pointer sample.
    /// Resolve only its root and the original fixed parent of a live lift.
    pub(super) fn settle_rigid_drag_in_place(&mut self, drag: &NodeDragState) -> bool {
        use op_editor_core::walkers::descendant_contains;
        if !drag.moved
            || drag.overlay_bounds.is_some()
            || self.editor_state_dirty
            || self.editor_state.selection_count() != 1
            || self.has_linked_pen_projection()
        {
            return false;
        }
        let state = &self.editor_state;
        let id = &state.selection.anchor;
        let Some(source) = self.rigid_drag_raster.artwork_source_for(id) else {
            return false;
        };
        if !self
            .scene_cache
            .can_patch_canvas_drop(state, &self.layout_scene)
        {
            return false;
        }
        let Some(root) = state
            .active_children()
            .iter()
            .find(|root| descendant_contains(root, id))
        else {
            return false;
        };
        let mut affected = vec![NodeId::new(root.id_str())];
        if let Some(source) = source.filter(|source| !affected.contains(source)) {
            affected.push(source.clone());
        }
        if !self
            .scene_cache
            .relayout_canvas_drop_roots(state, &mut self.layout_scene, &affected)
        {
            return false;
        }
        let raster = std::mem::take(&mut self.rigid_drag_raster);
        self.drop_pan_cache();
        self.retain_artwork_at_drop(raster, false);
        true
    }

    fn ensure_canvas_drop_index(&mut self, dragged_id: &NodeId) -> Option<()> {
        let matches = self.canvas_drop_index.as_ref().is_some_and(|index| {
            index.matches(
                &self.editor_state,
                &self.layout_scene,
                dragged_id,
                &self.option_drag_source_ids,
            )
        });
        if matches {
            return Some(());
        }
        #[cfg(test)]
        DROP_INDEX_BUILD_COUNT.with(|count| count.set(count.get() + 1));
        self.canvas_drop_index = drag_flow::build_canvas_drop_index(
            &self.editor_state,
            &self.layout_scene,
            dragged_id,
            &self.option_drag_source_ids,
        );
        self.canvas_drop_index.as_ref().map(|_| ())
    }
}
