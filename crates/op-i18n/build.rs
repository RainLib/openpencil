//! Build the compact English fallback used in the browser shell.

#[cfg(feature = "runtime-locale-catalog")]
#[path = "build/english_catalog.rs"]
mod english_catalog;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(feature = "runtime-locale-catalog")]
    english_catalog::write();
}
