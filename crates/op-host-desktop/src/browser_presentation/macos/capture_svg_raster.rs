//! Fill unsupported SVG leaves from the same WebKit page, not a second
//! navigation or a best-effort serialization of the site's SVG document.

use base64::Engine as _;
use objc2::rc::Retained;
use serde_json::Value;

use super::{
    capture_rect_values, raster_document, CaptureData, CaptureError, Delegate, Done, NSRect, Rc,
    RefCell, WKWebView, Weak, MAX_DATA, MAX_PIXELS,
};

// Keep a large SVG-heavy page inside the same limits as a raster export.
// The common vector path has no per-element WebKit round trip.
const MAX_CROPS: usize = 64;
const PNG_PREFIX: &str = "data:image/png;base64,";

struct Job {
    path: Vec<usize>,
    region: NSRect,
}

struct Pending {
    snapshot: Value,
    fonts: Option<String>,
    jobs: Vec<Job>,
    remaining_bytes: usize,
    zoom: f64,
}

pub(super) fn resolve(
    owner: &Weak<Delegate>,
    web: &Retained<WKWebView>,
    epoch: u64,
    data: CaptureData,
    done: &Done,
) {
    let Some(delegate) = owner
        .load()
        .filter(|delegate| delegate.page_epoch() == epoch)
    else {
        done(Err(CaptureError::NoContent));
        return;
    };
    let CaptureData::Editable { snapshot, fonts } = data else {
        done(Err(CaptureError::NoContent));
        return;
    };
    if !snapshot.contains(r#""svgCapture":"raster""#) {
        done(Ok(CaptureData::Editable { snapshot, fonts }));
        return;
    }
    delegate.status("Reproducing complex SVG artwork…");
    // SAFETY: capture already requires a WebView supporting pageZoom.
    let zoom = unsafe { web.pageZoom() };
    let Ok(pending) = Pending::new(&snapshot, fonts, zoom) else {
        done(Err(CaptureError::WebKit));
        return;
    };
    next(owner, web, epoch, Rc::new(RefCell::new(pending)), done);
}

fn current(owner: &Weak<Delegate>, epoch: u64) -> bool {
    owner
        .load()
        .is_some_and(|delegate| delegate.page_epoch() == epoch)
}

impl Pending {
    fn new(snapshot: &str, fonts: String, zoom: f64) -> serde_json::Result<Self> {
        let mut value: Value = serde_json::from_str(snapshot)?;
        let mut jobs = Vec::new();
        let mut remaining_pixels = MAX_PIXELS;
        collect(
            &mut value["root"],
            &mut Vec::new(),
            zoom,
            &mut jobs,
            &mut remaining_pixels,
        );
        jobs.reverse();
        Ok(Self {
            snapshot: value,
            fonts: Some(fonts),
            jobs,
            remaining_bytes: MAX_DATA.saturating_sub(snapshot.len()),
            zoom,
        })
    }

    fn finish(&mut self) -> Result<CaptureData, CaptureError> {
        let snapshot = serde_json::to_string(&self.snapshot).map_err(|_| CaptureError::WebKit)?;
        if snapshot.len() > MAX_DATA {
            return Err(CaptureError::TooLarge);
        }
        let fonts = self.fonts.take().ok_or(CaptureError::NoContent)?;
        Ok(CaptureData::Editable { snapshot, fonts })
    }

    fn insert(&mut self, job: &Job, result: Result<CaptureData, CaptureError>) {
        let Ok(CaptureData::Png {
            bytes,
            width,
            height,
            ..
        }) = result
        else {
            return;
        };
        let size = bytes.len().div_ceil(3) * 4 + PNG_PREFIX.len() + 128;
        if size > self.remaining_bytes
            || f64::from(width) != job.region.size.width
            || f64::from(height) != job.region.size.height
        {
            return;
        }
        self.remaining_bytes -= size;
        let mut node = &mut self.snapshot["root"];
        for index in &job.path {
            node = &mut node["children"][*index];
        }
        node["src"] = format!(
            "{PNG_PREFIX}{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        )
        .into();
        node["svgCapture"] = "rasterized".into();
        // PDF crops are on whole guest pixels. Preserve their actual
        // footprint rather than stretching a rounded crop into the old box.
        node["rect"] = serde_json::json!({
            "x": job.region.origin.x / self.zoom,
            "y": job.region.origin.y / self.zoom,
            "w": job.region.size.width / self.zoom,
            "h": job.region.size.height / self.zoom
        });
    }
}

fn collect(
    node: &mut Value,
    path: &mut Vec<usize>,
    zoom: f64,
    jobs: &mut Vec<Job>,
    remaining_pixels: &mut f64,
) {
    if node["tag"] == "svg" && node["kind"] == "image" && node["svgCapture"] == "raster" {
        node["svgCapture"] = "unavailable".into();
        let r = &node["rect"];
        let [x, y, w, h] = ["x", "y", "w", "h"].map(|key| r[key].as_f64().unwrap_or(f64::NAN));
        if jobs.len() == MAX_CROPS || x < 0.0 || y < 0.0 || w <= 0.0 || h <= 0.0 {
            return;
        }
        let left = (x * zoom).floor();
        let top = (y * zoom).floor();
        let width = ((x + w) * zoom).ceil() - left;
        let height = ((y + h) * zoom).ceil() - top;
        if let Ok(region) = capture_rect_values([left, top, width, height], 1.0) {
            let pixels = region.size.width * region.size.height;
            if pixels <= *remaining_pixels {
                *remaining_pixels -= pixels;
                jobs.push(Job {
                    path: path.clone(),
                    region,
                });
            }
        }
    }
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for (index, child) in children.iter_mut().enumerate() {
            path.push(index);
            collect(child, path, zoom, jobs, remaining_pixels);
            path.pop();
        }
    }
}

fn next(
    owner: &Weak<Delegate>,
    web: &Retained<WKWebView>,
    epoch: u64,
    data: Rc<RefCell<Pending>>,
    done: &Done,
) {
    if !current(owner, epoch) {
        done(Err(CaptureError::NoContent));
        return;
    }
    let job = { data.borrow_mut().jobs.pop() };
    let Some(job) = job else {
        done(data.borrow_mut().finish());
        return;
    };
    let owner = owner.clone();
    let guest = web.clone();
    let done = Rc::clone(done);
    raster_document(
        web,
        job.region,
        true,
        Rc::new(move |result| {
            data.borrow_mut().insert(&job, result);
            next(&owner, &guest, epoch, Rc::clone(&data), &done);
        }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_crops_never_leave_an_uncaptured_svg_pointing_to_a_placeholder() {
        let image = |x| {
            serde_json::json!({
                "kind": "image", "tag": "svg", "svgCapture": "raster",
                "rect": {"x": x, "y": 0, "w": 9, "h": 11}
            })
        };
        let snapshot = serde_json::json!({"root": {"children": [image(8.0), image(-2.0)]}});
        let mut pending = Pending::new(&snapshot.to_string(), "{}".into(), 0.5).unwrap();
        assert_eq!(pending.jobs.len(), 1);
        let job = pending.jobs.pop().unwrap();
        assert_eq!(job.region.size.width, 5.0);
        pending.insert(&job, Err(CaptureError::WebKit));
        let captured = &pending.snapshot["root"]["children"];
        assert_eq!(captured[0]["svgCapture"], "unavailable");
        assert_eq!(captured[1]["svgCapture"], "unavailable");
        assert!(captured[0].get("src").is_none());
        assert!(captured[1].get("src").is_none());
    }

    #[test]
    fn a_successful_crop_preserves_its_outward_rounded_bounds_and_does_not_touch_other_media() {
        let snapshot = serde_json::json!({"root": {"children": [
            {"kind": "image", "tag": "img", "src": "unrelated"},
            {"kind": "image", "tag": "svg", "svgCapture": "raster",
             "rect": {"x": 17.25, "y": 12.25, "w": 9, "h": 11}},
        ]}});
        let mut pending = Pending::new(&snapshot.to_string(), "{}".into(), 0.5).unwrap();
        let job = pending.jobs.pop().unwrap();
        assert_eq!(job.region.size.width, 6.0);
        assert_eq!(job.region.size.height, 6.0);
        pending.insert(
            &job,
            Ok(CaptureData::Png {
                bytes: vec![1, 2, 3],
                width: 6,
                height: 6,
                name: "",
            }),
        );
        let capture = &pending.snapshot["root"]["children"];
        assert_eq!(capture[0], snapshot["root"]["children"][0]);
        assert_eq!(capture[1]["svgCapture"], "rasterized");
        assert_eq!(capture[1]["src"], "data:image/png;base64,AQID");
        assert_eq!(
            capture[1]["rect"],
            serde_json::json!({"x":16.0,"y":12.0,"w":12.0,"h":12.0})
        );
    }
}
