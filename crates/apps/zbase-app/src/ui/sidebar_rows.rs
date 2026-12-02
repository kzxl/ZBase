use crate::app::command::AppCommand;
use crate::app::state::ExplorerItem;
use crate::app::ZBaseApp;
use zbase_core::CatalogNodeKind;
use zero_ui::{box_el, row, text, z_icon, Color, CursorKind, Element, ZIcon, ZTheme};

pub(super) fn render_selected_quick_actions(app: &ZBaseApp, t: &ZTheme) -> Option<Element> {
    let item = app.selected_node.and_then(|i| app.explorer.get(i))?;
    item.node.parent_id.as_ref()?;
    let mut qa = row().w_full().h(24.0).gap(4.0).items_center();
    if matches!(item.node.kind, CatalogNodeKind::Table | CatalogNodeKind::View) {
        qa = qa
            .child(quick_action_btn(
                "TOP 100",
                AppCommand::ExplorerQuickSelect.to_id(),
                t,
            ))
            .child(quick_action_btn(
                "COUNT",
                AppCommand::ExplorerQuickCount.to_id(),
                t,
            ))
            .child(quick_action_btn(
                "Copy",
                AppCommand::ExplorerQuickCopyName.to_id(),
                t,
            ));
    } else if matches!(
        item.node.kind,
        CatalogNodeKind::Procedure | CatalogNodeKind::Function | CatalogNodeKind::Trigger
    ) {
        qa = qa
            .child(quick_action_btn(
                "Source",
                AppCommand::ExplorerQuickOpenSource.to_id(),
                t,
            ))
            .child(quick_action_btn(
                "Copy",
                AppCommand::ExplorerQuickCopyName.to_id(),
                t,
            ));
    } else {
        return None;
    }
    Some(qa)
}

fn quick_action_btn(label: &str, action: u64, t: &ZTheme) -> Element {
    box_el()
        .flex_1()
        .h(22.0)
        .px(4.0)
        .rounded(4.0)
        .bg(t.bg_input)
        .border(1.0, t.border_subtle)
        .hover_bg(t.bg_hover)
        .active_bg(t.bg_active)
        .items_center()
        .justify_center()
        .cursor(CursorKind::Pointer)
        .on_click(action)
        .child(
            text(label)
                .font_size(10.0)
                .bold()
                .color(t.text_secondary),
        )
}

pub(super) fn render_folder_row(
    idx: usize,
    item: &ExplorerItem,
    filtering: bool,
    t: &ZTheme,
) -> Element {
    let expanded = if filtering { true } else { item.expanded };
    let count_badge = if filtering {
        format!("{}/{}", item.matched_count, item.child_count)
    } else {
        item.child_count.to_string()
    };

    row()
        .w_full()
        .h(26.0)
        .px(4.0)
        .gap(5.0)
        .rounded(4.0)
        .clip()
        .hover_bg(t.bg_hover)
        .active_bg(t.bg_active)
        .cursor(CursorKind::Pointer)
        .items_center()
        .on_click(AppCommand::ToggleTreeFolder(idx).to_id())
        .child(box_el().no_shrink().child(z_icon(
            if expanded {
                ZIcon::ChevronDown
            } else {
                ZIcon::ChevronRight
            },
            10.5,
            t.text_muted,
        )))
        .child(box_el().no_shrink().child(z_icon(ZIcon::Folder, 12.0, t.primary_accent)))
        .child(
            text(&item.node.label)
                .font_size(11.5)
                .bold()
                .flex_1()
                .min_w(0.0)
                .h(16.0)
                .truncate()
                .color(t.text_secondary),
        )
        .child(
            box_el()
                .px(5.0)
                .py(1.0)
                .rounded(4.0)
                .no_shrink()
                .bg(t.bg_input)
                .child(text(count_badge).font_size(10.0).mono().color(t.text_muted)),
        )
}

pub(super) fn render_leaf_row(
    idx: usize,
    item: &ExplorerItem,
    selected: bool,
    show_schema: bool,
    t: &ZTheme,
) -> Element {
    let (tag, fg, bg) = kind_pill_style(item.node.kind, t);
    let mut r = row()
        .w_full()
        .h(26.0)
        .px(4.0)
        .gap(5.0)
        .rounded(4.0)
        .clip()
        .bg(if selected { t.selection_bg } else { Color::TRANSPARENT })
        .hover_bg(t.bg_hover)
        .active_bg(t.bg_active)
        .cursor(CursorKind::Pointer)
        .items_center()
        .on_click(AppCommand::SelectTreeNode(idx).to_id())
        .child(
            box_el()
                .w(2.0)
                .h(14.0)
                .rounded(1.0)
                .no_shrink()
                .bg(if selected { t.primary_accent } else { Color::TRANSPARENT }),
        )
        .when(item.depth > 0, |el| {
            el.child(box_el().w((item.depth as f32) * 8.0).no_shrink())
        })
        .child(
            box_el()
                .w(22.0)
                .h(16.0)
                .rounded(3.0)
                .bg(bg)
                .items_center()
                .justify_center()
                .no_shrink()
                .child(text(tag).font_size(9.5).bold().mono().color(fg)),
        )
        .child(
            text(&item.node.label)
                .font_size(12.0)
                .flex_1()
                .min_w(0.0)
                .h(16.0)
                .truncate()
                .when(selected, |el| el.bold().color(t.primary_accent))
                .when(!selected, |el| el.color(t.text_primary)),
        );

    if show_schema {
        if let Some(badge) = item.node.badge.as_deref() {
            r = r.child(
                text(badge)
                    .font_size(10.0)
                    .mono()
                    .h(14.0)
                    .no_shrink()
                    .color(t.text_muted),
            );
        }
    }
    r
}

fn kind_pill_style(kind: CatalogNodeKind, t: &ZTheme) -> (&'static str, Color, Color) {
    match kind {
        CatalogNodeKind::Table => ("T", t.primary_accent, t.primary_accent.with_alpha(0.14)),
        CatalogNodeKind::View => ("V", t.text_primary, t.bg_hover),
        CatalogNodeKind::Procedure => ("SP", t.success, t.success.with_alpha(0.14)),
        CatalogNodeKind::Function => ("FN", t.warning, t.warning.with_alpha(0.14)),
        CatalogNodeKind::Trigger => ("TR", t.danger, t.danger.with_alpha(0.14)),
        CatalogNodeKind::Database | CatalogNodeKind::Schema | CatalogNodeKind::Folder => {
            ("DB", t.text_muted, t.bg_input)
        }
    }
}
