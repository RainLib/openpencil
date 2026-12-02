//! Land one explicit capture in the exact editor page that requested it.
//! WebKit returns data on the main thread; conversion does not block drawing.

use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use base64::Engine as _;
use jian_ops_schema::node::PenNode;
use op_editor_core::{
    own_bounds, CollabConnectionPhase, DocRect, EditorState, LeftPanelTab, NodeId, PenNodeExt,
    Point2D, Viewport,
};
use op_editor_ui::{
    layout_scene::{LayoutScene, SceneNode},
    widgets::{editor_workspace, host_canvas_geometry, missing_fonts_notice, TOOLBAR_WIDTH},
    Rect,
};

use super::{
    macos::{CaptureData, CaptureError, CaptureFonts},
    ActiveBrowser, BrowserAction, CaptureKind, DesktopApp, Mode,
};
use crate::{DesktopEvent, PaintedPageIdentity};

pub(super) struct CaptureJob {
    id: u64,
    mode: Mode,
    epoch: u64,
    page: PaintedPageIdentity,
    phase: CapturePhase,
    progress: CaptureProgress,
}

type CaptureResult<T> = Result<T, CaptureError>;

enum CapturePhase {
    Snapshot(Receiver<CaptureResult<CaptureData>>),
    Conversion(Receiver<CaptureResult<Converted>>),
    Placement(Option<CaptureResult<Converted>>),
}

// Fast captures can finish before AppKit draws a single loading frame.
// This only gives genuine capture phases time to paint and has no effect on
// the page or on work that already takes longer.
const MIN_PROGRESS_PHASE: Duration = Duration::from_millis(150);

#[derive(Default)]
struct CaptureProgress {
    until: Option<Instant>,
    wake_pending: bool,
}

impl CaptureProgress {
    fn start(&mut self, now: Instant) {
        self.until = Some(now + MIN_PROGRESS_PHASE);
        self.wake_pending = false;
    }

    fn waiting(&mut self, now: Instant, wake: impl FnOnce(Duration) -> bool) -> bool {
        let Some(remaining) = self
            .until
            .and_then(|until| until.checked_duration_since(now))
        else {
            return false;
        };
        if remaining.is_zero() {
            return false;
        }
        if !self.wake_pending {
            self.wake_pending = wake(remaining);
        }
        self.wake_pending
    }
}

impl CaptureJob {
    fn matches(&self, id: u64, is_current: impl FnOnce(u64) -> bool) -> bool {
        self.id == id && is_current(self.epoch)
    }
}

enum Converted {
    Editable {
        frame: PenNode,
        incomplete: bool,
        svg_rasterized: bool,
        fonts: CaptureFonts,
    },
    Screenshot(PenNode),
}

impl DesktopApp {
    pub(super) fn cancel_inline_capture(&mut self, id: u64) {
        self.browser_presentation
            .sidebar
            .capture
            .take_if(|job| job.id == id && job.mode == Mode::Canvas);
    }

    fn capture_session(&self, id: u64, mode: Mode) -> Option<&ActiveBrowser> {
        let (current, browser) = match mode {
            Mode::Canvas => self
                .browser_presentation
                .inline
                .as_ref()
                .filter(|(_, browser)| browser.native.canvas_live()),
            Mode::Sidebar => self.browser_presentation.sidebar.session.as_ref(),
            Mode::Present => None,
        }?;
        (*current == id).then_some(browser)
    }

    pub(super) fn begin_browser_capture(&mut self, id: u64, mode: Mode, kind: CaptureKind) {
        let page = self.active_page_paint_identity();
        let writable = writable(self.host.editor_state())
            && (kind != CaptureKind::Editable || !self.host.has_linked_pen_projection());
        let (Some(proxy), Some(browser)) =
            (self.mcp_wake_proxy.as_ref(), self.capture_session(id, mode))
        else {
            return;
        };
        if self
            .browser_presentation
            .sidebar
            .capture
            .as_ref()
            .is_some_and(|job| {
                job.mode == mode && job.matches(id, |epoch| browser.native.capture_current(epoch))
            })
        {
            return;
        }
        if !writable {
            browser
                .native
                .status("Open a writable local design to add a capture.");
            return;
        }
        let proxy = proxy.clone();
        let (send, receive) = mpsc::channel();
        let epoch = browser.native.capture(kind, move |result| {
            if send.send(result).is_ok() {
                let _ = proxy.send_event(DesktopEvent::BrowserCaptureReady);
            }
        });
        if let Some(epoch) = epoch {
            browser.native.status(if kind == CaptureKind::Editable {
                "Capturing page structure…"
            } else {
                "Capturing screenshot…"
            });
            browser.native.set_capture_busy(true);
            let mut progress = CaptureProgress::default();
            if kind == CaptureKind::Editable {
                progress.start(Instant::now());
            }
            self.browser_presentation.sidebar.capture = Some(CaptureJob {
                id,
                mode,
                epoch,
                page,
                phase: CapturePhase::Snapshot(receive),
                progress,
            });
        }
    }

    pub(crate) fn finish_browser_capture(&mut self) {
        let Some(mut job) = self.browser_presentation.sidebar.capture.take() else {
            return;
        };
        let Some(browser) = self.capture_session(job.id, job.mode) else {
            return;
        };
        // The native page resets its busy state on navigation or unmount.
        // An old job must never clear a newer page's status.
        if !job.matches(job.id, |epoch| browser.native.capture_current(epoch)) {
            return;
        }
        if job.page != self.active_page_paint_identity() || !writable(self.host.editor_state()) {
            browser.native.set_capture_busy(false);
            browser
                .native
                .status("Capture not added because the active design changed.");
            return;
        }
        if job.progress.waiting(Instant::now(), |remaining| {
            self.mcp_wake_proxy.clone().is_some_and(|proxy| {
                std::thread::Builder::new()
                    .name("op-browser-progress".into())
                    .spawn(move || {
                        std::thread::sleep(remaining);
                        let _ = proxy.send_event(DesktopEvent::BrowserCaptureReady);
                    })
                    .is_ok()
            })
        }) {
            self.browser_presentation.sidebar.capture = Some(job);
            return;
        }
        let result = match &mut job.phase {
            CapturePhase::Snapshot(receive) => match poll(receive, CaptureError::WebKit) {
                Some(Ok(data)) => {
                    let editable = matches!(&data, CaptureData::Editable { .. });
                    if editable {
                        browser.native.status("Converting editable layers…");
                    }
                    // Publish the native phase on the main thread before the
                    // background conversion can report completion.
                    match self.start_capture_conversion(data) {
                        Ok(phase) => {
                            job.phase = phase;
                            if editable {
                                job.progress.start(Instant::now());
                            }
                            self.browser_presentation.sidebar.capture = Some(job);
                            return;
                        }
                        Err(error) => Some(Err(error)),
                    }
                }
                Some(Err(error)) => Some(Err(error)),
                None => None,
            },
            CapturePhase::Conversion(receive) => {
                let converted = poll(receive, CaptureError::NoLayers);
                if matches!(&converted, Some(Ok(Converted::Editable { .. }))) {
                    browser.native.status("Placing the design on your canvas…");
                    job.phase = CapturePhase::Placement(converted);
                    // Re-enter on the event loop now so the same wake rule
                    // applies even when conversion is already finished.
                    job.progress.start(Instant::now());
                    self.browser_presentation.sidebar.capture = Some(job);
                    if let Some(proxy) = &self.mcp_wake_proxy {
                        let _ = proxy.send_event(DesktopEvent::BrowserCaptureReady);
                    }
                    return;
                }
                converted
            }
            CapturePhase::Placement(result) => result.take(),
        };
        let Some(result) = result else {
            self.browser_presentation.sidebar.capture = Some(job);
            return;
        };
        let status = match result {
            Ok(Converted::Editable {
                mut frame,
                incomplete,
                svg_rasterized,
                fonts,
            }) if !self.host.has_linked_pen_projection() => {
                let (state, scene) = self.host.editor_state_mut_and_layout_scene();
                let mut assets = state.browser_fonts.clone();
                let fonts = fonts.stage(&mut frame, &mut assets);
                if let Some(bounds) = insert_editable(state, scene, frame) {
                    state.browser_fonts = assets;
                    self.reveal_browser_import(job.id, bounds);
                    self.host.mark_editor_state_dirty();
                    self.request_redraw(true);
                    let status = match (incomplete, fonts.incomplete, fonts.staged != 0) {
                        (true, true, _) => "Layers added. Some content and fonts were unavailable.",
                        (_, true, _) => "Editable layers added. Some web fonts were unavailable.",
                        (true, false, _) => {
                            "Editable layers added. Some web content could not be reproduced."
                        }
                        (_, _, true) => {
                            "Editable layers added. Save this .op file to keep its web fonts."
                        }
                        _ => "Editable layers added to the canvas.",
                    };
                    if svg_rasterized {
                        format!("{status} Some SVG artwork was added as images.")
                    } else {
                        status.into()
                    }
                } else {
                    CaptureError::NoLayers.to_string()
                }
            }
            Ok(Converted::Editable { .. }) => {
                "Open a writable local .op design to add editable layers.".into()
            }
            Ok(Converted::Screenshot(node)) => {
                let center = self.browser_capture_center();
                let at = (center.0 - 80.0, center.1 - 80.0);
                if insert(self.host.editor_state_mut(), node, at).is_some() {
                    self.host.mark_editor_state_dirty();
                    self.request_redraw(true);
                    "Screenshot added to the canvas.".into()
                } else {
                    CaptureError::NoLayers.to_string()
                }
            }
            Err(error) => error.to_string(),
        };
        if let Some(browser) = self.capture_session(job.id, job.mode) {
            browser.native.set_capture_busy(false);
            browser.native.status(&status);
        }
    }

    fn start_capture_conversion(&self, data: CaptureData) -> CaptureResult<CapturePhase> {
        let proxy = self.mcp_wake_proxy.clone().ok_or(CaptureError::NoLayers)?;
        let (send, receive) = mpsc::channel();
        std::thread::Builder::new()
            .name("op-browser-capture".into())
            .spawn(move || {
                if send.send(convert_capture(data)).is_ok() {
                    let _ = proxy.send_event(DesktopEvent::BrowserCaptureReady);
                }
            })
            .map_err(|_| CaptureError::NoLayers)?;
        Ok(CapturePhase::Conversion(receive))
    }

    fn reveal_browser_import(&mut self, id: u64, bounds: DocRect) {
        if self
            .browser_sidebar_partition()
            .is_some_and(|split| split.expanded)
        {
            // Use the same transition as the Browser control. Keep the live
            // page docked, but stop covering the editor before framing it.
            self.browser_ui_event(id, Mode::Sidebar, BrowserAction::ToggleExpanded);
        }
        self.update_browser_viewport();
        reveal_frame(
            self.host.editor_state_mut(),
            bounds,
            self.viewport_width,
            self.viewport_height,
        );
        // Import selects a design object. End any native address-field edit
        // so keyboard actions such as Undo apply to the selected artwork.
        if let Some((_, browser)) = self.browser_presentation.sidebar.session.as_ref() {
            browser.native.focus_design();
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

fn poll<T>(
    receive: &Receiver<CaptureResult<T>>,
    canceled: CaptureError,
) -> Option<CaptureResult<T>> {
    match receive.try_recv() {
        Ok(result) => Some(result),
        Err(TryRecvError::Disconnected) => Some(Err(canceled)),
        Err(TryRecvError::Empty) => None,
    }
}

fn writable(state: &EditorState) -> bool {
    !state.read_only_canvas()
        && state.editor_ui.professional_canvas_visible()
        && state.editor_ui.collab.phase == CollabConnectionPhase::Idle
}

fn convert_capture(data: CaptureData) -> Result<Converted, CaptureError> {
    match data {
        CaptureData::Editable { snapshot, fonts } => {
            let imported =
                op_html::import_snapshot(&snapshot, &op_html::HtmlImportOptions::default());
            let Some(frame @ PenNode::Frame(_)) = imported.nodes.into_iter().next() else {
                return Err(CaptureError::NoLayers);
            };
            let svg_rasterized = imported
                .diagnostics
                .contains(&op_html::ImportWarning::SnapshotSvgRasterized);
            if frame.children().is_some_and(|children| children.is_empty())
                && imported
                    .diagnostics
                    .contains(&op_html::ImportWarning::SnapshotSvgUnavailable)
            {
                return Err(CaptureError::NoLayers);
            }
            Ok(Converted::Editable {
                frame,
                incomplete: imported
                    .diagnostics
                    .iter()
                    .any(|warning| *warning != op_html::ImportWarning::SnapshotSvgRasterized),
                svg_rasterized,
                fonts: CaptureFonts::decode(&fonts),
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
            Ok(Converted::Screenshot(node))
        }
    }
}

fn insert(state: &mut EditorState, mut node: PenNode, (x, y): (f64, f64)) -> Option<NodeId> {
    let before = state.snapshot_for_history();
    node.base_mut().x = Some(x);
    node.base_mut().y = Some(y);
    let id = state
        .insert_subtree_preserving_roots(vec![node], &NodeId::NONE)?
        .pop()?;
    state.history_push_past(before);
    Some(NodeId::new(id))
}

const BOARD_GAP: f64 = 96.0;

fn as_doc_rect(rect: Rect) -> DocRect {
    DocRect {
        x: f64::from(rect.origin.x),
        y: f64::from(rect.origin.y),
        w: f64::from(rect.size.x),
        h: f64::from(rect.size.y),
    }
}

fn occupied_bounds(node: &SceneNode) -> DocRect {
    // Keep even a transparent board's authored footprint. Painted bounds also
    // include rotated art and descendants that overflow their parent frame.
    let footprint = as_doc_rect(node.aggregate_bounds());
    op_editor_core::geometry::union_of(
        std::iter::once(footprint)
            .chain(op_host_services::export::node_bounds(node).map(as_doc_rect)),
    )
}

fn capture_origin(scene: &LayoutScene, anchor: &NodeId, incoming: DocRect) -> (f64, f64) {
    let Some(page) = scene.active_page() else {
        return (0.0, 0.0);
    };
    let mut occupied: Vec<_> = page
        .children
        .iter()
        .map(|node| (node, occupied_bounds(node)))
        .filter(|(_, bounds)| !bounds.is_empty())
        .collect();
    let Some((_, anchor)) = occupied
        .iter()
        .find(|(node, _)| node.find(anchor.as_str()).is_some())
        .or_else(|| occupied.first())
    else {
        return (0.0, 0.0);
    };
    let y = anchor.y;
    let mut x = anchor.x + anchor.w + BOARD_GAP;
    occupied.sort_unstable_by(|(_, a), (_, b)| a.x.total_cmp(&b.x));
    for (_, other) in occupied {
        // Prefer the nearest gap beside the active board, not the far end of
        // the page. Check the full incoming height, not just its visible fold.
        if y + incoming.h + BOARD_GAP <= other.y || other.y + other.h + BOARD_GAP <= y {
            continue;
        }
        if x + incoming.w + BOARD_GAP <= other.x {
            break;
        }
        x = x.max(other.x + other.w + BOARD_GAP);
    }
    (x, y)
}

fn insert_editable(
    state: &mut EditorState,
    scene: &LayoutScene,
    frame: PenNode,
) -> Option<DocRect> {
    let at = capture_origin(scene, &state.selection.anchor, own_bounds(&frame));
    let id = insert(state, frame, at)?;
    // New imports go at the top of Layers. Merely scrolling to the last
    // root would put its row at the bottom with all its children offscreen.
    state.active_children_mut().rotate_right(1);
    let mut collapsed = std::mem::take(&mut state.editor_ui.collapsed_layers);
    if !collapsed.is_empty() {
        // The document allocator can reuse an id left behind by a deletion.
        // Open the imported subtree without altering other layer disclosures.
        let mut pending = vec![&state.active_children()[0]];
        while let Some(node) = pending.pop() {
            collapsed.remove(&NodeId::new(node.id_str()));
            if let Some(children) = node.children() {
                pending.extend(children);
            }
        }
    }
    state.editor_ui.collapsed_layers = collapsed;
    state.editor_ui.sidebar_open = true;
    let now = state.editor_ui.editor_chrome_motion.sampled_at();
    op_editor_ui::widgets::slides_panel_flow::select_tab_at(state, LeftPanelTab::Layers, now);
    state.editor_ui.layer_layers_scroll = Default::default();
    state.set_single_selection(id);
    Some(own_bounds(&state.active_children()[0]))
}

fn reveal_frame(state: &mut EditorState, bounds: DocRect, width: f32, height: f32) {
    let mut canvas = missing_fonts_notice::fit_canvas_rect(state, width, height);
    if state.editor_ui.sidebar_open && editor_workspace::sidebar_fraction(state) < 1.0 {
        // Reserve the final rail edge even while it's sliding in. The camera
        // must still show the board when the disclosure animation settles.
        let rail = editor_workspace::EditorWorkspaceLayout::new(state, width, height).sidebar;
        let inset = (rail.size.x + editor_workspace::INSET - canvas.origin.x).max(0.0);
        canvas.origin.x += inset;
        canvas.size.x -= inset;
    }
    if host_canvas_geometry::toolbar_fits(canvas.size.x) {
        let gutter = host_canvas_geometry::TOOLBAR_INSET_X + TOOLBAR_WIDTH;
        canvas.origin.x += gutter;
        canvas.size.x -= gutter;
    }
    if canvas.size.x <= 0.0 || canvas.size.y <= 0.0 {
        return;
    }
    let padding = 32.0_f32.min(canvas.size.min_element() / 6.0);
    let board_size = Point2D::new(bounds.w as f32, bounds.h as f32);
    // Fit to width at most 1:1. Fit-all on a long page makes the first
    // viewport of editable content unreadable, so keep its top on screen.
    let zoom = state
        .canvas_zoom_range()
        .clamp(((canvas.size.x - 2.0 * padding) / board_size.x.max(1.0)).min(1.0));
    let inset = ((canvas.size - board_size * zoom) / 2.0).max(Point2D::splat(padding));
    let (cx, cy) = host_canvas_geometry::canvas_origin(state);
    let pan = canvas.origin + inset
        - Point2D::new(cx, cy)
        - Point2D::new(bounds.x as f32, bounds.y as f32) * zoom;
    state.editor_ui.slide_camera = None;
    state.viewport = Viewport {
        pan_x: pan.x,
        pan_y: pan.y,
        zoom,
    };
}

#[cfg(test)]
#[path = "sidebar_capture_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "sidebar_capture_portability_tests.rs"]
mod portability_tests;
