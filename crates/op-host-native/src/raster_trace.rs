//! Opt-in raster-only evidence from existing texture passes, never used by
//! shipped hosts. Stored bytes are premultiplied RGBA, not PNG or encoder input.

use serde_json::{json, Value};
use skia_safe::{
    surfaces, AlphaType, Canvas, Color, ColorType, IPoint, Image, ImageInfo, Matrix, Paint, Rect,
};
use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
};

thread_local! {
    static ACTIVE: RefCell<Option<Trace>> = const { RefCell::new(None) };
}

struct Trace {
    dir: PathBuf,
    layers: usize,
    events: Vec<Value>,
}

#[derive(Clone, Copy)]
pub(crate) struct Layer {
    pub(crate) id: usize,
    pub(crate) origin: [i32; 2],
}

pub(crate) const ROOT: Layer = Layer {
    id: 0,
    origin: [0, 0],
};

/// Call around a single CPU raster sample. The sink is thread scoped and
/// drops even if the test unwinds.
pub fn capture<R>(dir: &Path, run: impl FnOnce() -> R) -> R {
    fs::create_dir_all(dir).unwrap();
    ACTIVE.with_borrow_mut(|active| {
        assert!(active.is_none());
        *active = Some(Trace {
            dir: dir.to_owned(),
            layers: 0,
            events: Vec::new(),
        });
    });
    struct End;
    impl Drop for End {
        fn drop(&mut self) {
            let trace = ACTIVE.with_borrow_mut(Option::take).unwrap();
            if !std::thread::panicking() {
                fs::write(
                    trace.dir.join("trace.json"),
                    serde_json::to_vec_pretty(&trace.events).unwrap(),
                )
                .unwrap();
            }
        }
    }
    let _end = End;
    run()
}

pub(crate) fn matrix(matrix: &Matrix) -> [f32; 9] {
    let mut out = [0.0; 9];
    matrix.get_9(&mut out);
    out
}

pub(crate) fn begin(
    parent: Layer,
    origin: IPoint,
    canvas: &Canvas,
    parent_matrix: &Matrix,
    backdrop: bool,
) -> Option<Layer> {
    ACTIVE.with_borrow_mut(|active| {
        let trace = active.as_mut()?;
        trace.layers += 1;
        let layer = Layer {
            id: trace.layers,
            origin: [parent.origin[0] + origin.x, parent.origin[1] + origin.y],
        };
        let info = canvas.image_info();
        trace.events.push(json!({
            "stage": "begin", "layer": layer.id, "parent": parent.id, "origin": layer.origin,
            "offset": [origin.x, origin.y], "size": [info.width(), info.height()],
            "ctm": matrix(&canvas.local_to_device_as_3x3()), "parentCtm": matrix(parent_matrix),
            "backdrop": backdrop,
        }));
        Some(layer)
    })
}

fn pixels(
    stage: &str,
    layer: Layer,
    origin: [i32; 2],
    info: ImageInfo,
    details: Value,
    read: impl FnOnce(&ImageInfo, &mut [u8], usize) -> bool,
) {
    ACTIVE.with_borrow_mut(|active| {
        let Some(trace) = active.as_mut() else {
            return;
        };
        let (w, h) = (info.width() as usize, info.height() as usize);
        let info = ImageInfo::new(
            (w as i32, h as i32),
            ColorType::RGBA8888,
            AlphaType::Premul,
            info.color_space(),
        );
        let mut buffer = vec![0; 4 * w * h];
        assert!(
            read(&info, &mut buffer, 4 * w),
            "read {stage} layer {}",
            layer.id
        );
        let file = format!("{:03}-{stage}.rgba", trace.events.len());
        fs::write(trace.dir.join(&file), buffer).unwrap();
        trace.events.push(json!({
            "stage": stage, "layer": layer.id, "origin": origin, "size": [w, h], "file": file,
            "details": details,
        }));
    });
}

pub(crate) fn canvas(stage: &str, layer: Layer, input: &Canvas, details: Value) {
    pixels(
        stage,
        layer,
        layer.origin,
        input.image_info(),
        details,
        |info, bytes, stride| input.read_pixels(info, bytes, stride, (0, 0)),
    );
}

pub(crate) fn image(stage: &str, layer: Layer, origin: [i32; 2], input: &Image, details: Value) {
    pixels(
        stage,
        layer,
        origin,
        input.image_info().clone(),
        details,
        |info, bytes, stride| {
            input.read_pixels(
                info,
                bytes,
                stride,
                (0, 0),
                skia_safe::image::CachingHint::Disallow,
            )
        },
    );
}

pub(crate) fn unclipped(layer: Layer, input: &Canvas, rect: Rect, paint: &Paint) {
    let mut scratch = surfaces::raster(&input.image_info(), None, None).unwrap();
    let canvas = scratch.canvas();
    canvas.clear(Color::TRANSPARENT);
    canvas.set_matrix(&input.local_to_device());
    canvas.draw_rect(rect, paint);
    self::canvas("shader-unclipped", layer, canvas, Value::Null);
}
