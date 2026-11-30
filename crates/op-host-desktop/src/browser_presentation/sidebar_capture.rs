//! Land one explicit capture in the exact editor page that requested it.
//! WebKit returns data on the main thread; conversion does not block drawing.

use std::sync::mpsc::{self, Receiver, TryRecvError};

use base64::Engine as _;
use jian_ops_schema::node::PenNode;
use op_editor_core::{CollabConnectionPhase, EditorState, NodeId, PenNodeExt, Point2D};

use super::{
    macos::{CaptureData, CaptureError},
    CaptureKind, DesktopApp,
};
use crate::{DesktopEvent, PaintedPageIdentity};

pub(super) struct CaptureJob {
    id: u64,
    epoch: u64,
    page: PaintedPageIdentity,
    receive: Receiver<Result<Converted, CaptureError>>,
}

struct Converted {
    nodes: Vec<PenNode>,
    status: &'static str,
}

impl DesktopApp {
    pub(super) fn begin_browser_capture(&mut self, id: u64, kind: CaptureKind) {
        let page = self.active_page_paint_identity();
        let writable = writable(self.host.editor_state());
        let (Some(proxy), Some((_, browser))) = (
            self.mcp_wake_proxy.as_ref(),
            self.browser_presentation.sidebar.session.as_ref(),
        ) else {
            return;
        };
        if !writable {
            browser
                .native
                .status("Open a writable local design to add a capture.");
            return;
        }
        if self
            .browser_presentation
            .sidebar
            .capture
            .as_ref()
            .is_some_and(|job| {
                job.id == id && job.page == page && browser.native.capture_current(job.epoch)
            })
        {
            return;
        }
        let proxy = proxy.clone();
        let (send, receive) = mpsc::channel();
        let epoch = browser.native.capture(kind, move |result| {
            let work_send = send.clone();
            let work_proxy = proxy.clone();
            let work = std::thread::Builder::new()
                .name("op-browser-capture".into())
                .spawn(move || {
                    let converted = result.and_then(convert_capture);
                    let _ = work_send.send(converted);
                    let _ = work_proxy.send_event(DesktopEvent::BrowserCaptureReady);
                });
            if work.is_err() {
                let _ = send.send(Err(CaptureError::NoLayers));
                let _ = proxy.send_event(DesktopEvent::BrowserCaptureReady);
            }
        });
        if let Some(epoch) = epoch {
            self.browser_presentation.sidebar.capture = Some(CaptureJob {
                id,
                epoch,
                page,
                receive,
            });
        }
    }

    pub(crate) fn finish_browser_capture(&mut self) {
        let Some(job) = self.browser_presentation.sidebar.capture.take() else {
            return;
        };
        let Some((id, browser)) = self.browser_presentation.sidebar.session.as_ref() else {
            return;
        };
        if *id != job.id || !browser.native.capture_current(job.epoch) {
            return;
        }
        if job.page != self.active_page_paint_identity() || !writable(self.host.editor_state()) {
            browser
                .native
                .status("Capture not added because the active design changed.");
            return;
        }
        let result = match job.receive.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Disconnected) => Err(CaptureError::NoLayers),
            Err(TryRecvError::Empty) => {
                self.browser_presentation.sidebar.capture = Some(job);
                return;
            }
        };
        let status = match result {
            Ok(mut converted) => {
                let center = self.browser_capture_center();
                let inserted = insert(self.host.editor_state_mut(), &mut converted, center);
                if inserted {
                    self.host.mark_editor_state_dirty();
                    self.request_redraw(true);
                    converted.status.to_owned()
                } else {
                    CaptureError::NoLayers.to_string()
                }
            }
            Err(error) => error.to_string(),
        };
        if let Some((_, browser)) = self.browser_presentation.sidebar.session.as_ref() {
            browser.native.status(&status);
        }
    }

    fn browser_capture_center(&self) -> (f64, f64) {
        let (w, h) = (self.viewport_width, self.viewport_height);
        for fraction in [0.5, 0.4, 0.6, 0.35, 0.65, 0.25, 0.75] {
            if let Some(point) = self.host.canvas_doc_point(w * fraction, h * 0.5, w, h) {
                return point;
            }
        }
        let doc = self
            .host
            .editor_state()
            .viewport
            .to_document(Point2D::new(w * 0.5, h * 0.5));
        (f64::from(doc.x), f64::from(doc.y))
    }
}

fn writable(state: &EditorState) -> bool {
    !state.read_only_canvas()
        && state.editor_ui.professional_canvas_visible()
        && state.editor_ui.collab.phase == CollabConnectionPhase::Idle
}

fn convert_capture(data: CaptureData) -> Result<Converted, CaptureError> {
    match data {
        CaptureData::Editable(json) => {
            let imported = op_html::import_snapshot(&json, &op_html::HtmlImportOptions::default());
            if imported.nodes.is_empty() {
                return Err(CaptureError::NoLayers);
            }
            let status = if imported.warnings.is_empty() {
                "Editable layers added to the canvas."
            } else {
                "Editable layers added. Some web content could not be reproduced."
            };
            Ok(Converted {
                nodes: imported.nodes,
                status,
            })
        }
        CaptureData::Png {
            bytes,
            width,
            height,
            name,
        } => {
            let src = format!(
                "data:image/png;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(bytes)
            );
            let node = serde_json::from_value(serde_json::json!({
                "type": "image",
                "id": "browser-capture",
                "name": name,
                "width": width,
                "height": height,
                "src": src
            }))
            .map_err(|_| CaptureError::NoLayers)?;
            Ok(Converted {
                nodes: vec![node],
                status: "Screenshot added to the canvas.",
            })
        }
    }
}

fn insert(state: &mut EditorState, converted: &mut Converted, (x, y): (f64, f64)) -> bool {
    let before = state.snapshot_for_history();
    for node in &mut converted.nodes {
        let base = node.base_mut();
        // Anchor the upper corner near the unobscured viewport, including
        // long full-page imports whose geometric center may be far off-screen.
        base.x = Some(base.x.unwrap_or_default() + x - 80.0);
        base.y = Some(base.y.unwrap_or_default() + y - 80.0);
    }
    if state
        .insert_subtree_preserving_roots(std::mem::take(&mut converted.nodes), &NodeId::NONE)
        .is_none()
    {
        return false;
    }
    state.history_push_past(before);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn importer_adds_editable_layers_without_disturbing_design_state() {
        let mut state = EditorState::starter();
        let original = state.doc.clone();
        let viewport = state.viewport;
        let anchor = NodeId::new(&state.active_children()[0].base().id);
        state.set_single_selection(anchor.clone());
        let count = state.active_children().len();
        let json = r#"{"version":1,"title":"Test","root":{"kind":"element","tag":"div","rect":{"x":0,"y":0,"w":80,"h":32},"children":[]}}"#;
        assert!(convert_capture(CaptureData::Editable("not a snapshot".into())).is_err());
        let mut capture = convert_capture(CaptureData::Editable(json.into())).unwrap();
        assert!(insert(&mut state, &mut capture, (100.0, 200.0)));
        assert_eq!(state.active_children().len(), count + 1);
        assert_eq!(state.selection.anchor, anchor);
        assert_eq!(state.viewport, viewport);
        assert!(state.undo());
        assert_eq!(state.doc, original);
    }
}
