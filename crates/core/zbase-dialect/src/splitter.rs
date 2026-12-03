#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqlDialectKind {
    TSql,
    Sqlite,
    Postgres,
    Mysql,
    Mongo,
}

/// Splits a SQL/MongoDB script into executable batches respecting string literals and comments.
///
/// - For `TSql`, splits on standalone line-anchored `GO` (case-insensitive, optionally followed by a repeat count).
/// - For `Sqlite`/`Postgres`/`Mysql`, splits on top-level `;` terminators.
/// - For `Mongo`, splits on top-level `;` outside strings, comments, and `{}`/`[]`/`()` blocks.
pub fn split_batches(sql: &str, dialect: SqlDialectKind) -> Vec<String> {
    batch_ranges(sql, dialect)
        .into_iter()
        .map(|(s, e)| sql[s..e].to_string())
        .collect()
}

/// Extracts the SQL/Mongo statement enclosing `cursor_byte` (UTF-8 char-boundary safe).
pub fn extract_statement_at_cursor(
    sql: &str,
    cursor_byte: usize,
    dialect: SqlDialectKind,
) -> Option<&str> {
    let ranges = batch_ranges(sql, dialect);
    if ranges.is_empty() {
        return None;
    }
    let mut cur = cursor_byte.min(sql.len());
    while cur > 0 && !sql.is_char_boundary(cur) {
        cur -= 1;
    }
    if let Some(&(s, e)) = ranges.iter().find(|&&(s, e)| cur >= s && cur <= e) {
        return Some(&sql[s..e]);
    }
    let chosen = ranges
        .iter()
        .rfind(|&&(s, _)| s <= cur)
        .or_else(|| ranges.first())?;
    Some(&sql[chosen.0..chosen.1])
}

fn batch_ranges(sql: &str, dialect: SqlDialectKind) -> Vec<(usize, usize)> {
    match dialect {
        SqlDialectKind::TSql => split_tsql_go_ranges(sql),
        SqlDialectKind::Sqlite | SqlDialectKind::Postgres | SqlDialectKind::Mysql => {
            split_semicolon_ranges(sql)
        }
        SqlDialectKind::Mongo => split_mongo_ranges(sql),
    }
}

fn trimmed_range(sql: &str, start: usize, end: usize) -> Option<(usize, usize)> {
    let slice = sql.get(start..end)?;
    let trimmed = slice.trim();
    if trimmed.is_empty() {
        return None;
    }
    let leading = slice.len() - slice.trim_start().len();
    let s = start + leading;
    Some((s, s + trimmed.len()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LexState {
    Normal,
    SingleQuote,
    LineComment,
    BlockComment(usize),
}

fn split_tsql_go_ranges(sql: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut batch_start = 0usize;
    let mut offset = 0usize;
    let mut state = LexState::Normal;

    for raw_line in sql.split_inclusive('\n') {
        let line_start = offset;
        offset += raw_line.len();
        let line_no_nl = raw_line.trim_end_matches(['\r', '\n']);
        if state == LexState::Normal && is_standalone_go(line_no_nl) {
            if let Some(r) = trimmed_range(sql, batch_start, line_start) {
                ranges.push(r);
            }
            batch_start = offset;
            continue;
        }
        state = advance_lex_state(state, raw_line);
    }

    if let Some(r) = trimmed_range(sql, batch_start, sql.len()) {
        ranges.push(r);
    }
    ranges
}

fn is_standalone_go(line: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.len() < 2 {
        return false;
    }
    let mut parts = trimmed.split_whitespace();
    let Some(first) = parts.next() else {
        return false;
    };
    if !first.eq_ignore_ascii_case("GO") {
        return false;
    }
    match parts.next() {
        None => true,
        Some(rest) => rest.starts_with("--") || (rest.chars().all(|c| c.is_ascii_digit()) && parts.next().is_none()),
    }
}

fn split_semicolon_ranges(sql: &str) -> Vec<(usize, usize)> {
    let bytes = sql.as_bytes();
    let mut ranges = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    let mut state = LexState::Normal;

    while i < bytes.len() {
        match state {
            LexState::Normal => {
                if bytes[i] == b'\'' {
                    state = LexState::SingleQuote;
                    i += 1;
                } else if i + 1 < bytes.len() && bytes[i] == b'-' && bytes[i + 1] == b'-' {
                    state = LexState::LineComment;
                    i += 2;
                } else if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    state = LexState::BlockComment(1);
                    i += 2;
                } else if bytes[i] == b';' {
                    if let Some(r) = trimmed_range(sql, start, i) {
                        ranges.push(r);
                    }
                    start = i + 1;
                    i += 1;
                } else {
                    i += 1;
                }
            }
            LexState::SingleQuote => {
                if bytes[i] == b'\'' {
                    if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                        i += 2;
                    } else {
                        state = LexState::Normal;
                        i += 1;
                    }
                } else {
                    i += 1;
                }
            }
            LexState::LineComment => {
                if bytes[i] == b'\n' {
                    state = LexState::Normal;
                }
                i += 1;
            }
            LexState::BlockComment(depth) => {
                if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    state = LexState::BlockComment(depth + 1);
                    i += 2;
                } else if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    state = if depth <= 1 {
                        LexState::Normal
                    } else {
                        LexState::BlockComment(depth - 1)
                    };
                    i += 2;
                } else {
                    i += 1;
                }
            }
        }
    }

    if let Some(r) = trimmed_range(sql, start, sql.len()) {
        ranges.push(r);
    }
    ranges
}

fn advance_lex_state(mut state: LexState, line: &str) -> LexState {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        match state {
            LexState::Normal => {
                if bytes[i] == b'\'' {
                    state = LexState::SingleQuote;
                    i += 1;
                } else if i + 1 < bytes.len() && bytes[i] == b'-' && bytes[i + 1] == b'-' {
                    state = LexState::LineComment;
                    i += 2;
                } else if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    state = LexState::BlockComment(1);
                    i += 2;
                } else {
                    i += 1;
                }
            }
            LexState::SingleQuote => {
                if bytes[i] == b'\'' {
                    if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                        i += 2;
                    } else {
                        state = LexState::Normal;
                        i += 1;
                    }
                } else {
                    i += 1;
                }
            }
            LexState::LineComment => {
                if bytes[i] == b'\n' {
                    state = LexState::Normal;
                }
                i += 1;
            }
            LexState::BlockComment(depth) => {
                if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    state = LexState::BlockComment(depth + 1);
                    i += 2;
                } else if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    state = if depth <= 1 {
                        LexState::Normal
                    } else {
                        LexState::BlockComment(depth - 1)
                    };
                    i += 2;
                } else {
                    i += 1;
                }
            }
        }
    }
    if matches!(state, LexState::LineComment) {
        LexState::Normal
    } else {
        state
    }
}

fn split_mongo_ranges(script: &str) -> Vec<(usize, usize)> {
    let bytes = script.as_bytes();
    let mut ranges = Vec::new();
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
        if b == b'\'' || b == b'"' || b == b'`' {
            quote = Some(b);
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
        } else if matches!(b, b'{' | b'[' | b'(') {
            depth += 1;
            i += 1;
        } else if matches!(b, b'}' | b']' | b')') {
            depth = depth.saturating_sub(1);
            i += 1;
        } else if b == b';' && depth == 0 {
            if let Some(r) = trimmed_range(script, start, i) {
                ranges.push(r);
            }
            start = i + 1;
            i += 1;
        } else {
            i += 1;
        }
    }
    if let Some(r) = trimmed_range(script, start, script.len()) {
        ranges.push(r);
    }
    ranges
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tsql_splits_on_real_go_only() {
        let script = "\
SELECT 'hello\nGO\nworld' AS txt;
/*
GO
*/
-- GO
GO
CREATE PROCEDURE dbo.usp_Ping AS SELECT 1;
go
";
        let batches = split_batches(script, SqlDialectKind::TSql);
        assert_eq!(batches.len(), 2);
        assert!(batches[0].contains("'hello\nGO\nworld'"));
        assert_eq!(batches[1], "CREATE PROCEDURE dbo.usp_Ping AS SELECT 1;");
    }

    #[test]
    fn sqlite_splits_semicolon_outside_strings_and_comments() {
        let sql = "SELECT 'a;b'; -- c;d\nSELECT 2;";
        let batches = split_batches(sql, SqlDialectKind::Sqlite);
        assert_eq!(batches, vec!["SELECT 'a;b'", "-- c;d\nSELECT 2"]);
    }

    #[test]
    fn mongo_splits_top_level_statements_only() {
        let script = r#"
// fetch active; users
db.users.find({ note: "a;b", tags: ["x", "y"] }).limit(10);
/* block ; comment */
db.orders.aggregate([{ $match: { status: "ok" } }]);
"#;
        let batches = split_batches(script, SqlDialectKind::Mongo);
        assert_eq!(batches.len(), 2);
        assert!(batches[0].contains("db.users.find"));
        assert!(batches[1].contains("db.orders.aggregate"));
    }

    #[test]
    fn extract_statement_at_cursor_selects_enclosing_batch() {
        let sql = "SELECT 'a;b' AS x;\nSELECT 'Tiếng Việt' AS v;\nSELECT 3;";
        assert_eq!(
            extract_statement_at_cursor(sql, 4, SqlDialectKind::Postgres),
            Some("SELECT 'a;b' AS x")
        );
        let pos2 = sql.find("Tiếng").expect("pos") + 1; // intentionally mid-UTF8-char!
        assert_eq!(
            extract_statement_at_cursor(sql, pos2, SqlDialectKind::Postgres),
            Some("SELECT 'Tiếng Việt' AS v")
        );
        assert_eq!(
            extract_statement_at_cursor(sql, sql.len() + 10, SqlDialectKind::Postgres),
            Some("SELECT 3")
        );
        assert_eq!(
            extract_statement_at_cursor("   \n  ", 2, SqlDialectKind::Postgres),
            None
        );

        let tsql = "SELECT 1;\nGO\nSELECT 2;\nGO";
        let pos_go2 = tsql.find("SELECT 2").expect("pos2");
        assert_eq!(
            extract_statement_at_cursor(tsql, pos_go2, SqlDialectKind::TSql),
            Some("SELECT 2;")
        );
    }
}
