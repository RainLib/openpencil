//! Browser layers use a versioned role on a canonical Rectangle so unsupported
//! renderers still have static geometry to paint. Keep reading R9's older text
//! marker without promoting ordinary rectangles to Browser layers.

use crate::viewport::ZoomRange;
use crate::{
    CollabConnectionPhase, DocumentIdAllocator, EditorState, EmbedHost, IdAllocator, NodeId,
    PenNodeExt, Point2D, Rect, Tool, Viewport,
};
use jian_ops_schema::node::{
    base::{BoolOrExpression, NumberOrExpression},
    container::{CornerRadius, LayoutMode},
    frame::RectangleNode,
    PenNode,
};
use jian_ops_schema::sizing::SizingBehavior;

mod authoring;
mod inline_preview;
pub use authoring::{creation_bounds, draft, BrowserDraft, BrowserField};
pub use inline_preview::{
    arm_canvas_body_press, can_preview_inline, cancel_canvas_body_press,
    canvas_body_click_deadline, canvas_pointer, clear_canvas_body_press,
    hand_off_canvas_body_click, inline_active, inline_capable, release_canvas_body_press,
    request_inline_for_canvas_hit, request_inline_preview, same_canvas_body_point,
    set_canvas_pointer, set_inline_active, set_inline_capability, settle_canvas_body_click,
    take_inline_preview_activation, take_inline_preview_request, InlineActivation,
};
#[cfg(test)]
#[path = "browser_layer/authoring_tests.rs"]
mod authoring_tests;

const ROLE: &str = "openpencil:live-browser:v1";
pub const BROWSER_LAYER_ROLE: &str = "openpencil:browser-layer:v1";
const MAX_URL_BYTES: usize = 2048;
const MIN_SIZE: f64 = 80.0;
const MAX_SIZE: f64 = 8192.0;

/// Fit a live Browser's solved document bounds inside the unobscured editor
/// area, at no more than 100%. Scale around the current visual center of the
/// layer and translate only as far as needed on each axis. Camera ownership
/// stays with the host, so this calculation cannot write a document or undo.
pub fn viewport_for_activation(
    layer: Rect,
    canvas_origin: Point2D,
    clear: Rect,
    current: Viewport,
    range: ZoomRange,
) -> Option<Viewport> {
    let pan = Point2D::new(current.pan_x, current.pan_y);
    if ![
        layer.origin,
        layer.size,
        canvas_origin,
        clear.origin,
        clear.size,
        pan,
    ]
    .into_iter()
    .all(Point2D::is_finite)
        || layer.size.min_element() <= 0.0
        || clear.size.min_element() <= 0.0
        || !current.zoom.is_finite()
        || current.zoom <= 0.0
    {
        return None;
    }
    let fit = (clear.size / layer.size).min_element().min(1.0);
    let zoom = range.clamp(fit);
    if zoom > fit {
        return None;
    }
    let screen = canvas_origin + pan + layer.origin * current.zoom;
    let size = layer.size * zoom;
    let end = clear.origin + (clear.size - size).max(Point2D::ZERO);
    if !screen.is_finite() || !end.is_finite() {
        return None;
    }
    if zoom == current.zoom && screen.cmpge(clear.origin).all() && screen.cmple(end).all() {
        return Some(current);
    }
    let anchored = screen + layer.size * ((current.zoom - zoom) * 0.5);
    let target = anchored.clamp(clear.origin, end) - canvas_origin - layer.origin * zoom;
    target.is_finite().then_some(Viewport {
        pan_x: target.x,
        pan_y: target.y,
        zoom,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrowserSource(url::Url);

impl BrowserSource {
    /// The address deliberately does not include URL credentials, queries,
    /// or fragments. Navigations inside the iframe are never authoring data.
    pub fn parse(input: &str) -> Option<Self> {
        let input = input.trim();
        if input.len() > MAX_URL_BYTES || input.chars().any(char::is_control) {
            return None;
        }
        let parsed = url::Url::parse(input).ok()?;
        (matches!(parsed.scheme(), "http" | "https")
            && parsed.has_host()
            && parsed.username().is_empty()
            && parsed.password().is_none()
            && parsed.query().is_none()
            && parsed.fragment().is_none()
            && parsed.as_str().len() <= MAX_URL_BYTES)
            .then_some(Self(parsed))
    }

    pub fn url(&self) -> &str {
        self.0.as_str()
    }

    pub fn origin(&self) -> url::Origin {
        self.0.origin()
    }
}

fn marker(node: &PenNode) -> bool {
    matches!(node, PenNode::Text(text) if text.base.role.as_deref() == Some(ROLE))
}

pub fn has_source(rect: &RectangleNode) -> bool {
    if is_authored(rect) {
        return properties(rect)
            .and_then(|props| props.url)
            .is_some_and(|url| !url.trim().is_empty());
    }
    legacy_marker(rect).is_some()
}

pub fn source(rect: &RectangleNode) -> Option<BrowserSource> {
    BrowserSource::parse(properties(rect)?.url.as_deref()?)
}

fn legacy_marker(rect: &RectangleNode) -> Option<&PenNode> {
    rect.children.as_deref()?.iter().find(|n| marker(n))
}

pub fn is_authored(rect: &RectangleNode) -> bool {
    rect.base.role.as_deref() == Some(BROWSER_LAYER_ROLE)
}

#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserProperties {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_id: Option<String>,
    /// Canvas size before a fixed device was selected.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub responsive_size: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zoom: Option<f64>,
    // pen.dev can persist initial scroll. Opaque Web frames cannot restore
    // it, but it must survive an import/save and edits of the other fields.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scroll_x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scroll_y: Option<f64>,
    /// Native mixed per-corner expressions have no canonical Rectangle equivalent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pen_corner_radius: Option<String>,
}

impl BrowserProperties {
    pub fn to_explain(&self) -> String {
        // The struct only contains JSON primitive fields.
        serde_json::to_string(self).expect("Browser properties serialize")
    }

    pub fn device(&self) -> Option<BrowserDevice> {
        let id = self.device_id.as_deref()?;
        BrowserDevice::PRESETS.iter().copied().find(|d| d.id == id)
    }

    pub fn page_zoom(&self) -> f64 {
        let (min, max) = self.zoom_range();
        self.zoom.unwrap_or(1.0).clamp(min, max)
    }

    pub fn zoom_range(&self) -> (f64, f64) {
        (if self.device().is_some() { 0.10 } else { 0.25 }, 1.50)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct BrowserDevice {
    pub id: &'static str,
    pub name: &'static str,
    pub width: u16,
    pub height: u16,
}

impl BrowserDevice {
    // These are viewport presets, not UA, DPR or touch emulation. Unknown Pen
    // preset IDs keep their exact spelling and show as unsupported.
    pub const PRESETS: [Self; 2] = [
        Self {
            id: "phone",
            name: "Phone",
            width: 390,
            height: 844,
        },
        Self {
            id: "tablet-landscape",
            name: "Tablet landscape",
            width: 1180,
            height: 820,
        },
    ];
}

pub fn properties(rect: &RectangleNode) -> Option<BrowserProperties> {
    if is_authored(rect) {
        return Some(
            rect.base
                .explain
                .as_deref()
                .and_then(|raw| serde_json::from_str(raw).ok())
                .unwrap_or_default(),
        );
    }
    Some(BrowserProperties {
        url: legacy_marker(rect)?.base().explain.clone(),
        ..BrowserProperties::default()
    })
}

/// Shell-local Browser UI. Neither capabilities nor one-shot requests/drafts
/// are part of the authored layer, history, or in-page browsing data.
#[derive(Debug, Clone, Default)]
pub struct BrowserPresentation {
    pub available: bool,
    pending: Option<BrowserTarget>,
    inline_available: bool,
    inline_active: bool,
    inline_pending: Option<(BrowserTarget, bool)>,
    inline_body_press: Option<(Point2D, u64, BrowserTarget)>,
    inline_body_tap: Option<(Point2D, u64, BrowserTarget)>,
    canvas_pointer: Option<Point2D>,
    pub sidebar_available: bool,
    pub sidebar_open: bool,
    pub native_pen_save: bool,
    sidebar_pending: Option<SidebarTarget>,
    pub(super) denied_authoring_origins: Vec<url::Origin>,
    pub(super) draft: Option<BrowserDraft>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum BrowserSidebarRequest {
    Toggle,
    Show(BrowserSource),
}

#[derive(Debug, Clone)]
enum SidebarTarget {
    Toggle,
    Show(BrowserTarget),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct BrowserTarget {
    generation: u64,
    revision: u64,
    page: usize,
    node: String,
    source: BrowserSource,
}

impl BrowserPresentation {
    /// Whole-state installs may reuse generation numbers and node ids.
    pub fn clear_request(&mut self) {
        self.pending = None;
        self.inline_active = false;
        self.inline_pending = None;
        self.inline_body_press = None;
        self.inline_body_tap = None;
        self.canvas_pointer = None;
        self.sidebar_pending = None;
        self.draft = None;
    }

    /// A layer request does not survive even a temporary selection change.
    pub(crate) fn selection_changed(&mut self) {
        self.pending = None;
        self.inline_active = false;
        self.inline_pending = None;
        self.inline_body_press = None;
        self.inline_body_tap = None;
        self.draft = None;
        if matches!(self.sidebar_pending, Some(SidebarTarget::Show(_))) {
            self.sidebar_pending = None;
        }
    }
}

pub fn design_available(state: &EditorState) -> bool {
    let ui = &state.editor_ui;
    ui.embed == EmbedHost::None
        && ui.collab.phase == CollabConnectionPhase::Idle
        && ui.professional_canvas_visible()
        && !state.read_only_canvas()
}

pub fn interactive_canvas_available(state: &EditorState) -> bool {
    design_available(state) && matches!(state.tool, Tool::Select | Tool::Hand)
}

pub fn authoring_available(state: &EditorState) -> bool {
    design_available(state)
        && !browser_ui(state).native_pen_save
        && !state
            .editor_ui
            .left_assets
            .has_linked_projection(state.document_generation())
}

fn browser_ui(state: &EditorState) -> &BrowserPresentation {
    &state.editor_ui.editor_navigation.browser_presentation
}

fn browser_ui_mut(state: &mut EditorState) -> &mut BrowserPresentation {
    &mut state.editor_ui.editor_navigation.browser_presentation
}

pub fn set_authoring_denied_origins(state: &mut EditorState, origins: &[url::Origin]) {
    let stored = &mut browser_ui_mut(state).denied_authoring_origins;
    if stored.as_slice() != origins {
        *stored = origins.to_owned();
    }
}

pub fn set_sidebar_capability(state: &mut EditorState, available: bool, open: bool) {
    let ui = browser_ui_mut(state);
    ui.sidebar_available = available;
    ui.sidebar_open = available && open;
    if !available {
        ui.sidebar_pending = None;
    }
}

pub fn can_toggle_sidebar(state: &EditorState) -> bool {
    design_available(state) && browser_ui(state).sidebar_available
}

pub fn can_open_selected_in_sidebar(state: &EditorState) -> bool {
    can_toggle_sidebar(state) && selected_target(state).is_some()
}

pub fn request_sidebar_toggle(state: &mut EditorState) {
    if can_toggle_sidebar(state) {
        browser_ui_mut(state).sidebar_pending = Some(SidebarTarget::Toggle);
    }
}

pub fn request_sidebar_for_selected(state: &mut EditorState) {
    let target = can_toggle_sidebar(state)
        .then(|| selected_target(state))
        .flatten();
    browser_ui_mut(state).sidebar_pending = target.map(SidebarTarget::Show);
}

pub fn take_sidebar_request(state: &mut EditorState) -> Option<BrowserSidebarRequest> {
    let request = browser_ui_mut(state).sidebar_pending.take()?;
    if !can_toggle_sidebar(state) || state.editor_ui.editor_navigation.view.is_some() {
        return None;
    }
    match request {
        SidebarTarget::Toggle => Some(BrowserSidebarRequest::Toggle),
        SidebarTarget::Show(target) => target.resolve(state).map(BrowserSidebarRequest::Show),
    }
}

fn selected_target(state: &EditorState) -> Option<BrowserTarget> {
    let rect = selected_browser(state)?;
    let source = source(rect)?;
    (!browser_ui(state)
        .denied_authoring_origins
        .contains(&source.origin()))
    .then(|| BrowserTarget {
        generation: state.document_generation(),
        revision: state.document_revision(),
        page: state.ui.active_page_index,
        node: rect.base.id.clone(),
        source,
    })
}

impl BrowserTarget {
    fn resolve(self, state: &EditorState) -> Option<BrowserSource> {
        if self.generation != state.document_generation()
            || self.revision != state.document_revision()
            || self.page != state.ui.active_page_index
        {
            return None;
        }
        let current = selected_target(state)?;
        (self.node == current.node && self.source == current.source).then_some(current.source)
    }
}

fn presentation_target(state: &EditorState) -> Option<BrowserTarget> {
    (browser_ui(state).available && interactive_canvas_available(state))
        .then(|| selected_target(state))
        .flatten()
}

pub fn can_present_selected(state: &EditorState) -> bool {
    presentation_target(state).is_some()
}

pub fn request_presentation(state: &mut EditorState) {
    let target = presentation_target(state);
    browser_ui_mut(state).pending = target;
}

/// Consume the command only for the same eligible document, page, slot and
/// source. A selection or document replacement cannot retarget the request.
pub fn take_presentation_request(state: &mut EditorState) -> Option<BrowserSource> {
    let request = browser_ui_mut(state).pending.take()?;
    if !browser_ui(state).available
        || !interactive_canvas_available(state)
        || state.editor_ui.editor_navigation.view.is_some()
    {
        return None;
    }
    request.resolve(state)
}

/// Browser inspector/remote surfaces may use an authored layer that cannot be
/// composited inline (for example, a nested or a rotated imported layer).
pub fn selected_browser(state: &EditorState) -> Option<&RectangleNode> {
    if let Some(PenNode::Rectangle(rect)) = state.selected_node() {
        if state.selection_count() == 1
            && state.is_editable(&state.selection.anchor)
            && is_authored(rect)
        {
            return Some(rect);
        }
    }
    selected_slot(state).filter(|rect| legacy_marker(rect).is_some())
}

/// The authoring type occupies a canonical Rectangle for file compatibility.
/// Editor surfaces should present it as Browser rather than as a shape.
pub fn is_browser_node(node: &PenNode) -> bool {
    matches!(node, PenNode::Rectangle(rect) if is_authored(rect) || legacy_marker(rect).is_some())
}

pub fn selected_slot(state: &EditorState) -> Option<&RectangleNode> {
    if state.selection_count() != 1 || !state.is_editable(&state.selection.anchor) {
        return None;
    }
    canvas_slot(state, &state.selection.anchor)
}

/// Only a plain root slot can host a viewport above the editor canvas.
pub fn canvas_slot<'a>(state: &'a EditorState, id: &NodeId) -> Option<&'a RectangleNode> {
    let PenNode::Rectangle(rect) = state
        .active_children()
        .iter()
        .find(|n| n.id_str() == id.as_str())?
    else {
        return None;
    };

    let base = &rect.base;
    let container = &rect.container;
    let numeric_size = |size: &Option<SizingBehavior>| {
        matches!(
            size, Some(SizingBehavior::Number(n)) if (MIN_SIZE..=MAX_SIZE).contains(n)
        )
    };
    let plain = (!matches!(base.visible, Some(false))
        && matches!(base.enabled, None | Some(BoolOrExpression::Bool(true)))
        && matches!(base.opacity, None | Some(NumberOrExpression::Number(1.0)))
        && base.rotation.unwrap_or(0.0) == 0.0
        && base.x.unwrap_or(0.0).is_finite()
        && base.y.unwrap_or(0.0).is_finite()
        && base.flip_x != Some(true)
        && base.flip_y != Some(true)
        && base.mask_type.is_none()
        && base.blend_mode.is_none())
        && matches!(container.layout, None | Some(LayoutMode::None))
        && matches!(
            container.corner_radius,
            None | Some(CornerRadius::Uniform(0.0))
        )
        && container.effects.as_deref().is_none_or(|e| e.is_empty())
        && numeric_size(&container.width)
        && numeric_size(&container.height)
        && (is_authored(rect)
            || match rect.children.as_deref() {
                None | Some([]) => true,
                Some([child]) => marker(child),
                _ => false,
            });
    plain.then_some(rect)
}

fn make_marker(id: NodeId, source: &BrowserSource) -> Option<PenNode> {
    serde_json::from_value(serde_json::json!({
        "type": "text",
        "id": id.as_str(),
        "name": "Browser · static placeholder",
        "role": ROLE,
        "explain": source.url(),
        "content": "Browser layer (static placeholder)",
        "x": 12, "y": 12,
        "fontFamily": "Arial",
        "fontSize": 14,
        "fill": [{"type": "solid", "color": "#164E63"}]
    }))
    .ok()
}

impl EditorState {
    pub(crate) fn browser_selection_changed(&mut self) {
        browser_ui_mut(self).selection_changed();
    }

    /// Attach, update, or remove the canonical placeholder in one undo step.
    /// The host separately decides whether the configured source can be mounted.
    pub fn configure_selected_browser(&mut self, next: Option<&BrowserSource>) -> bool {
        if !authoring_available(self) {
            return false;
        }
        let Some(rect) = selected_slot(self) else {
            return false;
        };
        if is_authored(rect) {
            return self.set_browser_url(next);
        }
        if match next {
            None => !has_source(rect),
            Some(next) => source(rect).as_ref() == Some(next),
        } {
            return true;
        }

        let child = match next {
            Some(next) => {
                let existing = rect.children.as_ref().and_then(|c| c.first());
                let id = match existing {
                    Some(node) => NodeId::new(node.id_str()),
                    None => {
                        let Ok(mut allocator) =
                            DocumentIdAllocator::sequential_for_document(&self.doc)
                        else {
                            return false;
                        };
                        let mut taken = crate::id_allocator::collect_document_ids(&self.doc);
                        let Ok(id) = allocator.allocate(&mut taken) else {
                            return false;
                        };
                        id
                    }
                };
                let Some(marker) = make_marker(id, next) else {
                    return false;
                };
                Some(vec![marker])
            }
            None => None,
        };
        let before = self.snapshot_for_history();
        let id = self.selection.anchor.clone();
        let Some(PenNode::Rectangle(rect)) = self
            .active_children_mut()
            .iter_mut()
            .find(|node| node.id_str() == id.as_str())
        else {
            return false;
        };
        rect.children = child;
        self.history_push_past(before);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str =
        include_str!("../../../docs/testing/fixtures/web-browser-parity/live-browser-slot.op");
    const SOURCE: &str = "http://127.0.0.1:8741/index.html";

    #[test]
    fn browser_activation_keeps_the_visual_center_unless_it_needs_to_pan() {
        let origin = Point2D::new(140.0, 52.0);
        let clear = Rect::xywh(200.0, 70.0, 500.0, 450.0);
        let layer = Rect::xywh(40.0, 32.0, 200.0, 160.0);
        let current = Viewport {
            pan_x: 210.0,
            pan_y: 210.0,
            zoom: 0.5,
        };
        let fit =
            |pose| viewport_for_activation(layer, origin, clear, pose, ZoomRange::PROFESSIONAL);
        let next = fit(current).unwrap();
        assert_eq!(next.zoom, 1.0);
        assert_eq!((next.pan_x, next.pan_y), (140.0, 154.0));
        assert_eq!(fit(next), Some(next));
        let clipped = Viewport {
            pan_x: 5.0,
            pan_y: 154.0,
            ..next
        };
        assert_eq!(
            fit(clipped).unwrap(),
            Viewport {
                pan_x: 20.0,
                ..clipped
            }
        );
    }

    #[test]
    fn browser_activation_fits_the_unobscured_band_even_below_100_percent() {
        let layer = Rect::xywh(-60.0, 20.0, 600.0, 240.0);
        let clear = Rect::xywh(200.0, 80.0, 400.0, 400.0);
        let origin = Point2D::new(150.0, 54.0);
        let pose = Viewport {
            pan_x: -90.0,
            pan_y: 10.0,
            zoom: 0.5,
        };
        let next =
            viewport_for_activation(layer, origin, clear, pose, ZoomRange::PROFESSIONAL).unwrap();
        assert!((next.zoom - 2.0 / 3.0).abs() < 1e-6);
        assert!((next.pan_x - 90.0).abs() < 1e-6);
        assert!((next.pan_y - 12.666667).abs() < 1e-5);
        let invalid = Rect::xywh(0.0, 0.0, f32::NAN, 2.0);
        assert_eq!(
            viewport_for_activation(layer, origin, invalid, pose, ZoomRange::PROFESSIONAL),
            None
        );
    }

    fn selected_fixture() -> EditorState {
        let mut state = EditorState::from_document(serde_json::from_str(FIXTURE).unwrap());
        let id = NodeId::new("browser-slot");
        state.selection.anchor = id.clone();
        state.selection.set = vec![id];
        state
    }

    #[test]
    fn browser_presentation_is_one_shot_and_leaves_the_selected_design_unchanged() {
        let mut state = selected_fixture();
        state.editor_ui.home.visible = false;
        let address = BrowserSource::parse(SOURCE).unwrap();
        assert!(state.configure_selected_browser(Some(&address)));
        assert!(!can_present_selected(&state));
        state
            .editor_ui
            .editor_navigation
            .browser_presentation
            .available = true;
        assert!(can_present_selected(&state));
        let before = state.doc.clone();
        let selection = state.selection.clone();
        let camera = state.viewport;
        let revision = state.document_revision();
        state.editor_ui.editor_navigation.close();
        request_presentation(&mut state);
        assert_eq!(take_presentation_request(&mut state), Some(address));
        assert_eq!(take_presentation_request(&mut state), None);
        assert_eq!(state.doc, before);
        assert_eq!(state.viewport, camera);
        assert_eq!(state.selection, selection);
        assert_eq!(state.document_revision(), revision);
    }

    #[test]
    fn browser_presentation_rechecks_source_generation_and_host_scope() {
        let mut state = selected_fixture();
        state.editor_ui.home.visible = false;
        let initial = BrowserSource::parse(SOURCE).unwrap();
        assert!(state.configure_selected_browser(Some(&initial)));
        state
            .editor_ui
            .editor_navigation
            .browser_presentation
            .available = true;
        request_presentation(&mut state);
        let other = BrowserSource::parse("https://example.org/other").unwrap();
        assert!(state.configure_selected_browser(Some(&other)));
        assert_eq!(take_presentation_request(&mut state), None);
        request_presentation(&mut state);
        state.editor_ui.embed = EmbedHost::VsCode;
        assert_eq!(take_presentation_request(&mut state), None);
        state.editor_ui.embed = EmbedHost::None;
        request_presentation(&mut state);
        state.replace_document(state.doc.clone());
        assert_eq!(take_presentation_request(&mut state), None);
    }

    #[test]
    fn authored_browser_source_is_absolute_http_and_not_session_data() {
        assert_eq!(BrowserSource::parse(SOURCE).unwrap().url(), SOURCE);
        assert_eq!(
            BrowserSource::parse("https://example.org/看板")
                .unwrap()
                .url(),
            "https://example.org/%E7%9C%8B%E6%9D%BF"
        );
        for invalid in [
            "",
            "/relative",
            "file:///index.html",
            "data:text/html,none",
            "https://user:password@example.org/",
            "https://example.org/?label=ephemeral",
            "https://example.org/#fragment",
            "https://example.org/\tpath",
        ] {
            assert!(BrowserSource::parse(invalid).is_none(), "{invalid}");
        }
        assert!(BrowserSource::parse(&format!("{SOURCE}{}", "x".repeat(MAX_URL_BYTES))).is_none());
    }

    #[test]
    fn authored_slot_is_serializable_inert_editable_and_reversible() {
        let mut state = selected_fixture();
        let before = serde_json::to_value(&state.doc).unwrap();
        let url = BrowserSource::parse(SOURCE).unwrap();
        assert!(state.configure_selected_browser(Some(&url)));
        let json = serde_json::to_value(&state.doc).unwrap();
        assert_eq!(json["children"][0]["width"], before["children"][0]["width"]);
        assert_eq!(json["children"][0]["x"], before["children"][0]["x"]);
        let placeholder = &json["children"][0]["children"][0];
        assert_eq!(placeholder["explain"], SOURCE);
        assert_eq!(placeholder["type"], "text");
        assert_eq!(placeholder["content"], "Browser layer (static placeholder)");
        assert!(!json.to_string().contains("history"));
        assert!(state.undo());
        assert!(!has_source(selected_slot(&state).unwrap()));
        assert!(state.redo());
        assert_eq!(source(selected_slot(&state).unwrap()).unwrap(), url);
        let original_id = selected_slot(&state).unwrap().children.as_ref().unwrap()[0]
            .id_str()
            .to_owned();

        let edited = BrowserSource::parse("https://example.org/path").unwrap();
        assert!(state.configure_selected_browser(Some(&edited)));
        let saved = serde_json::to_string(&state.doc).unwrap();
        let mut reopened = EditorState::from_document(serde_json::from_str(&saved).unwrap());
        reopened.selection = state.selection.clone();
        let rect = selected_slot(&reopened).unwrap();
        assert_eq!(rect.children.as_ref().unwrap()[0].id_str(), original_id);
        assert_eq!(source(rect), Some(edited.clone()));
        assert!(reopened.configure_selected_browser(None));
        assert!(!has_source(selected_slot(&reopened).unwrap()));
        assert!(reopened.undo());
        assert_eq!(source(selected_slot(&reopened).unwrap()), Some(edited));
    }

    #[test]
    fn explicit_top_level_rect_selection_is_required() {
        let url = BrowserSource::parse(SOURCE).unwrap();
        let mut state = selected_fixture();
        state.selection = crate::SelectionState::empty();
        assert!(!state.configure_selected_browser(Some(&url)));

        let mut nested: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
        let child = nested["children"][0].clone();
        nested["children"] = serde_json::json!([{"type":"frame","id":"outer","children":[child]}]);
        let mut state = EditorState::from_document(serde_json::from_value(nested).unwrap());
        state.selection = selected_fixture().selection;
        assert!(!state.configure_selected_browser(Some(&url)));

        for (key, non_slot) in [
            ("rotation", serde_json::json!(5)),
            ("opacity", serde_json::json!(0.5)),
            ("width", serde_json::json!("fit_content")),
            (
                "children",
                serde_json::json!([{"type":"text","id":"real-child","content":"Design text"}]),
            ),
        ] {
            let mut doc: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
            doc["children"][0][key] = non_slot;
            state.doc = serde_json::from_value(doc).unwrap();
            assert!(!state.configure_selected_browser(Some(&url)), "{key}");
        }
    }
}
