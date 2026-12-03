use super::command::AppCommand;
use super::state::{
    compute_result_visible_rows, ActiveOverlay, NoticeBanner, QueryExecState, ResultTabView,
    SessionState,
};
use super::ZBaseApp;
use zbase_core::{load_profiles, CatalogNodeKind, EnvTier};
use zero_ui::{splitter_size_from_pointer, StatusTone, UiContext, ZTheme};

impl ZBaseApp {
    pub fn bootstrap(&mut self, ctx: &mut UiContext) {
        if let Ok(profiles) = load_profiles(&self.profiles_path) {
            self.saved_profiles = profiles;
        }
        match self.engine.bootstrap_demo() {
            Ok(nodes) => {
                self.session_state = SessionState::Ready {
                    label: "ERP_DEV (SQLite Sample)".into(),
                    env: EnvTier::Dev,
                };
                self.rebuild_explorer_nodes(&nodes);
                self.refresh_quick_search();
                self.refresh_git_drifts();
                self.refresh_drawer_sp();
                self.refresh_drawer_deps();
                if let Some(first_tbl) = nodes
                    .iter()
                    .find(|n| matches!(n.kind, CatalogNodeKind::Table))
                {
                    let schema = first_tbl.badge.as_deref().unwrap_or("main");
                    self.inspect_table(schema, &first_tbl.label);
                }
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
        self.v2.context_menu = None;
        match cmd {
            cmd @ (AppCommand::OpenConnectModal
            | AppCommand::SubmitConnect
            | AppCommand::SelectConnectKind(_)
            | AppCommand::ToggleConnectWindowsAuth
            | AppCommand::ToggleConnectTrustCert
            | AppCommand::ToggleConnectReadOnly
            | AppCommand::CycleConnectEnv
            | AppCommand::FocusConnectField(_)
            | AppCommand::SelectSavedProfile(_)
            | AppCommand::ToggleConnectPasswordMask
            | AppCommand::ConnectNextField
            | AppCommand::ConnectPrevField
            | AppCommand::TestConnect
            | AppCommand::SaveConnectProfile
            | AppCommand::DeleteSavedProfile(_)
            | AppCommand::ToggleQuickConnect
            | AppCommand::FocusQuickConnectInput
            | AppCommand::QuickConnectPrev
            | AppCommand::QuickConnectNext
            | AppCommand::QuickConnectConfirm
            | AppCommand::QuickConnectSelect(_)
            | AppCommand::FocusQuickConnectPassword
            | AppCommand::SubmitQuickConnectPassword
            | AppCommand::CancelQuickConnectPassword
            | AppCommand::NewConnectProfile
            | AppCommand::DuplicateConnectProfile
            | AppCommand::SetConnectEnv(_)
            | AppCommand::SetConnectEnvFilter(_)
            | AppCommand::TogglePinProfile(_)
            | AppCommand::ArmDeleteProfile(_)
            | AppCommand::CancelDeleteProfile
            | AppCommand::ToggleSaveOnConnect
            | AppCommand::ToggleRememberPassword
            | AppCommand::ClearSavedPassword
            | AppCommand::ToggleQuickConnectRemember
            | AppCommand::ConnectListScrollTrack) => {
                self.dispatch_connect_command(cmd, ctx);
            }
            cmd @ (AppCommand::RefreshExplorer
            | AppCommand::ExplorerQuickSelect
            | AppCommand::ExplorerQuickCount
            | AppCommand::ExplorerQuickCopyName
            | AppCommand::ExplorerQuickOpenSource
            | AppCommand::FocusGridFilter
            | AppCommand::ClearGridFilter
            | AppCommand::ToggleAutoReconnect
            | AppCommand::SaveWorkspaceNow) => {
                self.dispatch_workspace_command(cmd, ctx);
            }
            cmd @ (AppCommand::RunEstimatedPlan
            | AppCommand::RunActualPlan
            | AppCommand::ShowPlanTab
            | AppCommand::SetPlanMetricAxis(_)
            | AppCommand::CopyMissingIndexDdl(_)) => {
                self.dispatch_plan_command(cmd);
            }
            AppCommand::RunQuery => {
                self.trigger_run_query();
                self.save_workspace_draft();
            }
            AppCommand::NewTab => self.new_query_tab(),
            AppCommand::CloseTab(idx) => self.close_query_tab(idx),
            AppCommand::SelectTab(idx) => self.select_query_tab(idx),
            AppCommand::FocusEditor => self.focus_editor_only(ctx),
            AppCommand::FocusExplorerFilter => {
                self.quick_search.input.set_focused(false);
                self.drawer.clear_param_focus();
                self.clear_sql_vars_focus();
                self.connect_form.clear_all_focus();
                self.db_picker_open = false;
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    tab.grid_filter.set_focused(false);
                    tab.editor.set_focused(false);
                }
                self.explorer_filter.set_focused(true);
                ctx.set_focus(Some(AppCommand::FocusExplorerFilter.to_id()));
            }
            AppCommand::ClearExplorerFilter => self.clear_explorer_filters(),
            AppCommand::SetExplorerKindFilter(filter) => self.set_explorer_kind_filter(filter),
            AppCommand::ExpandAllFolders => self.set_all_explorer_folders(true),
            AppCommand::CollapseAllFolders => self.set_all_explorer_folders(false),
            AppCommand::ToggleDbPicker => {
                self.db_picker_open = !self.db_picker_open;
            }
            AppCommand::SelectDatabase(idx) => {
                self.db_picker_open = false;
                self.switch_database(idx);
            }
            AppCommand::SelectTreeNode(idx) => self.on_select_tree_node(idx),
            AppCommand::ToggleTreeFolder(idx) => {
                if let Some(item) = self.explorer.get_mut(idx) {
                    item.expanded = !item.expanded;
                }
                self.rebuild_visible_explorer();
            }
            AppCommand::ToggleRightDrawer(kind) => {
                self.right_drawer = self.right_drawer.toggled(kind);
                if kind == super::command::DrawerKind::DbaMonitor
                    && matches!(self.right_drawer, super::state::RightDrawer::DbaMonitor)
                {
                    self.refresh_dba_monitor();
                }
            }
            AppCommand::ToggleQuickSearch => {
                if matches!(self.overlay, ActiveOverlay::QuickSearch) {
                    self.overlay = ActiveOverlay::None;
                    self.quick_search.input.set_focused(false);
                } else {
                    self.explorer_filter.set_focused(false);
                    self.drawer.clear_param_focus();
                    self.connect_form.clear_all_focus();
                    self.db_picker_open = false;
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
            AppCommand::QuickSearchPrev => {
                self.quick_search.selected = self.quick_search.selected.saturating_sub(1);
            }
            AppCommand::QuickSearchNext => {
                let cap = self.quick_search.hits.len().min(8);
                if cap > 0 && self.quick_search.selected + 1 < cap {
                    self.quick_search.selected += 1;
                }
            }
            AppCommand::QuickSearchConfirm => {
                let idx = self.quick_search.selected;
                self.dispatch(AppCommand::SelectSearchHit(idx), ctx);
            }
            AppCommand::SelectSearchHit(idx) => {
                if let Some(hit) = self.quick_search.hits.get(idx).cloned() {
                    self.right_drawer = super::state::RightDrawer::SpInspector;
                    self.selected_sp_key = format!("{}.{}", hit.schema, hit.name);
                    self.refresh_drawer_sp();
                    self.refresh_drawer_deps();
                    self.overlay = ActiveOverlay::None;
                    self.quick_search.input.set_focused(false);
                }
            }
            AppCommand::ToggleHistoryModal => self.toggle_history_modal(ctx),
            AppCommand::FocusHistoryInput => {
                self.history.input.set_focused(true);
                ctx.set_focus(Some(AppCommand::FocusHistoryInput.to_id()));
            }
            AppCommand::HistoryPrev => {
                self.history.selected = self.history.selected.saturating_sub(1);
            }
            AppCommand::HistoryNext => {
                let cap = self.history.entries.len().min(8);
                if cap > 0 && self.history.selected + 1 < cap {
                    self.history.selected += 1;
                }
            }
            AppCommand::HistoryConfirm => self.select_history_entry(self.history.selected),
            AppCommand::SelectHistoryEntry(idx) => self.select_history_entry(idx),
            AppCommand::ClearHistory => self.clear_history(),
            AppCommand::InsertSpExecToTab => {
                let harness = self.drawer.sp_exec_preview.clone();
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    tab.editor.value = harness;
                    tab.editor.cursor = tab.editor.value.len();
                    tab.exec_state = QueryExecState::Idle;
                }
            }
            AppCommand::OpenSpSourceToTab => self.open_sp_source_to_tab(),
            AppCommand::FocusSpParam(idx) => {
                self.quick_search.input.set_focused(false);
                self.explorer_filter.set_focused(false);
                self.connect_form.clear_all_focus();
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    tab.editor.set_focused(false);
                }
                self.drawer.focus_param(Some(idx));
                ctx.set_focus(Some(AppCommand::FocusSpParam(idx).to_id()));
            }
            AppCommand::ToggleSpParamNull(idx) => {
                if let Some(p) = self.drawer.sp_params.get_mut(idx) {
                    p.is_null = !p.is_null;
                }
                self.rebuild_sp_exec_preview();
            }
            AppCommand::SelectDriftEntry(idx) => {
                self.drawer.selected_drift = idx;
                self.refresh_drawer_git_diff();
            }
            AppCommand::SelectResultSet(idx) => {
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    tab.result_view = ResultTabView::ResultSet(idx);
                    tab.reset_result_view_state();
                }
            }
            AppCommand::ShowMessagesTab => {
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    tab.result_view = ResultTabView::Messages;
                    tab.reset_result_view_state();
                }
            }
            AppCommand::SortResultCol(col_idx) => {
                let waker = self.engine.get_waker().unwrap_or_default();
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    tab.toggle_sort_col_with_waker(col_idx, waker);
                }
                let vis_rows = compute_result_visible_rows(ctx.window_size.1, self.editor_rows);
                self.ensure_visible_remote_pages(vis_rows);
            }
            AppCommand::SelectResultRow(vis_row) => {
                self.select_result_row(vis_row);
            }
            AppCommand::SelectResultCell(vis_row, vis_col) => {
                self.select_result_cell(vis_row, vis_col);
            }
            AppCommand::ExportActiveCsv => self.export_active_csv(),
            AppCommand::ExportActiveJson => self.export_active_json(),
            AppCommand::CopySelectedRow => self.copy_selected_row(),
            AppCommand::CopySelectedCell => self.copy_selected_cell(),
            AppCommand::CopySelectedRowWithHeaders => self.copy_selected_row_with_headers(),
            AppCommand::ResultHScrollLeft => self.scroll_result_h(-1),
            AppCommand::ResultHScrollRight => self.scroll_result_h(1),
            AppCommand::CopySchemaColumns => self.copy_schema_columns(),
            AppCommand::GenerateSelectFromSchema => self.generate_select_from_schema(),
            AppCommand::GitPullToWorkspace => self.git_pull_to_workspace(),
            AppCommand::CloseOverlay => {
                self.overlay = ActiveOverlay::None;
                self.quick_search.input.set_focused(false);
                self.quick_connect.input.set_focused(false);
                self.quick_connect.password_input.set_focused(false);
                self.quick_connect.password_prompt = None;
                self.history.input.set_focused(false);
                self.snippets_modal.input.set_focused(false);
                self.connect_form.clear_all_focus();
                self.connect_form.pending_delete = None;
            }
            AppCommand::ToggleTheme => {
                self.dispatch(AppCommand::SetTheme(!self.dark_theme), ctx);
            }
            AppCommand::SetTheme(dark) => {
                if self.dark_theme != dark {
                    self.dark_theme = dark;
                    ctx.theme = if dark {
                        ZTheme::obsidian_dark()
                    } else {
                        ZTheme::clean_light()
                    };
                    self.save_persisted_config();
                }
            }
            AppCommand::ToggleLanguage => {
                self.dispatch(AppCommand::SelectLanguage(self.language.next()), ctx);
            }
            AppCommand::SelectLanguage(lang) => {
                if self.language != lang {
                    self.language = lang;
                    self.save_persisted_config();
                }
            }
            AppCommand::ToggleSettingsModal => {
                if matches!(self.overlay, ActiveOverlay::SettingsModal) {
                    self.overlay = ActiveOverlay::None;
                } else {
                    self.quick_search.input.set_focused(false);
                    self.history.input.set_focused(false);
                    self.explorer_filter.set_focused(false);
                    self.drawer.clear_param_focus();
                    self.connect_form.clear_all_focus();
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        tab.editor.set_focused(false);
                    }
                    self.db_picker_open = false;
                    ctx.set_focus(None);
                    self.overlay = ActiveOverlay::SettingsModal;
                }
            }
            AppCommand::ToggleDryRun => {
                self.sp_dry_run = !self.sp_dry_run;
                self.rebuild_sp_exec_preview();
            }
            AppCommand::DismissNotice => self.notice = None,
            AppCommand::WindowDrag => ctx.start_window_drag(),
            AppCommand::WindowMinimize => ctx.set_minimized(),
            AppCommand::WindowMaximize => ctx.toggle_maximized(),
            AppCommand::WindowClose => {
                self.save_persisted_config();
                self.save_workspace_draft();
                ctx.request_exit();
            }
            AppCommand::SidebarSplit
            | AppCommand::DrawerSplit
            | AppCommand::EditorSplit
            | AppCommand::ResultScrollTrack
            | AppCommand::ResultHScrollTrack
            | AppCommand::ResizeResultCol(_)
            | AppCommand::ExplorerScrollTrack => {}
            other if other.is_v2_command() => {
                self.dispatch_v2_command(other, ctx);
            }
            other if other.is_advanced_command() => {
                self.dispatch_advanced_command(other, ctx);
            }
            _ => {}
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
            AppCommand::EditorSplit => {
                self.editor_rows = ((y - 118.0) / 18.0).round().clamp(4.0, 24.0) as usize;
            }
            AppCommand::ResultScrollTrack => {
                let vis_rows = compute_result_visible_rows(ctx.window_size.1, self.editor_rows);
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    let total = tab.effective_row_count_u64();
                    let max_scroll = total.saturating_sub(vis_rows as u64);
                    if max_scroll == 0 || rect.h <= 1.0 {
                        tab.scroll_row = 0;
                    } else {
                        let track_h = rect.h as f64;
                        let thumb_h = ((vis_rows as f64 / total.max(1) as f64) * track_h)
                            .clamp(24.0, track_h);
                        let ratio = if track_h <= thumb_h + 0.5 {
                            ((y - rect.y) as f64 / track_h).clamp(0.0, 1.0)
                        } else {
                            let scrollable = (track_h - thumb_h).max(1.0);
                            (((y - rect.y) as f64 - thumb_h * 0.5) / scrollable).clamp(0.0, 1.0)
                        };
                        tab.scroll_row = (ratio * max_scroll as f64).round() as u64;
                    }
                }
                self.ensure_visible_remote_pages(vis_rows);
            }
            AppCommand::ResultHScrollTrack => self.drag_result_h_scroll(x, rect),
            AppCommand::ResizeResultCol(col_idx) => self.drag_resize_result_col(col_idx, x),
            AppCommand::ExplorerScrollTrack => self.drag_explorer_scroll(y, rect, ctx),
            AppCommand::ConnectListScrollTrack => self.drag_connect_list_scroll(y, rect),
            _ => {}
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
            self.open_or_replace_tab(format!("{label} (Preview)"), preview_sql);
            self.trigger_run_query();
            self.inspect_table(&schema, &label);
        } else if matches!(
            kind,
            CatalogNodeKind::Procedure | CatalogNodeKind::Function | CatalogNodeKind::Trigger
        ) {
            self.selected_sp_key = format!("{schema}.{label}");
            self.right_drawer = super::state::RightDrawer::SpInspector;
            self.refresh_drawer_sp();
            self.refresh_drawer_deps();
        }
    }

    pub(crate) fn focus_editor_only(&mut self, ctx: &mut UiContext) {
        self.quick_search.input.set_focused(false);
        self.explorer_filter.set_focused(false);
        self.drawer.clear_param_focus();
        self.clear_sql_vars_focus();
        self.connect_form.clear_all_focus();
        self.v2.find_replace.find_input.set_focused(false);
        self.v2.find_replace.replace_input.set_focused(false);
        self.db_picker_open = false;
        self.v2.context_menu = None;
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.grid_filter.set_focused(false);
            tab.editor.set_focused(true);
        }
        ctx.set_focus(Some(AppCommand::FocusEditor.to_id()));
    }

    pub(crate) fn refresh_quick_search(&mut self) {
        let _gen = self.engine.search_gate.advance();
        let query = self.quick_search.input.value.trim().to_string();
        self.quick_search.selected = 0;
        if let Ok(hits) = self.engine.search_catalog(&query, 12) {
            self.quick_search.hits = hits;
        }
    }
}
