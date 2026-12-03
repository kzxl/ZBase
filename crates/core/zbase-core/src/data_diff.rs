use crate::{ColumnSchema, ColumnType, DbError, DbKind, ResultSet};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataDiffStatus {
    Insert,
    Update,
    Delete,
}

impl DataDiffStatus {
    pub fn badge(self) -> &'static str {
        match self {
            Self::Insert => "+INS",
            Self::Update => "~UPD",
            Self::Delete => "-DEL",
        }
    }
}

#[derive(Debug, Clone)]
pub struct DataDiffCellDelta {
    pub col_name: String,
    pub source_val: String,
    pub target_val: String,
}

#[derive(Debug, Clone)]
pub struct DataDiffRow {
    pub status: DataDiffStatus,
    pub pk_display: String,
    pub pk_values: Vec<Option<String>>,
    pub row_values: Vec<Option<String>>,
    pub col_deltas: Vec<DataDiffCellDelta>,
}

#[derive(Debug, Clone)]
pub struct DataDiffReport {
    pub table_name: String,
    pub pk_columns: Vec<String>,
    pub columns: Vec<ColumnSchema>,
    pub identical_count: usize,
    pub inserts: usize,
    pub updates: usize,
    pub deletes: usize,
    pub rows: Vec<DataDiffRow>,
}

fn find_col_idx(cols: &[ColumnSchema], name: &str) -> Option<usize> {
    cols.iter()
        .position(|c| c.name.eq_ignore_ascii_case(name.trim()))
}

fn extract_row_values(rs: &ResultSet, row: usize, col_map: &[usize]) -> Vec<Option<String>> {
    col_map
        .iter()
        .map(|&c| {
            if rs.is_null(row, c) {
                None
            } else {
                Some(rs.format_cell(row, c).into_owned())
            }
        })
        .collect()
}

fn pk_key_and_display(vals: &[Option<String>], pk_positions: &[usize]) -> (Vec<u8>, String, Vec<Option<String>>) {
    let mut h = Sha256::new();
    let mut pk_vals = Vec::with_capacity(pk_positions.len());
    let mut disp_parts = Vec::with_capacity(pk_positions.len());
    for &p in pk_positions {
        let v = vals.get(p).cloned().flatten();
        match &v {
            None => {
                h.update([0u8]);
                disp_parts.push("NULL".to_string());
            }
            Some(s) => {
                h.update([1u8]);
                h.update((s.len() as u64).to_le_bytes());
                h.update(s.as_bytes());
                disp_parts.push(s.clone());
            }
        }
        pk_vals.push(v);
    }
    (h.finalize().to_vec(), disp_parts.join(" | "), pk_vals)
}

fn row_digest(vals: &[Option<String>]) -> [u8; 32] {
    let mut h = Sha256::new();
    for val in vals {
        match val {
            None => h.update([0u8]),
            Some(s) => {
                h.update([1u8]);
                h.update((s.len() as u64).to_le_bytes());
                h.update(s.as_bytes());
            }
        }
    }
    h.finalize().into()
}

struct IndexedRow {
    disp: String,
    pk_vals: Vec<Option<String>>,
    vals: Vec<Option<String>>,
    digest: [u8; 32],
}

pub fn compute_table_data_diff(
    table_name: &str,
    pk_columns: &[String],
    source: &ResultSet,
    target: &ResultSet,
) -> Result<DataDiffReport, DbError> {
    if pk_columns.is_empty() {
        return Err(DbError::Query(
            "At least one Primary Key column is required for data diff.".into(),
        ));
    }
    let mut src_pk_positions = Vec::with_capacity(pk_columns.len());
    for pk in pk_columns {
        let Some(idx) = find_col_idx(&source.columns, pk) else {
            return Err(DbError::Query(format!(
                "PK column '{pk}' not found in source result set."
            )));
        };
        if find_col_idx(&target.columns, pk).is_none() {
            return Err(DbError::Query(format!(
                "PK column '{pk}' not found in target result set."
            )));
        }
        src_pk_positions.push(idx);
    }

    let mut tgt_col_map = Vec::with_capacity(source.column_count());
    let mut src_col_map = Vec::with_capacity(source.column_count());
    let mut aligned_cols = Vec::with_capacity(source.column_count());
    for (s_idx, s_col) in source.columns.iter().enumerate() {
        if let Some(t_idx) = find_col_idx(&target.columns, &s_col.name) {
            src_col_map.push(s_idx);
            tgt_col_map.push(t_idx);
            aligned_cols.push(s_col.clone());
        }
    }
    let aligned_pk_positions: Vec<usize> = pk_columns
        .iter()
        .filter_map(|pk| find_col_idx(&aligned_cols, pk))
        .collect();
    if aligned_pk_positions.len() != pk_columns.len() || src_pk_positions.is_empty() {
        return Err(DbError::Query("Aligned PK mismatch between source and target.".into()));
    }

    let mut src_map: BTreeMap<Vec<u8>, IndexedRow> = BTreeMap::new();
    for r in 0..source.row_count() {
        let vals = extract_row_values(source, r, &src_col_map);
        let (key, disp, pk_vals) = pk_key_and_display(&vals, &aligned_pk_positions);
        let digest = row_digest(&vals);
        src_map.insert(key, IndexedRow { disp, pk_vals, vals, digest });
    }

    let mut tgt_seen: HashMap<Vec<u8>, IndexedRow> = HashMap::with_capacity(target.row_count());
    for r in 0..target.row_count() {
        let vals = extract_row_values(target, r, &tgt_col_map);
        let (key, disp, pk_vals) = pk_key_and_display(&vals, &aligned_pk_positions);
        let digest = row_digest(&vals);
        tgt_seen.insert(key, IndexedRow { disp, pk_vals, vals, digest });
    }

    let mut rows = Vec::new();
    let mut identical_count = 0usize;
    let mut inserts = 0usize;
    let mut updates = 0usize;
    let mut deletes = 0usize;

    for (key, s_row) in &src_map {
        match tgt_seen.get(key) {
            None => {
                inserts += 1;
                rows.push(DataDiffRow {
                    status: DataDiffStatus::Insert,
                    pk_display: s_row.disp.clone(),
                    pk_values: s_row.pk_vals.clone(),
                    row_values: s_row.vals.clone(),
                    col_deltas: Vec::new(),
                });
            }
            Some(t_row) => {
                if s_row.digest == t_row.digest {
                    identical_count += 1;
                } else {
                    updates += 1;
                    let mut deltas = Vec::new();
                    for (c, col) in aligned_cols.iter().enumerate() {
                        if s_row.vals[c] != t_row.vals[c] {
                            deltas.push(DataDiffCellDelta {
                                col_name: col.name.clone(),
                                source_val: s_row.vals[c].clone().unwrap_or_else(|| "NULL".into()),
                                target_val: t_row.vals[c].clone().unwrap_or_else(|| "NULL".into()),
                            });
                        }
                    }
                    rows.push(DataDiffRow {
                        status: DataDiffStatus::Update,
                        pk_display: s_row.disp.clone(),
                        pk_values: s_row.pk_vals.clone(),
                        row_values: s_row.vals.clone(),
                        col_deltas: deltas,
                    });
                }
            }
        }
    }

    for (key, t_row) in tgt_seen {
        if !src_map.contains_key(&key) {
            deletes += 1;
            rows.push(DataDiffRow {
                status: DataDiffStatus::Delete,
                pk_display: t_row.disp,
                pk_values: t_row.pk_vals,
                row_values: t_row.vals,
                col_deltas: Vec::new(),
            });
        }
    }

    Ok(DataDiffReport {
        table_name: table_name.to_string(),
        pk_columns: pk_columns.to_vec(),
        columns: aligned_cols,
        identical_count,
        inserts,
        updates,
        deletes,
        rows,
    })
}

fn quote_ident(name: &str, kind: DbKind) -> String {
    match kind {
        DbKind::Mssql => format!("[{}]", name.replace(']', "]]")),
        DbKind::Mysql => format!("`{}`", name.replace('`', "``")),
        _ => format!("\"{}\"", name.replace('"', "\"\"")),
    }
}

fn quote_table(table: &str, kind: DbKind) -> String {
    table
        .split('.')
        .map(|part| quote_ident(part.trim(), kind))
        .collect::<Vec<_>>()
        .join(".")
}

fn sql_literal(val: Option<&str>, col_type: ColumnType) -> String {
    let Some(s) = val else {
        return "NULL".to_string();
    };
    match col_type {
        ColumnType::Int64 | ColumnType::Float64 => {
            if s.trim().parse::<f64>().is_ok() {
                s.trim().to_string()
            } else {
                format!("'{}'", s.replace('\'', "''"))
            }
        }
        ColumnType::Bool => {
            if matches!(s.trim(), "true" | "TRUE" | "1") {
                "1".into()
            } else {
                "0".into()
            }
        }
        _ => format!("'{}'", s.replace('\'', "''")),
    }
}

fn build_where_pk(report: &DataDiffReport, row: &DataDiffRow, kind: DbKind) -> String {
    let mut parts = Vec::with_capacity(report.pk_columns.len());
    for (idx, pk_name) in report.pk_columns.iter().enumerate() {
        let qcol = quote_ident(pk_name, kind);
        let col_type = find_col_idx(&report.columns, pk_name)
            .map(|c| report.columns[c].col_type)
            .unwrap_or(ColumnType::Text);
        match row.pk_values.get(idx).and_then(|v| v.as_deref()) {
            None => parts.push(format!("{qcol} IS NULL")),
            Some(v) => parts.push(format!("{qcol} = {}", sql_literal(Some(v), col_type))),
        }
    }
    parts.join(" AND ")
}

pub fn generate_data_sync_sql(
    report: &DataDiffReport,
    selected_indices: &[usize],
    kind: DbKind,
) -> String {
    let mut out = String::new();
    let begin_kw = match kind {
        DbKind::Mssql | DbKind::Sqlite => "BEGIN TRANSACTION;",
        _ => "BEGIN;",
    };
    let qt = quote_table(&report.table_name, kind);
    out.push_str(&format!(
        "-- Data Sync for {} (+{} INS, ~{} UPD, -{} DEL)\n{begin_kw}\n",
        report.table_name, report.inserts, report.updates, report.deletes
    ));
    let cols_sql: String = report
        .columns
        .iter()
        .map(|c| quote_ident(&c.name, kind))
        .collect::<Vec<_>>()
        .join(", ");

    for &idx in selected_indices {
        let Some(row) = report.rows.get(idx) else {
            continue;
        };
        match row.status {
            DataDiffStatus::Insert => {
                let vals: String = report
                    .columns
                    .iter()
                    .enumerate()
                    .map(|(c, col)| {
                        sql_literal(row.row_values.get(c).and_then(|v| v.as_deref()), col.col_type)
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                out.push_str(&format!("INSERT INTO {qt} ({cols_sql}) VALUES ({vals});\n"));
            }
            DataDiffStatus::Update => {
                let assigns: Vec<String> = report
                    .columns
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| !report.pk_columns.iter().any(|pk| pk.eq_ignore_ascii_case(&c.name)))
                    .map(|(c, col)| {
                        let qcol = quote_ident(&col.name, kind);
                        let lit = sql_literal(
                            row.row_values.get(c).and_then(|v| v.as_deref()),
                            col.col_type,
                        );
                        format!("{qcol} = {lit}")
                    })
                    .collect();
                if !assigns.is_empty() {
                    let where_sql = build_where_pk(report, row, kind);
                    out.push_str(&format!(
                        "UPDATE {qt} SET {} WHERE {where_sql};\n",
                        assigns.join(", ")
                    ));
                }
            }
            DataDiffStatus::Delete => {
                let where_sql = build_where_pk(report, row, kind);
                out.push_str(&format!("DELETE FROM {qt} WHERE {where_sql};\n"));
            }
        }
    }
    out.push_str("COMMIT;\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ColumnData;

    #[test]
    fn data_diff_computes_inserts_updates_deletes_and_sync_sql() {
        let cols = vec![
            ColumnSchema {
                name: "Id".into(),
                col_type: ColumnType::Int64,
            },
            ColumnSchema {
                name: "Name".into(),
                col_type: ColumnType::Text,
            },
        ];
        let src = ResultSet {
            columns: cols.clone(),
            data: vec![
                ColumnData::from_i64(vec![Some(1), Some(2), Some(3)]),
                ColumnData::from_text(vec![Some("One".into()), Some("TwoNew".into()), Some("Three".into())]),
            ],
        };
        let tgt = ResultSet {
            columns: cols,
            data: vec![
                ColumnData::from_i64(vec![Some(1), Some(2), Some(4)]),
                ColumnData::from_text(vec![Some("One".into()), Some("TwoOld".into()), Some("Four".into())]),
            ],
        };

        let report =
            compute_table_data_diff("dbo.Items", &["Id".into()], &src, &tgt).expect("diff");
        assert_eq!(report.identical_count, 1);
        assert_eq!(report.inserts, 1);
        assert_eq!(report.updates, 1);
        assert_eq!(report.deletes, 1);

        let all_idx: Vec<usize> = (0..report.rows.len()).collect();
        let sql_mssql = generate_data_sync_sql(&report, &all_idx, DbKind::Mssql);
        assert!(sql_mssql.contains("BEGIN TRANSACTION;"));
        assert!(sql_mssql.contains("INSERT INTO [dbo].[Items]"));
        assert!(sql_mssql.contains("UPDATE [dbo].[Items] SET [Name] = 'TwoNew' WHERE [Id] = 2;"));
        assert!(sql_mssql.contains("DELETE FROM [dbo].[Items] WHERE [Id] = 4;"));
        assert!(sql_mssql.contains("COMMIT;"));
    }
}
