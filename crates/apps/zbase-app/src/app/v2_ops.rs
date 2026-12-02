use super::command::AppCommand;
use super::state::ActiveOverlay;
use super::ZBaseApp;
use zero_ui::{AppEvent, KeyCode, UiContext};

impl ZBaseApp {
    pub(crate) fn dispatch_v2_command(&mut self, cmd: AppCommand, ctx: &mut UiContext) {
        if cmd.is_v3_command() {
            self.dispatch_v3_command(cmd, ctx);
            return;
        }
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
            AppCommand::ToggleCommandPalette => self.toggle_command_palette(ctx),
            AppCommand::FocusPaletteInput => {
                self.prepare_overlay_focus(ctx);
                self.v2.palette.input.set_focused(true);
                ctx.set_focus(Some(AppCommand::FocusPaletteInput.to_id()));
            }
            AppCommand::PalettePrev => self.move_palette_selection(-1),
            AppCommand::PaletteNext => self.move_palette_selection(1),
            AppCommand::PaletteConfirm => self.execute_palette_selection(None, ctx),
            AppCommand::SelectPaletteCommand(idx) => {
                self.execute_palette_selection(Some(idx), ctx);
            }
            AppCommand::ToggleLineComment => self.toggle_active_line_comment(),
            AppCommand::OpenFindReplace(show_rep) => self.open_find_replace(show_rep, ctx),
            AppCommand::CloseFindReplace => self.close_find_replace(ctx),
            AppCommand::FocusFindInput => self.focus_find_input(false, ctx),
            AppCommand::FocusReplaceInput => self.focus_find_input(true, ctx),
            AppCommand::FindNextInTab => self.find_next_in_tab(),
            AppCommand::ReplaceOneInTab => self.replace_one_in_tab(),
            AppCommand::ReplaceAllInTab => self.replace_all_in_tab(),
            AppCommand::OpenRenameTabModal(idx) => self.open_rename_tab_modal(idx, ctx),
            AppCommand::ConfirmRenameTab => self.confirm_rename_tab(ctx),
            AppCommand::DuplicateTab(idx) => self.duplicate_tab(idx),
            AppCommand::CloseOtherTabs(idx) => self.close_other_tabs(idx),
            AppCommand::OpenSqlFileModal(save_mode) => self.open_sql_file_modal(save_mode, ctx),
            AppCommand::SubmitSqlFileModal => self.submit_sql_file_modal(ctx),
            AppCommand::SelectScriptFile(idx) => self.select_script_file(idx),
            AppCommand::ExportActiveXlsx => self.export_active_xlsx(),
            AppCommand::OpenImportDataModal => self.open_import_modal(ctx),
            AppCommand::FocusImportPath => {
                self.prepare_overlay_focus(ctx);
                self.v2.import_modal.path_input.set_focused(true);
                ctx.set_focus(Some(AppCommand::FocusImportPath.to_id()));
            }
            AppCommand::FocusImportTable => {
                self.prepare_overlay_focus(ctx);
                self.v2.import_modal.table_input.set_focused(true);
                ctx.set_focus(Some(AppCommand::FocusImportTable.to_id()));
            }
            AppCommand::SubmitImportData => self.submit_import_data(ctx),
            AppCommand::OpenSchemaDiffModal => self.open_schema_diff_modal(ctx),
            AppCommand::SelectDiffTargetProfile(idx) => self.select_diff_target_profile(idx),
            AppCommand::RunSchemaDiff => self.run_schema_diff(),
            AppCommand::OpenDiffMigrationTab => self.open_diff_migration_tab(ctx),
            AppCommand::FocusSettingsGitDir => {
                self.prepare_overlay_focus(ctx);
                self.v2.settings_git_dir.set_focused(true);
                ctx.set_focus(Some(AppCommand::FocusSettingsGitDir.to_id()));
            }
            AppCommand::ApplySettingsGitDir => self.apply_settings_git_dir(ctx),
            AppCommand::KillRemoteSession(idx) => self.arm_or_confirm_kill_session(idx),
            AppCommand::BindTabToCurrentDb(idx) => self.bind_tab_to_current_db(idx),
            AppCommand::ClearTabDbBinding(idx) => self.clear_tab_db_binding(idx),
            AppCommand::OpenGridEditModal => self.open_grid_edit_modal(ctx),
            AppCommand::FocusGridEditValue => {
                self.prepare_overlay_focus(ctx);
                self.v2.grid_edit.value_input.set_focused(true);
                ctx.set_focus(Some(AppCommand::FocusGridEditValue.to_id()));
            }
            AppCommand::ToggleGridEditNull => {
                self.v2.grid_edit.set_null = !self.v2.grid_edit.set_null;
                self.v2.grid_edit.value_input.set_focused(!self.v2.grid_edit.set_null);
            }
            AppCommand::SubmitGridEditModal => self.submit_grid_edit_modal(ctx),
            AppCommand::StageDeleteSelectedRow => self.stage_delete_selected_row(),
            AppCommand::PreviewStagedDml => self.preview_staged_dml(),
            AppCommand::ClearStagedGridEdits => self.clear_staged_grid_edits(),
            _ => {}
        }
    }

    pub(crate) fn handle_v2_input_event(&mut self, event: &AppEvent, ctx: &mut UiContext) -> bool {
        if self.handle_v3_input_event(event, ctx) {
            return true;
        }
        match self.overlay {
            ActiveOverlay::CommandPalette => {
                match event {
                    AppEvent::KeyPress(KeyCode::Escape) => {
                        self.dispatch(AppCommand::CloseOverlay, ctx);
                        return true;
                    }
                    AppEvent::KeyPress(KeyCode::ArrowDown) => {
                        self.move_palette_selection(1);
                        return true;
                    }
                    AppEvent::KeyPress(KeyCode::ArrowUp) => {
                        self.move_palette_selection(-1);
                        return true;
                    }
                    AppEvent::KeyPress(KeyCode::Enter) => {
                        self.execute_palette_selection(None, ctx);
                        return true;
                    }
                    _ => {}
                }
                if self.v2.palette.input.focused
                    && self.v2.palette.input.handle_event_for_action(
                        AppCommand::FocusPaletteInput.to_id(),
                        event,
                        ctx.modifiers,
                    )
                {
                    self.refresh_command_palette_filter();
                    return true;
                }
            }
            ActiveOverlay::RenameTab => {
                if let AppEvent::KeyPress(KeyCode::Enter) = event {
                    self.confirm_rename_tab(ctx);
                    return true;
                }
                if self.v2.rename_tab.input.focused
                    && self.v2.rename_tab.input.handle_event_for_action(
                        AppCommand::OpenRenameTabModal(self.v2.rename_tab.tab_idx).to_id(),
                        event,
                        ctx.modifiers,
                    )
                {
                    return true;
                }
            }
            ActiveOverlay::SqlFileModal => {
                if let AppEvent::KeyPress(KeyCode::Enter) = event {
                    self.submit_sql_file_modal(ctx);
                    return true;
                }
                if self.v2.sql_file.path_input.focused
                    && self.v2.sql_file.path_input.handle_event_for_action(
                        AppCommand::OpenSqlFileModal(self.v2.sql_file.save_mode).to_id(),
                        event,
                        ctx.modifiers,
                    )
                {
                    return true;
                }
            }
            ActiveOverlay::SettingsModal if self.v2.settings_git_dir.focused => {
                if let AppEvent::KeyPress(KeyCode::Enter) = event {
                    self.apply_settings_git_dir(ctx);
                    return true;
                }
                if self.v2.settings_git_dir.handle_event_for_action(
                    AppCommand::FocusSettingsGitDir.to_id(),
                    event,
                    ctx.modifiers,
                ) {
                    return true;
                }
            }
            ActiveOverlay::ImportDataModal => {
                if let AppEvent::KeyPress(KeyCode::Enter) = event {
                    self.submit_import_data(ctx);
                    return true;
                }
                if self.v2.import_modal.path_input.focused
                    && self.v2.import_modal.path_input.handle_event_for_action(
                        AppCommand::FocusImportPath.to_id(),
                        event,
                        ctx.modifiers,
                    )
                {
                    return true;
                }
                if self.v2.import_modal.table_input.focused
                    && self.v2.import_modal.table_input.handle_event_for_action(
                        AppCommand::FocusImportTable.to_id(),
                        event,
                        ctx.modifiers,
                    )
                {
                    return true;
                }
            }
            ActiveOverlay::GridEditModal => {
                if let AppEvent::KeyPress(KeyCode::Enter) = event {
                    self.submit_grid_edit_modal(ctx);
                    return true;
                }
                if self.v2.grid_edit.value_input.focused
                    && self.v2.grid_edit.value_input.handle_event_for_action(
                        AppCommand::FocusGridEditValue.to_id(),
                        event,
                        ctx.modifiers,
                    )
                {
                    return true;
                }
            }
            _ => {}
        }

        if self.v2.find_replace.open
            && (self.v2.find_replace.find_input.focused || self.v2.find_replace.replace_input.focused)
        {
            match event {
                AppEvent::KeyPress(KeyCode::Escape) => {
                    self.close_find_replace(ctx);
                    return true;
                }
                AppEvent::KeyPress(KeyCode::Enter) => {
                    self.find_next_in_tab();
                    return true;
                }
                _ => {}
            }
            if self.v2.find_replace.find_input.focused
                && self.v2.find_replace.find_input.handle_event_for_action(
                    AppCommand::FocusFindInput.to_id(),
                    event,
                    ctx.modifiers,
                )
            {
                self.refresh_find_count();
                return true;
            }
            if self.v2.find_replace.replace_input.focused
                && self.v2.find_replace.replace_input.handle_event_for_action(
                    AppCommand::FocusReplaceInput.to_id(),
                    event,
                    ctx.modifiers,
                )
            {
                return true;
            }
        }
        false
    }
}
