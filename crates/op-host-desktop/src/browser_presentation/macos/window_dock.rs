//! Borrow the existing AppKit window and grow its frame for the right dock.

use objc2_foundation::{NSPoint, NSRect, NSSize};
use winit::window::Window;

use super::attachment;
use crate::browser_presentation::sidebar_window_geometry::{expand, restore, Frame};
use crate::window_state::WindowState;

#[derive(Default)]
pub(in crate::browser_presentation) struct WindowDock {
    opened: bool,
    expansion: Option<Expansion>,
    awaiting_resize: bool,
}

struct Expansion {
    original: Frame,
    expanded: Frame,
    saved: WindowState,
}

impl WindowDock {
    pub(in crate::browser_presentation) fn saved_state(&self) -> Option<&WindowState> {
        self.expansion.as_ref().map(|expansion| &expansion.saved)
    }

    /// Returns true when the pre-dock width has been restored.
    pub(in crate::browser_presentation) fn sync(
        &mut self,
        window: &Window,
        open: bool,
        dock_width: f64,
        snapshot: impl FnOnce() -> WindowState,
    ) -> bool {
        if open && (self.opened || self.expansion.is_some()) {
            return false;
        }
        if !open {
            self.opened = false;
            if self.expansion.is_none() {
                return false;
            }
        }
        // The OS owns these window modes. If the user closes a dock while
        // fullscreen, defer restoration until the window is normal again.
        if window.fullscreen().is_some() || window.is_maximized() {
            return false;
        }
        let Ok((_, attachment)) = attachment(window) else {
            return false;
        };
        let native = attachment.window;
        let current = frame(native.frame());
        let visible = native.screen().map(|screen| frame(screen.visibleFrame()));
        if open {
            self.opened = true;
            let Some(target) = visible.and_then(|screen| expand(current, screen, dock_width))
            else {
                return false;
            };
            let saved = snapshot();
            native.setFrame_display(rect(target), true);
            let expanded = frame(native.frame());
            if expanded != current {
                self.expansion = Some(Expansion {
                    original: current,
                    expanded,
                    saved,
                });
                self.awaiting_resize = true;
            }
            false
        } else {
            let Some(expansion) = self.expansion.take() else {
                return false;
            };
            let original = restore(expansion.original, expansion.expanded, current, visible);
            native.setFrame_display(rect(original), true);
            self.awaiting_resize = true;
            true
        }
    }

    pub(in crate::browser_presentation) fn viewport_ready(
        &mut self,
        window: &Window,
        content_width: f32,
        dpi: f32,
    ) -> bool {
        if self.awaiting_resize {
            // Wait for winit's resize before moving the split across the
            // just-grown window. The left viewport does not flash narrower.
            self.awaiting_resize =
                (window.inner_size().width as f32 / dpi - content_width).abs() > 1.0;
        }
        !self.awaiting_resize
    }
}

fn frame(rect: NSRect) -> Frame {
    Frame {
        x: rect.origin.x,
        y: rect.origin.y,
        width: rect.size.width,
        height: rect.size.height,
    }
}

fn rect(frame: Frame) -> NSRect {
    NSRect::new(
        NSPoint::new(frame.x, frame.y),
        NSSize::new(frame.width, frame.height),
    )
}
