//! The Layers-only disclosure for existing OpenPencil layer operations.

use super::super::layer_context_menu::{
    layer_tool_label, LayerContextAction as A, LayerContextMenu,
};
use super::layer_submenu_geometry::LayerSubmenuGeometry;
use super::Effect;
use crate::widgets::PaintCx;
use crate::widgets::{ai_chat_panel_controls::draw_label, ai_chat_panel_footer::fit_footer_label};
use crate::{Point2D, RenderBackend};
use op_editor_core::editor_ui_state::editor_menus::{LayerSubmenuPointer as Pointer, MenuKind};
use op_editor_core::{EditorState, LayerContextTarget};

pub(super) const ACTIONS: [A; 4] = [
    A::RenameLayer,
    A::Duplicate,
    A::ToggleLock,
    A::ToggleVisibility,
];
pub(super) const LABEL: &str = "layerMenu.tools";

pub(super) fn resolve(
    state: &EditorState,
    parent: &LayerContextMenu,
    size: (f32, f32),
    now: u64,
) -> Option<LayerSubmenuGeometry> {
    let ui = &state.editor_ui;
    let tools = &ui.editor_menus.layer_tools;
    tools.shown().then_some(())?;
    LayerSubmenuGeometry::new(
        parent.rect(),
        parent.row_rect(parent.opener(A::LayerTools)?),
        size,
        tools.amount(now, ui.reduced_motion),
        ACTIONS.len(),
    )
}

pub(super) fn open(state: &mut EditorState, row: usize, keyboard: bool, now: u64) {
    let ui = &mut state.editor_ui;
    ui.editor_menus.copy_as.close(now, ui.reduced_motion);
    ui.editor_menus
        .context_settings
        .close(now, ui.reduced_motion);
    ui.editor_menus.row_focus = Some(row);
    ui.editor_menus
        .layer_tools
        .open(now, ui.reduced_motion, keyboard.then_some(0));
}

pub(super) fn effect(state: &EditorState, index: usize) -> Option<Effect> {
    let id = state.editor_ui.editor_menus.layer_row.as_ref()?;
    (state.is_selected(id) && op_editor_core::walkers::contains_node(state.active_children(), id))
        .then_some(())?;
    Some(Effect::Layer(
        *ACTIONS.get(index)?,
        LayerContextTarget::Layer(id.clone()),
    ))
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
        for (i, action) in ACTIONS.into_iter().enumerate() {
            let slot = child.row(i);
            let ink = if ui.editor_menus.layer_tools.item_focused == Some(i) {
                backend.fill_round_rect(slot, 6.0, theme.primary);
                theme.primary_foreground
            } else {
                theme.foreground
            };
            let name = layer_tool_label(action, ui.effective_locale());
            let label = fit_footer_label(backend, name, 12.0, slot.size.x - 16.0);
            draw_label(
                &mut PaintCx { backend },
                &label,
                12.0,
                ink,
                slot.origin.x + 8.0,
                slot.origin.y + 18.0,
            );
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
    let popup = resolve(state, parent, size, now);
    let opener = parent.opener(A::LayerTools);
    let pointer = if let Some(child) = popup.filter(|c| c.bounds().contains(point)) {
        child.item_at(point).map_or(Pointer::Child, Pointer::Item)
    } else if popup.is_some_and(|child| child.cross.contains(point)) {
        Pointer::Crossing
    } else if opener.is_some() && parent.hovered_row_at(point) == opener {
        Pointer::Opener
    } else {
        Pointer::Outside
    };
    let menus = &mut state.editor_ui.editor_menus;
    let mut changed = menus.layer_tools.pointer(pointer, now);
    if pointer == Pointer::Opener && menus.row_focus != opener {
        menus.row_focus = opener;
        changed = true;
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
    if let Some(child) = resolve(state, parent, size, now) {
        if child.bounds().contains(point) {
            let action = state
                .editor_ui
                .editor_menus
                .layer_tools
                .open
                .then(|| child.item_at(point).and_then(|i| effect(state, i)))
                .flatten();
            return Some(action.unwrap_or(Effect::Handled));
        }
    }
    if parent.hit_test(point) == Some(A::LayerTools) {
        open(state, parent.opener(A::LayerTools)?, false, now);
        return Some(Effect::Handled);
    }
    None
}

pub(super) fn keyboard(
    state: &mut EditorState,
    key: &str,
    shift: bool,
    now: u64,
) -> Option<Effect> {
    let ui = &mut state.editor_ui;
    let tools = &mut ui.editor_menus.layer_tools;
    if !tools.open {
        return None;
    }
    let focus = tools.item_focused;
    let count = ACTIONS.len();
    let next = match key {
        "ArrowLeft" => {
            tools.close(now, ui.reduced_motion);
            return Some(Effect::Handled);
        }
        "Enter" | " " if focus.is_some() => {
            return Some(effect(state, focus.unwrap()).unwrap_or(Effect::Handled))
        }
        "ArrowRight" | "Enter" | " " | "Home" => 0,
        "End" => count - 1,
        "ArrowUp" | "Tab" if key == "ArrowUp" || shift => {
            focus.map_or(count - 1, |i| (i + count - 1) % count)
        }
        "ArrowDown" | "Tab" => focus.map_or(0, |i| (i + 1) % count),
        _ => return Some(Effect::Handled),
    };
    tools.item_focused = Some(next);
    Some(Effect::Handled)
}
