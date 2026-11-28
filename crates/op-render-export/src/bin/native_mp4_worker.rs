//! Only the reproducible pinned-object build can answer the local protocol.

#[cfg(all(target_os = "macos", target_arch = "aarch64", op_mp4_pinned_objects))]
fn run() -> Result<(), Box<dyn std::error::Error>> {
    use op_render_export::native_mp4_worker::{run_snapshot, RESPONSE};
    use std::io::{self, Write};

    extern "C" {
        fn op_mp4_portable_row_m148() -> u32;
        fn op_mp4_scalar_pipeline_m148() -> u32;
    }
    // SAFETY: Both no-argument marker functions are defined in the pinned
    // object files by the companion-only build, never in the stock archive.
    if unsafe { (op_mp4_portable_row_m148(), op_mp4_scalar_pipeline_m148()) } != (148, 148) {
        return Err("unexpected MP4 worker link provenance".into());
    }
    if std::env::args_os().len() != 1 {
        return Err("the MP4 worker accepts only a stdin snapshot".into());
    }
    let mut output = io::stdout().lock();
    output.write_all(RESPONSE)?;
    output.flush()?;
    op_host_native::bundled_design_fonts::register();
    op_editor_ui::set_brand_catalog(include_str!(
        "../../../op-editor-ui/assets/iconify-catalog-brands.json"
    ));
    let bytes = run_snapshot(io::stdin().lock())?;
    output.write_all(&bytes)?;
    output.flush()?;
    Ok(())
}

#[cfg(not(all(target_os = "macos", target_arch = "aarch64", op_mp4_pinned_objects)))]
fn run() -> Result<(), Box<dyn std::error::Error>> {
    Err("unavailable MP4 worker: use the pinned Apple Silicon build recipe".into())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("openpencil-mp4-worker: {error}");
        std::process::exit(1);
    }
}
