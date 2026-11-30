//! Shared Play chrome and deck framing in logical host pixels.
//!
//! The editor is not a backdrop to Play. The stage spans the viewport, with
//! controls positioned against it and no dependency on editor dock metrics.

use op_editor_core::{
    editor_ui_state::groups::PreviewState, preview_slideshow::SlideshowToolbarButton as Button,
    Viewport,
};

#[path = "presentation_accessibility.rs"]
pub mod accessibility;

use crate::{Color, Point2D, Rect, RenderBackend, Theme};

#[derive(Clone, Copy)]
pub struct PresentationShell {
    pub stage: Rect,
    deck: bool,
    touch: bool,
    routed: bool,
}

impl PresentationShell {
    pub fn new(w: f32, h: f32, deck: bool, touch: bool) -> Self {
        Self {
            stage: Rect::xywh(0.0, 0.0, w.max(0.0), h.max(0.0)),
            deck,
            touch,
            routed: false,
        }
    }

    pub fn with_routed_screens(mut self, available: bool) -> Self {
        self.routed = available && !self.deck;
        self
    }

    pub fn button_rects(self) -> impl Iterator<Item = (Button, Rect)> {
        let size: f32 = if self.touch { 44.0 } else { 28.0 };
        let gap = 4.0;
        let edge: f32 = 12.0;
        // Preserve semantic order, including on very small embed viewports.
        let slots = if self.routed { 5.0 } else { 4.0 };
        let size = size
            .min((self.stage.size.x - edge * 2.0 - (slots - 1.0) * gap) / slots)
            .min((self.stage.size.y - edge * 2.0) / 2.0)
            .max(0.0);
        let right = self.stage.size.x - edge - size;
        let bottom = self.stage.size.y - edge - size;
        let step = size + gap;
        let top = if self.deck { edge } else { bottom };
        let next = if self.routed { right - step } else { right };
        let previous = next - step;
        let replay = if self.routed {
            previous - step
        } else {
            right - step
        };
        [
            (Button::Exit, Rect::xywh(edge, top, size, size)),
            (Button::Fullscreen, Rect::xywh(right, top, size, size)),
            (
                Button::Zoom,
                Rect::xywh(right - 2.0 * step, bottom, size, size),
            ),
            (Button::Previous, Rect::xywh(previous, bottom, size, size)),
            (Button::Next, Rect::xywh(next, bottom, size, size)),
            (Button::Replay, Rect::xywh(replay, bottom, size, size)),
        ]
        .into_iter()
        .filter(move |(button, _)| {
            size > 0.0
                && match button {
                    Button::Exit | Button::Fullscreen => true,
                    Button::Replay => !self.deck,
                    Button::Previous | Button::Next => self.deck || self.routed,
                    _ => self.deck,
                }
        })
    }

    pub fn hit_test(self, point: Point2D) -> Option<Button> {
        self.button_rects()
            .find_map(|(button, rect)| rect.contains(point).then_some(button))
    }

    pub fn deck_camera(self, board: Rect, actual_size: bool) -> Option<(Viewport, Rect)> {
        self.deck_camera_at(board, if actual_size { 1.0 } else { 0.0 })
    }

    pub fn deck_camera_at(self, board: Rect, actual_amount: f32) -> Option<(Viewport, Rect)> {
        if !self.deck
            || self.stage.size.min_element() <= 0.0
            || !board.size.is_finite()
            || board.size.min_element() <= 0.0
        {
            return None;
        }
        // Wide stages use the reference's 40 px margin. Compact viewports
        // give more of their area to the slide, while preserving aspect.
        let inset = 40.0_f32.min(self.stage.size.min_element() * 0.10);
        let fit = ((self.stage.size - Point2D::splat(2.0 * inset)) / board.size).min_element();
        let zoom = match actual_amount {
            0.0 => fit,
            1.0 => 1.0,
            amount => fit + (1.0 - fit) * amount,
        };
        let size = board.size * zoom;
        let origin = (self.stage.size - size) * 0.5;
        let pan = origin - board.origin * zoom;
        Some((
            Viewport {
                pan_x: pan.x,
                pan_y: pan.y,
                zoom,
            },
            Rect { origin, size },
        ))
    }

    pub fn paint_stage(self, backend: &mut dyn RenderBackend, theme: &Theme, dark: bool) {
        backend.fill_rect(self.stage, stage_color(theme, dark));
    }

    /// Dim only the scene outside the active board. Four disjoint strips
    /// work on the same live scene without a second render or alpha layer.
    pub fn paint_context_mask(
        self,
        backend: &mut dyn RenderBackend,
        theme: &Theme,
        dark: bool,
        board: Rect,
        opacity: f32,
    ) {
        let w = self.stage.size.x;
        let h = self.stage.size.y;
        let lo = board.origin.clamp(Point2D::ZERO, self.stage.size);
        let hi = (board.origin + board.size).clamp(Point2D::ZERO, self.stage.size);
        let mut color = stage_color(theme, dark);
        color.a *= opacity;
        for strip in [
            Rect::xywh(0.0, 0.0, w, lo.y),
            Rect::xywh(0.0, hi.y, w, h - hi.y),
            Rect::xywh(0.0, lo.y, lo.x, hi.y - lo.y),
            Rect::xywh(hi.x, lo.y, w - hi.x, hi.y - lo.y),
        ] {
            if strip.size.min_element() > 0.0 {
                backend.fill_rect(strip, color);
            }
        }
    }

    pub fn paint_controls(
        self,
        backend: &mut dyn RenderBackend,
        preview: &PreviewState,
        theme: &Theme,
        fullscreen: bool,
        dark: bool,
    ) {
        for (button, rect) in self.button_rects() {
            let enabled = self.button_enabled(preview, button);
            let highlighted =
                preview.toolbar_hover == Some(button) || preview.toolbar_pressed == Some(button);
            let mut icon = theme.foreground;
            let wash = if highlighted && enabled {
                Some(theme.accent)
            } else if button == Button::Fullscreen && self.deck && dark {
                Some(Color {
                    r: 39.0 / 255.0,
                    g: 39.0 / 255.0,
                    b: 42.0 / 255.0,
                    a: 1.0,
                })
            } else if button == Button::Fullscreen || !self.deck {
                Some(theme.card)
            } else {
                None
            };
            if let Some(wash) = wash {
                backend.fill_round_rect(rect, 5.0, wash);
            }
            if preview.toolbar_focus == Some(button) {
                backend.stroke_round_rect(rect, 5.0, theme.primary, 1.5);
            }
            if !enabled {
                icon.a *= 0.42;
            }
            let center = rect.origin + rect.size * 0.5;
            paint_icon(
                backend,
                button,
                center,
                icon,
                fullscreen,
                preview.slideshow_zoom.actual_size(),
            );
        }
    }

    pub fn button_enabled(self, preview: &PreviewState, button: Button) -> bool {
        match button {
            Button::Previous | Button::Next => {
                self.routed || preview.slideshow.as_ref().is_some_and(|s| s.can_cycle())
            }
            _ => true,
        }
    }
}

fn stage_color(theme: &Theme, dark: bool) -> Color {
    if dark {
        Color {
            r: 24.0 / 255.0,
            g: 24.0 / 255.0,
            b: 27.0 / 255.0,
            a: 1.0,
        }
    } else {
        theme.canvas_surface
    }
}

fn paint_icon(
    backend: &mut dyn RenderBackend,
    button: Button,
    center: Point2D,
    color: Color,
    fullscreen: bool,
    actual_size: bool,
) {
    let mut line = |from: (f32, f32), to: (f32, f32)| {
        backend.stroke_line(
            center + Point2D::new(from.0, from.1),
            center + Point2D::new(to.0, to.1),
            color,
            1.5,
        );
    };
    match button {
        Button::Previous | Button::Next => {
            let dir = if button == Button::Previous {
                -1.0
            } else {
                1.0
            };
            line((-2.0 * dir, -5.0), (3.0 * dir, 0.0));
            line((3.0 * dir, 0.0), (-2.0 * dir, 5.0));
        }
        Button::Exit => {
            line((-4.5, -4.5), (4.5, 4.5));
            line((-4.5, 4.5), (4.5, -4.5));
        }
        Button::Fullscreen => {
            let (outer, inner) = if fullscreen { (2.0, 6.0) } else { (6.0, 2.0) };
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                line((x * outer, y * inner), (x * outer, y * outer));
                line((x * outer, y * outer), (x * inner, y * outer));
            }
        }
        Button::Zoom => {
            line((2.0, 2.0), (6.0, 6.0));
            line((-4.0, -1.0), (2.0, -1.0));
            if actual_size {
                line((-1.0, -4.0), (-1.0, 2.0));
            }
            backend.stroke_round_rect(
                Rect::xywh(center.x - 6.0, center.y - 6.0, 10.0, 10.0),
                5.0,
                color,
                1.5,
            );
        }
        Button::Replay => {
            line((4.0, -8.0), (4.0, -3.0));
            line((4.0, -3.0), (-1.0, -3.0));
            line((4.0, -3.0), (1.0, -6.0));
            line((1.0, -6.0), (-3.0, -5.0));
            line((-3.0, -5.0), (-6.0, -1.0));
            line((-6.0, -1.0), (-5.0, 3.0));
            line((-5.0, 3.0), (-1.0, 6.0));
            line((-1.0, 6.0), (4.0, 5.0));
            line((4.0, 5.0), (6.0, 1.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_deck_uses_reference_bounds_for_a_640_by_420_board() {
        let shell = PresentationShell::new(1298.0, 1029.0, true, false);
        let board = Rect::xywh(1720.0, -91.0, 640.0, 420.0);
        let (camera, fitted) = shell.deck_camera(board, false).unwrap();
        assert_eq!(fitted.origin.x, 40.0);
        assert_eq!(fitted.size.x, 1218.0);
        assert!((fitted.origin.y - 114.84375).abs() < 0.001);
        assert!(
            (Point2D::new(camera.pan_x, camera.pan_y) + board.origin * camera.zoom - fitted.origin)
                .length()
                < 0.001
        );

        for (button, point) in [
            (Button::Fullscreen, (1272.0, 26.0)),
            (Button::Zoom, (1208.0, 1003.0)),
            (Button::Previous, (1240.0, 1003.0)),
            (Button::Next, (1272.0, 1003.0)),
        ] {
            assert_eq!(shell.hit_test(Point2D::new(point.0, point.1)), Some(button));
        }
        assert_eq!(shell.hit_test(Point2D::new(649.0, 1003.0)), None);
    }

    #[test]
    fn compact_layout_keeps_controls_disjoint_and_board_centered() {
        for deck in [true, false] {
            let shell = PresentationShell::new(390.0, 844.0, deck, true);
            for (button, rect) in shell.button_rects() {
                assert_eq!(rect.size.x, 44.0);
                assert!(shell.stage.contains(rect.origin + rect.size));
                assert_eq!(shell.hit_test(rect.origin + rect.size * 0.5), Some(button));
            }
        }
        let shell = PresentationShell::new(390.0, 844.0, true, false);
        let board = Rect::xywh(-30.0, 75.0, 640.0, 420.0);
        let (camera, fitted) = shell.deck_camera(board, false).unwrap();
        assert!(camera.zoom < 1.0);
        assert_eq!(fitted.origin + fitted.size * 0.5, shell.stage.size * 0.5);
        let (camera, actual) = shell.deck_camera(board, true).unwrap();
        assert_eq!(camera.zoom, 1.0);
        assert_eq!(actual.size, board.size);
    }

    #[test]
    fn routed_play_uses_bottom_navigation_without_replacing_fullscreen_or_replay() {
        let shell = PresentationShell::new(190.0, 420.0, false, false).with_routed_screens(true);
        let buttons: Vec<_> = shell.button_rects().collect();
        assert_eq!(buttons.len(), 5);
        for (button, rect) in buttons {
            assert!(rect.origin.y > 350.0);
            assert_eq!(shell.hit_test(rect.origin + rect.size * 0.5), Some(button));
        }
    }
}
