use super::tags_v4::*;
use super::{AppCommand, ConnectField};
use zero_ui::ActionId;

pub(super) const fn to_id_v4(cmd: AppCommand) -> Option<ActionId> {
    match cmd {
        AppCommand::CycleConnectSslMode => Some(TAG_CYCLE_CONNECT_SSL_MODE),
        AppCommand::ToggleSshSection => Some(TAG_TOGGLE_SSH_SECTION),
        AppCommand::ToggleSshEnabled => Some(TAG_TOGGLE_SSH_ENABLED),
        AppCommand::CycleSshAuthKind => Some(TAG_CYCLE_SSH_AUTH_KIND),
        AppCommand::ToggleSshSaveSecret => Some(TAG_TOGGLE_SSH_SAVE_SECRET),
        AppCommand::ToggleSshSecretMask => Some(TAG_TOGGLE_SSH_SECRET_MASK),
        AppCommand::FocusConnectField(ConnectField::CaCert) => Some(TAG_CONNECT_FIELD_CA_CERT),
        AppCommand::FocusConnectField(ConnectField::SshHost) => Some(TAG_CONNECT_FIELD_SSH_HOST),
        AppCommand::FocusConnectField(ConnectField::SshPort) => Some(TAG_CONNECT_FIELD_SSH_PORT),
        AppCommand::FocusConnectField(ConnectField::SshUser) => Some(TAG_CONNECT_FIELD_SSH_USER),
        AppCommand::FocusConnectField(ConnectField::SshKeyPath) => {
            Some(TAG_CONNECT_FIELD_SSH_KEY_PATH)
        }
        AppCommand::FocusConnectField(ConnectField::SshSecret) => Some(TAG_CONNECT_FIELD_SSH_SECRET),
        _ => None,
    }
}

pub(super) const fn from_id_v4(id: ActionId) -> Option<AppCommand> {
    match id {
        TAG_CYCLE_CONNECT_SSL_MODE => Some(AppCommand::CycleConnectSslMode),
        TAG_TOGGLE_SSH_SECTION => Some(AppCommand::ToggleSshSection),
        TAG_TOGGLE_SSH_ENABLED => Some(AppCommand::ToggleSshEnabled),
        TAG_CYCLE_SSH_AUTH_KIND => Some(AppCommand::CycleSshAuthKind),
        TAG_TOGGLE_SSH_SAVE_SECRET => Some(AppCommand::ToggleSshSaveSecret),
        TAG_TOGGLE_SSH_SECRET_MASK => Some(AppCommand::ToggleSshSecretMask),
        TAG_CONNECT_FIELD_CA_CERT => Some(AppCommand::FocusConnectField(ConnectField::CaCert)),
        TAG_CONNECT_FIELD_SSH_HOST => Some(AppCommand::FocusConnectField(ConnectField::SshHost)),
        TAG_CONNECT_FIELD_SSH_PORT => Some(AppCommand::FocusConnectField(ConnectField::SshPort)),
        TAG_CONNECT_FIELD_SSH_USER => Some(AppCommand::FocusConnectField(ConnectField::SshUser)),
        TAG_CONNECT_FIELD_SSH_KEY_PATH => {
            Some(AppCommand::FocusConnectField(ConnectField::SshKeyPath))
        }
        TAG_CONNECT_FIELD_SSH_SECRET => {
            Some(AppCommand::FocusConnectField(ConnectField::SshSecret))
        }
        _ => None,
    }
}
