//! Resting Composer face. Focus unfolds the real editor; attachments are
//! dispatched through the same action used by its expanded footer.

use super::{
    icons::{draw_icon, Icon},
    AIChatHit, AIChatPlaceholder, PaintCx,
};
use crate::{Point2D, Rect, TextLayout};

struct Layout {
    add: Rect,
    input: Rect,
    send: Rect,
}

fn layout(rect: Rect) -> Layout {
    let y = rect.origin.y + rect.size.y - 34.0;
    let left = rect.origin.x + 8.0;
    let right = rect.origin.x + rect.size.x - 8.0;
    Layout {
        add: Rect::xywh(left, y, 24.0, 28.0),
        input: Rect::xywh(left + 32.0, y, (right - left - 104.0).max(0.0), 28.0),
        send: Rect::xywh(right - 26.0, y + 2.0, 24.0, 24.0),
    }
}

pub(super) fn run_trigger(rect: Rect) -> Rect {
    use super::run_settings_layout::{TRIGGER_H, TRIGGER_W};
    let send = layout(rect).send;
    Rect::xywh(
        send.origin.x - 56.0,
        send.origin.y - 0.5,
        TRIGGER_W,
        TRIGGER_H,
    )
}

pub(super) fn hit(rect: Rect, point: Point2D) -> AIChatHit {
    if layout(rect).add.contains(point) {
        AIChatHit::AddAttachment
    } else if run_trigger(rect).contains(point) {
        AIChatHit::ToggleParallelAgentsPicker
    } else {
        AIChatHit::FocusInput
    }
}

pub(super) fn paint(panel: &AIChatPlaceholder<'_>, cx: &mut PaintCx<'_>, rect: Rect) {
    let theme = &panel.theme;
    let (fill, stroke) = theme.editor_panel_colors();
    let radius = if rect.size.y <= 52.0 {
        rect.size.y * 0.5
    } else {
        20.0
    };
    cx.backend.fill_round_rect(rect, radius, fill);
    cx.backend.stroke_round_rect(rect, radius, stroke, 1.0);
    cx.backend.save();
    cx.backend.clip_round_rect(rect, radius);
    let Layout { add, input, send } = layout(rect);
    super::ai_chat_run_settings::paint_trigger(
        cx,
        panel,
        run_trigger(rect),
        panel.run_trigger_hot
            || panel.footer_hover == Some(op_editor_core::ChatFooterButton::SpeedChip),
    );
    draw_icon(
        cx.backend,
        Icon::Plus,
        add.origin + Point2D::new(5.0, 7.0),
        14.0,
        theme.muted_foreground,
        1.4,
    );
    cx.backend.fill_round_rect(send, 12.0, theme.muted);
    draw_icon(
        cx.backend,
        Icon::ArrowUp,
        send.origin + Point2D::splat(5.0),
        14.0,
        theme.muted_foreground,
        1.4,
    );
    let selected = (panel.selected_count > 0).then(|| panel.selection_chip_label());
    let tall = rect.size.y >= 74.0;
    let (x, y, width) = if tall {
        (
            rect.origin.x + 14.0,
            rect.origin.y + 16.0,
            rect.size.x - 28.0,
        )
    } else {
        (input.origin.x, input.origin.y + 10.0, input.size.x)
    };
    if let Some(label) = selected.as_deref() {
        let chip = super::file_menu::truncate_to_width(cx, label, 11.0, (width - 12.0).max(0.0));
        let w = cx.backend.measure_text_family(&chip, 11.0, "system-ui");
        cx.backend
            .stroke_round_rect(Rect::xywh(x, y - 2.0, w + 12.0, 19.0), 4.0, stroke, 1.0);
        draw_label(cx, &chip, x + 6.0, y + 11.0, 11.0, theme.muted_foreground);
    }
    if tall || selected.is_none() {
        let baseline = if tall {
            y + if selected.is_some() { 32.0 } else { 15.0 }
        } else {
            y + 9.0
        };
        let label =
            super::file_menu::truncate_to_width(cx, &panel.label_input_placeholder, 12.0, width);
        draw_label(cx, &label, x, baseline, 12.0, theme.muted_foreground);
    }
    cx.backend.restore();
}

fn draw_label(cx: &mut PaintCx<'_>, label: &str, x: f32, y: f32, size: f32, color: crate::Color) {
    let text = TextLayout::single_run(label, "system-ui", size, color.to_jian(), Point2D::ZERO);
    cx.backend.draw_text(&text, Point2D::new(x, y));
}
