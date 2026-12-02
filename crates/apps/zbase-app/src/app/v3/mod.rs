pub mod state;

use super::command::AppCommand;
use super::ZBaseApp;
use crate::platform::i18n_v3::{self, V3Strings};
use zero_ui::{AppEvent, UiContext};

impl ZBaseApp {
    pub fn tr_v3(&self) -> &'static V3Strings {
        i18n_v3::v3_strings(self.language)
    }

    pub(crate) fn dispatch_v3_command(&mut self, _cmd: AppCommand, _ctx: &mut UiContext) {}

    pub(crate) fn handle_v3_input_event(&mut self, _event: &AppEvent, _ctx: &mut UiContext) -> bool {
        false
    }
}
