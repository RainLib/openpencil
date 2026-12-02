//! The deterministic shell asset contains the original files, in the same
//! sorted path order as `include_dir`. Transport lives above this crate.

use std::sync::OnceLock;

use super::parse_style_guide_file;
use crate::style_guide::ParsedStyleGuide;

type Archive = (u32, usize, Vec<(String, String)>);

fn decode(bytes: &[u8]) -> Option<Vec<ParsedStyleGuide>> {
    let (version, count, entries): Archive = serde_json::from_slice(bytes).ok()?;
    if version != 1 || count == 0 || count != entries.len() {
        return None;
    }
    let mut previous = String::new();
    let mut guides = Vec::with_capacity(entries.len());
    for (filename, markdown) in entries {
        let id = filename.strip_suffix(".md")?;
        if filename <= previous
            || id.is_empty()
            || !id
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        {
            return None;
        }
        let guide = parse_style_guide_file(&markdown)?;
        if guide.name != id {
            return None;
        }
        guides.push(guide);
        previous = filename;
    }
    Some(guides)
}

pub(super) fn install(registry: &OnceLock<Vec<ParsedStyleGuide>>, bytes: &[u8]) -> bool {
    if registry.get().is_some() {
        return true;
    }
    let Some(guides) = decode(bytes) else {
        return false;
    };
    let _ = registry.set(guides);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_archive_preserves_embedded_order_metadata_and_exact_markdown() {
        let source = crate::style_guides_dir().expect("native uses its embedded guides");
        let entries: Vec<_> = source
            .files()
            .filter(|f| f.path().extension().is_some_and(|e| e == "md"))
            .map(|f| {
                (
                    f.path().file_name().unwrap().to_str().unwrap(),
                    f.contents_utf8().unwrap(),
                )
            })
            .collect();
        let bytes = serde_json::to_vec(&(1, entries.len(), entries)).unwrap();
        let installed = OnceLock::new();
        assert!(install(&installed, &bytes));
        let parsed = installed.get().unwrap();
        for (actual, native) in parsed.iter().zip(super::super::style_guide_registry()) {
            assert_eq!(actual.name, native.name);
            assert_eq!(actual.tags, native.tags);
            assert_eq!(actual.platform, native.platform);
            assert_eq!(actual.content.as_bytes(), native.content.as_bytes());
        }
        assert_eq!(parsed.len(), super::super::style_guide_registry().len());
        assert!(parsed.len() >= 63);
    }

    #[test]
    fn style_archive_failed_and_partial_installs_leave_a_recoverable_slot() {
        let cache = OnceLock::new();
        let a = ["a.md", "---\nname: a\ntags: [minimal]\n---\n正文\r\n"];
        let b = ["b.md", "---\nname: b\n---\nbody"];
        let try_install =
            |value: serde_json::Value| install(&cache, &serde_json::to_vec(&value).unwrap());
        use serde_json::json;
        assert!(!install(&cache, b"<html>missing asset</html>"));
        for bad in [
            json!([2, 1, [a]]),
            json!([1, 0, []]),
            json!([1, 2, [a]]),
            json!([1, 2, [b, a]]),
            json!([1, 2, [a, a]]),
            json!([1, 1, [["b.md", a[1]]]]),
        ] {
            assert!(!try_install(bad));
            assert!(cache.get().is_none());
        }
        assert!(try_install(json!([1, 2, [a, b]])));
        assert_eq!(cache.get().unwrap()[0].content, a[1]);
        assert!(try_install(json!([1, 1, [b]])));
        assert_eq!(
            cache.get().unwrap().len(),
            2,
            "never replace a catalogue that already landed"
        );
    }
}
