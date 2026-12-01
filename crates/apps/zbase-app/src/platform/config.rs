use serde::{Deserialize, Serialize};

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
    pub language: Language,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            dark_theme: true,
            sidebar_width: 245.0,
            drawer_width: 340.0,
            language: Language::En,
        }
    }
}
