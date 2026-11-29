//! A canvas link is an edit to one authored `onTap` route, never a second
//! connection store. The pointer owner and its capture are editor-only.

use crate::interaction_edit::{build_action, events_map, InteractionActionKind};
use crate::interaction_edit_apply::retarget_navigation;
use crate::prototype_screens::screen_path;
use crate::{
    CollabDocumentMutation, CollabEditSource, CollabGateAction, CollabUnsupportedFeature,
    EditorState, NodeId, PenNodeExt, Point2D,
};
use jian_ops_schema::node::PenNode;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenTarget {
    pub page_id: String,
    pub frame_id: String,
    pub route: String,
    pub page_name: String,
    pub frame_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TapSlot {
    New,
    Existing { index: usize, route: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkSource {
    pub node: NodeId,
    screen: ScreenTarget,
    generation: u64,
    revision: u64,
    slot: TapSlot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkContext {
    pub source: LinkSource,
    pub targets: Vec<ScreenTarget>,
}

impl LinkContext {
    pub fn page_id(&self) -> &str {
        &self.source.screen.page_id
    }

    pub fn committed_target(&self) -> Option<usize> {
        let TapSlot::Existing { route, .. } = &self.source.slot else {
            return None;
        };
        self.targets
            .iter()
            .position(|target| &target.route == route)
    }

    pub fn retargeting(&self) -> bool {
        matches!(self.source.slot, TapSlot::Existing { .. })
    }
}

#[derive(Debug, Clone)]
pub struct Draft {
    pub context: LinkContext,
    pub start: Point2D,
    pub point: Point2D,
    pub scroll: f32,
    pub moved: bool,
}

#[derive(Debug, Clone, Default)]
pub enum Pointer {
    #[default]
    Idle,
    Held(Box<Draft>),
    /// Keep owning this primary sequence after Escape or invalidation.
    Canceled,
}

impl Pointer {
    pub fn begin(&mut self, context: LinkContext, point: Point2D) {
        if !self.captured() {
            *self = Self::Held(Box::new(Draft {
                scroll: 0.0,
                context,
                start: point,
                point,
                moved: false,
            }));
        }
    }

    pub fn draft(&self) -> Option<&Draft> {
        match self {
            Self::Held(draft) => Some(draft),
            _ => None,
        }
    }

    pub fn advance(&mut self, point: Point2D) -> bool {
        if !point.is_finite() {
            return self.cancel();
        }
        let Self::Held(draft) = self else {
            return false;
        };
        draft.moved |= (point - draft.start).length_squared() >= 25.0;
        let changed = draft.point != point;
        draft.point = point;
        changed
    }

    pub fn scroll(&mut self, delta: f32, max_scroll: f32) -> bool {
        let Self::Held(draft) = self else {
            return false;
        };
        if !delta.is_finite() || !max_scroll.is_finite() || max_scroll < 0.0 {
            return false;
        }
        let next = (draft.scroll + delta).clamp(0.0, max_scroll);
        let changed = next != draft.scroll;
        draft.scroll = next;
        changed
    }

    pub fn captured(&self) -> bool {
        !matches!(self, Self::Idle)
    }

    pub fn cancel(&mut self) -> bool {
        if !matches!(self, Self::Held(_)) {
            return false;
        }
        *self = Self::Canceled;
        true
    }

    /// Focus/capture loss can swallow the release. There is no other drag
    /// underneath, so the next independent primary press can start normally.
    pub fn lose_capture(&mut self) -> bool {
        std::mem::take(self).captured()
    }
}

/// Reuse the collaboration policy for an events property write.
pub fn can_edit(state: &EditorState) -> bool {
    state
        .editor_ui
        .collab
        .gate(
            CollabGateAction::Document(CollabDocumentMutation::Unsupported(
                CollabUnsupportedFeature::UnsupportedNodeProperty,
            )),
            CollabEditSource::User,
        )
        .is_ok()
}

fn editable(node: &PenNode) -> bool {
    node.base().visible != Some(false) && node.base().locked != Some(true)
}

fn find_source<'a>(
    nodes: &'a [PenNode],
    id: &str,
    live: bool,
    hits: &mut usize,
) -> Option<&'a PenNode> {
    let mut found = None;
    for node in nodes {
        let live = live && editable(node);
        if node.id_str() == id {
            *hits += 1;
            if live {
                found = Some(node);
            }
        }
        if let Some(children) = node.children() {
            let child = find_source(children, id, live && !matches!(node, PenNode::Ref(_)), hits);
            found = found.or(child);
        }
    }
    found
}

fn static_route(body: &Value) -> Option<String> {
    let raw = body.as_str().or_else(|| body.get("path")?.as_str())?.trim();
    // A computed expression is not a canvas endpoint. Use Inspector for it.
    let text = if raw.starts_with('"') {
        serde_json::from_str::<String>(raw).ok()?
    } else {
        let text = raw.strip_prefix('\'')?.strip_suffix('\'')?;
        if text.contains(['\'', '\\']) {
            return None;
        }
        text.to_owned()
    };
    text.starts_with('/').then_some(text)
}

fn tap_slot(events: &Map<String, Value>) -> Option<TapSlot> {
    // Only a fresh layer gets an implicit new action. Do not turn an
    // existing behaviour list into a navigation by choosing a spare row.
    if events
        .values()
        .all(|value| value.as_array().is_some_and(Vec::is_empty))
    {
        return Some(TapSlot::New);
    }
    let mut route = None;
    for (index, action) in events.get("onTap")?.as_array()?.iter().enumerate() {
        let object = action.as_object()?;
        if object.contains_key("pop") {
            return None;
        }
        if let Some(body) = object.get("push").or_else(|| object.get("replace")) {
            if object.len() != 1 || route.is_some() {
                return None;
            }
            route = Some(TapSlot::Existing {
                index,
                route: static_route(body)?,
            });
        }
    }
    route
}

/// Resolve only identity-safe screens. Count conflicting markers even when
/// not editable, and include duplicate projected page ids across routes.
fn screens(state: &EditorState) -> Vec<ScreenTarget> {
    let Some(pages) = state.doc.pages.as_ref().filter(|pages| !pages.is_empty()) else {
        return Vec::new(); // There is no cross-page target in a root document.
    };
    let mut page_ids = BTreeMap::new();
    let mut frame_ids = BTreeMap::new();
    let mut routes = BTreeMap::new();
    let mut markers = Vec::new();
    for page in pages {
        *page_ids.entry(page.id.as_str()).or_insert(0) += 1;
        for frame in &page.children {
            if let Some(route) = screen_path(frame) {
                *frame_ids.entry(frame.id_str()).or_insert(0) += 1;
                *routes.entry(route).or_insert(0) += 1;
                markers.push((page, frame, route));
            }
        }
    }
    markers
        .into_iter()
        .filter(|(p, frame, route)| {
            !p.id.is_empty()
                && page_ids[p.id.as_str()] == 1
                && !frame.id_str().is_empty()
                && frame_ids[frame.id_str()] == 1
                && *route == route.trim()
                && routes[*route] == 1
                && !route.chars().any(char::is_control)
                && editable(frame)
        })
        .map(|(p, frame, route)| ScreenTarget {
            page_id: p.id.clone(),
            frame_id: frame.id_str().into(),
            route: route.into(),
            page_name: p.name.clone(),
            frame_name: frame
                .base()
                .name
                .clone()
                .unwrap_or_else(|| frame.id_str().into()),
        })
        .collect()
}

pub fn context(state: &EditorState) -> Option<LinkContext> {
    let [id] = state.selection.set.as_slice() else {
        return None;
    };
    if !id.is_real() || id != &state.selection.anchor || !can_edit(state) {
        return None;
    }
    let page = state.doc.pages.as_ref()?.get(state.ui.active_page_index)?;
    if !page.children.iter().any(|root| screen_path(root).is_some()) {
        return None;
    }
    let mut hits = 0;
    let mut source = None;
    for root in &page.children {
        if let Some(node) = find_source(std::slice::from_ref(root), id.as_str(), true, &mut hits) {
            source = Some((root, node));
        }
    }
    let (root, node) = source.filter(|_| hits == 1)?;
    screen_path(root)?;
    let slot = tap_slot(&events_map(node.events()))?;
    let registered = screens(state);
    let screen = registered
        .iter()
        .find(|s| s.page_id == page.id && s.frame_id == root.id_str())?
        .clone();
    let targets: Vec<_> = registered
        .into_iter()
        .filter(|s| s.page_id != page.id)
        .collect();
    (!targets.is_empty()).then_some(LinkContext {
        source: LinkSource {
            node: id.clone(),
            screen,
            generation: state.document_generation(),
            revision: state.document_revision(),
            slot,
        },
        targets,
    })
}

/// End the captured sequence with at most one events edit. Canceled or lost
/// owners cannot replay an older source token on a later release.
pub fn release(state: &mut EditorState, dest: Option<&ScreenTarget>) -> bool {
    let owner = std::mem::take(&mut state.editor_ui.prototype_link);
    let (Some(draft), Some(dest)) = (owner.draft().filter(|draft| draft.moved), dest) else {
        return false;
    };
    commit(state, &draft.context, dest)
}

/// Apply one qualified drop, leaving existing redo intact on all no-ops.
fn commit(state: &mut EditorState, captured: &LinkContext, dest: &ScreenTarget) -> bool {
    if context(state).as_ref() != Some(captured) || !captured.targets.contains(dest) {
        return false;
    }
    let Some(node) = state.selected_node() else {
        return false;
    };
    let mut events = events_map(node.events());
    match &captured.source.slot {
        TapSlot::New => {
            events.insert(
                "onTap".into(),
                json!([build_action(
                    InteractionActionKind::Navigate,
                    &dest.route,
                    None
                )]),
            );
        }
        TapSlot::Existing { index, route } => {
            if route == &dest.route {
                return false;
            }
            let Some(action) = events
                .get_mut("onTap")
                .and_then(Value::as_array_mut)
                .and_then(|items| items.get_mut(*index))
            else {
                return false;
            };
            let Some((verb, body)) = action.as_object().and_then(|map| map.iter().next()) else {
                return false;
            };
            *action = retarget_navigation(verb, body, &dest.route);
        }
    }
    let before = state.snapshot_for_history();
    // Context equality above qualified the live page and the unique node
    // within it. The validated patch is the same events write as Inspector,
    // but does not run unrelated app-state seeding or a second revision.
    if !state.cmd_patch_node_data(
        &captured.source.node,
        &json!({"events": events}).to_string(),
    ) {
        return false;
    }
    state.history_push_past(before);
    true
}

#[cfg(test)]
#[path = "prototype_link_tests.rs"]
mod tests;
