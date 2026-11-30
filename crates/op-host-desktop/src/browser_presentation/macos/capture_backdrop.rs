//! Reproduce only a non-interactive backdrop from WebKit's composited view.

use base64::Engine as _;
use objc2::rc::Retained;
use serde_json::{json, Value};

use super::{
    capture_rect, composited_crop, evaluate, CaptureData, CaptureError, Delegate, Done, Rc,
    RefCell, WKWebView, Weak, MAX_DATA,
};

#[path = "capture_backdrop_tiles.rs"]
mod tiles;

struct Job {
    slot: u64,
    path: Vec<usize>,
}

struct Pending {
    value: Value,
    fonts: String,
    jobs: Vec<Job>,
    budget: usize,
}

impl Pending {
    fn collect(snapshot: &str, fonts: String) -> serde_json::Result<Self> {
        let mut value: Value = serde_json::from_str(snapshot)?;
        let mut jobs = Vec::new();
        collect(&mut value["root"], &mut Vec::new(), &mut jobs);
        jobs.reverse();
        Ok(Self {
            value,
            fonts,
            jobs,
            budget: MAX_DATA.saturating_sub(snapshot.len()),
        })
    }

    fn replace(&mut self, job: &Job, result: &CaptureData) -> bool {
        let CaptureData::Png { bytes, .. } = result else {
            return false;
        };
        let size = 128 + bytes.len().div_ceil(3) * 4;
        if size > self.budget {
            return false;
        }
        self.budget -= size;
        let mut layer = &mut self.value["root"];
        for index in &job.path {
            layer = &mut layer["children"][*index];
        }
        // The browser already painted the background and any internal
        // masking/blending. Keep its stacking slot, not a second paint stack.
        let styles: serde_json::Map<String, Value> = layer["styles"]
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(key, _)| matches!(key.as_str(), "position" | "z-index" | "display"))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        *layer = json!({
            "kind": "image",
            "tag": "Web backdrop (snapshot)",
            "rect": layer["rect"],
            "styles": styles,
            "src": format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)),
        });
        true
    }
}

pub(super) fn resolve(
    owner: &Weak<Delegate>,
    web: &Retained<WKWebView>,
    epoch: u64,
    data: CaptureData,
    done: &Done,
) {
    let Some(delegate) = live(owner, epoch) else {
        done(Err(CaptureError::NoContent));
        return;
    };
    let CaptureData::Editable { snapshot, fonts } = data else {
        done(Err(CaptureError::NoContent));
        return;
    };
    if !snapshot.contains("\"backdropCapture\":") {
        done(Ok(CaptureData::Editable { snapshot, fonts }));
        return;
    }
    let Ok(data) = Pending::collect(&snapshot, fonts) else {
        done(Err(CaptureError::WebKit));
        return;
    };
    delegate.status("Reproducing browser-rendered backgrounds…");
    next(owner, web, epoch, Rc::new(RefCell::new(data)), done);
}

fn collect(node: &mut Value, path: &mut Vec<usize>, jobs: &mut Vec<Job>) {
    if let Some(slot) = node
        .as_object_mut()
        .and_then(|node| node.remove("backdropCapture"))
        .and_then(|slot| slot.as_u64())
        .filter(|slot| (1..=8).contains(slot))
    {
        if jobs.len() < 8 {
            jobs.push(Job {
                slot,
                path: path.clone(),
            });
            return;
        }
    }
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for (index, child) in children.iter_mut().enumerate() {
            path.push(index);
            collect(child, path, jobs);
            path.pop();
        }
    }
}

fn live(owner: &Weak<Delegate>, epoch: u64) -> Option<Retained<Delegate>> {
    owner
        .load()
        .filter(|delegate| delegate.page_epoch() == epoch)
}

fn next(
    owner: &Weak<Delegate>,
    web: &Retained<WKWebView>,
    epoch: u64,
    pending: Rc<RefCell<Pending>>,
    done: &Done,
) {
    if live(owner, epoch).is_none() {
        done(Err(CaptureError::NoContent));
        return;
    }
    let job = pending.borrow_mut().jobs.pop();
    let Some(job) = job else {
        let mut result = pending.borrow_mut();
        let output = serde_json::to_string(&result.value)
            .map_err(|_| CaptureError::WebKit)
            .and_then(|snapshot| {
                if snapshot.len() > MAX_DATA {
                    return Err(CaptureError::TooLarge);
                }
                Ok(CaptureData::Editable {
                    snapshot,
                    fonts: std::mem::take(&mut result.fonts),
                })
            });
        done(output);
        return;
    };

    let job = Rc::new(job);
    let guest = web.clone();
    let owner = owner.clone();
    let done = done.clone();
    let prepare = format!("globalThis.__openPencilBackdrop?.prepare({})", job.slot);
    evaluate(web, &prepare, false, move |response| {
        let job = job.clone();
        let slot = job.slot;
        let weak = owner.clone();
        let view = guest.clone();
        let pending = pending.clone();
        let done = done.clone();
        let finished: Done = Rc::new(move |result| {
            if live(&weak, epoch).is_none() {
                done(Err(CaptureError::NoContent));
                return;
            }
            let release = format!("globalThis.__openPencilBackdrop?.release({slot})");
            let view_next = view.clone();
            let weak = weak.clone();
            let job = job.clone();
            let pending = pending.clone();
            let done = done.clone();
            evaluate(&view, &release, false, move |restored| {
                if live(&weak, epoch).is_none() {
                    done(Err(CaptureError::NoContent));
                    return;
                }
                let replaced = restored.is_ok_and(|value| value == "restored")
                    && result
                        .as_ref()
                        .is_ok_and(|crop| pending.borrow_mut().replace(&job, crop));
                if !replaced {
                    pending.borrow_mut().value["truncated"] = true.into();
                }
                next(&weak, &view_next, epoch, pending.clone(), &done);
            });
        });
        if live(&owner, epoch).is_none() {
            finished(Err(CaptureError::NoContent));
        } else {
            match response.and_then(|encoded| tiles::Grid::from_wire(&encoded)) {
                Ok(grid) => {
                    tiles::capture(owner.clone(), guest.clone(), epoch, slot, grid, finished)
                }
                Err(error) => finished(Err(error)),
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composited_backdrop_keeps_its_origin_and_editable_foreground() {
        let input = json!({"root":{"children":[
            {"kind":"element","tag":"div","backdropCapture":1,
             "rect":{"x":0,"y":61,"w":480,"h":680},
             "styles":{"position":"absolute","background-image":"gradient","z-index":"0"},
             "children":[{"kind":"image","tag":"canvas","src":"old canvas pixels"}]},
            {"kind":"text","text":"Editable foreground"}
        ]}});
        let mut pending = Pending::collect(&input.to_string(), String::new()).unwrap();
        let job = pending.jobs.pop().unwrap();
        pending.replace(
            &job,
            &CaptureData::Png {
                bytes: vec![1, 2, 3],
                width: 960,
                height: 1360,
                name: "Web backdrop (snapshot)",
            },
        );
        let children = &pending.value["root"]["children"];
        assert_eq!(children[0]["rect"], input["root"]["children"][0]["rect"]);
        assert_eq!(children[0]["kind"], "image");
        assert_eq!(
            children[0]["styles"],
            json!({"position":"absolute","z-index":"0"})
        );
        assert!(children[0].get("children").is_none());
        assert_eq!(children[1], input["root"]["children"][1]);
    }
}
