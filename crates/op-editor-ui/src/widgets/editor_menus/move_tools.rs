//! The rail's two persistent selection modes. The same menu frame is used
//! for paint, hit-testing, and accessible radio items.

use op_editor_core::editor_ui_state::editor_menus::{self as motion, MenuKind};
use op_editor_core::{EditorState, Tool};

use crate::widgets::editor_menu_popup::{palette, MenuFrame};
use crate::widgets::editor_state_ext::{theme_for, translate};
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::toolbar::{paint_hairline, LIGHT_OUTLINE, LIGHT_SELECTED_HOVER};
use crate::widgets::{host_canvas_geometry, host_overlay_geometry, PaintCx, Toolbar, ToolbarHit};
use crate::{Color, Point2D, Rect, RenderBackend};

const WIDTH: f32 = 128.0;
const HEIGHT: f32 = 66.0;
pub(super) const TOOLS: [Tool; 2] = [Tool::Select, Tool::Scale];

pub fn open(state: &EditorState) -> bool {
    state.editor_ui.editor_menus.move_tools_open
        && !state.editor_ui.touch_chrome()
        && !state.editor_ui.collab.read_only_canvas()
}

pub fn toggle(state: &mut EditorState, now: u64) {
    if state.editor_ui.touch_chrome()
        || state.editor_ui.collab.read_only_canvas()
        || super::higher_surface(state, now)
    {
        return;
    }
    let ui = &mut state.editor_ui;
    if ui.editor_menus.move_tools_open {
        motion::dismiss(ui, MenuKind::MoveTools, true, now);
    } else {
        state.chat.focused = false;
        ui.escape_shape_picker();
        ui.layer_context_menu = None;
        motion::tick(ui, now);
        ui.editor_menus.move_tools_open = true;
        ui.editor_menus
            .begin(MenuKind::MoveTools, now, ui.reduced_motion);
    }
}

pub(super) fn frame(state: &EditorState, (w, h): (f32, f32), now: u64) -> MenuFrame {
    let ui = &state.editor_ui;
    let rail = host_canvas_geometry::toolbar_rect_for(state, w, h);
    let chevron = Toolbar::for_editor(state).move_disclosure_rect(rail);
    let (rect, pivot) =
        host_overlay_geometry::rail_popup_from_disclosure(rail, chevron, w, h, WIDTH, HEIGHT);
    MenuFrame {
        rect,
        pivot,
        alpha: ui
            .editor_menus
            .amount(MenuKind::MoveTools, now, ui.reduced_motion),
    }
}

pub(super) fn row(rect: Rect, index: usize) -> Rect {
    Rect::xywh(
        rect.origin.x + 5.0,
        rect.origin.y + 5.0 + index as f32 * 28.0,
        (rect.size.x - 10.0).max(0.0),
        28.0,
    )
}

pub(super) fn choose(state: &mut EditorState, tool: Tool, now: u64) -> super::Effect {
    motion::dismiss(&mut state.editor_ui, MenuKind::MoveTools, true, now);
    super::Effect::Tool(tool)
}

pub fn press(
    state: &mut EditorState,
    point: Point2D,
    size: (f32, f32),
    now: u64,
) -> Option<super::Effect> {
    if !open(state) || super::higher_surface(state, now) {
        return None;
    }
    let frame = frame(state, size, now);
    if frame.project(frame.rect).contains(point) {
        if !state.editor_ui.editor_menus.closing(MenuKind::MoveTools) {
            if let Some(i) =
                (0..TOOLS.len()).find(|&i| row(frame.rect, i).contains(frame.inverse(point)))
            {
                return Some(choose(state, TOOLS[i], now));
            }
        }
        return Some(super::Effect::Handled);
    }
    let rail = host_canvas_geometry::toolbar_rect_for(state, size.0, size.1);
    if Toolbar::for_editor(state)
        .move_disclosure_rect(rail)
        .contains(point)
    {
        toggle(state, now);
        return Some(super::Effect::Handled);
    }
    motion::dismiss(&mut state.editor_ui, MenuKind::MoveTools, false, now);
    None
}

pub fn hover(state: &mut EditorState, point: Point2D, size: (f32, f32), now: u64) -> (bool, bool) {
    if !open(state) || super::higher_surface(state, now) {
        return (false, false);
    }
    let frame = frame(state, size, now);
    let hovered = (0..TOOLS.len()).find(|&i| row(frame.rect, i).contains(frame.inverse(point)));
    let changed = state.editor_ui.editor_menus.move_tools_hover != hovered;
    state.editor_ui.editor_menus.move_tools_hover = hovered;
    (frame.project(frame.rect).contains(point), changed)
}

pub fn paint(backend: &mut dyn RenderBackend, state: &EditorState, size: (f32, f32), now: u64) {
    if !open(state) || super::higher_surface(state, now) {
        return;
    }
    let frame = frame(state, size, now);
    let bounds = frame.rect;
    let ui = &state.editor_ui;
    let theme = palette(theme_for(ui));
    let toolbar = Toolbar::for_editor(state);
    let light = toolbar.light_appearance();
    let (label_ink, icon_ink, shortcut_ink, row_radius, row_wash) = if light {
        let muted = Color::rgb_u8(113, 113, 122);
        (
            Color::rgb_u8(24, 24, 27),
            muted,
            muted,
            6.0,
            LIGHT_SELECTED_HOVER,
        )
    } else {
        (
            theme.foreground,
            theme.foreground,
            theme.muted_foreground,
            5.0,
            theme.button_hover.with_alpha(0.12),
        )
    };
    let (label_x, shortcut_x, shortcut_size) = if light {
        (51.0, bounds.size.x - 21.0, 11.0)
    } else {
        (50.0, bounds.size.x - 19.0, 10.5)
    };
    let checked = ui.editor_menus.selection_tool(state.tool);
    frame.paint(backend, |backend| {
        if light {
            backend.fill_round_rect(bounds, 8.0, Color::WHITE);
            paint_hairline(backend, bounds, 8.0, LIGHT_OUTLINE);
        } else {
            backend.fill_round_rect(bounds, 8.0, theme.popover);
            backend.stroke_round_rect(bounds, 8.0, theme.border.with_alpha(0.55), 1.0);
        }
        backend.save();
        backend.clip_round_rect(bounds, 8.0);
        let mut cx = PaintCx { backend };
        for (i, tool) in TOOLS.into_iter().enumerate() {
            let row = row(bounds, i);
            let y = row.origin.y + 14.0;
            let x = bounds.origin.x;
            if ui.editor_menus.move_tools_hover == Some(i) || ui.editor_menus.row_focus == Some(i) {
                cx.backend.fill_round_rect(row, row_radius, row_wash);
            }
            if tool == checked {
                draw_icon(
                    cx.backend,
                    Icon::Check,
                    Point2D::new(x + if light { 11.0 } else { 10.0 }, y - 6.0),
                    12.0,
                    icon_ink,
                    if light { 0.9 } else { 1.2 },
                );
            }
            toolbar.paint_glyph(
                cx.backend,
                ToolbarHit::Tool(tool),
                Rect::xywh(x + 27.0, y - 8.0, 16.0, 16.0),
                icon_ink,
            );
            if let Some((label, Some(shortcut))) = toolbar.label(ToolbarHit::Tool(tool)) {
                let label = super::super::ai_chat_panel_footer::fit_footer_label(
                    cx.backend,
                    label,
                    12.0,
                    (shortcut_x - label_x).max(0.0),
                );
                super::super::ai_chat_panel_controls::draw_label(
                    &mut cx,
                    &label,
                    12.0,
                    label_ink,
                    x + label_x,
                    y + 4.0,
                );
                super::super::ai_chat_panel_controls::draw_label(
                    &mut cx,
                    shortcut,
                    shortcut_size,
                    shortcut_ink,
                    x + shortcut_x,
                    y + 3.5,
                );
            }
        }
        cx.backend.restore();
    });
}

pub(super) fn label(state: &EditorState) -> &'static str {
    translate(&state.editor_ui, "editorRail.moveTools")
}
