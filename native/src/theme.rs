//! 今の版のテーマ（`src/style.css` と `editorThemes.ts`）の色と、GPUI Kit への適用。

use std::sync::atomic::{AtomicUsize, Ordering};

use gpui::{rgb, rgba, App, Hsla, Window, WindowAppearance};
use gpui_kit::component::{Theme, ThemeMode};

use crate::settings::Settings;

struct Palette {
    name: &'static str,
    light: bool,
    text: u32,
    canvas: u32,
    chrome: u32,
    sidebar: u32,
    raised: u32,
    line: u32,
    muted: u32,
    accent: u32,
    accent_bg: u32,
    accent_fg: u32,
    danger: u32,
    diff_added: u32,
    diff_removed: u32,
    tab_active_fg: u32,
    selected_fg: u32,
}

struct Terminal {
    name: &'static str,
    background: u32,
    foreground: u32,
    cursor: u32,
    selection: u32,
}

const PALETTES: [Palette; 12] = [
    Palette {
        name: "dark",
        light: false,
        text: 0xe7e6ef,
        canvas: 0x18191e,
        chrome: 0x202127,
        sidebar: 0x1c1d23,
        raised: 0x292a33,
        line: 0x303139,
        muted: 0xa4a2b3,
        accent: 0xc5b7ff,
        accent_bg: 0x363047,
        accent_fg: 0x1d1730,
        danger: 0xffbcac,
        diff_added: 0x20372c,
        diff_removed: 0x3b272c,
        tab_active_fg: 0xf0edf8,
        selected_fg: 0xf1ecff,
    },
    Palette {
        name: "light",
        light: true,
        text: 0x232430,
        canvas: 0xffffff,
        chrome: 0xf2f3f8,
        sidebar: 0xf7f8fc,
        raised: 0xe6e8f1,
        line: 0xdcdfeb,
        muted: 0x65687b,
        accent: 0x5542c8,
        accent_bg: 0xe7e4fa,
        accent_fg: 0xffffff,
        danger: 0xc63838,
        diff_added: 0xdff4e6,
        diff_removed: 0xfae1e1,
        tab_active_fg: 0x1e1f2b,
        selected_fg: 0x2b2166,
    },
    Palette {
        name: "midnight",
        light: false,
        text: 0xe2e8f4,
        canvas: 0x0f131b,
        chrome: 0x151a25,
        sidebar: 0x121721,
        raised: 0x1d2433,
        line: 0x252e40,
        muted: 0x8b98b2,
        accent: 0x82b4ff,
        accent_bg: 0x1e2d47,
        accent_fg: 0x0b1628,
        danger: 0xff9c9c,
        diff_added: 0x153129,
        diff_removed: 0x381e27,
        tab_active_fg: 0xeef3fc,
        selected_fg: 0xeef3fc,
    },
    Palette {
        name: "nord",
        light: false,
        text: 0xe5e9f0,
        canvas: 0x242933,
        chrome: 0x2e3440,
        sidebar: 0x2a303c,
        raised: 0x3b4252,
        line: 0x3b4252,
        muted: 0xa3aec2,
        accent: 0x88c0d0,
        accent_bg: 0x3b4b5c,
        accent_fg: 0x1b222c,
        danger: 0xe5989e,
        diff_added: 0x2f3d35,
        diff_removed: 0x432f37,
        tab_active_fg: 0xeceff4,
        selected_fg: 0xeceff4,
    },
    Palette {
        name: "monokai",
        light: false,
        text: 0xf8f8f2,
        canvas: 0x1e1f1c,
        chrome: 0x272822,
        sidebar: 0x232420,
        raised: 0x34352f,
        line: 0x3b3c34,
        muted: 0xa6a28c,
        accent: 0xa6e22e,
        accent_bg: 0x3a4425,
        accent_fg: 0x17200a,
        danger: 0xff8aa8,
        diff_added: 0x2c3a1f,
        diff_removed: 0x43222d,
        tab_active_fg: 0xf8f8f2,
        selected_fg: 0xf8f8f2,
    },
    Palette {
        name: "solarized-dark",
        light: false,
        text: 0xa7b6b6,
        canvas: 0x002b36,
        chrome: 0x073642,
        sidebar: 0x04303c,
        raised: 0x0e4452,
        line: 0x10404d,
        muted: 0x839a9e,
        accent: 0x2aa198,
        accent_bg: 0x0b4a52,
        accent_fg: 0x00212a,
        danger: 0xff7a70,
        diff_added: 0x0d3d2c,
        diff_removed: 0x3d2a30,
        tab_active_fg: 0xeee8d5,
        selected_fg: 0xeee8d5,
    },
    Palette {
        name: "catppuccin-frappe",
        light: false,
        text: 0xc6d0f5,
        canvas: 0x303446,
        chrome: 0x292c3c,
        sidebar: 0x2c3041,
        raised: 0x414559,
        line: 0x414559,
        muted: 0xa5adce,
        accent: 0xca9ee6,
        accent_bg: 0x46425f,
        accent_fg: 0x232634,
        danger: 0xe78284,
        diff_added: 0x3a4a46,
        diff_removed: 0x4d3a4a,
        tab_active_fg: 0xc6d0f5,
        selected_fg: 0xe4e8fb,
    },
    Palette {
        name: "one-dark",
        light: false,
        text: 0xb4bac6,
        canvas: 0x282c34,
        chrome: 0x21252b,
        sidebar: 0x24282f,
        raised: 0x353b45,
        line: 0x3a404b,
        muted: 0x8b93a3,
        accent: 0x61afef,
        accent_bg: 0x2c4258,
        accent_fg: 0x10202f,
        danger: 0xf08a92,
        diff_added: 0x2f3f35,
        diff_removed: 0x46313a,
        tab_active_fg: 0xe6e9ef,
        selected_fg: 0xe6e9ef,
    },
    Palette {
        name: "everforest-dark",
        light: false,
        text: 0xd3c6aa,
        canvas: 0x2d353b,
        chrome: 0x343f44,
        sidebar: 0x30393f,
        raised: 0x3d484d,
        line: 0x475258,
        muted: 0x9da9a0,
        accent: 0xa7c080,
        accent_bg: 0x425047,
        accent_fg: 0x1f271b,
        danger: 0xe67e80,
        diff_added: 0x3c4841,
        diff_removed: 0x514045,
        tab_active_fg: 0xe4dac2,
        selected_fg: 0xe4dac2,
    },
    Palette {
        name: "gruvbox-material-dark",
        light: false,
        text: 0xd4be98,
        canvas: 0x282828,
        chrome: 0x32302f,
        sidebar: 0x2d2c2b,
        raised: 0x45403d,
        line: 0x45403d,
        muted: 0xa89984,
        accent: 0xd8a657,
        accent_bg: 0x4a3f2c,
        accent_fg: 0x282018,
        danger: 0xea6962,
        diff_added: 0x34381b,
        diff_removed: 0x402120,
        tab_active_fg: 0xe6d6b8,
        selected_fg: 0xe6d6b8,
    },
    Palette {
        name: "solarized-light",
        light: true,
        text: 0x475b62,
        canvas: 0xfdf6e3,
        chrome: 0xeee8d5,
        sidebar: 0xf6efdc,
        raised: 0xe4ddc8,
        line: 0xddd6c1,
        muted: 0x5d7279,
        accent: 0x1f6fa8,
        accent_bg: 0xd9e6e6,
        accent_fg: 0xffffff,
        danger: 0xc0291f,
        diff_added: 0xe6ecc4,
        diff_removed: 0xf8dccd,
        tab_active_fg: 0x073642,
        selected_fg: 0x073642,
    },
    Palette {
        name: "rose-pine-dawn",
        light: true,
        text: 0x464261,
        canvas: 0xfaf4ed,
        chrome: 0xf2e9e1,
        sidebar: 0xfffaf3,
        raised: 0xe8ded6,
        line: 0xdfdad9,
        muted: 0x6e6a86,
        accent: 0x286983,
        accent_bg: 0xdfe5e4,
        accent_fg: 0xffffff,
        danger: 0xa8495f,
        diff_added: 0xe1ebe2,
        diff_removed: 0xf5dcdc,
        tab_active_fg: 0x34304d,
        selected_fg: 0x1f4f63,
    },
];

const TERMINALS: [Terminal; 11] = [
    Terminal {
        name: "dark",
        background: 0x18191e,
        foreground: 0xdedee8,
        cursor: 0xc5b7ff,
        selection: 0x514665,
    },
    Terminal {
        name: "light",
        background: 0xf5f5fa,
        foreground: 0x242434,
        cursor: 0x494072,
        selection: 0xd4c9f2,
    },
    Terminal {
        name: "nord",
        background: 0x242933,
        foreground: 0xe5e9f0,
        cursor: 0x88c0d0,
        selection: 0x434c5e,
    },
    Terminal {
        name: "monokai",
        background: 0x1e1f1c,
        foreground: 0xf8f8f2,
        cursor: 0xa6e22e,
        selection: 0x49483e,
    },
    Terminal {
        name: "solarized-dark",
        background: 0x002b36,
        foreground: 0x93a1a1,
        cursor: 0x2aa198,
        selection: 0x144957,
    },
    Terminal {
        name: "catppuccin-frappe",
        background: 0x303446,
        foreground: 0xc6d0f5,
        cursor: 0xf2d5cf,
        selection: 0x51576d,
    },
    Terminal {
        name: "one-dark",
        background: 0x282c34,
        foreground: 0xabb2bf,
        cursor: 0x528bff,
        selection: 0x3e4451,
    },
    Terminal {
        name: "everforest-dark",
        background: 0x2d353b,
        foreground: 0xd3c6aa,
        cursor: 0xd3c6aa,
        selection: 0x543a48,
    },
    Terminal {
        name: "gruvbox-material-dark",
        background: 0x282828,
        foreground: 0xd4be98,
        cursor: 0xd4be98,
        selection: 0x45403d,
    },
    Terminal {
        name: "solarized-light",
        background: 0xfdf6e3,
        foreground: 0x586e75,
        cursor: 0x268bd2,
        selection: 0xe0dbc6,
    },
    Terminal {
        name: "rose-pine-dawn",
        background: 0xfaf4ed,
        foreground: 0x464261,
        cursor: 0x575279,
        selection: 0xdfdad9,
    },
];

static UI: AtomicUsize = AtomicUsize::new(0);
static TERMINAL: AtomicUsize = AtomicUsize::new(0);

fn palette() -> &'static Palette {
    &PALETTES[UI.load(Ordering::Relaxed)]
}

fn terminal() -> &'static Terminal {
    &TERMINALS[TERMINAL.load(Ordering::Relaxed)]
}

pub fn text() -> u32 {
    palette().text
}

pub fn canvas() -> u32 {
    palette().canvas
}

pub fn chrome() -> u32 {
    palette().chrome
}

pub fn sidebar() -> u32 {
    palette().sidebar
}

pub fn raised() -> u32 {
    palette().raised
}

pub fn line() -> u32 {
    palette().line
}

pub fn muted() -> u32 {
    palette().muted
}

pub fn accent() -> u32 {
    palette().accent
}

pub fn accent_bg() -> u32 {
    palette().accent_bg
}

pub fn accent_fg() -> u32 {
    palette().accent_fg
}

pub fn danger() -> u32 {
    palette().danger
}

pub fn diff_added() -> u32 {
    palette().diff_added
}

pub fn diff_removed() -> u32 {
    palette().diff_removed
}

pub fn tab_active_fg() -> u32 {
    palette().tab_active_fg
}

pub fn selected_fg() -> u32 {
    palette().selected_fg
}

pub fn diff_added_strong() -> u32 {
    if palette().light {
        0xb4e3c2
    } else {
        0x2f6b46
    }
}

pub fn diff_removed_strong() -> u32 {
    if palette().light {
        0xf3bcbc
    } else {
        0x7a3b42
    }
}

pub fn notice_bg() -> u32 {
    if palette().light {
        0xfbefd0
    } else {
        0x3d3420
    }
}

pub fn notice_fg() -> u32 {
    if palette().light {
        0x7a5200
    } else {
        0xefcb96
    }
}

pub fn added_mark() -> u32 {
    if palette().light {
        0x2f7d45
    } else {
        0xa9d9b3
    }
}

pub fn modified_mark() -> u32 {
    if palette().light {
        0x9a6700
    } else {
        0xefcb96
    }
}

pub fn terminal_bg() -> u32 {
    terminal().background
}

pub fn terminal_fg() -> u32 {
    terminal().foreground
}

pub fn terminal_cursor() -> u32 {
    terminal().cursor
}

pub fn terminal_selection() -> u32 {
    terminal().selection
}

/// 設定のテーマを選び、部品の色に反映する。
pub fn apply(settings: &Settings, window: Option<&mut Window>, cx: &mut App) {
    let name = match settings.ui_theme.as_str() {
        "system" => match cx.window_appearance() {
            WindowAppearance::Light | WindowAppearance::VibrantLight => "light",
            _ => "dark",
        },
        name => name,
    };
    let ui = PALETTES
        .iter()
        .position(|palette| palette.name == name)
        .unwrap_or(0);
    UI.store(ui, Ordering::Relaxed);
    let terminal = TERMINALS
        .iter()
        .position(|terminal| terminal.name == settings.theme)
        .unwrap_or(0);
    TERMINAL.store(terminal, Ordering::Relaxed);
    let mode = if palette().light {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    };
    Theme::change(mode, window, cx);
    let color = |value: u32| -> Hsla { rgb(value).into() };
    Theme::update(cx, |theme| {
        theme.font_size = gpui::px(14.);
        theme.radius = gpui::px(5.);
        let colors = &mut theme.colors;
        colors.background = color(canvas());
        colors.foreground = color(text());
        colors.border = color(line());
        colors.input = color(line());
        colors.ring = color(accent());
        colors.caret = color(accent());
        colors.selection = color(terminal_selection());
        colors.muted = color(raised());
        colors.muted_foreground = color(muted());
        colors.popover = color(chrome());
        colors.popover_foreground = color(text());
        colors.accent = color(raised());
        colors.accent_foreground = color(text());
        colors.primary = color(accent());
        colors.primary_foreground = color(accent_fg());
        // ボタンは別の色を持つ。今の版と同じく、主ボタンはアクセント色にする。
        colors.button_primary = color(accent());
        colors.button_primary_hover = color(accent()).opacity(0.9);
        colors.button_primary_active = color(accent()).opacity(0.8);
        colors.button_primary_foreground = color(accent_fg());
        colors.secondary = color(raised());
        colors.secondary_foreground = color(text());
        colors.link = color(accent());
        colors.list = color(sidebar());
        colors.list_hover = color(raised());
        colors.list_active = color(accent_bg());
        colors.list_active_border = rgba(0x00000000).into();
        colors.tab_bar = color(sidebar());
        colors.tab = color(sidebar());
        colors.tab_foreground = color(muted());
        colors.tab_active = color(canvas());
        colors.tab_active_foreground = color(tab_active_fg());
        colors.title_bar = color(chrome());
        colors.title_bar_border = color(line());
        colors.drag_border = color(accent());
        colors.drop_target = color(accent()).opacity(0.21);
        colors.scrollbar_thumb = color(muted()).opacity(0.42);
        colors.scrollbar_thumb_hover = color(muted()).opacity(0.76);
        let highlight = std::sync::Arc::make_mut(&mut theme.highlight_theme);
        highlight.style.editor_background = Some(color(canvas()));
        highlight.style.editor_foreground = Some(color(text()));
        highlight.style.editor_active_line = Some(color(sidebar()));
        highlight.style.editor_line_number = Some(color(muted()));
        highlight.style.editor_active_line_number = Some(color(text()));
        // エディタの配色は、UI の配色と別に選べる。
        if let Some(style) =
            crate::editor_themes::find(&settings.editor_theme).and_then(|palette| palette.style())
        {
            highlight.style = style;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_a_palette_for_every_theme_in_the_settings() {
        let ui: Vec<_> = PALETTES.iter().map(|palette| palette.name).collect();
        assert_eq!(ui, crate::settings::UI_THEMES[1..]);
        let terminals: Vec<_> = TERMINALS.iter().map(|terminal| terminal.name).collect();
        assert_eq!(terminals, crate::settings::TERMINAL_THEMES);
    }

    /// 画面側のテスト（TH1）と同じ下限で、文字が読めることを確かめる。
    #[test]
    fn keeps_text_readable_in_every_theme() {
        fn luminance(color: u32) -> f64 {
            let part = |shift: u32| {
                let value = f64::from((color >> shift) & 0xff) / 255.;
                match value <= 0.04045 {
                    true => value / 12.92,
                    false => ((value + 0.055) / 1.055).powf(2.4),
                }
            };
            0.2126 * part(16) + 0.7152 * part(8) + 0.0722 * part(0)
        }
        let atleast = |name: &str, what: &str, front: u32, back: u32, ratio: f64| {
            let (a, b) = (luminance(front), luminance(back));
            let found = (a.max(b) + 0.05) / (a.min(b) + 0.05);
            assert!(found >= ratio, "{name} {what}: {found:.2} < {ratio}");
        };
        for p in &PALETTES {
            for surface in [p.canvas, p.chrome, p.sidebar] {
                atleast(p.name, "text", p.text, surface, 4.5);
            }
            for surface in [p.canvas, p.sidebar] {
                atleast(p.name, "muted", p.muted, surface, 3.5);
            }
            atleast(p.name, "accent", p.accent, p.canvas, 3.);
            atleast(p.name, "text on accent", p.accent_fg, p.accent, 4.5);
            atleast(p.name, "selected", p.selected_fg, p.accent_bg, 4.5);
            atleast(p.name, "danger", p.danger, p.canvas, 3.);
        }
        for t in &TERMINALS {
            atleast(t.name, "terminal text", t.foreground, t.background, 4.5);
        }
    }
}
