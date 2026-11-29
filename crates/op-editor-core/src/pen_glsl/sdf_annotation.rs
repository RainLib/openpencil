//! Validate the automatic sampler's attached block annotation without
//! changing the existing reflection of ordinary Pen controls.

pub(super) fn is_sdf(comment: &str) -> Result<bool, &'static str> {
    if !comment.contains("@sdf") {
        return Ok(false);
    }
    let mut found = false;
    let mut incompatible = None;
    for line in comment.lines().map(str::trim_start) {
        let mut rest = line.strip_prefix('*').unwrap_or(line).trim_start();
        while let Some(directive) = rest.strip_prefix('@') {
            let end = directive
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .unwrap_or(directive.len());
            let tag = &directive[..end];
            let (args, next) = arguments(directive[end..].trim_start())?;
            rest = next;
            match tag {
                "sdf" => {
                    if !args.is_empty() {
                        return Err("@sdf takes no arguments");
                    }
                    if found {
                        return Err("duplicate @sdf annotation");
                    }
                    found = true;
                }
                "label" if !args.trim().is_empty() => {}
                "label" => incompatible = Some("@sdf @label requires a value"),
                "default" => incompatible = Some("@sdf does not support @default"),
                "mipmap" => incompatible = Some("@sdf does not support @mipmap"),
                "range" | "min" | "max" | "color" => {
                    incompatible = Some("@sdf does not support color or range annotations")
                }
                "content" | "backdrop" | "time" | "resolution" | "mouse" => {
                    incompatible = Some("@sdf cannot share a uniform with another binding")
                }
                _ => incompatible = Some("unrecognized @sdf annotation directive"),
            }
        }
    }
    if found {
        if let Some(error) = incompatible {
            return Err(error);
        }
    }
    Ok(found)
}

fn arguments(rest: &str) -> Result<(&str, &str), &'static str> {
    if let Some(inner) = rest.strip_prefix('(') {
        let mut depth = 1usize;
        for (offset, character) in inner.char_indices() {
            match character {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        let remaining = inner[offset + 1..].trim_start();
                        if !remaining.is_empty() && !remaining.starts_with('@') {
                            return Err("unexpected text after @sdf annotation arguments");
                        }
                        return Ok((&inner[..offset], remaining));
                    }
                }
                _ => {}
            }
        }
        return Err("unterminated @sdf annotation arguments");
    }
    let next = rest.find('@').unwrap_or(rest.len());
    Ok((rest[..next].trim(), &rest[next..]))
}
