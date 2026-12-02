use crate::app::command::{AppCommand, ConnectField};
use crate::app::connect_state::PasswordState;
use crate::app::state::ActiveOverlay;
use crate::app::vault_ops::PendingVaultOp;
use crate::app::ZBaseApp;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use zbase_core::{AuthMode, ConnectionProfile, EnvTier, FileSecretVault};
use zero_ui::{run_headless_smoke_test, AppEvent, UiContext, ZTheme};

fn temp_dir(prefix: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("{prefix}_{nanos}"))
}

fn new_isolated_app(root: &std::path::Path) -> (ZBaseApp, UiContext) {
    let mut app = ZBaseApp::new();
    app.profiles_path = root.join("connections.json");
    app.vault_path = root.join("secrets.vault");
    let mut ctx = UiContext::new(ZTheme::obsidian_dark());
    app.bootstrap(&mut ctx);
    (app, ctx)
}

#[test]
fn remember_password_commands_are_bijective() {
    let cmds = [
        AppCommand::ToggleRememberPassword,
        AppCommand::ClearSavedPassword,
        AppCommand::ToggleQuickConnectRemember,
    ];
    for cmd in cmds {
        assert_eq!(AppCommand::from_id(cmd.to_id()), Some(cmd));
    }
}

#[test]
fn save_with_remember_persists_encrypted_vault_across_restart_and_skips_qc_prompt() {
    let root = temp_dir("zbase_vault_restart");
    {
        let (mut app, mut ctx) = new_isolated_app(&root);
        app.dispatch(AppCommand::NewConnectProfile, &mut ctx);
        app.connect_form.name.value = "Dev ERP".into();
        app.connect_form.host.value = "127.0.0.1".into();
        app.connect_form.database.value = "ERP".into();
        app.connect_form.username.value = "sa".into();
        app.connect_form.password.value = "SuperSecret#99".into();
        app.connect_form.password_state = PasswordState::Edited;
        assert!(app.connect_form.remember_password);

        app.dispatch(AppCommand::SaveConnectProfile, &mut ctx);
        assert!(app.saved_profiles[0].save_password);
        assert_eq!(app.connect_form.password_state, PasswordState::StoredUnchanged);
        assert!(app.connect_form.password.value.is_empty());

        let conn_json = fs::read_to_string(&app.profiles_path).expect("connections.json");
        assert!(!conn_json.contains("SuperSecret#99"));
        let vault_raw = fs::read_to_string(&app.vault_path).expect("secrets.vault");
        assert!(!vault_raw.contains("SuperSecret#99"));
    }

    // Simulate app restart with fresh ZBaseApp pointing at same files.
    let (mut app2, mut ctx2) = new_isolated_app(&root);
    assert_eq!(app2.saved_profiles.len(), 1);
    assert!(app2.saved_profiles[0].save_password);

    app2.dispatch(AppCommand::OpenConnectModal, &mut ctx2);
    app2.dispatch(AppCommand::SelectSavedProfile(0), &mut ctx2);
    assert_eq!(app2.connect_form.password_state, PasswordState::StoredUnchanged);
    assert!(app2.connect_form.remember_password);
    assert_eq!(app2.connect_form.focused_field, ConnectField::Host);

    // Headless render in StoredUnchanged state works cleanly.
    let (nodes, _, _, _) = run_headless_smoke_test(&app2, &ctx2, 1360.0, 840.0);
    assert!(nodes > 20);

    // Show lazily decrypts from vault and switches state to Edited.
    app2.dispatch(AppCommand::ToggleConnectPasswordMask, &mut ctx2);
    assert!(!app2.connect_form.password.password);
    assert_eq!(app2.connect_form.password.value, "SuperSecret#99");
    assert_eq!(app2.connect_form.password_state, PasswordState::Edited);

    // Clear resets to Empty and focuses Password.
    app2.dispatch(AppCommand::SelectSavedProfile(0), &mut ctx2);
    app2.dispatch(AppCommand::ClearSavedPassword, &mut ctx2);
    assert_eq!(app2.connect_form.password_state, PasswordState::Empty);
    assert_eq!(app2.connect_form.focused_field, ConnectField::Password);

    // QuickConnect with saved password dispatches connect directly without password prompt.
    app2.dispatch(AppCommand::ToggleQuickConnect, &mut ctx2);
    app2.dispatch(AppCommand::QuickConnectSelect(0), &mut ctx2);
    assert_eq!(app2.quick_connect.password_prompt, None);
    assert_eq!(app2.overlay, ActiveOverlay::None);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn env_default_host_change_invalidation_duplicate_uncheck_and_delete_hygiene() {
    let root = temp_dir("zbase_vault_hygiene");
    let (mut app, mut ctx) = new_isolated_app(&root);

    // Env-aware default: Dev -> Prod unchecks; manual toggle pins user intent.
    app.dispatch(AppCommand::NewConnectProfile, &mut ctx);
    assert!(app.connect_form.remember_password);
    app.dispatch(AppCommand::SetConnectEnv(EnvTier::Prod), &mut ctx);
    assert!(!app.connect_form.remember_password);
    app.dispatch(AppCommand::SetConnectEnv(EnvTier::Dev), &mut ctx);
    assert!(app.connect_form.remember_password);
    app.dispatch(AppCommand::ToggleRememberPassword, &mut ctx);
    assert!(!app.connect_form.remember_password);
    app.dispatch(AppCommand::SetConnectEnv(EnvTier::Staging), &mut ctx);
    assert!(!app.connect_form.remember_password);

    // Save a profile with password, then test host edit invalidation + duplicate + uncheck + delete.
    app.dispatch(AppCommand::ToggleRememberPassword, &mut ctx);
    app.connect_form.host.value = "10.0.0.1".into();
    app.connect_form.username.value = "sa".into();
    app.connect_form.password.value = "Secret1".into();
    app.connect_form.password_state = PasswordState::Edited;
    app.dispatch(AppCommand::SaveConnectProfile, &mut ctx);
    let id = app.saved_profiles[0].id.clone();

    // Clear session_secrets to simulate fresh load of StoredUnchanged, then edit Host via UI event.
    app.session_secrets.clear();
    app.dispatch(AppCommand::OpenConnectModal, &mut ctx);
    app.dispatch(AppCommand::SelectSavedProfile(0), &mut ctx);
    assert_eq!(app.connect_form.password_state, PasswordState::StoredUnchanged);
    app.dispatch(AppCommand::FocusConnectField(ConnectField::Host), &mut ctx);
    app.handle_connect_modal_event(&AppEvent::TextInput("2".into()), &mut ctx);
    assert_eq!(app.connect_form.password_state, PasswordState::Empty);

    // Duplicate resets password_state and editing_profile_id.
    app.dispatch(AppCommand::SelectSavedProfile(0), &mut ctx);
    app.dispatch(AppCommand::DuplicateConnectProfile, &mut ctx);
    assert_eq!(app.connect_form.password_state, PasswordState::Empty);
    assert!(app.connect_form.password.value.is_empty());

    // Unchecking Remember and saving removes secret from vault.
    app.dispatch(AppCommand::SelectSavedProfile(0), &mut ctx);
    app.dispatch(AppCommand::ToggleRememberPassword, &mut ctx);
    app.dispatch(AppCommand::SaveConnectProfile, &mut ctx);
    assert!(!app.saved_profiles[0].save_password);
    assert_eq!(
        FileSecretVault::new(app.vault_path.clone())
            .get(&id)
            .expect("vault"),
        None
    );

    // Re-save password and verify DeleteSavedProfile removes vault entry.
    app.dispatch(AppCommand::ToggleRememberPassword, &mut ctx);
    app.connect_form.password.value = "Secret2".into();
    app.connect_form.password_state = PasswordState::Edited;
    app.dispatch(AppCommand::SaveConnectProfile, &mut ctx);
    assert!(FileSecretVault::new(app.vault_path.clone()).contains(&id));
    app.dispatch(AppCommand::DeleteSavedProfile(0), &mut ctx);
    assert!(!FileSecretVault::new(app.vault_path.clone()).contains(&id));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn quick_connect_inline_remember_commits_only_on_connected_not_on_failure() {
    let root = temp_dir("zbase_vault_qc_commit");
    let (mut app, mut ctx) = new_isolated_app(&root);

    let p_prod = ConnectionProfile::mssql(
        "ERP Prod",
        "10.0.0.9",
        1433,
        "ERP",
        EnvTier::Prod,
        AuthMode::SqlPassword {
            username: "sa".into(),
        },
        true,
    );
    app.saved_profiles = vec![p_prod.clone()];

    // Failed connect must NOT persist password.
    app.dispatch(AppCommand::ToggleQuickConnect, &mut ctx);
    app.dispatch(AppCommand::QuickConnectSelect(0), &mut ctx);
    assert_eq!(app.quick_connect.password_prompt, Some(0));
    assert!(!app.quick_connect.remember_password);
    app.dispatch(AppCommand::ToggleQuickConnectRemember, &mut ctx);
    assert!(app.quick_connect.remember_password);

    // Render inline prompt with Remember checkbox cleanly.
    let (nodes, _, _, _) = run_headless_smoke_test(&app, &ctx, 1360.0, 840.0);
    assert!(nodes > 20);

    app.quick_connect.password_input.value = "WrongPass".into();
    app.dispatch(AppCommand::SubmitQuickConnectPassword, &mut ctx);
    app.handle_connect_failed_vault("Login failed for user 'sa'");
    assert!(!FileSecretVault::new(app.vault_path.clone()).contains(&p_prod.id));

    // Auth failure on a vault-backed connect reopens QuickConnect password prompt.
    app.saved_profiles[0].save_password = true;
    app.pending_vault_op = Some(PendingVaultOp {
        profile_id: p_prod.id.clone(),
        save_password: true,
        password: Some("OldPass".into()),
        from_vault: true,
    });
    app.handle_connect_failed_vault("Error 18456: Login failed for user 'sa'");
    assert_eq!(app.overlay, ActiveOverlay::QuickConnect);
    assert_eq!(app.quick_connect.password_prompt, Some(0));

    // Successful connect commits pending vault write and updates save_password flag.
    app.pending_vault_op = Some(PendingVaultOp {
        profile_id: p_prod.id.clone(),
        save_password: true,
        password: Some("GoodPass!".into()),
        from_vault: false,
    });
    app.commit_pending_vault_on_connected(&p_prod.id);
    assert!(app.saved_profiles[0].save_password);
    assert_eq!(
        FileSecretVault::new(app.vault_path.clone())
            .get(&p_prod.id)
            .expect("get")
            .as_deref(),
        Some("GoodPass!")
    );

    let _ = fs::remove_dir_all(&root);
}
