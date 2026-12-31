//! バージョン情報の画面。今の版の `AboutDialog` と同じ構成。

use std::path::PathBuf;

use gpui::prelude::*;
use gpui::{
    div, img, px, rgb, ClipboardItem, Context, EventEmitter, FocusHandle, Focusable, FontWeight,
    Window,
};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::Sizable;

use crate::i18n::tr;
use crate::theme;

const REPOSITORY: &str = "https://github.com/anonym-studio/sdedit";

pub enum AboutEvent {
    /// 依存のライセンスの一覧を開く。
    Licenses(PathBuf),
    Close,
}

pub struct AboutView {
    focus: FocusHandle,
    log: Option<PathBuf>,
    licenses: Option<PathBuf>,
    copied: bool,
}

impl EventEmitter<AboutEvent> for AboutView {}

impl Focusable for AboutView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

/// 不具合の報告に貼る内容。
pub fn information() -> String {
    format!(
        "sdedit {}{}\nmacOS ({})",
        env!("CARGO_PKG_VERSION"),
        if cfg!(debug_assertions) {
            tr(" (Development build)", "（開発ビルド）")
        } else {
            ""
        },
        std::env::consts::ARCH,
    )
}

/// 見出しと内容の1行。
fn row(label: &'static str, value: impl IntoElement) -> gpui::Div {
    div()
        .flex()
        .gap_2()
        .child(
            div()
                .w(px(96.))
                .flex_none()
                .text_color(rgb(theme::muted()))
                .child(label),
        )
        .child(div().flex_1().min_w_0().child(value))
}

impl AboutView {
    pub fn new(log: Option<PathBuf>, licenses: Option<PathBuf>, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle(),
            log,
            licenses,
            copied: false,
        }
    }

    /// ログがまだなければ、置き場所を示す。
    fn reveal_log(&mut self, cx: &mut Context<Self>) {
        let Some(log) = &self.log else {
            return;
        };
        let shown = if log.exists() {
            Some(log.as_path())
        } else {
            log.parent()
        };
        if let Some(path) = shown {
            cx.reveal_path(path);
        }
    }
}

impl Render for AboutView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = div()
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .pt_2()
            .pb_3()
            .border_b_1()
            .border_color(rgb(theme::line()))
            .child(img(crate::workspace::app_mark()).size(px(64.)).mb_1())
            .child(
                div()
                    .text_size(px(20.))
                    .font_weight(FontWeight::BOLD)
                    .child("sdedit"),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .child(format!(
                        "{} {}",
                        tr("Version", "バージョン"),
                        env!("CARGO_PKG_VERSION")
                    ))
                    .when(cfg!(debug_assertions), |line| {
                        line.child(
                            div()
                                .px_2()
                                .rounded_full()
                                .border_1()
                                .border_color(rgb(theme::line()))
                                .text_size(px(11.))
                                .text_color(rgb(theme::muted()))
                                .child(tr("Development build", "開発ビルド")),
                        )
                    }),
            )
            .child(div().text_color(rgb(theme::muted())).child(tr(
                "Browse and edit code beside AI agents running in terminals.",
                "端末で動かすAIエージェントの横で、コードを閲覧・編集できます。",
            )));

        let log = self
            .log
            .as_ref()
            .map(|log| log.display().to_string())
            .unwrap_or_else(|| "-".into());
        let info = div()
            .flex()
            .flex_col()
            .gap_2()
            .pt_3()
            .child(row(
                tr("Platform", "環境"),
                format!("macOS ({})", std::env::consts::ARCH),
            ))
            .child(row(tr("License", "ライセンス"), "MIT License"))
            .child(row(
                tr("Source code", "ソースコード"),
                div()
                    .id("about-repository")
                    .cursor_pointer()
                    .text_color(rgb(theme::accent()))
                    .child(REPOSITORY)
                    .on_click(|_, _, cx| cx.open_url(REPOSITORY)),
            ))
            .child(row(
                tr("Error Log", "エラーログ"),
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap_1()
                    .child(div().w_full().child(log))
                    .when(self.log.is_some(), |column| {
                        column.child(
                            Button::new("about-log")
                                .outline()
                                .small()
                                .label(tr("Show log file", "ログの場所を開く"))
                                .on_click(cx.listener(|view, _, _, cx| view.reveal_log(cx))),
                        )
                    }),
            ));

        let actions = div()
            .flex()
            .gap_2()
            .pt_4()
            .child(
                Button::new("about-copy")
                    .outline()
                    .small()
                    .label(if self.copied {
                        tr("Copied", "コピーしました")
                    } else {
                        tr("Copy information", "情報をコピー")
                    })
                    .on_click(cx.listener(|view, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(information()));
                        view.copied = true;
                        cx.notify();
                    })),
            )
            .when_some(self.licenses.clone(), |actions, file| {
                actions.child(
                    Button::new("about-licenses")
                        .ghost()
                        .small()
                        .label(tr("Third-party licenses", "サードパーティーのライセンス"))
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.emit(AboutEvent::Licenses(file.clone()));
                        })),
                )
            })
            .child(div().flex_1())
            .child(
                Button::new("about-close")
                    .primary()
                    .small()
                    .label(tr("Close", "閉じる"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(AboutEvent::Close))),
            );

        div()
            .id("about")
            .track_focus(&self.focus)
            .occlude()
            .w(px(510.))
            .p_4()
            .rounded(px(11.))
            .border_1()
            .border_color(rgb(theme::line()))
            .bg(rgb(theme::chrome()))
            .text_color(rgb(theme::text()))
            .text_size(px(12.))
            .shadow_lg()
            .on_key_down(cx.listener(|_, event: &gpui::KeyDownEvent, _, cx| {
                if matches!(event.keystroke.key.as_str(), "escape" | "enter") {
                    cx.stop_propagation();
                    cx.emit(AboutEvent::Close);
                }
            }))
            .child(header)
            .child(info)
            .child(actions)
    }
}
