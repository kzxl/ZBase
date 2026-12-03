#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented
    )
)]

mod export_cmd;
mod mongo_cmd;
mod monitor_cmd;
mod mssql_cmd;
mod mysql_cmd;
mod pg_cmd;
mod plan_cmd;

use export_cmd::{apply_export_flags, flag_value};
use monitor_cmd::run_and_print_monitor;
use plan_cmd::run_and_print_plan;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use zbase_catalog::CatalogIndex;
use zbase_core::{
    ConnectionProfile, DbDriver, DbError, ObjectDependency, ProgrammableKind, ProgrammableObject,
    ResultSet,
};
use zbase_dialect::{format_sql, FormatOptions, SqlDialectKind};
use zbase_git::{compute_drift, pull_objects_to_dir, unified_diff};
use zbase_sqlite::SqliteDriver;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(err) = run(&args) {
        eprintln!("zbase-cli error: {err}");
        std::process::exit(1);
    }
}

fn run(args: &[String]) -> Result<(), DbError> {
    match args.first().map(String::as_str) {
        Some("sqlite") => cmd_sqlite(&args[1..]),
        Some("mssql") => mssql_cmd::cmd_mssql(&args[1..]),
        Some("mysql") => mysql_cmd::cmd_mysql(&args[1..]),
        Some("postgres") => pg_cmd::cmd_postgres(&args[1..]),
        Some("mongo") => mongo_cmd::cmd_mongo(&args[1..]),
        Some("format") => cmd_format(&args[1..]),
        Some("sp-search") => cmd_sp_search(&args[1..]),
        Some("git-drift") => cmd_git_drift(&args[1..]),
        _ => {
            println!(
                "Usage:\n  zbase-cli sqlite <path-or-:memory:> --query \"<sql>\" [--plan [--actual]] [--export-csv|--export-json|--export-md|--export-sql <path>]\n  zbase-cli mssql [OPTIONS] <query|plan|sp-pull|git-drift|sp-search|schema>\n  zbase-cli postgres [OPTIONS] <query|plan|schema>\n  zbase-cli mongo [OPTIONS] <query|plan|schema|collections|monitor>\n  zbase-cli format [--dialect tsql|sqlite|postgres|mysql|mongo|ansi] [--indent <n>] [--no-upper] \"<sql>\"\n  zbase-cli sp-search --demo [term]\n  zbase-cli git-drift --demo"
            );
            Ok(())
        }
    }
}

fn cmd_sqlite(args: &[String]) -> Result<(), DbError> {
    let target = args
        .first()
        .ok_or_else(|| DbError::InvalidArgument("missing sqlite path or :memory:".into()))?;

    let mut profile = ConnectionProfile::sqlite_memory("cli");
    profile.host = target.clone();
    let session = SqliteDriver.connect(&profile)?;

    if args.iter().any(|a| a == "--monitor") {
        return run_and_print_monitor(session.as_ref());
    }

    let sql = flag_value(args, "--query")
        .ok_or_else(|| DbError::InvalidArgument("missing --query <sql> flag".into()))?;

    if args.iter().any(|a| a == "--plan") {
        let actual = args.iter().any(|a| a == "--actual");
        return run_and_print_plan(session.as_ref(), sql, actual);
    }

    let out = session.execute(sql)?;
    for rs in &out.result_sets {
        print_result_set(rs);
    }
    if let Some(first_rs) = out.result_sets.first() {
        apply_export_flags(args, first_rs, false)?;
    }
    for msg in &out.messages {
        println!("[{:?}] {}", msg.severity, msg.text);
    }
    println!("Elapsed: {} ms", out.elapsed_ms);
    Ok(())
}

fn cmd_format(args: &[String]) -> Result<(), DbError> {
    let formatted = parse_and_format(args)?;
    println!("{formatted}");
    Ok(())
}

fn parse_and_format(args: &[String]) -> Result<String, DbError> {
    let mut dialect = SqlDialectKind::TSql;
    let mut opts = FormatOptions::default();
    let mut sql: Option<&str> = None;
    let mut i = 0usize;

    while i < args.len() {
        match args[i].as_str() {
            "--dialect" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| DbError::InvalidArgument("missing value after --dialect".into()))?;
                dialect = match raw.to_ascii_lowercase().as_str() {
                    "tsql" | "mssql" => SqlDialectKind::TSql,
                    "sqlite" => SqlDialectKind::Sqlite,
                    "postgres" | "pg" | "ansi" => SqlDialectKind::Postgres,
                    "mysql" => SqlDialectKind::Mysql,
                    "mongo" | "mongodb" => SqlDialectKind::Mongo,
                    _ => return Err(DbError::InvalidArgument(format!("unknown dialect '{raw}'"))),
                };
            }
            "--indent" => {
                i += 1;
                let raw = args
                    .get(i)
                    .ok_or_else(|| DbError::InvalidArgument("missing value after --indent".into()))?;
                opts.indent_spaces = raw
                    .parse::<usize>()
                    .map_err(|_| DbError::InvalidArgument(format!("invalid --indent '{raw}'")))?;
            }
            "--no-upper" => opts.uppercase_keywords = false,
            flag if flag.starts_with("--") => {
                return Err(DbError::InvalidArgument(format!("unknown flag '{flag}'")));
            }
            raw_sql => sql = Some(raw_sql),
        }
        i += 1;
    }

    let raw_sql = sql.ok_or_else(|| DbError::InvalidArgument("missing SQL argument for format".into()))?;
    Ok(format_sql(raw_sql, dialect, &opts))
}

pub(crate) fn print_result_set(rs: &ResultSet) {
    let headers: Vec<&str> = rs.columns.iter().map(|c| c.name.as_str()).collect();
    println!("{}", headers.join(" | "));
    println!("{}", "-".repeat(headers.join(" | ").len().max(12)));
    for row in 0..rs.row_count() {
        let cells: Vec<String> = (0..rs.column_count())
            .map(|c| rs.format_cell(row, c).into_owned())
            .collect();
        println!("{}", cells.join(" | "));
    }
}

fn cmd_sp_search(args: &[String]) -> Result<(), DbError> {
    if !args.iter().any(|a| a == "--demo") {
        return Err(DbError::InvalidArgument("pass --demo to run sample FTS5 search".into()));
    }
    let query = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map(String::as_str)
        .unwrap_or("StockLedger");

    let index = CatalogIndex::open_in_memory()?;
    let (objs, deps) = demo_mssql_objects();
    index.upsert_objects(&objs)?;
    index.replace_dependencies(&deps)?;

    println!("FTS5 Search for '{query}':");
    for hit in index.search(query, 10)? {
        println!(
            "  - [{}] {}.{} :: {}",
            hit.kind.as_str(),
            hit.schema,
            hit.name,
            hit.snippet.replace('\n', " ")
        );
    }

    println!("Dependencies of dbo.usp_PostInvoice:");
    for d in index.uses("dbo.usp_PostInvoice")? {
        println!("  -> {} ({})", d.callee_key, d.relation);
    }
    Ok(())
}

fn cmd_git_drift(args: &[String]) -> Result<(), DbError> {
    if !args.iter().any(|a| a == "--demo") {
        return Err(DbError::InvalidArgument("pass --demo to run sample Git drift check".into()));
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp_root: PathBuf = std::env::temp_dir().join(format!("zbase_cli_demo_{nanos}"));

    let (mut db_objs, _) = demo_mssql_objects();
    let pulled = pull_objects_to_dir(&db_objs, &temp_root, "erp_prod", SqlDialectKind::TSql)?;
    println!("Pulled {pulled} objects to {}", temp_root.display());

    let old_sql = db_objs[0].definition.clone();
    db_objs[0].definition = format!(
        "{}\n    -- Hotfix: enforce warehouse lock\n",
        old_sql.trim_end()
    );

    println!("Drift status:");
    for d in compute_drift(&db_objs, &temp_root, "erp_prod", SqlDialectKind::TSql)? {
        println!(
            "  [{:14}] {} ({})",
            d.kind.as_str(),
            d.object_key,
            d.rel_path.display()
        );
    }

    println!(
        "\n{}",
        unified_diff(
            "git/dbo.usp_PostInvoice.sql",
            &old_sql,
            "db/dbo.usp_PostInvoice.sql",
            &db_objs[0].definition
        )
    );
    let _ = fs::remove_dir_all(&temp_root);
    Ok(())
}

fn demo_mssql_objects() -> (Vec<ProgrammableObject>, Vec<ObjectDependency>) {
    let objs = vec![
        ProgrammableObject {
            schema: "dbo".into(),
            name: "usp_PostInvoice".into(),
            kind: ProgrammableKind::Procedure,
            definition: "CREATE PROCEDURE dbo.usp_PostInvoice @InvoiceId INT\nAS\nBEGIN\n    INSERT INTO dbo.StockLedger (InvoiceId, Qty)\n    SELECT Id, Qty FROM dbo.InvoiceLines WHERE InvoiceId = @InvoiceId;\nEND;\n".into(),
            parameters: Vec::new(),
        },
        ProgrammableObject {
            schema: "dbo".into(),
            name: "vw_PendingOrders".into(),
            kind: ProgrammableKind::View,
            definition: "CREATE VIEW dbo.vw_PendingOrders AS SELECT Id, Code, Total FROM dbo.Invoices WHERE Status = 'PENDING';\n".into(),
            parameters: Vec::new(),
        },
    ];
    let deps = vec![
        ObjectDependency {
            caller_key: "dbo.usp_PostInvoice".into(),
            callee_key: "dbo.StockLedger".into(),
            relation: "WRITE".into(),
        },
        ObjectDependency {
            caller_key: "dbo.usp_PostInvoice".into(),
            callee_key: "dbo.InvoiceLines".into(),
            relation: "READ".into(),
        },
    ];
    (objs, deps)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vec_args(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn formats_sql_via_cli_options() {
        let out = parse_and_format(&vec_args(&[
            "--dialect",
            "tsql",
            "--indent",
            "2",
            "select a, b from dbo.Orders where id = 1",
        ]))
        .expect("format");
        assert_eq!(out, "SELECT\n  a,\n  b\nFROM dbo.Orders\nWHERE id = 1");

        let no_up = parse_and_format(&vec_args(&[
            "--dialect",
            "ansi",
            "--no-upper",
            "select a from t",
        ]))
        .expect("no-upper");
        assert_eq!(no_up, "select\n    a\nfrom t");
        assert!(parse_and_format(&vec_args(&["--dialect", "oracle", "select 1"])).is_err());
    }

    #[test]
    fn runs_sqlite_plan_flag() {
        cmd_sqlite(&vec_args(&[
            ":memory:",
            "--query",
            "SELECT 1 AS id, 'ok' AS status",
            "--plan",
            "--actual",
        ]))
        .expect("sqlite plan");
    }
}
