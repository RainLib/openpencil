//! Run Settings owns its popover, subordinate listbox and keyboard focus.
//! Selection is still checked by the existing per-version routing policy.

use op_editor_core::editor_ui_state::run_settings::{
    self as motion, RunChildKind, RunControl as Control,
};
use op_editor_core::{EditorState, MAX_VARIANT_COUNT};

use super::run_settings_layout::{self as layout, MODEL_VISIBLE_ROWS};
use crate::{Point2D, Rect, RenderBackend};

#[path = "run_settings_accessibility.rs"]
pub(crate) mod accessibility;
#[path = "run_settings_paint.rs"]
mod paint;
#[cfg(test)]
#[path = "run_settings_tests.rs"]
mod tests;

/// Browser-local credentials and external/local model transports are not
/// interchangeable. Keep the same catalog scope as the actual send path.
pub(super) fn model_scope(state: &EditorState) -> Option<bool> {
    if cfg!(target_arch = "wasm32") || state.editor_ui.agent_settings.web_served_models {
        Some(true)
    } else {
        state.editor_ui.external_cli_available.then_some(false)
    }
}

pub(super) fn whole_versions(state: &EditorState) -> bool {
    state.chat.team_build_separate && !state.editor_ui.home.variants_unavailable
}

pub(super) fn version_count(state: &EditorState) -> u8 {
    let serial = state.chat.sequential_exploration_count();
    if serial != 0 {
        serial
    } else if whole_versions(state) && state.chat.agent_team_size >= 2 {
        state
            .chat
            .agent_team_size
            .clamp(2, MAX_VARIANT_COUNT.into()) as u8
    } else {
        0
    }
}

pub(super) fn exploration_allowed(state: &EditorState, count: u8) -> bool {
    count == 0
        || model_scope(state)
            .is_some_and(|daemon| state.sequential_exploration_available(count, daemon))
}

fn exploration_label(state: &EditorState, count: u8) -> String {
    if count == 0 {
        tr(state, "ai.team.off").into()
    } else {
        count.saturating_sub(1).to_string()
    }
}

fn version_control_open(state: &EditorState, slot: usize) -> Option<bool> {
    (state.editor_ui.parallel_agents_picker_open && slot < usize::from(version_count(state)))
        .then(|| model_scope(state))
        .flatten()
}

pub(crate) fn can_reset_models(state: &EditorState) -> bool {
    version_control_open(state, 0).is_some()
}

pub(super) struct ModelRow {
    pub index: usize,
    pub label: String,
    pub enabled: bool,
}

fn tr(state: &EditorState, key: &'static str) -> &'static str {
    op_i18n::translate(state.editor_ui.effective_locale(), key)
}

fn entry_label(entry: &op_editor_core::chat::ModelEntry) -> String {
    match entry.builtin_provider_display_name.as_deref() {
        Some(provider) => format!("{} · {provider}", entry.display_name),
        None => entry.display_name.clone(),
    }
}

fn main_model_label(state: &EditorState) -> String {
    let locale = state.editor_ui.effective_locale();
    let main = state
        .chat
        .selected_model_entry()
        .map_or_else(|| tr(state, "ai.team.providerDefault").into(), entry_label);
    op_i18n::translate_with(locale, "ai.team.mainVersionModel", &[("model", &main)])
}

fn model_label(state: &EditorState, slot: usize) -> String {
    match state
        .chat
        .version_models(MAX_VARIANT_COUNT)
        .get(slot)
        .and_then(Option::as_ref)
    {
        Some(choice) => model_scope(state)
            .and_then(|scope| state.chat.version_model_entry(choice, scope))
            .map_or_else(
                || tr(state, "ai.team.unavailableVersionModel").into(),
                entry_label,
            ),
        None => main_model_label(state),
    }
}

pub(super) fn models(state: &EditorState) -> Vec<ModelRow> {
    let query = state
        .editor_ui
        .run_settings
        .search
        .text()
        .trim()
        .to_lowercase();
    let Some(scope) = model_scope(state) else {
        return Vec::new();
    };
    let allowed = |label: &str| label.to_lowercase().contains(&query);
    let main = main_model_label(state);
    std::iter::once(ModelRow {
        index: 0,
        label: main,
        enabled: true,
    })
    .chain(
        state
            .chat
            .available_models
            .iter()
            .enumerate()
            .map(|(i, entry)| ModelRow {
                index: i + 1,
                label: entry_label(entry),
                enabled: state.chat.version_model_allowed(entry, scope)
                    && (state.chat.sequential_exploration_count() == 0
                        || state.sequential_model_allowed(entry, scope)),
            }),
    )
    .filter(|model| allowed(&model.label))
    .collect()
}

fn model_selection(state: &EditorState, slot: usize) -> Option<usize> {
    use op_editor_core::chat::VariantModelChoice;
    let scope = model_scope(state)?;
    match state
        .chat
        .version_models(MAX_VARIANT_COUNT)
        .get(slot)?
        .as_ref()
    {
        None => Some(0),
        Some(choice) => state
            .chat
            .available_models
            .iter()
            .position(|entry| {
                state.chat.version_model_allowed(entry, scope)
                    && VariantModelChoice::for_entry(entry).as_ref() == Some(choice)
            })
            .map(|i| i + 1),
    }
}

pub fn visible(state: &EditorState) -> bool {
    state
        .editor_ui
        .run_settings
        .visible(state.editor_ui.parallel_agents_picker_open)
}

pub fn search_active(state: &EditorState) -> bool {
    state.editor_ui.parallel_agents_picker_open && state.editor_ui.run_settings.search_active()
}

pub(crate) fn opening_press(state: &EditorState, composer: Rect, point: Point2D) -> bool {
    !visible(state) && layout::trigger(state, composer).is_some_and(|rect| rect.contains(point))
}

pub(super) fn paint_trigger(
    cx: &mut super::PaintCx<'_>,
    chat: &super::AIChatPlaceholder<'_>,
    rect: Rect,
    hot: bool,
) {
    use super::icons::{draw_icon, Icon};
    let theme = &chat.theme;
    let disabled = chat.editor_column && chat.is_streaming();
    let ink = if disabled {
        theme.muted_foreground.with_alpha(0.45)
    } else {
        theme.muted_foreground
    };
    if hot && !disabled {
        cx.backend.fill_round_rect(
            rect,
            8.0,
            theme.button_hover.with_alpha(theme.button_hover.a * 1.5),
        );
    }
    if !disabled && chat.editor_column && chat.run_trigger_hot && !chat.parallel_agents_picker_open
    {
        cx.backend.stroke_round_rect(rect, 8.0, theme.ring, 1.0);
    }
    let count = chat.state.agent_team_size;
    let x = rect.origin.x + if count <= 1 { 6.0 } else { 3.0 };
    let mid = rect.origin.y + rect.size.y * 0.5;
    draw_icon(
        cx.backend,
        Icon::Rocket,
        Point2D::new(x, mid - 7.0),
        14.0,
        ink,
        1.3,
    );
    if count > 1 {
        super::ai_chat_panel_controls::draw_label(
            cx,
            &count.to_string(),
            10.0,
            ink,
            rect.origin.x + 19.0,
            mid + 3.5,
        );
    }
}

pub fn toggle(state: &mut EditorState, now: u64) {
    if state.editor_ui.parallel_agents_picker_open {
        motion::close(state, true, now);
    } else {
        state.editor_ui.close_chat_model_picker();
        let count = if whole_versions(state) {
            state
                .chat
                .agent_team_size
                .clamp(2, MAX_VARIANT_COUNT.into())
        } else {
            state.chat.agent_team_size.clamp(1, 6)
        };
        motion::open(state, Control::Count(count), now);
    }
}

pub fn escape(state: &mut EditorState, now: u64) -> bool {
    if !visible(state) {
        return false;
    }
    let ui = &mut state.editor_ui;
    ui.run_settings.keyboard_focus = true;
    if ui.parallel_agents_picker_open {
        if ui.run_settings.child.is_some() {
            ui.run_settings.close_child(now, ui.reduced_motion);
            motion::tick(state, now);
        } else {
            motion::close(state, true, now);
        }
    }
    true
}

fn activate(state: &mut EditorState, control: Control, now: u64) {
    use super::ai_chat_hit::AIChatHit as Hit;
    use super::chat_click_flow::apply_chat_hit;
    match control {
        Control::Trigger => toggle(state, now),
        Control::Count(n) => {
            state.chat.clear_sequential_exploration();
            apply_chat_hit(state, Hit::SetParallelAgents(n), now);
        }
        Control::SplitScreens | Control::WholeVersions => {
            state.chat.clear_sequential_exploration();
            apply_chat_hit(
                state,
                Hit::SetTeamMode {
                    separate: control == Control::WholeVersions,
                },
                now,
            );
        }
        Control::ResetModels => {
            apply_chat_hit(state, Hit::ResetVersionModels, now);
        }
        Control::Explore => {
            let count = state.chat.sequential_exploration_count();
            let focus = if exploration_allowed(state, count) {
                count.saturating_sub(1)
            } else {
                0
            };
            state.editor_ui.run_settings.open_child(
                RunChildKind::Explore,
                Control::ExploreOption(focus),
                now,
            );
        }
        Control::ExploreOption(extra) => {
            let count = if extra == 0 {
                0
            } else {
                extra.saturating_add(1)
            };
            if exploration_allowed(state, count)
                && state.set_sequential_exploration(count, model_scope(state).unwrap_or(false))
            {
                let reduced = state.editor_ui.reduced_motion;
                state.editor_ui.run_settings.close_child(now, reduced);
            }
        }
        Control::Iteration(mode) => {
            let count = state.chat.sequential_exploration_count();
            if count != 0 && exploration_allowed(state, count) {
                state.chat.iteration_mode = mode;
            }
        }
        Control::Version(slot) => {
            if version_control_open(state, slot).is_some() {
                state.editor_ui.run_settings.open_child(
                    RunChildKind::Version(slot),
                    Control::Search,
                    now,
                );
            }
        }
        Control::Model(index) => {
            let Some(RunChildKind::Version(slot)) = state
                .editor_ui
                .run_settings
                .child
                .filter(|c| c.open)
                .map(|c| c.kind)
            else {
                return;
            };
            let Some(scope) = version_control_open(state, slot) else {
                return;
            };
            let allowed = index == 0
                || models(state)
                    .iter()
                    .any(|row| row.index == index && row.enabled);
            if allowed
                && state
                    .chat
                    .set_version_model(slot, index.checked_sub(1), scope)
            {
                let reduced = state.editor_ui.reduced_motion;
                state.editor_ui.run_settings.close_child(now, reduced);
            }
        }
        Control::Search => state.editor_ui.run_settings.search.touch(now),
    }
    motion::tick(state, now);
}

pub fn draw(
    backend: &mut dyn RenderBackend,
    state: &EditorState,
    composer: Rect,
    size: (f32, f32),
    now: u64,
) {
    if let Some(layout) = layout::resolve(state, composer, size, now) {
        paint::draw(backend, state, &layout, now);
    }
}

pub fn press(
    state: &mut EditorState,
    composer: Rect,
    size: (f32, f32),
    point: Point2D,
    now: u64,
) -> bool {
    if layout::trigger(state, composer).is_some_and(|rect| rect.contains(point)) {
        toggle(state, now);
        return true;
    }
    let Some(layout) = layout::resolve(state, composer, size, now) else {
        return false;
    };
    if !state.editor_ui.parallel_agents_picker_open {
        return true;
    }
    state.editor_ui.run_settings.keyboard_focus = false;
    if let Some(child) = &layout.child {
        if state.editor_ui.run_settings.child.is_some_and(|c| c.open) {
            if let Some(row) = child
                .rows
                .iter()
                .find(|row| child.popup.frame(row.rect).contains(point))
            {
                if row.enabled {
                    set_focus(state, row.control, now);
                    activate(state, row.control, now);
                }
            } else if !child.popup.frame(child.popup.rect).contains(point) {
                let ui = &mut state.editor_ui;
                ui.run_settings.close_child(now, ui.reduced_motion);
                motion::tick(state, now);
            }
        }
        return true;
    }
    if let Some(row) = layout
        .rows
        .iter()
        .find(|row| layout.root.frame(row.rect).contains(point))
    {
        if row.enabled {
            set_focus(state, row.control, now);
            activate(state, row.control, now);
        }
    } else if !layout.root.frame(layout.root.rect).contains(point) {
        motion::close(state, false, now);
    }
    true
}

pub fn hover(
    state: &mut EditorState,
    composer: Rect,
    size: (f32, f32),
    point: Point2D,
    now: u64,
) -> Option<bool> {
    let layout = layout::resolve(state, composer, size, now)?;
    let (rows, popup) = layout
        .child
        .as_ref()
        .map_or((layout.rows.as_slice(), layout.root), |child| {
            (child.rows.as_slice(), child.popup)
        });
    let hover = rows
        .iter()
        .find(|row| row.enabled && popup.frame(row.rect).contains(point))
        .map(|row| row.control);
    let changed = std::mem::replace(&mut state.editor_ui.run_settings.hover, hover) != hover;
    Some(changed)
}

pub fn scroll(
    state: &mut EditorState,
    composer: Rect,
    size: (f32, f32),
    point: Point2D,
    delta: f32,
    now: u64,
) -> Option<bool> {
    let layout = layout::resolve(state, composer, size, now)?;
    let Some(child) = layout
        .child
        .filter(|child| child.popup.frame(child.popup.rect).contains(point))
    else {
        return Some(false);
    };
    if !matches!(child.kind, RunChildKind::Version(_)) || delta == 0.0 {
        return Some(false);
    }
    let max = models(state).len().saturating_sub(MODEL_VISIBLE_ROWS);
    let first = &mut state.editor_ui.run_settings.first_model;
    let next = first
        .saturating_add_signed(if delta > 0.0 { 1 } else { -1 })
        .min(max);
    Some(std::mem::replace(first, next) != next)
}

pub fn ime_rect(state: &EditorState, composer: Rect, size: (f32, f32), now: u64) -> Option<Rect> {
    if !search_active(state) {
        return None;
    }
    let child = layout::resolve(state, composer, size, now)?.child?;
    let rect = child.popup.frame(
        child
            .rows
            .iter()
            .find(|row| row.control == Control::Search)?
            .rect,
    );
    Some(Rect::xywh(
        rect.origin.x + 9.0,
        rect.origin.y + 4.0,
        1.0,
        18.0,
    ))
}

fn set_focus(state: &mut EditorState, next: Control, now: u64) {
    let model_pos = if let Control::Model(index) = next {
        models(state).iter().position(|row| row.index == index)
    } else {
        None
    };
    let run = &mut state.editor_ui.run_settings;
    if let Some(pos) = model_pos {
        if pos < run.first_model {
            run.first_model = pos;
        } else if pos >= run.first_model + MODEL_VISIBLE_ROWS {
            run.first_model = pos + 1 - MODEL_VISIBLE_ROWS;
        }
    }
    run.focus = Some(next);
    if next == Control::Search {
        run.search.touch(now);
    }
}

pub fn text(state: &mut EditorState, value: &str, now: u64) -> bool {
    if !visible(state) {
        return false;
    }
    if search_active(state) {
        let search = &mut state.editor_ui.run_settings.search;
        let value: String = value
            .chars()
            .filter(|c| !c.is_control())
            .take(160)
            .collect();
        if search.text().len() <= 512 && !value.is_empty() {
            search.insert_str(&value, now);
            state.editor_ui.run_settings.first_model = 0;
        }
    }
    true
}

pub fn key(
    state: &mut EditorState,
    composer: Rect,
    size: (f32, f32),
    key: &str,
    value: Option<&str>,
    modifiers: (bool, bool, bool),
    dom_text: bool,
    now: u64,
) -> Option<bool> {
    let (modified, shift, alt) = modifiers;
    let Some(layout) = layout::resolve(state, composer, size, now) else {
        if !modified
            && matches!(key, "Enter" | " ")
            && state.editor_ui.run_settings.focus == Some(Control::Trigger)
            && layout::trigger(state, composer).is_some()
        {
            toggle(state, now);
            state.editor_ui.run_settings.keyboard_focus = true;
            return Some(true);
        }
        return None;
    };
    if key == "Escape" && !modified {
        return Some(escape(state, now));
    }
    if !state.editor_ui.parallel_agents_picker_open
        || state
            .editor_ui
            .run_settings
            .child
            .is_some_and(|child| !child.open)
    {
        return Some(true);
    }
    state.editor_ui.run_settings.keyboard_focus = true;
    let focus = state.editor_ui.run_settings.focus;
    if search_active(state) {
        let input = &mut state.editor_ui.run_settings.search;
        match key {
            "Backspace" if !modified => {
                input.backspace(now);
                state.editor_ui.run_settings.first_model = 0;
            }
            "Delete" if !modified => {
                input.delete_forward(now);
                state.editor_ui.run_settings.first_model = 0;
            }
            "ArrowLeft" if !modified => input.move_left(shift, now),
            "ArrowRight" if !modified => input.move_right(shift, now),
            "Home" => input.move_home(shift, now),
            "End" => input.move_end(shift, now),
            "a" | "A" if modified => input.select_all(),
            "v" | "V" if modified => return Some(false),
            _ if !modified && !alt && value.is_some() && !matches!(key, "Enter" | "Tab") => {
                if dom_text {
                    return Some(false);
                }
                return Some(text(state, value.unwrap_or_default(), now));
            }
            "ArrowUp" | "ArrowDown" | "Enter" | "Tab" => {
                return key_controls(state, layout, focus, key, shift, now)
            }
            _ => return Some(true),
        }
        return Some(true);
    }
    if !modified && !alt {
        return key_controls(state, layout, focus, key, shift, now);
    }
    Some(true)
}

fn key_controls(
    state: &mut EditorState,
    layout: layout::RunLayout,
    focus: Option<Control>,
    key: &str,
    shift: bool,
    now: u64,
) -> Option<bool> {
    let targets: Vec<_> = match layout.child.as_ref().map(|child| child.kind) {
        Some(RunChildKind::Version(_)) => std::iter::once(Control::Search)
            .chain(
                models(state)
                    .into_iter()
                    .filter(|row| row.enabled)
                    .map(|row| Control::Model(row.index)),
            )
            .collect(),
        Some(RunChildKind::Explore) => layout
            .child
            .iter()
            .flat_map(|child| &child.rows)
            .filter(|row| row.enabled)
            .map(|row| row.control)
            .collect(),
        None => layout
            .rows
            .iter()
            .filter(|row| row.enabled)
            .map(|row| row.control)
            .collect(),
    };
    if targets.is_empty() {
        return Some(true);
    }
    let index = focus.and_then(|focus| targets.iter().position(|&target| target == focus));
    let last = targets.len() - 1;
    let next = match key {
        "Tab" if shift => index.map_or(last, |i| if i == 0 { last } else { i - 1 }),
        "Tab" => index.map_or(0, |i| (i + 1) % targets.len()),
        "ArrowUp" | "ArrowLeft" => index.unwrap_or(0).saturating_sub(1),
        "ArrowDown" | "ArrowRight" => index.map_or(0, |i| (i + 1).min(last)),
        "Home" => 0,
        "End" => last,
        "Enter" | " " => {
            if focus == Some(Control::Search) {
                if let Some(&target) = targets.get(1) {
                    set_focus(state, target, now);
                    activate(state, target, now);
                }
            } else if let Some(target) = index.and_then(|i| targets.get(i)).copied() {
                activate(state, target, now);
            }
            return Some(true);
        }
        _ => return Some(true),
    };
    set_focus(state, targets[next], now);
    Some(true)
}
