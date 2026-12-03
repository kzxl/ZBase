pub mod erd_codegen;
pub mod erd_export_png;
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
            AppCommand::ErCanvasInteract => {}
            AppCommand::FocusErSearch => {
                self.v2.v3.er_diagram.search_input.set_focused(true);
                ctx.set_focus(Some(AppCommand::FocusErSearch.to_id()));
            }
            AppCommand::ToggleErHideSystem => {
                self.v2.v3.er_diagram.hide_system_tables = !self.v2.v3.er_diagram.hide_system_tables;
                self.rebuild_er_model();
                self.fit_er_view(ctx);
            }
            AppCommand::ToggleErOnlyRelated => {
                self.v2.v3.er_diagram.only_related = !self.v2.v3.er_diagram.only_related;
                self.rebuild_er_model();
                self.fit_er_view(ctx);
            }
            AppCommand::ToggleErSnapGrid => {
                self.v2.v3.er_diagram.snap_to_grid = !self.v2.v3.er_diagram.snap_to_grid;
            }
            AppCommand::ToggleErExpandAll => {
                self.v2.v3.er_diagram.expand_all_columns = !self.v2.v3.er_diagram.expand_all_columns;
                self.rebuild_er_model();
            }
            AppCommand::ToggleErFullscreen => {
                self.v2.v3.er_diagram.fullscreen = !self.v2.v3.er_diagram.fullscreen;
                self.v2.v3.er_diagram.viewport_rect = zero_ui::Rect::default();
                self.fit_er_view(ctx);
            }
            AppCommand::ErZoomIn => {
                let (vw, vh) = self.er_viewport_size(ctx);
                let rect = if self.v2.v3.er_diagram.viewport_rect.w > 40.0 {
                    self.v2.v3.er_diagram.viewport_rect
                } else {
                    zero_ui::Rect::new(24.0, 120.0, vw, vh)
                };
                self.zoom_er_at(1.18, (rect.x + rect.w * 0.5, rect.y + rect.h * 0.5), rect);
            }
            AppCommand::ErZoomOut => {
                let (vw, vh) = self.er_viewport_size(ctx);
                let rect = if self.v2.v3.er_diagram.viewport_rect.w > 40.0 {
                    self.v2.v3.er_diagram.viewport_rect
                } else {
                    zero_ui::Rect::new(24.0, 120.0, vw, vh)
                };
                self.zoom_er_at(
                    1.0 / 1.18,
                    (rect.x + rect.w * 0.5, rect.y + rect.h * 0.5),
                    rect,
                );
            }
            AppCommand::ErZoomReset => {
                let (vw, vh) = self.er_viewport_size(ctx);
                let rect = if self.v2.v3.er_diagram.viewport_rect.w > 40.0 {
                    self.v2.v3.er_diagram.viewport_rect
                } else {
                    zero_ui::Rect::new(24.0, 120.0, vw, vh)
                };
                let factor = 1.0 / self.v2.v3.er_diagram.zoom.max(0.05);
                self.zoom_er_at(factor, (rect.x + rect.w * 0.5, rect.y + rect.h * 0.5), rect);
            }
            AppCommand::ErFitView => self.fit_er_view(ctx),
            AppCommand::ErResetLayout => self.reset_er_layout(ctx),
            AppCommand::SetErLayoutMode(mode) => self.set_er_layout_mode(mode, ctx),
            AppCommand::ExportErSvg => self.export_er_svg(ctx),
            AppCommand::ExportErPng => self.export_er_png(ctx),
            AppCommand::ExportErPdf => self.export_er_pdf(ctx),
            AppCommand::JumpToFkRow => self.jump_to_fk_row(),
            AppCommand::OpenCodegenModal(from_res) => self.open_codegen_modal(from_res),
            AppCommand::SelectCodegenLang(lang) => self.select_codegen_lang(lang),
            AppCommand::CopyGeneratedModel => self.copy_generated_model(),
            AppCommand::ToggleReadOnlyLock => self.toggle_read_only_lock(),
            AppCommand::ToggleToolsMenu => {
                self.db_picker_open = false;
                self.tools_menu_open = !self.tools_menu_open;
            }
            AppCommand::EstimateSafetyImpact => self.estimate_safety_impact(),
            AppCommand::ConfirmSafeRun => self.confirm_safe_run(),
            AppCommand::ToggleSqlVarsBar => self.toggle_sql_vars_bar(),
            AppCommand::FocusSqlVar(idx) => self.focus_sql_var(idx, ctx),
            AppCommand::RunBenchmark(runs) => self.run_benchmark(runs),
            AppCommand::ToggleGoToRow => {
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    tab.go_to_row_open = !tab.go_to_row_open;
                    if tab.go_to_row_open {
                        tab.go_to_row_input.clear();
                        tab.go_to_row_input.set_focused(true);
                        ctx.set_focus(Some(AppCommand::FocusGoToRowInput.to_id()));
                    } else {
                        tab.go_to_row_input.set_focused(false);
                        ctx.set_focus(None);
                    }
                }
            }
            AppCommand::FocusGoToRowInput => {
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    tab.go_to_row_open = true;
                    tab.go_to_row_input.set_focused(true);
                    ctx.set_focus(Some(AppCommand::FocusGoToRowInput.to_id()));
                }
            }
            AppCommand::BrowseTableVirtual => self.browse_selected_table_virtual(),
            AppCommand::StopStreamingQuery => self.stop_streaming_query(),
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
        if matches!(self.overlay, ActiveOverlay::ErDiagramModal) {
            return self.handle_er_modal_event(event, ctx);
        }
        if matches!(
            self.overlay,
            ActiveOverlay::CodegenModal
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
