//! サイドバーの Git の変更一覧（GT1）。フォルダーを信頼するまで、`git` を実行しない。

mod branches;

use crate::i18n::tr;
use crate::theme;
use crate::trf;
use std::path::PathBuf;

use gpui::prelude::*;
use gpui::{div, px, rgb, Context, Entity, EventEmitter, PromptLevel, SharedString, Window};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use sdedit_core::git::branches::Branches;
use sdedit_core::git::remote::Running;
use sdedit_core::git::{self, conflicts, GitStatus};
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
    /// コミットのメッセージ。
    pub input: Entity<InputState>,
    /// ステージやコミットの実行中。終わるまで次の操作を受け付けない。
    busy: bool,
    /// 直近の操作の結果。一覧の読み直しでは消さない。
    pub notice: String,
    /// ブランチの一覧を開いている。
    pub branches_open: bool,
    pub branches: Option<Branches>,
    /// ブランチの絞り込みと、新しい名前。
    pub filter: Entity<InputState>,
    /// 中止できる操作の実行中に出す名前。
    pub syncing: Option<&'static str>,
    operations: Running,
}

impl EventEmitter<GitEvent> for GitView {}

impl GitView {
    pub fn new(
        root: PathBuf,
        data_dir: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr("Commit message", "コミットのメッセージ"))
        });
        cx.subscribe_in(
            &input,
            window,
            |view, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => view.commit(window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            },
        )
        .detach();
        let filter = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr(
                "Filter or create a branch",
                "ブランチ名で絞り込み／作成",
            ))
        });
        cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        // 案内文は作ったときの言語のままになるため、切り替えに合わせて入れ直す。
        crate::settings::observe(cx, window, |view: &mut Self, window, cx| {
            view.input.update(cx, |input, cx| {
                input.set_placeholder(tr("Commit message", "コミットのメッセージ"), window, cx)
            });
            view.filter.update(cx, |input, cx| {
                let text = tr("Filter or create a branch", "ブランチ名で絞り込み／作成");
                input.set_placeholder(text, window, cx)
            });
        })
        .detach();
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
            input,
            busy: false,
            notice: String::new(),
            branches_open: false,
            branches: None,
            filter,
            syncing: None,
            operations: Running::default(),
        };
        view.refresh(cx);
        view
    }

    /// 信頼するか、利用者に確認する。
    pub fn ask_trust(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let answer = window.prompt(
            PromptLevel::Warning,
            &i18n::confirm_git_trust(!crate::i18n::english(), &self.root),
            None,
            &[tr("Trust", "信頼する"), tr("Cancel", "キャンセル")],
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
                self.message = trf!(
                    "Cannot remove the trust record: {error}",
                    "信頼の記録を消せません: {error}"
                );
            }
        }
        self.trusted = false;
        // fetch などは中止する。切り替えは、中途半端にならないように続ける。
        self.operations.abandon();
        self.busy = false;
        self.syncing = None;
        self.branches = None;
        self.branches_open = false;
        self.status = None;
        self.notice.clear();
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
                        view.load_branches(cx);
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

    /// `git` を別のスレッドで実行し、終わったら一覧を読み直す。
    fn run(
        &mut self,
        work: impl FnOnce(&std::path::Path) -> Result<String, String> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.trusted || self.busy {
            return;
        }
        self.busy = true;
        self.notice.clear();
        let root = self.root.clone();
        let done = cx.background_executor().spawn(async move { work(&root) });
        cx.spawn_in(window, async move |view, cx| {
            let done = done.await;
            let _ = view.update_in(cx, |view, _, cx| {
                view.busy = false;
                view.notice = done.unwrap_or_else(|error| error);
                view.refresh(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// ステージする。`file` がなければ、フォルダー全体。
    /// 競合の記号が残っている場合は、先に確認する。
    pub fn stage(&mut self, file: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.trusted || self.busy {
            return;
        }
        let (root, checked) = (self.root.clone(), file.clone());
        let unresolved = cx
            .background_executor()
            .spawn(async move { conflicts::unresolved(&root, checked.as_deref()) });
        cx.spawn_in(window, async move |view, cx| {
            let unresolved = unresolved.await;
            let answer = match &unresolved {
                Ok(files) if !files.is_empty() => Some(view.update_in(cx, |_, window, cx| {
                    window.prompt(
                        PromptLevel::Warning,
                        &i18n::confirm_stage_conflicts(!crate::i18n::english(), files),
                        None,
                        &[tr("Stage", "ステージする"), tr("Cancel", "キャンセル")],
                        cx,
                    )
                })),
                _ => None,
            };
            if let Some(answer) = answer {
                let Ok(answer) = answer else {
                    return;
                };
                if answer.await != Ok(0) {
                    return;
                }
            }
            let _ = view.update_in(cx, |view, window, cx| match unresolved {
                Ok(_) => view.run(
                    move |root| {
                        match &file {
                            Some(file) => git::set_staged(root, file, true),
                            None => git::set_all_staged(root, true),
                        }
                        .map(|()| String::new())
                    },
                    window,
                    cx,
                ),
                Err(error) => {
                    view.notice = error;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn unstage(&mut self, file: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        self.run(
            move |root| {
                match &file {
                    Some(file) => git::set_staged(root, file, false),
                    None => git::set_all_staged(root, false),
                }
                .map(|()| String::new())
            },
            window,
            cx,
        );
    }

    pub fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let message = self.input.read(cx).value().to_string();
        if !self.trusted || self.busy || message.trim().is_empty() {
            return;
        }
        if self.changes(true).is_empty() {
            self.notice = tr(
                "There are no staged changes",
                "ステージ済みの変更がありません",
            )
            .into();
            cx.notify();
            return;
        }
        self.busy = true;
        self.notice = tr("Committing…", "コミット中…").into();
        let (root, sent) = (self.root.clone(), message.clone());
        let done = cx
            .background_executor()
            .spawn(async move { git::commit(&root, &sent) });
        cx.spawn_in(window, async move |view, cx| {
            let done = done.await;
            let _ = view.update_in(cx, |view, window, cx| {
                view.busy = false;
                match done {
                    Ok(()) => {
                        view.notice = tr("Committed", "コミットしました").into();
                        // 実行中に書き足した内容は残す。
                        view.input.update(cx, |input, cx| {
                            if input.value() == message.as_str() {
                                input.set_value("", window, cx);
                            }
                        });
                    }
                    Err(error) => view.notice = error,
                }
                view.refresh(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// 確認してから、未ステージの変更を破棄する。未追跡のファイルは削除する。
    pub fn discard(&mut self, file: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if !self.trusted || self.busy {
            return;
        }
        let check = |cx: &gpui::AsyncWindowContext, root: PathBuf, file: PathBuf| {
            cx.background_executor()
                .spawn(async move { git::is_untracked(&root, &file) })
        };
        let root = self.root.clone();
        cx.spawn_in(window, async move |view, cx| {
            let untracked = match check(cx, root.clone(), file.clone()).await {
                Ok(untracked) => untracked,
                Err(error) => {
                    let _ = view.update(cx, |view, cx| {
                        view.notice = error;
                        cx.notify();
                    });
                    return;
                }
            };
            let Ok(answer) = view.update_in(cx, |_, window, cx| {
                window.prompt(
                    PromptLevel::Warning,
                    &i18n::confirm_git_discard(!crate::i18n::english(), untracked, &file),
                    None,
                    &[
                        if untracked {
                            tr("Delete", "削除する")
                        } else {
                            tr("Discard", "破棄する")
                        },
                        tr("Cancel", "キャンセル"),
                    ],
                    cx,
                )
            }) else {
                return;
            };
            if answer.await != Ok(0) {
                return;
            }
            let _ = view.update_in(cx, |view, window, cx| {
                view.run(
                    move |root| {
                        // 確認の間に状態が変わると、確認と違うことをするため、やめる。
                        if git::is_untracked(root, &file)? != untracked {
                            return Err(tr(
                                "Nothing was discarded because the state changed",
                                "状態が変わったため、破棄しませんでした",
                            )
                            .into());
                        }
                        git::discard(root, &file, untracked).map(|()| String::new())
                    },
                    window,
                    cx,
                )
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
        // 行を押すと差分が開くため、ボタンの操作は行に伝えない。
        let button = |id: (&'static str, usize), label: &'static str| {
            div()
                .id(SharedString::from(format!("{}-{}", id.0, id.1)))
                .flex_none()
                .px_1()
                .rounded_sm()
                .text_color(rgb(theme::muted()))
                .hover(|style| {
                    style
                        .bg(rgb(theme::line()))
                        .text_color(rgb(theme::selected_fg()))
                })
                .child(label)
        };
        let all = button(
            (title, usize::MAX),
            if staged {
                tr("Unstage All", "すべて解除")
            } else {
                tr("Stage All", "すべてステージ")
            },
        )
        .on_click(cx.listener(move |view, _, window, cx| match staged {
            true => view.unstage(None, window, cx),
            false => view.stage(None, window, cx),
        }));
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .px_2()
                    .pt_1()
                    .flex()
                    .text_color(rgb(theme::muted()))
                    .child(div().flex_1().child(trf!(
                        "{title} ({})",
                        "{title}（{}）",
                        changes.len()
                    )))
                    .when(!changes.is_empty(), |header| header.child(all)),
            )
            .children(
                changes
                    .into_iter()
                    .enumerate()
                    .map(|(index, (mark, target))| {
                        let color = match mark {
                            'A' | '?' => theme::added_mark(),
                            'D' | 'U' => theme::danger(),
                            _ => theme::modified_mark(),
                        };
                        let file = target.path.clone();
                        let toggle = button(
                            (if staged { "unstage" } else { "stage" }, index),
                            if staged { "−" } else { "＋" },
                        )
                        .on_click(cx.listener(
                            move |view, _, window, cx| {
                                cx.stop_propagation();
                                match staged {
                                    true => view.unstage(Some(file.clone()), window, cx),
                                    false => view.stage(Some(file.clone()), window, cx),
                                }
                            },
                        ));
                        let file = target.path.clone();
                        let discard = (!staged).then(|| {
                            button(("discard", index), tr("Discard", "破棄")).on_click(cx.listener(
                                move |view, _, window, cx| {
                                    cx.stop_propagation();
                                    view.discard(file.clone(), window, cx)
                                },
                            ))
                        });
                        div()
                            .id((title, index))
                            .px_2()
                            .flex()
                            .gap_1()
                            .hover(|style| style.bg(rgb(theme::raised())))
                            .child(
                                div()
                                    .w(px(12.))
                                    .flex_none()
                                    .text_color(rgb(color))
                                    .child(mark.to_string()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(target.relative.clone()),
                            )
                            .children(discard)
                            .child(toggle)
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(GitEvent::Show(target.clone()))
                            }))
                    }),
            )
    }
}

impl Render for GitView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let button = bordered;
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
                    tr("Git is off for this folder. Git configuration can run local programs.", "このフォルダーの Git は無効です。Git の設定はローカルのプログラムを実行できます。"),
                )
                .child(
                    div().flex().child(
                        button("trust", tr("Enable Git…", "Git を有効にする…")).on_click(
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
                (None, Some(commit)) => trf!("{commit} (no branch)", "{commit}（ブランチなし）"),
                (None, None) => String::new(),
            };
            if let Some(operation) = status.operation {
                head.push_str(&trf!(" {operation} in progress", "　{operation} の途中"));
            }
            head
        });
        view.child(
            div()
                .px_2()
                .py_1()
                .flex()
                .gap_1()
                // 名前を押すと、ブランチの一覧を開く。
                .child(
                    div()
                        .id("head")
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .hover(|style| style.bg(rgb(theme::raised())))
                        .child(format!("{} ▾", head.unwrap_or_default()))
                        .on_click(
                            cx.listener(|view, _, window, cx| view.toggle_branches(window, cx)),
                        ),
                )
                .child(
                    button("refresh", tr("Refresh", "更新"))
                        .on_click(cx.listener(|view, _, _, cx| view.refresh(cx))),
                )
                .child(
                    button("revoke", tr("Disable", "無効にする"))
                        .on_click(cx.listener(|view, _, _, cx| view.revoke(cx))),
                ),
        )
        .when(self.branches_open, |view| view.child(self.branch_panel(cx)))
        .child(self.sync_buttons(cx))
        .when(!self.message.is_empty(), |view| {
            view.child(div().px_2().child(self.message.clone()))
        })
        .when(!self.notice.is_empty(), |view| {
            view.child(
                div()
                    .px_2()
                    .text_color(rgb(theme::muted()))
                    .child(self.notice.clone()),
            )
        })
        .when(self.status.is_some(), |view| {
            let ready = !self.changes(true).is_empty()
                && !self.busy
                && !self.input.read(cx).value().trim().is_empty();
            view.child(div().px_2().py_1().child(Input::new(&self.input)))
                .child(
                    div().px_2().flex().child(
                        button("commit", tr("Commit", "コミット"))
                            .when(!ready, |button| button.text_color(rgb(theme::muted())))
                            .on_click(cx.listener(|view, _, window, cx| view.commit(window, cx))),
                    ),
                )
                .child(self.section(tr("Staged", "ステージ済み"), true, cx))
                .child(self.section(tr("Changes", "変更"), false, cx))
        })
    }
}

fn bordered(id: &'static str, label: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .px_2()
        .rounded_sm()
        .border_1()
        .border_color(rgb(theme::line()))
        .hover(|style| style.bg(rgb(theme::raised())))
        .child(label)
}
