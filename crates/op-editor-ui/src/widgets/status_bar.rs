//! Fixed-width canvas zoom controls and the OpenPencil timeline shortcut.

use crate::theme::Theme;
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::{LayoutBox, LayoutCx, PaintCx, Widget, WidgetId};
use crate::{Point2D, Rect, TextLayout};
use op_editor_core::{ButtonPressTarget, EditorState, StatusBarButton};

const BUTTON: f32 = 28.0;
const GAP: f32 = 4.0;
const LABEL: f32 = 44.0;
const ICON: f32 = 14.0;
pub const STATUS_BAR_WIDTH: f32 = BUTTON * 2.0 + GAP * 2.0 + LABEL;
pub const STATUS_BAR_HEIGHT: f32 = BUTTON;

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
    zoom_menu_open: bool,
}

impl StatusBar {
    pub fn new() -> Self {
        Self {
            id: WidgetId::new(6000),
            zoom_percent: 100,
            theme: Theme::dark(),
            hover: None,
            pressed: None,
            timeline: None,
            zoom_menu_open: false,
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
            zoom_menu_open: matches!(
                state.editor_ui.editor_navigation.view,
                Some(op_editor_core::toolbar_state::EditorNavigationView::Zoom)
            ),
            ..Self::new()
        }
    }

    fn slots(&self, rect: Rect) -> impl Iterator<Item = (StatusBarButton, Rect)> {
        use StatusBarButton::*;
        let x = rect.origin.x + rect.size.x - STATUS_BAR_WIDTH;
        let y = rect.origin.y;
        let timeline = self.timeline.is_some();
        [
            (ZoomOut, Rect::xywh(x, y, BUTTON, BUTTON)),
            (ZoomMenu, Rect::xywh(x + BUTTON + GAP, y, LABEL, BUTTON)),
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
        for (button, slot) in self.slots(rect) {
            let active = (button == ZoomMenu && self.zoom_menu_open)
                || (button == Timeline && self.timeline == Some(true));
            if active {
                cx.backend
                    .fill_round_rect(slot, 7.0, self.theme.row_selected);
            }
            super::button::paint_button_feedback_wash(
                cx.backend,
                &self.theme,
                slot,
                7.0,
                self.hover == Some(button),
                self.pressed == Some(button),
            );
            let icon = match button {
                ZoomOut => Icon::Minus,
                ZoomIn => Icon::Plus,
                Timeline => Icon::Film,
                ZoomMenu => {
                    let value = format!("{}%", self.zoom_percent);
                    let size = 11.0;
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
