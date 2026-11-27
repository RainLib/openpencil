//! The composer's two parallel dispatch modes share one count picker.

use super::ai_chat_panel::{AIChatPlaceholder, FooterLayout};
use super::ai_chat_panel_controls::draw_label;
use super::ai_chat_panel_footer::{fit_footer_label, footer_label_baseline};
use super::icons::{draw_icon, Icon};
use super::PaintCx;
use crate::{Point2D, Rect};
use op_editor_core::chat::VariantModelChoice;
use op_editor_core::{EditorState, MAX_VARIANT_COUNT};

const SPLIT: u32 = 7;
const VERSIONS: u32 = 8;
const MODELS_START: u32 = 9;
const MODELS_RESET: u32 = MODELS_START + 2 * MAX_VARIANT_COUNT as u32;
const MODEL_ROW: f32 = 26.0;

pub(super) struct RunSettingsLayout {
    pub rect: Rect,
    pub counts: [Rect; 6],
    pub modes: [Rect; 2],
    pub model_rows: Vec<Rect>,
    pub reset_models: Option<Rect>,
}

fn layout(panel: Rect, footer: &FooterLayout, model_count: usize) -> RunSettingsLayout {
    let width = (panel.size.x - 20.0).clamp(200.0, 340.0);
    let right = footer.stop.origin.x + footer.stop.size.x;
    let stacked = width < 292.0;
    let base_height = if stacked { 201.0 } else { 152.0 };
    let height = base_height + model_count as f32 * MODEL_ROW;
    let rect = Rect::xywh(
        right - width,
        footer.speed.origin.y - height - 6.0,
        width,
        height,
    );
    let count_w = (width - 24.0 - 5.0 * 4.0) / 6.0;
    let mode_w = if stacked {
        width - 24.0
    } else {
        (width - 24.0 - 4.0) / 2.0
    };
    let counts = std::array::from_fn(|i| {
        Rect::xywh(
            rect.origin.x + 12.0 + i as f32 * (count_w + 4.0),
            rect.origin.y + 32.0,
            count_w,
            26.0,
        )
    });
    let modes = std::array::from_fn(|i| {
        let step = i as f32;
        Rect::xywh(
            rect.origin.x + 12.0 + if stacked { 0.0 } else { step * (mode_w + 4.0) },
            rect.origin.y + 65.0 + if stacked { step * 49.0 } else { 0.0 },
            mode_w,
            45.0,
        )
    });
    RunSettingsLayout {
        rect,
        counts,
        modes,
        model_rows: (0..model_count)
            .map(|i| {
                Rect::xywh(
                    rect.origin.x + 12.0,
                    rect.origin.y + base_height - 36.0 + i as f32 * MODEL_ROW,
                    width - 24.0,
                    24.0,
                )
            })
            .collect(),
        reset_models: (model_count > 0).then(|| {
            Rect::xywh(
                rect.origin.x + 12.0,
                rect.origin.y + height - 33.0,
                width - 24.0,
                24.0,
            )
        }),
    }
}

/// WASM owns no native transports. Native mobile shares the paint code but
/// does not run this variants launcher.
pub(super) fn model_scope(state: &EditorState) -> Option<bool> {
    if cfg!(target_arch = "wasm32") || state.editor_ui.agent_settings.web_served_models {
        Some(true)
    } else {
        state.editor_ui.external_cli_available.then_some(false)
    }
}

pub(super) fn version_model_control_open(state: &EditorState) -> bool {
    state.editor_ui.parallel_agents_picker_open
        && state.chat.team_build_separate
        && !state.editor_ui.home.variants_unavailable
        && model_scope(state).is_some()
}

pub(super) fn cycle_version_model(state: &mut EditorState, slot: usize, forward: bool) {
    if !version_model_control_open(state)
        || slot as u32 >= state.chat.agent_team_size
        || slot >= usize::from(MAX_VARIANT_COUNT)
    {
        return;
    }
    let daemon = model_scope(state).expect("version control checked scope");
    let chat = &mut state.chat;
    let choice = chat.version_models(MAX_VARIANT_COUNT)[slot].as_ref();
    let entries: Vec<_> = std::iter::once(None)
        .chain(
            chat.available_models
                .iter()
                .enumerate()
                .filter_map(|(index, entry)| {
                    chat.version_model_allowed(entry, daemon)
                        .then_some(Some(index))
                }),
        )
        .collect();
    let current = entries.iter().position(|entry| {
        entry
            .and_then(|index| VariantModelChoice::for_entry(&chat.available_models[index]))
            .as_ref()
            == choice
    });
    let next = match (current, forward) {
        (Some(i), true) => (i + 1) % entries.len(),
        (Some(i), false) => (i + entries.len() - 1) % entries.len(),
        (None, _) => 0, // A vanished choice goes back to the main model.
    };
    chat.set_version_model(slot, entries[next], daemon);
}

impl AIChatPlaceholder<'_> {
    pub(super) fn separate_team_selected(&self) -> bool {
        self.variants_available && self.state.team_build_separate
    }

    pub(super) fn run_settings_at(&self, panel: Rect) -> Option<RunSettingsLayout> {
        if !self.parallel_agents_picker_open
            || (self.state.is_minimized() && !self.composer_only)
            || self.is_streaming()
        {
            return None;
        }
        let input = self.input_rect(panel);
        let toolbar = input.origin.y
            + self.chip_row_h()
            + self.input_area_height_for_rect(panel)
            + self.attachment_row_h();
        Some(layout(
            panel,
            &self.footer_layout(panel, input, toolbar),
            self.version_row_count(),
        ))
    }

    fn has_version_choices(&self) -> bool {
        self.state
            .version_models(MAX_VARIANT_COUNT)
            .iter()
            .any(Option::is_some)
    }

    fn version_row_count(&self) -> usize {
        if !self.separate_team_selected() {
            return 0;
        }
        let Some(daemon) = self.version_model_daemon_scope else {
            return 0;
        };
        if self.has_version_choices()
            || self
                .state
                .available_models
                .iter()
                .any(|entry| self.state.version_model_allowed(entry, daemon))
        {
            self.state
                .agent_team_size
                .clamp(2, u32::from(MAX_VARIANT_COUNT)) as usize
        } else {
            0
        }
    }

    pub(super) fn run_settings_hit(
        &self,
        placement: &RunSettingsLayout,
        point: Point2D,
    ) -> Option<u32> {
        let versions = self.separate_team_selected();
        placement
            .counts
            .iter()
            .enumerate()
            .find_map(|(i, rect)| {
                let n = (i + 1) as u32;
                (rect.contains(point)
                    && (!versions || (2..=u32::from(MAX_VARIANT_COUNT)).contains(&n)))
                .then_some(n)
            })
            .or_else(|| {
                if placement.modes[0].contains(point) {
                    Some(SPLIT)
                } else if self.variants_available && placement.modes[1].contains(point) {
                    Some(VERSIONS)
                } else {
                    None
                }
            })
            .or_else(|| {
                placement
                    .model_rows
                    .iter()
                    .enumerate()
                    .find_map(|(i, rect)| {
                        let forward = point.x >= rect.origin.x + 26.0;
                        rect.contains(point)
                            .then_some(MODELS_START + i as u32 * 2 + u32::from(forward))
                    })
            })
            .or_else(|| {
                (self.has_version_choices()
                    && placement
                        .reset_models
                        .is_some_and(|rect| rect.contains(point)))
                .then_some(MODELS_RESET)
            })
    }
}

pub(super) fn hit_action(target: Option<u32>) -> super::ai_chat_hit::AIChatHit {
    use super::ai_chat_hit::AIChatHit;
    match target {
        Some(SPLIT) => AIChatHit::SetTeamMode { separate: false },
        Some(VERSIONS) => AIChatHit::SetTeamMode { separate: true },
        Some(MODELS_RESET) => AIChatHit::ResetVersionModels,
        Some(n) if (MODELS_START..MODELS_RESET).contains(&n) => AIChatHit::CycleVersionModel {
            slot: ((n - MODELS_START) / 2) as usize,
            forward: (n - MODELS_START) % 2 == 1,
        },
        Some(count) => AIChatHit::SetParallelAgents(count),
        None => AIChatHit::Inside,
    }
}

pub(super) fn paint(
    cx: &mut PaintCx<'_>,
    widget: &AIChatPlaceholder<'_>,
    panel: Rect,
    footer: &FooterLayout,
) {
    let bounds = layout(panel, footer, widget.version_row_count());
    let theme = &widget.theme;
    let locale = widget.locale;
    let versions = widget.separate_team_selected();
    let hover = widget.parallel_agents_picker_hover;
    let tr = |key| op_i18n::translate(locale, key);
    cx.backend.fill_round_rect(bounds.rect, 12.0, theme.card);
    cx.backend
        .stroke_round_rect(bounds.rect, 12.0, theme.border, 1.0);
    draw_label(
        cx,
        tr("ai.team.parallel"),
        12.0,
        theme.foreground,
        bounds.rect.origin.x + 12.0,
        bounds.rect.origin.y + 20.0,
    );
    for (i, &rect) in bounds.counts.iter().enumerate() {
        let n = (i + 1) as u32;
        let enabled = !versions || (2..=u32::from(MAX_VARIANT_COUNT)).contains(&n);
        let selected = n == widget.state.agent_team_size && enabled;
        if selected || (enabled && hover == Some(n)) {
            cx.backend.fill_round_rect(
                rect,
                7.0,
                theme.muted.with_alpha(if selected { 0.80 } else { 0.48 }),
            );
        }
        cx.backend.stroke_round_rect(
            rect,
            7.0,
            theme.border.with_alpha(if enabled { 1.0 } else { 0.35 }),
            1.0,
        );
        let x = rect.origin.x + rect.size.x / 2.0;
        let y = rect.origin.y + rect.size.y / 2.0;
        if selected && rect.size.x >= 38.0 {
            draw_icon(
                cx.backend,
                Icon::Rocket,
                Point2D::new(x - 13.0, y - 6.0),
                12.0,
                theme.speed_accent,
                1.4,
            );
        }
        draw_label(
            cx,
            &n.to_string(),
            11.0,
            theme
                .foreground
                .with_alpha(if enabled { 1.0 } else { 0.38 }),
            x + if selected && rect.size.x >= 38.0 {
                4.0
            } else {
                -3.0
            },
            footer_label_baseline(y, 11.0),
        );
    }
    for (i, &rect) in bounds.modes.iter().enumerate() {
        let selected = (i == 1) == versions;
        let enabled = i == 0 || widget.variants_available;
        let hovered = enabled && hover == Some(SPLIT + i as u32);
        if selected || hovered {
            cx.backend.fill_round_rect(
                rect,
                8.0,
                theme.muted.with_alpha(if selected { 0.90 } else { 0.50 }),
            );
        }
        cx.backend.stroke_round_rect(
            rect,
            8.0,
            theme.border.with_alpha(if enabled { 1.0 } else { 0.45 }),
            1.0,
        );
        let (title, hint) = if i == 0 {
            ("ai.team.divide", "ai.team.divideHint")
        } else if enabled {
            ("ai.team.versions", "ai.team.versionsHint")
        } else {
            ("ai.team.versions", "ai.team.onlineHint")
        };
        let x = rect.origin.x + 8.0;
        let y = rect.origin.y;
        let w = rect.size.x - 16.0;
        let opacity = if enabled { 1.0 } else { 0.52 };
        let title = fit_footer_label(cx.backend, tr(title), 11.0, w);
        let hint = fit_footer_label(cx.backend, tr(hint), 10.0, w);
        draw_label(
            cx,
            &title,
            11.0,
            theme.foreground.with_alpha(opacity),
            x,
            y + 17.0,
        );
        draw_label(
            cx,
            &hint,
            10.0,
            theme.muted_foreground.with_alpha(opacity),
            x,
            y + 33.0,
        );
    }
    if let Some(reset) = bounds.reset_models {
        paint_model_rows(cx, widget, &bounds.model_rows, reset);
        return;
    }
    let note = if !widget.variants_available {
        tr("ai.team.onlineDetail").into()
    } else if versions {
        let model = widget
            .state
            .selected_model_entry()
            .map_or(tr("ai.team.providerDefault"), |entry| {
                entry.display_name.as_str()
            });
        op_i18n::translate_with(locale, "ai.team.sharedModel", &[("model", model)])
    } else {
        tr("ai.team.screenBudget").into()
    };
    let note = fit_footer_label(cx.backend, &note, 11.0, bounds.rect.size.x - 24.0);
    draw_label(
        cx,
        &note,
        11.0,
        theme.muted_foreground,
        bounds.rect.origin.x + 12.0,
        bounds.rect.origin.y + bounds.rect.size.y - 20.0,
    );
}

fn paint_model_rows(
    cx: &mut PaintCx<'_>,
    widget: &AIChatPlaceholder<'_>,
    rows: &[Rect],
    reset: Rect,
) {
    let theme = &widget.theme;
    let locale = widget.locale;
    let daemon = widget.version_model_daemon_scope.unwrap_or(false);
    let tr = |key| op_i18n::translate(locale, key);
    let main = widget
        .state
        .selected_model_entry()
        .map_or(tr("ai.team.providerDefault"), |entry| {
            entry.display_name.as_str()
        });
    for (slot, (&rect, choice)) in rows
        .iter()
        .zip(widget.state.version_models(MAX_VARIANT_COUNT))
        .enumerate()
    {
        let start = MODELS_START + slot as u32 * 2;
        let hovered = widget
            .parallel_agents_picker_hover
            .is_some_and(|hover| hover == start || hover == start + 1);
        if hovered {
            cx.backend
                .fill_round_rect(rect, 6.0, theme.muted.with_alpha(0.55));
        }
        cx.backend.stroke_round_rect(rect, 6.0, theme.border, 1.0);
        let label = match choice {
            Some(choice) => widget
                .state
                .version_model_entry(choice, daemon)
                .map_or_else(
                    || tr("ai.team.unavailableVersionModel").into(),
                    |entry| match entry.builtin_provider_display_name.as_deref() {
                        Some(provider) => format!("{} · {provider}", entry.display_name),
                        None => entry.display_name.clone(),
                    },
                ),
            None => op_i18n::translate_with(locale, "ai.team.mainVersionModel", &[("model", main)]),
        };
        let label = format!("{} · {label}", op_editor_core::variant_letter(slot));
        let label = fit_footer_label(cx.backend, &label, 11.0, rect.size.x - 52.0);
        let y = rect.origin.y + rect.size.y * 0.5;
        draw_label(
            cx,
            &label,
            11.0,
            theme.foreground,
            rect.origin.x + 25.0,
            footer_label_baseline(y, 11.0),
        );
        for (icon, x) in [
            (Icon::ChevronLeft, rect.origin.x + 7.0),
            (Icon::ChevronRight, rect.origin.x + rect.size.x - 19.0),
        ] {
            draw_icon(
                cx.backend,
                icon,
                Point2D::new(x, y - 6.0),
                12.0,
                theme.muted_foreground,
                1.4,
            );
        }
    }
    let enabled = widget.has_version_choices();
    if enabled && widget.parallel_agents_picker_hover == Some(MODELS_RESET) {
        cx.backend
            .fill_round_rect(reset, 6.0, theme.muted.with_alpha(0.55));
    }
    let label = fit_footer_label(
        cx.backend,
        tr("ai.team.resetVersionModels"),
        11.0,
        reset.size.x - 12.0,
    );
    draw_label(
        cx,
        &label,
        11.0,
        if enabled {
            theme.foreground
        } else {
            theme.muted_foreground.with_alpha(0.55)
        },
        reset.origin.x + 6.0,
        footer_label_baseline(reset.origin.y + reset.size.y * 0.5, 11.0),
    );
}
