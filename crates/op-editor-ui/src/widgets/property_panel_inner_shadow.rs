//! Floating, selection-owned Inspector card. The same physical layout drives
//! paint, pointer input and accessibility on both widget hosts.

use op_editor_core::inner_shadow::{self as model, ColorField};
use op_editor_core::{EditorState, EffectField, PropertyFocus};

use super::editor_navigation_host::NavigationHost;
use super::press_flow::{property_panel_rect, PropertyOverlayPress};
use super::{draw_icon, Icon, PaintCx, PropertyPanel, PropertyPanelAction as A};
use crate::{Color, Point2D, Rect, TextLayout, Theme};

#[path = "property_panel_inner_shadow_accessibility.rs"]
pub(crate) mod accessibility;

const WIDTH: f32 = 262.0;
const HEIGHT: f32 = 157.0;
const GAP: f32 = 5.0;
const EDGE: f32 = 8.0;
const PAD: f32 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Color(ColorField),
    Scalar(EffectField),
}

const HEX: Field = Field::Color(ColorField::Hex);
const OPACITY: Field = Field::Color(ColorField::Opacity);
const X: Field = Field::Scalar(EffectField::OffsetX);
const Y: Field = Field::Scalar(EffectField::OffsetY);
const BLUR: Field = Field::Scalar(EffectField::Blur);
const FIELDS: [Field; 5] = [HEX, OPACITY, X, Y, BLUR];

impl Field {
    fn text_inset(self) -> f32 {
        match self {
            X | Y | BLUR => 24.0,
            _ => 6.0,
        }
    }

    fn value(self, state: &EditorState) -> Option<String> {
        let shadow = model::shadow(state)?;
        Some(match self {
            Self::Color(field) => model::color_value(field, shadow),
            Self::Scalar(field) => model::scalar(shadow, field)?.to_string(),
        })
    }

    fn focused(self, state: &EditorState) -> bool {
        match self {
            Self::Color(field) => {
                state.ui.property_focus == Some(PropertyFocus::InnerShadowColor(field))
            }
            Self::Scalar(field) => state.editor_ui.effect_param_focus.is_some_and(|focus| {
                focus.field == field && model::index(state) == Some(focus.effect)
            }),
        }
    }

    fn action(self, state: &EditorState) -> Option<A> {
        let Self::Scalar(field) = self else {
            return None;
        };
        Some(A::FocusEffectParam {
            effect: model::index(state)?,
            field,
            value: model::scalar(model::shadow(state)?, field)?,
        })
    }

    fn focus(self, state: &mut EditorState, now: u64) -> bool {
        let Some(value) = self.value(state) else {
            return false;
        };
        match self {
            Self::Color(field) => {
                super::property_panel_commit::seed_workspace_input(
                    state,
                    PropertyFocus::InnerShadowColor(field),
                    value,
                    now,
                );
                state.ui.property_input.select_all();
                state.ui.property_draft_select_all = true;
            }
            Self::Scalar(_) => {
                let Some(A::FocusEffectParam {
                    effect,
                    field,
                    value,
                }) = self.action(state)
                else {
                    return false;
                };
                super::property_panel_dispatch::focus_effect_param(
                    state, effect, field, value, now,
                );
            }
        }
        true
    }
}

#[derive(Clone, Copy)]
struct Layout {
    bounds: Rect,
}

impl Layout {
    fn new(rail: Rect, row: Rect, (w, h): (f32, f32), composer: Option<Rect>) -> Option<Self> {
        let top = super::TOP_BAR_HEIGHT + EDGE;
        let width = WIDTH.min(w - EDGE * 2.0);
        if width < 192.0 {
            return None;
        }
        let x = (rail.origin.x - GAP - width).clamp(EDGE, w - width - EDGE);
        let bottom = composer
            .filter(|dock| x + width > dock.origin.x && x < dock.origin.x + dock.size.x)
            .map_or(h - EDGE, |dock| (h - EDGE).min(dock.origin.y - GAP));
        if bottom < top + HEIGHT {
            return None;
        }
        // Keep every field outside the pinned composer's separate pointer tier.
        let y = (row.origin.y + (row.size.y - HEIGHT) * 0.5).clamp(top, bottom - HEIGHT);
        Some(Self {
            bounds: Rect::xywh(x, y, width, HEIGHT),
        })
    }

    fn for_panel(
        state: &EditorState,
        panel: &PropertyPanel,
        rail: Rect,
        size: (f32, f32),
    ) -> Option<Self> {
        let index = model::index(state)?;
        let row = row_rect(panel, rail, index)?;
        let clip = body_clip(panel, rail);
        if !clip.contains(center(row)) {
            return None;
        }
        Self::new(
            rail,
            row,
            size,
            super::editor_workspace::canvas_composer_rect(state, size.0, size.1),
        )
    }

    fn field(self, field: Field) -> Rect {
        let x = self.bounds.origin.x + 72.0;
        let y = self.bounds.origin.y + 61.0;
        let right = self.bounds.origin.x + self.bounds.size.x - PAD;
        let alpha = (right - x) * 56.0 / 178.0;
        let half = (right - x - 6.0) * 0.5;
        match field {
            HEX => Rect::xywh(x + 22.0, y, right - alpha - x - 23.0, 24.0),
            OPACITY => Rect::xywh(right - alpha, y, alpha, 24.0),
            X => Rect::xywh(x, y + 30.0, half, 24.0),
            Y => Rect::xywh(x + half + 6.0, y + 30.0, half, 24.0),
            BLUR => Rect::xywh(x, y + 60.0, right - x, 24.0),
            _ => unreachable!("only the authored inner-shadow fields are laid out"),
        }
    }

    fn swatch(self) -> Rect {
        let r = self.field(HEX);
        Rect::xywh(r.origin.x - 22.0, r.origin.y, 22.0, r.size.y)
    }
}

fn center(rect: Rect) -> Point2D {
    rect.origin + rect.size * 0.5
}

fn body_clip(panel: &PropertyPanel, rail: Rect) -> Rect {
    let logical = panel.logical_rect(rail);
    panel.physical_rect(logical, panel.scrolling_viewport(logical))
}

fn row_rect(panel: &PropertyPanel, rail: Rect, index: usize) -> Option<Rect> {
    let logical = panel.logical_rect(rail);
    panel
        .popup_action_rects(logical)
        .into_iter()
        .find_map(|(action, rect)| {
            (action == A::OpenInnerShadow(index)).then(|| panel.physical_rect(logical, rect))
        })
}

pub fn requests_add(action: &A) -> bool {
    matches!(
        action,
        A::AddEffect(super::property_panel::EffectKind::InnerShadow)
    )
}

/// Adding a first shadow grows the inspector. Reveal only the minimum
/// amount needed if the new row is below (or above) its scroll clip.
pub fn reveal_added(host: &mut impl NavigationHost) {
    let (w, h, _) = host.navigation_metrics();
    reveal(host.navigation_state(), (w, h));
}

fn reveal(state: &mut EditorState, size: (f32, f32)) {
    let Some(index) = model::index(state) else {
        return;
    };
    let Some(panel) = PropertyPanel::for_selection(state) else {
        return;
    };
    let rail = property_panel_rect(state, size.0, size.1);
    let Some(row) = row_rect(&panel, rail, index) else {
        return;
    };
    let clip = body_clip(&panel, rail);
    let extra = if row.origin.y < clip.origin.y {
        row.origin.y - clip.origin.y - 4.0
    } else {
        (row.origin.y + row.size.y + 4.0 - clip.origin.y - clip.size.y).max(0.0)
    };
    if extra == 0.0 {
        return;
    }
    let offset = panel.physical_length(panel.effective_scroll(panel.logical_rect(rail)));
    state.editor_ui.property_panel_scroll.offset =
        (offset + extra).clamp(0.0, (panel.content_height(rail) - rail.size.y).max(0.0));
}

fn label(cx: &mut PaintCx<'_>, text: &str, x: f32, y: f32, color: Color) {
    cx.backend.draw_text(
        &TextLayout::single_run(text, "system-ui", 11.0, color.to_jian(), Point2D::ZERO),
        Point2D::new(x, y),
    );
}

fn tr(state: &EditorState, key: &'static str) -> &'static str {
    super::editor_state_ext::translate(&state.editor_ui, key)
}

pub(crate) fn paint(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    panel: &PropertyPanel,
    rail: Rect,
    size: (f32, f32),
) {
    let Some(layout) = Layout::for_panel(state, panel, rail, size) else {
        return;
    };
    let bounds = layout.bounds;
    let theme = &panel.theme;
    let (x, y) = (bounds.origin.x, bounds.origin.y);
    cx.backend.fill_round_rect(bounds, 8.0, theme.popover);
    cx.backend.stroke_round_rect(bounds, 8.0, theme.border, 1.0);
    draw_icon(
        cx.backend,
        Icon::SquareRoundCorner,
        Point2D::new(x + PAD, y + 17.0),
        14.0,
        theme.muted_foreground,
        1.3,
    );
    label(
        cx,
        tr(state, "effects.addInnerShadow"),
        x + 32.0,
        y + 27.0,
        theme.foreground,
    );
    cx.backend.stroke_line(
        Point2D::new(x + 1.0, y + 48.0),
        Point2D::new(x + bounds.size.x - 1.0, y + 48.0),
        theme.border,
        1.0,
    );
    for (field, title) in [
        (HEX, "effects.color"),
        (X, "effects.offset"),
        (BLUR, "effects.blur"),
    ] {
        label(
            cx,
            tr(state, title),
            x + PAD,
            layout.field(field).origin.y + 15.0,
            theme.muted_foreground,
        );
    }
    for field in FIELDS {
        paint_field(cx, state, theme, layout, field, panel.now_ms);
    }
    let swatch = layout.swatch();
    let ink = model::shadow(state)
        .and_then(|s| crate::util::parse_hex_color(&s.color))
        .unwrap_or(Color::BLACK);
    let tile = Rect::xywh(swatch.origin.x + 4.0, swatch.origin.y + 4.0, 16.0, 16.0);
    cx.backend.fill_round_rect(tile, 4.0, theme.background);
    cx.backend.fill_round_rect(tile, 4.0, ink);
    cx.backend
        .stroke_round_rect(tile, 4.0, theme.muted_foreground, 1.0);
}

fn paint_field(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    theme: &Theme,
    layout: Layout,
    field: Field,
    now: u64,
) {
    let r = layout.field(field);
    let fill = if field == HEX {
        let s = layout.swatch();
        Rect::xywh(s.origin.x, s.origin.y, s.size.x + r.size.x, r.size.y)
    } else {
        r
    };
    cx.backend.fill_round_rect(fill, 6.0, theme.muted);
    if field.focused(state) {
        crate::workspace_accessibility::paint_focus(cx.backend, r, 6.0, theme);
    }
    let y = r.origin.y + 16.0;
    let inset = field.text_inset();
    if let Some(prefix) = match field {
        X => Some("X"),
        Y => Some("Y"),
        _ => None,
    } {
        label(cx, prefix, r.origin.x + 8.0, y, theme.muted_foreground);
    }
    if field == BLUR {
        draw_icon(
            cx.backend,
            Icon::Focus,
            r.origin + Point2D::new(7.0, 6.0),
            12.0,
            theme.muted_foreground,
            1.2,
        );
    }
    if field == OPACITY {
        label(
            cx,
            "%",
            r.origin.x + r.size.x - 16.0,
            y,
            theme.muted_foreground,
        );
    }
    if field.focused(state) {
        let mut text = r;
        if field == OPACITY {
            text.size.x -= 18.0;
        }
        super::property_panel_text_input::paint_text_input_view_value(
            cx,
            theme,
            &state.ui.property_input,
            text,
            11.0,
            inset,
            y,
            now,
        );
    } else if let Some(value) = field.value(state) {
        label(cx, &value, r.origin.x + inset, y, theme.foreground);
    }
}

fn open_swatch(state: &mut EditorState, layout: Layout) -> bool {
    let Some(index) = model::index(state) else {
        return false;
    };
    use super::color_picker::PICKER_WIDTH;
    if !state.open_color_picker(
        op_editor_core::ui_draft::ColorTarget::EffectColor(index),
        center(layout.swatch()).y,
    ) {
        return false;
    }
    state.ui.color_picker.as_mut().unwrap().anchor_x =
        Some(layout.bounds.origin.x - PICKER_WIDTH - 12.0);
    true
}

pub fn press(
    host: &mut impl NavigationHost,
    size: (f32, f32),
    point: Point2D,
) -> Option<PropertyOverlayPress> {
    host.navigation_state().ui.inner_shadow_inspector.as_ref()?;
    if model::discard_if_stale(host.navigation_state()) {
        host.navigation_invalidate();
        return None;
    }
    let (_, _, now) = host.navigation_metrics();
    let state = host.navigation_state();
    let panel = PropertyPanel::for_selection(state)?;
    let rail = property_panel_rect(state, size.0, size.1);
    let action = panel.hit_test_action(rail, point);
    let Some(layout) = Layout::for_panel(state, &panel, rail, size) else {
        host.navigation_blur();
        model::close(host.navigation_state());
        host.navigation_invalidate();
        return None;
    };
    host.navigation_blur();
    let state = host.navigation_state();
    if layout.bounds.contains(point) {
        if layout.swatch().contains(point) {
            open_swatch(state, layout);
        } else if let Some(field) = FIELDS
            .into_iter()
            .find(|field| layout.field(*field).contains(point))
        {
            if let Some(action) = field.action(state) {
                return Some(PropertyOverlayPress::Action(action));
            }
            field.focus(state, now);
        }
        host.navigation_invalidate();
        return Some(PropertyOverlayPress::Swallow);
    }
    if action.as_ref().is_some_and(|a| {
        matches!(
            a,
            A::OpenInnerShadow(_)
                | A::ToggleEffectAddPicker
                | A::SetEffectVisible(..)
                | A::RemoveEffect(_)
                | A::MoveEffect { .. }
        )
    }) {
        return action.map(PropertyOverlayPress::Action);
    }
    model::close(state);
    Some(PropertyOverlayPress::Dismissed)
}

pub fn tab(host: &mut impl NavigationHost, backward: bool) -> bool {
    let (w, h, now) = host.navigation_metrics();
    let state = host.navigation_state();
    if model::index(state).is_none()
        || state.ui.color_picker.is_some()
        || super::editor_menus::higher_surface(state, now)
    {
        return false;
    }
    let rail = property_panel_rect(state, w, h);
    if !PropertyPanel::for_selection(state)
        .is_some_and(|panel| Layout::for_panel(state, &panel, rail, (w, h)).is_some())
    {
        return false;
    }
    let current = FIELDS
        .iter()
        .position(|field| field.focused(host.navigation_state()));
    let next = match (current, backward) {
        (Some(i), false) => (i + 1) % FIELDS.len(),
        (Some(i), true) => (i + FIELDS.len() - 1) % FIELDS.len(),
        (None, false) => 0,
        (None, true) => FIELDS.len() - 1,
    };
    host.navigation_blur();
    FIELDS[next].focus(host.navigation_state(), now);
    host.navigation_invalidate();
    true
}

pub(crate) fn ime_rect(state: &EditorState, w: f32, h: f32) -> Option<Rect> {
    let field = FIELDS.into_iter().find(|field| field.focused(state))?;
    let panel = PropertyPanel::for_selection(state)?;
    let rail = property_panel_rect(state, w, h);
    let rect = Layout::for_panel(state, &panel, rail, (w, h))?.field(field);
    Some(Rect::xywh(
        rect.origin.x + field.text_inset(),
        rect.origin.y,
        1.5,
        rect.size.y,
    ))
}

pub fn step(state: &mut EditorState, delta: f32, now: u64) -> bool {
    if state.ui.inner_shadow_inspector.is_none() {
        return false;
    }
    if model::discard_if_stale(state) {
        return true;
    }
    let Some(field) = [OPACITY, X, Y, BLUR]
        .into_iter()
        .find(|field| field.focused(state))
    else {
        return false;
    };
    let current = state
        .ui
        .property_input
        .text()
        .trim()
        .parse::<f32>()
        .ok()
        .filter(|n| n.is_finite())
        .or_else(|| field.value(state)?.parse().ok())
        .unwrap_or(0.0);
    let next = current + delta;
    match field {
        Field::Scalar(field) => {
            let effect = model::index(state).unwrap();
            model::commit_param(state, effect, field, next);
        }
        OPACITY => {
            model::commit_color(state, ColorField::Opacity, &next.to_string());
        }
        HEX => return false,
    }
    if let Some(value) = field.value(state) {
        state.ui.property_input.set_text(value);
        state.ui.property_input.touch(now);
        op_editor_core::host_keyboard_transitions::mirror_property_input_legacy(state, false, now);
    }
    true
}

#[cfg(test)]
#[path = "property_panel_inner_shadow_tests.rs"]
mod tests;
