use crate::app::command::AppCommand;
use crate::app::state::SessionState;
use crate::app::ZBaseApp;
use zbase_core::EnvTier;
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_button_secondary, z_icon, z_status_pill,
    z_toggle_button, z_window_titlebar, ActionId, Color, CursorKind, Element, StatusTone,
    UiContext, ZIcon, ZTheme,
};

pub fn view_titlebar(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let s = app.tr();

    let (env_label, env_tone) = match &app.session_state {
        SessionState::Ready { label, env } => {
            let tone = match env {
                EnvTier::Dev => StatusTone::Success,
                EnvTier::Staging => StatusTone::Warning,
                EnvTier::Prod => StatusTone::Danger,
            };
            (label.as_str(), tone)
        }
        SessionState::Connecting { label } => (label.as_str(), StatusTone::Info),
        SessionState::Disconnected => ("Disconnected", StatusTone::Neutral),
        SessionState::Error(_) => ("Error", StatusTone::Danger),
    };

    let db_opts: Vec<(&str, ActionId)> = app
        .available_databases
        .iter()
        .enumerate()
        .map(|(i, db)| (db.as_str(), AppCommand::SelectDatabase(i).to_id()))
        .collect();

    let pill_label = cap_toolbar_label(env_label, 28);
    let mut toolbar = row()
        .w_full()
        .h(38.0)
        .px(12.0)
        .gap(8.0)
        .items_center()
        .bg(t.bg_card)
        .border_bottom(1.0, t.border_subtle)
        .child(
            row()
                .gap(4.0)
                .px(4.0)
                .py(2.0)
                .rounded(6.0)
                .items_center()
                .no_shrink()
                .hover_bg(t.bg_hover)
                .active_bg(t.bg_active)
                .cursor(CursorKind::Pointer)
                .on_click(AppCommand::ToggleQuickConnect.to_id())
                .child(z_status_pill(&pill_label, env_tone, t))
                .child(z_icon(ZIcon::ChevronDown, 10.0, t.text_muted)),
        );

    if !db_opts.is_empty() {
        toolbar = toolbar.child(render_db_picker(
            &app.active_db,
            app.db_picker_open,
            &db_opts,
            t,
        ));
    }

    let v3 = app.tr_v3();
    let ro_locked = app.v2.v3.read_only_lock;
    let ext = app.tr_ext();
    let toolbar = toolbar
        .child(z_button_secondary(
            s.connect,
            AppCommand::OpenConnectModal.to_id(),
            t,
        ))
        .child(z_toggle_button(
            if ro_locked {
                v3.read_only_lock
            } else {
                v3.read_only_unlocked
            },
            ro_locked,
            AppCommand::ToggleReadOnlyLock.to_id(),
            t,
        ))
        .child(spacer())
        .child(z_button_secondary(
            s.quick_search,
            AppCommand::ToggleQuickSearch.to_id(),
            t,
        ))
        .child(render_tools_menu(
            app.tools_menu_open,
            &[
                (v3.er_diagram, None, AppCommand::OpenErDiagramModal.to_id()),
                (ext.schema_diff, None, AppCommand::OpenSchemaDiffModal.to_id()),
                ("Table Data Diff", None, AppCommand::OpenDataDiffModal.to_id()),
                (ext.import_data, None, AppCommand::OpenImportDataModal.to_id()),
                (
                    "Command Palette",
                    Some("Ctrl+Shift+P"),
                    AppCommand::ToggleCommandPalette.to_id(),
                ),
            ],
            t,
        ))
        .child(box_el().w(1.0).h(18.0).bg(t.border_subtle).no_shrink())
        .child(z_button_ghost(
            s.settings,
            AppCommand::ToggleSettingsModal.to_id(),
            t,
        ))
        .child(z_button_ghost(
            if t.is_dark { s.theme_light } else { s.theme_dark },
            AppCommand::ToggleTheme.to_id(),
            t,
        ));

    col()
        .w_full()
        .child(z_window_titlebar(
            s.app_title,
            AppCommand::WindowDrag.to_id(),
            AppCommand::WindowMinimize.to_id(),
            AppCommand::WindowMaximize.to_id(),
            AppCommand::WindowClose.to_id(),
            ctx.maximized,
            t,
        ))
        .child(toolbar)
}

fn cap_toolbar_label(raw: &str, max_chars: usize) -> String {
    if raw.chars().count() <= max_chars {
        raw.to_string()
    } else {
        let keep = max_chars.saturating_sub(3);
        let head: String = raw.chars().take(keep).collect();
        format!("{head}...")
    }
}

fn render_db_picker(
    active_db: &str,
    expanded: bool,
    options: &[(&str, ActionId)],
    t: &ZTheme,
) -> Element {
    let mut wrap = col().w(168.0).no_shrink().child(
        row()
            .w_full()
            .h(28.0)
            .px(8.0)
            .gap(6.0)
            .rounded(6.0)
            .bg(t.bg_input)
            .hover_bg(t.bg_hover)
            .active_bg(t.bg_active)
            .cursor(CursorKind::Pointer)
            .border(
                1.0,
                if expanded {
                    t.primary_accent
                } else {
                    t.border_default
                },
            )
            .items_center()
            .clip()
            .on_click(AppCommand::ToggleDbPicker.to_id())
            .child(
                text(active_db)
                    .font_size(12.0)
                    .flex_1()
                    .min_w(0.0)
                    .h(16.0)
                    .truncate()
                    .color(t.text_primary),
            )
            .child(box_el().no_shrink().child(z_icon(
                if expanded {
                    ZIcon::ChevronUp
                } else {
                    ZIcon::ChevronDown
                },
                10.0,
                t.text_muted,
            ))),
    );

    if expanded {
        const MAX_DB_PICKER_ITEMS: usize = 16;
        let overflow = options.len() > MAX_DB_PICKER_ITEMS;
        let cap = if overflow {
            MAX_DB_PICKER_ITEMS - 1
        } else {
            options.len()
        };
        let mut shown: Vec<(&str, ActionId)> = options.iter().take(cap).copied().collect();
        if overflow {
            if let Some(pos) = options.iter().position(|(n, _)| *n == active_db) {
                if pos >= cap && !shown.is_empty() {
                    let last = shown.len() - 1;
                    shown[last] = options[pos];
                }
            }
        }
        let row_count = (shown.len() + usize::from(overflow)).max(1);
        let mut menu = col()
            .absolute()
            .top(32.0)
            .left(0.0)
            .w(240.0)
            .h(dropdown_menu_height(row_count, 26.0, 2.0))
            .p(4.0)
            .gap(2.0)
            .rounded(6.0)
            .bg(t.bg_card)
            .border(1.0, t.border_default)
            .elevation_overlay(t.is_dark)
            .clip()
            .stop_pointer()
            .portal()
            .z_index(40);
        for (opt, action) in shown {
            let selected = opt == active_db;
            menu = menu.child(
                row()
                    .w_full()
                    .h(26.0)
                    .no_shrink()
                    .px(8.0)
                    .rounded(4.0)
                    .bg(if selected {
                        t.selection_bg
                    } else {
                        Color::TRANSPARENT
                    })
                    .hover_bg(t.bg_hover)
                    .items_center()
                    .clip()
                    .cursor(CursorKind::Pointer)
                    .on_click(action)
                    .child(
                        text(opt)
                            .font_size(12.0)
                            .flex_1()
                            .min_w(0.0)
                            .h(16.0)
                            .truncate()
                            .color(if selected {
                                t.primary_accent
                            } else {
                                t.text_primary
                            }),
                    ),
            );
        }
        if overflow {
            menu = menu.child(
                row()
                    .w_full()
                    .h(26.0)
                    .no_shrink()
                    .px(8.0)
                    .items_center()
                    .clip()
                    .child(
                        text(format!("+{} more...", options.len() - cap))
                            .font_size(11.0)
                            .color(t.text_muted),
                    ),
            );
        }
        wrap = wrap.child(menu);
    }

    wrap
}

fn dropdown_menu_height(rows: usize, row_h: f32, gap: f32) -> f32 {
    (rows as f32) * row_h + (rows.saturating_sub(1) as f32) * gap + 10.0
}

fn render_tools_menu(
    expanded: bool,
    items: &[(&str, Option<&str>, ActionId)],
    t: &ZTheme,
) -> Element {
    let mut wrap = col().no_shrink().child(
        row()
            .h(28.0)
            .px(8.0)
            .gap(5.0)
            .rounded(6.0)
            .bg(t.bg_input)
            .hover_bg(t.bg_hover)
            .active_bg(t.bg_active)
            .cursor(CursorKind::Pointer)
            .border(
                1.0,
                if expanded {
                    t.primary_accent
                } else {
                    t.border_default
                },
            )
            .items_center()
            .on_click(AppCommand::ToggleToolsMenu.to_id())
            .child(text("Tools").font_size(12.0).color(t.text_primary))
            .child(box_el().no_shrink().child(z_icon(
                if expanded {
                    ZIcon::ChevronUp
                } else {
                    ZIcon::ChevronDown
                },
                10.0,
                t.text_muted,
            ))),
    );

    if expanded {
        let mut menu = col()
            .absolute()
            .top(32.0)
            .right(0.0)
            .w(216.0)
            .h(dropdown_menu_height(items.len(), 28.0, 2.0))
            .p(4.0)
            .gap(2.0)
            .rounded(6.0)
            .bg(t.bg_card)
            .border(1.0, t.border_default)
            .elevation_overlay(t.is_dark)
            .clip()
            .stop_pointer()
            .portal()
            .z_index(45);
        for (label, shortcut, action) in items {
            let mut item_row = row()
                .w_full()
                .h(28.0)
                .no_shrink()
                .px(8.0)
                .gap(8.0)
                .rounded(4.0)
                .hover_bg(t.bg_hover)
                .items_center()
                .clip()
                .cursor(CursorKind::Pointer)
                .on_click(*action)
                .child(
                    text(*label)
                        .font_size(12.0)
                        .flex_1()
                        .min_w(0.0)
                        .h(16.0)
                        .truncate()
                        .color(t.text_primary),
                );
            if let Some(sc) = shortcut {
                item_row = item_row.child(
                    text(*sc)
                        .font_size(10.5)
                        .mono()
                        .no_shrink()
                        .color(t.text_muted),
                );
            }
            menu = menu.child(item_row);
        }
        wrap = wrap.child(menu);
    }

    wrap
}
