#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Token<'a> {
    Word(&'a str),
    Quoted(&'a str),
    LineComment(&'a str),
    BlockComment(&'a str),
    Number(&'a str),
    LParen,
    RParen,
    Comma,
    Semicolon,
    Dot,
    Op(&'a str),
}

pub(crate) fn tokenize(sql: &str) -> Vec<Token<'_>> {
    let bytes = sql.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if i + 1 < bytes.len() && b == b'-' && bytes[i + 1] == b'-' {
            let start = i;
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            out.push(Token::LineComment(&sql[start..i]));
            continue;
        }
        if i + 1 < bytes.len() && b == b'/' && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            let mut depth = 1usize;
            while i < bytes.len() && depth > 0 {
                if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            out.push(Token::BlockComment(&sql[start..i]));
            continue;
        }
        if b == b'\'' || b == b'"' || b == b'`' {
            let quote = b;
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == quote {
                    if i + 1 < bytes.len() && bytes[i + 1] == quote {
                        i += 2;
                    } else {
                        i += 1;
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            out.push(Token::Quoted(&sql[start..i]));
            continue;
        }
        if b == b'[' {
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b']' {
                    if i + 1 < bytes.len() && bytes[i + 1] == b']' {
                        i += 2;
                    } else {
                        i += 1;
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            out.push(Token::Quoted(&sql[start..i]));
            continue;
        }
        if b.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                i += 1;
            }
            out.push(Token::Number(&sql[start..i]));
            continue;
        }
        if is_word_start(b) {
            let start = i;
            i += 1;
            while i < bytes.len() && is_word_cont(bytes[i]) {
                i += 1;
            }
            out.push(Token::Word(&sql[start..i]));
            continue;
        }
        match b {
            b'(' => {
                out.push(Token::LParen);
                i += 1;
            }
            b')' => {
                out.push(Token::RParen);
                i += 1;
            }
            b',' => {
                out.push(Token::Comma);
                i += 1;
            }
            b';' => {
                out.push(Token::Semicolon);
                i += 1;
            }
            b'.' => {
                out.push(Token::Dot);
                i += 1;
            }
            _ => {
                let start = i;
                if i + 1 < bytes.len() {
                    let pair = &bytes[i..i + 2];
                    if matches!(pair, b"<=" | b">=" | b"<>" | b"!=" | b"||" | b"+=" | b"-=") {
                        i += 2;
                        out.push(Token::Op(&sql[start..i]));
                        continue;
                    }
                }
                let ch_len = sql[i..].chars().next().map(char::len_utf8).unwrap_or(1);
                i += ch_len;
                out.push(Token::Op(&sql[start..i]));
            }
        }
    }
    out
}

fn is_word_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b == b'@' || b == b'#'
}

fn is_word_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$' || b == b'@' || b == b'#'
}

pub(crate) fn is_sql_keyword(upper: &str) -> bool {
    matches!(
        upper,
        "SELECT"
            | "DISTINCT"
            | "TOP"
            | "ALL"
            | "AS"
            | "FROM"
            | "WHERE"
            | "AND"
            | "OR"
            | "NOT"
            | "IN"
            | "IS"
            | "NULL"
            | "LIKE"
            | "BETWEEN"
            | "EXISTS"
            | "CASE"
            | "WHEN"
            | "THEN"
            | "ELSE"
            | "END"
            | "INNER"
            | "LEFT"
            | "RIGHT"
            | "FULL"
            | "OUTER"
            | "CROSS"
            | "APPLY"
            | "JOIN"
            | "ON"
            | "GROUP"
            | "BY"
            | "HAVING"
            | "ORDER"
            | "ASC"
            | "DESC"
            | "LIMIT"
            | "OFFSET"
            | "UNION"
            | "INTERSECT"
            | "EXCEPT"
            | "INSERT"
            | "INTO"
            | "VALUES"
            | "UPDATE"
            | "SET"
            | "DELETE"
            | "CREATE"
            | "ALTER"
            | "DROP"
            | "TABLE"
            | "VIEW"
            | "PROCEDURE"
            | "PROC"
            | "FUNCTION"
            | "TRIGGER"
            | "INDEX"
            | "BEGIN"
            | "TRAN"
            | "TRANSACTION"
            | "COMMIT"
            | "ROLLBACK"
            | "DECLARE"
            | "EXEC"
            | "EXECUTE"
            | "RETURN"
            | "IF"
            | "WHILE"
            | "WITH"
            | "NOLOCK"
            | "GO"
            | "COALESCE"
            | "COUNT"
            | "SUM"
            | "AVG"
            | "MIN"
            | "MAX"
            | "ISNULL"
            | "NULLIF"
            | "CAST"
            | "CONVERT"
            | "OVER"
            | "PARTITION"
            | "ROW_NUMBER"
    )
}

pub(crate) fn match_multi_clause(tokens: &[Token<'_>], i: usize) -> Option<(&'static [&'static str], usize)> {
    const PATTERNS: &[&[&str]] = &[
        &["FULL", "OUTER", "JOIN"],
        &["LEFT", "OUTER", "JOIN"],
        &["RIGHT", "OUTER", "JOIN"],
        &["INNER", "JOIN"],
        &["LEFT", "JOIN"],
        &["RIGHT", "JOIN"],
        &["FULL", "JOIN"],
        &["CROSS", "JOIN"],
        &["CROSS", "APPLY"],
        &["OUTER", "APPLY"],
        &["GROUP", "BY"],
        &["ORDER", "BY"],
        &["UNION", "ALL"],
        &["INSERT", "INTO"],
        &["DELETE", "FROM"],
    ];
    for pat in PATTERNS {
        if i + pat.len() <= tokens.len()
            && pat.iter().enumerate().all(|(off, kw)| {
                matches!(tokens.get(i + off), Some(Token::Word(w)) if w.eq_ignore_ascii_case(kw))
            })
        {
            return Some((pat, pat.len()));
        }
    }
    None
}
