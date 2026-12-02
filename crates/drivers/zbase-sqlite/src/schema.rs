use rusqlite::Connection;
use zbase_core::{DbError, TableColumnInfo, TableForeignKeyInfo, TableIndexInfo, TableSchemaInfo};

pub(crate) fn inspect_sqlite_table(
    conn: &Connection,
    schema: &str,
    table: &str,
) -> Result<TableSchemaInfo, DbError> {
    let trimmed = table.trim();
    if trimmed.is_empty() {
        return Err(DbError::InvalidArgument("table name cannot be empty".into()));
    }
    let escaped = trimmed.replace('"', "\"\"");
    let table_sql = format!("PRAGMA table_info(\"{escaped}\")");
    let mut stmt = conn
        .prepare(&table_sql)
        .map_err(|e| DbError::Query(e.to_string()))?;

    let col_rows = stmt
        .query_map([], |r| {
            let name: String = r.get(1)?;
            let ty: String = r.get(2)?;
            let notnull: i64 = r.get(3)?;
            let dflt: Option<String> = r.get(4)?;
            let pk: i64 = r.get(5)?;
            Ok(TableColumnInfo {
                name,
                sql_type: if ty.is_empty() {
                    "ANY".into()
                } else {
                    ty
                },
                nullable: notnull == 0,
                is_primary_key: pk > 0,
                default_expr: dflt,
            })
        })
        .map_err(|e| DbError::Query(e.to_string()))?;

    let mut columns = Vec::new();
    for row in col_rows {
        columns.push(row.map_err(|e| DbError::Query(e.to_string()))?);
    }
    if columns.is_empty() {
        return Err(DbError::Query(format!(
            "table or view '{trimmed}' not found"
        )));
    }

    let idx_sql = format!("PRAGMA index_list(\"{escaped}\")");
    let mut idx_stmt = conn
        .prepare(&idx_sql)
        .map_err(|e| DbError::Query(e.to_string()))?;
    let idx_meta: Vec<(String, bool, bool)> = idx_stmt
        .query_map([], |r| {
            let name: String = r.get(1)?;
            let unique: i64 = r.get(2)?;
            let origin: String = r.get(3)?;
            Ok((name, unique != 0, origin == "pk"))
        })
        .map_err(|e| DbError::Query(e.to_string()))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| DbError::Query(e.to_string()))?;

    let mut indexes = Vec::with_capacity(idx_meta.len());
    for (idx_name, is_unique, is_primary_key) in idx_meta {
        let esc_idx = idx_name.replace('"', "\"\"");
        let info_sql = format!("PRAGMA index_info(\"{esc_idx}\")");
        let mut col_stmt = conn
            .prepare(&info_sql)
            .map_err(|e| DbError::Query(e.to_string()))?;
        let idx_cols: Vec<String> = col_stmt
            .query_map([], |r| r.get::<_, Option<String>>(2))
            .map_err(|e| DbError::Query(e.to_string()))?
            .filter_map(|res| res.transpose())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| DbError::Query(e.to_string()))?;
        indexes.push(TableIndexInfo {
            name: idx_name,
            is_unique,
            is_primary_key,
            columns: idx_cols,
        });
    }

    let out_schema = if schema.trim().is_empty() {
        "main".into()
    } else {
        schema.trim().to_string()
    };

    let fk_sql = format!("PRAGMA foreign_key_list(\"{escaped}\")");
    let mut fk_stmt = conn
        .prepare(&fk_sql)
        .map_err(|e| DbError::Query(e.to_string()))?;
    let fk_rows: Vec<(i64, String, String, String)> = fk_stmt
        .query_map([], |r| {
            let id: i64 = r.get(0)?;
            let ref_table: String = r.get(2)?;
            let col: String = r.get(3)?;
            let ref_col: Option<String> = r.get(4)?;
            Ok((id, ref_table, col, ref_col.unwrap_or_default()))
        })
        .map_err(|e| DbError::Query(e.to_string()))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| DbError::Query(e.to_string()))?;

    let foreign_keys = fk_rows
        .into_iter()
        .map(|(id, ref_table, column, ref_column)| TableForeignKeyInfo {
            name: format!("FK_{trimmed}_{column}_{id}"),
            column,
            ref_schema: out_schema.clone(),
            ref_table,
            ref_column,
        })
        .collect();

    Ok(TableSchemaInfo {
        schema: out_schema,
        name: trimmed.to_string(),
        columns,
        indexes,
        foreign_keys,
    })
}
