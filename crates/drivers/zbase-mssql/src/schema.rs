use crate::session::MssqlSession;
use zbase_core::{DbError, TableColumnInfo, TableForeignKeyInfo, TableIndexInfo, TableSchemaInfo};

pub(crate) fn escape_tsql_literal(raw: &str) -> String {
    raw.replace('\'', "''")
}

pub(crate) fn build_table_columns_sql(schema: &str, table: &str) -> String {
    let esc_schema = escape_tsql_literal(schema);
    let esc_table = escape_tsql_literal(table);
    format!(
        "SELECT c.name AS col_name,
       CASE
           WHEN TYPE_NAME(c.user_type_id) IN ('nvarchar', 'nchar') THEN
               TYPE_NAME(c.user_type_id) + CASE WHEN c.max_length = -1 THEN '(MAX)' ELSE '(' + CAST(c.max_length / 2 AS VARCHAR(12)) + ')' END
           WHEN TYPE_NAME(c.user_type_id) IN ('varchar', 'char', 'varbinary', 'binary') THEN
               TYPE_NAME(c.user_type_id) + CASE WHEN c.max_length = -1 THEN '(MAX)' ELSE '(' + CAST(c.max_length AS VARCHAR(12)) + ')' END
           WHEN TYPE_NAME(c.user_type_id) IN ('decimal', 'numeric') THEN
               TYPE_NAME(c.user_type_id) + '(' + CAST(c.precision AS VARCHAR(12)) + ',' + CAST(c.scale AS VARCHAR(12)) + ')'
           ELSE TYPE_NAME(c.user_type_id)
       END AS sql_type,
       c.is_nullable,
       CAST(CASE WHEN pk.column_id IS NOT NULL THEN 1 ELSE 0 END AS BIT) AS is_pk,
       COALESCE(dc.definition, '') AS default_expr
FROM sys.columns c
INNER JOIN sys.objects o ON c.object_id = o.object_id
INNER JOIN sys.schemas s ON o.schema_id = s.schema_id
LEFT JOIN sys.default_constraints dc ON c.default_object_id = dc.object_id
LEFT JOIN (
    SELECT ic.object_id, ic.column_id
    FROM sys.indexes i
    INNER JOIN sys.index_columns ic
        ON i.object_id = ic.object_id AND i.index_id = ic.index_id
    WHERE i.is_primary_key = 1
) pk ON pk.object_id = c.object_id AND pk.column_id = c.column_id
WHERE o.type IN ('U', 'V')
  AND s.name = N'{esc_schema}'
  AND o.name = N'{esc_table}'
ORDER BY c.column_id;"
    )
}

pub(crate) fn build_table_indexes_sql(schema: &str, table: &str) -> String {
    let esc_schema = escape_tsql_literal(schema);
    let esc_table = escape_tsql_literal(table);
    format!(
        "SELECT i.name AS index_name,
       i.is_unique,
       i.is_primary_key,
       c.name AS col_name
FROM sys.indexes i
INNER JOIN sys.objects o ON i.object_id = o.object_id
INNER JOIN sys.schemas s ON o.schema_id = s.schema_id
INNER JOIN sys.index_columns ic
    ON i.object_id = ic.object_id AND i.index_id = ic.index_id
INNER JOIN sys.columns c
    ON ic.object_id = c.object_id AND ic.column_id = c.column_id
WHERE o.type IN ('U', 'V')
  AND s.name = N'{esc_schema}'
  AND o.name = N'{esc_table}'
  AND i.name IS NOT NULL
  AND ic.is_included_column = 0
ORDER BY i.is_primary_key DESC, i.name, ic.key_ordinal;"
    )
}

pub(crate) fn inspect_mssql_table(
    sess: &MssqlSession,
    schema: &str,
    table: &str,
) -> Result<TableSchemaInfo, DbError> {
    let clean_schema = if schema.trim().is_empty() {
        "dbo"
    } else {
        schema.trim()
    };
    let clean_table = table.trim();
    if clean_table.is_empty() {
        return Err(DbError::InvalidArgument("table name cannot be empty".into()));
    }

    let col_sets = sess.run_raw_query(&build_table_columns_sql(clean_schema, clean_table), 0)?;
    let Some((col_rs, _)) = col_sets.first() else {
        return Err(DbError::Query(format!(
            "table or view '{clean_schema}.{clean_table}' not found"
        )));
    };
    if col_rs.row_count() == 0 {
        return Err(DbError::Query(format!(
            "table or view '{clean_schema}.{clean_table}' not found"
        )));
    }

    let mut columns = Vec::with_capacity(col_rs.row_count());
    for r in 0..col_rs.row_count() {
        let name = col_rs.format_cell(r, 0).into_owned();
        let sql_type = col_rs.format_cell(r, 1).into_owned();
        let nullable = col_rs.format_cell(r, 2) == "true";
        let is_primary_key = col_rs.format_cell(r, 3) == "true";
        let dflt_raw = col_rs.format_cell(r, 4);
        let default_expr = if dflt_raw.is_empty() || dflt_raw == "NULL" {
            None
        } else {
            Some(dflt_raw.into_owned())
        };
        columns.push(TableColumnInfo {
            name,
            sql_type,
            nullable,
            is_primary_key,
            default_expr,
        });
    }

    let idx_sets = sess.run_raw_query(&build_table_indexes_sql(clean_schema, clean_table), 0)?;
    let mut indexes: Vec<TableIndexInfo> = Vec::new();
    if let Some((idx_rs, _)) = idx_sets.first() {
        for r in 0..idx_rs.row_count() {
            let idx_name = idx_rs.format_cell(r, 0).into_owned();
            let is_unique = idx_rs.format_cell(r, 1) == "true";
            let is_primary_key = idx_rs.format_cell(r, 2) == "true";
            let col_name = idx_rs.format_cell(r, 3).into_owned();
            if let Some(existing) = indexes.iter_mut().find(|i| i.name == idx_name) {
                existing.columns.push(col_name);
            } else {
                indexes.push(TableIndexInfo {
                    name: idx_name,
                    is_unique,
                    is_primary_key,
                    columns: vec![col_name],
                });
            }
        }
    }

    let esc_s = escape_tsql_literal(clean_schema);
    let esc_t = escape_tsql_literal(clean_table);
    let fk_sql = format!(
        "SELECT fk.name AS fk_name,
                c1.name AS col_name,
                rs.name AS ref_schema,
                ro.name AS ref_table,
                c2.name AS ref_col
         FROM sys.foreign_keys fk
         INNER JOIN sys.foreign_key_columns fkc ON fk.object_id = fkc.constraint_object_id
         INNER JOIN sys.objects o ON fkc.parent_object_id = o.object_id
         INNER JOIN sys.schemas s ON o.schema_id = s.schema_id
         INNER JOIN sys.columns c1 ON o.object_id = c1.object_id AND fkc.parent_column_id = c1.column_id
         INNER JOIN sys.objects ro ON fkc.referenced_object_id = ro.object_id
         INNER JOIN sys.schemas rs ON ro.schema_id = rs.schema_id
         INNER JOIN sys.columns c2 ON ro.object_id = c2.object_id AND fkc.referenced_column_id = c2.column_id
         WHERE s.name = N'{esc_s}' AND o.name = N'{esc_t}'
         ORDER BY fk.name, fkc.constraint_column_id;"
    );
    let mut foreign_keys = Vec::new();
    if let Ok(fk_sets) = sess.run_raw_query(&fk_sql, 0) {
        if let Some((fk_rs, _)) = fk_sets.first() {
            for r in 0..fk_rs.row_count() {
                foreign_keys.push(TableForeignKeyInfo {
                    name: fk_rs.format_cell(r, 0).into_owned(),
                    column: fk_rs.format_cell(r, 1).into_owned(),
                    ref_schema: fk_rs.format_cell(r, 2).into_owned(),
                    ref_table: fk_rs.format_cell(r, 3).into_owned(),
                    ref_column: fk_rs.format_cell(r, 4).into_owned(),
                });
            }
        }
    }

    Ok(TableSchemaInfo {
        schema: clean_schema.to_string(),
        name: clean_table.to_string(),
        columns,
        indexes,
        foreign_keys,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_sql2012_compatible_schema_queries_and_escapes_quotes() {
        assert_eq!(escape_tsql_literal("O'Hare"), "O''Hare");
        let col_sql = build_table_columns_sql("dbo", "O'Hare");
        assert!(col_sql.contains("N'O''Hare'"));
        assert!(col_sql.contains("(MAX)"));
        assert!(!col_sql.contains("STRING_AGG"));

        let idx_sql = build_table_indexes_sql("dbo", "Invoices");
        assert!(!idx_sql.contains("STRING_AGG"));
        assert!(idx_sql.contains("ic.is_included_column = 0"));
    }
}
