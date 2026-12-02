//! Design-mode placement and presentation intents for a Web Browser slot.
//! The DOM controller owns the input mode and transient iframe.

use super::WidgetHost;
use op_editor_core::{
    browser_layer::{self, BrowserField, BrowserSidebarRequest, BrowserSource},
    NodeId,
};
use op_editor_ui::widgets::{browser_canvas, host_canvas_geometry as geometry};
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
    cutouts: Vec<[f32; 5]>,
    corners: [bool; 4],
    move_handle: Option<BrowserPlacement>,
    expand_button: Option<BrowserPlacement>,
    // Layout the page at document-pixel size. Zoom only changes its display
    // transform, not the embedded site's responsive viewport.
    document_width: f32,
    document_height: f32,
    logical_width: f32,
    logical_height: f32,
    toolbar_top_limit: f32,
    toolbar_bottom_limit: f32,
    presentation_requested: bool,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LiveBrowserSync {
    view: Option<LiveBrowserView>,
    retained: Option<LiveBrowserView>,
    sidebar_request: Option<&'static str>,
    sidebar_allowed: bool,
    scope: String,
    covered: bool,
    play: bool,
    #[serde(skip)]
    pub(crate) inline_activation: Option<InlineLaunch>,
}

pub(crate) struct InlineLaunch {
    pub(crate) key: String,
    pub(crate) url: String,
    pub(crate) camera: Option<browser_canvas::CameraReturn>,
}

impl WidgetHost {
    pub(crate) fn live_browser_view(&self, w: f32, h: f32) -> Option<LiveBrowserView> {
        self.live_browser_view_for(w, h, None)
    }

    fn live_browser_view_for(
        &self,
        w: f32,
        h: f32,
        retained_id: Option<&NodeId>,
    ) -> Option<LiveBrowserView> {
        let state = self.editor_state();
        if !browser_layer::design_available(state) || w <= 0.0 || h <= 0.0 {
            return None;
        }
        let slot = match retained_id {
            Some(id) => browser_layer::canvas_slot(state, id)
                .filter(|slot| browser_layer::is_authored(slot)),
            None => browser_layer::selected_slot(state),
        };
        let rect = match retained_id {
            Some(_) => slot?,
            None => browser_layer::selected_browser(state).or(slot)?,
        };
        let props = browser_layer::properties(rect).unwrap_or_default();
        let authored = browser_layer::is_authored(rect);
        let scene = self
            .layout_scene
            .active_page()
            .and_then(|page| page.find(&rect.base.id))
            .map_or(Rect::ZERO, |node| node.bounds);
        let (x, y, _, _) = geometry::canvas_region(state, w, h);
        let viewport = state.viewport;
        let projected = browser_canvas::project(
            scene,
            Point2D::new(x + viewport.pan_x, y + viewport.pan_y),
            viewport.zoom,
        );
        let area = geometry::usable_canvas_rect(state, w, h);
        let clip = if browser_canvas::covered(state)
            || slot.is_none()
            || (retained_id.is_none() && !browser_layer::interactive_canvas_available(state))
            || (authored && !browser_layer::inline_capable(state))
        {
            None
        } else {
            browser_canvas::intersection(projected, area).filter(|r| {
                if authored {
                    r.size.x >= 36.0 && r.size.y >= 36.0
                } else {
                    r.size.x >= 176.0 && r.size.y >= 76.0
                }
            })
        };
        let visible = clip.map(|clip| browser_canvas::Placement {
            document: scene,
            projected,
            clip,
        });
        let move_handle = browser_canvas::browsable_handle(state, &self.layout_scene, w, h)
            .filter(|(id, _)| id.as_str() == rect.base.id)
            .map(|(_, handle)| handle.into());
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
            corners: visible.map_or([false; 4], |p| p.visible_corners()),
            cutouts: visible
                .into_iter()
                .flat_map(|p| browser_canvas::floating_chrome(state, w, h, p.chrome_bounds(area)))
                .map(|hole| {
                    let r = hole.bounds;
                    [r.origin.x, r.origin.y, r.size.x, r.size.y, hole.radius]
                })
                .collect(),
            move_handle,
            expand_button: visible
                .and_then(browser_canvas::preview_button)
                .map(Into::into),
            toolbar_top_limit: area.origin.y,
            toolbar_bottom_limit: area.origin.y + area.size.y,
            presentation_requested: false,
        })
    }

    pub(crate) fn take_live_browser_view(
        &mut self,
        w: f32,
        h: f32,
        retained_key: Option<&str>,
    ) -> LiveBrowserSync {
        let now = self.now_ms;
        let state = self.editor_state_mut();
        if browser_canvas::covered(state) {
            browser_layer::cancel_canvas_body_press(state);
        } else {
            browser_layer::settle_canvas_body_click(state, now);
        }
        let present = browser_layer::take_presentation_request(state);
        let sidebar = browser_layer::take_sidebar_request(state);
        let inline = browser_layer::take_inline_preview_activation(state);
        let sidebar_allowed = browser_layer::can_toggle_sidebar(state);
        let covered = browser_canvas::covered(state);
        let play = state.editor_ui.preview.mode;
        let inline = inline.filter(|_| !covered && present.is_none() && sidebar.is_none());
        let mut camera = if inline.as_ref().is_some_and(|intent| intent.fit) {
            self.fit_live_browser_camera(w, h)
        } else {
            None
        };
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
        let inline_activation = inline.as_ref().and_then(|intent| {
            let view = view.as_ref()?;
            view.clip.as_ref()?;
            (view.url.as_deref() == Some(intent.source.url())).then(|| InlineLaunch {
                key: view.key.clone(),
                url: intent.source.url().to_owned(),
                camera: camera.take(),
            })
        });
        if inline.is_some() && inline_activation.is_none() {
            let now = self.now_ms;
            let state = self.editor_state_mut();
            if let Some(camera) = camera {
                camera.restore(state);
            }
            state.editor_ui.show_toast(
                "The Browser layer has no visible space on the canvas.",
                Vec::new(),
                op_editor_core::editor_toast::EditorToastLevel::Warn,
                now,
            );
            view = self.live_browser_view(w, h);
            crate::repaint_coalescer::request();
        }
        // Resolve only the already-open guest, and only within the same editor
        // document and page. This metadata path cannot initialize a guest.
        let retained = retained_key.and_then(|key| {
            let id = NodeId::new(key.splitn(4, ':').nth(3)?);
            self.live_browser_view_for(w, h, Some(&id))
                .filter(|view| view.key == key)
        });
        LiveBrowserSync {
            view,
            retained,
            sidebar_request,
            sidebar_allowed,
            scope: format!(
                "{}:{}:",
                self.document_epoch(),
                self.editor_state().document_generation()
            ),
            covered,
            play,
            inline_activation,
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
            "device" if view.authored && view.authorable => {
                let applied = self
                    .editor_state_mut()
                    .set_selected_browser_device((!value.is_empty()).then_some(value));
                if applied {
                    self.mark_editor_state_dirty();
                }
                applied
            }
            "sidebar" if view.authored => {
                browser_layer::request_sidebar_for_selected(self.editor_state_mut());
                true
            }
            "expand" if view.url.as_deref() == Some(value) && view.authored => {
                browser_layer::request_inline_preview(self.editor_state_mut())
            }
            "activate" if view.url.as_deref() == Some(value) => {
                // Legacy R9 rectangles retain their established activation.
                self.fit_live_browser_camera(self.last_viewport_w, self.last_viewport_h);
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

    fn fit_live_browser_camera(&mut self, w: f32, h: f32) -> Option<browser_canvas::CameraReturn> {
        let state = self.editor_state();
        let bounds = browser_layer::selected_slot(state)
            .and_then(|slot| self.layout_scene.active_page()?.find(&slot.base.id))
            .map(|node| node.bounds)?;
        browser_canvas::fit(self.editor_state_mut(), bounds, w, h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_click_browser_descendant_with_sidebar_open_targets_its_own_guest() {
        const W: f32 = 1440.0;
        const H: f32 = 900.0;
        let mut host = WidgetHost::new();
        let doc = jian_ops_schema::load_str(include_str!(
            "../../../../docs/testing/fixtures/browser-with-fallback.op"
        ))
        .unwrap()
        .value;
        *host.editor_state_mut() = op_editor_core::EditorState::from_document(doc);
        host.mark_editor_state_dirty();
        let state = host.editor_state_mut();
        state.editor_ui.home.hide();
        state.editor_ui.sidebar_open = false;
        browser_layer::set_sidebar_capability(state, true, true);
        browser_layer::set_inline_capability(state, true);
        state
            .editor_ui
            .editor_navigation
            .browser_presentation
            .available = true;
        state.set_single_selection(NodeId::new("other"));
        let document = state.doc.clone();
        let camera = state.viewport;
        host.refresh_layout_scene();
        let title = host
            .layout_scene
            .active_page()
            .unwrap()
            .find("guest-title")
            .unwrap()
            .bounds;
        let doc_point = title.origin + title.size * 0.5;
        assert_eq!(
            host.layout_scene
                .node_path_at_doc_point(doc_point, camera.zoom)
                .unwrap()
                .last()
                .map(String::as_str),
            Some("guest-title"),
        );
        let (cx, cy, _, _) = host.canvas_region(W, H);
        let x = cx + camera.pan_x + doc_point.x * camera.zoom;
        let y = cy + camera.pan_y + doc_point.y * camera.zoom;
        // Repeat on the already-selected Browser as after Escape. Opening on either
        // first release would deliver the second down to the live page.
        for start in [1_000, 2_000] {
            host.set_now_ms(start);
            host.apply_press(x, y, W, H);
            host.apply_release_with_viewport(W, H);
            assert_eq!(host.editor_state().selection.anchor, NodeId::new("browser"));
            assert!(browser_layer::take_presentation_request(host.editor_state_mut()).is_none());
            assert!(
                browser_layer::take_inline_preview_activation(host.editor_state_mut()).is_none()
            );
            host.set_now_ms(start + 140);
            host.apply_press(x, y, W, H);
            assert!(browser_layer::take_presentation_request(host.editor_state_mut()).is_none());
            assert!(
                browser_layer::take_inline_preview_activation(host.editor_state_mut()).is_none()
            );
            host.apply_release_with_viewport(W, H);
            assert!(
                browser_layer::take_inline_preview_activation(host.editor_state_mut()).is_none()
            );
            let present =
                browser_layer::take_presentation_request(host.editor_state_mut()).unwrap();
            assert_eq!(present.url(), "https://example.org/desk");
        }
        assert_eq!(host.editor_state().selection.anchor, NodeId::new("browser"));
        assert_eq!(host.editor_state().doc, document);
        assert_eq!(host.editor_state().viewport, camera);
    }

    #[test]
    fn browser_geometry_keeps_unclipped_origin_and_clips_pointer_plane() {
        let rect = browser_canvas::project(
            Rect::xywh(70.0, 36.0, 500.0, 400.0),
            Point2D::new(130.0, 55.0),
            1.5,
        );
        assert_eq!(rect, Rect::xywh(235.0, 109.0, 750.0, 600.0));
        let clip =
            browser_canvas::intersection(rect, Rect::xywh(420.0, 160.0, 500.0, 480.0)).unwrap();
        assert_eq!(clip, Rect::xywh(420.0, 160.0, 500.0, 480.0));
        assert!(browser_canvas::intersection(rect, Rect::xywh(1000.0, 0.0, 24.0, 24.0)).is_none());
    }
}
