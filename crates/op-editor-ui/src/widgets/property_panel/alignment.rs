//! Alignment geometry shared by the Move Inspector, compact shapes and Path.

use super::{shape, shape_paint, shape_style, PropertyPanelAction};
use crate::widgets::icons::Icon;
use crate::widgets::PaintCx;
use crate::{Color, Point2D, Rect, Theme};
use op_editor_core::{AlignAction, Locale};

pub(super) const ACTIONS: [AlignAction; 6] = [
    AlignAction::Left,
    AlignAction::CenterH,
    AlignAction::Right,
    AlignAction::Top,
    AlignAction::CenterV,
    AlignAction::Bottom,
];

const ICONS: [Icon; 6] = [
    Icon::AlignLeft,
    Icon::AlignCenterH,
    Icon::AlignRight,
    Icon::AlignTop,
    Icon::AlignCenterV,
    Icon::AlignBottom,
];

pub(super) fn label(locale: Locale, index: usize) -> &'static str {
    let names = [
        ("Align left", "左对齐"),
        ("Align center", "水平居中"),
        ("Align right", "右对齐"),
        ("Align top", "顶对齐"),
        ("Align middle", "垂直居中"),
        ("Align bottom", "底对齐"),
    ];
    let (en, zh) = names[index];
    shape_style::control_text(locale, en, zh)
}

#[derive(Clone, Copy)]
pub(crate) struct AlignmentSection {
    panel: Rect,
    y: f32,
}

impl AlignmentSection {
    pub(super) const HEIGHT: f32 = 76.0;

    pub(super) fn new(panel: Rect, y: f32) -> Self {
        Self { panel, y }
    }

    pub(crate) fn bottom(self) -> f32 {
        self.y + Self::HEIGHT
    }

    fn boxes(self) -> [Rect; 2] {
        shape::halves(self.panel, self.y + 36.0)
    }

    pub(super) fn cells(self) -> impl Iterator<Item = Rect> {
        self.boxes().into_iter().flat_map(shape::three)
    }

    pub(crate) fn actions(self) -> impl Iterator<Item = (PropertyPanelAction, Rect)> {
        ACTIONS
            .into_iter()
            .zip(self.cells())
            .map(|(a, r)| (PropertyPanelAction::Shape(shape::ShapeAction::Align(a)), r))
    }

    pub(super) fn paint(
        self,
        cx: &mut PaintCx<'_>,
        theme: &Theme,
        locale: Locale,
        enabled: bool,
        focus: Option<AlignAction>,
    ) {
        self.paint_frame(cx, theme, locale);
        for (i, rect) in self.cells().enumerate() {
            if enabled && focus == Some(ACTIONS[i]) {
                cx.backend.stroke_round_rect(rect, 4.0, theme.primary, 1.0);
            }
            shape_paint::button_icon(cx, theme, rect, ICONS[i], enabled);
        }
    }

    pub(super) fn paint_move(
        self,
        cx: &mut PaintCx<'_>,
        theme: &Theme,
        locale: Locale,
        focus: Option<AlignAction>,
    ) {
        let mut theme = *theme;
        shape_paint::style_theme(&mut theme);
        let mut ink = theme.muted_foreground;
        if theme.background.r < 0.5 {
            theme.muted = Color::rgb_u8(55, 55, 58);
            ink = Color::rgb_u8(153, 153, 153);
        }
        self.paint_frame(cx, &theme, locale);
        shape_paint::divider(cx, &theme, self.panel, self.bottom());
        for (i, rect) in self.cells().enumerate() {
            if focus == Some(ACTIONS[i]) {
                cx.backend.stroke_round_rect(rect, 4.0, theme.primary, 1.0);
            }
            paint_move_glyph(cx, rect, i, ink);
        }
    }

    fn paint_frame(self, cx: &mut PaintCx<'_>, theme: &Theme, locale: Locale) {
        shape_paint::divider(cx, theme, self.panel, self.y);
        shape_paint::header_label(
            cx,
            theme,
            self.panel,
            self.y,
            shape_style::control_text(locale, "Alignment", "对齐"),
        );
        for r in self.boxes() {
            shape_paint::surface(cx, theme, r);
        }
    }
}

/// Two filled bars and a 1px guide. Transpose the same shape for the
/// vertical actions so all six share the measured 14px envelope.
fn paint_move_glyph(cx: &mut PaintCx<'_>, rect: Rect, index: usize, color: Color) {
    let origin = rect.origin + (rect.size - Point2D::splat(14.0)) * 0.5;
    let transpose = index >= 3;
    let slot = index % 3;
    let guide = [0.0, 6.5, 13.0][slot];
    let box_at = |x, y, w, h| {
        if transpose {
            Rect::xywh(origin.x + y, origin.y + x, h, w)
        } else {
            Rect::xywh(origin.x + x, origin.y + y, w, h)
        }
    };
    cx.backend.fill_rect(box_at(guide, 0.0, 1.0, 14.0), color);
    for (y, w) in [(2.0, 9.5), (8.0, 5.0)] {
        let x = [2.0, (14.0 - w) * 0.5, 12.0 - w][slot];
        cx.backend
            .fill_round_rect(box_at(x, y, w, 4.0), 0.75, color);
    }
}
