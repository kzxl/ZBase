use zbase_core::{DbError, DbSession, DbaMonitorSnapshot};

pub(crate) fn run_and_print_monitor(session: &dyn DbSession) -> Result<(), DbError> {
    let snap = session.monitor_snapshot()?;
    print!("{}", format_monitor_snapshot(&snap));
    Ok(())
}

pub(crate) fn format_monitor_snapshot(snap: &DbaMonitorSnapshot) -> String {
    let mut out = format!("DBA Monitor ({})\n", snap.engine);
    out.push_str(&format!(
        "Active / Blocking Sessions ({}):\n",
        snap.active_sessions.len()
    ));
    if snap.active_sessions.is_empty() {
        out.push_str("  (none)\n");
    } else {
        for s in &snap.active_sessions {
            let blk = s
                .blocking_session_id
                .as_deref()
                .map(|b| format!(" blk={b}"))
                .unwrap_or_default();
            let wait = s
                .wait_type
                .as_deref()
                .map(|w| format!(" wait={w}"))
                .unwrap_or_default();
            out.push_str(&format!(
                "  - [{}] {} db={} {}ms{}{}: {}\n",
                s.session_id, s.status, s.database, s.elapsed_ms, blk, wait, s.sql_preview
            ));
        }
    }

    out.push_str(&format!("Table Storage ({}):\n", snap.table_storage.len()));
    if snap.table_storage.is_empty() {
        out.push_str("  (none)\n");
    } else {
        for t in &snap.table_storage {
            let kb = t
                .total_kb
                .map(|k| format!(" | total={} KB", k))
                .unwrap_or_default();
            out.push_str(&format!("  - {} | rows={}{}\n", t.key(), t.row_count, kb));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbase_core::{ConnectionProfile, DbDriver};
    use zbase_sqlite::SqliteDriver;

    #[test]
    fn collects_and_formats_sqlite_monitor_snapshot() {
        let session = SqliteDriver
            .connect(&ConnectionProfile::sqlite_memory("mon_cli"))
            .expect("connect");
        session
            .execute("CREATE TABLE Orders (Id INTEGER PRIMARY KEY); INSERT INTO Orders VALUES (1), (2);")
            .expect("seed");
        run_and_print_monitor(session.as_ref()).expect("monitor");
        let snap = session.monitor_snapshot().expect("snap");
        let text = format_monitor_snapshot(&snap);
        assert!(text.contains("DBA Monitor (SQLite)"));
        assert!(text.contains("main.Orders | rows=2"));
    }
}
