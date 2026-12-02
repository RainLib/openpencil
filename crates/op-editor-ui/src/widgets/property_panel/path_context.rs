//! Context for the same authored horizontal paths as the Alignment strip.
//! The existing node note and property transaction still own persistence.

use super::{path_alignment, shape, shape_paint, shape_style, PropertyPanel, PropertyPanelAction};
use crate::widgets::{icons::Icon, property_panel_sections::EditContext, PaintCx};
use crate::{Rect, Theme};
use jian_core::text_input::TextInputState;
use jian_widgets::components::text_area::TextArea;
use op_editor_core::{
    property_panel_state::InspectorDisclosure, EditorState, Locale, PenNodeExt, PropertyFocus,
};

pub(super) const FIELD: PropertyFocus = PropertyFocus::NodeContext;
pub(super) const FONT: f32 = 12.0;
pub(super) const PAD_X: f32 = 8.0;
pub(super) const ROWS: usize = 3;
const LINE_H: f32 = 16.0;
const FIELD_PAD_Y: f32 = 4.0;
const DISCLOSURE_TOP: f32 = 9.0;
const DISCLOSURE_H: f32 = 22.0;
const GAP: f32 = 6.0;
const BODY_TAIL: f32 = 15.0;

#[derive(Clone, Copy, Debug)]
pub(crate) struct PathContext {
    pub(super) expanded: bool,
    pub(super) editable: bool,
    pub(super) focused: bool,
}

pub(super) fn default_open(state: &EditorState) -> bool {
    state.selected_node().is_some_and(|node| {
        node.base()
            .explain
            .as_deref()
            .is_some_and(|note| !note.trim().is_empty())
    })
}

pub(super) fn for_state(state: &EditorState) -> PathContext {
    let anchor = &state.selection.anchor;
    let ui = &state.editor_ui;
    PathContext {
        expanded: ui.inspector_sections.open_or(
            anchor,
            InspectorDisclosure::Context,
            default_open(state),
        ),
        editable: state.is_editable(anchor)
            && ui
                .collab
                .gate(
                    op_editor_core::CollabGateAction::Document(FIELD.collab_document_mutation()),
                    op_editor_core::CollabEditSource::User,
                )
                .is_ok(),
        focused: ui.path_context_focus.as_ref() == Some(anchor)
            && state.ui.property_focus.is_none()
            && !state.chat.focused
            && path_alignment::available(state),
    }
}

pub(crate) fn text_active(state: &EditorState) -> bool {
    if state.ui.property_focus != Some(FIELD)
        || !path_alignment::available(state)
        || path_alignment::for_selection(state).is_none()
    {
        return false;
    }
    let profile = for_state(state);
    profile.expanded && profile.editable
}

pub(super) fn remember_focus(state: &mut EditorState) {
    if path_alignment::available(state) && path_alignment::for_selection(state).is_some() {
        state.editor_ui.path_context_focus = Some(state.selection.anchor.clone());
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Section {
    panel: Rect,
    top: f32,
    pub(super) profile: PathContext,
}

impl Section {
    pub(crate) fn toggle(self) -> (PropertyPanelAction, Rect) {
        (
            PropertyPanelAction::Shape(shape::ShapeAction::Toggle(InspectorDisclosure::Context)),
            self.trigger(),
        )
    }

    pub(super) fn trigger(self) -> Rect {
        let row = shape::row(self.panel, self.top + DISCLOSURE_TOP);
        Rect::xywh(row.origin.x, row.origin.y, row.size.x, DISCLOSURE_H)
    }

    pub(super) fn field(self) -> Option<Rect> {
        self.profile.expanded.then(|| {
            let button = self.trigger();
            Rect::xywh(
                button.origin.x,
                button.origin.y + button.size.y + GAP,
                button.size.x,
                ROWS as f32 * LINE_H + 2.0 * FIELD_PAD_Y,
            )
        })
    }

    pub(crate) fn input(self) -> Option<(PropertyFocus, Rect)> {
        self.field()
            .filter(|_| self.profile.editable)
            .map(|rect| (FIELD, rect))
    }

    pub(crate) fn bottom(self) -> f32 {
        if let Some(note) = self.field() {
            note.origin.y + note.size.y + BODY_TAIL
        } else {
            let button = self.trigger();
            button.origin.y + button.size.y + 8.0
        }
    }
}

pub(crate) fn section(
    panel: Rect,
    visible: crate::widgets::property_panel_layout::VisibleSections,
) -> Option<Section> {
    use crate::widgets::property_panel_inputs as inputs;
    let profile = visible.path_context?;
    let top = panel.origin.y
        + inputs::TAB_HEIGHT
        + inputs::HEADER_HEIGHT
        + if visible.create_component {
            inputs::create_component_block_height(visible.component_button)
        } else {
            0.0
        }
        + visible.variant_rows.height();
    Some(Section {
        panel,
        top,
        profile,
    })
}

pub(super) fn trigger_label(locale: Locale) -> &'static str {
    shape_style::control_text(locale, "Context", "上下文")
}

pub(super) fn input_label(locale: Locale) -> &'static str {
    shape_style::control_text(locale, "Context information", "上下文信息")
}

pub(super) fn paint(
    cx: &mut PaintCx<'_>,
    panel: &PropertyPanel,
    section: Section,
    edit: &EditContext<'_>,
) {
    let profile = section.profile;
    let mut theme: Theme = panel.theme;
    shape_paint::style_theme(&mut theme);
    shape_paint::divider(cx, &theme, section.panel, section.top);
    let trigger = section.trigger();
    shape_paint::text(
        cx,
        trigger,
        trigger_label(panel.locale),
        0.0,
        11.0,
        theme.foreground,
    );
    let icon = shape::trailing(section.panel, trigger.origin.y - 1.0, 0);
    shape_paint::button_icon(
        cx,
        &theme,
        icon,
        if profile.expanded {
            Icon::ChevronUp
        } else {
            Icon::ChevronDown
        },
        true,
    );
    if profile.focused {
        cx.backend
            .stroke_round_rect(trigger, 4.0, theme.primary, 1.0);
    }
    if let Some(rect) = section.field() {
        let mut saved = TextInputState::with_text(panel.shape_context.as_str());
        saved.set_caret(0, edit.now_ms);
        let draft = edit.input_at(FIELD).filter(|_| profile.editable);
        shape_paint::surface(cx, &theme, rect);
        if draft.is_some() {
            cx.backend.stroke_round_rect(rect, 6.0, theme.primary, 1.5);
        }
        let mut backend = crate::widgets::text_input_backend::BaselineAdjustingBackend {
            inner: cx.backend,
            baseline_delta_y: FONT,
        };
        TextArea {
            state: draft.unwrap_or(&saved),
            placeholder: input_label(panel.locale),
            focused: draft.is_some(),
            font_size: FONT,
            now_ms: edit.now_ms,
            pad_x: PAD_X,
            max_visible_lines: ROWS,
        }
        .paint(
            &mut backend,
            rect,
            &crate::widgets::button::tokens_from_theme(&theme),
        );
    }
}

pub(crate) fn insert(state: &mut EditorState, text: &str, now: u64) -> Option<bool> {
    if !text_active(state) {
        return None;
    }
    let normalized: String = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|ch| *ch == '\n' || *ch == '\t' || !ch.is_control())
        .collect();
    if normalized.is_empty() {
        return Some(false);
    }
    state.ui.property_input.insert_str(&normalized, now);
    op_editor_core::host_keyboard_transitions::mirror_property_input_legacy(state, false, now);
    Some(true)
}

#[path = "path_context_input.rs"]
pub(crate) mod input;
