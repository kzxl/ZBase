pub(crate) mod activity_rail;
pub(crate) mod connect_modal;
mod cell_inspector;
mod command_palette;
mod context_menu;
mod drawer;
mod find_bar;
mod history_modal;
mod import_modal;
mod monitor_drawer;
mod plan_view;
mod quick_connect;
mod quick_search;
pub(crate) mod result_grid;
mod schema_diff_modal;
mod settings_modal;
mod sidebar;
mod sidebar_rows;
mod snippets_modal;
pub(crate) mod sql_editor;
mod sql_file_modal;
mod statusbar;
mod titlebar;
mod v3;
mod v4;
mod workspace;
mod workspace_bars;

use crate::app::command::AppCommand;
use crate::app::state::{ActiveOverlay, NoticeBanner};
use crate::app::ZBaseApp;
use zero_ui::{
    box_el, col, row, text, z_icon, z_splitter_v, CursorKind, Element, StatusTone, UiContext,
    ZIcon, ZTheme,
};

pub fn view_app(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let mut root = col()
        .fill()
        .bg(t.bg_primary)
        .child(titlebar::view_titlebar(app, ctx))
        .child(
            row()
                .flex_1()
                .w_full()
                .min_h(0.0)
                .child(sidebar::view_sidebar(app, ctx))
                .child(z_splitter_v(AppCommand::SidebarSplit.to_id(), t))
                .child(workspace::view_workspace(app, ctx))
                .when(app.right_drawer.is_open(), |r| {
                    r.child(z_splitter_v(AppCommand::DrawerSplit.to_id(), t))
                        .child(drawer::view_drawer(app, ctx))
                })
                .child(activity_rail::view_activity_rail(app, ctx)),
        )
        .child(statusbar::view_statusbar(app, ctx));

    match app.overlay {
        ActiveOverlay::None => {}
        ActiveOverlay::QuickSearch => {
            root = root.child(quick_search::view_quick_search(app, ctx));
        }
        ActiveOverlay::QuickConnect => {
            root = root.child(quick_connect::view_quick_connect(app, ctx));
        }
        ActiveOverlay::HistoryModal => {
            root = root.child(history_modal::view_history_modal(app, ctx));
        }
        ActiveOverlay::ConnectModal => {
            root = root.child(connect_modal::view_connect_modal(app, ctx));
        }
        ActiveOverlay::SettingsModal => {
            root = root.child(settings_modal::view_settings_modal(app, ctx));
        }
        ActiveOverlay::SnippetsModal => {
            root = root.child(snippets_modal::view_snippets_modal(app, ctx));
        }
        ActiveOverlay::CellInspector => {
            root = root.child(cell_inspector::view_cell_inspector(app, ctx));
        }
        ActiveOverlay::CommandPalette => {
            root = root.child(command_palette::view_command_palette(app, ctx));
        }
        ActiveOverlay::RenameTab | ActiveOverlay::SqlFileModal => {
            root = root.child(sql_file_modal::view_rename_or_file_modal(app, ctx));
        }
        ActiveOverlay::SchemaDiffModal => {
            root = root.child(schema_diff_modal::view_schema_diff_modal(app, ctx));
        }
        ActiveOverlay::ImportDataModal | ActiveOverlay::GridEditModal => {
            root = root.child(import_modal::view_import_or_grid_edit_modal(app, ctx));
        }
        ActiveOverlay::ErDiagramModal => {
            root = root.child(v3::erd_modal::view_er_diagram_modal(app, ctx));
        }
        ActiveOverlay::CodegenModal => {
            root = root.child(v3::codegen_modal::view_codegen_modal(app, ctx));
        }
        ActiveOverlay::SafetyConfirmModal => {
            root = root.child(v3::safety_modal::view_safety_confirm_modal(app, ctx));
        }
        ActiveOverlay::BenchmarkModal => {
            root = root.child(v3::bench_vars::view_benchmark_modal(app, ctx));
        }
        ActiveOverlay::DataDiffModal => {
            root = root.child(v4::data_diff_modal::view_data_diff_modal(app, ctx));
        }
    }

    if app.v2.context_menu.is_some() {
        root = root.child(context_menu::view_context_menu(app, ctx));
    }

    if let Some(ref notice) = app.notice {
        root = root.child(
            render_notice_toast(notice, t)
                .absolute()
                .right(14.0)
                .bottom(36.0)
                .portal(),
        );
    }

    root
}

fn render_notice_toast(notice: &NoticeBanner, t: &ZTheme) -> Element {
    let accent = match notice.tone {
        StatusTone::Neutral => t.border_default,
        StatusTone::Info => t.primary_accent,
        StatusTone::Success => t.success,
        StatusTone::Warning => t.warning,
        StatusTone::Danger => t.danger,
    };
    let wrapped = connect_modal::wrap_status_lines(&notice.message, 46, 4);
    let mut body = col()
        .flex_1()
        .min_w(0.0)
        .gap(2.0)
        .clip()
        .child(text("ZBase").font_size(12.5).bold().color(t.text_primary));
    if wrapped.is_empty() {
        body = body.child(
            text(&notice.message)
                .font_size(11.5)
                .truncate()
                .color(t.text_secondary),
        );
    } else {
        for line in wrapped {
            body = body.child(text(line).font_size(11.5).truncate().color(t.text_secondary));
        }
    }

    row()
        .w(380.0)
        .p(10.0)
        .gap(10.0)
        .rounded(8.0)
        .bg(t.bg_card)
        .border(1.0, accent)
        .elevation_overlay(t.is_dark)
        .z_index(90)
        .items_start()
        .clip()
        .stop_pointer()
        .child(box_el().w(3.0).h(32.0).no_shrink().rounded(1.5).bg(accent))
        .child(body)
        .child(
            box_el()
                .w(20.0)
                .h(20.0)
                .no_shrink()
                .rounded(4.0)
                .hover_bg(t.bg_hover)
                .active_bg(t.bg_active)
                .cursor(CursorKind::Pointer)
                .items_center()
                .justify_center()
                .on_click(AppCommand::DismissNotice.to_id())
                .child(z_icon(ZIcon::Close, 10.0, t.text_muted)),
        )
}
