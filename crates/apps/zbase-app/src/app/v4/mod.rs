pub mod ai_ops;
pub mod connect_ext;
pub mod data_diff_ops;
pub mod doc_tree_ops;
pub mod editor_ext;
pub mod grid_ext;
pub mod import_ops;
pub mod state;
pub mod tx_ops;
pub mod virtual_ops;

use super::command::AppCommand;
use super::state::NoticeBanner;
use super::ZBaseApp;
use crate::engine::query_pool::{PoolResponse, TxOpKind};
use state::V4JobMessage;
use zero_ui::{StatusTone, UiContext};

impl ZBaseApp {
    pub(crate) fn dispatch_v4_command(&mut self, cmd: AppCommand, ctx: &mut UiContext) {
        match cmd {
            AppCommand::CycleConnectSslMode => {
                self.connect_form.ssl_mode = self.connect_form.ssl_mode.next();
            }
            AppCommand::ToggleSshSection => {
                self.connect_form.ssh.section_open = !self.connect_form.ssh.section_open;
            }
            AppCommand::ToggleSshEnabled => {
                self.connect_form.ssh.enabled = !self.connect_form.ssh.enabled;
                if self.connect_form.ssh.enabled {
                    self.connect_form.ssh.section_open = true;
                }
            }
            AppCommand::CycleSshAuthKind => {
                self.connect_form.ssh.auth_choice = self.connect_form.ssh.auth_choice.next();
            }
            AppCommand::ToggleSshSaveSecret => {
                self.connect_form.ssh.save_secret = !self.connect_form.ssh.save_secret;
            }
            AppCommand::ToggleSshSecretMask => {
                self.connect_form.ssh.secret.password = !self.connect_form.ssh.secret.password;
            }
            AppCommand::PreviewImportFile => self.preview_import_modal_file(),
            AppCommand::ToggleImportColumn(idx) => self.toggle_import_column(idx),
            AppCommand::SubmitBulkImportDirect => self.submit_bulk_import_direct(),
            AppCommand::CancelBulkImport => self.cancel_bulk_import(),
            AppCommand::ToggleTxMode => self.toggle_active_tx_mode(),
            AppCommand::TxBegin => self.run_active_tx_op(TxOpKind::Begin),
            AppCommand::TxCommit => self.run_active_tx_op(TxOpKind::Commit),
            AppCommand::TxRollback => self.run_active_tx_op(TxOpKind::Rollback),
            AppCommand::RunStatementAtCursor => self.run_statement_at_cursor(),
            AppCommand::EditorUndo => self.editor_undo(),
            AppCommand::EditorRedo => self.editor_redo(),
            AppCommand::JumpToEditorLine(line) => self.jump_to_editor_line(line, ctx),
            AppCommand::BrowseSqlFile => self.browse_sql_file(),
            AppCommand::BrowseImportFile => self.browse_import_file(),
            AppCommand::BrowseGitRepoDir => self.browse_git_repo_dir(),
            AppCommand::BrowseSslCaCert => self.browse_ssl_ca_cert(),
            AppCommand::BrowseSshKey => self.browse_ssh_key(),
            AppCommand::TogglePinColumn(c) => self.toggle_pin_column(Some(c)),
            AppCommand::ToggleHideColumn(c) => self.toggle_hide_column(Some(c)),
            AppCommand::ResetGridColumns => self.reset_grid_columns(),
            AppCommand::ToggleColumnPicker => self.toggle_column_picker(),
            AppCommand::CopyColumnAsSqlIn => self.copy_column_as_sql_in(),
            AppCommand::CopySelectedRowAsJson => self.copy_selected_row_as_json(),
            AppCommand::CopySelectedRowAsCsv => self.copy_selected_row_as_csv(),
            AppCommand::ShowDocTreeTab => self.show_doc_tree_tab(),
            AppCommand::DocTreeToggleNode(idx) => self.toggle_doc_tree_node(idx),
            AppCommand::DocTreeExpandAll(exp) => self.doc_tree_expand_all(exp),
            AppCommand::FocusDocTreeFilter => {
                self.prepare_overlay_focus(ctx);
                if let Some(tab) = self.tabs.get_mut(self.active_tab) {
                    tab.doc_tree.filter.set_focused(true);
                }
                ctx.set_focus(Some(AppCommand::FocusDocTreeFilter.to_id()));
            }
            AppCommand::EditSelectedDocument => self.edit_selected_document(),
            AppCommand::AiCycleProvider => self.cycle_ai_provider(),
            AppCommand::AiToggleConfig => {
                self.v2.v4.ai.config_open = !self.v2.v4.ai.config_open;
            }
            AppCommand::AiFocusPrompt => {
                self.prepare_overlay_focus(ctx);
                self.v2.v4.ai.clear_focus();
                self.v2.v4.ai.prompt.set_focused(true);
                ctx.set_focus(Some(AppCommand::AiFocusPrompt.to_id()));
            }
            AppCommand::AiFocusEndpoint => {
                self.prepare_overlay_focus(ctx);
                self.v2.v4.ai.clear_focus();
                self.v2.v4.ai.endpoint.set_focused(true);
                ctx.set_focus(Some(AppCommand::AiFocusEndpoint.to_id()));
            }
            AppCommand::AiFocusModel => {
                self.prepare_overlay_focus(ctx);
                self.v2.v4.ai.clear_focus();
                self.v2.v4.ai.model.set_focused(true);
                ctx.set_focus(Some(AppCommand::AiFocusModel.to_id()));
            }
            AppCommand::AiFocusApiKey => {
                self.prepare_overlay_focus(ctx);
                self.v2.v4.ai.clear_focus();
                self.v2.v4.ai.api_key.set_focused(true);
                ctx.set_focus(Some(AppCommand::AiFocusApiKey.to_id()));
            }
            AppCommand::AiSaveApiKey => self.save_ai_api_key_to_vault(),
            AppCommand::AiSetTask(task) => {
                self.v2.v4.ai.task = task;
            }
            AppCommand::AiSendPrompt => self.run_ai_assistant_prompt(),
            AppCommand::AiInsertSqlToTab => self.insert_ai_sql_to_active_tab(),
            AppCommand::OpenDataDiffModal => self.open_data_diff_modal(ctx),
            AppCommand::FocusDataDiffTable => {
                self.prepare_overlay_focus(ctx);
                self.v2.v4.data_diff.pk_input.set_focused(false);
                self.v2.v4.data_diff.table_input.set_focused(true);
                ctx.set_focus(Some(AppCommand::FocusDataDiffTable.to_id()));
            }
            AppCommand::FocusDataDiffPk => {
                self.prepare_overlay_focus(ctx);
                self.v2.v4.data_diff.table_input.set_focused(false);
                self.v2.v4.data_diff.pk_input.set_focused(true);
                ctx.set_focus(Some(AppCommand::FocusDataDiffPk.to_id()));
            }
            AppCommand::SelectDataDiffProfile(idx) => {
                self.v2.v4.data_diff.target_profile_idx = idx;
            }
            AppCommand::RunDataDiff => self.run_data_diff(),
            AppCommand::ToggleDataDiffRow(idx) => self.toggle_data_diff_row(idx),
            AppCommand::OpenDataDiffSyncTab => self.open_data_diff_sync_tab(),
            _ => {
                let _ = ctx;
            }
        }
    }

    pub(crate) fn poll_v4_events(&mut self) {
        let mut msgs = Vec::new();
        if let Some(ref rx) = self.v2.v4.job_rx {
            while let Ok(msg) = rx.try_recv() {
                msgs.push(msg);
            }
        }
        for msg in msgs {
            match msg {
                V4JobMessage::ExportProgress { done, total } => {
                    self.notice = Some(NoticeBanner {
                        message: format!(
                            "Exporting: {} / {} rows...",
                            crate::ui::result_grid::bars::format_u64_commas(done),
                            crate::ui::result_grid::bars::format_u64_commas(total)
                        ),
                        tone: StatusTone::Info,
                    });
                }
                V4JobMessage::ExportDone(res) => {
                    self.v2.v4.export_cancel = None;
                    match res {
                        Ok((count, path)) => {
                            self.notice = Some(NoticeBanner {
                                message: format!("Exported {count} row(s) to {path}"),
                                tone: StatusTone::Success,
                            });
                        }
                        Err(err) => {
                            self.notice = Some(NoticeBanner {
                                message: format!("Export failed: {err}"),
                                tone: StatusTone::Danger,
                            });
                        }
                    }
                }
                V4JobMessage::VirtualProfileReady {
                    tab_idx,
                    col_idx,
                    profile,
                } => {
                    if tab_idx == self.active_tab {
                        self.v2.v3.profiler.selected_col = col_idx;
                        self.v2.v3.profiler.profile = profile;
                        self.notice = Some(NoticeBanner {
                            message: "Column profile ready.".into(),
                            tone: StatusTone::Success,
                        });
                    }
                }
                V4JobMessage::BulkImportProgress { rows } => {
                    self.v2.v4.import_state.imported_rows = rows;
                }
                V4JobMessage::BulkImportDone(res) => {
                    self.v2.v4.import_state.running = false;
                    self.v2.v4.import_state.cancel = None;
                    match res {
                        Ok(total) => {
                            self.v2.v4.import_state.imported_rows = total;
                            self.notice = Some(NoticeBanner {
                                message: format!("Bulk import completed: {total} row(s)."),
                                tone: StatusTone::Success,
                            });
                        }
                        Err(err) => {
                            self.v2.v4.import_state.error = Some(err.clone());
                            self.notice = Some(NoticeBanner {
                                message: format!("Bulk import failed: {err}"),
                                tone: StatusTone::Danger,
                            });
                        }
                    }
                }
                V4JobMessage::AiReply(res) => {
                    self.v2.v4.ai.loading = false;
                    match res {
                        Ok(reply) => {
                            self.v2.v4.ai.error = None;
                            self.v2.v4.ai.reply = reply;
                        }
                        Err(err) => {
                            self.v2.v4.ai.error = Some(err.clone());
                            self.notice = Some(NoticeBanner {
                                message: format!("AI Assistant error: {err}"),
                                tone: StatusTone::Danger,
                            });
                        }
                    }
                }
                V4JobMessage::DataDiffReady(res) => self.apply_data_diff_ready(res),
            }
        }

        let pool_msgs = self.engine.poll_query_pool();
        for resp in pool_msgs {
            match resp {
                PoolResponse::QueryDone { tab_id, output, .. } => {
                    if let Some(idx) = self.tab_idx_by_id(tab_id) {
                        self.apply_query_done(idx, output);
                    }
                }
                PoolResponse::StreamProgress {
                    tab_id,
                    source,
                    elapsed_ms,
                    ..
                } => {
                    if let Some(idx) = self.tab_idx_by_id(tab_id) {
                        self.apply_stream_progress(idx, source, elapsed_ms);
                    }
                }
                PoolResponse::StreamFinished {
                    tab_id,
                    source,
                    output,
                    ..
                } => {
                    if let Some(idx) = self.tab_idx_by_id(tab_id) {
                        self.apply_stream_finished(idx, source, output);
                    }
                }
                PoolResponse::QueryFailed { tab_id, error, .. } => {
                    if let Some(idx) = self.tab_idx_by_id(tab_id) {
                        self.apply_query_failed(idx, error);
                    }
                }
                PoolResponse::PlanDone {
                    tab_id,
                    actual,
                    result,
                    ..
                } => {
                    if let Some(idx) = self.tab_idx_by_id(tab_id) {
                        self.on_plan_done(idx, actual, *result);
                    }
                }
                PoolResponse::TxAck {
                    tab_id,
                    op,
                    result,
                    ..
                } => {
                    self.apply_tx_ack(tab_id, op, result);
                }
            }
        }
    }
}
