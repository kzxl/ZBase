use crate::app::command::{AppCommand, DrawerKind};
use crate::app::ZBaseApp;
use zbase_core::DbKind;
use zero_ui::{box_el, col, row, text, ActionId, Color, CursorKind, Element, UiContext, ZTheme};

pub const ACTIVITY_RAIL_WIDTH: f32 = 38.0;

pub fn view_activity_rail(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let is_mongo = app.active_db_kind == DbKind::Mongo;

    let mut rail = col()
        .w(ACTIVITY_RAIL_WIDTH)
        .h_full()
        .py(8.0)
        .gap(4.0)
        .items_center()
        .bg(t.bg_card)
        .border_left(1.0, t.border_subtle)
        .no_shrink()
        .child(rail_item(
            "SCH",
            app.right_drawer.matches_kind(DrawerKind::TableSchema),
            AppCommand::ToggleRightDrawer(DrawerKind::TableSchema).to_id(),
            t,
        ))
        .child(rail_item(
            "MON",
            app.right_drawer.matches_kind(DrawerKind::DbaMonitor),
            AppCommand::ToggleRightDrawer(DrawerKind::DbaMonitor).to_id(),
            t,
        ))
        .child(rail_item(
            "AI",
            app.right_drawer.matches_kind(DrawerKind::AiAssistant),
            AppCommand::ToggleRightDrawer(DrawerKind::AiAssistant).to_id(),
            t,
        ));

    if !is_mongo {
        rail = rail
            .child(rail_item(
                "SP",
                app.right_drawer.matches_kind(DrawerKind::SpInspector),
                AppCommand::ToggleRightDrawer(DrawerKind::SpInspector).to_id(),
                t,
            ))
            .child(rail_item(
                "DEP",
                app.right_drawer.matches_kind(DrawerKind::DependencyGraph),
                AppCommand::ToggleRightDrawer(DrawerKind::DependencyGraph).to_id(),
                t,
            ))
            .child(rail_item(
                "GIT",
                app.right_drawer.matches_kind(DrawerKind::GitDiff),
                AppCommand::ToggleRightDrawer(DrawerKind::GitDiff).to_id(),
                t,
            ));
    }

    rail
}

fn rail_item(short_label: &str, active: bool, action: ActionId, t: &ZTheme) -> Element {
    row()
        .w_full()
        .h(36.0)
        .gap(3.0)
        .items_center()
        .cursor(CursorKind::Pointer)
        .hover_bg(t.bg_hover)
        .active_bg(t.bg_active)
        .on_click(action)
        .child(box_el().w(2.0).h(22.0).rounded(1.0).bg(if active {
            t.primary_accent
        } else {
            Color::TRANSPARENT
        }))
        .child(
            box_el()
                .flex_1()
                .h(28.0)
                .rounded(5.0)
                .items_center()
                .justify_center()
                .bg(if active {
                    t.selection_bg
                } else {
                    Color::TRANSPARENT
                })
                .child(
                    text(short_label)
                        .font_size(10.0)
                        .bold()
                        .mono()
                        .color(if active {
                            t.primary_accent
                        } else {
                            t.text_secondary
                        }),
                ),
        )
        .child(box_el().w(3.0))
}
