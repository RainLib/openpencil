//! The SVG picker discloses the provider and commits a separate vector action.

use accesskit::{Action, HasPopup, NodeId, Role, TreeUpdate};
use op_editor_core::editor_toast::EditorToastLevel;
use op_editor_core::EditorState;

use super::{focus_ring, menu_horizontal, over_child_or_bridge, paint_text, Bands, Focus};
use super::{node, paint_frame, PickerTokens, MENU_PAD, MENU_ROW_H, NO_SVG, SVG, SVG_LABEL};
use crate::widgets::{AIChatPlaceholder, PaintCx, TOP_BAR_HEIGHT};
use crate::{Point2D, Rect};

pub(super) const QUIVER: &str = "QuiverAI";
pub(in super::super) const MENU: u64 = SVG + 3;
pub(in super::super) const GENERATE: u64 = SVG + 4;
const MODEL: u64 = SVG + 5;
const WIDTH: f32 = 150.0;

struct Menu {
    bounds: Rect,
    model: Rect,
    action: Rect,
}

impl Menu {
    fn new(panel: &AIChatPlaceholder<'_>, bands: Bands, width: f32) -> Option<Self> {
        if !panel.quiver_available
            || !matches!(
                panel.composer_model_focus,
                Some(Focus::SvgPreview | Focus::SvgMenu)
            )
        {
            return None;
        }
        let trigger = bands.svg?;
        let (x, w) = menu_horizontal(bands.picker.card, width, WIDTH);
        let height = 2.0 * (MENU_PAD + MENU_ROW_H);
        let y = (trigger.origin.y + trigger.size.y - height).max(TOP_BAR_HEIGHT);
        let row_x = x + MENU_PAD;
        let row_w = (w - 2.0 * MENU_PAD).max(0.0);
        Some(Self {
            bounds: Rect::xywh(x, y, w, height),
            model: Rect::xywh(row_x, y + MENU_PAD, row_w, MENU_ROW_H),
            action: Rect::xywh(row_x, y + MENU_PAD + MENU_ROW_H, row_w, MENU_ROW_H),
        })
    }
}

pub(in super::super) fn active(focus: Option<Focus>) -> bool {
    matches!(focus, Some(Focus::Svg | Focus::SvgPreview | Focus::SvgMenu))
}

pub(in super::super) fn toggle(state: &mut EditorState) {
    if !super::super::owns_keyboard(state) || !state.quiver_svg_allowed() {
        return;
    }
    let ui = &mut state.editor_ui;
    ui.chat_model_picker.hover = None;
    ui.composer_model_focus = Some(match ui.composer_model_focus {
        Some(Focus::SvgMenu) => Focus::Svg,
        Some(Focus::SvgPreview) => Focus::Search,
        _ => Focus::SvgMenu,
    });
}

pub(in super::super) fn hover(
    state: &mut EditorState,
    bands: Bands,
    width: f32,
    point: Point2D,
) -> bool {
    let preview = state.editor_ui.composer_model_focus == Some(Focus::SvgPreview);
    let on_trigger_or_child = state.quiver_svg_allowed()
        && bands.svg.is_some_and(|trigger| {
            trigger.contains(point)
                || preview
                    && Menu::new(&AIChatPlaceholder::from_editor(state), bands, width)
                        .is_some_and(|menu| over_child_or_bridge(trigger, menu.bounds, point))
        });
    if on_trigger_or_child == preview {
        return false;
    }
    state.editor_ui.composer_model_focus = Some(if preview {
        Focus::Search
    } else {
        Focus::SvgPreview
    });
    state.editor_ui.chat_model_picker.hover = None;
    true
}

pub(in super::super) fn popup_bounds(
    panel: &AIChatPlaceholder<'_>,
    bands: Bands,
    width: f32,
) -> Option<Rect> {
    Menu::new(panel, bands, width).map(|menu| menu.bounds)
}

pub(in super::super) fn press(
    state: &mut EditorState,
    bands: Bands,
    width: f32,
    point: Point2D,
    now: u64,
) -> bool {
    let Some(menu) = Menu::new(&AIChatPlaceholder::from_editor(state), bands, width) else {
        return false;
    };
    if menu.action.contains(point) && !state.svg_generation.is_busy() {
        generate(state, now);
    }
    menu.bounds.contains(point)
}

pub(in super::super) fn generate(state: &mut EditorState, now: u64) {
    let (label, level) = match state.request_quiver_svg() {
        Ok(true) => ("ai.svgGenerationBusy", EditorToastLevel::Info),
        Ok(false) => ("ai.svgGenerationNeedsPrompt", EditorToastLevel::Info),
        Err(reason) => (reason.label(), EditorToastLevel::Warn),
    };
    state.editor_ui.close_chat_model_picker();
    state.chat.input.touch(now);
    state.editor_ui.show_toast(label, vec![], level, now);
}

pub(super) fn extend(
    tree: &mut TreeUpdate,
    children: &mut Vec<NodeId>,
    panel: &AIChatPlaceholder<'_>,
    bands: Bands,
    trigger: Rect,
    width: f32,
) -> Option<NodeId> {
    let tr = |key| op_i18n::translate(panel.locale, key);
    let mut svg = node(Role::Button, tr(SVG_LABEL), trigger);
    let mut focus = None;
    if panel.quiver_available {
        svg.set_description(QUIVER);
        svg.set_has_popup(HasPopup::Menu);
        svg.add_action(Action::Click);
        svg.add_action(Action::Focus);
        if panel.composer_model_focus == Some(Focus::Svg) {
            focus = Some(NodeId(SVG));
        }
        let menu = Menu::new(panel, bands, width);
        svg.set_expanded(menu.is_some());
        if let Some(menu) = menu {
            svg.push_controlled(NodeId(MENU));
            let mut popup = node(Role::Menu, tr(SVG_LABEL), menu.bounds);
            let model = node(Role::Label, QUIVER, menu.model);
            let mut action = node(Role::MenuItem, tr(action_label(panel)), menu.action);
            if panel.quiver_busy {
                action.set_disabled();
            } else {
                action.add_action(Action::Click);
                action.add_action(Action::Focus);
                action.set_description(QUIVER);
                if panel.composer_model_focus == Some(Focus::SvgMenu) {
                    focus = Some(NodeId(GENERATE));
                }
            }
            popup.set_children(vec![NodeId(MODEL), NodeId(GENERATE)]);
            children.push(NodeId(MENU));
            tree.nodes.extend([
                (NodeId(MENU), popup),
                (NodeId(MODEL), model),
                (NodeId(GENERATE), action),
            ]);
        }
    } else {
        svg.set_disabled();
        svg.set_description(tr(NO_SVG));
    }
    tree.nodes.push((NodeId(SVG), svg));
    children.push(NodeId(SVG));
    focus
}

fn action_label(panel: &AIChatPlaceholder<'_>) -> &'static str {
    if panel.quiver_busy {
        "ai.svgGenerationBusy"
    } else {
        "ai.generateSvg"
    }
}

pub(in super::super) fn paint_child(
    panel: &AIChatPlaceholder<'_>,
    cx: &mut PaintCx<'_>,
    bands: Bands,
    width: f32,
) {
    let Some(menu) = Menu::new(panel, bands, width) else {
        return;
    };
    let tokens = PickerTokens::floating(&panel.theme);
    paint_frame(cx, &tokens, menu.bounds, 8.0);
    paint_text(
        cx,
        QUIVER,
        menu.model,
        8.0,
        menu.model.size.x - 16.0,
        tokens.muted,
    );
    if !panel.quiver_busy {
        cx.backend
            .fill_round_rect(menu.action, 6.0, tokens.selected_fill);
        if panel.composer_model_focus == Some(Focus::SvgMenu) {
            focus_ring(cx, menu.action, panel.theme.ring);
        }
    }
    paint_text(
        cx,
        op_i18n::translate(panel.locale, action_label(panel)),
        menu.action,
        8.0,
        menu.action.size.x - 16.0,
        if panel.quiver_busy {
            tokens.muted
        } else {
            tokens.ink
        },
    );
}
