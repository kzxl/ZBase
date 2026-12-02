pub mod profiler_diff;
pub mod state;

use super::command::AppCommand;
use super::state::ResultTabView;
use super::ZBaseApp;
use crate::platform::i18n_v3::{self, V3Strings};
use zero_ui::{AppEvent, UiContext};

impl ZBaseApp {
    pub fn tr_v3(&self) -> &'static V3Strings {
        i18n_v3::v3_strings(self.language)
    }

    pub(crate) fn dispatch_v3_command(&mut self, cmd: AppCommand, _ctx: &mut UiContext) {
        match cmd {
            AppCommand::OpenColumnProfiler => self.open_column_profiler(None),
            AppCommand::SelectProfileColumn(c) => self.select_profile_column(c),
            AppCommand::ShowProfilerTab => self.open_column_profiler(Some(self.v2.v3.profiler.selected_col)),
            AppCommand::PinResultBaseline => self.pin_result_as_baseline(),
            AppCommand::CompareWithBaseline => self.compare_with_baseline(),
            AppCommand::ClearResultBaseline => self.clear_result_baseline(),
            AppCommand::ShowResultDiffTab => {
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    tab.result_view = ResultTabView::ResultDiff;
                }
            }
            _ => {}
        }
    }

    pub(crate) fn handle_v3_input_event(&mut self, _event: &AppEvent, _ctx: &mut UiContext) -> bool {
        false
    }
}
