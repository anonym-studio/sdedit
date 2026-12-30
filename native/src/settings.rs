//! 設定。項目と範囲は今の版（`src/services/settings.ts`）と同じで、ファイルに保存する。

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use gpui::{App, BorrowAppContext as _, Global};
use serde::{Deserialize, Serialize};

pub const FILE_NAME: &str = "settings.json";

pub const UI_THEMES: [&str; 13] = [
    "system",
    "dark",
    "light",
    "midnight",
    "nord",
    "monokai",
    "solarized-dark",
    "catppuccin-frappe",
    "one-dark",
    "everforest-dark",
    "gruvbox-material-dark",
    "solarized-light",
    "rose-pine-dawn",
];
pub const TERMINAL_THEMES: [&str; 11] = [
    "dark",
    "light",
    "nord",
    "monokai",
    "solarized-dark",
    "catppuccin-frappe",
    "one-dark",
    "everforest-dark",
    "gruvbox-material-dark",
    "solarized-light",
    "rose-pine-dawn",
];
pub const EDITOR_THEMES: [&str; 11] = [
    "abyss",
    "light",
    "nord",
    "monokai",
    "solarized-dark",
    "catppuccin-frappe",
    "one-dark",
    "everforest-dark",
    "gruvbox-material-dark",
    "solarized-light",
    "rose-pine-dawn",
];
/// UI、エディタ、端末の配色をまとめて切り替える組。名前は UI の配色と同じ。
pub fn preset(name: &str) -> (&str, &str) {
    let editor = match name {
        "dark" | "midnight" => "abyss",
        name => name,
    };
    let terminal = match name {
        "midnight" => "dark",
        name => name,
    };
    (editor, terminal)
}

pub const AUTO_SAVE: [&str; 3] = ["off", "onFocusChange", "afterDelay"];
pub const FONT_SIZES: (u32, u32) = (8, 48);
pub const SCROLLBACK: (u32, u32) = (0, 100_000);

pub const USAGE_MINUTES: [u32; 4] = [5, 15, 30, 0];

/// エージェント1つ分の使用量の設定。`path` と `minutes` は使うものだけが読む。
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AgentSetting {
    pub enabled: bool,
    pub status_bar: bool,
    pub terminal: bool,
    pub path: String,
    pub minutes: u32,
}

impl Default for AgentSetting {
    fn default() -> Self {
        Self {
            enabled: false,
            status_bar: true,
            terminal: true,
            path: String::new(),
            minutes: 15,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default)]
pub struct UsageSettings {
    pub claude: AgentSetting,
    pub codex: AgentSetting,
    pub antigravity: AgentSetting,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub ui_theme: String,
    pub show_status_bar: bool,
    pub editor_show_toolbar: bool,
    pub editor_theme: String,
    pub editor_font_size: u32,
    pub editor_font_family: String,
    pub editor_word_wrap: bool,
    pub editor_render_whitespace: bool,
    pub editor_indent_guides: bool,
    pub editor_trim_trailing_whitespace: bool,
    pub editor_insert_final_newline: bool,
    pub editor_format_on_save: bool,
    pub editor_auto_save: String,
    pub font_size: u32,
    pub terminal_font_family: String,
    pub scrollback: u32,
    pub theme: String,
    pub shell_path: String,
    pub language: String,
    pub terminal_pane_shortcuts: bool,
    pub terminal_control_enabled: bool,
    pub restore_windows: bool,
    pub usage: UsageSettings,
    /// 言語ごとの `{"enabled", "path"}`。
    pub language_servers: std::collections::HashMap<String, serde_json::Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ui_theme: "dark".into(),
            show_status_bar: true,
            editor_show_toolbar: true,
            editor_theme: "abyss".into(),
            editor_font_size: 13,
            editor_font_family: String::new(),
            editor_word_wrap: false,
            editor_render_whitespace: false,
            editor_indent_guides: true,
            editor_trim_trailing_whitespace: false,
            editor_insert_final_newline: false,
            editor_format_on_save: false,
            editor_auto_save: "off".into(),
            font_size: 14,
            terminal_font_family: String::new(),
            scrollback: 1000,
            theme: "dark".into(),
            shell_path: String::new(),
            language: "en".into(),
            terminal_pane_shortcuts: true,
            terminal_control_enabled: true,
            restore_windows: true,
            usage: UsageSettings::default(),
            language_servers: Default::default(),
        }
    }
}

impl Settings {
    /// 範囲外や知らない値は、初期値にする。
    pub fn checked(mut self) -> Self {
        let defaults = Self::default();
        let size = |value: u32, default| {
            if (FONT_SIZES.0..=FONT_SIZES.1).contains(&value) {
                value
            } else {
                default
            }
        };
        self.font_size = size(self.font_size, defaults.font_size);
        self.editor_font_size = size(self.editor_font_size, defaults.editor_font_size);
        self.scrollback = self.scrollback.min(SCROLLBACK.1);
        for agent in [
            &mut self.usage.claude,
            &mut self.usage.codex,
            &mut self.usage.antigravity,
        ] {
            if !USAGE_MINUTES.contains(&agent.minutes) {
                agent.minutes = 15;
            }
            if !agent.path.is_empty() && !Path::new(&agent.path).is_absolute() {
                agent.path = String::new();
            }
        }
        if !UI_THEMES.contains(&self.ui_theme.as_str()) {
            self.ui_theme = defaults.ui_theme;
        }
        if !EDITOR_THEMES.contains(&self.editor_theme.as_str()) {
            self.editor_theme = defaults.editor_theme;
        }
        if !TERMINAL_THEMES.contains(&self.theme.as_str()) {
            self.theme = defaults.theme;
        }
        if !AUTO_SAVE.contains(&self.editor_auto_save.as_str()) {
            self.editor_auto_save = defaults.editor_auto_save;
        }
        if !["en", "ja"].contains(&self.language.as_str()) {
            self.language = defaults.language;
        }
        let single_line = |value: &str| !value.chars().any(char::is_control);
        if !self.shell_path.is_empty()
            && !(single_line(&self.shell_path) && Path::new(&self.shell_path).is_absolute())
        {
            self.shell_path = defaults.shell_path;
        }
        for family in [&mut self.editor_font_family, &mut self.terminal_font_family] {
            *family = if single_line(family) && family.len() <= 200 {
                family.trim().to_owned()
            } else {
                String::new()
            };
        }
        self
    }

    /// 読めないか壊れている場合は、初期値。
    pub fn load(dir: &Path) -> Self {
        fs::read(dir.join(FILE_NAME))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok())
            .unwrap_or_default()
            .checked()
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        fs::create_dir_all(dir)?;
        let path = dir.join(FILE_NAME);
        let partial = path.with_extension("json.part");
        fs::write(&partial, serde_json::to_vec_pretty(self)?)?;
        fs::rename(partial, path)
    }
}

struct Current {
    settings: Settings,
    dir: Option<PathBuf>,
}

impl Global for Current {}

/// 起動時に呼ぶ。
pub fn init(dir: Option<PathBuf>, cx: &mut App) {
    let settings = dir.as_deref().map(Settings::load).unwrap_or_default();
    crate::i18n::set_english(settings.language == "en");
    cx.set_global(Current { settings, dir });
}

/// 今の設定。`init` の前（テスト）は初期値。
/// 保存先。テストでは持たない。
pub fn dir(cx: &App) -> Option<PathBuf> {
    cx.try_global::<Current>()
        .and_then(|current| current.dir.clone())
}

pub fn get(cx: &App) -> Settings {
    cx.try_global::<Current>()
        .map(|current| current.settings.clone())
        .unwrap_or_default()
}

/// 変更して保存する。画面への反映は、`observe` した側が行う。
pub fn update(cx: &mut App, change: impl FnOnce(&mut Settings)) {
    if cx.try_global::<Current>().is_none() {
        cx.set_global(Current {
            settings: Settings::default(),
            dir: None,
        });
    }
    let previous = get(cx);
    let mut next = previous.clone();
    change(&mut next);
    let next = next.checked();
    if next == previous {
        return;
    }
    cx.update_global::<Current, _>(|current, _| {
        if next.language != current.settings.language {
            crate::i18n::set_english(next.language == "en");
        }
        if let Some(Err(error)) = current.dir.as_deref().map(|dir| next.save(dir)) {
            eprintln!("save the settings: {error}");
        }
        current.settings = next;
    });
}

/// 設定が変わるたびに `apply` を呼ぶ。
pub fn observe<T: 'static>(
    cx: &mut gpui::Context<T>,
    window: &mut gpui::Window,
    apply: impl FnMut(&mut T, &mut gpui::Window, &mut gpui::Context<T>) + 'static,
) -> gpui::Subscription {
    cx.observe_global_in::<Current>(window, apply)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_known_values_and_replaces_the_others_with_defaults() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join(FILE_NAME),
            r#"{"fontSize": 200, "scrollback": 5, "shellPath": "zsh", "language": "ja", "extra": 1}"#,
        )
        .unwrap();
        let settings = Settings::load(dir.path());
        assert_eq!(settings.font_size, 14);
        assert_eq!(settings.scrollback, 5);
        assert_eq!(settings.shell_path, "");
        assert_eq!(settings.language, "ja");
    }

    #[test]
    fn saves_and_loads_the_same_values() {
        let dir = tempfile::tempdir().unwrap();
        let settings = Settings {
            editor_word_wrap: true,
            shell_path: "/bin/bash".into(),
            ..Settings::default()
        };
        settings.save(dir.path()).unwrap();
        assert_eq!(Settings::load(dir.path()), settings);
        fs::write(dir.path().join(FILE_NAME), "broken").unwrap();
        assert_eq!(Settings::load(dir.path()), Settings::default());
    }

    #[test]
    fn every_preset_names_existing_themes() {
        for ui in &UI_THEMES[1..] {
            let (editor, terminal) = preset(ui);
            assert!(EDITOR_THEMES.contains(&editor), "{ui}");
            assert!(TERMINAL_THEMES.contains(&terminal), "{ui}");
        }
    }
}
