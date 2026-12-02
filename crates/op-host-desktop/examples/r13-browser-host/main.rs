//! Disposable macOS WebKit slot experiment, not part of openpencil-desktop.

#[cfg(target_os = "macos")]
mod macos;

#[cfg(target_os = "macos")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    macos::run()
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("The R13 window probe needs macOS. Browser slots remain static on this host.");
}
