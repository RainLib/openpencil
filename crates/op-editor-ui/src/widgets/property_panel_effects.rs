//! Compact Effects rows + the Effects add-menu.

use crate::theme::Theme;
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::property_panel::{EffectKind, EffectSummary, PropertyPanelAction};
use crate::widgets::property_panel_inputs::{
    paint_section_divider, paint_section_label_with_add, INPUT_RADIUS, PAD_X, SECTION_GAP,
};
use crate::widgets::property_panel_sections::{EditContext, PropertyLabels};
use crate::widgets::text_metrics;
use crate::widgets::PaintCx;
use crate::{Point2D, Rect, TextLayout};
use op_editor_core::inner_shadow::EffectInspectorKind as Kind;
use op_editor_core::PropertyFocus;

pub const EFFECT_ROW_HEIGHT: f32 = 36.0;
pub const EFFECT_ROW_GAP: f32 = 6.0;
const TOUCH_EFFECT_ACTION_SIZE: f32 = 30.0;

#[derive(Debug, Clone, Copy)]
pub struct EffectRowRects {
    pub row: Rect,
    pub slider: Rect,
    pub value: Rect,
    pub eye: Rect,
    pub remove: Rect,
}

pub fn effect_row_rects(x: f32, y: f32, width: f32, touch_controls: bool) -> EffectRowRects {
    let row = Rect::xywh(x + PAD_X, y, width - PAD_X * 2.0, EFFECT_ROW_HEIGHT);
    let action_size = if touch_controls {
        TOUCH_EFFECT_ACTION_SIZE
    } else {
        24.0
    };
    let action_y = y + (EFFECT_ROW_HEIGHT - action_size) / 2.0;
    let remove = Rect::xywh(
        row.origin.x + row.size.x - action_size - 2.0,
        action_y,
        action_size,
        action_size,
    );
    let eye = Rect::xywh(
        remove.origin.x - action_size - 2.0,
        action_y,
        action_size,
        action_size,
    );
    let value = Rect::xywh(eye.origin.x - 42.0, y + 4.0, 38.0, 28.0);
    let slider_h = if touch_controls { 30.0 } else { 20.0 };
    let slider = Rect::xywh(
        value.origin.x - 58.0,
        y + (EFFECT_ROW_HEIGHT - slider_h) / 2.0,
        54.0,
        slider_h,
    );
    EffectRowRects {
        row,
        slider,
        value,
        eye,
        remove,
    }
}

pub(crate) fn effect_order_rects(row: EffectRowRects) -> [Rect; 2] {
    let action = row.eye.size.x;
    let at = |index: f32| {
        Rect::xywh(
            row.eye.origin.x - (action + 2.0) * index,
            row.eye.origin.y,
            action,
            row.eye.size.y,
        )
    };
    [at(2.0), at(1.0)]
}

pub(crate) fn effect_name_rect(row: EffectRowRects) -> Rect {
    Rect::xywh(
        row.row.origin.x,
        row.row.origin.y,
        (row.eye.origin.x - row.row.origin.x - 2.0).max(0.0),
        row.row.size.y,
    )
}

pub(crate) fn inspector_kind(kind: EffectKind) -> Option<Kind> {
    Some(match kind {
        EffectKind::Shadow => Kind::DropShadow,
        EffectKind::InnerShadow => Kind::InnerShadow,
        EffectKind::LayerBlur => Kind::LayerBlur,
        EffectKind::BackgroundBlur => Kind::BackgroundBlur,
        EffectKind::ShaderCustom => Kind::Shader,
        // Presets keep their existing inline / ASCII-specific editors.
        _ => return None,
    })
}

pub(crate) fn effect_uses_full_name(effect: &EffectSummary, touch_controls: bool) -> bool {
    !touch_controls
        && !effect.kind.is_shader()
        && (effect.kind == EffectKind::InnerShadow || effect.focused_from_canvas)
}

pub(crate) fn effect_inspector_trigger(
    row: EffectRowRects,
    effect: &EffectSummary,
    touch_controls: bool,
) -> Option<Rect> {
    if touch_controls || inspector_kind(effect.kind).is_none() {
        return None;
    }
    if effect_uses_full_name(effect, touch_controls) {
        return Some(effect_name_rect(row));
    }
    let right = if effect.kind.is_shader() {
        effect_order_rects(row)[0].origin.x
    } else {
        row.slider.origin.x
    };
    let width = right - row.row.origin.x - 2.0;
    (width > 0.0).then_some(Rect::xywh(
        row.row.origin.x,
        row.row.origin.y,
        width,
        row.row.size.y,
    ))
}

/// The ASCII inspector shows the last-applied filter first. This is
/// presentation only: all actions retain the original render-stack index.
pub(crate) fn display_effects(
    effects: &[EffectSummary],
) -> impl Iterator<Item = (usize, &EffectSummary)> {
    let reversed = newest_first(effects);
    (0..effects.len()).map(move |row| {
        let index = if reversed {
            effects.len() - 1 - row
        } else {
            row
        };
        (index, &effects[index])
    })
}

fn newest_first(effects: &[EffectSummary]) -> bool {
    effects.iter().any(|effect| {
        matches!(
            effect.kind,
            EffectKind::ShaderAscii | EffectKind::ShaderAsciiMotion
        )
    })
}

pub(crate) fn effect_display_moves(effects: &[EffectSummary], index: usize) -> [Option<usize>; 2] {
    let before = index.checked_sub(1);
    let after = (index + 1 < effects.len()).then_some(index + 1);
    if newest_first(effects) {
        [after, before]
    } else {
        [before, after]
    }
}

pub fn slider_value(rect: Rect, x: f32) -> f32 {
    (((x - rect.origin.x) / rect.size.x).clamp(0.0, 1.0) * 100.0).round()
}

#[allow(clippy::too_many_arguments)]
pub fn paint_effects_section(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    labels: &PropertyLabels,
    effects: &[EffectSummary],
    edit: &EditContext<'_>,
    touch_controls: bool,
    x: f32,
    y: f32,
    width: f32,
) -> f32 {
    let mut row_y = paint_section_label_with_add(cx, theme, labels.effects, x, y, width);
    if effects.is_empty() {
        row_y += 8.0;
    } else {
        for (index, effect) in display_effects(effects) {
            paint_effect_row(
                cx,
                theme,
                labels,
                effect,
                index,
                effect_display_moves(effects, index),
                edit,
                touch_controls,
                x,
                row_y,
                width,
            );
            row_y += EFFECT_ROW_HEIGHT + EFFECT_ROW_GAP;
            super::property_panel_shader_body::paint_effect_inputs(
                cx,
                theme,
                edit,
                effect,
                index,
                Rect::xywh(x, row_y, width, 0.0),
            );
            row_y += super::property_panel_shader_body::effect_body_height(effect);
        }
    }
    paint_section_divider(cx, theme, x, row_y, width);
    row_y + SECTION_GAP
}

pub(crate) const EFFECT_ADD_MENU_ROWS: [(PropertyPanelAction, EffectKind); 8] = [
    (
        PropertyPanelAction::AddEffect(EffectKind::Shadow),
        EffectKind::Shadow,
    ),
    (
        PropertyPanelAction::AddEffect(EffectKind::InnerShadow),
        EffectKind::InnerShadow,
    ),
    (
        PropertyPanelAction::AddEffect(EffectKind::LayerBlur),
        EffectKind::LayerBlur,
    ),
    (
        PropertyPanelAction::AddEffect(EffectKind::BackgroundBlur),
        EffectKind::BackgroundBlur,
    ),
    (
        PropertyPanelAction::AddEffect(EffectKind::ShaderAscii),
        EffectKind::ShaderAscii,
    ),
    (
        PropertyPanelAction::AddEffect(EffectKind::ShaderAsciiMotion),
        EffectKind::ShaderAsciiMotion,
    ),
    (
        PropertyPanelAction::AddEffect(EffectKind::ShaderDispersion),
        EffectKind::ShaderDispersion,
    ),
    (
        PropertyPanelAction::AddEffect(EffectKind::ShaderGlass),
        EffectKind::ShaderGlass,
    ),
];

pub(crate) const EFFECT_ADD_MENU_ROW_H: f32 = 30.0;
pub(crate) const EFFECT_ADD_MENU_W: f32 = 160.0;

pub(super) fn add_effect(state: &mut op_editor_core::EditorState, kind: EffectKind) {
    op_editor_core::inner_shadow::close(state);
    match kind {
        EffectKind::Shadow => {
            state.add_drop_shadow_to_selected();
        }
        EffectKind::InnerShadow => {
            if state.add_inner_shadow_to_selected() {
                let index =
                    op_editor_core::fills::node_effects(state.selected_node().unwrap()).len() - 1;
                op_editor_core::inner_shadow::open(state, index);
            }
        }
        EffectKind::LayerBlur => {
            state.add_layer_blur_to_selected();
        }
        EffectKind::BackgroundBlur => {
            state.add_background_blur_to_selected();
        }
        EffectKind::ShaderAscii => {
            state.add_selected_shader_effect("shader_ascii");
        }
        EffectKind::ShaderAsciiMotion => {
            super::property_panel::ascii_motion::apply(state, &PropertyPanelAction::AddEffect(kind))
        }
        EffectKind::ShaderDispersion => {
            state.add_selected_shader_effect("shader_dispersion");
        }
        EffectKind::ShaderGlass => {
            state.add_selected_shader_effect("shader_glass");
        }
        EffectKind::ShaderCustom => {}
    }
    state.editor_ui.close_effect_add_picker();
}

#[derive(Clone, Copy)]
pub(crate) struct EffectAddOptions {
    pub motion: bool,
    pub inner_shadow: bool,
}

pub(crate) fn effect_add_menu_rect(add_rect: Rect, options: EffectAddOptions) -> Rect {
    let rows = effect_add_choices(options).count();
    let h = rows as f32 * EFFECT_ADD_MENU_ROW_H + 8.0;
    let right = add_rect.origin.x + add_rect.size.x;
    Rect::xywh(
        right - EFFECT_ADD_MENU_W,
        add_rect.origin.y + add_rect.size.y,
        EFFECT_ADD_MENU_W,
        h,
    )
}

fn effect_add_choices(
    options: EffectAddOptions,
) -> impl Iterator<Item = &'static (PropertyPanelAction, EffectKind)> {
    EFFECT_ADD_MENU_ROWS
        .iter()
        .filter(move |(_, kind)| match kind {
            EffectKind::ShaderAsciiMotion => options.motion,
            EffectKind::InnerShadow => options.inner_shadow,
            _ => true,
        })
}

pub(crate) fn effect_add_menu_row_rects(
    menu: Rect,
    options: EffectAddOptions,
) -> Vec<(PropertyPanelAction, Rect)> {
    effect_add_choices(options)
        .enumerate()
        .map(|(index, (action, _))| {
            (
                action.clone(),
                Rect::xywh(
                    menu.origin.x,
                    menu.origin.y + 4.0 + index as f32 * EFFECT_ADD_MENU_ROW_H,
                    menu.size.x,
                    EFFECT_ADD_MENU_ROW_H,
                ),
            )
        })
        .collect()
}

pub(crate) fn paint_effect_add_menu(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    labels: &PropertyLabels,
    menu: Rect,
    hover: Option<usize>,
    options: EffectAddOptions,
) {
    cx.backend
        .fill_round_rect(menu, INPUT_RADIUS, theme.popover);
    cx.backend
        .stroke_round_rect(menu, INPUT_RADIUS, theme.border, 1.0);
    for (index, (_, kind)) in effect_add_choices(options).enumerate() {
        let row = Rect::xywh(
            menu.origin.x + 4.0,
            menu.origin.y + 4.0 + index as f32 * EFFECT_ADD_MENU_ROW_H,
            menu.size.x - 8.0,
            EFFECT_ADD_MENU_ROW_H,
        );
        if hover == Some(index) {
            cx.backend.fill_round_rect(row, 6.0, theme.muted);
        }
        let label = effect_label(labels, *kind);
        let text = TextLayout::single_run(
            label,
            "system-ui",
            12.0,
            theme.foreground.to_jian(),
            Point2D::new(0.0, 0.0),
        );
        cx.backend.draw_text(
            &text,
            Point2D::new(row.origin.x + 10.0, row.origin.y + 19.0),
        );
    }
}

pub(crate) fn effect_label(labels: &PropertyLabels, kind: EffectKind) -> &'static str {
    match kind {
        EffectKind::Shadow => labels.effects_add_shadow,
        EffectKind::InnerShadow => labels.effects_add_inner_shadow,
        EffectKind::LayerBlur => labels.effects_add_layer_blur,
        EffectKind::BackgroundBlur => labels.effects_add_background_blur,
        EffectKind::ShaderAscii => labels.effects_add_ascii,
        EffectKind::ShaderAsciiMotion => kind.label(),
        EffectKind::ShaderDispersion => labels.effects_add_dispersion,
        EffectKind::ShaderGlass => labels.effects_add_glass,
        EffectKind::ShaderCustom => labels.effects_shader,
    }
}

fn effect_icon(kind: EffectKind) -> Icon {
    inspector_kind(kind).map_or(
        Icon::Sparkles,
        crate::widgets::property_panel_inner_shadow::type_picker::icon,
    )
}

#[allow(clippy::too_many_arguments)]
fn paint_effect_row(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    labels: &PropertyLabels,
    effect: &EffectSummary,
    index: usize,
    moves: [Option<usize>; 2],
    edit: &EditContext<'_>,
    touch_controls: bool,
    x: f32,
    y: f32,
    width: f32,
) {
    let rects = effect_row_rects(x, y, width, touch_controls);
    let full_name = effect_uses_full_name(effect, touch_controls);
    cx.backend.fill_round_rect(rects.row, 8.0, theme.muted);
    cx.backend.stroke_round_rect(
        if full_name {
            effect_name_rect(rects)
        } else {
            rects.row
        },
        8.0,
        if effect.focused_from_canvas {
            theme.ring
        } else {
            theme.border
        },
        if effect.focused_from_canvas { 1.5 } else { 1.0 },
    );
    let foreground = if effect.visible {
        theme.foreground
    } else {
        theme.muted_foreground
    };
    draw_icon(
        cx.backend,
        effect_icon(effect.kind),
        Point2D::new(rects.row.origin.x + 7.0, y + 10.0),
        16.0,
        foreground,
        1.3,
    );
    let label = match effect.kind {
        EffectKind::Shadow => labels.effects_drop_shadow,
        EffectKind::ShaderCustom => labels.effects_shader_kind,
        _ => effect_label(labels, effect.kind),
    };
    let [up, down] = effect_order_rects(rects);
    let label_right = if full_name {
        rects.eye.origin.x
    } else if effect.kind.is_shader() {
        up.origin.x
    } else {
        rects.slider.origin.x
    };
    let max_label_w = (label_right - (rects.row.origin.x + 27.0) - 4.0).max(1.0);
    let font = if full_name { 11.0 } else { 10.0 };
    let measured = text_metrics::measure_chrome(cx.backend, label, font).max(1.0);
    let label_size = (font * max_label_w / measured).clamp(8.0, font);
    let fitted = text_metrics::fit_chrome(cx.backend, label, max_label_w, label_size);
    let label_layout = TextLayout::single_run(
        &fitted,
        "system-ui",
        label_size,
        foreground.to_jian(),
        Point2D::new(0.0, 0.0),
    );
    cx.backend.draw_text(
        &label_layout,
        Point2D::new(rects.row.origin.x + 27.0, y + 22.0),
    );

    if effect.kind.is_shader() {
        for (rect, icon, enabled) in [
            (up, Icon::ChevronUp, moves[0].is_some()),
            (down, Icon::ChevronDown, moves[1].is_some()),
        ] {
            draw_icon(
                cx.backend,
                icon,
                Point2D::new(
                    rect.origin.x + (rect.size.x - 14.0) * 0.5,
                    rect.origin.y + (rect.size.y - 14.0) * 0.5,
                ),
                14.0,
                if enabled {
                    foreground
                } else {
                    theme.muted_foreground.with_alpha(0.35)
                },
                1.3,
            );
        }
    } else if !full_name {
        let value = effect.blur.clamp(0.0, 100.0);
        let track = Rect::xywh(
            rects.slider.origin.x,
            rects.row.origin.y + (rects.row.size.y - 4.0) / 2.0,
            rects.slider.size.x,
            4.0,
        );
        cx.backend.fill_round_rect(track, 2.0, theme.border);
        cx.backend.fill_round_rect(
            Rect::xywh(
                track.origin.x,
                track.origin.y,
                track.size.x * value / 100.0,
                4.0,
            ),
            2.0,
            theme.primary,
        );
        cx.backend.fill_oval(
            Rect::xywh(
                track.origin.x + track.size.x * value / 100.0 - 4.0,
                track.origin.y - 2.0,
                8.0,
                8.0,
            ),
            theme.primary_foreground,
        );

        let focus = PropertyFocus::EffectRadius(index);
        cx.backend
            .fill_round_rect(rects.value, 6.0, theme.background);
        cx.backend.stroke_round_rect(
            rects.value,
            6.0,
            if edit.focus == Some(focus) {
                theme.ring
            } else {
                theme.border
            },
            if edit.focus == Some(focus) { 1.5 } else { 1.0 },
        );
        let fallback = format!("{}", value.round() as i32);
        let text = edit.value_for(focus, &fallback);
        if !edit.paint_input_view_at(
            cx,
            theme,
            focus,
            rects.value,
            11.0,
            7.0,
            rects.value.origin.y + 18.0,
        ) {
            let layout = TextLayout::single_run(
                text,
                "system-ui",
                11.0,
                foreground.to_jian(),
                Point2D::new(0.0, 0.0),
            );
            cx.backend.draw_text(
                &layout,
                Point2D::new(rects.value.origin.x + 7.0, rects.value.origin.y + 18.0),
            );
        }
    }

    draw_icon(
        cx.backend,
        if effect.visible {
            Icon::Eye
        } else {
            Icon::EyeOff
        },
        Point2D::new(
            rects.eye.origin.x + (rects.eye.size.x - 16.0) / 2.0,
            rects.eye.origin.y + (rects.eye.size.y - 16.0) / 2.0,
        ),
        16.0,
        foreground,
        1.3,
    );
    draw_icon(
        cx.backend,
        if full_name { Icon::Minus } else { Icon::Close },
        Point2D::new(
            rects.remove.origin.x + (rects.remove.size.x - 14.0) / 2.0,
            rects.remove.origin.y + (rects.remove.size.y - 14.0) / 2.0,
        ),
        14.0,
        theme.muted_foreground,
        1.3,
    );
}
