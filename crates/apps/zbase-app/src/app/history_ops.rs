use super::command::AppCommand;
use super::state::{ActiveOverlay, NoticeBanner};
use super::ZBaseApp;
use zero_ui::{AppEvent, KeyCode, StatusTone, UiContext};

impl ZBaseApp {
    pub(crate) fn toggle_history_modal(&mut self, ctx: &mut UiContext) {
        if matches!(self.overlay, ActiveOverlay::HistoryModal) {
            self.overlay = ActiveOverlay::None;
            self.history.input.set_focused(false);
        } else {
            self.explorer_filter.set_focused(false);
            self.drawer.clear_param_focus();
            self.connect_form.clear_all_focus();
            self.quick_search.input.set_focused(false);
            self.db_picker_open = false;
            self.overlay = ActiveOverlay::HistoryModal;
            self.history.input.set_focused(true);
            self.refresh_history();
            ctx.set_focus(Some(AppCommand::FocusHistoryInput.to_id()));
        }
    }

    pub(crate) fn refresh_history(&mut self) {
        let filter = self.history.input.value.trim().to_string();
        self.history.entries = self.engine.recent_history(&filter, 40);
        self.history.selected = 0;
    }

    pub(crate) fn select_history_entry(&mut self, idx: usize) {
        let Some(entry) = self.history.entries.get(idx).cloned() else {
            return;
        };
        self.open_or_replace_tab("History.sql".into(), entry.sql);
        self.overlay = ActiveOverlay::None;
        self.history.input.set_focused(false);
    }

    pub(crate) fn clear_history(&mut self) {
        self.engine.clear_history();
        self.history.entries.clear();
        self.history.selected = 0;
        self.notice = Some(NoticeBanner {
            message: "Cleared query history.".into(),
            tone: StatusTone::Info,
        });
    }

    pub(crate) fn handle_history_overlay_event(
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
                self.dispatch(AppCommand::HistoryNext, ctx);
                return true;
            }
            AppEvent::KeyPress(KeyCode::ArrowUp) => {
                self.dispatch(AppCommand::HistoryPrev, ctx);
                return true;
            }
            AppEvent::KeyPress(KeyCode::Enter) => {
                self.dispatch(AppCommand::HistoryConfirm, ctx);
                return true;
            }
            _ => {}
        }
        if self.history.input.focused
            && self.history.input.handle_event_for_action(
                AppCommand::FocusHistoryInput.to_id(),
                event,
                ctx.modifiers,
            )
        {
            self.refresh_history();
            return true;
        }
        false
    }
}
