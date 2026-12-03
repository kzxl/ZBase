mod advanced_ops;
pub mod command;
mod connect_ops;
pub mod connect_state;
pub mod context_menu;
mod data_ops;
pub mod drawer_state;
mod explorer_ops;
mod find_ops;
mod grid_edit_ops;
pub(crate) mod grid_ops;
mod history_ops;
pub mod keybindings;
pub(crate) mod palette_ops;
mod plan_ops;
mod quick_connect_ops;
mod snippet_ops;
pub mod state;
mod update;
mod update_ops;
mod v2_ops;
pub mod v2_state;
pub mod v3;
pub mod v4;
pub mod vault_ops;
mod workspace_ops;

use crate::engine::WorkbenchEngine;
use crate::platform::config::{
    config_path, default_export_dir, default_git_workspace_dir, history_path, load_config,
    profiles_path, save_config, scripts_dir, snippets_path, vault_path, workspace_path, AppConfig,
    Language,
};
use crate::platform::i18n::{self, Strings};
use crate::platform::i18n_ext::{self, ExtStrings};
use command::AppCommand;
use drawer_state::DrawerCache;
use keybindings::map_key_to_command;
use snippet_ops::{AutocompleteState, SnippetsModalState};
use state::{
    compute_explorer_visible_rows, compute_result_visible_rows, ActiveOverlay, ConnectFormState,
    ExplorerItem, ExplorerKindFilter, HistoryModalState, NoticeBanner, QueryTabState,
    QuickConnectState, QuickSearchState, RightDrawer, SessionState,
};
use std::collections::HashMap;
use std::path::PathBuf;
use vault_ops::PendingVaultOp;
use zbase_core::{ConnectionProfile, DbKind, RuntimeSecret};
use zbase_git::DriftEntry;
use zero_ui::{AppEvent, Element, KeyCode, TextInputState, UiContext, ZApplication, ZTheme};

pub struct ZBaseApp {
    pub dark_theme: bool,
    pub language: Language,
    pub auto_reconnect_last: bool,
    pub query_timeout_secs: u64,
    pub sidebar_width: f32,
    pub drawer_width: f32,
    pub editor_rows: usize,
    pub session_state: SessionState,
    pub right_drawer: RightDrawer,
    pub overlay: ActiveOverlay,
    pub tabs: Vec<QueryTabState>,
    pub active_tab: usize,
    pub explorer: Vec<ExplorerItem>,
    pub visible_explorer: Vec<usize>,
    pub explorer_filter: TextInputState,
    pub explorer_kind_filter: ExplorerKindFilter,
    pub explorer_leaf_total: usize,
    pub explorer_leaf_visible: usize,
    pub explorer_scroll: usize,
    pub selected_node: Option<usize>,
    pub selected_sp_key: String,
    pub sp_dry_run: bool,
    pub active_db: String,
    pub active_db_kind: DbKind,
    pub active_read_only: bool,
    pub available_databases: Vec<String>,
    pub db_picker_open: bool,
    pub tools_menu_open: bool,
    pub quick_search: QuickSearchState,
    pub quick_connect: QuickConnectState,
    pub history: HistoryModalState,
    pub snippets_modal: SnippetsModalState,
    pub autocomplete: AutocompleteState,
    pub connect_form: ConnectFormState,
    pub saved_profiles: Vec<ConnectionProfile>,
    pub active_profile_id: Option<String>,
    pub session_secrets: HashMap<String, RuntimeSecret>,
    pub pending_vault_op: Option<PendingVaultOp>,
    pub git_repo_dir: PathBuf,
    pub export_dir: PathBuf,
    pub config_path: PathBuf,
    pub workspace_path: PathBuf,
    pub workspace_persist_enabled: bool,
    pub profiles_path: PathBuf,
    pub vault_path: PathBuf,
    pub history_path: PathBuf,
    pub snippets_path: PathBuf,
    pub scripts_dir: PathBuf,
    pub git_drifts: Vec<DriftEntry>,
    pub drawer: DrawerCache,
    pub notice: Option<NoticeBanner>,
    pub native_dialogs_enabled: bool,
    pub v2: v2_state::V2UiState,
    pub engine: WorkbenchEngine,
}

impl Default for ZBaseApp {
    fn default() -> Self {
        Self::new()
    }
}

impl ZBaseApp {
    pub fn new() -> Self {
        let cfg = AppConfig::default();
        Self {
            dark_theme: cfg.dark_theme,
            language: cfg.language,
            auto_reconnect_last: cfg.auto_reconnect_last,
            query_timeout_secs: cfg.query_timeout_secs,
            sidebar_width: cfg.sidebar_width,
            drawer_width: cfg.drawer_width,
            editor_rows: cfg.editor_rows,
            session_state: SessionState::Disconnected,
            right_drawer: RightDrawer::SpInspector,
            overlay: ActiveOverlay::None,
            tabs: vec![QueryTabState::new(
                "Invoices.sql",
                "SELECT Id, Code, Branch, Amount, Status\nFROM Invoices\nORDER BY Id;\nSELECT COUNT(*) AS TotalInvoices, SUM(Amount) AS TotalAmount FROM Invoices;",
            )],
            active_tab: 0,
            explorer: Vec::new(),
            visible_explorer: Vec::new(),
            explorer_filter: TextInputState::default(),
            explorer_kind_filter: ExplorerKindFilter::All,
            explorer_leaf_total: 0,
            explorer_leaf_visible: 0,
            explorer_scroll: 0,
            selected_node: None,
            selected_sp_key: "dbo.usp_PostInvoice".into(),
            sp_dry_run: true,
            active_db: "ERP_DEV".into(),
            active_db_kind: DbKind::Sqlite,
            active_read_only: false,
            available_databases: vec!["ERP_DEV".into()],
            db_picker_open: false,
            tools_menu_open: false,
            quick_search: QuickSearchState::default(),
            quick_connect: QuickConnectState::default(),
            history: HistoryModalState::default(),
            snippets_modal: SnippetsModalState::default(),
            autocomplete: AutocompleteState::default(),
            connect_form: ConnectFormState::default(),
            saved_profiles: Vec::new(),
            active_profile_id: None,
            session_secrets: HashMap::new(),
            pending_vault_op: None,
            git_repo_dir: default_git_workspace_dir(),
            export_dir: default_export_dir(),
            config_path: config_path(),
            workspace_path: workspace_path(),
            workspace_persist_enabled: false,
            profiles_path: profiles_path(),
            vault_path: vault_path(),
            history_path: history_path(),
            snippets_path: snippets_path(),
            scripts_dir: scripts_dir(),
            git_drifts: Vec::new(),
            drawer: DrawerCache::default(),
            notice: None,
            native_dialogs_enabled: false,
            v2: v2_state::V2UiState::default(),
            engine: WorkbenchEngine::default(),
        }
    }

    pub fn tr(&self) -> &'static Strings {
        i18n::strings(self.language)
    }

    pub fn tr_ext(&self) -> &'static ExtStrings {
        i18n_ext::ext_strings(self.language)
    }

    pub fn load_persisted_config(&mut self, ctx: &mut UiContext) {
        let cfg = load_config(&self.config_path);
        self.dark_theme = cfg.dark_theme;
        self.language = cfg.language;
        self.auto_reconnect_last = cfg.auto_reconnect_last;
        self.query_timeout_secs = cfg.query_timeout_secs;
        self.sidebar_width = cfg.sidebar_width.clamp(180.0, 420.0);
        self.drawer_width = cfg.drawer_width.clamp(240.0, 560.0);
        self.editor_rows = cfg.editor_rows.clamp(4, 24);
        if let Some(dir) = cfg.git_repo_dir.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            self.git_repo_dir = PathBuf::from(dir);
        }
        self.v2.settings_git_dir.value = self.git_repo_dir.display().to_string();
        self.init_ai_from_config(&cfg.ai_provider, &cfg.ai_endpoint, &cfg.ai_model);
        ctx.theme = if self.dark_theme {
            ZTheme::obsidian_dark()
        } else {
            ZTheme::clean_light()
        };
    }

    pub fn save_persisted_config(&self) {
        let cfg = AppConfig {
            dark_theme: self.dark_theme,
            sidebar_width: self.sidebar_width,
            drawer_width: self.drawer_width,
            editor_rows: self.editor_rows,
            language: self.language,
            auto_reconnect_last: self.auto_reconnect_last,
            query_timeout_secs: self.query_timeout_secs,
            git_repo_dir: Some(self.git_repo_dir.display().to_string()),
            ai_provider: self.v2.v4.ai.provider.to_config_str().to_string(),
            ai_endpoint: self.v2.v4.ai.endpoint.value.clone(),
            ai_model: self.v2.v4.ai.model.value.clone(),
        };
        let _ = save_config(&self.config_path, &cfg);
    }

    pub fn active_row_count_u64(&self) -> u64 {
        self.tabs
            .get(self.active_tab)
            .map(|t| t.effective_row_count_u64())
            .unwrap_or(0)
    }

    pub fn active_row_count(&self) -> usize {
        self.tabs
            .get(self.active_tab)
            .map(|t| t.effective_row_count())
            .unwrap_or(0)
    }
}

impl ZApplication for ZBaseApp {
    fn on_init(&mut self, ctx: &mut UiContext) {
        self.engine.open_history_file(&self.history_path);
        self.engine.open_snippets_file(&self.snippets_path);
        self.bootstrap(ctx);
        self.load_persisted_config(ctx);
        self.engine.start_worker(Some(ctx.waker()));
        self.workspace_persist_enabled = true;
        self.restore_workspace_draft();
        self.try_auto_reconnect_last();
    }

    fn update(&mut self, event: AppEvent, ctx: &mut UiContext) {
        if (self.v2.context_menu.is_some() || self.tools_menu_open || self.db_picker_open)
            && matches!(event, AppEvent::KeyPress(KeyCode::Escape))
        {
            self.v2.context_menu = None;
            self.tools_menu_open = false;
            self.db_picker_open = false;
            return;
        }
        if matches!(self.overlay, ActiveOverlay::SnippetsModal)
            && self.handle_snippets_overlay_event(&event, ctx)
        {
            return;
        }
        if matches!(self.overlay, ActiveOverlay::HistoryModal)
            && self.handle_history_overlay_event(&event, ctx)
        {
            return;
        }
        if matches!(self.overlay, ActiveOverlay::QuickSearch) {
            match event {
                AppEvent::KeyPress(KeyCode::Escape) => {
                    self.dispatch(AppCommand::CloseOverlay, ctx);
                    return;
                }
                AppEvent::KeyPress(KeyCode::ArrowDown) => {
                    self.dispatch(AppCommand::QuickSearchNext, ctx);
                    return;
                }
                AppEvent::KeyPress(KeyCode::ArrowUp) => {
                    self.dispatch(AppCommand::QuickSearchPrev, ctx);
                    return;
                }
                AppEvent::KeyPress(KeyCode::Enter) => {
                    self.dispatch(AppCommand::QuickSearchConfirm, ctx);
                    return;
                }
                _ => {}
            }
            if self.quick_search.input.focused
                && self.quick_search.input.handle_event_for_action(
                    AppCommand::FocusSearchInput.to_id(),
                    &event,
                    ctx.modifiers,
                )
            {
                self.refresh_quick_search();
                return;
            }
        }

        if matches!(self.overlay, ActiveOverlay::QuickConnect)
            && self.handle_quick_connect_event(&event, ctx)
        {
            return;
        }
        if matches!(self.overlay, ActiveOverlay::ConnectModal)
            && self.handle_connect_modal_event(&event, ctx)
        {
            return;
        }

        if self.explorer_filter.focused {
            if let AppEvent::KeyPress(KeyCode::Escape) = event {
                if !self.explorer_filter.value.is_empty() {
                    self.explorer_filter.clear();
                    self.explorer_scroll = 0;
                    self.rebuild_visible_explorer();
                } else {
                    self.explorer_filter.set_focused(false);
                    ctx.set_focus(None);
                }
                return;
            }
            if self.explorer_filter.handle_event_for_action(
                AppCommand::FocusExplorerFilter.to_id(),
                &event,
                ctx.modifiers,
            ) {
                self.explorer_scroll = 0;
                self.rebuild_visible_explorer();
                return;
            }
        }
        if matches!(self.overlay, ActiveOverlay::None) {
            if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                if tab.result_view == state::ResultTabView::DocTree
                    && tab.doc_tree.filter.handle_event_for_action(
                        AppCommand::FocusDocTreeFilter.to_id(),
                        &event,
                        ctx.modifiers,
                    )
                {
                    return;
                }
            }
            if self.handle_go_to_row_event(&event, ctx) || self.handle_grid_filter_event(&event, ctx) {
                return;
            }
        }

        if matches!(self.overlay, ActiveOverlay::None) && self.drawer.focused_param.is_some() {
            if let AppEvent::KeyPress(KeyCode::Escape) = event {
                self.drawer.clear_param_focus();
                ctx.set_focus(None);
                return;
            }
            let handled = if let Some((idx, param)) = self.drawer.active_param_input_mut() {
                let action = AppCommand::FocusSpParam(idx).to_id();
                if param.input.handle_event_for_action(action, &event, ctx.modifiers) {
                    if !param.input.value.trim().is_empty() {
                        param.is_null = false;
                    }
                    true
                } else {
                    false
                }
            } else {
                false
            };
            if handled {
                self.rebuild_sp_exec_preview();
                return;
            }
        }

        let in_editor_band = if let AppEvent::MouseWheel { x, y, .. } = event {
            let right_edge = if self.right_drawer.is_open() {
                ctx.window_size.0 - self.drawer_width
            } else {
                ctx.window_size.0
            };
            x > self.sidebar_width
                && x < right_edge
                && y >= 106.0
                && y <= 130.0 + (self.editor_rows as f32) * 18.0
        } else {
            false
        };

        if self.handle_v2_input_event(&event, ctx)
            || self.handle_ai_drawer_input(&event, ctx)
            || self.handle_data_diff_input(&event, ctx)
        {
            return;
        }

        if matches!(self.overlay, ActiveOverlay::None) {
            let editor_action = AppCommand::FocusEditor.to_id();
            match &event {
                AppEvent::PointerDown { action, .. } if *action == editor_action => {
                    self.focus_editor_only(ctx);
                    let visible_lines = self.editor_rows;
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        let layout = crate::ui::sql_editor::sql_editor_layout(
                            tab.editor.line_count(),
                            visible_lines,
                        );
                        tab.editor.handle_event_for_action_with_layout(
                            editor_action,
                            &event,
                            ctx.modifiers,
                            layout,
                        );
                    }
                    return;
                }
                AppEvent::PointerDrag { action, .. }
                | AppEvent::DoubleClick {
                    action: Some(action),
                    ..
                } if *action == editor_action => {
                    let visible_lines = self.editor_rows;
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        let layout = crate::ui::sql_editor::sql_editor_layout(
                            tab.editor.line_count(),
                            visible_lines,
                        );
                        tab.editor.handle_event_for_action_with_layout(
                            editor_action,
                            &event,
                            ctx.modifiers,
                            layout,
                        );
                    }
                    return;
                }
                _ => {}
            }
        }

        let dialect = self.active_sql_dialect();
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.editor.visible_lines = self.editor_rows.max(2);
            let skip_editor_key = matches!(
                event,
                AppEvent::KeyPress(KeyCode::F5) | AppEvent::RightClick { .. }
            ) || (ctx.modifiers.ctrl
                && matches!(
                    event,
                    AppEvent::KeyPress(KeyCode::Enter)
                        | AppEvent::KeyPress(KeyCode::KeyZ)
                        | AppEvent::KeyPress(KeyCode::KeyY)
                ));
            let route_to_editor = tab.editor.focused
                && !skip_editor_key
                && (!matches!(event, AppEvent::MouseWheel { .. }) || in_editor_band);
            if route_to_editor {
                if let AppEvent::MouseWheel { delta_y, .. } = event {
                    if ctx.modifiers.shift {
                        if delta_y < 0.0 {
                            tab.editor_scroll_x = tab.editor_scroll_x.saturating_add(8);
                        } else if delta_y > 0.0 {
                            tab.editor_scroll_x = tab.editor_scroll_x.saturating_sub(8);
                        }
                    } else {
                        tab.editor.handle_event(&event, ctx.modifiers);
                    }
                    return;
                }
                let prev_val = tab.editor.value.clone();
                let prev_cur = tab.editor.cursor;
                tab.editor.handle_event(&event, ctx.modifiers);
                if tab.editor.value != prev_val {
                    tab.editor_history
                        .record_edit(prev_val, prev_cur, tab.editor.value.len());
                    tab.error_lines.clear();
                    tab.highlight_cache.ensure(&tab.editor.value, dialect);
                }
            }
        }

        match event {
            AppEvent::Click(id) => {
                if let Some(cmd) = AppCommand::from_id(id) {
                    self.dispatch(cmd, ctx);
                }
            }
            AppEvent::RightClick { action, x, y } => {
                self.handle_right_click(action, x, y, ctx);
            }
            AppEvent::PointerDrag {
                action,
                x,
                y,
                rect,
                ..
            } => {
                if let Some(cmd) = AppCommand::from_id(action) {
                    self.dispatch_drag(cmd, x, y, rect, ctx);
                }
            }
            AppEvent::KeyPress(key) => {
                if let Some(cmd) = map_key_to_command(key, ctx.modifiers, self, ctx) {
                    self.dispatch(cmd, ctx);
                }
            }
            AppEvent::MouseWheel { delta_y, x, .. } => {
                if x <= self.sidebar_width {
                    let vis_tree = compute_explorer_visible_rows(ctx.window_size.1);
                    let max_scroll = self.visible_explorer_indices().len().saturating_sub(vis_tree);
                    if delta_y < 0.0 {
                        self.explorer_scroll = (self.explorer_scroll + 2).min(max_scroll);
                    } else if delta_y > 0.0 {
                        self.explorer_scroll = self.explorer_scroll.saturating_sub(2);
                    }
                } else if ctx.modifiers.shift {
                    let delta = if delta_y < 0.0 {
                        1
                    } else if delta_y > 0.0 {
                        -1
                    } else {
                        0
                    };
                    if delta != 0 {
                        self.scroll_result_h(delta);
                    }
                } else {
                    let vis_rows = compute_result_visible_rows(ctx.window_size.1, self.editor_rows);
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        let max_scroll = tab
                            .effective_row_count_u64()
                            .saturating_sub(vis_rows as u64);
                        if delta_y < 0.0 {
                            tab.scroll_row = tab.scroll_row.saturating_add(2).min(max_scroll);
                        } else if delta_y > 0.0 {
                            tab.scroll_row = tab.scroll_row.saturating_sub(2);
                        }
                    }
                    self.ensure_visible_remote_pages(vis_rows);
                }
            }
            AppEvent::Wake | AppEvent::Tick { .. } | AppEvent::FrameRendered { .. } => {
                let waker = self.engine.get_waker().unwrap_or_default();
                let vis_rows = compute_result_visible_rows(ctx.window_size.1, self.editor_rows);
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    if let Some(dirty_at) = tab.filter_dirty_at {
                        if dirty_at.elapsed().as_millis() >= 120 {
                            tab.rebuild_grid_view_indices_with_waker(waker);
                        }
                    }
                    tab.poll_virtual_compute();
                }
                self.poll_worker_events();
                self.poll_v4_events();
                self.ensure_visible_remote_pages(vis_rows);
            }
            _ => {}
        }
    }

    fn view(&self, ctx: &UiContext) -> Element {
        crate::ui::view_app(self, ctx)
    }
}
