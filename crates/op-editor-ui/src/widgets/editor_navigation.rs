//! Searchable editor actions, layer finding and zoom navigation. This is
//! shared chrome; hosts own platform clipboard/IME and command execution.

mod accessibility;
mod layout;
mod paint;
mod rows;
#[cfg(test)]
mod tests;
mod zoom_accessibility;

pub(crate) use accessibility::{action_for_node, extend_accessibility, trigger_view};
pub use accessibility::{EDITOR_NAV_INPUT_ID, EDITOR_NAV_PANEL_ID};
use layout::{Motion, Surface};
pub use paint::paint;
use rows::{rows, Row};
pub(crate) use zoom_accessibility::extend_zoom_menu;
pub use zoom_accessibility::{is_zoom_menu_id, ZOOM_MENU_ID, ZOOM_TRIGGER_ID};

use crate::{layout_scene::LayoutScene, widgets::host_canvas_geometry as geometry, Point2D, Rect};
use op_editor_core::toolbar_state::EditorNavigationView as View;
use op_editor_core::{EditorState, NodeId, Tool, ToolbarAction};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Toolbar(ToolbarAction),
    Tool(Tool),
    Dashboard,
    Duplicate,
    Delete,
    MotionTimeline,
    PresentBrowser,
    PreviewBrowserInline,
    OpenBrowserSidebar,
    EditBrowser(op_editor_core::browser_layer::BrowserField),
    ZoomPercent(u16),
    ZoomStep(bool),
    ZoomFit,
    ZoomSelection,
    SelectLayer(NodeId),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Ignored,
    /// A browser text/clipboard event will follow this keydown.
    DeferText,
    Handled,
    Run(Action),
}

/// Navigation is a professional-editor surface, never over the Studio
/// workspace, Settings, touch chrome or the presentation.
pub fn available(state: &EditorState) -> bool {
    let ui = &state.editor_ui;
    ui.professional_canvas_visible()
        && !ui.agent_settings_open
        && !ui.prompt_center.open
        && !ui.export_dialog_open
        && !ui.figma_import_open
        && !ui.login_modal_open
        && !ui.save_name_dialog.open
        && !ui.missing_fonts_modal_open
}

pub fn owns_text(state: &EditorState) -> bool {
    search_available(state)
        && (op_editor_core::browser_layer::draft(state).is_some_and(|draft| {
            draft.field != op_editor_core::browser_layer::BrowserField::Device
        }) || matches!(
            state.editor_ui.editor_navigation.view,
            Some(View::Layers | View::Commands)
        ))
}

pub(crate) fn search_available(state: &EditorState) -> bool {
    available(state)
        && !state.editor_ui.home.dashboard.interactive()
        && !state.editor_ui.scene_template_center.open
        && !super::ai_chat_run_settings::visible(state)
}

pub fn toggle(state: &mut EditorState, view: View, now: u64) {
    if !search_available(state) {
        return;
    }
    if state.editor_ui.editor_navigation.view == Some(view) {
        dismiss(state, now);
        return;
    }
    if view == View::Layers {
        // Find owns a transient highlight, not a selection snapshot. A
        // result only becomes a selection when it is applied.
        state.clear_selection();
    }
    let ui = &mut state.editor_ui;
    op_editor_core::host_press_transitions::close_shape_picker(ui);
    ui.file_menu_open = false;
    ui.file_menu_return_focus = false;
    ui.import_menu_open = false;
    ui.layer_context_menu = None;
    ui.editor_menus.returned_focus = None;
    if view != View::Zoom {
        ui.editor_chrome_motion.keyboard_focus = None;
    }
    ui.editor_navigation.toggle(view);
    ui.editor_navigation.input.touch(now);
}

pub fn dismiss(state: &mut EditorState, now: u64) {
    let ui = &mut state.editor_ui;
    ui.editor_navigation.dismiss(now, ui.reduced_motion);
}

pub fn next_frame(state: &EditorState, now: u64) -> Option<u64> {
    let ui = &state.editor_ui;
    let nav = &ui.editor_navigation;
    nav.palette_deadline(now, ui.reduced_motion)
        .or_else(|| nav.zoom_menu.deadline(now, ui.reduced_motion))
}

fn visual_view(state: &EditorState, now: u64) -> Option<View> {
    if !search_available(state) {
        return None;
    }
    let ui = &state.editor_ui;
    ui.editor_navigation.view.or_else(|| {
        ui.editor_navigation
            .palette_opacity(now, ui.reduced_motion)
            .map(|_| View::Commands)
            .or_else(|| {
                ui.editor_navigation
                    .zoom_menu
                    .sample(now, ui.reduced_motion)
                    .map(|_| View::Zoom)
            })
    })
}

pub fn text(state: &mut EditorState, value: &str, now: u64) -> bool {
    if let Some(draft) = state.browser_draft_mut() {
        draft.insert(value, now);
        return true;
    }
    if !owns_text(state) {
        return false;
    }
    let nav = &mut state.editor_ui.editor_navigation;
    let (start, end) = nav.input.selection().ordered();
    let existing = if nav.input.is_select_all() {
        0
    } else {
        nav.input.text().chars().count() - nav.input.text()[start..end].chars().count()
    };
    let input: String = value
        .chars()
        .filter(|c| !c.is_control())
        .take(256_usize.saturating_sub(existing))
        .collect();
    if !input.is_empty() {
        nav.input.insert_str(&input, now);
        nav.reset_results();
    }
    true
}

fn run(state: &mut EditorState, row: Option<&Row>, now: u64) -> Outcome {
    if let Some(row) = row.filter(|row| row.enabled()) {
        let action = row.action.clone();
        if state.editor_ui.editor_navigation.view == Some(View::Zoom) {
            dismiss(state, now);
        } else {
            state.editor_ui.editor_navigation.close();
        }
        Outcome::Run(action)
    } else {
        Outcome::Handled
    }
}

fn input_surface(state: &EditorState, w: f32, h: f32, now: u64) -> Option<(Surface, Motion)> {
    let view = state.editor_ui.editor_navigation.view?;
    if !search_available(state) {
        return None;
    }
    Some((
        Surface::new(state, view, w, h)?,
        Motion::for_view(state, view, now)?,
    ))
}

pub fn action_at(state: &EditorState, point: Point2D, w: f32, h: f32, now: u64) -> Option<Action> {
    let (surface, motion) = input_surface(state, w, h, now)?;
    let index = surface.hovered_index(surface.unscale(point, motion))?;
    let row = &surface.rows[index];
    row.enabled().then(|| row.action.clone())
}

pub fn press(state: &mut EditorState, point: Point2D, w: f32, h: f32, now: u64) -> Outcome {
    if search_available(state) && super::browser_layer_ui::prompt_press(state, point, w, h) {
        return Outcome::Handled;
    }
    let Some((surface, motion)) = input_surface(state, w, h, now) else {
        if search_available(state) && !state.editor_ui.file_menu_open {
            if let Some(action) = super::browser_layer_ui::inspector_press(state, point, w, h) {
                return Outcome::Run(action);
            }
        }
        return Outcome::Ignored;
    };
    let point = surface.unscale(point, motion);
    if !surface.card.contains(point)
        || (surface.view == View::Layers && surface.close_rect().contains(point))
    {
        dismiss(state, now);
        return Outcome::Handled;
    }
    let row = surface
        .hovered_index(point)
        .and_then(|i| surface.rows.get(i));
    run(state, row, now)
}

pub fn hover(state: &mut EditorState, point: Point2D, w: f32, h: f32, now: u64) -> Option<bool> {
    let (surface, motion) = input_surface(state, w, h, now)?;
    let active = surface
        .hovered_index(surface.unscale(point, motion))
        .filter(|&index| surface.rows[index].enabled());
    let nav = &mut state.editor_ui.editor_navigation;
    if surface.view == View::Zoom && active.is_none() {
        return Some(std::mem::replace(&mut nav.active, usize::MAX) != usize::MAX);
    }
    let changed = active.is_some_and(|active| active != nav.active);
    if let Some(active) = active {
        nav.active = active;
    }
    Some(changed)
}

pub fn scroll(
    state: &mut EditorState,
    point: Point2D,
    delta: f32,
    w: f32,
    h: f32,
    now: u64,
) -> Option<bool> {
    let (surface, motion) = input_surface(state, w, h, now)?;
    if !surface.body.contains(surface.unscale(point, motion)) || !delta.is_finite() || delta == 0.0
    {
        return Some(false);
    }
    let nav = &mut state.editor_ui.editor_navigation;
    if surface.view == View::Commands {
        let next = (surface.offset - delta).clamp(0.0, surface.max_offset);
        nav.palette_scroll = next;
        return Some(next != surface.offset);
    }
    let limit = surface.rows.len().saturating_sub(surface.capacity);
    let forward = delta < 0.0;
    let next = if forward {
        surface.first.saturating_add(1).min(limit)
    } else {
        surface.first.saturating_sub(1)
    };
    nav.first = next;
    Some(next != surface.first)
}

pub fn key(
    state: &mut EditorState,
    key: &str,
    value: Option<&str>,
    modifiers: (bool, bool, bool),
    dom_text: bool,
    (w, h): (f32, f32),
    now: u64,
) -> Outcome {
    if search_available(state) {
        if let Some(outcome) =
            super::browser_layer_ui::prompt_key(state, key, value, modifiers, dom_text, now)
        {
            return outcome;
        }
    }
    let Some(view) = state
        .editor_ui
        .editor_navigation
        .view
        .filter(|_| search_available(state))
    else {
        return Outcome::Ignored;
    };
    let (modified, shift, alt) = modifiers;
    if key == "Escape" {
        dismiss(state, now);
        return Outcome::Handled;
    }
    if view == View::Zoom && Surface::new(state, view, w, h).is_none() {
        // A resize can remove the status pill entirely. Do not steal keys
        // for a menu without a painted anchor.
        state.editor_ui.editor_navigation.close();
        return Outcome::Ignored;
    }
    if modified && !shift && !alt && view != View::Zoom {
        let next = match key {
            "p" | "P" => Some(View::Commands),
            "f" | "F" => Some(View::Layers),
            _ => None,
        };
        if let Some(next) = next {
            toggle(state, next, now);
            return Outcome::Handled;
        }
    }
    if !modified
        && !alt
        && (matches!(key, "ArrowUp" | "ArrowDown" | "Enter") || (view == View::Zoom && key == " "))
    {
        let rows = rows(state, view);
        if matches!(key, "Enter" | " ") {
            let active = state.editor_ui.editor_navigation.active;
            return run(state, rows.get(active), now);
        }
        if !rows.is_empty() {
            let active = state.editor_ui.editor_navigation.active;
            let mut next = if active < rows.len() {
                active
            } else if key == "ArrowDown" {
                rows.len() - 1
            } else {
                0
            };
            for _ in 0..rows.len() {
                next = if key == "ArrowDown" {
                    (next + 1) % rows.len()
                } else {
                    (next + rows.len() - 1) % rows.len()
                };
                if rows[next].enabled() {
                    let surface = Surface::new(state, view, w, h);
                    let nav = &mut state.editor_ui.editor_navigation;
                    nav.active = next;
                    if let Some(surface) = surface {
                        if view == View::Commands {
                            nav.palette_scroll = surface.keep_visible(next);
                        } else {
                            nav.first = nav
                                .first
                                .min(next)
                                .max((next + 1).saturating_sub(surface.capacity));
                        }
                    }
                    break;
                }
            }
        }
        return Outcome::Handled;
    }
    if view == View::Zoom {
        return Outcome::Handled;
    }
    let nav = &mut state.editor_ui.editor_navigation;
    let old = nav.input.text().to_owned();
    match key {
        "Backspace" if !modified => nav.input.backspace(now),
        "Delete" if !modified => nav.input.delete_forward(now),
        "ArrowLeft" if modified => nav.input.move_home(shift, now),
        "ArrowRight" if modified => nav.input.move_end(shift, now),
        "ArrowLeft" => nav.input.move_left(shift, now),
        "ArrowRight" => nav.input.move_right(shift, now),
        "Home" => nav.input.move_home(shift, now),
        "End" => nav.input.move_end(shift, now),
        "a" | "A" if modified => nav.input.select_all(),
        "v" | "V" if modified => return Outcome::DeferText,
        _ if !modified && value.is_some_and(|value| value.chars().all(|c| !c.is_control())) => {
            if dom_text {
                return Outcome::DeferText;
            }
            text(state, value.unwrap_or_default(), now);
            return Outcome::Handled;
        }
        _ => return Outcome::Handled,
    }
    if nav.input.text() != old {
        nav.reset_results();
    }
    Outcome::Handled
}

pub fn zoom_shortcut(
    key: &str,
    code: &str,
    modified: bool,
    shift: bool,
    alt: bool,
) -> Option<Action> {
    if !alt && modified && !shift && key == "0" {
        Some(Action::ZoomPercent(100))
    } else if !alt && modified && matches!(key, "+" | "=") {
        Some(Action::ZoomStep(true))
    } else if !alt && modified && !shift && matches!(key, "-" | "−") {
        Some(Action::ZoomStep(false))
    } else if !alt && !modified && shift {
        // Shift changes the logical key on layouts where the number
        // row emits punctuation. The browser also supplies physical code.
        match (key, code) {
            ("!" | "1", _) | (_, "Digit1") => Some(Action::ZoomFit),
            ("@" | "2", _) | (_, "Digit2") => Some(Action::ZoomSelection),
            _ => None,
        }
    } else {
        None
    }
}

pub fn zoom_percent(state: &mut EditorState, percent: u16, w: f32, h: f32) {
    let cursor = super::editor_camera::centre(state, w, h);
    let range = state.canvas_zoom_range();
    state.editor_ui.slide_camera = None;
    state
        .viewport
        .zoom_to_at(cursor, f32::from(percent) / 100.0, range);
}

pub(super) fn zoom_fit(state: &mut EditorState, scene: &LayoutScene, w: f32, h: f32) {
    if let Some(content) = scene.content_bounds() {
        if !super::editor_camera::fit(state, content, w, h) {
            super::host_overlay_geometry::zoom_to_fit(state, scene, w, h);
        }
    }
}

pub fn zoom_selection(state: &mut EditorState, scene: &LayoutScene, w: f32, h: f32) {
    let Some(page) = scene.active_page() else {
        return;
    };
    let bounds = state
        .selection
        .set
        .iter()
        .filter_map(|id| page.find(id.as_str()))
        .map(|node| node.aggregate_bounds())
        .reduce(|a, b| {
            let origin = a.origin.min(b.origin);
            let end = (a.origin + a.size).max(b.origin + b.size);
            Rect {
                origin,
                size: end - origin,
            }
        });
    if let Some(bounds) = bounds {
        if super::editor_camera::fit(state, bounds, w, h) {
            return;
        }
        let fit = super::missing_fonts_notice::fit_canvas_rect(state, w, h);
        state.viewport.fit_to(bounds, fit.size.x, fit.size.y, 64.0);
        let (x, y) = geometry::canvas_origin(state);
        state.viewport.pan(fit.origin.x - x, fit.origin.y - y);
    }
}

fn layer_screen_rect(state: &EditorState, scene: &LayoutScene, id: &NodeId) -> Option<Rect> {
    let bounds = scene.active_page()?.find(id.as_str())?.aggregate_bounds();
    let v = state.viewport;
    let (x, y) = geometry::canvas_origin(state);
    Some(Rect::xywh(
        x + v.pan_x + bounds.origin.x * v.zoom,
        y + v.pan_y + bounds.origin.y * v.zoom,
        bounds.size.x * v.zoom,
        bounds.size.y * v.zoom,
    ))
}

pub fn select_result(state: &mut EditorState, scene: &LayoutScene, id: NodeId, w: f32, h: f32) {
    if scene
        .active_page()
        .and_then(|page| page.find(id.as_str()))
        .is_none()
    {
        return;
    }
    state.set_single_selection(id.clone());
    let canvas = geometry::usable_canvas_rect(state, w, h);
    let offscreen = layer_screen_rect(state, scene, &id).is_some_and(|rect| {
        !canvas.contains(rect.origin) || !canvas.contains(rect.origin + rect.size)
    });
    if offscreen {
        super::host_overlay_geometry::zoom_to_fit_node(state, scene, id.as_str(), w, h);
    }
}

pub fn ime_anchor(state: &EditorState, w: f32, h: f32, now: u64) -> Option<Rect> {
    if let Some(rect) = super::browser_layer_ui::ime_anchor(state, w, h) {
        return Some(Rect::xywh(rect.origin.x, rect.origin.y, 1.5, rect.size.y));
    }
    let (surface, motion) = input_surface(state, w, h, now)?;
    let rect = surface.scale_rect(surface.input_rect(), motion.scale);
    owns_text(state).then(|| Rect::xywh(rect.origin.x, rect.origin.y, 1.5, rect.size.y))
}
