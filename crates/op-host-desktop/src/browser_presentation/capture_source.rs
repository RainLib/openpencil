//! Adapt the shared console extractor to an isolated, return-only host call.

pub(super) const PICKED_ROOT: &str = "globalThis.__openPencilPick?.element";
const SVG_REFERENCES: &str = include_str!("capture_svg_refs.js");
const SVG_CAPTURE: &str = include_str!("capture_svg.js");
const BACKDROP_CAPTURE: &str = include_str!("capture_backdrop.js");
const COMPACT_CAPTURE: &str = include_str!("capture_compact.js");
const RENDERED_GEOMETRY: &str = include_str!("capture_rendered_geometry.js");
const MOUNT_CAPTURE: &str = include_str!("capture_mounts.js");
const REVEAL_CAPTURE: &str = include_str!("capture_reveals.js");
const MEDIA_CAPTURE: &str = include_str!("capture_media.js");
const CAPTURE_ROOT: &str = "  var target = requestedRoot || document.body;";

pub(super) fn editable_script(extractor: &str, selection: bool) -> Option<String> {
    let body = extractor
        .strip_prefix("(function (options) {")?
        .split_once("  var output = JSON.stringify(snapshot")?
        .0;
    let (before_root, after_root) = body.split_once(CAPTURE_ROOT)?;
    let body = format!(
        "{before_root}\n{RENDERED_GEOMETRY}\n{REVEAL_CAPTURE}\n{SVG_REFERENCES}\n{SVG_CAPTURE}\n{MEDIA_CAPTURE}\n{BACKDROP_CAPTURE}\n{COMPACT_CAPTURE}\n{MOUNT_CAPTURE}\n\
         if (!await prepareBrowserSnapshot(requestedRoot, recordBrowserMount, observeBrowserReveals, scrollport)) return null;\n\
         prepareBrowserBackdrops(requestedRoot || document.body);\n{CAPTURE_ROOT}{after_root}"
    );
    let target = if selection {
        format!("const root = {PICKED_ROOT}; if (!root?.isConnected) return null;")
    } else {
        "const root = null;".to_owned()
    };
    // Do not let a page turn the editor's asset loaders into a second
    // transport. Only self-contained raster data from the extractor crosses
    // this boundary. The SVG adapter supplies bounded rebuilt geometry or a
    // crop request, never the site's serialized markup or resource URL.
    Some(format!(
        r#"(async () => {{
            {target}
            return (async function (options) {{
                {body}
                compactBrowserSnapshot(snapshot, !requestedRoot, /^https?:$/.test(location.protocol) ? location.hostname : "");
                if (browserMountPaintIncomplete) snapshot.truncated = true;
                delete snapshot.source;
                const pending = [snapshot.root];
                while (pending.length) {{
                    const node = pending.pop();
                    if (node.src && !node.src.startsWith("data:image/png;base64,")) {{
                        node.src = GRAY_PLACEHOLDER;
                        node.tainted = true;
                    }}
                    const bg = node.styles?.["background-image"];
                    if (bg && !/^(?:none|(?:repeating-)?(?:linear|radial|conic)-gradient\()/i.test(bg)) {{
                        delete node.styles["background-image"];
                        delete node.styles["__backgroundDataUrl"];
                    }}
                    if (node.styles?.["background-image"] && /url\s*\(/i.test(bg)) {{
                        delete node.styles["background-image"];
                    }}
                    if (node.children) for (const child of node.children) pending.push(child);
                }}
                return JSON.stringify(snapshot);
            }})({{ root }});
        }})()"#
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXTRACTOR: &str = include_str!("../../../op-html/assets/snapshot-extractor.js");

    #[test]
    fn shared_extractor_returns_without_its_console_side_effects() {
        let script = editable_script(EXTRACTOR, false).unwrap();
        assert!(script.contains("var snapshot = {"));
        assert!(script.contains("delete snapshot.source"));
        assert!(script.contains("captureInlineSvg"));
        assert!(script.contains("function localSvgReference"));
        assert!(script.contains("compactBrowserSnapshot(snapshot, !requestedRoot"));
        assert!(script.contains("browserUniformScale"));
        assert!(script.contains("return JSON.stringify(snapshot)"));
        assert!(!script.contains("navigator.clipboard"));
        assert!(!script.contains("download.click()"));
        assert!(editable_script("changed extractor shape", false).is_none());
    }

    #[test]
    fn a_disconnected_pick_is_not_a_whole_page_import() {
        let script = editable_script(EXTRACTOR, true).unwrap();
        assert!(script.contains(PICKED_ROOT));
        assert!(script.contains("if (!root?.isConnected) return null"));
        assert!(!editable_script(EXTRACTOR, false)
            .unwrap()
            .contains(PICKED_ROOT));
    }
}
