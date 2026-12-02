use crate::session::PostgresSession;
use zbase_core::{DbError, TableColumnInfo, TableForeignKeyInfo, TableIndexInfo, TableSchemaInfo};

pub(crate) fn inspect_postgres_table(
    sess: &PostgresSession,
    schema: &str,
    table: &str,
) -> Result<TableSchemaInfo, DbError> {
    let sch_esc = escape_pg_literal(if schema.trim().is_empty() { "public" } else { schema.trim() });
    let tbl_esc = escape_pg_literal(table.trim());

    let cols_sql = format!(
        "SELECT
            a.attname AS column_name,
            pg_catalog.format_type(a.atttypid, a.atttypmod) AS data_type,
            NOT a.attnotnull AS is_nullable,
            COALESCE(pk.is_pk, false) AS is_pk,
            pg_catalog.pg_get_expr(ad.adbin, ad.adrelid) AS default_expr
        FROM pg_catalog.pg_attribute a
        INNER JOIN pg_catalog.pg_class c ON c.oid = a.attrelid
        INNER JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
        LEFT JOIN pg_catalog.pg_attrdef ad ON ad.adrelid = a.attrelid AND ad.adnum = a.attnum
        LEFT JOIN (
            SELECT i.indrelid, unnest(i.indkey) AS attnum, true AS is_pk
            FROM pg_catalog.pg_index i
            WHERE i.indisprimary
        ) pk ON pk.indrelid = c.oid AND pk.attnum = a.attnum
        WHERE n.nspname = '{sch_esc}'
          AND c.relname = '{tbl_esc}'
          AND a.attnum > 0
          AND NOT a.attisdropped
        ORDER BY a.attnum;"
    );

    let cols_sets = sess.run_raw_query(&cols_sql, 0)?;
    let mut columns = Vec::new();
    if let Some((rs, _)) = cols_sets.first() {
        for r in 0..rs.row_count() {
            columns.push(TableColumnInfo {
                name: rs.format_cell(r, 0).into_owned(),
                sql_type: rs.format_cell(r, 1).into_owned(),
                nullable: rs.format_cell(r, 2) == "true",
                is_primary_key: rs.format_cell(r, 3) == "true",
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
            ic.relname AS index_name,
            ix.indisunique AS is_unique,
            ix.indisprimary AS is_primary,
            string_agg(a.attname, ', ' ORDER BY ord.pos) AS columns
        FROM pg_catalog.pg_index ix
        INNER JOIN pg_catalog.pg_class tc ON tc.oid = ix.indrelid
        INNER JOIN pg_catalog.pg_namespace tn ON tn.oid = tc.relnamespace
        INNER JOIN pg_catalog.pg_class ic ON ic.oid = ix.indexrelid
        CROSS JOIN LATERAL unnest(ix.indkey) WITH ORDINALITY AS ord(attnum, pos)
        INNER JOIN pg_catalog.pg_attribute a ON a.attrelid = tc.oid AND a.attnum = ord.attnum
        WHERE tn.nspname = '{sch_esc}' AND tc.relname = '{tbl_esc}'
        GROUP BY ic.relname, ix.indisunique, ix.indisprimary
        ORDER BY ix.indisprimary DESC, ic.relname;"
    );

    let idx_sets = sess.run_raw_query(&idx_sql, 0)?;
    let mut indexes = Vec::new();
    if let Some((rs, _)) = idx_sets.first() {
        for r in 0..rs.row_count() {
            let cols_raw = rs.format_cell(r, 3);
            let cols = cols_raw
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            indexes.push(TableIndexInfo {
                name: rs.format_cell(r, 0).into_owned(),
                is_unique: rs.format_cell(r, 1) == "true",
                is_primary_key: rs.format_cell(r, 2) == "true",
                columns: cols,
            });
        }
    }

    let fk_sql = format!(
        "SELECT
            tc.constraint_name,
            kcu.column_name,
            ccu.table_schema AS ref_schema,
            ccu.table_name AS ref_table,
            ccu.column_name AS ref_column
        FROM information_schema.table_constraints tc
        INNER JOIN information_schema.key_column_usage kcu
            ON tc.constraint_name = kcu.constraint_name AND tc.table_schema = kcu.table_schema
        INNER JOIN information_schema.constraint_column_usage ccu
            ON ccu.constraint_name = tc.constraint_name AND ccu.constraint_schema = tc.constraint_schema
        WHERE tc.constraint_type = 'FOREIGN KEY'
          AND tc.table_schema = '{sch_esc}' AND tc.table_name = '{tbl_esc}'
        ORDER BY tc.constraint_name, kcu.ordinal_position;"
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
        schema: if schema.trim().is_empty() {
            "public".into()
        } else {
            schema.trim().to_string()
        },
        name: table.trim().to_string(),
        columns,
        indexes,
        foreign_keys,
    })
}

pub(crate) fn escape_pg_literal(raw: &str) -> String {
    raw.replace('\'', "''")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_pg_single_quotes_safely() {
        assert_eq!(escape_pg_literal("o'malley"), "o''malley");
        assert_eq!(escape_pg_literal("public"), "public");
    }
}
