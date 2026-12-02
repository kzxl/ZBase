use std::fs;
use std::path::Path;
use zbase_core::{
    DbaMonitorSnapshot, ObjectDependency, ParameterDef, ParameterDirection, ProgrammableObject,
    TableSchemaInfo,
};
use zbase_dialect::{canonicalize_sql, SqlDialectKind};
use zbase_git::{unified_diff, DriftEntry, DriftKind};
use zbase_mssql::{build_exec_script, ParamValue};
use zero_ui::TextInputState;

pub struct SpParamInput {
    pub def: ParameterDef,
    pub input: TextInputState,
    pub is_null: bool,
}

#[derive(Default)]
pub struct DrawerCache {
    pub sp_key: String,
    pub sp_params: Vec<SpParamInput>,
    pub focused_param: Option<usize>,
    pub sp_exec_preview: String,
    pub dep_uses: Vec<ObjectDependency>,
    pub dep_used_by: Vec<ObjectDependency>,
    pub selected_drift: usize,
    pub git_diff_title: String,
    pub git_diff_text: String,
    pub table_schema: Option<TableSchemaInfo>,
    pub table_schema_loading: bool,
    pub table_schema_error: Option<String>,
    pub dba_monitor: Option<DbaMonitorSnapshot>,
    pub dba_monitor_loading: bool,
    pub dba_monitor_error: Option<String>,
}

impl DrawerCache {
    pub fn sync_sp(&mut self, sp: Option<&ProgrammableObject>, dry_run: bool) {
        self.focused_param = None;
        self.sp_params.clear();
        let Some(sp) = sp else {
            self.sp_key.clear();
            self.sp_exec_preview.clear();
            return;
        };
        self.sp_key = sp.key();
        for p in &sp.parameters {
            let (starter, is_null) = default_starter_for_param(p);
            let mut input = TextInputState::default();
            input.value = starter;
            input.cursor = input.value.len();
            self.sp_params.push(SpParamInput {
                def: p.clone(),
                input,
                is_null,
            });
        }
        self.rebuild_exec_preview(Some(sp), dry_run);
    }

    pub fn rebuild_exec_preview(&mut self, sp: Option<&ProgrammableObject>, dry_run: bool) {
        let Some(sp) = sp else {
            self.sp_exec_preview.clear();
            return;
        };
        let vals: Vec<ParamValue> = self
            .sp_params
            .iter()
            .map(|p| {
                let trimmed = p.input.value.trim();
                let value_sql = if p.is_null || trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed.to_string())
                };
                ParamValue {
                    def: p.def.clone(),
                    value_sql,
                }
            })
            .collect();
        self.sp_exec_preview = build_exec_script(&sp.schema, &sp.name, &vals, dry_run);
    }

    pub fn focus_param(&mut self, idx: Option<usize>) {
        self.focused_param = idx.filter(|&i| i < self.sp_params.len());
        for (i, item) in self.sp_params.iter_mut().enumerate() {
            item.input.set_focused(self.focused_param == Some(i));
        }
    }

    pub fn clear_param_focus(&mut self) {
        self.focus_param(None);
    }

    pub fn active_param_input_mut(&mut self) -> Option<(usize, &mut SpParamInput)> {
        let idx = self.focused_param?;
        self.sp_params.get_mut(idx).map(|p| (idx, p))
    }

    pub fn sync_dependencies(
        &mut self,
        uses: Vec<ObjectDependency>,
        used_by: Vec<ObjectDependency>,
    ) {
        self.dep_uses = uses;
        self.dep_used_by = used_by;
    }

    pub fn sync_git_diff(
        &mut self,
        drifts: &[DriftEntry],
        objects: &[ProgrammableObject],
        repo_dir: &Path,
        db_alias: &str,
    ) {
        if drifts.is_empty() {
            self.selected_drift = 0;
            self.git_diff_title = format!("Git Diff ({db_alias})");
            self.git_diff_text = "No programmable objects scanned yet.".into();
            return;
        }
        self.selected_drift = self.selected_drift.min(drifts.len().saturating_sub(1));
        let entry = &drifts[self.selected_drift];
        self.git_diff_title = format!("{} [{}]", entry.object_key, entry.kind.as_str());

        let db_sql = objects
            .iter()
            .find(|o| o.key().eq_ignore_ascii_case(&entry.object_key))
            .map(|o| canonicalize_sql(&o.definition, SqlDialectKind::TSql))
            .unwrap_or_default();
        let abs_path = repo_dir.join(&entry.rel_path);
        let git_sql = fs::read_to_string(&abs_path).unwrap_or_default();

        let raw = match entry.kind {
            DriftKind::InSync => "Object matches Git workspace (IN_SYNC).".to_string(),
            DriftKind::ModifiedOnDb => unified_diff(
                &format!("git/{}", entry.object_key),
                &git_sql,
                &format!("db/{}", entry.object_key),
                &db_sql,
            ),
            DriftKind::NewOnDb => unified_diff(
                "git/(missing)",
                "",
                &format!("db/{}", entry.object_key),
                &db_sql,
            ),
            DriftKind::DeletedOnDb => unified_diff(
                &format!("git/{}", entry.object_key),
                &git_sql,
                "db/(deleted)",
                "",
            ),
        };
        self.git_diff_text = cap_lines(&raw, 36);
    }
}

pub fn sanitize_db_alias(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "active_db".into()
    } else {
        cleaned
    }
}

fn default_starter_for_param(p: &ParameterDef) -> (String, bool) {
    if p.direction == ParameterDirection::Out {
        return (String::new(), true);
    }
    if let Some(ref expr) = p.default_expr {
        let trimmed = expr.trim();
        if !trimmed.is_empty() {
            return (trimmed.to_string(), false);
        }
    }
    let ty = p.sql_type.to_ascii_lowercase();
    if ty.starts_with("int")
        || ty.starts_with("bigint")
        || ty.starts_with("smallint")
        || ty.starts_with("tinyint")
        || ty.starts_with("decimal")
        || ty.starts_with("numeric")
        || ty.starts_with("float")
        || ty.starts_with("real")
        || ty.starts_with("money")
        || ty.starts_with("bit")
    {
        ("0".into(), false)
    } else if ty.contains("char") || ty.contains("text") {
        ("N''".into(), false)
    } else if ty.starts_with("date") || ty.starts_with("smalldatetime") {
        ("GETDATE()".into(), false)
    } else {
        (String::new(), true)
    }
}

fn cap_lines(raw: &str, max_lines: usize) -> String {
    let mut out = String::new();
    let mut lines = raw.lines();
    for idx in 0..max_lines {
        let Some(line) = lines.next() else {
            return out;
        };
        if idx > 0 {
            out.push('\n');
        }
        out.push_str(line);
    }
    if lines.next().is_some() {
        out.push_str("\n... (truncated)");
    }
    out
}
