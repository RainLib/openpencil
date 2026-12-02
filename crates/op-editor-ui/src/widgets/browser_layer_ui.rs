//! Shared Browser inspector and placement prompt. Native and Web take
//! the same authored edit path. A host only owns the actual browsing view.

use accesskit::{Action, Node, NodeId, Role, TreeUpdate};
use op_editor_core::browser_layer::{
    self as browser, BrowserDevice, BrowserField, BrowserProperties,
};
use op_editor_core::editor_ui_state::inspector_presentation::InspectorPresentation;
use op_editor_core::{EditorState, PropertyTab};

use super::{
    draw_icon, editor_state_ext::theme_for, host_canvas_geometry as geometry,
    property_panel_text_input::paint_text_input_view, Icon, PaintCx, PropertyPanel,
};
use crate::{Color, Point2D, Rect, RenderBackend, TextLayout, Theme};

use super::editor_navigation::{Action as NavAction, Outcome};

#[path = "browser_layer_entry.rs"]
mod entry;
pub(crate) use entry::paint_entry_pill;
use entry::pill_controls;

const URL_ID: u64 = 74_600;
const DEVICE_ID: u64 = URL_ID + 1;
const ZOOM_ID: u64 = URL_ID + 2;
const SIDEBAR_ID: u64 = URL_ID + 3;
const DIALOG_ID: u64 = URL_ID + 4;
const INPUT_ID: u64 = URL_ID + 5;
const APPLY_ID: u64 = URL_ID + 6;
const CANCEL_ID: u64 = URL_ID + 7;
const CHOICE_ID: u64 = URL_ID + 8;
const PREVIEW_ID: u64 = URL_ID + 12;

#[derive(Clone)]
pub(crate) struct Inspector {
    props: BrowserProperties,
    sidebar: bool,
    preview: bool,
    editable: bool,
    note: Option<&'static str>,
}

impl Inspector {
    pub(crate) fn for_state(state: &EditorState) -> Option<Self> {
        if !browser::design_available(state)
            || state.editor_ui.effective_property_tab() != PropertyTab::Design
        {
            return None;
        }
        let rect = browser::selected_browser(state).filter(|rect| browser::is_authored(rect))?;
        let props = browser::properties(rect)?;
        let sidebar = browser::can_open_selected_in_sidebar(state);
        let note = if !browser::authoring_available(state) {
            Some("Save an .op copy to edit Browser settings.")
        } else if !browser::inline_capable(state) {
            Some("Live canvas preview is unavailable on this host.")
        } else if browser::has_source(rect) && browser::source(rect).is_none() {
            Some("This saved URL can’t be previewed.")
        } else if browser::selected_slot(state).is_none() {
            Some("This layer can’t play inline. Use the sidebar.")
        } else {
            None
        };
        Some(Self {
            props,
            sidebar,
            preview: browser::can_preview_inline(state),
            editable: browser::authoring_available(state),
            note,
        })
    }

    pub(crate) fn height(&self) -> f32 {
        131.0 + if self.preview { 30.0 } else { 0.0 } + if self.note.is_some() { 23.0 } else { 0.0 }
    }

    fn rows(&self, rect: Rect) -> [(BrowserField, Rect, String); 3] {
        let row = |index: f32| {
            Rect::xywh(
                rect.origin.x + 10.0,
                rect.origin.y + 32.0 + 31.0 * index,
                (rect.size.x - 20.0).max(0.0),
                27.0,
            )
        };
        let url = self
            .props
            .url
            .as_deref()
            .filter(|url| !url.trim().is_empty())
            .unwrap_or("Enter URL");
        let device = if let Some(device) = self.props.device() {
            device.name.to_owned()
        } else {
            match self.props.device_id.as_deref() {
                None | Some("responsive") => "Responsive".into(),
                Some(id) => format!("{id} · unsupported"),
            }
        };
        let authored_zoom = self.props.zoom.unwrap_or(1.0);
        let zoom = if self.props.page_zoom() == authored_zoom {
            format_percent(authored_zoom)
        } else {
            format!(
                "{} · preview {}",
                format_percent(authored_zoom),
                format_percent(self.props.page_zoom())
            )
        };
        [
            (BrowserField::Url, row(0.0), url.to_owned()),
            (BrowserField::Device, row(1.0), device),
            (BrowserField::Zoom, row(2.0), zoom),
        ]
    }

    fn sidebar_rect(rect: Rect) -> Rect {
        Rect::xywh(
            rect.origin.x + rect.size.x - 35.0,
            rect.origin.y + 1.0,
            25.0,
            25.0,
        )
    }

    fn preview_rect(rect: Rect) -> Rect {
        Rect::xywh(
            rect.origin.x + 10.0,
            rect.origin.y + 127.0,
            (rect.size.x - 20.0).max(0.0),
            25.0,
        )
    }

    pub(crate) fn paint(&self, cx: &mut PaintCx<'_>, theme: &Theme, rect: Rect) {
        if rect.size.x < 80.0 {
            return;
        }
        let header = Rect::xywh(rect.origin.x + 10.0, rect.origin.y, 100.0, 28.0);
        text(cx, theme.foreground, header, "Browser", 12.0);
        let sidebar = Self::sidebar_rect(rect);
        draw_icon(
            cx.backend,
            Icon::Globe,
            sidebar.origin + Point2D::splat(5.0),
            15.0,
            if self.sidebar {
                theme.foreground
            } else {
                theme.muted_foreground.with_alpha(0.55)
            },
            1.4,
        );
        for (field, row, value) in self.rows(rect) {
            let value_rect = Rect::xywh(
                row.origin.x + 50.0,
                row.origin.y,
                (row.size.x - 50.0).max(0.0),
                row.size.y,
            );
            text(cx, theme.muted_foreground, row, field_label(field), 11.0);
            button(cx, theme, value_rect, &value, self.editable, false);
        }
        if self.preview {
            button(
                cx,
                theme,
                Self::preview_rect(rect),
                "Preview inline",
                true,
                false,
            );
        }
        if let Some(note) = self.note {
            let hint = Rect::xywh(
                rect.origin.x + 10.0,
                rect.origin.y + if self.preview { 156.0 } else { 126.0 },
                rect.size.x - 20.0,
                20.0,
            );
            text(cx, theme.muted_foreground, hint, note, 10.0);
        }
        cx.backend.fill_rect(
            Rect::xywh(
                rect.origin.x + 8.0,
                rect.origin.y + rect.size.y - 1.0,
                rect.size.x - 16.0,
                1.0,
            ),
            theme.border,
        );
    }
}

fn format_percent(value: f64) -> String {
    let number = format!("{:.2}", value * 100.0);
    format!("{}%", number.trim_end_matches('0').trim_end_matches('.'))
}

fn field_label(field: BrowserField) -> &'static str {
    match field {
        BrowserField::Url => "URL",
        BrowserField::Device => "Device",
        BrowserField::Zoom => "Zoom",
    }
}

fn field_id(field: BrowserField) -> u64 {
    match field {
        BrowserField::Url => URL_ID,
        BrowserField::Device => DEVICE_ID,
        BrowserField::Zoom => ZOOM_ID,
    }
}

fn field_for_id(id: u64) -> Option<BrowserField> {
    match id {
        URL_ID => Some(BrowserField::Url),
        DEVICE_ID => Some(BrowserField::Device),
        ZOOM_ID => Some(BrowserField::Zoom),
        _ => None,
    }
}

fn text(cx: &mut PaintCx<'_>, color: Color, rect: Rect, label: &str, size: f32) {
    if rect.size.min_element() <= 0.0 {
        return;
    }
    cx.backend.save();
    cx.backend.clip_rect(rect);
    let layout = TextLayout::single_run(label, "system-ui", size, color.to_jian(), Point2D::ZERO);
    cx.backend
        .draw_text(&layout, Point2D::new(rect.origin.x, baseline(rect, size)));
    cx.backend.restore();
}

fn baseline(rect: Rect, size: f32) -> f32 {
    rect.origin.y + rect.size.y / 2.0 + size * 0.34
}

fn button(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    rect: Rect,
    label: &str,
    enabled: bool,
    selected: bool,
) {
    cx.backend.fill_round_rect(
        rect,
        5.0,
        if selected {
            theme.button_hover
        } else {
            theme.popover
        },
    );
    cx.backend.stroke_round_rect(
        rect,
        5.0,
        if selected { theme.ring } else { theme.border },
        1.0,
    );
    let label_rect = Rect::xywh(
        rect.origin.x + 7.0,
        rect.origin.y,
        rect.size.x - 14.0,
        rect.size.y,
    );
    text(
        cx,
        if enabled {
            theme.foreground
        } else {
            theme.muted_foreground
        },
        label_rect,
        label,
        11.0,
    );
}

fn inspector_rect(state: &EditorState, w: f32, h: f32) -> Option<(Inspector, Rect)> {
    browser::selected_browser(state).filter(|rect| browser::is_authored(rect))?;
    if state.inspector_presentation_at(w) != InspectorPresentation::Full {
        return None;
    }
    let inspector = PropertyPanel::for_selection(state)?;
    let rect = inspector.browser_rect(geometry::property_panel_rect(state, w, h))?;
    Some((inspector.browser?, rect))
}

pub(crate) fn inspector_press(
    state: &EditorState,
    p: Point2D,
    w: f32,
    h: f32,
) -> Option<NavAction> {
    let (inspector, rect) = inspector_rect(state, w, h)?;
    if Inspector::sidebar_rect(rect).contains(p) {
        return inspector.sidebar.then_some(NavAction::OpenBrowserSidebar);
    }
    if inspector.preview && Inspector::preview_rect(rect).contains(p) {
        return Some(NavAction::PreviewBrowserInline);
    }
    inspector
        .editable
        .then(|| {
            inspector
                .rows(rect)
                .into_iter()
                .find_map(|(field, rect, _)| {
                    rect.contains(p).then_some(NavAction::EditBrowser(field))
                })
        })
        .flatten()
}

struct Prompt {
    card: Rect,
    input: Rect,
    apply: Rect,
    cancel: Rect,
    inline: bool,
}

impl Prompt {
    fn new(state: &EditorState, w: f32, h: f32) -> Option<Self> {
        let draft = browser::draft(state)?;
        if w < 184.0 || h < 230.0 {
            return None;
        }
        if draft.canvas_entry {
            if let Some(card) = super::browser_canvas::input_pill(state, w, h) {
                let (input, apply) = pill_controls(card);
                return Some(Self {
                    card,
                    input,
                    apply,
                    cancel: Rect::ZERO,
                    inline: true,
                });
            }
        }
        let width = (w - 24.0).min(360.0);
        let height = if draft.field == BrowserField::Device {
            183.0
        } else {
            141.0
        };
        let desired = Point2D::new((w - width) * 0.5, (h - height) * 0.43);
        let x = desired.x.clamp(12.0, w - width - 12.0);
        let y = desired.y.clamp(52.0, (h - height - 12.0).max(52.0));
        let card = Rect::xywh(x, y, width, height);
        Some(Self {
            card,
            input: Rect::xywh(x + 12.0, y + 37.0, width - 24.0, 31.0),
            apply: Rect::xywh(x + width - 81.0, y + height - 35.0, 69.0, 24.0),
            cancel: Rect::xywh(x + width - 153.0, y + height - 35.0, 63.0, 24.0),
            inline: false,
        })
    }

    fn choice(&self, index: usize) -> Rect {
        Rect::xywh(
            self.input.origin.x,
            self.input.origin.y + index as f32 * 34.0,
            self.input.size.x,
            30.0,
        )
    }
}

fn title(draft: &browser::BrowserDraft) -> &'static str {
    if draft.canvas_entry {
        "Enter a URL"
    } else {
        match draft.field {
            BrowserField::Url => "Browser URL",
            BrowserField::Device => "Browser Device",
            BrowserField::Zoom => "Browser Zoom",
        }
    }
}

pub(crate) fn paint_prompt(
    backend: &mut dyn RenderBackend,
    state: &EditorState,
    w: f32,
    h: f32,
    now: u64,
) -> bool {
    let (Some(draft), Some(prompt)) = (browser::draft(state), Prompt::new(state, w, h)) else {
        return false;
    };
    let theme = theme_for(&state.editor_ui);
    if prompt.inline {
        paint_entry_pill(backend, &theme, prompt.card, Some(draft), now);
        return true;
    }
    let mut cx = PaintCx { backend };
    cx.backend.fill_round_rect(prompt.card, 10.0, theme.popover);
    cx.backend
        .stroke_round_rect(prompt.card, 10.0, theme.border, 1.0);
    text(
        &mut cx,
        theme.foreground,
        Rect::xywh(
            prompt.input.origin.x,
            prompt.card.origin.y,
            prompt.input.size.x,
            35.0,
        ),
        title(draft),
        13.0,
    );
    if draft.field == BrowserField::Device {
        for (i, name) in std::iter::once("Responsive")
            .chain(BrowserDevice::PRESETS.iter().map(|d| d.name))
            .enumerate()
        {
            button(
                &mut cx,
                &theme,
                prompt.choice(i),
                name,
                true,
                i == draft.device_row,
            );
        }
    } else {
        cx.backend.fill_round_rect(prompt.input, 5.0, theme.card);
        cx.backend
            .stroke_round_rect(prompt.input, 5.0, theme.ring, 1.0);
        let placeholder = if draft.field == BrowserField::Url {
            "https://example.com/"
        } else {
            "100%"
        };
        paint_text_input_view(
            &mut cx,
            &theme,
            &draft.input,
            prompt.input,
            12.0,
            8.0,
            baseline(prompt.input, 12.0),
            now,
            placeholder,
            true,
        );
        let hint = Rect::xywh(
            prompt.input.origin.x,
            prompt.input.origin.y + 33.0,
            prompt.input.size.x,
            25.0,
        );
        if let Some(error) = draft.error {
            text(
                &mut cx,
                Color::rgba_u8(230, 100, 100, 1.0),
                hint,
                error,
                10.0,
            );
        } else {
            text(
                &mut cx,
                theme.muted_foreground,
                hint,
                "Enter to apply · Esc to cancel",
                11.0,
            );
        }
    }
    button(&mut cx, &theme, prompt.cancel, "Cancel", true, false);
    button(&mut cx, &theme, prompt.apply, "Apply", true, true);
    true
}

pub(crate) fn ime_anchor(state: &EditorState, w: f32, h: f32) -> Option<Rect> {
    if browser::draft(state)?.field == BrowserField::Device {
        return None;
    }
    Some(Prompt::new(state, w, h)?.input)
}

pub(crate) fn prompt_press(state: &mut EditorState, p: Point2D, w: f32, h: f32) -> bool {
    let Some(prompt) = Prompt::new(state, w, h) else {
        return false;
    };
    if prompt.cancel.contains(p) || !prompt.card.contains(p) {
        state.cancel_browser_draft();
    } else if prompt.apply.contains(p) {
        state.commit_browser_draft();
    } else if let Some(draft) = state.browser_draft_mut() {
        if draft.field == BrowserField::Device {
            if let Some(row) =
                (0..=BrowserDevice::PRESETS.len()).find(|i| prompt.choice(*i).contains(p))
            {
                draft.device_row = row;
                state.commit_browser_draft();
            }
        }
    }
    true
}

pub(crate) fn prompt_key(
    state: &mut EditorState,
    key: &str,
    value: Option<&str>,
    (modified, shift, alt): (bool, bool, bool),
    dom_text: bool,
    now: u64,
) -> Option<Outcome> {
    let draft = state.browser_draft_mut()?;
    match key {
        "Escape" => {
            state.cancel_browser_draft();
        }
        "Enter" if !modified && !alt => {
            state.commit_browser_draft();
        }
        key if draft.field == BrowserField::Device => {
            let count = BrowserDevice::PRESETS.len() + 1;
            draft.device_row = match key {
                "ArrowDown" | "ArrowRight" => (draft.device_row + 1) % count,
                "ArrowUp" | "ArrowLeft" => (draft.device_row + count - 1) % count,
                "Tab" if shift => (draft.device_row + count - 1) % count,
                "Tab" => (draft.device_row + 1) % count,
                "Home" => 0,
                "End" => count - 1,
                _ => draft.device_row,
            };
        }
        "Backspace" if !modified => {
            draft.input.backspace(now);
            draft.error = None;
        }
        "Delete" if !modified => {
            draft.input.delete_forward(now);
            draft.error = None;
        }
        "ArrowLeft" if modified => draft.input.move_home(shift, now),
        "ArrowRight" if modified => draft.input.move_end(shift, now),
        "ArrowLeft" => draft.input.move_left(shift, now),
        "ArrowRight" => draft.input.move_right(shift, now),
        "Home" => draft.input.move_home(shift, now),
        "End" => draft.input.move_end(shift, now),
        "a" | "A" if modified => draft.input.select_all(),
        "v" | "V" if modified => return Some(Outcome::DeferText),
        _ if !modified && value.is_some_and(|value| value.chars().all(|c| !c.is_control())) => {
            if dom_text {
                return Some(Outcome::DeferText);
            }
            draft.insert(value.unwrap_or_default(), now);
        }
        _ => {}
    }
    Some(Outcome::Handled)
}

pub(crate) fn extend_inspector(tree: &mut TreeUpdate, panel: &PropertyPanel, rect: Rect) {
    let (Some(inspector), Some(rect)) = (&panel.browser, panel.browser_rect(rect)) else {
        return;
    };
    if !tree
        .nodes
        .iter()
        .any(|(id, _)| id.0 == crate::accessibility_regions::PROPERTY_PANEL_WIDGET_ID)
    {
        return;
    }
    let mut nodes = inspector
        .rows(rect)
        .map(|(f, rect, value)| {
            (
                NodeId(field_id(f)),
                control(
                    Role::Button,
                    field_label(f),
                    Some(&value),
                    rect,
                    inspector.editable,
                ),
            )
        })
        .to_vec();
    nodes.push((
        NodeId(SIDEBAR_ID),
        control(
            Role::Button,
            "Open in sidebar",
            None,
            Inspector::sidebar_rect(rect),
            inspector.sidebar,
        ),
    ));
    if inspector.preview {
        nodes.push((
            NodeId(PREVIEW_ID),
            control(
                Role::Button,
                "Preview inline",
                None,
                Inspector::preview_rect(rect),
                true,
            ),
        ));
    }
    let parent = tree
        .nodes
        .iter_mut()
        .find(|(id, _)| id.0 == crate::accessibility_regions::PROPERTY_PANEL_WIDGET_ID)
        .unwrap();
    for (id, _) in &nodes {
        parent.1.push_child(*id);
    }
    tree.nodes.extend(nodes);
}

fn control(role: Role, label: &str, value: Option<&str>, rect: Rect, enabled: bool) -> Node {
    let mut node = Node::new(role);
    node.set_bounds(crate::accessibility::to_accesskit_rect(rect));
    node.set_label(label);
    if let Some(value) = value {
        node.set_value(value);
    }
    if enabled {
        node.add_action(Action::Focus);
        if role == Role::Button {
            node.add_action(Action::Click);
        }
    } else {
        node.set_disabled();
    }
    node
}

pub(crate) fn extend_prompt(tree: &mut TreeUpdate, state: &EditorState, w: f32, h: f32) {
    let (Some(draft), Some(prompt)) = (browser::draft(state), Prompt::new(state, w, h)) else {
        return;
    };
    let dialog_id = NodeId(DIALOG_ID);
    let mut dialog = control(Role::Dialog, title(draft), None, prompt.card, true);
    dialog.set_modal();
    let mut nodes = vec![
        (
            NodeId(APPLY_ID),
            control(Role::Button, "Apply", None, prompt.apply, true),
        ),
        (
            NodeId(CANCEL_ID),
            control(Role::Button, "Cancel", None, prompt.cancel, true),
        ),
    ];
    if prompt.inline {
        nodes.pop();
    }
    let focus = if draft.field == BrowserField::Device {
        for (i, name) in std::iter::once("Responsive")
            .chain(BrowserDevice::PRESETS.iter().map(|d| d.name))
            .enumerate()
        {
            let mut node = control(Role::Button, name, None, prompt.choice(i), true);
            node.set_selected(i == draft.device_row);
            nodes.push((NodeId(CHOICE_ID + i as u64), node));
        }
        NodeId(CHOICE_ID + draft.device_row as u64)
    } else {
        let mut node = control(
            Role::TextInput,
            field_label(draft.field),
            Some(draft.input.text()),
            prompt.input,
            true,
        );
        if let Some(error) = draft.error {
            node.set_description(error);
        }
        nodes.insert(0, (NodeId(INPUT_ID), node));
        NodeId(INPUT_ID)
    };
    dialog.set_children(nodes.iter().map(|(id, _)| *id).collect::<Vec<_>>());
    tree.nodes.truncate(1);
    tree.nodes[0].1.set_children(vec![dialog_id]);
    tree.nodes.push((dialog_id, dialog));
    tree.nodes.extend(nodes);
    tree.focus = focus;
}

pub(crate) fn accessibility_action(
    state: &mut EditorState,
    id: u64,
    focus: bool,
    w: f32,
    h: f32,
) -> Option<Outcome> {
    if let Some(draft) = state.browser_draft_mut() {
        return match id {
            INPUT_ID if focus && draft.field != BrowserField::Device => Some(Outcome::Handled),
            APPLY_ID if !focus => {
                state.commit_browser_draft();
                Some(Outcome::Handled)
            }
            CANCEL_ID if !focus => {
                state.cancel_browser_draft();
                Some(Outcome::Handled)
            }
            id if draft.field == BrowserField::Device
                && (CHOICE_ID..=CHOICE_ID + BrowserDevice::PRESETS.len() as u64).contains(&id) =>
            {
                draft.device_row = (id - CHOICE_ID) as usize;
                if !focus {
                    state.commit_browser_draft();
                }
                Some(Outcome::Handled)
            }
            _ => None,
        };
    }
    if !(URL_ID..=SIDEBAR_ID).contains(&id) && id != PREVIEW_ID {
        return None;
    }
    let (inspector, _) = inspector_rect(state, w, h)?;
    if id == PREVIEW_ID && inspector.preview {
        return Some(if focus {
            Outcome::Handled
        } else {
            Outcome::Run(NavAction::PreviewBrowserInline)
        });
    }
    if id == SIDEBAR_ID && inspector.sidebar {
        return Some(if focus {
            Outcome::Handled
        } else {
            Outcome::Run(NavAction::OpenBrowserSidebar)
        });
    }
    let field = field_for_id(id)?;
    inspector.editable.then_some(if focus {
        Outcome::Handled
    } else {
        Outcome::Run(NavAction::EditBrowser(field))
    })
}
