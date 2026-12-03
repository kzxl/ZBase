use crate::app::command::{AppCommand, DrawerKind};
use crate::app::ZBaseApp;
use zbase_core::AiTaskKind;
use zero_ui::{
    box_el, col, row, spacer, text, z_button_ghost, z_button_primary, z_button_secondary,
    z_empty_state, z_error_state, z_skeleton_rows, z_status_pill, z_text_input_state,
    z_toggle_button, Element, StatusTone, UiContext,
};

pub fn view_ai_drawer(app: &ZBaseApp, ctx: &UiContext) -> Element {
    let t = &ctx.theme;
    let ai = &app.v2.v4.ai;

    let mut root = col()
        .w_full()
        .flex_1()
        .min_h(0.0)
        .gap(8.0)
        .child(
            row()
                .w_full()
                .items_center()
                .justify_between()
                .child(
                    text("AI SQL Assistant")
                        .font_size(13.0)
                        .bold()
                        .color(t.text_primary),
                )
                .child(
                    row()
                        .gap(4.0)
                        .items_center()
                        .child(z_toggle_button(
                            "Config",
                            ai.config_open,
                            AppCommand::AiToggleConfig.to_id(),
                            t,
                        ))
                        .child(z_button_ghost(
                            "Close",
                            AppCommand::ToggleRightDrawer(DrawerKind::AiAssistant).to_id(),
                            t,
                        )),
                ),
        )
        .child(
            row()
                .w_full()
                .gap(4.0)
                .items_center()
                .child(z_status_pill(ai.provider.as_str(), StatusTone::Info, t))
                .child(
                    text(&ai.model.value)
                        .font_size(11.0)
                        .mono()
                        .flex_1()
                        .truncate()
                        .color(t.text_secondary),
                ),
        );

    if ai.config_open {
        let mut cfg_box = col()
            .w_full()
            .p(8.0)
            .gap(6.0)
            .rounded(6.0)
            .bg(t.bg_input)
            .border(1.0, t.border_subtle)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(text("Provider").font_size(11.0).color(t.text_secondary))
                    .child(z_button_secondary(
                        ai.provider.as_str(),
                        AppCommand::AiCycleProvider.to_id(),
                        t,
                    )),
            )
            .child(text("Endpoint URL").font_size(10.5).color(t.text_muted))
            .child(z_text_input_state(
                &ai.endpoint,
                "http://127.0.0.1:11434",
                AppCommand::AiFocusEndpoint.to_id(),
                t,
            ))
            .child(text("Model").font_size(10.5).color(t.text_muted))
            .child(z_text_input_state(
                &ai.model,
                "qwen2.5-coder:7b",
                AppCommand::AiFocusModel.to_id(),
                t,
            ))
            .child(
                row()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(text("API Key (Vault)").font_size(10.5).color(t.text_muted))
                    .when(ai.has_saved_key, |r| {
                        r.child(z_status_pill("Saved", StatusTone::Success, t))
                    }),
            )
            .child(
                row()
                    .w_full()
                    .gap(6.0)
                    .items_center()
                    .child(box_el().flex_1().min_w(0.0).child(z_text_input_state(
                        &ai.api_key,
                        if ai.has_saved_key {
                            "•••••• (stored in vault)"
                        } else {
                            "optional for Ollama, BYOK key"
                        },
                        AppCommand::AiFocusApiKey.to_id(),
                        t,
                    )))
                    .child(z_button_secondary(
                        "Save",
                        AppCommand::AiSaveApiKey.to_id(),
                        t,
                    )),
            );
        cfg_box = cfg_box.child(
            text("Only table/column metadata is sent; table rows stay local.")
                .font_size(10.0)
                .color(t.text_muted),
        );
        root = root.child(cfg_box);
    }

    let task_bar = row()
        .w_full()
        .gap(4.0)
        .items_center()
        .child(z_toggle_button(
            AiTaskKind::GenerateSql.label(),
            ai.task == AiTaskKind::GenerateSql,
            AppCommand::AiSetTask(AiTaskKind::GenerateSql).to_id(),
            t,
        ))
        .child(z_toggle_button(
            AiTaskKind::FixError.label(),
            ai.task == AiTaskKind::FixError,
            AppCommand::AiSetTask(AiTaskKind::FixError).to_id(),
            t,
        ))
        .child(z_toggle_button(
            AiTaskKind::AdvisePlan.label(),
            ai.task == AiTaskKind::AdvisePlan,
            AppCommand::AiSetTask(AiTaskKind::AdvisePlan).to_id(),
            t,
        ));

    let prompt_bar = row()
        .w_full()
        .gap(6.0)
        .items_center()
        .child(box_el().flex_1().min_w(0.0).child(z_text_input_state(
            &ai.prompt,
            "Ask AI (e.g. top 10 customers by spend)...",
            AppCommand::AiFocusPrompt.to_id(),
            t,
        )))
        .child(z_button_primary(
            if ai.loading { "..." } else { "Ask AI" },
            AppCommand::AiSendPrompt.to_id(),
            t,
        ));

    root = root.child(task_bar).child(prompt_bar);

    let result_box = if ai.loading {
        z_skeleton_rows(5, t)
    } else if let Some(ref err) = ai.error {
        z_error_state(
            "AI Request Failed",
            err,
            Some(("Retry", AppCommand::AiSendPrompt.to_id())),
            t,
        )
    } else if ai.reply.trim().is_empty() {
        z_empty_state(
            "Ready",
            "Select Generate, Fix Error, or Plan Advice and send your prompt.",
            None,
            t,
        )
    } else {
        col()
            .w_full()
            .flex_1()
            .min_h(0.0)
            .p(8.0)
            .gap(6.0)
            .rounded(6.0)
            .bg(t.bg_input)
            .border(1.0, t.border_subtle)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .child(text("Response").font_size(11.0).bold().color(t.text_secondary))
                    .child(spacer())
                    .child(z_button_primary(
                        "Insert SQL",
                        AppCommand::AiInsertSqlToTab.to_id(),
                        t,
                    )),
            )
            .child(
                text(&ai.reply)
                    .font_size(11.5)
                    .mono()
                    .color(t.text_primary),
            )
    };

    root.child(result_box)
}
