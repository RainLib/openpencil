//! Slides-panel arm — the web host's platform tail.
//!
//! Shares the native panel's flow, but paints visible board previews directly
//! through the canvas scene painter. No second renderer, daemon round-trip,
//! document serialization or stale thumbnail cache is needed. Images and fonts
//! use the same backend resources as the main canvas.

use super::WidgetHost;
use op_editor_ui::widgets::host_canvas_geometry as canvas_geometry;
use op_editor_ui::widgets::{slides_panel_accessibility as a11y, slides_panel_flow as flow};
use op_editor_ui::widgets::{BoardChip, SlidesPanelLayout, SlidesPanelTabs};
use op_editor_ui::{Point2D, Rect};
#[cfg(feature = "canvaskit")]
use op_preview_core::presentation_host::PresentationHost;

/// Everything an event or a paint needs about the panel.
pub(in crate::widget_host) struct SlidesFrame {
    pub(in crate::widget_host) chips: Vec<BoardChip>,
    pub(in crate::widget_host) active: Option<usize>,
    pub(in crate::widget_host) layout: SlidesPanelLayout,
}

impl WidgetHost {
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
        let mut widget = flow::widget(slides.active, &self.editor_state, &desc, actions.labels());
        widget.thumbnails_supported = true;
        let mut cx = PaintCx { backend };
        widget.paint(&mut cx, &slides.layout, &self.theme);
        self.paint_slide_thumbnails(&mut cx, slides);
        widget.paint_overlay(&mut cx, &slides.layout, &self.theme);
    }

    fn paint_slide_thumbnails(
        &self,
        cx: &mut op_editor_ui::widgets::PaintCx<'_>,
        slides: &SlidesFrame,
    ) {
        let Some(page) = self.layout_scene.active_page() else {
            return;
        };
        for (index, _) in slides.layout.visible_rows() {
            let Some(node) = slides.chips.get(index).and_then(|chip| page.find(&chip.id)) else {
                continue;
            };
            let Some(clip) = slides.layout.visible_thumb_rect(index) else {
                continue;
            };
            let thumb = slides.layout.thumb_rect(index);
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
        let desc = flow::tab_row_desc(&self.editor_state);
        let actions =
            flow::action_labels(&self.editor_state, slides.layout.actions.selected_slides);
        let widget = flow::widget(slides.active, &self.editor_state, &desc, actions.labels());
        widget.paint_menu(
            &mut op_editor_ui::widgets::PaintCx { backend: backend },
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
        (owns, dirty)
    }

    /// Cursor-move tier for the panel. `Some(dirty)` when it claimed the
    /// move.
    ///
    /// Above the layer-row hover below it because when the slides tab is
    /// showing there are no layer rows under the cursor, and its tab row
    /// sits over the tree in the other tab. A live row drag keeps
    /// ownership wherever the pointer went, so a reorder does not cancel
    /// the moment the cursor leaves the rail.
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
    ) -> Option<bool> {
        if blocked_by_overlay {
            return None;
        }
        let (owns, changed) =
            self.dispatch_rail_pointer(point, self.last_viewport_w, self.last_viewport_h, false);
        owns.then_some(changed)
    }

    /// Close a slides-panel gesture. Returns whether one was in flight.
    pub(in crate::widget_host) fn slides_panel_release(
        &mut self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        let panel = self.editor_state.editor_ui.slides_panel;
        if panel.pressed.is_none() && panel.scrollbar_grab.is_none() {
            return false;
        }
        let mut start = None;
        let outcome = match self.slides_panel_frame(viewport_w, viewport_h) {
            Some(slides) => {
                start = slides.active;
                let outcome = flow::release(&mut self.editor_state, &slides.layout);
                if let flow::SlidesRelease::Activate(index) = outcome {
                    if let Some(chip) = slides.chips.get(index) {
                        self.frame_slide_board(&chip.id.clone(), viewport_w, viewport_h);
                    }
                }
                if let flow::SlidesRelease::Reorder { from, to } = outcome {
                    if let Some(chip) = slides.chips.get(from) {
                        // The shared deck reorder, so the rail can never
                        // write the deck order differently from the
                        // presentation that reads it. No collaboration
                        // gate here, unlike native's twin: the web host
                        // carries no collaboration session at all.
                        op_editor_ui::widgets::deck_boards::apply_reorder(
                            &mut self.editor_state,
                            &chip.id.clone(),
                            to,
                        );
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
        if !a11y::available(&self.editor_state, self.now_ms) {
            return false;
        }
        let panel = self.editor_state.editor_ui.slides_panel;
        let current_tab = self
            .editor_state
            .editor_ui
            .editor_chrome_motion
            .keyboard_focus;
        if panel.focus.is_none() && !panel.export_menu_open && !(key == "Tab" && false
            && current_tab == Some(op_editor_core::editor_ui_state::editor_chrome_motion::ChromeControl::WorkspaceTab(op_editor_core::LeftPanelTab::Slides)))
        {
            return false;
        }
        let (w, h) = (self.last_viewport_w, self.last_viewport_h);
        let Some(slides) = self.slides_panel_frame(w, h) else {
            return false;
        };
        let Some(outcome) = a11y::key(
            &mut self.editor_state,
            &slides.layout,
            slides.active,
            key,
            shift,
            false,
        ) else {
            return false;
        };
        self.finish_semantic_slides_action(outcome, &slides, w, h)
    }

    pub(in crate::widget_host) fn apply_slides_a11y(
        &mut self,
        id: u64,
        focus: bool,
    ) -> Option<bool> {
        use op_editor_ui::widgets::editor_navigation_host::NavigationHost;
        if !a11y::is_control(id) {
            if focus && a11y::blur(&mut self.editor_state) {
                self.mark_dirty();
            }
            return None;
        }
        if !a11y::available(&self.editor_state, self.now_ms) {
            return Some(false);
        }
        let (w, h) = (self.last_viewport_w, self.last_viewport_h);
        let Some(slides) = self.slides_panel_frame(w, h) else {
            return Some(false);
        };
        let Some(target) = a11y::resolve(id, &slides.layout, &slides.chips) else {
            return Some(false);
        };
        self.navigation_blur();
        a11y::focus(&mut self.editor_state, &slides.layout, target);
        if focus {
            self.mark_dirty();
            return Some(true);
        }
        let outcome = flow::activate(&mut self.editor_state, target, true);
        Some(self.finish_semantic_slides_action(outcome, &slides, w, h))
    }

    fn finish_semantic_slides_action(
        &mut self,
        outcome: flow::SlidesRelease,
        slides: &SlidesFrame,
        w: f32,
        h: f32,
    ) -> bool {
        if let flow::SlidesRelease::Activate(index) = outcome {
            if let Some(chip) = slides.chips.get(index) {
                self.frame_slide_board(&chip.id, w, h);
            }
        }
        self.finish_slides_action(outcome, w, h, slides.active)
    }

    /// Frame one board in the canvas region. Camera only.
    fn frame_slide_board(&mut self, board_id: &str, viewport_w: f32, viewport_h: f32) {
        self.refresh_layout_scene();
        op_editor_ui::widgets::host_overlay_geometry::zoom_to_fit_node(
            &mut self.editor_state,
            &self.layout_scene,
            board_id,
            viewport_w,
            viewport_h,
        );
    }

    /// Wheel / trackpad scroll over the slide list.
    pub(in crate::widget_host) fn slides_panel_scroll(
        &mut self,
        point: Point2D,
        delta_y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<bool> {
        let slides = self.slides_panel_frame(viewport_w, viewport_h)?;
        flow::scroll(&mut self.editor_state, Some(&slides.layout), point, delta_y)
    }
}

#[cfg(test)]
#[path = "slides_panel_tests.rs"]
mod slides_panel_tests;

#[cfg(test)]
#[path = "slides_panel_paint_tests.rs"]
mod slides_panel_paint_tests;
