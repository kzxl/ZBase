use crate::lexer::{is_sql_keyword, match_multi_clause, tokenize, Token};
use crate::splitter::SqlDialectKind;

/// Configuration options for [`format_sql`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatOptions {
    pub indent_spaces: usize,
    pub uppercase_keywords: bool,
}

impl Default for FormatOptions {
    fn default() -> Self {
        Self {
            indent_spaces: 4,
            uppercase_keywords: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BlockKind {
    Begin,
    Case,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClauseKind {
    None,
    Select,
    Where,
}

struct FmtState {
    out: String,
    indent: usize,
    paren_depth: usize,
    blocks: Vec<BlockKind>,
    clause: ClauseKind,
    select_header: bool,
    awaiting_top_n: bool,
    after_dot: bool,
    prev_word_non_kw: bool,
    prev_space_paren_kw: bool,
    need_space: bool,
    at_line_start: bool,
    opts: FormatOptions,
}

impl FmtState {
    fn new(cap: usize, opts: FormatOptions) -> Self {
        Self {
            out: String::with_capacity(cap),
            indent: 0,
            paren_depth: 0,
            blocks: Vec::new(),
            clause: ClauseKind::None,
            select_header: false,
            awaiting_top_n: false,
            after_dot: false,
            prev_word_non_kw: false,
            prev_space_paren_kw: false,
            need_space: false,
            at_line_start: true,
            opts,
        }
    }

    fn newline(&mut self, level: usize) {
        while self.out.ends_with(' ') {
            self.out.pop();
        }
        if !self.out.is_empty() && !self.out.ends_with('\n') {
            self.out.push('\n');
        }
        for _ in 0..(level * self.opts.indent_spaces) {
            self.out.push(' ');
        }
        self.at_line_start = true;
        self.need_space = false;
    }

    fn space_if_needed(&mut self) {
        if self.need_space && !self.at_line_start {
            self.out.push(' ');
        }
    }

    fn push_kw(&mut self, raw: &str) {
        if self.opts.uppercase_keywords {
            for ch in raw.chars() {
                for up in ch.to_uppercase() {
                    self.out.push(up);
                }
            }
        } else {
            self.out.push_str(raw);
        }
    }

    fn reset_word_flags(&mut self) {
        self.after_dot = false;
        self.prev_word_non_kw = false;
        self.prev_space_paren_kw = false;
    }
}

/// Formats SQL/T-SQL statements with consistent keyword casing, clause line breaks, and indentation.
pub fn format_sql(sql: &str, dialect: SqlDialectKind, opts: &FormatOptions) -> String {
    if dialect == SqlDialectKind::Mongo {
        return crate::mongo_format::format_mongo_query(sql, opts.indent_spaces);
    }
    let tokens = tokenize(sql);
    if tokens.is_empty() {
        return String::new();
    }
    let mut st = FmtState::new(sql.len() + sql.len() / 8, *opts);
    let mut i = 0usize;

    while i < tokens.len() {
        if st.paren_depth == 0 {
            if let Some((phrase, consumed)) = match_multi_clause(&tokens, i) {
                if !st.at_line_start {
                    st.newline(st.indent);
                }
                for (k, raw_kw) in phrase.iter().enumerate() {
                    if k > 0 {
                        st.out.push(' ');
                    }
                    st.push_kw(raw_kw);
                }
                st.at_line_start = false;
                st.need_space = true;
                st.reset_word_flags();
                st.prev_space_paren_kw = matches!(phrase.last().copied(), Some("FROM" | "ON"));
                st.select_header = false;
                st.awaiting_top_n = false;
                st.clause = if phrase[0].eq_ignore_ascii_case("HAVING") {
                    ClauseKind::Where
                } else {
                    ClauseKind::None
                };
                i += consumed;
                continue;
            }
        }

        match tokens[i] {
            Token::LineComment(c) => {
                if !st.at_line_start && !st.out.ends_with(' ') {
                    st.out.push(' ');
                }
                st.out.push_str(c.trim_end());
                st.newline(st.indent);
                st.reset_word_flags();
            }
            Token::BlockComment(c) => {
                st.space_if_needed();
                st.out.push_str(c);
                st.at_line_start = false;
                st.need_space = true;
                st.reset_word_flags();
            }
            Token::Dot => {
                st.out.push('.');
                st.at_line_start = false;
                st.need_space = false;
                st.after_dot = true;
                st.prev_word_non_kw = false;
                st.prev_space_paren_kw = false;
            }
            Token::Comma => {
                st.out.push(',');
                st.at_line_start = false;
                st.reset_word_flags();
                if st.paren_depth == 0 && st.clause == ClauseKind::Select {
                    st.select_header = false;
                    st.newline(st.indent + 1);
                } else {
                    st.need_space = true;
                }
            }
            Token::Semicolon => {
                while st.out.ends_with(' ') {
                    st.out.pop();
                }
                st.out.push(';');
                st.clause = ClauseKind::None;
                st.select_header = false;
                st.awaiting_top_n = false;
                st.reset_word_flags();
                if st.paren_depth == 0 && i + 1 < tokens.len() {
                    if matches!(tokens.get(i + 1), Some(Token::LineComment(_))) {
                        st.at_line_start = false;
                        st.need_space = true;
                    } else {
                        st.newline(st.indent);
                    }
                } else {
                    st.at_line_start = false;
                    st.need_space = true;
                }
            }
            Token::LParen => {
                if (st.prev_space_paren_kw || !st.prev_word_non_kw) && st.need_space && !st.at_line_start {
                    st.out.push(' ');
                }
                st.out.push('(');
                st.paren_depth += 1;
                st.at_line_start = false;
                st.need_space = false;
                st.reset_word_flags();
            }
            Token::RParen => {
                while st.out.ends_with(' ') {
                    st.out.pop();
                }
                st.out.push(')');
                st.paren_depth = st.paren_depth.saturating_sub(1);
                st.at_line_start = false;
                st.need_space = true;
                st.after_dot = false;
                st.prev_word_non_kw = true;
                st.prev_space_paren_kw = false;
                if st.paren_depth == 0 && st.awaiting_top_n {
                    st.awaiting_top_n = false;
                    st.select_header = false;
                    st.newline(st.indent + 1);
                }
            }
            Token::Quoted(q) | Token::Number(q) => {
                st.space_if_needed();
                st.out.push_str(q);
                st.at_line_start = false;
                st.need_space = true;
                st.after_dot = false;
                st.prev_word_non_kw = true;
                st.prev_space_paren_kw = false;
                if st.paren_depth == 0 && st.awaiting_top_n {
                    st.awaiting_top_n = false;
                    st.select_header = false;
                    st.newline(st.indent + 1);
                }
            }
            Token::Op(op) => {
                let unary = is_unary_op(op, i, &tokens);
                st.space_if_needed();
                st.out.push_str(op);
                st.at_line_start = false;
                st.need_space = !unary;
                st.reset_word_flags();
            }
            Token::Word(w) => {
                format_word(&mut st, &tokens, i, w, dialect);
            }
        }
        i += 1;
    }

    while st.out.ends_with([' ', '\n']) {
        st.out.pop();
    }
    st.out
}

fn format_word(
    st: &mut FmtState,
    tokens: &[Token<'_>],
    i: usize,
    w: &str,
    dialect: SqlDialectKind,
) {
    let upper = w.to_ascii_uppercase();
    let is_var = w.starts_with('@') || w.starts_with('#');
    let is_kw = !st.after_dot && !is_var && is_sql_keyword(&upper);

    if dialect == SqlDialectKind::TSql && st.paren_depth == 0 && !st.after_dot && upper == "GO" {
        if !st.at_line_start {
            st.newline(0);
        }
        st.push_kw(w);
        st.clause = ClauseKind::None;
        st.select_header = false;
        st.awaiting_top_n = false;
        if i + 1 < tokens.len() {
            st.newline(st.indent);
        } else {
            st.at_line_start = false;
            st.need_space = false;
        }
        st.reset_word_flags();
        return;
    }

    if is_kw && upper == "CASE" {
        st.blocks.push(BlockKind::Case);
    } else if is_kw && upper == "BEGIN" {
        let is_tran = matches!(
            tokens.get(i + 1),
            Some(Token::Word(nw)) if nw.eq_ignore_ascii_case("TRAN") || nw.eq_ignore_ascii_case("TRANSACTION")
        );
        if !is_tran {
            if st.paren_depth == 0 && !st.at_line_start {
                st.newline(st.indent);
            } else {
                st.space_if_needed();
            }
            st.push_kw(w);
            st.blocks.push(BlockKind::Begin);
            st.indent += 1;
            st.clause = ClauseKind::None;
            st.select_header = false;
            st.newline(st.indent);
            st.reset_word_flags();
            return;
        }
    } else if is_kw && upper == "END" {
        if let Some(BlockKind::Begin) = st.blocks.pop() {
            st.indent = st.indent.saturating_sub(1);
            if st.paren_depth == 0 && !st.at_line_start {
                st.newline(st.indent);
            } else {
                st.space_if_needed();
            }
            st.push_kw(w);
            st.clause = ClauseKind::None;
            st.select_header = false;
            st.at_line_start = false;
            st.need_space = true;
            st.reset_word_flags();
            return;
        }
    }

    if st.paren_depth == 0 && is_kw {
        match upper.as_str() {
            "SELECT" => {
                if !st.at_line_start {
                    st.newline(st.indent);
                }
                st.push_kw(w);
                st.clause = ClauseKind::Select;
                st.select_header = true;
                st.awaiting_top_n = false;
                let keep_hdr = matches!(
                    tokens.get(i + 1),
                    Some(Token::Word(nw))
                        if nw.eq_ignore_ascii_case("DISTINCT")
                            || nw.eq_ignore_ascii_case("ALL")
                            || nw.eq_ignore_ascii_case("TOP")
                );
                if keep_hdr {
                    st.at_line_start = false;
                    st.need_space = true;
                } else if i + 1 < tokens.len() {
                    st.newline(st.indent + 1);
                }
                st.reset_word_flags();
                return;
            }
            "DISTINCT" | "ALL" if st.clause == ClauseKind::Select && st.select_header => {
                st.space_if_needed();
                st.push_kw(w);
                if matches!(tokens.get(i + 1), Some(Token::Word(nw)) if nw.eq_ignore_ascii_case("TOP")) {
                    st.at_line_start = false;
                    st.need_space = true;
                } else {
                    st.newline(st.indent + 1);
                    st.select_header = false;
                }
                st.reset_word_flags();
                return;
            }
            "TOP" if st.clause == ClauseKind::Select && st.select_header => {
                st.space_if_needed();
                st.push_kw(w);
                st.awaiting_top_n = true;
                st.at_line_start = false;
                st.need_space = true;
                st.reset_word_flags();
                return;
            }
            "FROM" | "WHERE" | "HAVING" | "VALUES" | "UPDATE" | "SET" | "JOIN" | "LIMIT"
            | "OFFSET" | "UNION" | "INTERSECT" | "EXCEPT" => {
                if !st.at_line_start {
                    st.newline(st.indent);
                }
                st.push_kw(w);
                st.clause = if upper == "WHERE" || upper == "HAVING" {
                    ClauseKind::Where
                } else {
                    ClauseKind::None
                };
                st.select_header = false;
                st.awaiting_top_n = false;
                st.at_line_start = false;
                st.need_space = true;
                st.reset_word_flags();
                st.prev_space_paren_kw = matches!(upper.as_str(), "FROM" | "WHERE" | "VALUES");
                return;
            }
            "AND" | "OR" if st.clause == ClauseKind::Where => {
                if !st.at_line_start {
                    st.newline(st.indent + 1);
                }
                st.push_kw(w);
                st.at_line_start = false;
                st.need_space = true;
                st.reset_word_flags();
                st.prev_space_paren_kw = true;
                return;
            }
            _ => {}
        }
    }

    st.space_if_needed();
    if is_kw {
        st.push_kw(w);
        st.prev_word_non_kw = matches!(tokens.get(i + 1), Some(Token::LParen))
            && !matches!(
                upper.as_str(),
                "IN" | "VALUES" | "EXISTS" | "AND" | "OR" | "NOT" | "WHERE" | "ON" | "AS" | "FROM"
            );
        st.prev_space_paren_kw = matches!(
            upper.as_str(),
            "IN" | "VALUES" | "EXISTS" | "AND" | "OR" | "NOT" | "WHERE" | "ON" | "AS" | "FROM"
        );
    } else {
        st.out.push_str(w);
        st.prev_word_non_kw = true;
        st.prev_space_paren_kw = false;
    }
    st.at_line_start = false;
    st.need_space = true;
    st.after_dot = false;
}
fn is_unary_op(op: &str, idx: usize, tokens: &[Token<'_>]) -> bool {
    if op != "-" && op != "+" {
        return false;
    }
    match idx.checked_sub(1).and_then(|p| tokens.get(p)) {
        None | Some(Token::LParen | Token::Comma | Token::Op(_) | Token::Semicolon) => true,
        Some(Token::Word(w)) => is_sql_keyword(&w.to_ascii_uppercase()),
        _ => false,
    }
}

#[cfg(test)]
#[path = "formatter_tests.rs"]
mod tests;
