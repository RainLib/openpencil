//! Keep the native and browser adapters identical without changing their
//! unrelated modal, canvas or Inspector dispatch tiers.

#[macro_export]
macro_rules! impl_primary_gradient_host {
    ($host:ty) => {
        impl $host {
            pub(in crate::widget_host) fn press_primary_gradient(
                &mut self,
                x: f32,
                y: f32,
                w: f32,
                h: f32,
            ) -> Option<bool> {
                use $crate::widgets::primary_gradient::{self as gradient, Press};
                self.editor_state.ui.gradient_inspector.as_ref()?;
                let inspector = self.property_rect(w, h);
                match gradient::press(
                    &mut self.editor_state,
                    &self.layout_scene,
                    inspector,
                    w,
                    h,
                    $crate::Point2D::new(x, y),
                    self.now_ms,
                ) {
                    Press::Pass => None,
                    Press::Closed => {
                        self.mark_dirty();
                        None
                    }
                    Press::Handled => {
                        if op_editor_core::primary_gradient::drag_kind(&self.editor_state).is_some()
                        {
                            self.scene_cache.invalidate();
                            self.editor_state_dirty = true;
                        } else {
                            self.mark_dirty();
                        }
                        Some(true)
                    }
                    Press::Action(action) => {
                        self.apply_property_action(action);
                        Some(true)
                    }
                }
            }

            pub(in crate::widget_host) fn drag_primary_gradient(
                &mut self,
                x: f32,
                y: f32,
            ) -> Option<bool> {
                use $crate::widgets::primary_gradient as gradient;
                op_editor_core::primary_gradient::drag_kind(&self.editor_state)?;
                let (w, h) = (self.last_viewport_w, self.last_viewport_h);
                let inspector = self.property_rect(w, h);
                let changed = gradient::drag(
                    &mut self.editor_state,
                    &self.layout_scene,
                    inspector,
                    w,
                    h,
                    $crate::Point2D::new(x, y),
                )?;
                if changed {
                    self.scene_cache.invalidate();
                    self.editor_state_dirty = true;
                }
                Some(changed)
            }

            pub(in crate::widget_host) fn release_primary_gradient(&mut self) -> bool {
                if !$crate::widgets::primary_gradient::release(&mut self.editor_state) {
                    return false;
                }
                self.scene_cache.invalidate();
                self.mark_dirty();
                true
            }

            pub(in crate::widget_host) fn escape_primary_gradient(&mut self) -> bool {
                if !$crate::widgets::primary_gradient::escape(&mut self.editor_state) {
                    return false;
                }
                self.scene_cache.invalidate();
                self.mark_dirty();
                true
            }

            pub(in crate::widget_host) fn tab_primary_gradient(&mut self, backward: bool) -> bool {
                if self.editor_state.ui.gradient_inspector.is_none() {
                    return false;
                }
                let (w, h) = (self.last_viewport_w, self.last_viewport_h);
                let inspector = self.property_rect(w, h);
                if !$crate::widgets::primary_gradient::tab(
                    &mut self.editor_state,
                    &self.layout_scene,
                    inspector,
                    w,
                    h,
                    backward,
                    self.now_ms,
                ) {
                    return false;
                }
                self.mark_dirty();
                true
            }

            pub(in crate::widget_host) fn primary_gradient_wheel(
                &mut self,
                x: f32,
                y: f32,
                dy: f32,
                w: f32,
                h: f32,
            ) -> bool {
                if self.editor_state.ui.gradient_inspector.is_none() {
                    return false;
                }
                let inspector = self.property_rect(w, h);
                if !$crate::widgets::primary_gradient::wheel(
                    &mut self.editor_state,
                    &self.layout_scene,
                    inspector,
                    w,
                    h,
                    $crate::Point2D::new(x, y),
                    dy,
                ) {
                    return false;
                }
                self.mark_dirty();
                true
            }
        }
    };
}
