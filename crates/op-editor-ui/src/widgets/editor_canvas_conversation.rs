//! Conversation tabs and current agent activity above the floating canvas draft.

use super::{
    ai_chat_transcript_steps::{extract_step_blocks, strip_tool_call_xml},
    ai_chat_workspace_copy::progress_label,
    editor_navigation_host::NavigationHost,
    icons::{draw_icon, loader_rotation_radians, Icon},
    text_metrics, AIChatHit, AIChatPlaceholder, PaintCx,
};
use crate::{Color, Point2D, Rect, TextLayout};

const ROW: f32 = 32.0;
const ACTIVITY: f32 = 42.0;
const BASE: u64 = 0x0015_0000_0000_0000;

pub(super) fn present(panel: &AIChatPlaceholder<'_>, sidebar: f32) -> bool {
    panel.workbench
        && !panel.editor_column
        && sidebar == 0.0
        && (!panel.state.messages.is_empty() || panel.tabs_snapshot.len() > 1)
}

pub(super) fn height(panel: &AIChatPlaceholder<'_>, sidebar: f32) -> f32 {
    if !present(panel, sidebar) {
        return 0.0;
    }
    if panel
        .mention_ui
        .pinned_chat_header
        .canvas_activity_collapsed
        || !panel.state.messages.last().is_some_and(|message| {
            message.streaming
                || !message.activities.is_empty()
                || !message.content.trim().is_empty()
        })
    {
        ROW
    } else {
        ROW + ACTIVITY
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Control {
    Activity,
    New,
    History,
    Tab(usize),
}

impl Control {
    fn hit(self) -> AIChatHit {
        match self {
            Self::Activity => AIChatHit::ToggleCanvasChatActivity,
            Self::History => AIChatHit::OpenCanvasChatHistory,
            Self::New => AIChatHit::NewChat,
            Self::Tab(i) => AIChatHit::SwitchTab(i),
        }
    }
    fn id(self) -> u64 {
        BASE + match self {
            Self::Activity => 0,
            Self::New => 1,
            Self::History => 2,
            Self::Tab(i) => 3 + i as u64,
        }
    }
    fn label<'a>(self, panel: &'a AIChatPlaceholder<'_>) -> &'a str {
        match self {
            Self::Tab(i) => &panel.tabs_snapshot[i].title,
            Self::Activity => op_i18n::translate(panel.locale, "canvasChat.activity"),
            Self::History => op_i18n::translate(panel.locale, "canvasChat.history"),
            Self::New => op_i18n::translate(panel.locale, "ai.newChat"),
        }
    }
}

fn controls(panel: &AIChatPlaceholder<'_>, dock: Rect) -> Vec<(Control, Rect)> {
    if !present(panel, panel.composer_sidebar_fraction) || dock.size.y < ROW + 40.0 {
        return vec![];
    }
    let x = dock.origin.x;
    let y = dock.origin.y + 2.0;
    let right = x + dock.size.x;
    let tab_space = (dock.size.x - 113.0).max(0.0);
    let count = ((tab_space / 110.0).floor() as usize)
        .clamp(1, 4)
        .min(panel.tabs_snapshot.len());
    let mut result = vec![(Control::Activity, Rect::xywh(x + 8.0, y, 24.0, ROW))];
    if count > 0 {
        let width = (tab_space / count as f32).min(148.0);
        let tabs = std::iter::once(panel.active_tab_index).chain(
            (0..panel.tabs_snapshot.len())
                .rev()
                .filter(|&i| i != panel.active_tab_index),
        );
        for (column, i) in tabs.take(count).enumerate() {
            result.push((
                Control::Tab(i),
                Rect::xywh(x + 34.0 + column as f32 * width, y, width, ROW),
            ));
        }
    }
    result.push((Control::New, Rect::xywh(right - 89.0, y, 51.0, ROW)));
    result.push((Control::History, Rect::xywh(right - 35.0, y, 27.0, ROW)));
    result
}

pub(super) fn hit(panel: &AIChatPlaceholder<'_>, dock: Rect, p: Point2D) -> Option<AIChatHit> {
    let controls = controls(panel, dock);
    if controls.is_empty() {
        return None;
    }
    controls
        .iter()
        .find(|(_, r)| r.contains(p))
        .map(|(button, _)| button.hit())
        .or_else(|| {
            (dock.contains(p)
                && p.y < dock.origin.y + height(panel, panel.composer_sidebar_fraction))
            .then_some(AIChatHit::Inside)
        })
}

fn text(
    cx: &mut PaintCx<'_>,
    value: &str,
    p: Point2D,
    width: f32,
    size: f32,
    color: Color,
    weight: u16,
) {
    let value = text_metrics::fit_chrome(cx.backend, value, width.max(0.0), size);
    let run = TextLayout::single_run(&value, "system-ui", size, color.to_jian(), Point2D::ZERO)
        .with_font_weight(weight);
    cx.backend.draw_text(&run, p);
}

pub(super) fn inspected_frame_label(
    state: &op_editor_core::EditorState,
    now: u64,
) -> Option<String> {
    use op_editor_core::{
        canvas_write_activity::CursorMode, walkers::find_node, NodeId, PenNodeExt,
    };
    let cursor = state.canvas_write_activity()?.cursor(now)?;
    let message = state.chat.messages.last()?;
    if cursor.mode != CursorMode::Inspect
        || !message.streaming
        || message.agent_name.as_ref() != Some(&cursor.name)
        || message.agent_color.as_ref() != Some(&cursor.color)
    {
        return None;
    }
    let frame = find_node(state.active_children(), &NodeId::new(&cursor.target))?;
    let name = frame.base().name.as_deref().unwrap_or(&cursor.target);
    let key = if state
        .doc
        .variables
        .as_ref()
        .is_some_and(|vars| !vars.is_empty())
    {
        "canvasChat.inspectFrameVariables"
    } else {
        "canvasChat.inspectFrame"
    };
    Some(op_i18n::translate_with(
        state.editor_ui.effective_locale(),
        key,
        &[("frame", name)],
    ))
}

fn current_activity(panel: &AIChatPlaceholder<'_>) -> Option<String> {
    if panel.state.pending_stop_chat {
        return Some(op_i18n::translate(panel.locale, "workspace.phase.stopped").into());
    }
    if let Some(label) = &panel.inspected_frame_label {
        return Some(label.clone());
    }
    let message = panel.state.messages.last()?;
    if let Some(activity) = message
        .activities
        .iter()
        .rev()
        .find(|a| a.status == op_editor_core::ChatActivityStatus::Running)
        .or(message.activities.last())
    {
        return Some(progress_label(panel.locale, &activity.title));
    }
    // A modification response can contain an entire serialized scene. The dock
    // shows the surrounding narration and leaves fenced source in the transcript.
    let prose = message
        .content
        .split("```")
        .step_by(2)
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .last()
        .unwrap_or_default();
    if prose.contains('<') {
        let extracted = extract_step_blocks(prose, message.streaming);
        if let Some(line) = strip_tool_call_xml(&extracted.visible_text)
            .lines()
            .rev()
            .map(str::trim)
            .find(|s| !s.is_empty() && !s.starts_with('<'))
        {
            return Some(line.into());
        }
        if let Some(step) = extracted.steps.last() {
            return Some(progress_label(panel.locale, &step.title));
        }
    } else if let Some(line) = prose.lines().rev().find(|s| !s.trim().is_empty()) {
        return Some(line.trim().into());
    }
    message
        .streaming
        .then(|| op_i18n::translate(panel.locale, "ai.thinkingProcess").into())
}

pub(super) fn paint(panel: &AIChatPlaceholder<'_>, cx: &mut PaintCx<'_>, dock: Rect) {
    let controls = controls(panel, dock);
    if controls.is_empty() {
        return;
    }
    let t = &panel.theme;
    let (_, stroke) = t.editor_panel_colors();
    let fill = if t.background.r < 0.5 {
        Color::rgb_u8(24, 24, 27)
    } else {
        t.background
    };
    cx.backend.fill_round_rect(dock, 22.0, fill);
    cx.backend.stroke_round_rect(dock, 22.0, stroke, 1.0);
    for (control, r) in controls {
        let center = r.origin + r.size * 0.5;
        let icon =
            |cx: &mut PaintCx<'_>, i, p| draw_icon(cx.backend, i, p, 13.0, t.muted_foreground, 1.4);
        match control {
            Control::Activity => icon(
                cx,
                if panel
                    .mention_ui
                    .pinned_chat_header
                    .canvas_activity_collapsed
                {
                    Icon::ChevronUp
                } else {
                    Icon::ChevronDown
                },
                center - Point2D::splat(6.5),
            ),
            Control::History => icon(cx, Icon::MoreHorizontal, center - Point2D::splat(6.5)),
            Control::New => {
                icon(cx, Icon::Plus, r.origin + Point2D::new(3.0, 10.0));
                text(
                    cx,
                    op_i18n::translate(panel.locale, "canvasChat.new"),
                    r.origin + Point2D::new(19.0, 21.0),
                    r.size.x - 19.0,
                    11.0,
                    t.muted_foreground,
                    550,
                );
            }
            Control::Tab(i) => {
                let active = i == panel.active_tab_index;
                let tab = &panel.tabs_snapshot[i];
                let colors = [Color::rgb_u8(132, 86, 161), Color::rgb_u8(152, 126, 106)];
                let dot = tab.identity_color.unwrap_or_else(|| {
                    if active {
                        Color::rgb_u8(122, 199, 230)
                    } else {
                        colors[i % colors.len()]
                    }
                });
                cx.backend
                    .fill_oval(Rect::xywh(r.origin.x + 4.0, center.y - 3.5, 7.0, 7.0), dot);
                let running = tab.streaming;
                let width = r.size.x - 21.0 - if running { 18.0 } else { 0.0 };
                text(
                    cx,
                    &panel.tabs_snapshot[i].title,
                    r.origin + Point2D::new(17.0, 21.0),
                    width,
                    11.0,
                    if active {
                        t.foreground
                    } else {
                        t.muted_foreground
                    },
                    if active { 600 } else { 500 },
                );
                if running {
                    let top_left = Point2D::new(r.origin.x + r.size.x - 16.0, center.y - 6.0);
                    let phase = if panel.mention_ui.reduced_motion {
                        0
                    } else {
                        panel.now_ms
                    };
                    cx.backend.save();
                    cx.backend.rotate(
                        loader_rotation_radians(phase),
                        top_left + Point2D::splat(6.0),
                    );
                    cx.backend.stroke_svg_path(
                        "M22 12a10 10 0 1 1-10-10",
                        top_left,
                        12.0,
                        t.muted_foreground,
                        1.7,
                    );
                    cx.backend.restore();
                }
            }
        }
    }
    if let Some(activity) =
        current_activity(panel).filter(|_| height(panel, panel.composer_sidebar_fraction) > ROW)
    {
        let p = dock.origin + Point2D::new(19.0, 45.0);
        draw_icon(cx.backend, Icon::Pencil, p, 13.0, t.muted_foreground, 1.4);
        text(
            cx,
            &activity,
            p + Point2D::new(19.0, 12.0),
            dock.size.x - 52.0,
            13.0,
            t.muted_foreground,
            500,
        );
    }
}

pub(crate) fn extend(tree: &mut accesskit::TreeUpdate, panel: &AIChatPlaceholder<'_>, dock: Rect) {
    let controls = controls(panel, dock);
    if controls.is_empty() {
        return;
    }
    let Some((_, root)) = tree
        .nodes
        .iter_mut()
        .find(|(id, _)| id.0 == crate::accessibility_regions::AI_CHAT_WIDGET_ID)
    else {
        return;
    };
    let mut children = root.children().to_vec();
    children.extend(controls.iter().map(|(b, _)| accesskit::NodeId(b.id())));
    let activity =
        current_activity(panel).filter(|_| height(panel, panel.composer_sidebar_fraction) > ROW);
    let status_id = accesskit::NodeId(BASE + u32::MAX as u64);
    if activity.is_some() {
        children.push(status_id);
    }
    root.set_children(children);
    if let Some(activity) = activity {
        let mut n = accesskit::Node::new(accesskit::Role::Status);
        n.set_label(activity.as_str());
        n.set_live(accesskit::Live::Polite);
        tree.nodes.push((status_id, n));
    }
    for (b, r) in controls {
        let mut n = accesskit::Node::new(accesskit::Role::Button);
        n.set_label(b.label(panel));
        n.add_action(accesskit::Action::Click);
        n.set_bounds(accesskit::Rect {
            x0: r.origin.x as f64,
            y0: r.origin.y as f64,
            x1: (r.origin.x + r.size.x) as f64,
            y1: (r.origin.y + r.size.y) as f64,
        });
        tree.nodes.push((accesskit::NodeId(b.id()), n));
    }
}

pub(crate) fn action(
    host: &mut (impl NavigationHost + ?Sized),
    target: u64,
    focus: bool,
) -> Option<bool> {
    if target >> 48 != BASE >> 48 {
        return None;
    }
    if focus {
        return Some(false);
    }
    let (w, h, now) = host.navigation_metrics();
    let dock = host.navigation_composer(w, h)?;
    let panel = AIChatPlaceholder::from_editor_at(host.navigation_state(), now);
    let (button, _) = controls(&panel, dock)
        .into_iter()
        .find(|(b, _)| b.id() == target)?;
    Some(host.navigation_chat_hit(button.hit()))
}

/// The floating draft and the canvas share a pointer surface. Once the
/// higher chrome tiers have declined a canvas press, dropping only the
/// draft focus must not consume the actual canvas click.
pub fn blur_floating_draft_for_canvas(
    state: &mut op_editor_core::EditorState,
    now_ms: u64,
) -> bool {
    let ui = &state.editor_ui;
    if !state.chat.focused
        || !state.chat.has_inline_layer_context()
        || !ui.professional_canvas_visible()
        || ui.touch_chrome()
        || ui.editor_chrome_motion.sidebar(ui.sidebar_open) > 0.0
    {
        return false;
    }
    state.chat.blur_input(now_ms);
    true
}
