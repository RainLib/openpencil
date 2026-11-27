//! Opt-in timing and endpoint checks against the real native widget host.
//! This is a CPU raster surface and direct host input, not an OS window.
#![cfg(all(feature = "gl-host", not(target_os = "windows")))]

use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

use op_editor_core::{ThemeMode, Viewport};
use op_host_native::{NativeBackend, NativeFrameBackend, WidgetHostNative};
use serde_json::{json, Value};
use skia_safe::{surfaces, AlphaType, ColorType, EncodedImageFormat, ImageInfo, Surface};

const WORKLOAD: &str = include_str!("../../../docs/testing/r11-render-performance/workload.json");
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

struct Raster {
    host: WidgetHostNative,
    surface: Surface,
    backend: NativeBackend,
    view: [f32; 3],
    time: u64,
}

fn numbers<const N: usize>(value: &Value) -> [f32; N] {
    std::array::from_fn(|i| value[i].as_f64().unwrap() as f32)
}

fn rgb(value: &Value) -> [u8; 3] {
    let s = value.as_str().unwrap();
    std::array::from_fn(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
}

fn elapsed(begin: Instant) -> f64 {
    begin.elapsed().as_secs_f64() * 1000.0
}

impl Raster {
    fn new(view: [f32; 3]) -> Self {
        let [w, h, dpr] = view;
        let mut host = WidgetHostNative::new();
        host.editor_state_mut().editor_ui.theme_mode = ThemeMode::Dark;
        host.editor_state_mut().editor_ui.sidebar_open = true;
        host.editor_state_mut().editor_ui.home.hide();
        Self {
            host,
            view,
            time: 1000,
            backend: NativeBackend::with_dpi(dpr),
            surface: surfaces::raster_n32_premul(((w * dpr) as i32, (h * dpr) as i32)).unwrap(),
        }
    }

    fn reset(&mut self, source: &Path, name: &str) {
        let doc = jian_ops_schema::load_str(&fs::read_to_string(source).unwrap())
            .unwrap()
            .value;
        self.host
            .install_open_document(doc, None, Some(format!("{name}.op")))
            .unwrap();
        let [w, h, _] = self.view;
        self.host.fit_content_to_viewport(w, h);
        self.advance(650);
        self.paint();
    }

    fn advance(&mut self, delta: u64) {
        self.time += delta;
        self.host.set_now_ms(self.time);
    }

    fn paint(&mut self) -> f64 {
        let [w, h, dpr] = self.view;
        let begin = Instant::now();
        let canvas = self.surface.canvas();
        let saved = canvas.save();
        canvas.scale((dpr, dpr));
        self.host.paint(
            &mut NativeFrameBackend::new(&mut self.backend, canvas),
            w,
            h,
        );
        canvas.restore_to_count(saved);
        elapsed(begin)
    }

    fn png(&mut self, path: &Path) {
        let bytes = self
            .surface
            .image_snapshot()
            .encode(None, EncodedImageFormat::PNG, 100)
            .unwrap();
        fs::write(path, bytes.as_bytes()).unwrap();
    }

    fn sample_scene(&mut self, scene: &Value) -> ScenePixels {
        let [w, h, dpr] = self.view;
        let (pw, ph) = ((w * dpr) as usize, (h * dpr) as usize);
        let info = ImageInfo::new(
            (pw as i32, ph as i32),
            ColorType::RGBA8888,
            AlphaType::Unpremul,
            None,
        );
        let mut pixels = vec![0; 4 * pw * ph];
        assert!(self.surface.read_pixels(&info, &mut pixels, 4 * pw, (0, 0)));
        let at = |x: usize, y: usize| &pixels[(4 * (y * pw + x))..(4 * (y * pw + x) + 3)];
        let target = rgb(&scene["anchor"]["rgb"]);
        let [ax, ay, aw, ah] = numbers(&scene["anchor"]["doc"]);
        let (mut l, mut t, mut r, mut b) = (pw, ph, 0, 0);
        for y in (132.0 * dpr) as usize..((h - 95.0) * dpr) as usize {
            let mut from = None;
            for x in (388.0 * dpr) as usize..=pw {
                if x < pw && at(x, y) == target {
                    from.get_or_insert(x);
                } else if let Some(run) = from.take() {
                    if x - run >= (5.0 * dpr) as usize {
                        l = l.min(run);
                        t = t.min(y);
                        r = r.max(x);
                        b = b.max(y + 1);
                    }
                }
            }
        }
        assert!(r > l && b > t, "no native scene anchor {target:?}");
        let width = (r - l) as f32 / dpr;
        let height = (b - t) as f32 / dpr;
        let scale = (width / aw + height / ah) / 2.0;
        let origin = [l as f32 / dpr - ax * scale, t as f32 / dpr - ay * scale];
        let doc_to_screen =
            |point: [f32; 2]| -> [f32; 2] { std::array::from_fn(|i| origin[i] + point[i] * scale) };
        let mut checks = Vec::new();
        for p in scene["checks"].as_array().unwrap() {
            let [x, y] = doc_to_screen(numbers(&p["at"]));
            checks.push(json!({"label": p["label"], "expected": p["rgb"],
                "observed": at((x*dpr) as usize, (y*dpr) as usize)}));
        }
        ScenePixels {
            origin,
            scale,
            drag: doc_to_screen(numbers(&scene["drag"]["doc"])),
            checks,
        }
    }

    fn settle(&mut self) {
        // Native normally schedules progressive gesture-end restoration. By
        // advancing the host clock here we let the same paths do their work.
        self.advance(480);
        self.paint();
        for _ in 0..20 {
            self.advance(17);
            self.paint();
        }
    }
}

struct ScenePixels {
    origin: [f32; 2],
    scale: f32,
    drag: [f32; 2],
    checks: Vec<Value>,
}

impl ScenePixels {
    fn json(&self) -> Value {
        json!({"origin": self.origin, "scale": self.scale, "drag": self.drag, "checks": self.checks})
    }
}

fn viewport(v: Viewport) -> Value {
    json!({"pan_x": v.pan_x, "pan_y": v.pan_y, "zoom": v.zoom})
}

fn coordinates(doc: &Value, id: &str) -> Option<[f64; 2]> {
    if doc.get("id").and_then(Value::as_str) == Some(id) {
        return Some([
            doc["x"].as_f64().unwrap_or(0.0),
            doc["y"].as_f64().unwrap_or(0.0),
        ]);
    }
    for names in ["pages", "children"] {
        if let Some(nodes) = doc[names].as_array() {
            if let Some(point) = nodes.iter().find_map(|n| coordinates(n, id)) {
                return Some(point);
            }
        }
    }
    None
}

fn drive(
    r: &mut Raster,
    workload: &Value,
    mode: &str,
    start: [f32; 2],
    ticks: usize,
) -> Vec<Value> {
    let [w, h, _] = r.view;
    let host = &mut r.host;
    if mode == "pan" {
        assert!(host.apply_pan_press(start[0], start[1]));
        host.set_space_pan(true);
    } else if mode == "drag" {
        host.apply_press(start[0], start[1], w, h);
    }
    let key = if mode == "pan" {
        "panDelta"
    } else {
        "dragDelta"
    };
    let delta: [f32; 2] = numbers(&workload[key]);
    let pace = 1000.0 / workload["hz"].as_f64().unwrap();
    let mut simulated_previous = 0;
    let mut frames = Vec::with_capacity(ticks);
    for i in 0..ticks {
        let ms = ((i + 1) as f64 * pace).round() as u64;
        r.advance(ms - simulated_previous);
        simulated_previous = ms;
        let t = Instant::now();
        let point: [f32; 2] = if mode == "pan" || mode == "drag" {
            std::array::from_fn(|j| start[j] + delta[j] * (i + 1) as f32 / ticks as f32)
        } else {
            start
        };
        let wheel = if mode == "zoom" {
            // Web normalizes Ctrl+wheel sign and uses a 4x gain. This
            // adapter feeds the same delta into native's pinch handler.
            Some(
                if i as u64 % workload["zoomPeriod"].as_u64().unwrap()
                    < workload["zoomInTicks"].as_u64().unwrap()
                {
                    4.0
                } else {
                    -4.0
                },
            )
        } else {
            None
        };
        let handled = match mode {
            "pan" | "drag" => r.host.apply_cursor_move(point[0], point[1]),
            "zoom" => r
                .host
                .apply_pinch_gesture(point[0], point[1], wheel.unwrap(), w, h),
            "idle" => false,
            _ => unreachable!(),
        };
        let input_ms = elapsed(t);
        let paint_ms = r.paint();
        frames.push(json!({"tick": i, "simulated_ms": ms, "point": point, "wheel": wheel,
            "input_ms": input_ms, "handled": handled, "paint_ms": paint_ms,
            "viewport_hot": r.host.interaction_degrade_active(), "cache": r.host.pan_cache_stats()}));
    }
    if mode == "pan" || mode == "drag" {
        r.host.apply_release_with_viewport(w, h);
        if mode == "pan" {
            r.host.set_space_pan(false);
        }
    }
    frames
}

fn checks_failed(data: &ScenePixels) -> Vec<String> {
    data.checks
        .iter()
        .filter_map(|check| {
            let actual: [f32; 3] = numbers(&check["observed"]);
            let expected: [f32; 3] = numbers(&check["expected"]);
            (!actual
                .into_iter()
                .zip(expected)
                .all(|(a, b)| (a - b).abs() <= 5.0))
            .then(|| format!("{check}"))
        })
        .collect()
}

#[test]
#[ignore = "Run explicitly in release with R11_NATIVE_OUT pointing to a scratch directory"]
fn r11_native_raster_replay() {
    let output = PathBuf::from(std::env::var_os("R11_NATIVE_OUT").expect("R11_NATIVE_OUT"));
    fs::create_dir_all(&output).unwrap();
    let smoke = std::env::var_os("R11_NATIVE_SMOKE").is_some();
    let workload: Value = serde_json::from_str(WORKLOAD).unwrap();
    let repeats = if smoke {
        1
    } else {
        workload["repetitions"].as_u64().unwrap()
    };
    let ticks = if smoke {
        30
    } else {
        workload["ticks"].as_u64().unwrap() as usize
    };
    let mut raster = Raster::new(numbers(&workload["viewport"]));
    let cases: Vec<_> = ["vector", "ordinary-effects", "glass-masks", "routed"]
        .into_iter()
        .filter(|name| std::env::var("R11_NATIVE_SCENE").map_or(true, |filter| filter == *name))
        .collect();
    let prepare = |r: &mut Raster, name: &str, mode: &str| {
        let scene = &workload["scenes"][name];
        let source = Path::new(ROOT).join(scene["source"].as_str().unwrap());
        r.reset(&source, name);
        let before = r.sample_scene(scene);
        let start = match mode {
            "drag" => before.drag,
            "zoom" => numbers(&workload["zoomAnchor"]),
            _ => numbers(&workload["panStart"]),
        };
        (before, start)
    };
    assert!(!cases.is_empty());
    for name in &cases {
        for mode in ["pan", "drag", "zoom"] {
            let (_, start) = prepare(&mut raster, name, mode);
            drive(&mut raster, &workload, mode, start, 30);
            raster.settle();
        }
    }
    for rep in 1..=repeats {
        let mut order = cases.clone();
        if rep % 2 == 0 {
            order.reverse();
        }
        for name in order {
            let scene = &workload["scenes"][name];
            for mode in ["idle", "pan", "drag", "zoom"] {
                let dir = output.join(format!("{name}-{mode}-{rep}"));
                fs::create_dir_all(&dir).unwrap();
                let (before, start) = prepare(&mut raster, name, mode);
                let doc_before = serde_json::to_value(&raster.host.editor_state().doc).unwrap();
                let vp_before = raster.host.editor_state().viewport;
                let cache_before = raster.host.pan_cache_stats();
                raster.png(&dir.join("before.png"));
                let frames = drive(&mut raster, &workload, mode, start, ticks);
                let active = raster.sample_scene(scene);
                raster.png(&dir.join("last-active.png"));
                if mode == "drag" {
                    let [w, h, _] = raster.view;
                    raster.host.apply_press(780.0, 163.0, w, h);
                    raster.host.apply_release_with_viewport(w, h);
                }
                raster.settle();
                let after = raster.sample_scene(scene);
                raster.png(&dir.join("settled.png"));
                let doc_after = serde_json::to_value(&raster.host.editor_state().doc).unwrap();
                let vp_after = raster.host.editor_state().viewport;
                let node = scene["drag"]["id"].as_str().unwrap();
                let old_node = coordinates(&doc_before, node);
                let new_node = coordinates(&doc_after, node);
                let mut failures = checks_failed(&before);
                failures.extend(checks_failed(&after));
                if mode == "drag" {
                    let [old_x, old_y] = old_node.unwrap();
                    let [new_x, new_y] = new_node.unwrap();
                    let [dx, dy] = numbers(&workload["dragDelta"]);
                    if ((new_x - old_x) as f32 * vp_before.zoom - dx).abs() > 5.0
                        || ((new_y - old_y) as f32 * vp_before.zoom - dy).abs() > 5.0
                    {
                        failures.push(format!(
                            "the intended node did not drag: {old_node:?} -> {new_node:?}"
                        ));
                    }
                } else if doc_before != doc_after {
                    failures.push("a viewport gesture changed the document".into());
                }
                if mode == "pan" {
                    let [dx, dy] = numbers(&workload["panDelta"]);
                    if (vp_after.pan_x - vp_before.pan_x - dx).abs() > 2.0
                        || (vp_after.pan_y - vp_before.pan_y - dy).abs() > 2.0
                    {
                        failures.push("wrong pan endpoint".into());
                    }
                }
                if mode == "zoom" && vp_after.zoom / vp_before.zoom <= 1.015 {
                    failures.push("zoom never changed".into());
                }
                if (mode == "idle" || mode == "drag") && vp_before != vp_after {
                    failures.push("editor camera moved".into());
                }
                let record = json!({"name": name, "mode": mode, "rep": rep,
                    "backend": "native-skia-cpu-raster", "viewport": raster.view,
                    "ticks": ticks, "hz": workload["hz"], "frames": frames,
                    "before": before.json(), "active": active.json(), "after": after.json(),
                    "view_before": viewport(vp_before), "view_after": viewport(vp_after),
                    "cache_before": cache_before, "node_before": old_node, "node_after": new_node,
                    "failures": failures});
                fs::write(
                    dir.join("trace.json"),
                    serde_json::to_vec_pretty(&record).unwrap(),
                )
                .unwrap();
                println!("{name}-{mode}-{rep}: {ticks} frames");
                assert!(failures.is_empty(), "{name}-{mode}-{rep}: {failures:?}");
            }
        }
    }
}
