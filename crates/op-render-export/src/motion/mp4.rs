//! Feed the native raster frames to the shared Rust MP4 encoder.

use std::io::{Seek, Write};

use op_motion_export::FrameClock;

use super::render::FrameRenderer;
use crate::ExportError;

pub(super) fn available() -> bool {
    cfg!(any(
        target_os = "macos",
        target_os = "linux",
        target_os = "windows"
    ))
}

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
pub(super) fn encode<W: Write + Seek>(
    writer: W,
    renderer: &FrameRenderer,
    clock: FrameClock,
) -> Result<(), ExportError> {
    let size = renderer.size();
    let mut encoder = op_motion_export::Mp4Encoder::new(writer, size, clock)?;
    #[cfg(feature = "raster-trace")]
    let trace = std::env::var_os("OP_R23_TRACE_MP4").is_some();
    #[cfg(feature = "raster-trace")]
    if trace {
        eprintln!(
            "[r23-mp4] encoder opened, {}x{}, frames={}",
            size.0,
            size.1,
            clock.frame_count()
        );
    }
    let mut rgba = vec![0; size.0 as usize * size.1 as usize * 4];
    for index in 0..clock.frame_count() {
        renderer.read_rgba(clock.time_at(index), &mut rgba)?;
        encoder.push_rgba(&rgba)?;
    }
    encoder.finish()?;
    #[cfg(feature = "raster-trace")]
    if trace {
        eprintln!("[r23-mp4] encoder finished");
    }
    Ok(())
}

#[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
pub(super) fn encode<W: Write + Seek>(
    _: W,
    _: &FrameRenderer,
    _: FrameClock,
) -> Result<(), ExportError> {
    Err(ExportError::Mp4EncoderUnavailable)
}
