#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqlDialectKind {
    TSql,
    Sqlite,
    Postgres,
    Mysql,
}

/// Splits a SQL script into executable batches respecting string literals and comments.
///
/// - For `TSql`, splits on standalone line-anchored `GO` (case-insensitive, optionally followed by a repeat count).
/// - For `Sqlite`/`Postgres`/`Mysql`, splits on top-level `;` terminators.
pub fn split_batches(sql: &str, dialect: SqlDialectKind) -> Vec<String> {
    match dialect {
        SqlDialectKind::TSql => split_tsql_go(sql),
        SqlDialectKind::Sqlite | SqlDialectKind::Postgres | SqlDialectKind::Mysql => {
            split_semicolon(sql)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LexState {
    Normal,
    SingleQuote,
    LineComment,
    BlockComment(usize),
}

fn split_tsql_go(sql: &str) -> Vec<String> {
    let mut batches = Vec::new();
    let mut current = String::new();
    let mut state = LexState::Normal;

    for raw_line in sql.split_inclusive('\n') {
        let line_no_nl = raw_line.trim_end_matches(['\r', '\n']);
        if state == LexState::Normal && is_standalone_go(line_no_nl) {
            let trimmed = current.trim();
            if !trimmed.is_empty() {
                batches.push(trimmed.to_string());
            }
            current.clear();
            continue;
        }
        state = advance_lex_state(state, raw_line);
        current.push_str(raw_line);
    }

    let trimmed = current.trim();
    if !trimmed.is_empty() {
        batches.push(trimmed.to_string());
    }
    batches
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

fn split_semicolon(sql: &str) -> Vec<String> {
    let bytes = sql.as_bytes();
    let mut batches = Vec::new();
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
                    let chunk = sql[start..i].trim();
                    if !chunk.is_empty() {
                        batches.push(chunk.to_string());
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

    let tail = sql[start..].trim();
    if !tail.is_empty() {
        batches.push(tail.to_string());
    }
    batches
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
}
