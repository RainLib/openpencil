//! Punch the floating Skia controls out of the WKWebView's backing layer.
//! AppKit hit testing uses the same rounded boundaries as Core Animation.
use super::super::canvas_view::CanvasSurface;
use objc2::{
    class,
    encode::{Encoding, RefEncode},
    msg_send, msg_send_id,
    rc::Retained,
    runtime::AnyObject,
};
use objc2_app_kit::NSView;
use objc2_foundation::{NSPoint, NSRect, NSString};
use op_editor_ui::{widgets::browser_canvas::ChromeCutout, Point2D, Rect};
use std::{cell::RefCell, ffi::c_void, ptr};

#[repr(C)]
struct Path {
    _opaque: [u8; 0],
}

// SAFETY: CGPathRef is Apple's opaque struct CGPath pointer.
unsafe impl RefEncode for Path {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("CGPath", &[]));
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGPathCreateMutable() -> *mut Path;
    fn CGPathAddRect(path: *mut Path, transform: *const c_void, rect: NSRect);
    fn CGPathAddRoundedRect(
        path: *mut Path,
        transform: *const c_void,
        rect: NSRect,
        rx: f64,
        ry: f64,
    );
    fn CGPathRelease(path: *const Path);
}

#[derive(Default)]
pub(super) struct CanvasMask {
    // Paths and cached geometry use unflipped panel-local points.
    shape: RefCell<Option<(NSRect, Vec<ChromeCutout>)>>,
}

impl CanvasMask {
    pub(super) fn covers(&self, point: NSPoint) -> bool {
        let point = Point2D::new(point.x as f32, point.y as f32);
        self.shape
            .borrow()
            .as_ref()
            .is_some_and(|(_, holes)| holes.iter().any(|hole| hole.contains(point)))
    }

    pub(super) fn update(&self, view: &NSView, surface: &CanvasSurface) {
        let outer = view.bounds();
        let holes: Vec<_> = surface
            .cutouts
            .iter()
            .map(|hole| {
                let local = surface.local(hole.bounds);
                ChromeCutout {
                    bounds: Rect::xywh(
                        local.origin.x as f32,
                        local.origin.y as f32,
                        local.size.width as f32,
                        local.size.height as f32,
                    ),
                    radius: hole.radius,
                }
            })
            .collect();
        let mut cache = self.shape.borrow_mut();
        if cache
            .as_ref()
            .is_some_and(|(bounds, cached)| *bounds == outer && *cached == holes)
        {
            return;
        }
        // SAFETY: the layer-backed NSView and all layers are main-thread. Each
        // mask is a white-space cutout in its parent, so overlapping controls
        // stay excluded. CAShapeLayer retains its path and child mask.
        unsafe {
            let backing: *mut AnyObject = msg_send![view, layer];
            let Some(backing) = backing.as_ref() else {
                return;
            };
            let transaction = class!(CATransaction);
            let _: () = msg_send![transaction, begin];
            let _: () = msg_send![transaction, setDisableActions: objc2::runtime::Bool::YES];
            let mask = clipped_layer(outer, &holes);
            let _: () = msg_send![backing, setMask: mask.as_deref()];
            let _: () = msg_send![transaction, commit];
        }
        *cache = Some((outer, holes));
    }
}

fn clipped_layer(outer: NSRect, holes: &[ChromeCutout]) -> Option<Retained<AnyObject>> {
    // SAFETY: these newly-created model layers copy their Core Graphics
    // paths. Each additional mask intersects with the previous controls.
    unsafe {
        let mut mask: Option<Retained<AnyObject>> = None;
        for hole in holes {
            let path = CGPathCreateMutable();
            CGPathAddRect(path, ptr::null(), outer);
            let b = hole.bounds;
            let cut = super::rect(
                b.origin.x.into(),
                b.origin.y.into(),
                b.size.x.into(),
                b.size.y.into(),
            );
            CGPathAddRoundedRect(
                path,
                ptr::null(),
                cut,
                hole.radius.into(),
                hole.radius.into(),
            );
            let layer: Retained<AnyObject> = msg_send_id![class!(CAShapeLayer), layer];
            let _: () = msg_send![&*layer, setFrame: outer];
            let _: () = msg_send![&*layer, setFillRule: &*NSString::from_str("even-odd")];
            let _: () = msg_send![&*layer, setPath: path.cast_const()];
            CGPathRelease(path);
            let _: () = msg_send![&*layer, setMask: mask.as_deref()];
            mask = Some(layer);
        }
        mask
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGPathContainsPoint(
            path: *const Path,
            transform: *const c_void,
            point: NSPoint,
            even_odd: bool,
        ) -> bool;
    }

    #[test]
    fn native_canvas_clip_keeps_page_edges_and_masks_only_actual_floating_controls() {
        let holes = [
            ChromeCutout {
                bounds: Rect::xywh(8.0, 110.0, 36.0, 130.0),
                radius: 18.0,
            },
            ChromeCutout {
                bounds: Rect::xywh(20.0, 160.0, 80.0, 26.0),
                radius: 13.0,
            },
        ];
        let mask = clipped_layer(super::super::rect(0.0, 0.0, 640.0, 500.0), &holes).unwrap();
        for (x, y, visible) in [
            (13.0, 18.0, true),
            (26.0, 130.0, false),
            (28.0, 172.0, false),
            (9.0, 111.0, true),
            (26.0, 270.0, true),
        ] {
            let point = NSPoint::new(x, y);
            let mut current = Some(mask.clone());
            let mut accepts = true;
            while let Some(layer) = current {
                // SAFETY: every layer in this mask chain is a CAShapeLayer.
                unsafe {
                    let path: *const Path = msg_send![&*layer, path];
                    accepts &= CGPathContainsPoint(path, ptr::null(), point, true);
                    current = msg_send_id![&*layer, mask];
                }
            }
            assert_eq!(accepts, visible, "({x}, {y})");
            assert_eq!(
                holes
                    .iter()
                    .any(|hole| hole.contains(Point2D::new(x as f32, y as f32))),
                !visible
            );
        }
    }
}
