use super::tags_v3::*;
use super::AppCommand;
use zbase_core::{ErLayoutMode, ModelLang};
use zero_ui::ActionId;

pub(super) const fn to_id_v3(cmd: AppCommand) -> Option<ActionId> {
    match cmd {
        AppCommand::OpenColumnProfiler => Some(TAG_OPEN_COLUMN_PROFILER),
        AppCommand::ShowProfilerTab => Some(TAG_SHOW_PROFILER_TAB),
        AppCommand::PinResultBaseline => Some(TAG_PIN_RESULT_BASELINE),
        AppCommand::CompareWithBaseline => Some(TAG_COMPARE_WITH_BASELINE),
        AppCommand::ClearResultBaseline => Some(TAG_CLEAR_RESULT_BASELINE),
        AppCommand::ShowResultDiffTab => Some(TAG_SHOW_RESULT_DIFF_TAB),
        AppCommand::OpenErDiagramModal => Some(TAG_OPEN_ER_DIAGRAM),
        AppCommand::CopyErMermaid => Some(TAG_COPY_ER_MERMAID),
        AppCommand::ErCanvasInteract => Some(TAG_ER_CANVAS_INTERACT),
        AppCommand::FocusErSearch => Some(TAG_FOCUS_ER_SEARCH),
        AppCommand::ToggleErHideSystem => Some(TAG_TOGGLE_ER_HIDE_SYSTEM),
        AppCommand::ToggleErOnlyRelated => Some(TAG_TOGGLE_ER_ONLY_RELATED),
        AppCommand::ToggleErSnapGrid => Some(TAG_TOGGLE_ER_SNAP_GRID),
        AppCommand::ToggleErExpandAll => Some(TAG_TOGGLE_ER_EXPAND_ALL),
        AppCommand::ToggleErFullscreen => Some(TAG_TOGGLE_ER_FULLSCREEN),
        AppCommand::ErZoomIn => Some(TAG_ER_ZOOM_IN),
        AppCommand::ErZoomOut => Some(TAG_ER_ZOOM_OUT),
        AppCommand::ErZoomReset => Some(TAG_ER_ZOOM_RESET),
        AppCommand::ErFitView => Some(TAG_ER_FIT_VIEW),
        AppCommand::ErResetLayout => Some(TAG_ER_RESET_LAYOUT),
        AppCommand::ExportErSvg => Some(TAG_EXPORT_ER_SVG),
        AppCommand::ExportErPng => Some(TAG_EXPORT_ER_PNG),
        AppCommand::ExportErPdf => Some(TAG_EXPORT_ER_PDF),
        AppCommand::SetErLayoutMode(mode) => {
            Some(BASE_SET_ER_LAYOUT_MODE + mode.to_index() as u64)
        }
        AppCommand::JumpToFkRow => Some(TAG_JUMP_TO_FK_ROW),
        AppCommand::ToggleReadOnlyLock => Some(TAG_TOGGLE_READ_ONLY_LOCK),
        AppCommand::EstimateSafetyImpact => Some(TAG_ESTIMATE_SAFETY_IMPACT),
        AppCommand::ConfirmSafeRun => Some(TAG_CONFIRM_SAFE_RUN),
        AppCommand::ToggleSqlVarsBar => Some(TAG_TOGGLE_SQL_VARS_BAR),
        AppCommand::OpenCodegenModal(false) => Some(TAG_OPEN_CODEGEN_TABLE),
        AppCommand::OpenCodegenModal(true) => Some(TAG_OPEN_CODEGEN_RESULT),
        AppCommand::CopyGeneratedModel => Some(TAG_COPY_GENERATED_MODEL),
        AppCommand::ToggleGoToRow => Some(TAG_TOGGLE_GO_TO_ROW),
        AppCommand::FocusGoToRowInput => Some(TAG_FOCUS_GO_TO_ROW_INPUT),
        AppCommand::BrowseTableVirtual => Some(TAG_BROWSE_TABLE_VIRTUAL),
        AppCommand::StopStreamingQuery => Some(TAG_STOP_STREAMING_QUERY),
        AppCommand::ToggleToolsMenu => Some(TAG_TOGGLE_TOOLS_MENU),
        AppCommand::SelectProfileColumn(i) => {
            Some(BASE_SELECT_PROFILE_COL + (i as u64) % V3_RANGE_LEN)
        }
        AppCommand::FocusSqlVar(i) => Some(BASE_FOCUS_SQL_VAR + (i as u64) % V3_RANGE_LEN),
        AppCommand::RunBenchmark(n) => Some(BASE_RUN_BENCHMARK + (n as u64) % V3_RANGE_LEN),
        AppCommand::SelectCodegenLang(lang) => {
            Some(BASE_SELECT_CODEGEN_LANG + lang.to_index() as u64)
        }
        _ => None,
    }
}

pub(super) const fn from_id_v3(id: ActionId) -> Option<AppCommand> {
    match id {
        TAG_OPEN_COLUMN_PROFILER => Some(AppCommand::OpenColumnProfiler),
        TAG_SHOW_PROFILER_TAB => Some(AppCommand::ShowProfilerTab),
        TAG_PIN_RESULT_BASELINE => Some(AppCommand::PinResultBaseline),
        TAG_COMPARE_WITH_BASELINE => Some(AppCommand::CompareWithBaseline),
        TAG_CLEAR_RESULT_BASELINE => Some(AppCommand::ClearResultBaseline),
        TAG_SHOW_RESULT_DIFF_TAB => Some(AppCommand::ShowResultDiffTab),
        TAG_OPEN_ER_DIAGRAM => Some(AppCommand::OpenErDiagramModal),
        TAG_COPY_ER_MERMAID => Some(AppCommand::CopyErMermaid),
        TAG_ER_CANVAS_INTERACT => Some(AppCommand::ErCanvasInteract),
        TAG_FOCUS_ER_SEARCH => Some(AppCommand::FocusErSearch),
        TAG_TOGGLE_ER_HIDE_SYSTEM => Some(AppCommand::ToggleErHideSystem),
        TAG_TOGGLE_ER_ONLY_RELATED => Some(AppCommand::ToggleErOnlyRelated),
        TAG_TOGGLE_ER_SNAP_GRID => Some(AppCommand::ToggleErSnapGrid),
        TAG_TOGGLE_ER_EXPAND_ALL => Some(AppCommand::ToggleErExpandAll),
        TAG_TOGGLE_ER_FULLSCREEN => Some(AppCommand::ToggleErFullscreen),
        TAG_ER_ZOOM_IN => Some(AppCommand::ErZoomIn),
        TAG_ER_ZOOM_OUT => Some(AppCommand::ErZoomOut),
        TAG_ER_ZOOM_RESET => Some(AppCommand::ErZoomReset),
        TAG_ER_FIT_VIEW => Some(AppCommand::ErFitView),
        TAG_ER_RESET_LAYOUT => Some(AppCommand::ErResetLayout),
        TAG_EXPORT_ER_SVG => Some(AppCommand::ExportErSvg),
        TAG_EXPORT_ER_PNG => Some(AppCommand::ExportErPng),
        TAG_EXPORT_ER_PDF => Some(AppCommand::ExportErPdf),
        TAG_JUMP_TO_FK_ROW => Some(AppCommand::JumpToFkRow),
        TAG_TOGGLE_READ_ONLY_LOCK => Some(AppCommand::ToggleReadOnlyLock),
        TAG_ESTIMATE_SAFETY_IMPACT => Some(AppCommand::EstimateSafetyImpact),
        TAG_CONFIRM_SAFE_RUN => Some(AppCommand::ConfirmSafeRun),
        TAG_TOGGLE_SQL_VARS_BAR => Some(AppCommand::ToggleSqlVarsBar),
        TAG_OPEN_CODEGEN_TABLE => Some(AppCommand::OpenCodegenModal(false)),
        TAG_OPEN_CODEGEN_RESULT => Some(AppCommand::OpenCodegenModal(true)),
        TAG_COPY_GENERATED_MODEL => Some(AppCommand::CopyGeneratedModel),
        TAG_TOGGLE_GO_TO_ROW => Some(AppCommand::ToggleGoToRow),
        TAG_FOCUS_GO_TO_ROW_INPUT => Some(AppCommand::FocusGoToRowInput),
        TAG_BROWSE_TABLE_VIRTUAL => Some(AppCommand::BrowseTableVirtual),
        TAG_STOP_STREAMING_QUERY => Some(AppCommand::StopStreamingQuery),
        TAG_TOGGLE_TOOLS_MENU => Some(AppCommand::ToggleToolsMenu),
        x if x >= BASE_SELECT_PROFILE_COL && x < BASE_SELECT_PROFILE_COL + V3_RANGE_LEN => {
            Some(AppCommand::SelectProfileColumn((x - BASE_SELECT_PROFILE_COL) as usize))
        }
        x if x >= BASE_FOCUS_SQL_VAR && x < BASE_FOCUS_SQL_VAR + V3_RANGE_LEN => {
            Some(AppCommand::FocusSqlVar((x - BASE_FOCUS_SQL_VAR) as usize))
        }
        x if x >= BASE_RUN_BENCHMARK && x < BASE_RUN_BENCHMARK + V3_RANGE_LEN => {
            Some(AppCommand::RunBenchmark((x - BASE_RUN_BENCHMARK) as usize))
        }
        x if x >= BASE_SELECT_CODEGEN_LANG && x < BASE_SELECT_CODEGEN_LANG + 4 => {
            let lang = match (x - BASE_SELECT_CODEGEN_LANG) as usize {
                0 => ModelLang::CSharp,
                1 => ModelLang::Rust,
                2 => ModelLang::TypeScript,
                _ => ModelLang::JsonSchema,
            };
            Some(AppCommand::SelectCodegenLang(lang))
        }
        x if x >= BASE_SET_ER_LAYOUT_MODE && x < BASE_SET_ER_LAYOUT_MODE + 3 => {
            Some(AppCommand::SetErLayoutMode(ErLayoutMode::from_index(
                (x - BASE_SET_ER_LAYOUT_MODE) as usize,
            )))
        }
        _ => None,
    }
}
