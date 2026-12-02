//! The Image/SVG strip of the floating professional model picker.
//! Image selection is a local settings change, not another chat model.

use accesskit::{Action, HasPopup, NodeId, Role, Toggled, TreeUpdate};
use op_editor_core::agent_settings::{AgentSettings, ImageGenProfile};
use op_editor_core::editor_ui_state::pickers::ComposerModelFocus as Focus;
use op_editor_core::EditorState;

use super::super::paint::{paint_frame, PickerTokens};
use super::super::{picker_list_height, PickerLayout, COMPOSER_ROWS};
use super::{node, CONNECT, IMAGE, IMAGE_CHOICE, IMAGE_EMPTY, IMAGE_MENU, SVG};
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::{text_metrics, AIChatHit, AIChatPlaceholder, PaintCx, TOP_BAR_HEIGHT};
use crate::{Color, Point2D, Rect, TextLayout};

#[path = "composer_model_svg.rs"]
pub(super) mod svg;

const BORDER: f32 = 1.0;
const SEARCH_H: f32 = 33.0;
const EMPTY_H: f32 = 36.0;
const MODEL_LIST_MAX_H: f32 = 418.0;
const ROW_H: f32 = 33.0;
const MENU_W: f32 = 166.0;
const MENU_GAP: f32 = 2.0;
const MENU_PAD: f32 = 5.0;
const MENU_ROW_H: f32 = 28.0;
const SIZE: f32 = 11.0;
const IMAGE_LABEL: &str = "ai.imageModel";
const SVG_LABEL: &str = "ai.svgProvider";
const PROVIDERS_LABEL: &str = "ai.addMoreProviders";
const NO_SVG: &str = "ai.svgProviderUnavailable";
const NO_PROFILES: &str = "ai.noImageModels";
const SETTINGS_LABEL: &str = "ai.imageGenerationSettings";

pub(super) fn height(models: &[op_editor_core::chat::ModelEntry], query: &str) -> f32 {
    let list = if super::super::visible_model_indices(models, query).is_empty() {
        EMPTY_H
    } else {
        picker_list_height(models, query, COMPOSER_ROWS).min(MODEL_LIST_MAX_H)
    };
    BORDER * 2.0 + SEARCH_H + list + ROW_H * 3.0
}

#[derive(Clone, Copy)]
pub(super) struct Bands {
    pub(super) picker: PickerLayout,
    pub(super) image: Option<Rect>,
    pub(super) svg: Option<Rect>,
}

impl Bands {
    pub(super) fn new(card: Rect) -> Self {
        let x = card.origin.x + BORDER;
        let y = card.origin.y + BORDER;
        let width = (card.size.x - BORDER * 2.0).max(0.0);
        let height = (card.size.y - BORDER * 2.0).max(0.0);
        // With OS keyboard occlusion, keep search/catalog useful. Restore
        // the whole strip together rather than leaving clipped hit targets.
        let strip = height >= SEARCH_H + EMPTY_H + ROW_H * 3.0;
        let footer_h = if height >= SEARCH_H + ROW_H {
            ROW_H
        } else {
            0.0
        };
        let search_h = SEARCH_H.min(height);
        let list_h =
            (height - search_h - footer_h - if strip { ROW_H * 2.0 } else { 0.0 }).max(0.0);
        let group_y = y + search_h + list_h;
        Self {
            picker: PickerLayout {
                card,
                search: Rect::xywh(x, y, width, search_h),
                list: Rect::xywh(x, y + search_h, width, list_h),
                footer: Rect::xywh(x, y + height - footer_h, width, footer_h),
                floating: true,
            },
            image: strip.then(|| Rect::xywh(x, group_y, width, ROW_H)),
            svg: strip.then(|| Rect::xywh(x, group_y + ROW_H, width, ROW_H)),
        }
    }

    pub(super) fn hit(self, point: Point2D, quiver: bool) -> Option<AIChatHit> {
        if self.image.is_some_and(|r| r.contains(point)) {
            Some(AIChatHit::ToggleImageModelMenu)
        } else if self.svg.is_some_and(|r| r.contains(point)) {
            Some(if quiver {
                AIChatHit::ToggleSvgModelMenu
            } else {
                AIChatHit::InactiveModelPickerRow
            })
        } else if self.picker.footer.size.y > 0.0 && self.picker.footer.contains(point) {
            Some(AIChatHit::ConnectMoreModels)
        } else {
            None
        }
    }
}

fn profiles(settings: &AgentSettings) -> impl Iterator<Item = &ImageGenProfile> {
    settings.image_gen_profiles.iter().filter(|p| p.usable())
}

fn shown_model(settings: &AgentSettings) -> Option<&str> {
    settings
        .active_image_gen_profile()
        .filter(|p| p.usable())
        .map(|p| p.name.as_str())
}

fn active_index(settings: &AgentSettings) -> usize {
    let active = settings.active_image_gen_profile().map(|p| p.id.as_str());
    profiles(settings)
        .position(|p| Some(p.id.as_str()) == active)
        .unwrap_or(0)
}

pub(super) fn toggle(state: &mut EditorState) {
    if !super::owns_keyboard(state) {
        return;
    }
    state.editor_ui.chat_model_picker.hover = None;
    state.editor_ui.composer_model_focus = Some(match state.editor_ui.composer_model_focus {
        Some(Focus::ImagePreview) => Focus::Search,
        Some(Focus::ImageMenu { .. }) => Focus::Image,
        _ => Focus::ImageMenu {
            hot: active_index(&state.editor_ui.agent_settings),
            scroll: 0,
        },
    });
}

/// The only writes are the same local profile preference and Images settings
/// destination used by the existing image-generation UI.
fn activate(state: &mut EditorState, index: usize, now: u64) {
    let settings = &mut state.editor_ui.agent_settings;
    let selected = profiles(settings).nth(index).map(|p| p.id.clone());
    if let Some(id) = selected {
        if settings.set_active_image_gen_profile(&id) {
            state.editor_ui.close_chat_model_picker();
            state.chat.input.touch(now);
        }
    } else if index == 0 && profiles(settings).next().is_none() {
        state.editor_ui.close_chat_model_picker();
        state.chat.focused = false;
        op_editor_core::host_image_panel_transitions::open_image_gen_settings(state);
    }
}

struct Menu {
    panel: Rect,
    count: usize,
    empty: bool,
    hot: usize,
    start: usize,
    visible: usize,
}

pub(super) fn menu_horizontal(parent: Rect, width: f32, preferred: f32) -> (f32, f32) {
    let right = parent.origin.x + parent.size.x + MENU_GAP;
    let right_room = (width - MENU_GAP - right).max(0.0);
    let left_room = (parent.origin.x - 2.0 * MENU_GAP).max(0.0);
    // Pen places the child on the right when it fits, otherwise on the left.
    if right_room >= preferred {
        (right, preferred)
    } else if left_room >= preferred {
        (parent.origin.x - MENU_GAP - preferred, preferred)
    } else if right_room >= 120.0 && right_room >= left_room {
        (right, right_room)
    } else if left_room >= 120.0 {
        (MENU_GAP, left_room)
    } else {
        (parent.origin.x, parent.size.x)
    }
}

fn over_child_or_bridge(trigger: Rect, child: Rect, point: Point2D) -> bool {
    let left = trigger.origin.x.min(child.origin.x);
    let right = (trigger.origin.x + trigger.size.x).max(child.origin.x + child.size.x);
    child.contains(point)
        || Rect::xywh(left, trigger.origin.y, right - left, trigger.size.y).contains(point)
}

impl Menu {
    fn new(panel: &AIChatPlaceholder<'_>, bands: Bands, width: f32) -> Option<Self> {
        let (hot, scroll) = match panel.composer_model_focus {
            Some(Focus::ImageMenu { hot, scroll }) => (hot, scroll),
            Some(Focus::ImagePreview) => (active_index(panel.agent_settings), 0),
            _ => return None,
        };
        let anchor = bands.image?;
        let (x, w) = menu_horizontal(bands.picker.card, width, MENU_W);
        let profile_count = profiles(panel.agent_settings).count();
        let count = profile_count.max(1);
        let empty = profile_count == 0;
        let status = usize::from(empty);
        let bottom = anchor.origin.y + anchor.size.y;
        let slots = ((bottom - TOP_BAR_HEIGHT - 2.0 * MENU_PAD) / MENU_ROW_H)
            .floor()
            .max(0.0) as usize;
        let visible = count.min(slots.saturating_sub(status));
        if visible == 0 {
            return None;
        }
        let hot = hot.min(count - 1);
        let start = scroll
            .min(count - visible)
            .min(hot)
            .max((hot + 1).saturating_sub(visible));
        let h = (visible + status) as f32 * MENU_ROW_H + 2.0 * MENU_PAD;
        Some(Self {
            panel: Rect::xywh(x, bottom - h, w, h),
            count,
            empty,
            hot,
            start,
            visible,
        })
    }

    fn band(&self, row: usize) -> Rect {
        Rect::xywh(
            self.panel.origin.x + MENU_PAD,
            self.panel.origin.y + MENU_PAD + row as f32 * MENU_ROW_H,
            (self.panel.size.x - 2.0 * MENU_PAD).max(0.0),
            MENU_ROW_H,
        )
    }

    fn row(&self, index: usize) -> Option<Rect> {
        (self.start..self.start + self.visible)
            .contains(&index)
            .then(|| self.band(index - self.start + usize::from(self.empty)))
    }

    fn at(&self, point: Point2D) -> Option<usize> {
        (self.start..self.start + self.visible)
            .find(|&i| self.row(i).is_some_and(|r| r.contains(point)))
    }

    fn rows<'a>(
        &'a self,
        settings: &'a AgentSettings,
    ) -> impl Iterator<Item = (usize, Rect, Option<&'a ImageGenProfile>)> + 'a {
        let options = profiles(settings).skip(self.start).map(Some);
        (self.start..self.start + self.visible)
            .zip(options.chain(std::iter::once(None)))
            .map(move |(index, profile)| {
                let rect = self.band(index - self.start + usize::from(self.empty));
                (index, rect, profile)
            })
    }
}

pub(super) fn hover(state: &mut EditorState, bands: Bands, width: f32, point: Point2D) -> bool {
    let preview = state.editor_ui.composer_model_focus == Some(Focus::ImagePreview);
    let on_trigger = bands.image.is_some_and(|r| r.contains(point));
    // Allow the pointer to cross the few pixels between the two cards.
    // Only the real rectangles own presses or the accessibility tree.
    let on_child_or_gap = preview
        && bands.image.is_some_and(|trigger| {
            let panel = AIChatPlaceholder::from_editor(state);
            let Some(menu) = Menu::new(&panel, bands, width) else {
                return false;
            };
            over_child_or_bridge(trigger, menu.panel, point)
        });
    if (on_trigger || on_child_or_gap) == preview {
        return false;
    }
    state.editor_ui.composer_model_focus = Some(if preview {
        Focus::Search
    } else {
        Focus::ImagePreview
    });
    state.editor_ui.chat_model_picker.hover = None;
    true
}

pub(super) fn popup_bounds(
    panel: &AIChatPlaceholder<'_>,
    bands: Bands,
    width: f32,
) -> Option<Rect> {
    Menu::new(panel, bands, width).map(|menu| menu.panel)
}

pub(super) fn press(
    state: &mut EditorState,
    bands: Bands,
    width: f32,
    point: Point2D,
    now: u64,
) -> bool {
    let Some(menu) = Menu::new(&AIChatPlaceholder::from_editor(state), bands, width) else {
        return false;
    };
    if !menu.panel.contains(point) {
        return false;
    }
    if let Some(index) = menu.at(point) {
        activate(state, index, now);
    }
    true
}

pub(super) fn scroll(
    state: &mut EditorState,
    bands: Bands,
    width: f32,
    point: Point2D,
    delta: f32,
) -> Option<bool> {
    let menu = Menu::new(&AIChatPlaceholder::from_editor(state), bands, width)?;
    if !menu.panel.contains(point) {
        return None;
    }
    let step = if delta < 0.0 {
        1
    } else if delta > 0.0 {
        -1
    } else {
        0
    };
    let start = menu
        .start
        .saturating_add_signed(step)
        .min(menu.count - menu.visible);
    let changed = start != menu.start;
    if changed {
        state.editor_ui.composer_model_focus = Some(Focus::ImageMenu {
            hot: menu.hot.clamp(start, start + menu.visible - 1),
            scroll: start,
        });
    }
    Some(changed)
}

pub(super) fn key(
    state: &mut EditorState,
    bands: Bands,
    width: f32,
    key: &str,
    shift: bool,
    now: u64,
) {
    let Some(menu) = Menu::new(&AIChatPlaceholder::from_editor(state), bands, width) else {
        super::focus_search(state, now);
        return;
    };
    let next = match key {
        "Escape" | "ArrowLeft" => {
            state.editor_ui.composer_model_focus = Some(Focus::Image);
            return;
        }
        "Tab" => {
            if shift {
                super::focus_search(state, now);
            } else if bands.svg.is_some() && state.quiver_svg_allowed() {
                state.editor_ui.composer_model_focus = Some(Focus::Svg);
            } else {
                state.editor_ui.composer_model_focus = Some(Focus::Connect);
            }
            return;
        }
        "Enter" | " " => {
            activate(state, menu.hot, now);
            return;
        }
        "ArrowDown" => (menu.hot + 1).min(menu.count - 1),
        "ArrowUp" => menu.hot.saturating_sub(1),
        "Home" => 0,
        "End" => menu.count - 1,
        _ => return,
    };
    state.editor_ui.composer_model_focus = Some(Focus::ImageMenu {
        hot: next,
        scroll: menu.start,
    });
}

pub(super) fn option_action(
    state: &mut EditorState,
    bands: Bands,
    width: f32,
    index: usize,
    is_focus: bool,
    now: u64,
) -> bool {
    let Some(menu) = Menu::new(&AIChatPlaceholder::from_editor(state), bands, width) else {
        return false;
    };
    if menu.row(index).is_none() {
        return false;
    }
    if is_focus {
        state.editor_ui.composer_model_focus = Some(Focus::ImageMenu {
            hot: index,
            scroll: menu.start,
        });
    } else {
        activate(state, index, now);
    }
    true
}

pub(super) fn extend(
    tree: &mut TreeUpdate,
    children: &mut Vec<NodeId>,
    panel: &AIChatPlaceholder<'_>,
    bands: Bands,
    width: f32,
) -> Option<NodeId> {
    let tr = |key| op_i18n::translate(panel.locale, key);
    let mut focus = None;
    if let Some(rect) = bands.image {
        let menu = Menu::new(panel, bands, width);
        let mut image = node(Role::Button, tr(IMAGE_LABEL), rect);
        image.set_has_popup(HasPopup::Menu);
        image.set_expanded(menu.is_some());
        image.set_description(
            shown_model(panel.agent_settings).unwrap_or(tr("settings.images.notConfigured")),
        );
        image.add_action(Action::Click);
        image.add_action(Action::Focus);
        children.push(NodeId(IMAGE));
        if panel.composer_model_focus == Some(Focus::Image) {
            focus = Some(NodeId(IMAGE));
        }
        if let Some(menu) = menu {
            image.push_controlled(NodeId(IMAGE_MENU));
            let mut popup = node(Role::Menu, tr(IMAGE_LABEL), menu.panel);
            if menu.empty {
                let status = node(Role::Status, tr(NO_PROFILES), menu.band(0));
                children.push(NodeId(IMAGE_EMPTY));
                tree.nodes.push((NodeId(IMAGE_EMPTY), status));
            }
            let active = panel.agent_settings.active_image_gen_profile();
            let mut ids = Vec::new();
            for (index, rect, profile) in menu.rows(panel.agent_settings) {
                let mut item = if let Some(profile) = profile {
                    let mut item = node(Role::MenuItemRadio, profile.name.as_str(), rect);
                    item.set_toggled(if active.is_some_and(|a| a.id == profile.id) {
                        Toggled::True
                    } else {
                        Toggled::False
                    });
                    item
                } else {
                    node(Role::MenuItem, tr(SETTINGS_LABEL), rect)
                };
                item.add_action(Action::Click);
                item.add_action(Action::Focus);
                let id = NodeId(IMAGE_CHOICE + index as u64);
                ids.push(id);
                tree.nodes.push((id, item));
            }
            popup.set_children(ids);
            children.push(NodeId(IMAGE_MENU));
            tree.nodes.push((NodeId(IMAGE_MENU), popup));
            if panel.composer_model_focus != Some(Focus::ImagePreview) {
                focus = Some(NodeId(IMAGE_CHOICE + menu.hot as u64));
            }
        }
        tree.nodes.push((NodeId(IMAGE), image));
    }
    if let Some(rect) = bands.svg {
        focus = svg::extend(tree, children, panel, bands, rect, width).or(focus);
    }
    let footer = bands.picker.footer;
    if footer.size.y > 0.0 {
        let mut connect = node(Role::Button, tr(PROVIDERS_LABEL), footer);
        connect.add_action(Action::Click);
        connect.add_action(Action::Focus);
        children.push(NodeId(CONNECT));
        tree.nodes.push((NodeId(CONNECT), connect));
        if panel.composer_model_focus == Some(Focus::Connect) {
            focus = Some(NodeId(CONNECT));
        }
    }
    focus
}

pub(super) fn paint(panel: &AIChatPlaceholder<'_>, cx: &mut PaintCx<'_>, bands: Bands) {
    let tokens = PickerTokens::floating(&panel.theme);
    let tr = |key| op_i18n::translate(panel.locale, key);
    if let Some(rect) = bands.image {
        let active = matches!(
            panel.composer_model_focus,
            Some(Focus::Image | Focus::ImageMenu { .. } | Focus::ImagePreview)
        );
        if active {
            cx.backend.fill_rect(rect, tokens.hover_fill);
        }
        paint_groups_row(
            cx,
            rect,
            &tokens,
            Icon::Image,
            tr(IMAGE_LABEL),
            shown_model(panel.agent_settings).unwrap_or(tr("settings.images.notConfigured")),
            true,
        );
        if active && panel.composer_model_focus != Some(Focus::ImagePreview) {
            focus_ring(cx, rect, panel.theme.ring);
        }
    }
    if let Some(rect) = bands.svg {
        let active = svg::active(panel.composer_model_focus);
        if active {
            cx.backend.fill_rect(rect, tokens.hover_fill);
        }
        paint_groups_row(
            cx,
            rect,
            &tokens,
            Icon::PenTool,
            tr(SVG_LABEL),
            if panel.quiver_available {
                svg::QUIVER
            } else {
                tr(NO_SVG)
            },
            panel.quiver_available,
        );
        if active && panel.composer_model_focus != Some(Focus::SvgPreview) {
            focus_ring(cx, rect, panel.theme.ring);
        }
    }
    let footer = bands.picker.footer;
    if footer.size.y > 0.0 {
        paint_groups_row(
            cx,
            footer,
            &tokens,
            Icon::Plus,
            tr(PROVIDERS_LABEL),
            "",
            false,
        );
        if panel.composer_model_focus == Some(Focus::Connect) {
            focus_ring(cx, footer, panel.theme.ring);
        }
    }
}

pub(super) fn paint_child(
    panel: &AIChatPlaceholder<'_>,
    cx: &mut PaintCx<'_>,
    bands: Bands,
    width: f32,
) {
    let Some(menu) = Menu::new(panel, bands, width) else {
        return;
    };
    let tokens = PickerTokens::floating(&panel.theme);
    let tr = |key| op_i18n::translate(panel.locale, key);
    paint_frame(cx, &tokens, menu.panel, 8.0);
    if menu.empty {
        let status = menu.band(0);
        paint_text(
            cx,
            tr(NO_PROFILES),
            status,
            8.0,
            status.size.x - 16.0,
            tokens.muted,
        );
    }
    let active = panel.agent_settings.active_image_gen_profile();
    for (index, row, profile) in menu.rows(panel.agent_settings) {
        let selected = profile.is_some_and(|p| active.is_some_and(|a| a.id == p.id));
        if index == menu.hot || selected {
            cx.backend.fill_round_rect(row, 6.0, tokens.selected_fill);
        }
        if index == menu.hot && panel.composer_model_focus != Some(Focus::ImagePreview) {
            focus_ring(cx, row, panel.theme.ring);
        }
        let label = profile
            .map(|p| p.name.as_str())
            .unwrap_or(tr(SETTINGS_LABEL));
        paint_text(cx, label, row, 8.0, row.size.x - 16.0, tokens.ink);
    }
}

fn focus_ring(cx: &mut PaintCx<'_>, row: Rect, color: Color) {
    cx.backend.stroke_round_rect(
        Rect::xywh(
            row.origin.x + 2.0,
            row.origin.y + 2.0,
            (row.size.x - 4.0).max(0.0),
            (row.size.y - 4.0).max(0.0),
        ),
        5.0,
        color,
        1.0,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_groups_row(
    cx: &mut PaintCx<'_>,
    rect: Rect,
    tokens: &PickerTokens,
    glyph: Icon,
    label: &str,
    value: &str,
    disclosure: bool,
) {
    let (x, y) = (rect.origin.x, rect.origin.y);
    cx.backend
        .fill_rect(Rect::xywh(x, y, rect.size.x, 1.0), tokens.hairline);
    draw_icon(
        cx.backend,
        glyph,
        Point2D::new(x + 9.0, y + (ROW_H - 11.0) / 2.0),
        11.0,
        tokens.muted,
        1.3,
    );
    let value_end = rect.size.x - if disclosure { 23.0 } else { 11.0 };
    let full_label = rect.size.x - 38.0;
    let value_space = if value.is_empty() {
        0.0
    } else {
        (full_label * 0.52).max(0.0)
    };
    let value = crate::util::ellipsize_to_width(value, value_space, |s| {
        text_metrics::measure_chrome(cx.backend, s, SIZE)
    });
    let value_width = text_metrics::measure_chrome(cx.backend, &value, SIZE);
    let label_space = if value.is_empty() {
        full_label
    } else {
        value_end - value_width - 36.0
    };
    paint_text(cx, label, rect, 26.0, label_space, tokens.muted);
    paint_text(
        cx,
        &value,
        rect,
        value_end - value_width,
        value_width,
        tokens.muted,
    );
    if disclosure {
        draw_icon(
            cx.backend,
            Icon::ChevronRight,
            Point2D::new(x + rect.size.x - 16.0, y + (ROW_H - 10.0) / 2.0),
            10.0,
            tokens.muted,
            1.3,
        );
    }
}

fn paint_text(cx: &mut PaintCx<'_>, text: &str, rect: Rect, left: f32, width: f32, color: Color) {
    if text.is_empty() || width <= 0.0 {
        return;
    }
    let fitted = crate::util::ellipsize_to_width(text, width, |s| {
        text_metrics::measure_chrome(cx.backend, s, SIZE)
    });
    let layout = TextLayout::single_run(&fitted, "system-ui", SIZE, color.to_jian(), Point2D::ZERO);
    cx.backend.draw_text(
        &layout,
        Point2D::new(
            rect.origin.x + left,
            jian_widgets::centered_text_baseline_y(rect, SIZE),
        ),
    );
}
