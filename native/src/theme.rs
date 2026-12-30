//! 今の版の既定のテーマ（`src/style.css` の `:root`）の色と、GPUI Kit への適用。
//! テーマの切り替えは未実装。

use gpui::{px, rgb, rgba, App, Hsla};
use gpui_kit::component::Theme;

pub const TEXT: u32 = 0xe7e6ef;
pub const CANVAS: u32 = 0x18191e;
pub const CHROME: u32 = 0x202127;
pub const SIDEBAR: u32 = 0x1c1d23;
pub const RAISED: u32 = 0x292a33;
pub const LINE: u32 = 0x303139;
pub const MUTED: u32 = 0xa4a2b3;
pub const ACCENT: u32 = 0xc5b7ff;
pub const ACCENT_BG: u32 = 0x363047;
pub const ACCENT_FG: u32 = 0x1d1730;
pub const SELECTED_FG: u32 = 0xf1ecff;
pub const TAB_ACTIVE_FG: u32 = 0xf0edf8;
pub const DANGER: u32 = 0xffbcac;
pub const DIFF_ADDED: u32 = 0x20372c;
pub const DIFF_ADDED_STRONG: u32 = 0x2f6b46;
pub const DIFF_REMOVED: u32 = 0x3b272c;
pub const DIFF_REMOVED_STRONG: u32 = 0x7a3b42;
pub const NOTICE_BG: u32 = 0x3d3420;
pub const NOTICE_FG: u32 = 0xefcb96;
pub const ADDED_MARK: u32 = 0xa9d9b3;
pub const MODIFIED_MARK: u32 = 0xefcb96;
/// 端末の色（`editorThemes.ts` の `terminalThemes.dark`）。
pub const TERMINAL_FG: u32 = 0xdedee8;
pub const TERMINAL_SELECTION: u32 = 0x514665;

/// `Theme::change` の後に呼ぶ。
pub fn apply(cx: &mut App) {
    let color = |value: u32| -> Hsla { rgb(value).into() };
    Theme::update(cx, |theme| {
        theme.font_size = px(14.);
        theme.radius = px(5.);
        let colors = &mut theme.colors;
        colors.background = color(CANVAS);
        colors.foreground = color(TEXT);
        colors.border = color(LINE);
        colors.input = color(LINE);
        colors.ring = color(ACCENT);
        colors.caret = color(ACCENT);
        colors.selection = color(TERMINAL_SELECTION);
        colors.muted = color(RAISED);
        colors.muted_foreground = color(MUTED);
        colors.popover = color(CHROME);
        colors.popover_foreground = color(TEXT);
        colors.accent = color(RAISED);
        colors.accent_foreground = color(TEXT);
        colors.primary = color(ACCENT);
        colors.primary_foreground = color(ACCENT_FG);
        colors.secondary = color(RAISED);
        colors.secondary_foreground = color(TEXT);
        colors.link = color(ACCENT);
        colors.list = color(SIDEBAR);
        colors.list_hover = color(RAISED);
        colors.list_active = color(ACCENT_BG);
        colors.list_active_border = rgba(0x00000000).into();
        colors.tab_bar = color(SIDEBAR);
        colors.tab = color(SIDEBAR);
        colors.tab_foreground = color(MUTED);
        colors.tab_active = color(CANVAS);
        colors.tab_active_foreground = color(TAB_ACTIVE_FG);
        colors.title_bar = color(CHROME);
        colors.title_bar_border = color(LINE);
        colors.drag_border = color(ACCENT);
        colors.drop_target = rgba(0xc5b7ff36).into();
        colors.scrollbar_thumb = rgba(0xa4a2b36b).into();
        colors.scrollbar_thumb_hover = rgba(0xa4a2b3c2).into();
        let highlight = std::sync::Arc::make_mut(&mut theme.highlight_theme);
        highlight.style.editor_background = Some(color(CANVAS));
        highlight.style.editor_foreground = Some(color(TEXT));
        highlight.style.editor_active_line = Some(color(SIDEBAR));
        highlight.style.editor_line_number = Some(color(MUTED));
        highlight.style.editor_active_line_number = Some(color(TEXT));
    });
}
