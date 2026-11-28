//! Painting for the compact workspace Inspector, driven by ShapeLayout.

use super::shape::{self, ShapeLayout, COLLAPSED};
use super::shape_style::control_text;
use super::{PropertyPanel, PropertyPanelAction as A};
use crate::util::format_panel_number;
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::property_panel_corner;
use crate::widgets::property_panel_sections::EditContext;
use crate::widgets::property_panel_shader_body::label;
use crate::widgets::{text_metrics, PaintCx};
use crate::{Color, Point2D, Rect, Theme};
use op_editor_core::{FlexLayout, PropertyFocus as F};

pub(super) fn style_theme(theme: &mut Theme) {
    if theme.background.r < 0.5 {
        theme.foreground = gray(0xcb, 0xcb, 0xcc);
        theme.muted_foreground = gray(0xa6, 0xa6, 0xa9);
        theme.muted = gray(0x37, 0x37, 0x39);
        theme.border = gray(0x32, 0x32, 0x35);
    }
}

fn gray(r: u8, g: u8, b: u8) -> Color {
    Color {
        r: f32::from(r) / 255.0,
        g: f32::from(g) / 255.0,
        b: f32::from(b) / 255.0,
        a: 1.0,
    }
}

pub(super) fn text(
    cx: &mut PaintCx<'_>,
    mut rect: Rect,
    value: &str,
    pad: f32,
    size: f32,
    color: Color,
) {
    rect.origin.x += pad;
    rect.size.x -= pad;
    label(
        cx,
        rect,
        value,
        rect.origin.y + rect.size.y * 0.5 + size * 0.33,
        size,
        color,
    );
}

pub(super) fn surface(cx: &mut PaintCx<'_>, theme: &Theme, rect: Rect) {
    cx.backend.fill_round_rect(rect, 6.0, theme.muted);
}

pub(super) fn divider(cx: &mut PaintCx<'_>, theme: &Theme, panel: Rect, y: f32) {
    cx.backend.fill_rect(
        Rect::xywh(panel.origin.x, y, panel.size.x, 1.0),
        theme.border,
    );
}

pub(super) fn header_label(cx: &mut PaintCx<'_>, theme: &Theme, panel: Rect, y: f32, title: &str) {
    text(
        cx,
        shape::row(panel, y + 7.0),
        title,
        0.0,
        11.0,
        theme.foreground,
    );
}

pub(super) fn button_icon(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    rect: Rect,
    icon: Icon,
    enabled: bool,
) {
    let color = if enabled {
        theme.muted_foreground
    } else {
        theme.muted_foreground.with_alpha(0.45)
    };
    let origin = rect.origin + (rect.size - Point2D::splat(14.0)) * 0.5;
    draw_icon(cx.backend, icon, origin, 14.0, color, 1.3);
}

pub(super) fn button(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    rect: Rect,
    title: &str,
    icon: Option<Icon>,
) {
    surface(cx, theme, rect);
    let glyph_w = if icon.is_some() { 17.0 } else { 0.0 };
    let title = text_metrics::fit_chrome(
        cx.backend,
        title,
        (rect.size.x - glyph_w - 12.0).max(0.0),
        11.0,
    );
    let w = text_metrics::measure_chrome(cx.backend, &title, 11.0);
    let x = ((rect.size.x - w - glyph_w) * 0.5).max(0.0);
    if let Some(icon) = icon {
        draw_icon(
            cx.backend,
            icon,
            rect.origin + Point2D::new(x, 6.0),
            12.0,
            theme.foreground,
            1.4,
        );
    }
    text(cx, rect, &title, x + glyph_w, 11.0, theme.foreground);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn compact_field(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    edit: &EditContext<'_>,
    focus: F,
    rect: Rect,
    prefix: &str,
    value: &str,
    pad: f32,
) {
    surface(cx, theme, rect);
    if edit.focus == Some(focus) {
        cx.backend.stroke_round_rect(rect, 6.0, theme.primary, 1.0);
    }
    if !prefix.is_empty() {
        text(cx, rect, prefix, 8.0, 11.0, theme.muted_foreground);
    }
    field_value(cx, theme, edit, focus, rect, value, pad);
}

pub(super) fn field_value(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    edit: &EditContext<'_>,
    focus: F,
    rect: Rect,
    value: &str,
    pad: f32,
) {
    let baseline = rect.origin.y + rect.size.y * 0.5 + 3.5;
    if !edit.paint_input_view_at(cx, theme, focus, rect, 11.0, pad, baseline) {
        let mut clipped = rect;
        clipped.size.x -= 5.0;
        text(cx, clipped, value, pad, 11.0, theme.foreground);
    }
}

fn checkbox(cx: &mut PaintCx<'_>, theme: &Theme, rect: Rect, title: &str, checked: bool) {
    let r = Rect::xywh(rect.origin.x, rect.origin.y + 4.0, 16.0, 16.0);
    cx.backend.fill_round_rect(
        r,
        4.0,
        if checked {
            theme.foreground
        } else {
            theme.muted
        },
    );
    if checked {
        draw_icon(
            cx.backend,
            Icon::Check,
            r.origin + Point2D::splat(2.0),
            12.0,
            theme.background,
            1.5,
        );
    } else {
        cx.backend
            .stroke_round_rect(r, 4.0, theme.editor_panel_colors().1, 1.0);
    }
    text(cx, rect, title, 20.0, 10.0, theme.foreground);
}

impl PropertyPanel {
    pub(super) fn paint_shape_header(
        &self,
        cx: &mut PaintCx<'_>,
        panel: Rect,
        edit: &EditContext<'_>,
    ) {
        let theme = &self.theme;
        if self.is_multi && (self.scale.is_some() || self.aggregate_move_alignment()) {
            draw_icon(
                cx.backend,
                Icon::Copy,
                panel.origin + Point2D::new(16.0, 13.0),
                14.0,
                theme.foreground,
                1.4,
            );
            text(
                cx,
                shape::row(panel, panel.origin.y + 7.0),
                &self.snapshot.name,
                20.0,
                11.0,
                theme.foreground,
            );
            if self.aggregate_move_alignment() {
                self.paint_alignment_code_button(cx, panel);
            }
            return;
        }
        let profile = self.shape.expect("shape header");
        draw_icon(
            cx.backend,
            if profile.frame {
                Icon::Hash
            } else if profile.text() {
                Icon::Type
            } else if profile.mixed() {
                Icon::Layers
            } else {
                Icon::Square
            },
            panel.origin + Point2D::new(16.0, 13.0),
            14.0,
            theme.foreground,
            1.4,
        );
        let field = shape::name_rect(panel);
        if edit.focus == Some(F::NodeName) {
            compact_field(
                cx,
                theme,
                edit,
                F::NodeName,
                field,
                "",
                &self.snapshot.name,
                4.0,
            );
        } else {
            let title = if self.snapshot.name.is_empty() {
                &self.snapshot.kind
            } else {
                &self.snapshot.name
            };
            field_value(cx, theme, edit, F::NodeName, field, title, 2.0);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_shared_number(
        &self,
        cx: &mut PaintCx<'_>,
        edit: &EditContext<'_>,
        focus: F,
        rect: Rect,
        prefix: &str,
        fallback: String,
        editable: bool,
    ) {
        let value = self.mixed.as_ref().map_or(fallback, |mixed| {
            let Some(value) = mixed.value(focus) else {
                return self.labels.mixed.to_owned();
            };
            if focus == F::Rotation {
                format!("{value}°")
            } else {
                value
            }
        });
        let t = &self.theme;
        if editable {
            compact_field(cx, t, edit, focus, rect, prefix, &value, 24.0);
        } else {
            cx.backend
                .fill_round_rect(rect, 6.0, t.muted.with_alpha(0.62));
            text(
                cx,
                rect,
                prefix,
                8.0,
                11.0,
                t.muted_foreground.with_alpha(0.64),
            );
            text(
                cx,
                rect,
                &value,
                24.0,
                11.0,
                t.muted_foreground.with_alpha(0.72),
            );
        }
    }

    pub(super) fn paint_shape_context_and_component(
        &self,
        cx: &mut PaintCx<'_>,
        l: &ShapeLayout,
        edit: &EditContext<'_>,
    ) {
        let t = &self.theme;
        let p = l.panel;
        let translate = |en, zh| control_text(self.locale, en, zh);
        if let Some(r) = l.component {
            button(
                cx,
                t,
                r,
                self.labels.create_component,
                Some(Icon::Component),
            );
        }
        if !l.profile.mixed() {
            divider(cx, t, p, l.context);
            header_label(cx, t, p, l.context, translate("Context", "上下文"));
            button_icon(
                cx,
                t,
                l.trailing(l.context + 7.0, 0),
                if l.profile.context_open {
                    Icon::ChevronUp
                } else {
                    Icon::ChevronDown
                },
                true,
            );
        }
        if l.profile.context_open {
            text(
                cx,
                l.row(l.context + 32.0),
                translate("Context information", "上下文信息"),
                0.0,
                10.0,
                t.muted_foreground,
            );
            compact_field(
                cx,
                t,
                edit,
                F::NodeContext,
                l.context_input(),
                "",
                &self.shape_context,
                8.0,
            );
        }
    }

    pub(super) fn paint_shape_prefix(
        &self,
        cx: &mut PaintCx<'_>,
        l: &ShapeLayout,
        edit: &EditContext<'_>,
    ) {
        self.paint_shape_context_and_component(cx, l, edit);
        let t = &self.theme;
        let p = l.panel;
        let s = &self.snapshot;
        let v = self.visible_sections();
        let translate = |en, zh| control_text(self.locale, en, zh);
        if let Some(y) = l.behavior {
            header_label(
                cx,
                t,
                p,
                y,
                translate("Motion & Interactions", "动效与交互"),
            );
            button_icon(
                cx,
                t,
                l.trailing(y + 7.0, 0),
                if l.profile.behavior_open {
                    Icon::ChevronUp
                } else {
                    Icon::ChevronDown
                },
                true,
            );
            if l.profile.behavior_open {
                let end = crate::widgets::property_panel_motion::paint_motion_section(
                    cx,
                    t,
                    &s.interactions.motion,
                    edit,
                    self.locale,
                    p.origin.x,
                    y + COLLAPSED,
                    p.size.x,
                );
                crate::widgets::property_panel_interactions::paint_interactions_section(
                    cx,
                    t,
                    &s.interactions,
                    &self.interaction_ctx,
                    edit,
                    self.locale,
                    p.origin.x,
                    end,
                    p.size.x,
                );
            }
        }
        if self.move_alignment {
            self.paint_move_alignment(cx, l.alignment_section());
        } else {
            l.alignment_section()
                .paint(cx, t, self.locale, l.profile.can_align, None);
        }
        divider(cx, t, p, l.position);
        header_label(cx, t, p, l.position, self.labels.position);
        let [x, y] = l.halves(l.position + 36.0);
        let field_enabled = |focus| self.mixed.as_ref().is_none_or(|m| m.editable(focus));
        self.paint_shared_number(
            cx,
            edit,
            F::PositionX,
            x,
            "X",
            crate::util::format_canvas_geometry_number(s.x),
            field_enabled(F::PositionX),
        );
        self.paint_shared_number(
            cx,
            edit,
            F::PositionY,
            y,
            "Y",
            crate::util::format_canvas_geometry_number(s.y),
            field_enabled(F::PositionY),
        );
        let r = l.halves(l.position + 66.0)[0];
        let rotation = if edit.focus == Some(F::Rotation) {
            format_panel_number(s.rotation_deg)
        } else {
            format!("{}°", format_panel_number(s.rotation_deg))
        };
        self.paint_shared_number(
            cx,
            edit,
            F::Rotation,
            r,
            "∠",
            rotation,
            field_enabled(F::Rotation),
        );
        if !l.profile.mixed() {
            let r = l.transform_box();
            surface(cx, t, r);
            let [rotate, flip_x, flip_y] = shape::three(r);
            button_icon(cx, t, rotate, Icon::RotateCw, l.profile.editable);
            paint_flip(cx, t, flip_x, false, l.profile.flip_x, l.profile.editable);
            paint_flip(cx, t, flip_y, true, l.profile.flip_y, l.profile.editable);
        }
        divider(cx, t, p, l.layout);
        header_label(cx, t, p, l.layout, translate("Layout", "布局"));
        if l.profile.has_layout_toggle() {
            button_icon(
                cx,
                t,
                l.trailing(l.layout + 7.0, 0),
                if l.profile.layout_open {
                    Icon::ChevronUp
                } else {
                    Icon::LayoutGrid
                },
                true,
            );
        }
        if l.profile.frame {
            surface(cx, t, l.layout_modes());
            for ((mode, icon), r) in [
                (FlexLayout::Free, Icon::LayoutGrid),
                (FlexLayout::Vertical, Icon::ArrowDown),
                (FlexLayout::Horizontal, Icon::ArrowRight),
            ]
            .into_iter()
            .zip(shape::three(l.layout_modes()))
            {
                if self.flex_layout == mode {
                    cx.backend.fill_round_rect(r, 6.0, t.accent);
                }
                button_icon(cx, t, r, icon, true);
            }
        }
        if let Some(details) = l.frame_flex {
            details.paint(cx, t, s, edit, self.locale, self.padding_edit_mode);
        }
        let dim = l.dimensions();
        text(
            cx,
            l.row(dim - 22.0),
            self.labels.size,
            0.0,
            10.0,
            t.muted_foreground,
        );
        let [w, h] = l.halves(dim);
        self.paint_shared_number(
            cx,
            edit,
            F::SizeW,
            w,
            "W",
            crate::util::format_canvas_geometry_number(s.width),
            l.profile.dimension_editable(F::SizeW),
        );
        self.paint_shared_number(
            cx,
            edit,
            F::SizeH,
            h,
            "H",
            crate::util::format_canvas_geometry_number(s.height),
            l.profile.dimension_editable(F::SizeH),
        );
        for (a, r) in l.sizing_toggle_rects(v) {
            let (title, checked) = match a {
                A::ToggleSizeFillWidth => (self.labels.fill_width, self.size_flags.fill_width),
                A::ToggleSizeFillHeight => (self.labels.fill_height, self.size_flags.fill_height),
                A::ToggleSizeHugWidth => (self.labels.hug_width, self.size_flags.hug_width),
                A::ToggleSizeHugHeight => (self.labels.hug_height, self.size_flags.hug_height),
                A::ToggleSizeClipContent => {
                    (self.labels.clip_content, self.size_flags.clip_content)
                }
                _ => unreachable!(),
            };
            checkbox(cx, t, r, title, checked);
        }
        if let Some(mode) = l.profile.text_growth {
            super::workspace_text::paint_resizing(cx, self, l.text_resizing(), mode);
        } else if l.profile.mixed() {
            text(
                cx,
                l.row(dim + 32.0),
                translate("Dimensions follow each layer", "尺寸按图层设置"),
                0.0,
                10.0,
                t.muted_foreground,
            );
        }
        if let Some(y) = l.flex {
            crate::widgets::property_panel_flex::paint_flex_section(
                cx,
                t,
                s,
                edit,
                &self.labels,
                self.locale,
                self.padding_edit_mode,
                false,
                p.origin.x,
                y,
                p.size.x,
            );
        }
        divider(cx, t, p, l.appearance);
        header_label(cx, t, p, l.appearance, translate("Appearance", "外观"));
        if !l.profile.mixed() {
            button_icon(
                cx,
                t,
                l.trailing(l.appearance + 7.0, 0),
                if l.profile.hidden {
                    Icon::EyeOff
                } else {
                    Icon::Eye
                },
                l.profile.editable,
            );
            button_icon(
                cx,
                t,
                l.trailing(l.appearance + 7.0, 1),
                Icon::Settings2,
                true,
            );
        }
        let [opacity, radius] = l.appearance_fields();
        self.paint_shared_number(
            cx,
            edit,
            F::Opacity,
            opacity,
            "◩",
            format_panel_number(s.opacity_percent),
            field_enabled(F::Opacity),
        );
        if v.corner_radius && !v.corner_expand {
            compact_field(
                cx,
                t,
                edit,
                F::PositionR,
                radius,
                "⌑",
                &format_panel_number(s.corner_radius),
                24.0,
            );
        }
        if v.corner_per_corner {
            property_panel_corner::paint_toggle(
                cx,
                t,
                l.trailing(l.appearance + 36.0, 0),
                v.corner_expand,
            );
        }
        if v.corner_expand {
            property_panel_corner::paint_grid(
                cx,
                t,
                edit,
                s.corner_radii,
                p.origin.x,
                l.appearance + 60.0,
                p.size.x,
            );
        }
        if let Some(y) = l.compositing {
            crate::widgets::property_panel_compositing::paint_node_triggers(
                cx,
                t,
                s,
                self.locale,
                p.origin.x,
                y,
                p.size.x,
            );
        }
        divider(cx, t, p, l.styles);
    }

    pub(super) fn paint_shape_scroll(&self, cx: &mut PaintCx<'_>, rect: Rect, scroll: f32) {
        let content = self.content_height(rect);
        if content <= rect.size.y {
            return;
        }
        let track = (rect.size.y - shape::HEADER_H - 10.0).max(0.0);
        let thumb = (track * (rect.size.y - shape::HEADER_H) / (content - shape::HEADER_H))
            .clamp(0.0, track)
            .max(20.0_f32.min(track));
        let offset = (track - thumb) * scroll / (content - rect.size.y);
        let r = Rect::xywh(
            rect.origin.x + rect.size.x - 6.0,
            rect.origin.y + shape::HEADER_H + 5.0 + offset,
            3.0,
            thumb,
        );
        cx.backend
            .fill_round_rect(r, 1.5, self.theme.muted_foreground.with_alpha(0.42));
    }
}

fn paint_flip(
    cx: &mut PaintCx<'_>,
    t: &Theme,
    r: Rect,
    vertical: bool,
    active: bool,
    enabled: bool,
) {
    if active {
        cx.backend.fill_round_rect(r, 6.0, t.accent);
    }
    let mid = r.origin + r.size * 0.5;
    let color = t
        .muted_foreground
        .with_alpha(if enabled { 1.0 } else { 0.45 });
    let p = |x, y| {
        mid + if vertical {
            Point2D::new(y, x)
        } else {
            Point2D::new(x, y)
        }
    };
    for (x, y, u, v) in [
        (0.0, -7.0, 0.0, -4.0),
        (0.0, -2.0, 0.0, 2.0),
        (0.0, 4.0, 0.0, 7.0),
        (-5.0, -4.0, -2.0, 0.0),
        (-2.0, 0.0, -5.0, 4.0),
        (-5.0, 4.0, -5.0, -4.0),
        (5.0, -4.0, 2.0, 0.0),
        (2.0, 0.0, 5.0, 4.0),
        (5.0, 4.0, 5.0, -4.0),
    ] {
        cx.backend.stroke_line(p(x, y), p(u, v), color, 1.0);
    }
}
