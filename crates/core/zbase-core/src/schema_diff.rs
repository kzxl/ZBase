use crate::catalog::{ProgrammableObject, TableColumnInfo, TableSchemaInfo};
use crate::ddl::{qualified_table, quote_ident};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiffChangeKind {
    Added,
    Removed,
    Modified,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColumnDiffEntry {
    pub name: String,
    pub change: DiffChangeKind,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableDiffEntry {
    pub key: String,
    pub change: DiffChangeKind,
    pub column_diffs: Vec<ColumnDiffEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgrammableDiffEntry {
    pub key: String,
    pub change: DiffChangeKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SchemaDiffReport {
    pub table_diffs: Vec<TableDiffEntry>,
    pub programmable_diffs: Vec<ProgrammableDiffEntry>,
    pub migration_sql: String,
}

impl SchemaDiffReport {
    pub fn total_changes(&self) -> usize {
        self.table_diffs.len() + self.programmable_diffs.len()
    }
}

/// Compares `source` (desired) vs `target` (destination) schemas and synthesizes migration SQL.
pub fn diff_schemas(
    source_tables: &[TableSchemaInfo],
    target_tables: &[TableSchemaInfo],
    source_progs: &[ProgrammableObject],
    target_progs: &[ProgrammableObject],
    dialect_mssql: bool,
) -> SchemaDiffReport {
    let src_tbls = map_tables(source_tables);
    let dst_tbls = map_tables(target_tables);
    let mut table_diffs = Vec::new();
    let mut sql_blocks = Vec::new();

    for (key, src) in &src_tbls {
        match dst_tbls.get(key) {
            None => {
                table_diffs.push(TableDiffEntry {
                    key: src.key(),
                    change: DiffChangeKind::Added,
                    column_diffs: src
                        .columns
                        .iter()
                        .map(|c| ColumnDiffEntry {
                            name: c.name.clone(),
                            change: DiffChangeKind::Added,
                            detail: format_col_def(c),
                        })
                        .collect(),
                });
                sql_blocks.push(src.build_create_table_sql(dialect_mssql));
            }
            Some(dst) => {
                let (col_diffs, stmts) = diff_table_columns(src, dst, dialect_mssql);
                if !col_diffs.is_empty() {
                    table_diffs.push(TableDiffEntry {
                        key: src.key(),
                        change: DiffChangeKind::Modified,
                        column_diffs: col_diffs,
                    });
                    sql_blocks.extend(stmts);
                }
            }
        }
    }

    for (key, dst) in &dst_tbls {
        if !src_tbls.contains_key(key) {
            let target_q = qualified_table(&dst.schema, &dst.name, dialect_mssql);
            table_diffs.push(TableDiffEntry {
                key: dst.key(),
                change: DiffChangeKind::Removed,
                column_diffs: Vec::new(),
            });
            sql_blocks.push(format!("-- Target-only table: DROP TABLE {target_q};"));
        }
    }

    let src_progs = map_progs(source_progs);
    let dst_progs = map_progs(target_progs);
    let mut programmable_diffs = Vec::new();
    for (key, sp) in &src_progs {
        match dst_progs.get(key) {
            None => {
                programmable_diffs.push(ProgrammableDiffEntry {
                    key: sp.key(),
                    change: DiffChangeKind::Added,
                });
                sql_blocks.push(format!("-- + Programmable {}\n{}", sp.key(), sp.definition));
            }
            Some(dp) if normalize_ws(&sp.definition) != normalize_ws(&dp.definition) => {
                programmable_diffs.push(ProgrammableDiffEntry {
                    key: sp.key(),
                    change: DiffChangeKind::Modified,
                });
                sql_blocks.push(format!("-- ~ Modified {}\n{}", sp.key(), sp.definition));
            }
            _ => {}
        }
    }
    for (key, dp) in &dst_progs {
        if !src_progs.contains_key(key) {
            programmable_diffs.push(ProgrammableDiffEntry {
                key: dp.key(),
                change: DiffChangeKind::Removed,
            });
            sql_blocks.push(format!("-- - Target-only programmable: {}", dp.key()));
        }
    }

    let migration_sql = if sql_blocks.is_empty() {
        "-- Schemas are identical.".to_string()
    } else {
        sql_blocks.join("\n\n")
    };

    SchemaDiffReport {
        table_diffs,
        programmable_diffs,
        migration_sql,
    }
}

fn diff_table_columns(
    src: &TableSchemaInfo,
    dst: &TableSchemaInfo,
    dialect_mssql: bool,
) -> (Vec<ColumnDiffEntry>, Vec<String>) {
    let target_q = qualified_table(&src.schema, &src.name, dialect_mssql);
    let src_cols: BTreeMap<String, &TableColumnInfo> = src
        .columns
        .iter()
        .map(|c| (c.name.to_ascii_lowercase(), c))
        .collect();
    let dst_cols: BTreeMap<String, &TableColumnInfo> = dst
        .columns
        .iter()
        .map(|c| (c.name.to_ascii_lowercase(), c))
        .collect();

    let mut diffs = Vec::new();
    let mut stmts = Vec::new();

    for (k, sc) in &src_cols {
        let cq = quote_ident(&sc.name, dialect_mssql);
        match dst_cols.get(k) {
            None => {
                let def = format_col_def(sc);
                diffs.push(ColumnDiffEntry {
                    name: sc.name.clone(),
                    change: DiffChangeKind::Added,
                    detail: def.clone(),
                });
                stmts.push(format!("ALTER TABLE {target_q} ADD {cq} {def};"));
            }
            Some(dc)
                if !sc.sql_type.eq_ignore_ascii_case(&dc.sql_type) || sc.nullable != dc.nullable =>
            {
                let from_d = format_col_def(dc);
                let to_d = format_col_def(sc);
                diffs.push(ColumnDiffEntry {
                    name: sc.name.clone(),
                    change: DiffChangeKind::Modified,
                    detail: format!("{from_d} -> {to_d}"),
                });
                let verb = if dialect_mssql { "ALTER COLUMN" } else { "MODIFY COLUMN" };
                stmts.push(format!("ALTER TABLE {target_q} {verb} {cq} {to_d};"));
            }
            _ => {}
        }
    }

    for (k, dc) in &dst_cols {
        if !src_cols.contains_key(k) {
            let cq = quote_ident(&dc.name, dialect_mssql);
            diffs.push(ColumnDiffEntry {
                name: dc.name.clone(),
                change: DiffChangeKind::Removed,
                detail: format_col_def(dc),
            });
            stmts.push(format!("-- Target-only column: ALTER TABLE {target_q} DROP COLUMN {cq};"));
        }
    }
    (diffs, stmts)
}

fn format_col_def(c: &TableColumnInfo) -> String {
    let null_str = if c.nullable { "NULL" } else { "NOT NULL" };
    format!("{} {null_str}", c.sql_type)
}

fn map_tables(list: &[TableSchemaInfo]) -> BTreeMap<String, &TableSchemaInfo> {
    list.iter()
        .map(|t| (t.key().to_ascii_lowercase(), t))
        .collect()
}

fn map_progs(list: &[ProgrammableObject]) -> BTreeMap<String, &ProgrammableObject> {
    list.iter()
        .map(|p| (p.key().to_ascii_lowercase(), p))
        .collect()
}

fn normalize_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::ProgrammableKind;

    fn col(name: &str, sql_type: &str, nullable: bool) -> TableColumnInfo {
        TableColumnInfo {
            name: name.into(),
            sql_type: sql_type.into(),
            nullable,
            is_primary_key: name == "Id",
            default_expr: None,
        }
    }

    #[test]
    fn diffs_added_modified_removed_tables_columns_and_programmables() {
        let src_t = vec![
            TableSchemaInfo {
                schema: "dbo".into(),
                name: "Invoices".into(),
                columns: vec![col("Id", "INT", false), col("Note", "NVARCHAR(200)", true)],
                indexes: Vec::new(),
            foreign_keys: Vec::new(),
            },
            TableSchemaInfo {
                schema: "dbo".into(),
                name: "AuditLog".into(),
                columns: vec![col("Id", "BIGINT", false)],
                indexes: Vec::new(),
            foreign_keys: Vec::new(),
            },
        ];
        let dst_t = vec![TableSchemaInfo {
            schema: "dbo".into(),
            name: "Invoices".into(),
            columns: vec![col("Id", "INT", false), col("Legacy", "INT", true)],
            indexes: Vec::new(),
            foreign_keys: Vec::new(),
        }];
        let src_p = vec![ProgrammableObject {
            schema: "dbo".into(),
            name: "usp_Get".into(),
            kind: ProgrammableKind::Procedure,
            definition: "CREATE PROC dbo.usp_Get AS SELECT 1".into(),
            parameters: Vec::new(),
        }];
        let dst_p = vec![ProgrammableObject {
            schema: "dbo".into(),
            name: "usp_Get".into(),
            kind: ProgrammableKind::Procedure,
            definition: "CREATE PROC dbo.usp_Get AS SELECT 2".into(),
            parameters: Vec::new(),
        }];

        let report = diff_schemas(&src_t, &dst_t, &src_p, &dst_p, true);
        assert_eq!(report.table_diffs.len(), 2);
        assert_eq!(report.programmable_diffs.len(), 1);
        assert!(report.migration_sql.contains("CREATE TABLE [dbo].[AuditLog]"));
        assert!(report.migration_sql.contains("ALTER TABLE [dbo].[Invoices] ADD [Note]"));
        assert!(report.migration_sql.contains("DROP COLUMN [Legacy]"));
    }
}
