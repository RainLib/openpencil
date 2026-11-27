//! Layers, Slides and the pinned Chat header share the same left-rail frame.

use super::WidgetHost;
use op_editor_ui::widgets::{host_canvas_geometry as canvas_geometry, LayerPanel, PaintCx, Widget};
use op_editor_ui::{Point2D, RenderBackend};

impl WidgetHost {
    pub(in crate::widget_host) fn paint_left_rail(
        &mut self,
        backend: &mut dyn RenderBackend,
        viewport_width: f32,
        viewport_height: f32,
    ) {
        let layer_card = canvas_geometry::floating_layer_card(&self.editor_state).then(|| {
            canvas_geometry::layer_panel_rect_at(
                &self.editor_state,
                viewport_width,
                viewport_height,
            )
        });
        let slides_panel = self.slides_panel_frame(viewport_width, viewport_height);

        // 3a. Slides tab — the same rail showing the deck's page
        //     navigator instead of the layer tree.
        if let Some(card) = layer_card {
            op_editor_ui::widgets::editor_panel_chrome::begin_sidebar(backend, card);
        }
        if let Some(slides) = &slides_panel {
            self.paint_slides_panel(&mut *backend, slides);
        }
        // 3a-1. Chat tab — the pinned chat owns the rail's BODY (it
        //        paints in the ordinary chat pass below); the rail keeps
        //        its card behind the panel and its tab row on top, and a
        //        minimized chat carried in from a floating session is
        //        expanded exactly like the native rail does.
        let chat_owns_rail = slides_panel.is_none()
            && op_editor_ui::widgets::slides_panel_flow::chat_tab_active(&self.editor_state);
        if chat_owns_rail {
            backend.fill_rect(
                self.layer_panel_rect(viewport_width, viewport_height),
                self.theme.card,
            );
            if self.editor_state.chat.is_minimized() {
                self.editor_state.chat.expand();
            }
            if let Some(tabs) = self.slides_tab_row(viewport_width, viewport_height) {
                self.paint_slides_tab_row(&mut *backend, &tabs);
            }
        }
        if slides_panel.is_none() && !chat_owns_rail {
            let layer_panel_rect = self.layer_panel_rect(viewport_width, viewport_height);
            // While a drag is active, paint against a panel with the
            // source's subtree excluded — see native paint.rs. The
            // panel walks the canonical `PenNode` tree off
            // `EditorState`; the drag source id is shell-core's
            // `NodeId` from the input path, losslessly accepted.
            let active_drag = self.layer_drag.clone().filter(|d| {
                d.active
                    && self
                        .layout_scene
                        .active_page()
                        .map(|p| p.find(d.source.as_str()).is_some())
                        .unwrap_or(false)
            });
            let mut layer_panel = if let Some(d) = &active_drag {
                LayerPanel::from_editor_with_drag_source(&self.editor_state, &d.source)
            } else {
                // Per-frame paint: resolve the row model through the
                // owner-scoped cache so idle / streaming / hover repaints
                // that don't touch the layer tree skip the walk + measure.
                self.layer_panel()
            };

            // Auto-reveal selected node: if the selection changed and differs
            // from the last-revealed anchor, expand ancestors and reveal.
            // This covers MCP set_selection, undo/redo, and programmatic
            // selection changes (not just canvas clicks).
            if active_drag.is_none() {
                // Only auto-reveal when not dragging; explicit drag interactions
                // take precedence and manual collapse should be respected.
                let should_reveal = match (
                    &self.editor_state.selection.anchor,
                    &self.editor_state.editor_ui.last_revealed_layer_anchor,
                ) {
                    (anchor, last) if anchor.is_real() => Some(anchor) != last.as_ref(),
                    _ => false,
                };
                if should_reveal {
                    op_editor_ui::widgets::scroll_flow::reveal_layer_panel_selection(
                        &mut self.editor_state,
                        &layer_panel,
                        layer_panel_rect,
                    );
                    // Rebuild the panel after reveal to reflect any expanded ancestors.
                    layer_panel = self.layer_panel();
                }
            }

            if let Some(d) = &active_drag {
                layer_panel.drop_target = layer_panel
                    .drop_target_at(layer_panel_rect, Point2D::new(d.current_x, d.current_y));
                if let Some(item) = LayerPanel::ghost_item_for(&self.editor_state, &d.source) {
                    layer_panel.drag_ghost = Some((item, d.current_y));
                }
            }
            layer_panel.now_ms = self.now_ms;
            {
                let mut cx = PaintCx {
                    backend: &mut *backend,
                };
                layer_panel.paint(&mut cx, layer_panel_rect);
            }
            // The tab row heads the rail in BOTH tabs — it is how the
            // user gets back to the slides.
            if let Some(tabs) = self.slides_tab_row(viewport_width, viewport_height) {
                self.paint_slides_tab_row(&mut *backend, &tabs);
            }
        }

        if let Some(card) = layer_card {
            op_editor_ui::widgets::editor_panel_chrome::end_sidebar(
                backend,
                &self.editor_state,
                card,
                &self.theme,
            );
        }
    }
}
