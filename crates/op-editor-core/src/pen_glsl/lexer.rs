use super::{error, Error};

pub(super) struct Token<'a> {
    pub text: &'a str,
    pub line: usize,
    pub annotation: &'a str,
}

fn word(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

pub(super) fn identifier(text: &str) -> bool {
    let mut bytes = text.bytes();
    bytes.next().is_some_and(word) && bytes.all(|byte| word(byte) || byte.is_ascii_digit())
}

fn number(bytes: &[u8], start: usize) -> usize {
    let mut end = start;
    while let Some(&b) = bytes.get(end) {
        if b.is_ascii_alphanumeric() || b == b'.' {
            end += 1;
            // The exponent sign is part of the same lexical token.
            if matches!(b, b'e' | b'E')
                && matches!(bytes.get(end), Some(b'+' | b'-'))
                && !bytes[start..end].starts_with(b"0x")
                && !bytes[start..end].starts_with(b"0X")
            {
                end += 1;
            }
        } else {
            break;
        }
    }
    end
}

pub(super) fn tokens(source: &str) -> Result<Vec<Token<'_>>, Error> {
    let bytes = source.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    let mut line = 1;
    let mut annotation = "";
    const OPERATORS: &[&str] = &[
        "<<=", ">>=", "++", "--", "==", "!=", "<=", ">=", "&&", "||", "^^", "+=", "-=", "*=", "/=",
        "%=", "<<", ">>", "&=", "|=", "^=",
    ];
    while let Some(&b) = bytes.get(i) {
        let start = i;
        match b {
            b'\n' => {
                line += 1;
                i += 1;
                continue;
            }
            b if b.is_ascii_whitespace() => {
                i += 1;
                continue;
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                let body = &source[i + 2..];
                let end = body
                    .find("*/")
                    .ok_or_else(|| error(line, "unclosed comment"))?;
                annotation = &body[..end];
                line += annotation.bytes().filter(|&b| b == b'\n').count();
                i += end + 4;
                continue;
            }
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                i += source[i..].find('\n').unwrap_or(source.len() - i);
                continue;
            }
            b'#' => i += source[i..].find('\n').unwrap_or(source.len() - i),
            b if word(b) => {
                i += 1;
                while bytes.get(i).is_some_and(|&b| word(b) || b.is_ascii_digit()) {
                    i += 1;
                }
            }
            b if b.is_ascii_digit()
                || (b == b'.' && bytes.get(i + 1).is_some_and(u8::is_ascii_digit)) =>
            {
                i = number(bytes, i);
            }
            b if b.is_ascii_punctuation() => {
                i += OPERATORS
                    .iter()
                    .find(|&&op| source[i..].starts_with(op))
                    .map_or(1, |op| op.len());
            }
            _ => return Err(error(line, "unexpected code character")),
        }
        tokens.push(Token {
            text: &source[start..i],
            line,
            annotation,
        });
        annotation = "";
    }
    Ok(tokens)
}
