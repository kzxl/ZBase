use crate::app::command::AppCommand;
use crate::app::state::{ActiveOverlay, NoticeBanner, QueryExecState};
use crate::app::v4::state::V4JobMessage;
use crate::app::ZBaseApp;
use zbase_core::{
    build_ai_prompts, build_schema_context, extract_sql_from_markdown, send_ai_prompt, AiConfig,
    AiProviderKind, AiTaskKind, TableSchemaInfo,
};
use zero_ui::{AppEvent, KeyCode, StatusTone, TextInputState, UiContext};

pub const AI_VAULT_KEY: &str = "ai:api_key";

pub struct AiAssistantState {
    pub provider: AiProviderKind,
    pub endpoint: TextInputState,
    pub model: TextInputState,
    pub api_key: TextInputState,
    pub prompt: TextInputState,
    pub task: AiTaskKind,
    pub config_open: bool,
    pub loading: bool,
    pub reply: String,
    pub error: Option<String>,
    pub has_saved_key: bool,
}

impl Default for AiAssistantState {
    fn default() -> Self {
        let mut endpoint = TextInputState::default();
        endpoint.value = AiProviderKind::Ollama.default_endpoint().into();
        let mut model = TextInputState::default();
        model.value = AiProviderKind::Ollama.default_model().into();
        let mut api_key = TextInputState::default();
        api_key.password = true;
        Self {
            provider: AiProviderKind::Ollama,
            endpoint,
            model,
            api_key,
            prompt: TextInputState::default(),
            task: AiTaskKind::GenerateSql,
            config_open: false,
            loading: false,
            reply: String::new(),
            error: None,
            has_saved_key: false,
        }
    }
}

impl AiAssistantState {
    pub fn clear_focus(&mut self) {
        self.prompt.set_focused(false);
        self.endpoint.set_focused(false);
        self.model.set_focused(false);
        self.api_key.set_focused(false);
    }
}

impl ZBaseApp {
    pub(crate) fn init_ai_from_config(&mut self, prov: &str, endpoint: &str, model: &str) {
        let has_saved = self
            .secret_vault()
            .get(AI_VAULT_KEY)
            .ok()
            .flatten()
            .is_some_and(|s| !s.is_empty());
        let p = AiProviderKind::from_config_str(prov);
        let ai = &mut self.v2.v4.ai;
        ai.provider = p;
        ai.endpoint.value = if endpoint.trim().is_empty() {
            p.default_endpoint().to_string()
        } else {
            endpoint.to_string()
        };
        ai.model.value = if model.trim().is_empty() {
            p.default_model().to_string()
        } else {
            model.to_string()
        };
        ai.has_saved_key = has_saved;
    }

    pub(crate) fn cycle_ai_provider(&mut self) {
        let ai = &mut self.v2.v4.ai;
        let old = ai.provider;
        let next = old.next();
        ai.provider = next;
        if ai.endpoint.value.trim().is_empty() || ai.endpoint.value == old.default_endpoint() {
            ai.endpoint.value = next.default_endpoint().to_string();
        }
        if ai.model.value.trim().is_empty() || ai.model.value == old.default_model() {
            ai.model.value = next.default_model().to_string();
        }
        self.save_persisted_config();
    }

    pub(crate) fn save_ai_api_key_to_vault(&mut self) {
        let raw = self.v2.v4.ai.api_key.value.trim().to_string();
        let vault = self.secret_vault();
        if raw.is_empty() {
            let _ = vault.remove(AI_VAULT_KEY);
            self.v2.v4.ai.has_saved_key = false;
            self.notice = Some(NoticeBanner {
                message: "Cleared AI API key from encrypted vault.".into(),
                tone: StatusTone::Info,
            });
            return;
        }
        match vault.set(AI_VAULT_KEY, &raw) {
            Ok(()) => {
                self.v2.v4.ai.has_saved_key = true;
                self.notice = Some(NoticeBanner {
                    message: "Saved AI API key to encrypted vault.".into(),
                    tone: StatusTone::Success,
                });
            }
            Err(err) => {
                self.notice = Some(NoticeBanner {
                    message: format!("Vault save failed: {err}"),
                    tone: StatusTone::Danger,
                });
            }
        }
    }

    pub(crate) fn handle_ai_drawer_input(&mut self, event: &AppEvent, ctx: &UiContext) -> bool {
        if !matches!(self.overlay, ActiveOverlay::None)
            || !matches!(self.right_drawer, crate::app::state::RightDrawer::AiAssistant)
        {
            return false;
        }
        let ai = &mut self.v2.v4.ai;
        if ai.prompt.focused {
            if matches!(event, AppEvent::KeyPress(KeyCode::Enter)) && ctx.modifiers.ctrl {
                self.run_ai_assistant_prompt();
                return true;
            }
            return ai
                .prompt
                .handle_event_for_action(AppCommand::AiFocusPrompt.to_id(), event, ctx.modifiers);
        }
        if ai
            .endpoint
            .handle_event_for_action(AppCommand::AiFocusEndpoint.to_id(), event, ctx.modifiers)
        {
            return true;
        }
        if ai
            .model
            .handle_event_for_action(AppCommand::AiFocusModel.to_id(), event, ctx.modifiers)
        {
            return true;
        }
        ai.api_key
            .handle_event_for_action(AppCommand::AiFocusApiKey.to_id(), event, ctx.modifiers)
    }

    pub(crate) fn run_ai_assistant_prompt(&mut self) {
        if self.v2.v4.ai.loading {
            return;
        }
        self.save_persisted_config();
        let user_prompt = self.v2.v4.ai.prompt.value.trim().to_string();
        let task = self.v2.v4.ai.task;
        if user_prompt.is_empty() && task == AiTaskKind::GenerateSql {
            self.v2.v4.ai.error = Some("Enter a request prompt first.".into());
            return;
        }
        let cfg = AiConfig {
            provider: self.v2.v4.ai.provider,
            endpoint: self.v2.v4.ai.endpoint.value.trim().to_string(),
            model: self.v2.v4.ai.model.value.trim().to_string(),
        };
        let typed_key = self.v2.v4.ai.api_key.value.trim().to_string();
        let api_key = if !typed_key.is_empty() {
            Some(typed_key)
        } else {
            self.secret_vault()
                .get(AI_VAULT_KEY)
                .ok()
                .flatten()
                .filter(|s| !s.is_empty())
        };

        let mut tables: Vec<TableSchemaInfo> = Vec::new();
        if let Some(ref ts) = self.drawer.table_schema {
            tables.push(ts.clone());
        }
        if tables.is_empty() {
            tables.extend(self.engine.load_demo_er_schema_sync().into_iter().take(12));
        }
        let schema_ctx = build_schema_context(&tables, 12);
        let tab = self.tabs.get(self.active_tab);
        let active_sql = tab.map(|t| t.editor.value.clone()).unwrap_or_default();
        let last_err = tab.and_then(|t| match &t.exec_state {
            QueryExecState::Error(e) => Some(e.clone()),
            _ => None,
        });
        let plan_summary = tab.and_then(|t| {
            t.execution_plan.as_ref().map(|p| {
                format!(
                    "{} node(s), {} diagnostic(s), {} missing index(es)",
                    p.nodes.len(),
                    p.diagnostics.len(),
                    p.missing_indexes.len()
                )
            })
        });
        let dialect = self.active_db_kind.as_str();
        let (system, user) = build_ai_prompts(
            task,
            dialect,
            &schema_ctx,
            &user_prompt,
            &active_sql,
            last_err.as_deref(),
            plan_summary.as_deref(),
        );

        self.v2.v4.ai.loading = true;
        self.v2.v4.ai.error = None;
        let tx = self.v2.v4.ensure_job_sender();
        let waker = self.engine.get_waker().unwrap_or_default();
        std::thread::spawn(move || {
            let res = send_ai_prompt(&cfg, api_key.as_deref(), &system, &user)
                .map_err(|e| e.to_string());
            let _ = tx.send(V4JobMessage::AiReply(res));
            waker.wake();
        });
    }

    pub(crate) fn insert_ai_sql_to_active_tab(&mut self) {
        let reply = self.v2.v4.ai.reply.trim();
        if reply.is_empty() {
            return;
        }
        let sql = extract_sql_from_markdown(reply);
        if sql.is_empty() {
            return;
        }
        let dialect = self.active_sql_dialect();
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            let prev = tab.editor.value.clone();
            let prev_cur = tab.editor.cursor;
            if tab.editor.value.trim().is_empty() {
                tab.editor.value = sql;
            } else {
                tab.editor.value.push_str("\n\n");
                tab.editor.value.push_str(&sql);
            }
            tab.editor.cursor = tab.editor.value.len();
            tab.editor_history
                .record_edit(prev, prev_cur, tab.editor.value.len());
            tab.highlight_cache.ensure(&tab.editor.value, dialect);
        }
        self.notice = Some(NoticeBanner {
            message: "Inserted AI SQL snippet into active editor.".into(),
            tone: StatusTone::Success,
        });
    }
}
