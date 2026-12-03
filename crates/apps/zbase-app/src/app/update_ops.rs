use super::drawer_state::sanitize_db_alias;
use super::state::{
    compute_virtual_col_widths, NoticeBanner, QueryExecState, QueryTabState, ResultTabView,
    SessionState,
};
use super::ZBaseApp;
use crate::engine::worker::WorkerResponse;
use std::path::Path;
use std::sync::atomic::Ordering;
use zbase_core::{export_csv_file, export_json_file, DbError, DbKind, ResultSet, VirtualGridSource};
use zbase_dialect::SqlDialectKind;
use zbase_git::{compute_drift, pull_objects_to_dir};
use zero_ui::StatusTone;

impl ZBaseApp {

    pub fn trigger_run_query(&mut self) {
        self.run_query_checked(false);
    }

    pub(crate) fn execute_resolved_sql(&mut self, sql: String) {
        if self.engine.has_worker() {
            let tab_idx = self.active_tab;
            let Some(tab) = self.tabs.get_mut(tab_idx) else {
                return;
            };
            let timeout_secs = (self.query_timeout_secs > 0).then_some(self.query_timeout_secs);
            tab.last_executed_sql = sql.clone();
            if let Some(ref c) = tab.virtual_cancel {
                c.store(true, Ordering::Relaxed);
            }
            tab.virtual_source = None;
            tab.virtual_streaming = false;
            tab.virtual_busy_label = None;
            tab.virtual_filtered_rows = None;
            tab.virtual_sorted_rows = None;
            tab.virtual_compute_rx = None;
            tab.exec_state = QueryExecState::Executing;
            let override_target = self.resolve_tab_override_target(tab_idx);
            self.engine
                .dispatch_execute_with_target(tab_idx, sql, timeout_secs, override_target);
        } else {
            self.execute_sql_on_tab_sync(sql);
        }
    }

    pub(crate) fn execute_active_tab_sync(&mut self) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let sql = tab
            .editor
            .selected_text()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&tab.editor.value)
            .to_string();
        self.execute_sql_on_tab_sync(sql);
    }

    fn execute_sql_on_tab_sync(&mut self, sql: String) {
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        if let Some(ref c) = tab.virtual_cancel {
            c.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        tab.virtual_source = None;
        tab.virtual_streaming = false;
        tab.virtual_busy_label = None;
        tab.virtual_filtered_rows = None;
        tab.virtual_sorted_rows = None;
        tab.virtual_compute_rx = None;
        tab.virtual_cancel = None;
        tab.last_executed_sql = sql.clone();
        tab.virtual_source = None;
        tab.virtual_streaming = false;
        tab.virtual_busy_label = None;
        tab.virtual_filtered_rows = None;
        tab.virtual_sorted_rows = None;
        tab.virtual_compute_rx = None;
        let db_name = self.active_db.clone();
        match self.engine.execute_sql_sync(&sql) {
            Ok(out) => {
                let rows = out.result_sets.first().map(|r| r.row_count()).unwrap_or(0);
                let elapsed = out.elapsed_ms;
                tab.result_view = if out.result_sets.is_empty() {
                    ResultTabView::Messages
                } else {
                    ResultTabView::ResultSet(0)
                };
                tab.exec_state = QueryExecState::Ready(out);
                tab.reset_result_view_state();
                self.engine.record_history(&db_name, &sql, elapsed, rows, None);
                self.notice = Some(NoticeBanner {
                    message: format!("Query completed: {rows} row(s) in {elapsed} ms"),
                    tone: StatusTone::Success,
                });
            }
            Err(err) => {
                let msg = err.to_string();
                tab.exec_state = QueryExecState::Error(msg.clone());
                self.engine.record_history(&db_name, &sql, 0, 0, Some(&msg));
                self.notice = Some(NoticeBanner {
                    message: msg,
                    tone: StatusTone::Danger,
                });
            }
        }
    }

    pub(crate) fn switch_database(&mut self, idx: usize) {
        let Some(db) = self.available_databases.get(idx).cloned() else {
            return;
        };
        if db == self.active_db {
            return;
        }
        if !self.engine.has_worker() {
            return;
        }
        self.session_state = SessionState::Connecting {
            label: format!("Switching to {db}..."),
        };
        self.engine.dispatch_switch_database(db.clone());
        self.notice = Some(NoticeBanner {
            message: format!("Switching database to {db}..."),
            tone: StatusTone::Info,
        });
    }

    pub fn poll_worker_events(&mut self) {
        for resp in self.engine.poll_worker() {
            match resp {
                WorkerResponse::Connected {
                    profile_id,
                    label,
                    env,
                    kind,
                    database,
                    read_only,
                    databases,
                    nodes,
                    ..
                } => {
                    self.active_profile_id = Some(profile_id.clone());
                    self.commit_pending_vault_on_connected(&profile_id);
                    self.touch_profile_last_used(&profile_id);
                    self.session_state = SessionState::Ready {
                        label: label.clone(),
                        env,
                    };
                    self.active_db = database;
                    self.active_db_kind = kind;
                    self.active_read_only = read_only;
                    self.available_databases = databases;
                    self.db_picker_open = false;
                    self.tools_menu_open = false;
                    if kind == zbase_core::DbKind::Mongo {
                        if matches!(
                            self.right_drawer,
                            super::state::RightDrawer::SpInspector
                                | super::state::RightDrawer::DependencyGraph
                                | super::state::RightDrawer::GitDiff
                        ) {
                            self.right_drawer = super::state::RightDrawer::None;
                        }
                        if matches!(
                            self.explorer_kind_filter,
                            super::state::ExplorerKindFilter::Views
                                | super::state::ExplorerKindFilter::Procedures
                                | super::state::ExplorerKindFilter::Functions
                        ) {
                            self.explorer_kind_filter = super::state::ExplorerKindFilter::All;
                        }
                    }
                    self.drawer.table_schema = None;
                    self.drawer.table_schema_error = None;
                    self.rebuild_explorer_nodes(&nodes);
                    self.notice = Some(NoticeBanner {
                        message: format!("Connected: {label}"),
                        tone: StatusTone::Success,
                    });
                }
                WorkerResponse::CatalogSynced { objects, deps, .. } => {
                    let count = objects.len();
                    if let Some(first) = objects.first() {
                        let first_key = first.key();
                        if !objects
                            .iter()
                            .any(|o| o.key().eq_ignore_ascii_case(&self.selected_sp_key))
                        {
                            self.selected_sp_key = first_key;
                        }
                    }
                    self.engine.replace_catalog_objects(objects, &deps);
                    self.refresh_quick_search();
                    self.refresh_git_drifts();
                    self.refresh_drawer_sp();
                    self.refresh_drawer_deps();
                    if count > 0 {
                        self.notice = Some(NoticeBanner {
                            message: format!("Indexed {count} programmable object(s) into FTS5."),
                            tone: StatusTone::Info,
                        });
                    }
                }
                WorkerResponse::ConnectFailed { error, .. } => {
                    self.handle_connect_failed_vault(&error);
                    self.session_state = SessionState::Error(error.clone());
                    self.connect_form.test_status = Some((false, error.clone()));
                    self.notice = Some(NoticeBanner {
                        message: error,
                        tone: StatusTone::Danger,
                    });
                }
                WorkerResponse::QueryDone {
                    tab_idx, output, ..
                } => {
                    let rows = output.result_sets.first().map(|r| r.row_count()).unwrap_or(0);
                    let elapsed = output.elapsed_ms;
                    let mut ran_sql = String::new();
                    if let Some(tab) = self.tabs.get_mut(tab_idx) {
                        ran_sql = tab.last_executed_sql.clone();
                        tab.virtual_source = None;
                        tab.virtual_streaming = false;
                        tab.virtual_busy_label = None;
                        tab.result_view = if output.result_sets.is_empty() {
                            ResultTabView::Messages
                        } else {
                            ResultTabView::ResultSet(0)
                        };
                        tab.exec_state = QueryExecState::Ready(output);
                        tab.reset_result_view_state();
                    }
                    self.engine
                        .record_history(&self.active_db, &ran_sql, elapsed, rows, None);
                    self.notice = Some(NoticeBanner {
                        message: format!("Query completed: {rows} row(s) in {elapsed} ms"),
                        tone: StatusTone::Success,
                    });
                }
                WorkerResponse::StreamProgress {
                    tab_idx,
                    source,
                    elapsed_ms,
                    ..
                } => {
                    let total = source.total_rows();
                    if let Some(tab) = self.tabs.get_mut(tab_idx) {
                        let cols = source.columns();
                        if tab.col_widths.len() != cols.len() {
                            tab.col_widths = compute_virtual_col_widths(&source, &cols);
                        }
                        tab.result_view = ResultTabView::ResultSet(0);
                        tab.virtual_source = Some(source);
                        tab.virtual_streaming = true;
                        tab.virtual_busy_label = Some(format!(
                            "Streaming {} rows ({} ms)...",
                            crate::ui::result_grid::bars::format_u64_commas(total),
                            elapsed_ms
                        ));
                    }
                }
                WorkerResponse::StreamFinished {
                    tab_idx,
                    source,
                    output,
                    ..
                } => {
                    let elapsed = output.elapsed_ms;
                    let total = source
                        .as_ref()
                        .map(VirtualGridSource::total_rows)
                        .unwrap_or_else(|| {
                            output
                                .result_sets
                                .first()
                                .map(|r| r.row_count() as u64)
                                .unwrap_or(0)
                        });
                    let mut ran_sql = String::new();
                    let waker = self.engine.get_waker().unwrap_or_default();
                    let mut needs_refilter = false;
                    if let Some(tab) = self.tabs.get_mut(tab_idx) {
                        ran_sql = tab.last_executed_sql.clone();
                        tab.virtual_streaming = false;
                        tab.virtual_busy_label = None;
                        if let Some(src) = source {
                            let cols = src.columns();
                            if tab.col_widths.len() != cols.len() {
                                tab.col_widths = compute_virtual_col_widths(&src, &cols);
                            }
                            tab.virtual_source = Some(src);
                            needs_refilter = !tab.grid_filter.value.trim().is_empty()
                                || tab.sort_col.is_some();
                        } else {
                            tab.virtual_source = None;
                        }
                        tab.result_view = if tab.virtual_source.is_some()
                            || !output.result_sets.is_empty()
                        {
                            ResultTabView::ResultSet(0)
                        } else {
                            ResultTabView::Messages
                        };
                        tab.exec_state = QueryExecState::Ready(output);
                        if !needs_refilter {
                            tab.reset_result_view_state();
                        } else {
                            tab.rebuild_grid_view_indices_with_waker(waker);
                        }
                    }
                    let hist_rows = usize::try_from(total).unwrap_or(usize::MAX);
                    self.engine
                        .record_history(&self.active_db, &ran_sql, elapsed, hist_rows, None);
                    self.notice = Some(NoticeBanner {
                        message: format!(
                            "Query completed: {} row(s) in {elapsed} ms",
                            crate::ui::result_grid::bars::format_u64_commas(total)
                        ),
                        tone: StatusTone::Success,
                    });
                }
                WorkerResponse::VirtualTableOpened {
                    tab_idx, source, ..
                } => {
                    self.apply_virtual_table_opened(tab_idx, source);
                }
                WorkerResponse::VirtualPageLoaded {
                    tab_idx, page_idx, ..
                } => {
                    let _ = page_idx;
                    if let Some(tab) = self.tabs.get_mut(tab_idx) {
                        tab.virtual_busy_label = None;
                        if let Some(VirtualGridSource::RemotePaged(ref store)) = tab.virtual_source
                        {
                            let cols = store
                                .lock()
                                .map(|g| g.columns.clone())
                                .unwrap_or_default();
                            if tab.col_widths.len() != cols.len() {
                                if let Some(ref vs) = tab.virtual_source {
                                    tab.col_widths = compute_virtual_col_widths(vs, &cols);
                                }
                            }
                        }
                    }
                }
                WorkerResponse::VirtualPageFailed {
                    tab_idx,
                    page_idx,
                    error,
                    ..
                } => {
                    if let Some(tab) = self.tabs.get_mut(tab_idx) {
                        tab.virtual_busy_label = None;
                    }
                    self.notice = Some(NoticeBanner {
                        message: format!(
                            "Virtual page {} load failed: {error}",
                            page_idx.saturating_add(1)
                        ),
                        tone: StatusTone::Warning,
                    });
                }
                WorkerResponse::QueryFailed { tab_idx, error, .. } => {
                    let mut ran_sql = String::new();
                    if let Some(tab) = self.tabs.get_mut(tab_idx) {
                        ran_sql = tab.last_executed_sql.clone();
                        tab.virtual_streaming = false;
                        tab.virtual_busy_label = None;
                        tab.exec_state = QueryExecState::Error(error.clone());
                    }
                    self.engine
                        .record_history(&self.active_db, &ran_sql, 0, 0, Some(&error));
                    self.notice = Some(NoticeBanner {
                        message: error,
                        tone: StatusTone::Danger,
                    });
                }
                WorkerResponse::TableSchemaLoaded { schema, .. } => {
                    self.drawer.table_schema_loading = false;
                    self.drawer.table_schema_error = None;
                    self.drawer.table_schema = Some(schema);
                }
                WorkerResponse::TableSchemaFailed { error, .. } => {
                    self.drawer.table_schema_loading = false;
                    self.drawer.table_schema_error = Some(error);
                }
                WorkerResponse::TestConnectionResult { ok, message, .. } => {
                    self.connect_form.testing = false;
                    self.connect_form.test_status = Some((ok, message));
                }
                WorkerResponse::CatalogRefreshed {
                    databases, nodes, ..
                } => {
                    if !databases.is_empty() {
                        self.available_databases = databases;
                    }
                    self.selected_node = None;
                    self.rebuild_explorer_nodes(&nodes);
                    let total = self.explorer_leaf_total;
                    self.notice = Some(NoticeBanner {
                        message: format!("Refreshed Object Explorer ({total} objects)"),
                        tone: StatusTone::Info,
                    });
                }
                WorkerResponse::PlanDone {
                    tab_idx,
                    actual,
                    result,
                    ..
                } => self.on_plan_done(tab_idx, actual, *result),
                WorkerResponse::DbaMonitorLoaded { result, .. } => {
                    self.on_dba_monitor_loaded(*result);
                }
                WorkerResponse::SessionKilled {
                    session_id, result, ..
                } => self.on_session_killed(session_id, result),
                WorkerResponse::SchemaDiffReady { result, .. } => {
                    self.on_schema_diff_ready(*result);
                }
                WorkerResponse::V3Done { out, .. } => self.handle_v3_worker_out(out),
            }
        }
    }

    pub(crate) fn export_active_csv(&mut self) {
        if self.try_export_virtual(zbase_core::VirtualExportFormat::Csv, "csv", "CSV") {
            return;
        }
        self.export_active_table("csv", "CSV", export_csv_file);
    }

    pub(crate) fn export_active_json(&mut self) {
        if self.try_export_virtual(zbase_core::VirtualExportFormat::Json, "json", "JSON") {
            return;
        }
        self.export_active_table("json", "JSON", export_json_file);
    }

    fn export_active_table(
        &mut self,
        ext: &str,
        label: &str,
        writer: fn(&ResultSet, &Path) -> Result<usize, DbError>,
    ) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let Some(rs) = tab.active_result_set() else {
            self.notice = Some(NoticeBanner {
                message: "No active result set to export.".into(),
                tone: StatusTone::Warning,
            });
            return;
        };
        let safe_name: String = tab
            .title
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let path = self.export_dir.join(format!("{safe_name}_export.{ext}"));
        match writer(rs, &path) {
            Ok(count) => {
                self.notice = Some(NoticeBanner {
                    message: format!("Exported {count} row(s) to {}", path.display()),
                    tone: StatusTone::Success,
                });
            }
            Err(err) => {
                self.notice = Some(NoticeBanner {
                    message: format!("{label} export failed: {err}"),
                    tone: StatusTone::Danger,
                });
            }
        }
    }

    pub(crate) fn apply_virtual_table_opened(
        &mut self,
        tab_idx: usize,
        source: VirtualGridSource,
    ) {
        let total = source.total_rows();
        let cols = source.columns();
        let col_widths = compute_virtual_col_widths(&source, &cols);
        if let Some(tab) = self.tabs.get_mut(tab_idx) {
            tab.virtual_source = Some(source);
            tab.virtual_streaming = false;
            tab.virtual_busy_label = None;
            tab.virtual_filtered_rows = None;
            tab.virtual_sorted_rows = None;
            tab.result_view = ResultTabView::ResultSet(0);
            tab.exec_state = QueryExecState::Ready(zbase_core::QueryOutput {
                result_sets: Vec::new(),
                messages: vec![zbase_core::QueryMessage {
                    severity: zbase_core::MessageSeverity::Info,
                    line: None,
                    text: format!(
                        "Virtual table opened: {} rows (keyset/paged LRU)",
                        crate::ui::result_grid::bars::format_u64_commas(total)
                    ),
                }],
                affected_rows: 0,
                elapsed_ms: 0,
            });
            tab.reset_result_view_state();
            tab.col_widths = col_widths;
        }
        self.notice = Some(NoticeBanner {
            message: format!(
                "Virtual table browser ready ({} rows)",
                crate::ui::result_grid::bars::format_u64_commas(total)
            ),
            tone: StatusTone::Success,
        });
    }

    pub(crate) fn ensure_visible_remote_pages(&mut self, vis_rows: usize) {
        let tab_idx = self.active_tab;
        let Some(tab) = self.tabs.get_mut(tab_idx) else {
            return;
        };
        let Some(VirtualGridSource::RemotePaged(ref store)) = tab.virtual_source else {
            return;
        };
        let store_c = std::sync::Arc::clone(store);
        let start_row = tab.scroll_row;
        let end_row = start_row.saturating_add(vis_rows.max(1) as u64);
        let (pages_to_fetch, requery_total) = {
            let Ok(mut guard) = store_c.lock() else {
                return;
            };
            let requery_total = !guard.has_cached_pages();
            let missing = guard.needs_pages_for_range(start_row, end_row);
            let mut claimed = Vec::with_capacity(missing.len());
            for p in missing {
                if guard.mark_in_flight(p) {
                    claimed.push(p);
                }
            }
            (claimed, requery_total)
        };
        if pages_to_fetch.is_empty() {
            return;
        }
        tab.virtual_busy_label = Some(format!(
            "Loading page {}...",
            pages_to_fetch[0].saturating_add(1)
        ));
        for (i, page_idx) in pages_to_fetch.into_iter().enumerate() {
            let need_total = requery_total && i == 0;
            if !self.engine.dispatch_fetch_virtual_page(
                tab_idx,
                std::sync::Arc::clone(&store_c),
                page_idx,
                need_total,
            ) {
                let _ = self.engine.fetch_virtual_page_sync(
                    tab_idx,
                    std::sync::Arc::clone(&store_c),
                    page_idx,
                    need_total,
                );
                if let Some(t) = self.tabs.get_mut(tab_idx) {
                    t.virtual_busy_label = None;
                }
            }
        }
    }

    pub(crate) fn stop_streaming_query(&mut self) {
        let cancelled = self.engine.cancel_active_query();
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            if let Some(ref c) = tab.virtual_cancel {
                c.store(true, Ordering::Relaxed);
            }
            tab.virtual_streaming = false;
            tab.virtual_busy_label = None;
        }
        self.notice = Some(NoticeBanner {
            message: if cancelled {
                "Stopping streaming query...".into()
            } else {
                "Streaming paused / cancelled.".into()
            },
            tone: StatusTone::Warning,
        });
    }

    pub(crate) fn copy_selected_row(&mut self) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        if let Some(ref vs) = tab.virtual_source {
            let total = vs.total_rows();
            if total == 0 {
                self.notice = Some(NoticeBanner {
                    message: "Result set has 0 rows.".into(),
                    tone: StatusTone::Warning,
                });
                return;
            }
            let row_idx = tab.selected_row.unwrap_or(0).min(total - 1);
            let Some(tsv) = vs.row_tsv(row_idx) else {
                self.notice = Some(NoticeBanner {
                    message: "Row page is still loading.".into(),
                    tone: StatusTone::Info,
                });
                return;
            };
            let _ = zero_ui::clipboard::set_text(&tsv);
            self.notice = Some(NoticeBanner {
                message: format!("Copied row {} ({} chars)", row_idx + 1, tsv.len()),
                tone: StatusTone::Success,
            });
            return;
        }
        let Some(rs) = tab.active_result_set() else {
            self.notice = Some(NoticeBanner {
                message: "No active result set to copy.".into(),
                tone: StatusTone::Warning,
            });
            return;
        };
        if rs.row_count() == 0 {
            self.notice = Some(NoticeBanner {
                message: "Result set has 0 rows.".into(),
                tone: StatusTone::Warning,
            });
            return;
        }
        let row_idx = usize::try_from(tab.selected_row.unwrap_or(0))
            .unwrap_or(usize::MAX)
            .min(rs.row_count().saturating_sub(1));
        let tsv = rs.format_row_tsv(row_idx);
        let _ = zero_ui::clipboard::set_text(&tsv);
        self.notice = Some(NoticeBanner {
            message: format!("Copied row {} ({} chars)", row_idx + 1, tsv.len()),
            tone: StatusTone::Success,
        });
    }

    pub(crate) fn git_pull_to_workspace(&mut self) {
        let objs = self.engine.programmable_objects().to_vec();
        let repo_dir = self.git_repo_dir.clone();
        let alias = sanitize_db_alias(&self.active_db);
        match pull_objects_to_dir(&objs, &repo_dir, &alias, SqlDialectKind::TSql) {
            Ok(count) => {
                self.refresh_git_drifts();
                self.notice = Some(NoticeBanner {
                    message: format!("Pulled {count} object(s) to {}", repo_dir.display()),
                    tone: StatusTone::Success,
                });
            }
            Err(err) => {
                self.notice = Some(NoticeBanner {
                    message: format!("Git pull failed: {err}"),
                    tone: StatusTone::Danger,
                });
            }
        }
    }

    pub(crate) fn refresh_git_drifts(&mut self) {
        let objs = self.engine.programmable_objects();
        let alias = sanitize_db_alias(&self.active_db);
        if let Ok(drifts) = compute_drift(objs, &self.git_repo_dir, &alias, SqlDialectKind::TSql) {
            self.git_drifts = drifts;
        }
        self.refresh_drawer_git_diff();
    }

    pub(crate) fn refresh_drawer_sp(&mut self) {
        let idx = self.engine.find_sp_index(&self.selected_sp_key);
        let sp = self.engine.sample_sp(idx).cloned();
        self.drawer.sync_sp(sp.as_ref(), self.sp_dry_run);
    }

    pub(crate) fn rebuild_sp_exec_preview(&mut self) {
        let idx = self.engine.find_sp_index(&self.selected_sp_key);
        let sp = self.engine.sample_sp(idx).cloned();
        self.drawer
            .rebuild_exec_preview(sp.as_ref(), self.sp_dry_run);
    }

    pub(crate) fn refresh_drawer_deps(&mut self) {
        let (uses, used_by) = self.engine.dependencies_for(&self.selected_sp_key);
        self.drawer.sync_dependencies(uses, used_by);
    }

    pub(crate) fn refresh_drawer_git_diff(&mut self) {
        let alias = sanitize_db_alias(&self.active_db);
        let objs = self.engine.programmable_objects();
        self.drawer
            .sync_git_diff(&self.git_drifts, objs, &self.git_repo_dir, &alias);
    }

    pub(crate) fn open_or_replace_tab(&mut self, title: String, sql: String) {
        if let Some(existing_idx) = self.tabs.iter().position(|t| t.title == title) {
            self.active_tab = existing_idx;
            if let Some(tab) = self.tabs.get_mut(existing_idx) {
                tab.editor.value = sql;
                tab.editor.cursor = tab.editor.value.len();
            }
        } else {
            self.tabs.push(QueryTabState::new(title, sql));
            self.active_tab = self.tabs.len().saturating_sub(1);
        }
    }

    pub(crate) fn open_sp_source_to_tab(&mut self) {
        let idx = self.engine.find_sp_index(&self.selected_sp_key);
        let Some(sp) = self.engine.sample_sp(idx).cloned() else {
            return;
        };
        self.open_or_replace_tab(format!("{}.sql", sp.name), sp.definition);
    }

    pub(crate) fn inspect_table(&mut self, schema: &str, table: &str) {
        self.drawer.table_schema_error = None;
        if self.engine.has_worker() {
            self.drawer.table_schema_loading = true;
            self.engine
                .dispatch_inspect_table(schema.to_string(), table.to_string());
        } else {
            self.drawer.table_schema_loading = false;
            match self.engine.inspect_table_sync(schema, table) {
                Ok(info) => self.drawer.table_schema = Some(info),
                Err(err) => self.drawer.table_schema_error = Some(err.to_string()),
            }
        }
    }

    pub(crate) fn copy_schema_columns(&mut self) {
        let Some(ref info) = self.drawer.table_schema else {
            return;
        };
        let list = info.column_list_sql(self.active_db_kind == DbKind::Mssql);
        let _ = zero_ui::clipboard::set_text(&list);
        self.notice = Some(NoticeBanner {
            message: format!("Copied {} column(s) from {}", info.columns.len(), info.key()),
            tone: StatusTone::Success,
        });
    }

    pub(crate) fn generate_select_from_schema(&mut self) {
        let Some(ref info) = self.drawer.table_schema else {
            return;
        };
        if self.active_db_kind == DbKind::Mongo {
            let proj = info
                .columns
                .iter()
                .map(|c| format!("\"{}\": 1", c.name))
                .collect::<Vec<_>>()
                .join(", ");
            let script = format!(
                "db.getCollection(\"{}\").find({{}}, {{ {proj} }}).limit(100);",
                info.name
            );
            self.open_or_replace_tab(format!("{}.js", info.name), script);
            return;
        }
        let sql = info.build_select_sql(self.active_db_kind == DbKind::Mssql, 100);
        self.open_or_replace_tab(format!("{}.sql", info.name), sql);
    }
}
