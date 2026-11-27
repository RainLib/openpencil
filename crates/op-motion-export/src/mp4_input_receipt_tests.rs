//! Reproject the captured product RGBAs through the real encoder's converter.
//! This does not feed any frames into either product.

use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::PathBuf;

use super::{convert_to_i420, YuvFrame};

#[test]
#[ignore = "requires the fresh 13-frame R16 product readbacks in OP_MP4_ATTRIBUTION_DIR"]
fn capture_r46_i420_encoder_inputs() {
    const SIZE: (usize, usize) = (384, 240);
    const STRIDE: usize = SIZE.0 * SIZE.1 * 4;
    const FRAME_COUNT: usize = 13;
    let root = PathBuf::from(std::env::var_os("OP_MP4_ATTRIBUTION_DIR").unwrap());
    let mut yuv = YuvFrame::black(SIZE.0, SIZE.1);
    for host in ["web", "native"] {
        let rgba = fs::read(root.join(format!("{host}-readback.rgba"))).unwrap();
        assert_eq!(rgba.len(), STRIDE * FRAME_COUNT, "{host}");
        let path = root.join(format!("{host}-encoder-input.i420"));
        let mut out = BufWriter::new(File::create(path).unwrap());
        for frame in rgba.chunks_exact(STRIDE) {
            assert!(frame.chunks_exact(4).all(|pixel| pixel[3] == 255));
            convert_to_i420(frame, SIZE.0, SIZE.1, &mut yuv);
            for plane in [&yuv.y, &yuv.u, &yuv.v] {
                out.write_all(plane).unwrap();
            }
        }
        out.flush().unwrap();
    }
    println!("Reprojected both readbacks via convert_to_i420: {FRAME_COUNT} frames, 384×240 planar Y/Cb/Cr");
}
