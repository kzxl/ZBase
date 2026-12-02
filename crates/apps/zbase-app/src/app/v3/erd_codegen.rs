use super::profiler_diff::current_tab_result_set;
use crate::app::state::{ActiveOverlay, NoticeBanner, QueryTabState};
use crate::app::ZBaseApp;
use zbase_core::{
    build_er_diagram, build_fk_jump_sql, export_mermaid_erd, generate_model_from_result_set,
    generate_model_from_table, ColumnType, DbKind, ModelLang, TableForeignKeyInfo, TableSchemaInfo,
};
use zero_ui::StatusTone;

impl ZBaseApp {
    pub fn open_er_diagram_modal(&mut self) {
        self.overlay = ActiveOverlay::ErDiagramModal;
        self.v2.v3.er_diagram.error = None;
        if self.engine.has_worker() {
            self.v2.v3.er_diagram.loading = true;
            self.engine.dispatch_load_er_schema();
        } else {
            let tables = self.engine.load_demo_er_schema_sync();
            self.on_er_schema_loaded(Ok(tables));
        }
    }

    pub fn on_er_schema_loaded(&mut self, res: Result<Vec<TableSchemaInfo>, String>) {
        self.v2.v3.er_diagram.loading = false;
        match res {
            Ok(tables) => {
                self.v2.v3.er_diagram.mermaid = export_mermaid_erd(&tables);
                self.v2.v3.er_diagram.model = Some(build_er_diagram(&tables));
                self.v2.v3.er_diagram.tables = tables;
                self.v2.v3.er_diagram.error = None;
            }
            Err(err) => {
                self.v2.v3.er_diagram.error = Some(err);
            }
        }
    }

    pub fn copy_er_mermaid(&mut self) {
        let mmd = self.v2.v3.er_diagram.mermaid.clone();
        if mmd.is_empty() {
            self.notice = Some(NoticeBanner {
                message: "Open ER Diagram first to generate Mermaid.".into(),
                tone: StatusTone::Info,
            });
            return;
        }
        let _ = zero_ui::clipboard::set_text(&mmd);
        self.notice = Some(NoticeBanner {
            message: format!("Copied Mermaid ERD ({} chars).", mmd.len()),
            tone: StatusTone::Success,
        });
    }

    pub fn jump_to_fk_row(&mut self) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let Some(rs) = current_tab_result_set(tab) else {
            self.notice = Some(NoticeBanner {
                message: "Select a cell in a tabular result set first.".into(),
                tone: StatusTone::Info,
            });
            return;
        };
        let (row_idx, col_idx) = tab
            .selected_cell
            .unwrap_or((tab.selected_row.unwrap_or(0), 0));
        let Some(col) = rs.columns.get(col_idx) else {
            return;
        };
        if rs.is_null(row_idx, col_idx) {
            self.notice = Some(NoticeBanner {
                message: "Selected FK cell is NULL.".into(),
                tone: StatusTone::Warning,
            });
            return;
        }
        let val = rs.format_cell_single_line(row_idx, col_idx, 200);
        let is_num = matches!(col.col_type, ColumnType::Int64 | ColumnType::Float64);
        let col_name = col.name.clone();
        let last_sql_lower = tab.last_executed_sql.to_ascii_lowercase();

        if self.v2.v3.er_diagram.tables.is_empty() && !self.engine.has_worker() {
            let tables = self.engine.load_demo_er_schema_sync();
            self.on_er_schema_loaded(Ok(tables));
        }

        let fk = self.resolve_fk_for_column(&col_name, &last_sql_lower);
        let Some(fk) = fk else {
            self.notice = Some(NoticeBanner {
                message: format!("No FK metadata mapped for column '{col_name}'."),
                tone: StatusTone::Info,
            });
            return;
        };

        let mssql = self.active_db_kind == DbKind::Mssql;
        let sql = build_fk_jump_sql(&fk, &val, is_num, mssql);
        let title = format!("FK -> {}", fk.ref_table);
        self.tabs.push(QueryTabState::new(title, sql));
        self.active_tab = self.tabs.len().saturating_sub(1);
        self.trigger_run_query();
    }

    fn resolve_fk_for_column(
        &self,
        col_name: &str,
        sql_lower: &str,
    ) -> Option<TableForeignKeyInfo> {
        if let Some(ref schema) = self.drawer.table_schema {
            if let Some(fk) = schema
                .foreign_keys
                .iter()
                .find(|fk| fk.column.eq_ignore_ascii_case(col_name))
            {
                return Some(fk.clone());
            }
        }
        if let Some(tbl) = self
            .v2
            .v3
            .er_diagram
            .tables
            .iter()
            .find(|t| {
                sql_lower.contains(&t.name.to_ascii_lowercase())
                    && t.foreign_keys
                        .iter()
                        .any(|fk| fk.column.eq_ignore_ascii_case(col_name))
            })
        {
            if let Some(fk) = tbl
                .foreign_keys
                .iter()
                .find(|fk| fk.column.eq_ignore_ascii_case(col_name))
            {
                return Some(fk.clone());
            }
        }
        self.v2
            .v3
            .er_diagram
            .tables
            .iter()
            .flat_map(|t| t.foreign_keys.iter())
            .find(|fk| fk.column.eq_ignore_ascii_case(col_name))
            .cloned()
    }

    pub fn open_codegen_modal(&mut self, from_result: bool) {
        self.v2.v3.codegen.from_result = from_result;
        self.overlay = ActiveOverlay::CodegenModal;
        self.regenerate_codegen();
    }

    pub fn select_codegen_lang(&mut self, lang: ModelLang) {
        self.v2.v3.codegen.lang = lang;
        self.regenerate_codegen();
    }

    pub fn regenerate_codegen(&mut self) {
        let lang = self.v2.v3.codegen.lang;
        if self.v2.v3.codegen.from_result {
            if let Some(tab) = self.tabs.get(self.active_tab) {
                if let Some(rs) = current_tab_result_set(tab) {
                    self.v2.v3.codegen.code =
                        generate_model_from_result_set("QueryRow", rs, lang);
                    return;
                }
            }
        }
        if let Some(ref schema) = self.drawer.table_schema {
            self.v2.v3.codegen.code = generate_model_from_table(schema, lang);
            return;
        }
        if !self.engine.has_worker() {
            if self.v2.v3.er_diagram.tables.is_empty() {
                let tables = self.engine.load_demo_er_schema_sync();
                self.on_er_schema_loaded(Ok(tables));
            }
            if let Some(tbl) = self.v2.v3.er_diagram.tables.first() {
                self.v2.v3.codegen.code = generate_model_from_table(tbl, lang);
                return;
            }
        }
        if let Some(tab) = self.tabs.get(self.active_tab) {
            if let Some(rs) = current_tab_result_set(tab) {
                self.v2.v3.codegen.code = generate_model_from_result_set("QueryRow", rs, lang);
                return;
            }
        }
        self.v2.v3.codegen.code = "// Inspect a table or run a query first.".into();
    }

    pub fn copy_generated_model(&mut self) {
        let code = self.v2.v3.codegen.code.clone();
        let _ = zero_ui::clipboard::set_text(&code);
        self.notice = Some(NoticeBanner {
            message: format!("Copied {} model ({} chars).", self.v2.v3.codegen.lang.label(), code.len()),
            tone: StatusTone::Success,
        });
    }
}
