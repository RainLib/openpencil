//! Slides-panel arm — the native host's platform tail.
//!
//! Which slides exist, where the rows sit, and what a press / drag /
//! release means all live in `op_editor_ui::widgets::slides_panel*`;
//! this file supplies the rail rect, blits the rendered thumbnails,
//! frames a board when a row is clicked, issues the reorder command
//! when one is dropped, and starts the presentation from the footer.
//! Its web twin (`op-host-web/src/widget_host/slides_panel.rs`) is the
//! same shape over the same shared flow, minus the thumbnails — the
//! browser has no local board renderer.

use super::WidgetHostNative;
use op_editor_core::size_class::MobileSheetKind;
use op_editor_core::LeftPanelTab;
use op_editor_ui::widgets::host_canvas_geometry as canvas_geometry;
use op_editor_ui::widgets::SlidesPanelTabs;
use op_editor_ui::widgets::{slides_panel_accessibility as a11y, slides_panel_flow as flow};
use op_editor_ui::{Point2D, Rect, RenderBackend};
use op_preview_core::presentation_host::PresentationHost;

use crate::backend::NativeFrameBackend;

pub(in crate::widget_host) use a11y::SlidesFrame;

impl WidgetHostNative {
    /// Whether the left rail is actually visible on the current surface.
    ///
    /// Compact and Medium touch layouts show it in the Layers sheet while
    /// keeping `sidebar_open = false`; desktop and Expanded keep using the
    /// persistent sidebar flag. While the generation workspace is docked
    /// the rail's own chrome (tab row included) does not exist — the
    /// dock IS the column and the pinned chat owns its body — so no rail
    /// tier may claim a press or hover in that band.
    pub(in crate::widget_host) fn left_rail_visible(&self) -> bool {
        let ui = &self.editor_state.editor_ui;
        !op_editor_ui::widgets::host_canvas_geometry::workspace_docked(&self.editor_state)
            && (ui.sidebar_open
                || op_editor_ui::widgets::editor_workspace::sidebar_painted(&self.editor_state)
                || (ui.touch_chrome() && ui.mobile_sheet == Some(MobileSheetKind::Layers)))
    }

    /// Canonical visible rect for rail content.
    ///
    /// A touch sheet owns a shared title / close band. Slides tabs, slide
    /// rows and Layers rows all start below that band; desktop keeps the
    /// original full rail. Every paint, hit and scroll entry point derives
    /// from this answer.
    pub(in crate::widget_host) fn slides_panel_rect(
        &self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Rect {
        if self.editor_state.editor_ui.touch_chrome()
            && self.editor_state.editor_ui.mobile_sheet == Some(MobileSheetKind::Layers)
        {
            let sheet = self.mobile_sheet_rect(viewport_w, viewport_h, MobileSheetKind::Layers);
            return op_editor_ui::widgets::mobile_chrome::sheet_content_rect(sheet);
        }
        canvas_geometry::layer_panel_rect_at(&self.editor_state, viewport_w, viewport_h)
    }

    /// The tab row, when this document shows one and a persistent rail or
    /// touch Layers sheet is open. `None` covers both "nothing to list"
    /// and "rail surface closed".
    pub(in crate::widget_host) fn slides_tab_row(
        &self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<SlidesPanelTabs> {
        if !self.left_rail_visible() {
            return None;
        }
        flow::tab_row(
            &self.editor_state,
            self.slides_panel_rect(viewport_w, viewport_h),
        )
    }

    /// The rail rect the Layers tree gets — the whole rail, less the tab
    /// row when one shows. Paint, hit-test, drag and scroll all derive
    /// from this, so the tab row can never shift the layer rows out from
    /// under their own click targets.
    pub(in crate::widget_host) fn layers_content_rect(
        &self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Rect {
        let panel = self.slides_panel_rect(viewport_w, viewport_h);
        if !self.left_rail_visible() {
            return panel;
        }
        flow::layers_content_rect(&self.editor_state, panel)
    }

    /// Resolve the panel for the current document, or `None` when the
    /// slides tab is not on show. Every slides-panel entry point starts
    /// here, so paint and hit-test can never lay the rows out
    /// differently.
    pub(in crate::widget_host) fn slides_panel_frame(
        &mut self,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<SlidesFrame> {
        if !self.left_rail_visible() {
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
        // "The board nearest the viewport centre" — the same answer the
        // presentation starts from, so the rail can never highlight a
        // different slide than the one Play would open on.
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

    /// Paint the panel and blit whatever thumbnails are cached, then
    /// render up to the per-frame budget of missing ones.
    pub(in crate::widget_host) fn paint_slides_panel(
        &mut self,
        frame: &mut NativeFrameBackend<'_>,
        slides: &SlidesFrame,
    ) {
        use op_editor_ui::widgets::PaintCx;
        let desc = flow::tab_row_desc(&self.editor_state);
        let actions = flow::action_labels(
            &self.editor_state,
            flow::selected_slide_count(&self.editor_state, &slides.chips),
        );
        let widget = flow::widget(
            slides.active,
            &self.editor_state,
            &desc,
            actions.labels(),
            &slides.layout,
            self.now_ms,
        );
        {
            let mut cx = PaintCx {
                backend: &mut *frame,
            };
            widget.paint(
                &mut cx,
                &slides.layout,
                &self.theme,
                &slides.chips,
                &self.editor_state.selection.set,
            );
        }
        self.blit_slide_thumbnails(frame, slides, &widget);
        // After the blit, never before: the number chips and the carried
        // row's ghost sit ON the picture, so painting them with the rest
        // of the widget would bury them under the rasters below.
        {
            let mut cx = PaintCx {
                backend: &mut *frame,
            };
            widget.paint_overlay(&mut cx, &slides.layout, &self.theme);
        }
    }

    /// Paint just the tab row, for the frames where another tab owns
    /// the rest of the rail.
    pub(in crate::widget_host) fn paint_slides_menu(
        &mut self,
        frame: &mut NativeFrameBackend<'_>,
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
            &mut op_editor_ui::widgets::PaintCx { backend: frame },
            &self.editor_state,
            &slides.layout,
            &self.theme,
        );
    }

    pub(in crate::widget_host) fn paint_slides_tab_row(
        &self,
        frame: &mut NativeFrameBackend<'_>,
        tabs: &SlidesPanelTabs,
    ) {
        use op_editor_ui::widgets::PaintCx;
        let desc = flow::tab_row_desc(&self.editor_state);
        let mut cx = PaintCx { backend: frame };
        tabs.paint(
            &mut cx,
            &self.theme,
            self.editor_state.editor_ui.slides_panel.hover,
            &desc,
        );
    }

    /// Draw the cached rasters over the placeholders, then top the cache
    /// up within this frame's budget.
    fn blit_slide_thumbnails(
        &mut self,
        frame: &mut NativeFrameBackend<'_>,
        slides: &SlidesFrame,
        widget: &op_editor_ui::widgets::SlidesPanel<'_>,
    ) {
        let visible = slides.layout.visible_rows();
        // Blit first: a row that already has pixels shows them this
        // frame, whether or not it is also due a re-render.
        for &(slot, _) in &visible {
            let index = widget.source_index(slot);
            let Some(chip) = slides.chips.get(index) else {
                continue;
            };
            let Some(image) = self.slide_thumbs.image(&chip.id) else {
                continue;
            };
            let Some((thumb, clip)) = slides.layout.thumbnail_in_slot(index, slot) else {
                continue;
            };
            // Clip to the band, draw at the full box: a half-scrolled row
            // shows the top of its board rather than a squashed copy, and
            // the last row's picture stops at the footer exactly where
            // the widget's own placeholder does. The extra round clip is
            // the plate's own corners — the blit covers the placeholder
            // exactly, so without it a square picture would paint over
            // the rounded plate the widget just drew.
            let image = image.clone();
            frame.save();
            frame.clip_round_rect(thumb, op_editor_ui::widgets::SLIDE_THUMB_RADIUS);
            frame.draw_offscreen_layer_to(&image, clip, thumb);
            frame.restore();
        }

        let revision = self.editor_state.document_revision();
        self.slide_thumbs.retain_boards(
            &slides
                .chips
                .iter()
                .map(|c| c.id.clone())
                .collect::<Vec<_>>(),
        );
        if !self.slide_thumbs.tick(revision, self.now_ms) {
            // The document is still moving. Keep the stale rasters on
            // screen; `tick` has already armed the wake for when it
            // settles.
            return;
        }
        let Some(page) = self.layout_scene.active_page() else {
            return;
        };
        // Visible rows first, then the rest — scrolling to a slide must
        // not wait behind rasters nobody is looking at. Each entry
        // carries its OWN raster size: rows are a fixed height and every
        // board is fitted into that box on its own aspect, so a raster
        // baked at one shared size would stretch every board that is not
        // the shape the deck's first one happened to be.
        let mut wanted: Vec<(String, &op_editor_ui::layout_scene::SceneNode, Point2D)> = Vec::new();
        let visible_ids: Vec<usize> = visible
            .iter()
            .map(|(slot, _)| widget.source_index(*slot))
            .collect();
        for &index in &visible_ids {
            if let Some(chip) = slides.chips.get(index) {
                if let Some(node) = page.find(&chip.id) {
                    wanted.push((chip.id.clone(), node, slides.layout.thumb_rect(index).size));
                }
            }
        }
        for (index, chip) in slides.chips.iter().enumerate() {
            if visible_ids.contains(&index) {
                continue;
            }
            if let Some(node) = page.find(&chip.id) {
                wanted.push((chip.id.clone(), node, slides.layout.thumb_rect(index).size));
            }
        }
        let rendered = self.slide_thumbs.render_pending(frame, &wanted, revision);
        if rendered || self.slide_thumbs.has_pending(frame, &wanted, revision) {
            // Either fresh pixels landed (blit them next frame) or rows
            // are still outstanding (render the next batch then). One
            // frame's grace either way.
            self.slide_thumbs.wake_in(self.now_ms, 16);
        } else {
            self.slide_thumbs.settle();
        }
    }

    /// Route a press. Returns whether the panel claimed it — a press
    /// anywhere on the rail is the panel's, so it never also reaches the
    /// canvas behind it.
    pub(in crate::widget_host) fn slides_panel_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        use flow::SidebarPointerSurface::*;
        if op_editor_ui::widgets::left_assets_panel::host_press(
            self,
            Point2D::new(x, y),
            viewport_w,
            viewport_h,
        ) {
            return true;
        }
        let slides = self.slides_panel_frame(viewport_w, viewport_h);
        let tabs = slides
            .is_none()
            .then(|| self.slides_tab_row(viewport_w, viewport_h))
            .flatten();
        let surface = match (&slides, &tabs) {
            (Some(slides), _) => Slides(&slides.layout),
            (_, Some(tabs)) => Tabs(tabs),
            _ => Hidden,
        };
        let claimed = surface.press(&mut self.editor_state, Point2D::new(x, y));
        if claimed {
            self.mark_dirty();
        }
        claimed
    }

    /// Track the cursor over the panel. Returns whether the panel owns
    /// the point (so lower hover tiers stop) and whether anything
    /// visible changed.
    pub(in crate::widget_host) fn slides_panel_hover(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> (bool, bool) {
        use flow::SidebarPointerSurface::*;
        let point = Point2D::new(x, y);
        let assets = op_editor_ui::widgets::left_assets_panel::host_hover(
            self, point, viewport_w, viewport_h,
        );
        if assets.0 {
            return assets;
        }
        let (owns, changed) = if let Some(slides) = self.slides_panel_frame(viewport_w, viewport_h)
        {
            Slides(&slides.layout).hover(&mut self.editor_state, point)
        } else if let Some(tabs) = self.slides_tab_row(viewport_w, viewport_h) {
            Tabs(&tabs).hover(&mut self.editor_state, point)
        } else {
            Hidden.hover(&mut self.editor_state, point)
        };
        if changed {
            self.mark_dirty();
        }
        (owns, changed || assets.1)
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
                        self.apply_slides_reorder(&chip.id, to);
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
        start: Option<usize>,
    ) -> bool {
        match outcome {
            flow::SlidesRelease::Idle => false,
            flow::SlidesRelease::SelectTab(tab) => {
                self.select_left_panel_tab(tab);
                self.mark_dirty();
                true
            }
            flow::SlidesRelease::Present => {
                // Use the same Play session. The rail cursor is a fallback
                // when the shared entry didn't resolve an editor board.
                let (_x, _y, cw, ch) = self.canvas_region(viewport_w, viewport_h);
                if self.enter_preview((cw, ch)) {
                    self.start_deck_from_rail(start);
                }
                self.mark_dirty();
                true
            }
            // The export rows queued their file action in the shared
            // flow; the desktop host's own pump drains
            // `pending_file_action` on the next frame, which is where the
            // save picker and `export_deck_pdf` live. Nothing platform-
            // specific is left to do but repaint.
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

    /// How many board thumbnails this host has rendered since it
    /// started. Diagnostic only — the end-to-end capture asserts the
    /// rail actually filled in rather than merely painting placeholders.
    pub fn slide_thumbnail_render_count(&self) -> u64 {
        self.slide_thumbs.renders
    }

    /// Show a left-rail tab.
    fn select_left_panel_tab(&mut self, tab: LeftPanelTab) {
        if flow::select_tab_at(&mut self.editor_state, tab, self.now_ms) {
            // The rail's two tabs are different heights of layer rows;
            // a scroll offset from the other tab would strand the tree.
            self.force_rotate_layer_panel_owner();
        }
    }

    /// Route deck-local keyboard navigation after the editor's modal tiers.
    pub fn apply_slides_key(&mut self, key: &str, shift: bool) -> bool {
        a11y::host_key(self, key, shift)
    }

    /// Move a board to a new position in the page's child order, through
    /// the shared deck reorder so the rail can never write the deck order
    /// differently from the presentation that reads it.
    fn apply_slides_reorder(&mut self, board_id: &str, to: usize) {
        if !self.collab_allows_document_mutation(op_editor_core::CollabDocumentMutation::NodeMove) {
            return;
        }
        flow::commit_reorder(&mut self.editor_state, board_id, to, self.now_ms);
    }

    /// Wheel / trackpad scroll over the slide list.
    pub(in crate::widget_host) fn slides_panel_scroll(
        &mut self,
        point: Point2D,
        delta_y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Option<bool> {
        if let Some(changed) = op_editor_ui::widgets::left_assets_panel::scroll(
            &mut self.editor_state,
            point,
            delta_y,
            viewport_w,
            viewport_h,
            self.now_ms,
        ) {
            return Some(changed);
        }
        let slides = self.slides_panel_frame(viewport_w, viewport_h)?;
        flow::scroll(&mut self.editor_state, Some(&slides.layout), point, delta_y)
    }

    pub(in crate::widget_host) fn insert_left_component_ref(
        &mut self,
        id: &op_editor_core::NodeId,
        center: Point2D,
    ) {
        if self.collab_allows_document_mutation(
            op_editor_core::CollabDocumentMutation::Unsupported(
                op_editor_core::CollabUnsupportedFeature::Components,
            ),
        ) {
            self.editor_state.insert_component_ref_at(id, center);
        }
    }
}

impl a11y::Host for WidgetHostNative {
    const ROUTES: a11y::HostRoutes<Self> = a11y::HostRoutes {
        panel: Self::slides_panel_frame,
        finish: Self::finish_slides_action,
        manual_tab: true,
    };
}

#[cfg(test)]
#[path = "slides_panel_tests.rs"]
mod slides_panel_tests;

#[cfg(all(test, not(target_os = "windows")))]
#[path = "left_assets_tests.rs"]
mod left_assets_tests;
