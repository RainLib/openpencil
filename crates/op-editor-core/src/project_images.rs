//! Document-scoped image bindings. A binding is a render input, not part of
//! the canonical document or its edit history.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use base64::{engine::general_purpose::STANDARD, Engine as _};
use jian_ops_schema::image_table::SaveImageOrder;
use jian_ops_schema::node::{ImageSrc, PenNode};
use jian_ops_schema::PenDocument;
use serde_json::Value;

use crate::PenNodeExt;

pub const MAX_PROJECT_IMAGE_BYTES: usize = 8 * 1024 * 1024;
const MAX_WIRE_IMAGE_BYTES: usize = MAX_PROJECT_IMAGE_BYTES.div_ceil(3) * 4 + 64;
const MAX_PROJECT_BYTES: usize = 32 * 1024 * 1024;
const MAX_PROJECT_IMAGES: usize = 1024;

#[derive(Clone, Debug, Default)]
pub struct ProjectImages(Option<Arc<BTreeMap<String, ImageSrc>>>);

impl ProjectImages {
    pub fn get(&self, source: &str) -> Option<&ImageSrc> {
        self.0.as_ref()?.get(source)
    }

    pub fn as_map(&self) -> Option<&BTreeMap<String, ImageSrc>> {
        self.0.as_deref()
    }

    pub fn len(&self) -> usize {
        self.0.as_ref().map_or(0, |items| items.len())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    pub fn same_snapshot(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }

    /// Only used on the versioned daemon snapshot and on explicit export
    /// requests. The payload is render data, never a new filesystem hint.
    pub fn from_wire(value: Value) -> Self {
        let mut builder = ProjectImageBuilder::default();
        if let Value::Object(items) = value {
            for (source, data_url) in items {
                let Value::String(data_url) = data_url else {
                    continue;
                };
                if is_relative_source(&source) && is_image_data_url(&data_url) {
                    builder.insert(source, data_url);
                }
            }
        }
        builder.finish()
    }
}

#[derive(Default)]
pub struct ProjectImageBuilder {
    items: BTreeMap<String, ImageSrc>,
    encoded_bytes: usize,
}

impl ProjectImageBuilder {
    /// Largest next input that can fit both the per-image and total budgets.
    pub fn byte_limit(&self) -> usize {
        if self.items.len() >= MAX_PROJECT_IMAGES {
            return 0;
        }
        ((MAX_PROJECT_BYTES - self.encoded_bytes).saturating_sub(64) / 4 * 3)
            .min(MAX_PROJECT_IMAGE_BYTES)
    }

    pub fn insert_bytes(&mut self, source: String, bytes: &[u8]) {
        if bytes.len() > self.byte_limit() {
            return;
        }
        if let Some(mime) = image_mime(bytes) {
            self.insert(
                source,
                format!("data:{mime};base64,{}", STANDARD.encode(bytes)),
            );
        }
    }

    fn insert(&mut self, source: String, data_url: String) {
        let budget = self.encoded_bytes + data_url.len() + source.len();
        if self.items.len() < MAX_PROJECT_IMAGES
            && budget <= MAX_PROJECT_BYTES
            && data_url.len() <= MAX_WIRE_IMAGE_BYTES
            && !self.items.contains_key(&source)
        {
            self.items.insert(source, data_url.into());
            self.encoded_bytes = budget;
        }
    }

    pub fn finish(self) -> ProjectImages {
        ProjectImages((!self.items.is_empty()).then(|| Arc::new(self.items)))
    }
}

const IMAGE_MIMES: &[&str] = &[
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
    "image/svg+xml",
];

fn is_image_data_url(source: &str) -> bool {
    source.strip_prefix("data:").is_some_and(|source| {
        source
            .split_once(";base64,")
            .is_some_and(|(mime, data)| IMAGE_MIMES.contains(&mime) && !data.is_empty())
    })
}

fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    if op_util::encoded_svg_intrinsic_metadata(bytes).is_some() {
        return Some("image/svg+xml");
    }
    op_util::encoded_image_dimensions(bytes)?;
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF") {
        Some("image/gif")
    } else if bytes.starts_with(b"RIFF") {
        Some("image/webp")
    } else {
        None
    }
}

/// Raw path syntax only: no absolute paths, network/scheme URLs, drive
/// prefixes, or NTFS alternate data streams. Root checks happen below.
pub fn is_relative_source(source: &str) -> bool {
    !source.trim().is_empty()
        && !source.starts_with(['/', '\\'])
        && !source.contains(':')
        && !source.chars().any(char::is_control)
}

/// Resolve a (possibly URL-escaped) reference against the document's location
/// INSIDE an authorized root. Both filesystem and browser picker hosts use
/// these same rules. An upward step at the root is rejected immediately.
pub fn resolve_relative_path(document_path: &[&str], source: &str) -> Option<Vec<String>> {
    let (file_name, parent) = document_path.split_last()?;
    if !once_normal_segment(file_name) || !parent.iter().all(|part| once_normal_segment(part)) {
        return None;
    }
    if !is_relative_source(source) {
        return None;
    }
    let mut target: Vec<String> = parent.iter().map(|part| (*part).to_owned()).collect();
    for part in source.split(['/', '\\']) {
        let part = percent_decode_segment(part)?;
        match part.as_ref() {
            "" | "." => {}
            ".." => {
                target.pop()?;
            }
            normal if once_normal_segment(normal) => target.push(normal.to_owned()),
            _ => return None,
        }
    }
    (!target.is_empty()).then_some(target)
}

fn once_normal_segment(part: &str) -> bool {
    is_relative_source(part) && !part.contains(['/', '\\']) && !part.ends_with(['.', ' '])
}

fn percent_decode_segment(part: &str) -> Option<std::borrow::Cow<'_, str>> {
    if !part.as_bytes().contains(&b'%') {
        return Some(part.into());
    }
    let mut bytes = part.as_bytes().iter().copied().peekable();
    let mut decoded = Vec::with_capacity(part.len());
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let mut preview = bytes.clone();
            if let (Some(high), Some(low)) = (
                preview
                    .next()
                    .and_then(|byte| char::from(byte).to_digit(16)),
                preview
                    .next()
                    .and_then(|byte| char::from(byte).to_digit(16)),
            ) {
                decoded.push((high * 16 + low) as u8);
                bytes = preview;
                continue;
            }
        }
        decoded.push(byte);
    }
    String::from_utf8(decoded).ok().map(Into::into)
}

/// Find authored image references on all pages (not just the visible page).
/// Use the schema's typed traversal for ordinary sources, and add the partial
/// JSON overrides that it deliberately cannot treat as typed save sources.
pub fn relative_image_sources(document: &PenDocument) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut add = |source: &str| {
        if is_relative_source(source) {
            out.insert(source.to_owned());
        }
    };
    document.visit_save_image_sources(&mut |source| add(source.as_str()));
    let mut nodes: Vec<&PenNode> = document.children.iter().collect();
    for page in document.pages.as_deref().into_iter().flatten() {
        nodes.extend(&page.children);
    }
    while let Some(node) = nodes.pop() {
        if let Some(children) = node.children() {
            nodes.extend(children);
        }
        if let PenNode::Ref(reference) = node {
            if let Some(overrides) = &reference.descendants {
                visit_overrides(overrides.values(), &mut add);
            }
        }
    }
    out
}

fn visit_overrides<'a>(overrides: impl Iterator<Item = &'a Value>, add: &mut impl FnMut(&str)) {
    let mut pending: Vec<&Value> = overrides.collect();
    while let Some(value) = pending.pop() {
        let Some(object) = value.as_object() else {
            continue;
        };
        if object
            .get("type")
            .and_then(Value::as_str)
            .is_none_or(|ty| ty == "image")
        {
            if let Some(source) = object.get("src").and_then(Value::as_str) {
                add(source);
            }
        }
        visit_style(value, add);
        if let Some(states) = object.get("states").and_then(Value::as_object) {
            for style in states.values() {
                visit_style(style, add);
            }
        }
        if let Some(children) = object.get("children").and_then(Value::as_array) {
            pending.extend(children);
        }
    }
}

fn visit_style(style: &Value, add: &mut impl FnMut(&str)) {
    for fill in [
        style.get("fill"),
        style.get("stroke").and_then(|stroke| stroke.get("fill")),
    ]
    .into_iter()
    .flatten()
    {
        for paint in fill
            .as_array()
            .map_or(std::slice::from_ref(fill), Vec::as_slice)
        {
            if paint.get("type").and_then(Value::as_str) == Some("image") {
                if let Some(source) = paint.get("url").and_then(Value::as_str) {
                    add(source);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_can_walk_up_within_the_grant_but_cannot_exit_it() {
        let doc = ["board", "project.pen"];
        assert_eq!(
            resolve_relative_path(&doc, "../shared/caf%C3%A9.png").unwrap(),
            ["shared", "café.png"]
        );
        assert_eq!(
            resolve_relative_path(&doc, "assets\\画面.png").unwrap(),
            ["board", "assets", "画面.png"]
        );
        for blocked in [
            "../../secret.png",
            "%2e%2e/%2e%2e/secret.png",
            "../%2fsecret.png",
            ".. /../secret.png",
            "/secret.png",
            "C:\\secret.png",
            "//server/share.png",
            "file:///secret.png",
            "https://example.org/a.png",
            "img.png:stream",
            "assets/%00secret.png",
        ] {
            assert!(resolve_relative_path(&doc, blocked).is_none(), "{blocked}");
        }
    }
}
