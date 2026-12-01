use zbase_core::{ParameterDef, ParameterDirection};
use zbase_dialect::{canonicalize_sql, SqlDialectKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamValue {
    pub def: ParameterDef,
    pub value_sql: Option<String>,
}

/// Normalizes a T-SQL module header into idempotent `CREATE OR ALTER ...` syntax for safe deployment.
pub fn to_create_or_alter(sql: &str) -> String {
    canonicalize_sql(sql, SqlDialectKind::TSql)
}

/// Returns `true` when SQL Server `ProductVersion` supports `CREATE OR ALTER` (SQL Server 2016 SP1 / 13.0.4001+).
pub fn supports_create_or_alter(product_version: &str) -> bool {
    let mut parts = product_version.trim().split('.');
    let major: u32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    let _minor: u32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    let build: u32 = parts.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    major >= 14 || (major == 13 && build >= 4001)
}

/// Builds a version-aware deploy script (`CREATE OR ALTER` on 2016 SP1+, `ALTER` fallback on legacy servers).
pub fn build_deploy_script(definition: &str, supports_coa: bool) -> String {
    let canonical = to_create_or_alter(definition);
    if supports_coa {
        return canonical;
    }
    let mut out = String::with_capacity(canonical.len());
    let mut replaced = false;
    for (idx, line) in canonical.lines().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        if !replaced {
            let trimmed = line.trim_start();
            if let Some(rest) = trimmed.strip_prefix("CREATE OR ALTER ") {
                let indent = line.len() - trimmed.len();
                out.push_str(&line[..indent]);
                out.push_str("ALTER ");
                out.push_str(rest);
                replaced = true;
                continue;
            }
        }
        out.push_str(line);
    }
    if canonical.ends_with('\n') && !out.is_empty() {
        out.push('\n');
    }
    out
}

/// Synthesizes a T-SQL `EXEC` harness capturing `RETURN` code, `OUTPUT` parameters, and optional `DryRun` rollback.
pub fn build_exec_script(
    schema: &str,
    name: &str,
    params: &[ParamValue],
    dry_run: bool,
) -> String {
    let mut lines: Vec<String> = Vec::new();
    if dry_run {
        lines.push("SET XACT_ABORT ON;".to_string());
        lines.push("BEGIN TRANSACTION;".to_string());
    }
    lines.push("DECLARE @__ret INT;".to_string());

    let mut out_vars: Vec<String> = Vec::new();
    let mut call_args: Vec<String> = Vec::new();

    for p in params {
        let param_ident = normalize_param_name(&p.def.name);
        match p.def.direction {
            ParameterDirection::In => {
                let expr = p.value_sql.as_deref().unwrap_or("NULL");
                call_args.push(format!("{param_ident} = {expr}"));
            }
            ParameterDirection::Out | ParameterDirection::InOut => {
                let var = format!("@__out_{}", param_ident.trim_start_matches('@'));
                let init = if p.def.direction == ParameterDirection::InOut {
                    format!(" = {}", p.value_sql.as_deref().unwrap_or("NULL"))
                } else {
                    String::new()
                };
                lines.push(format!("DECLARE {var} {}{init};", p.def.sql_type));
                call_args.push(format!("{param_ident} = {var} OUTPUT"));
                out_vars.push(format!("{var} AS [{param_ident}]"));
            }
        }
    }

    let qualified = format!("[{schema}].[{name}]");
    if call_args.is_empty() {
        lines.push(format!("EXEC @__ret = {qualified};"));
    } else {
        lines.push(format!("EXEC @__ret = {qualified} {};", call_args.join(", ")));
    }

    if out_vars.is_empty() {
        lines.push("SELECT @__ret AS [ReturnCode];".to_string());
    } else {
        lines.push(format!(
            "SELECT @__ret AS [ReturnCode], {};",
            out_vars.join(", ")
        ));
    }

    if dry_run {
        lines.push("IF @@TRANCOUNT > 0 ROLLBACK TRANSACTION;".to_string());
    }

    lines.join("\n")
}

fn normalize_param_name(name: &str) -> String {
    if name.starts_with('@') {
        name.to_string()
    } else {
        format!("@{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_procedure_header_to_create_or_alter() {
        let raw = "CREATE PROCEDURE dbo.usp_Ping AS SELECT 1;\n";
        let out = to_create_or_alter(raw);
        assert!(out.starts_with("CREATE OR ALTER PROCEDURE dbo.usp_Ping"));
    }

    #[test]
    fn builds_normal_and_dry_run_exec_scripts() {
        let params = vec![
            ParamValue {
                def: ParameterDef {
                    name: "@InvoiceId".into(),
                    sql_type: "INT".into(),
                    direction: ParameterDirection::In,
                    has_default: false,
                    default_expr: None,
                },
                value_sql: Some("42".into()),
            },
            ParamValue {
                def: ParameterDef {
                    name: "@OutStatus".into(),
                    sql_type: "NVARCHAR(64)".into(),
                    direction: ParameterDirection::Out,
                    has_default: false,
                    default_expr: None,
                },
                value_sql: None,
            },
        ];

        let normal = build_exec_script("dbo", "usp_PostInvoice", &params, false);
        assert!(!normal.contains("ROLLBACK TRANSACTION"));
        assert!(normal.contains("EXEC @__ret = [dbo].[usp_PostInvoice] @InvoiceId = 42, @OutStatus = @__out_OutStatus OUTPUT;"));
        assert!(normal.contains("SELECT @__ret AS [ReturnCode], @__out_OutStatus AS [@OutStatus];"));

        let dry = build_exec_script("dbo", "usp_PostInvoice", &params, true);
        assert!(dry.starts_with("SET XACT_ABORT ON;\nBEGIN TRANSACTION;"));
        assert!(dry.ends_with("IF @@TRANCOUNT > 0 ROLLBACK TRANSACTION;"));
    }

    #[test]
    fn detects_create_or_alter_support_by_product_version() {
        assert!(!supports_create_or_alter("11.0.2100.60"));
        assert!(!supports_create_or_alter("12.0.2000.8"));
        assert!(!supports_create_or_alter("13.0.1601.5"));
        assert!(supports_create_or_alter("13.0.4001.0"));
        assert!(supports_create_or_alter("15.0.2000.5"));
        assert!(supports_create_or_alter("16.0.1000.6"));
        assert!(!supports_create_or_alter(""));
        assert!(!supports_create_or_alter("invalid"));
    }

    #[test]
    fn builds_deploy_script_with_legacy_alter_fallback() {
        let raw = "CREATE PROCEDURE dbo.usp_Ping AS SELECT 1;\n";
        assert!(build_deploy_script(raw, true).starts_with("CREATE OR ALTER PROCEDURE dbo.usp_Ping"));
        assert!(build_deploy_script(raw, false).starts_with("ALTER PROCEDURE dbo.usp_Ping"));
    }
}
