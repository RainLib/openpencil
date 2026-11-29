//! Expand scalar object-like defines before the fragment is lowered to SkSL.
//! The original source is preserved. No includes, conditionals, expression
//! expansion, or external preprocessing are involved.

use super::{error, lexer, Error};

const MAX_DEFINES: usize = 128;
const MAX_LITERAL_BYTES: usize = 64;
const UNSUPPORTED: &str =
    "only GLSL ES version 100 and numeric object-like #define directives are supported";

pub(super) fn expand(mut tokens: Vec<lexer::Token<'_>>) -> Result<Vec<lexer::Token<'_>>, Error> {
    let mut values = Vec::new();
    let mut previous_line = 0;
    for (i, token) in tokens.iter_mut().enumerate() {
        if let Some(directive) = token.text.strip_prefix('#') {
            let line = token.line;
            if previous_line == line {
                return Err(error(line, "a shader directive must begin its line"));
            }
            let directive = directive
                .split_once("//")
                .map_or(directive, |(head, _)| head);
            let mut words = directive.split_whitespace();
            match (words.next(), words.next(), words.next(), words.next()) {
                (Some("version"), Some("100"), None, None) if i == 0 => {}
                (Some("define"), Some(name), Some(literal), None)
                    if lexer::identifier(name)
                        && literal.len() <= MAX_LITERAL_BYTES
                        && literal.parse::<f32>().is_ok_and(f32::is_finite) =>
                {
                    if let Some(prior) = resolve(&values, name) {
                        if prior != literal {
                            return Err(error(line, "conflicting shader numeric define"));
                        }
                    } else {
                        if values.len() >= MAX_DEFINES {
                            return Err(error(line, "too many shader numeric defines"));
                        }
                        values.push((name, literal));
                    }
                }
                _ => return Err(error(line, UNSUPPORTED)),
            }
            token.text = "";
        } else if let Some(literal) = resolve(&values, token.text) {
            token.text = literal;
        }
        previous_line = token.line;
    }
    tokens.retain(|token| !token.text.is_empty());
    Ok(tokens)
}

fn resolve<'a>(values: &[(&'a str, &'a str)], name: &str) -> Option<&'a str> {
    for &(key, value) in values {
        if name == key {
            return Some(value);
        }
    }
    None
}
