use super::command::AppCommand;
use super::drawer_state::sanitize_db_alias;
use super::state::{NoticeBanner, QueryExecState, RightDrawer};
use super::ZBaseApp;
use std::fs;
use zbase_core::{
    export_markdown_file, export_sql_insert_file, DbError, DbKind, DbaMonitorSnapshot, ResultSet,
};
use zbase_dialect::{format_sql, FormatOptions, SqlDialectKind};
use zbase_git::{build_deploy_from_git, write_table_ddl_snapshots};
use zero_ui::{StatusTone, UiContext};

impl ZBaseApp {
    pub(crate) fn dispatch_advanced_command(&mut self, cmd: AppCommand, ctx: &mut UiContext) {
        match cmd {
            AppCommand::FormatActiveSql => self.format_active_sql(),
            AppCommand::ExportActiveMarkdown => self.export_active_markdown(),
            AppCommand::ExportActiveSqlInsert => self.export_active_sql_insert(),
            AppCommand::GenerateCreateTableDdl => self.generate_schema_ddl(),
            AppCommand::GenerateInsertTemplate => self.generate_schema_insert(),
            AppCommand::GenerateUpdateTemplate => self.generate_schema_update(),
            AppCommand::GenerateDeleteTemplate => self.generate_schema_delete(),
            AppCommand::CancelRunningQuery => self.cancel_running_query(),
            AppCommand::CycleQueryTimeout => self.cycle_query_timeout(),
            AppCommand::GitDeploySelectedToTab => self.git_deploy_selected_to_tab(),
            AppCommand::GitSnapshotTables => self.git_snapshot_tables(),
            AppCommand::SaveActiveSqlFile => self.save_active_sql_file(),
            AppCommand::LoadActiveSqlFile => self.load_active_sql_file(),
            AppCommand::NavigateDepTarget(idx) => self.navigate_dep_target(idx),
            AppCommand::NavigateDepCaller(idx) => self.navigate_dep_caller(idx),
            AppCommand::RefreshDbaMonitor => self.refresh_dba_monitor(),
            other => self.dispatch_snippet_and_ac_command(other, ctx),
        }
    }

    pub(crate) fn active_sql_dialect(&self) -> SqlDialectKind {
        match self.active_db_kind {
            DbKind::Mssql => SqlDialectKind::TSql,
            DbKind::Sqlite => SqlDialectKind::Sqlite,
            DbKind::Postgres => SqlDialectKind::Postgres,
            DbKind::Mysql => SqlDialectKind::Mysql,
            DbKind::Mongo => SqlDialectKind::Mongo,
        }
    }

    pub(crate) fn format_active_sql(&mut self) {
        let dialect = self.active_sql_dialect();
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let formatted = format_sql(&tab.editor.value, dialect, &FormatOptions::default());
        if formatted.is_empty() {
            return;
        }
        tab.editor.value = formatted;
        tab.editor.cursor = tab.editor.value.len();
        self.save_workspace_draft();
        self.notice = Some(NoticeBanner {
            message: "Formatted active SQL script.".into(),
            tone: StatusTone::Success,
        });
    }

    pub(crate) fn export_active_markdown(&mut self) {
        if self.try_export_virtual(
            zbase_core::VirtualExportFormat::Markdown,
            "md",
            "Markdown",
        ) {
            return;
        }
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let Some(rs) = tab.active_result_set() else {
            self.notice = Some(NoticeBanner {
                message: "No active result set to export.".into(),
                tone: StatusTone::Warning,
            });
            return;
        };
        let safe_name = sanitize_file_stem(&tab.title);
        let path = self.export_dir.join(format!("{safe_name}_export.md"));
        match export_markdown_file(rs, &path) {
            Ok(count) => {
                self.notice = Some(NoticeBanner {
                    message: format!("Exported {count} Markdown row(s) to {}", path.display()),
                    tone: StatusTone::Success,
                });
            }
            Err(err) => {
                self.notice = Some(NoticeBanner {
                    message: format!("Markdown export failed: {err}"),
                    tone: StatusTone::Danger,
                });
            }
        }
    }

    pub(crate) fn export_active_sql_insert(&mut self) {
        if self.try_export_virtual(
            zbase_core::VirtualExportFormat::SqlInsert,
            "sql",
            "SQL INSERT",
        ) {
            return;
        }
        let is_mssql = self.active_db_kind == DbKind::Mssql;
        let table_hint = self
            .drawer
            .table_schema
            .as_ref()
            .map(|t| t.key())
            .unwrap_or_else(|| "export_rows".into());
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let Some(rs) = tab.active_result_set() else {
            self.notice = Some(NoticeBanner {
                message: "No active result set to export.".into(),
                tone: StatusTone::Warning,
            });
            return;
        };
        let safe_name = sanitize_file_stem(&tab.title);
        let path = self.export_dir.join(format!("{safe_name}_insert.sql"));
        match export_sql_insert_file(rs, &table_hint, is_mssql, &path) {
            Ok(count) => {
                self.notice = Some(NoticeBanner {
                    message: format!("Exported {count} INSERT row(s) to {}", path.display()),
                    tone: StatusTone::Success,
                });
            }
            Err(err) => {
                self.notice = Some(NoticeBanner {
                    message: format!("SQL export failed: {err}"),
                    tone: StatusTone::Danger,
                });
            }
        }
    }

    fn generate_schema_ddl(&mut self) {
        let Some(ref info) = self.drawer.table_schema else {
            return;
        };
        if self.active_db_kind == DbKind::Mongo {
            let mut lines = vec![format!("// Indexes for collection {}", info.name)];
            for ix in &info.indexes {
                let spec: Vec<String> = ix
                    .columns
                    .iter()
                    .map(|c| {
                        if let Some(f) = c.strip_suffix(" DESC") {
                            format!("\"{f}\": -1")
                        } else {
                            format!("\"{c}\": 1")
                        }
                    })
                    .collect();
                lines.push(format!("db.getCollection(\"{}\").createIndex({{ {} }});", info.name, spec.join(", ")));
            }
            self.open_or_replace_tab(format!("{}_indexes.js", info.name), lines.join("\n"));
            return;
        }
        let sql = info.build_create_table_sql(self.active_db_kind == DbKind::Mssql);
        let title = format!("{}_ddl.sql", info.name);
        self.open_or_replace_tab(title, sql);
    }

    fn generate_schema_insert(&mut self) {
        let Some(ref info) = self.drawer.table_schema else {
            return;
        };
        if self.active_db_kind == DbKind::Mongo {
            let fields: Vec<String> = info
                .columns
                .iter()
                .filter(|c| c.name != "_id")
                .map(|c| format!("  \"{}\": null", c.name))
                .collect();
            let script = format!(
                "db.getCollection(\"{}\").insertOne({{\n{}\n}});",
                info.name,
                fields.join(",\n")
            );
            self.open_or_replace_tab(format!("{}_insert.js", info.name), script);
            return;
        }
        let sql = info.build_insert_template_sql(self.active_db_kind == DbKind::Mssql);
        let title = format!("{}_insert.sql", info.name);
        self.open_or_replace_tab(title, sql);
    }

    fn generate_schema_update(&mut self) {
        let Some(ref info) = self.drawer.table_schema else {
            return;
        };
        if self.active_db_kind == DbKind::Mongo {
            let sets: Vec<String> = info
                .columns
                .iter()
                .filter(|c| c.name != "_id")
                .map(|c| format!("    \"{}\": null", c.name))
                .collect();
            let script = format!(
                "db.getCollection(\"{}\").updateOne(\n  {{ \"_id\": ObjectId(\"...\") }},\n  {{ \"$set\": {{\n{}\n  }} }}\n);",
                info.name,
                sets.join(",\n")
            );
            self.open_or_replace_tab(format!("{}_update.js", info.name), script);
            return;
        }
        let sql = info.build_update_template_sql(self.active_db_kind == DbKind::Mssql);
        let title = format!("{}_update.sql", info.name);
        self.open_or_replace_tab(title, sql);
    }

    fn generate_schema_delete(&mut self) {
        let Some(ref info) = self.drawer.table_schema else {
            return;
        };
        if self.active_db_kind == DbKind::Mongo {
            let script = format!(
                "db.getCollection(\"{}\").deleteOne({{ \"_id\": ObjectId(\"...\") }});",
                info.name
            );
            self.open_or_replace_tab(format!("{}_delete.js", info.name), script);
            return;
        }
        let sql = info.build_delete_template_sql(self.active_db_kind == DbKind::Mssql);
        let title = format!("{}_delete.sql", info.name);
        self.open_or_replace_tab(title, sql);
    }

    pub(crate) fn cancel_running_query(&mut self) {
        let tab_id = self.tabs.get(self.active_tab).map(|t| t.tab_id).unwrap_or(0);
        let signalled = self.engine.cancel_tab_query(tab_id);
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            if matches!(tab.exec_state, QueryExecState::Executing) && !signalled {
                tab.exec_state = QueryExecState::Error("Query cancelled.".into());
            }
        }
        self.notice = Some(NoticeBanner {
            message: if signalled {
                "Cancellation signal sent to active query.".into()
            } else {
                "No running background query to cancel.".into()
            },
            tone: StatusTone::Warning,
        });
    }

    pub(crate) fn cycle_query_timeout(&mut self) {
        self.query_timeout_secs = match self.query_timeout_secs {
            0 => 15,
            15 => 30,
            30 => 60,
            60 => 120,
            _ => 0,
        };
        self.save_persisted_config();
    }

    pub(crate) fn git_deploy_selected_to_tab(&mut self) {
        let Some(entry) = self.git_drifts.get(self.drawer.selected_drift).cloned() else {
            self.notice = Some(NoticeBanner {
                message: "Select a Git drift entry first.".into(),
                tone: StatusTone::Warning,
            });
            return;
        };
        let dialect = self.active_sql_dialect();
        match build_deploy_from_git(&self.git_repo_dir, &entry, dialect) {
            Ok(script) => {
                let short = entry
                    .object_key
                    .rsplit('.')
                    .next()
                    .unwrap_or(&entry.object_key);
                self.open_or_replace_tab(format!("deploy_{short}.sql"), script);
                self.notice = Some(NoticeBanner {
                    message: format!("Prepared deploy script for {}", entry.object_key),
                    tone: StatusTone::Success,
                });
            }
            Err(err) => {
                self.notice = Some(NoticeBanner {
                    message: format!("Deploy script failed: {err}"),
                    tone: StatusTone::Danger,
                });
            }
        }
    }

    pub(crate) fn git_snapshot_tables(&mut self) {
        let tables: Vec<_> = self.drawer.table_schema.iter().cloned().collect();
        if tables.is_empty() {
            self.notice = Some(NoticeBanner {
                message: "Inspect a table first to snapshot its DDL to Git.".into(),
                tone: StatusTone::Warning,
            });
            return;
        }
        let alias = sanitize_db_alias(&self.active_db);
        let is_mssql = self.active_db_kind == DbKind::Mssql;
        match write_table_ddl_snapshots(&tables, &self.git_repo_dir, &alias, is_mssql) {
            Ok(n) => {
                self.notice = Some(NoticeBanner {
                    message: format!("Saved {n} table DDL snapshot(s) to {}", self.git_repo_dir.display()),
                    tone: StatusTone::Success,
                });
            }
            Err(err) => {
                self.notice = Some(NoticeBanner {
                    message: format!("Table DDL snapshot failed: {err}"),
                    tone: StatusTone::Danger,
                });
            }
        }
    }

    pub(crate) fn save_active_sql_file(&mut self) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let stem = sanitize_file_stem(&tab.title);
        let path = self.scripts_dir.join(format!("{stem}.sql"));
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        match fs::write(&path, &tab.editor.value) {
            Ok(()) => {
                self.notice = Some(NoticeBanner {
                    message: format!("Saved SQL file to {}", path.display()),
                    tone: StatusTone::Success,
                });
            }
            Err(err) => {
                self.notice = Some(NoticeBanner {
                    message: format!("Save SQL failed: {err}"),
                    tone: StatusTone::Danger,
                });
            }
        }
    }

    pub(crate) fn load_active_sql_file(&mut self) {
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let stem = sanitize_file_stem(&tab.title);
        let path = self.scripts_dir.join(format!("{stem}.sql"));
        match fs::read_to_string(&path) {
            Ok(sql) => {
                tab.editor.value = sql;
                tab.editor.cursor = tab.editor.value.len();
                self.save_workspace_draft();
                self.notice = Some(NoticeBanner {
                    message: format!("Loaded {}", path.display()),
                    tone: StatusTone::Success,
                });
            }
            Err(err) => {
                self.notice = Some(NoticeBanner {
                    message: format!("Load SQL failed: {err}"),
                    tone: StatusTone::Warning,
                });
            }
        }
    }

    fn navigate_dep_target(&mut self, idx: usize) {
        let Some(dep) = self.drawer.dep_uses.get(idx).cloned() else {
            return;
        };
        self.navigate_to_object_key(&dep.callee_key);
    }

    fn navigate_dep_caller(&mut self, idx: usize) {
        let Some(dep) = self.drawer.dep_used_by.get(idx).cloned() else {
            return;
        };
        self.navigate_to_object_key(&dep.caller_key);
    }

    fn navigate_to_object_key(&mut self, key: &str) {
        let has_sp = self
            .engine
            .programmable_objects()
            .iter()
            .any(|o| o.key().eq_ignore_ascii_case(key));
        if has_sp {
            self.selected_sp_key = key.to_string();
            self.refresh_drawer_sp();
            self.refresh_drawer_deps();
            self.open_sp_source_to_tab();
            return;
        }
        let (schema, table) = match key.split_once('.') {
            Some((s, t)) => (s, t),
            None => (
                if self.active_db_kind == DbKind::Mssql {
                    "dbo"
                } else {
                    "main"
                },
                key,
            ),
        };
        self.right_drawer = RightDrawer::TableSchema;
        self.inspect_table(schema, table);
    }

    pub(crate) fn refresh_dba_monitor(&mut self) {
        self.drawer.dba_monitor_error = None;
        if self.engine.has_worker() {
            self.drawer.dba_monitor_loading = true;
            self.engine.dispatch_dba_monitor();
        } else {
            self.drawer.dba_monitor_loading = false;
            match self.engine.dba_monitor_sync() {
                Ok(snap) => self.drawer.dba_monitor = Some(snap),
                Err(err) => self.drawer.dba_monitor_error = Some(err.to_string()),
            }
        }
    }

    pub(crate) fn on_dba_monitor_loaded(&mut self, result: Result<DbaMonitorSnapshot, String>) {
        self.drawer.dba_monitor_loading = false;
        match result {
            Ok(snap) => {
                self.drawer.dba_monitor_error = None;
                self.drawer.dba_monitor = Some(snap);
            }
            Err(err) => {
                self.drawer.dba_monitor_error = Some(err);
            }
        }
    }
}

fn sanitize_file_stem(raw: &str) -> String {
    let cleaned: String = raw
        .trim_end_matches(".sql")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if cleaned.is_empty() {
        "query".into()
    } else {
        cleaned
    }
}

#[allow(dead_code)]
fn _keep_types_used(_: ResultSet, _: DbError) {}
