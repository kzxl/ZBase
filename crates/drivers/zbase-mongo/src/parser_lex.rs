use zbase_core::DbError;

pub(crate) fn match_call<'a>(input: &'a str, name: &str) -> Option<(String, &'a str)> {
    let after = input.strip_prefix(name)?.trim_start();
    if !after.starts_with('(') {
        return None;
    }
    let close = find_matching(after, 0, b'(', b')')?;
    Some((after[1..close].trim().to_string(), &after[close + 1..]))
}

pub(crate) fn split_method_chain(mut chain: &str) -> Result<Vec<(String, String)>, DbError> {
    let mut out = Vec::new();
    while !chain.trim().is_empty() {
        let t = chain.trim_start();
        let after_dot = t
            .strip_prefix('.')
            .ok_or_else(|| DbError::InvalidArgument(format!("expected '.' before method in '{t}'")))?
            .trim_start();
        let paren = after_dot.find('(').ok_or_else(|| {
            DbError::InvalidArgument(format!("expected '(' after method name in '{after_dot}'"))
        })?;
        let name = after_dot[..paren].trim().to_string();
        let close = find_matching(after_dot, paren, b'(', b')')
            .ok_or_else(|| DbError::InvalidArgument(format!("unclosed '(' in '{name}()'")))?;
        out.push((name, after_dot[paren + 1..close].trim().to_string()));
        chain = &after_dot[close + 1..];
    }
    Ok(out)
}

pub(crate) fn split_top_level_args(raw: &str) -> Vec<String> {
    if raw.trim().is_empty() {
        return Vec::new();
    }
    let bytes = raw.as_bytes();
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    let mut depth = 0usize;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if matches!(b, b'{' | b'[' | b'(') {
            depth += 1;
        } else if matches!(b, b'}' | b']' | b')') {
            depth = depth.saturating_sub(1);
        } else if b == b',' && depth == 0 {
            out.push(raw[start..i].trim().to_string());
            start = i + 1;
        }
        i += 1;
    }
    let tail = raw[start..].trim();
    if !tail.is_empty() {
        out.push(tail.to_string());
    }
    out
}

pub(crate) fn find_matching(s: &str, open_idx: usize, open: u8, close: u8) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = open_idx + 1;
    let mut depth = 1usize;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == open {
            depth += 1;
        } else if b == close {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

pub(crate) fn unquote_arg(raw: &str) -> String {
    let t = raw.trim();
    if t.len() >= 2
        && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')))
    {
        t[1..t.len() - 1].to_string()
    } else {
        t.to_string()
    }
}

pub(crate) fn parse_u64_arg(raw: &str, name: &str) -> Result<u64, DbError> {
    raw.trim()
        .parse::<u64>()
        .map_err(|_| DbError::InvalidArgument(format!("invalid {name}('{raw}')")))
}

pub(crate) fn parse_i64_arg(raw: &str, name: &str) -> Result<i64, DbError> {
    raw.trim()
        .parse::<i64>()
        .map_err(|_| DbError::InvalidArgument(format!("invalid {name}('{raw}')")))
}

pub(crate) fn parse_explain_arg(raw: &str) -> String {
    let u = unquote_arg(raw);
    if u.is_empty() || u == "true" {
        "executionStats".into()
    } else {
        u
    }
}

pub(crate) fn strip_leading_comments(mut s: &str) -> &str {
    loop {
        s = s.trim_start();
        if let Some(rest) = s.strip_prefix("//") {
            s = rest.split_once('\n').map(|(_, tail)| tail).unwrap_or("");
        } else if let Some(rest) = s.strip_prefix("/*") {
            s = rest.split_once("*/").map(|(_, tail)| tail).unwrap_or("");
        } else {
            return s;
        }
    }
}
