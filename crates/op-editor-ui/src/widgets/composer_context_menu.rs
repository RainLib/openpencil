//! Anchored Add to context menu for the professional editor's floating draft.
//! Shared geometry, actions and AX nodes keep the canvas and both hosts aligned.

use accesskit::{Action, HasPopup, Node, NodeId, Role, TreeUpdate};
use op_editor_core::editor_ui_state::{pickers::ComposerContextFocus as Focus, AssetCenterFocus};
use op_editor_core::{AssetCenterTab, ChatFooterButton, EditorState, Locale};
use op_i18n::translate;

use super::chat_click_flow::apply_chat_hit;
use super::editor_composer_card::context_trigger;
use super::editor_navigation_host::NavigationHost;
use super::icons::{draw_icon, Icon};
use super::{AIChatHit, AIChatPlaceholder, PaintCx};
use crate::{Color, Point2D, Rect, TextLayout};

const WIDTH: f32 = 210.0;
const INSET: f32 = 5.0; // 1 px border and 4 px content padding.
const GAP: f32 = 4.0;
const HEADING_H: f32 = 27.0;
const ROW_H: f32 = 28.0;
const HEIGHT: f32 = 2.0 * INSET + HEADING_H + 4.0 * ROW_H;

// Independent AX namespace within JavaScript's exact integer range.
const ID: u64 = 0x000D_0000_0000_0000;
pub const TRIGGER: u64 = ID;
const MENU: u64 = ID + 1;
const FIRST: u64 = ID + 2;

#[derive(Clone, Copy)]
enum Item {
    Attachment,
    Workspace,
    Style,
    Skill,
}
const ITEMS: [Item; 4] = [Item::Attachment, Item::Workspace, Item::Style, Item::Skill];
const ENABLED: [usize; 2] = [0, 2];

impl Item {
    fn label(self, locale: Locale) -> &'static str {
        translate(
            locale,
            match self {
                Self::Attachment => "ai.context.attachment",
                Self::Workspace => "ai.context.workspace",
                Self::Style => "ai.context.style",
                Self::Skill => "ai.context.skill",
            },
        )
    }
}

fn title(locale: Locale) -> &'static str {
    translate(locale, "ai.context.title")
}

fn unavailable(locale: Locale) -> &'static str {
    translate(locale, "ai.context.unavailable")
}

pub fn owns_id(id: u64) -> bool {
    (TRIGGER..FIRST + ITEMS.len() as u64).contains(&id)
}

pub fn open(state: &EditorState) -> bool {
    state.editor_ui.composer_context_focus.open()
}

fn popup(dock: Rect) -> Rect {
    let anchor = context_trigger(dock);
    Rect::xywh(
        anchor.origin.x,
        (anchor.origin.y - GAP - HEIGHT).max(0.0),
        WIDTH.min(dock.size.x - 2.0 * (anchor.origin.x - dock.origin.x)),
        HEIGHT,
    )
}

fn row(menu: Rect, index: usize) -> Rect {
    Rect::xywh(
        menu.origin.x + INSET,
        menu.origin.y + INSET + HEADING_H + index as f32 * ROW_H,
        menu.size.x - 2.0 * INSET,
        ROW_H,
    )
}

fn item_at(menu: Rect, point: Point2D) -> Option<usize> {
    (0..ITEMS.len()).find(|&i| row(menu, i).contains(point))
}

fn dismiss(state: &mut EditorState, now: u64) {
    state.editor_ui.composer_context_focus = Focus::Closed;
    // Pen returns to the draft even when the trigger was reached by Tab.
    // Do not use focus_input_at_end: an interior caret must survive.
    state.chat.focused = true;
    state.chat.input.touch(now);
}

pub(super) fn toggle(state: &mut EditorState, keyboard: bool, now: u64) {
    if open(state) {
        dismiss(state, now);
        return;
    }
    state.editor_ui.close_chat_model_picker();
    state.editor_ui.close_parallel_agents_picker();
    state.chat.focused = false;
    state.editor_ui.composer_context_focus = Focus::Menu(keyboard.then_some(ENABLED[0]));
}

fn activate(state: &mut EditorState, index: usize, now: u64) {
    match ITEMS.get(index) {
        Some(Item::Attachment) => {
            dismiss(state, now);
            apply_chat_hit(state, AIChatHit::AddAttachment, now);
        }
        Some(Item::Style) => {
            // Use the real local Goodies style guide picker and existing pin
            // state. Opening it does not choose a guide or touch the draft.
            state.editor_ui.composer_context_focus = Focus::Closed;
            state.editor_ui.open_goodies(now);
            let goodies = &mut state.editor_ui.scene_template_center;
            goodies.select_tab(AssetCenterTab::Styles);
            goodies.chrome_focus = AssetCenterFocus::Tab(AssetCenterTab::Styles);
            crate::web_style_guides::request_on_use();
        }
        Some(Item::Workspace | Item::Skill) | None => {}
    }
}

pub(super) fn press(state: &mut EditorState, dock: Rect, point: Point2D, now: u64) -> bool {
    let on_trigger = context_trigger(dock).contains(point);
    if !on_trigger && !open(state) {
        state.editor_ui.composer_context_focus = Focus::Closed;
        return false;
    }
    if !AIChatPlaceholder::from_editor(state).floating_draft() {
        return false;
    }
    if on_trigger {
        toggle(state, false, now);
        return true;
    }
    let menu = popup(dock);
    if let Some(index) = item_at(menu, point) {
        activate(state, index, now);
    } else if !menu.contains(point) {
        dismiss(state, now);
    }
    true
}

pub(super) fn hover(state: &mut EditorState, dock: Rect, point: Point2D) -> Option<bool> {
    if !open(state) {
        return None;
    }
    let next = item_at(popup(dock), point).filter(|i| ENABLED.contains(i));
    let next = Focus::Menu(next);
    let trigger_hover = context_trigger(dock)
        .contains(point)
        .then_some(ChatFooterButton::AddAttachment);
    let ui = &mut state.editor_ui;
    let changed = std::mem::replace(&mut ui.composer_context_focus, next) != next;
    let hover_changed =
        std::mem::replace(&mut ui.chat_footer_hover, trigger_hover) != trigger_hover;
    Some(changed || hover_changed)
}

pub(super) fn key(
    state: &mut EditorState,
    key: &str,
    (modified, _, alt): (bool, bool, bool),
    now: u64,
) -> Option<bool> {
    match state.editor_ui.composer_context_focus {
        Focus::Closed => None,
        Focus::Trigger if !modified && !alt && matches!(key, "Enter" | " " | "ArrowDown") => {
            toggle(state, true, now);
            Some(true)
        }
        Focus::Trigger if key == "Tab" => None,
        Focus::Trigger => {
            if !modified && !alt && key == "Escape" {
                dismiss(state, now);
            }
            Some(true)
        }
        Focus::Menu(current) => {
            if !modified && !alt {
                match key {
                    "Escape" => dismiss(state, now),
                    "Enter" | " " => {
                        if let Some(index) = current {
                            activate(state, index, now);
                        }
                    }
                    "ArrowDown" | "ArrowUp" | "Home" | "End" => {
                        let last = ENABLED.len() - 1;
                        let pos = current.and_then(|i| ENABLED.iter().position(|&n| n == i));
                        let next = match key {
                            "ArrowDown" => pos.map_or(0, |i| (i + 1) % ENABLED.len()),
                            "ArrowUp" => pos.map_or(last, |i| if i == 0 { last } else { i - 1 }),
                            "Home" => 0,
                            _ => last,
                        };
                        state.editor_ui.composer_context_focus = Focus::Menu(Some(ENABLED[next]));
                    }
                    _ => {}
                }
            }
            // Menu keys never go to the draft, tools, or selected layers.
            Some(true)
        }
    }
}

pub(super) fn paint_trigger(panel: &AIChatPlaceholder<'_>, cx: &mut PaintCx<'_>, anchor: Rect) {
    let dark = panel.theme.background.r < 0.5;
    let focused = panel.composer_context_focus == Focus::Trigger;
    let hovered = panel.footer_hover == Some(ChatFooterButton::AddAttachment);
    if hovered {
        let wash = if dark {
            Color::rgba_u8(255, 255, 255, 26.0 / 255.0)
        } else {
            Color::rgba_u8(0, 0, 0, 13.0 / 255.0)
        };
        cx.backend.fill_round_rect(anchor, 12.0, wash);
    }
    if focused {
        cx.backend
            .stroke_round_rect(anchor, 12.0, panel.theme.ring, 1.0);
    }
    let channel = if dark { 200 } else { 2 };
    let alpha = if hovered {
        230.0 / 255.0
    } else {
        179.0 / 255.0
    };
    let ink = Color::rgba_u8(channel, channel, channel, alpha);
    draw_icon(
        cx.backend,
        Icon::Plus,
        anchor.origin + Point2D::splat(4.0),
        16.0,
        ink,
        1.3333,
    );
}

fn label(cx: &mut PaintCx<'_>, text: &str, origin: Point2D, size: f32, weight: u16, ink: Color) {
    let layout = TextLayout::single_run(text, "system-ui", size, ink.to_jian(), Point2D::ZERO)
        .with_font_weight(weight);
    cx.backend.draw_text(&layout, origin);
}

fn item_icon(cx: &mut PaintCx<'_>, item: Item, point: Point2D, ink: Color) {
    const BUILDING: &str = "M6 22V4a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v18M6 12H4a2 2 0 0 0-2 2v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-2M10 6h4m-4 4h4m-4 4h4m-4 8v-3a2 2 0 0 1 4 0v3";
    const CUBOID: &str = "M21 8.5 12 14l-9-5.5M12 14v8.8M3 9v6.7a2 2 0 0 0 1 1.73l7 4.06a2 2 0 0 0 2 0l7-4.06a2 2 0 0 0 1-1.73V9a2 2 0 0 0-1-1.73l-7-4.06a2 2 0 0 0-2 0L4 7.27A2 2 0 0 0 3 9Z";
    match item {
        Item::Attachment => draw_icon(cx.backend, Icon::Paperclip, point, 16.0, ink, 1.3333),
        Item::Style => draw_icon(cx.backend, Icon::Palette, point, 16.0, ink, 1.3333),
        Item::Workspace | Item::Skill => cx.backend.stroke_svg_path(
            if matches!(item, Item::Workspace) {
                BUILDING
            } else {
                CUBOID
            },
            point,
            16.0,
            ink,
            1.3333,
        ),
    }
}

pub(super) fn paint(panel: &AIChatPlaceholder<'_>, cx: &mut PaintCx<'_>, dock: Rect) {
    let Focus::Menu(active) = panel.composer_context_focus else {
        return;
    };
    let menu = popup(dock);
    let dark = panel.theme.background.r < 0.5;
    let (base, border, ink, header, highlight) = if dark {
        (
            (39, 39, 42),
            (32, 32, 32),
            (244, 244, 245),
            (119, 119, 121),
            (63, 63, 70),
        )
    } else {
        (
            (255, 255, 255),
            (228, 228, 231),
            (24, 24, 27),
            (128, 128, 128),
            (244, 244, 245),
        )
    };
    let color = |(r, g, b)| Color::rgb_u8(r, g, b);
    // Pen's two CSS shadows with negative spread, via the shared renderer.
    for (offset_y, blur, inset) in [(10.0, 15.0, 3.0), (4.0, 6.0, 4.0)] {
        let shadow = Rect::xywh(
            menu.origin.x + inset,
            menu.origin.y + offset_y + inset,
            menu.size.x - 2.0 * inset,
            menu.size.y - 2.0 * inset,
        );
        cx.backend.fill_drop_shadow(
            shadow,
            8.0 - inset,
            blur,
            Color::rgba_u8(0, 0, 0, 26.0 / 255.0),
        );
    }
    cx.backend.fill_round_rect(menu, 8.0, color(base));
    let border_rect = Rect::xywh(
        menu.origin.x + 0.5,
        menu.origin.y + 0.5,
        menu.size.x - 1.0,
        menu.size.y - 1.0,
    );
    cx.backend
        .stroke_round_rect(border_rect, 7.5, color(border), 1.0);
    cx.backend.save();
    cx.backend.clip_round_rect(menu, 8.0);
    let heading = Rect::xywh(
        menu.origin.x + INSET,
        menu.origin.y + INSET,
        menu.size.x - 2.0 * INSET,
        HEADING_H,
    );
    label(
        cx,
        &title(panel.locale).to_uppercase(),
        Point2D::new(
            heading.origin.x + 8.0,
            jian_widgets::centered_text_baseline_y(heading, 10.0),
        ),
        10.0,
        500,
        color(header),
    );
    for (index, item) in ITEMS.into_iter().enumerate() {
        let row = row(menu, index);
        let enabled = ENABLED.contains(&index);
        if active == Some(index) && enabled {
            cx.backend.fill_round_rect(row, 6.0, color(highlight));
        }
        let dim = |(r, g, b)| Color::rgba_u8(r, g, b, if enabled { 1.0 } else { 115.0 / 255.0 });
        item_icon(cx, item, row.origin + Point2D::new(8.0, 6.0), dim(ink));
        let name = super::file_menu::truncate_to_width_measured(
            item.label(panel.locale),
            (row.size.x - 40.0).max(0.0),
            |text| cx.backend.measure_text_family(text, 12.0, "system-ui"),
        );
        label(
            cx,
            &name,
            Point2D::new(
                row.origin.x + 32.0,
                jian_widgets::centered_text_baseline_y(row, 12.0),
            ),
            12.0,
            400,
            dim(ink),
        );
    }
    cx.backend.restore();
}

fn node(role: Role, name: &str, rect: Rect) -> Node {
    let mut node = Node::new(role);
    node.set_label(name);
    node.set_bounds(accesskit::Rect::new(
        rect.origin.x.into(),
        rect.origin.y.into(),
        (rect.origin.x + rect.size.x).into(),
        (rect.origin.y + rect.size.y).into(),
    ));
    node
}

pub(crate) fn extend(tree: &mut TreeUpdate, panel: &AIChatPlaceholder<'_>, dock: Rect) {
    if !panel.floating_draft() {
        return;
    }
    let Some(root) = tree.tree.as_ref().map(|t| t.root) else {
        return;
    };
    let Some((_, window)) = tree.nodes.iter_mut().find(|(id, _)| *id == root) else {
        return;
    };
    let mut children = window.children().to_vec();
    let place = children
        .iter()
        .position(|n| n.0 == crate::accessibility_regions::AI_CHAT_WIDGET_ID)
        .unwrap_or(children.len());
    children.insert(place, NodeId(TRIGGER));
    let is_open = panel.composer_context_focus.open();
    if is_open {
        children.push(NodeId(MENU));
    }
    window.set_children(children);
    let mut trigger = node(Role::Button, title(panel.locale), context_trigger(dock));
    trigger.add_action(Action::Click);
    trigger.add_action(Action::Focus);
    trigger.set_has_popup(HasPopup::Menu);
    trigger.set_expanded(is_open);
    if is_open {
        trigger.push_controlled(NodeId(MENU));
    }
    tree.nodes.push((NodeId(TRIGGER), trigger));
    if panel.composer_context_focus == Focus::Trigger {
        tree.focus = NodeId(TRIGGER);
    }
    let Focus::Menu(active) = panel.composer_context_focus else {
        return;
    };
    let menu = popup(dock);
    let mut root = node(Role::Menu, title(panel.locale), menu);
    root.set_children(
        (0..ITEMS.len())
            .map(|i| NodeId(FIRST + i as u64))
            .collect::<Vec<_>>(),
    );
    for (index, item) in ITEMS.into_iter().enumerate() {
        let mut control = node(Role::MenuItem, item.label(panel.locale), row(menu, index));
        if ENABLED.contains(&index) {
            control.add_action(Action::Click);
            control.add_action(Action::Focus);
        } else {
            control.set_disabled();
            control.set_description(unavailable(panel.locale));
        }
        tree.nodes.push((NodeId(FIRST + index as u64), control));
    }
    tree.nodes.push((NodeId(MENU), root));
    tree.focus = NodeId(active.map_or(MENU, |i| FIRST + i as u64));
}

pub(crate) fn host_action<H: NavigationHost>(host: &mut H, id: u64, focus: bool) -> Option<bool> {
    if !owns_id(id) {
        if focus && host.navigation_state().editor_ui.composer_context_focus == Focus::Trigger {
            host.navigation_state().editor_ui.composer_context_focus = Focus::Closed;
            host.navigation_invalidate();
        }
        return None;
    }
    let (w, h, now) = host.navigation_metrics();
    if host.navigation_composer(w, h).is_none() {
        return Some(false);
    }
    let state = host.navigation_state();
    if !AIChatPlaceholder::from_editor(state).floating_draft() {
        return Some(false);
    }
    if id == TRIGGER {
        if focus && !open(state) {
            if state.editor_ui.composer_context_focus == Focus::Trigger {
                return Some(false);
            }
            state.editor_ui.composer_context_focus = Focus::Trigger;
            state.editor_ui.run_settings.focus = None;
            state.editor_ui.composer_model_focus = None;
            state.chat.focused = false;
        } else if !focus {
            toggle(state, true, now);
        }
    } else if open(state) && id >= FIRST && ENABLED.contains(&((id - FIRST) as usize)) {
        let index = (id - FIRST) as usize;
        if focus {
            if state.editor_ui.composer_context_focus == Focus::Menu(Some(index)) {
                return Some(false);
            }
            state.editor_ui.composer_context_focus = Focus::Menu(Some(index));
        } else {
            activate(state, index, now);
        }
    } else {
        return Some(false);
    }
    host.navigation_invalidate();
    Some(true)
}

#[cfg(test)]
#[path = "composer_context_menu_tests.rs"]
mod tests;
