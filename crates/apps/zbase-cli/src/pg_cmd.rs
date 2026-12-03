use crate::export_cmd::apply_export_flags;
use crate::monitor_cmd::run_and_print_monitor;
use crate::plan_cmd::run_and_print_plan;
use crate::print_result_set;
use zbase_core::{AuthMode, ConnectionProfile, DbDriver, DbError, DbKind, EnvTier, RuntimeSecret};
use zbase_postgres::PostgresDriver;

pub fn cmd_postgres(args: &[String]) -> Result<(), DbError> {
    if args.is_empty() || args.iter().any(|a| a == "--help" || a == "-h") {
        print_pg_help();
        return Ok(());
    }
    let (profile, secret, action, rest) = parse_pg_args(args)?;
    let session = PostgresDriver.connect_with_secret(&profile, &secret)?;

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
                None => ("public", target.as_str()),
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
            "unknown postgres action '{other}' (expected query, plan, or schema)"
        ))),
    }
}

pub(crate) fn parse_pg_args(
    args: &[String],
) -> Result<(ConnectionProfile, RuntimeSecret, String, Vec<String>), DbError> {
    let mut host = "127.0.0.1".to_string();
    let mut port = 5432u16;
    let mut database = "postgres".to_string();
    let mut username = "postgres".to_string();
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
        DbError::InvalidArgument("missing postgres action (query | plan | schema)".into())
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
        id: format!("postgres:{host}:{port}/{database}"),
        name: format!("{host}/{database}"),
        kind: DbKind::Postgres,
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

fn print_pg_help() {
    println!(
        "Usage: zbase-cli postgres [OPTIONS] <ACTION>\n\
         \x20 --host <host> --port <port> --db <db> --user <user> --password-env <var>\n\
         \x20 --env <dev|staging|prod> --read-only\n\
         Actions:\n\
         \x20 query \"<sql>\" [--export-csv|--export-json|--export-md|--export-sql <path>]\n\
         \x20 plan \"<sql>\" [--actual]\n\
         \x20 schema <table-or-schema.table>"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vec_args(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn parses_postgres_flags_and_rejects_invalid_inputs() {
        std::env::set_var("ZBASE_PG_TEST_PW", "PgSecret!");
        let (prof, sec, act, rest) = parse_pg_args(&vec_args(&[
            "--host",
            "10.0.0.9",
            "--port",
            "5433",
            "--db",
            "analytics",
            "--user",
            "bi_ro",
            "--password-env",
            "ZBASE_PG_TEST_PW",
            "--env",
            "prod",
            "--read-only",
            "plan",
            "SELECT 1",
            "--actual",
        ]))
        .expect("parse pg");
        std::env::remove_var("ZBASE_PG_TEST_PW");

        assert_eq!(prof.kind, DbKind::Postgres);
        assert_eq!(prof.port, 5433);
        assert_eq!(prof.database, "analytics");
        assert_eq!(prof.env, EnvTier::Prod);
        assert!(prof.read_only);
        assert_eq!(sec.password.as_deref(), Some("PgSecret!"));
        assert_eq!(act, "plan");
        assert_eq!(rest, vec!["SELECT 1", "--actual"]);
        assert!(parse_pg_args(&vec_args(&["--bad", "query"])).is_err());
    }
}
