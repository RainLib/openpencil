//! Align AppKit's own buttons with the painted workspace title pill.

use objc2_app_kit::{NSView, NSWindowButton, NSWindowStyleMask};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use op_editor_ui::widgets::TopBar;
use winit::{
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::Window,
};

pub(super) fn sync(window: &Window) {
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return;
    };
    // SAFETY: the desktop event loop is on the AppKit main thread. The
    // window owns this view for the lifetime of the borrowed handle.
    let content = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    let Some(window) = content.window() else {
        return;
    };
    if window.styleMask().contains(NSWindowStyleMask::FullScreen) {
        return;
    }
    let [Some(close), Some(minimize), Some(zoom)] = [
        NSWindowButton::NSWindowCloseButton,
        NSWindowButton::NSWindowMiniaturizeButton,
        NSWindowButton::NSWindowZoomButton,
    ]
    .map(|kind| window.standardWindowButton(kind)) else {
        return;
    };

    // SAFETY: synchronous main-thread NSView geometry on the live window.
    // Do not replace/reparent buttons or change targets/tracking. AppKit
    // continues to own clicks, the green-button menu and key-window state.
    unsafe {
        let buttons = [close, minimize, zoom];
        let Some(parent) = buttons[0].superview() else {
            return;
        };
        let frames = buttons
            .each_ref()
            .map(|button| content.convertRect_fromView(button.bounds(), Some(button)));
        let group = frames.into_iter().reduce(union).unwrap();
        let bounds = content.bounds();
        let slot = TopBar::macos_window_control_slot();
        let slot_y = if content.isFlipped() {
            bounds.origin.y + f64::from(slot.origin.y)
        } else {
            bounds.max().y - f64::from(slot.origin.y + slot.size.y)
        };
        let slot = NSRect::new(
            NSPoint::new(bounds.origin.x + f64::from(slot.origin.x), slot_y),
            NSSize::new(f64::from(slot.size.x), f64::from(slot.size.y)),
        );
        let hit_area = content.convertRect_fromView(parent.bounds(), Some(&parent));
        let shift = placement(group, slot, hit_area);
        for (button, mut frame) in buttons.into_iter().zip(frames) {
            let Some(parent) = button.superview() else {
                continue;
            };
            frame.origin.x += shift.x;
            frame.origin.y += shift.y;
            let origin = parent.convertRect_fromView(frame, Some(content)).origin;
            if button.frame().origin != origin {
                button.setFrameOrigin(origin);
            }
        }
    }
}

fn union(a: NSRect, b: NSRect) -> NSRect {
    let x = a.origin.x.min(b.origin.x);
    let y = a.origin.y.min(b.origin.y);
    NSRect::new(
        NSPoint::new(x, y),
        NSSize::new(a.max().x.max(b.max().x) - x, a.max().y.max(b.max().y) - y),
    )
}

fn placement(group: NSRect, slot: NSRect, hit_area: NSRect) -> NSPoint {
    let x = (slot.mid().x - group.size.width * 0.5)
        .floor()
        .min(slot.max().x - group.size.width);
    let center = slot.mid().y - group.size.height * 0.5;
    // A shorter system titlebar can clip clicks outside its bounds even
    // when the buttons still draw there. Stay fully inside its hit area.
    let min = slot.min().y.max(hit_area.min().y);
    let max = slot.max().y.min(hit_area.max().y) - group.size.height;
    let y = if min <= max {
        center.clamp(min, max)
    } else {
        center
    };
    NSPoint::new(x - group.origin.x, y - group.origin.y)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
        NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
    }

    #[test]
    fn traffic_lights_center_in_the_pill_and_keep_the_entire_native_hit_area() {
        let group = rect(9.0, 9.0, 60.0, 14.0);
        let slot = TopBar::macos_window_control_slot();
        let slot = rect(
            slot.origin.x.into(),
            slot.origin.y.into(),
            slot.size.x.into(),
            slot.size.y.into(),
        );
        assert_eq!(
            placement(group, slot, rect(0.0, 0.0, 640.0, 40.0)),
            NSPoint::new(11.0, 10.0)
        );
        assert_eq!(
            placement(group, slot, rect(0.0, 0.0, 640.0, 32.0)),
            NSPoint::new(11.0, 9.0)
        );
        assert_eq!(
            placement(group, slot, rect(0.0, 0.0, 640.0, 28.0)),
            NSPoint::new(11.0, 5.0)
        );
    }
}
