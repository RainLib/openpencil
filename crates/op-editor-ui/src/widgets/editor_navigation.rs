//! Searchable editor actions, layer finding and zoom navigation. This is
//! shared chrome; hosts own platform clipboard/IME and command execution.

use crate::layout_scene::LayoutScene;
use crate::widgets::{
    editor_state_ext, host_canvas_geometry as geometry,
    icons::{draw_icon, Icon},
    PaintCx,
};
use crate::{Color, Point2D, Rect, RenderBackend, TextLayout};
use jian_ops_schema::node::{PenNode, TextContent};
use op_editor_core::pen_node_ext::PenNodeExt;
use op_editor_core::toolbar_state::EditorNavigationView as View;
use op_editor_core::{EditorState, NodeId, Tool, ToolbarAction};

const EDGE: f32 = 8.0;
const HEADER: f32 = 44.0;
const ROW: f32 = 30.0;
const MAX_RESULTS: usize = 256;
const FONT: f32 = 12.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Toolbar(ToolbarAction),
    Tool(Tool),
    MotionTimeline,
    ZoomPercent(u16),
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

#[derive(Clone)]
struct Row {
    action: Action,
    label: String,
    hint: &'static str,
    disabled_reason: Option<&'static str>,
    icon: Option<Icon>,
}

impl Row {
    fn enabled(&self) -> bool {
        self.disabled_reason.is_none()
    }
}

struct Surface {
    view: View,
    card: Rect,
    rows: Vec<Row>,
    first: usize,
    end: usize,
    row_y: f32,
}

impl Surface {
    fn new(state: &EditorState, w: f32, h: f32) -> Option<Self> {
        let nav = &state.editor_ui.editor_navigation;
        let view = nav.view.filter(|_| available(state))?;
        let rows = rows(state, view);
        let max_visible = visible_capacity(view, h);
        let first = nav.first.min(rows.len().saturating_sub(max_visible));
        let end = (first + max_visible).min(rows.len());
        let field = if view == View::Zoom { 0.0 } else { HEADER };
        let body_h = if rows.is_empty() {
            60.0
        } else {
            (end - first) as f32 * ROW + EDGE * 2.0
        };
        let height = (field + body_h).min((h - EDGE * 2.0).max(0.0));
        let width = match view {
            View::Commands => 520.0_f32,
            View::Layers => 280.0,
            View::Zoom => 192.0,
        }
        .min((w - EDGE * 2.0).max(0.0));
        let (x, y) = match view {
            View::Commands => (
                (w - width) / 2.0,
                (h * 0.18).min(h - height - EDGE).max(EDGE),
            ),
            View::Layers => (
                w - width - EDGE,
                geometry::EDITOR_PANEL_TOP.min((h - height - EDGE).max(EDGE)),
            ),
            View::Zoom => {
                let status = geometry::status_bar_rect(state, w, h)?;
                (
                    status.origin.x + status.size.x - width,
                    status.origin.y - height - EDGE,
                )
            }
        };
        let card = Rect::xywh(
            x.clamp(EDGE, (w - width - EDGE).max(EDGE)),
            y.max(EDGE),
            width,
            height,
        );
        Some(Self {
            view,
            card,
            rows,
            first,
            end,
            row_y: card.origin.y + field + EDGE,
        })
    }

    fn row_rect(&self, index: usize) -> Rect {
        Rect::xywh(
            self.card.origin.x + EDGE,
            self.row_y + (index - self.first) as f32 * ROW,
            (self.card.size.x - EDGE * 2.0).max(0.0),
            ROW,
        )
    }

    fn hovered_index(&self, point: Point2D) -> Option<usize> {
        if !self.card.contains(point) || point.y < self.row_y {
            return None;
        }
        let index = self.first + ((point.y - self.row_y) / ROW) as usize;
        (index < self.end && self.row_rect(index).contains(point)).then_some(index)
    }

    fn close_rect(&self) -> Rect {
        Rect::xywh(
            self.card.origin.x + self.card.size.x - 38.0,
            self.card.origin.y + 8.0,
            28.0,
            28.0,
        )
    }

    fn input_rect(&self) -> Rect {
        Rect::xywh(
            self.card.origin.x + 36.0,
            self.card.origin.y + 5.0,
            (self.card.size.x - 80.0).max(0.0),
            HEADER - 10.0,
        )
    }
}

/// Navigation is a professional-editor surface, never over the Studio
/// workspace, Settings, touch chrome or the presentation.
pub fn available(state: &EditorState) -> bool {
    let ui = &state.editor_ui;
    !ui.touch_chrome()
        && !ui.home.visible
        && !ui.workspace.visible
        && !ui.works_reader_visible()
        && !ui.preview.mode
        && !ui.agent_settings_open
        && !ui.prompt_center.open
        && !ui.export_dialog_open
        && !ui.figma_import_open
        && !ui.login_modal_open
        && !ui.save_name_dialog.open
        && !ui.missing_fonts_modal_open
}

pub fn owns_text(state: &EditorState) -> bool {
    available(state)
        && matches!(
            state.editor_ui.editor_navigation.view,
            Some(View::Layers | View::Commands)
        )
}

pub fn toggle(state: &mut EditorState, view: View, now: u64) {
    let ui = &mut state.editor_ui;
    op_editor_core::host_press_transitions::close_shape_picker(ui);
    ui.file_menu_open = false;
    ui.import_menu_open = false;
    ui.layer_context_menu = None;
    ui.editor_navigation.toggle(view);
    ui.editor_navigation.input.touch(now);
}

pub fn text(state: &mut EditorState, value: &str, now: u64) -> bool {
    if !owns_text(state) {
        return false;
    }
    let input: String = value
        .chars()
        .filter(|c| !c.is_control())
        .take(256)
        .collect();
    let nav = &mut state.editor_ui.editor_navigation;
    if !input.is_empty() && nav.input.text().chars().count() < 256 {
        nav.input.insert_str(&input, now);
        nav.reset_results();
    }
    true
}

fn visible_capacity(view: View, height: f32) -> usize {
    let reserved = match view {
        View::Commands => HEADER + 48.0,
        View::Layers => HEADER + super::TOP_BAR_HEIGHT + 28.0,
        View::Zoom => 64.0,
    };
    (((height - reserved).max(ROW) / ROW) as usize).min(match view {
        View::Commands => 10,
        View::Layers => 12,
        View::Zoom => 5,
    })
}

fn t(state: &EditorState, key: &'static str) -> &'static str {
    editor_state_ext::translate(&state.editor_ui, key)
}

fn command_rows(state: &EditorState, view: View) -> Vec<Row> {
    use Action::*;
    use ToolbarAction::*;
    let no_selection = state
        .selection
        .is_empty()
        .then(|| t(state, "editorRail.nothingSelected"));
    let no_history = t(state, "editorRail.noHistory");
    let live = state.editor_ui.collab.phase == op_editor_core::CollabConnectionPhase::Active;
    let history_reason = |available: bool| {
        if live {
            Some(t(state, "editorRail.liveHistory"))
        } else if !available {
            Some(no_history)
        } else {
            None
        }
    };
    let row = |action, key, hint, disabled_reason| Row {
        action,
        label: t(state, key).to_string(),
        hint,
        disabled_reason,
        icon: None,
    };
    let mut rows = if view == View::Commands {
        vec![
            row(Toolbar(FindLayers), "editorRail.findLayers", "Mod+F", None),
            row(Toolbar(ToggleSidebar), "editorRail.sidebar", "", None),
            row(
                Toolbar(Undo),
                "toolbar.undo",
                "Mod+Z",
                history_reason(state.history.can_undo()),
            ),
            row(
                Toolbar(Redo),
                "toolbar.redo",
                "Mod+Shift+Z",
                history_reason(state.history.can_redo()),
            ),
            row(Toolbar(ToggleVariablesPanel), "toolbar.variables", "", None),
            row(
                Toolbar(ToggleDesignPanel),
                "editorRail.designNotes",
                "",
                None,
            ),
            row(Toolbar(ToggleComments), "editorRail.comments", "C", None),
            row(MotionTimeline, "editorRail.motionTimeline", "M", None),
            row(
                Tool(op_editor_core::Tool::Select),
                "editorRail.move",
                "V",
                None,
            ),
            row(Tool(op_editor_core::Tool::Pen), "shapes.pen", "P", None),
        ]
    } else {
        Vec::new()
    };
    rows.extend([
        row(ZoomPercent(100), "editorRail.zoom100", "Mod+0", None),
        row(ZoomPercent(50), "editorRail.zoom50", "", None),
        row(ZoomPercent(200), "editorRail.zoom200", "", None),
        row(ZoomFit, "editorRail.zoomFit", "Shift+1", None),
        row(
            ZoomSelection,
            "editorRail.zoomSelection",
            "Shift+2",
            no_selection,
        ),
    ]);
    rows
}

fn query_rows(state: &EditorState, query: &str) -> Vec<Row> {
    use super::layer_panel_walkers::{icon_for_node, kind_label};
    if query.is_empty() {
        return Vec::new();
    }
    // Search the canonical tree, including descendants of collapsed
    // rows. Reverse siblings match the outliner's top-first layer order.
    let mut stack = vec![state.active_children().iter().rev()];
    let mut hits = Vec::new();
    while let Some(iter) = stack.last_mut() {
        let Some(node) = iter.next() else {
            stack.pop();
            continue;
        };
        let base = node.base();
        let id_match = base.id.to_lowercase() == query;
        let label = base
            .name
            .as_deref()
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| kind_label(node));
        let label_match = label.to_lowercase().contains(query);
        let mut snippet = None;
        if let PenNode::Text(text) = node {
            let content = match &text.content {
                TextContent::Plain(value) => std::borrow::Cow::Borrowed(value.as_str()),
                TextContent::Styled(segments) => std::borrow::Cow::Owned(
                    segments.iter().map(|s| s.text.as_str()).collect::<String>(),
                ),
            };
            if content.to_lowercase().contains(query) {
                snippet = Some(
                    content
                        .lines()
                        .find(|line| line.to_lowercase().contains(query))
                        .unwrap_or(&content)
                        .chars()
                        .take(120)
                        .collect::<String>(),
                );
            }
        }
        if id_match || label_match || snippet.is_some() {
            if let Some(id) = NodeId::new_opt(&base.id) {
                hits.push(Row {
                    action: Action::SelectLayer(id),
                    label: if !label_match && !id_match {
                        format!("{label} · {}", snippet.unwrap_or_default())
                    } else {
                        label.to_string()
                    },
                    hint: "",
                    disabled_reason: None,
                    icon: Some(icon_for_node(node)),
                });
            }
            if hits.len() == MAX_RESULTS {
                break;
            }
        }
        if let Some(children) = node.children() {
            stack.push(children.iter().rev());
        }
    }
    hits
}

fn rows(state: &EditorState, view: View) -> Vec<Row> {
    let query = state
        .editor_ui
        .editor_navigation
        .input
        .text()
        .trim()
        .to_lowercase();
    if view == View::Layers {
        return query_rows(state, &query);
    }
    let mut rows = command_rows(state, view);
    if view == View::Commands && !query.is_empty() {
        rows.retain(|row| row.label.to_lowercase().contains(&query));
    }
    rows
}

fn run(state: &mut EditorState, row: Option<&Row>) -> Outcome {
    if let Some(row) = row.filter(|row| row.enabled()) {
        let action = row.action.clone();
        state.editor_ui.editor_navigation.close();
        Outcome::Run(action)
    } else {
        Outcome::Handled
    }
}

pub fn action_at(state: &EditorState, point: Point2D, w: f32, h: f32) -> Option<Action> {
    let surface = Surface::new(state, w, h)?;
    let index = surface.hovered_index(point)?;
    let row = &surface.rows[index];
    row.enabled().then(|| row.action.clone())
}

pub fn press(state: &mut EditorState, point: Point2D, w: f32, h: f32) -> Outcome {
    let Some(surface) = Surface::new(state, w, h) else {
        return Outcome::Ignored;
    };
    if !surface.card.contains(point)
        || (surface.view != View::Zoom && surface.close_rect().contains(point))
    {
        state.editor_ui.editor_navigation.close();
        return Outcome::Handled;
    }
    let row = surface
        .hovered_index(point)
        .and_then(|i| surface.rows.get(i));
    run(state, row)
}

pub fn hover(state: &mut EditorState, point: Point2D, w: f32, h: f32) -> Option<bool> {
    let surface = Surface::new(state, w, h)?;
    let active = surface
        .hovered_index(point)
        .filter(|&index| surface.rows[index].enabled());
    let nav = &mut state.editor_ui.editor_navigation;
    let changed = active.is_some_and(|active| active != nav.active);
    if let Some(active) = active {
        nav.active = active;
    }
    Some(changed)
}

pub fn scroll(state: &mut EditorState, point: Point2D, delta: f32, w: f32, h: f32) -> Option<bool> {
    let surface = Surface::new(state, w, h)?;
    if !surface.card.contains(point) || delta == 0.0 {
        return Some(false);
    }
    let limit = surface
        .rows
        .len()
        .saturating_sub(visible_capacity(surface.view, h));
    let next = if delta > 0.0 {
        surface.first.saturating_add(1).min(limit)
    } else {
        surface.first.saturating_sub(1)
    };
    state.editor_ui.editor_navigation.first = next;
    Some(next != surface.first)
}

pub fn key(
    state: &mut EditorState,
    key: &str,
    value: Option<&str>,
    modifiers: (bool, bool, bool),
    dom_text: bool,
    height: f32,
    now: u64,
) -> Outcome {
    let Some(view) = state
        .editor_ui
        .editor_navigation
        .view
        .filter(|_| available(state))
    else {
        return Outcome::Ignored;
    };
    let (modified, shift, alt) = modifiers;
    if key == "Escape"
        || (modified
            && !shift
            && !alt
            && ((key.eq_ignore_ascii_case("p") && view == View::Commands)
                || (key.eq_ignore_ascii_case("f") && view == View::Layers)))
    {
        state.editor_ui.editor_navigation.close();
        return Outcome::Handled;
    }
    if !modified && !alt && matches!(key, "ArrowUp" | "ArrowDown" | "Enter") {
        let rows = rows(state, view);
        if key == "Enter" {
            let active = state.editor_ui.editor_navigation.active;
            return run(state, rows.get(active));
        }
        let nav = &mut state.editor_ui.editor_navigation;
        if !rows.is_empty() {
            let mut next = nav.active.min(rows.len() - 1);
            for _ in 0..rows.len() {
                next = if key == "ArrowDown" {
                    (next + 1) % rows.len()
                } else {
                    (next + rows.len() - 1) % rows.len()
                };
                if rows[next].enabled() {
                    nav.active = next;
                    let capacity = visible_capacity(view, height);
                    nav.first = nav.first.min(next).max((next + 1).saturating_sub(capacity));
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
    let (_, _, cw, ch) = geometry::canvas_region(state, w, h);
    let cursor = Point2D::new(cw / 2.0, ch / 2.0);
    let doc = state.viewport.to_document(cursor);
    let next = f32::from(percent) / 100.0;
    state.viewport.zoom = next.clamp(
        op_editor_core::Viewport::MIN_ZOOM,
        op_editor_core::Viewport::MAX_ZOOM,
    );
    state.viewport.pan_x = cursor.x - doc.x * state.viewport.zoom;
    state.viewport.pan_y = cursor.y - doc.y * state.viewport.zoom;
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
        let canvas = geometry::canvas_rect(state, w, h);
        let fit = super::missing_fonts_notice::fit_canvas_rect(state, w, h);
        state.viewport.fit_to(bounds, fit.size.x, fit.size.y, 64.0);
        state.viewport.pan_y += fit.origin.y - canvas.origin.y;
    }
}

fn layer_screen_rect(
    state: &EditorState,
    scene: &LayoutScene,
    canvas: Rect,
    id: &NodeId,
) -> Option<Rect> {
    let bounds = scene.active_page()?.find(id.as_str())?.aggregate_bounds();
    let v = state.viewport;
    Some(Rect::xywh(
        canvas.origin.x + v.pan_x + bounds.origin.x * v.zoom,
        canvas.origin.y + v.pan_y + bounds.origin.y * v.zoom,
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
    let canvas = geometry::canvas_rect(state, w, h);
    let offscreen = layer_screen_rect(state, scene, canvas, &id).is_some_and(|rect| {
        !canvas.contains(rect.origin) || !canvas.contains(rect.origin + rect.size)
    });
    if offscreen {
        super::host_overlay_geometry::zoom_to_fit_node(state, scene, id.as_str(), w, h);
    }
}

pub fn ime_anchor(state: &EditorState, w: f32, h: f32) -> Option<Rect> {
    let rect = Surface::new(state, w, h)?.input_rect();
    owns_text(state).then(|| Rect::xywh(rect.origin.x, rect.origin.y, 1.5, rect.size.y))
}

fn draw_text(cx: &mut PaintCx<'_>, text: &str, x: f32, baseline: f32, color: Color, size: f32) {
    let layout = TextLayout::single_run(text, "system-ui", size, color.to_jian(), Point2D::ZERO);
    cx.backend.draw_text(&layout, Point2D::new(x, baseline));
}

pub fn paint(
    backend: &mut dyn RenderBackend,
    state: &EditorState,
    scene: &LayoutScene,
    w: f32,
    h: f32,
    now: u64,
) {
    let Some(surface) = Surface::new(state, w, h) else {
        return;
    };
    let theme = editor_state_ext::theme_for(&state.editor_ui);
    let nav = &state.editor_ui.editor_navigation;
    let (fill, border) = theme.editor_panel_colors();
    let card = surface.card;
    let mut cx = PaintCx { backend };
    if surface.view == View::Commands {
        cx.backend
            .fill_rect(Rect::xywh(0.0, 0.0, w, h), Color::BLACK.with_alpha(0.46));
    } else if surface.view == View::Layers {
        let canvas = geometry::canvas_rect(state, w, h);
        cx.backend.save();
        cx.backend.clip_rect(canvas);
        cx.backend.fill_rect(canvas, Color::BLACK.with_alpha(0.42));
        if let Some(Row {
            action: Action::SelectLayer(id),
            ..
        }) = surface.rows.get(nav.active)
        {
            if let Some(hit) = layer_screen_rect(state, scene, canvas, id) {
                cx.backend.stroke_rect(hit, theme.primary, 1.5);
            }
        }
        cx.backend.restore();
    }
    let radius = if surface.view == View::Zoom {
        10.0
    } else {
        14.0
    };
    cx.backend.fill_round_rect(card, radius, fill);
    cx.backend.stroke_round_rect(card, radius, border, 1.0);
    cx.backend.save();
    cx.backend.clip_round_rect(card, radius);
    if surface.view != View::Zoom {
        let input = surface.input_rect();
        let label = if surface.view == View::Layers {
            "editorRail.findLayers"
        } else {
            "editorRail.searchActions"
        };
        let baseline = jian_widgets::centered_text_baseline_y(input, FONT);
        draw_icon(
            cx.backend,
            Icon::Search,
            Point2D::new(card.origin.x + 15.0, card.origin.y + 15.0),
            14.0,
            theme.muted_foreground,
            1.4,
        );
        draw_icon(
            cx.backend,
            Icon::Close,
            surface.close_rect().origin + Point2D::splat(7.0),
            14.0,
            theme.muted_foreground,
            1.4,
        );
        super::property_panel_text_input::paint_text_input_view(
            &mut cx,
            &theme,
            &nav.input,
            input,
            FONT,
            3.0,
            baseline,
            now,
            t(state, label),
            true,
        );
        cx.backend.fill_rect(
            Rect::xywh(card.origin.x, card.origin.y + HEADER, card.size.x, 1.0),
            border,
        );
    }
    if surface.rows.is_empty() {
        let label = match (surface.view, nav.input.text().trim().is_empty()) {
            (View::Layers, true) => "editorRail.layerSearchHelp",
            (View::Layers, false) => "editorRail.noLayersMatch",
            _ => "editorRail.noActionsMatch",
        };
        let text = t(state, label);
        let width = super::text_metrics::measure_chrome(cx.backend, text, FONT);
        draw_text(
            &mut cx,
            text,
            card.origin.x + ((card.size.x - width) / 2.0).max(EDGE),
            surface.row_y + 28.0,
            theme.muted_foreground,
            FONT,
        );
    }
    for i in surface.first..surface.end {
        let row = &surface.rows[i];
        let rect = surface.row_rect(i);
        if nav.active == i && row.enabled() {
            cx.backend.fill_round_rect(rect, 5.0, theme.row_selected);
        }
        let baseline = jian_widgets::centered_text_baseline_y(rect, FONT);
        let ink = if row.enabled() {
            theme.foreground
        } else {
            theme.muted_foreground
        };
        let mut x = rect.origin.x + EDGE;
        if let Some(icon) = row.icon {
            draw_icon(
                cx.backend,
                icon,
                Point2D::new(x, rect.origin.y + 8.0),
                14.0,
                ink,
                1.4,
            );
            x += 22.0;
        }
        let hint = row.disabled_reason.unwrap_or(row.hint);
        let hint_w = super::text_metrics::measure_chrome(cx.backend, hint, 10.0);
        let right = rect.origin.x + rect.size.x - EDGE;
        let label = super::layer_panel_paint::truncate_to_fit_measured(
            cx.backend,
            &row.label,
            FONT,
            (right - x - hint_w - EDGE).max(0.0),
        );
        draw_text(&mut cx, &label, x, baseline, ink, FONT);
        draw_text(
            &mut cx,
            hint,
            right - hint_w,
            baseline,
            theme.muted_foreground,
            10.0,
        );
    }
    cx.backend.restore();
}
