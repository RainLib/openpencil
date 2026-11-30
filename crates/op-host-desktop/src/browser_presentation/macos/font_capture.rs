//! Return-only font capture in the WKWebView's private content world, then
//! validation and binding to the desktop profile's existing font registry.

use std::collections::HashMap;

use base64::Engine as _;
use jian_core::layout::measure::FontStyleKind;
use jian_ops_schema::node::{PenNode, TextContent};
use objc2::ClassType;
use objc2_foundation::{NSHTTPURLResponse, NSObjectProtocol, NSString, NSURLResponse};
use op_editor_core::PenNodeExt;
use serde::Deserialize;

use crate::fonts::{FontStore, MAX_FONT_BYTES};

const MAX_FACE_BYTES: usize = 4 * 1024 * 1024;
const MAX_TOTAL_BYTES: usize = 12 * 1024 * 1024;
const MAX_ASSETS: usize = 16;
const MAX_BINDINGS: usize = 1024;
pub(super) const MAX_MANIFEST_BYTES: usize = 24 * 1024 * 1024;

/// WebKit permits private-world scripts to bypass main-world CSP. Do not
/// use that to extend the page's script network authority. We do not try
/// to implement CSP source matching, and skip re-reads when the main
/// response has any enforced connect-src (or its default-src fallback).
pub(super) fn response_allows_refetch(response: &NSURLResponse) -> bool {
    if !response.isKindOfClass(NSHTTPURLResponse::class()) {
        return false;
    }
    // SAFETY: the class test is on the live navigation response, and the
    // sidebar has established valueForHTTPHeaderField availability.
    let http = unsafe { &*std::ptr::from_ref(response).cast::<NSHTTPURLResponse>() };
    let csp =
        unsafe { http.valueForHTTPHeaderField(&NSString::from_str("Content-Security-Policy")) };
    !csp.is_some_and(|value| restricts_connect(&value.to_string()))
}

fn restricts_connect(policy: &str) -> bool {
    policy.split([';', ',']).any(|directive| {
        directive
            .split_ascii_whitespace()
            .next()
            .is_some_and(|name| {
                name.eq_ignore_ascii_case("connect-src") || name.eq_ignore_ascii_case("default-src")
            })
    })
}

pub(super) fn script(
    snapshot_script: &str,
    max_snapshot_bytes: usize,
    allow_refetch: bool,
) -> String {
    // Compute layout before the brief wait so fonts for currently rendered
    // text can settle. Never call FontFace.load() or start on hidden styles.
    format!(
        r#"{}
            void document.body?.offsetWidth;
            if (document.fonts?.status === "loading") {{
                let timer;
                await Promise.race([document.fonts.ready, new Promise(resolve => {{
                    timer = setTimeout(resolve, 500);
                }})]);
                clearTimeout(timer);
            }}
            const snapshot = {snapshot_script};
            if (typeof snapshot !== "string") return null;
            if (snapshot.length > {max_snapshot_bytes}) return "too large";
            try {{ return await captureFonts(snapshot, {allow_refetch}); }}
            catch (_) {{ return '{{"incomplete":true}}\n' + snapshot; }}"#,
        include_str!("font_capture.js")
    )
}

#[derive(Deserialize)]
struct Binding {
    asset: usize,
    /// Original computed CSS stack, kept even when no bytes can be imported.
    stack: String,
    family: String,
    weight: u16,
    italic: bool,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Manifest {
    assets: Vec<String>,
    bindings: HashMap<String, Binding>,
    incomplete: bool,
}

struct Asset {
    bytes: Option<Vec<u8>>,
    extension: &'static str,
    meta: Option<jian_skia::ImportedFontMeta>,
    installed: bool,
}

impl Asset {
    fn use_face(&mut self, store: Option<&FontStore>, binding: &Binding) -> Option<&str> {
        // Parse via exactly the same native loader that later resolves the
        // face. In particular don't claim a CSS-only weight/style mismatch
        // as a successfully reproduced face.
        if self.meta.is_none() {
            self.meta = jian_skia::parse_imported_font_meta(self.bytes.as_deref()?);
            if self.meta.is_none() {
                self.bytes = None;
            }
        }
        let meta = self.meta.as_ref()?;
        if meta.weight != binding.weight || (meta.style == FontStyleKind::Italic) != binding.italic
        {
            return None;
        }
        if let Some(bytes) = self.bytes.take() {
            self.installed = store
                .is_some_and(|store| store.import_browser(bytes, self.extension, meta).is_ok());
        }
        self.installed.then_some(meta.family.as_str())
    }
}

#[derive(Default)]
pub(in crate::browser_presentation) struct CaptureFonts {
    assets: Vec<Option<Asset>>,
    bindings: HashMap<String, Binding>,
    incomplete: bool,
}

pub(in crate::browser_presentation) struct FontOutcome {
    pub(in crate::browser_presentation) installed: usize,
    pub(in crate::browser_presentation) incomplete: bool,
}

impl CaptureFonts {
    pub(in crate::browser_presentation) fn decode(json: &str) -> Self {
        if json.is_empty() {
            return Self::default();
        }
        let Ok(manifest) = serde_json::from_str::<Manifest>(json) else {
            return Self {
                incomplete: true,
                ..Self::default()
            };
        };
        let mut total = 0;
        let assets = manifest
            .assets
            .into_iter()
            .take(MAX_ASSETS)
            .map(|encoded| {
                if encoded.len() > MAX_FACE_BYTES.div_ceil(3) * 4 {
                    return None;
                }
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(encoded)
                    .ok()?;
                if bytes.len() > MAX_FACE_BYTES || total + bytes.len() > MAX_TOTAL_BYTES {
                    return None;
                }
                total += bytes.len();
                Some(Asset {
                    extension: font_extension(&bytes)?,
                    bytes: Some(bytes),
                    meta: None,
                    installed: false,
                })
            })
            .collect();
        let too_many = manifest.bindings.len() > MAX_BINDINGS;
        Self {
            assets,
            bindings: manifest.bindings,
            incomplete: manifest.incomplete || too_many,
        }
    }

    pub(in crate::browser_presentation) fn needs_store(&self) -> bool {
        self.assets.iter().any(Option::is_some)
    }

    /// Finish only after the editor has confirmed the originating page is
    /// still writable. Only bindings surviving snapshot conversion are
    /// installed. Temporary IDs must never reach the document or its history.
    pub(in crate::browser_presentation) fn install(
        mut self,
        root: &mut PenNode,
        store: Option<&FontStore>,
    ) -> FontOutcome {
        let mut nodes = vec![root];
        while let Some(node) = nodes.pop() {
            if let PenNode::Text(text) = node {
                self.bind(&mut text.font_family, store);
                if let TextContent::Styled(segments) = &mut text.content {
                    for segment in segments {
                        self.bind(&mut segment.font_family, store);
                    }
                }
            }
            if let Some(children) = node.children_mut() {
                nodes.extend(children);
            }
        }
        FontOutcome {
            installed: self.assets.iter().flatten().filter(|f| f.installed).count(),
            incomplete: self.incomplete,
        }
    }

    fn bind(&mut self, family: &mut Option<String>, store: Option<&FontStore>) {
        let Some(binding) = family.as_ref().and_then(|id| self.bindings.get(id)) else {
            return;
        };
        let canonical = self
            .assets
            .get_mut(binding.asset)
            .and_then(Option::as_mut)
            .and_then(|asset| asset.use_face(store, binding));
        *family = Some(match canonical {
            Some(canonical) if !canonical.eq_ignore_ascii_case(&binding.family) => {
                // Skia indexes by the embedded name. Give it that name first
                // but preserve the authored CSS alias and subsequent fallbacks.
                format!("{}, {}", family_token(canonical), binding.stack)
            }
            Some(_) => binding.stack.clone(),
            None => {
                self.incomplete = true;
                binding.stack.clone()
            }
        });
    }
}

fn family_token(name: &str) -> String {
    if name.contains([',', '"', '\\', '\'']) || name.starts_with('$') {
        format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        name.to_owned()
    }
}

fn read_u16(bytes: &[u8], offset: usize) -> Option<usize> {
    Some(u16::from_be_bytes(bytes.get(offset..offset + 2)?.try_into().ok()?).into())
}

fn read_u32(bytes: &[u8], offset: usize) -> Option<usize> {
    Some(u32::from_be_bytes(bytes.get(offset..offset + 4)?.try_into().ok()?) as usize)
}

fn font_extension(bytes: &[u8]) -> Option<&'static str> {
    match bytes.get(..4)? {
        b"\0\x01\0\0" if bounded_sfnt(bytes) => Some("ttf"),
        b"OTTO" if bounded_sfnt(bytes) => Some("otf"),
        // CoreGraphics on supported systems can parse compressed webfonts
        // directly. Skia still validates the face before either is cached.
        b"wOFF" if bounded_woff(bytes) => Some("woff"),
        b"wOF2" if bounded_woff2(bytes) => Some("woff2"),
        _ => None,
    }
}

fn bounded_sfnt(bytes: &[u8]) -> bool {
    let Some(count) = read_u16(bytes, 4).filter(|count| (1..=256).contains(count)) else {
        return false;
    };
    bytes.get(12..12 + count * 16).is_some_and(|directory| {
        directory.chunks_exact(16).all(|entry| {
            read_u32(entry, 8)
                .zip(read_u32(entry, 12))
                .and_then(|(offset, length)| offset.checked_add(length))
                .is_some_and(|end| end <= bytes.len())
        })
    })
}

fn bounded_woff(bytes: &[u8]) -> bool {
    fn checked(bytes: &[u8]) -> Option<()> {
        let count = read_u16(bytes, 12)?;
        let expanded = read_u32(bytes, 16)?;
        let directory_end = 44 + count * 20;
        if !(1..=256).contains(&count)
            || read_u32(bytes, 8)? != bytes.len()
            || read_u16(bytes, 14)? != 0
            || expanded > MAX_FONT_BYTES
            || read_u32(bytes, 32)? > MAX_FONT_BYTES
            || !matches!(bytes.get(4..8)?, b"\0\x01\0\0" | b"OTTO")
        {
            return None;
        }
        let mut calc = 12 + count * 16;
        for entry in bytes.get(44..directory_end)?.chunks_exact(20) {
            let offset = read_u32(entry, 4)?;
            let packed = read_u32(entry, 8)?;
            let unpacked = read_u32(entry, 12)?;
            if offset < directory_end
                || offset % 4 != 0
                || packed > unpacked
                || offset.checked_add(packed)? > bytes.len()
            {
                return None;
            }
            calc = calc.checked_add(unpacked.checked_add(3)? & !3)?;
            if calc > expanded {
                return None;
            }
        }
        (calc == expanded).then_some(())
    }
    checked(bytes).is_some()
}

fn bounded_woff2(bytes: &[u8]) -> bool {
    fn base128(tail: &mut &[u8]) -> Option<usize> {
        if tail.first() == Some(&0x80) {
            return None;
        }
        let mut value = 0_u32;
        for _ in 0..5 {
            let (&byte, remaining) = tail.split_first()?;
            *tail = remaining;
            value = value.checked_mul(128)?.checked_add(u32::from(byte & 127))?;
            if byte < 128 {
                return Some(value as usize);
            }
        }
        None
    }

    fn checked(bytes: &[u8]) -> Option<()> {
        let count = read_u16(bytes, 12)?;
        let packed = read_u32(bytes, 20)?;
        if !(1..=256).contains(&count)
            || read_u32(bytes, 8)? != bytes.len()
            || read_u16(bytes, 14)? != 0
            || read_u32(bytes, 16)? > MAX_FONT_BYTES
            || read_u32(bytes, 36)? > MAX_FONT_BYTES
            || !matches!(bytes.get(4..8)?, b"\0\x01\0\0" | b"OTTO")
        {
            return None;
        }
        let mut tail = bytes.get(48..)?;
        let mut sfnt_size = 12 + 16 * count;
        let mut brotli_size = 0_usize;
        for _ in 0..count {
            let (&flags, remaining) = tail.split_first()?;
            tail = remaining;
            let (tag, version) = (flags & 63, flags >> 6);
            let explicit = if tag == 63 {
                let (tag, remaining) = tail.split_at_checked(4)?;
                tail = remaining;
                tag
            } else {
                &[]
            };
            let original = base128(&mut tail)?;
            let glyf_or_loca = matches!(tag, 10 | 11) || matches!(explicit, b"glyf" | b"loca");
            let hmtx = tag == 3 || explicit == b"hmtx";
            let stream_length = match (glyf_or_loca, version) {
                (true, 0) => base128(&mut tail)?,
                (true, 3) | (false, 0) => original,
                (false, 1) if hmtx => base128(&mut tail)?,
                _ => return None,
            };
            sfnt_size = sfnt_size.checked_add(original.checked_add(3)? & !3)?;
            brotli_size = brotli_size.checked_add(stream_length)?;
            if sfnt_size > MAX_FONT_BYTES || brotli_size > MAX_FONT_BYTES {
                return None;
            }
        }
        (packed > 0 && packed <= tail.len()).then_some(())
    }
    checked(bytes).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_font_capture_checks_enforced_connect_directives() {
        assert!(restricts_connect("style-src 'self'; CONNECT-SRC 'none'"));
        assert!(restricts_connect("script-src 'none', default-src 'self'"));
        assert!(restricts_connect("connect-src"));
        assert!(!restricts_connect("script-src 'none'; font-src 'self'"));
        assert!(!restricts_connect("script-src https://default-src.test"));
    }

    #[test]
    fn browser_font_capture_rejects_mislabeled_or_unbounded_formats() {
        assert_eq!(font_extension(b"not a font"), None);
        assert_eq!(font_extension(b"ttcf"), None);
        assert_eq!(font_extension(b"OTTO"), None);
        let woff2 = include_bytes!("../../../../../docs/testing/r279-browser-fonts/packed.woff2");
        assert_eq!(font_extension(woff2), Some("woff2"));
        let mut oversized = woff2.to_vec();
        oversized[16..20].copy_from_slice(&u32::MAX.to_be_bytes());
        assert_eq!(font_extension(&oversized), None);
        assert_eq!(font_extension(&woff2[..48]), None,);
        let mut woff = [0; 64];
        woff[..8].copy_from_slice(b"wOFF\0\x01\0\0");
        woff[8..12].copy_from_slice(&64_u32.to_be_bytes());
        woff[12..14].copy_from_slice(&1_u16.to_be_bytes());
        woff[16..20].copy_from_slice(&u32::MAX.to_be_bytes());
        assert_eq!(font_extension(&woff), None);
    }
}
