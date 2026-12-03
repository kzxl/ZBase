use crate::app::state::{NoticeBanner, ResultTabView};
use crate::app::ZBaseApp;
use serde_json::{Map, Number, Value};
use std::collections::HashSet;
use zbase_core::{ColumnType, ResultSet};
use zero_ui::{StatusTone, TextInputState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocValKind {
    Object,
    Array,
    String,
    Number,
    Bool,
    Null,
}

#[derive(Debug, Clone)]
pub struct DocTreeLine {
    pub path: String,
    pub depth: usize,
    pub key: Option<String>,
    pub summary: String,
    pub kind: DocValKind,
    pub expandable: bool,
    pub expanded: bool,
}

#[derive(Debug, Clone)]
pub struct DocTreeState {
    pub filter: TextInputState,
    pub default_open: bool,
    pub toggled_paths: HashSet<String>,
    pub selected_doc: usize,
}

impl Default for DocTreeState {
    fn default() -> Self {
        Self {
            filter: TextInputState::default(),
            default_open: true,
            toggled_paths: HashSet::new(),
            selected_doc: 0,
        }
    }
}

impl DocTreeState {
    pub fn is_expanded(&self, path: &str) -> bool {
        if self.default_open {
            !self.toggled_paths.contains(path)
        } else {
            self.toggled_paths.contains(path)
        }
    }

    pub fn toggle(&mut self, path: &str) {
        if !self.toggled_paths.remove(path) {
            self.toggled_paths.insert(path.to_string());
        }
    }

    pub fn set_all_expanded(&mut self, expand: bool) {
        self.default_open = expand;
        self.toggled_paths.clear();
    }
}

pub fn result_row_to_json_document(rs: &ResultSet, row: usize) -> Value {
    if rs.column_count() == 1 {
        let cname = rs.columns[0].name.to_ascii_lowercase();
        let raw = rs.format_cell(row, 0);
        let trimmed = raw.trim();
        if (cname == "_doc" || cname == "document" || cname == "json" || trimmed.starts_with('{'))
            && trimmed.starts_with('{')
        {
            if let Ok(parsed) = serde_json::from_str::<Value>(trimmed) {
                return parsed;
            }
        }
    }
    let mut map = Map::new();
    for (c, col) in rs.columns.iter().enumerate() {
        if rs.is_null(row, c) {
            map.insert(col.name.clone(), Value::Null);
            continue;
        }
        let raw = rs.format_cell(row, c);
        let trimmed = raw.trim();
        let val = match col.col_type {
            ColumnType::Int64 => trimmed
                .parse::<i64>()
                .map(|n| Value::Number(Number::from(n)))
                .unwrap_or_else(|_| Value::String(raw.into_owned())),
            ColumnType::Float64 => trimmed
                .parse::<f64>()
                .ok()
                .and_then(Number::from_f64)
                .map(Value::Number)
                .unwrap_or_else(|| Value::String(raw.into_owned())),
            ColumnType::Bool => Value::Bool(matches!(trimmed, "true" | "TRUE" | "1")),
            _ => {
                if (trimmed.starts_with('{') && trimmed.ends_with('}'))
                    || (trimmed.starts_with('[') && trimmed.ends_with(']'))
                {
                    serde_json::from_str::<Value>(trimmed)
                        .unwrap_or_else(|_| Value::String(raw.into_owned()))
                } else {
                    Value::String(raw.into_owned())
                }
            }
        };
        map.insert(col.name.clone(), val);
    }
    Value::Object(map)
}

pub fn result_has_json_like_data(rs: &ResultSet) -> bool {
    if rs.row_count() == 0 {
        return false;
    }
    if rs
        .columns
        .iter()
        .any(|c| c.name == "_id" || c.name == "_doc")
    {
        return true;
    }
    let sample = rs.row_count().min(10);
    for r in 0..sample {
        for c in 0..rs.column_count() {
            if !rs.is_null(r, c) {
                let txt = rs.format_cell_single_line(r, c, 256);
                let tr = txt.trim();
                if (tr.starts_with('{') && tr.ends_with('}'))
                    || (tr.starts_with('[') && tr.ends_with(']'))
                {
                    return true;
                }
            }
        }
    }
    false
}

pub fn build_doc_tree_lines(
    rs: &ResultSet,
    state: &DocTreeState,
    max_docs: usize,
) -> (Vec<DocTreeLine>, Vec<Value>) {
    let filter_q = state.filter.value.trim().to_ascii_lowercase();
    let count = rs.row_count().min(max_docs);
    let mut docs = Vec::with_capacity(count);
    let mut lines = Vec::new();
    for r in 0..count {
        let doc = result_row_to_json_document(rs, r);
        let root_path = format!("doc[{r}]");
        let doc_label = doc
            .get("_id")
            .map(|id| format!("Document #{} (_id: {id})", r + 1))
            .unwrap_or_else(|| format!("Document #{}", r + 1));
        push_value_lines(
            &root_path,
            0,
            Some(doc_label),
            &doc,
            state,
            &filter_q,
            &mut lines,
        );
        docs.push(doc);
    }
    (lines, docs)
}

fn value_matches_filter(key: Option<&str>, val: &Value, q: &str) -> bool {
    if q.is_empty() {
        return true;
    }
    if key.is_some_and(|k| k.to_ascii_lowercase().contains(q)) {
        return true;
    }
    match val {
        Value::Null => "null".contains(q),
        Value::Bool(b) => (if *b { "true" } else { "false" }).contains(q),
        Value::Number(n) => n.to_string().contains(q),
        Value::String(s) => s.to_ascii_lowercase().contains(q),
        Value::Array(arr) => arr.iter().any(|v| value_matches_filter(None, v, q)),
        Value::Object(map) => map
            .iter()
            .any(|(k, v)| value_matches_filter(Some(k), v, q)),
    }
}

fn push_value_lines(
    path: &str,
    depth: usize,
    key: Option<String>,
    val: &Value,
    state: &DocTreeState,
    filter_q: &str,
    out: &mut Vec<DocTreeLine>,
) {
    if !value_matches_filter(key.as_deref(), val, filter_q) {
        return;
    }
    match val {
        Value::Object(map) => {
            let expanded = state.is_expanded(path) || !filter_q.is_empty();
            out.push(DocTreeLine {
                path: path.to_string(),
                depth,
                key,
                summary: format!("{{ {} field(s) }}", map.len()),
                kind: DocValKind::Object,
                expandable: !map.is_empty(),
                expanded,
            });
            if expanded {
                for (k, v) in map {
                    let child_path = format!("{path}.{k}");
                    push_value_lines(&child_path, depth + 1, Some(k.clone()), v, state, filter_q, out);
                }
            }
        }
        Value::Array(arr) => {
            let expanded = state.is_expanded(path) || !filter_q.is_empty();
            out.push(DocTreeLine {
                path: path.to_string(),
                depth,
                key,
                summary: format!("[ {} item(s) ]", arr.len()),
                kind: DocValKind::Array,
                expandable: !arr.is_empty(),
                expanded,
            });
            if expanded {
                for (i, v) in arr.iter().enumerate() {
                    let child_path = format!("{path}[{i}]");
                    push_value_lines(
                        &child_path,
                        depth + 1,
                        Some(format!("[{i}]")),
                        v,
                        state,
                        filter_q,
                        out,
                    );
                }
            }
        }
        _ => {
            let (summary, kind) = match val {
                Value::String(s) => (format!("\"{s}\""), DocValKind::String),
                Value::Number(n) => (n.to_string(), DocValKind::Number),
                Value::Bool(b) => (b.to_string(), DocValKind::Bool),
                Value::Null => ("null".into(), DocValKind::Null),
                _ => unreachable_json_scalar(),
            };
            out.push(DocTreeLine {
                path: path.to_string(),
                depth,
                key,
                summary,
                kind,
                expandable: false,
                expanded: false,
            });
        }
    }
}

fn unreachable_json_scalar() -> (String, DocValKind) {
    (String::new(), DocValKind::Null)
}

pub fn extract_mongo_collection(script: &str) -> String {
    if let Some(pos) = script.find("getCollection(") {
        let rest = &script[pos + "getCollection(".len()..];
        let trimmed = rest.trim_start();
        if let Some(q) = trimmed.chars().next().filter(|c| *c == '"' || *c == '\'') {
            let after_q = &trimmed[1..];
            if let Some(end) = after_q.find(q) {
                return after_q[..end].to_string();
            }
        }
    }
    if let Some(pos) = script.find("db.") {
        let after = &script[pos + 3..];
        let coll: String = after
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if !coll.is_empty() && coll != "getCollection" {
            return coll;
        }
    }
    "collection".to_string()
}

impl ZBaseApp {
    pub(crate) fn show_doc_tree_tab(&mut self) {
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.result_view = ResultTabView::DocTree;
        }
    }

    pub(crate) fn toggle_doc_tree_node(&mut self, vis_idx: usize) {
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let Some(rs) = tab.active_result_set() else {
            return;
        };
        let (lines, _) = build_doc_tree_lines(rs, &tab.doc_tree, 200);
        let Some(line) = lines.get(vis_idx) else {
            return;
        };
        if let Some(doc_num_str) = line
            .path
            .strip_prefix("doc[")
            .and_then(|s| s.split(']').next())
        {
            if let Ok(doc_idx) = doc_num_str.parse::<usize>() {
                tab.doc_tree.selected_doc = doc_idx;
            }
        }
        let path = line.path.clone();
        if line.expandable {
            tab.doc_tree.toggle(&path);
        }
    }

    pub(crate) fn doc_tree_expand_all(&mut self, expand: bool) {
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.doc_tree.set_all_expanded(expand);
        }
    }

    pub(crate) fn edit_selected_document(&mut self) {
        let Some(tab) = self.tabs.get(self.active_tab) else {
            return;
        };
        let Some(rs) = tab.active_result_set() else {
            return;
        };
        if rs.row_count() == 0 {
            return;
        }
        let doc_idx = tab
            .selected_row
            .and_then(|r| usize::try_from(r).ok())
            .unwrap_or(tab.doc_tree.selected_doc)
            .min(rs.row_count() - 1);
        let doc = result_row_to_json_document(rs, doc_idx);
        let coll = extract_mongo_collection(&tab.last_executed_sql);
        let filter_json = doc
            .get("_id")
            .and_then(|id| serde_json::to_string(id).ok())
            .unwrap_or_else(|| "\"...\"".into());
        let Ok(pretty_doc) = serde_json::to_string_pretty(&doc) else {
            return;
        };
        let script = format!(
            "db.getCollection(\"{coll}\").replaceOne({{ \"_id\": {filter_json} }}, {pretty_doc});"
        );
        self.open_or_replace_tab(format!("{coll}_edit.js"), script);
        self.notice = Some(NoticeBanner {
            message: format!("Generated replaceOne script for {coll} document #{}.", doc_idx + 1),
            tone: StatusTone::Success,
        });
    }
}
