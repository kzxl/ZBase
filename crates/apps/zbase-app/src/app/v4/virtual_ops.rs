use crate::app::state::{CompactRowIndex, NoticeBanner, ResultTabView};
use crate::app::v4::state::V4JobMessage;
use crate::app::ZBaseApp;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use zbase_core::{
    export_virtual_source, profile_virtual_column, ColumnProfile, DbKind, VirtualExportFormat,
};
use zero_ui::StatusTone;

impl ZBaseApp {
    pub(crate) fn try_export_virtual(
        &mut self,
        fmt: VirtualExportFormat,
        ext: &str,
        label: &str,
    ) -> bool {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return false;
        };
        let Some(vs) = tab.virtual_source.clone() else {
            return false;
        };
        let row_indices = tab
            .effective_virtual_indices()
            .map(CompactRowIndex::to_u64_vec);
        let safe_name: String = tab
            .title
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let path = self.export_dir.join(format!("{safe_name}_export.{ext}"));
        let table_hint = self
            .drawer
            .table_schema
            .as_ref()
            .map(|t| t.key())
            .unwrap_or_else(|| "export_rows".into());
        let dialect_mssql = self.active_db_kind == DbKind::Mssql;

        if let Some(prev) = self.v2.v4.export_cancel.take() {
            prev.store(true, Ordering::Relaxed);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.v2.v4.export_cancel = Some(Arc::clone(&cancel));
        let tx = self.v2.v4.ensure_job_sender();
        let waker = self.engine.get_waker().unwrap_or_default();

        self.notice = Some(NoticeBanner {
            message: format!("Streaming {label} export to {}...", path.display()),
            tone: StatusTone::Info,
        });

        let path_disp = path.display().to_string();
        std::thread::spawn(move || {
            let mut last_pct = 0u64;
            let res = export_virtual_source(
                &vs,
                fmt,
                row_indices.as_deref(),
                &table_hint,
                dialect_mssql,
                &path,
                &cancel,
                &mut |done, total| {
                    let pct = (done * 100).checked_div(total).unwrap_or(0);
                    if pct >= last_pct + 10 || done == total {
                        last_pct = pct;
                        let _ = tx.send(V4JobMessage::ExportProgress { done, total });
                        waker.wake();
                    }
                },
            );
            let mapped = res.map(|n| (n, path_disp)).map_err(|e| e.to_string());
            let _ = tx.send(V4JobMessage::ExportDone(mapped));
            waker.wake();
        });
        true
    }

    pub(crate) fn try_profile_virtual_column(&mut self, col_idx: Option<usize>) -> bool {
        let tab_idx = self.active_tab;
        let Some(tab) = self.tabs.get_mut(tab_idx) else {
            return false;
        };
        let Some(vs) = tab.virtual_source.clone() else {
            return false;
        };
        let cols = vs.columns();
        if cols.is_empty() {
            return false;
        }
        let max_col = cols.len().saturating_sub(1);
        let target_col = col_idx
            .or_else(|| tab.selected_cell.map(|(_, c)| c))
            .unwrap_or(self.v2.v3.profiler.selected_col)
            .min(max_col);
        let row_indices = tab
            .effective_virtual_indices()
            .map(CompactRowIndex::to_u64_vec);

        self.v2.v3.profiler.selected_col = target_col;
        tab.result_view = ResultTabView::Profiler;
        let tx = self.v2.v4.ensure_job_sender();
        let waker = self.engine.get_waker().unwrap_or_default();
        let cancel = Arc::new(AtomicBool::new(false));

        self.notice = Some(NoticeBanner {
            message: format!("Profiling column {}...", cols[target_col].name),
            tone: StatusTone::Info,
        });

        std::thread::spawn(move || {
            let profile: Option<ColumnProfile> =
                profile_virtual_column(&vs, target_col, row_indices.as_deref(), &cancel);
            let _ = tx.send(V4JobMessage::VirtualProfileReady {
                tab_idx,
                col_idx: target_col,
                profile,
            });
            waker.wake();
        });
        true
    }
}
