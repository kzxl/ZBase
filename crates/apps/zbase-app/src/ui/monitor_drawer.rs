use crate::app::command::AppCommand;
use crate::app::ZBaseApp;
use zero_ui::{
    col, row, text, z_button_danger, z_button_primary, z_button_secondary, z_card, z_error_state,
    z_skeleton_rows, z_status_pill, Element, StatusTone, UiContext,
};

pub fn view_dba_monitor(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let s = app.tr();
    if app.drawer.dba_monitor_loading {
        return z_card(Some(s.dba_monitor), Some(s.monitor_loading), t)
            .child(z_skeleton_rows(6, t));
    }
    if let Some(ref err) = app.drawer.dba_monitor_error {
        return z_error_state(
            s.dba_monitor,
            err,
            Some((s.monitor_refresh, AppCommand::RefreshDbaMonitor.to_id())),
            t,
        );
    }

    let Some(ref snap) = app.drawer.dba_monitor else {
        return z_card(Some(s.dba_monitor), Some(s.monitor_sessions), t).child(
            z_button_primary(s.monitor_refresh, AppCommand::RefreshDbaMonitor.to_id(), t),
        );
    };

    let mut sessions_card = z_card(
        Some(s.monitor_sessions),
        Some(&snap.engine),
        t,
    )
    .child(z_button_primary(
        s.monitor_refresh,
        AppCommand::RefreshDbaMonitor.to_id(),
        t,
    ));

    if snap.active_sessions.is_empty() {
        sessions_card = sessions_card.child(
            text(s.monitor_empty_sessions)
                .font_size(11.5)
                .color(t.text_muted),
        );
    } else {
        let se = app.tr_ext();
        for (idx, sess) in snap.active_sessions.iter().take(10).enumerate() {
            let tone = if sess.blocking_session_id.is_some() {
                StatusTone::Danger
            } else {
                StatusTone::Info
            };
            let badge = match sess.blocking_session_id.as_deref() {
                Some(blk) => format!("BLK:{blk}"),
                None => sess.status.clone(),
            };
            let armed = app.v2.armed_kill_session.as_deref() == Some(sess.session_id.as_str());
            let kill_btn = if armed {
                z_button_danger(se.confirm_kill, AppCommand::KillRemoteSession(idx).to_id(), t)
            } else {
                z_button_secondary(se.kill_session, AppCommand::KillRemoteSession(idx).to_id(), t)
            };
            sessions_card = sessions_card.child(
                col()
                    .w_full()
                    .gap(2.0)
                    .child(
                        row()
                            .w_full()
                            .gap(4.0)
                            .justify_between()
                            .items_center()
                            .child(
                                text(format!(
                                    "#{} · {} ({} ms)",
                                    sess.session_id, sess.database, sess.elapsed_ms
                                ))
                                .font_size(11.5)
                                .mono()
                                .flex_1()
                                .truncate()
                                .color(t.text_primary),
                            )
                            .child(z_status_pill(&badge, tone, t))
                            .child(kill_btn),
                    )
                    .child(
                        text(&sess.sql_preview)
                            .font_size(10.5)
                            .mono()
                            .truncate()
                            .color(t.text_muted),
                    ),
            );
        }
    }

    let mut storage_card = z_card(Some(s.monitor_storage), None, t);
    if snap.table_storage.is_empty() {
        storage_card = storage_card.child(
            text(s.monitor_empty_tables)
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
