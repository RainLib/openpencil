//! Capture the live WebKit page without fetching it again. Editable capture
//! uses the shared DOM snapshot format. Raster capture never sees editor pixels.

use block2::RcBlock;
use objc2::{
    rc::{Retained, Weak},
    runtime::AnyObject,
};
use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSDeviceRGBColorSpace, NSGraphicsContext, NSImage,
    NSPDFImageRep,
};
use objc2_foundation::{
    MainThreadMarker, NSData, NSDictionary, NSError, NSNumber, NSRect, NSString,
};
use objc2_web_kit::{WKPDFConfiguration, WKSnapshotConfiguration, WKWebView};
use std::{cell::RefCell, ptr, rc::Rc};

use super::{
    super::{capture_source, CaptureKind},
    controls::rect,
    delegate::Delegate,
    font_capture,
    picker::{self, PickState},
};

#[path = "capture_backdrop.rs"]
mod backdrop;
#[path = "capture_svg_raster.rs"]
mod svg_raster;

const MAX_DATA: usize = 48 * 1024 * 1024;
const MAX_EDGE: f64 = 16_000.0;
const MAX_PIXELS: f64 = 16_000_000.0;

pub(in crate::browser_presentation) enum CaptureData {
    Editable {
        snapshot: String,
        fonts: String,
    },
    Png {
        bytes: Vec<u8>,
        width: u32,
        height: u32,
        name: &'static str,
    },
}

#[derive(Debug, thiserror::Error)]
pub(in crate::browser_presentation) enum CaptureError {
    #[error("The selected element is no longer visible, or the page has no capturable content.")]
    NoContent,
    #[error("This capture is too large. Try Visible Area or a smaller element.")]
    TooLarge,
    #[error("WebKit could not capture this page.")]
    WebKit,
    #[error("No editable layers could be reproduced from this capture.")]
    NoLayers,
}

type Done = Rc<dyn Fn(Result<CaptureData, CaptureError>)>;

pub(super) fn start(
    delegate: &Delegate,
    kind: CaptureKind,
    done: impl Fn(Result<CaptureData, CaptureError>) + 'static,
) -> Option<u64> {
    let web = delegate.capture_web()?;
    let epoch = delegate.page_epoch();
    let selection = delegate.picker().state() == PickState::Selected;
    if delegate.picker().state() == PickState::Selecting {
        delegate.status("Choose an element or cancel picking before capture.");
        return None;
    }
    let done: Done = Rc::new(done);
    if selection {
        let owner = Weak::new(delegate);
        let guest = web.clone();
        picker::hide_for_capture(delegate, &web, move |guard| {
            let (Some(guard), Some(delegate)) = (guard, owner.load()) else {
                done(Err(CaptureError::NoContent));
                return;
            };
            let guard = RefCell::new(Some(guard));
            let guarded = Rc::new(move |result| {
                // Keep the inspector out of the snapshot and the final PDF,
                // not only out of the intermediate crop-bounds query.
                drop(guard.borrow_mut().take());
                done(result);
            });
            dispatch(&delegate, &guest, kind, epoch, true, guarded);
        });
    } else {
        dispatch(delegate, &web, kind, epoch, false, done);
    }
    Some(epoch)
}

fn dispatch(
    delegate: &Delegate,
    web: &Retained<WKWebView>,
    kind: CaptureKind,
    epoch: u64,
    selection: bool,
    done: Done,
) {
    match kind {
        CaptureKind::Editable => {
            let Some(script) = capture_source::editable_script(
                op_html::snapshot::SNAPSHOT_EXTRACTOR_JS,
                selection,
            ) else {
                done(Err(CaptureError::WebKit));
                return;
            };
            let script = font_capture::script(
                &script,
                MAX_DATA,
                delegate.font_refetch_allowed(),
                !selection,
            );
            let owner = Weak::new(delegate);
            let guest = web.clone();
            evaluate(web, &script, true, move |out| {
                match out.and_then(editable_data) {
                    Ok(data) => {
                        let next_owner = owner.clone();
                        let next_guest = guest.clone();
                        let next_done = done.clone();
                        let next: Done = Rc::new(move |result| match result {
                            Ok(data) => svg_raster::resolve(
                                &next_owner,
                                &next_guest,
                                epoch,
                                data,
                                &next_done,
                            ),
                            Err(error) => next_done(Err(error)),
                        });
                        backdrop::resolve(&owner, &guest, epoch, data, &next);
                    }
                    Err(error) => done(Err(error)),
                }
            });
        }
        CaptureKind::Visible if !selection => visible(web, done),
        _ => {
            let weak = Weak::new(delegate);
            let script = capture_rect_script(selection);
            evaluate(web, &script, false, move |out| {
                let Some(delegate) = weak
                    .load()
                    .filter(|delegate| delegate.page_epoch() == epoch)
                else {
                    done(Err(CaptureError::NoContent));
                    return;
                };
                let Some(web) = delegate.capture_web() else {
                    done(Err(CaptureError::NoContent));
                    return;
                };
                // SAFETY: sidebar capability establishes this WebKit API.
                let zoom = unsafe { web.pageZoom() };
                match out.and_then(|out| capture_rect(&out, zoom)) {
                    Ok(rect) => raster_document(&web, rect, selection, done.clone()),
                    Err(error) => done(Err(error)),
                }
            });
        }
    }
}

fn editable_data(wire: String) -> Result<CaptureData, CaptureError> {
    if wire == "too large" || wire.len() > MAX_DATA + font_capture::MAX_MANIFEST_BYTES + 1 {
        return Err(CaptureError::TooLarge);
    }
    let Some((fonts, snapshot)) = wire.split_once('\n') else {
        return Err(CaptureError::WebKit);
    };
    if snapshot.len() > MAX_DATA || fonts.len() > font_capture::MAX_MANIFEST_BYTES {
        return Err(CaptureError::TooLarge);
    }
    Ok(CaptureData::Editable {
        snapshot: snapshot.to_owned(),
        fonts: fonts.to_owned(),
    })
}

fn evaluate(
    web: &WKWebView,
    script: &str,
    asynchronous: bool,
    done: impl Fn(Result<String, CaptureError>) + 'static,
) {
    let completed = RcBlock::new(move |value: *mut AnyObject, error: *mut NSError| {
        if MainThreadMarker::new().is_none() {
            return;
        }
        if !error.is_null() {
            done(Err(CaptureError::WebKit));
        } else {
            // SAFETY: completion value is retained by WebKit during callback.
            done(unsafe { picker::string(value) }.ok_or(CaptureError::NoContent));
        }
    });
    // SAFETY: constant host scripts only, no page data interpolated into code.
    unsafe {
        let script = NSString::from_str(script);
        let world = picker::world();
        if asynchronous {
            web.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
                &script,
                None,
                None,
                &world,
                Some(&completed),
            );
        } else {
            web.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
                &script,
                None,
                &world,
                Some(&completed),
            );
        }
    }
}

fn visible(web: &WKWebView, done: Done) {
    raster_view(web, None, "Website screenshot — visible", done);
}

fn composited_crop(web: &WKWebView, region: NSRect, done: Done) {
    // SAFETY: this is a bounded view-relative rectangle in the same guest.
    unsafe {
        let config = WKSnapshotConfiguration::new();
        config.setRect(region);
        config.setSnapshotWidth(Some(&NSNumber::numberWithDouble(region.size.width)));
        raster_view(web, Some(&config), "Web backdrop (snapshot)", done);
    }
}

fn raster_view(
    web: &WKWebView,
    config: Option<&WKSnapshotConfiguration>,
    name: &'static str,
    done: Done,
) {
    let completed = RcBlock::new(move |image: *mut NSImage, error: *mut NSError| {
        if MainThreadMarker::new().is_none() {
            return;
        }
        // SAFETY: WebKit owns the supplied image throughout the callback.
        let output = unsafe { image.as_ref() }
            .filter(|_| error.is_null())
            .and_then(|image| unsafe { image.TIFFRepresentation() })
            .and_then(|tiff| unsafe { NSBitmapImageRep::imageRepWithData(&tiff) })
            .ok_or(CaptureError::WebKit)
            .and_then(|bitmap| png(&bitmap, name));
        done(output);
    });
    // SAFETY: WebKit snapshots just this WebView's visible content.
    unsafe { web.takeSnapshotWithConfiguration_completionHandler(config, &completed) };
}

fn capture_rect_script(selection: bool) -> String {
    if selection {
        format!(
            "(() => {{ const element = {}; if (!element?.isConnected) return null;
                const r = element.getBoundingClientRect();
                return JSON.stringify([r.left + scrollX, r.top + scrollY, r.width, r.height]); }})()",
            capture_source::PICKED_ROOT
        )
    } else {
        "(() => { const d = document.documentElement, b = document.body;
            return JSON.stringify([0, 0, Math.max(d.scrollWidth, b?.scrollWidth ?? 0, innerWidth),
                Math.max(d.scrollHeight, b?.scrollHeight ?? 0, innerHeight)]); })()"
            .to_owned()
    }
}

fn capture_rect(json: &str, zoom: f64) -> Result<NSRect, CaptureError> {
    let values = serde_json::from_str::<[f64; 4]>(json).map_err(|_| CaptureError::NoContent)?;
    capture_rect_values(values, zoom)
}

fn capture_rect_values([x, y, w, h]: [f64; 4], zoom: f64) -> Result<NSRect, CaptureError> {
    let (x, y, w, h) = (x * zoom, y * zoom, w * zoom, h * zoom);
    if ![x, y, w, h].into_iter().all(f64::is_finite) || w < 1.0 || h < 1.0 {
        return Err(CaptureError::NoContent);
    }
    if w > MAX_EDGE || h > MAX_EDGE || w.ceil() * h.ceil() > MAX_PIXELS {
        return Err(CaptureError::TooLarge);
    }
    Ok(rect(
        x.max(0.0).floor(),
        y.max(0.0).floor(),
        w.ceil(),
        h.ceil(),
    ))
}

fn raster_document(web: &WKWebView, region: NSRect, selection: bool, done: Done) {
    let completed = RcBlock::new(move |data: *mut NSData, error: *mut NSError| {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        // SAFETY: NSData is retained by WebKit during the completion.
        let result = unsafe { data.as_ref() }
            .filter(|_| error.is_null())
            .ok_or(CaptureError::WebKit)
            .and_then(|data| pdf_to_png(mtm, data, selection));
        done(result);
    });
    // SAFETY: export an explicit bounded document-coordinate rectangle from
    // the same WebView. No scroll changes, resize, or print dialog is needed.
    unsafe {
        let config = WKPDFConfiguration::new();
        config.setRect(region);
        web.createPDFWithConfiguration_completionHandler(Some(&config), &completed);
    }
}

fn pdf_to_png(
    mtm: MainThreadMarker,
    data: &NSData,
    selected: bool,
) -> Result<CaptureData, CaptureError> {
    if data.len() > MAX_DATA {
        return Err(CaptureError::TooLarge);
    }
    // SAFETY: AppKit creates the new bitmap and owns its backing allocation.
    // Use the rendered PDF size, not dimensions supplied by the page.
    unsafe {
        let pdf = NSPDFImageRep::imageRepWithData(data).ok_or(CaptureError::WebKit)?;
        if pdf.pageCount() != 1 {
            return Err(CaptureError::WebKit);
        }
        let size = pdf.bounds().size;
        let dimensions = format!("[0,0,{},{}]", size.width, size.height);
        let region = capture_rect(&dimensions, 1.0)?;
        let bitmap = NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            mtm.alloc(), ptr::null_mut(), region.size.width as isize, region.size.height as isize,
            8, 4, true, false, NSDeviceRGBColorSpace, 0, 0,
        ).ok_or(CaptureError::WebKit)?;
        let graphics = NSGraphicsContext::graphicsContextWithBitmapImageRep(&bitmap)
            .ok_or(CaptureError::WebKit)?;
        NSGraphicsContext::saveGraphicsState_class();
        NSGraphicsContext::setCurrentContext(Some(&graphics));
        let rendered = pdf.drawInRect(region);
        NSGraphicsContext::restoreGraphicsState_class();
        if !rendered {
            return Err(CaptureError::WebKit);
        }
        png(
            &bitmap,
            if selected {
                "Website screenshot — element"
            } else {
                "Website screenshot — full page"
            },
        )
    }
}

fn png(bitmap: &NSBitmapImageRep, name: &'static str) -> Result<CaptureData, CaptureError> {
    // SAFETY: read only from an AppKit-owned, decoded image representation.
    unsafe {
        let (width, height) = (bitmap.pixelsWide() as u32, bitmap.pixelsHigh() as u32);
        if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS as u64 {
            return Err(CaptureError::TooLarge);
        }
        let data = bitmap
            .representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
            .ok_or(CaptureError::WebKit)?;
        if data.len() > MAX_DATA {
            return Err(CaptureError::TooLarge);
        }
        Ok(CaptureData::Png {
            bytes: data.bytes().to_vec(),
            width,
            height,
            name,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raster_document_bounds_are_zoom_adjusted_and_allocations_bounded() {
        let region = capture_rect("[0,0,390,3000]", 0.5).unwrap();
        assert_eq!((region.size.width, region.size.height), (195.0, 1500.0));
        assert!(matches!(
            capture_rect("[0,0,4096,8192]", 1.0),
            Err(CaptureError::TooLarge)
        ));
        assert!(matches!(
            capture_rect("[0,0,0,12]", 1.0),
            Err(CaptureError::NoContent)
        ));
    }
}
