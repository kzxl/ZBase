use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Language {
    #[default]
    En,
    Vi,
    Ja,
    Zh,
    Ko,
    Fr,
    De,
    Es,
}

impl Language {
    pub const ALL: [Self; 8] = [
        Self::En,
        Self::Vi,
        Self::Ja,
        Self::Zh,
        Self::Ko,
        Self::Fr,
        Self::De,
        Self::Es,
    ];

    pub const fn to_index(self) -> usize {
        match self {
            Self::En => 0,
            Self::Vi => 1,
            Self::Ja => 2,
            Self::Zh => 3,
            Self::Ko => 4,
            Self::Fr => 5,
            Self::De => 6,
            Self::Es => 7,
        }
    }

    pub const fn from_index(idx: usize) -> Option<Self> {
        match idx {
            0 => Some(Self::En),
            1 => Some(Self::Vi),
            2 => Some(Self::Ja),
            3 => Some(Self::Zh),
            4 => Some(Self::Ko),
            5 => Some(Self::Fr),
            6 => Some(Self::De),
            7 => Some(Self::Es),
            _ => None,
        }
    }

    pub const fn code(self) -> &'static str {
        match self {
            Self::En => "EN",
            Self::Vi => "VI",
            Self::Ja => "JA",
            Self::Zh => "ZH",
            Self::Ko => "KO",
            Self::Fr => "FR",
            Self::De => "DE",
            Self::Es => "ES",
        }
    }

    pub const fn native_name(self) -> &'static str {
        match self {
            Self::En => "English",
            Self::Vi => "Tiếng Việt",
            Self::Ja => "日本語",
            Self::Zh => "简体中文",
            Self::Ko => "한국어",
            Self::Fr => "Français",
            Self::De => "Deutsch",
            Self::Es => "Español",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::En => Self::Vi,
            Self::Vi => Self::Ja,
            Self::Ja => Self::Zh,
            Self::Zh => Self::Ko,
            Self::Ko => Self::Fr,
            Self::Fr => Self::De,
            Self::De => Self::Es,
            Self::Es => Self::En,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub dark_theme: bool,
    pub sidebar_width: f32,
    pub drawer_width: f32,
    pub editor_rows: usize,
    pub language: Language,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            dark_theme: true,
            sidebar_width: 245.0,
            drawer_width: 340.0,
            editor_rows: 9,
            language: Language::En,
        }
    }
}

pub fn zbase_data_dir() -> PathBuf {
    if let Ok(home) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) {
        return PathBuf::from(home).join(".zbase");
    }
    std::env::temp_dir().join("zbase")
}

pub fn profiles_path() -> PathBuf {
    zbase_data_dir().join("connections.json")
}

pub fn vault_path() -> PathBuf {
    zbase_data_dir().join("secrets.vault")
}

pub fn history_path() -> PathBuf {
    zbase_data_dir().join("history.db")
}

pub fn default_git_workspace_dir() -> PathBuf {
    zbase_data_dir().join("git-workspace")
}

pub fn config_path() -> PathBuf {
    zbase_data_dir().join("config.json")
}

pub fn load_config(path: &Path) -> AppConfig {
    let Ok(raw) = fs::read_to_string(path) else {
        return AppConfig::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_config(path: &Path, cfg: &AppConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())
}

pub fn default_export_dir() -> PathBuf {
    zbase_data_dir().join("exports")
}
