//! Compare the two real MP4s and two encoder-only controls without
//! weakening the original exact product-to-product gate.

use std::fs;
use std::io::Cursor;
use std::path::PathBuf;

use op_motion_export::{FrameClock, Mp4Encoder};
use rusty_h264_common::YuvFrame;
use serde_json::{json, Value};

const WIDTH: usize = 384;
const HEIGHT: usize = 240;
const STRIDE: usize = WIDTH * HEIGHT * 4;
const FPS: u32 = 12;
const COUNT: usize = 13;

#[test]
#[ignore = "capture the real Web and daemon MP4s and both traces via scripts/render-parity/mp4-attribution.md"]
fn mp4_controlled_frame_inputs_isolate_raster_from_encoder() {
    let dir = PathBuf::from(std::env::var_os("OP_MP4_ATTRIBUTION_DIR").unwrap());
    let read = |file: &str| fs::read(dir.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
    let browser_meta = |file: &str| serde_json::from_slice::<Value>(&read(file)).unwrap();
    for (meta, file, input) in [
        (
            browser_meta("web-readback.json"),
            "web-mount.mp4",
            "unmodified product readPixels",
        ),
        (
            browser_meta("web-fed-native.json"),
            "web-encoder-on-native.mp4",
            "native-readback.rgba",
        ),
    ] {
        assert_eq!(meta["file"], file);
        assert_eq!(meta["input"], input);
        assert_eq!(meta["frameCount"], COUNT);
        assert_eq!(meta["motionRequests"], json!([]));
        assert_eq!(meta["surface"]["gpu"], false);
        assert_eq!(meta["surface"]["premul"], true);
        assert_eq!(meta["surface"]["rgba8888"], true);
    }
    let native = read("native-readback.rgba");
    let web = read("web-readback.rgba");
    let native_storage = read("native-raster.rgba");
    let web_storage = read("web-raster.rgba");
    let control_input = read("web-fed-native.rgba");
    let explicit_srgb = read("native-explicit-srgb.rgba");
    for frames in [
        &native,
        &web,
        &native_storage,
        &web_storage,
        &control_input,
        &explicit_srgb,
    ] {
        assert_eq!(frames.len(), STRIDE * COUNT);
        assert!(frames.chunks_exact(4).all(|pixel| pixel[3] == 255));
    }
    assert_eq!(
        native, control_input,
        "fixed native frames supplied to Web encoder"
    );

    let native_mp4 = read("daemon-mount.mp4");
    let web_mp4 = read("web-mount.mp4");
    let control_mp4 = read("web-encoder-on-native.mp4");
    let native_replay = encode(&native);
    let web_replay = encode(&web);
    fs::write(dir.join("native-encoder-on-native.mp4"), &native_replay).unwrap();
    fs::write(dir.join("native-encoder-on-web.mp4"), &web_replay).unwrap();

    let (native_timing, actual_native) = super::decode(native_mp4.clone());
    let (web_timing, actual_web) = super::decode(web_mp4.clone());
    let (control_timing, control) = super::decode(control_mp4.clone());
    let (native_replay_timing, native_again) = super::decode(native_replay.clone());
    let (web_replay_timing, web_again) = super::decode(web_replay.clone());
    let timings_match = native_timing == web_timing
        && native_timing == control_timing
        && native_timing == native_replay_timing
        && native_timing == web_replay_timing;
    let clock = FrameClock::new(FPS, Some(1_000)).unwrap();
    assert_eq!(native_timing.samples.len(), COUNT);
    assert_eq!(native_timing.timescale, FPS);
    let timestamps: Vec<Value> = native_timing
        .samples
        .iter()
        .enumerate()
        .map(|(index, &(pts, duration, cts, sync))| {
            assert_eq!((pts, duration, cts), (index as u64, 1, 0));
            json!({
                "index": index, "sampleMs": clock.time_at(index as u64),
                "ptsTicks": pts, "timebase": "1/12",
                "ptsSeconds": format!("{:.9}", pts as f64 / f64::from(FPS)),
                "durationTicks": duration, "compositionOffset": cts, "keyframe": sync,
            })
        })
        .collect();
    let native_control = decoded_diff(&control, &native_again);
    let web_control = decoded_diff(&actual_web, &web_again);
    let actual_raster = rgba_diff(&web_storage, &native_storage);
    let actual_readback = rgba_diff(&web, &native);
    let actual_decoded = decoded_diff(&actual_web, &actual_native);
    let primitive = |stage: &str| {
        let left = read(&format!("web-{stage}-probe.rgba"));
        let right = read(&format!("native-{stage}-probe.rgba"));
        assert_eq!(left.len(), STRIDE);
        assert_eq!(right.len(), STRIDE);
        rgba_diff(&left, &right)
    };
    let report = json!({
        "width": WIDTH, "height": HEIGHT, "frameCount": COUNT, "timescale": FPS,
        "timestamps": timestamps,
        "durationMsTruncated": native_timing.duration.as_millis(),
        "allSampleTimingAndKeyframesEqual": timings_match,
        "nativeReadbackEqualsRaster": native == native_storage,
        "webReadbackEqualsRaster": web == web_storage,
        "webVsNativeRaster": actual_raster,
        "webVsNativeReadback": actual_readback,
        "nativeExplicitSrgbEqualsProductRaster": explicit_srgb == native_storage,
        "webVsNativeExplicitSrgb": rgba_diff(&web_storage, &explicit_srgb),
        "identicalPrimitiveInputs": {
            "aaRoundedClip": primitive("clip"),
            "afterCompositeAt60Percent": primitive("composite"),
        },
        "webVsNativeDecoded": actual_decoded,
        "encoderControlUsingNativeFrames": {
            "identicalMp4Bytes": control_mp4 == native_replay,
            "identicalToDaemonProduct": native_replay == native_mp4,
            "decodedDifference": native_control,
        },
        "encoderControlUsingWebFrames": {
            "identicalMp4Bytes": web_replay == web_mp4,
            "decodedDifference": web_control,
        },
    });
    fs::write(
        dir.join("mp4-attribution.json"),
        serde_json::to_vec_pretty(&report).unwrap(),
    )
    .unwrap();
    println!(
        "first changed raster pixel: {}; first decoded difference: {}",
        report["webVsNativeRaster"]["first"], report["webVsNativeDecoded"]["first"]
    );
    println!(
        "controlled encoder equality and timestamps: {}",
        report["allSampleTimingAndKeyframesEqual"]
    );
    assert!(timings_match);
    assert_eq!(native, native_storage, "native readback");
    assert_eq!(web, web_storage, "Web readback");
    assert_ne!(&web[..STRIDE], &web[STRIDE * (COUNT - 1)..], "live motion");
    assert_ne!(
        &native[..STRIDE],
        &native[STRIDE * (COUNT - 1)..],
        "live motion"
    );
    assert_eq!(
        decoded_diff(&native_again, &actual_native)["maxYuvChannelError"],
        0
    );
    assert_eq!(
        native_control["maxYuvChannelError"], 0,
        "identical native frames"
    );
    assert_eq!(
        web_control["maxYuvChannelError"], 0,
        "identical browser frames"
    );
}

fn encode(frames: &[u8]) -> Vec<u8> {
    let clock = FrameClock::new(FPS, Some(1_000)).unwrap();
    let mut output = Cursor::new(Vec::new());
    let mut encoder = Mp4Encoder::new(&mut output, (WIDTH as i32, HEIGHT as i32), clock).unwrap();
    for frame in frames.chunks_exact(STRIDE) {
        encoder.push_rgba(frame).unwrap();
    }
    encoder.finish().unwrap();
    output.into_inner()
}

fn rgba_diff(web: &[u8], native: &[u8]) -> Value {
    let mut max = 0;
    let mut first = None;
    let mut per_frame = Vec::new();
    for (index, (a, b)) in web
        .chunks_exact(STRIDE)
        .zip(native.chunks_exact(STRIDE))
        .enumerate()
    {
        let mut changes = 0;
        let mut frame_max = 0;
        for (pixel, (left, right)) in a.chunks_exact(4).zip(b.chunks_exact(4)).enumerate() {
            if left != right {
                changes += 1;
                first.get_or_insert_with(|| json!({
                    "frame": index, "x": pixel % WIDTH, "y": pixel / WIDTH, "web": left, "native": right,
                }));
                for (&v, &w) in left.iter().zip(right) {
                    frame_max = frame_max.max(v.abs_diff(w));
                }
            }
        }
        max = max.max(frame_max);
        per_frame
            .push(json!({"frame": index, "changedPixels": changes, "maxChannelError": frame_max}));
    }
    json!({"first": first, "maxChannelError": max, "perFrame": per_frame})
}

fn decoded_diff(web: &[YuvFrame], native: &[YuvFrame]) -> Value {
    let mut maximum = 0;
    let mut rgb_maximum = 0;
    let mut first = None;
    let mut rows = Vec::new();
    for (index, (web, native)) in web.iter().zip(native).enumerate() {
        assert_eq!((web.width, web.height), (WIDTH, HEIGHT));
        assert_eq!((native.width, native.height), (WIDTH, HEIGHT));
        let mut plane_stats = Vec::new();
        for (plane, stride, web, native) in [
            ("Y", WIDTH, &web.y, &native.y),
            ("Cb", WIDTH / 2, &web.u, &native.u),
            ("Cr", WIDTH / 2, &web.v, &native.v),
        ] {
            assert_eq!(web.len(), native.len());
            let (mut max, mut total, mut changed) = (0, 0_u64, 0);
            for (offset, (&a, &b)) in web.iter().zip(native).enumerate() {
                let diff = a.abs_diff(b);
                max = max.max(diff);
                total += u64::from(diff);
                if diff != 0 {
                    changed += 1;
                    first.get_or_insert_with(|| {
                        json!({
                            "frame": index, "plane": plane, "offset": offset,
                            "xInPlane": offset % stride, "yInPlane": offset / stride,
                            "web": a, "native": b,
                        })
                    });
                }
            }
            maximum = maximum.max(max);
            plane_stats.push(json!({
                "plane": plane, "changedSamples": changed, "max": max,
                "mean": total as f64 / web.len() as f64,
            }));
        }
        let rgb_max = (0..WIDTH * HEIGHT)
            .flat_map(|i| {
                rgb(web, i)
                    .into_iter()
                    .zip(rgb(native, i))
                    .map(|(a, b)| a.abs_diff(b))
            })
            .max()
            .unwrap();
        rgb_maximum = rgb_maximum.max(rgb_max);
        rows.push(json!({"frame": index, "yuv": plane_stats, "maxRgbChannelError": rgb_max}));
    }
    json!({"first": first, "maxYuvChannelError": maximum, "maxRgbChannelError": rgb_maximum,
           "rgbSampling": "BT.601 limited-range, nearest I420 chroma",
           "perFrame": rows})
}

fn rgb(frame: &YuvFrame, pixel: usize) -> [u8; 3] {
    // An explicit diagnostic projection, not a claim about decoder-specific
    // chroma upsampling (e.g. FFmpeg). The parity gate compares I420 itself.
    let uv = pixel / WIDTH / 2 * (WIDTH / 2) + (pixel % WIDTH) / 2;
    let y = (f64::from(frame.y[pixel]) - 16.0) * (255.0 / 219.0);
    let u = (f64::from(frame.u[uv]) - 128.0) * (255.0 / 224.0);
    let v = (f64::from(frame.v[uv]) - 128.0) * (255.0 / 224.0);
    [
        y + 1.402 * v,
        y - 0.344_136 * u - 0.714_136 * v,
        y + 1.772 * u,
    ]
    .map(|channel| channel.round().clamp(0.0, 255.0) as u8)
}
