//! Optional real-time recording of the native replay. Each entry carries its
//! wall-clock presentation time and the cursor identity read from that same frame.

use super::{NativeBackend, NativeFrameBackend, WidgetHostNative, H, W};
use serde_json::{json, Value};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

pub(super) struct MotionFrames {
    folder: PathBuf,
    backend: NativeBackend,
    surface: skia_safe::Surface,
    entries: Vec<Value>,
    last: Option<(&'static str, u128)>,
}

impl MotionFrames {
    pub(super) fn requested(out: &Path) -> Option<Self> {
        std::env::var_os("OPENPENCIL_NOTE_MOTION")?;
        let folder = out.join("frames");
        fs::create_dir_all(&folder).unwrap();
        Some(Self {
            folder,
            backend: NativeBackend::with_dpi(1.),
            surface: skia_safe::surfaces::raster_n32_premul((W as i32, H as i32)).unwrap(),
            entries: Vec::new(),
            last: None,
        })
    }

    pub(super) fn capture(
        &mut self,
        part: &'static str,
        start: Instant,
        host: &mut WidgetHostNative,
    ) {
        let ms = start.elapsed().as_millis();
        if self
            .last
            .is_some_and(|(previous, time)| previous == part && ms.saturating_sub(time) < 32)
        {
            return;
        }
        self.last = Some((part, ms));
        host.set_now_ms(505 + ms as u64);
        let cursor = host.editor_state().canvas_write_activity().and_then(|a| a.cursor(host.now_ms())).map(|c| json!({"mode":format!("{:?}",c.mode),"layer":c.target,"agent":c.name,"travel":c.travel(host.now_ms()),"opacity":c.opacity(host.now_ms())}));
        host.paint(
            &mut NativeFrameBackend::new(&mut self.backend, self.surface.canvas()),
            W,
            H,
        );
        let file = format!("frame-{:05}.jpg", self.entries.len());
        let image = self
            .surface
            .image_snapshot()
            .encode(None, skia_safe::EncodedImageFormat::JPEG, 93)
            .unwrap();
        fs::write(self.folder.join(&file), image.as_bytes()).unwrap();
        self.entries
            .push(json!({"phase":part,"atMs":ms,"file":file,"cursor":cursor}));
    }

    pub(super) fn save(self) {
        fs::write(
            self.folder.join("times.json"),
            serde_json::to_vec_pretty(&self.entries).unwrap(),
        )
        .unwrap();
    }
}
