//! サイドバーの Git の変更一覧（GT1）。フォルダーを信頼するまで、`git` を実行しない。

use std::path::PathBuf;

use gpui::prelude::*;
use gpui::{div, px, rgb, Context, EventEmitter, PromptLevel, Window};
use sdedit_core::git::{self, GitStatus};
use sdedit_core::{i18n, trusted_folders};

use crate::diff_view::Target;

#[derive(Debug)]
pub enum GitEvent {
    Show(Target),
    /// 一覧を読み直したか、信頼を取り消した。
    Changed,
}

pub struct GitView {
    root: PathBuf,
    /// 信頼の記録を置くフォルダー。ない場合は、起動している間だけ覚える。
    data_dir: Option<PathBuf>,
    pub trusted: bool,
    pub status: Option<GitStatus>,
    pub message: String,
    running: bool,
    /// 読み込みの間に変更があったので、もう一度読む。
    again: bool,
}

impl EventEmitter<GitEvent> for GitView {}

impl GitView {
    pub fn new(root: PathBuf, data_dir: Option<PathBuf>, cx: &mut Context<Self>) -> Self {
        let trusted = data_dir
            .as_ref()
            .is_some_and(|dir| trusted_folders::is_trusted(dir, &root));
        let mut view = Self {
            root,
            data_dir,
            trusted,
            status: None,
            message: String::new(),
            running: false,
            again: false,
        };
        view.refresh(cx);
        view
    }

    /// 信頼するか、利用者に確認する。
    pub fn ask_trust(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let answer = window.prompt(
            PromptLevel::Warning,
            &i18n::confirm_git_trust(true, &self.root),
            None,
            &["信頼する", "キャンセル"],
            cx,
        );
        cx.spawn(async move |view, cx| {
            if answer.await != Ok(0) {
                return;
            }
            let _ = view.update(cx, |view, cx| {
                if let Some(dir) = &view.data_dir {
                    if let Err(error) = trusted_folders::add(dir, &view.root) {
                        eprintln!("remember the trusted folder: {error}");
                    }
                }
                view.trusted = true;
                view.refresh(cx);
            });
        })
        .detach();
    }

    pub fn revoke(&mut self, cx: &mut Context<Self>) {
        if let Some(dir) = &self.data_dir {
            if let Err(error) = trusted_folders::remove(dir, &self.root) {
                // 記録が残ると、次の起動で実行してしまうため、知らせる。
                self.message = format!("信頼の記録を消せません: {error}");
            }
        }
        self.trusted = false;
        self.status = None;
        cx.emit(GitEvent::Changed);
        cx.notify();
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if !self.trusted {
            return;
        }
        if self.running {
            self.again = true;
            return;
        }
        self.running = true;
        let root = self.root.clone();
        let found = cx
            .background_executor()
            .spawn(async move { git::status(&root) });
        cx.spawn(async move |view, cx| {
            let found = found.await;
            let _ = view.update(cx, |view, cx| {
                view.running = false;
                // 読み込みの間に取り消された結果は使わない。
                if !view.trusted {
                    return;
                }
                match found {
                    Ok(status) => {
                        view.status = Some(status);
                        view.message.clear();
                    }
                    Err(error) => {
                        view.status = None;
                        view.message = error;
                    }
                }
                cx.emit(GitEvent::Changed);
                cx.notify();
                if std::mem::take(&mut view.again) {
                    view.refresh(cx);
                }
            });
        })
        .detach();
    }

    /// ステージ済みと、そうでない変更。
    pub fn changes(&self, staged: bool) -> Vec<(char, Target)> {
        let Some(status) = &self.status else {
            return Vec::new();
        };
        status
            .files
            .iter()
            .filter_map(|file| {
                let untracked = file.index == '?';
                let mark = if staged { file.index } else { file.worktree };
                if mark == ' ' || (staged && untracked) {
                    return None;
                }
                let target = Target {
                    path: file.path.clone(),
                    relative: file.relative_path.clone(),
                    staged,
                    untracked,
                };
                Some((mark, target))
            })
            .collect()
    }

    fn section(&self, title: &'static str, staged: bool, cx: &mut Context<Self>) -> gpui::Div {
        let changes = self.changes(staged);
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .px_2()
                    .pt_1()
                    .text_color(rgb(0x8b949e))
                    .child(format!("{title}（{}）", changes.len())),
            )
            .children(
                changes
                    .into_iter()
                    .enumerate()
                    .map(|(index, (mark, target))| {
                        let color = match mark {
                            'A' | '?' => 0x3fb950,
                            'D' => 0xf85149,
                            'U' => 0xd2a8ff,
                            _ => 0xd29922,
                        };
                        div()
                            .id((title, index))
                            .px_2()
                            .flex()
                            .gap_1()
                            .hover(|style| style.bg(rgb(0x333b45)))
                            .child(
                                div()
                                    .w(px(12.))
                                    .flex_none()
                                    .text_color(rgb(color))
                                    .child(mark.to_string()),
                            )
                            .child(div().min_w_0().truncate().child(target.relative.clone()))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(GitEvent::Show(target.clone()))
                            }))
                    }),
            )
    }
}

impl Render for GitView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .px_2()
                .rounded_sm()
                .border_1()
                .border_color(rgb(0x454c56))
                .hover(|style| style.bg(rgb(0x333b45)))
                .child(label)
        };
        let view = div()
            .id("git")
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .text_size(px(12.));
        if !self.trusted {
            return view
                .p_2()
                .gap_2()
                .child(
                    "このフォルダーの Git は無効です。Git の設定はローカルのプログラムを実行できます。",
                )
                .child(
                    div().flex().child(
                        button("trust", "Git を有効にする…").on_click(
                            cx.listener(|view, _, window, cx| view.ask_trust(window, cx)),
                        ),
                    ),
                )
                .when(!self.message.is_empty(), |view| {
                    view.child(self.message.clone())
                });
        }
        let head = self.status.as_ref().map(|status| {
            let mut head = match (&status.branch, &status.commit) {
                (Some(branch), _) => branch.clone(),
                (None, Some(commit)) => format!("{commit}（ブランチなし）"),
                (None, None) => String::new(),
            };
            if let Some(operation) = status.operation {
                head.push_str(&format!("　{operation} の途中"));
            }
            head
        });
        view.child(
            div()
                .px_2()
                .py_1()
                .flex()
                .gap_1()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(head.unwrap_or_default()),
                )
                .child(
                    button("refresh", "更新")
                        .on_click(cx.listener(|view, _, _, cx| view.refresh(cx))),
                )
                .child(
                    button("revoke", "無効にする")
                        .on_click(cx.listener(|view, _, _, cx| view.revoke(cx))),
                ),
        )
        .when(!self.message.is_empty(), |view| {
            view.child(div().px_2().child(self.message.clone()))
        })
        .when(self.status.is_some(), |view| {
            view.child(self.section("ステージ済み", true, cx))
                .child(self.section("変更", false, cx))
        })
    }
}
