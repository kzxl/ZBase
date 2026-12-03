use crate::export_cmd::apply_export_flags;
use crate::monitor_cmd::run_and_print_monitor;
use crate::plan_cmd::run_and_print_plan;
use crate::print_result_set;
use zbase_core::{AuthMode, ConnectionProfile, DbDriver, DbError, DbKind, EnvTier, RuntimeSecret};
use zbase_mysql::MysqlDriver;

pub fn cmd_mysql(args: &[String]) -> Result<(), DbError> {
    if args.is_empty() || args.iter().any(|a| a == "--help" || a == "-h") {
        print_mysql_help();
        return Ok(());
    }
    let (profile, secret, action, rest) = parse_mysql_args(args)?;
    let session = MysqlDriver.connect_with_secret(&profile, &secret)?;

    match action.as_str() {
        "query" => {
            let sql = rest.first().ok_or_else(|| {
                DbError::InvalidArgument("missing SQL argument after 'query'".into())
            })?;
            let out = session.execute(sql)?;
            for rs in &out.result_sets {
                print_result_set(rs);
            }
            if let Some(first_rs) = out.result_sets.first() {
                apply_export_flags(&rest, first_rs, false)?;
            }
            for msg in &out.messages {
                println!("[{:?}] {}", msg.severity, msg.text);
            }
            println!("Elapsed: {} ms", out.elapsed_ms);
            Ok(())
        }
        "plan" => {
            let sql = rest.first().ok_or_else(|| {
                DbError::InvalidArgument("missing SQL argument after 'plan'".into())
            })?;
            let actual = rest.iter().any(|a| a == "--actual");
            run_and_print_plan(session.as_ref(), sql, actual)
        }
        "monitor" => run_and_print_monitor(session.as_ref()),
        "schema" => {
            let target = rest.first().ok_or_else(|| {
                DbError::InvalidArgument("missing table name after 'schema'".into())
            })?;
            let (schema, table) = match target.split_once('.') {
                Some((s, t)) => (s, t),
                None => (profile.database.as_str(), target.as_str()),
            };
            let info = session.inspect_table(schema, table)?;
            println!(
                "Schema: {}.{} ({} columns, {} indexes)",
                info.schema,
                info.name,
                info.columns.len(),
                info.indexes.len()
            );
            for c in &info.columns {
                let pk = if c.is_primary_key { "PK" } else { "-" };
                let nul = if c.nullable { "NULL" } else { "NOT NULL" };
                let dflt = c.default_expr.as_deref().unwrap_or("-");
                println!("  {} | {} | {} | {} | {}", c.name, c.sql_type, pk, nul, dflt);
            }
            for ix in &info.indexes {
                println!("  [IDX] {} ({})", ix.name, ix.columns.join(", "));
            }
            Ok(())
        }
        other => Err(DbError::InvalidArgument(format!(
            "unknown mysql action '{other}' (expected query, plan, monitor, or schema)"
        ))),
    }
}

pub(crate) fn parse_mysql_args(
    args: &[String],
) -> Result<(ConnectionProfile, RuntimeSecret, String, Vec<String>), DbError> {
    let mut host = "127.0.0.1".to_string();
    let mut port = 3306u16;
    let mut database = String::new();
    let mut username = "root".to_string();
    let mut password_env: Option<String> = None;
    let mut read_only = false;
    let mut env = EnvTier::Dev;
    let mut action: Option<String> = None;
    let mut rest: Vec<String> = Vec::new();
    let mut i = 0usize;

    while i < args.len() {
        let arg = &args[i];
        if action.is_some() {
            rest.push(arg.clone());
            i += 1;
            continue;
        }
        match arg.as_str() {
            "--host" => {
                i += 1;
                host = next_val(args, i, "--host")?;
            }
            "--port" => {
                i += 1;
                let raw = next_val(args, i, "--port")?;
                port = raw
                    .parse::<u16>()
                    .map_err(|_| DbError::InvalidArgument(format!("invalid port '{raw}'")))?;
            }
            "--db" => {
                i += 1;
                database = next_val(args, i, "--db")?;
            }
            "--user" => {
                i += 1;
                username = next_val(args, i, "--user")?;
            }
            "--password-env" => {
                i += 1;
                password_env = Some(next_val(args, i, "--password-env")?);
            }
            "--read-only" => read_only = true,
            "--env" => {
                i += 1;
                let raw = next_val(args, i, "--env")?;
                env = match raw.to_ascii_lowercase().as_str() {
                    "dev" => EnvTier::Dev,
                    "staging" => EnvTier::Staging,
                    "prod" => EnvTier::Prod,
                    _ => return Err(DbError::InvalidArgument(format!("invalid --env '{raw}'"))),
                };
            }
            s if s.starts_with("--") => {
                return Err(DbError::InvalidArgument(format!("unknown flag '{s}'")));
            }
            s => action = Some(s.to_string()),
        }
        i += 1;
    }

    let action = action.ok_or_else(|| {
        DbError::InvalidArgument("missing mysql action (query | plan | monitor | schema)".into())
    })?;

    let secret = if let Some(var) = password_env {
        let pw = std::env::var(&var).map_err(|_| {
            DbError::InvalidArgument(format!("environment variable '{var}' is not set"))
        })?;
        RuntimeSecret::with_password(pw)
    } else {
        RuntimeSecret::empty()
    };

    let profile = ConnectionProfile {
        id: format!("mysql:{host}:{port}/{database}"),
        name: format!("{host}/{database}"),
        kind: DbKind::Mysql,
        host,
        port,
        database,
        env,
        read_only,
        auth: AuthMode::SqlPassword { username },
        trust_cert: false,
        instance_name: None,
        pinned: false,
        last_used_at: None,
        save_password: false,
        ssl_mode: zbase_core::SslMode::Prefer,
        ca_cert_path: None,
        ssh_tunnel: None,
    };
    Ok((profile, secret, action, rest))
}

fn next_val(args: &[String], idx: usize, flag: &str) -> Result<String, DbError> {
    args.get(idx)
        .cloned()
        .ok_or_else(|| DbError::InvalidArgument(format!("missing value after {flag}")))
}

fn print_mysql_help() {
    println!(
        "Usage: zbase-cli mysql [--host <h>] [--port <3306>] [--db <d>] [--user <u>] [--password-env <VAR>] [--read-only] [--env dev|staging|prod] <ACTION> [ARGS]

Actions:
  query \"<sql>\" [--export-csv|--export-json|--export-md|--export-sql <path>]
  plan \"<sql>\"
  monitor
  schema [db.]<table>"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mysql_cli_flags_cleanly() {
        let args: Vec<String> = [
            "--host",
            "10.0.0.9",
            "--port",
            "3307",
            "--db",
            "shop",
            "--user",
            "app",
            "--read-only",
            "query",
            "SELECT 1",
        ]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
        let (prof, _, action, rest) = parse_mysql_args(&args).expect("parse mysql args");
        assert_eq!(prof.kind, DbKind::Mysql);
        assert_eq!(prof.port, 3307);
        assert_eq!(prof.database, "shop");
        assert!(prof.read_only);
        assert_eq!(action, "query");
        assert_eq!(rest, vec!["SELECT 1"]);
    }
}
