use crate::app::command::AppCommand;
use crate::app::state::{ActiveOverlay, NoticeBanner};
use crate::app::v4::state::V4JobMessage;
use crate::app::ZBaseApp;
use crate::engine::diff_worker::open_session;
use zbase_core::{
    compute_table_data_diff, generate_data_sync_sql, DataDiffReport, DbKind, RuntimeSecret,
};
use zero_ui::{AppEvent, StatusTone, TextInputState, UiContext};

pub struct DataDiffModalState {
    pub table_input: TextInputState,
    pub pk_input: TextInputState,
    pub target_profile_idx: usize,
    pub running: bool,
    pub report: Option<DataDiffReport>,
    pub selected_rows: Vec<bool>,
    pub error: Option<String>,
}

impl Default for DataDiffModalState {
    fn default() -> Self {
        let mut table_input = TextInputState::default();
        table_input.value = "Invoices".into();
        table_input.cursor = table_input.value.len();
        let mut pk_input = TextInputState::default();
        pk_input.value = "Id".into();
        pk_input.cursor = pk_input.value.len();
        Self {
            table_input,
            pk_input,
            target_profile_idx: 0,
            running: false,
            report: None,
            selected_rows: Vec::new(),
            error: None,
        }
    }
}

fn quote_table_select(table: &str, kind: DbKind) -> String {
    let qt = table
        .split('.')
        .map(|p| {
            let tr = p.trim();
            match kind {
                DbKind::Mssql => format!("[{}]", tr.replace(']', "]]")),
                DbKind::Mysql => format!("`{}`", tr.replace('`', "``")),
                _ => format!("\"{}\"", tr.replace('"', "\"\"")),
            }
        })
        .collect::<Vec<_>>()
        .join(".");
    match kind {
        DbKind::Mssql => format!("SELECT TOP 5000 * FROM {qt}"),
        _ => format!("SELECT * FROM {qt} LIMIT 5000"),
    }
}

impl ZBaseApp {
    pub(crate) fn open_data_diff_modal(&mut self, ctx: &mut UiContext) {
        self.prepare_overlay_focus(ctx);
        self.tools_menu_open = false;
        self.v2.v4.data_diff.error = None;
        if let Some(ref ts) = self.drawer.table_schema {
            self.v2.v4.data_diff.table_input.value = ts.key();
            let pks: Vec<String> = ts
                .columns
                .iter()
                .filter(|c| c.is_primary_key)
                .map(|c| c.name.clone())
                .collect();
            if !pks.is_empty() {
                self.v2.v4.data_diff.pk_input.value = pks.join(", ");
            }
        }
        self.overlay = ActiveOverlay::DataDiffModal;
        self.v2.v4.data_diff.table_input.set_focused(true);
        ctx.set_focus(Some(AppCommand::FocusDataDiffTable.to_id()));
    }

    pub(crate) fn handle_data_diff_input(&mut self, event: &AppEvent, ctx: &UiContext) -> bool {
        if !matches!(self.overlay, ActiveOverlay::DataDiffModal) {
            return false;
        }
        let dd = &mut self.v2.v4.data_diff;
        if dd.table_input.handle_event_for_action(
            AppCommand::FocusDataDiffTable.to_id(),
            event,
            ctx.modifiers,
        ) {
            return true;
        }
        dd.pk_input.handle_event_for_action(
            AppCommand::FocusDataDiffPk.to_id(),
            event,
            ctx.modifiers,
        )
    }

    pub(crate) fn run_data_diff(&mut self) {
        let table = self.v2.v4.data_diff.table_input.value.trim().to_string();
        let pks: Vec<String> = self
            .v2
            .v4
            .data_diff
            .pk_input
            .value
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if table.is_empty() || pks.is_empty() {
            self.v2.v4.data_diff.error =
                Some("Table name and at least one PK column are required.".into());
            return;
        }
        if self.active_db_kind == DbKind::Mongo {
            self.v2.v4.data_diff.error =
                Some("Tabular SQL Data Diff is not available on MongoDB.".into());
            return;
        }

        if !self.engine.has_worker() {
            let sql = quote_table_select(&table, self.active_db_kind);
            let res = self.engine.execute_sql_sync(&sql).and_then(|out| {
                let rs = out
                    .result_sets
                    .into_iter()
                    .next()
                    .ok_or_else(|| zbase_core::DbError::Query("No rows returned".into()))?;
                compute_table_data_diff(&table, &pks, &rs, &rs)
            });
            self.apply_data_diff_ready(res.map_err(|e| e.to_string()));
            return;
        }

        let Some(src_prof) = self.v2.v4.active_profile.clone() else {
            self.v2.v4.data_diff.error = Some("No active source connection.".into());
            return;
        };
        let target_prof = self
            .saved_profiles
            .get(self.v2.v4.data_diff.target_profile_idx)
            .cloned()
            .unwrap_or_else(|| src_prof.clone());
        if target_prof.kind == DbKind::Mongo {
            self.v2.v4.data_diff.error = Some("Target profile cannot be MongoDB.".into());
            return;
        }

        let src_sec = self
            .session_secrets
            .get(&src_prof.id)
            .cloned()
            .unwrap_or_default();
        let mut tgt_sec = self
            .session_secrets
            .get(&target_prof.id)
            .cloned()
            .unwrap_or_else(|| {
                let pw = self.secret_vault().get(&target_prof.id).ok().flatten();
                RuntimeSecret {
                    password: pw,
                    ssh_secret: None,
                }
            });
        self.resolve_ssh_vault_secret(&target_prof, &mut tgt_sec);

        self.v2.v4.data_diff.running = true;
        self.v2.v4.data_diff.error = None;
        let tx = self.v2.v4.ensure_job_sender();
        let waker = self.engine.get_waker().unwrap_or_default();

        std::thread::spawn(move || {
            let res = (|| -> Result<DataDiffReport, String> {
                let src_sess = open_session(&src_prof, &src_sec).map_err(|e| e.to_string())?;
                let tgt_sess = open_session(&target_prof, &tgt_sec).map_err(|e| e.to_string())?;
                let s_sql = quote_table_select(&table, src_prof.kind);
                let t_sql = quote_table_select(&table, target_prof.kind);
                let s_out = src_sess.execute(&s_sql).map_err(|e| e.to_string())?;
                let t_out = tgt_sess.execute(&t_sql).map_err(|e| e.to_string())?;
                let s_rs = s_out
                    .result_sets
                    .into_iter()
                    .next()
                    .ok_or_else(|| "Source query returned no result set.".to_string())?;
                let t_rs = t_out
                    .result_sets
                    .into_iter()
                    .next()
                    .ok_or_else(|| "Target query returned no result set.".to_string())?;
                compute_table_data_diff(&table, &pks, &s_rs, &t_rs).map_err(|e| e.to_string())
            })();
            let _ = tx.send(V4JobMessage::DataDiffReady(res));
            waker.wake();
        });
    }

    pub(crate) fn apply_data_diff_ready(&mut self, res: Result<DataDiffReport, String>) {
        self.v2.v4.data_diff.running = false;
        match res {
            Ok(report) => {
                let len = report.rows.len();
                self.v2.v4.data_diff.selected_rows = vec![true; len];
                self.notice = Some(NoticeBanner {
                    message: format!(
                        "Data diff ready: +{} INS, ~{} UPD, -{} DEL, {} same.",
                        report.inserts, report.updates, report.deletes, report.identical_count
                    ),
                    tone: StatusTone::Info,
                });
                self.v2.v4.data_diff.report = Some(report);
            }
            Err(err) => {
                self.v2.v4.data_diff.error = Some(err.clone());
                self.notice = Some(NoticeBanner {
                    message: format!("Data diff failed: {err}"),
                    tone: StatusTone::Danger,
                });
            }
        }
    }

    pub(crate) fn toggle_data_diff_row(&mut self, idx: usize) {
        if let Some(flag) = self.v2.v4.data_diff.selected_rows.get_mut(idx) {
            *flag = !*flag;
        }
    }

    pub(crate) fn open_data_diff_sync_tab(&mut self) {
        let Some(ref report) = self.v2.v4.data_diff.report else {
            return;
        };
        let selected: Vec<usize> = self
            .v2
            .v4
            .data_diff
            .selected_rows
            .iter()
            .enumerate()
            .filter_map(|(i, &sel)| sel.then_some(i))
            .collect();
        if selected.is_empty() {
            self.notice = Some(NoticeBanner {
                message: "Select at least one diff row to generate sync SQL.".into(),
                tone: StatusTone::Warning,
            });
            return;
        }
        let target_kind = self
            .saved_profiles
            .get(self.v2.v4.data_diff.target_profile_idx)
            .map(|p| p.kind)
            .unwrap_or(self.active_db_kind);
        let sql = generate_data_sync_sql(report, &selected, target_kind);
        let title = format!("{}_sync.sql", report.table_name);
        self.overlay = ActiveOverlay::None;
        self.open_or_replace_tab(title, sql);
    }
}
