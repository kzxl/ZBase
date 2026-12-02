use sha2::{Digest, Sha256};
use similar::TextDiff;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use zbase_core::{DbError, ProgrammableKind, ProgrammableObject};
use zbase_dialect::{canonicalize_sql, SqlDialectKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriftKind {
    InSync,
    ModifiedOnDb,
    NewOnDb,
    DeletedOnDb,
}

impl DriftKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InSync => "IN_SYNC",
            Self::ModifiedOnDb => "MODIFIED_ON_DB",
            Self::NewOnDb => "NEW_ON_DB",
            Self::DeletedOnDb => "DELETED_ON_DB",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriftEntry {
    pub object_key: String,
    pub rel_path: PathBuf,
    pub kind: DriftKind,
}

/// Maps a programmable object to `databases/<db_alias>/<schema>/<kind_dir>/<name>.sql` safely.
pub fn object_rel_path(db_alias: &str, obj: &ProgrammableObject) -> Result<PathBuf, DbError> {
    let alias = sanitize_component(db_alias)?;
    let schema = sanitize_component(&obj.schema)?;
    let name = sanitize_component(&obj.name)?;
    Ok(PathBuf::from("databases")
        .join(alias)
        .join(schema)
        .join(obj.kind.dir_name())
        .join(format!("{name}.sql")))
}

pub(crate) fn sanitize_component(raw: &str) -> Result<String, DbError> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
    {
        return Err(DbError::InvalidArgument(format!(
            "unsafe path component '{raw}'"
        )));
    }
    Ok(trimmed.to_string())
}

pub fn canonical_sha256(sql: &str, dialect: SqlDialectKind) -> String {
    let canonical = canonicalize_sql(sql, dialect);
    let digest = Sha256::digest(canonical.as_bytes());
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    hex
}

pub fn pull_objects_to_dir(
    db_objects: &[ProgrammableObject],
    repo_root: &Path,
    db_alias: &str,
    dialect: SqlDialectKind,
) -> Result<usize, DbError> {
    let mut written = 0usize;
    for obj in db_objects {
        let rel = object_rel_path(db_alias, obj)?;
        let abs = repo_root.join(&rel);
        if let Some(parent) = abs.parent() {
            fs::create_dir_all(parent)?;
        }
        let body = canonicalize_sql(&obj.definition, dialect);
        fs::write(&abs, body)?;
        written += 1;
    }
    Ok(written)
}

pub fn compute_drift(
    db_objects: &[ProgrammableObject],
    repo_root: &Path,
    db_alias: &str,
    dialect: SqlDialectKind,
) -> Result<Vec<DriftEntry>, DbError> {
    let alias = sanitize_component(db_alias)?;
    let db_dir = repo_root.join("databases").join(&alias);
    let mut git_files: BTreeMap<PathBuf, String> = BTreeMap::new();
    if db_dir.exists() {
        collect_sql_files(repo_root, &db_dir, &mut git_files)?;
    }

    let mut entries = Vec::new();
    let mut seen_paths = BTreeSet::new();

    for obj in db_objects {
        let rel = object_rel_path(&alias, obj)?;
        seen_paths.insert(rel.clone());
        let kind = match git_files.get(&rel) {
            None => DriftKind::NewOnDb,
            Some(file_sql) => {
                let db_hash = canonical_sha256(&obj.definition, dialect);
                let git_hash = canonical_sha256(file_sql, dialect);
                if db_hash == git_hash {
                    DriftKind::InSync
                } else {
                    DriftKind::ModifiedOnDb
                }
            }
        };
        entries.push(DriftEntry {
            object_key: obj.key(),
            rel_path: rel,
            kind,
        });
    }

    for rel in git_files.keys() {
        if !seen_paths.contains(rel) {
            entries.push(DriftEntry {
                object_key: rel.to_string_lossy().to_string(),
                rel_path: rel.clone(),
                kind: DriftKind::DeletedOnDb,
            });
        }
    }

    Ok(entries)
}

fn collect_sql_files(
    repo_root: &Path,
    dir: &Path,
    out: &mut BTreeMap<PathBuf, String>,
) -> Result<(), DbError> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_sql_files(repo_root, &path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("sql") && is_prog_dir(&path) {
            let rel = path
                .strip_prefix(repo_root)
                .map_err(|e| DbError::InvalidArgument(e.to_string()))?
                .to_path_buf();
            let content = fs::read_to_string(&path)?;
            out.insert(rel, content);
        }
    }
    Ok(())
}

fn is_prog_dir(path: &Path) -> bool {
    let Some(parent_name) = path.parent().and_then(|p| p.file_name()).and_then(|s| s.to_str()) else {
        return false;
    };
    [
        ProgrammableKind::Procedure.dir_name(),
        ProgrammableKind::View.dir_name(),
        ProgrammableKind::Function.dir_name(),
        ProgrammableKind::Trigger.dir_name(),
    ]
    .contains(&parent_name)
}

pub fn unified_diff(old_label: &str, old_sql: &str, new_label: &str, new_sql: &str) -> String {
    TextDiff::from_lines(old_sql, new_sql)
        .unified_diff()
        .context_radius(3)
        .header(old_label, new_label)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("zbase_git_{tag}_{nanos}"))
    }

    #[test]
    fn pull_sync_detects_drift_and_generates_unified_diff() {
        let root = temp_dir("drift");
        let sp_v1 = ProgrammableObject {
            schema: "dbo".into(),
            name: "usp_PostInvoice".into(),
            kind: ProgrammableKind::Procedure,
            definition: "CREATE PROCEDURE dbo.usp_PostInvoice AS SELECT 1;".into(),
            parameters: vec![],
        };

        let count = pull_objects_to_dir(
            std::slice::from_ref(&sp_v1),
            &root,
            "erp_prod",
            SqlDialectKind::TSql,
        )
        .expect("pull");
        assert_eq!(count, 1);

        let sync1 = compute_drift(
            std::slice::from_ref(&sp_v1),
            &root,
            "erp_prod",
            SqlDialectKind::TSql,
        )
        .expect("drift1");
        assert_eq!(sync1[0].kind, DriftKind::InSync);

        let mut sp_v2 = sp_v1.clone();
        sp_v2.definition = "ALTER PROCEDURE dbo.usp_PostInvoice AS SELECT 2;".into();
        let sync2 = compute_drift(&[sp_v2.clone()], &root, "erp_prod", SqlDialectKind::TSql)
            .expect("drift2");
        assert_eq!(sync2[0].kind, DriftKind::ModifiedOnDb);

        let diff = unified_diff("git/usp_PostInvoice.sql", &sp_v1.definition, "db/usp_PostInvoice.sql", &sp_v2.definition);
        assert!(diff.contains("-CREATE PROCEDURE"));
        assert!(diff.contains("+ALTER PROCEDURE"));

        let _ = fs::remove_dir_all(&root);
    }
}
