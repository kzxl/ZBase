use crate::export_cmd::apply_export_flags;
use crate::monitor_cmd::run_and_print_monitor;
use crate::plan_cmd::run_and_print_plan;
use crate::print_result_set;
use zbase_core::{AuthMode, ConnectionProfile, DbDriver, DbError, DbKind, EnvTier, RuntimeSecret};
use zbase_mongo::MongoDriver;

pub fn cmd_mongo(args: &[String]) -> Result<(), DbError> {
    if args.is_empty() || args.iter().any(|a| a == "--help" || a == "-h") {
        print_mongo_help();
        return Ok(());
    }
    let (profile, secret, action, rest) = parse_mongo_args(args)?;
    let session = MongoDriver.connect_with_secret(&profile, &secret)?;

    match action.as_str() {
        "query" => {
            let script = rest.first().ok_or_else(|| {
                DbError::InvalidArgument("missing query script after 'query'".into())
            })?;
            let out = session.execute(script)?;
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
            let script = rest.first().ok_or_else(|| {
                DbError::InvalidArgument("missing query script after 'plan'".into())
            })?;
            let actual = rest.iter().any(|a| a == "--actual");
            run_and_print_plan(session.as_ref(), script, actual)
        }
        "monitor" => run_and_print_monitor(session.as_ref()),
        "collections" => {
            let nodes = session.list_nodes(Some("folder:tables"))?;
            for n in &nodes {
                println!("{}", n.label);
            }
            println!("Total: {} collection(s)", nodes.len());
            Ok(())
        }
        "schema" => {
            let target = rest.first().ok_or_else(|| {
                DbError::InvalidArgument("missing collection name after 'schema'".into())
            })?;
            let info = session.inspect_table(&profile.database, target)?;
            println!(
                "Collection: {}.{} ({} fields, {} indexes)",
                info.schema,
                info.name,
                info.columns.len(),
                info.indexes.len()
            );
            for c in &info.columns {
                let pk = if c.is_primary_key { "PK" } else { "-" };
                let nul = if c.nullable { "NULL" } else { "NOT NULL" };
                println!("  {} | {} | {} | {}", c.name, c.sql_type, pk, nul);
            }
            for ix in &info.indexes {
                println!("  [IDX] {} ({})", ix.name, ix.columns.join(", "));
            }
            Ok(())
        }
        other => Err(DbError::InvalidArgument(format!(
            "unknown mongo action '{other}' (expected query, plan, schema, collections, or monitor)"
        ))),
    }
}

pub(crate) fn parse_mongo_args(
    args: &[String],
) -> Result<(ConnectionProfile, RuntimeSecret, String, Vec<String>), DbError> {
    let mut uri: Option<String> = None;
    let mut host = "127.0.0.1".to_string();
    let mut port = 27017u16;
    let mut database = "test".to_string();
    let mut username = String::new();
    let mut password_env: Option<String> = None;
    let mut auth_source: Option<String> = None;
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
            "--uri" => {
                i += 1;
                uri = Some(next_val(args, i, "--uri")?);
            }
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
            "--auth-source" => {
                i += 1;
                auth_source = Some(next_val(args, i, "--auth-source")?);
            }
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
            s => action = Some(s.to_string()),
        }
        i += 1;
    }

    let action = action.ok_or_else(|| {
        DbError::InvalidArgument(
            "missing mongo action (query | plan | schema | collections | monitor)".into(),
        )
    })?;

    let secret = if let Some(var) = password_env {
        let pw = std::env::var(&var).map_err(|_| {
            DbError::InvalidArgument(format!("environment variable '{var}' is not set"))
        })?;
        RuntimeSecret::with_password(pw)
    } else {
        RuntimeSecret::empty()
    };

    let auth = if username.trim().is_empty() {
        AuthMode::None
    } else {
        AuthMode::SqlPassword { username }
    };
    let final_host = uri.unwrap_or(host);
    let mut profile = ConnectionProfile::mongo(
        format!("{final_host}/{database}"),
        final_host,
        port,
        database,
        env,
        auth,
        trust_cert,
    );
    profile.kind = DbKind::Mongo;
    profile.read_only = read_only;
    profile.instance_name = auth_source;

    Ok((profile, secret, action, rest))
}

fn next_val(args: &[String], idx: usize, flag: &str) -> Result<String, DbError> {
    args.get(idx)
        .cloned()
        .ok_or_else(|| DbError::InvalidArgument(format!("missing value after {flag}")))
}

fn print_mongo_help() {
    println!(
        "Usage: zbase-cli mongo [OPTIONS] <ACTION>\n\
         \x20 --uri <mongodb-uri> | --host <host> --port <port> --db <db>\n\
         \x20 --user <user> --password-env <var> --auth-source <db> --trust-cert\n\
         \x20 --env <dev|staging|prod> --read-only\n\
         Actions:\n\
         \x20 query \"<db.coll.find(...)>\" [--export-csv|--export-json|--export-md|--export-sql <path>]\n\
         \x20 plan \"<db.coll.find(...)>\" [--actual]\n\
         \x20 schema <collection>\n\
         \x20 collections\n\
         \x20 monitor"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vec_args(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn parses_mongo_standard_and_uri_flags() {
        std::env::set_var("ZBASE_MONGO_TEST_PW", "MongoSecret!");
        let (prof, sec, act, rest) = parse_mongo_args(&vec_args(&[
            "--host",
            "10.0.0.12",
            "--port",
            "27018",
            "--db",
            "erp",
            "--user",
            "mongoadmin",
            "--password-env",
            "ZBASE_MONGO_TEST_PW",
            "--auth-source",
            "admin",
            "--trust-cert",
            "--env",
            "prod",
            "--read-only",
            "plan",
            "db.orders.find({})",
            "--actual",
        ]))
        .expect("parse mongo");
        std::env::remove_var("ZBASE_MONGO_TEST_PW");

        assert_eq!(prof.kind, DbKind::Mongo);
        assert_eq!(prof.port, 27018);
        assert_eq!(prof.database, "erp");
        assert_eq!(prof.instance_name.as_deref(), Some("admin"));
        assert!(prof.trust_cert);
        assert!(prof.read_only);
        assert_eq!(sec.password.as_deref(), Some("MongoSecret!"));
        assert_eq!(act, "plan");
        assert_eq!(rest, vec!["db.orders.find({})", "--actual"]);

        let (uri_prof, _, uri_act, _) = parse_mongo_args(&vec_args(&[
            "--uri",
            "mongodb+srv://cluster0.example.mongodb.net/mydb",
            "collections",
        ]))
        .expect("uri parse");
        assert!(uri_prof.host.starts_with("mongodb+srv://"));
        assert_eq!(uri_prof.auth, AuthMode::None);
        assert_eq!(uri_act, "collections");

        assert!(parse_mongo_args(&vec_args(&["--unknown", "query"])).is_err());
    }
}
