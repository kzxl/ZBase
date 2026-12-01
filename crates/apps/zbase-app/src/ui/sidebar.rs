use crate::app::command::AppCommand;
use crate::app::ZBaseApp;
use zero_ui::{
    col, row, text, z_badge, z_button_ghost, z_text_input_state, z_tree_view, Element,
    TreeNodeItem, UiContext,
};

pub fn view_sidebar(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let s = app.tr();
    let filtering = !app.explorer_filter.value.trim().is_empty();
    let visible_indices = app.visible_explorer_indices();
    let vis_cap = ((ctx.window_size.1 - 160.0) / 26.0).floor().max(6.0) as usize;
    let start = app
        .explorer_scroll
        .min(visible_indices.len().saturating_sub(vis_cap));

    let mut tree_items: Vec<TreeNodeItem<'_>> = Vec::new();
    for &idx in visible_indices.iter().skip(start).take(vis_cap) {
        let item = &app.explorer[idx];
        tree_items.push(TreeNodeItem {
            label: &item.node.label,
            depth: item.depth,
            expanded: if filtering && item.node.has_children {
                true
            } else {
                item.expanded
            },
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

    let driver_badge = app.active_db_kind.as_str().to_uppercase();
    let mut filter_row = row().w_full().gap(4.0).items_center().child(
        col().flex_1().min_w(0.0).child(z_text_input_state(
            &app.explorer_filter,
            s.filter_explorer,
            AppCommand::FocusExplorerFilter.to_id(),
            t,
        )),
    );
    if filtering {
        filter_row = filter_row.child(z_button_ghost(
            "x",
            AppCommand::ClearExplorerFilter.to_id(),
            t,
        ));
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
                .child(z_badge(&driver_badge, t.selection_bg, t.primary_accent)),
        )
        .child(filter_row)
        .child(z_tree_view(&tree_items, t))
}
