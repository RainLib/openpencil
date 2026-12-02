//! Compact, model-specific reasoning options for the professional composer.

use accesskit::{Action, HasPopup, NodeId, Role, TreeUpdate};
use op_editor_core::{
    chat::{AgentProvider, EffortLevel, ModelEntry, ThinkingMode},
    editor_ui_state::pickers::ComposerModelFocus as Focus,
    EditorState, Locale,
};
use std::hash::{DefaultHasher, Hash, Hasher};

use super::{focus_search, node, PickerLayout, NAMESPACE};
use crate::{
    widgets::{
        icons::{draw_icon, Icon},
        AIChatPlaceholder, PaintCx, TOP_BAR_HEIGHT,
    },
    Point2D, Rect, TextLayout,
};

const TRIGGER: u64 = NAMESPACE + (2 << 32);
const CHOICE: u64 = NAMESPACE + (3 << 32);
const MENU: u64 = NAMESPACE + (4 << 32);
const ROW_H: f32 = 27.0;
const LEVELS: [EffortLevel; 4] = [
    EffortLevel::Low,
    EffortLevel::Medium,
    EffortLevel::High,
    EffortLevel::Max,
];

fn levels(entry: &ModelEntry) -> &[EffortLevel] {
    if entry.builtin_provider_id.is_some()
        || entry.hosted.is_some()
        || entry.acp_agent_id().is_some()
    {
        return &[];
    }
    match entry.provider {
        AgentProvider::CodexCli => &LEVELS[..3], // Max maps to High in the Codex transport.
        AgentProvider::ClaudeCode | AgentProvider::GithubCopilot => &LEVELS,
        _ => &[],
    }
}

pub(in crate::widgets::ai_chat_model_picker) fn available(entry: &ModelEntry) -> bool {
    !levels(entry).is_empty()
}

fn stamp(entry: &ModelEntry) -> u64 {
    let mut h = DefaultHasher::new();
    entry.value.hash(&mut h);
    entry.provider.name().hash(&mut h);
    h.finish()
}

pub(in crate::widgets::ai_chat_model_picker) fn button(row: Rect) -> Rect {
    Rect::xywh(
        row.origin.x + row.size.x - 38.0,
        row.origin.y,
        28.0,
        row.size.y,
    )
}

fn visible_buttons(
    panel: &AIChatPlaceholder<'_>,
    picker: PickerLayout,
    mut visit: impl FnMut(usize, Rect),
) {
    let query = panel.model_picker_input.text();
    let models = &panel.state.available_models;
    let offset = panel
        .model_picker
        .scroll
        .offset
        .clamp(0.0, picker.scroll_max(models, query));
    super::walk_rows(
        models,
        query,
        picker.list.origin.y,
        picker.rows(),
        |row, y, h| {
            let super::Row::Model { idx, .. } = row else {
                return;
            };
            if available(&models[*idx]) {
                let r = button(Rect::xywh(
                    picker.card.origin.x,
                    y - offset,
                    picker.card.size.x,
                    h,
                ));
                if r.origin.y >= picker.list.origin.y
                    && r.origin.y + r.size.y <= picker.list.origin.y + picker.list.size.y
                {
                    visit(*idx, r);
                }
            }
        },
    );
}

pub(super) fn hit(
    panel: &AIChatPlaceholder<'_>,
    picker: PickerLayout,
    point: Point2D,
) -> Option<usize> {
    let mut hit = None;
    visible_buttons(panel, picker, |idx, rect| {
        if rect.contains(point) {
            hit = Some(idx);
        }
    });
    hit
}

fn current(entries: &[ModelEntry], focus: Option<Focus>) -> Option<(usize, usize, &[EffortLevel])> {
    let Focus::Reasoning {
        model,
        stamp: expected,
        hot,
    } = focus?
    else {
        return None;
    };
    let entry = entries.get(model)?;
    (stamp(entry) == expected && available(entry)).then(|| (model, hot, levels(entry)))
}

pub(super) fn toggle(state: &mut EditorState, model: usize, now: u64) -> bool {
    let Some(entry) = state
        .chat
        .available_models
        .get(model)
        .filter(|e| available(e))
    else {
        return false;
    };
    if !state.editor_ui.chat_model_picker.open {
        return false;
    }
    if current(
        &state.chat.available_models,
        state.editor_ui.composer_model_focus,
    )
    .is_some_and(|(index, _, _)| index == model)
    {
        focus_search(state, now);
    } else {
        let hot = (model == state.chat.selected_model)
            .then(|| {
                levels(entry)
                    .iter()
                    .position(|&level| level == state.chat.effort_level)
            })
            .flatten()
            .unwrap_or(0);
        state.editor_ui.composer_model_focus = Some(Focus::Reasoning {
            model,
            stamp: stamp(entry),
            hot,
        });
    }
    true
}

fn choose(state: &mut EditorState, hot: usize, now: u64) -> bool {
    let Some((model, _, options)) = current(
        &state.chat.available_models,
        state.editor_ui.composer_model_focus,
    ) else {
        return false;
    };
    let Some(&level) = options.get(hot) else {
        return false;
    };
    state.chat.effort_level = level;
    state.chat.thinking_mode = ThinkingMode::Enabled;
    state.select_chat_model(model);
    state.chat.input.touch(now);
    true
}

pub(super) fn key(state: &mut EditorState, key: &str, now: u64) {
    let Some((_, hot, choices)) = current(
        &state.chat.available_models,
        state.editor_ui.composer_model_focus,
    ) else {
        focus_search(state, now);
        return;
    };
    let next = match key {
        "Escape" | "ArrowLeft" | "Tab" => {
            focus_search(state, now);
            return;
        }
        "Enter" | " " => {
            choose(state, hot, now);
            return;
        }
        "ArrowDown" => (hot + 1).min(choices.len() - 1),
        "ArrowUp" => hot.saturating_sub(1),
        _ => return,
    };
    if let Some(Focus::Reasoning { hot, .. }) = &mut state.editor_ui.composer_model_focus {
        *hot = next;
    }
}

fn title(locale: Locale) -> &'static str {
    if matches!(locale, Locale::ZhCn | Locale::ZhTw) {
        "推理强度"
    } else {
        "Reasoning effort"
    }
}

fn label(locale: Locale, level: EffortLevel) -> &'static str {
    let labels = if matches!(locale, Locale::ZhCn | Locale::ZhTw) {
        ["低", "中", "高", "最高"]
    } else {
        ["Low", "Medium", "High", "Max"]
    };
    labels[LEVELS.iter().position(|&value| value == level).unwrap_or(0)]
}

struct Menu<'a> {
    rect: Rect,
    hot: usize,
    options: &'a [EffortLevel],
}

impl Menu<'_> {
    fn row(&self, i: usize) -> Rect {
        Rect::xywh(
            self.rect.origin.x + 4.0,
            self.rect.origin.y + ROW_H * (i + 1) as f32,
            self.rect.size.x - 8.0,
            ROW_H,
        )
    }
}

fn menu<'a>(
    panel: &'a AIChatPlaceholder<'_>,
    picker: PickerLayout,
    width: f32,
) -> Option<Menu<'a>> {
    let (model, hot, options) = current(&panel.state.available_models, panel.composer_model_focus)?;
    let mut anchor = None;
    visible_buttons(panel, picker, |idx, rect| {
        if idx == model {
            anchor = Some(rect);
        }
    });
    let anchor = anchor?;
    let h = (options.len() + 1) as f32 * ROW_H + 4.0;
    let (x, w) = super::groups::menu_horizontal(picker.card, width, 149.0);
    let y = anchor
        .origin
        .y
        .min(picker.card.origin.y + picker.card.size.y - h)
        .max(TOP_BAR_HEIGHT);
    Some(Menu {
        rect: Rect::xywh(x, y, w, h),
        hot,
        options,
    })
}

pub(super) fn bounds(
    panel: &AIChatPlaceholder<'_>,
    picker: PickerLayout,
    width: f32,
) -> Option<Rect> {
    menu(panel, picker, width).map(|menu| menu.rect)
}

pub(super) fn press(
    state: &mut EditorState,
    picker: PickerLayout,
    width: f32,
    point: Point2D,
    now: u64,
) -> bool {
    let panel = AIChatPlaceholder::from_editor(state);
    let Some(menu) = menu(&panel, picker, width) else {
        return false;
    };
    if !menu.rect.contains(point) {
        return false;
    }
    if let Some(i) = (0..menu.options.len()).find(|&i| menu.row(i).contains(point)) {
        choose(state, i, now);
    }
    true
}

pub(super) fn paint(
    panel: &AIChatPlaceholder<'_>,
    cx: &mut PaintCx<'_>,
    picker: PickerLayout,
    width: f32,
) {
    let Some(menu) = menu(panel, picker, width) else {
        return;
    };
    let theme = panel.theme;
    let paint_text = |cx: &mut PaintCx<'_>, text: &str, rect: Rect, color: crate::Color| {
        let run = TextLayout::single_run(text, "Inter", 11.0, color.to_jian(), Point2D::ZERO);
        cx.backend
            .draw_text(&run, rect.origin + Point2D::new(7.0, 17.0));
    };
    cx.backend.fill_round_rect(menu.rect, 9.0, theme.card);
    cx.backend
        .stroke_round_rect(menu.rect, 9.0, theme.border, 1.0);
    paint_text(cx, title(panel.locale), menu.rect, theme.muted_foreground);
    for (i, &level) in menu.options.iter().enumerate() {
        let row = menu.row(i);
        if i == menu.hot {
            cx.backend
                .fill_round_rect(row, 6.0, theme.row_selected_primary);
            draw_icon(
                cx.backend,
                Icon::Check,
                Point2D::new(row.origin.x + row.size.x - 21.0, row.origin.y + 8.0),
                12.0,
                theme.foreground,
                1.4,
            );
        }
        paint_text(cx, label(panel.locale, level), row, theme.foreground);
    }
}

pub(super) fn extend(
    tree: &mut TreeUpdate,
    children: &mut Vec<NodeId>,
    panel: &AIChatPlaceholder<'_>,
    picker: PickerLayout,
    width: f32,
) -> Option<NodeId> {
    visible_buttons(panel, picker, |i, rect| {
        let id = NodeId(TRIGGER + i as u64);
        let mut n = node(
            Role::Button,
            format!(
                "{} · {}",
                title(panel.locale),
                panel.state.available_models[i].display_name
            ),
            rect,
        );
        n.set_has_popup(HasPopup::Menu);
        n.add_action(Action::Click);
        tree.nodes.push((id, n));
        children.push(id);
    });
    let menu = menu(panel, picker, width)?;
    let mut root = node(Role::Menu, title(panel.locale), menu.rect);
    let mut ids = Vec::new();
    for (i, &level) in menu.options.iter().enumerate() {
        let id = NodeId(CHOICE + i as u64);
        let mut n = node(Role::MenuItem, label(panel.locale, level), menu.row(i));
        n.add_action(Action::Click);
        n.add_action(Action::Focus);
        ids.push(id);
        tree.nodes.push((id, n));
    }
    root.set_children(ids);
    tree.nodes.push((NodeId(MENU), root));
    children.push(NodeId(MENU));
    Some(NodeId(CHOICE + menu.hot as u64))
}

pub(super) fn action(
    state: &mut EditorState,
    picker: PickerLayout,
    id: u64,
    focus: bool,
    now: u64,
) -> Option<bool> {
    if (TRIGGER..CHOICE).contains(&id) {
        let idx = (id - TRIGGER) as usize;
        let panel = AIChatPlaceholder::from_editor(state);
        let mut visible = false;
        visible_buttons(&panel, picker, |row, _| visible |= row == idx);
        return Some(visible && !focus && toggle(state, idx, now));
    }
    if (CHOICE..CHOICE + LEVELS.len() as u64).contains(&id) {
        let i = (id - CHOICE) as usize;
        if focus {
            let valid = current(
                &state.chat.available_models,
                state.editor_ui.composer_model_focus,
            )
            .is_some_and(|(_, _, options)| i < options.len());
            if valid {
                if let Some(Focus::Reasoning { hot, .. }) =
                    &mut state.editor_ui.composer_model_focus
                {
                    *hot = i;
                }
            }
            return Some(valid);
        }
        return Some(choose(state, i, now));
    }
    None
}
