use crate::app::command::{AppCommand, ConnectField};
use crate::app::connect_state::PasswordState;
use crate::app::state::ActiveOverlay;
use crate::app::vault_ops::PendingVaultOp;
use crate::app::ZBaseApp;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use zbase_core::{AuthMode, ConnectionProfile, EnvTier, FileSecretVault, RuntimeSecret};
use zero_ui::{run_headless_smoke_test, AppEvent, StatusTone, UiContext, ZTheme};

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
        apply_vault_change: true,
        save_password: true,
        password: Some("OldPass".into()),
        reopen_prompt_on_auth_fail: true,
    });
    app.handle_connect_failed_vault("Error 18456: Login failed for user 'sa'");
    assert_eq!(app.overlay, ActiveOverlay::QuickConnect);
    assert_eq!(app.quick_connect.password_prompt, Some(0));

    // Successful connect commits pending vault write and updates save_password flag.
    app.pending_vault_op = Some(PendingVaultOp {
        profile_id: p_prod.id.clone(),
        apply_vault_change: true,
        save_password: true,
        password: Some("GoodPass!".into()),
        reopen_prompt_on_auth_fail: false,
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

#[test]
fn session_cached_and_revealed_passwords_invalidate_on_host_or_username_change() {
    let root = temp_dir("zbase_probe_binding");
    let (mut app, mut ctx) = new_isolated_app(&root);

    app.dispatch(AppCommand::NewConnectProfile, &mut ctx);
    app.connect_form.host.value = "10.0.0.1".into();
    app.connect_form.username.value = "sa".into();
    app.connect_form.password.value = "Secret1".into();
    app.connect_form.password_state = PasswordState::Edited;
    app.dispatch(AppCommand::SaveConnectProfile, &mut ctx);

    // 1. Cached session secret loaded via SelectSavedProfile must still invalidate on Host edit.
    app.dispatch(AppCommand::OpenConnectModal, &mut ctx);
    app.dispatch(AppCommand::SelectSavedProfile(0), &mut ctx);
    assert_eq!(app.connect_form.password.value, "Secret1");
    app.dispatch(AppCommand::FocusConnectField(ConnectField::Host), &mut ctx);
    app.handle_connect_modal_event(&AppEvent::TextInput("2".into()), &mut ctx);
    assert!(app.connect_form.password.value.is_empty());
    assert!(app.connect_form.password.password);
    assert_eq!(app.connect_form.password_state, PasswordState::Empty);

    // 2. Revealed via Show from StoredUnchanged must still invalidate on Username edit.
    app.session_secrets.clear();
    app.dispatch(AppCommand::SelectSavedProfile(0), &mut ctx);
    app.dispatch(AppCommand::ToggleConnectPasswordMask, &mut ctx);
    assert_eq!(app.connect_form.password.value, "Secret1");
    app.dispatch(AppCommand::FocusConnectField(ConnectField::Username), &mut ctx);
    app.handle_connect_modal_event(&AppEvent::TextInput("2".into()), &mut ctx);
    assert!(app.connect_form.password.value.is_empty());
    assert!(app.connect_form.password.password);
    assert_eq!(app.connect_form.password_state, PasswordState::Empty);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn ephemeral_connect_with_save_on_connect_false_does_not_write_vault() {
    let root = temp_dir("zbase_probe_ephemeral");
    let (mut app, mut ctx) = new_isolated_app(&root);
    app.engine.start_worker(None);

    app.dispatch(AppCommand::NewConnectProfile, &mut ctx);
    app.connect_form.host.value = "127.0.0.1".into();
    app.connect_form.username.value = "sa".into();
    app.connect_form.password.value = "TempPass".into();
    app.connect_form.password_state = PasswordState::Edited;
    assert!(app.connect_form.remember_password);
    app.dispatch(AppCommand::ToggleSaveOnConnect, &mut ctx);
    assert!(!app.connect_form.save_on_connect);

    app.dispatch(AppCommand::SubmitConnect, &mut ctx);
    let id = app
        .pending_vault_op
        .as_ref()
        .expect("pending op")
        .profile_id
        .clone();
    app.commit_pending_vault_on_connected(&id);
    assert!(!FileSecretVault::new(app.vault_path.clone()).contains(&id));
    assert!(app.saved_profiles.is_empty());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn failed_cached_qc_evicts_secret_and_scrolls_filtered_prompt_into_view() {
    let root = temp_dir("zbase_probe_qc_evict");
    let (mut app, mut ctx) = new_isolated_app(&root);

    for i in 0..10 {
        let mut p = ConnectionProfile::mssql(
            format!("Srv {i:02}"),
            format!("10.0.0.{i}"),
            1433,
            "ERP",
            EnvTier::Dev,
            AuthMode::SqlPassword {
                username: "sa".into(),
            },
            true,
        );
        p.id = format!("srv-{i}");
        p.save_password = true;
        app.saved_profiles.push(p);
    }

    // Target is last in sorted order (index 9 > QC_VISIBLE_CAP=7), with stale filter & focused explorer.
    let target_id = app.saved_profiles[9].id.clone();
    app.session_secrets
        .insert(target_id.clone(), RuntimeSecret::with_password("BadPass"));
    app.quick_connect.input.value = "zzz_no_match".into();
    app.explorer_filter.set_focused(true);

    app.dispatch(AppCommand::QuickConnectSelect(9), &mut ctx);
    app.handle_connect_failed_vault("Error 18456: Login failed");

    assert!(!app.session_secrets.contains_key(&target_id));
    assert!(!app.explorer_filter.focused);
    assert!(app.quick_connect.input.value.is_empty());
    assert_eq!(app.overlay, ActiveOverlay::QuickConnect);
    assert_eq!(app.quick_connect.password_prompt, Some(9));
    assert_eq!(app.quick_connect.selected, 9);
    assert!(app.quick_connect.scroll <= 9 && 9 < app.quick_connect.scroll + 7);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn clear_save_uncheck_remember_delete_edited_and_post_connect_preserve_mask_and_hygiene() {
    let root = temp_dir("zbase_probe_hygiene");
    let (mut app, mut ctx) = new_isolated_app(&root);

    app.dispatch(AppCommand::NewConnectProfile, &mut ctx);
    app.connect_form.host.value = "10.0.0.5".into();
    app.connect_form.username.value = "sa".into();
    app.connect_form.password.value = "Initial1".into();
    app.connect_form.password_state = PasswordState::Edited;
    app.dispatch(AppCommand::SaveConnectProfile, &mut ctx);
    let id = app.saved_profiles[0].id.clone();
    assert!(app.connect_form.password.password);

    // Clear + Save removes vault entry, evicts session_secrets, and keeps mask enabled.
    app.dispatch(AppCommand::ClearSavedPassword, &mut ctx);
    assert!(app.connect_form.password.password);
    app.dispatch(AppCommand::SaveConnectProfile, &mut ctx);
    assert!(!FileSecretVault::new(app.vault_path.clone()).contains(&id));
    assert!(!app.session_secrets.contains_key(&id));
    assert!(!app.saved_profiles[0].save_password);

    // Uncheck Remember + Save clears session_secrets too when password empty.
    app.session_secrets
        .insert(id.clone(), RuntimeSecret::with_password("Stale"));
    app.dispatch(AppCommand::ToggleRememberPassword, &mut ctx);
    app.dispatch(AppCommand::SaveConnectProfile, &mut ctx);
    assert!(!app.session_secrets.contains_key(&id));

    // Post-connect commit clears plaintext password from connect_form into StoredUnchanged.
    app.dispatch(AppCommand::ToggleRememberPassword, &mut ctx);
    app.connect_form.password.value = "AfterConn".into();
    app.connect_form.password_state = PasswordState::Edited;
    app.pending_vault_op = Some(PendingVaultOp {
        profile_id: id.clone(),
        apply_vault_change: true,
        save_password: true,
        password: Some("AfterConn".into()),
        reopen_prompt_on_auth_fail: false,
    });
    app.commit_pending_vault_on_connected(&id);
    assert!(app.connect_form.password.value.is_empty());
    assert!(app.connect_form.password.password);
    assert_eq!(app.connect_form.password_state, PasswordState::StoredUnchanged);

    // Deleting currently edited profile resets StoredUnchanged state cleanly.
    app.dispatch(AppCommand::DeleteSavedProfile(0), &mut ctx);
    assert_eq!(app.connect_form.password_state, PasswordState::Empty);
    assert!(app.connect_form.stored_binding.is_none());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn save_error_notice_is_not_clobbered_and_missing_vault_preserves_prod_and_sspi_clears_user() {
    let root = temp_dir("zbase_probe_misc");
    let (mut app, mut ctx) = new_isolated_app(&root);

    // Point vault_path to an existing directory so vault.set() fails -> notice stays Warning.
    fs::create_dir_all(&app.vault_path).expect("dir as vault_path");
    app.dispatch(AppCommand::NewConnectProfile, &mut ctx);
    app.connect_form.host.value = "10.0.0.7".into();
    app.connect_form.username.value = "sa".into();
    app.connect_form.password.value = "Secret!".into();
    app.connect_form.password_state = PasswordState::Edited;
    app.dispatch(AppCommand::SaveConnectProfile, &mut ctx);
    let notice = app.notice.as_ref().expect("notice");
    assert_eq!(notice.tone, StatusTone::Warning);

    // Prod profile with save_password=true retains remember_password=true when vault missing.
    let mut prod = ConnectionProfile::mssql(
        "ProdDB",
        "10.0.0.8",
        1433,
        "DB",
        EnvTier::Prod,
        AuthMode::SqlPassword {
            username: "prod_user".into(),
        },
        true,
    );
    prod.save_password = true;
    let sspi = ConnectionProfile::mssql(
        "WinDB",
        "10.0.0.9",
        1433,
        "DB",
        EnvTier::Dev,
        AuthMode::WindowsIntegrated,
        true,
    );
    app.saved_profiles = vec![prod, sspi];
    app.dispatch(AppCommand::QuickConnectSelect(0), &mut ctx);
    assert_eq!(app.quick_connect.password_prompt, Some(0));
    assert!(app.quick_connect.remember_password);

    // Selecting SSPI profile clears stale username from previous SqlPassword profile.
    app.dispatch(AppCommand::SelectSavedProfile(0), &mut ctx);
    assert_eq!(app.connect_form.username.value, "prod_user");
    app.dispatch(AppCommand::SelectSavedProfile(1), &mut ctx);
    assert!(app.connect_form.username.value.is_empty());

    let _ = fs::remove_dir_all(&root);
}
