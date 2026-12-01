use super::state::{ActiveOverlay, NoticeBanner, QueryExecState, ResultTabView, SessionState};
use super::ZBaseApp;
use crate::engine::worker::WorkerResponse;
use crate::platform::config::profiles_path;
use zbase_core::{export_csv_file, save_profiles, ConnectionProfile};
use zbase_dialect::SqlDialectKind;
use zbase_git::{compute_drift, pull_objects_to_dir};
use zero_ui::{StatusTone, UiContext};

impl ZBaseApp {
    pub(crate) fn submit_connect(&mut self, _ctx: &mut UiContext) {
        let (profile, secret) = self.connect_form.build_profile_and_secret();
        let label = format!("{} ({})", profile.name, profile.kind.as_str().to_uppercase());
        self.upsert_saved_profile(profile.clone());
        self.overlay = ActiveOverlay::None;
        self.connect_form.clear_all_focus();

        if !self.engine.has_worker() {
            self.engine.start_worker(None);
        }
        self.session_state = SessionState::Connecting {
            label: label.clone(),
        };
        self.engine.dispatch_connect(profile, secret);
        self.notice = Some(NoticeBanner {
            message: format!("Connecting to {label}..."),
            tone: StatusTone::Info,
        });
    }

    fn upsert_saved_profile(&mut self, profile: ConnectionProfile) {
        if let Some(existing) = self.saved_profiles.iter_mut().find(|p| p.id == profile.id) {
            *existing = profile;
        } else {
            self.saved_profiles.push(profile);
        }
        let _ = save_profiles(&profiles_path(), &self.saved_profiles);
    }

    pub fn trigger_run_query(&mut self) {
        if self.engine.has_worker() {
            let tab_idx = self.active_tab;
            let Some(tab) = self.tabs.get_mut(tab_idx) else {
                return;
            };
            let sql = tab
                .editor
                .selected_text()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&tab.editor.value)
                .to_string();
            tab.exec_state = QueryExecState::Executing;
            self.engine.dispatch_execute(tab_idx, sql);
        } else {
            self.execute_active_tab_sync();
        }
    }

    pub(crate) fn execute_active_tab_sync(&mut self) {
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let sql = tab
            .editor
            .selected_text()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&tab.editor.value)
            .to_string();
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
                tab.scroll_row = 0;
                self.notice = Some(NoticeBanner {
                    message: format!("Query completed: {rows} row(s) in {elapsed} ms"),
                    tone: StatusTone::Success,
                });
            }
            Err(err) => {
                let msg = err.to_string();
                tab.exec_state = QueryExecState::Error(msg.clone());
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
                    label,
                    env,
                    kind,
                    database,
                    read_only,
                    databases,
                    nodes,
                    objects,
                    deps,
                    ..
                } => {
                    self.session_state = SessionState::Ready {
                        label: label.clone(),
                        env,
                    };
                    self.active_db = database;
                    self.active_db_kind = kind;
                    self.active_read_only = read_only;
                    self.available_databases = databases;
                    self.db_picker_open = false;
                    self.rebuild_explorer_nodes(&nodes);
                    self.engine.replace_catalog_objects(objects, &deps);
                    self.refresh_quick_search();
                    self.refresh_git_drifts();
                    self.notice = Some(NoticeBanner {
                        message: format!("Connected: {label}"),
                        tone: StatusTone::Success,
                    });
                }
                WorkerResponse::ConnectFailed { error, .. } => {
                    self.session_state = SessionState::Error(error.clone());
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
                    if let Some(tab) = self.tabs.get_mut(tab_idx) {
                        tab.result_view = if output.result_sets.is_empty() {
                            ResultTabView::Messages
                        } else {
                            ResultTabView::ResultSet(0)
                        };
                        tab.exec_state = QueryExecState::Ready(output);
                        tab.scroll_row = 0;
                    }
                    self.notice = Some(NoticeBanner {
                        message: format!("Query completed: {rows} row(s) in {elapsed} ms"),
                        tone: StatusTone::Success,
                    });
                }
                WorkerResponse::QueryFailed { tab_idx, error, .. } => {
                    if let Some(tab) = self.tabs.get_mut(tab_idx) {
                        tab.exec_state = QueryExecState::Error(error.clone());
                    }
                    self.notice = Some(NoticeBanner {
                        message: error,
                        tone: StatusTone::Danger,
                    });
                }
            }
        }
    }

    pub(crate) fn export_active_csv(&mut self) {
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
        let path = self.export_dir.join(format!("{safe_name}_export.csv"));
        match export_csv_file(rs, &path) {
            Ok(count) => {
                self.notice = Some(NoticeBanner {
                    message: format!("Exported {count} row(s) to {}", path.display()),
                    tone: StatusTone::Success,
                });
            }
            Err(err) => {
                self.notice = Some(NoticeBanner {
                    message: format!("CSV export failed: {err}"),
                    tone: StatusTone::Danger,
                });
            }
        }
    }

    pub(crate) fn git_pull_to_workspace(&mut self) {
        let objs = self.engine.programmable_objects().to_vec();
        let repo_dir = self.git_repo_dir.clone();
        match pull_objects_to_dir(&objs, &repo_dir, "active_db", SqlDialectKind::TSql) {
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
        if let Ok(drifts) =
            compute_drift(objs, &self.git_repo_dir, "active_db", SqlDialectKind::TSql)
        {
            self.git_drifts = drifts;
        }
    }
}
