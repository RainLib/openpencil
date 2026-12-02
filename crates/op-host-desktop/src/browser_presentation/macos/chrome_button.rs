//! Native button interaction with compact Browser chrome painting.

use std::cell::Cell;

use objc2::{declare_class, msg_send_id, mutability, rc::Retained, ClassType, DeclaredClass};
use objc2_app_kit::{
    NSAccessibility, NSButton, NSControl, NSEvent, NSFocusRingType, NSFont, NSFontAttributeName,
    NSFontWeightMedium, NSFontWeightSemibold, NSForegroundColorAttributeName, NSLineBreakMode,
    NSMutableParagraphStyle, NSParagraphStyleAttributeName, NSResponder, NSStringDrawing,
    NSTrackingArea, NSTrackingAreaOptions, NSView,
};
use objc2_foundation::{
    MainThreadMarker, NSDictionary, NSObject, NSObjectProtocol, NSRect, NSString,
};

use super::{
    chrome_icons::Icon,
    chrome_widgets::{centered_icon, color, shape, MUTED, PAGE, STRIP},
    rect,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Treatment {
    Plain,
    Crumb(bool),
    Device,
    Import,
    Outline,
    CanvasAction,
    Capsule,
    Row,
}

pub(super) struct ButtonState {
    kind: Treatment,
    icon: Cell<Option<Icon>>,
    hover: Cell<bool>,
    latched: Cell<bool>,
}

declare_class!(
    pub(super) struct ChromeButton;

    unsafe impl ClassType for ChromeButton {
        #[inherits(NSControl, NSView, NSResponder, NSObject)]
        type Super = NSButton;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "OpenPencilBrowserChromeButton";
    }
    impl DeclaredClass for ChromeButton { type Ivars = ButtonState; }
    unsafe impl NSObjectProtocol for ChromeButton {}

    unsafe impl ChromeButton {
        #[method(isFlipped)]
        fn is_flipped(&self) -> bool { false }

        #[method(mouseEntered:)]
        fn mouse_entered(&self, _event: &NSEvent) {
            self.ivars().hover.set(true);
            self.repaint();
        }

        #[method(mouseExited:)]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.ivars().hover.set(false);
            self.repaint();
        }

        #[method(drawRect:)]
        fn draw_rect(&self, _dirty: NSRect) { self.paint(); }

        #[method(focusRingMaskBounds)]
        fn focus_ring_bounds(&self) -> NSRect { self.paint_bounds() }

        #[method(drawFocusRingMask)]
        fn draw_focus_ring_mask(&self) {
            // SAFETY: AppKit supplies the native keyboard focus context.
            unsafe { shape(self.paint_bounds(), self.radius()).fill() };
        }
    }
);

impl ChromeButton {
    pub(super) fn new(
        mtm: MainThreadMarker,
        icon: Option<Icon>,
        title: &str,
        label: &str,
        kind: Treatment,
    ) -> Retained<Self> {
        let button = mtm.alloc::<Self>().set_ivars(ButtonState {
            kind,
            icon: Cell::new(icon),
            hover: Cell::new(false),
            latched: Cell::new(false),
        });
        // SAFETY: AppKit keeps NSButton's native focus, accessibility, click,
        // and keyboard handling. The tracking area has a non-owning owner.
        unsafe {
            let button: Retained<Self> = msg_send_id![super(button), initWithFrame: NSRect::ZERO];
            button.setBordered(false);
            button.setFocusRingType(NSFocusRingType::Exterior);
            button.setTitle(&NSString::from_str(title));
            button.label(label);
            let tracking = NSTrackingArea::initWithRect_options_owner_userInfo(
                mtm.alloc(),
                NSRect::ZERO,
                NSTrackingAreaOptions::NSTrackingMouseEnteredAndExited
                    | NSTrackingAreaOptions::NSTrackingActiveInKeyWindow
                    | NSTrackingAreaOptions::NSTrackingInVisibleRect,
                Some(&button),
                None,
            );
            button.addTrackingArea(&tracking);
            button
        }
    }

    pub(super) fn label(&self, label: &str) {
        let name = NSString::from_str(label);
        // SAFETY: this control and its strings belong to AppKit's main thread.
        unsafe {
            self.setAccessibilityLabel(Some(&name));
            self.setToolTip(Some(&name));
        }
    }

    pub(super) fn set_icon(&self, icon: Icon, latched: bool) {
        let changed_icon = self.ivars().icon.replace(Some(icon)) != Some(icon);
        let changed_state = self.ivars().latched.replace(latched) != latched;
        if changed_icon || changed_state {
            self.repaint();
        }
    }

    fn title_font(&self) -> Retained<NSFont> {
        let (size, weight) = match self.ivars().kind {
            Treatment::Crumb(_) => (11.0, unsafe { NSFontWeightMedium }),
            Treatment::Outline | Treatment::Row => (14.0, unsafe { NSFontWeightSemibold }),
            _ => (12.0, unsafe { NSFontWeightSemibold }),
        };
        unsafe { NSFont::systemFontOfSize_weight(size, weight) }
    }

    pub(super) fn crumb_width(&self) -> f64 {
        unsafe {
            let attrs = NSDictionary::from_vec(
                &[NSFontAttributeName],
                vec![Retained::cast(self.title_font())],
            );
            (self.title().sizeWithAttributes(Some(&attrs)).width.ceil() + 3.0).clamp(14.0, 112.0)
        }
    }

    fn repaint(&self) {
        let view: &NSView = self;
        // SAFETY: AppKit handles redisplay on the current main thread.
        unsafe { view.setNeedsDisplay(true) };
    }

    fn paint_bounds(&self) -> NSRect {
        let b = self.bounds().size;
        if self.ivars().kind == Treatment::Device {
            rect(0.0, 4.0, b.width, (b.height - 8.0).max(0.0))
        } else {
            self.bounds()
        }
    }

    fn radius(&self) -> f64 {
        match self.ivars().kind {
            Treatment::Device => 10.0,
            Treatment::Import | Treatment::Capsule => self.bounds().size.height / 2.0,
            Treatment::CanvasAction => 5.0,
            Treatment::Crumb(_) => 4.0,
            _ => 7.0,
        }
    }

    fn paint(&self) {
        let state = self.ivars();
        // SAFETY: called exclusively by AppKit for drawRect on the main thread.
        unsafe {
            let enabled = self.isEnabled();
            let pressed = enabled && self.isHighlighted();
            let hovered = enabled && state.hover.get();
            let background = match (state.kind, enabled, pressed, hovered, state.latched.get()) {
                (Treatment::CanvasAction, false, ..) => Some(0x44444b),
                (Treatment::CanvasAction, _, _, _, true) => Some(0xe8edf5),
                (Treatment::CanvasAction, _, true, ..) => Some(0x2779d5),
                (Treatment::CanvasAction, _, _, true, _) => Some(0x5babff),
                (Treatment::CanvasAction, ..) => Some(0x3998fb),
                (Treatment::Capsule, true, _, true, _) => Some(0x515159),
                (Treatment::Capsule, ..) => Some(0x3e3e46),
                (Treatment::Outline, true, true, ..) => Some(0x3c3c40),
                (Treatment::Outline, true, false, true, _) => Some(0x36363a),
                (Treatment::Outline, ..) => Some(0x2d2d30),
                (Treatment::Import, false, ..) => Some(0x5c5c5e),
                (Treatment::Import, true, true, ..) => Some(0x909096),
                (Treatment::Import, true, false, true, _) => Some(0xf4f4f6),
                (Treatment::Import, ..) => Some(0xcacacf),
                (Treatment::Plain, true, _, _, true) if state.icon.get() == Some(Icon::Pick) => {
                    Some(0x235da1)
                }
                (_, true, true, ..) => Some(0x5a5b5f),
                (_, true, _, _, true) => Some(0x474b58),
                (_, true, false, true, _) => Some(0x45464a),
                (Treatment::Device, ..) => Some(0x545457),
                (Treatment::Row, ..) => Some(STRIP),
                (Treatment::Crumb(true), ..) => Some(0x3f3f46),
                _ => None,
            };
            if let Some(background) = background {
                color(background).setFill();
                shape(self.paint_bounds(), self.radius()).fill();
            }
            if matches!(state.kind, Treatment::Outline | Treatment::Row) {
                let size = self.bounds().size;
                let border = shape(
                    rect(
                        0.5,
                        0.5,
                        (size.width - 1.0).max(0.0),
                        (size.height - 1.0).max(0.0),
                    ),
                    self.radius(),
                );
                color(0x414146).setStroke();
                border.setLineWidth(1.0);
                border.stroke();
            }
            let foreground = color(match (state.kind, enabled, state.latched.get()) {
                (Treatment::CanvasAction, true, true) => PAGE,
                (Treatment::CanvasAction, true, false) => 0xffffff,
                (Treatment::Import, ..) => PAGE,
                (Treatment::Plain, true, true) if state.icon.get() == Some(Icon::Pick) => 0xffffff,
                (Treatment::Crumb(true), ..) => 0xe4e4e7,
                (Treatment::Crumb(false), ..) => MUTED,
                (Treatment::Outline, false, _) => MUTED,
                (_, false, _) => 0x737376,
                (_, true, true) => 0xd4dfff,
                _ => 0xc5c5c9,
            });
            let bounds = self.bounds();
            let title = self.title();
            let icon = state.icon.get();
            let icon_size = match state.kind {
                Treatment::Outline | Treatment::Row | Treatment::CanvasAction => 13.0,
                _ => 14.5,
            };
            if title.is_empty() {
                if let Some(icon) = icon {
                    icon.draw(centered_icon(bounds, icon_size), &foreground);
                }
                return;
            }
            let font = self.title_font();
            let paragraph = NSMutableParagraphStyle::new();
            paragraph.setLineBreakMode(NSLineBreakMode::NSLineBreakByTruncatingTail);
            let attrs = NSDictionary::from_vec(
                &[
                    NSFontAttributeName,
                    NSForegroundColorAttributeName,
                    NSParagraphStyleAttributeName,
                ],
                vec![
                    Retained::cast(font),
                    Retained::cast(foreground.clone()),
                    Retained::cast(paragraph),
                ],
            );
            let size = title.sizeWithAttributes(Some(&attrs));
            let icon_space = if icon.is_some() { icon_size + 6.0 } else { 0.0 };
            let row_chevron = if state.kind == Treatment::Row {
                20.0
            } else {
                0.0
            };
            let padding = if matches!(state.kind, Treatment::Crumb(_)) {
                2.0
            } else {
                16.0
            };
            let text_w = size
                .width
                .ceil()
                .min((bounds.size.width - icon_space - padding - row_chevron).max(0.0));
            let left = if state.kind == Treatment::Row {
                10.0
            } else {
                ((bounds.size.width - text_w - icon_space) / 2.0).floor()
            };
            if let Some(icon) = icon {
                let icon_x = if state.kind == Treatment::Outline {
                    left + text_w + 6.0
                } else {
                    left
                };
                icon.draw(
                    rect(
                        icon_x,
                        (bounds.size.height - icon_size) / 2.0,
                        icon_size,
                        icon_size,
                    ),
                    &foreground,
                );
            }
            if state.kind == Treatment::Row {
                Icon::Forward.draw(
                    rect(
                        (bounds.size.width - 26.0).max(0.0),
                        (bounds.size.height - 14.0) / 2.0,
                        14.0,
                        14.0,
                    ),
                    &foreground,
                );
            }
            let baseline_box = ((bounds.size.height - size.height) / 2.0).floor();
            let text_x = if state.kind == Treatment::Outline {
                left
            } else {
                left + icon_space
            };
            title.drawInRect_withAttributes(
                rect(text_x, baseline_box, text_w, size.height.ceil()),
                Some(&attrs),
            );
        }
    }
}

pub(super) fn enter_button(mtm: MainThreadMarker) -> Retained<ChromeButton> {
    ChromeButton::new(
        mtm,
        Some(Icon::ChevronRight),
        "Enter a URL",
        "Enter a URL",
        Treatment::Outline,
    )
}
