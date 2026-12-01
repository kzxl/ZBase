use super::command::{AppCommand, ConnectField};
use super::state::{ActiveOverlay, NoticeBanner, QueryExecState, QueryTabState, SessionState};
use super::ZBaseApp;
use crate::engine::worker::WorkerResponse;
use zbase_core::{CatalogNodeKind, DbKind, EnvTier};
use zero_ui::{scroll_offset_from_pointer, splitter_size_from_pointer, StatusTone, UiContext, ZTheme};

impl ZBaseApp {
    pub fn bootstrap(&mut self, ctx: &mut UiContext) {
        match self.engine.bootstrap_demo() {
            Ok(nodes) => {
                self.session_state = SessionState::Ready {
                    label: "ERP_DEV (SQLite Sample)".into(),
                    env: EnvTier::Dev,
                };
                self.rebuild_explorer_nodes(&nodes);
                self.refresh_quick_search();
                self.execute_active_tab_sync();
            }
            Err(err) => {
                self.session_state = SessionState::Error(err.to_string());
                self.notice = Some(NoticeBanner {
                    message: err.to_string(),
                    tone: StatusTone::Danger,
                });
            }
        }
        ctx.theme = if self.dark_theme {
            ZTheme::obsidian_dark()
        } else {
            ZTheme::clean_light()
        };
    }

    pub fn dispatch(&mut self, cmd: AppCommand, ctx: &mut UiContext) {
        match cmd {
            AppCommand::RunQuery => self.trigger_run_query(),
            AppCommand::NewTab => {
                let n = self.tabs.len() + 1;
                self.tabs
                    .push(QueryTabState::new(format!("Query {n}"), "SELECT 1 AS ok;"));
                self.active_tab = self.tabs.len().saturating_sub(1);
            }
            AppCommand::CloseTab(idx) => {
                if self.tabs.len() > 1 && idx < self.tabs.len() {
                    self.tabs.remove(idx);
                    if self.active_tab >= self.tabs.len() {
                        self.active_tab = self.tabs.len().saturating_sub(1);
                    }
                }
            }
            AppCommand::SelectTab(idx) => {
                if idx < self.tabs.len() {
                    self.active_tab = idx;
                }
            }
            AppCommand::FocusEditor => {
                self.quick_search.input.set_focused(false);
                self.connect_form.clear_all_focus();
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    tab.editor.set_focused(true);
                }
                ctx.set_focus(Some(AppCommand::FocusEditor.to_id()));
            }
            AppCommand::SelectTreeNode(idx) => self.on_select_tree_node(idx),
            AppCommand::ToggleTreeFolder(idx) => {
                if let Some(item) = self.explorer.get_mut(idx) {
                    item.expanded = !item.expanded;
                }
            }
            AppCommand::ToggleRightDrawer(kind) => {
                self.right_drawer = self.right_drawer.toggled(kind);
            }
            AppCommand::ToggleQuickSearch => {
                if matches!(self.overlay, ActiveOverlay::QuickSearch) {
                    self.overlay = ActiveOverlay::None;
                    self.quick_search.input.set_focused(false);
                } else {
                    self.connect_form.clear_all_focus();
                    self.overlay = ActiveOverlay::QuickSearch;
                    self.quick_search.input.set_focused(true);
                    self.refresh_quick_search();
                    ctx.set_focus(Some(AppCommand::FocusSearchInput.to_id()));
                }
            }
            AppCommand::FocusSearchInput => {
                self.quick_search.input.set_focused(true);
                ctx.set_focus(Some(AppCommand::FocusSearchInput.to_id()));
            }
            AppCommand::SelectSearchHit(idx) => {
                if let Some(hit) = self.quick_search.hits.get(idx).cloned() {
                    self.right_drawer = super::state::RightDrawer::SpInspector;
                    self.selected_sp_key = format!("{}.{}", hit.schema, hit.name);
                    self.overlay = ActiveOverlay::None;
                    self.quick_search.input.set_focused(false);
                }
            }
            AppCommand::OpenConnectModal => {
                self.quick_search.input.set_focused(false);
                self.overlay = ActiveOverlay::ConnectModal;
                self.connect_form.focus_field(ConnectField::Host);
                ctx.set_focus(Some(AppCommand::FocusConnectField(ConnectField::Host).to_id()));
            }
            AppCommand::SelectConnectKind(kind) => {
                self.connect_form.db_kind = kind;
                if kind == DbKind::Sqlite && self.connect_form.host.value == "127.0.0.1" {
                    self.connect_form.host.value = ":memory:".into();
                    self.connect_form.host.cursor = self.connect_form.host.value.len();
                } else if kind == DbKind::Mssql && self.connect_form.host.value == ":memory:" {
                    self.connect_form.host.value = "127.0.0.1".into();
                    self.connect_form.host.cursor = self.connect_form.host.value.len();
                }
            }
            AppCommand::ToggleConnectWindowsAuth => {
                self.connect_form.windows_auth = !self.connect_form.windows_auth;
            }
            AppCommand::ToggleConnectTrustCert => {
                self.connect_form.trust_cert = !self.connect_form.trust_cert;
            }
            AppCommand::ToggleConnectReadOnly => {
                self.connect_form.read_only = !self.connect_form.read_only;
            }
            AppCommand::CycleConnectEnv => {
                self.connect_form.env = match self.connect_form.env {
                    EnvTier::Dev => EnvTier::Staging,
                    EnvTier::Staging => EnvTier::Prod,
                    EnvTier::Prod => EnvTier::Dev,
                };
            }
            AppCommand::FocusConnectField(field) => {
                self.connect_form.focus_field(field);
                ctx.set_focus(Some(AppCommand::FocusConnectField(field).to_id()));
            }
            AppCommand::SubmitConnect => self.submit_connect(ctx),
            AppCommand::InsertSpExecToTab => {
                let idx = self.engine.find_sp_index(&self.selected_sp_key);
                let harness = self.engine.sample_sp_exec_preview(idx, self.sp_dry_run);
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    tab.editor.value = harness;
                    tab.editor.cursor = tab.editor.value.len();
                    tab.exec_state = QueryExecState::Idle;
                }
            }
            AppCommand::CloseOverlay => {
                self.overlay = ActiveOverlay::None;
                self.quick_search.input.set_focused(false);
                self.connect_form.clear_all_focus();
            }
            AppCommand::ToggleTheme => {
                self.dark_theme = !self.dark_theme;
                ctx.theme = if self.dark_theme {
                    ZTheme::obsidian_dark()
                } else {
                    ZTheme::clean_light()
                };
            }
            AppCommand::ToggleLanguage => {
                self.language = match self.language {
                    crate::platform::config::Language::En => crate::platform::config::Language::Vi,
                    crate::platform::config::Language::Vi => crate::platform::config::Language::En,
                };
            }
            AppCommand::ToggleDryRun => {
                self.sp_dry_run = !self.sp_dry_run;
            }
            AppCommand::DismissNotice => self.notice = None,
            AppCommand::WindowDrag => ctx.start_window_drag(),
            AppCommand::WindowMinimize => ctx.set_minimized(),
            AppCommand::WindowMaximize => ctx.toggle_maximized(),
            AppCommand::WindowClose => ctx.request_exit(),
            AppCommand::SidebarSplit | AppCommand::DrawerSplit | AppCommand::ResultScrollTrack => {}
        }
    }

    pub fn dispatch_drag(&mut self, cmd: AppCommand, x: f32, y: f32, rect: zero_ui::Rect, ctx: &UiContext) {
        match cmd {
            AppCommand::SidebarSplit => {
                self.sidebar_width = splitter_size_from_pointer(x, 0.0, 180.0, 420.0);
            }
            AppCommand::DrawerSplit => {
                let w = ctx.window_size.0;
                self.drawer_width = (w - x).clamp(240.0, 560.0);
            }
            AppCommand::ResultScrollTrack => {
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    let total = tab
                        .output()
                        .and_then(|o| o.result_sets.first())
                        .map(|rs| rs.row_count())
                        .unwrap_or(0);
                    let row_h = 26.0;
                    let vis_rows = 12usize;
                    let offset = scroll_offset_from_pointer(
                        y,
                        rect,
                        vis_rows as f32 * row_h,
                        total as f32 * row_h,
                    );
                    tab.scroll_row = (offset / row_h).round() as usize;
                }
            }
            _ => {}
        }
    }

    fn submit_connect(&mut self, _ctx: &mut UiContext) {
        let (profile, secret) = self.connect_form.build_profile_and_secret();
        let label = format!("{} ({})", profile.name, profile.kind.as_str().to_uppercase());
        self.overlay = ActiveOverlay::None;
        self.connect_form.clear_all_focus();

        if !self.engine.has_worker() {
            self.engine.start_worker(None);
        }
        self.session_state = SessionState::Connecting { label: label.clone() };
        self.engine.dispatch_connect(profile, secret);
        self.notice = Some(NoticeBanner {
            message: format!("Connecting to {label}..."),
            tone: StatusTone::Info,
        });
    }

    pub fn trigger_run_query(&mut self) {
        if self.engine.has_worker() {
            let tab_idx = self.active_tab;
            let Some(tab) = self.tabs.get_mut(tab_idx) else {
                return;
            };
            let sql = tab.editor.value.clone();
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
        let sql = tab.editor.value.clone();
        match self.engine.execute_sql_sync(&sql) {
            Ok(out) => {
                let rows = out.result_sets.first().map(|r| r.row_count()).unwrap_or(0);
                let elapsed = out.elapsed_ms;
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

    pub fn poll_worker_events(&mut self) {
        for resp in self.engine.poll_worker() {
            match resp {
                WorkerResponse::Connected {
                    label,
                    env,
                    nodes,
                    objects,
                    deps,
                    ..
                } => {
                    self.session_state = SessionState::Ready {
                        label: label.clone(),
                        env,
                    };
                    self.rebuild_explorer_nodes(&nodes);
                    self.engine.replace_catalog_objects(objects, &deps);
                    self.refresh_quick_search();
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
                WorkerResponse::QueryDone { tab_idx, output, .. } => {
                    let rows = output.result_sets.first().map(|r| r.row_count()).unwrap_or(0);
                    let elapsed = output.elapsed_ms;
                    if let Some(tab) = self.tabs.get_mut(tab_idx) {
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

    fn on_select_tree_node(&mut self, idx: usize) {
        self.selected_node = Some(idx);
        let Some(item) = self.explorer.get(idx) else {
            return;
        };
        let label = item.node.label.clone();
        let schema = item.node.badge.clone().unwrap_or_else(|| "dbo".into());
        let kind = item.node.kind;
        if matches!(kind, CatalogNodeKind::Table | CatalogNodeKind::View) {
            let preview_sql = if schema == "main" {
                format!("SELECT * FROM {label} LIMIT 100;")
            } else {
                format!("SELECT TOP 100 * FROM [{schema}].[{label}];")
            };
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                tab.editor.value = preview_sql;
                tab.editor.cursor = tab.editor.value.len();
            }
            self.trigger_run_query();
        } else if matches!(
            kind,
            CatalogNodeKind::Procedure | CatalogNodeKind::Function | CatalogNodeKind::Trigger
        ) {
            self.selected_sp_key = format!("{schema}.{label}");
            self.right_drawer = super::state::RightDrawer::SpInspector;
        }
    }

    pub(crate) fn refresh_quick_search(&mut self) {
        let _gen = self.engine.search_gate.advance();
        let query = self.quick_search.input.value.trim().to_string();
        if let Ok(hits) = self.engine.search_catalog(&query, 12) {
            self.quick_search.hits = hits;
        }
    }
}
