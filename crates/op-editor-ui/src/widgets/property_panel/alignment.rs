//! Alignment strip shared by compact shapes and the standalone Path prefix.

use super::{shape, shape_paint, shape_style, PropertyPanelAction};
use crate::widgets::icons::Icon;
use crate::widgets::PaintCx;
use crate::{Rect, Theme};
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
        for (i, rect) in self.cells().enumerate() {
            if enabled && focus == Some(ACTIONS[i]) {
                cx.backend.stroke_round_rect(rect, 4.0, theme.primary, 1.0);
            }
            shape_paint::button_icon(cx, theme, rect, ICONS[i], enabled);
        }
    }
}
