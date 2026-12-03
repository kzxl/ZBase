use crate::app::state::NoticeBanner;
use crate::app::v4::state::V4JobMessage;
use crate::app::ZBaseApp;
use crate::engine::diff_worker::open_session;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use zbase_core::{preview_import_file, stream_import_batches, ColumnMapping, DbKind, RuntimeSecret};
use zero_ui::StatusTone;

impl ZBaseApp {
    pub(crate) fn preview_import_modal_file(&mut self) {
        let raw_path = self.v2.import_modal.path_input.value.trim().to_string();
        if raw_path.is_empty() {
            self.v2.v4.import_state.error = Some("Specify an import file path first.".into());
            return;
        }
        match preview_import_file(&PathBuf::from(&raw_path), 4) {
            Ok(prev) => {
                let maps = prev
                    .headers
                    .iter()
                    .map(|h| ColumnMapping {
                        source: h.clone(),
                        target: h.clone(),
                        include: true,
                    })
                    .collect();
                self.v2.v4.import_state.mappings = maps;
                self.v2.v4.import_state.preview = Some(prev);
                self.v2.v4.import_state.error = None;
            }
            Err(err) => {
                self.v2.v4.import_state.error = Some(err.to_string());
                self.v2.v4.import_state.preview = None;
            }
        }
    }

    pub(crate) fn toggle_import_column(&mut self, idx: usize) {
        if let Some(m) = self.v2.v4.import_state.mappings.get_mut(idx) {
            m.include = !m.include;
        }
    }

    pub(crate) fn cancel_bulk_import(&mut self) {
        if let Some(ref c) = self.v2.v4.import_state.cancel {
            c.store(true, Ordering::Relaxed);
        }
        self.v2.v4.import_state.running = false;
    }

    pub(crate) fn submit_bulk_import_direct(&mut self) {
        let raw_path = self.v2.import_modal.path_input.value.trim().to_string();
        let table = self.v2.import_modal.table_input.value.trim().to_string();
        if raw_path.is_empty() || table.is_empty() {
            self.v2.v4.import_state.error = Some("Specify both file path and target table.".into());
            return;
        }
        if self.active_db_kind == DbKind::Mongo {
            self.v2.v4.import_state.error =
                Some("Direct SQL batch import is not supported for MongoDB.".into());
            return;
        }
        let path = PathBuf::from(&raw_path);
        if self.v2.v4.import_state.mappings.is_empty() {
            self.preview_import_modal_file();
            if self.v2.v4.import_state.mappings.is_empty() {
                return;
            }
        }
        let mappings = self.v2.v4.import_state.mappings.clone();
        let dialect_mssql = self.active_db_kind == DbKind::Mssql;
        let cancel = Arc::new(AtomicBool::new(false));
        self.v2.v4.import_state.cancel = Some(Arc::clone(&cancel));
        self.v2.v4.import_state.running = true;
        self.v2.v4.import_state.imported_rows = 0;
        self.v2.v4.import_state.error = None;

        if !self.engine.has_worker() || self.v2.v4.active_profile.is_none() {
            let mut imported = 0usize;
            let res = stream_import_batches(
                &path,
                &table,
                &mappings,
                dialect_mssql,
                250,
                &cancel,
                &mut |sql, cnt| {
                    self.engine.execute_sql_sync(sql)?;
                    imported += cnt;
                    Ok(())
                },
            );
            self.v2.v4.import_state.running = false;
            match res {
                Ok(total) => {
                    self.v2.v4.import_state.imported_rows = total;
                    self.notice = Some(NoticeBanner {
                        message: format!("Imported {total} row(s) directly into {table}."),
                        tone: StatusTone::Success,
                    });
                }
                Err(err) => {
                    self.v2.v4.import_state.error = Some(err.to_string());
                }
            }
            return;
        }

        let Some(mut profile) = self.v2.v4.active_profile.clone() else {
            return;
        };
        if !self.active_db.trim().is_empty() {
            profile.database = self.active_db.clone();
        }
        let secret = self
            .session_secrets
            .get(&profile.id)
            .cloned()
            .unwrap_or_else(RuntimeSecret::empty);
        let tx = self.v2.v4.ensure_job_sender();
        let waker = self.engine.get_waker().unwrap_or_default();

        std::thread::spawn(move || {
            let mut imported = 0usize;
            let res = open_session(&profile, &secret).and_then(|sess| {
                stream_import_batches(
                    &path,
                    &table,
                    &mappings,
                    dialect_mssql,
                    250,
                    &cancel,
                    &mut |sql, cnt| {
                        sess.execute(sql)?;
                        imported += cnt;
                        let _ = tx.send(V4JobMessage::BulkImportProgress { rows: imported });
                        waker.wake();
                        Ok(())
                    },
                )
            });
            let _ = tx.send(V4JobMessage::BulkImportDone(res.map_err(|e| e.to_string())));
            waker.wake();
        });
    }
}
