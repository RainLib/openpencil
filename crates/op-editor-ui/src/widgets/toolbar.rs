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
const TOOL_COUNT: usize = 11;
const COLUMN_HEIGHT: f32 =
    INSET * 2.0 + TOOL_COUNT as f32 * BUTTON + (TOOL_COUNT - 1) as f32 * INSET + DISCLOSURE * 2.0;
const HEIGHT: f32 = TOOLBAR_WIDTH * 2.0 + GAP * 2.0 + COLUMN_HEIGHT;
const EDIT_BANDS: [(f32, f32); 3] = [
    (0.0, TOOLBAR_WIDTH),
    (TOOLBAR_WIDTH + GAP, COLUMN_HEIGHT),
    (HEIGHT - TOOLBAR_WIDTH, TOOLBAR_WIDTH),
];
const BROWSER_ROW: f32 = BUTTON + INSET;
const EDIT_BANDS_WITHOUT_BROWSER: [(f32, f32); 3] = [
    (0.0, TOOLBAR_WIDTH),
    (TOOLBAR_WIDTH + GAP, COLUMN_HEIGHT - BROWSER_ROW),
    (HEIGHT - TOOLBAR_WIDTH - BROWSER_ROW, TOOLBAR_WIDTH),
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
    browser_available: bool,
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
            browser_available: op_editor_core::browser_layer::authoring_available(state),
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
        let top = self.bands()[0].0;
        Rect::xywh(
            rect.origin.x + x,
            rect.origin.y + (y - top) * scale,
            w,
            h * scale,
        )
    }

    fn intrinsic_height(&self) -> f32 {
        let bands = self.bands();
        let (y, h) = bands[bands.len() - 1];
        y + h - bands[0].0
    }

    fn hides_sidebar_circle(&self) -> bool {
        super::top_bar_commands::desktop_style(self.ui)
    }

    fn bands(&self) -> &[(f32, f32)] {
        if !self.comments_available {
            &BUNDLE_BANDS
        } else if self.read_only_canvas {
            &REVIEW_BANDS
        } else {
            let bands = if self.browser_available {
                &EDIT_BANDS
            } else {
                &EDIT_BANDS_WITHOUT_BROWSER
            };
            // On desktop the top bar owns the sidebar action. Center the
            // remaining visible rail and palette together.
            &bands[usize::from(self.hides_sidebar_circle())..]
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
            ToolbarHit::Tool(Tool::Note),
            ToolbarHit::Tool(Tool::Browser),
            ToolbarHit::Tool(Tool::Hand),
            Action(ToggleComments),
            Action(ToggleVariablesPanel),
            Action(FindLayers),
        ];
        let count = TOOL_COUNT - usize::from(!self.browser_available);
        let top = TOOLBAR_WIDTH + GAP + INSET;
        std::array::from_fn(|i| match i {
            0 if self.hides_sidebar_circle() => Slot {
                hit: Action(ToggleSidebar),
                rect: Rect::ZERO,
            },
            0 => slot(Action(ToggleSidebar), INSET, BUTTON),
            2 => slot(ToggleMoveTools, top + BUTTON, DISCLOSURE),
            4 => slot(
                ToggleShapePicker,
                top + BUTTON * 2.0 + INSET + DISCLOSURE,
                DISCLOSURE,
            ),
            i if i == count + 3 => slot(
                Action(CommandPalette),
                self.bands().last().expect("command palette band").0 + INSET,
                BUTTON,
            ),
            i if i > count + 3 => Slot {
                hit: ToolbarHit::Tool(Tool::Select),
                rect: Rect::ZERO,
            },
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
                slot(
                    tools[j + usize::from(!self.browser_available && j >= 6)],
                    y,
                    BUTTON,
                )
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
            .find(|slot| slot.rect.size.y > 0.0 && slot.hit == ToolbarHit::Action(action))
            .map(|slot| slot.rect)
    }

    pub(super) fn surface_rects(&self, rect: Rect) -> impl Iterator<Item = Rect> + '_ {
        self.bands()
            .iter()
            .map(move |&(y, h)| self.band(rect, 0.0, y, TOOLBAR_WIDTH, h))
    }

    pub fn owns_surface(&self, rect: Rect, point: Point2D) -> bool {
        self.surface_rects(rect).any(|band| band.contains(point))
    }

    pub fn consumes_press(&self, rect: Rect, point: Point2D) -> bool {
        if self.read_only_canvas {
            self.owns_surface(rect, point)
        } else if self.hides_sidebar_circle() {
            let main = self.band(rect, 0.0, TOOLBAR_WIDTH + GAP, TOOLBAR_WIDTH, COLUMN_HEIGHT);
            point.y >= main.origin.y && rect.contains(point)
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
            ToolbarHit::Tool(Tool::Note) => ("editorRail.note", None),
            ToolbarHit::Tool(Tool::Browser) => ("editorRail.browser", None),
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
        for band in self.surface_rects(rect) {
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
#[path = "toolbar_tests.rs"]
mod tests;
