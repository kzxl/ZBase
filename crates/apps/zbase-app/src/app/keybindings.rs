use super::command::AppCommand;
use super::state::ActiveOverlay;
use super::ZBaseApp;
use zero_ui::{KeyCode, KeyModifiers, UiContext};

/// Pure keybinding mapper (`A2` / `A1` invariant: never mutates state).
pub fn map_key_to_command(
    key: KeyCode,
    modifiers: KeyModifiers,
    app: &ZBaseApp,
    _ctx: &UiContext,
) -> Option<AppCommand> {
    if !matches!(app.overlay, ActiveOverlay::None) && key == KeyCode::Escape {
        return Some(AppCommand::CloseOverlay);
    }
    if modifiers.ctrl && modifiers.shift && key == KeyCode::KeyP {
        return Some(AppCommand::ToggleCommandPalette);
    }
    if modifiers.ctrl && key == KeyCode::KeyP {
        return Some(AppCommand::ToggleQuickSearch);
    }
    if modifiers.ctrl && modifiers.shift && key == KeyCode::KeyH {
        return Some(AppCommand::OpenFindReplace(true));
    }
    if modifiers.ctrl && key == KeyCode::KeyH {
        return Some(AppCommand::ToggleHistoryModal);
    }
    if modifiers.ctrl && key == KeyCode::KeyF {
        return Some(AppCommand::OpenFindReplace(false));
    }
    if modifiers.ctrl && key == KeyCode::Slash {
        return Some(AppCommand::ToggleLineComment);
    }
    if modifiers.ctrl && key == KeyCode::KeyO {
        return Some(AppCommand::OpenSqlFileModal(false));
    }
    if modifiers.ctrl && key == KeyCode::KeyK {
        return Some(if modifiers.shift {
            AppCommand::OpenConnectModal
        } else {
            AppCommand::ToggleQuickConnect
        });
    }
    if modifiers.ctrl && key == KeyCode::KeyT {
        return Some(AppCommand::NewTab);
    }
    if modifiers.ctrl && key == KeyCode::KeyW {
        return Some(AppCommand::CloseTab(app.active_tab));
    }
    if modifiers.ctrl && modifiers.shift && key == KeyCode::KeyS {
        return Some(AppCommand::ToggleSnippetsModal);
    }
    if modifiers.ctrl && key == KeyCode::KeyS {
        return Some(AppCommand::SaveWorkspaceNow);
    }
    if modifiers.shift && modifiers.alt && key == KeyCode::KeyF {
        return Some(AppCommand::FormatActiveSql);
    }
    if modifiers.ctrl && key == KeyCode::Space {
        return Some(AppCommand::TriggerAutocomplete);
    }
    if modifiers.ctrl && key == KeyCode::KeyL {
        return Some(AppCommand::RunEstimatedPlan);
    }
    if modifiers.ctrl && key == KeyCode::KeyM {
        return Some(AppCommand::RunActualPlan);
    }
    if modifiers.ctrl && key == KeyCode::KeyG {
        return Some(AppCommand::ToggleGoToRow);
    }
    if key == KeyCode::F5 {
        return Some(AppCommand::RunQuery);
    }
    if matches!(app.overlay, ActiveOverlay::None) && modifiers.ctrl && key == KeyCode::Enter {
        return Some(AppCommand::RunStatementAtCursor);
    }
    if matches!(app.overlay, ActiveOverlay::None)
        && app
            .tabs
            .get(app.active_tab)
            .is_some_and(|t| t.editor.focused)
    {
        if modifiers.ctrl && modifiers.shift && key == KeyCode::KeyZ {
            return Some(AppCommand::EditorRedo);
        }
        if modifiers.ctrl && key == KeyCode::KeyZ {
            return Some(AppCommand::EditorUndo);
        }
        if modifiers.ctrl && key == KeyCode::KeyY {
            return Some(AppCommand::EditorRedo);
        }
    }
    None
}
