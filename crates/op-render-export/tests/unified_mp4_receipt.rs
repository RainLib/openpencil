//! Independent, non-network invocation of the desktop file export pipeline.

#![cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]

use std::{fs, io::Cursor, path::PathBuf};

use mp4::Mp4Reader;
use op_editor_core::motion_export::{
    motion_export_choices, MotionExportBackground, MotionExportFormat, MotionExportRequest,
    MotionExportTrigger,
};
use op_editor_core::{EditorState, NodeId};
use op_render_export::{export_editor_state_to_path, EditorExportScope};
use rusty_h264_decoder::Decoder;
use serde_json::json;

#[test]
#[ignore = "prepare the standalone R23 fixture and set OP_R23_MP4_RECEIPTS"]
fn desktop_file_export_of_r23_fixture() {
    let dir = PathBuf::from(std::env::var_os("OP_R23_MP4_RECEIPTS").unwrap());
    let raw = fs::read_to_string(dir.join("unified-source.op")).unwrap();
    let doc = op_pen_loader::load_canonical(&raw).unwrap().value;
    let mut state = EditorState::from_document(doc);
    op_pen_loader::apply_editor_meta(
        &mut state,
        op_pen_loader::extract_editor_meta(&raw).unwrap(),
    );
    let selected = NodeId::new("effect-board");
    state.selection.anchor = selected.clone();
    state.selection.set = vec![selected];
    let choice = motion_export_choices(&state)
        .into_iter()
        .find(|choice| choice.trigger == MotionExportTrigger::Mount)
        .expect("selected board's Mount clip on page 2");
    assert_eq!(state.ui.active_page_index, 1);
    assert_eq!(choice.duration_ms, Some(1_000));
    let request = MotionExportRequest {
        root_id: choice.root_id,
        format: MotionExportFormat::Mp4,
        trigger: choice.trigger,
        fps: 12,
        scale: 1.0,
        duration_ms: None,
        repeat: true,
        background: MotionExportBackground::White,
        reduced_motion: Some(false),
    };
    let target = dir.join("desktop-direct.mp4");
    export_editor_state_to_path(&state, &EditorExportScope::Motion(request), &target).unwrap();
    let evidence = inspect_mp4(fs::read(target).unwrap());
    fs::write(
        dir.join("desktop-samples.json"),
        serde_json::to_string_pretty(&evidence).unwrap(),
    )
    .unwrap();
}

fn inspect_mp4(raw: Vec<u8>) -> serde_json::Value {
    let size = raw.len() as u64;
    let mut reader = Mp4Reader::read_header(Cursor::new(raw), size).unwrap();
    let track = &reader.tracks()[&1];
    assert_eq!(reader.tracks().len(), 1, "this is the no-audio fixture");
    assert_eq!(
        (track.width(), track.height(), track.timescale()),
        (384, 240, 12)
    );
    assert_eq!(reader.sample_count(1).unwrap(), 13);
    fn append_nal(buf: &mut Vec<u8>, nal: &[u8]) {
        buf.extend_from_slice(&[0, 0, 0, 1]);
        buf.extend_from_slice(nal);
    }
    let mut stream = Vec::new();
    append_nal(&mut stream, track.sequence_parameter_set().unwrap());
    append_nal(&mut stream, track.picture_parameter_set().unwrap());
    let mut samples = Vec::new();
    for index in 1..=13 {
        let sample = reader.read_sample(1, index).unwrap().unwrap();
        let pts = i64::try_from(sample.start_time).unwrap() + i64::from(sample.rendering_offset);
        assert_eq!(pts, i64::from(index - 1));
        assert_eq!((sample.duration, sample.is_sync), (1, index == 1));
        samples.push(json!({"pts": pts, "ticks": sample.duration, "keyframe": sample.is_sync}));
        let mut avcc = sample.bytes.as_ref();
        while !avcc.is_empty() {
            let length = u32::from_be_bytes(avcc[..4].try_into().unwrap()) as usize;
            let (nal, rest) = avcc[4..].split_at(length);
            append_nal(&mut stream, nal);
            avcc = rest;
        }
    }
    let frames = Decoder::new().decode_stream(&stream).unwrap();
    assert_eq!(frames.len(), 13);
    assert_ne!(
        frames[0].y, frames[12].y,
        "the selected clip really animates"
    );
    let white_corners: Vec<_> = frames
        .iter()
        .map(|frame| {
            let corners = [
                frame.y[0],
                frame.y[383],
                frame.y[239 * 384],
                frame.y[240 * 384 - 1],
            ];
            assert!(
                corners.iter().all(|&y| y >= 225),
                "white matte: {corners:?}"
            );
            assert!(
                frame.y[120 * 384 + 192] < 100,
                "board is not an all-white image"
            );
            corners
        })
        .collect();
    json!({"width": 384, "height": 240, "timescale": 12, "samples": samples, "cornerY": white_corners})
}
