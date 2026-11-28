//! Write the original two product decodes, using the existing strict test's decoder.

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::PathBuf;

use serde_json::{json, Value};

use super::decode;

#[test]
#[ignore = "requires the original R16 product MP4s in OP_BROWSER_MP4 and OP_DAEMON_MP4"]
fn capture_r46_decoded_i420() {
    let root = PathBuf::from(std::env::var_os("OP_MP4_ATTRIBUTION_DIR").unwrap());
    let mut receipts = serde_json::Map::new();
    for (host, var) in [("web", "OP_BROWSER_MP4"), ("native", "OP_DAEMON_MP4")] {
        let input = PathBuf::from(std::env::var_os(var).expect(var));
        let (timing, frames) = decode(fs::read(&input).unwrap());
        let raw = format!("{host}-decoded.i420");
        let mut out = BufWriter::new(File::create(root.join(&raw)).unwrap());
        let (width, height) = (frames[0].width, frames[0].height);
        assert_eq!((width, height, frames.len()), (384, 240, 13), "{host}");
        for frame in &frames {
            assert_eq!((frame.width, frame.height), (width, height));
            assert_eq!(frame.y.len(), width * height);
            assert_eq!(frame.u.len(), width * height / 4);
            assert_eq!(frame.v.len(), width * height / 4);
            for plane in [&frame.y, &frame.u, &frame.v] {
                out.write_all(plane).unwrap();
            }
        }
        out.flush().unwrap();

        let samples: Vec<Value> = timing
            .samples
            .iter()
            .map(|&(pts, ticks, cts, sync)| {
                json!({"pts": pts, "durationTicks": ticks, "compositionOffset": cts, "sync": sync})
            })
            .collect();
        receipts.insert(
            host.into(),
            json!({
                "product": input, "raw": raw,
                "width": width, "height": height, "timescale": timing.timescale,
                "durationMsTruncated": timing.duration.as_millis(), "samples": samples,
            }),
        );
    }
    let receipt =
        json!({"format": "packed frames, planes Y then Cb then Cr", "products": receipts});
    fs::write(
        root.join("i420-decode.json"),
        serde_json::to_vec_pretty(&receipt).unwrap(),
    )
    .unwrap();
}

#[test]
#[ignore = "requires the two real R55 worker exports in OP_R55_WORKER_PROOF"]
fn capture_r55_relative_image_pixels() {
    let root = PathBuf::from(std::env::var_os("OP_R55_WORKER_PROOF").unwrap());
    let rgb_left = [232, 42, 36, 255].repeat(super::WIDTH * 2);
    let rgb_right = [20, 198, 246, 255].repeat(super::WIDTH * 2);
    let expected = [rgb_left, rgb_right].map(|rgba| super::reference_yuv(&rgba).map(|p| p[0]));
    let mut notes = Vec::new();
    for (name, swapped) in [("relative.mp4", false), ("relative-changed.mp4", true)] {
        let (timing, frames) = decode(fs::read(root.join(name)).unwrap());
        assert_eq!(timing.timescale, 12);
        assert_eq!(frames.len(), 13);
        for (index, &(pts, ticks, offset, sync)) in timing.samples.iter().enumerate() {
            assert_eq!((pts, ticks, offset, sync), (index as u64, 1, 0, index == 0));
        }
        for i in [0, 6, 12] {
            let frame = &frames[i];
            assert_eq!((frame.width, frame.height), (640, 240));
            for (x, y, side) in [(444, 60, 0), (564, 60, 1), (444, 176, 0), (564, 176, 1)] {
                let at = y * frame.width + x;
                let uv_at = (y / 2) * (frame.width / 2) + x / 2;
                let actual = [frame.y[at], frame.u[uv_at], frame.v[uv_at]];
                let want = expected[if swapped { 1 - side } else { side }];
                assert!(
                    actual.iter().zip(want).all(|(&a, b)| a.abs_diff(b) <= 6),
                    "{name} frame {i} at {x},{y}: {actual:?} vs {want:?}"
                );
                notes.push(
                    json!({"file":name,"frame":i,"point":[x,y],"i420":actual,"expected":want}),
                );
            }
        }
    }
    fs::write(
        root.join("relative-pixels.json"),
        serde_json::to_vec_pretty(&notes).unwrap(),
    )
    .unwrap();
}
