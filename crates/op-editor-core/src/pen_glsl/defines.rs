//! Expand literal object-like defines before lowering to SkSL. The
//! original source is preserved. This is not a general preprocessor.

use super::{error, lexer, Error};

const MAX_DEFINES: usize = 128;
const MAX_LITERAL_BYTES: usize = 64;
const MAX_EXPANDED_TOKENS: usize = 48 * 1024;
const UNSUPPORTED: &str =
    "only GLSL ES version 100 and numeric object-like #define directives are supported (scalar or vector literal)";

pub(super) fn expand(tokens: Vec<lexer::Token<'_>>) -> Result<Vec<lexer::Token<'_>>, Error> {
    // Preserve the existing scalar token spelling and emit vector constructors
    // as ordinary lexical tokens so vecN lowers through the same type mapper.
    let mut values: Vec<(&str, Vec<&str>)> = Vec::new();
    let mut output = Vec::with_capacity(tokens.len());
    let mut previous_line = 0;
    for (i, token) in tokens.into_iter().enumerate() {
        let line = token.line;
        if let Some(directive) = token.text.strip_prefix('#') {
            if previous_line == line {
                return Err(error(line, "a shader directive must begin its line"));
            }
            let directive = directive
                .split_once("//")
                .map_or(directive, |(head, _)| head)
                .trim();
            let (command, args) = directive
                .split_once(char::is_whitespace)
                .ok_or_else(|| error(line, UNSUPPORTED))?;
            match command {
                "version" if i == 0 && args.trim() == "100" => {}
                "define" => insert(&mut values, args, line)?,
                _ => return Err(error(line, UNSUPPORTED)),
            }
        } else if let Some(literal) = resolve(&values, token.text) {
            output.extend(
                literal
                    .iter()
                    .enumerate()
                    .map(|(index, text)| lexer::Token {
                        text,
                        line,
                        annotation: if index == 0 { token.annotation } else { "" },
                    }),
            );
        } else {
            output.push(token);
        }
        if output.len() > MAX_EXPANDED_TOKENS {
            return Err(error(line, "shader literal expansion is too large"));
        }
        previous_line = line;
    }
    Ok(output)
}

fn insert<'a>(
    values: &mut Vec<(&'a str, Vec<&'a str>)>,
    args: &'a str,
    line: usize,
) -> Result<(), Error> {
    let (name, literal) = args
        .trim_start()
        .split_once(char::is_whitespace)
        .filter(|(name, _)| lexer::identifier(name))
        .ok_or_else(|| error(line, UNSUPPORTED))?;
    let literal = literal_tokens(literal.trim()).ok_or_else(|| error(line, UNSUPPORTED))?;
    if let Some(prior) = resolve(values, name) {
        if prior != literal {
            return Err(error(line, "conflicting shader numeric define"));
        }
    } else {
        if values.len() >= MAX_DEFINES {
            return Err(error(line, "too many shader numeric defines"));
        }
        values.push((name, literal));
    }
    Ok(())
}

fn literal_tokens(literal: &str) -> Option<Vec<&str>> {
    if number(literal) {
        return Some(vec![literal]);
    }
    // Limit a constructor to four literal components. It may use GLSL's
    // single-argument splat, but may not reference a define or expression.
    if literal.len() > 4 * MAX_LITERAL_BYTES + 16 {
        return None;
    }
    let (ctor, args) = literal.strip_suffix(')')?.split_once('(')?;
    let ctor = ctor.trim_end();
    let arity = match ctor {
        "vec2" => 2,
        "vec3" => 3,
        "vec4" => 4,
        _ => return None,
    };
    let mut out = vec![ctor, "("];
    let mut count = 0;
    for part in args.split(',').map(str::trim) {
        if count == arity || !number(part) {
            return None;
        }
        if count != 0 {
            out.push(",");
        }
        out.push(part);
        count += 1;
    }
    out.push(")");
    (count == 1 || count == arity).then_some(out)
}

fn number(text: &str) -> bool {
    text.len() <= MAX_LITERAL_BYTES && text.parse::<f32>().is_ok_and(f32::is_finite)
}

fn resolve<'s, 'a>(values: &'s [(&'a str, Vec<&'a str>)], name: &str) -> Option<&'s [&'a str]> {
    values
        .iter()
        .find_map(|(key, value)| (*key == name).then_some(value.as_slice()))
}
