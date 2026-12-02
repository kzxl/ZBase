use crate::export_cmd::{apply_export_flags, flag_value};
use crate::monitor_cmd::run_and_print_monitor;
use crate::plan_cmd::run_and_print_plan;
use crate::print_result_set;
use std::fs;
use std::path::PathBuf;
use zbase_catalog::CatalogIndex;
use zbase_core::{AuthMode, ConnectionProfile, DbDriver, DbError, EnvTier, RuntimeSecret};
use zbase_dialect::SqlDialectKind;
use zbase_git::{compute_drift, object_rel_path, pull_objects_to_dir, unified_diff, DriftKind};
use zbase_mssql::MssqlDriver;

pub fn cmd_mssql(args: &[String]) -> Result<(), DbError> {
    if args.is_empty() || args.iter().any(|a| a == "--help" || a == "-h") {
        print_mssql_help();
        return Ok(());
    }

    let (profile, secret, action, rest) = parse_mssql_args(args)?;
    let session = MssqlDriver.connect_with_secret(&profile, &secret)?;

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
                apply_export_flags(&rest, first_rs, true)?;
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
        "sp-pull" => {
            let out_dir: PathBuf = flag_value(&rest, "--out").unwrap_or(".").into();
            let alias = flag_value(&rest, "--alias").unwrap_or(&profile.database);
            let prog = session
                .programmable()
                .ok_or_else(|| DbError::Unsupported("programmable extension unavailable".into()))?;
            let objs = prog.list_programmables()?;
            let written = pull_objects_to_dir(&objs, &out_dir, alias, SqlDialectKind::TSql)?;
            println!(
                "Pulled {written} programmable object(s) from [{}] into {}",
                profile.database,
                out_dir.display()
            );
            Ok(())
        }
        "git-drift" => {
            let repo_dir: PathBuf = flag_value(&rest, "--repo").unwrap_or(".").into();
            let alias = flag_value(&rest, "--alias").unwrap_or(&profile.database);
            let prog = session
                .programmable()
                .ok_or_else(|| DbError::Unsupported("programmable extension unavailable".into()))?;
            let objs = prog.list_programmables()?;
            let drifts = compute_drift(&objs, &repo_dir, alias, SqlDialectKind::TSql)?;
            for entry in &drifts {
                println!(
                    "  [{:14}] {} ({})",
                    entry.kind.as_str(),
                    entry.object_key,
                    entry.rel_path.display()
                );
                if entry.kind == DriftKind::ModifiedOnDb {
                    if let Some(obj) = objs.iter().find(|o| o.key() == entry.object_key) {
                        if let Ok(rel) = object_rel_path(alias, obj) {
                            if let Ok(git_sql) = fs::read_to_string(repo_dir.join(rel)) {
                                println!(
                                    "{}",
                                    unified_diff(
                                        &format!("git/{}", obj.key()),
                                        &git_sql,
                                        &format!("db/{}", obj.key()),
                                        &obj.definition
                                    )
                                );
                            }
                        }
                    }
                }
            }
            Ok(())
        }
        "sp-search" => {
            let term = flag_value(&rest, "--query").unwrap_or("");
            let prog = session
                .programmable()
                .ok_or_else(|| DbError::Unsupported("programmable extension unavailable".into()))?;
            let objs = prog.list_programmables()?;
            let deps = prog.get_dependencies()?;
            let idx = CatalogIndex::open_in_memory()?;
            idx.upsert_objects(&objs)?;
            idx.replace_dependencies(&deps)?;
            println!("Indexed {} objects. Search hits for '{term}':", objs.len());
            for hit in idx.search(term, 20)? {
                println!(
                    "  - [{}] {}.{} :: {}",
                    hit.kind.as_str(),
                    hit.schema,
                    hit.name,
                    hit.snippet.replace('\n', " ")
                );
            }
            Ok(())
        }
        "schema" => {
            let target = rest.first().ok_or_else(|| {
                DbError::InvalidArgument("missing table name after 'schema'".into())
            })?;
            let (schema, table) = match target.split_once('.') {
                Some((s, t)) => (s, t),
                None => ("dbo", target.as_str()),
            };
            let info = session.inspect_table(schema, table)?;
            println!("Schema: {}.{} ({} columns, {} indexes)", info.schema, info.name, info.columns.len(), info.indexes.len());
            for c in &info.columns {
                let pk = if c.is_primary_key { "PK" } else { "-" };
                let nul = if c.nullable { "NULL" } else { "NOT NULL" };
                let dflt = c.default_expr.as_deref().unwrap_or("-");
                println!("  {} | {} | {} | {} | {}", c.name, c.sql_type, pk, nul, dflt);
            }
            for ix in &info.indexes {
                let kind = if ix.is_primary_key {
                    "PK"
                } else if ix.is_unique {
                    "UNIQUE"
                } else {
                    "IDX"
                };
                println!("  [{}] {} ({})", kind, ix.name, ix.columns.join(", "));
            }
            Ok(())
        }
        other => Err(DbError::InvalidArgument(format!(
            "unknown mssql action '{other}' (expected query, plan, sp-pull, git-drift, sp-search, or schema)"
        ))),
    }
}

fn parse_mssql_args(
    args: &[String],
) -> Result<(ConnectionProfile, RuntimeSecret, String, Vec<String>), DbError> {
    let mut host = "127.0.0.1".to_string();
    let mut port = 1433u16;
    let mut database = "master".to_string();
    let mut instance_name: Option<String> = None;
    let mut username: Option<String> = None;
    let mut password_env: Option<String> = None;
    let mut integrated = false;
    let mut trust_cert = false;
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
            "--instance" => {
                i += 1;
                instance_name = Some(next_val(args, i, "--instance")?);
            }
            "--user" => {
                i += 1;
                username = Some(next_val(args, i, "--user")?);
            }
            "--password-env" => {
                i += 1;
                password_env = Some(next_val(args, i, "--password-env")?);
            }
            "--integrated" => integrated = true,
            "--trust-cert" => trust_cert = true,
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
            s => {
                action = Some(s.to_string());
            }
        }
        i += 1;
    }

    let action = action.ok_or_else(|| {
        DbError::InvalidArgument("missing mssql action (query | sp-pull | git-drift | sp-search)".into())
    })?;

    let (auth, secret) = if integrated {
        (AuthMode::WindowsIntegrated, RuntimeSecret::empty())
    } else if let Some(user) = username {
        let env_var = password_env.ok_or_else(|| {
            DbError::InvalidArgument("pass --password-env <VAR> when using --user".into())
        })?;
        let pass = std::env::var(&env_var).map_err(|_| {
            DbError::InvalidArgument(format!("environment variable '{env_var}' is not set"))
        })?;
        (
            AuthMode::SqlPassword { username: user },
            RuntimeSecret::with_password(pass),
        )
    } else {
        (AuthMode::WindowsIntegrated, RuntimeSecret::empty())
    };

    let mut profile =
        ConnectionProfile::mssql(format!("{host}/{database}"), host, port, database, env, auth, trust_cert);
    profile.read_only = read_only;
    profile.instance_name = instance_name;

    Ok((profile, secret, action, rest))
}

fn next_val(args: &[String], idx: usize, flag: &str) -> Result<String, DbError> {
    args.get(idx)
        .cloned()
        .ok_or_else(|| DbError::InvalidArgument(format!("missing value after {flag}")))
}

fn print_mssql_help() {
    println!(
        "Usage: zbase-cli mssql [OPTIONS] <ACTION>\n\
         \n\
         Options:\n\
         \x20 --host <host>           Server host (default: 127.0.0.1)\n\
         \x20 --port <port>           TCP port (default: 1433)\n\
         \x20 --db <database>         Database name (default: master)\n\
         \x20 --instance <name>       Named instance via SQL Browser\n\
         \x20 --user <username>       SQL Server login username\n\
         \x20 --password-env <var>    Env var holding SQL password\n\
         \x20 --integrated            Use Windows Integrated Auth (SSPI)\n\
         \x20 --trust-cert            Trust server TLS certificate\n\
         \x20 --env <dev|staging|prod> Environment safety tier (default: dev)\n\
         \x20 --read-only             Block mutating statements\n\
         \n\
         Actions:\n\
         \x20 query \"<sql>\" [--export-csv|--export-json|--export-md|--export-sql <path>] [--table <name>]\n\
         \x20 plan \"<sql>\" [--actual]\n\
         \x20 sp-pull --out <dir> [--alias <name>]\n\
         \x20 git-drift --repo <dir> [--alias <name>]\n\
         \x20 sp-search --query \"<term>\"\n\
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
    fn parses_integrated_defaults_and_full_mssql_flags() {
        let (p1, s1, a1, r1) =
            parse_mssql_args(&vec_args(&["query", "SELECT 1"])).expect("default parse");
        assert_eq!(p1.host, "127.0.0.1");
        assert_eq!(p1.port, 1433);
        assert_eq!(p1.database, "master");
        assert_eq!(p1.auth, AuthMode::WindowsIntegrated);
        assert!(s1.password.is_none());
        assert_eq!(a1, "query");
        assert_eq!(r1, vec!["SELECT 1"]);

        std::env::set_var("ZBASE_CLI_TEST_PW_1", "Secret#99");
        let (p2, s2, a2, r2) = parse_mssql_args(&vec_args(&[
            "--host",
            "192.168.19.70",
            "--port",
            "1433",
            "--db",
            "KhoMOP",
            "--instance",
            "SQLEXPRESS",
            "--user",
            "testing",
            "--password-env",
            "ZBASE_CLI_TEST_PW_1",
            "--trust-cert",
            "--read-only",
            "--env",
            "prod",
            "sp-search",
            "--query",
            "Invoice",
        ]))
        .expect("full parse");
        std::env::remove_var("ZBASE_CLI_TEST_PW_1");

        assert_eq!(p2.host, "192.168.19.70");
        assert_eq!(p2.database, "KhoMOP");
        assert_eq!(p2.instance_name.as_deref(), Some("SQLEXPRESS"));
        assert_eq!(p2.env, EnvTier::Prod);
        assert!(p2.trust_cert);
        assert!(p2.read_only);
        assert_eq!(
            p2.auth,
            AuthMode::SqlPassword {
                username: "testing".into()
            }
        );
        assert_eq!(s2.password.as_deref(), Some("Secret#99"));
        assert_eq!(a2, "sp-search");
        assert_eq!(r2, vec!["--query", "Invoice"]);
    }

    #[test]
    fn rejects_invalid_flags_missing_action_and_missing_password_env() {
        let (_, _, act, rest) =
            parse_mssql_args(&vec_args(&["--db", "KhoMOP", "schema", "dbo.Users"]))
                .expect("schema parse");
        assert_eq!(act, "schema");
        assert_eq!(rest, vec!["dbo.Users"]);

        assert!(parse_mssql_args(&vec_args(&["--host", "localhost"])).is_err());
        assert!(parse_mssql_args(&vec_args(&["--unknown", "query"])).is_err());
        assert!(parse_mssql_args(&vec_args(&["--port", "abc", "query"])).is_err());
        assert!(parse_mssql_args(&vec_args(&["--env", "qa", "query"])).is_err());
        assert!(parse_mssql_args(&vec_args(&["--user", "sa", "query"])).is_err());

        let (_, _, plan_act, plan_rest) =
            parse_mssql_args(&vec_args(&["--db", "KhoMOP", "plan", "SELECT 1", "--actual"]))
                .expect("plan parse");
        assert_eq!(plan_act, "plan");
        assert_eq!(plan_rest, vec!["SELECT 1", "--actual"]);
    }
}
