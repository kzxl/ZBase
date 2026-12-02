pub mod erd_codegen;
pub mod profiler_diff;
pub mod state;

use super::command::AppCommand;
use super::state::ResultTabView;
use super::ZBaseApp;
use crate::engine::diff_worker::V3WorkerOut;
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
            AppCommand::ShowProfilerTab => {
                self.open_column_profiler(Some(self.v2.v3.profiler.selected_col))
            }
            AppCommand::PinResultBaseline => self.pin_result_as_baseline(),
            AppCommand::CompareWithBaseline => self.compare_with_baseline(),
            AppCommand::ClearResultBaseline => self.clear_result_baseline(),
            AppCommand::ShowResultDiffTab => {
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    tab.result_view = ResultTabView::ResultDiff;
                }
            }
            AppCommand::OpenErDiagramModal => self.open_er_diagram_modal(),
            AppCommand::CopyErMermaid => self.copy_er_mermaid(),
            AppCommand::JumpToFkRow => self.jump_to_fk_row(),
            AppCommand::OpenCodegenModal(from_res) => self.open_codegen_modal(from_res),
            AppCommand::SelectCodegenLang(lang) => self.select_codegen_lang(lang),
            AppCommand::CopyGeneratedModel => self.copy_generated_model(),
            _ => {}
        }
    }

    pub(crate) fn handle_v3_worker_out(&mut self, out: V3WorkerOut) {
        match out {
            V3WorkerOut::ErSchemaLoaded { result } => self.on_er_schema_loaded(*result),
            V3WorkerOut::BenchmarkDone { .. } => {}
        }
    }

    pub(crate) fn handle_v3_input_event(&mut self, _event: &AppEvent, _ctx: &mut UiContext) -> bool {
        false
    }
}
