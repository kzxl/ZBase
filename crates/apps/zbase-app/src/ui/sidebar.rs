use crate::app::command::AppCommand;
use crate::app::ZBaseApp;
use std::collections::HashMap;
use zero_ui::{col, row, text, z_badge, z_tree_view, Element, TreeNodeItem, UiContext};

pub fn view_sidebar(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let s = app.tr();

    let mut folder_expanded: HashMap<&str, bool> = HashMap::new();
    for item in &app.explorer {
        if item.node.parent_id.is_none() {
            folder_expanded.insert(item.node.id.as_str(), item.expanded);
        }
    }

    let mut tree_items: Vec<TreeNodeItem<'_>> = Vec::new();
    for (idx, item) in app.explorer.iter().enumerate() {
        if let Some(ref pid) = item.node.parent_id {
            if !folder_expanded.get(pid.as_str()).copied().unwrap_or(true) {
                continue;
            }
        }
        tree_items.push(TreeNodeItem {
            label: &item.node.label,
            depth: item.depth,
            expanded: item.expanded,
            has_children: item.node.has_children,
            selected: app.selected_node == Some(idx),
            badge: item.node.badge.as_deref(),
            toggle_action: if item.node.has_children {
                Some(AppCommand::ToggleTreeFolder(idx).to_id())
            } else {
                None
            },
            select_action: AppCommand::SelectTreeNode(idx).to_id(),
        });
    }

    col()
        .w(app.sidebar_width)
        .h_full()
        .no_shrink()
        .bg(t.bg_card)
        .p(10.0)
        .gap(8.0)
        .child(
            row()
                .w_full()
                .justify_between()
                .items_center()
                .child(text(s.explorer).font_size(12.5).bold().color(t.text_primary))
                .child(z_badge("MSSQL+SQLite", t.selection_bg, t.primary_accent)),
        )
        .child(z_tree_view(&tree_items, t))
}
