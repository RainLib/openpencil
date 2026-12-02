//! SVG document scanning: root `<svg>` extraction, viewBox-aware
//! root scale + inherited style context, and the recursive element
//! tree walk.

use super::stylesheet::Stylesheet;
use super::*;

/// Pull the root `<svg …>` open tag from a document. Returns the
/// body between `<svg …>` and `</svg>` plus the parsed root attrs.
pub(super) fn extract_svg_root(svg: &str) -> Option<(&str, Vec<(String, String)>)> {
    let mut i = 0;
    while let Some(rel) = svg[i..].find('<') {
        let start = i + rel;
        if let Some(len) = special_markup_len(&svg[start..]) {
            i = start + len;
            continue;
        }
        let end = find_tag_end(svg.as_bytes(), start + 1)?;
        let inner = svg[start + 1..end].trim();
        let name = inner
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()?;
        if name.eq_ignore_ascii_case("svg") {
            let attrs = parse_attrs(&inner[name.len()..]);
            if inner.ends_with('/') {
                return Some(("", attrs));
            }
            let close = find_matching_close(svg, end + 1, "svg")?;
            return Some((&svg[end + 1..close], attrs));
        }
        i = end + 1;
    }
    None
}

/// Recursive tree walker — depth-tracking version of
/// `parse_svg_elements`. Each opening tag pairs with its matching
/// `</tag>` so `<g>` children land under the right parent. Skip
/// tags are filtered out before recursion. Stylesheets are collected in
/// document order but never appear as drawable children.
pub(super) fn parse_svg_tree(
    body: &str,
    depth: u8,
    stylesheet: &mut Stylesheet,
) -> Option<Vec<SvgTree>> {
    if depth == 0 && !body.trim().is_empty() {
        return None;
    }
    let bytes = body.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        if let Some(len) = special_markup_len(&body[i..]) {
            i += len;
            continue;
        }
        // Prolog / DOCTYPE / stray closing tag — advance to `>`.
        if matches!(bytes.get(i + 1), Some(b'/') | Some(b'?') | Some(b'!')) {
            match body[i..].find('>') {
                Some(rel) => i += rel + 1,
                None => break,
            }
            continue;
        }
        let Some(open_end) = find_tag_end(bytes, i + 1) else {
            break;
        };
        let inner = &body[i + 1..open_end];
        let self_closing = inner.trim_end().ends_with('/');
        let (tag_lower, attrs) = match parse_element(inner) {
            Some(el) => (el.tag, el.attrs),
            None => {
                i = open_end + 1;
                continue;
            }
        };
        if tag_lower == "style" {
            let start = open_end + 1;
            i = if self_closing {
                start
            } else if let Some(close) = find_matching_close(body, start, "style") {
                stylesheet.add(&attrs, &body[start..close]);
                find_tag_end(bytes, close + 1).map_or(body.len(), |end| end + 1)
            } else {
                body.len()
            };
            continue;
        }
        if SKIP_TAGS.iter().any(|t| *t == tag_lower) {
            // Neither shapes nor styles inside unsupported subtrees leak.
            i = if self_closing {
                open_end + 1
            } else {
                skip_until_closing(body, open_end + 1, &tag_lower).unwrap_or(body.len())
            };
            continue;
        }
        if self_closing {
            out.push(SvgTree {
                tag: tag_lower,
                attrs,
                children: Vec::new(),
            });
            i = open_end + 1;
            continue;
        }
        let body_start = open_end + 1;
        let body_end = find_matching_close(body, body_start, &tag_lower).unwrap_or(body.len());
        let inner_body = &body[body_start..body_end];
        out.push(SvgTree {
            tag: tag_lower,
            attrs,
            children: parse_svg_tree(inner_body, depth.saturating_sub(1), stylesheet)?,
        });
        // Advance past the close tag itself.
        i = match body[body_end..].find('>') {
            Some(rel) => body_end + rel + 1,
            None => body.len(),
        };
    }
    Some(out)
}

/// Index of the `</tag>` that closes the given open tag at
/// `from`. Handles nested same-name tags so a `<g>` inside a `<g>`
/// pairs with its own close. Returns `None` when no matching close
/// exists (malformed SVG); the caller treats the rest of the body
/// as the element's content.
fn find_matching_close(body: &str, from: usize, tag: &str) -> Option<usize> {
    let bytes = body.as_bytes();
    let mut depth = 1usize;
    let mut i = from;
    while i < bytes.len() {
        let start = i + body[i..].find('<')?;
        if let Some(len) = special_markup_len(&body[start..]) {
            i = start + len;
            continue;
        }
        let end = find_tag_end(bytes, start + 1)?;
        let inner = body[start + 1..end].trim();
        let (name, closes) = match inner.strip_prefix('/') {
            Some(name) => (name, true),
            None => (inner, false),
        };
        let name = name.split(|c: char| c.is_whitespace() || c == '/').next()?;
        if name.eq_ignore_ascii_case(tag) {
            if closes {
                depth -= 1;
                if depth == 0 {
                    return Some(start);
                }
            } else if !inner.ends_with('/') {
                depth += 1;
            }
        }
        i = end + 1;
    }
    None
}

// XML comments, processing instructions and CDATA cannot contribute tags.
fn special_markup_len(markup: &str) -> Option<usize> {
    for (open, close) in [("<!--", "-->"), ("<?", "?>"), ("<![CDATA[", "]]>")] {
        if let Some(tail) = markup.strip_prefix(open) {
            return Some(
                tail.find(close)
                    .map_or(markup.len(), |i| open.len() + i + close.len()),
            );
        }
    }
    None
}

/// Skip to just past `</tag>` for a skip-tag's body. Returns the
/// index after the closing tag's `>`.
fn skip_until_closing(body: &str, from: usize, tag: &str) -> Option<usize> {
    let close = find_matching_close(body, from, tag)?;
    body[close..].find('>').map(|rel| close + rel + 1)
}
