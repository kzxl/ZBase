use super::command::{AppCommand, DrawerKind};
use super::state::{ActiveOverlay, NoticeBanner, QueryTabState, SessionState};
use super::ZBaseApp;
use zbase_core::{CatalogNodeKind, EnvTier};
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
                self.execute_active_tab();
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
            AppCommand::RunQuery => self.execute_active_tab(),
            AppCommand::NewTab => {
                let n = self.tabs.len() + 1;
                self.tabs
                    .push(QueryTabState::new(format!("Query {n}"), "SELECT * FROM Invoices;"));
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
                    self.right_drawer = self.right_drawer.toggled(DrawerKind::SpInspector);
                    if !self.right_drawer.matches_kind(DrawerKind::SpInspector) {
                        self.right_drawer = super::state::RightDrawer::SpInspector;
                    }
                    self.selected_sp_key = format!("{}.{}", hit.schema, hit.name);
                    self.overlay = ActiveOverlay::None;
                    self.quick_search.input.set_focused(false);
                }
            }
            AppCommand::CloseOverlay => {
                self.overlay = ActiveOverlay::None;
                self.quick_search.input.set_focused(false);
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
                        .output
                        .as_ref()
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

    pub(crate) fn execute_active_tab(&mut self) {
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let sql = tab.editor.value.clone();
        match self.engine.execute_sql(&sql) {
            Ok(out) => {
                let rows = out.result_sets.first().map(|r| r.row_count()).unwrap_or(0);
                let elapsed = out.elapsed_ms;
                tab.output = Some(out);
                tab.scroll_row = 0;
                tab.last_error = None;
                self.notice = Some(NoticeBanner {
                    message: format!("Query completed: {rows} row(s) in {elapsed} ms"),
                    tone: StatusTone::Success,
                });
            }
            Err(err) => {
                let msg = err.to_string();
                tab.last_error = Some(msg.clone());
                self.notice = Some(NoticeBanner {
                    message: msg,
                    tone: StatusTone::Danger,
                });
            }
        }
    }

    fn on_select_tree_node(&mut self, idx: usize) {
        self.selected_node = Some(idx);
        let Some(item) = self.explorer.get(idx) else {
            return;
        };
        let label = item.node.label.clone();
        let kind = item.node.kind;
        if matches!(kind, CatalogNodeKind::Table | CatalogNodeKind::View) {
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                tab.editor.value = format!("SELECT * FROM {label} LIMIT 100;");
                tab.editor.cursor = tab.editor.value.len();
            }
            self.execute_active_tab();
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
