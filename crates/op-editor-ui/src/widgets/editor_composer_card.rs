//! One professional composer surface shared by the canvas, Layers rail
//! and Chat rail. Only the dock position, wrapped draft and context size it.

use super::{
    ai_chat_mcp_notice,
    ai_chat_pinned_composer::{self as footer, INPUT_INSET},
    composer_inline_draft as inline,
    editor_workspace::{COMPOSER_MIN_SIDE_HEIGHT, COMPOSER_REST_HEIGHT},
    AIChatHit, AIChatPlaceholder, PaintCx, TOP_BAR_HEIGHT,
};
use crate::{Color, Point2D, Rect};

const COMPACT_TEXT_X: f32 = 41.0;
const COMPACT_TEXT_RIGHT: f32 = 100.0;
const STACK_TEXT_RIGHT: f32 = 13.0;
const CHROME_H: f32 = 56.5;
const CONTEXT_TOP: f32 = 5.0;

struct DraftSize {
    compact: bool,
    lines: usize,
    height: f32,
}

fn compact_right(panel: &AIChatPlaceholder<'_>, width: f32) -> f32 {
    let extra =
        if !panel.editor_column && panel.composer_sidebar_fraction == 0.0 && panel.is_streaming() {
            28.0
        } else {
            0.0
        };
    COMPACT_TEXT_RIGHT + footer::model_label_width(panel, width) + extra
}

fn compact_width(panel: &AIChatPlaceholder<'_>, width: f32) -> f32 {
    (width - COMPACT_TEXT_X - compact_right(panel, width)).max(0.0)
}

fn draft_size(panel: &AIChatPlaceholder<'_>, width: f32, sidebar: f32) -> DraftSize {
    let wraps = sidebar < 1.0 && inline::line_count(panel, compact_width(panel, width)) > 1;
    let compact = !wraps && sidebar == 0.0;
    let lines =
        if compact {
            1
        } else {
            inline::line_count(panel, (width - INPUT_INSET - STACK_TEXT_RIGHT).max(0.0))
                .max(if wraps { 2 } else { 1 })
        };
    let idle = COMPOSER_REST_HEIGHT + (COMPOSER_MIN_SIDE_HEIGHT - COMPOSER_REST_HEIGHT) * sidebar;
    let idle = if panel.mention_ui.welcome.landing {
        idle.max(100.)
    } else {
        idle
    };
    DraftSize {
        compact,
        lines,
        height: if lines == 1 {
            idle
        } else {
            idle.max(CHROME_H + lines as f32 * inline::LINE_H)
        },
    }
}

pub(super) fn height(panel: &AIChatPlaceholder<'_>, width: f32, sidebar: f32) -> f32 {
    draft_height(panel, width, sidebar) + super::editor_canvas_conversation::height(panel, sidebar)
}

fn draft_height(panel: &AIChatPlaceholder<'_>, width: f32, sidebar: f32) -> f32 {
    draft_size(panel, width, sidebar).height
        + panel.mcp_notice_row_h()
        + panel.chip_row_h()
        + panel.pre_draft_context_h(width)
}

pub(super) fn surface_rect(panel: &AIChatPlaceholder<'_>, dock: Rect) -> Rect {
    if !panel.editor_column {
        let h = draft_height(panel, dock.size.x, panel.composer_sidebar_fraction).min(dock.size.y);
        return Rect::xywh(
            dock.origin.x,
            dock.origin.y + dock.size.y - h,
            dock.size.x,
            h,
        );
    }
    let bottom = dock.origin.y + dock.size.y;
    let max = ((bottom - TOP_BAR_HEIGHT) * 0.55).max(1.0).min(dock.size.y);
    let h = height(panel, dock.size.x, 1.0).min(max);
    Rect::xywh(dock.origin.x, bottom - h, dock.size.x, h)
}

pub(super) struct Layout {
    pub surface: Rect,
    pub context: Rect,
    pub notice: Option<Rect>,
    pub text: Rect,
}

pub(super) fn layout(panel: &AIChatPlaceholder<'_>, dock: Rect) -> Layout {
    let surface = surface_rect(panel, dock);
    let (x, y, w, h) = (
        surface.origin.x,
        surface.origin.y,
        surface.size.x,
        surface.size.y,
    );
    let sidebar = panel.composer_sidebar_fraction;
    let draft = draft_size(panel, w, sidebar);
    let row_h = super::ai_chat_panel_controls::ATTACHMENT_ROW_HEIGHT;
    // On a short viewport the draft can scroll, but title/notice/chips
    // cannot push its first editable line or the footer out of the card.
    let body_min = if draft.compact {
        COMPOSER_REST_HEIGHT
    } else {
        draft.height.min(CHROME_H + inline::LINE_H)
    };
    let budget = (h - body_min).max(0.0);
    let notice_h = panel.mcp_notice_row_h();
    let notice_h = if notice_h <= budget { notice_h } else { 0.0 };
    let chip_h = panel.chip_row_h();
    let chip_h = if chip_h <= budget - notice_h {
        chip_h
    } else {
        0.0
    };
    let staged_h = panel
        .pre_draft_context_h(w)
        .min(((budget - notice_h - chip_h) / row_h).floor() * row_h);
    let context_h = notice_h + chip_h + staged_h;
    let text_top = if draft.compact {
        // Stay on the footer's baseline even as a chip is inserted above.
        h - 32.5
    } else if draft.lines == 1 && sidebar < 1.0 {
        context_h + 11.5 + 2.5 * sidebar
    } else {
        context_h + 14.0
    };
    // Keep the wide part of the field out of the footer until the rail
    // transition has lifted its row clear of the controls.
    let inset_blend = ((sidebar - 0.65) / 0.35).clamp(0.0, 1.0);
    let (left, right) = if draft.lines == 1 {
        (
            COMPACT_TEXT_X + (INPUT_INSET - COMPACT_TEXT_X) * inset_blend,
            compact_right(panel, w) + (STACK_TEXT_RIGHT - compact_right(panel, w)) * inset_blend,
        )
    } else {
        (INPUT_INSET, STACK_TEXT_RIGHT)
    };
    let text_limit = if draft.compact || (draft.lines == 1 && sidebar < 1.0) {
        h
    } else {
        h - (CHROME_H - 14.0 - 1.5)
    };
    let context_x = x + INPUT_INSET;
    let context_y = y + CONTEXT_TOP;
    let context_w = (w - 2.0 * INPUT_INSET).max(0.0);
    Layout {
        surface,
        context: Rect::xywh(
            context_x,
            context_y + notice_h,
            context_w,
            chip_h + staged_h,
        ),
        notice: (notice_h > 0.0).then(|| Rect::xywh(context_x, context_y, context_w, notice_h)),
        text: Rect::xywh(
            x + left,
            y + text_top.max(0.0),
            (w - left - right).max(0.0),
            (draft.lines as f32 * inline::LINE_H + 1.5)
                .min((text_limit - text_top.max(0.0)).max(0.0)),
        ),
    }
}

pub(super) fn hit(panel: &AIChatPlaceholder<'_>, dock: Rect, point: Point2D) -> Option<AIChatHit> {
    if let Some(hit) = super::editor_canvas_conversation::hit(panel, dock, point) {
        return Some(hit);
    }
    let layout = layout(panel, dock);
    if !layout.surface.contains(point) {
        return None;
    }
    if panel.model_picker.open {
        return Some(AIChatHit::ToggleModelPicker);
    }
    if let Some(hit) = footer::hit(panel, dock, point) {
        return Some(hit);
    }
    if layout.notice.is_some_and(|notice| notice.contains(point)) {
        return Some(AIChatHit::OpenMcpSettings);
    }
    if layout.context.size.y >= panel.chip_row_h() {
        if panel
            .style_receipt_clear_rect(layout.context)
            .is_some_and(|r| r.contains(point))
        {
            return Some(AIChatHit::ClearPinnedStyle);
        }
        if panel
            .selection_chip_clear_rect(layout.context)
            .is_some_and(|r| r.contains(point))
        {
            return Some(AIChatHit::ClearSelection);
        }
        let chips = panel.chip_row(layout.context);
        if [chips.style, chips.selection]
            .into_iter()
            .flatten()
            .any(|chip| chip.contains(point))
        {
            return Some(AIChatHit::FocusInput);
        }
    }
    if let Some(hit) = panel.workbench_context_hit(dock, point) {
        return Some(hit);
    }
    if (!panel.is_streaming()
        || super::editor_canvas_conversation::present(panel, panel.composer_sidebar_fraction))
        && layout.text.size.y > 0.0
        && layout.text.contains(point)
    {
        return Some(if panel.state.draft_end() == 0 {
            AIChatHit::FocusInput
        } else {
            inline::hit(panel, layout.text, point)
        });
    }
    Some(AIChatHit::Inside)
}

pub(super) fn paint(panel: &AIChatPlaceholder<'_>, cx: &mut PaintCx<'_>, dock: Rect) {
    let layout = layout(panel, dock);
    super::editor_canvas_conversation::paint(panel, cx, dock);
    let rect = layout.surface;
    let theme = &panel.theme;
    let (mut fill, stroke) = theme.editor_panel_colors();
    if theme.background.r < 0.5 {
        fill = Color::rgb_u8(39, 39, 42);
    }
    let radius = (22.0 - 2.0 * panel.composer_sidebar_fraction).min(rect.size.y * 0.5);
    cx.backend.fill_round_rect(rect, radius, fill);
    cx.backend.stroke_round_rect(rect, radius, stroke, 1.0);
    cx.backend.save();
    cx.backend.clip_round_rect(rect, radius);
    if let (Some(notice), Some(label)) = (layout.notice, panel.mcp_notice.as_deref()) {
        ai_chat_mcp_notice::paint_mcp_notice(cx, notice, *theme, label);
    }
    if layout.context.size.y >= panel.chip_row_h() {
        super::ai_chat_chip_row::paint_chip_row(cx, theme, panel, layout.context);
    }
    panel.paint_pinned_context(cx, dock);
    if panel.composer_sidebar_fraction < 1.0
        && layout.text.size.x != compact_width(panel, rect.size.x)
    {
        inline::measure_compact_width(panel, compact_width(panel, rect.size.x), &mut *cx.backend);
    }
    if layout.text.size.y > 0.0 {
        inline::paint(
            panel,
            cx,
            layout.text,
            panel.state.focused && !panel.model_picker.open,
        );
    }
    if let Some(row) = footer::footer(panel, dock) {
        footer::paint(panel, cx, row);
    }
    cx.backend.restore();
}
