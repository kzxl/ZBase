use crate::catalog::EnvTier;
use crate::error::DbError;

/// Production and read-only SQL safety guard preventing accidental destructive statements.
pub struct EnvGuard;

impl EnvGuard {
    pub fn check_sql(env: EnvTier, read_only: bool, sql: &str) -> Result<(), DbError> {
        if sql.trim().is_empty() {
            return Err(DbError::InvalidArgument("SQL batch is empty".into()));
        }
        let scrubbed = strip_sql_comments_and_strings(sql);
        let upper = scrubbed.to_ascii_uppercase();
        let trimmed = upper.trim_start();
        if trimmed.is_empty() {
            return Err(DbError::InvalidArgument("SQL batch is empty".into()));
        }

        if read_only && is_mutating_keyword(trimmed) {
            return Err(DbError::GuardBlocked(
                "read-only connection blocks DDL/DML statements".into(),
            ));
        }

        if env == EnvTier::Prod {
            if contains_word(trimmed, "TRUNCATE") || contains_word(trimmed, "DROP") {
                return Err(DbError::GuardBlocked(
                    "PROD guard blocks DROP/TRUNCATE statements without explicit override".into(),
                ));
            }
            if (contains_word(trimmed, "DELETE") || contains_word(trimmed, "UPDATE"))
                && !contains_word(trimmed, "WHERE")
            {
                return Err(DbError::GuardBlocked(
                    "PROD guard blocks DELETE/UPDATE without a WHERE clause".into(),
                ));
            }
        }
        Ok(())
    }
}

fn strip_sql_comments_and_strings(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len());
    let mut chars = sql.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '-' && chars.peek() == Some(&'-') {
            chars.next();
            out.push(' ');
            for c in chars.by_ref() {
                if c == '\n' {
                    out.push('\n');
                    break;
                }
            }
        } else if ch == '/' && chars.peek() == Some(&'*') {
            chars.next();
            out.push(' ');
            while let Some(c) = chars.next() {
                if c == '*' && chars.peek() == Some(&'/') {
                    chars.next();
                    break;
                }
            }
        } else if ch == '\'' {
            out.push(' ');
            while let Some(c) = chars.next() {
                if c == '\'' {
                    if chars.peek() == Some(&'\'') {
                        chars.next();
                    } else {
                        break;
                    }
                }
            }
        } else {
            out.push(ch);
        }
    }

    out
}

fn is_mutating_keyword(upper: &str) -> bool {
    const MUTATING: &[&str] = &[
        "INSERT", "UPDATE", "DELETE", "DROP", "ALTER", "CREATE", "TRUNCATE", "MERGE", "EXEC",
    ];
    MUTATING.iter().any(|kw| contains_word(upper, kw))
}

fn contains_word(haystack: &str, word: &str) -> bool {
    let bytes = haystack.as_bytes();
    let wlen = word.len();
    let mut idx = 0usize;
    while let Some(rel) = haystack[idx..].find(word) {
        let pos = idx + rel;
        let left_ok = pos == 0 || !is_ident_byte(bytes[pos - 1]);
        let right_pos = pos + wlen;
        let right_ok = right_pos >= bytes.len() || !is_ident_byte(bytes[right_pos]);
        if left_ok && right_ok {
            return true;
        }
        idx = pos + wlen;
    }
    false
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_guard_blocks_dangerous_prod_and_readonly_queries() {
        assert!(EnvGuard::check_sql(EnvTier::Dev, false, "DROP TABLE dbo.Orders").is_ok());
        assert!(EnvGuard::check_sql(EnvTier::Prod, false, "DROP TABLE dbo.Orders").is_err());
        assert!(EnvGuard::check_sql(EnvTier::Prod, false, "DELETE FROM dbo.Orders").is_err());
        assert!(
            EnvGuard::check_sql(EnvTier::Prod, false, "DELETE FROM dbo.Orders WHERE Id = 1")
                .is_ok()
        );
        assert!(EnvGuard::check_sql(EnvTier::Dev, true, "SELECT * FROM dbo.Orders").is_ok());
        assert!(EnvGuard::check_sql(EnvTier::Dev, true, "UPDATE dbo.Orders SET X = 1").is_err());
        assert!(
            EnvGuard::check_sql(
                EnvTier::Dev,
                true,
                "SELECT * FROM Logs WHERE Action = 'INSERT' -- update later"
            )
            .is_ok()
        );
        assert!(
            EnvGuard::check_sql(EnvTier::Prod, false, "DELETE FROM Orders -- WHERE id = 1")
                .is_err()
        );
        assert!(
            EnvGuard::check_sql(EnvTier::Prod, false, "/* note */ DROP TABLE Users").is_err()
        );
        assert!(
            EnvGuard::check_sql(EnvTier::Dev, true, "/* note */ DROP TABLE Users").is_err()
        );
    }
}
