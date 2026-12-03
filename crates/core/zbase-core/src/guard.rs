use crate::catalog::EnvTier;
use crate::error::DbError;
use crate::mongo_guard::{analyze_mongo_command, check_mongo_command, is_mongo_syntax};

/// Production and read-only SQL safety guard preventing accidental destructive statements.
pub struct EnvGuard;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqlRiskLevel {
    Safe,
    Caution,
    Danger,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SqlSafetyReport {
    pub level: SqlRiskLevel,
    pub warnings: Vec<String>,
    pub impact_preview_sql: Option<String>,
    pub requires_confirmation: bool,
}

impl EnvGuard {
    pub fn analyze_sql(env: EnvTier, read_only: bool, sql: &str) -> SqlSafetyReport {
        let trimmed_raw = sql.trim();
        if is_mongo_syntax(trimmed_raw) {
            return analyze_mongo_command(env, read_only, trimmed_raw);
        }
        let scrubbed = strip_sql_comments_and_strings(sql);
        let upper = scrubbed.to_ascii_uppercase();
        let trimmed = upper.trim_start();
        let mut warnings = Vec::new();
        let mut level = SqlRiskLevel::Safe;
        let mut requires_confirmation = false;

        if trimmed.is_empty() {
            return SqlSafetyReport {
                level,
                warnings,
                impact_preview_sql: None,
                requires_confirmation: false,
            };
        }

        if read_only && is_mutating_keyword(trimmed) {
            level = SqlRiskLevel::Danger;
            warnings.push("Read-Only Lock is active: DDL/DML statements are blocked.".into());
        }

        let has_drop_or_trunc = contains_word(trimmed, "TRUNCATE") || contains_word(trimmed, "DROP");
        let has_dml = contains_word(trimmed, "DELETE") || contains_word(trimmed, "UPDATE");
        let has_where = contains_word(trimmed, "WHERE");

        if has_drop_or_trunc {
            level = SqlRiskLevel::Danger;
            requires_confirmation = true;
            warnings.push("Statement contains destructive DROP or TRUNCATE operation.".into());
        }
        if has_dml && !has_where {
            level = if matches!(env, EnvTier::Staging | EnvTier::Prod) {
                SqlRiskLevel::Danger
            } else if level == SqlRiskLevel::Safe {
                SqlRiskLevel::Caution
            } else {
                level
            };
            requires_confirmation = true;
            warnings.push("UPDATE or DELETE statement is missing a WHERE filter.".into());
        } else if has_dml && has_where && matches!(env, EnvTier::Staging | EnvTier::Prod) {
            if level == SqlRiskLevel::Safe {
                level = SqlRiskLevel::Caution;
            }
            requires_confirmation = true;
            warnings.push(format!(
                "Mutating statement targets {:?} environment — verify impact before executing.",
                env
            ));
        }

        let impact_preview_sql = if has_dml {
            build_impact_preview_sql(sql)
        } else {
            None
        };

        SqlSafetyReport {
            level,
            warnings,
            impact_preview_sql,
            requires_confirmation,
        }
    }

    pub fn check_sql(env: EnvTier, read_only: bool, sql: &str) -> Result<(), DbError> {
        if sql.trim().is_empty() {
            return Err(DbError::InvalidArgument("SQL batch is empty".into()));
        }
        let trimmed_raw = sql.trim();
        if is_mongo_syntax(trimmed_raw) {
            return check_mongo_command(env, read_only, trimmed_raw);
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

fn build_impact_preview_sql(sql: &str) -> Option<String> {
    let trimmed = sql.trim().trim_end_matches(';');
    let upper = trimmed.to_ascii_uppercase();
    let from_part = if upper.starts_with("DELETE") {
        let idx = upper.find("FROM")?;
        trimmed[idx + 4..].trim()
    } else if upper.starts_with("UPDATE") {
        let after_update = trimmed[6..].trim();
        let upper_after = after_update.to_ascii_uppercase();
        let set_pos = find_word_pos(&upper_after, "SET")?;
        let table = after_update[..set_pos].trim();
        if let Some(where_pos) = find_word_pos(&upper_after, "WHERE") {
            let where_part = after_update[where_pos..].trim();
            return Some(format!("SELECT COUNT(*) AS AffectedRows FROM {table} {where_part};"));
        }
        return Some(format!("SELECT COUNT(*) AS AffectedRows FROM {table};"));
    } else {
        return None;
    };
    if from_part.is_empty() {
        None
    } else {
        Some(format!("SELECT COUNT(*) AS AffectedRows FROM {from_part};"))
    }
}

fn find_word_pos(upper: &str, word: &str) -> Option<usize> {
    let bytes = upper.as_bytes();
    let wlen = word.len();
    let mut idx = 0usize;
    while let Some(rel) = upper[idx..].find(word) {
        let pos = idx + rel;
        let left_ok = pos == 0 || !is_ident_byte(bytes[pos - 1]);
        let right_pos = pos + wlen;
        let right_ok = right_pos >= bytes.len() || !is_ident_byte(bytes[right_pos]);
        if left_ok && right_ok {
            return Some(pos);
        }
        idx = pos + wlen;
    }
    None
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

        let rep_missing = EnvGuard::analyze_sql(EnvTier::Dev, false, "DELETE FROM Invoices;");
        assert!(rep_missing.requires_confirmation);
        assert_eq!(
            rep_missing.impact_preview_sql.as_deref(),
            Some("SELECT COUNT(*) AS AffectedRows FROM Invoices;")
        );

        let rep_upd = EnvGuard::analyze_sql(
            EnvTier::Staging,
            false,
            "UPDATE dbo.Invoices SET Status = 'PAID' WHERE Id = 1;",
        );
        assert_eq!(rep_upd.level, SqlRiskLevel::Caution);
        assert!(rep_upd.requires_confirmation);
        assert_eq!(
            rep_upd.impact_preview_sql.as_deref(),
            Some("SELECT COUNT(*) AS AffectedRows FROM dbo.Invoices WHERE Id = 1;")
        );
    }

    #[test]
    fn env_guard_checks_mongo_read_only_and_prod_safety() {
        assert!(EnvGuard::check_sql(EnvTier::Prod, true, "db.users.find({ active: true })").is_ok());
        assert!(EnvGuard::check_sql(EnvTier::Prod, true, "{\"ping\": 1}").is_ok());
        assert!(EnvGuard::check_sql(EnvTier::Dev, true, "db.users.insertOne({ a: 1 })").is_err());
        assert!(EnvGuard::check_sql(EnvTier::Prod, false, "db.users.drop()").is_err());
        assert!(EnvGuard::check_sql(EnvTier::Prod, false, "db.users.deleteMany({})").is_err());
        assert!(EnvGuard::check_sql(EnvTier::Prod, false, "db.users.deleteMany({ status: 'old' })").is_ok());
        let rep = EnvGuard::analyze_sql(EnvTier::Prod, false, "db.users.deleteMany({})");
        assert_eq!(rep.level, SqlRiskLevel::Danger);
        assert!(rep.requires_confirmation);
        assert_eq!(
            EnvGuard::analyze_sql(EnvTier::Prod, true, "db.users.aggregate([{$match:{a:1}}])").level,
            SqlRiskLevel::Safe
        );
    }
}
