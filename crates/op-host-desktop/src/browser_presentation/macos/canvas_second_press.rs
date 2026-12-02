//! While WebKit owns a newly opened canvas Browser, the editor still owns
//! a matching second press. Consume both halves before presenting the guest.

use objc2_app_kit::NSEventType;
use op_editor_core::{browser_layer::same_canvas_body_point, Point2D};
use std::{cell::Cell, time::Instant};

#[derive(Default)]
pub(super) struct SecondPress {
    armed: Cell<Option<(Point2D, Instant)>>,
    held: Cell<Option<(Point2D, bool)>>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Route {
    Forward,
    Consume,
    Present,
}

impl SecondPress {
    pub(super) fn arm(&self, point: Point2D, deadline: Instant) {
        self.armed.set(Some((point, deadline)));
        self.held.set(None);
    }

    pub(super) fn clear(&self) {
        self.armed.set(None);
        self.held.set(None);
    }

    pub(super) fn pending(&self) -> bool {
        self.armed.get().is_some() || self.held.get().is_some()
    }

    pub(super) fn route(
        &self,
        event: NSEventType,
        point: Point2D,
        now: Instant,
        body: bool,
    ) -> Route {
        match event {
            NSEventType::LeftMouseDown => {
                if self.armed.take().is_some_and(|(first, until)| {
                    body && now < until && same_canvas_body_point(first, point)
                }) {
                    self.held.set(Some((point, true)));
                    return Route::Consume;
                }
            }
            NSEventType::MouseMoved | NSEventType::LeftMouseDragged => {
                if let Some((down, stationary)) = self.held.get() {
                    self.held.set(Some((
                        down,
                        stationary && same_canvas_body_point(down, point),
                    )));
                    return Route::Consume;
                }
                if self.armed.get().is_some_and(|(first, until)| {
                    now >= until || !same_canvas_body_point(first, point)
                }) {
                    self.armed.set(None);
                }
            }
            NSEventType::LeftMouseUp => {
                if let Some((down, stationary)) = self.held.take() {
                    return if body && stationary && same_canvas_body_point(down, point) {
                        Route::Present
                    } else {
                        Route::Consume
                    };
                }
            }
            _ => {}
        }
        Route::Forward
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn only_the_second_press_inside_300ms_and_four_points_is_withheld_from_webkit() {
        let guard = SecondPress::default();
        let first = Instant::now();
        let at = |ms| first + Duration::from_millis(ms);
        let point = Point2D::new(10.0, 20.0);
        for (ms, dx, capture) in [
            (299, 4.0, true),
            (300, 0.0, false),
            (301, 0.0, false),
            (100, 4.1, false),
        ] {
            guard.arm(point, at(300));
            let down = point + Point2D::new(dx, 0.0);
            assert_eq!(
                guard.route(NSEventType::LeftMouseDown, down, at(ms), true),
                if capture {
                    Route::Consume
                } else {
                    Route::Forward
                }
            );
            assert_eq!(
                guard.route(NSEventType::LeftMouseUp, down, at(550), true),
                if capture {
                    Route::Present
                } else {
                    Route::Forward
                }
            );
            assert!(!guard.pending());
        }
        guard.arm(point, at(300));
        assert_eq!(
            guard.route(NSEventType::LeftMouseDown, point, at(150), true),
            Route::Consume
        );
        assert_eq!(
            guard.route(
                NSEventType::LeftMouseDragged,
                point + Point2D::splat(9.0),
                at(170),
                true
            ),
            Route::Consume
        );
        assert_eq!(
            guard.route(NSEventType::LeftMouseUp, point, at(180), true),
            Route::Consume
        );
        guard.arm(point, at(300));
        assert_eq!(
            guard.route(NSEventType::LeftMouseDown, point, at(100), false),
            Route::Forward
        );
        assert_eq!(
            guard.route(NSEventType::LeftMouseUp, point, at(110), false),
            Route::Forward
        );
    }
}
