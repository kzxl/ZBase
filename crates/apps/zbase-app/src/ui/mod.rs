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
mod workspace;

use crate::app::command::AppCommand;
use crate::app::state::ActiveOverlay;
use crate::app::ZBaseApp;
use zero_ui::{col, row, z_splitter_v, z_toast, Element, UiContext};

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
                }),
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
    }

    if app.v2.context_menu.is_some() {
        root = root.child(context_menu::view_context_menu(app, ctx));
    }

    if let Some(ref notice) = app.notice {
        root = root.child(
            z_toast(
                "ZBase",
                &notice.message,
                notice.tone,
                Some(AppCommand::DismissNotice.to_id()),
                t,
            )
            .absolute()
            .right(14.0)
            .bottom(36.0)
            .portal(),
        );
    }

    root
}
