//! Return-only font capture in the WKWebView's private content world, then
//! validation and binding to the active document's in-memory assets.

use std::{borrow::Cow, collections::HashMap};

use base64::Engine as _;
use jian_ops_schema::node::{PenNode, TextContent};
use objc2::ClassType;
use objc2_foundation::{NSHTTPURLResponse, NSObjectProtocol, NSString, NSURLResponse};
use op_editor_core::PenNodeExt;
use serde::Deserialize;

use op_editor_core::browser_fonts::{
    BrowserFonts, ALIAS_PREFIX, MAX_FACES, MAX_FACE_BYTES, MAX_TOTAL_BYTES,
};
use op_host_services::doc_io::browser_fonts::{validate_face, ValidatedFace};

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
    whole_document: bool,
) -> String {
    // Compute layout before the brief wait so fonts for currently rendered
    // text can settle. Never call FontFace.load() or start on hidden styles.
    format!(
        r#"{}
            let sweep = {{}};
            let browserSvgSprites = null;
            async function prepareBrowserSnapshot(root, sample, observeReveals) {{
                if ({whole_document}) {{
                    try {{ sweep = await warmWholeBrowserPage(sample, observeReveals); }}
                    catch (_) {{ sweep = {{incomplete:true}}; }}
                    if (sweep.abandoned) return false;
                }}
                void document.body?.offsetWidth;
                if (document.fonts?.status === "loading") {{
                    let timer;
                    await Promise.race([document.fonts.ready, new Promise(resolve => {{
                        timer = setTimeout(resolve, 500);
                    }})]);
                    clearTimeout(timer);
                }}
                try {{
                    browserSvgSprites = await collectBrowserSvgSprites(root || document.body, {allow_refetch});
                }} catch (_) {{ /* Unresolved instances keep their browser crop. */ }}
                return true;
            }}
            let snapshot = await {snapshot_script};
            if (typeof snapshot !== "string") return null;
            if (snapshot.length > {max_snapshot_bytes}) return "too large";
            snapshot = boundSweptImport(snapshot, sweep);
            try {{ snapshot = await promoteLinkedSvg(snapshot, {allow_refetch}, {max_snapshot_bytes}); }}
            catch (_) {{ /* Keep the ordinary image data when promotion fails. */ }}
            if (snapshot === "too large") return snapshot;
            snapshot = await resolveBrowserMedia(snapshot, {allow_refetch}, {max_snapshot_bytes});
            try {{ return await captureFonts(snapshot, {allow_refetch}); }}
            catch (_) {{ return '{{"incomplete":true}}\n' + snapshot; }}"#,
        concat!(
            include_str!("capture_page_sweep.js"),
            include_str!("sweep_mount_observer.js"),
            include_str!("font_capture.js"),
            include_str!("svg_source_read.js"),
            include_str!("svg_sprite_capture.js"),
            include_str!("svg_asset_capture.js"),
            include_str!("capture_media_resolve.js")
        )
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
    #[serde(default)]
    variable: bool,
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
    face: Option<ValidatedFace>,
    staged: bool,
}

impl Asset {
    fn use_face(&mut self, assets: &mut BrowserFonts, binding: &Binding) -> Option<&ValidatedFace> {
        if self.face.is_none() {
            self.face = validate_face(self.bytes.as_deref()?);
            if self.face.is_none() {
                self.bytes = None;
            }
        }
        let face = self.face.as_ref()?;
        if face.italic != binding.italic {
            return None;
        }
        if binding.variable {
            let [lo, hi] = face.variable_weight?;
            if !(lo..=hi).contains(&binding.weight) {
                return None;
            }
        } else if face.weight != binding.weight {
            return None;
        }
        if let Some(bytes) = self.bytes.take() {
            self.staged = assets.insert_validated(face.id.clone(), bytes, face.variable_weight);
        }
        (self.staged
            && (face.variable_weight.is_none()
                || assets.track_variable_weight(&face.id, binding.weight)))
        .then_some(face)
    }
}

#[derive(Default)]
pub(in crate::browser_presentation) struct CaptureFonts {
    assets: Vec<Option<Asset>>,
    bindings: HashMap<String, Binding>,
    incomplete: bool,
}

pub(in crate::browser_presentation) struct FontOutcome {
    pub(in crate::browser_presentation) staged: usize,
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
            .take(MAX_FACES)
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
                    bytes: Some(bytes),
                    face: None,
                    staged: false,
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

    /// Finish only after the editor has confirmed the originating page is
    /// still writable. Only bindings surviving snapshot conversion are
    /// staged. Temporary WebKit marker IDs must never reach document history.
    pub(in crate::browser_presentation) fn stage(
        mut self,
        root: &mut PenNode,
        assets: &mut BrowserFonts,
    ) -> FontOutcome {
        let mut nodes = vec![root];
        while let Some(node) = nodes.pop() {
            if let PenNode::Text(text) = node {
                self.bind(&mut text.font_family, assets);
                if let TextContent::Styled(segments) = &mut text.content {
                    for segment in segments {
                        self.bind(&mut segment.font_family, assets);
                    }
                }
            }
            if let Some(children) = node.children_mut() {
                nodes.extend(children);
            }
        }
        FontOutcome {
            staged: self.assets.iter().flatten().filter(|f| f.staged).count(),
            incomplete: self.incomplete,
        }
    }

    fn bind(&mut self, family: &mut Option<String>, assets: &mut BrowserFonts) {
        let Some(binding) = family.as_ref().and_then(|id| self.bindings.get(id)) else {
            if let Some(stack) = family {
                if let Cow::Owned(clean) = fallback_stack(stack) {
                    *stack = clean;
                    self.incomplete = true;
                }
            }
            return;
        };
        let fallback = fallback_stack(&binding.stack);
        let face = self
            .assets
            .get_mut(binding.asset)
            .and_then(Option::as_mut)
            .and_then(|asset| asset.use_face(assets, binding));
        *family = Some(match face {
            Some(face) if !face.family.eq_ignore_ascii_case(&binding.family) => {
                // The private alias selects the exact bytes. Preserve the
                // embedded family and original CSS stack as fallbacks.
                format!(
                    "{ALIAS_PREFIX}{}, {}, {}",
                    face.id,
                    family_token(&face.family),
                    fallback
                )
            }
            Some(face) => format!("{ALIAS_PREFIX}{}, {}", face.id, fallback),
            None => {
                self.incomplete = true;
                fallback.into_owned()
            }
        });
    }
}

/// A site's CSS cannot name aliases already staged in the editor. Only the
/// verified binding above is allowed to mint one in an imported text stack.
fn fallback_stack(stack: &str) -> Cow<'_, str> {
    let mut families = op_editor_core::font_catalog::split_font_family_stack(stack);
    let original_len = families.len();
    families.retain(|name| {
        !name
            .as_bytes()
            .get(..ALIAS_PREFIX.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(ALIAS_PREFIX.as_bytes()))
    });
    if original_len == families.len() {
        Cow::Borrowed(stack)
    } else if families.is_empty() {
        Cow::Owned("sans-serif".into())
    } else {
        Cow::Owned(
            families
                .iter()
                .map(|name| family_token(name))
                .collect::<Vec<_>>()
                .join(", "),
        )
    }
}

fn family_token(name: &str) -> String {
    if name.contains([',', '"', '\\', '\'']) || name.starts_with('$') {
        format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        name.to_owned()
    }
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
}
