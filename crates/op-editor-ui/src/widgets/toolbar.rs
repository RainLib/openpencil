//! Floating professional-editor rail. The same slots drive painting,
//! pointer dispatch, tooltips, and popover anchoring on both hosts.

use crate::theme::Theme;
use crate::widgets::editor_state_ext::{theme_for, toolbar_hover, translate};
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::{tooltip, LayoutBox, LayoutCx, PaintCx, Widget, WidgetId};
use crate::{Point2D, Rect};
use op_editor_core::editor_ui_state::editor_chrome_motion::ChromeHover;
use op_editor_core::{ButtonPressTarget, EditorState, Tool, ToolbarHover};

pub use op_editor_core::ToolbarAction;

pub const TOOLBAR_WIDTH: f32 = 36.0;
const BUTTON: f32 = 28.0;
const INSET: f32 = 4.0;
const GAP: f32 = 8.0;
const DISCLOSURE: f32 = 12.0;
const TOOL_COUNT: usize = 9;
const SELECT_SPACING: f32 = 12.0;
const COLUMN_HEIGHT: f32 = INSET * 2.0
    + TOOL_COUNT as f32 * BUTTON
    + (TOOL_COUNT - 1) as f32 * INSET
    + DISCLOSURE
    + SELECT_SPACING;
const HEIGHT: f32 = TOOLBAR_WIDTH * 2.0 + GAP * 2.0 + COLUMN_HEIGHT;
const BANDS: [(f32, f32); 3] = [
    (0.0, TOOLBAR_WIDTH),
    (TOOLBAR_WIDTH + GAP, COLUMN_HEIGHT),
    (HEIGHT - TOOLBAR_WIDTH, TOOLBAR_WIDTH),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarHit {
    Tool(Tool),
    Action(ToolbarAction),
    ToggleShapePicker,
}

pub struct Toolbar<'a> {
    ui: &'a op_editor_core::editor_ui_state::EditorUiState,
    active: Tool,
    theme: Theme,
    hover: Option<ToolbarHover>,
    pressed: Option<ToolbarHover>,
}

#[derive(Clone, Copy)]
struct Slot {
    hit: ToolbarHit,
    icon: Icon,
    rect: Rect,
}

impl<'a> Toolbar<'a> {
    pub fn for_editor(state: &'a EditorState) -> Self {
        let ui = &state.editor_ui;
        Self {
            ui,
            active: state.tool,
            theme: theme_for(ui),
            hover: ui.toolbar_hover,
            pressed: match ui.pressed_button {
                Some(ButtonPressTarget::Toolbar(button)) => Some(button),
                _ => None,
            },
        }
    }

    /// Preserve the slot order in a short window, with smaller gaps and
    /// targets instead of sending the bottom button out of the viewport.
    fn band(rect: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
        let scale = rect.size.y / HEIGHT;
        Rect::xywh(rect.origin.x + x, rect.origin.y + y * scale, w, h * scale)
    }

    fn slots(&self, rect: Rect) -> [Slot; TOOL_COUNT + 3] {
        use ToolbarAction::*;
        use ToolbarHit::{Action, ToggleShapePicker};
        let shape = match self.ui.shape_tool {
            Tool::Rect | Tool::Ellipse | Tool::Polygon | Tool::Line => self.ui.shape_tool,
            _ => Tool::Rect,
        };
        let tools = [
            (ToolbarHit::Tool(Tool::Select), Icon::Cursor),
            (ToolbarHit::Tool(shape), icon_for_shape(shape)),
            (ToolbarHit::Tool(Tool::Pen), Icon::PenTool),
            (ToolbarHit::Tool(Tool::Text), Icon::Type),
            (ToolbarHit::Tool(Tool::Frame), Icon::Frame),
            (Action(ToggleComments), Icon::MessageSquare),
            (ToolbarHit::Tool(Tool::Hand), Icon::Hand),
            (Action(ToggleVariablesPanel), Icon::Braces),
            (Action(FindLayers), Icon::Search),
        ];
        let slot = |hit, icon, y, h| Slot {
            hit,
            icon,
            rect: Self::band(rect, INSET, y, BUTTON, h),
        };
        let top = TOOLBAR_WIDTH + GAP + INSET;
        std::array::from_fn(|i| match i {
            0 => slot(Action(ToggleSidebar), Icon::PanelLeft, INSET, BUTTON),
            3 => slot(
                ToggleShapePicker,
                Icon::ChevronDown,
                top + BUTTON * 2.0 + INSET + SELECT_SPACING,
                DISCLOSURE,
            ),
            i if i == TOOL_COUNT + 2 => slot(
                Action(CommandPalette),
                Icon::MoreHorizontal,
                HEIGHT - TOOLBAR_WIDTH + INSET,
                BUTTON,
            ),
            i => {
                let j = if i < 3 { i - 1 } else { i - 2 };
                let (hit, icon) = tools[j];
                let y = top
                    + j as f32 * (BUTTON + INSET)
                    + if j > 0 { SELECT_SPACING } else { 0.0 }
                    + if j > 1 { DISCLOSURE } else { 0.0 };
                slot(hit, icon, y, BUTTON)
            }
        })
    }

    pub fn shape_slot_rect(&self, rect: Rect) -> Option<Rect> {
        self.slots(rect)
            .iter()
            .find(|slot| slot.hit == ToolbarHit::ToggleShapePicker)
            .map(|slot| slot.rect)
    }

    pub fn primitives_disclosure_rect(&self, rect: Rect) -> Rect {
        self.slots(rect)[3].rect
    }

    pub fn main_shape_rect(&self, rect: Rect) -> Rect {
        self.slots(rect)[2].rect
    }

    pub fn sidebar_button_rect(&self, rect: Rect) -> Rect {
        self.slots(rect)[0].rect
    }

    pub fn hit_test(&self, rect: Rect, point: Point2D) -> Option<ToolbarHit> {
        let slots = self.slots(rect);
        if slots[3].rect.contains(point) {
            return Some(ToolbarHit::ToggleShapePicker);
        }
        slots
            .iter()
            .find(|slot| slot.rect.contains(point))
            .map(|slot| slot.hit)
    }

    pub(super) fn navigation_action_rect(&self, rect: Rect, action: ToolbarAction) -> Option<Rect> {
        self.slots(rect)
            .into_iter()
            .find(|slot| slot.hit == ToolbarHit::Action(action))
            .map(|slot| slot.rect)
    }

    pub fn owns_surface(rect: Rect, point: Point2D) -> bool {
        BANDS
            .into_iter()
            .any(|(y, h)| Self::band(rect, 0.0, y, TOOLBAR_WIDTH, h).contains(point))
    }

    fn active_slot(&self, hit: ToolbarHit) -> bool {
        use op_editor_core::toolbar_state::EditorNavigationView;
        match hit {
            ToolbarHit::Tool(tool) => tool == self.active,
            ToolbarHit::ToggleShapePicker => self.ui.shape_picker.open,
            ToolbarHit::Action(ToolbarAction::ToggleVariablesPanel) => self.ui.variables_panel_open,
            ToolbarHit::Action(ToolbarAction::FindLayers) => {
                self.ui.editor_navigation.view == Some(EditorNavigationView::Layers)
            }
            ToolbarHit::Action(ToolbarAction::CommandPalette) => {
                self.ui.editor_navigation.view == Some(EditorNavigationView::Commands)
            }
            _ => false,
        }
    }

    fn tooltip(&self, hit: ToolbarHit) -> Option<(&'static str, Option<&'static str>)> {
        let (key, shortcut) = match hit {
            ToolbarHit::Tool(Tool::Select) => ("editorRail.move", Some("V")),
            ToolbarHit::Tool(Tool::Rect) => ("shapes.rectangle", Some("R")),
            ToolbarHit::Tool(Tool::Ellipse) => ("shapes.ellipse", Some("O")),
            ToolbarHit::Tool(Tool::Line) => ("shapes.line", Some("L")),
            ToolbarHit::Tool(Tool::Polygon) => ("shapes.polygon", Some("Y")),
            ToolbarHit::Tool(Tool::Pen) => ("shapes.pen", Some("P")),
            ToolbarHit::Tool(Tool::Text) => ("toolbar.text", Some("T")),
            ToolbarHit::Tool(Tool::Frame) => ("toolbar.frame", Some("F")),
            ToolbarHit::Tool(Tool::Hand) => ("toolbar.hand", Some("H")),
            ToolbarHit::ToggleShapePicker => ("editorRail.primitives", None),
            ToolbarHit::Action(ToolbarAction::ToggleSidebar) => ("editorRail.sidebar", None),
            ToolbarHit::Action(ToolbarAction::ToggleVariablesPanel) => ("toolbar.variables", None),
            ToolbarHit::Action(ToolbarAction::FindLayers) => ("editorRail.findLayers", None),
            ToolbarHit::Action(ToolbarAction::CommandPalette) => ("editorRail.commands", None),
            _ => return None,
        };
        Some((translate(self.ui, key), shortcut))
    }
}

pub fn icon_for_shape(tool: Tool) -> Icon {
    match tool {
        Tool::Rect => Icon::Square,
        Tool::Ellipse => Icon::Circle,
        Tool::Polygon => Icon::Triangle,
        Tool::Line => Icon::Minus,
        Tool::Pen => Icon::PenTool,
        _ => Icon::Square,
    }
}

impl Widget for Toolbar<'_> {
    fn id(&self) -> WidgetId {
        WidgetId::new(3000)
    }

    fn layout(&self, _cx: &LayoutCx) -> LayoutBox {
        LayoutBox {
            rect: Rect::xywh(0.0, 0.0, TOOLBAR_WIDTH, HEIGHT),
        }
    }

    fn paint(&self, cx: &mut PaintCx<'_>, rect: Rect) {
        let (surface, border) = self.theme.editor_panel_colors();
        for (y, h) in BANDS {
            let band = Self::band(rect, 0.0, y, TOOLBAR_WIDTH, h);
            cx.backend
                .fill_round_rect(band, TOOLBAR_WIDTH / 2.0, surface);
            cx.backend
                .stroke_round_rect(band, TOOLBAR_WIDTH / 2.0, border, 1.0);
        }

        let mut tooltip_slot = None;
        for slot in self.slots(rect) {
            let target = toolbar_hover(slot.hit);
            let hovered = self.hover == Some(target);
            let pressed = self.pressed == Some(target);
            let active = self.active_slot(slot.hit);
            let size: f32 = if slot.hit == ToolbarHit::ToggleShapePicker {
                10.0
            } else {
                16.0
            };
            let size = size.min(slot.rect.size.y);
            let radius = slot.rect.size.y * 0.5;
            if active {
                cx.backend
                    .fill_round_rect(slot.rect, radius, self.theme.row_selected);
                cx.backend.stroke_round_rect(slot.rect, radius, border, 1.0);
            }
            if slot.hit == ToolbarHit::Action(ToolbarAction::ToggleSidebar) {
                super::button::paint_hover_amount(
                    cx.backend,
                    &self.theme,
                    slot.rect,
                    16.0,
                    self.ui.editor_chrome_motion.hover(ChromeHover::Sidebar),
                    pressed,
                );
                use op_editor_core::editor_ui_state::editor_chrome_motion::ChromeControl;
                if self.ui.editor_chrome_motion.keyboard_focus == Some(ChromeControl::Sidebar) {
                    crate::workspace_accessibility::paint_focus(
                        cx.backend,
                        slot.rect,
                        16.0,
                        &self.theme,
                    );
                }
            } else {
                super::button::paint_button_feedback_wash(
                    cx.backend,
                    &self.theme,
                    slot.rect,
                    radius,
                    hovered && !active,
                    pressed,
                );
            }
            use op_editor_core::editor_ui_state::editor_menus::MenuFocus;
            let focused = match &self.ui.editor_menus.returned_focus {
                Some(MenuFocus::Primitives) => slot.hit == ToolbarHit::ToggleShapePicker,
                Some(MenuFocus::MainShape) => slot.rect == self.main_shape_rect(rect),
                _ => false,
            };
            if focused {
                crate::workspace_accessibility::paint_focus(
                    cx.backend,
                    slot.rect,
                    radius,
                    &self.theme,
                );
            }
            draw_icon(
                cx.backend,
                slot.icon,
                Point2D::new(
                    slot.rect.origin.x + (slot.rect.size.x - size) * 0.5,
                    slot.rect.origin.y + (slot.rect.size.y - size) * 0.5,
                ),
                size,
                self.theme.foreground,
                1.35,
            );
            if hovered && !pressed {
                tooltip_slot = Some(slot);
            }
        }
        if let Some(slot) = tooltip_slot {
            if !self.ui.shape_picker.open && self.ui.editor_navigation.view.is_none() {
                if let Some((label, shortcut)) = self.tooltip(slot.hit) {
                    let frame = Rect::xywh(
                        rect.origin.x + rect.size.x + GAP,
                        slot.rect.origin.y + (slot.rect.size.y - tooltip::TOOLTIP_HEIGHT) / 2.0,
                        tooltip::tooltip_width(cx, label, shortcut),
                        tooltip::TOOLTIP_HEIGHT,
                    );
                    let baseline =
                        jian_widgets::centered_text_baseline_y(frame, tooltip::TOOLTIP_FONT_SIZE);
                    tooltip::paint_tooltip_frame(cx, &self.theme, frame, label, shortcut, baseline);
                }
            }
        }
    }

    fn access_node(&self) -> accesskit::Node {
        let mut node = accesskit::Node::new(accesskit::Role::Toolbar);
        node.set_label("Toolbar");
        node
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn center(rect: Rect) -> Point2D {
        Point2D::new(
            rect.origin.x + rect.size.x / 2.0,
            rect.origin.y + rect.size.y / 2.0,
        )
    }

    #[test]
    fn primitive_body_arms_last_shape_and_only_chevron_opens_picker() {
        let mut state = EditorState::new();
        state.editor_ui.shape_tool = Tool::Ellipse;
        let toolbar = Toolbar::for_editor(&state);
        let rect = Rect::xywh(8.0, 200.0, TOOLBAR_WIDTH, HEIGHT);
        let disclosure = toolbar.shape_slot_rect(rect).unwrap();
        assert_eq!(
            toolbar.hit_test(rect, center(disclosure)),
            Some(ToolbarHit::ToggleShapePicker)
        );
        let shape = toolbar.slots(rect)[2];
        assert_eq!(
            toolbar.hit_test(rect, center(shape.rect)),
            Some(ToolbarHit::Tool(Tool::Ellipse))
        );
        assert_eq!(toolbar.slots(rect)[4].hit, ToolbarHit::Tool(Tool::Pen));
    }

    #[test]
    fn side_actions_and_tools_have_distinct_targets_in_short_windows() {
        let state = EditorState::new();
        let toolbar = Toolbar::for_editor(&state);
        let rect = Rect::xywh(8.0, 48.0, TOOLBAR_WIDTH, 233.0);
        let slots = toolbar.slots(rect);
        assert_eq!(
            slots[0].hit,
            ToolbarHit::Action(ToolbarAction::ToggleSidebar)
        );
        assert_eq!(
            slots.last().unwrap().hit,
            ToolbarHit::Action(ToolbarAction::CommandPalette)
        );
        for slot in slots {
            assert!(rect.contains(center(slot.rect)));
            assert_eq!(toolbar.hit_test(rect, center(slot.rect)), Some(slot.hit));
        }
    }
}
