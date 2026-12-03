use mongodb::bson::Document;
use zbase_core::DbError;

/// Parses relaxed mongosh JS object syntax into a typed `bson::Document` via Extended JSON.
pub fn parse_bson_doc(input: &str) -> Result<Document, DbError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Ok(Document::new());
    }
    let json = relax_js_to_json(trimmed)?;
    serde_json::from_str::<Document>(&json)
        .map_err(|e| DbError::InvalidArgument(format!("invalid MongoDB document: {e}")))
}

/// Parses a relaxed mongosh JS array of documents into `Vec<bson::Document>`.
pub fn parse_bson_doc_array(input: &str) -> Result<Vec<Document>, DbError> {
    let json = relax_js_to_json(input.trim())?;
    serde_json::from_str::<Vec<Document>>(&json)
        .map_err(|e| DbError::InvalidArgument(format!("invalid MongoDB document array: {e}")))
}

/// Converts relaxed mongosh JS literals (unquoted keys, single quotes, trailing commas, comments,
/// `ObjectId`, `ISODate`, `NumberInt`, `NumberLong`, `NumberDecimal`, `UUID`) to Extended JSON.
pub fn relax_js_to_json(input: &str) -> Result<String, DbError> {
    let no_comments = strip_comments(input);
    let expanded = expand_bson_constructors(&no_comments);
    let quoted = normalize_strings_and_keys(&expanded)?;
    Ok(strip_trailing_commas(&quoted))
}

fn strip_comments(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            push_char_advance(input, bytes, &mut i, &mut out);
            if b == b'\\' && i < bytes.len() {
                push_char_advance(input, bytes, &mut i, &mut out);
            } else if b == q {
                quote = None;
            }
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b);
            out.push(b as char);
            i += 1;
        } else if i + 1 < bytes.len() && b == b'/' && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else if i + 1 < bytes.len() && b == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
        } else {
            push_char_advance(input, bytes, &mut i, &mut out);
        }
    }
    out
}

fn expand_bson_constructors(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            push_char_advance(input, bytes, &mut i, &mut out);
            if b == b'\\' && i < bytes.len() {
                push_char_advance(input, bytes, &mut i, &mut out);
            } else if b == q {
                quote = None;
            }
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b);
            out.push(b as char);
            i += 1;
            continue;
        }
        if is_ident_start(b) && (i == 0 || !is_ident_cont(bytes[i - 1])) {
            if let Some((replacement, next_i)) = try_match_constructor(input, i) {
                out.push_str(&replacement);
                i = next_i;
                continue;
            }
        }
        push_char_advance(input, bytes, &mut i, &mut out);
    }
    out
}

fn try_match_constructor(input: &str, start: usize) -> Option<(String, usize)> {
    let rest = &input[start..];
    let (ctor_offset, ctor_name) = if let Some(after_new) = rest.strip_prefix("new") {
        let ws = after_new.len() - after_new.trim_start().len();
        if ws == 0 {
            return None;
        }
        let name_start = start + 3 + ws;
        let name_end = find_ident_end(input, name_start);
        (name_end, &input[name_start..name_end])
    } else {
        let name_end = find_ident_end(input, start);
        (name_end, &input[start..name_end])
    };

    if !matches!(
        ctor_name,
        "ObjectId" | "ISODate" | "Date" | "NumberInt" | "NumberLong" | "NumberDecimal" | "UUID"
    ) {
        return None;
    }
    let after_name = skip_ws(input, ctor_offset);
    if !input[after_name..].starts_with('(') {
        return None;
    }
    let close = find_matching_paren(input, after_name)?;
    let arg_raw = input[after_name + 1..close].trim();
    let arg_unquoted = unquote_js_literal(arg_raw);
    let escaped = escape_json_inner(&arg_unquoted);

    let json = match ctor_name {
        "ObjectId" => format!("{{\"$oid\":\"{escaped}\"}}"),
        "ISODate" | "Date" => format!("{{\"$date\":\"{escaped}\"}}"),
        "NumberInt" => arg_unquoted.trim().to_string(),
        "NumberLong" => format!("{{\"$numberLong\":\"{escaped}\"}}"),
        "NumberDecimal" => format!("{{\"$numberDecimal\":\"{escaped}\"}}"),
        "UUID" => format!("{{\"$uuid\":\"{escaped}\"}}"),
        _ => return None,
    };
    Some((json, close + 1))
}

fn normalize_strings_and_keys(input: &str) -> Result<String, DbError> {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len() + 16);
    let mut i = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            out.push_str(&input[start..i]);
        } else if b == b'\'' {
            let (inner, next_i) = read_single_quoted(input, i)?;
            out.push('"');
            out.push_str(&escape_json_inner(&inner));
            out.push('"');
            i = next_i;
        } else if is_unquoted_key_start(b) && looks_like_object_key(bytes, i) {
            let end = find_ident_end(input, i);
            let after = skip_ws(input, end);
            if input.as_bytes().get(after) == Some(&b':') {
                out.push('"');
                out.push_str(&input[i..end]);
                out.push('"');
                i = end;
            } else {
                push_char_advance(input, bytes, &mut i, &mut out);
            }
        } else {
            push_char_advance(input, bytes, &mut i, &mut out);
        }
    }
    Ok(out)
}

fn read_single_quoted(input: &str, start: usize) -> Result<(String, usize), DbError> {
    let bytes = input.as_bytes();
    let mut i = start + 1;
    let mut inner = String::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\\' && i + 1 < bytes.len() {
            let next = bytes[i + 1];
            match next {
                b'\'' => inner.push('\''),
                b'\\' => inner.push('\\'),
                b'n' => inner.push('\n'),
                b'r' => inner.push('\r'),
                b't' => inner.push('\t'),
                other => inner.push(other as char),
            }
            i += 2;
        } else if b == b'\'' {
            return Ok((inner, i + 1));
        } else {
            push_char_advance(input, bytes, &mut i, &mut inner);
        }
    }
    Err(DbError::InvalidArgument("unterminated single-quoted string".into()))
}

fn strip_trailing_commas(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    let mut in_str = false;

    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            push_char_advance(input, bytes, &mut i, &mut out);
            if b == b'\\' && i < bytes.len() {
                push_char_advance(input, bytes, &mut i, &mut out);
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        if b == b'"' {
            in_str = true;
            out.push('"');
            i += 1;
        } else if b == b',' {
            let next = skip_ws(input, i + 1);
            if matches!(bytes.get(next), Some(b'}' | b']')) {
                i += 1;
            } else {
                out.push(',');
                i += 1;
            }
        } else {
            push_char_advance(input, bytes, &mut i, &mut out);
        }
    }
    out
}

fn looks_like_object_key(bytes: &[u8], i: usize) -> bool {
    let mut k = i;
    while k > 0 && bytes[k - 1].is_ascii_whitespace() {
        k -= 1;
    }
    k == 0 || matches!(bytes[k - 1], b'{' | b',')
}

fn find_matching_paren(input: &str, open_idx: usize) -> Option<usize> {
    let bytes = input.as_bytes();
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
        } else if b == b'(' {
            depth += 1;
        } else if b == b')' {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn unquote_js_literal(raw: &str) -> String {
    let t = raw.trim();
    if t.len() >= 2
        && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')))
    {
        t[1..t.len() - 1].to_string()
    } else {
        t.to_string()
    }
}

fn escape_json_inner(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b == b'$'
}

fn is_unquoted_key_start(b: u8) -> bool {
    is_ident_start(b)
}

fn is_ident_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$' | b'.' | b'-')
}

fn find_ident_end(input: &str, start: usize) -> usize {
    let bytes = input.as_bytes();
    let mut i = start;
    while i < bytes.len() && is_ident_cont(bytes[i]) {
        i += 1;
    }
    i
}

fn skip_ws(input: &str, mut i: usize) -> usize {
    let bytes = input.as_bytes();
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

fn push_char_advance(input: &str, bytes: &[u8], i: &mut usize, out: &mut String) {
    if bytes[*i] < 0x80 {
        out.push(bytes[*i] as char);
        *i += 1;
    } else if let Some(ch) = input[*i..].chars().next() {
        out.push(ch);
        *i += ch.len_utf8();
    } else {
        *i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mongodb::bson::Bson;

    #[test]
    fn converts_relaxed_mongosh_syntax_and_constructors_to_typed_bson() {
        let doc = parse_bson_doc(
            r#"{
                // match active orders
                _id: ObjectId("507f1f77bcf86cd799439011"),
                status: 'PAID',
                createdAt: new ISODate("2026-01-15T10:20:30Z"),
                qty: NumberInt(5),
                total: NumberLong(9000000000),
                price: NumberDecimal("12.50"),
            }"#,
        )
        .expect("parse bson");

        assert!(matches!(doc.get("_id"), Some(Bson::ObjectId(_))));
        assert_eq!(doc.get_str("status").ok(), Some("PAID"));
        assert!(matches!(doc.get("createdAt"), Some(Bson::DateTime(_))));
        assert_eq!(doc.get_i32("qty").ok(), Some(5));
        assert_eq!(doc.get_i64("total").ok(), Some(9_000_000_000));
        assert!(matches!(doc.get("price"), Some(Bson::Decimal128(_))));
    }
}
