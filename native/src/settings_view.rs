//! 設定のタブ。変更はすぐに反映して保存する。

use gpui::prelude::*;
use gpui::{
    div, px, rgb, AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Focusable,
    SharedString, Window,
};
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::input::{Input, InputEvent, InputState};

use crate::i18n::tr;
use crate::settings::{
    self, Settings, AUTO_SAVE, EDITOR_THEMES, FONT_SIZES, SCROLLBACK, TERMINAL_THEMES, UI_THEMES,
};
use crate::theme;

type Flag = fn(&mut Settings) -> &mut bool;
type Text = fn(&mut Settings) -> &mut String;
type Number = fn(&mut Settings) -> &mut u32;

type Set = Box<dyn Fn(&mut Settings, String)>;

/// 入力欄の読み書き。
struct Field {
    get: Box<dyn Fn(&Settings) -> String>,
    set: Set,
}

fn text(field: Text) -> Field {
    Field {
        get: Box::new(move |settings| field(&mut settings.clone()).clone()),
        set: Box::new(move |settings, value| *field(settings) = value),
    }
}

/// 言語サーバーの実行ファイルの指定。
fn server(language: &'static str) -> Field {
    Field {
        get: Box::new(move |settings| {
            settings
                .language_servers
                .get(language)
                .map_or_else(String::new, |value| {
                    value["path"].as_str().unwrap_or_default().to_owned()
                })
        }),
        set: Box::new(move |settings, path| {
            let entry = settings
                .language_servers
                .entry(language.into())
                .or_insert_with(|| serde_json::json!({}));
            entry["path"] = path.into();
        }),
    }
}

const SERVERS: [(&str, &str); 3] = [
    ("rust", "Rust"),
    ("python", "Python"),
    ("typescript", "TypeScript / JavaScript"),
];

pub struct SettingsView {
    inputs: Vec<Entity<InputState>>,
    focus: FocusHandle,
}

impl EventEmitter<PanelEvent> for SettingsView {}

impl SettingsView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut fields = vec![
            text(|settings| &mut settings.shell_path),
            text(|settings| &mut settings.terminal_font_family),
            text(|settings| &mut settings.editor_font_family),
        ];
        fields.extend(SERVERS.map(|(id, _)| server(id)));
        fields.extend([
            text(|settings| &mut settings.usage.claude.path),
            text(|settings| &mut settings.usage.codex.path),
            text(|settings| &mut settings.usage.antigravity.path),
        ]);
        let inputs = fields
            .into_iter()
            .map(|field| {
                let value = (field.get)(&settings::get(cx));
                let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
                cx.subscribe(&input, move |_, input, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                        let value = input.read(cx).value().to_string();
                        settings::update(cx, |settings| (field.set)(settings, value));
                        cx.notify();
                    }
                })
                .detach();
                input
            })
            .collect();
        Self {
            inputs,
            focus: cx.focus_handle(),
        }
    }

    fn row(label: &'static str, control: impl IntoElement) -> AnyElement {
        div()
            // 欄が狭いときは、選択肢を見出しの下に出す。
            .flex()
            .flex_wrap()
            .flex_none()
            .items_start()
            .gap_3()
            .py(px(3.))
            .child(div().w(px(220.)).flex_none().child(label))
            .child(div().flex_1().min_w(px(240.)).child(control))
            .into_any_element()
    }

    fn heading(label: &'static str) -> AnyElement {
        div()
            .pt_3()
            .text_size(px(10.5))
            .font_weight(gpui::FontWeight::BOLD)
            .text_color(rgb(theme::muted()))
            .child(label)
            .into_any_element()
    }

    fn button(id: SharedString, label: impl IntoElement, on: bool) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .px_2()
            .min_w(px(28.))
            .flex()
            .justify_center()
            .rounded(px(5.))
            .border_1()
            .border_color(rgb(theme::line()))
            .when(on, |button| {
                button
                    .bg(rgb(theme::accent_bg()))
                    .text_color(rgb(theme::accent()))
            })
            .hover(|style| style.bg(rgb(theme::raised())))
            .child(label)
    }

    fn toggle(id: &'static str, label: &'static str, field: Flag, cx: &App) -> AnyElement {
        let on = *field(&mut settings::get(cx));
        let text = if on {
            tr("On", "オン")
        } else {
            tr("Off", "オフ")
        };
        let button = Self::button(id.into(), text, on).on_click(move |_, window, cx| {
            settings::update(cx, |settings| *field(settings) = !on);
            window.refresh();
        });
        // 欄の幅まで伸ばさない。
        Self::row(label, div().flex().child(button))
    }

    fn choice(
        id: &'static str,
        label: &'static str,
        options: &[&'static str],
        field: Text,
        cx: &App,
    ) -> AnyElement {
        let current = field(&mut settings::get(cx)).clone();
        let buttons = options.iter().map(|option| {
            let option = *option;
            Self::button(format!("{id}-{option}").into(), option, current == option).on_click(
                move |_, window, cx| {
                    settings::update(cx, |settings| *field(settings) = option.into());
                    window.refresh();
                },
            )
        });
        Self::row(label, div().flex().flex_wrap().gap_1().children(buttons))
    }

    fn number(
        id: &'static str,
        label: &'static str,
        field: Number,
        step: u32,
        range: (u32, u32),
        cx: &App,
    ) -> AnyElement {
        let value = *field(&mut settings::get(cx));
        let change = move |next: u32| {
            move |_: &gpui::ClickEvent, window: &mut Window, cx: &mut App| {
                settings::update(cx, |settings| *field(settings) = next);
                window.refresh();
            }
        };
        let less = value.saturating_sub(step).max(range.0);
        let more = value.saturating_add(step).min(range.1);
        Self::row(
            label,
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(Self::button(format!("{id}-less").into(), "−", false).on_click(change(less)))
                .child(
                    div()
                        .min_w(px(52.))
                        .flex()
                        .justify_center()
                        .child(value.to_string()),
                )
                .child(
                    Self::button(format!("{id}-more").into(), "+", false).on_click(change(more)),
                ),
        )
    }

    /// 言語サーバーの有効・無効。指定がなければ有効。
    fn server_toggle(language: &'static str, label: &'static str, cx: &App) -> AnyElement {
        let on = settings::get(cx)
            .language_servers
            .get(language)
            .is_none_or(|value| value["enabled"] != false);
        let text = if on {
            tr("On", "オン")
        } else {
            tr("Off", "オフ")
        };
        Self::row(
            label,
            Self::button(format!("server-{language}").into(), text, on).on_click(
                move |_, window, cx| {
                    settings::update(cx, |settings| {
                        let entry = settings
                            .language_servers
                            .entry(language.into())
                            .or_insert_with(|| serde_json::json!({}));
                        entry["enabled"] = (!on).into();
                    });
                    window.refresh();
                },
            ),
        )
    }

    fn minutes(label: &'static str, field: Number, cx: &App) -> AnyElement {
        let current = *field(&mut settings::get(cx));
        let buttons = settings::USAGE_MINUTES.iter().map(|minutes| {
            let minutes = *minutes;
            let text = match minutes {
                0 => tr("manual", "手動").to_owned(),
                _ => minutes.to_string(),
            };
            Self::button(
                format!("{label}-{minutes}").into(),
                text,
                current == minutes,
            )
            .on_click(move |_, window, cx| {
                settings::update(cx, |settings| *field(settings) = minutes);
                window.refresh();
            })
        });
        Self::row(label, div().flex().gap_1().children(buttons))
    }

    fn presets(cx: &App) -> AnyElement {
        let current = settings::get(cx);
        let buttons = UI_THEMES[1..].iter().map(|name| {
            let name = *name;
            let (editor, terminal) = settings::preset(name);
            let on = current.ui_theme == name
                && current.editor_theme == editor
                && current.theme == terminal;
            Self::button(format!("preset-{name}").into(), name, on).on_click(
                move |_, window, cx| {
                    settings::update(cx, |settings| {
                        settings.ui_theme = name.into();
                        settings.editor_theme = editor.into();
                        settings.theme = terminal.into();
                    });
                    window.refresh();
                },
            )
        });
        Self::row(
            tr("Theme set", "テーマの組"),
            div().flex().flex_wrap().gap_1().children(buttons),
        )
    }

    fn input(&self, index: usize, label: &'static str) -> AnyElement {
        Self::row(
            label,
            div().w(px(320.)).child(Input::new(&self.inputs[index])),
        )
    }
}

impl Focusable for SettingsView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = [
            Self::heading(tr("APPEARANCE", "外観")),
            Self::choice(
                "language",
                tr("Display language", "表示言語"),
                &["en", "ja"],
                |s| &mut s.language,
                cx,
            ),
            Self::presets(cx),
            Self::choice(
                "ui-theme",
                tr("UI theme", "UI テーマ"),
                &UI_THEMES,
                |s| &mut s.ui_theme,
                cx,
            ),
            Self::toggle(
                "status-bar",
                tr("Show status bar", "ステータスバーを表示"),
                |s| &mut s.show_status_bar,
                cx,
            ),
            Self::toggle(
                "restore",
                tr("Restore windows at startup", "起動時にウィンドウを開き直す"),
                |s| &mut s.restore_windows,
                cx,
            ),
            Self::heading(tr("TERMINAL", "ターミナル")),
            Self::choice(
                "terminal-theme",
                tr("Theme", "テーマ"),
                &TERMINAL_THEMES,
                |s| &mut s.theme,
                cx,
            ),
            self.input(0, tr("Shell path (blank: default)", "シェル（空欄は既定）")),
            self.input(1, tr("Font family", "フォント")),
            Self::number(
                "font-size",
                tr("Font size", "文字の大きさ"),
                |s| &mut s.font_size,
                1,
                FONT_SIZES,
                cx,
            ),
            Self::number(
                "scrollback",
                tr("Scrollback lines", "スクロールバックの行数"),
                |s| &mut s.scrollback,
                500,
                SCROLLBACK,
                cx,
            ),
            Self::toggle(
                "control",
                tr("Allow wsctl control", "wsctl からの操作を許可"),
                |s| &mut s.terminal_control_enabled,
                cx,
            ),
            Self::toggle(
                "pane-keys",
                tr("Pane shortcuts in terminals", "端末でもペインのキーを使う"),
                |s| &mut s.terminal_pane_shortcuts,
                cx,
            ),
            Self::heading(tr("EDITOR", "エディタ")),
            self.input(2, tr("Font family", "フォント")),
            Self::number(
                "editor-font-size",
                tr("Font size", "文字の大きさ"),
                |s| &mut s.editor_font_size,
                1,
                FONT_SIZES,
                cx,
            ),
            Self::choice(
                "editor-theme",
                tr("Theme", "テーマ"),
                &EDITOR_THEMES,
                |s| &mut s.editor_theme,
                cx,
            ),
            Self::toggle(
                "toolbar",
                tr("Show toolbar", "ツールバーを表示"),
                |s| &mut s.editor_show_toolbar,
                cx,
            ),
            Self::toggle(
                "wrap",
                tr("Word wrap", "折り返し"),
                |s| &mut s.editor_word_wrap,
                cx,
            ),
            Self::toggle(
                "whitespace",
                tr("Render whitespace", "空白を表示"),
                |s| &mut s.editor_render_whitespace,
                cx,
            ),
            Self::toggle(
                "guides",
                tr("Indent guides", "インデントガイド"),
                |s| &mut s.editor_indent_guides,
                cx,
            ),
            Self::toggle(
                "trim",
                tr(
                    "Trim trailing whitespace on save",
                    "保存時に行末の空白を削除",
                ),
                |s| &mut s.editor_trim_trailing_whitespace,
                cx,
            ),
            Self::toggle(
                "final-newline",
                tr("Insert final newline on save", "保存時に最終行へ改行を追加"),
                |s| &mut s.editor_insert_final_newline,
                cx,
            ),
            Self::toggle(
                "format-on-save",
                tr("Format on save", "保存時に整形"),
                |s| &mut s.editor_format_on_save,
                cx,
            ),
            Self::choice(
                "auto-save",
                tr("Auto save", "自動保存"),
                &AUTO_SAVE,
                |s| &mut s.editor_auto_save,
                cx,
            ),
        ];
        let mut servers = vec![Self::heading(tr("LANGUAGE SERVERS", "言語サーバー"))];
        for (index, (id, name)) in SERVERS.iter().enumerate() {
            servers.push(Self::server_toggle(id, name, cx));
            servers.push(self.input(
                3 + index,
                tr("Program (blank: find)", "実行ファイル（空欄は自動）"),
            ));
        }
        let usage = [
            Self::heading(tr("USAGE CHECK", "使用量の確認")),
            self.input(6, tr("Claude Code program", "Claude Code の実行ファイル")),
            self.input(7, tr("Codex CLI program", "Codex CLI の実行ファイル")),
            Self::minutes(
                tr("Codex interval (minutes)", "Codex の確認間隔（分）"),
                |s| &mut s.usage.codex.minutes,
                cx,
            ),
            self.input(8, tr("Antigravity program", "Antigravity の実行ファイル")),
            Self::minutes(
                tr(
                    "Antigravity interval (minutes)",
                    "Antigravity の確認間隔（分）",
                ),
                |s| &mut s.usage.antigravity.minutes,
                cx,
            ),
        ];
        div()
            .id("settings")
            .track_focus(&self.focus)
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .p_4()
            .children(rows)
            .children(servers)
            .children(usage)
    }
}

impl BasePanel for SettingsView {
    fn panel_name(&self) -> &'static str {
        "Settings"
    }

    // 閉じる操作は `CloseTab` にそろえる。
    fn closable(&self, _: &App) -> bool {
        false
    }
}

impl Panel for SettingsView {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = cx.entity_id();
        let title = { tr("Settings", "設定") };
        crate::tab_close::title(id, title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}
