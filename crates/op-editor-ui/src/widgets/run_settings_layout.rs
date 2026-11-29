//! Resolve both popup layers for paint, input and the accessibility tree.

use op_editor_core::chat::IterationMode;
use op_editor_core::editor_ui_state::run_settings::{RunChildKind, RunControl as Control};
use op_editor_core::{EditorState, MAX_VARIANT_COUNT};

use super::ai_chat_run_settings::{exploration_allowed, model_scope, models, version_count};
use super::AIChatPlaceholder;
use crate::{Point2D, Rect};

pub(super) const TRIGGER_W: f32 = 27.0;
pub(super) const TRIGGER_H: f32 = 24.0;
const EDGE: f32 = 8.0;
const WIDTH: f32 = 340.0;
const ROOT_H: f32 = 228.25;
const GAP: f32 = 3.75;
const MODEL_ROW: f32 = 28.0;
const MODEL_HEADER: f32 = 40.0;
pub(super) const MODEL_VISIBLE_ROWS: usize = 6;

#[derive(Clone, Copy)]
pub(super) struct Row {
    pub control: Control,
    pub rect: Rect,
    pub enabled: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Popup {
    pub rect: Rect,
    pub alpha: f32,
    pub pivot: Point2D,
}

impl Popup {
    pub fn scale(self) -> f32 {
        0.95 + 0.05 * self.alpha
    }

    pub fn frame(self, rect: Rect) -> Rect {
        let scale = self.scale();
        Rect {
            origin: self.pivot + (rect.origin - self.pivot) * scale,
            size: rect.size * scale,
        }
    }
}

pub(super) struct ChildLayout {
    pub popup: Popup,
    pub rows: Vec<Row>,
    pub kind: RunChildKind,
}

pub(super) struct RunLayout {
    pub root: Popup,
    pub rows: Vec<Row>,
    pub child: Option<ChildLayout>,
    pub density: f32,
}

impl RunLayout {
    pub fn find(&self, target: Control) -> Option<Row> {
        self.rows.iter().find(|row| row.control == target).copied()
    }
}

pub(super) fn trigger(state: &EditorState, composer: Rect) -> Option<Rect> {
    trigger_bounds(state, composer).and_then(|(rect, enabled)| enabled.then_some(rect))
}

pub(super) fn trigger_bounds(state: &EditorState, composer: Rect) -> Option<(Rect, bool)> {
    let ui = &state.editor_ui;
    if ui.home.visible
        || ui.preview.mode
        || super::editor_navigation::owns_text(state)
        || ui.agent_settings_open
        || ui.prompt_center.open
        || ui.scene_template_center.open
        || ui.figma_import_open
        || ui.export_dialog_open
        || ui.login_modal_open
        || ui.save_name_dialog.open
    {
        return None;
    }
    let chat = AIChatPlaceholder::from_editor(state);
    if chat.editor_column {
        return super::ai_chat_pinned_composer::footer(&chat, composer)
            .map(|row| (row.run, !chat.is_streaming()));
    }
    if chat.is_streaming() || (chat.is_minimized_panel() && !chat.composer_only) {
        return None;
    }
    if chat.docks_as_card(composer) {
        return Some((
            super::editor_composer_card::run_trigger(&chat, composer),
            true,
        ));
    }
    let input = chat.input_rect(composer);
    let toolbar_y = input.origin.y
        + chat.mcp_notice_row_h()
        + chat.chip_row_h()
        + chat.input_area_height_for_rect(composer)
        + chat.attachment_row_h();
    Some((chat.footer_layout(composer, input, toolbar_y).speed, true))
}

fn clamp_pos(value: f32, size: f32, extent: f32) -> f32 {
    value.clamp(EDGE, (extent - EDGE - size).max(EDGE))
}

pub(super) fn resolve(
    state: &EditorState,
    composer: Rect,
    viewport: (f32, f32),
    now: u64,
) -> Option<RunLayout> {
    let (w, h) = viewport;
    let ui = &state.editor_ui;
    let run = &ui.run_settings;
    if !run.visible(ui.parallel_agents_picker_open) || w <= 2.0 * EDGE || h <= 2.0 * EDGE {
        return None;
    }
    let trigger = trigger(state, composer)?;
    let version_count = if model_scope(state).is_some() {
        usize::from(version_count(state))
    } else {
        0
    };
    let model_height = if version_count == 0 {
        0.0
    } else {
        32.0 + version_count as f32 * 31.0
    };
    let full_height = ROOT_H + model_height;
    let density = ((h - 2.0 * EDGE) / full_height).min(1.0);
    let height = full_height * density;
    let width = WIDTH.min(w - 2.0 * EDGE);
    let x = clamp_pos(trigger.origin.x, width, w);
    let y = clamp_pos(trigger.origin.y - GAP - height, height, h);
    let rect = Rect::xywh(x, y, width, height);
    let root = Popup {
        rect,
        alpha: run.amount(ui.parallel_agents_picker_open, now, ui.reduced_motion),
        pivot: Point2D::new(x, (y + height + GAP).min(h)),
    };
    let padding = 13.0_f32.min(width * 0.06);
    let inside = width - padding * 2.0;
    let content = |x, y, w, h| {
        Rect::xywh(
            rect.origin.x + x,
            rect.origin.y + y * density,
            w,
            h * density,
        )
    };
    let mut rows = Vec::with_capacity(14);
    let mut push = |control, rect, enabled| {
        rows.push(Row {
            control,
            rect,
            enabled,
        })
    };
    let cell = (inside - 20.0).max(0.0) / 6.0;
    for i in 0..6 {
        let n = i + 1;
        push(
            Control::Count(n),
            content(padding + i as f32 * (cell + 4.0), 36.5, cell, 28.0),
            true,
        );
    }
    let card = (inside - 4.0) / 2.0;
    push(
        Control::SplitScreens,
        content(padding, 72.5, card, 47.0),
        true,
    );
    push(
        Control::WholeVersions,
        content(padding + card + 4.0, 72.5, card, 47.0),
        !ui.home.variants_unavailable,
    );
    if version_count > 0 {
        for i in 0..version_count {
            push(
                Control::Version(i),
                content(padding, 124.0 + i as f32 * 31.0, inside, 28.0),
                true,
            );
        }
        push(
            Control::ResetModels,
            content(padding, 125.0 + version_count as f32 * 31.0, inside, 28.0),
            state
                .chat
                .version_models(MAX_VARIANT_COUNT)
                .iter()
                .any(Option::is_some),
        );
    }
    let combo_width = 56.0_f32.min(inside * 0.4);
    push(
        Control::Explore,
        content(
            width - padding - combo_width - 0.95,
            150.0 + model_height,
            combo_width,
            24.0,
        ),
        true,
    );
    let total = state.chat.sequential_exploration_count();
    let enabled = total != 0 && exploration_allowed(state, total);
    let chip_w = (inside - 8.0) / 3.0;
    for mode in IterationMode::ALL {
        push(
            Control::Iteration(mode),
            content(
                padding + mode.index() as f32 * (chip_w + 4.0),
                188.0 + model_height,
                chip_w,
                27.5,
            ),
            enabled,
        );
    }
    let child = run.child.and_then(|child| {
        let opener = rows.iter().find(|row| row.control == child.kind.opener())?;
        let anchor = opener.rect;
        let model_rows = if matches!(child.kind, RunChildKind::Version(_)) {
            models(state)
        } else {
            Vec::new()
        };
        let model_count = model_rows.len().min(MODEL_VISIBLE_ROWS);
        let (width, height): (f32, f32) = match child.kind {
            RunChildKind::Explore => (63.05, 176.0),
            RunChildKind::Version(_) => (
                302.0,
                MODEL_HEADER + MODEL_ROW * model_count.max(1) as f32 + 8.0,
            ),
        };
        let width = width.min(w - EDGE * 2.0);
        let height = height.min(h - EDGE * 2.0);
        let right = anchor.origin.x + anchor.size.x;
        let gap = if child.kind == RunChildKind::Explore {
            5.0
        } else {
            5.75
        };
        let x = clamp_pos(right - width, width, w);
        let y = clamp_pos(anchor.origin.y - height - gap, height, h);
        let rect = Rect::xywh(x, y, width, height);
        let popup = Popup {
            rect,
            alpha: child.amount(now, ui.reduced_motion),
            pivot: Point2D::new(x + width, (y + height + gap).min(h)),
        };
        let mut rows = Vec::new();
        match child.kind {
            RunChildKind::Explore => {
                let each = (height - 8.0) / 6.0;
                for i in 0..MAX_VARIANT_COUNT {
                    rows.push(Row {
                        control: Control::ExploreOption(i),
                        rect: Rect::xywh(x + 4.0, y + 4.0 + f32::from(i) * each, width - 8.0, each),
                        enabled: i == 0 || exploration_allowed(state, i + 1),
                    });
                }
            }
            RunChildKind::Version(_) => {
                rows.push(Row {
                    control: Control::Search,
                    rect: Rect::xywh(x + 8.0, y + 8.0, width - 16.0, 26.0),
                    enabled: true,
                });
                let first = run
                    .first_model
                    .min(model_rows.len().saturating_sub(MODEL_VISIBLE_ROWS));
                let each = MODEL_ROW
                    .min((height - MODEL_HEADER - 8.0).max(0.0) / model_count.max(1) as f32);
                for (i, model) in model_rows.iter().skip(first).take(model_count).enumerate() {
                    rows.push(Row {
                        control: Control::Model(model.index),
                        rect: Rect::xywh(
                            x + 4.0,
                            y + MODEL_HEADER + i as f32 * each,
                            width - 8.0,
                            each,
                        ),
                        enabled: model.enabled,
                    });
                }
            }
        }
        Some(ChildLayout {
            popup,
            rows,
            kind: child.kind,
        })
    });
    Some(RunLayout {
        root,
        rows,
        child,
        density,
    })
}
