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
}
