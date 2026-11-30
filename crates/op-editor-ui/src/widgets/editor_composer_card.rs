//! Professional Composer card. The floating editor shares one rectangle
//! with paint, pointer input, the IME anchor and the run-settings popup.

use super::{
    composer_inline_draft as inline,
    editor_workspace::{COMPOSER_MIN_SIDE_HEIGHT, COMPOSER_REST_HEIGHT},
    icons::{draw_icon, Icon},
    AIChatHit, AIChatPlaceholder, PaintCx,
};
use crate::{Color, Point2D, Rect, TextLayout};

const DRAFT_STACK_TRIM: f32 = 56.5;

impl AIChatPlaceholder<'_> {
    pub(super) fn floating_draft(&self) -> bool {
        self.floating_workbench
            && !self.is_streaming()
            && self.state.pending_attachments.is_empty()
            && self.mcp_notice.is_none()
            && self.style_receipt.is_none()
            && (!self.model_picker.open || self.composer_model_focus.is_some())
    }

    pub(super) fn docks_as_card(&self, rect: Rect) -> bool {
        self.floating_draft()
            || (rect.size.y <= COMPOSER_MIN_SIDE_HEIGHT && self.workbench_composer_resting())
    }

    fn draft_can_send(&self) -> bool {
        !self.state.available_models.is_empty()
            && !self.state.input.effective_text().trim().is_empty()
    }

    pub(super) fn floating_text_card(&self, rect: Rect) -> Rect {
        let h = self.mention_row_h();
        Rect::xywh(
            rect.origin.x,
            rect.origin.y + h,
            rect.size.x,
            (rect.size.y - h).max(0.0),
        )
    }
}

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

pub(super) fn draft_height(panel: &AIChatPlaceholder<'_>, width: f32) -> f32 {
    let height = if inline::line_count(panel, (width - 141.0).max(0.0)) == 1 {
        COMPOSER_REST_HEIGHT
    } else {
        let rows = inline::line_count(panel, (width - 24.0).max(0.0)).max(2);
        DRAFT_STACK_TRIM + rows as f32 * inline::LINE_H
    };
    height + panel.mention_row_h()
}

fn stacked(rect: Rect) -> bool {
    rect.size.y > COMPOSER_REST_HEIGHT
}

pub(super) fn draft_input(rect: Rect) -> Rect {
    let p = rect.origin;
    let w = rect.size.x;
    if stacked(rect) {
        Rect::xywh(
            p.x + 11.0,
            p.y + 14.0,
            (w - 24.0).max(0.0),
            (rect.size.y - 55.0).max(0.0),
        )
    } else {
        Rect::xywh(p.x + 41.0, p.y + 11.5, (w - 141.0).max(0.0), 21.0)
    }
}

pub(super) fn resting_inline_input(rect: Rect) -> Rect {
    Rect::xywh(
        rect.origin.x + 14.0,
        rect.origin.y + 16.0,
        (rect.size.x - 28.0).max(0.0),
        21.0,
    )
}

fn draft_layout(rect: Rect) -> Layout {
    let right = rect.origin.x + rect.size.x;
    let y = rect.origin.y + rect.size.y - if stacked(rect) { 32.5 } else { 34.0 };
    Layout {
        add: Rect::xywh(rect.origin.x + 7.0, y, 24.0, 24.0),
        input: draft_input(rect),
        send: Rect::xywh(right - 31.0, y + 2.0, 20.0, 20.0),
    }
}

pub(super) fn model_trigger(rect: Rect) -> Rect {
    let send = draft_layout(rect).send;
    Rect::xywh(send.origin.x - 26.0, send.origin.y + 2.0, 18.0, 16.0)
}

pub(super) fn context_trigger(rect: Rect) -> Rect {
    draft_layout(rect).add
}

pub(super) fn run_trigger(panel: &AIChatPlaceholder<'_>, rect: Rect) -> Rect {
    use super::run_settings_layout::{TRIGGER_H, TRIGGER_W};
    if panel.floating_draft() {
        let send = draft_layout(panel.floating_text_card(rect)).send;
        return Rect::xywh(
            send.origin.x - 59.0,
            send.origin.y - 2.0,
            TRIGGER_W,
            TRIGGER_H,
        );
    }
    let send = layout(rect).send;
    Rect::xywh(
        send.origin.x - 56.0,
        send.origin.y - 0.5,
        TRIGGER_W,
        TRIGGER_H,
    )
}

pub(super) fn hit(panel: &AIChatPlaceholder<'_>, rect: Rect, point: Point2D) -> AIChatHit {
    let floating = panel.floating_draft();
    let controls = if floating {
        draft_layout(panel.floating_text_card(rect))
    } else {
        layout(rect)
    };
    if floating
        && (panel.model_picker.open
            || model_trigger(panel.floating_text_card(rect)).contains(point))
    {
        AIChatHit::ToggleModelPicker
    } else if controls.add.contains(point) && floating {
        AIChatHit::ToggleComposerContext
    } else if controls.add.contains(point) {
        AIChatHit::AddAttachment
    } else if run_trigger(panel, rect).contains(point) {
        AIChatHit::ToggleParallelAgentsPicker
    } else if floating && controls.send.contains(point) && panel.draft_can_send() {
        AIChatHit::Send
    } else if floating {
        // The card still blocks the zoom controls painted underneath it.
        // Its empty footer, however, is not part of the editable text field.
        if controls.input.contains(point) {
            inline::hit(panel, controls.input, point)
        } else {
            AIChatHit::Inside
        }
    } else if panel.state.has_inline_layer_context() {
        inline::hit(panel, resting_inline_input(rect), point)
    } else {
        AIChatHit::FocusInput
    }
}

pub(super) fn paint(panel: &AIChatPlaceholder<'_>, cx: &mut PaintCx<'_>, rect: Rect) {
    let theme = &panel.theme;
    let floating = panel.floating_draft();
    let (mut fill, stroke) = theme.editor_panel_colors();
    if floating && theme.background.r < 0.5 {
        fill = Color::rgb_u8(0x27, 0x27, 0x2a);
    }
    let radius = if rect.size.y <= 52.0 {
        rect.size.y * 0.5
    } else {
        20.0
    };
    cx.backend.fill_round_rect(rect, radius, fill);
    cx.backend.stroke_round_rect(rect, radius, stroke, 1.0);
    cx.backend.save();
    cx.backend.clip_round_rect(rect, radius);
    let text_card = panel.floating_text_card(rect);
    let Layout { add, input, send } = if floating {
        draft_layout(text_card)
    } else {
        layout(rect)
    };
    super::ai_chat_run_settings::paint_trigger(
        cx,
        panel,
        run_trigger(panel, rect),
        panel.run_trigger_hot
            || panel.footer_hover == Some(op_editor_core::ChatFooterButton::SpeedChip),
    );
    if floating {
        super::composer_context_menu::paint_trigger(panel, cx, add);
    } else {
        draw_icon(
            cx.backend,
            Icon::Plus,
            add.origin + Point2D::new(5.0, 7.0),
            14.0,
            theme.muted_foreground,
            1.4,
        );
    }
    let enabled = floating && panel.draft_can_send();
    cx.backend.fill_round_rect(
        send,
        send.size.y * 0.5,
        if enabled {
            theme.foreground
        } else {
            theme.muted
        },
    );
    draw_icon(
        cx.backend,
        Icon::ArrowUp,
        send.origin + Point2D::splat((send.size.y - 14.0) * 0.5),
        14.0,
        if enabled {
            theme.background
        } else {
            theme.muted_foreground
        },
        1.4,
    );
    if floating {
        if let Some(row) = panel.mention_row_bounds(rect) {
            panel.paint_mention_chips(cx, row);
        }
        if stacked(text_card) {
            inline::measure_compact_width(panel, (rect.size.x - 141.0).max(0.0), &mut *cx.backend);
        }
        let trigger = model_trigger(text_card);
        let active = panel.model_picker.open
            || panel.footer_hover == Some(op_editor_core::ChatFooterButton::ModelPicker);
        if active {
            cx.backend.fill_round_rect(trigger, 4.0, theme.button_hover);
        }
        if panel.composer_model_focus
            == Some(op_editor_core::editor_ui_state::pickers::ComposerModelFocus::Trigger)
        {
            cx.backend.stroke_round_rect(trigger, 4.0, theme.ring, 1.0);
        }
        draw_icon(
            cx.backend,
            Icon::ChevronDown,
            trigger.origin + Point2D::new(4.0, 3.0),
            10.0,
            theme.muted_foreground,
            1.4,
        );
        inline::paint(
            panel,
            cx,
            input,
            panel.state.focused && !panel.model_picker.open,
        );
        cx.backend.restore();
        return;
    }
    if panel.state.has_inline_layer_context() {
        inline::paint(panel, cx, resting_inline_input(rect), false);
        cx.backend.restore();
        return;
    }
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
