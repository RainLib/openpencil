use std::{env, fs, path::Path};

// Let Rust parse the canonical literals, including escapes and block arms.
// The same tokens still produce the original match functions on desktop.
macro_rules! english_shard {
    (match $query:ident { $($key:literal => $value:tt $(,)?)* _ => return $fallback:expr, }) => {
        pub(super) const ENTRIES: &[(&str, &str)] = &[$(($key, $value)),*];
    };
}

#[path = "../src/i18n/en.rs"]
mod en;
#[path = "../src/i18n/en_collab.rs"]
mod en_collab;
#[path = "../src/i18n/en_git.rs"]
mod en_git;
#[path = "../src/i18n/en_panel.rs"]
mod en_panel;

pub(super) fn write() {
    for source in [
        "build/english_catalog.rs",
        "src/i18n/en.rs",
        "src/i18n/en_collab.rs",
        "src/i18n/en_git.rs",
        "src/i18n/en_panel.rs",
    ] {
        println!("cargo:rerun-if-changed={source}");
    }

    let mut entries: Vec<_> = [
        en::ENTRIES,
        en_git::ENTRIES,
        en_panel::ENTRIES,
        en_collab::ENTRIES,
    ]
    .into_iter()
    .flatten()
    .copied()
    .collect();
    entries.sort_unstable_by_key(|(key, _)| *key);
    for pair in entries.windows(2) {
        assert_ne!(pair[0].0, pair[1].0, "duplicate English translation key");
    }

    // See src/i18n/en_packed.rs for the layout. Keeping the text pool separate
    // lets include_str! validate UTF-8 at compile time, not during lookup.
    let mut offsets = Vec::new();
    append_u32(&mut offsets, entries.len());
    let mut key_lengths = Vec::new();
    let mut text = Vec::new();
    for (key, value) in entries {
        append_u32(&mut offsets, text.len());
        key_lengths
            .push(u8::try_from(key.len()).expect("English translation key exceeds 255 bytes"));
        text.extend_from_slice(key.as_bytes());
        text.extend_from_slice(value.as_bytes());
    }
    append_u32(&mut offsets, text.len());
    offsets.extend_from_slice(&key_lengths);

    let out = env::var_os("OUT_DIR").expect("Cargo supplies OUT_DIR");
    let out = Path::new(&out);
    fs::write(out.join("en-US.idx"), offsets).expect("write English fallback index");
    fs::write(out.join("en-US.txt"), text).expect("write English fallback text");
}

fn append_u32(output: &mut Vec<u8>, number: usize) {
    let number = u32::try_from(number).expect("English translation table exceeds 4 GiB");
    output.extend_from_slice(&number.to_le_bytes());
}
