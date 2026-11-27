//! The mixed Inspector's Join and Cap comboboxes. Paint, pointer, keyboard
//! and accessibility all use the same rows. No text draft or fake IME stop.
use super::{mixed_stroke::MixedStroke, shape::ShapeLayout, shape_paint as paint, PropertyPanel};
use crate::widgets::{
    editor_menus, editor_navigation,
    icons::{draw_icon, Icon},
    PaintCx,
};
use crate::{Point2D, Rect};
use jian_ops_schema::style::{StrokeCap, StrokeJoin};
pub(crate) use op_editor_core::editor_ui_state::mixed_stroke_edges::StrokeEdge as Edge;
use op_editor_core::{
    editor_ui_state::mixed_stroke_edges::StrokeEdgeFocus, CollabEditSource, CollabGateAction,
    EditorState, PropertyFocus, PropertyTab,
};

#[path = "mixed_stroke_edge_input.rs"]
mod input;
pub(crate) use input::{access_action, key, press};
#[path = "mixed_stroke_edge_accessibility.rs"]
pub(crate) mod accessibility;

const EDGES: [Edge; 2] = [Edge::Join, Edge::Cap];
const CHOICES: usize = 3;
const MENU_WIDTH: f32 = 126.0;
const MENU_PAD: f32 = 4.0;
const MENU_ROW: f32 = 28.0;

fn available(state: &EditorState) -> bool {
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
        .editor_ui
        .collab
        .gate(action, CollabEditSource::User)
        .is_ok()
}

pub(super) fn current_focus(
    state: &EditorState,
    stroke: &MixedStroke,
) -> Option<(Edge, Option<usize>)> {
    let focus = state.editor_ui.mixed_stroke_edge.as_ref()?;
    (focus.owns(state) && stroke.edge_editable() && available(state) && allowed(state))
        .then_some((focus.edge, focus.option))
}

pub(super) fn label(panel: &PropertyPanel, edge: Edge) -> &'static str {
    match edge {
        Edge::Join => local(panel, "Join", "连接"),
        Edge::Cap => local(panel, "Cap", "端点"),
    }
}

fn local(panel: &PropertyPanel, en: &'static str, zh: &'static str) -> &'static str {
    super::shape_style::control_text(panel.locale, en, zh)
}

fn choice(panel: &PropertyPanel, edge: Edge, index: usize) -> &'static str {
    match (edge, index) {
        (Edge::Join, 0) => local(panel, "Miter", "斜接"),
        (Edge::Join, 1) => local(panel, "Round", "圆角"),
        (Edge::Join, 2) => local(panel, "Bevel", "倒角"),
        (Edge::Cap, 0) => local(panel, "None", "无"),
        (Edge::Cap, 1) => local(panel, "Round", "圆形"),
        (Edge::Cap, 2) => local(panel, "Square", "方形"),
        _ => unreachable!("three options per edge"),
    }
}

fn value_label(panel: &PropertyPanel, stroke: &MixedStroke, edge: Edge) -> &'static str {
    if let Some(index) = stroke.edge_value(edge) {
        choice(panel, edge, index)
    } else if stroke.edge_unspecified(edge) {
        local(panel, "Default", "默认")
    } else {
        panel.labels.mixed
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

pub(super) fn paint_trigger(
    cx: &mut PaintCx<'_>,
    panel: &PropertyPanel,
    stroke: &MixedStroke,
    edge: Edge,
    rect: Rect,
) {
    let theme = &panel.theme;
    paint::surface(cx, theme, rect);
    if panel.stroke_edge_focus == Some((edge, None)) {
        cx.backend.stroke_round_rect(rect, 6.0, theme.ring, 1.0);
    }
    let enabled = panel.stroke_edges_enabled;
    let color = theme
        .foreground
        .with_alpha(if enabled { 1.0 } else { 0.55 });
    if let Some(index) = stroke.edge_value(edge) {
        edge_icon(cx, edge, index, rect.origin + Point2D::new(7.0, 5.0), color);
    } else {
        paint::text(cx, rect, value_label(panel, stroke, edge), 7.0, 11.0, color);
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

fn contains_rect(outer: Rect, inner: Rect) -> bool {
    inner.origin.x >= outer.origin.x
        && inner.origin.y >= outer.origin.y
        && inner.origin.x + inner.size.x <= outer.origin.x + outer.size.x
        && inner.origin.y + inner.size.y <= outer.origin.y + outer.size.y
}

pub(crate) fn rects(
    panel: &PropertyPanel,
    logical: Rect,
    scrolled: bool,
) -> Option<[(Edge, Rect); 2]> {
    let content = if scrolled {
        panel.scrolled_rect(logical)
    } else {
        logical
    };
    ShapeLayout::new(content, panel.visible_sections())?
        .mixed_stroke()?
        .edge_rects()
}

fn current_menu(panel: &PropertyPanel, logical: Rect) -> Option<Menu> {
    let (edge, Some(_)) = panel.stroke_edge_focus? else {
        return None;
    };
    let selected = panel.mixed.as_ref()?.stroke.edge_value(edge);
    let viewport = panel.scrolling_viewport(logical);
    let [join, cap] = rects(panel, logical, true)?;
    let trigger = if edge == Edge::Join { join.1 } else { cap.1 };
    let height = 2.0 * MENU_PAD + CHOICES as f32 * MENU_ROW;
    if !contains_rect(viewport, trigger) || viewport.size.y < height || viewport.size.x < MENU_WIDTH
    {
        return None;
    }
    let x = (trigger.origin.x - if selected.is_some() { MENU_PAD } else { 0.0 }).clamp(
        viewport.origin.x,
        viewport.origin.x + viewport.size.x - MENU_WIDTH,
    );
    let y = selected
        .map_or(trigger.origin.y, |index| {
            trigger.origin.y + (trigger.size.y - MENU_ROW) / 2.0
                - MENU_PAD
                - index as f32 * MENU_ROW
        })
        .clamp(
            viewport.origin.y,
            viewport.origin.y + viewport.size.y - height,
        );
    Some(Menu {
        edge,
        rect: Rect::xywh(x, y, MENU_WIDTH, height),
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
    let selected = panel
        .mixed
        .as_ref()
        .and_then(|m| m.stroke.edge_value(menu.edge));
    cx.backend.fill_round_rect(menu.rect, 8.0, theme.popover);
    cx.backend
        .stroke_round_rect(menu.rect, 8.0, theme.border, 1.0);
    for index in 0..CHOICES {
        let row = menu.row(index);
        if highlight == index {
            cx.backend.fill_round_rect(row, 5.0, theme.accent);
        }
        let color = theme.popover_foreground;
        edge_icon(
            cx,
            menu.edge,
            index,
            row.origin + Point2D::new(6.0, 7.0),
            color,
        );
        paint::text(cx, row, choice(panel, menu.edge, index), 26.0, 11.0, color);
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

fn commit(state: &mut EditorState, edge: Edge, index: usize) {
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

pub(crate) fn focus(state: &mut EditorState, edge: Edge, option: Option<usize>) {
    state.ui.property_focus = None;
    state.chat.focused = false;
    state.editor_ui.editor_chrome_motion.keyboard_focus = None;
    state.editor_ui.editor_menus.returned_focus = None;
    state.editor_ui.mixed_stroke_edge = Some(StrokeEdgeFocus::new(state, edge, option));
}
