//! The eight Pen note colours, plus the existing free-form colour editor.

use super::{shape, shape_paint, PropertyPanel};
use crate::widgets::property_panel_sections::EditContext;
use crate::widgets::property_panel_snapshot::color_from_hex;
use crate::widgets::PaintCx;
use crate::{Point2D, Rect};
use op_editor_core::{EditorCommand, EditorState, PropertyFocus};

pub(crate) const HEIGHT: f32 = 110.0;
pub(crate) const COLORS: [&str; 8] = [
    "#FEE484", "#FFCD95", "#FFBFB3", "#FFC1D9", "#DDC6F4", "#AEDEFF", "#B4EDBF", "#DFE0E2",
];

pub(crate) fn swatches(panel: Rect, y: f32) -> [Rect; 8] {
    let row = shape::row(panel, y + 37.0);
    let d = ((row.size.x - 7.0 * 3.0) / 8.0).clamp(1.0, 20.0);
    let step = (row.size.x - d) / 7.0;
    std::array::from_fn(|i| {
        Rect::xywh(
            row.origin.x + i as f32 * step,
            row.origin.y + (shape::ROW - d) * 0.5,
            d,
            d,
        )
    })
}

pub(crate) fn color_field(panel: Rect, y: f32) -> Rect {
    let row = shape::row(panel, y + 71.);
    let inset = row.size.x.min(60.);
    Rect::xywh(
        row.origin.x + inset,
        row.origin.y,
        row.size.x - inset,
        row.size.y,
    )
}

pub(crate) fn color_trigger(panel: Rect, y: f32) -> Rect {
    let field = color_field(panel, y);
    Rect::xywh(field.origin.x, field.origin.y, 22., field.size.y)
}

pub(super) fn paint(
    cx: &mut PaintCx<'_>,
    panel: &PropertyPanel,
    rect: Rect,
    y: f32,
    edit: &EditContext<'_>,
) -> f32 {
    let theme = &panel.theme;
    shape_paint::header_label(
        cx,
        theme,
        rect,
        y,
        op_i18n::translate(panel.locale, "editorRail.note"),
    );
    let selected = panel.snapshot.fills.first().map(|f| f.color);
    for (hex, r) in COLORS.iter().zip(swatches(rect, y)) {
        let color = color_from_hex(hex).unwrap();
        cx.backend.fill_oval(r, color);
        if Some(color) == selected {
            cx.backend.stroke_oval(r, theme.primary, 2.0);
        }
    }
    let row = shape::row(rect, y + 71.);
    shape_paint::text(
        cx,
        row,
        super::shape_style::control_text(panel.locale, "Color", "颜色"),
        0.,
        11.,
        theme.muted_foreground,
    );
    if let Some(color) = selected {
        let f = color_field(rect, y);
        let hex = crate::widgets::property_panel_inputs::format_color_hex(color);
        shape_paint::compact_field(
            cx,
            theme,
            edit,
            PropertyFocus::FillHex(0),
            f,
            "",
            hex.trim_start_matches('#'),
            24.,
        );
        cx.backend.fill_round_rect(
            Rect {
                origin: f.origin + Point2D::splat(4.),
                size: Point2D::splat(16.),
            },
            4.,
            color,
        );
    }
    shape_paint::divider(cx, theme, rect, y + HEIGHT);
    y + HEIGHT
}

pub(super) fn set_color(state: &mut EditorState, index: u8) {
    let Some(hex) = COLORS.get(index as usize) else {
        return;
    };
    if state
        .selected_node()
        .and_then(op_editor_core::canvas_note::body)
        .is_some()
    {
        let _ = state.apply(EditorCommand::SetNodeFillHex {
            node_id: state.selection.anchor.clone(),
            hex: (*hex).into(),
        });
    }
}
