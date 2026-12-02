use super::command::AppCommand;
use super::state::NoticeBanner;
use super::ZBaseApp;
use zbase_dialect::{find_all_occurrences, replace_all_occurrences, toggle_line_comment};
use zero_ui::{StatusTone, UiContext};

impl ZBaseApp {
    pub(crate) fn toggle_active_line_comment(&mut self) {
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let (new_sql, new_cursor) = toggle_line_comment(&tab.editor.value, tab.editor.cursor);
        tab.editor.value = new_sql;
        tab.editor.cursor = new_cursor;
        self.save_workspace_draft();
    }

    pub(crate) fn open_find_replace(&mut self, show_replace: bool, ctx: &mut UiContext) {
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            if let Some(sel) = tab.editor.selected_text().filter(|s| !s.is_empty() && !s.contains('\n')) {
                self.v2.find_replace.find_input.value = sel.to_string();
                self.v2.find_replace.find_input.cursor = sel.len();
            }
            tab.editor.set_focused(false);
        }
        self.v2.find_replace.open = true;
        self.v2.find_replace.show_replace = show_replace;
        self.v2.find_replace.find_input.set_focused(true);
        self.v2.find_replace.replace_input.set_focused(false);
        self.refresh_find_count();
        ctx.set_focus(Some(AppCommand::FocusFindInput.to_id()));
    }

    pub(crate) fn close_find_replace(&mut self, ctx: &mut UiContext) {
        self.v2.find_replace.open = false;
        self.v2.find_replace.find_input.set_focused(false);
        self.v2.find_replace.replace_input.set_focused(false);
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.editor.set_focused(true);
        }
        ctx.set_focus(Some(AppCommand::FocusEditor.to_id()));
    }

    pub(crate) fn focus_find_input(&mut self, replace: bool, ctx: &mut UiContext) {
        self.v2.find_replace.find_input.set_focused(!replace);
        self.v2.find_replace.replace_input.set_focused(replace);
        let id = if replace {
            AppCommand::FocusReplaceInput.to_id()
        } else {
            AppCommand::FocusFindInput.to_id()
        };
        ctx.set_focus(Some(id));
    }

    pub(crate) fn refresh_find_count(&mut self) {
        let needle = &self.v2.find_replace.find_input.value;
        let count = self
            .tabs
            .get(self.active_tab)
            .map(|t| find_all_occurrences(&t.editor.value, needle, false).len())
            .unwrap_or(0);
        self.v2.find_replace.match_count = count;
        if count == 0 {
            self.v2.find_replace.active_match = 0;
        } else if self.v2.find_replace.active_match >= count {
            self.v2.find_replace.active_match = 0;
        }
    }

    pub(crate) fn find_next_in_tab(&mut self) {
        let needle = self.v2.find_replace.find_input.value.clone();
        if needle.is_empty() {
            return;
        }
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let hits = find_all_occurrences(&tab.editor.value, &needle, false);
        self.v2.find_replace.match_count = hits.len();
        if hits.is_empty() {
            self.notice = Some(NoticeBanner {
                message: format!("No matches for '{needle}'."),
                tone: StatusTone::Warning,
            });
            return;
        }
        let cur = tab.editor.cursor;
        let next_idx = hits
            .iter()
            .position(|&(s, _)| s >= cur)
            .unwrap_or(0);
        let (s, e) = hits[next_idx];
        tab.editor.cursor = e;
        tab.editor.anchor = Some(s);
        self.v2.find_replace.active_match = next_idx + 1;
    }

    pub(crate) fn replace_one_in_tab(&mut self) {
        let needle = self.v2.find_replace.find_input.value.clone();
        let rep = self.v2.find_replace.replace_input.value.clone();
        if needle.is_empty() {
            return;
        }
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let hits = find_all_occurrences(&tab.editor.value, &needle, false);
        if hits.is_empty() {
            self.v2.find_replace.match_count = 0;
            return;
        }
        let cur = tab.editor.cursor;
        let target = hits
            .iter()
            .copied()
            .find(|&(s, e)| cur >= s && cur <= e)
            .or_else(|| hits.iter().copied().find(|&(s, _)| s >= cur))
            .unwrap_or(hits[0]);
        let (s, e) = target;
        let mut next = String::with_capacity(tab.editor.value.len() + rep.len());
        next.push_str(&tab.editor.value[..s]);
        next.push_str(&rep);
        next.push_str(&tab.editor.value[e..]);
        tab.editor.value = next;
        tab.editor.cursor = s + rep.len();
        tab.editor.anchor = None;
        self.refresh_find_count();
        self.save_workspace_draft();
    }

    pub(crate) fn replace_all_in_tab(&mut self) {
        let needle = self.v2.find_replace.find_input.value.clone();
        let rep = self.v2.find_replace.replace_input.value.clone();
        if needle.is_empty() {
            return;
        }
        let Some(tab) = self.tabs.get_mut(self.active_tab) else {
            return;
        };
        let (updated, count) = replace_all_occurrences(&tab.editor.value, &needle, &rep, false);
        tab.editor.value = updated;
        tab.editor.cursor = tab.editor.cursor.min(tab.editor.value.len());
        tab.editor.anchor = None;
        self.refresh_find_count();
        self.save_workspace_draft();
        self.notice = Some(NoticeBanner {
            message: format!("Replaced {count} occurrence(s)."),
            tone: StatusTone::Info,
        });
    }
}
