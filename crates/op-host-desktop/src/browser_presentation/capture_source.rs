//! Adapt the shared console extractor to an isolated, return-only host call.

pub(super) const PICKED_ROOT: &str = "globalThis.__openPencilPick?.element";

pub(super) fn editable_script(extractor: &str, selection: bool) -> Option<String> {
    let body = extractor
        .strip_prefix("(function (options) {")?
        .split_once("  var output = JSON.stringify(snapshot")?
        .0;
    let target = if selection {
        format!("const root = {PICKED_ROOT}; if (!root?.isConnected) return null;")
    } else {
        "const root = null;".to_owned()
    };
    // Do not let a page turn the editor's asset loaders into a second
    // transport. Only self-contained raster data from the extractor crosses
    // this boundary. A native SVG path still uses the extracted vectors.
    Some(format!(
        r#"(() => {{
            {target}
            return (function (options) {{
                {body}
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
