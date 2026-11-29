//! The static paint subset of author CSS in an SVG document. This resolves
//! once, before inheritance or paint-server lookup, and is not a CSS runtime.

use std::borrow::Cow;
use std::collections::HashSet;

use super::{affine, gradients, parse_svg_color, parse_svg_fill_rule, SvgTree};

const MAX_SHEET_BYTES: usize = 64 * 1024;
const MAX_SELECTORS: usize = 512;
const MAX_SELECTOR_BYTES: usize = 128;
const MAX_VALUE_BYTES: usize = 4096;

const PROPERTIES: [&str; 14] = [
    "fill",
    "fill-rule",
    "fill-opacity",
    "stroke",
    "stroke-width",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-dasharray",
    "stroke-dashoffset",
    "opacity",
    "stop-color",
    "stop-opacity",
    // Preserve existing inline-only behavior for these two.
    "display",
    "transform",
];
const PAINT_PROPERTIES: usize = PROPERTIES.len() - 2;

type Specificity = [usize; 3];
type Rank = (bool, bool, Specificity); // Important, inline, selector specificity.
type Winners<'a> = [Option<(Rank, &'a str)>; PROPERTIES.len()];

struct Declaration {
    property: usize,
    important: bool,
    value: String,
}

impl Declaration {
    fn offer<'a>(&'a self, winners: &mut Winners<'a>, inline: bool, specificity: Specificity) {
        let rank = (self.important, inline, specificity);
        let winner = &mut winners[self.property];
        // In document/declaration order, later entries break ties.
        if winner.is_none_or(|(previous, _)| rank >= previous) {
            *winner = Some((rank, &self.value));
        }
    }
}

struct Rule {
    selectors: Vec<Selector>,
    declarations: Vec<Declaration>,
}

#[derive(Default)]
pub(super) struct Stylesheet {
    rules: Vec<Rule>,
    used_bytes: usize,
    used_selectors: usize,
}

impl Stylesheet {
    pub(super) fn add(&mut self, attrs: &[(String, String)], raw: &str) {
        if raw.len() > MAX_SHEET_BYTES - self.used_bytes
            || self.used_selectors == MAX_SELECTORS
            || affine::attr(attrs, "type")
                .is_some_and(|v| !v.trim().eq_ignore_ascii_case("text/css"))
            || affine::attr(attrs, "media")
                .is_some_and(|v| !v.trim().is_empty() && !v.trim().eq_ignore_ascii_case("all"))
        {
            return;
        }
        self.used_bytes += raw.len();
        let Some(text) = style_text(raw) else {
            return;
        };
        let cleaned = strip_comments(&text);
        let mut rest = cleaned.as_ref();
        while !rest.is_empty() && self.used_selectors < MAX_SELECTORS {
            let (head, Some(end)) = take_until(&mut rest, b"{;}") else {
                break;
            };
            if end != b'{' {
                continue; // Statement at-rules (e.g. @import) are inert.
            }
            let (body, Some(_)) = take_until(&mut rest, b"}") else {
                break;
            };
            let mut head = head.trim();
            if head.starts_with('@') {
                continue; // Skip the entire block, including any nested rules.
            }
            let values = declarations(body, false);
            if values.is_empty() {
                continue;
            }
            let mut selectors = Vec::new();
            while !head.is_empty() && self.used_selectors < MAX_SELECTORS {
                let (part, _) = take_until(&mut head, b",");
                if let Some(selector) = Selector::parse(part.trim()) {
                    selectors.push(selector);
                    self.used_selectors += 1;
                }
            }
            if !selectors.is_empty() {
                self.rules.push(Rule {
                    selectors,
                    declarations: values,
                });
            }
        }
    }

    pub(super) fn apply_tree(&self, tree: &mut [SvgTree]) {
        for node in tree {
            self.apply(&node.tag, &mut node.attrs);
            self.apply_tree(&mut node.children);
        }
    }

    pub(super) fn apply(&self, tag: &str, attrs: &mut Vec<(String, String)>) {
        let inline = affine::attr(attrs, "style").map(|style| {
            let cleaned = strip_comments(style);
            declarations(&cleaned, true)
        });
        if self.rules.is_empty() && inline.is_none() {
            return;
        }
        let mut winners: Winners<'_> = [None; PROPERTIES.len()];
        if !self.rules.is_empty() {
            let id = affine::attr(attrs, "id");
            let classes = affine::attr(attrs, "class")
                .unwrap_or_default()
                .split_ascii_whitespace()
                .collect::<HashSet<_>>();
            for rule in &self.rules {
                let Some(specificity) = rule
                    .selectors
                    .iter()
                    .filter(|selector| selector.matches(tag, id, &classes))
                    .map(Selector::specificity)
                    .max()
                else {
                    continue;
                };
                for declaration in &rule.declarations {
                    declaration.offer(&mut winners, false, specificity);
                }
            }
        }
        if let Some(inline) = &inline {
            for declaration in inline {
                declaration.offer(&mut winners, true, [0; 3]);
            }
            attrs.retain(|(key, _)| key != "style");
        }
        for (key, winner) in PROPERTIES.into_iter().zip(winners) {
            if let Some((_, value)) = winner {
                if let Some((_, current)) = attrs.iter_mut().find(|(name, _)| name == key) {
                    current.clear();
                    current.push_str(value);
                } else {
                    attrs.push((key.to_owned(), value.to_owned()));
                }
            }
        }
    }
}

struct Selector {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
}

impl Selector {
    fn parse(mut text: &str) -> Option<Self> {
        if text.is_empty() || text.len() > MAX_SELECTOR_BYTES {
            return None;
        }
        let tag = match text.as_bytes()[0] {
            b'*' => {
                text = &text[1..];
                None
            }
            b'.' | b'#' => None,
            _ => Some(ident(&mut text)?.to_owned()),
        };
        let mut id = None;
        let mut classes = Vec::new();
        while let Some((&prefix, _)) = text.as_bytes().split_first() {
            match prefix {
                b'.' => {
                    text = &text[1..];
                    classes.push(ident(&mut text)?.to_owned());
                }
                b'#' if id.is_none() => {
                    text = &text[1..];
                    id = Some(ident(&mut text)?.to_owned());
                }
                _ => return None,
            }
        }
        Some(Self { tag, id, classes })
    }

    fn matches(&self, tag: &str, id: Option<&str>, classes: &HashSet<&str>) -> bool {
        self.tag
            .as_deref()
            .is_none_or(|name| name.eq_ignore_ascii_case(tag))
            && self.id.as_deref().is_none_or(|name| Some(name) == id)
            && self
                .classes
                .iter()
                .all(|name| classes.contains(name.as_str()))
    }

    fn specificity(&self) -> Specificity {
        [
            usize::from(self.id.is_some()),
            self.classes.len(),
            usize::from(self.tag.is_some()),
        ]
    }
}

fn ident<'a>(input: &mut &'a str) -> Option<&'a str> {
    let text = *input;
    let name_char = |b: u8| b.is_ascii_alphabetic() || b == b'_' || !b.is_ascii() || b == b'-';
    let start = text.strip_prefix('-').unwrap_or(text);
    if !start.bytes().next().is_some_and(name_char) {
        return None;
    }
    let len = text
        .bytes()
        .take_while(|&b| name_char(b) || b.is_ascii_digit())
        .count();
    *input = &text[len..];
    Some(&text[..len])
}

fn declarations(mut text: &str, inline: bool) -> Vec<Declaration> {
    // A block needs at most one winner per supported property.
    let mut values: [Option<Declaration>; PROPERTIES.len()] = [const { None }; PROPERTIES.len()];
    let keys = &PROPERTIES[..if inline {
        PROPERTIES.len()
    } else {
        PAINT_PROPERTIES
    }];
    while !text.is_empty() {
        let (pair, _) = take_until(&mut text, b";");
        let Some((key, value)) = pair.split_once(':') else {
            continue;
        };
        let Some(property) = keys
            .iter()
            .position(|key_name| key_name.eq_ignore_ascii_case(key.trim()))
        else {
            continue;
        };
        let (value, important) = match value.rsplit_once('!') {
            Some((value, flag)) if flag.trim().eq_ignore_ascii_case("important") => (value, true),
            _ => (value, false),
        };
        if !important && values[property].as_ref().is_some_and(|v| v.important) {
            continue;
        }
        if let Some(value) = paint_value(keys[property], value.trim()) {
            values[property] = Some(Declaration {
                property,
                important,
                value,
            });
        }
    }
    values.into_iter().flatten().collect()
}

fn paint_value(key: &str, value: &str) -> Option<String> {
    if value.is_empty() || value.len() > MAX_VALUE_BYTES {
        return None;
    }
    match key {
        "fill" | "stroke" => {
            let solid = |raw: &str| {
                if raw.eq_ignore_ascii_case("none") {
                    Some("none".to_owned())
                } else if raw.eq_ignore_ascii_case("transparent") {
                    Some(if key == "fill" { "none" } else { "#00000000" }.to_owned())
                } else {
                    parse_svg_color(raw)
                }
            };
            if !value
                .get(..4)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("url("))
            {
                return solid(value);
            }
            let mut tail = &value[4..];
            let (argument, end) = take_until(&mut tail, b")");
            end?;
            let argument = argument.trim();
            if argument.is_empty() {
                return None;
            }
            let reference = format!("url({argument})");
            let fallback = if tail.trim().is_empty() {
                "none".to_owned()
            } else {
                solid(tail.trim())?
            };
            if key == "fill"
                && !argument.contains([')', '\\'])
                && gradients::local_reference(&reference).is_some_and(|(id, _)| !id.is_empty())
            {
                Some(format!("{reference} {fallback}"))
            } else {
                // A missing or external server can only contribute its fallback.
                Some(fallback)
            }
        }
        "fill-rule" => parse_svg_fill_rule(value).map(|_| value.to_owned()),
        "stroke-width" if !value.ends_with('%') => affine::length(&value.to_ascii_lowercase(), 1.0)
            .filter(|v| *v >= 0.0)
            .map(|v| v.to_string()),
        "stroke-width" => None,
        "opacity" | "fill-opacity" | "stop-opacity" => {
            affine::length(value, 1.0).map(|_| value.to_owned())
        }
        "stop-color" if value.eq_ignore_ascii_case("transparent") => Some("#00000000".to_owned()),
        "stop-color" => parse_svg_color(value),
        // Stroke pattern fields are consumed by the importer, not by CSS.
        _ => Some(value.to_owned()),
    }
}

// Normal SVG text and CDATA can coexist in a style element. Ignore XML
// comments and decline anything with actual child tags.
fn style_text(mut raw: &str) -> Option<Cow<'_, str>> {
    if !raw.contains('<') {
        return Some(Cow::Borrowed(raw));
    }
    let mut out = String::new();
    while let Some((prefix, markup)) = raw.split_once('<') {
        out.push_str(prefix);
        if let Some(cdata) = markup.strip_prefix("![CDATA[") {
            let (text, tail) = cdata.split_once("]]>")?;
            out.push_str(text);
            raw = tail;
        } else if let Some(comment) = markup.strip_prefix("!--") {
            raw = comment.split_once("-->")?.1;
        } else {
            return None;
        }
    }
    out.push_str(raw);
    Some(Cow::Owned(out))
}

fn strip_comments(text: &str) -> Cow<'_, str> {
    let bytes = text.as_bytes();
    let mut out = String::new();
    let mut from = 0;
    let mut i = 0;
    while i < bytes.len() {
        if let Some(end) = escaped_or_quoted(bytes, i) {
            i = end;
        } else if bytes[i..].starts_with(b"/*") {
            out.push_str(&text[from..i]);
            out.push(' ');
            i = text[i + 2..].find("*/").map_or(bytes.len(), |n| i + n + 4);
            from = i;
        } else {
            i += 1;
        }
    }
    if from == 0 {
        Cow::Borrowed(text)
    } else {
        out.push_str(&text[from..]);
        Cow::Owned(out)
    }
}

// Only split at top-level separators, not inside functions, strings or
// nested blocks. In particular keyframe bodies never become style rules.
fn take_until<'a>(input: &mut &'a str, delimiters: &[u8]) -> (&'a str, Option<u8>) {
    let text = *input;
    let bytes = text.as_bytes();
    let (mut braces, mut brackets, mut parens) = (0usize, 0usize, 0usize);
    let mut i = 0;
    while i < bytes.len() {
        if let Some(end) = escaped_or_quoted(bytes, i) {
            i = end;
            continue;
        }
        let b = bytes[i];
        if braces == 0 && brackets == 0 && parens == 0 && delimiters.contains(&b) {
            *input = &text[i + 1..];
            return (&text[..i], Some(b));
        }
        match b {
            b'(' => parens += 1,
            b')' => parens = parens.saturating_sub(1),
            b'[' if parens == 0 => brackets += 1,
            b']' if parens == 0 => brackets = brackets.saturating_sub(1),
            b'{' if parens == 0 && brackets == 0 => braces += 1,
            b'}' if parens == 0 && brackets == 0 => braces = braces.saturating_sub(1),
            _ => {}
        }
        i += 1;
    }
    *input = "";
    (text, None)
}

fn escaped_or_quoted(bytes: &[u8], i: usize) -> Option<usize> {
    let quote = bytes[i];
    match quote {
        b'\\' => Some((i + 2).min(bytes.len())),
        b'"' | b'\'' => {
            let mut end = i + 1;
            while end < bytes.len() {
                let b = bytes[end];
                end += 1;
                if b == quote {
                    break;
                }
                if b == b'\\' {
                    end = (end + 1).min(bytes.len());
                }
            }
            Some(end)
        }
        _ => None,
    }
}
