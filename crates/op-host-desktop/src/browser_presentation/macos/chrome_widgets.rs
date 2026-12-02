//! Browser chrome palette and a native background or decorative glyph view.

use objc2::{declare_class, msg_send_id, mutability, rc::Retained, ClassType, DeclaredClass};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameDarkAqua, NSBezierPath, NSColor,
    NSFont, NSFontWeightRegular, NSFontWeightSemibold, NSResponder, NSTextAlignment, NSTextField,
    NSView,
};
use objc2_foundation::{MainThreadMarker, NSObject, NSObjectProtocol, NSPoint, NSRect, NSString};

use super::{chrome_icons::Icon, rect};

pub(super) const STRIP: u32 = 0x27272a;
pub(super) const PAGE: u32 = 0x262629;
pub(super) const PILL: u32 = 0x3f3f42;
pub(super) const LINE: u32 = 0x565659;
pub(super) const TEXT: u32 = 0xe2e2e5;
pub(super) const MUTED: u32 = 0xa1a1aa;
pub(super) const WARNING: u32 = 0xf0ae9e;

pub(super) fn color(rgb: u32) -> Retained<NSColor> {
    let channel = |bits| f64::from((rgb >> bits) & 0xffu32) / 255.0;
    // SAFETY: use normalized sRGB channels.
    unsafe { NSColor::colorWithSRGBRed_green_blue_alpha(channel(16), channel(8), channel(0), 1.0) }
}

pub(super) fn dark(view: &NSView) {
    // SAFETY: Browser sidebar is only available on the post-Dark-Aqua WebKit baseline.
    unsafe {
        view.setAppearance(NSAppearance::appearanceNamed(NSAppearanceNameDarkAqua).as_deref())
    };
}

pub(super) fn shape(frame: NSRect, radius: f64) -> Retained<NSBezierPath> {
    // SAFETY: the view's geometry is expressed in AppKit points.
    unsafe { NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(frame, radius, radius) }
}

pub(super) struct Paint {
    pub(super) fill: Option<u32>,
    pub(super) radius: f64,
    pub(super) flipped: bool,
    pub(super) outline: Option<u32>,
    pub(super) glyph: Option<(Icon, f64, u32)>,
}

declare_class!(
    pub(super) struct PaintView;

    unsafe impl ClassType for PaintView {
        #[inherits(NSResponder, NSObject)]
        type Super = NSView;
        type Mutability = mutability::MainThreadOnly;
        const NAME: &'static str = "OpenPencilBrowserChromePaintView";
    }
    impl DeclaredClass for PaintView { type Ivars = Paint; }
    unsafe impl NSObjectProtocol for PaintView {}

    unsafe impl PaintView {
        #[method(isFlipped)]
        fn is_flipped(&self) -> bool { self.ivars().flipped }

        #[method_id(hitTest:)]
        fn hit_test(&self, point: NSPoint) -> Option<Retained<NSView>> {
            if self.ivars().fill.is_some() {
                // SAFETY: AppKit supplies a point in this view's superview.
                unsafe { msg_send_id![super(self), hitTest: point] }
            } else {
                None
            }
        }

        #[method(drawRect:)]
        fn draw_rect(&self, _dirty: NSRect) {
            let bounds = self.bounds();
            let paint = self.ivars();
            // SAFETY: AppKit supplies the current drawing context.
            unsafe {
                if let Some(fill) = paint.fill {
                    color(fill).setFill();
                    shape(bounds, paint.radius).fill();
                }
                if let Some(rgb) = paint.outline {
                    color(rgb).setStroke();
                    let border = shape(rect(0.5, 0.5, (bounds.size.width - 1.0).max(0.0),
                        (bounds.size.height - 1.0).max(0.0)), paint.radius);
                    border.setLineWidth(1.0);
                    border.stroke();
                }
            }
            if let Some((icon, size, rgb)) = paint.glyph {
                icon.draw(centered_icon(bounds, size), &color(rgb));
            }
        }
    }
);

impl PaintView {
    pub(super) fn new(mtm: MainThreadMarker, fill: u32, radius: f64) -> Retained<Self> {
        Self::make(
            mtm,
            Paint {
                fill: Some(fill),
                radius,
                flipped: false,
                outline: None,
                glyph: None,
            },
        )
    }

    pub(super) fn make(mtm: MainThreadMarker, paint: Paint) -> Retained<Self> {
        let view = mtm.alloc::<Self>().set_ivars(paint);
        // SAFETY: AppKit view construction on the main thread.
        unsafe { msg_send_id![super(view), initWithFrame: NSRect::ZERO] }
    }
}

pub(super) fn centered_icon(bounds: NSRect, size: f64) -> NSRect {
    rect(
        (bounds.size.width - size) / 2.0,
        (bounds.size.height - size) / 2.0,
        size,
        size,
    )
}

pub(super) fn label(
    mtm: MainThreadMarker,
    text: &str,
    size: f64,
    bold: bool,
    rgb: u32,
    wrapping: bool,
    centered: bool,
) -> Retained<NSTextField> {
    let text = NSString::from_str(text);
    // SAFETY: native static text, created and retained on AppKit's main thread.
    unsafe {
        let label = if wrapping {
            NSTextField::wrappingLabelWithString(&text, mtm)
        } else {
            NSTextField::labelWithString(&text, mtm)
        };
        let weight = if bold {
            NSFontWeightSemibold
        } else {
            NSFontWeightRegular
        };
        label.setFont(Some(&NSFont::systemFontOfSize_weight(size, weight)));
        label.setTextColor(Some(&color(rgb)));
        if centered {
            label.setAlignment(NSTextAlignment::Center);
        }
        label
    }
}

pub(super) fn mark(
    mtm: MainThreadMarker,
    icon: Icon,
    size: f64,
    fill: u32,
    radius: f64,
    tint: u32,
) -> Retained<PaintView> {
    PaintView::make(
        mtm,
        Paint {
            fill: Some(fill),
            radius,
            flipped: false,
            outline: None,
            glyph: Some((icon, size, tint)),
        },
    )
}
