//! Appearance for the measured, untransformed horizontal Path subset.

use super::{shape, shape_paint as paint, shape_style, PropertyPanel, PropertyPanelAction as A};
use crate::widgets::{
    icons::Icon, property_panel_collab, property_panel_compositing as compositing,
    property_panel_sections::EditContext, text_metrics, PaintCx,
};
use crate::Rect;
use op_editor_core::{
    property_panel_state::{InspectorDisclosure, PathAppearanceButton as Button},
    CollabEditSource, CollabGateAction, EditorState, PenNodeExt, PropertyFocus,
};

const EYE_INSET: f32 = 8.0;
const FIELD_INSET: f32 = EYE_INSET + shape::ROW + 5.0;
const TAIL: f32 = 15.0;
pub(super) const OPACITY: PropertyFocus = PropertyFocus::Opacity;
pub(super) const VISIBILITY: A = A::Shape(shape::ShapeAction::ToggleVisibility);
pub(super) const DISCLOSURE: A =
    A::Shape(shape::ShapeAction::Toggle(InspectorDisclosure::Compositing));

#[derive(Debug, Clone, Copy)]
pub(crate) struct PathAppearance {
    pub(super) hidden: bool,
    pub(super) opacity_editable: bool,
    pub(super) visibility_editable: bool,
    pub(super) compositing_open: bool,
    compositing_editable: bool,
    focus: Option<Button>,
}

pub(super) fn default_open(state: &EditorState) -> bool {
    state.selected_node_blend_mode().is_some() || state.selected_node_mask_type().is_some()
}

/// Caller has already checked the shared R71 Path boundary.
pub(super) fn for_state(state: &EditorState) -> Option<PathAppearance> {
    let ui = &state.editor_ui;
    let anchor = &state.selection.anchor;
    let base = state.selected_node()?.base();
    if base.locked == Some(true) || ui.touch_chrome() {
        return None;
    }
    let allowed = |action| {
        state
            .gate_document_action(action, CollabEditSource::User)
            .is_ok()
    };
    let editable = state.is_editable(anchor);
    Some(PathAppearance {
        hidden: base.visible == Some(false),
        opacity_editable: editable
            && allowed(CollabGateAction::Document(
                OPACITY.collab_document_mutation(),
            )),
        visibility_editable: allowed(property_panel_collab::collab_gate_action(&VISIBILITY)),
        compositing_editable: editable
            && allowed(property_panel_collab::collab_gate_action(
                &A::SetNodeBlendMode(None),
            )),
        compositing_open: ui.inspector_sections.open_or(
            anchor,
            InspectorDisclosure::Compositing,
            default_open(state),
        ),
        focus: ui.path_appearance_focus.as_ref().and_then(|(id, button)| {
            (id == anchor
                && state.ui.property_focus.is_none()
                && !state.chat.focused
                && super::path_alignment::available(state))
            .then_some(*button)
        }),
    })
}

pub(super) fn for_selection(state: &EditorState) -> Option<PathAppearance> {
    super::path_alignment::for_selection(state)?;
    for_state(state)
}

pub(super) fn remember_focus(state: &mut EditorState, button: Button) {
    state.editor_ui.path_appearance_focus = Some((state.selection.anchor.clone(), button));
}

#[derive(Clone, Copy)]
pub(crate) struct Section {
    panel: Rect,
    top: f32,
    profile: PathAppearance,
}

impl Section {
    pub(crate) fn new(panel: Rect, top: f32, profile: PathAppearance) -> Self {
        Self {
            panel,
            top,
            profile,
        }
    }

    fn eye(self) -> Rect {
        shape::trailing(self.panel, self.top + EYE_INSET, 0)
    }

    fn fields(self) -> [Rect; 2] {
        shape::halves(self.panel, self.top + FIELD_INSET)
    }

    pub(crate) fn input(self) -> Option<(PropertyFocus, Rect)> {
        self.profile
            .opacity_editable
            .then(|| (OPACITY, self.fields()[0]))
    }

    fn compositing_row(self) -> Option<f32> {
        self.profile
            .compositing_open
            .then_some(self.top + FIELD_INSET + shape::ROW + compositing::COMPOSITING_ROW_GAP)
    }

    pub(crate) fn bottom(self) -> f32 {
        self.top
            + FIELD_INSET
            + shape::ROW
            + TAIL
            + if self.profile.compositing_open {
                compositing::COMPOSITING_ROW_HEIGHT
            } else {
                0.0
            }
    }

    pub(crate) fn push_actions(self, out: &mut Vec<(A, Rect)>) {
        if self.profile.visibility_editable {
            out.push((VISIBILITY, self.eye()));
        }
        out.push((DISCLOSURE, self.fields()[1]));
        if let Some(y) = self
            .compositing_row()
            .filter(|_| self.profile.compositing_editable)
        {
            out.extend(
                compositing::node_trigger_rects(self.panel.origin.x, y, self.panel.size.x)
                    .map(|(target, rect)| (A::ToggleCompositingPicker(target), rect)),
            );
        }
    }

    fn for_panel(panel: &PropertyPanel, rect: Rect) -> Option<Self> {
        let profile = panel.path_appearance?;
        // Recover the section anchor from the same walker the hit-test and
        // compositing popup use. Do not duplicate the preceding sections.
        let incoming = super::super::property_panel_layout::action_button_rects(
            rect,
            panel.visible_sections(),
            &panel.snapshot.effects,
            &panel.snapshot.fills,
            &panel.snapshot.interactions,
        );
        let (_, trigger) = incoming
            .into_iter()
            .find(|(action, _)| *action == DISCLOSURE)?;
        Some(Self::new(rect, trigger.origin.y - FIELD_INSET, profile))
    }
}

fn details_label(panel: &PropertyPanel, separator: &str) -> String {
    format!(
        "{}{separator}{}",
        op_i18n::translate(panel.locale, "layer.blendMode"),
        op_i18n::translate(panel.locale, "layer.maskType")
    )
}

pub(super) fn paint(
    cx: &mut PaintCx<'_>,
    panel: &PropertyPanel,
    section: Section,
    edit: &EditContext<'_>,
) {
    let mut theme = panel.theme;
    paint::style_theme(&mut theme);
    let profile = section.profile;
    paint::divider(cx, &theme, section.panel, section.top);
    paint::header_label(
        cx,
        &theme,
        section.panel,
        section.top,
        shape_style::control_text(panel.locale, "Appearance", "外观"),
    );
    let eye = section.eye();
    paint::button_icon(
        cx,
        &theme,
        eye,
        if profile.hidden {
            Icon::EyeOff
        } else {
            Icon::Eye
        },
        profile.visibility_editable,
    );
    let [opacity, details] = section.fields();
    let value = crate::util::format_panel_number(panel.snapshot.opacity_percent);
    if profile.opacity_editable {
        paint::compact_field(cx, &theme, edit, OPACITY, opacity, "◩", &value, 24.0);
    } else {
        let muted = theme.muted_foreground.with_alpha(0.64);
        cx.backend
            .fill_round_rect(opacity, 6.0, theme.muted.with_alpha(0.62));
        paint::text(cx, opacity, "◩", 8.0, 11.0, muted);
        paint::text(cx, opacity, &value, 24.0, 11.0, muted);
    }
    paint::surface(cx, &theme, details);
    let label = text_metrics::fit_chrome(
        cx.backend,
        &details_label(panel, "/"),
        details.size.x - 26.0,
        11.0,
    );
    paint::text(cx, details, &label, 8.0, 11.0, theme.foreground);
    let arrow = if profile.compositing_open {
        Icon::ChevronUp
    } else {
        Icon::ChevronDown
    };
    crate::widgets::icons::draw_icon(
        cx.backend,
        arrow,
        details.origin + crate::Point2D::new(details.size.x - 18.0, 6.0),
        12.0,
        theme.muted_foreground,
        1.4,
    );
    let focus_rect = match profile.focus {
        Some(Button::Visibility) if profile.visibility_editable => Some(eye),
        Some(Button::Compositing) => Some(details),
        _ => None,
    };
    if let Some(rect) = focus_rect {
        cx.backend.stroke_round_rect(rect, 6.0, theme.primary, 1.0);
    }
    if let Some(y) = section.compositing_row() {
        compositing::paint_node_triggers_with_editability(
            cx,
            &theme,
            &panel.snapshot,
            panel.locale,
            section.panel.origin.x,
            y,
            section.panel.size.x,
            profile.compositing_editable,
        );
    }
    paint::divider(cx, &theme, section.panel, section.bottom());
}

pub(crate) fn focused_input_rect(panel: &PropertyPanel, scrolled: Rect) -> Option<Rect> {
    Section::for_panel(panel, scrolled)?
        .input()
        .map(|(_, rect)| rect)
}

/// Merely traversing this field must not materialize an absent value or
/// replace a bound expression with the rounded value shown in the editor.
pub(crate) fn unchanged_draft(state: &EditorState, focus: PropertyFocus, draft: &str) -> bool {
    if focus != OPACITY || for_selection(state).is_none() {
        return false;
    }
    let Some(panel) = PropertyPanel::for_selection(state) else {
        return false;
    };
    let shown = crate::util::format_panel_number(panel.snapshot.opacity_percent);
    draft
        .trim()
        .parse::<f32>()
        .ok()
        .is_some_and(|value| Ok(value) == shown.parse::<f32>())
}

#[path = "path_appearance_input.rs"]
pub(crate) mod input;
