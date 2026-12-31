use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    System,
    Dark,
    Light,
}

impl ThemeMode {
    pub const fn display_label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Dark => "Dark",
            Self::Light => "Light",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::System => Self::Dark,
            Self::Dark => Self::Light,
            Self::Light => Self::System,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowBounds {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Default for WindowBounds {
    fn default() -> Self {
        Self {
            x: 200.0,
            y: 140.0,
            w: 960.0,
            h: 640.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreset {
    #[default]
    Vercel,
    ZedOne,
}

impl ThemePreset {
    pub const ALL: [Self; 2] = [Self::Vercel, Self::ZedOne];

    pub const fn display_label(self) -> &'static str {
        match self {
            Self::Vercel => "Vercel",
            Self::ZedOne => "One",
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Vercel => "vercel",
            Self::ZedOne => "zed_one",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "vercel" => Some(Self::Vercel),
            "zed_one" => Some(Self::ZedOne),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeMode,
    pub theme_preset: ThemePreset,
    pub ui_font_family: String,
    pub mono_font_family: String,
    pub font_size: f32,
    pub ui_font_size: f32,
    pub tab_size: usize,
    pub soft_wrap: bool,
    pub show_whitespace: bool,
    pub line_numbers: bool,
    pub spell_check: bool,
    pub show_title_bar: bool,
    pub global_hotkey_enabled: bool,
    pub global_hotkey: String,
    pub window_bounds: Option<WindowBounds>,
    pub recent_files: Vec<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            theme_preset: ThemePreset::Vercel,
            ui_font_family: "Geist".to_string(),
            mono_font_family: "Geist Mono".to_string(),
            font_size: 18.5,
            ui_font_size: 22.0,
            tab_size: 4,
            soft_wrap: true,
            show_whitespace: false,
            line_numbers: true,
            spell_check: false,
            show_title_bar: true,
            global_hotkey_enabled: true,
            global_hotkey: crate::GlobalHotkeyChord::default_toggle().to_string(),
            window_bounds: None,
            recent_files: Vec::new(),
        }
    }
}

impl Settings {
    pub const MAX_RECENT_FILES: usize = 30;

    pub fn push_recent_file(&mut self, path: PathBuf) {
        self.recent_files.retain(|p| p != &path);
        self.recent_files.insert(0, path);
        self.recent_files.truncate(Self::MAX_RECENT_FILES);
    }

    pub fn clamp_font_size(&mut self) {
        self.font_size = self.font_size.clamp(9.0, 32.0);
        self.ui_font_size = self.ui_font_size.clamp(10.0, 28.0);
    }
}

/// Optional user keybinding overrides (`action_name -> key_chord`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct KeymapConfig {
    #[serde(default)]
    pub bindings: BTreeMap<String, String>,
}
