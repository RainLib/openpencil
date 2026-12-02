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
    if visible.shape.is_some_and(|p| p.note) {
        return super::note::HEIGHT;
    }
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

pub(crate) fn code_height(profile: shape::ShapeProfile) -> f32 {
    let base = if profile.browser_import { 136.0 } else { 106.0 };
    base + format_extra(profile)
}

fn format_extra(profile: shape::ShapeProfile) -> f32 {
    if profile.markup_open {
        52.0
    } else {
        0.0
    }
}

const MARKUP_FORMATS: [(bool, &str); 2] = [(false, "HTML + Tailwind"), (true, "HTML")];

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
    if panel.shape.is_some_and(|p| p.note) {
        return super::note::paint(cx, panel, rect, y, edit);
    }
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
    if let Some(profile) = panel.shape.filter(|profile| profile.code) {
        header_label(cx, theme, rect, y, panel.labels.tab_code);
        super::shape_paint::button_icon(
            cx,
            theme,
            shape::trailing(rect, y + 7.0, 0),
            Icon::Settings,
            true,
        );
        let framework = shape::row(rect, y + 36.0);
        let format = MARKUP_FORMATS[usize::from(panel.codegen.design_markup_plain)].1;
        super::shape_paint::surface(cx, theme, framework);
        text(cx, framework, format, 8.0, 11.0, theme.foreground);
        super::shape_paint::button_icon(
            cx,
            theme,
            shape::trailing(rect, y + 36.0, 0),
            if profile.markup_open {
                Icon::ChevronUp
            } else {
                Icon::ChevronDown
            },
            true,
        );
        if profile.markup_open {
            for (i, (plain, label)) in MARKUP_FORMATS.into_iter().enumerate() {
                let row = shape::row(rect, y + 62.0 + i as f32 * 26.0);
                if plain == panel.codegen.design_markup_plain {
                    cx.backend.fill_round_rect(row, 6.0, theme.secondary);
                }
                text(cx, row, label, 8.0, 11.0, theme.foreground);
            }
        }
        let extra = format_extra(profile);
        let [copy, export] = shape::halves(rect, y + extra + 66.0);
        button(
            cx,
            theme,
            copy,
            control_text(panel.locale, "Copy HTML", "复制 HTML"),
            None,
        );
        button(
            cx,
            theme,
            export,
            control_text(panel.locale, "Export HTML", "导出 HTML"),
            None,
        );
        if profile.browser_import {
            button(
                cx,
                theme,
                shape::row(rect, y + extra + 96.0),
                control_text(panel.locale, "Import Web via Browser", "用浏览器导入网页"),
                None,
            );
        }
        y += code_height(profile);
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

pub(crate) fn push_code_action(
    out: &mut Vec<(A, Rect)>,
    panel: Rect,
    y: f32,
    profile: shape::ShapeProfile,
) {
    use crate::widgets::property_panel_action::CodegenAction;
    out.push((
        A::SetPropertyTab(PropertyTab::Code),
        shape::trailing(panel, y + 7.0, 0),
    ));
    out.push((
        A::Codegen(CodegenAction::ToggleDesignMarkup),
        shape::row(panel, y + 36.0),
    ));
    if profile.markup_open {
        for (i, (plain, _)) in MARKUP_FORMATS.into_iter().enumerate() {
            out.push((
                A::Codegen(CodegenAction::SelectDesignMarkup(plain)),
                shape::row(panel, y + 62.0 + i as f32 * 26.0),
            ));
        }
    }
    let extra = format_extra(profile);
    let [copy, export] = shape::halves(panel, y + extra + 66.0);
    out.push((A::Codegen(CodegenAction::CopyDesignMarkup), copy));
    out.push((A::Codegen(CodegenAction::ExportDesignMarkup), export));
    if profile.browser_import {
        out.push((A::OpenBrowserImport, shape::row(panel, y + extra + 96.0)));
    }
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

pub(crate) fn commit_context(state: &mut op_editor_core::EditorState, draft: &str) {
    use op_editor_core::PenNodeExt;
    let anchor = state.selection.anchor.clone();
    if !state.is_editable(&anchor) {
        return;
    }
    let Some(node) = op_editor_core::walkers::find_node_mut(state.active_children_mut(), &anchor)
    else {
        return;
    };
    let draft = draft.trim();
    let next = (!draft.is_empty()).then(|| draft.to_owned());
    if node.base().explain != next {
        node.base_mut().explain = next;
        state.mark_document_changed();
    }
}
