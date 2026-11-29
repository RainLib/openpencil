//! Fixed-width canvas zoom controls and the OpenPencil timeline shortcut.

use crate::theme::Theme;
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::{LayoutBox, LayoutCx, PaintCx, Widget, WidgetId};
use crate::{Point2D, Rect, RenderBackend, TextLayout};
use op_editor_core::editor_ui_state::editor_chrome_motion::ChromeHover;
use op_editor_core::{ButtonPressTarget, EditorState, StatusBarButton};

const BUTTON: f32 = 28.0;
const GAP: f32 = 4.0;
const ZOOM_INSET_X: f32 = 2.0;
const LABEL: f32 = 44.0;
const ICON: f32 = 14.0;
pub const STATUS_BAR_WIDTH: f32 = (BUTTON + GAP + ZOOM_INSET_X) * 2.0 + LABEL;
pub const STATUS_BAR_HEIGHT: f32 = 32.0;

pub fn status_bar_width(state: &EditorState) -> f32 {
    STATUS_BAR_WIDTH
        + if super::host_canvas_geometry::motion_timeline_available(state) {
            BUTTON + GAP
        } else {
            0.0
        }
}

pub struct StatusBar {
    pub id: WidgetId,
    pub zoom_percent: u32,
    pub theme: Theme,
    pub hover: Option<StatusBarButton>,
    pub pressed: Option<StatusBarButton>,
    pub timeline: Option<bool>,
    workspace_capsule: bool,
    zoom_menu_open: bool,
    zoom_hover_amount: f32,
}

impl StatusBar {
    /// The floating composer sits over zoom controls whenever the two bands
    /// intersect. The sidebar and every other chat surface keep their old tier.
    pub fn paint_editor_layer(
        state: &EditorState,
        backend: &mut dyn RenderBackend,
        rect: Option<Rect>,
        before_chat: bool,
    ) {
        if before_chat == super::editor_workspace::canvas_composer_visible(state) {
            if let Some(rect) = rect {
                Self::for_editor(state).paint(&mut PaintCx { backend }, rect);
            }
        }
    }

    pub fn editor_pointer(
        state: &EditorState,
        rect: Rect,
        point: Point2D,
        (width, height): (f32, f32),
        blocked: bool,
    ) -> (bool, Option<StatusBarButton>) {
        let owns = !blocked
            && rect.contains(point)
            && !super::editor_workspace::canvas_composer_rect(state, width, height)
                .is_some_and(|dock| dock.contains(point));
        (
            owns,
            owns.then(|| Self::for_editor(state).control_at(rect, point))
                .flatten(),
        )
    }

    pub(super) fn press_editor(
        state: &mut EditorState,
        rect: Option<Rect>,
        point: Point2D,
        viewport: (f32, f32),
    ) -> Option<StatusBarButton> {
        let button = Self::editor_pointer(state, rect?, point, viewport, false).1?;
        state.editor_ui.pressed_button = Some(ButtonPressTarget::StatusBar(button));
        Some(button)
    }

    pub fn new() -> Self {
        Self {
            id: WidgetId::new(6000),
            zoom_percent: 100,
            theme: Theme::dark(),
            hover: None,
            pressed: None,
            timeline: None,
            workspace_capsule: false,
            zoom_menu_open: false,
            zoom_hover_amount: 0.0,
        }
    }

    pub fn with_zoom(zoom_percent: u32) -> Self {
        Self {
            zoom_percent,
            ..Self::new()
        }
    }

    pub fn for_editor(state: &EditorState) -> Self {
        Self {
            zoom_percent: ((state.viewport.zoom * 100.0).round() as u32).max(1),
            theme: super::editor_state_ext::theme_for(&state.editor_ui),
            hover: state.editor_ui.statusbar_hover,
            pressed: match state.editor_ui.pressed_button {
                Some(ButtonPressTarget::StatusBar(button)) => Some(button),
                _ => None,
            },
            timeline: super::host_canvas_geometry::motion_timeline_available(state)
                .then_some(state.editor_ui.motion_timeline.open),
            workspace_capsule: super::editor_workspace::active(state),
            zoom_menu_open: matches!(
                state.editor_ui.editor_navigation.view,
                Some(op_editor_core::toolbar_state::EditorNavigationView::Zoom)
            ),
            zoom_hover_amount: state
                .editor_ui
                .editor_chrome_motion
                .hover(ChromeHover::Zoom),
            ..Self::new()
        }
    }

    fn slots(&self, rect: Rect) -> impl Iterator<Item = (StatusBarButton, Rect)> {
        use StatusBarButton::*;
        let x = rect.origin.x + rect.size.x - STATUS_BAR_WIDTH + ZOOM_INSET_X;
        let y = rect.origin.y + (STATUS_BAR_HEIGHT - BUTTON) * 0.5;
        let timeline = self.timeline.is_some();
        [
            (ZoomOut, Rect::xywh(x, y, BUTTON, BUTTON)),
            (ZoomMenu, Rect::xywh(x + BUTTON + GAP, y + 2.0, LABEL, 24.0)),
            (
                ZoomIn,
                Rect::xywh(x + BUTTON + LABEL + GAP * 2.0, y, BUTTON, BUTTON),
            ),
            (Timeline, Rect::xywh(x - BUTTON - GAP, y, BUTTON, BUTTON)),
        ]
        .into_iter()
        .filter(move |(button, _)| *button != Timeline || timeline)
    }

    pub fn control_at(&self, rect: Rect, point: Point2D) -> Option<StatusBarButton> {
        if !rect.contains(point) {
            return None;
        }
        self.slots(rect)
            .find_map(|(button, slot)| slot.contains(point).then_some(button))
    }

    pub(crate) fn control_rect(&self, rect: Rect, target: StatusBarButton) -> Option<Rect> {
        self.slots(rect)
            .find_map(|(button, slot)| (button == target).then_some(slot))
    }
}

impl Default for StatusBar {
    fn default() -> Self {
        Self::new()
    }
}

impl Widget for StatusBar {
    fn id(&self) -> WidgetId {
        self.id
    }

    fn layout(&self, _cx: &LayoutCx) -> LayoutBox {
        let width = STATUS_BAR_WIDTH
            + if self.timeline.is_some() {
                BUTTON + GAP
            } else {
                0.0
            };
        LayoutBox {
            rect: Rect::xywh(0.0, 0.0, width, STATUS_BAR_HEIGHT),
        }
    }

    fn paint(&self, cx: &mut PaintCx<'_>, rect: Rect) {
        use StatusBarButton::*;
        if self.workspace_capsule {
            let (surface, edge) = super::editor_workspace::capsule_colors(&self.theme);
            let bounds = Rect::xywh(
                rect.origin.x + rect.size.x - STATUS_BAR_WIDTH,
                rect.origin.y,
                STATUS_BAR_WIDTH,
                rect.size.y,
            );
            super::editor_workspace::paint_capsule(cx.backend, bounds, surface, edge);
        }
        for (button, slot) in self.slots(rect) {
            let active = (button == ZoomMenu && self.zoom_menu_open)
                || (button == Timeline && self.timeline == Some(true));
            let radius = if button == ZoomMenu { 18.0 } else { 7.0 };
            if active {
                cx.backend
                    .fill_round_rect(slot, radius, self.theme.row_selected);
            }
            let pressed = self.pressed == Some(button);
            if button == ZoomMenu {
                super::button::paint_hover_amount(
                    cx.backend,
                    &self.theme,
                    slot,
                    radius,
                    self.zoom_hover_amount,
                    pressed,
                );
            } else {
                super::button::paint_button_feedback_wash(
                    cx.backend,
                    &self.theme,
                    slot,
                    radius,
                    self.hover == Some(button),
                    pressed,
                );
            }
            let icon = match button {
                ZoomOut => Icon::Minus,
                ZoomIn => Icon::Plus,
                Timeline => Icon::Film,
                ZoomMenu => {
                    let value = format!("{}%", self.zoom_percent);
                    let size = 12.0;
                    let font = "monospace";
                    let w = cx.backend.measure_text_family(&value, size, font);
                    let label = TextLayout::single_run(
                        &value,
                        font,
                        size,
                        self.theme.foreground.to_jian(),
                        Point2D::ZERO,
                    );
                    cx.backend.draw_text(
                        &label,
                        Point2D::new(
                            slot.origin.x + ((slot.size.x - w) * 0.5).max(0.0),
                            jian_widgets::centered_text_baseline_y(slot, size),
                        ),
                    );
                    continue;
                }
            };
            draw_icon(
                cx.backend,
                icon,
                slot.origin + Point2D::splat((BUTTON - ICON) / 2.0),
                ICON,
                self.theme.foreground,
                1.35,
            );
        }
    }

    fn access_node(&self) -> accesskit::Node {
        let mut node = accesskit::Node::new(accesskit::Role::Group);
        node.set_label("Zoom controls");
        node
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_is_interactive_and_hit_targets_are_stable_at_any_zoom() {
        let rect = Rect::xywh(10.0, 20.0, STATUS_BAR_WIDTH, STATUS_BAR_HEIGHT);
        for zoom in [10, 100, 800] {
            let bar = StatusBar::with_zoom(zoom);
            for (button, slot) in bar.slots(rect) {
                assert_eq!(
                    bar.control_at(rect, slot.origin + slot.size / 2.0),
                    Some(button)
                );
            }
            assert_eq!(
                bar.control_at(rect, rect.origin + rect.size / 2.0),
                Some(StatusBarButton::ZoomMenu)
            );
        }
    }
}
