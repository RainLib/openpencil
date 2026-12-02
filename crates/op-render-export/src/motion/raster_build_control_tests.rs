//! Same-native-binary precision control. Never compiled into a host.

use super::*;
use std::ptr::{addr_of_mut, read_volatile, write_volatile};

// Private testing symbols in the verified m148 arm64 archive. Do not use
// these as a host API; other Skia builds need not expose them.
extern "C" {
    static mut gSkForceRasterPipelineBlitter: u8;
    static mut gForceHighPrecisionRasterPipeline: u8;
}

struct Reset(*mut u8);

impl Drop for Reset {
    fn drop(&mut self) {
        // SAFETY: the same isolated test thread owns this flag for its
        // lifetime. The restore calls completed on this thread.
        unsafe { write_volatile(self.0, 0) };
    }
}

/// Invoke this test by exact name as the only test in a fresh process,
/// once per mode. Skia's globals are not safe to change during concurrent
/// rendering. These test-only writes do not change any library or file.
#[test]
#[ignore = "run this exact test alone in a fresh process for each R20 mode"]
fn capture_raster_same_build_control() {
    let (_, name) = concat!(module_path!(), "::capture_raster_same_build_control")
        .split_once("::")
        .unwrap();
    assert!(
        std::env::args().skip(1).eq([
            name,
            "--exact",
            "--ignored",
            "--nocapture",
            "--test-threads=1",
        ]),
        "run only {name} --exact --ignored --nocapture --test-threads=1 in a fresh process"
    );
    let dir = PathBuf::from(std::env::var_os("OP_MP4_ATTRIBUTION_DIR").unwrap());
    let mode = std::env::var("OP_R20_NATIVE_MODE").unwrap();
    let pipeline = addr_of_mut!(gSkForceRasterPipelineBlitter);
    let highp = addr_of_mut!(gForceHighPrecisionRasterPipeline);
    let flag = match mode.as_str() {
        "default" => None,
        "force-pipeline" => Some(pipeline),
        "force-highp" => Some(highp),
        _ => panic!("unknown build-control arm: {mode}"),
    };
    // SAFETY: the runner invokes only this exact ignored test with
    // --test-threads=1, in a process with no other paint work. These C++
    // bools are single-byte symbols on the pinned arm64 ABI. Values are 0/1.
    let _reset = unsafe {
        assert_eq!(read_volatile(pipeline), 0);
        assert_eq!(read_volatile(highp), 0);
        let guard = flag.map(|ptr| {
            write_volatile(ptr, 1);
            Reset(ptr)
        });
        println!(
            "R20 arm {mode}; force-pipeline={}; force-highp={}; process_arch={}",
            read_volatile(pipeline),
            read_volatile(highp),
            std::env::consts::ARCH,
        );
        guard
    };
    replay_restores(&dir, &dir.join(format!("restore-native-{mode}")));
}
