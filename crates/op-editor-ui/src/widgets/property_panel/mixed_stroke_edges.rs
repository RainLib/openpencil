//! Stroke comboboxes for mixed selection and supported single open segments.
//! Paint, pointer, keyboard and accessibility use the same rows.
use super::{
    open_stroke_cap as open, path_stroke, shape::ShapeLayout, shape_paint as paint, PropertyPanel,
};
use crate::widgets::{
    editor_menus, editor_navigation,
    icons::{draw_icon, Icon},
    PaintCx,
};
use crate::{Point2D, Rect};
use jian_ops_schema::{
    node::PenNode,
    style::{StrokeAlign, StrokeCap, StrokeJoin},
};
pub(crate) use op_editor_core::editor_ui_state::mixed_stroke_edges::StrokeEdge as Edge;
use op_editor_core::{
    editor_ui_state::mixed_stroke_edges::StrokeEdgeFocus,
    path_stroke::{Edit, Style},
    CollabEditSource, CollabGateAction, EditorState, PropertyFocus, PropertyTab,
};

#[path = "mixed_stroke_edge_input.rs"]
mod input;
#[cfg(test)]
pub(super) use input::escape_open_menu;
pub(crate) use input::{access_action, key, press};
#[path = "mixed_stroke_edge_accessibility.rs"]
pub(crate) mod accessibility;

const EDGES: [Edge; 4] = [Edge::Join, Edge::Cap, Edge::Position, Edge::Style];
const CHOICES: usize = 3;
const MENU_WIDTH: f32 = 126.0;
const MENU_PAD: f32 = 4.0;
const MENU_ROW: f32 = 28.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CurrentValue {
    Explicit(usize),
    Unset,
    Mixed,
}

impl CurrentValue {
    fn selected(self) -> Option<usize> {
        match self {
            Self::Explicit(index) => Some(index),
            _ => None,
        }
    }
}

pub(super) fn cap_index(value: &StrokeCap) -> usize {
    match value {
        StrokeCap::None => 0,
        StrokeCap::Round => 1,
        StrokeCap::Square => 2,
    }
}

pub(super) fn available(state: &EditorState) -> bool {
    let ui = &state.editor_ui;
    editor_navigation::search_available(state)
        && ui.editor_navigation.view.is_none()
        && ui.effective_property_tab() == PropertyTab::Design
        && !ui.file_menu_open
        && !editor_menus::shape_open(state)
        && !editor_menus::layer_open(state)
        && state.property_panel_visible()
}

pub(crate) fn tab_enabled(panel: &PropertyPanel, state: &EditorState) -> bool {
    panel.stroke_edges_enabled && available(state)
}

pub(super) fn allowed(state: &EditorState) -> bool {
    let action = CollabGateAction::Document(PropertyFocus::StrokeWidth.collab_document_mutation());
    state
        .gate_document_action(action, CollabEditSource::User)
        .is_ok()
}

pub(crate) fn current_focus(state: &EditorState) -> Option<(Edge, Option<usize>)> {
    let focus = state.editor_ui.mixed_stroke_edge.as_ref()?;
    (focus.owns(state) && available(state)).then_some((focus.edge, focus.option))
}

pub(super) fn label(panel: &PropertyPanel, edge: Edge) -> &'static str {
    match edge {
        Edge::Position => local(panel, "Position", "位置"),
        Edge::Join => local(panel, "Join", "连接"),
        Edge::Cap => local(panel, "Cap", "端点"),
        Edge::Style => local(panel, "Style", "样式"),
        Edge::EffectsAdd => panel.labels.effects,
    }
}

fn local(panel: &PropertyPanel, en: &'static str, zh: &'static str) -> &'static str {
    super::shape_style::control_text(panel.locale, en, zh)
}

fn choice(panel: &PropertyPanel, edge: Edge, index: usize) -> &'static str {
    match (edge, index) {
        (Edge::Position, 0) => local(panel, "Center", "居中"),
        (Edge::Position, 1) => local(panel, "Inside", "内部"),
        (Edge::Position, 2) => local(panel, "Outside", "外部"),
        (Edge::Join, 0) => local(panel, "Miter", "斜接"),
        (Edge::Join, 1) => local(panel, "Round", "圆角"),
        (Edge::Join, 2) => local(panel, "Bevel", "倒角"),
        (Edge::Cap, 0) => local(panel, "None", "无"),
        (Edge::Cap, 1) => local(panel, "Round", "圆形"),
        (Edge::Cap, 2) => local(panel, "Square", "方形"),
        (Edge::Style, 0) => local(panel, "Solid", "实线"),
        (Edge::Style, 1) => local(panel, "Dashed", "虚线"),
        (Edge::Style, 2) => local(panel, "Custom", "自定义"),
        _ => unreachable!("three options per edge"),
    }
}

fn value(panel: &PropertyPanel, edge: Edge) -> Option<CurrentValue> {
    if let Some(path) = &panel.path_stroke {
        return path.selection(edge).map(CurrentValue::Explicit);
    }
    if let Some(mixed) = &panel.mixed {
        return Some(if let Some(index) = mixed.stroke.edge_value(edge) {
            CurrentValue::Explicit(index)
        } else if mixed.stroke.edge_unspecified(edge) {
            CurrentValue::Unset
        } else {
            CurrentValue::Mixed
        });
    }
    (edge == Edge::Cap)
        .then_some(panel.open_stroke_cap)
        .flatten()
}

fn value_label(panel: &PropertyPanel, current: CurrentValue, edge: Edge) -> &'static str {
    match current {
        CurrentValue::Explicit(index) => choice(panel, edge, index),
        CurrentValue::Unset => local(panel, "Default", "默认"),
        CurrentValue::Mixed => panel.labels.mixed,
    }
}

fn edge_icon(cx: &mut PaintCx<'_>, edge: Edge, index: usize, origin: Point2D, color: crate::Color) {
    let path = match (edge, index) {
        (Edge::Join, 0) => "M3 8 H16 V21 M3 4 H20 V21",
        (Edge::Join, 1) => "M3 8 H16 V21 M3 4 H16 Q20 4 20 8 V21",
        (Edge::Join, 2) => "M3 8 H16 V21 M3 4 H16 L20 8 V21",
        (Edge::Cap, 0) => "M4 8 H19 V16 H4 Z M19 5 V19",
        (Edge::Cap, 1) => "M4 8 H15 Q19 8 19 12 Q19 16 15 16 H4 Z M15 5 V19",
        (Edge::Cap, 2) => "M4 8 H20 V16 H4 Z M15 5 V19",
        _ => return,
    };
    cx.backend.stroke_svg_path(path, origin, 14.0, color, 1.15);
}

fn single_icon(
    cx: &mut PaintCx<'_>,
    edge: Edge,
    index: usize,
    origin: Point2D,
    color: crate::Color,
) {
    if edge == Edge::Cap {
        open::paint_icon(cx, index, origin, color);
        return;
    }
    let path = match index {
        0 => "M5 20V5H20 M9 20V9H20 M6 7L13 14 M6 12L11 17",
        1 => "M5 20V12Q5 5 12 5H20 M9 20V13Q9 9 13 9H20 M7 9L13 15 M6 13L10 17",
        2 => "M5 20V13L13 5H20 M9 20V15L15 9H20 M9 10L14 15 M6 13L11 18",
        _ => return,
    };
    cx.backend
        .stroke_svg_path(path, origin, open::ICON_SIZE, color, 1.0);
}

pub(super) fn paint_trigger(cx: &mut PaintCx<'_>, panel: &PropertyPanel, edge: Edge, rect: Rect) {
    let Some(current) = value(panel, edge) else {
        return;
    };
    let theme = &panel.theme;
    let single = panel.open_stroke_cap.is_some() || panel.path_stroke.is_some();
    if single {
        // The generic Inspector rail is almost the same colour as
        // `muted`. Use its input token so the new control reads as a row.
        cx.backend.fill_round_rect(rect, 6.0, theme.input);
    } else {
        paint::surface(cx, theme, rect);
    }
    if panel.stroke_edge_focus == Some((edge, None)) {
        cx.backend.stroke_round_rect(rect, 6.0, theme.ring, 1.0);
    }
    let enabled = panel.stroke_edges_enabled;
    let color = theme
        .foreground
        .with_alpha(if enabled { 1.0 } else { 0.55 });
    if let Some(index) = current
        .selected()
        .filter(|_| matches!(edge, Edge::Join | Edge::Cap))
    {
        if single {
            let left = (rect.size.x - 18.0 - open::ICON_SIZE) / 2.0;
            single_icon(
                cx,
                edge,
                index,
                rect.origin + Point2D::new(left, 0.0),
                color,
            );
        } else {
            edge_icon(cx, edge, index, rect.origin + Point2D::new(7.0, 5.0), color);
        }
    } else {
        paint::text(
            cx,
            rect,
            value_label(panel, current, edge),
            7.0,
            11.0,
            color,
        );
    }
    draw_icon(
        cx.backend,
        Icon::ChevronDown,
        rect.origin + Point2D::new(rect.size.x - 18.0, 6.0),
        12.0,
        color,
        1.2,
    );
}

#[derive(Clone, Copy)]
struct Menu {
    edge: Edge,
    rect: Rect,
}

impl Menu {
    fn row(self, index: usize) -> Rect {
        Rect::xywh(
            self.rect.origin.x + MENU_PAD,
            self.rect.origin.y + MENU_PAD + index as f32 * MENU_ROW,
            self.rect.size.x - 2.0 * MENU_PAD,
            MENU_ROW,
        )
    }
}

pub(super) fn contains_rect(outer: Rect, inner: Rect) -> bool {
    inner.origin.x >= outer.origin.x
        && inner.origin.y >= outer.origin.y
        && inner.origin.x + inner.size.x <= outer.origin.x + outer.size.x
        && inner.origin.y + inner.size.y <= outer.origin.y + outer.size.y
}

pub(crate) fn rects(
    panel: &PropertyPanel,
    logical: Rect,
    scrolled: bool,
) -> impl Iterator<Item = (Edge, Rect)> {
    let content = if scrolled {
        panel.scrolled_rect(logical)
    } else {
        logical
    };
    let visible = panel.visible_sections();
    let mixed = ShapeLayout::new(content, visible)
        .and_then(|layout| layout.mixed_stroke())
        .and_then(|stroke| stroke.edge_rects());
    let single = panel.open_stroke_cap.and_then(|_| {
        super::super::property_panel_layout::editable_input_rects_with_interactions(
            content,
            visible,
            &panel.snapshot.fills,
            &panel.snapshot.effects,
            &panel.snapshot.interactions,
        )
        .into_iter()
        .find_map(|(input, rect)| {
            (input == PropertyFocus::StrokeWidth).then(|| {
                (
                    Edge::Cap,
                    open::OpenCapRow::new(content, rect.origin.y).trigger,
                )
            })
        })
    });
    let path = path_stroke::Layout::for_panel(panel, content).map(|layout| layout.triggers());
    mixed
        .into_iter()
        .flatten()
        .chain(single)
        .chain(path.into_iter().flatten())
}

fn current_menu(panel: &PropertyPanel, logical: Rect) -> Option<Menu> {
    let (edge, Some(_)) = panel.stroke_edge_focus? else {
        return None;
    };
    let selected = value(panel, edge)?.selected();
    let viewport = panel.scrolling_viewport(logical);
    let (_, trigger) = rects(panel, logical, true).find(|(e, _)| *e == edge)?;
    let height = 2.0 * MENU_PAD + CHOICES as f32 * MENU_ROW;
    let width = if edge == Edge::Style {
        161.0
    } else {
        MENU_WIDTH
    };
    if !contains_rect(viewport, trigger) || viewport.size.y < height || viewport.size.x < width {
        return None;
    }
    let x = (trigger.origin.x - if selected.is_some() { MENU_PAD } else { 0.0 }).clamp(
        viewport.origin.x,
        viewport.origin.x + viewport.size.x - width,
    );
    let y = selected
        .map_or(trigger.origin.y, |index| {
            // In the measured single-Cap menu the selected 28-point
            // option starts 3 points above its 24-point trigger.
            let inset = if panel.open_stroke_cap.is_some() || panel.path_stroke.is_some() {
                1.0
            } else {
                0.0
            };
            trigger.origin.y + (trigger.size.y - MENU_ROW) / 2.0
                - MENU_PAD
                - inset
                - index as f32 * MENU_ROW
        })
        .clamp(
            viewport.origin.y,
            viewport.origin.y + viewport.size.y - height,
        );
    Some(Menu {
        edge,
        rect: Rect::xywh(x, y, width, height),
    })
}

pub(super) fn paint_popup(panel: &PropertyPanel, cx: &mut PaintCx<'_>, logical: Rect) {
    let Some(menu) = current_menu(panel, logical) else {
        return;
    };
    let Some((_, Some(highlight))) = panel.stroke_edge_focus else {
        return;
    };
    let theme = &panel.theme;
    let selected = value(panel, menu.edge).and_then(CurrentValue::selected);
    let single = panel.open_stroke_cap.is_some() || panel.path_stroke.is_some();
    let (surface, border) = if single {
        theme.editor_panel_colors()
    } else {
        (theme.popover, theme.border)
    };
    cx.backend.fill_round_rect(menu.rect, 8.0, surface);
    cx.backend.stroke_round_rect(menu.rect, 8.0, border, 1.0);
    for index in 0..CHOICES {
        let row = menu.row(index);
        if highlight == index {
            let highlight = if single { theme.input } else { theme.accent };
            cx.backend.fill_round_rect(row, 5.0, highlight);
        }
        let color = theme.popover_foreground;
        let left = if !matches!(menu.edge, Edge::Join | Edge::Cap) {
            8.0
        } else if single {
            single_icon(
                cx,
                menu.edge,
                index,
                row.origin + Point2D::new(10.0, 2.0),
                color,
            );
            40.0
        } else {
            edge_icon(
                cx,
                menu.edge,
                index,
                row.origin + Point2D::new(6.0, 7.0),
                color,
            );
            26.0
        };
        paint::text(cx, row, choice(panel, menu.edge, index), left, 11.0, color);
        if selected == Some(index) {
            draw_icon(
                cx.backend,
                Icon::Check,
                row.origin + Point2D::new(row.size.x - 18.0, 8.0),
                12.0,
                color,
                1.2,
            );
        }
    }
}

fn commit(state: &mut EditorState, panel: &PropertyPanel, edge: Edge, index: usize) {
    if panel.path_stroke.is_some() {
        let edit = match (edge, index) {
            (Edge::Position, 0) => Edit::Position(StrokeAlign::Center),
            (Edge::Position, 1) => Edit::Position(StrokeAlign::Inside),
            (Edge::Position, 2) => Edit::Position(StrokeAlign::Outside),
            (Edge::Join, 0) => Edit::Join(StrokeJoin::Miter),
            (Edge::Join, 1) => Edit::Join(StrokeJoin::Round),
            (Edge::Join, 2) => Edit::Join(StrokeJoin::Bevel),
            (Edge::Cap, 0) => Edit::Cap(StrokeCap::None),
            (Edge::Cap, 1) => Edit::Cap(StrokeCap::Round),
            (Edge::Cap, 2) => Edit::Cap(StrokeCap::Square),
            (Edge::Style, 0) => Edit::Style(Style::Solid),
            (Edge::Style, 1) => Edit::Style(Style::Dashed),
            (Edge::Style, 2) => Edit::Style(Style::Custom),
            _ => return,
        };
        state.edit_selected_path_stroke(edit);
        return;
    }
    if panel.open_stroke_cap.is_some() {
        if edge == Edge::Cap {
            commit_open_cap(state, index);
        }
        return;
    }
    // Edit only an existing stroke, including a zero-width one. The checked
    // mixed profile scopes the batch to existing editable rectangle strokes.
    super::mixed_stroke::edit_strokes(state, |stroke| {
        macro_rules! set {
            ($field:ident, $value:expr) => {{
                let value = Some($value);
                let changed = stroke.$field != value;
                if changed {
                    stroke.$field = value;
                }
                changed
            }};
        }
        match (edge, index) {
            (Edge::Join, 0) => set!(join, StrokeJoin::Miter),
            (Edge::Join, 1) => set!(join, StrokeJoin::Round),
            (Edge::Join, 2) => set!(join, StrokeJoin::Bevel),
            (Edge::Cap, 0) => set!(cap, StrokeCap::None),
            (Edge::Cap, 1) => set!(cap, StrokeCap::Round),
            (Edge::Cap, 2) => set!(cap, StrokeCap::Square),
            _ => false,
        }
    });
}

fn commit_open_cap(state: &mut EditorState, index: usize) {
    fn stroke_mut(node: &mut PenNode) -> Option<&mut jian_ops_schema::style::PenStroke> {
        match node {
            PenNode::Path(path) => path.stroke.as_mut(),
            PenNode::Line(line) => line.stroke.as_mut(),
            _ => None,
        }
    }
    let Some(cap) = [StrokeCap::None, StrokeCap::Round, StrokeCap::Square]
        .into_iter()
        .nth(index)
    else {
        return;
    };
    let id = state.selection.anchor.clone();
    let current = match state.selected_node() {
        Some(PenNode::Path(path)) => path.stroke.as_ref(),
        Some(PenNode::Line(line)) => line.stroke.as_ref(),
        _ => None,
    };
    if current.is_none_or(|stroke| stroke.cap.as_ref() == Some(&cap)) {
        return;
    }
    let before = state.snapshot_for_history();
    if let Some(stroke) = op_editor_core::walkers::find_node_mut(state.active_children_mut(), &id)
        .and_then(stroke_mut)
    {
        stroke.cap = Some(cap);
        state.history_push_past(before);
    }
}

pub(crate) fn focus(state: &mut EditorState, edge: Edge, option: Option<usize>) {
    state.ui.property_focus = None;
    state.chat.focused = false;
    state.editor_ui.editor_chrome_motion.keyboard_focus = None;
    state.editor_ui.editor_menus.returned_focus = None;
    state.editor_ui.mixed_stroke_edge = Some(StrokeEdgeFocus::new(state, edge, option));
}
