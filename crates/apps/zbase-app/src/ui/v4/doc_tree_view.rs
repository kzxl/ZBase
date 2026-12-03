use crate::app::command::AppCommand;
use crate::app::state::QueryTabState;
use crate::app::v4::doc_tree_ops::{build_doc_tree_lines, DocValKind};
use crate::app::ZBaseApp;
use zbase_core::ResultSet;
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_button_primary, z_button_secondary,
    z_empty_state, z_status_pill, z_text_input_state, Color, CursorKind, Element, StatusTone,
    UiContext, ZTheme,
};

fn val_color(kind: DocValKind, t: &ZTheme) -> Color {
    match kind {
        DocValKind::Object | DocValKind::Array => t.text_secondary,
        DocValKind::String => Color::hex(if t.is_dark { 0x4ADE80 } else { 0x15803D }),
        DocValKind::Number => Color::hex(if t.is_dark { 0xFBBF24 } else { 0xB45309 }),
        DocValKind::Bool => Color::hex(if t.is_dark { 0xC084FC } else { 0x7E22CE }),
        DocValKind::Null => t.text_muted,
    }
}

pub fn view_doc_tree(
    rs: &ResultSet,
    active: &QueryTabState,
    ctx: &UiContext,
    app: &ZBaseApp,
) -> Element {
    let t = &ctx.theme;
    let _ = app;
    if rs.row_count() == 0 {
        return z_empty_state("No Documents", "Query returned 0 documents.", None, t);
    }

    let (lines, docs) = build_doc_tree_lines(rs, &active.doc_tree, 200);
    let toolbar = row()
        .w_full()
        .h(32.0)
        .px(8.0)
        .gap(6.0)
        .items_center()
        .rounded(6.0)
        .bg(t.bg_card)
        .border(1.0, t.border_subtle)
        .child(z_status_pill(
            &format!("{} doc(s)", docs.len()),
            StatusTone::Info,
            t,
        ))
        .child(box_el().w(200.0).child(z_text_input_state(
            &active.doc_tree.filter,
            "Filter key or value...",
            AppCommand::FocusDocTreeFilter.to_id(),
            t,
        )))
        .child(z_button_ghost(
            "Expand All",
            AppCommand::DocTreeExpandAll(true).to_id(),
            t,
        ))
        .child(z_button_ghost(
            "Collapse All",
            AppCommand::DocTreeExpandAll(false).to_id(),
            t,
        ))
        .child(spacer())
        .child(z_button_primary(
            "Edit Document",
            AppCommand::EditSelectedDocument.to_id(),
            t,
        ));

    if lines.is_empty() {
        return col()
            .w_full()
            .flex_1()
            .gap(6.0)
            .child(toolbar)
            .child(z_empty_state(
                "No Matching Fields",
                "Clear the tree filter to view documents.",
                Some(("Expand All", AppCommand::DocTreeExpandAll(true).to_id())),
                t,
            ));
    }

    let mut tree_col = col()
        .w_full()
        .flex_1()
        .min_h(0.0)
        .p(8.0)
        .gap(2.0)
        .rounded(6.0)
        .bg(t.bg_input)
        .border(1.0, t.border_subtle)
        .clip();

    for (vis_idx, line) in lines.iter().take(240).enumerate() {
        let indent = (line.depth as f32) * 16.0;
        let chevron = if line.expandable {
            if line.expanded { "v" } else { ">" }
        } else {
            "·"
        };
        let mut line_row = row()
            .w_full()
            .h(20.0)
            .px(4.0)
            .gap(6.0)
            .items_center()
            .rounded(3.0)
            .hover_bg(t.bg_hover)
            .cursor(CursorKind::Pointer)
            .on_click(AppCommand::DocTreeToggleNode(vis_idx).to_id());

        if indent > 0.0 {
            line_row = line_row.child(box_el().w(indent).h(1.0).no_shrink());
        }
        line_row = line_row.child(
            text(chevron)
                .w(12.0)
                .font_size(11.0)
                .mono()
                .color(if line.expandable {
                    t.primary_accent
                } else {
                    t.text_muted
                }),
        );
        if let Some(ref k) = line.key {
            let key_col = if line.depth == 0 {
                t.primary_accent
            } else {
                Color::hex(if t.is_dark { 0x60A5FA } else { 0x1D4ED8 })
            };
            line_row = line_row.child(
                text(format!("{k}:"))
                    .font_size(11.5)
                    .mono()
                    .when(line.depth == 0, |el| el.bold())
                    .color(key_col),
            );
        }
        line_row = line_row.child(
            text(&line.summary)
                .font_size(11.5)
                .mono()
                .truncate()
                .flex_1()
                .color(val_color(line.kind, t)),
        );
        tree_col = tree_col.child(line_row);
    }

    if lines.len() > 240 {
        tree_col = tree_col.child(
            text(format!(
                "... showing first 240 tree lines of {} (use filter to narrow).",
                lines.len()
            ))
            .font_size(10.5)
            .color(t.text_muted),
        );
    }

    let _ = z_button_secondary;
    col().w_full().flex_1().min_h(0.0).gap(6.0).child(toolbar).child(tree_col)
}
