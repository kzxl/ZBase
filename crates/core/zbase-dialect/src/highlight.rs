#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqlHighlightKind {
    Keyword,
    Function,
    String,
    Number,
    Comment,
    Param,
    Identifier,
    Operator,
    Plain,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HighlightSpan {
    pub start: usize,
    pub end: usize,
    pub kind: SqlHighlightKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineState {
    Normal,
    SingleQuote,
    BlockComment(usize),
}

/// Tokenizes SQL into per-line contiguous byte-offset highlight spans, preserving multi-line comments and strings.
pub fn highlight_sql_lines(sql: &str) -> Vec<Vec<HighlightSpan>> {
    let mut state = LineState::Normal;
    let mut lines_out = Vec::new();
    for line in sql.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let (spans, next_state) = highlight_single_line(line, state);
        state = next_state;
        lines_out.push(spans);
    }
    lines_out
}

fn highlight_single_line(line: &str, mut state: LineState) -> (Vec<HighlightSpan>, LineState) {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut spans: Vec<HighlightSpan> = Vec::new();
    let mut i = 0usize;
    let mut after_dot = false;

    while i < len {
        match state {
            LineState::BlockComment(depth) => {
                let start = i;
                while i < len {
                    if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                        state = LineState::BlockComment(depth + 1);
                        i += 2;
                        return continue_line(line, start, i, SqlHighlightKind::Comment, state, spans);
                    } else if i + 1 < len && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                        i += 2;
                        state = if depth <= 1 {
                            LineState::Normal
                        } else {
                            LineState::BlockComment(depth - 1)
                        };
                        break;
                    } else {
                        i += 1;
                    }
                }
                push_span(&mut spans, start, i, SqlHighlightKind::Comment);
                after_dot = false;
            }
            LineState::SingleQuote => {
                let start = i;
                while i < len {
                    if bytes[i] == b'\'' {
                        if i + 1 < len && bytes[i + 1] == b'\'' {
                            i += 2;
                        } else {
                            i += 1;
                            state = LineState::Normal;
                            break;
                        }
                    } else {
                        i += 1;
                    }
                }
                push_span(&mut spans, start, i, SqlHighlightKind::String);
                after_dot = false;
            }
            LineState::Normal => {
                let b = bytes[i];
                if b.is_ascii_whitespace() {
                    let start = i;
                    while i < len && bytes[i].is_ascii_whitespace() {
                        i += 1;
                    }
                    push_span(&mut spans, start, i, SqlHighlightKind::Plain);
                } else if i + 1 < len && b == b'-' && bytes[i + 1] == b'-' {
                    push_span(&mut spans, i, len, SqlHighlightKind::Comment);
                    i = len;
                    after_dot = false;
                } else if i + 1 < len && b == b'/' && bytes[i + 1] == b'*' {
                    let start = i;
                    i += 2;
                    let mut depth = 1usize;
                    while i < len && depth > 0 {
                        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                            depth += 1;
                            i += 2;
                        } else if i + 1 < len && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                            depth -= 1;
                            i += 2;
                        } else {
                            i += 1;
                        }
                    }
                    state = if depth > 0 {
                        LineState::BlockComment(depth)
                    } else {
                        LineState::Normal
                    };
                    push_span(&mut spans, start, i, SqlHighlightKind::Comment);
                    after_dot = false;
                } else if b == b'\'' || ((b == b'N' || b == b'n') && i + 1 < len && bytes[i + 1] == b'\'') {
                    let start = i;
                    i += if b == b'\'' { 1 } else { 2 };
                    let mut closed = false;
                    while i < len {
                        if bytes[i] == b'\'' {
                            if i + 1 < len && bytes[i + 1] == b'\'' {
                                i += 2;
                            } else {
                                i += 1;
                                closed = true;
                                break;
                            }
                        } else {
                            i += 1;
                        }
                    }
                    if !closed {
                        state = LineState::SingleQuote;
                    }
                    push_span(&mut spans, start, i, SqlHighlightKind::String);
                    after_dot = false;
                } else if b == b'[' || b == b'"' || b == b'`' {
                    let start = i;
                    let close = if b == b'[' { b']' } else { b };
                    i += 1;
                    while i < len {
                        if bytes[i] == close {
                            if i + 1 < len && bytes[i + 1] == close {
                                i += 2;
                            } else {
                                i += 1;
                                break;
                            }
                        } else {
                            i += 1;
                        }
                    }
                    push_span(&mut spans, start, i, SqlHighlightKind::Identifier);
                    after_dot = false;
                } else if b.is_ascii_digit() {
                    let start = i;
                    if i + 1 < len && b == b'0' && (bytes[i + 1] == b'x' || bytes[i + 1] == b'X') {
                        i += 2;
                        while i < len && bytes[i].is_ascii_hexdigit() {
                            i += 1;
                        }
                    } else {
                        i += 1;
                        while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                            i += 1;
                        }
                    }
                    push_span(&mut spans, start, i, SqlHighlightKind::Number);
                    after_dot = false;
                } else if b == b'@' || b == b'#' {
                    let start = i;
                    i += 1;
                    while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'@') {
                        i += 1;
                    }
                    push_span(&mut spans, start, i, SqlHighlightKind::Param);
                    after_dot = false;
                } else if b.is_ascii_alphabetic() || b == b'_' {
                    let start = i;
                    i += 1;
                    while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'$') {
                        i += 1;
                    }
                    let word = &line[start..i];
                    let upper = word.to_ascii_uppercase();
                    let followed_by_paren = skip_spaces(bytes, i) < len && bytes[skip_spaces(bytes, i)] == b'(';
                    let kind = if after_dot {
                        SqlHighlightKind::Identifier
                    } else if is_function_name(&upper, followed_by_paren) {
                        SqlHighlightKind::Function
                    } else if is_keyword(&upper) {
                        SqlHighlightKind::Keyword
                    } else {
                        SqlHighlightKind::Identifier
                    };
                    push_span(&mut spans, start, i, kind);
                    after_dot = false;
                } else if !b.is_ascii() {
                    let start = i;
                    let ch_len = line[i..].chars().next().map(char::len_utf8).unwrap_or(1);
                    i += ch_len;
                    push_span(&mut spans, start, i, SqlHighlightKind::Plain);
                    after_dot = false;
                } else {
                    let start = i;
                    i += 1;
                    after_dot = b == b'.';
                    let kind = if is_operator_byte(b) {
                        SqlHighlightKind::Operator
                    } else {
                        SqlHighlightKind::Plain
                    };
                    push_span(&mut spans, start, i, kind);
                }
            }
        }
    }

    (spans, state)
}

fn continue_line(
    line: &str,
    start: usize,
    offset: usize,
    first_kind: SqlHighlightKind,
    state: LineState,
    mut spans: Vec<HighlightSpan>,
) -> (Vec<HighlightSpan>, LineState) {
    push_span(&mut spans, start, offset, first_kind);
    let (rest, next_state) = highlight_single_line(&line[offset..], state);
    for sp in rest {
        push_span(&mut spans, offset + sp.start, offset + sp.end, sp.kind);
    }
    (spans, next_state)
}

fn push_span(spans: &mut Vec<HighlightSpan>, start: usize, end: usize, kind: SqlHighlightKind) {
    if start >= end {
        return;
    }
    if let Some(last) = spans.last_mut() {
        if last.kind == kind && last.end == start {
            last.end = end;
            return;
        }
    }
    spans.push(HighlightSpan { start, end, kind });
}

fn skip_spaces(bytes: &[u8], mut i: usize) -> usize {
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    i
}

fn is_operator_byte(b: u8) -> bool {
    matches!(
        b,
        b'=' | b'<' | b'>' | b'!' | b'+' | b'-' | b'*' | b'/' | b'%' | b'|' | b'&' | b'(' | b')'
            | b',' | b';' | b'.'
    )
}

fn is_function_name(upper: &str, followed_by_paren: bool) -> bool {
    if followed_by_paren && matches!(upper, "LEFT" | "RIGHT") {
        return true;
    }
    matches!(
        upper,
        "COUNT" | "SUM" | "AVG" | "MIN" | "MAX" | "COALESCE" | "ISNULL" | "NULLIF" | "CAST"
            | "CONVERT" | "LEN" | "SUBSTRING" | "GETDATE" | "GETUTCDATE" | "DATEADD" | "DATEDIFF"
            | "ROW_NUMBER" | "RANK" | "DENSE_RANK" | "DB_NAME" | "OBJECT_ID" | "STRING_AGG"
            | "UPPER" | "LOWER" | "TRIM" | "REPLACE" | "ABS" | "ROUND"
    )
}

fn is_keyword(upper: &str) -> bool {
    matches!(
        upper,
        "SELECT" | "DISTINCT" | "TOP" | "FROM" | "WHERE" | "JOIN" | "INNER" | "LEFT" | "RIGHT"
            | "FULL" | "OUTER" | "CROSS" | "APPLY" | "ON" | "AND" | "OR" | "NOT" | "IN" | "IS"
            | "NULL" | "LIKE" | "BETWEEN" | "EXISTS" | "CASE" | "WHEN" | "THEN" | "ELSE" | "END"
            | "AS" | "GROUP" | "BY" | "HAVING" | "ORDER" | "ASC" | "DESC" | "LIMIT" | "OFFSET"
            | "UNION" | "ALL" | "INTERSECT" | "EXCEPT" | "INSERT" | "INTO" | "VALUES" | "UPDATE"
            | "SET" | "DELETE" | "MERGE" | "CREATE" | "ALTER" | "DROP" | "TRUNCATE" | "TABLE"
            | "VIEW" | "PROCEDURE" | "PROC" | "FUNCTION" | "TRIGGER" | "INDEX" | "UNIQUE"
            | "PRIMARY" | "KEY" | "FOREIGN" | "REFERENCES" | "CONSTRAINT" | "DEFAULT" | "BEGIN"
            | "TRAN" | "TRANSACTION" | "COMMIT" | "ROLLBACK" | "DECLARE" | "EXEC" | "EXECUTE"
            | "RETURN" | "IF" | "WHILE" | "WITH" | "NOLOCK" | "OVER" | "PARTITION" | "GO"
            | "EXPLAIN" | "ANALYZE" | "BUFFERS" | "FORMAT" | "JSON" | "QUERY" | "PLAN" | "TRUE"
            | "FALSE" | "OUTPUT" | "INT" | "BIGINT" | "NVARCHAR" | "VARCHAR" | "TEXT" | "DECIMAL"
            | "NUMERIC" | "BIT" | "DATETIME" | "DATETIME2" | "DATE" | "FLOAT" | "REAL" | "BLOB"
            | "BYTEA" | "BOOLEAN" | "INTEGER"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_keywords_functions_strings_numbers_comments_params_and_roundtrips() {
        let sql = "SELECT TOP 10 o.select, COUNT(*), LEFT(o.Code, 3)\nFROM dbo.Orders o\nLEFT JOIN dbo.Customers c ON c.Id = @CustId\nWHERE o.Note = N'SELECT tiếng' -- FROM comment\n/* multi\nline */";
        let lines = highlight_sql_lines(sql);
        let raw_lines: Vec<&str> = sql.split('\n').collect();
        assert_eq!(lines.len(), raw_lines.len());

        for (raw, spans) in raw_lines.iter().zip(&lines) {
            let rebuilt: String = spans.iter().map(|s| &raw[s.start..s.end]).collect();
            assert_eq!(rebuilt, *raw);
        }

        assert!(lines[0].iter().any(|s| &raw_lines[0][s.start..s.end] == "SELECT" && s.kind == SqlHighlightKind::Keyword));
        assert!(lines[0].iter().any(|s| &raw_lines[0][s.start..s.end] == "10" && s.kind == SqlHighlightKind::Number));
        assert!(lines[0].iter().any(|s| &raw_lines[0][s.start..s.end] == "select" && s.kind == SqlHighlightKind::Identifier));
        assert!(lines[0].iter().any(|s| &raw_lines[0][s.start..s.end] == "COUNT" && s.kind == SqlHighlightKind::Function));
        assert!(lines[0].iter().any(|s| &raw_lines[0][s.start..s.end] == "LEFT" && s.kind == SqlHighlightKind::Function));

        assert!(lines[2].iter().any(|s| &raw_lines[2][s.start..s.end] == "LEFT" && s.kind == SqlHighlightKind::Keyword));
        assert!(lines[2].iter().any(|s| &raw_lines[2][s.start..s.end] == "@CustId" && s.kind == SqlHighlightKind::Param));

        assert!(lines[3].iter().any(|s| &raw_lines[3][s.start..s.end] == "N'SELECT tiếng'" && s.kind == SqlHighlightKind::String));
        assert!(lines[3].iter().any(|s| &raw_lines[3][s.start..s.end] == "-- FROM comment" && s.kind == SqlHighlightKind::Comment));
        assert_eq!(lines[4][0].kind, SqlHighlightKind::Comment);
        assert_eq!(lines[5][0].kind, SqlHighlightKind::Comment);
    }
}
