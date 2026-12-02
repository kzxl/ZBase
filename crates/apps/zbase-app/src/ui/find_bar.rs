use crate::app::command::AppCommand;
use crate::app::ZBaseApp;
use zero_ui::{
    box_el, col, row, text, z_button_ghost, z_button_secondary, z_text_input_state, Element,
    UiContext,
};

pub fn view_find_bar(app: &ZBaseApp, ctx: &UiContext) -> Option<Element> {
    if !app.v2.find_replace.open {
        return None;
    }
    let t = &ctx.theme;
    let s = app.tr_ext();
    let count_label = if app.v2.find_replace.active_match > 0 {
        format!(
            "{}/{} {}",
            app.v2.find_replace.active_match,
            app.v2.find_replace.match_count,
            s.matches_label
        )
    } else {
        format!("{} {}", app.v2.find_replace.match_count, s.matches_label)
    };

    let find_row = row()
        .w_full()
        .gap(6.0)
        .items_center()
        .child(box_el().w(220.0).child(z_text_input_state(
            &app.v2.find_replace.find_input,
            s.find_placeholder,
            AppCommand::FocusFindInput.to_id(),
            t,
        )))
        .child(
            text(&count_label)
                .font_size(11.0)
                .mono()
                .color(t.text_muted),
        )
        .child(z_button_secondary(
            s.find_next,
            AppCommand::FindNextInTab.to_id(),
            t,
        ))
        .child(z_button_ghost(
            "Esc",
            AppCommand::CloseFindReplace.to_id(),
            t,
        ));

    let mut bar = col()
        .w_full()
        .p(6.0)
        .gap(4.0)
        .rounded(6.0)
        .bg(t.bg_card)
        .border(1.0, t.border_subtle)
        .child(find_row);

    if app.v2.find_replace.show_replace {
        let rep_row = row()
            .w_full()
            .gap(6.0)
            .items_center()
            .child(box_el().w(220.0).child(z_text_input_state(
                &app.v2.find_replace.replace_input,
                s.replace_placeholder,
                AppCommand::FocusReplaceInput.to_id(),
                t,
            )))
            .child(z_button_secondary(
                s.replace_one,
                AppCommand::ReplaceOneInTab.to_id(),
                t,
            ))
            .child(z_button_secondary(
                s.replace_all,
                AppCommand::ReplaceAllInTab.to_id(),
                t,
            ));
        bar = bar.child(rep_row);
    }

    Some(bar)
}
