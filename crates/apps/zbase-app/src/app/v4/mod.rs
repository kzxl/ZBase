pub mod connect_ext;

use super::command::AppCommand;
use super::ZBaseApp;
use zero_ui::UiContext;

impl ZBaseApp {
    pub(crate) fn dispatch_v4_command(&mut self, cmd: AppCommand, ctx: &mut UiContext) {
        match cmd {
            AppCommand::CycleConnectSslMode => {
                self.connect_form.ssl_mode = self.connect_form.ssl_mode.next();
            }
            AppCommand::ToggleSshSection => {
                self.connect_form.ssh.section_open = !self.connect_form.ssh.section_open;
            }
            AppCommand::ToggleSshEnabled => {
                self.connect_form.ssh.enabled = !self.connect_form.ssh.enabled;
                if self.connect_form.ssh.enabled {
                    self.connect_form.ssh.section_open = true;
                }
            }
            AppCommand::CycleSshAuthKind => {
                self.connect_form.ssh.auth_choice = self.connect_form.ssh.auth_choice.next();
            }
            AppCommand::ToggleSshSaveSecret => {
                self.connect_form.ssh.save_secret = !self.connect_form.ssh.save_secret;
            }
            AppCommand::ToggleSshSecretMask => {
                self.connect_form.ssh.secret.password = !self.connect_form.ssh.secret.password;
            }
            _ => {
                let _ = ctx;
            }
        }
    }
}
