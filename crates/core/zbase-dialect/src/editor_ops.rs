/// Toggles `-- ` line comment on the SQL line containing `cursor`, returning updated SQL and cursor offset.
pub fn toggle_line_comment(sql: &str, cursor: usize) -> (String, usize) {
    let clamped = clamp_char_boundary(sql, cursor);
    let line_start = sql[..clamped].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let line_end = sql[clamped..]
        .find('\n')
        .map(|i| clamped + i)
        .unwrap_or(sql.len());
    let line = &sql[line_start..line_end];
    let indent_len = line.len() - line.trim_start_matches([' ', '\t']).len();
    let after_indent = &line[indent_len..];

    let mut out = String::with_capacity(sql.len() + 4);
    out.push_str(&sql[..line_start]);
    out.push_str(&line[..indent_len]);

    let new_cursor = if let Some(stripped) = after_indent.strip_prefix("-- ") {
        out.push_str(stripped);
        let prefix_end = line_start + indent_len;
        if clamped >= prefix_end + 3 {
            clamped - 3
        } else {
            clamped.min(prefix_end)
        }
    } else if let Some(stripped) = after_indent.strip_prefix("--") {
        out.push_str(stripped);
        let prefix_end = line_start + indent_len;
        if clamped >= prefix_end + 2 {
            clamped - 2
        } else {
            clamped.min(prefix_end)
        }
    } else {
        out.push_str("-- ");
        out.push_str(after_indent);
        if clamped >= line_start + indent_len {
            clamped + 3
        } else {
            clamped
        }
    };
    out.push_str(&sql[line_end..]);
    let clamped_cur = clamp_char_boundary(&out, new_cursor);
    (out, clamped_cur)
}

/// Finds all non-overlapping `(start, end)` byte ranges of `needle` inside `haystack`.
pub fn find_all_occurrences(haystack: &str, needle: &str, case_sensitive: bool) -> Vec<(usize, usize)> {
    if needle.is_empty() || haystack.is_empty() {
        return Vec::new();
    }
    if case_sensitive || !needle.is_ascii() || !haystack.is_ascii() {
        if case_sensitive {
            return haystack
                .match_indices(needle)
                .map(|(idx, m)| (idx, idx + m.len()))
                .collect();
        }
        let h_low = haystack.to_lowercase();
        let n_low = needle.to_lowercase();
        if h_low.len() == haystack.len() {
            return h_low
                .match_indices(&n_low)
                .map(|(idx, m)| (idx, idx + m.len()))
                .collect();
        }
        return Vec::new();
    }

    let hb = haystack.as_bytes();
    let nb = needle.as_bytes();
    let mut matches = Vec::new();
    let mut i = 0usize;
    while i + nb.len() <= hb.len() {
        if hb[i..i + nb.len()].eq_ignore_ascii_case(nb) {
            matches.push((i, i + nb.len()));
            i += nb.len();
        } else {
            i += 1;
        }
    }
    matches
}

/// Replaces all occurrences of `needle` in `haystack` and returns `(new_text, count)`.
pub fn replace_all_occurrences(
    haystack: &str,
    needle: &str,
    replacement: &str,
    case_sensitive: bool,
) -> (String, usize) {
    let ranges = find_all_occurrences(haystack, needle, case_sensitive);
    if ranges.is_empty() {
        return (haystack.to_string(), 0);
    }
    let count = ranges.len();
    let mut out = String::with_capacity(haystack.len());
    let mut last = 0usize;
    for (s, e) in ranges {
        out.push_str(&haystack[last..s]);
        out.push_str(replacement);
        last = e;
    }
    out.push_str(&haystack[last..]);
    (out, count)
}

/// Lightweight XML pretty-printer for Cell Inspector; returns `None` when `raw` does not look like XML.
pub fn pretty_format_xml(raw: &str) -> Option<String> {
    let t = raw.trim();
    if !t.starts_with('<') || !t.ends_with('>') {
        return None;
    }
    let mut out = String::with_capacity(t.len() + 64);
    let mut indent = 0usize;
    let mut rest = t;
    let mut parsed_any_tag = false;
    while let Some(lt) = rest.find('<') {
        let text_before = rest[..lt].trim();
        if !text_before.is_empty() {
            push_indent(&mut out, indent);
            out.push_str(text_before);
            out.push('\n');
        }
        let after_lt = &rest[lt..];
        let gt = after_lt.find('>')?;
        let tag = &after_lt[..=gt];
        parsed_any_tag = true;

        let is_closing = tag.starts_with("</");
        let is_self_or_meta = tag.ends_with("/>") || tag.starts_with("<?") || tag.starts_with("<!");
        if is_closing {
            indent = indent.saturating_sub(1);
        }
        push_indent(&mut out, indent);
        out.push_str(tag);
        out.push('\n');
        if !is_closing && !is_self_or_meta {
            indent += 1;
        }
        rest = &after_lt[gt + 1..];
    }
    let tail = rest.trim();
    if !tail.is_empty() {
        out.push_str(tail);
        out.push('\n');
    }
    parsed_any_tag.then_some(out.trim_end().to_string())
}

fn push_indent(out: &mut String, level: usize) {
    for _ in 0..level {
        out.push_str("  ");
    }
}

fn clamp_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggles_line_comment_finds_replaces_and_formats_xml() {
        let (commented, cur) = toggle_line_comment("SELECT 1\n  FROM dual", 13);
        assert_eq!(commented, "SELECT 1\n  -- FROM dual");
        assert_eq!(cur, 16);
        let (uncommented, cur2) = toggle_line_comment(&commented, cur);
        assert_eq!(uncommented, "SELECT 1\n  FROM dual");
        assert_eq!(cur2, 13);

        let hits = find_all_occurrences("Select id, ID from ids", "id", false);
        assert_eq!(hits, vec![(7, 9), (11, 13), (19, 21)]);
        let (rep, n) = replace_all_occurrences("Select id, ID from ids", "id", "Key", false);
        assert_eq!(n, 3);
        assert_eq!(rep, "Select Key, Key from Keys");

        let xml = pretty_format_xml("<Root><Row Id=\"1\"/><Val>Ok</Val></Root>").expect("xml");
        assert!(xml.contains("\n  <Row Id=\"1\"/>"));
        assert!(pretty_format_xml("plain text").is_none());
    }
}
