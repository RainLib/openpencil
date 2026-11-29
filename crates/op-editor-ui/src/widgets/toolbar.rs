//! Floating professional-editor rail. The same slots drive painting,
//! pointer dispatch, tooltips, and popover anchoring on both hosts.

use crate::theme::Theme;
use crate::widgets::editor_state_ext::{theme_for, toolbar_hover, translate};
use crate::widgets::icons::Icon;
use crate::widgets::{tooltip, LayoutBox, LayoutCx, PaintCx, Widget, WidgetId};
use crate::{Color, Point2D, Rect, RenderBackend};
use op_editor_core::editor_ui_state::editor_chrome_motion::ChromeHover;
use op_editor_core::editor_ui_state::editor_menus::{MenuFocus, MenuKind};
use op_editor_core::editor_ui_state::EditorUiState;
use op_editor_core::{ButtonPressTarget, EditorState, Tool, ToolbarHover};

pub use op_editor_core::ToolbarAction;

#[path = "toolbar_glyphs.rs"]
mod glyphs;

pub const TOOLBAR_WIDTH: f32 = 36.0;
const BUTTON: f32 = 28.0;
const INSET: f32 = 4.0;
const GAP: f32 = 8.0;
const DISCLOSURE: f32 = 12.0;
const TOOL_COUNT: usize = 9;
const COLUMN_HEIGHT: f32 =
    INSET * 2.0 + TOOL_COUNT as f32 * BUTTON + (TOOL_COUNT - 1) as f32 * INSET + DISCLOSURE * 2.0;
const HEIGHT: f32 = TOOLBAR_WIDTH * 2.0 + GAP * 2.0 + COLUMN_HEIGHT;
const EDIT_BANDS: [(f32, f32); 3] = [
    (0.0, TOOLBAR_WIDTH),
    (TOOLBAR_WIDTH + GAP, COLUMN_HEIGHT),
    (HEIGHT - TOOLBAR_WIDTH, TOOLBAR_WIDTH),
];
const REVIEW_COLUMN: f32 = 164.0;
const fn review_bands(h: f32) -> [(f32, f32); 2] {
    [(0.0, h), (h + GAP, TOOLBAR_WIDTH)]
}
const REVIEW_BANDS: [(f32, f32); 2] = review_bands(REVIEW_COLUMN);
const BUNDLE_BANDS: [(f32, f32); 2] = review_bands(REVIEW_COLUMN - BUTTON - INSET);
pub(super) const LIGHT_OUTLINE: Color = Color::rgb_u8(228, 228, 231);
pub(super) const LIGHT_SELECTED_HOVER: Color = Color::rgb_u8(244, 244, 245);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarHit {
    Tool(Tool),
    Action(ToolbarAction),
    ToggleShapePicker,
    ToggleMoveTools,
}

pub struct Toolbar<'a> {
    ui: &'a EditorUiState,
    active: Tool,
    read_only_canvas: bool,
    comments_available: bool,
    theme: Theme,
    hover: Option<ToolbarHover>,
    pressed: Option<ToolbarHover>,
}

#[derive(Clone, Copy)]
struct Slot {
    hit: ToolbarHit,
    rect: Rect,
}

impl Slot {
    fn contains(self, point: Point2D) -> bool {
        self.rect.contains(point)
            && point.x < self.rect.origin.x + self.rect.size.x
            && point.y < self.rect.origin.y + self.rect.size.y
    }
}

impl<'a> Toolbar<'a> {
    pub fn for_editor(state: &'a EditorState) -> Self {
        let ui = &state.editor_ui;
        let read_only_canvas = state.read_only_canvas();
        Self {
            ui,
            active: if read_only_canvas && state.tool != Tool::Hand {
                Tool::Select
            } else {
                state.tool
            },
            read_only_canvas,
            comments_available: state.document_comments_available(),
            theme: theme_for(ui),
            hover: ui.toolbar_hover,
            pressed: match ui.pressed_button {
                Some(ButtonPressTarget::Toolbar(button)) => Some(button),
                _ => None,
            },
        }
    }

    pub(super) fn light_appearance(&self) -> bool {
        self.theme.background.r >= 0.5
    }

    /// The selector and rail display the same glyph for a persistent tool.
    pub(super) fn paint_glyph(
        &self,
        backend: &mut dyn RenderBackend,
        hit: ToolbarHit,
        rect: Rect,
        ink: Color,
    ) {
        glyphs::paint(backend, hit, rect, ink, self.light_appearance());
    }

    /// Preserve the slot order in a short window, with smaller gaps and
    /// targets instead of sending the bottom button out of the viewport.
    fn band(&self, rect: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
        let scale = rect.size.y / self.intrinsic_height();
        Rect::xywh(rect.origin.x + x, rect.origin.y + y * scale, w, h * scale)
    }

    fn intrinsic_height(&self) -> f32 {
        self.bands().last().map_or(HEIGHT, |&(y, h)| y + h)
    }

    fn bands(&self) -> &[(f32, f32)] {
        if !self.comments_available {
            &BUNDLE_BANDS
        } else if self.read_only_canvas {
            &REVIEW_BANDS
        } else {
            &EDIT_BANDS
        }
    }

    // One copy for paint, hit-test and accessibility in the Web bundle.
    #[cfg_attr(target_arch = "wasm32", inline(never))]
    fn slots(&self, rect: Rect) -> [Slot; TOOL_COUNT + 4] {
        use ToolbarAction::*;
        use ToolbarHit::{Action, ToggleMoveTools, ToggleShapePicker};
        let slot = |hit, y, h| Slot {
            hit,
            rect: self.band(rect, INSET, y, BUTTON, h),
        };
        if self.read_only_canvas {
            let review_tools = [
                ToolbarHit::Tool(Tool::Select),
                ToolbarHit::Tool(Tool::Hand),
                Action(ToggleComments),
                Action(ToggleVariablesPanel),
                Action(FindLayers),
            ];
            let count = if self.comments_available { 5 } else { 4 };
            return std::array::from_fn(|i| match i {
                i if i < count => {
                    let index = i + usize::from(!self.comments_available && i >= 2);
                    let y = INSET + i as f32 * (BUTTON + INSET);
                    slot(review_tools[index], y, BUTTON)
                }
                i if i == count => slot(Action(CommandPalette), self.bands()[1].0 + INSET, BUTTON),
                _ => Slot {
                    hit: ToolbarHit::Tool(Tool::Select),
                    rect: Rect::ZERO,
                },
            });
        }
        let shape = main_shape_tool(self.ui);
        let tools = [
            ToolbarHit::Tool(self.ui.editor_menus.selection_tool(self.active)),
            ToolbarHit::Tool(shape),
            ToolbarHit::Tool(Tool::Pen),
            ToolbarHit::Tool(Tool::Text),
            ToolbarHit::Tool(Tool::Frame),
            Action(ToggleComments),
            ToolbarHit::Tool(Tool::Hand),
            Action(ToggleVariablesPanel),
            Action(FindLayers),
        ];
        let top = TOOLBAR_WIDTH + GAP + INSET;
        std::array::from_fn(|i| match i {
            0 => slot(Action(ToggleSidebar), INSET, BUTTON),
            2 => slot(ToggleMoveTools, top + BUTTON, DISCLOSURE),
            4 => slot(
                ToggleShapePicker,
                top + BUTTON * 2.0 + INSET + DISCLOSURE,
                DISCLOSURE,
            ),
            i if i == TOOL_COUNT + 3 => slot(
                Action(CommandPalette),
                HEIGHT - TOOLBAR_WIDTH + INSET,
                BUTTON,
            ),
            i => {
                let j = if i == 1 {
                    0
                } else if i == 3 {
                    1
                } else {
                    i - 3
                };
                let y = top
                    + j as f32 * (BUTTON + INSET)
                    + if j > 0 { DISCLOSURE } else { 0.0 }
                    + if j > 1 { DISCLOSURE } else { 0.0 };
                slot(tools[j], y, BUTTON)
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
        if self.read_only_canvas {
            Rect::ZERO
        } else {
            self.slots(rect)[4].rect
        }
    }

    pub fn main_shape_rect(&self, rect: Rect) -> Rect {
        if self.read_only_canvas {
            Rect::ZERO
        } else {
            self.slots(rect)[3].rect
        }
    }

    pub fn move_disclosure_rect(&self, rect: Rect) -> Rect {
        if self.read_only_canvas {
            Rect::ZERO
        } else {
            self.slots(rect)[2].rect
        }
    }

    pub fn sidebar_button_rect(&self, rect: Rect) -> Rect {
        if self.read_only_canvas {
            Rect::ZERO
        } else {
            self.slots(rect)[0].rect
        }
    }

    pub fn hit_test(&self, rect: Rect, point: Point2D) -> Option<ToolbarHit> {
        let slots = self.slots(rect);
        // At the split seam the chevron owns its top edge, including in
        // compressed windows where the scaled offsets can round differently.
        if !self.read_only_canvas {
            for slot in [slots[2], slots[4]] {
                if slot.contains(point) {
                    return Some(slot.hit);
                }
            }
        }
        slots
            .into_iter()
            .find(|slot| slot.contains(point))
            .map(|slot| slot.hit)
    }

    pub(super) fn menu_focus(hit: ToolbarHit) -> Option<MenuFocus> {
        match hit {
            ToolbarHit::Tool(Tool::Scale) => Some(MenuFocus::RailTool(Tool::Select)),
            ToolbarHit::Tool(Tool::Rect | Tool::Ellipse | Tool::Polygon | Tool::Line) => {
                Some(MenuFocus::MainShape)
            }
            ToolbarHit::Tool(tool) => Some(MenuFocus::RailTool(tool)),
            ToolbarHit::ToggleShapePicker => Some(MenuFocus::Primitives),
            ToolbarHit::ToggleMoveTools => Some(MenuFocus::MoveTools),
            ToolbarHit::Action(
                action @ (ToolbarAction::ToggleComments | ToolbarAction::ToggleVariablesPanel),
            ) => Some(MenuFocus::RailAction(action)),
            // Sidebar and navigation already own their semantic controls.
            ToolbarHit::Action(_) => None,
        }
    }

    pub(super) fn menu_controls(
        &self,
        rect: Rect,
    ) -> impl Iterator<Item = (MenuFocus, ToolbarHit, Rect)> {
        self.slots(rect)
            .into_iter()
            .filter(|slot| slot.rect.size.y > 0.0)
            .filter_map(|slot| Some((Self::menu_focus(slot.hit)?, slot.hit, slot.rect)))
    }

    pub(super) fn navigation_action_rect(&self, rect: Rect, action: ToolbarAction) -> Option<Rect> {
        self.slots(rect)
            .into_iter()
            .find(|slot| slot.hit == ToolbarHit::Action(action))
            .map(|slot| slot.rect)
    }

    pub fn owns_surface(&self, rect: Rect, point: Point2D) -> bool {
        self.bands()
            .iter()
            .any(|&(y, h)| self.band(rect, 0.0, y, TOOLBAR_WIDTH, h).contains(point))
    }

    pub fn consumes_press(&self, rect: Rect, point: Point2D) -> bool {
        if self.read_only_canvas {
            self.owns_surface(rect, point)
        } else {
            rect.contains(point)
        }
    }

    pub(super) fn active_slot(&self, hit: ToolbarHit) -> bool {
        use op_editor_core::toolbar_state::EditorNavigationView;
        match hit {
            ToolbarHit::Tool(tool) => tool == self.active && !self.ui.comments.mode,
            ToolbarHit::ToggleShapePicker => {
                self.ui.shape_picker.open && !self.ui.editor_menus.closing(MenuKind::Primitives)
            }
            ToolbarHit::ToggleMoveTools => {
                self.ui.editor_menus.move_tools_open
                    && !self.ui.editor_menus.closing(MenuKind::MoveTools)
            }
            ToolbarHit::Action(ToolbarAction::ToggleVariablesPanel) => self.ui.variables_panel_open,
            ToolbarHit::Action(ToolbarAction::ToggleComments) => self.ui.comments.mode,
            ToolbarHit::Action(ToolbarAction::FindLayers) => {
                self.ui.editor_navigation.view == Some(EditorNavigationView::Layers)
            }
            ToolbarHit::Action(ToolbarAction::CommandPalette) => {
                self.ui.editor_navigation.view == Some(EditorNavigationView::Commands)
            }
            _ => false,
        }
    }

    pub(super) fn label(&self, hit: ToolbarHit) -> Option<(&'static str, Option<&'static str>)> {
        let (key, shortcut) = match hit {
            ToolbarHit::Tool(Tool::Select) => ("editorRail.move", Some("V")),
            ToolbarHit::Tool(Tool::Scale) => ("editorRail.scale", Some("K")),
            ToolbarHit::Tool(Tool::Rect) => ("shapes.rectangle", Some("R")),
            ToolbarHit::Tool(Tool::Ellipse) => ("shapes.ellipse", Some("O")),
            ToolbarHit::Tool(Tool::Line) => ("shapes.line", Some("L")),
            ToolbarHit::Tool(Tool::Polygon) => ("shapes.polygon", Some("Y")),
            ToolbarHit::Tool(Tool::Pen) => ("shapes.pen", Some("P")),
            ToolbarHit::Tool(Tool::Text) => ("toolbar.text", Some("T")),
            ToolbarHit::Tool(Tool::Frame) => ("toolbar.frame", Some("F")),
            ToolbarHit::Tool(Tool::Hand) => ("toolbar.hand", Some("H")),
            ToolbarHit::ToggleShapePicker => ("editorRail.primitives", None),
            ToolbarHit::ToggleMoveTools => ("editorRail.moveTools", None),
            ToolbarHit::Action(ToolbarAction::ToggleSidebar) => ("editorRail.sidebar", None),
            ToolbarHit::Action(ToolbarAction::ToggleComments) => ("editorRail.comments", Some("C")),
            ToolbarHit::Action(ToolbarAction::ToggleVariablesPanel) => ("toolbar.variables", None),
            ToolbarHit::Action(ToolbarAction::FindLayers) => ("editorRail.findLayers", None),
            ToolbarHit::Action(ToolbarAction::CommandPalette) => ("editorRail.commands", None),
            _ => return None,
        };
        Some((translate(self.ui, key), shortcut))
    }
}

pub(super) fn paint_scale_glyph(backend: &mut dyn RenderBackend, rect: Rect, ink: Color) {
    // This particular path is shared by the two rail palettes and the inspector.
    glyphs::paint(backend, ToolbarHit::Tool(Tool::Scale), rect, ink, false);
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

pub(super) fn main_shape_tool(ui: &EditorUiState) -> Tool {
    match ui.shape_tool {
        t @ (Tool::Rect | Tool::Ellipse | Tool::Polygon | Tool::Line) => t,
        _ => Tool::Rect,
    }
}

/// A stroke wholly inside the shared slot instead of straddling its hit box.
pub(super) fn paint_hairline(
    backend: &mut dyn RenderBackend,
    rect: Rect,
    radius: f32,
    color: Color,
) {
    if rect.size.min_element() > 1.0 {
        backend.stroke_round_rect(
            Rect {
                origin: rect.origin + Point2D::splat(0.5),
                size: rect.size - Point2D::ONE,
            },
            (radius - 0.5).max(0.0),
            color,
            1.0,
        );
    }
}

impl Widget for Toolbar<'_> {
    fn id(&self) -> WidgetId {
        WidgetId::new(3000)
    }

    fn layout(&self, _cx: &LayoutCx) -> LayoutBox {
        LayoutBox {
            rect: Rect::xywh(0.0, 0.0, TOOLBAR_WIDTH, self.intrinsic_height()),
        }
    }

    fn paint(&self, cx: &mut PaintCx<'_>, rect: Rect) {
        let light = self.light_appearance();
        // Measured DPR 2 swatches for this chrome, not a global panel palette.
        let (surface, border, foreground, sidebar_ink, wash, selected, selection_border) = if light
        {
            let body = Color::rgb_u8(250, 250, 250);
            (
                body,
                LIGHT_OUTLINE,
                Color::rgb_u8(39, 39, 42),
                Color::rgb_u8(2, 2, 2),
                Color::rgba_u8(2, 2, 2, 0.05),
                body,
                LIGHT_OUTLINE,
            )
        } else {
            (
                Color::rgb_u8(39, 39, 42),
                Color::rgb_u8(55, 57, 63),
                Color::rgb_u8(244, 244, 245),
                Color::rgb_u8(200, 200, 200),
                Color::rgba_u8(200, 200, 200, 0.1),
                Color::rgb_u8(46, 46, 50),
                Color::rgb_u8(63, 63, 70),
            )
        };
        for &(y, h) in self.bands() {
            let band = self.band(rect, 0.0, y, TOOLBAR_WIDTH, h);
            let radius = band.size.min_element() / 2.0;
            cx.backend.fill_round_rect(band, radius, surface);
            paint_hairline(cx.backend, band, radius, border);
        }

        let mut tooltip_slot = None;
        for slot in self.slots(rect) {
            if slot.rect.size.y <= 0.0 {
                continue;
            }
            let target = toolbar_hover(slot.hit);
            let hovered = self.hover == Some(target);
            let pressed = self.pressed == Some(target);
            let active = self.active_slot(slot.hit);
            let disclosure = matches!(
                slot.hit,
                ToolbarHit::ToggleShapePicker | ToolbarHit::ToggleMoveTools
            );
            let radius = slot.rect.size.min_element() / 2.0;
            if active && !disclosure {
                let fill = if light && hovered {
                    LIGHT_SELECTED_HOVER
                } else {
                    selected
                };
                cx.backend.fill_round_rect(slot.rect, radius, fill);
                paint_hairline(cx.backend, slot.rect, radius, selection_border);
            }
            let sidebar = slot.hit == ToolbarHit::Action(ToolbarAction::ToggleSidebar);
            let amount = if sidebar {
                self.ui.editor_chrome_motion.hover(ChromeHover::Sidebar)
            } else {
                let visible = if disclosure {
                    hovered || active
                } else {
                    hovered && !active
                };
                u8::from(visible) as f32
            };
            let opacity = if pressed { 1.8 } else { amount };
            if opacity > 0.0 {
                let feedback = if light && disclosure && active && !pressed {
                    LIGHT_SELECTED_HOVER
                } else {
                    wash.with_alpha(wash.a * opacity)
                };
                cx.backend.fill_round_rect(slot.rect, radius, feedback);
            }
            let ink = if sidebar && light {
                sidebar_ink
            } else if sidebar && !pressed {
                super::button::blend_feedback_ink(sidebar_ink, foreground, amount)
            } else {
                foreground
            };
            use op_editor_core::editor_ui_state::editor_chrome_motion::ChromeControl;
            if sidebar
                && self.ui.editor_chrome_motion.keyboard_focus == Some(ChromeControl::Sidebar)
            {
                crate::workspace_accessibility::paint_focus(
                    cx.backend,
                    slot.rect,
                    16.0,
                    &self.theme,
                );
            }
            let focused = Self::menu_focus(slot.hit)
                .is_some_and(|focus| Some(&focus) == self.ui.editor_menus.returned_focus.as_ref());
            if focused {
                crate::workspace_accessibility::paint_focus(
                    cx.backend,
                    slot.rect,
                    radius,
                    &self.theme,
                );
            }
            self.paint_glyph(cx.backend, slot.hit, slot.rect, ink);
            if hovered && !pressed {
                tooltip_slot = Some(slot);
            }
        }
        if let Some(slot) = tooltip_slot {
            if !self.ui.shape_picker.open
                && !self.ui.editor_menus.move_tools_open
                && self.ui.editor_navigation.view.is_none()
            {
                if let Some((label, shortcut)) = self.label(slot.hit) {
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
#[path = "toolbar_light_tests.rs"]
mod light_tests;

#[cfg(test)]
#[path = "toolbar_viewer_tests.rs"]
mod viewer_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accessibility_regions::{editor_tree_update, RegionPlacement};
    use crate::layout_scene::LayoutScene;
    use crate::widgets::editor_menus::{self, Effect};
    use crate::widgets::host_canvas_geometry as geometry;
    use crate::widgets::{test_capture_backend::CaptureBackend, LayerPanel};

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
        let shape = toolbar.slots(rect)[3];
        assert_eq!(
            toolbar.hit_test(rect, center(shape.rect)),
            Some(ToolbarHit::Tool(Tool::Ellipse))
        );
        assert_eq!(toolbar.slots(rect)[5].hit, ToolbarHit::Tool(Tool::Pen));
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
        let trigger = toolbar.primitives_disclosure_rect(rect);
        assert_eq!(
            toolbar.hit_test(rect, Point2D::new(center(trigger).x, trigger.origin.y)),
            Some(ToolbarHit::ToggleShapePicker)
        );
    }

    #[test]
    fn r80_shared_rail_slots_expose_only_real_controls_and_paint_their_states() {
        for (w, h, rail_y) in [(1298.0, 1029.0, 312.5), (820.0, 900.0, 248.0)] {
            for (sidebar, rail_x) in [(true, 394.0), (false, 8.0)] {
                let mut state = EditorState::new();
                state.editor_ui.home.hide();
                state.editor_ui.sidebar_open = sidebar;
                state
                    .editor_ui
                    .set_host_locale_override(Some(op_i18n::Locale::EnUs));
                let rail = geometry::toolbar_rect_for(&state, w, h);
                assert_eq!(rail, Rect::xywh(rail_x, rail_y, 36.0, 404.0));
                let toolbar = Toolbar::for_editor(&state);
                let panel = LayerPanel::from_editor(&state);
                let scene = LayoutScene {
                    pages: Vec::new(),
                    active_page_index: 0,
                };
                let semantic = editor_tree_update(
                    &state,
                    &scene,
                    &panel,
                    0,
                    RegionPlacement {
                        viewport_width: w,
                        viewport_height: h,
                        ai_chat_rect: None,
                        chat_owner: 0,
                        status_bar_rect: None,
                        slides_rail: None,
                        dashboard_trigger: Rect::ZERO,
                        file_menu_trigger: Rect::ZERO,
                    },
                );
                let mut backend = CaptureBackend::default();
                toolbar.paint(
                    &mut PaintCx {
                        backend: &mut backend,
                    },
                    rail,
                );
                assert_eq!(
                    backend.round_fills[0],
                    (
                        Rect::xywh(rail_x, rail_y, 36.0, 36.0),
                        18.0,
                        Color::rgb_u8(39, 39, 42)
                    )
                );

                let labels = [
                    "Sidebar",
                    "Move",
                    "Move Tools",
                    "Rectangle",
                    "Primitives",
                    "Pen",
                    "Text",
                    "Frame",
                    "Comment mode",
                    "Hand",
                    "Variables",
                    "Find layers",
                    "Command palette",
                ];
                for ((slot, label), y) in toolbar.slots(rail).into_iter().zip(labels).zip([
                    4.0, 48.0, 76.0, 92.0, 120.0, 136.0, 168.0, 200.0, 232.0, 264.0, 296.0, 328.0,
                    372.0,
                ]) {
                    let height = if matches!(label, "Primitives" | "Move Tools") {
                        12.0
                    } else {
                        28.0
                    };
                    let expect = Rect::xywh(rail_x + 4.0, rail_y + y, 28.0, height);
                    assert_eq!(slot.rect, expect);
                    assert_eq!(toolbar.hit_test(rail, center(expect)), Some(slot.hit));
                    let (_, node) = semantic
                        .nodes
                        .iter()
                        .find(|(_, n)| {
                            n.role() == accesskit::Role::Button && n.label() == Some(label)
                        })
                        .unwrap_or_else(|| panic!("missing semantic rail control {label}"));
                    assert_eq!(
                        node.bounds(),
                        Some(accesskit::Rect::new(
                            expect.origin.x.into(),
                            expect.origin.y.into(),
                            (expect.origin.x + expect.size.x).into(),
                            (expect.origin.y + expect.size.y).into(),
                        ))
                    );
                    if label == "Move" {
                        assert_eq!(node.toggled(), Some(accesskit::Toggled::True));
                        assert_eq!(node.keyboard_shortcut(), Some("V"));
                        assert!(backend.round_fills.contains(&(
                            expect,
                            14.0,
                            Color::rgb_u8(46, 46, 50)
                        )));
                    }
                    if matches!(label, "Frame" | "Variables" | "Primitives" | "Move Tools") {
                        let size = height.min(16.0);
                        let at = center(expect) - Point2D::splat(size * 0.5);
                        assert!(backend.svg_strokes.iter().any(
                            |(_, origin, scale, ink, stroke)| (*origin, *scale, *ink, *stroke)
                                == (at, size, Color::rgb_u8(244, 244, 245), 1.0)
                        ));
                    }
                }
                let disclosure = Point2D::new(rail_x + 18.0, rail_y + 82.0);
                assert!(toolbar.owns_surface(rail, disclosure));
                assert_eq!(
                    toolbar.hit_test(rail, disclosure),
                    Some(ToolbarHit::ToggleMoveTools)
                );
            }
        }
    }

    #[test]
    fn move_tools_uses_keyboard_and_returns_to_the_real_disclosure() {
        let mut state = EditorState::new();
        state.editor_ui.home.hide();
        state.editor_ui.reduced_motion = true;
        let panel = LayerPanel::from_editor(&state);
        let size = (820.0, 900.0);
        let trigger = editor_menus::MOVE_TOOLS_TRIGGER_ID;
        assert!(matches!(
            editor_menus::accessibility_action(&mut state, &panel, size, trigger, false, 0),
            Some(Effect::Handled)
        ));
        assert!(editor_menus::move_tools::open(&state));
        assert_eq!(
            editor_menus::keyboard(&mut state, "End", (false, false, false), 0),
            Some(Effect::Handled)
        );
        assert_eq!(
            editor_menus::keyboard(&mut state, "Enter", (false, false, false), 0),
            Some(Effect::Tool(Tool::Scale))
        );
        assert_eq!(
            state.editor_ui.editor_menus.returned_focus,
            Some(MenuFocus::MoveTools)
        );
        assert!(!editor_menus::move_tools::open(&state));
        op_editor_core::host_keyboard_transitions::set_active_tool(&mut state, Tool::Scale);
        op_editor_core::host_keyboard_transitions::set_active_tool(&mut state, Tool::Rect);
        let bar = Toolbar::for_editor(&state);
        let rail = geometry::toolbar_rect_for(&state, size.0, size.1);
        assert_eq!(bar.slots(rail)[1].hit, ToolbarHit::Tool(Tool::Scale));
        assert!(!bar.active_slot(ToolbarHit::Tool(Tool::Scale)));
    }

    #[test]
    fn r80_rail_focus_uses_existing_tool_and_toggle_effects() {
        let mut state = EditorState::new();
        state.editor_ui.home.hide();
        let panel = LayerPanel::from_editor(&state);
        let size = (820.0, 900.0);
        assert!(matches!(
            editor_menus::accessibility_action(&mut state, &panel, size, 71_004, true, 0),
            Some(Effect::Handled)
        ));
        assert_eq!(
            state.editor_ui.editor_menus.returned_focus,
            Some(MenuFocus::RailTool(Tool::Select))
        );
        assert!(matches!(
            editor_menus::keyboard(&mut state, "Enter", (false, false, false), 0),
            Some(Effect::Tool(Tool::Select))
        ));
        assert!(editor_menus::keyboard(&mut state, "k", (false, false, false), 0).is_none());
        assert!(matches!(
            editor_menus::accessibility_action(&mut state, &panel, size, 71_009, false, 0),
            Some(Effect::RailAction(ToolbarAction::ToggleComments))
        ));
        assert!(matches!(
            editor_menus::accessibility_action(&mut state, &panel, size, 71_010, false, 0),
            Some(Effect::RailAction(ToolbarAction::ToggleVariablesPanel))
        ));
    }
}
