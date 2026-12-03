use crate::app::command::AppCommand;
use crate::app::state::NoticeBanner;
use crate::app::ZBaseApp;
use crate::platform::file_dialog;
use std::time::Instant;
use zbase_dialect::{extract_statement_at_cursor, highlight_sql_lines, HighlightSpan, SqlDialectKind};
use zero_ui::{StatusTone, UiContext};

const MAX_UNDO_FRAMES: usize = 128;
const COALESCE_MS: u128 = 400;

#[derive(Debug, Clone, PartialEq, Eq)]
struct UndoFrame {
    value: String,
    cursor: usize,
}

#[derive(Debug, Clone, Default)]
pub struct EditorHistory {
    undo: Vec<UndoFrame>,
    redo: Vec<UndoFrame>,
    last_push: Option<Instant>,
}

impl EditorHistory {
    pub fn record_edit(&mut self, prev_value: String, prev_cursor: usize, new_len: usize) {
        let should_push = self.undo.is_empty()
            || prev_value.len().abs_diff(new_len) > 1
            || self
                .last_push
                .is_none_or(|ts| ts.elapsed().as_millis() >= COALESCE_MS);
        if should_push {
            self.push_undo_frame(prev_value, prev_cursor);
        }
        self.redo.clear();
        self.last_push = Some(Instant::now());
    }

    fn push_undo_frame(&mut self, value: String, cursor: usize) {
        self.undo.push(UndoFrame { value, cursor });
        if self.undo.len() > MAX_UNDO_FRAMES {
            self.undo.remove(0);
        }
    }

    pub fn undo(&mut self, cur_value: &str, cur_cursor: usize) -> Option<(String, usize)> {
        let frame = self.undo.pop()?;
        self.redo.push(UndoFrame {
            value: cur_value.to_string(),
            cursor: cur_cursor,
        });
        self.last_push = None;
        Some((frame.value, frame.cursor))
    }

    pub fn redo(&mut self, cur_value: &str, cur_cursor: usize) -> Option<(String, usize)> {
        let frame = self.redo.pop()?;
        self.push_undo_frame(cur_value.to_string(), cur_cursor);
        self.last_push = None;
        Some((frame.value, frame.cursor))
    }
}

#[derive(Debug, Clone)]
pub struct EditorHighlightCache {
    hash: u64,
    len: usize,
    dialect: SqlDialectKind,
    lines: Vec<Vec<HighlightSpan>>,
}

impl Default for EditorHighlightCache {
    fn default() -> Self {
        Self {
            hash: 0,
            len: usize::MAX,
            dialect: SqlDialectKind::Sqlite,
            lines: Vec::new(),
        }
    }
}

impl EditorHighlightCache {
    pub fn ensure(&mut self, sql: &str, dialect: SqlDialectKind) {
        let h = fnv1a_hash(sql.as_bytes());
        if self.len == sql.len() && self.hash == h && self.dialect == dialect {
            return;
        }
        self.hash = h;
        self.len = sql.len();
        self.dialect = dialect;
        self.lines = highlight_sql_lines(sql);
    }

    pub fn cached_lines(&self, sql: &str) -> Option<&[Vec<HighlightSpan>]> {
        if self.len == sql.len() && self.hash == fnv1a_hash(sql.as_bytes()) {
            Some(&self.lines)
        } else {
            None
        }
    }
}

fn fnv1a_hash(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub fn extract_error_lines(msg: &str) -> Vec<usize> {
    let lower = msg.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let needle = b"line ";
    let mut lines = Vec::new();
    let mut i = 0usize;
    while i + needle.len() < bytes.len() {
        if &bytes[i..i + needle.len()] == needle {
            let prev_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
            let mut j = i + needle.len();
            while j < bytes.len() && bytes[j] == b' ' {
                j += 1;
            }
            let dig_start = j;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if prev_ok && j > dig_start {
                if let Ok(num) = lower[dig_start..j].parse::<usize>() {
                    if num > 0 && !lines.contains(&num) {
                        lines.push(num);
                    }
                }
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    lines.sort_unstable();
    lines
}

pub fn line_start_byte_offset(sql: &str, target_line_1based: usize) -> usize {
    if target_line_1based <= 1 {
        return 0;
    }
    let mut offset = 0usize;
    for (cur_line, raw) in (1usize..).zip(sql.split_inclusive('\n')) {
        if cur_line == target_line_1based {
            return offset;
        }
        offset += raw.len();
    }
    sql.len()
}

impl ZBaseApp {
    pub(crate) fn run_statement_at_cursor(&mut self) {
        let dialect = self.active_sql_dialect();
        let stmt = self.tabs.get(self.active_tab).and_then(|tab| {
            tab.editor
                .selected_text()
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .or_else(|| {
                    extract_statement_at_cursor(&tab.editor.value, tab.editor.cursor, dialect)
                        .map(str::to_string)
                })
        });
        let Some(sql) = stmt else {
            return;
        };
        self.execute_sql_with_safety(sql, false);
    }

    pub(crate) fn editor_undo(&mut self) {
        let dialect = self.active_sql_dialect();
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        if let Some((val, cur)) = tab.editor_history.undo(&tab.editor.value, tab.editor.cursor) {
            tab.editor.value = val;
            tab.editor.cursor = cur.min(tab.editor.value.len());
            tab.editor.anchor = None;
            tab.highlight_cache.ensure(&tab.editor.value, dialect);
        }
    }

    pub(crate) fn editor_redo(&mut self) {
        let dialect = self.active_sql_dialect();
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        if let Some((val, cur)) = tab.editor_history.redo(&tab.editor.value, tab.editor.cursor) {
            tab.editor.value = val;
            tab.editor.cursor = cur.min(tab.editor.value.len());
            tab.editor.anchor = None;
            tab.highlight_cache.ensure(&tab.editor.value, dialect);
        }
    }

    pub(crate) fn jump_to_editor_line(&mut self, line_1based: usize, ctx: &mut UiContext) {
        let vis = self.editor_rows.max(2);
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            let byte = line_start_byte_offset(&tab.editor.value, line_1based);
            tab.editor.cursor = byte;
            tab.editor.anchor = None;
            tab.editor.scroll_line = line_1based.saturating_sub(1).saturating_sub(vis / 3);
        }
        self.focus_editor_only(ctx);
        ctx.set_focus(Some(AppCommand::FocusEditor.to_id()));
    }

    pub(crate) fn browse_sql_file(&mut self) {
        if !self.native_dialogs_enabled {
            return;
        }
        let save_mode = self.v2.sql_file.save_mode;
        let def_name = self.tabs.get(self.active_tab).map(|t| t.title.clone());
        if let Some(path) = file_dialog::pick_sql_file(save_mode, def_name.as_deref()) {
            self.v2.sql_file.path_input.value = path;
            self.v2.sql_file.path_input.cursor = self.v2.sql_file.path_input.value.len();
        }
    }

    pub(crate) fn browse_import_file(&mut self) {
        if !self.native_dialogs_enabled {
            return;
        }
        if let Some(path) = file_dialog::pick_import_file() {
            self.v2.import_modal.path_input.value = path;
            self.v2.import_modal.path_input.cursor = self.v2.import_modal.path_input.value.len();
            self.preview_import_modal_file();
        }
    }

    pub(crate) fn browse_git_repo_dir(&mut self) {
        if !self.native_dialogs_enabled {
            return;
        }
        if let Some(dir) = file_dialog::pick_directory("Select Git Script Repository Directory") {
            self.v2.settings_git_dir.value = dir;
            self.v2.settings_git_dir.cursor = self.v2.settings_git_dir.value.len();
            self.notice = Some(NoticeBanner {
                message: "Directory selected. Click Apply to save.".into(),
                tone: StatusTone::Info,
            });
        }
    }

    pub(crate) fn browse_ssl_ca_cert(&mut self) {
        if !self.native_dialogs_enabled {
            return;
        }
        if let Some(p) = file_dialog::pick_pem_or_key_file("Select CA Certificate PEM", &["pem", "crt", "cer"]) {
            self.connect_form.ca_cert_path.value = p;
            self.connect_form.ca_cert_path.cursor = self.connect_form.ca_cert_path.value.len();
        }
    }

    pub(crate) fn browse_ssh_key(&mut self) {
        if !self.native_dialogs_enabled {
            return;
        }
        if let Some(p) = file_dialog::pick_pem_or_key_file("Select SSH Private Key", &["pem", "key", "ppk"]) {
            self.connect_form.ssh.key_path.value = p;
            self.connect_form.ssh.key_path.cursor = self.connect_form.ssh.key_path.value.len();
        }
    }
}
