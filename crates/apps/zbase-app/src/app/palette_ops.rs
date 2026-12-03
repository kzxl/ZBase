use super::command::{AppCommand, DrawerKind};
use super::state::{ActiveOverlay, NoticeBanner, QueryTabState};
use super::ZBaseApp;
use crate::platform::i18n_ext::ExtStrings;
use std::fs;
use std::path::PathBuf;
use zero_ui::{StatusTone, UiContext};

pub(crate) struct PaletteCommandDef {
    pub cmd: AppCommand,
    pub category: &'static str,
    pub shortcut: &'static str,
    pub label: fn(&ExtStrings) -> &'static str,
}

pub(crate) fn palette_catalog() -> &'static [PaletteCommandDef] {
    static ITEMS: [PaletteCommandDef; 35] = [
        PaletteCommandDef { cmd: AppCommand::RunQuery, category: "Query", shortcut: "F5", label: |s| s.ctx_run_selection },
        PaletteCommandDef { cmd: AppCommand::RunEstimatedPlan, category: "Plan", shortcut: "Ctrl+L", label: |s| s.ctx_est_plan },
        PaletteCommandDef { cmd: AppCommand::RunActualPlan, category: "Plan", shortcut: "Ctrl+M", label: |s| s.ctx_act_plan },
        PaletteCommandDef { cmd: AppCommand::CancelRunningQuery, category: "Query", shortcut: "", label: |_| "Stop / Cancel Running Query" },
        PaletteCommandDef { cmd: AppCommand::FormatActiveSql, category: "Editor", shortcut: "Alt+Shift+F", label: |s| s.ctx_format_sql },
        PaletteCommandDef { cmd: AppCommand::ToggleLineComment, category: "Editor", shortcut: "Ctrl+/", label: |s| s.ctx_toggle_comment },
        PaletteCommandDef { cmd: AppCommand::TriggerAutocomplete, category: "Editor", shortcut: "Ctrl+Space", label: |s| s.ctx_autocomplete },
        PaletteCommandDef { cmd: AppCommand::OpenFindReplace(false), category: "Editor", shortcut: "Ctrl+F", label: |s| s.find_placeholder },
        PaletteCommandDef { cmd: AppCommand::OpenFindReplace(true), category: "Editor", shortcut: "Ctrl+Shift+H", label: |s| s.replace_placeholder },
        PaletteCommandDef { cmd: AppCommand::NewTab, category: "Tabs", shortcut: "Ctrl+T", label: |_| "New Query Tab" },
        PaletteCommandDef { cmd: AppCommand::OpenSqlFileModal(false), category: "File", shortcut: "Ctrl+O", label: |s| s.open_file },
        PaletteCommandDef { cmd: AppCommand::OpenSqlFileModal(true), category: "File", shortcut: "", label: |s| s.save_file },
        PaletteCommandDef { cmd: AppCommand::SaveWorkspaceNow, category: "Workspace", shortcut: "Ctrl+S", label: |_| "Save Workspace Tabs" },
        PaletteCommandDef { cmd: AppCommand::ToggleSnippetsModal, category: "Library", shortcut: "Ctrl+Shift+S", label: |_| "SQL Snippets Library" },
        PaletteCommandDef { cmd: AppCommand::SaveCurrentTabAsSnippet, category: "Library", shortcut: "", label: |s| s.ctx_save_snippet },
        PaletteCommandDef { cmd: AppCommand::ExportActiveCsv, category: "Export", shortcut: "", label: |_| "Export Results CSV" },
        PaletteCommandDef { cmd: AppCommand::ExportActiveJson, category: "Export", shortcut: "", label: |_| "Export Results JSON" },
        PaletteCommandDef { cmd: AppCommand::ExportActiveMarkdown, category: "Export", shortcut: "", label: |_| "Export Results Markdown" },
        PaletteCommandDef { cmd: AppCommand::ExportActiveSqlInsert, category: "Export", shortcut: "", label: |_| "Export Results SQL INSERT" },
        PaletteCommandDef { cmd: AppCommand::ExportActiveXlsx, category: "Export", shortcut: "", label: |s| s.export_xlsx },
        PaletteCommandDef { cmd: AppCommand::OpenImportDataModal, category: "Data", shortcut: "", label: |s| s.import_data },
        PaletteCommandDef { cmd: AppCommand::OpenSchemaDiffModal, category: "Schema", shortcut: "", label: |s| s.schema_diff },
        PaletteCommandDef { cmd: AppCommand::OpenErDiagramModal, category: "Schema", shortcut: "", label: |_| "Open ER Diagram (Relationships)" },
        PaletteCommandDef { cmd: AppCommand::OpenColumnProfiler, category: "Analysis", shortcut: "", label: |_| "Profile Selected Column" },
        PaletteCommandDef { cmd: AppCommand::PinResultBaseline, category: "Analysis", shortcut: "", label: |_| "Pin Result Baseline for Diff" },
        PaletteCommandDef { cmd: AppCommand::CompareWithBaseline, category: "Analysis", shortcut: "", label: |_| "Compare Current Result vs Baseline" },
        PaletteCommandDef { cmd: AppCommand::ToggleReadOnlyLock, category: "Safety", shortcut: "", label: |_| "Toggle Read-Only Lock" },
        PaletteCommandDef { cmd: AppCommand::ToggleSqlVarsBar, category: "Query", shortcut: "", label: |_| "Toggle SQL Variables Bar" },
        PaletteCommandDef { cmd: AppCommand::RunBenchmark(5), category: "Benchmark", shortcut: "", label: |_| "Benchmark Active Query (5x)" },
        PaletteCommandDef { cmd: AppCommand::OpenCodegenModal(false), category: "Codegen", shortcut: "", label: |_| "Generate Data Model from Table" },
        PaletteCommandDef { cmd: AppCommand::OpenCodegenModal(true), category: "Codegen", shortcut: "", label: |_| "Generate Data Model from Result" },
        PaletteCommandDef { cmd: AppCommand::ToggleRightDrawer(DrawerKind::DbaMonitor), category: "DBA", shortcut: "", label: |_| "Toggle DBA Monitor Drawer" },
        PaletteCommandDef { cmd: AppCommand::ToggleRightDrawer(DrawerKind::GitDiff), category: "Git", shortcut: "", label: |_| "Toggle Git Drift Drawer" },
        PaletteCommandDef { cmd: AppCommand::ToggleTheme, category: "View", shortcut: "", label: |_| "Toggle Dark / Light Theme" },
        PaletteCommandDef { cmd: AppCommand::ToggleLanguage, category: "View", shortcut: "", label: |_| "Cycle UI Language" },
    ];
    &ITEMS
}

impl ZBaseApp {
    pub(crate) fn toggle_command_palette(&mut self, ctx: &mut UiContext) {
        if matches!(self.overlay, ActiveOverlay::CommandPalette) {
            self.overlay = ActiveOverlay::None;
            self.v2.palette.input.set_focused(false);
            ctx.set_focus(None);
            return;
        }
        self.prepare_overlay_focus(ctx);
        self.v2.palette.input.clear();
        self.v2.palette.input.set_focused(true);
        self.v2.palette.selected = 0;
        self.refresh_command_palette_filter();
        self.overlay = ActiveOverlay::CommandPalette;
        ctx.set_focus(Some(AppCommand::FocusPaletteInput.to_id()));
    }

    pub(crate) fn refresh_command_palette_filter(&mut self) {
        let needle = self.v2.palette.input.value.trim().to_ascii_lowercase();
        let s = self.tr_ext();
        let matches: Vec<usize> = palette_catalog()
            .iter()
            .enumerate()
            .filter(|(_, def)| {
                if needle.is_empty() {
                    return true;
                }
                let lbl = (def.label)(s).to_ascii_lowercase();
                lbl.contains(&needle)
                    || def.category.to_ascii_lowercase().contains(&needle)
                    || def.shortcut.to_ascii_lowercase().contains(&needle)
            })
            .map(|(i, _)| i)
            .collect();
        self.v2.palette.filtered_indices = matches;
        self.v2.palette.selected = 0;
    }

    pub(crate) fn move_palette_selection(&mut self, delta: isize) {
        let len = self.v2.palette.filtered_indices.len();
        if len == 0 {
            self.v2.palette.selected = 0;
            return;
        }
        let next = (self.v2.palette.selected as isize + delta).rem_euclid(len as isize);
        self.v2.palette.selected = next as usize;
    }

    pub(crate) fn execute_palette_selection(&mut self, idx_override: Option<usize>, ctx: &mut UiContext) {
        let list_idx = idx_override.unwrap_or(self.v2.palette.selected);
        let Some(&cat_idx) = self.v2.palette.filtered_indices.get(list_idx) else {
            return;
        };
        let Some(def) = palette_catalog().get(cat_idx) else {
            return;
        };
        self.overlay = ActiveOverlay::None;
        self.v2.palette.input.set_focused(false);
        ctx.set_focus(None);
        self.dispatch(def.cmd, ctx);
    }

    pub(crate) fn open_rename_tab_modal(&mut self, idx: usize, ctx: &mut UiContext) {
        let Some(tab) = self.tabs.get(idx) else {
            return;
        };
        let current = tab.title.clone();
        self.prepare_overlay_focus(ctx);
        self.v2.rename_tab.tab_idx = idx;
        self.v2.rename_tab.input.value = current;
        self.v2.rename_tab.input.cursor = self.v2.rename_tab.input.value.len();
        self.v2.rename_tab.input.set_focused(true);
        self.overlay = ActiveOverlay::RenameTab;
        ctx.set_focus(None);
    }

    pub(crate) fn confirm_rename_tab(&mut self, ctx: &mut UiContext) {
        let new_name = self.v2.rename_tab.input.value.trim().to_string();
        if new_name.is_empty() {
            return;
        }
        if let Some(tab) = self.tabs.get_mut(self.v2.rename_tab.tab_idx) {
            tab.title = new_name;
        }
        self.overlay = ActiveOverlay::None;
        self.v2.rename_tab.input.set_focused(false);
        ctx.set_focus(None);
        self.save_workspace_draft();
    }

    pub(crate) fn duplicate_tab(&mut self, idx: usize) {
        let Some(src) = self.tabs.get(idx) else {
            return;
        };
        let title = format!("{} (Copy)", src.title);
        let sql = src.editor.value.clone();
        let bound_prof = src.bound_profile_id.clone();
        let bound_db = src.bound_database.clone();
        let mut new_tab = QueryTabState::new(title, sql);
        new_tab.bound_profile_id = bound_prof;
        new_tab.bound_database = bound_db;
        self.tabs.push(new_tab);
        self.active_tab = self.tabs.len().saturating_sub(1);
        self.save_workspace_draft();
    }

    pub(crate) fn close_other_tabs(&mut self, keep_idx: usize) {
        let Some(kept) = self.tabs.get(keep_idx) else {
            return;
        };
        let mut cloned = QueryTabState::new(kept.title.clone(), kept.editor.value.clone());
        cloned.tab_id = kept.tab_id;
        cloned.tx_state = kept.tx_state;
        cloned.exec_state = kept.exec_state.clone();
        cloned.bound_profile_id = kept.bound_profile_id.clone();
        cloned.bound_database = kept.bound_database.clone();
        cloned.staged_edits = kept.staged_edits.clone();
        cloned.staged_deletes = kept.staged_deletes.clone();
        let old_tabs = std::mem::replace(&mut self.tabs, vec![cloned]);
        self.active_tab = 0;
        for (idx, old_tab) in old_tabs.into_iter().enumerate() {
            if idx != keep_idx {
                self.cleanup_closed_tab_session(&old_tab);
            }
        }
        self.save_workspace_draft();
    }

    pub(crate) fn open_sql_file_modal(&mut self, save_mode: bool, ctx: &mut UiContext) {
        let default_name = self
            .tabs
            .get(self.active_tab)
            .map(|t| {
                let stem: String = t
                    .title
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
                    .collect();
                format!("{}.sql", stem.trim_end_matches("_sql"))
            })
            .unwrap_or_else(|| "query.sql".into());
        let suggested = self.scripts_dir.join(default_name).display().to_string();
        let recent = scan_sql_scripts(&self.scripts_dir);
        self.prepare_overlay_focus(ctx);
        self.v2.sql_file.save_mode = save_mode;
        self.v2.sql_file.recent_files = recent;
        self.v2.sql_file.path_input.value = suggested;
        self.v2.sql_file.path_input.cursor = self.v2.sql_file.path_input.value.len();
        self.v2.sql_file.path_input.set_focused(true);
        self.overlay = ActiveOverlay::SqlFileModal;
        ctx.set_focus(None);
    }

    pub(crate) fn select_script_file(&mut self, idx: usize) {
        if let Some(p) = self.v2.sql_file.recent_files.get(idx).cloned() {
            self.v2.sql_file.path_input.value = p;
            self.v2.sql_file.path_input.cursor = self.v2.sql_file.path_input.value.len();
        }
    }

    pub(crate) fn submit_sql_file_modal(&mut self, ctx: &mut UiContext) {
        let raw = self.v2.sql_file.path_input.value.trim().to_string();
        if raw.is_empty() {
            return;
        }
        let path = PathBuf::from(&raw);
        if self.v2.sql_file.save_mode {
            let content = self
                .tabs
                .get(self.active_tab)
                .map(|t| t.editor.value.clone())
                .unwrap_or_default();
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            match fs::write(&path, content) {
                Ok(()) => {
                    self.notice = Some(NoticeBanner {
                        message: format!("Saved SQL script to {}", path.display()),
                        tone: StatusTone::Success,
                    });
                    self.overlay = ActiveOverlay::None;
                    ctx.set_focus(None);
                }
                Err(err) => {
                    self.notice = Some(NoticeBanner {
                        message: format!("Failed to save SQL: {err}"),
                        tone: StatusTone::Danger,
                    });
                }
            }
        } else {
            match fs::read_to_string(&path) {
                Ok(sql) => {
                    let title = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("script.sql")
                        .to_string();
                    self.open_or_replace_tab(title, sql);
                    self.overlay = ActiveOverlay::None;
                    ctx.set_focus(None);
                    self.notice = Some(NoticeBanner {
                        message: format!("Opened {}", path.display()),
                        tone: StatusTone::Info,
                    });
                }
                Err(err) => {
                    self.notice = Some(NoticeBanner {
                        message: format!("Failed to open SQL: {err}"),
                        tone: StatusTone::Danger,
                    });
                }
            }
        }
    }

    pub(crate) fn prepare_overlay_focus(&mut self, ctx: &mut UiContext) {
        self.quick_search.input.set_focused(false);
        self.history.input.set_focused(false);
        self.snippets_modal.input.set_focused(false);
        self.explorer_filter.set_focused(false);
        self.connect_form.clear_all_focus();
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.editor.set_focused(false);
            tab.grid_filter.set_focused(false);
        }
        self.v2.palette.input.set_focused(false);
        self.v2.find_replace.find_input.set_focused(false);
        self.v2.find_replace.replace_input.set_focused(false);
        self.v2.rename_tab.input.set_focused(false);
        self.v2.sql_file.path_input.set_focused(false);
        self.v2.import_modal.path_input.set_focused(false);
        self.v2.import_modal.table_input.set_focused(false);
        self.v2.grid_edit.value_input.set_focused(false);
        self.v2.settings_git_dir.set_focused(false);
        self.db_picker_open = false;
        ctx.set_focus(None);
    }
}

fn scan_sql_scripts(dir: &PathBuf) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut paths: Vec<String> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("sql")))
        .map(|p| p.display().to_string())
        .collect();
    paths.sort();
    paths.truncate(8);
    paths
}
