use super::command::AppCommand;
use super::state::{ActiveOverlay, NoticeBanner};
use super::ZBaseApp;
use std::collections::HashMap;
use zbase_catalog::SqlSnippet;
use zbase_core::CatalogNodeKind;
use zbase_dialect::{
    active_token_start, suggest_completions, CompletionCatalog, CompletionItem,
};
use zero_ui::{AppEvent, KeyCode, StatusTone, TextInputState, UiContext};

#[derive(Default)]
pub struct SnippetsModalState {
    pub input: TextInputState,
    pub entries: Vec<SqlSnippet>,
    pub selected: usize,
}

#[derive(Default)]
pub struct AutocompleteState {
    pub items: Vec<CompletionItem>,
    pub visible: bool,
}

impl ZBaseApp {
    pub(crate) fn dispatch_snippet_and_ac_command(
        &mut self,
        cmd: AppCommand,
        ctx: &mut UiContext,
    ) {
        match cmd {
            AppCommand::ToggleSnippetsModal => self.toggle_snippets_modal(ctx),
            AppCommand::FocusSnippetFilter => {
                self.snippets_modal.input.set_focused(true);
                ctx.set_focus(Some(AppCommand::FocusSnippetFilter.to_id()));
            }
            AppCommand::SaveCurrentTabAsSnippet => self.save_current_tab_as_snippet(),
            AppCommand::SelectSnippet(idx) => self.insert_snippet(idx, ctx),
            AppCommand::DeleteSnippet(idx) => self.delete_snippet_at(idx),
            AppCommand::TriggerAutocomplete => self.trigger_autocomplete(),
            AppCommand::AcceptAutocomplete(idx) => self.accept_autocomplete(idx),
            AppCommand::DismissAutocomplete => {
                self.autocomplete.visible = false;
                self.autocomplete.items.clear();
            }
            _ => {}
        }
    }

    fn toggle_snippets_modal(&mut self, ctx: &mut UiContext) {
        if matches!(self.overlay, ActiveOverlay::SnippetsModal) {
            self.overlay = ActiveOverlay::None;
            self.snippets_modal.input.set_focused(false);
            ctx.set_focus(None);
            return;
        }
        self.quick_search.input.set_focused(false);
        self.history.input.set_focused(false);
        self.explorer_filter.set_focused(false);
        self.drawer.clear_param_focus();
        self.connect_form.clear_all_focus();
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.editor.set_focused(false);
        }
        self.db_picker_open = false;
        self.overlay = ActiveOverlay::SnippetsModal;
        self.snippets_modal.input.clear();
        self.snippets_modal.input.set_focused(true);
        ctx.set_focus(Some(AppCommand::FocusSnippetFilter.to_id()));
        self.refresh_snippets_list();
    }

    pub(crate) fn refresh_snippets_list(&mut self) {
        let q = self.snippets_modal.input.value.trim().to_string();
        self.snippets_modal.entries = self.engine.list_snippets(&q, 40);
        self.snippets_modal.selected = 0;
    }

    fn save_current_tab_as_snippet(&mut self) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let sql = tab.editor.value.trim().to_string();
        if sql.is_empty() {
            return;
        }
        let name = if self.snippets_modal.input.value.trim().is_empty() {
            tab.title.trim_end_matches(".sql").to_string()
        } else {
            self.snippets_modal.input.value.trim().to_string()
        };
        match self.engine.save_snippet(&name, "Saved", &sql) {
            Ok(_) => {
                self.snippets_modal.input.clear();
                self.refresh_snippets_list();
                self.notice = Some(NoticeBanner {
                    message: format!("Saved snippet '{name}'."),
                    tone: StatusTone::Success,
                });
            }
            Err(err) => {
                self.notice = Some(NoticeBanner {
                    message: format!("Save snippet failed: {err}"),
                    tone: StatusTone::Danger,
                });
            }
        }
    }

    fn insert_snippet(&mut self, idx: usize, ctx: &mut UiContext) {
        let Some(snip) = self.snippets_modal.entries.get(idx).cloned() else {
            return;
        };
        self.overlay = ActiveOverlay::None;
        self.snippets_modal.input.set_focused(false);
        ctx.set_focus(Some(AppCommand::FocusEditor.to_id()));
        self.open_or_replace_tab(format!("{}.sql", snip.name), snip.sql);
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.editor.set_focused(true);
        }
    }

    fn delete_snippet_at(&mut self, idx: usize) {
        let Some(snip) = self.snippets_modal.entries.get(idx).cloned() else {
            return;
        };
        if self.engine.delete_snippet(snip.id) {
            self.refresh_snippets_list();
        }
    }

    pub(crate) fn handle_snippets_overlay_event(
        &mut self,
        event: &AppEvent,
        ctx: &mut UiContext,
    ) -> bool {
        match event {
            AppEvent::KeyPress(KeyCode::Escape) => {
                self.dispatch(AppCommand::CloseOverlay, ctx);
                return true;
            }
            AppEvent::KeyPress(KeyCode::ArrowDown) => {
                if !self.snippets_modal.entries.is_empty() {
                    self.snippets_modal.selected =
                        (self.snippets_modal.selected + 1) % self.snippets_modal.entries.len();
                }
                return true;
            }
            AppEvent::KeyPress(KeyCode::ArrowUp) => {
                if !self.snippets_modal.entries.is_empty() {
                    self.snippets_modal.selected = if self.snippets_modal.selected == 0 {
                        self.snippets_modal.entries.len() - 1
                    } else {
                        self.snippets_modal.selected - 1
                    };
                }
                return true;
            }
            AppEvent::KeyPress(KeyCode::Enter) => {
                self.insert_snippet(self.snippets_modal.selected, ctx);
                return true;
            }
            _ => {}
        }
        if self.snippets_modal.input.focused
            && self.snippets_modal.input.handle_event_for_action(
                AppCommand::FocusSnippetFilter.to_id(),
                event,
                ctx.modifiers,
            )
        {
            self.refresh_snippets_list();
            return true;
        }
        false
    }

    pub(crate) fn build_completion_catalog(&self) -> CompletionCatalog {
        let mut cat = CompletionCatalog::default();
        for item in &self.explorer {
            match item.node.kind {
                CatalogNodeKind::Table => cat.tables.push(item.node.id.clone()),
                CatalogNodeKind::View => cat.views.push(item.node.id.clone()),
                CatalogNodeKind::Procedure => cat.procedures.push(item.node.id.clone()),
                CatalogNodeKind::Function => cat.functions.push(item.node.id.clone()),
                _ => {}
            }
        }
        for obj in self.engine.programmable_objects() {
            let key = obj.key();
            match obj.kind {
                zbase_core::ProgrammableKind::Procedure => {
                    if !cat.procedures.contains(&key) {
                        cat.procedures.push(key);
                    }
                }
                zbase_core::ProgrammableKind::View => {
                    if !cat.views.contains(&key) {
                        cat.views.push(key);
                    }
                }
                zbase_core::ProgrammableKind::Function => {
                    if !cat.functions.contains(&key) {
                        cat.functions.push(key);
                    }
                }
                zbase_core::ProgrammableKind::Trigger => {}
            }
        }
        let mut cols_map: HashMap<String, Vec<String>> = HashMap::new();
        if let Some(ref info) = self.drawer.table_schema {
            cols_map.insert(
                info.key(),
                info.columns.iter().map(|c| c.name.clone()).collect(),
            );
        }
        cat.columns_by_table = cols_map;
        cat
    }

    pub(crate) fn trigger_autocomplete(&mut self) {
        let catalog = self.build_completion_catalog();
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let items = suggest_completions(&tab.editor.value, tab.editor.cursor, &catalog, 8);
        self.autocomplete.visible = !items.is_empty();
        self.autocomplete.items = items;
    }

    pub(crate) fn accept_autocomplete(&mut self, idx: usize) {
        let Some(item) = self.autocomplete.items.get(idx).cloned() else {
            return;
        };
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let cursor = tab.editor.cursor.min(tab.editor.value.len());
        let start = active_token_start(&tab.editor.value, cursor);
        tab.editor
            .value
            .replace_range(start..cursor, &item.insert_text);
        tab.editor.cursor = start + item.insert_text.len();
        tab.editor.set_focused(true);
        self.autocomplete.visible = false;
        self.autocomplete.items.clear();
    }
}
