use super::command::AppCommand;
use super::ZBaseApp;
use zero_ui::{AppEvent, UiContext};

impl ZBaseApp {
    pub(crate) fn dispatch_v2_command(&mut self, cmd: AppCommand, _ctx: &mut UiContext) {
        match cmd {
            AppCommand::DismissContextMenu => self.v2.context_menu = None,
            AppCommand::InspectSelectedCell => self.open_selected_cell_inspector(),
            AppCommand::CopyInspectorText(fmt) => self.copy_inspector_text(fmt),
            AppCommand::FilterGridBySelectedCell => self.filter_grid_by_selected_cell(),
            AppCommand::CopyRowAsSqlInsert => self.copy_row_as_sql_insert(),
            AppCommand::CopyRowAsMarkdown => self.copy_row_as_markdown(),
            AppCommand::CopyAllFilteredRows => self.copy_all_filtered_rows(),
            AppCommand::SortResultDir(asc) => self.sort_context_column_explicit(asc),
            AppCommand::ClearResultSort => self.clear_result_sort(),
            AppCommand::CopyActiveColumnName => self.copy_active_column_name(),
            _ => {}
        }
    }

    pub(crate) fn handle_v2_input_event(&mut self, _event: &AppEvent, _ctx: &mut UiContext) -> bool {
        false
    }
}
