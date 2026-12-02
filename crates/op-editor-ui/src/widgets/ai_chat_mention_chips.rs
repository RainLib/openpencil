//! Legacy skill/font strip and the shared thumbnail-free chip painter.

use super::ai_chat_panel_controls::{attachment_chip_rects, draw_label, ATTACHMENT_ROW_HEIGHT};
use super::icons::{draw_icon, Icon};
use super::{AIChatHit, AIChatPlaceholder, PaintCx};
use crate::{theme::Theme, Point2D, Rect};

impl AIChatPlaceholder<'_> {
    /// Total height of the legacy file and skill/font strips.
    pub(crate) fn attachment_row_h(&self) -> f32 {
        self.mention_row_h() + self.file_row_h()
    }

    pub(super) fn file_row_h(&self) -> f32 {
        if self.state.has_inline_layer_context() || self.state.pending_attachments.is_empty() {
            0.0
        } else {
            ATTACHMENT_ROW_HEIGHT
        }
    }

    pub(super) fn mention_row_bounds(&self, rect: Rect) -> Option<Rect> {
        let h = self.mention_row_h();
        if self.workbench || h == 0.0 || (self.is_minimized_panel() && !self.composer_only) {
            return None;
        }
        let rows = self.input_rows_rect(rect);
        let input = self.input_text_rect(rect);
        Some(Rect::xywh(
            rows.origin.x,
            input.origin.y + input.size.y + self.attachment_row_h() - h,
            rows.size.x,
            h,
        ))
    }

    pub(super) fn attachment_chip_targets(
        &self,
        rect: Rect,
    ) -> impl Iterator<Item = (Rect, AIChatHit, String)> + '_ {
        let rows = self.input_rows_rect(rect);
        let input = self.input_text_rect(rect);
        let row = Rect::xywh(
            rows.origin.x,
            input.origin.y + input.size.y,
            rows.size.x,
            ATTACHMENT_ROW_HEIGHT,
        );
        let count = if self.workbench
            || self.file_row_h() == 0.0
            || (self.is_minimized_panel() && !self.composer_only)
        {
            0
        } else {
            self.state.pending_attachments.len()
        };
        attachment_chip_rects(row, count, self.editor_column)
            .into_iter()
            .zip(&self.state.pending_attachments)
            .enumerate()
            .map(|(index, (rect, att))| {
                (rect, AIChatHit::RemoveAttachment(index), att.name.clone())
            })
    }

    pub(super) fn mention_row_h(&self) -> f32 {
        let context = &self.state.draft_context;
        if !context.browser_elements.is_empty()
            || (!self.state.has_inline_layer_context()
                && (context.skill.is_some() || !context.font_families.is_empty()))
        {
            ATTACHMENT_ROW_HEIGHT
        } else {
            0.0
        }
    }

    pub(super) fn mention_chips(
        &self,
        row: Rect,
    ) -> impl Iterator<Item = (Rect, AIChatHit, String)> + '_ {
        let context = &self.state.draft_context;
        let legacy = !self.state.has_inline_layer_context();
        let names = context
            .browser_elements
            .iter()
            .enumerate()
            .map(move |(index, _)| {
                (
                    AIChatHit::RemoveBrowserElement(index),
                    context.browser_chip_label(index).into_owned(),
                )
            })
            .chain(
                context
                    .skill
                    .iter()
                    .filter(move |_| legacy)
                    .map(|skill| (AIChatHit::RemoveMentionSkill, format!("/{}", skill.name()))),
            )
            .chain(
                context
                    .font_families
                    .iter()
                    .enumerate()
                    .filter(move |_| legacy)
                    .map(|(index, name)| (AIChatHit::RemoveMentionFont(index), name.clone())),
            );
        let count = context.browser_elements.len()
            + if legacy {
                usize::from(context.skill.is_some()) + context.font_families.len()
            } else {
                0
            };
        let gap = 5.0;
        let width = ((row.size.x - gap * count.saturating_sub(1) as f32) / count.max(1) as f32)
            .clamp(0.0, 128.0);
        (0..count)
            .map(move |i| {
                Rect::xywh(
                    row.origin.x + i as f32 * (width + gap),
                    row.origin.y + 3.0,
                    width,
                    22.0,
                )
            })
            .zip(names)
            .map(|(rect, (hit, name))| (rect, hit, name))
    }

    pub(super) fn paint_mention_chips(&self, cx: &mut PaintCx<'_>, row: Rect) {
        for (rect, hit, name) in self.mention_chips(row) {
            paint_context_chip(
                cx,
                &self.theme,
                rect,
                &name,
                matches!(hit, AIChatHit::RemoveBrowserElement(_)).then_some(Icon::Globe),
                false,
            );
        }
    }
}

pub(super) fn paint_context_chip(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    rect: Rect,
    name: &str,
    icon: Option<Icon>,
    selected: bool,
) {
    let fill = if selected {
        theme.row_selected_primary
    } else {
        theme.muted
    };
    cx.backend.fill_round_rect(rect, 6.0, fill);
    cx.backend.stroke_round_rect(rect, 6.0, theme.border, 1.0);
    let cy = rect.origin.y + rect.size.y * 0.5;
    let icon = icon.filter(|_| rect.size.x >= 46.0);
    let leading = if icon.is_some() { 16.0 } else { 0.0 };
    if let Some(icon) = icon {
        draw_icon(
            cx.backend,
            icon,
            Point2D::new(rect.origin.x + 6.0, cy - 6.0),
            12.0,
            theme.muted_foreground,
            1.4,
        );
    }
    let name = super::ai_chat_panel_footer::fit_footer_label(
        cx.backend,
        name,
        11.0,
        (rect.size.x - 26.0 - leading).max(0.0),
    );
    if !name.is_empty() {
        draw_label(
            cx,
            &name,
            11.0,
            theme.foreground,
            rect.origin.x + 7.0 + leading,
            cy + 4.0,
        );
    }
    if rect.size.x >= 16.0 {
        draw_icon(
            cx.backend,
            Icon::Close,
            Point2D::new(rect.origin.x + rect.size.x - 16.0, cy - 6.0),
            12.0,
            theme.muted_foreground,
            1.4,
        );
    }
}
