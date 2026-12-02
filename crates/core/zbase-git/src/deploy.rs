use crate::sync::{canonical_sha256, sanitize_component, DriftEntry, DriftKind};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use zbase_core::{DbError, TableSchemaInfo};
use zbase_dialect::{canonicalize_sql, SqlDialectKind};

/// Builds an idempotent deploy script from a Git-backed `.sql` file after path-traversal validation.
pub fn build_deploy_from_git(
    repo_root: &Path,
    entry: &DriftEntry,
    dialect: SqlDialectKind,
) -> Result<String, DbError> {
    if entry.rel_path.is_absolute()
        || entry
            .rel_path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::RootDir | Component::Prefix(_)))
    {
        return Err(DbError::InvalidArgument(format!(
            "unsafe relative path '{}'",
            entry.rel_path.display()
        )));
    }
    let abs = repo_root.join(&entry.rel_path);
    let raw = fs::read_to_string(&abs)?;
    let normalized = canonicalize_sql(&raw, dialect);
    Ok(format!(
        "-- Deploy from Git: {}\n{normalized}",
        entry.rel_path.display()
    ))
}

/// Maps a table schema to `databases/<db_alias>/<schema>/tables/<table>.sql` safely.
pub fn table_ddl_rel_path(db_alias: &str, schema: &str, table: &str) -> Result<PathBuf, DbError> {
    let alias = sanitize_component(db_alias)?;
    let sch = sanitize_component(schema)?;
    let tbl = sanitize_component(table)?;
    Ok(PathBuf::from("databases")
        .join(alias)
        .join(sch)
        .join("tables")
        .join(format!("{tbl}.sql")))
}

/// Writes deterministic `CREATE TABLE` DDL snapshots for inspection/versioning in Git.
pub fn write_table_ddl_snapshots(
    tables: &[TableSchemaInfo],
    repo_root: &Path,
    db_alias: &str,
    dialect_mssql: bool,
) -> Result<usize, DbError> {
    let mut written = 0usize;
    for tbl in tables {
        let rel = table_ddl_rel_path(db_alias, &tbl.schema, &tbl.name)?;
        let abs = repo_root.join(&rel);
        if let Some(parent) = abs.parent() {
            fs::create_dir_all(parent)?;
        }
        let ddl = tbl.build_create_table_sql(dialect_mssql);
        let dialect = if dialect_mssql {
            SqlDialectKind::TSql
        } else {
            SqlDialectKind::Sqlite
        };
        let body = canonicalize_sql(&ddl, dialect);
        fs::write(&abs, body)?;
        written += 1;
    }
    Ok(written)
}

/// Compares live `TableSchemaInfo` DDL snapshots against `databases/<db_alias>/*/tables/*.sql`.
pub fn compute_table_ddl_drift(
    tables: &[TableSchemaInfo],
    repo_root: &Path,
    db_alias: &str,
    dialect_mssql: bool,
) -> Result<Vec<DriftEntry>, DbError> {
    let alias = sanitize_component(db_alias)?;
    let db_dir = repo_root.join("databases").join(&alias);
    let mut git_files: BTreeMap<PathBuf, String> = BTreeMap::new();
    if db_dir.exists() {
        collect_table_sql_files(repo_root, &db_dir, &mut git_files)?;
    }

    let dialect = if dialect_mssql {
        SqlDialectKind::TSql
    } else {
        SqlDialectKind::Sqlite
    };

    let mut entries = Vec::new();
    let mut seen = BTreeSet::new();

    for tbl in tables {
        let rel = table_ddl_rel_path(&alias, &tbl.schema, &tbl.name)?;
        seen.insert(rel.clone());
        let ddl = tbl.build_create_table_sql(dialect_mssql);
        let kind = match git_files.get(&rel) {
            None => DriftKind::NewOnDb,
            Some(file_sql) => {
                if canonical_sha256(&ddl, dialect) == canonical_sha256(file_sql, dialect) {
                    DriftKind::InSync
                } else {
                    DriftKind::ModifiedOnDb
                }
            }
        };
        entries.push(DriftEntry {
            object_key: tbl.key(),
            rel_path: rel,
            kind,
        });
    }

    for rel in git_files.keys() {
        if !seen.contains(rel) {
            entries.push(DriftEntry {
                object_key: rel.to_string_lossy().to_string(),
                rel_path: rel.clone(),
                kind: DriftKind::DeletedOnDb,
            });
        }
    }

    Ok(entries)
}

fn collect_table_sql_files(
    repo_root: &Path,
    dir: &Path,
    out: &mut BTreeMap<PathBuf, String>,
) -> Result<(), DbError> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_table_sql_files(repo_root, &path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("sql")
            && path.parent().and_then(|p| p.file_name()).and_then(|s| s.to_str()) == Some("tables")
        {
            let rel = path
                .strip_prefix(repo_root)
                .map_err(|e| DbError::InvalidArgument(e.to_string()))?
                .to_path_buf();
            out.insert(rel, fs::read_to_string(&path)?);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};
    use zbase_core::TableColumnInfo;

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("zbase_git_deploy_{tag}_{nanos}"))
    }

    #[test]
    fn builds_deploy_script_rejects_traversal_and_tracks_table_ddl_drift() {
        let root = temp_dir("ddl");
        let tbl_v1 = TableSchemaInfo {
            schema: "dbo".into(),
            name: "Orders".into(),
            columns: vec![TableColumnInfo {
                name: "Id".into(),
                sql_type: "INT".into(),
                nullable: false,
                is_primary_key: true,
                default_expr: None,
            }],
            indexes: vec![],
            foreign_keys: vec![],
        };

        assert_eq!(
            write_table_ddl_snapshots(std::slice::from_ref(&tbl_v1), &root, "erp", true)
                .expect("write"),
            1
        );
        let d1 = compute_table_ddl_drift(std::slice::from_ref(&tbl_v1), &root, "erp", true)
            .expect("drift1");
        assert_eq!(d1[0].kind, DriftKind::InSync);

        let deploy = build_deploy_from_git(&root, &d1[0], SqlDialectKind::TSql).expect("deploy");
        assert!(deploy.starts_with("-- Deploy from Git:"));
        assert!(deploy.contains("CREATE TABLE [dbo].[Orders]"));

        let bad_entry = DriftEntry {
            object_key: "evil".into(),
            rel_path: PathBuf::from("../secret.sql"),
            kind: DriftKind::ModifiedOnDb,
        };
        assert!(build_deploy_from_git(&root, &bad_entry, SqlDialectKind::TSql).is_err());

        let mut tbl_v2 = tbl_v1;
        tbl_v2.columns.push(TableColumnInfo {
            name: "Code".into(),
            sql_type: "NVARCHAR(32)".into(),
            nullable: true,
            is_primary_key: false,
            default_expr: None,
        });
        let d2 = compute_table_ddl_drift(&[tbl_v2], &root, "erp", true).expect("drift2");
        assert_eq!(d2[0].kind, DriftKind::ModifiedOnDb);

        let _ = fs::remove_dir_all(&root);
    }
}
