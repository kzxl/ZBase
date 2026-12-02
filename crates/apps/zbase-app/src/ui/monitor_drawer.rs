use crate::app::command::AppCommand;
use crate::app::ZBaseApp;
use zero_ui::{
    col, row, text, z_button_primary, z_card, z_error_state, z_skeleton_rows, z_status_pill,
    Element, StatusTone, UiContext,
};

pub fn view_dba_monitor(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    if app.drawer.dba_monitor_loading {
        return z_card(Some("DBA Monitor"), Some("Collecting session & storage metrics..."), t)
            .child(z_skeleton_rows(6, t));
    }
    if let Some(ref err) = app.drawer.dba_monitor_error {
        return z_error_state(
            "DBA Monitor Error",
            err,
            Some(("Retry", AppCommand::RefreshDbaMonitor.to_id())),
            t,
        );
    }

    let Some(ref snap) = app.drawer.dba_monitor else {
        return z_card(Some("DBA Monitor"), Some("Active sessions & table storage"), t).child(
            z_button_primary("Refresh", AppCommand::RefreshDbaMonitor.to_id(), t),
        );
    };

    let mut sessions_card = z_card(
        Some("Active / Blocking Sessions"),
        Some(&snap.engine),
        t,
    )
    .child(z_button_primary(
        "Refresh Snapshot",
        AppCommand::RefreshDbaMonitor.to_id(),
        t,
    ));

    if snap.active_sessions.is_empty() {
        sessions_card = sessions_card.child(
            text("No other active or blocking requests.")
                .font_size(11.5)
                .color(t.text_muted),
        );
    } else {
        for s in snap.active_sessions.iter().take(10) {
            let tone = if s.blocking_session_id.is_some() {
                StatusTone::Danger
            } else {
                StatusTone::Info
            };
            let badge = match s.blocking_session_id.as_deref() {
                Some(blk) => format!("BLK:{blk}"),
                None => s.status.clone(),
            };
            sessions_card = sessions_card.child(
                col()
                    .w_full()
                    .gap(2.0)
                    .child(
                        row()
                            .w_full()
                            .justify_between()
                            .items_center()
                            .child(
                                text(format!("#{} · {} ({} ms)", s.session_id, s.database, s.elapsed_ms))
                                    .font_size(11.5)
                                    .mono()
                                    .color(t.text_primary),
                            )
                            .child(z_status_pill(&badge, tone, t)),
                    )
                    .child(
                        text(&s.sql_preview)
                            .font_size(10.5)
                            .mono()
                            .truncate()
                            .color(t.text_muted),
                    ),
            );
        }
    }

    let mut storage_card = z_card(Some("Table Rows & Storage"), None, t);
    if snap.table_storage.is_empty() {
        storage_card = storage_card.child(
            text("No user tables found.")
                .font_size(11.5)
                .color(t.text_muted),
        );
    } else {
        for tbl in snap.table_storage.iter().take(18) {
            let kb_label = tbl
                .total_kb
                .map(|k| format!("{} rows · {} KB", tbl.row_count, k))
                .unwrap_or_else(|| format!("{} rows", tbl.row_count));
            storage_card = storage_card.child(
                row()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(
                        text(tbl.key())
                            .font_size(11.5)
                            .mono()
                            .truncate()
                            .color(t.text_primary),
                    )
                    .child(z_status_pill(&kb_label, StatusTone::Neutral, t)),
            );
        }
    }

    col().w_full().gap(8.0).child(sessions_card).child(storage_card)
}
