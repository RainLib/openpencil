//! The professional rail menus. Keep their keyboard state and effects
//! here, leaving dashboard, Goodies, Run Settings and navigation routing alone.

use op_editor_core::editor_ui_state::editor_menus::{
    self as motion, CopyAsFormat, MenuFocus, MenuKind,
};
use op_editor_core::editor_ui_state::LayerContextTarget;
use op_editor_core::{EditorState, NodeId, Tool, ToolbarAction};

use super::host_overlay_geometry::shape_picker_frame;
use super::layer_context_menu::{LayerContextAction, LayerContextMenu};
use super::press_flow::{self, ShapePickerPress};
use super::toolbar::main_shape_tool;
use super::{PaintCx, ShapeChoice, ShapePicker, Widget};
use crate::{Point2D, Rect, RenderBackend};

mod accessibility;
mod context_settings;
mod layer_copy_as;
mod layer_copy_html;
mod layer_submenu_geometry;
mod layer_tools;
pub mod move_tools;
pub use accessibility::{
    action as accessibility_action, extend_accessibility, is_rail_menu_root,
    return_target_contains, LAYER_MENU_ID, MAIN_SHAPE_ID, MOVE_TOOLS_TRIGGER_ID,
    PRIMITIVES_MENU_ID, PRIMITIVES_TRIGGER_ID,
};
pub use layer_copy_as::{
    can_copy_layer_svg, copy_layer_text, finish_layer_png_copy, hover_layer_menu, paint_layer_menu,
    press_copy_as,
};
pub(super) use layer_copy_html::available as html_available;
pub(super) use layer_copy_html::selected_markup;

pub fn shape_open(state: &EditorState) -> bool {
    state.editor_ui.shape_picker.open
        && state.editor_ui.editor_menus.shape_shelf
        && !state.editor_ui.touch_chrome()
        && !state.read_only_canvas()
}

pub fn layer_open(state: &EditorState) -> bool {
    let ui = &state.editor_ui;
    ui.layer_context_menu
        .as_ref()
        .is_some_and(|menu| ui.editor_menus.owns_context(&menu.target))
}

pub fn escape(
    ui: &mut op_editor_core::editor_ui_state::EditorUiState,
    kind: MenuKind,
    now: u64,
) -> bool {
    if kind == MenuKind::Layer
        && ui
            .layer_context_menu
            .as_ref()
            .is_some_and(|menu| ui.editor_menus.owns_context(&menu.target))
        && (ui
            .editor_menus
            .context_settings
            .close(now, ui.reduced_motion)
            || ui.editor_menus.copy_as.close(now, ui.reduced_motion)
            || ui.editor_menus.layer_tools.close(now, ui.reduced_motion))
    {
        return true;
    }
    motion::dismiss(ui, kind, true, now)
        || match kind {
            MenuKind::MoveTools => false,
            MenuKind::Primitives => ui.escape_shape_picker(),
            MenuKind::Layer => ui.escape_layer_context_menu(),
        }
}

pub fn outside_layer_press(ui: &mut op_editor_core::editor_ui_state::EditorUiState, now: u64) {
    if !motion::dismiss(ui, MenuKind::Layer, false, now) {
        ui.layer_context_menu = None;
    }
}

/// The host's platform effect dispatcher stays local. Routing and geometry
/// for the rail are shared so the two pointer ladders do not drift.
#[macro_export]
macro_rules! impl_rail_menu_pointer {
    ($host:ty) => {
        impl $host {
            pub(super) fn shape_picker_rect(&self, w: f32, h: f32) -> $crate::Rect {
                $crate::widgets::editor_menus::projected_shape_rect(
                    &self.editor_state,
                    w,
                    h,
                    self.now_ms,
                )
            }

            pub(super) fn dispatch_shape_picker_press(
                &mut self,
                x: f32,
                y: f32,
                w: f32,
                h: f32,
            ) -> bool {
                if !self.editor_state.editor_ui.shape_picker.open {
                    return false;
                }
                self.refresh_layout_scene();
                let action = $crate::widgets::editor_menus::press_shape(
                    &mut self.editor_state,
                    w,
                    h,
                    self.now_ms,
                    $crate::Point2D::new(x, y),
                );
                self.finish_shape_picker_press(action)
            }

            pub(super) fn dispatch_move_tools_press(
                &mut self,
                x: f32,
                y: f32,
                w: f32,
                h: f32,
            ) -> bool {
                let was_open = $crate::widgets::editor_menus::move_tools::open(&self.editor_state);
                let effect = $crate::widgets::editor_menus::move_tools::press(
                    &mut self.editor_state,
                    $crate::Point2D::new(x, y),
                    (w, h),
                    self.now_ms,
                );
                if was_open {
                    self.mark_dirty();
                }
                effect.is_some_and(|effect| {
                    $crate::widgets::editor_navigation_host::NavigationHost::navigation_menu_effect(
                        self, effect,
                    )
                })
            }

            pub(super) fn hover_move_tools(&mut self, x: f32, y: f32) -> Option<bool> {
                let (owned, changed) = $crate::widgets::editor_menus::move_tools::hover(
                    &mut self.editor_state,
                    $crate::Point2D::new(x, y),
                    (self.last_viewport_w, self.last_viewport_h),
                    self.now_ms,
                );
                if changed {
                    self.mark_dirty();
                }
                owned.then_some(changed)
            }

            pub(super) fn dispatch_copy_as_press(
                &mut self,
                x: f32,
                y: f32,
                w: f32,
                h: f32,
            ) -> bool {
                let effect = $crate::widgets::editor_menus::press_copy_as(
                    &mut self.editor_state,
                    $crate::Point2D::new(x, y),
                    (w, h),
                    self.now_ms,
                );
                effect.is_some_and(|effect| {
                    $crate::widgets::editor_navigation_host::NavigationHost::navigation_menu_effect(
                        self, effect,
                    )
                })
            }

            pub(super) fn scroll_rail_menu(
                &mut self,
                point: $crate::Point2D,
                delta: f32,
                size: (f32, f32),
            ) -> Option<bool> {
                let changed = $crate::widgets::editor_menus::scroll(
                    &mut self.editor_state,
                    point,
                    delta,
                    size,
                    self.now_ms,
                )?;
                if changed {
                    self.mark_dirty();
                }
                Some(changed)
            }
        }
    };
}

pub fn higher_surface(state: &EditorState, now: u64) -> bool {
    let ui = &state.editor_ui;
    ui.preview.mode
        || ui.home.visible
        || ui.agent_settings_open
        || ui.save_name_dialog.open
        || ui.missing_fonts_modal_open
        || ui.file_menu_open
        || ui.figma_import_open
        || ui.export_dialog_open
        || ui.login_modal_open
        || ui.scene_template_center.open
        || super::dashboard::input_motion(state, now).is_some()
        || super::ai_chat_run_settings::visible(state)
        || ui.editor_navigation.view.is_some()
}

pub fn toggle_shape(state: &mut EditorState, now: u64) {
    if state.read_only_canvas() {
        return;
    } else if state.editor_ui.touch_chrome() {
        op_editor_core::host_press_transitions::toggle_shape_picker(&mut state.editor_ui);
    } else if !higher_surface(state, now) {
        let ui = &mut state.editor_ui;
        if ui.shape_picker.open {
            motion::dismiss(ui, MenuKind::Primitives, false, now);
        } else {
            // Run Settings can return the composer IME just before this
            // menu opens. Release that focus without changing the draft.
            state.chat.focused = false;
            ui.layer_context_menu = None;
            ui.editor_menus.reset_move_tools();
            motion::tick(ui, now);
            op_editor_core::host_press_transitions::toggle_shape_picker(ui);
            ui.editor_menus
                .begin(MenuKind::Primitives, now, ui.reduced_motion);
        }
    }
}

pub fn toggle_disclosure(state: &mut EditorState, hit: super::ToolbarHit, now: u64) {
    match hit {
        super::ToolbarHit::ToggleMoveTools => move_tools::toggle(state, now),
        super::ToolbarHit::ToggleShapePicker => toggle_shape(state, now),
        _ => (),
    }
}

pub fn escape_rail_disclosures(
    ui: &mut op_editor_core::editor_ui_state::EditorUiState,
    now: u64,
) -> bool {
    escape(ui, MenuKind::MoveTools, now) || escape(ui, MenuKind::Primitives, now)
}

pub fn paint_shape(backend: &mut dyn RenderBackend, state: &EditorState, w: f32, h: f32, now: u64) {
    let frame = shape_picker_frame(state, w, h, now);
    let picker = ShapePicker::for_editor_ui(&state.editor_ui);
    frame.paint(backend, |backend| {
        picker.paint(&mut PaintCx { backend }, frame.rect)
    });
}

pub fn projected_shape_rect(state: &EditorState, w: f32, h: f32, now: u64) -> Rect {
    let frame = shape_picker_frame(state, w, h, now);
    frame.project(frame.rect)
}

pub fn press_shape(
    state: &mut EditorState,
    w: f32,
    h: f32,
    now: u64,
    point: Point2D,
) -> ShapePickerPress {
    if state.editor_ui.editor_menus.closing(MenuKind::Primitives) {
        return ShapePickerPress::Swallow;
    }
    let frame = shape_picker_frame(state, w, h, now);
    press_flow::press_shape_picker(state, frame.rect, frame.inverse(point))
}

pub fn hover_shape(
    state: &EditorState,
    w: f32,
    h: f32,
    now: u64,
    point: Point2D,
) -> (bool, Option<usize>) {
    let frame = shape_picker_frame(state, w, h, now);
    use super::shape_picker::SelectHit;
    match ShapePicker::for_editor_ui(&state.editor_ui).hit_popup(frame.rect, frame.inverse(point)) {
        SelectHit::Row(i) if !state.editor_ui.editor_menus.closing(MenuKind::Primitives) => {
            (true, Some(i))
        }
        SelectHit::Outside => (false, None),
        _ => (true, None),
    }
}

pub fn scroll(
    state: &mut EditorState,
    point: Point2D,
    delta: f32,
    size: (f32, f32),
    now: u64,
) -> Option<bool> {
    if higher_surface(state, now) {
        return None;
    }
    if layer_open(state) {
        return Some(false);
    }
    if let Some(changed) =
        super::property_panel_inner_shadow::blend_picker::scroll(state, point, delta, size, now)
            .or_else(|| {
                super::property_panel_inner_shadow::scroll_shader(state, point, delta, size, now)
            })
    {
        return Some(changed);
    }
    if !shape_open(state) {
        return None;
    }
    let bounds = projected_shape_rect(state, size.0, size.1, now);
    let ui = &mut state.editor_ui;
    if !bounds.contains(point) || delta == 0.0 || ui.editor_menus.closing(MenuKind::Primitives) {
        return Some(false);
    }
    let max = ShapePicker::for_editor_ui(ui).max_scroll();
    let old = ui.editor_menus.shape_first;
    let first = old
        .saturating_add_signed(if delta < 0.0 { 1 } else { -1 })
        .min(max);
    if first != old {
        ui.editor_menus.shape_first = first;
        ui.editor_menus.row_focus = None;
        ui.shape_picker.hover = None;
    }
    Some(first != old)
}

#[derive(Debug, PartialEq)]
pub enum Effect {
    Handled,
    Shape(ShapeChoice),
    Tool(Tool),
    RailAction(ToolbarAction),
    Layer(LayerContextAction, LayerContextTarget),
    OpenCanvasSettings,
    CopyAsText(CopyAsFormat, NodeId),
    CopyAsPng(NodeId),
    Eye(NodeId),
    Select(NodeId),
}

fn activate_rail(state: &mut EditorState, focus: &MenuFocus, now: u64) -> Option<Effect> {
    Some(match *focus {
        MenuFocus::MoveTools => {
            move_tools::toggle(state, now);
            Effect::Handled
        }
        MenuFocus::Primitives => {
            toggle_shape(state, now);
            Effect::Handled
        }
        MenuFocus::MainShape => Effect::Tool(main_shape_tool(&state.editor_ui)),
        MenuFocus::RailTool(Tool::Select) => {
            Effect::Tool(state.editor_ui.editor_menus.selection_tool(state.tool))
        }
        MenuFocus::RailTool(tool) => Effect::Tool(tool),
        MenuFocus::RailAction(action) => Effect::RailAction(action),
        MenuFocus::LayerRow(_) | MenuFocus::Eye(_) | MenuFocus::Canvas => return None,
    })
}

pub fn keyboard(
    state: &mut EditorState,
    key: &str,
    modifiers: (bool, bool, bool),
    now: u64,
) -> Option<Effect> {
    if higher_surface(state, now) {
        return None;
    }
    let (modified, shift, alt) = modifiers;
    let kind = if layer_open(state) {
        Some(MenuKind::Layer)
    } else if shape_open(state) {
        Some(MenuKind::Primitives)
    } else if move_tools::open(state) {
        Some(MenuKind::MoveTools)
    } else {
        None
    };
    let Some(kind) = kind else {
        if state.active_text_input().is_some() || key == "Tab" {
            state.editor_ui.editor_menus.returned_focus = None;
            return None;
        }
        if !modified && !alt && matches!(key, "Enter" | " ") {
            let focus = state.editor_ui.editor_menus.returned_focus.clone()?;
            return match focus {
                MenuFocus::LayerRow(node) => {
                    if !state.is_selected(&node)
                        && op_editor_core::walkers::contains_node(state.active_children(), &node)
                    {
                        Some(Effect::Select(node))
                    } else {
                        Some(Effect::Handled)
                    }
                }
                MenuFocus::Eye(node) => Some(Effect::Eye(node)),
                _ => activate_rail(state, &focus, now),
            };
        }
        return None;
    };
    if key == "Escape" && !modified {
        escape(&mut state.editor_ui, kind, now);
        return Some(Effect::Handled);
    }
    let ui = &state.editor_ui;
    if modified || alt || ui.editor_menus.closing(kind) {
        return Some(Effect::Handled);
    }
    if kind == MenuKind::MoveTools {
        let menus = &state.editor_ui.editor_menus;
        let focused = menus.row_focus.filter(|&i| i < move_tools::TOOLS.len());
        let active = usize::from(menus.selection_tool(state.tool) == Tool::Scale);
        let row = match key {
            "ArrowDown" | "Tab" if !(key == "Tab" && shift) => focused.map_or(0, |i| 1 - i),
            "ArrowUp" | "Tab" => focused.map_or(1, |i| 1 - i),
            "Home" => 0,
            "End" => 1,
            "Enter" | " " => {
                return Some(move_tools::choose(
                    state,
                    move_tools::TOOLS[focused.unwrap_or(active)],
                    now,
                ))
            }
            key => {
                return Some(
                    Tool::selection_shortcut(key)
                        .map_or(Effect::Handled, |tool| move_tools::choose(state, tool, now)),
                )
            }
        };
        state.editor_ui.editor_menus.row_focus = Some(row);
        return Some(Effect::Handled);
    }
    if kind == MenuKind::Layer && ui.editor_menus.layer_tools.open {
        return layer_tools::keyboard(state, key, shift, now);
    }
    if kind == MenuKind::Layer && ui.editor_menus.context_settings.open {
        return Some(context_settings::keyboard(state, key, shift, now));
    }
    if kind == MenuKind::Layer && ui.editor_menus.copy_as.open {
        let formats = layer_copy_as::formats(state);
        let focused = ui
            .editor_menus
            .copy_as
            .item_focused
            .filter(|format| formats.contains(format));
        let child_key = match key {
            "ArrowLeft" => {
                let ui = &mut state.editor_ui;
                ui.editor_menus.copy_as.close(now, ui.reduced_motion);
                Some(Effect::Handled)
            }
            "Enter" | " " if focused.is_some() => Some(
                focused
                    .and_then(|format| layer_copy_as::effect(state, format))
                    .unwrap_or(Effect::Handled),
            ),
            "ArrowRight" | "Enter" | " " => {
                state.editor_ui.editor_menus.copy_as.item_focused = focused.or(Some(formats[0]));
                Some(Effect::Handled)
            }
            "ArrowDown" | "ArrowUp" | "Home" | "End" | "Tab" if focused.is_some() => {
                let index = formats.iter().position(|format| Some(*format) == focused)?;
                let last = formats.len() - 1;
                let next = match key {
                    "Home" => 0,
                    "End" => last,
                    "ArrowUp" | "Tab" if key == "ArrowUp" || shift => {
                        if index == 0 {
                            last
                        } else {
                            index - 1
                        }
                    }
                    _ => (index + 1) % formats.len(),
                };
                state.editor_ui.editor_menus.copy_as.item_focused = Some(formats[next]);
                Some(Effect::Handled)
            }
            "ArrowDown" | "ArrowUp" | "Home" | "End" | "Tab" => {
                let ui = &mut state.editor_ui;
                ui.editor_menus.copy_as.close(now, ui.reduced_motion);
                None
            }
            _ => Some(Effect::Handled),
        };
        if child_key.is_some() {
            return child_key;
        }
    }
    let ui = &state.editor_ui;
    if let Some(id) = ui
        .editor_menus
        .layer_row
        .as_ref()
        .filter(|_| kind == MenuKind::Layer && shift && key.eq_ignore_ascii_case("a"))
    {
        return Some(if super::layer_context_flow::can_add_flex(state, id) {
            Effect::Layer(
                LayerContextAction::AddFlexLayout,
                LayerContextTarget::Layer(id.clone()),
            )
        } else {
            Effect::Handled
        });
    }
    if kind == MenuKind::Layer && matches!(key, "ArrowRight" | "Enter" | " ") {
        if let Some(menu) = ui.layer_context_menu.clone() {
            let panel = LayerContextMenu::for_state(state, menu);
            for action in [
                LayerContextAction::CopyAs,
                LayerContextAction::LayerTools,
                LayerContextAction::Settings,
            ] {
                if let Some(index) = panel
                    .opener(action)
                    .filter(|i| ui.editor_menus.row_focus == Some(*i))
                {
                    if action == LayerContextAction::CopyAs {
                        layer_copy_as::open(state, index, true, now);
                    } else if action == LayerContextAction::LayerTools {
                        layer_tools::open(state, index, true, now);
                    } else {
                        context_settings::open(state, index, true, now);
                    }
                    return Some(Effect::Handled);
                }
            }
        }
    }
    let choices: Vec<(usize, Effect)> = match kind {
        MenuKind::MoveTools => unreachable!("Move Tools has two radio choices above"),
        MenuKind::Primitives => ShapePicker::for_editor_ui(ui)
            .rows()
            .enumerate()
            .map(|(index, (choice, _))| (index, Effect::Shape(choice)))
            .collect(),
        MenuKind::Layer => {
            let menu = ui.layer_context_menu.clone()?;
            LayerContextMenu::for_state(state, menu.clone())
                .rows()
                .enumerate()
                .filter(|(_, (_, _, enabled))| *enabled)
                .map(|(index, (action, _, _))| (index, Effect::Layer(action, menu.target.clone())))
                .collect()
        }
    };
    if choices.is_empty() {
        return Some(Effect::Handled);
    }
    let selected = ui
        .editor_menus
        .row_focus
        .and_then(|row| choices.iter().position(|(i, _)| *i == row));
    let last = choices.len() - 1;
    let initial = if kind == MenuKind::Primitives {
        ui.editor_menus.shape_first.min(last)
    } else {
        0
    };
    let index = match key {
        "ArrowDown" | "Tab" if !(key == "Tab" && shift) => {
            selected.map_or(initial, |i| (i + 1) % choices.len())
        }
        "ArrowUp" | "Tab" => selected.map_or(last, |i| if i == 0 { last } else { i - 1 }),
        "Home" => 0,
        "End" => last,
        "Enter" | " " => {
            return choices
                .into_iter()
                .nth(selected.unwrap_or(initial))
                .map(|(_, effect)| effect)
        }
        _ => return Some(Effect::Handled),
    };
    let row = choices[index].0;
    let menus = &mut state.editor_ui.editor_menus;
    if kind == MenuKind::Primitives {
        let visible = super::shape_picker::VISIBLE_ROWS;
        if row < menus.shape_first {
            menus.shape_first = row;
        } else if row >= menus.shape_first + visible {
            menus.shape_first = row + 1 - visible;
        }
    }
    menus.row_focus = Some(row);
    Some(Effect::Handled)
}
