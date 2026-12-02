use super::state::{compute_explorer_visible_rows, ExplorerItem, ExplorerKindFilter};
use super::ZBaseApp;
use std::collections::HashMap;
use zbase_core::CatalogNode;
use zero_ui::{scroll_offset_from_pointer, Rect, UiContext};

impl ZBaseApp {
    pub(crate) fn rebuild_explorer_nodes(&mut self, raw: &[CatalogNode]) {
        self.explorer.clear();
        self.explorer_scroll = 0;

        let mut counts: HashMap<&str, usize> = HashMap::new();
        let mut leaf_total = 0usize;
        for node in raw {
            if let Some(pid) = node.parent_id.as_deref() {
                *counts.entry(pid).or_insert(0) += 1;
                leaf_total += 1;
            }
        }
        self.explorer_leaf_total = leaf_total;

        for node in raw {
            let depth = if node.parent_id.is_some() { 1 } else { 0 };
            let child_count = if node.parent_id.is_none() {
                counts.get(node.id.as_str()).copied().unwrap_or(0)
            } else {
                0
            };
            self.explorer.push(ExplorerItem {
                node: node.clone(),
                depth,
                expanded: true,
                child_count,
                matched_count: child_count,
            });
        }
        self.rebuild_visible_explorer();
    }

    pub fn visible_explorer_indices(&self) -> &[usize] {
        &self.visible_explorer
    }

    pub fn rebuild_visible_explorer(&mut self) {
        let needle = self.explorer_filter.value.trim().to_ascii_lowercase();
        let kind_filter = self.explorer_kind_filter;
        let filtering = !needle.is_empty() || kind_filter != ExplorerKindFilter::All;

        for item in &mut self.explorer {
            item.matched_count = 0;
        }

        let mut matched_leaf = vec![false; self.explorer.len()];
        let mut matched_per_folder: HashMap<String, usize> = HashMap::new();
        let mut leaf_visible = 0usize;

        for (idx, item) in self.explorer.iter().enumerate() {
            let Some(pid) = item.node.parent_id.as_deref() else {
                continue;
            };
            let matches = kind_filter.matches_kind(item.node.kind)
                && (needle.is_empty() || item_matches(&item.node, &needle));
            if matches {
                matched_leaf[idx] = true;
                leaf_visible += 1;
                *matched_per_folder.entry(pid.to_string()).or_insert(0) += 1;
            }
        }
        self.explorer_leaf_visible = leaf_visible;

        let mut folder_expanded: HashMap<String, bool> = HashMap::new();
        for item in &mut self.explorer {
            if item.node.parent_id.is_none() {
                item.matched_count = if filtering {
                    matched_per_folder
                        .get(item.node.id.as_str())
                        .copied()
                        .unwrap_or(0)
                } else {
                    item.child_count
                };
                folder_expanded.insert(item.node.id.clone(), item.expanded);
            }
        }

        self.visible_explorer = self
            .explorer
            .iter()
            .enumerate()
            .filter(|(idx, item)| {
                if item.node.parent_id.is_none() {
                    if !filtering {
                        return true;
                    }
                    item.matched_count > 0
                        || (kind_filter == ExplorerKindFilter::All
                            && !needle.is_empty()
                            && item_matches(&item.node, &needle))
                } else if filtering {
                    matched_leaf[*idx]
                } else {
                    let parent_open = item
                        .node
                        .parent_id
                        .as_deref()
                        .and_then(|pid| folder_expanded.get(pid).copied())
                        .unwrap_or(true);
                    parent_open && matched_leaf[*idx]
                }
            })
            .map(|(i, _)| i)
            .collect();
    }

    pub fn set_explorer_kind_filter(&mut self, filter: ExplorerKindFilter) {
        self.explorer_kind_filter = filter;
        self.explorer_scroll = 0;
        self.rebuild_visible_explorer();
    }

    pub fn set_all_explorer_folders(&mut self, expanded: bool) {
        for item in &mut self.explorer {
            if item.node.parent_id.is_none() {
                item.expanded = expanded;
            }
        }
        self.explorer_scroll = 0;
        self.rebuild_visible_explorer();
    }

    pub fn clear_explorer_filters(&mut self) {
        self.explorer_filter.clear();
        self.explorer_kind_filter = ExplorerKindFilter::All;
        self.explorer_scroll = 0;
        self.rebuild_visible_explorer();
    }

    pub fn drag_explorer_scroll(&mut self, y: f32, rect: Rect, ctx: &UiContext) {
        let total = self.visible_explorer.len();
        let vis_rows = compute_explorer_visible_rows(ctx.window_size.1);
        let row_h = 26.0;
        let offset = scroll_offset_from_pointer(
            y,
            rect,
            vis_rows as f32 * row_h,
            total as f32 * row_h,
        );
        let max_scroll = total.saturating_sub(vis_rows);
        self.explorer_scroll = ((offset / row_h).round() as usize).min(max_scroll);
    }
}

fn item_matches(node: &CatalogNode, needle: &str) -> bool {
    node.label.to_ascii_lowercase().contains(needle)
        || node
            .badge
            .as_deref()
            .is_some_and(|b| b.to_ascii_lowercase().contains(needle))
}
