use super::state::{compute_explorer_visible_rows, ExplorerItem, ExplorerKindFilter, NoticeBanner};
use super::ZBaseApp;
use std::collections::HashMap;
use zbase_core::{CatalogNode, CatalogNodeKind, DbKind};
use zero_ui::{scroll_offset_from_pointer, Rect, StatusTone, UiContext};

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

    pub(crate) fn refresh_explorer(&mut self) {
        if self.engine.has_worker() {
            self.engine.dispatch_refresh_catalog();
            self.notice = Some(NoticeBanner {
                message: "Refreshing Object Explorer...".into(),
                tone: StatusTone::Info,
            });
        } else {
            let nodes = self.engine.refresh_catalog_sync();
            self.selected_node = None;
            self.rebuild_explorer_nodes(&nodes);
            let total = self.explorer_leaf_total;
            self.notice = Some(NoticeBanner {
                message: format!("Refreshed Object Explorer ({total} objects)"),
                tone: StatusTone::Info,
            });
        }
    }

    fn selected_leaf_info(&self) -> Option<(String, String, CatalogNodeKind)> {
        let idx = self.selected_node?;
        let item = self.explorer.get(idx)?;
        item.node.parent_id.as_ref()?;
        let schema = item
            .node
            .badge
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "dbo".into());
        Some((schema, item.node.label.clone(), item.node.kind))
    }

    pub(crate) fn explorer_quick_select(&mut self) {
        let Some((schema, label, kind)) = self.selected_leaf_info() else {
            return;
        };
        if !matches!(kind, CatalogNodeKind::Table | CatalogNodeKind::View) {
            return;
        }
        let sql = build_preview_query(self.active_db_kind, &schema, &label);
        self.open_or_replace_tab(format!("{label} (Preview)"), sql);
        self.trigger_run_query();
        self.inspect_table(&schema, &label);
    }

    pub(crate) fn browse_selected_table_virtual(&mut self) {
        let Some((schema, label, kind)) = self.selected_leaf_info() else {
            return;
        };
        if !matches!(kind, CatalogNodeKind::Table | CatalogNodeKind::View) {
            return;
        }
        let db_kind = self.active_db_kind;
        let pk_columns = self
            .drawer
            .table_schema
            .as_ref()
            .filter(|t| t.name == label && t.schema == schema)
            .map(|t| {
                t.columns
                    .iter()
                    .filter(|c| c.is_primary_key)
                    .map(|c| c.name.clone())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let spec = zbase_core::RemoteTableSpec {
            schema: schema.clone(),
            table: label.clone(),
            db_kind,
            pk_columns,
        };
        let preview_sql = zbase_core::build_paged_select_sql(&spec, &[], 0, 1000, None, "", None);
        self.open_or_replace_tab(format!("{label} (Virtual)"), preview_sql);
        let tab_idx = self.active_tab;
        if let Some(tab) = self.tabs.get_mut(tab_idx) {
            tab.virtual_source = None;
            tab.virtual_streaming = false;
            tab.exec_state = super::state::QueryExecState::Executing;
        }
        if !self.engine.dispatch_open_virtual_table(tab_idx, spec.clone()) {
            match self.engine.open_virtual_table_sync(spec) {
                Ok(source) => self.apply_virtual_table_opened(tab_idx, source),
                Err(err) => {
                    if let Some(tab) = self.tabs.get_mut(tab_idx) {
                        tab.exec_state = super::state::QueryExecState::Error(err.clone());
                    }
                    self.notice = Some(NoticeBanner {
                        message: err,
                        tone: StatusTone::Danger,
                    });
                }
            }
        }
        self.inspect_table(&schema, &label);
    }

    pub(crate) fn explorer_quick_count(&mut self) {
        let Some((schema, label, kind)) = self.selected_leaf_info() else {
            return;
        };
        if !matches!(kind, CatalogNodeKind::Table | CatalogNodeKind::View) {
            return;
        }
        let sql = match self.active_db_kind {
            DbKind::Mongo => format!("{}.countDocuments({{}});", mongo_coll_expr(&label)),
            DbKind::Sqlite => format!("SELECT COUNT(*) AS TotalRows FROM \"{label}\";"),
            DbKind::Postgres => format!("SELECT COUNT(*) AS TotalRows FROM \"{schema}\".\"{label}\";"),
            DbKind::Mysql => format!("SELECT COUNT(*) AS TotalRows FROM `{schema}`.`{label}`;"),
            DbKind::Mssql => format!("SELECT COUNT(*) AS TotalRows FROM [{schema}].[{label}];"),
        };
        self.open_or_replace_tab(format!("{label} (Count)"), sql);
        self.trigger_run_query();
    }

    pub(crate) fn explorer_quick_copy_name(&mut self) {
        let Some((schema, label, _)) = self.selected_leaf_info() else {
            return;
        };
        let qualified = if self.active_db_kind == DbKind::Mongo || schema == "main" {
            label
        } else {
            format!("[{schema}].[{label}]")
        };
        let _ = zero_ui::clipboard::set_text(&qualified);
        self.notice = Some(NoticeBanner {
            message: format!("Copied {qualified}"),
            tone: StatusTone::Success,
        });
    }

    pub(crate) fn explorer_quick_open_source(&mut self) {
        let Some((schema, label, kind)) = self.selected_leaf_info() else {
            return;
        };
        if matches!(
            kind,
            CatalogNodeKind::Procedure | CatalogNodeKind::Function | CatalogNodeKind::Trigger
        ) {
            self.open_explorer_sp_source(&schema, &label);
        }
    }
}

fn item_matches(node: &CatalogNode, needle: &str) -> bool {
    node.label.to_ascii_lowercase().contains(needle)
        || node
            .badge
            .as_deref()
            .is_some_and(|b| b.to_ascii_lowercase().contains(needle))
}

pub(crate) fn build_preview_query(kind: DbKind, schema: &str, label: &str) -> String {
    match kind {
        DbKind::Mongo => format!("{}.find({{}}).limit(100);", mongo_coll_expr(label)),
        DbKind::Sqlite => format!("SELECT * FROM \"{label}\" LIMIT 100;"),
        DbKind::Postgres => format!("SELECT * FROM \"{schema}\".\"{label}\" LIMIT 100;"),
        DbKind::Mysql => format!("SELECT * FROM `{schema}`.`{label}` LIMIT 100;"),
        DbKind::Mssql => format!("SELECT TOP 100 * FROM [{schema}].[{label}];"),
    }
}

fn mongo_coll_expr(name: &str) -> String {
    let mut bytes = name.bytes();
    let valid_ident = bytes
        .next()
        .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if valid_ident {
        format!("db.{name}")
    } else {
        format!("db.getCollection(\"{}\")", name.replace('"', "\\\""))
    }
}
