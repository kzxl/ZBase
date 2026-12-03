/// Pretty-prints MongoDB shell commands or JSON documents without uppercasing identifiers.
pub fn format_mongo_query(raw: &str, indent_spaces: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let indent_unit = " ".repeat(indent_spaces.clamp(1, 8));
    let mut out = String::with_capacity(trimmed.len() + 32);
    let bytes = trimmed.as_bytes();
    let mut i = 0usize;
    let mut depth = 0usize;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            out.push(b as char);
            if b == b'\\' && i + 1 < bytes.len() {
                i += 1;
                out.push(bytes[i] as char);
            } else if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'"' || b == b'\'' || b == b'`' {
            quote = Some(b);
            out.push(b as char);
            i += 1;
            continue;
        }
        if i + 1 < bytes.len() && b == b'/' && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                out.push(bytes[i] as char);
                i += 1;
            }
            continue;
        }
        if b == b'{' || b == b'[' {
            let close = if b == b'{' { b'}' } else { b']' };
            let next_non_ws = skip_ws(bytes, i + 1);
            if next_non_ws < bytes.len() && bytes[next_non_ws] == close {
                out.push(b as char);
                out.push(close as char);
                i = next_non_ws + 1;
                continue;
            }
            out.push(b as char);
            depth += 1;
            push_newline(&mut out, depth, &indent_unit);
            i = next_non_ws;
            continue;
        }
        if b == b'}' || b == b']' {
            depth = depth.saturating_sub(1);
            trim_trailing_spaces(&mut out);
            push_newline(&mut out, depth, &indent_unit);
            out.push(b as char);
            i += 1;
            continue;
        }
        if b == b',' && depth > 0 {
            trim_trailing_spaces(&mut out);
            out.push(',');
            push_newline(&mut out, depth, &indent_unit);
            i = skip_ws(bytes, i + 1);
            continue;
        }
        if b == b':' && depth > 0 {
            trim_trailing_spaces(&mut out);
            out.push_str(": ");
            i = skip_ws(bytes, i + 1);
            continue;
        }
        if b.is_ascii_whitespace() {
            if !out.ends_with([' ', '\n', '(', '.']) {
                out.push(' ');
            }
            i = skip_ws(bytes, i + 1);
            continue;
        }
        if b > 0x7F {
            if let Some(ch) = trimmed[i..].chars().next() {
                out.push(ch);
                i += ch.len_utf8();
                continue;
            }
        }
        out.push(b as char);
        i += 1;
    }
    out.trim().to_string()
}

fn skip_ws(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

fn push_newline(out: &mut String, depth: usize, unit: &str) {
    out.push('\n');
    for _ in 0..depth {
        out.push_str(unit);
    }
}

fn trim_trailing_spaces(out: &mut String) {
    while out.ends_with([' ', '\t']) {
        out.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_mongo_find_and_json_preserving_casing() {
        let out = format_mongo_query("db.users.find({status:'active',age:{$gt:18}}).limit(10)", 2);
        assert!(out.starts_with("db.users.find({\n  status: 'active'"));
        assert!(out.contains(").limit(10)"));
        assert_eq!(format_mongo_query("db.users.find({})", 2), "db.users.find({})");
    }
}
