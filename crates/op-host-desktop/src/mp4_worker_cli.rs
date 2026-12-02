//! Opt-in local File-equivalent MP4 export. The normal File menu, daemon and
//! editor never enter this path, and this command never falls back to them.

use std::ffi::OsStr;

pub(crate) fn run_if_requested() -> bool {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(OsStr::new("--export-isolated-mp4")) {
        return false;
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    let result = supported::run(args);
    #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
    let result = Err::<(), &str>("isolated MP4 export is only available on Apple Silicon macOS");
    if let Err(error) = result {
        eprintln!("openpencil-desktop: {error}");
        std::process::exit(1);
    }
    true
}

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
mod supported {
    use std::ffi::{OsStr, OsString};
    use std::fs::File;
    use std::io::{Read, Write};
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    use op_editor_core::motion_export::{MotionExportFormat, MotionExportRequest};
    use op_editor_core::{walkers::find_node, Locale, NodeId};
    use op_host_services::doc_io::{self, project_images::load_project_images};
    use op_host_services::export::native_mp4_worker::{freeze, RESPONSE};

    const USAGE: &str = "usage: openpencil-desktop --export-isolated-mp4 \
        <absolute-worker> <document.op> <plan.json> <output.mp4> \
        [--page <zero-based-index>] [--project-root <folder>]";
    const MAX_PLAN_BYTES: u64 = 64 * 1024;
    // Allow an uncached executable to start. This is not a render deadline.
    const WORKER_STARTUP_TIMEOUT: Duration = Duration::from_secs(20);

    pub(super) fn run(
        mut args: impl Iterator<Item = OsString>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let started = Instant::now();
        let worker = PathBuf::from(args.next().ok_or(USAGE)?);
        let document = PathBuf::from(args.next().ok_or(USAGE)?);
        let plan_path = PathBuf::from(args.next().ok_or(USAGE)?);
        let target = PathBuf::from(args.next().ok_or(USAGE)?);
        if !worker.is_absolute()
            || worker.file_name() != Some(OsStr::new("openpencil-mp4-worker"))
            || !doc_io::is_supported_document(&document)
            || target.extension().and_then(OsStr::to_str) != Some("mp4")
        {
            return Err(USAGE.into());
        }
        let mut page = None;
        let mut project_root = None;
        while let Some(flag) = args.next() {
            let value = args.next().ok_or(USAGE)?;
            match flag.to_str() {
                Some("--page") if page.is_none() => {
                    page = Some(value.to_str().ok_or(USAGE)?.parse()?)
                }
                Some("--project-root") if project_root.is_none() => {
                    project_root = Some(PathBuf::from(value))
                }
                _ => return Err(USAGE.into()),
            }
        }
        let mut plan_bytes = Vec::new();
        File::open(plan_path)?
            .take(MAX_PLAN_BYTES + 1)
            .read_to_end(&mut plan_bytes)?;
        if plan_bytes.len() as u64 > MAX_PLAN_BYTES {
            return Err("the MP4 plan exceeds 64 KiB".into());
        }
        let plan: MotionExportRequest = serde_json::from_slice(&plan_bytes)?;
        if plan.format != MotionExportFormat::Mp4 {
            return Err("the isolated command accepts only an MP4 export plan".into());
        }
        let mut state = doc_io::load_editor_state_without_thumbnails(&document, Locale::EnUs)?;
        if page.is_some_and(|index| !state.set_active_page(index)) {
            return Err("requested MP4 page is out of bounds".into());
        }
        let id = NodeId::new_opt(plan.root_id.clone()).ok_or("invalid MP4 selection")?;
        if find_node(state.active_children(), &id).is_none() {
            return Err("MP4 selection is not on the active page".into());
        }
        state.set_single_selection(id);

        // Load only fresh grants using the native project resolver. The
        // selected file grants its own folder; a broader in-project root
        // can come only from the explicit operator argument above.
        let loaded = load_project_images(&state.doc, &document, project_root.as_deref())?;
        let snapshot = freeze(&state, plan, &loaded.images)?;
        let launched = Instant::now();
        let mut child = Command::new(&worker)
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| format!("could not start the isolated MP4 worker: {error}"))?;
        wait_until_ready(&mut child)?;
        let startup = launched.elapsed();
        let result = child
            .stdin
            .take()
            .ok_or("MP4 worker stdin unavailable")?
            .write_all(&snapshot);
        let output = child.wait_with_output()?;
        if !output.status.success() {
            let detail = String::from_utf8_lossy(&output.stderr);
            return Err(format!(
                "isolated MP4 worker failed ({}): {}",
                output.status,
                detail.trim()
            )
            .into());
        }
        result?;
        let mp4 = output.stdout;
        if mp4.get(4..8) != Some(b"ftyp") {
            return Err("unexpected MP4 worker file header".into());
        }
        let worker_time = launched.elapsed();
        persist(&target, &mp4)?;
        eprintln!(
            "isolated MP4: {} bytes from {} snapshot bytes, startup {:.2} ms, worker {:.2} ms, total {:.2} ms",
            mp4.len(),
            snapshot.len(),
            startup.as_secs_f64() * 1000.0,
            worker_time.as_secs_f64() * 1000.0,
            started.elapsed().as_secs_f64() * 1000.0,
        );
        Ok(())
    }

    fn wait_until_ready(child: &mut Child) -> Result<(), Box<dyn std::error::Error>> {
        let mut stdout = child.stdout.take().ok_or("MP4 worker stdout unavailable")?;
        let (send, recv) = std::sync::mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let mut protocol = [0; RESPONSE.len()];
            let matches =
                stdout.read_exact(&mut protocol).is_ok() && protocol.as_slice() == RESPONSE;
            let _ = send.send((stdout, matches));
        });
        if let Ok((stdout, true)) = recv.recv_timeout(WORKER_STARTUP_TIMEOUT) {
            child.stdout = Some(stdout);
            return Ok(());
        }
        let _ = child.kill();
        let _ = child.wait();
        Err("could not verify the pinned MP4 worker protocol before sending the snapshot".into())
    }

    fn persist(target: &Path, bytes: &[u8]) -> std::io::Result<()> {
        let parent = target
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        temp.write_all(bytes)?;
        temp.as_file().sync_all()?;
        temp.persist(target).map_err(|failure| failure.error)?;
        Ok(())
    }
}
