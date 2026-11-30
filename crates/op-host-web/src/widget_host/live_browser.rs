//! Design-mode placement and presentation intents for a Web Browser slot.
//! The DOM controller owns the input mode and transient iframe.

use super::WidgetHost;
use op_editor_core::{
    browser_layer::{self, BrowserField, BrowserSidebarRequest, BrowserSource},
    EditorState,
};
use op_editor_ui::widgets::{editor_workspace, host_canvas_geometry as geometry};
use op_editor_ui::{Point2D, Rect};

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub(crate) struct BrowserPlacement {
    left: f32,
    top: f32,
    width: f32,
    height: f32,
}

impl From<Rect> for BrowserPlacement {
    fn from(rect: Rect) -> Self {
        Self {
            left: rect.origin.x,
            top: rect.origin.y,
            width: rect.size.x,
            height: rect.size.y,
        }
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LiveBrowserView {
    pub(crate) key: String,
    url: Option<String>,
    configured: bool,
    authored: bool,
    authorable: bool,
    device: Option<[u16; 2]>,
    page_zoom: f64,
    rect: BrowserPlacement,
    clip: Option<BrowserPlacement>,
    // Layout the page at document-pixel size. Zoom only changes its display
    // transform, not the embedded site's responsive viewport.
    document_width: f32,
    document_height: f32,
    logical_width: f32,
    logical_height: f32,
    toolbar_top_limit: f32,
    presentation_requested: bool,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LiveBrowserSync {
    view: Option<LiveBrowserView>,
    sidebar_request: Option<&'static str>,
    sidebar_allowed: bool,
    covered: bool,
}

fn editor_overlay_open(state: &EditorState) -> bool {
    let ui = &state.editor_ui;
    ui.file_menu_open
        || ui.import_menu_open
        || ui.export_dialog_open
        || ui.export_quick_menu_open
        || ui.figma_import_open
        || ui.agent_settings_open
        || ui.login_modal_open
        || ui.account_menu_open
        || ui.locale_picker.open
        || ui.home.dashboard.interactive()
        || ui.scene_template_center.open
        || ui.prompt_center.open
        || ui.icon_picker.open
        || ui.component_browser_open
        || ui.shape_picker.open
        || ui.run_settings.visible(ui.parallel_agents_picker_open)
        || ui.editor_navigation.view.is_some()
        || ui.layer_context_menu.is_some()
        || ui.variables_panel_open
        || ui.save_name_dialog.open
        || ui.missing_fonts_modal_open
        || ui.image_panel.search_open
        || ui.image_panel.generate_open
        || browser_layer::draft(state).is_some()
}

fn rendered_rect(scene: Rect, origin: Point2D, zoom: f32) -> Rect {
    Rect {
        origin: origin + scene.origin * zoom,
        size: scene.size * zoom,
    }
}

fn intersection(a: Rect, b: Rect) -> Option<Rect> {
    let min = a.origin.max(b.origin);
    let max = (a.origin + a.size).min(b.origin + b.size);
    if !min.is_finite() || !max.is_finite() || max.x <= min.x || max.y <= min.y {
        return None;
    }
    Some(Rect {
        origin: min,
        size: max - min,
    })
}

fn browser_clear_area(state: &EditorState, w: f32, h: f32) -> Rect {
    let band = geometry::usable_canvas_rect(state, w, h);
    let toolbar = geometry::toolbar_rect_for(state, w, h);
    let left = band.origin.x.max(toolbar.origin.x + toolbar.size.x + 8.0);
    let mut bottom = band.origin.y + band.size.y;
    if let Some(status) = geometry::status_bar_rect(state, w, h) {
        bottom = bottom.min(status.origin.y - 4.0);
    }
    if let Some(composer) = editor_workspace::canvas_composer_rect(state, w, h) {
        bottom = bottom.min(composer.origin.y - 4.0);
    }
    Rect::xywh(
        left,
        band.origin.y + 6.0,
        (band.origin.x + band.size.x - left).max(0.0),
        (bottom - band.origin.y - 6.0).max(0.0),
    )
}

impl WidgetHost {
    pub(crate) fn live_browser_view(&self, w: f32, h: f32) -> Option<LiveBrowserView> {
        let state = self.editor_state();
        if !browser_layer::design_available(state) || w <= 0.0 || h <= 0.0 {
            return None;
        }
        let slot = browser_layer::selected_slot(state);
        let rect = browser_layer::selected_browser(state).or(slot)?;
        let props = browser_layer::properties(rect).unwrap_or_default();
        let authored = browser_layer::is_authored(rect);
        let scene = self
            .layout_scene
            .active_page()
            .and_then(|page| page.find(&rect.base.id))
            .map_or(Rect::ZERO, |node| node.bounds);
        let (x, y, _, _) = geometry::canvas_region(state, w, h);
        let viewport = state.viewport;
        let projected = rendered_rect(
            scene,
            Point2D::new(x + viewport.pan_x, y + viewport.pan_y),
            viewport.zoom,
        );
        let area = browser_clear_area(state, w, h);
        let clip = if editor_overlay_open(state)
            || slot.is_none()
            || !browser_layer::interactive_canvas_available(state)
        {
            None
        } else {
            intersection(projected, area).filter(|r| {
                if authored {
                    r.size.x >= 36.0 && r.size.y >= 36.0
                } else {
                    r.size.x >= 176.0 && r.size.y >= 76.0
                }
            })
        };
        Some(LiveBrowserView {
            key: format!(
                "{}:{}:{}:{}",
                self.document_epoch(),
                state.document_generation(),
                state.ui.active_page_index,
                rect.base.id
            ),
            configured: browser_layer::has_source(rect),
            url: browser_layer::source(rect).map(|parsed| parsed.url().to_owned()),
            authored,
            authorable: browser_layer::authoring_available(state),
            device: props.device().map(|device| [device.width, device.height]),
            page_zoom: props.page_zoom(),
            document_width: scene.size.x,
            document_height: scene.size.y,
            logical_width: w,
            logical_height: h,
            rect: projected.into(),
            clip: clip.map(Into::into),
            toolbar_top_limit: area.origin.y,
            presentation_requested: false,
        })
    }

    pub(crate) fn take_live_browser_view(&mut self, w: f32, h: f32) -> LiveBrowserSync {
        let state = self.editor_state_mut();
        let present = browser_layer::take_presentation_request(state);
        let sidebar = browser_layer::take_sidebar_request(state);
        let sidebar_allowed = browser_layer::can_toggle_sidebar(state);
        let covered = editor_overlay_open(state);
        let mut view = self.live_browser_view(w, h);
        if let Some(view) = view.as_mut() {
            view.presentation_requested = !covered
                && present
                    .as_ref()
                    .is_some_and(|source| Some(source.url()) == view.url.as_deref());
        }
        let sidebar_request = match sidebar {
            Some(BrowserSidebarRequest::Toggle) if !covered => Some("toggle"),
            Some(BrowserSidebarRequest::Show(source))
                if !covered
                    && view
                        .as_ref()
                        .is_some_and(|view| view.url.as_deref() == Some(source.url())) =>
            {
                Some("show")
            }
            _ => None,
        };
        LiveBrowserSync {
            view,
            sidebar_request,
            sidebar_allowed,
            covered,
        }
    }

    pub(crate) fn apply_live_browser_edit(
        &mut self,
        key: &str,
        command: &str,
        source: Option<&BrowserSource>,
        value: &str,
    ) -> bool {
        let Some(view) = self.live_browser_view(self.last_viewport_w, self.last_viewport_h) else {
            return false;
        };
        if view.key != key || view.clip.is_none() {
            return false;
        }
        self.blur_text_inputs_on_blank_press();
        match command {
            "focus" => true,
            "activate" if view.url.as_deref() == Some(value) => {
                self.fit_live_browser_camera();
                true
            }
            "edit" if view.authored && view.authorable => {
                let now = self.now_ms;
                let applied = self
                    .editor_state_mut()
                    .begin_browser_edit(BrowserField::Url, now);
                if applied {
                    self.mark_dirty();
                }
                applied
            }
            "configure" if source.is_some() => {
                let applied = self.editor_state_mut().configure_selected_browser(source);
                if applied {
                    self.mark_editor_state_dirty();
                }
                applied
            }
            "remove" => {
                let applied = self.editor_state_mut().configure_selected_browser(None);
                if applied {
                    self.mark_editor_state_dirty();
                }
                applied
            }
            _ => false,
        }
    }

    fn fit_live_browser_camera(&mut self) {
        let state = self.editor_state();
        if !state.editor_ui.agent_settings.fit_browser_on_activate {
            return;
        }
        let Some(node) = browser_layer::selected_slot(state)
            .and_then(|slot| self.layout_scene.active_page()?.find(&slot.base.id))
        else {
            return;
        };
        let (w, h) = (self.last_viewport_w, self.last_viewport_h);
        let (x, y, _, _) = geometry::canvas_region(state, w, h);
        let clear = browser_clear_area(state, w, h);
        if let Some(viewport) = browser_layer::viewport_for_activation(
            node.bounds,
            Point2D::new(x, y),
            clear,
            state.viewport,
            state.canvas_zoom_range(),
        ) {
            let state = self.editor_state_mut();
            state.editor_ui.slide_camera = None;
            state.viewport = viewport;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_geometry_keeps_unclipped_origin_and_clips_pointer_plane() {
        let rect = rendered_rect(
            Rect::xywh(70.0, 36.0, 500.0, 400.0),
            Point2D::new(130.0, 55.0),
            1.5,
        );
        assert_eq!(rect, Rect::xywh(235.0, 109.0, 750.0, 600.0));
        let clip = intersection(rect, Rect::xywh(420.0, 160.0, 500.0, 480.0)).unwrap();
        assert_eq!(clip, Rect::xywh(420.0, 160.0, 500.0, 480.0));
        assert!(intersection(rect, Rect::xywh(1000.0, 0.0, 24.0, 24.0)).is_none());
    }
}
