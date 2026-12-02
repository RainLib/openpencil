//! Slides-panel arm — the web host's platform tail.
//!
//! Shares the native panel's flow, but paints visible board previews directly
//! through the canvas scene painter. No second renderer, daemon round-trip,
//! document serialization or stale thumbnail cache is needed. Images and fonts
//! use the same backend resources as the main canvas.

use super::WidgetHost;
use op_editor_ui::widgets::host_canvas_geometry as canvas_geometry;
use op_editor_ui::widgets::SlidesPanelTabs;
use op_editor_ui::widgets::{slides_panel_accessibility as a11y, slides_panel_flow as flow};
use op_editor_ui::{Point2D, Rect};
#[cfg(feature = "canvaskit")]
use op_preview_core::presentation_host::PresentationHost;

pub(in crate::widget_host) use a11y::SlidesFrame;

impl WidgetHost {
    pub(in crate::widget_host) fn layer_tree_active(&self) -> bool {
        self.editor_state.editor_ui.sidebar_open && flow::layers_tab_active(&self.editor_state)
    }

    pub(in crate::widget_host) fn slides_panel_rect(
        &self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Rect {
        canvas_geometry::layer_panel_rect_at(&self.editor_state, viewport_w, viewport_h)
    }

    /// The tab row, when this document shows one and the rail is open.
    pub(in crate::widget_host) fn slides_tab_row(
        &self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<SlidesPanelTabs> {
        if !self.editor_state.editor_ui.sidebar_open
            && !op_editor_ui::widgets::editor_workspace::sidebar_painted(&self.editor_state)
        {
            return None;
        }
        flow::tab_row(
            &self.editor_state,
            self.slides_panel_rect(viewport_w, viewport_h),
        )
    }

    /// The rail rect the Layers tree gets — the whole rail, less the tab
    /// row when one shows.
    pub(in crate::widget_host) fn layers_content_rect(
        &self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Rect {
        let panel = self.slides_panel_rect(viewport_w, viewport_h);
        if !self.editor_state.editor_ui.sidebar_open
            && !op_editor_ui::widgets::editor_workspace::sidebar_painted(&self.editor_state)
        {
            return panel;
        }
        flow::layers_content_rect(&self.editor_state, panel)
    }

    /// Resolve the panel, or `None` when the slides tab is not on show.
    pub(in crate::widget_host) fn slides_panel_frame(
        &mut self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<SlidesFrame> {
        if !self.editor_state.editor_ui.sidebar_open
            && !op_editor_ui::widgets::editor_workspace::sidebar_painted(&self.editor_state)
        {
            return None;
        }
        let panel = self.slides_panel_rect(viewport_w, viewport_h);
        let chips = flow::slides(&self.editor_state);
        self.refresh_layout_scene();
        let layout = flow::layout(
            &self.editor_state,
            &chips,
            &self.layout_scene,
            panel,
            viewport_h,
        )?;
        let canvas = canvas_geometry::canvas_rect(&self.editor_state, viewport_w, viewport_h);
        let active = op_editor_ui::widgets::deck_boards::active_chip_index(
            &chips,
            &self.layout_scene,
            &self.editor_state,
            canvas,
        );
        Some(SlidesFrame {
            chips,
            active,
            layout,
        })
    }

    pub(in crate::widget_host) fn paint_slides_panel(
        &self,
        backend: &mut dyn op_editor_ui::RenderBackend,
        slides: &SlidesFrame,
    ) {
        use op_editor_ui::widgets::PaintCx;
        let desc = flow::tab_row_desc(&self.editor_state);
        let actions = flow::action_labels(
            &self.editor_state,
            flow::selected_slide_count(&self.editor_state, &slides.chips),
        );
        let mut widget = flow::widget(
            slides.active,
            &self.editor_state,
            &desc,
            actions.labels(),
            &slides.layout,
            self.now_ms,
        );
        widget.thumbnails_supported = true;
        let mut cx = PaintCx { backend };
        widget.paint(
            &mut cx,
            &slides.layout,
            &self.theme,
            &slides.chips,
            &self.editor_state.selection.set,
        );
        self.paint_slide_thumbnails(&mut cx, slides, &widget);
        widget.paint_overlay(&mut cx, &slides.layout, &self.theme);
    }

    fn paint_slide_thumbnails(
        &self,
        cx: &mut op_editor_ui::widgets::PaintCx<'_>,
        slides: &SlidesFrame,
        widget: &op_editor_ui::widgets::SlidesPanel<'_>,
    ) {
        let Some(page) = self.layout_scene.active_page() else {
            return;
        };
        for (slot, _) in slides.layout.visible_rows() {
            let index = widget.source_index(slot);
            let Some(node) = slides.chips.get(index).and_then(|chip| page.find(&chip.id)) else {
                continue;
            };
            let Some((thumb, clip)) = slides.layout.thumbnail_in_slot(index, slot) else {
                continue;
            };
            let bounds = node.bounds;
            if bounds.size.x <= 0.0 || bounds.size.y <= 0.0 {
                continue;
            }
            let zoom = (thumb.size.x / bounds.size.x).min(thumb.size.y / bounds.size.y);
            let origin = Point2D::new(
                thumb.origin.x + (thumb.size.x - bounds.size.x * zoom) / 2.0
                    - bounds.origin.x * zoom,
                thumb.origin.y + (thumb.size.y - bounds.size.y * zoom) / 2.0
                    - bounds.origin.y * zoom,
            );
            cx.backend.save();
            cx.backend.clip_rect(clip);
            cx.backend
                .clip_round_rect(thumb, op_editor_ui::widgets::SLIDE_THUMB_RADIUS);
            op_editor_ui::widgets::canvas_viewport_paint::paint_node(cx, node, origin, zoom, clip);
            cx.backend.restore();
        }
    }

    /// Paint just the tab row, for the frames where the layer tree owns
    /// the rest of the rail.
    pub(in crate::widget_host) fn paint_slides_menu(
        &mut self,
        backend: &mut dyn op_editor_ui::RenderBackend,
        w: f32,
        h: f32,
    ) {
        if !self.editor_state.editor_ui.slides_panel.export_menu_open {
            return;
        }
        let Some(slides) = self.slides_panel_frame(w, h) else {
            return;
        };
        flow::paint_export_menu(
            &mut op_editor_ui::widgets::PaintCx { backend: backend },
            &self.editor_state,
            &slides.layout,
            &self.theme,
        );
    }

    pub(in crate::widget_host) fn paint_slides_tab_row(
        &self,
        backend: &mut dyn op_editor_ui::RenderBackend,
        tabs: &SlidesPanelTabs,
    ) {
        use op_editor_ui::widgets::PaintCx;
        let desc = flow::tab_row_desc(&self.editor_state);
        let mut cx = PaintCx { backend };
        tabs.paint(
            &mut cx,
            &self.theme,
            self.editor_state.editor_ui.slides_panel.hover,
            &desc,
        );
    }

    /// Route a press. Returns whether the panel claimed it.
    pub(in crate::widget_host) fn slides_panel_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        let point = Point2D::new(x, y);
        self.dispatch_rail_pointer(point, viewport_w, viewport_h, true)
            .0
    }

    fn dispatch_rail_pointer(
        &mut self,
        point: Point2D,
        viewport_w: f32,
        viewport_h: f32,
        press: bool,
    ) -> (bool, bool) {
        use flow::SidebarPointerSurface::*;
        let assets = if press {
            let hit = op_editor_ui::widgets::left_assets_panel::host_press(
                self, point, viewport_w, viewport_h,
            );
            (hit, hit)
        } else {
            op_editor_ui::widgets::left_assets_panel::host_hover(
                self, point, viewport_w, viewport_h,
            )
        };
        if assets.0 {
            return assets;
        }
        let frame = self.slides_panel_frame(viewport_w, viewport_h);
        let tabs = match frame {
            Some(_) => None,
            None => self.slides_tab_row(viewport_w, viewport_h),
        };
        let surface = if let Some(frame) = &frame {
            Slides(&frame.layout)
        } else {
            tabs.as_ref().map_or(Hidden, Tabs)
        };
        let (owns, dirty) = if press {
            let hit = surface.press(&mut self.editor_state, point);
            (hit, hit)
        } else {
            surface.hover(&mut self.editor_state, point)
        };
        if dirty {
            self.mark_dirty();
        }
        (owns, dirty || assets.1)
    }

    /// Cursor-move tier returning ownership and repaint as separate signals.
    /// Leaving the rail clears its hover without owning the new point.
    ///
    /// Above the layer-row hover below it because when the slides tab is
    /// showing there are no layer rows under the cursor, and its tab row
    /// sits over the tree in the other tab. A drag keeps capture outside
    /// the rail, but shows and commits an insertion only inside the list.
    ///
    /// `blocked_by_overlay` covers the chat model picker as well as the
    /// floating panels. Native resolves the picker in an EARLIER tier
    /// than the rail; web's ladder runs the rail first, so without this
    /// the rail would claim a move the picker should have seen — and a
    /// picker left open with no layoutable bounds heals on the very
    /// dispatch the rail was swallowing.
    pub(in crate::widget_host) fn slides_panel_cursor_tier(
        &mut self,
        point: Point2D,
        blocked_by_overlay: bool,
    ) -> (bool, bool) {
        if blocked_by_overlay {
            return (false, false);
        }
        self.dispatch_rail_pointer(point, self.last_viewport_w, self.last_viewport_h, false)
    }

    /// Mouseup may arrive before a final move (including outside the canvas).
    pub(crate) fn update_slides_release_point(&mut self, x: f32, y: f32, w: f32, h: f32) {
        if self.track_component_placement(x, y).is_some() {
            return;
        }
        if self.editor_state.editor_ui.slides_panel.drag.is_some()
            || self.editor_state.editor_ui.left_assets.pressed.is_some()
        {
            self.dispatch_rail_pointer(Point2D::new(x, y), w, h, false);
        }
    }

    /// Close a slides-panel gesture. Returns whether one was in flight.
    pub(in crate::widget_host) fn slides_panel_release(
        &mut self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        if op_editor_ui::widgets::left_assets_panel::host_release(self, viewport_w, viewport_h) {
            return true;
        }
        let panel = self.editor_state.editor_ui.slides_panel;
        if panel.pressed.is_none() && panel.scrollbar_grab.is_none() {
            return false;
        }
        let mut start = None;
        let outcome = match self.slides_panel_frame(viewport_w, viewport_h) {
            Some(slides) => {
                start = slides.active;
                let outcome = flow::release(
                    &mut self.editor_state,
                    &slides.layout,
                    &slides.chips,
                    self.shift_held || self.alt_held,
                );
                op_editor_ui::widgets::slides_panel_framing::frame_activated_board(
                    self,
                    outcome,
                    &slides.chips,
                    (viewport_w, viewport_h),
                );
                if let flow::SlidesRelease::Reorder { from, to } = outcome {
                    if let Some(chip) = slides.chips.get(from) {
                        // The shared deck reorder, so the rail can never
                        // write the deck order differently from the
                        // presentation that reads it. No collaboration
                        // gate here, unlike native's twin: the web host
                        // carries no collaboration session at all.
                        flow::commit_reorder(&mut self.editor_state, &chip.id, to, self.now_ms);
                    }
                }
                outcome
            }
            None => flow::tab_release(&mut self.editor_state),
        };
        self.finish_slides_action(outcome, viewport_w, viewport_h, start)
    }

    fn finish_slides_action(
        &mut self,
        outcome: flow::SlidesRelease,
        viewport_w: f32,
        viewport_h: f32,
        _start: Option<usize>,
    ) -> bool {
        match outcome {
            flow::SlidesRelease::Idle => false,
            flow::SlidesRelease::ShowChatHistory => {
                if flow::select_chat_history(&mut self.editor_state, self.now_ms) {
                    self.force_rotate_layer_panel_owner();
                    self.mark_dirty();
                }
                true
            }
            flow::SlidesRelease::SelectTab(tab) => {
                if flow::select_tab_at(&mut self.editor_state, tab, self.now_ms) {
                    self.force_rotate_layer_panel_owner();
                }
                self.mark_dirty();
                true
            }
            flow::SlidesRelease::Present => {
                #[cfg(feature = "canvaskit")]
                {
                    let op_ck = self.op_ck.clone();
                    if self.enter_preview_from_browser(viewport_w, viewport_h, op_ck.as_ref()) {
                        self.start_deck_from_rail(_start);
                    }
                }
                #[cfg(not(feature = "canvaskit"))]
                {
                    let _ = (viewport_w, viewport_h);
                    self.editor_state.editor_ui.preview.mode = false;
                    self.editor_state.editor_ui.preview.warnings =
                        vec!["preview: not available in this build".to_string()];
                }
                self.mark_dirty();
                true
            }
            // Same as native: the export rows queued their file action in
            // the shared flow, and this host's own `pending_file_action`
            // drain streams the document to the daemon's PDF route. The
            // widget arm has only the repaint left.
            flow::SlidesRelease::ToggleExportMenu
            | flow::SlidesRelease::ExportAllSlides
            | flow::SlidesRelease::ExportSelectedSlides => {
                self.mark_dirty();
                true
            }
            _ => {
                self.mark_dirty();
                true
            }
        }
    }

    /// Route deck-local keyboard navigation after the editor's modal tiers.
    pub(crate) fn apply_slides_key(&mut self, key: &str, shift: bool) -> bool {
        a11y::host_key(self, key, shift)
    }

    pub(in crate::widget_host) fn insert_left_component_ref(
        &mut self,
        origin: &op_editor_core::editor_ui_state::left_assets::ComponentOrigin,
        center: Point2D,
    ) {
        use op_editor_core::editor_ui_state::left_assets::ComponentOrigin;
        if matches!(origin, ComponentOrigin::Linked(_))
            && (!self.linked_pen_requires_native_save()
                || !op_editor_core::editor_ui_state::left_assets::linked_library_pick_allowed(
                    &self.editor_state,
                ))
        {
            return;
        }
        self.editor_state.insert_component_origin_at(origin, center);
    }
}

impl a11y::Host for WidgetHost {
    const ROUTES: a11y::HostRoutes<Self> = a11y::HostRoutes {
        panel: Self::slides_panel_frame,
        finish: Self::finish_slides_action,
        manual_tab: false,
    };
}

#[cfg(test)]
#[path = "slides_panel_tests.rs"]
mod slides_panel_tests;

#[cfg(test)]
#[path = "slides_panel_paint_tests.rs"]
mod slides_panel_paint_tests;
