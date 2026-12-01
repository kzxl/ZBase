pub mod command;
pub mod keybindings;
pub mod state;
mod update;
mod update_ops;

use crate::engine::WorkbenchEngine;
use crate::platform::config::{default_export_dir, default_git_workspace_dir, AppConfig, Language};
use crate::platform::i18n::{self, Strings};
use command::AppCommand;
use keybindings::map_key_to_command;
use state::{
    ActiveOverlay, ConnectFormState, ExplorerItem, NoticeBanner, QueryTabState, QuickSearchState,
    RightDrawer, SessionState,
};
use std::path::PathBuf;
use zbase_core::{CatalogNode, ConnectionProfile};
use zbase_git::DriftEntry;
use zero_ui::{AppEvent, Element, KeyCode, UiContext, ZApplication};

pub struct ZBaseApp {
    pub dark_theme: bool,
    pub language: Language,
    pub sidebar_width: f32,
    pub drawer_width: f32,
    pub session_state: SessionState,
    pub right_drawer: RightDrawer,
    pub overlay: ActiveOverlay,
    pub tabs: Vec<QueryTabState>,
    pub active_tab: usize,
    pub explorer: Vec<ExplorerItem>,
    pub selected_node: Option<usize>,
    pub selected_sp_key: String,
    pub sp_dry_run: bool,
    pub quick_search: QuickSearchState,
    pub connect_form: ConnectFormState,
    pub saved_profiles: Vec<ConnectionProfile>,
    pub git_repo_dir: PathBuf,
    pub export_dir: PathBuf,
    pub git_drifts: Vec<DriftEntry>,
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
            session_state: SessionState::Disconnected,
            right_drawer: RightDrawer::SpInspector,
            overlay: ActiveOverlay::None,
            tabs: vec![QueryTabState::new(
                "Invoices.sql",
                "SELECT Id, Code, Branch, Amount, Status\nFROM Invoices\nORDER BY Id;\nSELECT COUNT(*) AS TotalInvoices, SUM(Amount) AS TotalAmount FROM Invoices;",
            )],
            active_tab: 0,
            explorer: Vec::new(),
            selected_node: None,
            selected_sp_key: "dbo.usp_PostInvoice".into(),
            sp_dry_run: true,
            quick_search: QuickSearchState::default(),
            connect_form: ConnectFormState::default(),
            saved_profiles: Vec::new(),
            git_repo_dir: default_git_workspace_dir(),
            export_dir: default_export_dir(),
            git_drifts: Vec::new(),
            notice: None,
            engine: WorkbenchEngine::default(),
        }
    }

    pub fn tr(&self) -> &'static Strings {
        i18n::strings(self.language)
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
        for node in raw {
            let depth = if node.parent_id.is_some() { 1 } else { 0 };
            self.explorer.push(ExplorerItem {
                node: node.clone(),
                depth,
                expanded: true,
            });
        }
    }
}

impl ZApplication for ZBaseApp {
    fn on_init(&mut self, ctx: &mut UiContext) {
        self.bootstrap(ctx);
        self.engine.start_worker(Some(ctx.waker()));
    }

    fn update(&mut self, event: AppEvent, ctx: &mut UiContext) {
        if matches!(self.overlay, ActiveOverlay::QuickSearch) && self.quick_search.input.focused {
            if let AppEvent::KeyPress(KeyCode::Escape) = event {
                self.dispatch(AppCommand::CloseOverlay, ctx);
                return;
            }
            if self.quick_search.input.handle_event_for_action(
                AppCommand::FocusSearchInput.to_id(),
                &event,
                ctx.modifiers,
            ) {
                self.refresh_quick_search();
                return;
            }
        }

        if matches!(self.overlay, ActiveOverlay::ConnectModal) {
            if let AppEvent::KeyPress(KeyCode::Escape) = event {
                self.dispatch(AppCommand::CloseOverlay, ctx);
                return;
            }
            if let AppEvent::KeyPress(KeyCode::Enter) = event {
                self.dispatch(AppCommand::SubmitConnect, ctx);
                return;
            }
            let (input, field) = self.connect_form.active_input_mut();
            let action = AppCommand::FocusConnectField(field).to_id();
            if input.handle_event_for_action(action, &event, ctx.modifiers) {
                return;
            }
        }

        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            if tab.editor.focused && !matches!(event, AppEvent::KeyPress(KeyCode::F5)) {
                let _ = tab.editor.handle_event(&event, ctx.modifiers);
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
            AppEvent::MouseWheel { delta_y, .. } => {
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    let max_scroll = tab
                        .active_result_set()
                        .map(|r| r.row_count().saturating_sub(12))
                        .unwrap_or(0);
                    if delta_y < 0.0 {
                        tab.scroll_row = (tab.scroll_row + 2).min(max_scroll);
                    } else if delta_y > 0.0 {
                        tab.scroll_row = tab.scroll_row.saturating_sub(2);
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
