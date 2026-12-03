#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented
    )
)]

mod app;
mod engine;
mod platform;
mod ui;

#[cfg(test)]
mod tests;

use app::ZBaseApp;
use zero_ui::{run, run_headless_smoke_test, UiContext, ZTheme};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--smoke-test") {
        let mut app = ZBaseApp::new();
        let mut ctx = UiContext::new(ZTheme::obsidian_dark());
        app.bootstrap(&mut ctx);
        let (nodes, quads, texts, imgs) = run_headless_smoke_test(&app, &ctx, 1360.0, 840.0);
        println!(
            "zbase smoke-test OK: nodes={nodes}, quads={quads}, texts={texts}, images={imgs}, rows={}",
            app.active_row_count()
        );
        if !(nodes > 20 && quads > 5 && texts > 5 && app.active_row_count() > 0) {
            eprintln!("zbase smoke-test failed threshold check");
            std::process::exit(1);
        }
        return;
    }

    let mut app = ZBaseApp::new();
    app.native_dialogs_enabled = true;
    if let Err(err) = run("ZBase — Multi-DB Workbench", 1360, 840, app) {
        eprintln!("Failed to launch zbase: {err}");
        std::process::exit(1);
    }
}
