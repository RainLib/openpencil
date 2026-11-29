//! Thin shared adapters at the hosts' existing paint and input tiers.

#[macro_export]
macro_rules! impl_prototype_link_host {
    ($host:ty) => {
        impl $host {
            pub fn prototype_link_captured(&self) -> bool {
                self.editor_state.editor_ui.prototype_link.captured()
            }

            fn prototype_link_surface_ready(&self) -> bool {
                !self.space_pan
                    && self.move_layout_is_stable()
                    && self.move_selection.is_none()
                    && self.scale_gesture.is_none()
                    && self.node_drag.is_none()
                    && self.handle_drag.is_none()
                    && self.create_drag.is_none()
                    && self.marquee_drag.is_none()
                    && self.path_anchor_drag.is_none()
                    && self.drag.is_none()
            }

            fn prototype_link_layout(
                &self,
                size: (f32, f32),
            ) -> Option<$crate::widgets::prototype_link::Layout> {
                if !self.prototype_link_surface_ready() {
                    return None;
                }
                $crate::widgets::prototype_link::Layout::from_editor(
                    &self.editor_state,
                    &self.layout_scene,
                    size,
                    self.now_ms,
                )
            }

            fn prototype_link_over_canvas(&self, point: $crate::Point2D, size: (f32, f32)) -> bool {
                self.over_canvas(point.x, point.y, size.0, size.1)
                    && !self.over_topmost_panel(point.x, point.y, size.0, size.1)
                    && !self
                        .ai_chat_rect(size.0, size.1)
                        .is_some_and(|rect| rect.contains(point))
            }

            fn press_prototype_link(&mut self, point: $crate::Point2D, size: (f32, f32)) -> bool {
                let Some(layout) = self
                    .prototype_link_layout(size)
                    .filter(|layout| layout.handle_hit(point))
                else {
                    return false;
                };
                if !self.prototype_link_over_canvas(point, size) {
                    return false;
                }
                self.editor_state
                    .editor_ui
                    .prototype_link
                    .begin(layout.context, point);
                self.editor_state.editor_ui.last_canvas_click = None;
                self.editor_state.editor_ui.canvas_hover_node = None;
                self.mark_dirty();
                true
            }

            pub(crate) fn update_prototype_link(&mut self, x: f32, y: f32) -> Option<bool> {
                if !self.prototype_link_captured() {
                    return None;
                }
                let changed = self
                    .editor_state
                    .editor_ui
                    .prototype_link
                    .advance($crate::Point2D::new(x, y));
                if changed {
                    self.mark_dirty();
                }
                Some(changed)
            }

            pub fn cancel_prototype_link(&mut self) -> bool {
                if self.editor_state.editor_ui.prototype_link.cancel() {
                    self.mark_dirty();
                }
                self.prototype_link_captured()
            }

            pub fn lose_prototype_link_capture(&mut self) -> bool {
                let captured = self.editor_state.editor_ui.prototype_link.lose_capture();
                if captured {
                    self.mark_dirty();
                }
                captured
            }

            pub(in crate::widget_host) fn release_prototype_link(
                &mut self,
                size: (f32, f32),
            ) -> bool {
                if !self.prototype_link_captured() {
                    return false;
                }
                let target = self.prototype_link_layout(size).and_then(|layout| {
                    let draft = self.editor_state.editor_ui.prototype_link.draft()?;
                    self.prototype_link_over_canvas(draft.point, size)
                        .then(|| layout.target_for_release(draft).cloned())
                        .flatten()
                });
                op_editor_core::prototype_link::release(&mut self.editor_state, target.as_ref());
                self.mark_dirty();
                true
            }

            pub(in crate::widget_host) fn scroll_prototype_link(
                &mut self,
                point: $crate::Point2D,
                delta: f32,
                size: (f32, f32),
            ) -> bool {
                if !self.prototype_link_captured() {
                    return false;
                }
                // Consume even outside the list so wheel/pinch can't pan the
                // source under a primary gesture. Only the tray itself scrolls.
                if let Some(layout) = self
                    .prototype_link_layout(size)
                    .filter(|layout| layout.tray_contains(point))
                {
                    if self
                        .editor_state
                        .editor_ui
                        .prototype_link
                        .scroll(delta, layout.scroll_limit())
                    {
                        self.mark_dirty();
                    }
                }
                true
            }

            pub(in crate::widget_host) fn prototype_link_cursor(
                &self,
                point: $crate::Point2D,
                size: (f32, f32),
            ) -> Option<jian_core::CursorHint> {
                use jian_core::CursorHint;
                if self.prototype_link_captured() {
                    return Some(
                        if self.editor_state.editor_ui.prototype_link.draft().is_some() {
                            CursorHint::Grabbing
                        } else {
                            CursorHint::Default
                        },
                    );
                }
                self.prototype_link_layout(size)
                    .filter(|layout| {
                        layout.handle_hit(point) && self.prototype_link_over_canvas(point, size)
                    })
                    .map(|_| CursorHint::Grab)
            }

            pub(in crate::widget_host) fn paint_prototype_links(
                &mut self,
                backend: &mut dyn $crate::RenderBackend,
                size: (f32, f32),
            ) {
                if let Some(layout) = self.prototype_link_layout(size) {
                    layout.paint(&self.editor_state, backend, &self.theme);
                } else if self.editor_state.editor_ui.prototype_link.draft().is_some() {
                    self.cancel_prototype_link();
                }
            }

            pub(in crate::widget_host) fn editor_tree_with_prototype_link(
                &self,
                layers: &$crate::widgets::LayerPanel,
                placement: $crate::accessibility_regions::RegionPlacement,
            ) -> accesskit::TreeUpdate {
                let view = (placement.viewport_width, placement.viewport_height);
                $crate::accessibility_regions::editor_tree_update_with_prototype_link(
                    &self.editor_state,
                    &self.layout_scene,
                    layers,
                    self.now_ms,
                    placement,
                    self.prototype_link_layout(view).as_ref(),
                )
            }
        }
    };
}
