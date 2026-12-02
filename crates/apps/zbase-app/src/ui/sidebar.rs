use crate::app::command::AppCommand;
use crate::app::state::{compute_explorer_visible_rows, ExplorerKindFilter, SessionState};
use crate::app::ZBaseApp;
use zbase_core::CatalogNodeKind;
use zero_ui::{
    box_el, col, row, spacer, text, z_badge, z_button_secondary, z_icon, z_skeleton_rows,
    z_text_input_state, Color, CursorKind, Element, UiContext, ZIcon, ZTheme,
};

pub fn view_sidebar(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let s = app.tr();
    let has_text = !app.explorer_filter.value.trim().is_empty();
    let filtering = has_text || app.explorer_kind_filter != ExplorerKindFilter::All;
    let visible_indices = app.visible_explorer_indices();
    let vis_cap = compute_explorer_visible_rows(ctx.window_size.1);
    let max_scroll = visible_indices.len().saturating_sub(vis_cap);
    let start = app.explorer_scroll.min(max_scroll);
    let end = (start + vis_cap).min(visible_indices.len());
    let driver_badge = app.active_db_kind.as_str().to_uppercase();

    let header = row()
        .w_full()
        .justify_between()
        .items_center()
        .gap(4.0)
        .child(
            row()
                .flex_1()
                .min_w(0.0)
                .gap(6.0)
                .items_center()
                .child(
                    text(s.explorer)
                        .font_size(12.0)
                        .bold()
                        .min_w(0.0)
                        .h(16.0)
                        .truncate()
                        .color(t.text_primary),
                )
                .child(z_badge(&driver_badge, t.selection_bg, t.primary_accent)),
        )
        .child(
            row()
                .gap(2.0)
                .items_center()
                .child(header_icon_btn(
                    ZIcon::Plus,
                    AppCommand::ExpandAllFolders.to_id(),
                    t,
                ))
                .child(header_icon_btn(
                    ZIcon::Minus,
                    AppCommand::CollapseAllFolders.to_id(),
                    t,
                )),
        );

    let mut filter_row = row().w_full().gap(4.0).items_center().child(
        col().flex_1().min_w(0.0).child(z_text_input_state(
            &app.explorer_filter,
            s.filter_explorer,
            AppCommand::FocusExplorerFilter.to_id(),
            t,
        )),
    );
    if filtering {
        filter_row = filter_row.child(header_icon_btn(
            ZIcon::Close,
            AppCommand::ClearExplorerFilter.to_id(),
            t,
        ));
    }

    let chips = [
        (s.filter_all, ExplorerKindFilter::All),
        (s.filter_tables, ExplorerKindFilter::Tables),
        (s.filter_views, ExplorerKindFilter::Views),
        (s.filter_sps, ExplorerKindFilter::Procedures),
        (s.filter_fns, ExplorerKindFilter::Functions),
    ];
    let mut chip_row = row().w_full().gap(3.0).items_center();
    for (label, filter_kind) in chips {
        let active = app.explorer_kind_filter == filter_kind;
        chip_row = chip_row.child(
            box_el()
                .h(20.0)
                .px(5.0)
                .rounded(4.0)
                .items_center()
                .justify_center()
                .bg(if active { t.selection_bg } else { t.bg_input })
                .border(1.0, if active { t.primary_accent } else { t.border_subtle })
                .hover_bg(t.bg_hover)
                .cursor(CursorKind::Pointer)
                .on_click(AppCommand::SetExplorerKindFilter(filter_kind).to_id())
                .child(
                    text(label)
                        .font_size(10.5)
                        .when(active, |el| el.bold().color(t.primary_accent))
                        .when(!active, |el| el.color(t.text_secondary)),
                ),
        );
    }

    let body = if matches!(app.session_state, SessionState::Connecting { .. }) {
        col().w_full().flex_1().min_h(0.0).child(z_skeleton_rows(6, t))
    } else if app.explorer.is_empty() {
        col()
            .w_full()
            .flex_1()
            .min_h(0.0)
            .justify_center()
            .items_center()
            .child(text(s.no_objects).font_size(11.5).color(t.text_muted))
    } else if visible_indices.is_empty() {
        col()
            .w_full()
            .flex_1()
            .min_h(0.0)
            .p(10.0)
            .gap(8.0)
            .justify_center()
            .items_center()
            .child(
                text(s.no_matching_objects)
                    .font_size(11.5)
                    .color(t.text_muted),
            )
            .child(z_button_secondary(
                s.clear_filter,
                AppCommand::ClearExplorerFilter.to_id(),
                t,
            ))
    } else {
        let mut list_col = col().flex_1().min_w(0.0).gap(1.0).clip();
        for &idx in &visible_indices[start..end] {
            let item = &app.explorer[idx];
            let selected = app.selected_node == Some(idx);
            let show_schema = app.sidebar_width >= 210.0;
            let row_el = if item.node.parent_id.is_none() {
                render_folder_row(idx, item, filtering, t)
            } else {
                render_leaf_row(idx, item, selected, show_schema, t)
            };
            list_col = list_col.child(row_el);
        }

        let mut tree_wrap = row().w_full().flex_1().min_h(0.0).clip().child(list_col);
        if visible_indices.len() > vis_cap && vis_cap > 0 {
            let total = visible_indices.len();
            let vis_h = (vis_cap as f32 * 26.0).max(64.0);
            let thumb_ratio = (vis_cap as f32 / total as f32).clamp(0.08, 1.0);
            let thumb_h = (vis_h * thumb_ratio).max(18.0);
            let offset_ratio = if max_scroll > 0 {
                start as f32 / max_scroll as f32
            } else {
                0.0
            };
            let thumb_top = (vis_h - thumb_h).max(0.0) * offset_ratio;

            let mut track = col()
                .w(10.0)
                .h_full()
                .no_shrink()
                .p(2.0)
                .bg(t.bg_input)
                .border_left(1.0, t.border_subtle)
                .on_drag(AppCommand::ExplorerScrollTrack.to_id())
                .on_click(AppCommand::ExplorerScrollTrack.to_id())
                .cursor(CursorKind::Pointer);
            if thumb_top > 0.5 {
                track = track.child(box_el().w(6.0).h(thumb_top));
            }
            track = track.child(
                box_el()
                    .w(6.0)
                    .h(thumb_h)
                    .rounded(3.0)
                    .bg(t.border_default),
            );
            tree_wrap = tree_wrap.child(track);
        }
        tree_wrap
    };

    let count_text = if filtering {
        format!(
            "{}/{} {}",
            app.explorer_leaf_visible, app.explorer_leaf_total, s.objects_unit
        )
    } else {
        format!("{} {}", app.explorer_leaf_total, s.objects_unit)
    };
    let mut footer = row()
        .w_full()
        .h(22.0)
        .border_top(1.0, t.border_subtle)
        .items_center()
        .child(text(count_text).font_size(10.5).mono().color(t.text_muted))
        .child(spacer());
    if visible_indices.len() > vis_cap {
        footer = footer.child(
            text(format!("{}-{}/{}", start + 1, end, visible_indices.len()))
                .font_size(10.5)
                .mono()
                .color(t.text_muted),
        );
    }

    col()
        .w(app.sidebar_width)
        .h_full()
        .no_shrink()
        .bg(t.bg_card)
        .p(10.0)
        .gap(6.0)
        .child(header)
        .child(filter_row)
        .child(chip_row)
        .child(body)
        .child(footer)
}

fn header_icon_btn(icon: ZIcon, action: u64, t: &ZTheme) -> Element {
    box_el()
        .w(22.0)
        .h(22.0)
        .rounded(4.0)
        .items_center()
        .justify_center()
        .bg(t.bg_input)
        .hover_bg(t.bg_hover)
        .active_bg(t.bg_active)
        .cursor(CursorKind::Pointer)
        .on_click(action)
        .child(z_icon(icon, 11.0, t.text_secondary))
}

fn render_folder_row(
    idx: usize,
    item: &crate::app::state::ExplorerItem,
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

fn render_leaf_row(
    idx: usize,
    item: &crate::app::state::ExplorerItem,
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
