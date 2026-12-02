use super::command::AppCommand;
use super::ZBaseApp;
use zero_ui::{AppEvent, UiContext};

impl ZBaseApp {
    pub(crate) fn dispatch_v2_command(&mut self, _cmd: AppCommand, _ctx: &mut UiContext) {}

    pub(crate) fn handle_v2_input_event(&mut self, _event: &AppEvent, _ctx: &mut UiContext) -> bool {
        false
    }
}
