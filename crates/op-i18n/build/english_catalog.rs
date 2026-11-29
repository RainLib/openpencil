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

    // Index the first key of each small block. Storing separate key and
    // value pools keeps block searches from touching the localized values.
    // See src/i18n/en_packed.rs for the layout.
    let mut offsets = Vec::new();
    let mut keys = Vec::new();
    let mut values = Vec::new();
    for block in entries.chunks(16) {
        append_u32(&mut offsets, keys.len());
        append_u32(&mut offsets, values.len());
        for (key, value) in block {
            assert!(!key.is_empty() && !key.contains('\0') && !value.contains('\0'));
            keys.extend_from_slice(key.as_bytes());
            keys.push(0);
            values.extend_from_slice(value.as_bytes());
            values.push(0);
        }
    }

    let out = env::var_os("OUT_DIR").expect("Cargo supplies OUT_DIR");
    let out = Path::new(&out);
    fs::write(out.join("en-US.idx"), offsets).expect("write English fallback index");
    fs::write(out.join("en-US.keys"), keys).expect("write English fallback keys");
    fs::write(out.join("en-US.values"), values).expect("write English fallback values");
}

fn append_u32(output: &mut Vec<u8>, number: usize) {
    let number = u32::try_from(number).expect("English translation table exceeds 4 GiB");
    output.extend_from_slice(&number.to_le_bytes());
}
