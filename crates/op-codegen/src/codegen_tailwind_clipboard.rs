//! Tailwind utilities and their offline rules for static selection markup.
//!
//! This uses the existing utility naming helpers, not the TSX document
//! emitter. The selection already has resolved geometry and colors, so
//! size utilities use literal pixels rather than theme-dependent spacing.

use std::{collections::BTreeMap, fmt::Write as _};

use super::scale::{arbitrary, font_weight};
use crate::html_escape;

#[derive(Default)]
pub(crate) struct UtilitySheet(BTreeMap<String, (&'static str, String)>);

impl UtilitySheet {
    pub(crate) fn write_attribute(
        &mut self,
        out: &mut String,
        declarations: &[(&'static str, String)],
    ) -> Option<()> {
        let mut classes = Vec::with_capacity(declarations.len() + 1);
        if declarations.iter().any(|(name, _)| *name == "position") {
            classes.push("box-border".to_owned());
            self.0
                .insert("box-border".into(), ("box-sizing", "border-box".into()));
        }
        for (name, value) in declarations {
            let (class, property, value) = utility(name, value)?;
            self.0.entry(class.clone()).or_insert((property, value));
            classes.push(class);
        }
        let _ = write!(out, " class=\"{}\"", html_escape(&classes.join(" ")));
        Some(())
    }

    pub(crate) fn write_stylesheet(&self, out: &mut String) {
        out.push_str("<style id=\"op-tailwind-utilities\">\n");
        out.push_str("/* Static rules for these Tailwind utilities, for offline viewing. */\n");
        for (class, (name, value)) in &self.0 {
            out.push('.');
            for ch in class.chars() {
                if !(ch.is_alphanumeric() || ch == '-' || ch == '_') {
                    out.push('\\');
                }
                out.push(ch);
            }
            let _ = writeln!(out, "{{{name}:{value}}}");
        }
        out.push_str("</style>\n");
    }
}

fn utility(property: &'static str, value: &str) -> Option<(String, &'static str, String)> {
    let class = match property {
        "position" | "display" => value.to_owned(),
        "width" => arbitrary("w", value),
        "height" => arbitrary("h", value),
        "left" | "top" => arbitrary(property, value),
        "background-color" => arbitrary("bg", value),
        "border-radius" => arbitrary("rounded", value),
        "overflow" => format!("overflow-{value}"),
        "opacity" => arbitrary("opacity", value),
        "color" | "font-size" => arbitrary("text", value),
        "font-weight" => value.parse().ok().and_then(font_weight).map_or_else(
            || arbitrary("font", &format!("number:{value}")),
            str::to_owned,
        ),
        "font-family" => {
            let fonts = utility_font_stack(value);
            let class = arbitrary("font", &format!("family-name:{fonts}"));
            return Some((class, property, fonts));
        }
        "font-style" => if value == "italic" {
            "italic"
        } else {
            "not-italic"
        }
        .to_owned(),
        "line-height" => arbitrary("leading", value),
        "letter-spacing" => arbitrary("tracking", value),
        "text-align" => format!("text-{value}"),
        "white-space" => format!("whitespace-{value}"),
        "align-content" => format!("content-{value}"),
        "text-decoration" => {
            let class = match value {
                "underline" | "line-through" => value.to_owned(),
                _ => arbitrary("", &format!("text-decoration-line:{value}")),
            };
            return Some((class, "text-decoration-line", value.to_owned()));
        }
        // Preserve the CSS composition order for these less common styles.
        "transform" | "box-shadow" => arbitrary("", &format!("{property}:{value}")),
        _ => return None,
    };
    Some((class, property, value.to_owned()))
}

fn utility_font_stack(css: &str) -> String {
    // The plain HTML writer already appends system-ui and sans-serif.
    // Keep local CSS identifier names in utility tokens. Quoted special
    // names cannot be passed through to a class or raw style element.
    css.split(',')
        .map(|family| family.trim().trim_matches('\''))
        .filter(|family| {
            !family.is_empty()
                && !matches!(
                    *family,
                    "initial" | "inherit" | "unset" | "revert" | "revert-layer" | "default"
                )
                && family.split_whitespace().all(|word| {
                    word.starts_with(char::is_alphabetic)
                        && word
                            .chars()
                            .all(|ch| ch.is_alphanumeric() || matches!(ch, '-' | '_'))
                })
        })
        .collect::<Vec<_>>()
        .join(",")
}
