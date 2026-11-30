//! Footer of the professional Chat dock. Paint, pointer, popover anchors and
//! accessibility read the same four targets, regardless of the draft height.

use op_editor_core::{ChatFooterButton as Button, EditorState};

#[path = "ai_chat_pinned_composer_input.rs"]
pub(crate) mod input;

use super::{
    icons::{draw_icon, Icon},
    AIChatHit, AIChatPlaceholder, PaintCx,
};
use crate::{Color, Point2D, Rect};

pub(super) const INPUT_INSET: f32 = 11.0;
pub(super) const TEXT_INSET: f32 = INPUT_INSET - super::ai_chat_input_text::INPUT_TEXT_X_PAD;
pub(super) const TEXT_TRIM: f32 = 5.0;

const ACTION_D: f32 = 20.0;
const MODEL_W: f32 = 83.0;

#[derive(Clone, Copy)]
pub(super) struct Footer {
    pub add: Rect,
    pub run: Rect,
    pub model: Rect,
    pub action: Rect,
}

pub(super) fn footer(panel: &AIChatPlaceholder<'_>, dock: Rect) -> Option<Footer> {
    if !panel.editor_column || dock.size.x < 122.0 || dock.size.y < 40.0 {
        return None;
    }
    use super::run_settings_layout::{TRIGGER_H, TRIGGER_W};
    let left = dock.origin.x;
    let right = left + dock.size.x;
    let y = dock.origin.y + dock.size.y - 20.5;
    let at = |x, w, h| Rect::xywh(x, y - h * 0.5, w, h);
    let action = at(right - 31.0, ACTION_D, ACTION_D);
    let model_right = action.origin.x - 8.0;
    let model_w = MODEL_W.min(model_right - left - 45.0 - TRIGGER_W - 2.0);
    let model = at(model_right - model_w, model_w, 24.0);
    Some(Footer {
        add: at(left + 7.0, 24.0, 24.0),
        run: at(model.origin.x - 2.0 - TRIGGER_W, TRIGGER_W, TRIGGER_H),
        model,
        action,
    })
}

impl AIChatPlaceholder<'_> {
    pub(super) fn uses_composer_picker(&self) -> bool {
        // Old/state-restored open pickers without a composer focus keep the
        // legacy search route until closed. All new dock opens set focus.
        self.editor_column && (!self.model_picker.open || self.composer_model_focus.is_some())
            || self.floating_draft()
    }

    pub(super) fn composer_context_trigger(&self, dock: Rect) -> Option<Rect> {
        footer(self, dock).map(|row| row.add).or_else(|| {
            self.floating_draft().then(|| {
                super::editor_composer_card::context_trigger(self.floating_text_card(dock))
            })
        })
    }

    pub(super) fn composer_model_trigger(&self, dock: Rect) -> Option<Rect> {
        footer(self, dock).map(|row| row.model).or_else(|| {
            self.floating_draft()
                .then(|| super::editor_composer_card::model_trigger(self.floating_text_card(dock)))
        })
    }

    pub(super) fn composer_text_rect(&self, rect: Rect) -> Rect {
        if !self.editor_column {
            return rect;
        }
        // Both TextArea and the inline atom editor add the same inner pad.
        let pad = super::ai_chat_input_text::INPUT_TEXT_X_PAD;
        Rect::xywh(
            rect.origin.x - pad,
            rect.origin.y,
            rect.size.x + 2.0 * pad,
            rect.size.y,
        )
    }
}

pub(super) fn action(panel: &AIChatPlaceholder<'_>) -> Option<AIChatHit> {
    if panel.is_streaming() {
        Some(AIChatHit::Stop)
    } else {
        (panel.state.selected_model_entry().is_some()
            && (!panel.state.input.effective_text().trim().is_empty()
                || !panel.state.pending_attachments.is_empty()))
        .then_some(AIChatHit::Send)
    }
}

pub(super) fn hit(panel: &AIChatPlaceholder<'_>, dock: Rect, point: Point2D) -> Option<AIChatHit> {
    let row = footer(panel, dock)?;
    if row.add.contains(point) {
        Some(AIChatHit::ToggleComposerContext)
    } else if row.run.contains(point) {
        Some(if panel.is_streaming() {
            AIChatHit::InactiveComposerControl
        } else {
            AIChatHit::ToggleParallelAgentsPicker
        })
    } else if row.model.contains(point) {
        Some(AIChatHit::ToggleModelPicker)
    } else if row.action.contains(point) {
        Some(action(panel).unwrap_or(AIChatHit::InactiveComposerControl))
    } else {
        None
    }
}

pub(super) fn hover(panel: &AIChatPlaceholder<'_>, dock: Rect, point: Point2D) -> Option<Button> {
    match hit(panel, dock, point)? {
        AIChatHit::ToggleComposerContext => Some(Button::AddAttachment),
        AIChatHit::ToggleParallelAgentsPicker => Some(Button::SpeedChip),
        AIChatHit::ToggleModelPicker => Some(Button::ModelPicker),
        AIChatHit::Send => Some(Button::Send),
        AIChatHit::Stop => Some(Button::Stop),
        _ => None,
    }
}

fn draw_label(cx: &mut PaintCx<'_>, text: &str, x: f32, baseline: f32, size: f32, color: Color) {
    super::ai_chat_panel_controls::draw_label(cx, text, size, color, x, baseline);
}

pub(super) fn empty_draft_hint(panel: &AIChatPlaceholder<'_>) -> Option<[&'static str; 3]> {
    use op_editor_core::editor_ui_state::chrome::BrowserLibraryMenu;
    if !panel.editor_column
        || panel.mention_ui.browser_library_menu == BrowserLibraryMenu::DownloadCopy
    {
        return None;
    }
    let sources = &panel.mention_ui.chat_mention_sources;
    let skills = sources
        .bundled_skills
        .as_ref()
        .is_some_and(|catalog| !catalog.is_empty())
        || sources
            .installed_skills
            .as_ref()
            .is_some_and(|catalog| !catalog.is_empty());
    let context = sources.attach_file;
    match (panel.locale, context, skills) {
        (_, false, false) => None,
        (op_i18n::Locale::ZhCn, true, true) => Some([
            "输入你的需求…  @ 上下文 · / 技能",
            "@ 上下文 · / 技能",
            "@ · /",
        ]),
        (op_i18n::Locale::ZhCn, true, false) => Some(["输入你的需求…  @ 上下文", "@ 上下文", "@"]),
        (op_i18n::Locale::ZhCn, false, true) => Some(["输入你的需求…  / 技能", "/ 技能", "/"]),
        (op_i18n::Locale::ZhTw, true, true) => Some([
            "輸入你的需求…  @ 上下文 · / 技能",
            "@ 上下文 · / 技能",
            "@ · /",
        ]),
        (op_i18n::Locale::ZhTw, true, false) => Some(["輸入你的需求…  @ 上下文", "@ 上下文", "@"]),
        (op_i18n::Locale::ZhTw, false, true) => Some(["輸入你的需求…  / 技能", "/ 技能", "/"]),
        (_, true, true) => Some([
            "Ask anything…  @ context · / skills",
            "@ context · / skills",
            "@ · /",
        ]),
        (_, true, false) => Some(["Ask anything…  @ context", "@ context", "@"]),
        (_, false, true) => Some(["Ask anything…  / skills", "/ skills", "/"]),
    }
}

pub(super) fn paint_placeholder(panel: &AIChatPlaceholder<'_>, cx: &mut PaintCx<'_>, text: Rect) {
    if !panel.state.input.effective_text().is_empty() {
        return;
    }
    let pad = super::ai_chat_input_text::INPUT_TEXT_X_PAD;
    let font = 13.0;
    let width = (text.size.x - 2.0 * pad).max(0.0);
    let hint = empty_draft_hint(panel);
    let label = hint.map_or(panel.label_input_placeholder.as_str(), |options| {
        // Prefer the complete compact hint over eliding one of the sources.
        options
            .into_iter()
            .find(|text| super::text_metrics::measure_chrome(cx.backend, text, font) <= width)
            .unwrap_or(options[2])
    });
    let label = super::ai_chat_panel_footer::fit_footer_label(cx.backend, label, font, width);
    let baseline = jian_widgets::centered_text_baseline_y(text, font) - 1.0;
    let color = if panel.theme.background.r < 0.5 {
        Color::rgb_u8(122, 122, 122)
    } else {
        panel.theme.muted_foreground
    };
    draw_label(cx, &label, text.origin.x + pad, baseline, font, color);
}

pub(super) fn paint(panel: &AIChatPlaceholder<'_>, cx: &mut PaintCx<'_>, row: Footer) {
    use op_editor_core::editor_ui_state::pickers::ComposerModelFocus;
    let theme = &panel.theme;
    let dark = theme.background.r < 0.5;
    super::composer_context_menu::paint_trigger(panel, cx, row.add);
    super::ai_chat_run_settings::paint_trigger(
        cx,
        panel,
        row.run,
        panel.run_trigger_hot || panel.footer_hover == Some(Button::SpeedChip),
    );
    let model_focused = panel.composer_model_focus == Some(ComposerModelFocus::Trigger);
    super::button::paint_button_feedback_wash(
        cx.backend,
        theme,
        row.model,
        6.0,
        panel.model_picker.open || panel.footer_hover == Some(Button::ModelPicker),
        panel.footer_pressed == Some(Button::ModelPicker),
    );
    if model_focused {
        cx.backend
            .stroke_round_rect(row.model, 6.0, theme.ring, 1.0);
    }
    let x = row.model.origin.x + 6.0;
    let y = row.model.origin.y + row.model.size.y * 0.5;
    let right = row.model.origin.x + row.model.size.x;
    let label = panel
        .state
        .selected_model_entry()
        .map_or(panel.label_no_models.as_str(), |model| {
            model.display_name.as_str()
        });
    let label = super::ai_chat_panel_footer::fit_footer_label(
        cx.backend,
        label,
        11.0,
        (right - x - 15.0).max(0.0),
    );
    let ink = theme.muted_foreground;
    draw_label(cx, &label, x, y + 3.85, 11.0, ink);
    draw_icon(
        cx.backend,
        Icon::ChevronDown,
        Point2D::new(right - 12.0, y - 5.5),
        10.0,
        ink,
        1.4,
    );

    let action = action(panel);
    let enabled = action.is_some();
    let stop = action == Some(AIChatHit::Stop);
    let button = if stop { Button::Stop } else { Button::Send };
    let hovered = panel.footer_hover == Some(button);
    let fill = if enabled && !stop {
        theme
            .foreground
            .with_alpha(if panel.footer_pressed == Some(button) {
                0.8
            } else if hovered {
                0.9
            } else {
                1.0
            })
    } else if dark {
        Color::rgb_u8(63, 63, 71)
    } else {
        theme.muted
    };
    cx.backend.fill_round_rect(row.action, ACTION_D * 0.5, fill);
    let center = row.action.origin + row.action.size * 0.5;
    if stop {
        cx.backend.fill_round_rect(
            Rect::xywh(center.x - 4.0, center.y - 4.0, 8.0, 8.0),
            1.8,
            theme.destructive,
        );
    } else {
        draw_icon(
            cx.backend,
            Icon::ArrowUp,
            center - Point2D::splat(7.0),
            14.0,
            if enabled {
                theme.background
            } else if dark {
                Color::rgb_u8(31, 31, 33)
            } else {
                theme.muted_foreground
            },
            1.6,
        );
    }
    if panel.action_focused && enabled {
        cx.backend
            .stroke_round_rect(row.action, ACTION_D * 0.5, theme.ring, 1.0);
    }
}

/// Only the pinned composer gains the new footer focus path.
pub(crate) fn pinned(state: &EditorState) -> bool {
    super::editor_workspace::active(state)
        && state.editor_ui.chat_tab_available()
        && state.editor_ui.chat_pinned()
        && super::editor_workspace::sidebar_fraction(state) >= 1.0
}
