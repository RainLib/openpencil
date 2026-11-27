//! The workspace Text typography block. One layout feeds the painted
//! controls, field traversal and relocated font overlays.

use super::shape::{self, ROW};
use super::shape_paint as paint;
use super::{
    FontWeightChoice, PropertyPanel, PropertyPanelAction as A, TextAlignValue, TextGrowthValue,
    TextVerticalAlignValue,
};
use crate::util::format_panel_number;
use crate::widgets::icons::Icon;
use crate::widgets::property_panel_sections::EditContext;
use crate::widgets::{property_panel_typography::display_font_family, PaintCx};
use crate::Rect;
use op_editor_core::PropertyFocus as F;

impl PropertyPanel {
    pub(crate) fn uses_workspace_text(&self) -> bool {
        self.shape.is_some_and(|shape| shape.text())
    }
}

pub(crate) struct TypographyLayout {
    pub panel: Rect,
    pub top: f32,
    pub family: Rect,
    pub weight: Rect,
    size: Rect,
    line_height: Rect,
    letter_spacing: Rect,
    horizontal: Rect,
    vertical: Rect,
}

impl TypographyLayout {
    pub(super) fn new(panel: Rect, top: f32) -> Self {
        let [weight, size] = shape::halves(panel, top + 68.0);
        let [line_height, letter_spacing] = shape::halves(panel, top + 114.0);
        let [horizontal, vertical] = shape::halves(panel, top + 161.0);
        Self {
            panel,
            top,
            family: shape::row(panel, top + 38.0),
            weight,
            size,
            line_height,
            letter_spacing,
            horizontal,
            vertical,
        }
    }

    pub(crate) fn bottom(&self) -> f32 {
        self.top + 200.0
    }

    pub(crate) fn inputs(&self) -> [(F, Rect); 3] {
        [
            (F::FontSize, self.size),
            (F::LineHeight, self.line_height),
            (F::LetterSpacing, self.letter_spacing),
        ]
    }

    pub(crate) fn actions(&self) -> impl Iterator<Item = (A, Rect)> {
        [
            (A::ToggleFontFamilyPicker, self.family),
            (A::ToggleFontWeightPicker, self.weight),
        ]
        .into_iter()
        .chain(self.alignment().map(|(action, rect, _)| (action, rect)))
    }

    fn alignment(&self) -> impl Iterator<Item = (A, Rect, Icon)> {
        HORIZONTAL
            .into_iter()
            .zip(cells::<4>(self.horizontal))
            .map(|((value, icon), rect)| (A::SetTextAlign(value), rect, icon))
            .chain(
                VERTICAL
                    .into_iter()
                    .zip(cells::<3>(self.vertical))
                    .map(|((value, icon), rect)| (A::SetTextVerticalAlign(value), rect, icon)),
            )
    }

    pub(crate) fn weight_options(&self) -> Vec<(A, Rect)> {
        let row_h = 28.0;
        let options_h = FontWeightChoice::ALL.len() as f32 * row_h;
        let below = self.weight.origin.y + ROW + 4.0;
        let y = if below + options_h + 6.0 <= self.panel.origin.y + self.panel.size.y {
            below
        } else {
            self.weight.origin.y - options_h - 4.0
        };
        FontWeightChoice::ALL
            .into_iter()
            .enumerate()
            .map(|(i, choice)| {
                (
                    A::SetFontWeight(choice),
                    Rect::xywh(
                        self.family.origin.x,
                        y + i as f32 * row_h,
                        self.family.size.x,
                        row_h,
                    ),
                )
            })
            .collect()
    }

    pub(super) fn paint(
        &self,
        cx: &mut PaintCx<'_>,
        panel: &PropertyPanel,
        edit: &EditContext<'_>,
    ) {
        let Some(text) = &panel.snapshot.text else {
            return;
        };
        let t = &panel.theme;
        let translate = |key| op_i18n::translate(panel.locale, key);
        paint::header_label(cx, t, self.panel, self.top, translate("text.typography"));
        for (rect, title) in [
            (self.family, display_font_family(&text.font_family)),
            (
                self.weight,
                translate(FontWeightChoice::nearest(text.font_weight).label_key()),
            ),
        ] {
            paint::surface(cx, t, rect);
            let mut label = rect;
            label.size.x -= 18.0;
            paint::text(cx, label, title, 8.0, 11.0, t.foreground);
            paint::button_icon(
                cx,
                t,
                Rect::xywh(rect.origin.x + rect.size.x - 22.0, rect.origin.y, 22.0, ROW),
                Icon::ChevronDown,
                true,
            );
        }
        for ((focus, bounds), (prefix, value)) in self.inputs().into_iter().zip([
            ("Aɐ", format_panel_number(text.font_size)),
            (
                "↕",
                super::workspace_text_fields::line_height_label(
                    text.authored_line_height,
                    panel.locale,
                ),
            ),
            ("↔", format_panel_number(text.letter_spacing)),
        ]) {
            paint::compact_field(cx, t, edit, focus, bounds, prefix, &value, 24.0);
        }
        for (rect, key) in [
            (self.line_height, "text.lineHeight"),
            (self.letter_spacing, "text.letterSpacing"),
            (self.horizontal, "text.horizontal"),
            (self.vertical, "text.vertical"),
        ] {
            paint::text(
                cx,
                Rect::xywh(rect.origin.x, rect.origin.y - 16.0, rect.size.x, 14.0),
                translate(key),
                0.0,
                10.0,
                t.muted_foreground,
            );
        }
        paint::surface(cx, t, self.horizontal);
        paint::surface(cx, t, self.vertical);
        for (action, bounds, icon) in self.alignment() {
            let selected = match action {
                A::SetTextAlign(v) => text.align == v,
                A::SetTextVerticalAlign(v) => text.vertical_align == v,
                _ => false,
            };
            if selected {
                cx.backend.fill_round_rect(bounds, 5.0, t.accent);
            }
            paint::button_icon(cx, t, bounds, icon, true);
        }
        paint::divider(cx, t, self.panel, self.bottom());
    }
}

const HORIZONTAL: [(TextAlignValue, Icon); 4] = [
    (TextAlignValue::Left, Icon::AlignLeft),
    (TextAlignValue::Center, Icon::AlignCenterH),
    (TextAlignValue::Right, Icon::AlignRight),
    (TextAlignValue::Justify, Icon::Menu),
];

const VERTICAL: [(TextVerticalAlignValue, Icon); 3] = [
    (TextVerticalAlignValue::Top, Icon::AlignTop),
    (TextVerticalAlignValue::Middle, Icon::AlignCenterV),
    (TextVerticalAlignValue::Bottom, Icon::AlignBottom),
];

const RESIZING: [(TextGrowthValue, &str); 3] = [
    (TextGrowthValue::Auto, "textLayout.autoWidth"),
    (TextGrowthValue::FixedWidth, "textLayout.autoHeight"),
    (TextGrowthValue::FixedWidthHeight, "textLayout.fixed"),
];

fn cells<const N: usize>(bounds: Rect) -> [Rect; N] {
    let w = bounds.size.x / N as f32;
    std::array::from_fn(|i| {
        Rect::xywh(
            bounds.origin.x + i as f32 * w,
            bounds.origin.y,
            w,
            bounds.size.y,
        )
    })
}

pub(super) fn resize_actions(bounds: Rect) -> impl Iterator<Item = (A, Rect)> {
    RESIZING
        .into_iter()
        .zip(cells::<3>(bounds))
        .map(|((mode, _), rect)| (A::SetTextGrowth(mode), rect))
}

pub(super) fn paint_resizing(
    cx: &mut PaintCx<'_>,
    panel: &PropertyPanel,
    bounds: Rect,
    active: TextGrowthValue,
) {
    let t = &panel.theme;
    paint::text(
        cx,
        Rect::xywh(bounds.origin.x, bounds.origin.y - 16.0, bounds.size.x, 14.0),
        super::shape_style::control_text(panel.locale, "Resizing", "调整大小"),
        0.0,
        10.0,
        t.muted_foreground,
    );
    let labels = RESIZING.map(|(_, key)| op_i18n::translate(panel.locale, key));
    jian_widgets::components::toggle_group::ToggleGroup {
        options: &labels,
        icons: None,
        active: RESIZING
            .iter()
            .position(|(value, _)| *value == active)
            .unwrap_or(0),
        hover: None,
        font_size: 9.0,
    }
    .paint(
        cx.backend,
        bounds,
        &crate::widgets::button::tokens_from_theme(t),
    );
}
