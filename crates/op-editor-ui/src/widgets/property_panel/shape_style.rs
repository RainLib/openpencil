//! Compact style rows for the workspace Inspector. Expanded paint stacks
//! continue to use the existing fill, stroke, and effect editors.

use super::shape::{self, COLLAPSED, ROW};
use super::{FillSummary, PropertyPanel, PropertyPanelAction as A};
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::property_panel_export::export_scale_label;
use crate::widgets::property_panel_layout::VisibleSections;
use crate::widgets::property_panel_sections::EditContext;
use crate::widgets::PaintCx;
use crate::{Point2D, Rect};
use op_editor_core::{FillType, PropertyFocus as F, PropertyTab};

pub(crate) fn simple_fill(visible: VisibleSections, fills: &[FillSummary]) -> bool {
    visible.shape.is_some()
        && matches!(fills, [fill]
        if fill.fill_type == FillType::Solid && fill.variable_ref.is_none()
            && fill.blend_mode.is_none() && !visible.fill_variable_bound
            && visible.color_variable_count == 0)
}

pub(crate) fn compact_fill(visible: VisibleSections, fills: &[FillSummary]) -> bool {
    visible
        .shape
        .is_some_and(|p| fills.is_empty() || (!p.fill_open && simple_fill(visible, fills)))
}

pub(crate) const STYLE_TOP_INSET: f32 = 12.0;

pub(crate) fn plus(panel: Rect, y: f32) -> Rect {
    shape::trailing(panel, y + 7.0, 0)
}

pub(crate) fn fill_options(panel: Rect, y: f32, compact: bool) -> Rect {
    shape::trailing(panel, y + if compact { 36.0 } else { STYLE_TOP_INSET }, 1)
}

pub(crate) fn stroke_remove(panel: Rect, y: f32) -> Rect {
    shape::trailing(panel, y + STYLE_TOP_INSET, 1)
}

pub(crate) fn compact_fill_height(fills: &[FillSummary]) -> f32 {
    if fills.is_empty() {
        COLLAPSED
    } else {
        76.0
    }
}

pub(super) fn workspace_fill_height(visible: VisibleSections, fills: &[FillSummary]) -> f32 {
    if compact_fill(visible, fills) {
        compact_fill_height(fills)
    } else {
        STYLE_TOP_INSET
            + super::super::property_panel_layout::fills_section_height(
                fills,
                visible.gradient_stop_count,
                visible.primary_linear_editor,
            )
            + super::super::property_panel_inputs::SECTION_GAP
    }
}

pub(crate) struct SolidRow {
    pub hex: Rect,
    pub opacity: Rect,
    pub swatch: Rect,
    pub remove: Rect,
}

pub(crate) fn solid_row(panel: Rect, y: f32) -> SolidRow {
    let left = shape::row(panel, y + 36.0);
    let remove = shape::trailing(panel, left.origin.y, 0);
    let hex_w = (left.size.x - 48.0 - 6.0 - 48.0).max(0.0);
    SolidRow {
        hex: Rect::xywh(left.origin.x, left.origin.y, hex_w, ROW),
        opacity: Rect::xywh(left.origin.x + hex_w + 1.0, left.origin.y, 48.0, ROW),
        swatch: Rect::xywh(left.origin.x, left.origin.y, 22.0, ROW),
        remove,
    }
}

pub(crate) const CODE_H: f32 = 100.0;

pub(crate) fn code_button(panel: Rect, y: f32) -> Rect {
    shape::row(panel, y + 58.0)
}

pub(crate) fn export_rows(panel: Rect, y: f32) -> [Rect; 3] {
    let [scale, format] = shape::halves(panel, y + 36.0);
    [scale, format, shape::row(panel, y + 66.0)]
}

pub(super) fn paint_fill(
    cx: &mut PaintCx<'_>,
    panel: &PropertyPanel,
    rect: Rect,
    y: f32,
    edit: &EditContext<'_>,
) -> f32 {
    use super::shape_paint::{button_icon, compact_field, divider, header_label};
    let visible = panel.visible_sections();
    let fills = &panel.snapshot.fills;
    let theme = &panel.theme;
    let compact = compact_fill(visible, fills);
    let end = if compact {
        header_label(cx, theme, rect, y, panel.labels.fill);
        button_icon(cx, theme, plus(rect, y), Icon::Plus, true);
        if let Some(fill) = fills.first() {
            let row = solid_row(rect, y);
            let value = crate::widgets::property_panel_inputs::format_color_hex(fill.color);
            compact_field(
                cx,
                theme,
                edit,
                F::FillHex(0),
                row.hex,
                "",
                value.trim_start_matches('#'),
                24.0,
            );
            cx.backend.fill_round_rect(
                Rect::xywh(
                    row.swatch.origin.x + 4.0,
                    row.swatch.origin.y + 4.0,
                    16.0,
                    16.0,
                ),
                4.0,
                fill.color,
            );
            compact_field(
                cx,
                theme,
                edit,
                F::FillOpacity(0),
                row.opacity,
                "",
                &crate::util::format_panel_number(fill.opacity * 100.0),
                6.0,
            );
            super::shape_paint::text(cx, row.opacity, "%", 34.0, 11.0, theme.muted_foreground);
            button_icon(cx, theme, row.remove, Icon::Minus, true);
        }
        let end = y + compact_fill_height(fills);
        divider(cx, theme, rect, end);
        end
    } else {
        crate::widgets::property_panel_fill::paint_fill_section(
            cx,
            theme,
            &panel.snapshot,
            edit,
            &panel.labels,
            visible.primary_linear_editor,
            panel.fill_type_picker.open,
            panel.fill_variable_ref.as_deref(),
            panel.color_variable_count > 0 || panel.fill_variable_ref.is_some(),
            false,
            panel.locale,
            rect.origin.x,
            y + STYLE_TOP_INSET,
            rect.size.x,
        )
    };
    if simple_fill(visible, fills) {
        button_icon(
            cx,
            theme,
            fill_options(rect, y, compact),
            Icon::Settings2,
            true,
        );
    }
    end
}

pub(super) fn paint_code_and_export(
    cx: &mut PaintCx<'_>,
    panel: &PropertyPanel,
    rect: Rect,
    mut y: f32,
) {
    use super::shape_paint::{button, divider, header_label, text};
    let theme = &panel.theme;
    if panel.code_tab_available {
        header_label(cx, theme, rect, y, panel.labels.tab_code);
        let framework = shape::row(rect, y + 28.0);
        text(
            cx,
            framework,
            panel.codegen.framework.display_name(),
            0.0,
            11.0,
            theme.muted_foreground,
        );
        button(
            cx,
            theme,
            code_button(rect, y),
            control_text(panel.locale, "Open Code", "打开代码"),
            None,
        );
        y += CODE_H;
        divider(cx, theme, rect, y);
    }
    if !panel.capabilities().export {
        return;
    }
    header_label(cx, theme, rect, y, panel.labels.export);
    let [scale, format, save] = export_rows(rect, y);
    for (bounds, label) in [
        (scale, export_scale_label(panel.export_scale)),
        (format, panel.export_format.label()),
    ] {
        super::shape_paint::surface(cx, theme, bounds);
        text(cx, bounds, label, 8.0, 11.0, theme.foreground);
        draw_icon(
            cx.backend,
            Icon::ChevronDown,
            Point2D::new(
                bounds.origin.x + bounds.size.x - 16.0,
                bounds.origin.y + 7.0,
            ),
            11.0,
            theme.muted_foreground,
            1.4,
        );
    }
    button(
        cx,
        theme,
        save,
        control_text(panel.locale, "Export layer", "导出图层"),
        None,
    );
}

pub(crate) fn push_code_action(out: &mut Vec<(A, Rect)>, panel: Rect, y: f32) {
    out.push((A::SetPropertyTab(PropertyTab::Code), code_button(panel, y)));
}

pub(in crate::widgets) fn control_text(
    locale: op_editor_core::Locale,
    en: &'static str,
    zh: &'static str,
) -> &'static str {
    if matches!(
        locale,
        op_editor_core::Locale::ZhCn | op_editor_core::Locale::ZhTw
    ) {
        zh
    } else {
        en
    }
}
