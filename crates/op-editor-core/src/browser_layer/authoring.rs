use super::{
    authoring_available, browser_ui, browser_ui_mut, is_authored, properties,
    request_inline_preview, selected_browser, selected_slot, BrowserDevice, BrowserProperties,
    BrowserSource, BROWSER_LAYER_ROLE, MAX_URL_BYTES,
};
use crate::{
    command_node::build_leaf_node, id_allocator::collect_document_ids, walkers::find_node_mut,
    DocumentIdAllocator, EditorState, IdAllocator, PenNodeExt, Point2D, Rect, Tool,
};
use jian_core::text_input::TextInputState;

const DEFAULT_BROWSER_SIZE: i32 = 1200;

pub fn creation_bounds(center: Point2D) -> Rect {
    let size = Point2D::splat(DEFAULT_BROWSER_SIZE as f32);
    Rect {
        origin: (center - size / 2.0).round(),
        size,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserField {
    Url,
    Device,
    Zoom,
}

/// Uncommitted text/choice input. It never rides in the canonical document
/// or on the undo stack, including while an invalid address is visible.
#[derive(Debug, Clone)]
pub struct BrowserDraft {
    generation: u64,
    page: usize,
    node: String,
    original: BrowserProperties,
    pub canvas_entry: bool,
    pub field: BrowserField,
    pub input: TextInputState,
    pub device_row: usize,
    pub error: Option<&'static str>,
}

impl BrowserDraft {
    fn current(&self, state: &EditorState) -> bool {
        authoring_available(state)
            && self.generation == state.document_generation()
            && self.page == state.ui.active_page_index
            && selected_browser(state).is_some_and(|rect| {
                rect.base.id == self.node && properties(rect).as_ref() == Some(&self.original)
            })
    }

    pub fn insert(&mut self, text: &str, now: u64) {
        if self.field == BrowserField::Device {
            return;
        }
        let (a, b) = self.input.selection().ordered();
        let leftover = if self.input.is_select_all() {
            0
        } else {
            self.input.text().len() - (b - a)
        };
        let mut bytes = MAX_URL_BYTES.saturating_sub(leftover);
        let text: String = text
            .chars()
            .filter(|c| !c.is_control())
            .take_while(|c| {
                if let Some(next) = bytes.checked_sub(c.len_utf8()) {
                    bytes = next;
                    true
                } else {
                    false
                }
            })
            .collect();
        if !text.is_empty() {
            self.input.insert_str(&text, now);
            self.error = None;
        }
    }
}

pub fn draft(state: &EditorState) -> Option<&BrowserDraft> {
    browser_ui(state)
        .draft
        .as_ref()
        .filter(|draft| draft.current(state))
}

impl EditorState {
    pub fn begin_browser_creation(&mut self, point: Point2D, now: u64) -> bool {
        if self.tool != Tool::Browser || !authoring_available(self) || !point.is_finite() {
            return false;
        }
        if !self.insert_browser(creation_bounds(point).origin) {
            return false;
        }
        self.tool = Tool::Select;
        self.editor_ui.slide_camera = None;
        self.begin_canvas_browser_entry(now)
    }

    pub fn begin_browser_edit(&mut self, field: BrowserField, now: u64) -> bool {
        self.begin_browser_draft(field, false, now)
    }

    pub fn begin_canvas_browser_entry(&mut self, now: u64) -> bool {
        if !selected_slot(self).is_some_and(|rect| is_authored(rect) && !super::has_source(rect)) {
            return false;
        }
        self.begin_browser_draft(BrowserField::Url, true, now)
    }

    fn begin_browser_draft(&mut self, field: BrowserField, canvas_entry: bool, now: u64) -> bool {
        if !authoring_available(self) {
            return false;
        }
        let Some(rect) = selected_browser(self).filter(|rect| is_authored(rect)) else {
            return false;
        };
        let props = properties(rect).expect("authored Browser");
        let value = match field {
            BrowserField::Url => props.url.clone().unwrap_or_default(),
            BrowserField::Zoom => (props.zoom.unwrap_or(1.0) * 100.0).to_string(),
            BrowserField::Device => String::new(),
        };
        let row = BrowserDevice::PRESETS
            .iter()
            .position(|d| props.device_id.as_deref() == Some(d.id))
            .map_or(0, |index| index + 1);
        let node = rect.base.id.clone();
        self.editor_ui.editor_navigation.close();
        let mut input = TextInputState::default();
        input.set_text(&value);
        input.touch(now);
        if !value.is_empty() {
            input.select_all();
        }
        let draft = BrowserDraft {
            generation: self.document_generation(),
            page: self.ui.active_page_index,
            node,
            original: props,
            canvas_entry,
            field,
            input,
            device_row: row,
            error: None,
        };
        browser_ui_mut(self).draft = Some(draft);
        true
    }

    pub fn browser_draft_mut(&mut self) -> Option<&mut BrowserDraft> {
        draft(self)?;
        browser_ui_mut(self).draft.as_mut()
    }

    pub fn cancel_browser_draft(&mut self) -> bool {
        browser_ui_mut(self).draft.take().is_some()
    }

    pub fn commit_browser_draft(&mut self) -> bool {
        let Some(mut draft) = browser_ui_mut(self).draft.take() else {
            return false;
        };
        if !draft.current(self) {
            return false;
        }
        match self.apply_browser_draft(&draft) {
            Ok(()) => {
                if draft.canvas_entry && !draft.input.text().trim().is_empty() {
                    request_inline_preview(self);
                }
                true
            }
            Err(error) => {
                draft.error = Some(error);
                browser_ui_mut(self).draft = Some(draft);
                false
            }
        }
    }

    fn apply_browser_draft(&mut self, draft: &BrowserDraft) -> Result<(), &'static str> {
        let input = draft.input.text().trim();
        let mut props = draft.original.clone();
        match draft.field {
            BrowserField::Url => {
                props.url = if input.is_empty() {
                    None
                } else {
                    let address = if input.contains("://") {
                        BrowserSource::parse(input)
                    } else if input.starts_with('/') || input.starts_with('\\') {
                        None
                    } else {
                        BrowserSource::parse(&format!("https://{input}"))
                    }
                    .ok_or("Use HTTP(S) without credentials, a query, or a fragment.")?;
                    if browser_ui(self)
                        .denied_authoring_origins
                        .contains(&address.origin())
                    {
                        return Err("The editor’s own address cannot be embedded.");
                    }
                    // Reconfirming a supported imported URL should not rewrite
                    // the original spelling or create an undo entry.
                    Some(if props.url.as_deref() == Some(input) {
                        input.to_owned()
                    } else {
                        address.url().to_owned()
                    })
                };
            }
            BrowserField::Device => {
                props.device_id = match draft.device_row {
                    0 if props.device_id.as_deref() == Some("responsive") => props.device_id,
                    0 => None,
                    n => Some(
                        BrowserDevice::PRESETS
                            .get(n - 1)
                            .ok_or("Choose a device.")?
                            .id
                            .to_owned(),
                    ),
                };
                // A new preset's range governs display, not the other
                // authored fields. Preserve the exact zoom for undo/reopen.
            }
            BrowserField::Zoom => {
                let (min, max) = props.zoom_range();
                let zoom = input
                    .trim_end_matches('%')
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .map(|x| x / 100.0)
                    .filter(|value| (min..=max).contains(value))
                    .ok_or(if min == 0.10 {
                        "Enter 10–150%."
                    } else {
                        "Enter 25–150%."
                    })?;
                if zoom != props.zoom.unwrap_or(1.0) {
                    props.zoom = Some(zoom);
                }
            }
        }
        self.write_browser_properties(props)
            .then_some(())
            .ok_or("Could not write this Browser layer.")
    }

    fn insert_browser(&mut self, point: Point2D) -> bool {
        let Ok(mut allocator) = DocumentIdAllocator::sequential_for_document(&self.doc) else {
            return false;
        };
        let Ok(id) = allocator.allocate(&mut collect_document_ids(&self.doc)) else {
            return false;
        };
        let Some(mut node) = build_leaf_node(
            "rect",
            id.as_str(),
            "Browser",
            point.x.round() as i32,
            point.y.round() as i32,
            DEFAULT_BROWSER_SIZE,
            DEFAULT_BROWSER_SIZE,
        ) else {
            return false;
        };
        super::super::fills::set_primary_fill_hex(&mut node, "#00000000");
        node.base_mut().role = Some(BROWSER_LAYER_ROLE.into());
        node.base_mut().explain = Some(BrowserProperties::default().to_explain());
        self.commit_history();
        self.active_children_mut().insert(0, node);
        self.set_single_selection(id);
        true
    }

    pub(super) fn set_browser_url(&mut self, next: Option<&BrowserSource>) -> bool {
        let Some(mut props) = selected_browser(self).and_then(properties) else {
            return false;
        };
        props.url = next.map(|source| source.url().to_owned());
        self.write_browser_properties(props)
    }

    fn write_browser_properties(&mut self, next: BrowserProperties) -> bool {
        let Some(rect) = selected_browser(self).filter(|rect| is_authored(rect)) else {
            return false;
        };
        if properties(rect).as_ref() == Some(&next) {
            return true;
        }
        let before = self.snapshot_for_history();
        let id = self.selection.anchor.clone();
        let Some(node) = find_node_mut(self.active_children_mut(), &id) else {
            return false;
        };
        node.base_mut().explain = Some(next.to_explain());
        self.history_push_past(before);
        true
    }
}
