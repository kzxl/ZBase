pub mod erd_codegen;
pub mod profiler_diff;
pub mod safety_bench;
pub mod state;

use super::command::AppCommand;
use super::state::{ActiveOverlay, ResultTabView};
use super::ZBaseApp;
use crate::engine::diff_worker::V3WorkerOut;
use crate::platform::i18n_v3::{self, V3Strings};
use zero_ui::{AppEvent, KeyCode, UiContext};

impl ZBaseApp {
    pub fn tr_v3(&self) -> &'static V3Strings {
        i18n_v3::v3_strings(self.language)
    }

    pub(crate) fn dispatch_v3_command(&mut self, cmd: AppCommand, ctx: &mut UiContext) {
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
            AppCommand::ToggleReadOnlyLock => self.toggle_read_only_lock(),
            AppCommand::EstimateSafetyImpact => self.estimate_safety_impact(),
            AppCommand::ConfirmSafeRun => self.confirm_safe_run(),
            AppCommand::ToggleSqlVarsBar => self.toggle_sql_vars_bar(),
            AppCommand::FocusSqlVar(idx) => self.focus_sql_var(idx, ctx),
            AppCommand::RunBenchmark(runs) => self.run_benchmark(runs),
            _ => {}
        }
    }

    pub(crate) fn handle_v3_worker_out(&mut self, out: V3WorkerOut) {
        match out {
            V3WorkerOut::ErSchemaLoaded { result } => self.on_er_schema_loaded(*result),
            V3WorkerOut::BenchmarkDone { result, .. } => self.on_benchmark_done(*result),
        }
    }

    pub(crate) fn handle_v3_input_event(&mut self, event: &AppEvent, ctx: &mut UiContext) -> bool {
        if matches!(
            self.overlay,
            ActiveOverlay::ErDiagramModal
                | ActiveOverlay::CodegenModal
                | ActiveOverlay::SafetyConfirmModal
                | ActiveOverlay::BenchmarkModal
        ) {
            if matches!(event, AppEvent::KeyPress(KeyCode::Escape)) {
                self.dispatch(AppCommand::CloseOverlay, ctx);
                return true;
            }
            return false;
        }
        if self.v2.v3.sql_vars.open {
            for idx in 0..self.v2.v3.sql_vars.entries.len() {
                let Some(entry) = self.v2.v3.sql_vars.entries.get_mut(idx) else {
                    break;
                };
                if !entry.input.focused {
                    continue;
                }
                if matches!(event, AppEvent::KeyPress(KeyCode::Enter)) {
                    self.run_query_checked(false);
                    return true;
                }
                if entry.input.handle_event_for_action(
                    AppCommand::FocusSqlVar(idx).to_id(),
                    event,
                    ctx.modifiers,
                ) {
                    return true;
                }
            }
        }
        false
    }
}
