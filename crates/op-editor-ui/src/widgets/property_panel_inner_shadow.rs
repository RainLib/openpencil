//! Floating, selection-owned Inspector card. The same physical layout drives
//! paint, pointer input and accessibility on both widget hosts.

use op_editor_core::inner_shadow::{
    self as model, ColorField, EffectBlendPicker as BlendPicker, EffectInspectorKind as Kind,
    EffectTypePicker as Picker,
};
use op_editor_core::{EditorState, EffectField, PropertyFocus};

use super::editor_navigation_host::NavigationHost;
use super::press_flow::{property_panel_rect, PropertyOverlayPress};
use super::{draw_icon, Icon, PaintCx, PropertyPanel, PropertyPanelAction as A};
use crate::{Color, Point2D, Rect, TextLayout, Theme};

#[path = "property_panel_inner_shadow_accessibility.rs"]
pub(crate) mod accessibility;
#[path = "property_panel_inner_shadow_blend.rs"]
pub(crate) mod blend_picker;
#[path = "property_panel_inner_shadow_keyboard.rs"]
mod keyboard;
#[path = "property_panel_effect_shader.rs"]
pub(crate) mod shader_card;
#[path = "property_panel_effect_shader_color.rs"]
pub(crate) mod shader_color;
#[path = "property_panel_effect_shader_geometry.rs"]
mod shader_geometry;
#[path = "property_panel_effect_shader_image.rs"]
mod shader_image;
#[path = "property_panel_effect_shader_input.rs"]
pub(crate) mod shader_input;
#[path = "property_panel_effect_shader_loaded.rs"]
mod shader_loaded;
#[path = "property_panel_effect_shader_range.rs"]
pub(crate) mod shader_range;
pub use shader_color::{
    cancel_shader_gesture, covers as shader_color_covers, finish_shader_gesture,
    move_shader_gesture,
};
#[path = "property_panel_effect_shader_source.rs"]
mod shader_source;
pub use shader_source::*;
#[path = "property_panel_inner_shadow_type_picker.rs"]
pub(crate) mod type_picker;

pub(crate) use keyboard::key;
pub use keyboard::tab;

const WIDTH: f32 = 262.0;
const SHADOW_HEIGHT: f32 = 157.0;
const BLUR_HEIGHT: f32 = 97.0;
const HEADER_HEIGHT: f32 = 49.0;
const GAP: f32 = 5.0;
const EDGE: f32 = 8.0;
const PAD: f32 = 12.0;
const FIELD_HEIGHT: f32 = 24.0;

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
const RADIUS: Field = Field::Scalar(EffectField::Radius);
const FIELDS: [Field; 5] = [HEX, OPACITY, X, Y, BLUR];

fn has_shadow_fields(kind: Kind) -> bool {
    matches!(kind, Kind::InnerShadow | Kind::DropShadow)
}

fn fields(kind: Kind) -> &'static [Field] {
    match kind {
        Kind::InnerShadow | Kind::DropShadow => &FIELDS,
        Kind::LayerBlur | Kind::BackgroundBlur => &[RADIUS],
        Kind::Shader => &[],
    }
}

impl Field {
    fn text_inset(self) -> f32 {
        match self {
            X | Y | BLUR | RADIUS => 24.0,
            _ => 6.0,
        }
    }

    fn value(self, state: &EditorState) -> Option<String> {
        Some(match self {
            Self::Color(field) => model::color_value(field, model::shadow(state)?),
            Self::Scalar(field) => model::param(state, field)?.to_string(),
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
            value: model::param(state, field)?,
        })
    }

    fn focus(self, state: &mut EditorState, now: u64) -> bool {
        let Some(value) = self.value(state) else {
            return false;
        };
        clear_header_focus(state);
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
    kind: Kind,
    bottom: f32,
    viewport: (f32, f32),
    composer: Option<Rect>,
    empty_shader: bool,
}

fn bottom_above_composer(height: f32, composer: Option<Rect>, x: f32, width: f32) -> f32 {
    composer
        .filter(|dock| x + width > dock.origin.x && x < dock.origin.x + dock.size.x)
        .map_or(height - EDGE, |dock| {
            (height - EDGE).min(dock.origin.y - GAP)
        })
}

impl Layout {
    fn new(
        rail: Rect,
        row: Rect,
        (w, h): (f32, f32),
        composer: Option<Rect>,
        kind: Kind,
        empty_shader: bool,
    ) -> Option<Self> {
        let top = super::TOP_BAR_HEIGHT + EDGE;
        let shader = kind == Kind::Shader;
        let (width, gap) = if shader {
            (shader_geometry::WIDTH, shader_geometry::RAIL_GAP)
        } else {
            (WIDTH, GAP)
        };
        let width = width.min(w - EDGE * 2.0);
        if width < 192.0 {
            return None;
        }
        let x = (rail.origin.x - gap - width).clamp(EDGE, w - width - EDGE);
        let (bottom, y, height) = if shader {
            // Unlike the smaller effect cards, the Shader surface paints
            // above the composer and top chrome in a compact editor.
            let (y, height) = shader_geometry::place_vertically(
                row,
                h,
                shader_card::content_height(empty_shader),
                empty_shader,
            )?;
            (
                shader_geometry::preferred_bottom(h, empty_shader),
                y,
                height,
            )
        } else {
            let bottom = bottom_above_composer(h, composer, x, width);
            let height = if has_shadow_fields(kind) {
                SHADOW_HEIGHT
            } else {
                BLUR_HEIGHT
            };
            if bottom < top + height {
                return None;
            }
            let y = (row.origin.y + (row.size.y - height) * 0.5).clamp(top, bottom - height);
            (bottom, y, height)
        };
        Some(Self {
            bounds: Rect::xywh(x, y, width, height),
            kind,
            bottom,
            viewport: (w, h),
            composer,
            empty_shader,
        })
    }

    fn for_panel(
        state: &EditorState,
        panel: &PropertyPanel,
        rail: Rect,
        size: (f32, f32),
    ) -> Option<Self> {
        let index = model::index(state)?;
        let kind = model::kind(state)?;
        let row = row_rect(panel, rail, index)?;
        let clip = body_clip(panel, rail);
        if !clip.contains(center(row)) {
            return None;
        }
        let layout = Self::new(
            rail,
            row,
            size,
            super::editor_workspace::canvas_composer_rect(state, size.0, size.1),
            kind,
            kind == Kind::Shader && shader_card::empty(state),
        )?;
        Some(if kind == Kind::Shader && !layout.empty_shader {
            shader_loaded::fit(state, layout, row)
        } else {
            layout
        })
    }

    fn trigger(self) -> Rect {
        // A four-pixel gap separates the type and 24-pixel blend controls.
        let inset = if self.kind == Kind::Shader {
            shader_geometry::INSET
        } else {
            PAD
        };
        let trailing = if has_shadow_fields(self.kind) {
            28.0
        } else {
            0.0
        };
        Rect::xywh(
            self.bounds.origin.x + inset,
            self.bounds.origin.y + inset,
            self.bounds.size.x - 2.0 * inset - trailing,
            FIELD_HEIGHT,
        )
    }

    fn blend_trigger(self) -> Option<Rect> {
        has_shadow_fields(self.kind).then_some(Rect::xywh(
            self.bounds.origin.x + self.bounds.size.x - PAD - FIELD_HEIGHT,
            self.bounds.origin.y + PAD,
            FIELD_HEIGHT,
            FIELD_HEIGHT,
        ))
    }

    fn field(self, field: Field) -> Rect {
        let x = self.bounds.origin.x + 72.0;
        let y = self.bounds.origin.y + 61.0;
        let right = self.bounds.origin.x + self.bounds.size.x - PAD;
        let alpha = (right - x) * 56.0 / 178.0;
        let half = (right - x - 6.0) * 0.5;
        match field {
            HEX => Rect::xywh(x + 22.0, y, right - alpha - x - 23.0, FIELD_HEIGHT),
            OPACITY => Rect::xywh(right - alpha, y, alpha, FIELD_HEIGHT),
            X => Rect::xywh(x, y + 30.0, half, FIELD_HEIGHT),
            Y => Rect::xywh(x + half + 6.0, y + 30.0, half, FIELD_HEIGHT),
            BLUR => Rect::xywh(x, y + 60.0, right - x, FIELD_HEIGHT),
            RADIUS => Rect::xywh(x, y, right - x, FIELD_HEIGHT),
            _ => unreachable!("only the authored effect fields are laid out"),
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

fn layout_at(state: &EditorState, size: (f32, f32)) -> Option<Layout> {
    model::index(state)?;
    let panel = PropertyPanel::for_selection(state)?;
    Layout::for_panel(
        state,
        &panel,
        property_panel_rect(state, size.0, size.1),
        size,
    )
}

fn clear_header_focus(state: &mut EditorState) {
    type_picker::set(state, Picker::Idle);
    blend_picker::set(state, BlendPicker::Idle);
}

fn take_header_focus(state: &mut EditorState) {
    shader_card::clear_focus(state);
    let ui = &mut state.editor_ui;
    ui.editor_chrome_motion.keyboard_focus = None;
    ui.editor_menus.returned_focus = None;
    ui.pinned_chat_header.focus = None;
    ui.pinned_composer_action_focused = false;
    ui.run_settings.focus = None;
    ui.run_settings.keyboard_focus = false;
    ui.composer_model_focus = None;
}

pub(crate) fn hover(host: &mut (impl NavigationHost + ?Sized), point: Point2D) -> Option<bool> {
    if let Some(changed) =
        blend_picker::hover(host, point).or_else(|| type_picker::hover(host, point))
    {
        return Some(changed);
    }
    let (w, h, now) = host.navigation_metrics();
    let state = host.navigation_state();
    let layout = shader_layout_at(state, (w, h), now)?;
    let over_color = shader_color::covers(state, (w, h), point, now);
    let changed = !over_color && shader_card::hover(state, layout, point);
    if over_color || layout.bounds.contains(point) {
        Some(changed)
    } else {
        if changed {
            host.navigation_invalidate();
        }
        None
    }
}

fn shader_layout_at(state: &EditorState, size: (f32, f32), now: u64) -> Option<Layout> {
    if model::kind(state) != Some(Kind::Shader) || super::editor_menus::higher_surface(state, now) {
        return None;
    }
    layout_at(state, size)
}

/// Visible Shader chrome has first refusal over the base composer, status
/// pill and top bar, while their open menus keep their existing priority.
pub(crate) fn shader_covers_chrome(
    state: &EditorState,
    size: (f32, f32),
    point: Point2D,
    now: u64,
) -> bool {
    if state.editor_ui.composer_context_focus.open() || state.editor_ui.chat_model_picker.open {
        return false;
    }
    shader_layout_at(state, size, now).is_some_and(|layout| {
        layout.bounds.contains(point)
            || type_picker::open_menu(state, layout).is_some_and(|menu| menu.bounds.contains(point))
    }) || shader_color::covers(state, size, point, now)
}

pub(crate) fn scroll_shader(
    state: &mut EditorState,
    point: Point2D,
    delta: f32,
    size: (f32, f32),
    now: u64,
) -> Option<bool> {
    let layout = shader_layout_at(state, size, now)?;
    if shader_color::covers(state, size, point, now) {
        return Some(false);
    }
    if !layout.bounds.contains(point) {
        return None;
    }
    Some(
        model::shader_color(state).is_none()
            && delta.is_finite()
            && type_picker::open_menu(state, layout).is_none()
            && shader_card::scroll(state, layout, delta),
    )
}

/// Shared host wheel tier must not scroll the canvas through the list.
pub fn type_menu_covers(state: &EditorState, size: (f32, f32), point: Point2D, now: u64) -> bool {
    type_picker::covers(state, size, point, now) || shader_color::covers(state, size, point, now)
}

pub fn requests_add(action: &A) -> bool {
    matches!(
        action,
        A::AddEffect(
            super::property_panel::EffectKind::InnerShadow
                | super::property_panel::EffectKind::ShaderCustom
        )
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
    if super::editor_menus::higher_surface(state, panel.now_ms) {
        return;
    }
    let Some(layout) = Layout::for_panel(state, panel, rail, size) else {
        return;
    };
    let bounds = layout.bounds;
    let shader_theme;
    let theme = if layout.kind == Kind::Shader {
        shader_theme = shader_card::palette(&panel.theme);
        &shader_theme
    } else {
        &panel.theme
    };
    let (x, y) = (bounds.origin.x, bounds.origin.y);
    cx.backend.fill_round_rect(bounds, 8.0, theme.popover);
    cx.backend.stroke_round_rect(bounds, 8.0, theme.border, 1.0);
    type_picker::paint(cx, state, theme, layout);
    blend_picker::paint_trigger(cx, state, theme, layout);
    if bounds.size.y > HEADER_HEIGHT {
        cx.backend.stroke_line(
            Point2D::new(x + 1.0, y + 48.0),
            Point2D::new(x + bounds.size.x - 1.0, y + 48.0),
            theme.border,
            1.0,
        );
    }
    for &field in fields(layout.kind) {
        let title = match field {
            HEX => Some("effects.color"),
            X => Some("effects.offset"),
            BLUR | RADIUS => Some("effects.blur"),
            _ => None,
        };
        if let Some(title) = title {
            label(
                cx,
                tr(state, title),
                x + PAD,
                layout.field(field).origin.y + 15.0,
                theme.muted_foreground,
            );
        }
        paint_field(cx, state, theme, layout, field, panel.now_ms);
    }
    if has_shadow_fields(layout.kind) {
        paint_swatch(cx, state, theme, layout);
    }
    if layout.kind == Kind::Shader {
        shader_card::paint(cx, state, theme, layout, panel.now_ms);
    }
    type_picker::paint_menu(cx, state, theme, layout);
    blend_picker::paint_menu(cx, state, theme, layout);
}

fn paint_swatch(cx: &mut PaintCx<'_>, state: &EditorState, theme: &Theme, layout: Layout) {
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
    if matches!(field, BLUR | RADIUS) {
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
    clear_header_focus(state);
    true
}

pub fn press(
    host: &mut (impl NavigationHost + ?Sized),
    size: (f32, f32),
    point: Point2D,
) -> Option<PropertyOverlayPress> {
    shader_range::finish(host);
    host.navigation_state().ui.inner_shadow_inspector.as_ref()?;
    if model::discard_if_stale(host.navigation_state()) {
        host.navigation_invalidate();
        return None;
    }
    let (_, _, now) = host.navigation_metrics();
    if shader_color::press(host.navigation_state(), size, point, now) {
        host.navigation_invalidate();
        return Some(PropertyOverlayPress::Swallow);
    }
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
    if layout.kind == Kind::Shader
        && type_picker::open_menu(state, layout).is_none()
        && shader_card::press_focused(state, layout, point, now)
    {
        host.navigation_invalidate();
        return Some(PropertyOverlayPress::Swallow);
    }
    let shader_hit = (layout.kind == Kind::Shader)
        .then(|| shader_input::hit(state, layout, point))
        .flatten();
    let shader_target = (layout.kind == Kind::Shader)
        .then(|| shader_input::BlurScope::capture(state))
        .flatten();
    host.navigation_blur();
    let state = host.navigation_state();
    if layout.kind == Kind::Shader && !shader_target.is_some_and(|target| target.allows(state)) {
        return Some(PropertyOverlayPress::Swallow);
    }
    let picker_press = if blend_picker::open_menu(state, layout).is_some() {
        blend_picker::press(state, layout, point)
    } else {
        type_picker::press(state, layout, size, point)
            .or_else(|| blend_picker::press(state, layout, point))
    };
    if let Some(press) = picker_press {
        host.navigation_invalidate();
        return Some(press);
    }
    if layout.bounds.contains(point) {
        if layout.kind == Kind::Shader {
            shader_card::press(host, layout, shader_hit, point, now);
            host.navigation_invalidate();
            return Some(PropertyOverlayPress::Swallow);
        }
        if has_shadow_fields(layout.kind) && layout.swatch().contains(point) {
            open_swatch(state, layout);
        } else if let Some(field) = fields(layout.kind)
            .iter()
            .copied()
            .find(|field| layout.field(*field).contains(point))
        {
            clear_header_focus(state);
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

pub(crate) fn ime_rect(state: &EditorState, w: f32, h: f32) -> Option<Rect> {
    let kind = model::kind(state)?;
    let layout = layout_at(state, (w, h))?;
    if kind == Kind::Shader {
        return shader_color::ime_rect(state, layout)
            .or_else(|| shader_card::ime_rect(state, layout));
    }
    let field = fields(kind)
        .iter()
        .copied()
        .find(|field| field.focused(state))?;
    let rect = layout.field(field);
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
    let Some(kind) = model::kind(state) else {
        return false;
    };
    let Some(field) = fields(kind)
        .iter()
        .copied()
        .find(|&field| field != HEX && field.focused(state))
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
