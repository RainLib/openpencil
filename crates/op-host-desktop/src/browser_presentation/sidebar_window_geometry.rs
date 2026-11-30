//! Window-frame arithmetic in screen points, independent of AppKit.

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Frame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Frame {
    fn keep_x_on_screen(self, visible: Self) -> Self {
        let last_x = visible.x + (visible.width - self.width).max(0.0);
        Self {
            x: self.x.clamp(visible.x, last_x),
            ..self
        }
    }
}

/// Prefer a right-only extension. Move the left edge only when the display
/// would otherwise cut off the new dock. A full-width window splits in place.
pub(super) fn expand(original: Frame, visible: Frame, dock_width: f64) -> Option<Frame> {
    let width = (original.width + dock_width).min(visible.width);
    (width > original.width).then(|| Frame { width, ..original }.keep_x_on_screen(visible))
}

/// Undo the automatic horizontal change without undoing the user's own
/// move or height change while the dock was open.
pub(super) fn restore(
    original: Frame,
    expanded: Frame,
    current: Frame,
    visible: Option<Frame>,
) -> Frame {
    let x = if (current.x - expanded.x).abs() < 1.0 {
        original.x
    } else {
        current.x
    };
    let restored = Frame {
        x,
        width: original.width,
        ..current
    };
    visible.map_or(restored, |visible| restored.keep_x_on_screen(visible))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(x: f64, width: f64) -> Frame {
        Frame {
            x,
            y: 120.0,
            width,
            height: 760.0,
        }
    }

    #[test]
    fn extends_to_the_right_without_changing_the_editor_width() {
        let original = frame(100.0, 1100.0);
        let screen = frame(0.0, 1920.0);
        let expanded = expand(original, screen, 488.0).unwrap();
        assert_eq!(expanded, frame(100.0, 1588.0));
        assert_eq!(
            restore(original, expanded, expanded, Some(screen)),
            original
        );
    }

    #[test]
    fn automatic_shift_stays_on_the_same_display_and_is_reversed() {
        let original = frame(-1120.0, 1100.0);
        let screen = frame(-1920.0, 1920.0);
        let expanded = expand(original, screen, 488.0).unwrap();
        assert_eq!(expanded, frame(-1588.0, 1588.0));
        assert_eq!(
            restore(original, expanded, expanded, Some(screen)),
            original
        );
    }

    #[test]
    fn a_narrow_screen_limits_expansion_and_full_width_uses_the_existing_frame() {
        let screen = frame(30.0, 1280.0);
        assert_eq!(expand(frame(250.0, 1024.0), screen, 488.0), Some(screen));
        assert_eq!(expand(screen, screen, 488.0), None);
    }

    #[test]
    fn closing_keeps_manual_position_and_height_but_restores_width() {
        let original = frame(100.0, 1100.0);
        let expanded = frame(100.0, 1588.0);
        let moved = Frame {
            x: 225.0,
            y: 80.0,
            height: 840.0,
            ..expanded
        };
        assert_eq!(
            restore(original, expanded, moved, Some(frame(0.0, 1920.0))),
            Frame {
                width: 1100.0,
                ..moved
            }
        );
    }
}
