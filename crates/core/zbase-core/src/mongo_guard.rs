use crate::catalog::EnvTier;
use crate::error::DbError;
use crate::guard::{SqlRiskLevel, SqlSafetyReport};

pub(crate) fn is_mongo_syntax(trimmed: &str) -> bool {
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with("db.") || lower.starts_with("db[") || trimmed.starts_with('{')
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MongoRisk {
    Safe,
    Mutating,
    MassWrite,
    Destructive,
}

fn classify_mongo_risk(trimmed: &str) -> MongoRisk {
    const DESTRUCTIVE: &[&str] = &[".drop(", ".dropdatabase(", ".dropindexes("];
    const MASS_WRITE: &[&str] = &[".deletemany(", ".updatemany("];
    const MUTATING: &[&str] = &[
        ".insertone(",
        ".insertmany(",
        ".updateone(",
        ".updatemany(",
        ".replaceone(",
        ".deleteone(",
        ".deletemany(",
        ".findoneanddelete(",
        ".findoneandupdate(",
        ".findoneandreplace(",
        ".bulkwrite(",
        ".createindex(",
        ".dropindex(",
        ".renamecollection(",
    ];
    let compact: String = trimmed
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();

    if DESTRUCTIVE.iter().any(|p| compact.contains(p)) {
        return MongoRisk::Destructive;
    }
    if trimmed.starts_with('{') {
        const JSON_DESTRUCTIVE: &[&str] = &["\"drop\":", "\"dropdatabase\":", "\"dropindexes\":"];
        const JSON_MUTATING: &[&str] = &[
            "\"delete\":",
            "\"update\":",
            "\"insert\":",
            "\"createindexes\":",
            "\"renamecollection\":",
        ];
        if JSON_DESTRUCTIVE.iter().any(|p| compact.contains(p)) {
            return MongoRisk::Destructive;
        }
        if JSON_MUTATING.iter().any(|p| compact.contains(p)) {
            return MongoRisk::Mutating;
        }
        return MongoRisk::Safe;
    }
    for pat in MASS_WRITE {
        if let Some(pos) = compact.find(pat) {
            let after = &compact[pos + pat.len()..];
            if after.starts_with("{})") || after.starts_with("{},") {
                return MongoRisk::MassWrite;
            }
        }
    }
    if MUTATING.iter().any(|p| compact.contains(p)) {
        return MongoRisk::Mutating;
    }
    MongoRisk::Safe
}

pub(crate) fn analyze_mongo_command(env: EnvTier, read_only: bool, trimmed: &str) -> SqlSafetyReport {
    let risk = classify_mongo_risk(trimmed);
    let mut warnings = Vec::new();
    let mut level = SqlRiskLevel::Safe;
    let mut requires_confirmation = false;

    if read_only && risk != MongoRisk::Safe {
        level = SqlRiskLevel::Danger;
        warnings.push("Read-Only Lock is active: mutating MongoDB operations are blocked.".into());
    }
    match risk {
        MongoRisk::Safe => {}
        MongoRisk::Destructive => {
            level = SqlRiskLevel::Danger;
            requires_confirmation = true;
            warnings.push("MongoDB command contains destructive drop/dropDatabase operation.".into());
        }
        MongoRisk::MassWrite => {
            level = if matches!(env, EnvTier::Staging | EnvTier::Prod) {
                SqlRiskLevel::Danger
            } else if level == SqlRiskLevel::Safe {
                SqlRiskLevel::Caution
            } else {
                level
            };
            requires_confirmation = true;
            warnings.push("updateMany/deleteMany uses an empty {} filter.".into());
        }
        MongoRisk::Mutating => {
            if matches!(env, EnvTier::Staging | EnvTier::Prod) {
                if level == SqlRiskLevel::Safe {
                    level = SqlRiskLevel::Caution;
                }
                requires_confirmation = true;
                warnings.push(format!(
                    "Mutating MongoDB command targets {:?} environment — verify before executing.",
                    env
                ));
            }
        }
    }

    SqlSafetyReport {
        level,
        warnings,
        impact_preview_sql: None,
        requires_confirmation,
    }
}

pub(crate) fn check_mongo_command(env: EnvTier, read_only: bool, trimmed: &str) -> Result<(), DbError> {
    let risk = classify_mongo_risk(trimmed);
    if read_only && risk != MongoRisk::Safe {
        return Err(DbError::GuardBlocked(
            "read-only connection blocks mutating MongoDB operations".into(),
        ));
    }
    if env == EnvTier::Prod {
        match risk {
            MongoRisk::Destructive => {
                return Err(DbError::GuardBlocked(
                    "PROD guard blocks MongoDB drop/dropDatabase without explicit override".into(),
                ));
            }
            MongoRisk::MassWrite => {
                return Err(DbError::GuardBlocked(
                    "PROD guard blocks MongoDB updateMany/deleteMany with empty {} filter".into(),
                ));
            }
            MongoRisk::Safe | MongoRisk::Mutating => {}
        }
    }
    Ok(())
}
