use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Language {
    #[default]
    En,
    Vi,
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

pub fn default_git_workspace_dir() -> PathBuf {
    zbase_data_dir().join("git-workspace")
}

pub fn default_export_dir() -> PathBuf {
    zbase_data_dir().join("exports")
}
