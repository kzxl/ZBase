pub mod command;
pub mod drawer_state;
mod history_ops;
pub mod keybindings;
pub mod state;
mod update;
mod update_ops;

use crate::engine::WorkbenchEngine;
use crate::platform::config::{
    config_path, default_export_dir, default_git_workspace_dir, history_path, load_config,
    profiles_path, save_config, AppConfig, Language,
};
use crate::platform::i18n::{self, Strings};
use command::AppCommand;
use drawer_state::DrawerCache;
use keybindings::map_key_to_command;
use state::{
    compute_result_visible_rows, ActiveOverlay, ConnectFormState, ExplorerItem, HistoryModalState,
    NoticeBanner, QueryTabState, QuickSearchState, RightDrawer, SessionState,
};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use zbase_core::{CatalogNode, ConnectionProfile, DbKind};
use zbase_git::DriftEntry;
use zero_ui::{AppEvent, Element, KeyCode, TextInputState, UiContext, ZApplication, ZTheme};

pub struct ZBaseApp {
    pub dark_theme: bool,
    pub language: Language,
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
    pub explorer_scroll: usize,
    pub selected_node: Option<usize>,
    pub selected_sp_key: String,
    pub sp_dry_run: bool,
    pub active_db: String,
    pub active_db_kind: DbKind,
    pub active_read_only: bool,
    pub available_databases: Vec<String>,
    pub db_picker_open: bool,
    pub quick_search: QuickSearchState,
    pub history: HistoryModalState,
    pub connect_form: ConnectFormState,
    pub saved_profiles: Vec<ConnectionProfile>,
    pub git_repo_dir: PathBuf,
    pub export_dir: PathBuf,
    pub config_path: PathBuf,
    pub profiles_path: PathBuf,
    pub history_path: PathBuf,
    pub git_drifts: Vec<DriftEntry>,
    pub drawer: DrawerCache,
    pub notice: Option<NoticeBanner>,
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
            explorer_scroll: 0,
            selected_node: None,
            selected_sp_key: "dbo.usp_PostInvoice".into(),
            sp_dry_run: true,
            active_db: "ERP_DEV".into(),
            active_db_kind: DbKind::Sqlite,
            active_read_only: false,
            available_databases: vec!["ERP_DEV".into()],
            db_picker_open: false,
            quick_search: QuickSearchState::default(),
            history: HistoryModalState::default(),
            connect_form: ConnectFormState::default(),
            saved_profiles: Vec::new(),
            git_repo_dir: default_git_workspace_dir(),
            export_dir: default_export_dir(),
            config_path: config_path(),
            profiles_path: profiles_path(),
            history_path: history_path(),
            git_drifts: Vec::new(),
            drawer: DrawerCache::default(),
            notice: None,
            engine: WorkbenchEngine::default(),
        }
    }

    pub fn tr(&self) -> &'static Strings {
        i18n::strings(self.language)
    }

    pub fn load_persisted_config(&mut self, ctx: &mut UiContext) {
        let cfg = load_config(&self.config_path);
        self.dark_theme = cfg.dark_theme;
        self.language = cfg.language;
        self.sidebar_width = cfg.sidebar_width.clamp(180.0, 420.0);
        self.drawer_width = cfg.drawer_width.clamp(240.0, 560.0);
        self.editor_rows = cfg.editor_rows.clamp(4, 24);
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
        };
        let _ = save_config(&self.config_path, &cfg);
    }

    pub fn active_row_count(&self) -> usize {
        self.tabs
            .get(self.active_tab)
            .and_then(|t| t.active_result_set())
            .map(|r| r.row_count())
            .unwrap_or(0)
    }

    pub(crate) fn rebuild_explorer_nodes(&mut self, raw: &[CatalogNode]) {
        self.explorer.clear();
        self.explorer_scroll = 0;
        for node in raw {
            let depth = if node.parent_id.is_some() { 1 } else { 0 };
            self.explorer.push(ExplorerItem {
                node: node.clone(),
                depth,
                expanded: true,
            });
        }
        self.rebuild_visible_explorer();
    }

    pub fn visible_explorer_indices(&self) -> &[usize] {
        &self.visible_explorer
    }

    pub fn rebuild_visible_explorer(&mut self) {
        let needle = self.explorer_filter.value.trim().to_ascii_lowercase();
        if needle.is_empty() {
            let mut folder_expanded: HashMap<&str, bool> = HashMap::new();
            for item in &self.explorer {
                if item.node.parent_id.is_none() {
                    folder_expanded.insert(item.node.id.as_str(), item.expanded);
                }
            }
            self.visible_explorer = self
                .explorer
                .iter()
                .enumerate()
                .filter(|(_, item)| match item.node.parent_id.as_deref() {
                    Some(pid) => folder_expanded.get(pid).copied().unwrap_or(true),
                    None => true,
                })
                .map(|(i, _)| i)
                .collect();
            return;
        }

        let mut folders_with_hits: HashSet<&str> = HashSet::new();
        for item in &self.explorer {
            if let Some(pid) = item.node.parent_id.as_deref() {
                if item_matches(&item.node, &needle) {
                    folders_with_hits.insert(pid);
                }
            }
        }
        self.visible_explorer = self
            .explorer
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                if item.node.parent_id.is_none() {
                    folders_with_hits.contains(item.node.id.as_str())
                        || item_matches(&item.node, &needle)
                } else {
                    item_matches(&item.node, &needle)
                }
            })
            .map(|(i, _)| i)
            .collect();
    }
}

fn item_matches(node: &CatalogNode, needle: &str) -> bool {
    node.label.to_ascii_lowercase().contains(needle)
        || node
            .badge
            .as_deref()
            .is_some_and(|b| b.to_ascii_lowercase().contains(needle))
}

impl ZApplication for ZBaseApp {
    fn on_init(&mut self, ctx: &mut UiContext) {
        self.engine.open_history_file(&self.history_path);
        self.bootstrap(ctx);
        self.load_persisted_config(ctx);
        self.engine.start_worker(Some(ctx.waker()));
    }

    fn update(&mut self, event: AppEvent, ctx: &mut UiContext) {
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

        if matches!(self.overlay, ActiveOverlay::ConnectModal) {
            match event {
                AppEvent::KeyPress(KeyCode::Escape) => {
                    self.dispatch(AppCommand::CloseOverlay, ctx);
                    return;
                }
                AppEvent::KeyPress(KeyCode::Enter) => {
                    self.dispatch(AppCommand::SubmitConnect, ctx);
                    return;
                }
                AppEvent::KeyPress(KeyCode::Tab) => {
                    let cmd = if ctx.modifiers.shift {
                        AppCommand::ConnectPrevField
                    } else {
                        AppCommand::ConnectNextField
                    };
                    self.dispatch(cmd, ctx);
                    return;
                }
                _ => {}
            }
            let (input, field) = self.connect_form.active_input_mut();
            let action = AppCommand::FocusConnectField(field).to_id();
            if input.handle_event_for_action(action, &event, ctx.modifiers) {
                return;
            }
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

        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            let route_to_editor = tab.editor.focused
                && !matches!(event, AppEvent::KeyPress(KeyCode::F5))
                && (!matches!(event, AppEvent::MouseWheel { .. }) || in_editor_band);
            if route_to_editor
                && tab.editor.handle_event(&event, ctx.modifiers)
                && matches!(event, AppEvent::MouseWheel { .. })
            {
                return;
            }
        }

        match event {
            AppEvent::Click(id) => {
                if let Some(cmd) = AppCommand::from_id(id) {
                    self.dispatch(cmd, ctx);
                }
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
                    let vis_tree = ((ctx.window_size.1 - 160.0) / 26.0).floor().max(6.0) as usize;
                    let max_scroll = self.visible_explorer_indices().len().saturating_sub(vis_tree);
                    if delta_y < 0.0 {
                        self.explorer_scroll = (self.explorer_scroll + 2).min(max_scroll);
                    } else if delta_y > 0.0 {
                        self.explorer_scroll = self.explorer_scroll.saturating_sub(2);
                    }
                } else {
                    let vis_rows = compute_result_visible_rows(ctx.window_size.1, self.editor_rows);
                    if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                        let max_scroll = tab
                            .active_result_set()
                            .map(|r| r.row_count().saturating_sub(vis_rows))
                            .unwrap_or(0);
                        if delta_y < 0.0 {
                            tab.scroll_row = (tab.scroll_row + 2).min(max_scroll);
                        } else if delta_y > 0.0 {
                            tab.scroll_row = tab.scroll_row.saturating_sub(2);
                        }
                    }
                }
            }
            AppEvent::Wake | AppEvent::Tick { .. } | AppEvent::FrameRendered { .. } => {
                self.poll_worker_events();
            }
            _ => {}
        }
    }

    fn view(&self, ctx: &UiContext) -> Element {
        crate::ui::view_app(self, ctx)
    }
}
