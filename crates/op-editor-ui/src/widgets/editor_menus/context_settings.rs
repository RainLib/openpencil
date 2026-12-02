//! The shared canvas preferences disclosure for Layers and empty canvas.

use super::layer_submenu_geometry::LayerSubmenuGeometry;
use super::{Effect, LayerContextAction, LayerContextMenu};
use crate::widgets::{
    agent_settings_switch::paint_settings_switch, ai_chat_panel_controls::draw_label,
    ai_chat_panel_footer::fit_footer_label, PaintCx,
};
use crate::{Point2D, Rect, RenderBackend};
use op_editor_core::agent_settings::CanvasPreference;
use op_editor_core::editor_ui_state::editor_menus::{LayerSubmenuPointer as Pointer, MenuKind};
use op_editor_core::EditorState;

pub(super) const LABEL: &str = "settings.title";
pub(super) const COUNT: usize = 4;
const SEPARATOR: f32 = 9.0;
const PREFERENCES: [CanvasPreference; 3] = [
    CanvasPreference::PixelGrid,
    CanvasPreference::SnapPixelGrid,
    CanvasPreference::SnapObjects,
];

pub(super) fn label(index: usize) -> &'static str {
    PREFERENCES
        .get(index)
        .map_or("layerMenu.openSettings", |p| p.label_key())
}

pub(super) fn checked(state: &EditorState, index: usize) -> Option<bool> {
    PREFERENCES
        .get(index)
        .map(|p| p.enabled(&state.editor_ui.agent_settings))
}

pub(super) fn resolve(
    state: &EditorState,
    parent: &LayerContextMenu,
    size: (f32, f32),
    now: u64,
) -> Option<LayerSubmenuGeometry> {
    let ui = &state.editor_ui;
    let settings = &ui.editor_menus.context_settings;
    settings.shown().then_some(())?;
    LayerSubmenuGeometry::styled(
        parent.rect(),
        parent.row_rect(parent.opener(LayerContextAction::Settings)?),
        size,
        settings.amount(now, ui.reduced_motion),
        COUNT,
        160.40625,
        SEPARATOR,
    )
}

pub(super) fn open(state: &mut EditorState, row: usize, keyboard: bool, now: u64) {
    let ui = &mut state.editor_ui;
    let menus = &mut ui.editor_menus;
    menus.copy_as.close(now, ui.reduced_motion);
    menus.layer_tools.close(now, ui.reduced_motion);
    menus.row_focus = Some(row);
    menus
        .context_settings
        .open(now, ui.reduced_motion, keyboard.then_some(0));
}

pub(super) fn activate(state: &mut EditorState, index: usize) -> Effect {
    let ui = &mut state.editor_ui;
    if !ui.editor_menus.context_settings.open || ui.editor_menus.closing(MenuKind::Layer) {
        return Effect::Handled;
    }
    if let Some(preference) = PREFERENCES.get(index) {
        preference.toggle(&mut ui.agent_settings);
        ui.editor_menus.context_settings.item_focused = Some(index);
        Effect::Handled
    } else if index == COUNT - 1 {
        Effect::OpenCanvasSettings
    } else {
        Effect::Handled
    }
}

pub(super) fn paint(
    child: LayerSubmenuGeometry,
    backend: &mut dyn RenderBackend,
    state: &EditorState,
) {
    let ui = &state.editor_ui;
    let theme =
        super::super::editor_menu_popup::palette(super::super::editor_state_ext::theme_for(ui));
    let rect = child.frame.rect;
    child.frame.paint(backend, |backend| {
        backend.fill_round_rect(rect, 8.0, theme.popover);
        backend.stroke_round_rect(rect, 8.0, theme.border, 1.0);
        let line_y = child.row(COUNT - 1).origin.y - SEPARATOR / 2.0;
        backend.stroke_line(
            Point2D::new(rect.origin.x, line_y),
            Point2D::new(rect.origin.x + rect.size.x, line_y),
            theme.border,
            1.0,
        );
        for index in 0..COUNT {
            let slot = child.row(index);
            let ink = if ui.editor_menus.context_settings.item_focused == Some(index) {
                backend.fill_round_rect(slot, 6.0, theme.primary);
                theme.primary_foreground
            } else {
                theme.foreground
            };
            let switch = checked(state, index);
            let name = op_i18n::translate(ui.effective_locale(), label(index));
            let label_room = slot.size.x - if switch.is_some() { 48.0 } else { 16.0 };
            let label = fit_footer_label(backend, name, 12.0, label_room);
            let mut cx = PaintCx { backend };
            draw_label(
                &mut cx,
                &label,
                12.0,
                ink,
                slot.origin.x + 8.0,
                slot.origin.y + 18.0,
            );
            if let Some(on) = switch {
                paint_settings_switch(
                    &mut cx,
                    &theme,
                    Rect::xywh(
                        slot.origin.x + slot.size.x - 32.0,
                        slot.origin.y + 7.0,
                        24.0,
                        14.0,
                    ),
                    on,
                );
            }
        }
    });
}

pub(super) fn hover(
    state: &mut EditorState,
    parent: &LayerContextMenu,
    point: Point2D,
    size: (f32, f32),
    now: u64,
) -> (bool, bool) {
    if state.editor_ui.editor_menus.closing(MenuKind::Layer) {
        return (false, false);
    }
    let child = resolve(state, parent, size, now);
    let opener = parent.opener(LayerContextAction::Settings);
    let pointer = if let Some(child) = child.filter(|c| c.bounds().contains(point)) {
        child.item_at(point).map_or(Pointer::Child, Pointer::Item)
    } else if child.is_some_and(|child| child.cross.contains(point)) {
        Pointer::Crossing
    } else if opener.is_some() && parent.hovered_row_at(point) == opener {
        Pointer::Opener
    } else {
        Pointer::Outside
    };
    let ui = &mut state.editor_ui;
    let menus = &mut ui.editor_menus;
    let mut changed = menus.context_settings.pointer(pointer, now);
    if pointer == Pointer::Opener {
        changed |= menus.copy_as.close(now, ui.reduced_motion);
        changed |= menus.layer_tools.close(now, ui.reduced_motion);
        if menus.row_focus != opener {
            menus.row_focus = opener;
            changed = true;
        }
    }
    (pointer != Pointer::Outside, changed)
}

pub(super) fn press(
    state: &mut EditorState,
    parent: &LayerContextMenu,
    point: Point2D,
    size: (f32, f32),
    now: u64,
) -> Option<Effect> {
    if let Some(child) =
        resolve(state, parent, size, now).filter(|child| child.bounds().contains(point))
    {
        return Some(
            child
                .item_at(point)
                .map_or(Effect::Handled, |index| activate(state, index)),
        );
    }
    if parent.hit_test(point) == Some(LayerContextAction::Settings) {
        open(
            state,
            parent.opener(LayerContextAction::Settings)?,
            false,
            now,
        );
        return Some(Effect::Handled);
    }
    None
}

pub(super) fn keyboard(state: &mut EditorState, key: &str, shift: bool, now: u64) -> Effect {
    let ui = &mut state.editor_ui;
    let settings = &mut ui.editor_menus.context_settings;
    let focus = settings.item_focused;
    let next = match key {
        "ArrowLeft" => {
            settings.close(now, ui.reduced_motion);
            return Effect::Handled;
        }
        "Enter" | " " if focus.is_some() => return activate(state, focus.unwrap()),
        "ArrowRight" | "Enter" | " " | "Home" => 0,
        "End" => COUNT - 1,
        "ArrowUp" | "Tab" if key == "ArrowUp" || shift => {
            focus.map_or(COUNT - 1, |i| (i + COUNT - 1) % COUNT)
        }
        "ArrowDown" | "Tab" => focus.map_or(0, |i| (i + 1) % COUNT),
        _ => return Effect::Handled,
    };
    settings.item_focused = Some(next);
    Effect::Handled
}
