use crate::column::{BytesColumn, Float64Column, Int64Column, TextColumn};
use crate::catalog::TableSchemaInfo;
use crate::ddl::{qualified_table, quote_ident};
use crate::error::DbError;
use crate::import_data::quote_sql_string;
use crate::value::{ColumnData, ResultSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedCellEdit {
    pub row_idx: usize,
    pub col_idx: usize,
    pub col_name: String,
    pub new_value: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedRowDelete {
    pub row_idx: usize,
}

/// Builds a reviewable transactional DML script from staged grid edits and deletes, guarded by PK columns.
pub fn build_staged_dml_sql(
    schema: &TableSchemaInfo,
    rs: &ResultSet,
    edits: &[StagedCellEdit],
    deletes: &[StagedRowDelete],
    dialect_mssql: bool,
) -> Result<String, DbError> {
    if edits.is_empty() && deletes.is_empty() {
        return Err(DbError::InvalidArgument("no staged grid changes".into()));
    }
    let pk_cols: Vec<(&str, usize)> = schema
        .columns
        .iter()
        .filter(|c| c.is_primary_key)
        .filter_map(|pk| {
            rs.columns
                .iter()
                .position(|rc| rc.name.eq_ignore_ascii_case(&pk.name))
                .map(|idx| (pk.name.as_str(), idx))
        })
        .collect();
    if pk_cols.is_empty() {
        return Err(DbError::InvalidArgument(
            "staged grid edits require a table with primary key columns present in the result set"
                .into(),
        ));
    }

    let table_q = qualified_table(&schema.schema, &schema.name, dialect_mssql);
    let mut out = String::from("BEGIN TRANSACTION;\n\n");

    let deleted_rows: Vec<usize> = deletes.iter().map(|d| d.row_idx).collect();

    // Group non-deleted edits by row_idx preserving stable order.
    let mut row_order: Vec<usize> = Vec::new();
    for edit in edits {
        if !deleted_rows.contains(&edit.row_idx) && !row_order.contains(&edit.row_idx) {
            row_order.push(edit.row_idx);
        }
    }

    for row_idx in row_order {
        if row_idx >= rs.row_count() {
            continue;
        }
        let row_edits: Vec<&StagedCellEdit> = edits
            .iter()
            .filter(|e| e.row_idx == row_idx)
            .collect();
        if row_edits.is_empty() {
            continue;
        }
        let sets: Vec<String> = row_edits
            .iter()
            .map(|e| {
                let col_q = quote_ident(&e.col_name, dialect_mssql);
                let val_sql = match e.new_value.as_deref() {
                    None => "NULL".into(),
                    Some(v) => format_edited_literal(v, dialect_mssql),
                };
                format!("{col_q} = {val_sql}")
            })
            .collect();
        let where_sql = build_row_pk_predicate(rs, row_idx, &pk_cols, dialect_mssql)?;
        out.push_str(&format!(
            "UPDATE {table_q} SET {} WHERE {where_sql};\n",
            sets.join(", ")
        ));
    }

    for del in deletes {
        if del.row_idx >= rs.row_count() {
            continue;
        }
        let where_sql = build_row_pk_predicate(rs, del.row_idx, &pk_cols, dialect_mssql)?;
        out.push_str(&format!("DELETE FROM {table_q} WHERE {where_sql};\n"));
    }

    out.push_str("\n-- Review statements above before executing COMMIT;\nCOMMIT;\n");
    Ok(out)
}

fn build_row_pk_predicate(
    rs: &ResultSet,
    row_idx: usize,
    pk_cols: &[(&str, usize)],
    dialect_mssql: bool,
) -> Result<String, DbError> {
    let mut preds = Vec::with_capacity(pk_cols.len());
    for &(name, col_idx) in pk_cols {
        if rs.is_null(row_idx, col_idx) {
            return Err(DbError::InvalidArgument(format!(
                "primary key column '{name}' is NULL at row {}",
                row_idx + 1
            )));
        }
        let col_q = quote_ident(name, dialect_mssql);
        let raw = rs.format_cell(row_idx, col_idx);
        let lit = if matches!(rs.data.get(col_idx), Some(ColumnData::Int64(_) | ColumnData::Float64(_))) {
            raw.into_owned()
        } else {
            quote_sql_string(raw.as_ref(), dialect_mssql)
        };
        preds.push(format!("{col_q} = {lit}"));
    }
    Ok(preds.join(" AND "))
}

fn format_edited_literal(v: &str, dialect_mssql: bool) -> String {
    let t = v.trim();
    if t.parse::<i64>().is_ok() || t.parse::<f64>().is_ok_and(f64::is_finite) {
        t.to_string()
    } else {
        quote_sql_string(v, dialect_mssql)
    }
}

/// Projects a subset of row indices from `rs` (e.g., to export filtered rows cleanly).
pub fn project_result_set(rs: &ResultSet, indices: &[u32]) -> ResultSet {
    let data = rs
        .data
        .iter()
        .map(|col| match col {
            ColumnData::Int64(v) => {
                let mut out = Int64Column::with_capacity(indices.len());
                for &i in indices {
                    out.push(v.get(i as usize));
                }
                ColumnData::Int64(out)
            }
            ColumnData::Float64(v) => {
                let mut out = Float64Column::with_capacity(indices.len());
                for &i in indices {
                    out.push(v.get(i as usize));
                }
                ColumnData::Float64(out)
            }
            ColumnData::Bool(v) => ColumnData::Bool(
                indices
                    .iter()
                    .map(|&i| v.get(i as usize).copied().flatten())
                    .collect(),
            ),
            ColumnData::Text(v) => {
                let mut out = TextColumn::with_capacity(indices.len(), 16);
                for &i in indices {
                    out.push_str(v.get(i as usize));
                }
                out.shrink_to_fit();
                ColumnData::Text(out)
            }
            ColumnData::Bytes(v) => {
                let mut out = BytesColumn::with_capacity(indices.len(), 16);
                for &i in indices {
                    out.push_bytes(v.get(i as usize));
                }
                out.shrink_to_fit();
                ColumnData::Bytes(out)
            }
        })
        .collect();
    ResultSet {
        columns: rs.columns.clone(),
        data,
    }
}

/// Formats rows (all or filtered `indices`) as clipboard-ready TSV with optional column headers.
pub fn format_tsv_rows(rs: &ResultSet, indices: Option<&[u32]>, include_headers: bool) -> String {
    let mut out = String::new();
    if include_headers && !rs.columns.is_empty() {
        let hdr = rs
            .columns
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>()
            .join("\t");
        out.push_str(&hdr);
        out.push('\n');
    }
    let row_count = rs.row_count();
    if let Some(slice) = indices {
        for (idx, &raw) in slice.iter().enumerate() {
            let r = raw as usize;
            if r >= row_count {
                continue;
            }
            if idx > 0 {
                out.push('\n');
            }
            out.push_str(&rs.format_row_tsv(r));
        }
    } else {
        for r in 0..row_count {
            if r > 0 {
                out.push('\n');
            }
            out.push_str(&rs.format_row_tsv(r));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::TableColumnInfo;
    use crate::value::{ColumnSchema, ColumnType};

    #[test]
    fn builds_pk_guarded_staged_dml_and_projects_filtered_tsv() {
        let schema = TableSchemaInfo {
            schema: "dbo".into(),
            name: "Invoices".into(),
            columns: vec![
                TableColumnInfo {
                    name: "Id".into(),
                    sql_type: "INT".into(),
                    nullable: false,
                    is_primary_key: true,
                    default_expr: None,
                },
                TableColumnInfo {
                    name: "Note".into(),
                    sql_type: "NVARCHAR(50)".into(),
                    nullable: true,
                    is_primary_key: false,
                    default_expr: None,
                },
            ],
            indexes: Vec::new(),
            foreign_keys: Vec::new(),
        };
        let rs = ResultSet {
            columns: vec![
                ColumnSchema { name: "Id".into(), col_type: ColumnType::Int64 },
                ColumnSchema { name: "Note".into(), col_type: ColumnType::Text },
            ],
            data: vec![
                ColumnData::from_i64(vec![Some(10), Some(20)]),
                ColumnData::from_text(vec![Some("open".into()), Some("old".into())]),
            ],
        };

        let edits = vec![StagedCellEdit {
            row_idx: 0,
            col_idx: 1,
            col_name: "Note".into(),
            new_value: Some("closed".into()),
        }];
        let deletes = vec![StagedRowDelete { row_idx: 1 }];
        let sql = build_staged_dml_sql(&schema, &rs, &edits, &deletes, true).expect("dml");
        assert!(sql.contains("UPDATE [dbo].[Invoices] SET [Note] = N'closed' WHERE [Id] = 10;"));
        assert!(sql.contains("DELETE FROM [dbo].[Invoices] WHERE [Id] = 20;"));

        let filtered = project_result_set(&rs, &[1]);
        assert_eq!(filtered.row_count(), 1);
        assert_eq!(format_tsv_rows(&filtered, None, true), "Id\tNote\n20\told");
    }
}
