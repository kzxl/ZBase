use crate::session::MysqlSession;
use zbase_core::{DbError, TableColumnInfo, TableForeignKeyInfo, TableIndexInfo, TableSchemaInfo};

pub(crate) fn inspect_mysql_table(
    sess: &MysqlSession,
    schema: &str,
    table: &str,
) -> Result<TableSchemaInfo, DbError> {
    let target_schema = if schema.trim().is_empty() {
        if sess.profile.database.trim().is_empty() {
            "mysql"
        } else {
            sess.profile.database.trim()
        }
    } else {
        schema.trim()
    };
    let sch_esc = escape_mysql_literal(target_schema);
    let tbl_esc = escape_mysql_literal(table.trim());

    let cols_sql = format!(
        "SELECT
            COLUMN_NAME,
            COLUMN_TYPE,
            IS_NULLABLE,
            COLUMN_KEY,
            COLUMN_DEFAULT
        FROM information_schema.columns
        WHERE TABLE_SCHEMA = '{sch_esc}'
          AND TABLE_NAME = '{tbl_esc}'
        ORDER BY ORDINAL_POSITION;"
    );

    let cols_sets = sess.run_raw_query(&cols_sql, 0)?;
    let mut columns = Vec::new();
    if let Some((rs, _)) = cols_sets.first() {
        for r in 0..rs.row_count() {
            columns.push(TableColumnInfo {
                name: rs.format_cell(r, 0).into_owned(),
                sql_type: rs.format_cell(r, 1).into_owned(),
                nullable: rs.format_cell(r, 2).eq_ignore_ascii_case("YES"),
                is_primary_key: rs.format_cell(r, 3).eq_ignore_ascii_case("PRI"),
                default_expr: if rs.is_null(r, 4) {
                    None
                } else {
                    Some(rs.format_cell(r, 4).into_owned())
                },
            });
        }
    }

    let idx_sql = format!(
        "SELECT
            INDEX_NAME,
            NON_UNIQUE,
            GROUP_CONCAT(COLUMN_NAME ORDER BY SEQ_IN_INDEX SEPARATOR ',') AS cols
        FROM information_schema.statistics
        WHERE TABLE_SCHEMA = '{sch_esc}'
          AND TABLE_NAME = '{tbl_esc}'
        GROUP BY INDEX_NAME, NON_UNIQUE
        ORDER BY (INDEX_NAME = 'PRIMARY') DESC, INDEX_NAME;"
    );

    let idx_sets = sess.run_raw_query(&idx_sql, 0)?;
    let mut indexes = Vec::new();
    if let Some((rs, _)) = idx_sets.first() {
        for r in 0..rs.row_count() {
            let idx_name = rs.format_cell(r, 0).into_owned();
            let non_unique = rs.format_cell(r, 1) != "0";
            let cols_raw = rs.format_cell(r, 2);
            let cols = cols_raw
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            indexes.push(TableIndexInfo {
                is_primary_key: idx_name.eq_ignore_ascii_case("PRIMARY"),
                name: idx_name,
                is_unique: !non_unique,
                columns: cols,
            });
        }
    }

    let fk_sql = format!(
        "SELECT
            CONSTRAINT_NAME,
            COLUMN_NAME,
            REFERENCED_TABLE_SCHEMA,
            REFERENCED_TABLE_NAME,
            REFERENCED_COLUMN_NAME
        FROM information_schema.key_column_usage
        WHERE TABLE_SCHEMA = '{sch_esc}'
          AND TABLE_NAME = '{tbl_esc}'
          AND REFERENCED_TABLE_NAME IS NOT NULL
        ORDER BY CONSTRAINT_NAME, ORDINAL_POSITION;"
    );
    let mut foreign_keys = Vec::new();
    if let Ok(fk_sets) = sess.run_raw_query(&fk_sql, 0) {
        if let Some((rs, _)) = fk_sets.first() {
            for r in 0..rs.row_count() {
                foreign_keys.push(TableForeignKeyInfo {
                    name: rs.format_cell(r, 0).into_owned(),
                    column: rs.format_cell(r, 1).into_owned(),
                    ref_schema: rs.format_cell(r, 2).into_owned(),
                    ref_table: rs.format_cell(r, 3).into_owned(),
                    ref_column: rs.format_cell(r, 4).into_owned(),
                });
            }
        }
    }

    Ok(TableSchemaInfo {
        schema: target_schema.to_string(),
        name: table.trim().to_string(),
        columns,
        indexes,
        foreign_keys,
    })
}

pub(crate) fn escape_mysql_literal(raw: &str) -> String {
    raw.replace('\\', "\\\\").replace('\'', "''")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_mysql_literals_safely() {
        assert_eq!(escape_mysql_literal("o'malley"), "o''malley");
        assert_eq!(escape_mysql_literal("a\\b"), "a\\\\b");
    }
}
