//! ブランチの切り替えと作成、fetch、pull、push（GT1、今の版の GB1・GS1）。
//! 強制 push はしない。

use super::*;
use crate::i18n::tr;
use crate::theme;
use crate::trf;

use std::sync::atomic::AtomicBool;

use sdedit_core::git::branches;
use sdedit_core::git::remote::{self, Operation};

/// 出力のうち、画面に残す行数。
const SHOWN_LINES: usize = 12;

fn last_lines(text: &str) -> String {
    let lines: Vec<_> = text.lines().collect();
    lines[lines.len().saturating_sub(SHOWN_LINES)..].join("\n")
}

/// 途中で止まった切り替えは、一部のファイルだけが変わることがある。
fn switch_failed(error: String) -> String {
    if error.starts_with("Cancelled.") || error.starts_with("Git command timed out.") {
        trf!(
            "{error}\nThe switch was stopped. Some files may have changed.",
            "{error}\n切り替えを途中で止めました。一部のファイルが変わっている可能性があります。"
        )
    } else {
        error
    }
}

impl GitView {
    pub fn toggle_branches(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.branches_open = !self.branches_open;
        if self.branches_open {
            self.filter.update(cx, |input, cx| {
                input.set_value("", window, cx);
                input.focus(window, cx);
            });
            self.load_branches(cx);
        }
        cx.notify();
    }

    pub(super) fn load_branches(&mut self, cx: &mut Context<Self>) {
        if !self.trusted || !self.branches_open {
            return;
        }
        let root = self.root.clone();
        let found = cx
            .background_executor()
            .spawn(async move { branches::list(&root) });
        cx.spawn(async move |view, cx| {
            let found = found.await;
            let _ = view.update(cx, |view, cx| {
                if !view.trusted {
                    return;
                }
                match found {
                    Ok(found) => view.branches = Some(found),
                    Err(error) => view.notice = error,
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// 次の操作を止めて、始める。操作中の場合は `false`。
    fn begin(&mut self, label: &'static str, cx: &mut Context<Self>) -> bool {
        if !self.trusted || self.busy {
            return false;
        }
        self.busy = true;
        self.syncing = Some(label);
        self.notice.clear();
        cx.notify();
        true
    }

    fn end(&mut self, notice: String, cx: &mut Context<Self>) {
        self.busy = false;
        self.syncing = None;
        self.notice = notice;
        self.refresh(cx);
        cx.notify();
    }

    /// 実行中の操作を中止する。
    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.syncing == Some("pull") {
            self.notice = tr(
                "Cancelling. If files are already being updated, this continues until it finishes.",
                "中止しています。ファイルの更新が始まっている場合は、終わるまで続けます。",
            )
            .into();
        }
        self.operations.cancel();
        cx.notify();
    }

    /// 中止できる操作を、別のスレッドで実行する。
    fn execute(
        &mut self,
        operation: Result<std::sync::Arc<AtomicBool>, String>,
        work: impl FnOnce(&std::path::Path, &AtomicBool) -> Result<String, String> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let cancel = match operation {
            Ok(cancel) => cancel,
            Err(error) => return self.end(error, cx),
        };
        let (root, running) = (self.root.clone(), cancel.clone());
        let done = cx
            .background_executor()
            .spawn(async move { work(&root, &running) });
        cx.spawn(async move |view, cx| {
            let done = done.await;
            let _ = view.update(cx, |view, cx| {
                view.operations.finish(&cancel);
                view.end(last_lines(&done.unwrap_or_else(|error| error)), cx);
            });
        })
        .detach();
    }

    /// 未コミットの変更がある場合は、確認してから切り替える。
    pub fn switch(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        if !self.begin(tr("Switch", "切り替え"), cx) {
            return;
        }
        let root = self.root.clone();
        let changed = cx
            .background_executor()
            .spawn(async move { branches::has_changes(&root) });
        cx.spawn_in(window, async move |view, cx| {
            let changed = changed.await;
            if let Ok(true) = changed {
                let Ok(answer) = view.update_in(cx, |_, window, cx| {
                    window.prompt(
                        PromptLevel::Warning,
                        &i18n::confirm_branch_switch(!crate::i18n::english(), &name),
                        None,
                        &[tr("Switch", "切り替える"), tr("Cancel", "キャンセル")],
                        cx,
                    )
                }) else {
                    return;
                };
                if answer.await != Ok(0) {
                    let _ = view.update(cx, |view, cx| view.end(String::new(), cx));
                    return;
                }
            }
            let _ = view.update(cx, |view, cx| match changed {
                // 確認の間に信頼を取り消した場合は、実行しない。
                Ok(_) if view.trusted => {
                    let operation = view.operations.start_switch();
                    view.execute(
                        operation,
                        move |root, cancel| {
                            branches::switch(root, &name, cancel)
                                .map(|()| trf!("Switched to {name}", "{name} に切り替えました"))
                                .map_err(switch_failed)
                        },
                        cx,
                    )
                }
                Ok(_) => view.end(String::new(), cx),
                Err(error) => view.end(error, cx),
            });
        })
        .detach();
    }

    pub fn create(&mut self, name: String, cx: &mut Context<Self>) {
        if !self.begin(tr("Switch", "切り替え"), cx) {
            return;
        }
        let operation = self.operations.start_switch();
        self.execute(
            operation,
            move |root, cancel| {
                branches::create(root, &name, cancel)
                    .map(|()| trf!("Created {name}", "{name} を作成しました"))
                    .map_err(switch_failed)
            },
            cx,
        );
    }

    /// push で上流を設定する場合は、確認する。
    pub fn sync(&mut self, operation: Operation, window: &mut Window, cx: &mut Context<Self>) {
        let label = match operation {
            Operation::Fetch => "fetch",
            Operation::Pull => "pull",
            Operation::Push => "push",
        };
        if !self.begin(label, cx) {
            return;
        }
        let root = self.root.clone();
        let plan = cx.background_executor().spawn(async move {
            (operation == Operation::Push)
                .then(|| remote::plan_push(&root))
                .transpose()
        });
        cx.spawn_in(window, async move |view, cx| {
            let plan = plan.await;
            if let Ok(Some(push)) = &plan {
                if push.set_upstream {
                    let Ok(answer) = view.update_in(cx, |_, window, cx| {
                        window.prompt(
                            PromptLevel::Info,
                            &i18n::confirm_push_upstream(!crate::i18n::english(), &push.branch, &push.remote),
                            None,
                            &[tr("Push", "push する"), tr("Cancel", "キャンセル")],
                            cx,
                        )
                    }) else {
                        return;
                    };
                    if answer.await != Ok(0) {
                        let _ = view.update(cx, |view, cx| view.end(String::new(), cx));
                        return;
                    }
                }
            }
            let _ = view.update(cx, |view, cx| match plan {
                Ok(push) if view.trusted => {
                    let running = view.operations.start();
                    view.execute(
                        running,
                        move |root, cancel| {
                            remote::execute(root, operation, push.as_ref(), cancel)
                                .map(|output| trf!("Done.\n{output}", "完了しました。\n{output}"))
                                .map_err(|error| match operation {
                                    Operation::Pull if error != "Cancelled." => trf!("{error}\nPull only fast-forwards. If both sides have commits, merge or rebase in a terminal.", "{error}\npull は fast-forward だけを行います。両側にコミットがある場合は、端末でマージまたはリベースしてください。"
                                    ),
                                    _ => error,
                                })
                        },
                        cx,
                    )
                }
                Ok(_) => view.end(String::new(), cx),
                Err(error) => view.end(error, cx),
            });
        })
        .detach();
    }

    /// ブランチの一覧と、同期のボタン。
    pub(super) fn branch_panel(&self, cx: &mut Context<Self>) -> gpui::Div {
        let typed = self.filter.read(cx).value().trim().to_owned();
        let found = self.branches.as_ref();
        let names = found
            .map(|found| found.names.as_slice())
            .unwrap_or_default();
        let current = found.and_then(|found| found.current.clone());
        let lower = typed.to_lowercase();
        let create = (!typed.is_empty() && found.is_some() && !names.contains(&typed)).then(|| {
            let name = typed.clone();
            row("create", 0)
                .text_color(rgb(theme::accent()))
                .child(trf!("Create \"{typed}\"", "「{typed}」を作成"))
                .on_click(cx.listener(move |view, _, _, cx| view.create(name.clone(), cx)))
        });
        let upstream = found.map(|found| match (&found.upstream, &found.track) {
            (Some(upstream), Some(track)) => trf!(
                "Upstream: {upstream} ({track})",
                "上流: {upstream}（{track}）"
            ),
            (Some(upstream), None) => trf!("Upstream: {upstream}", "上流: {upstream}"),
            (None, _) => tr("No upstream", "上流はありません").into(),
        });
        div()
            .flex()
            .flex_col()
            .pb_1()
            .border_b_1()
            .border_color(rgb(theme::line()))
            .child(div().px_2().py_1().child(Input::new(&self.filter)))
            .child(
                div()
                    .id("branches")
                    .max_h(px(160.))
                    .overflow_y_scroll()
                    .children(
                        names
                            .iter()
                            .filter(|name| name.to_lowercase().contains(&lower))
                            .enumerate()
                            .map(|(index, name)| {
                                let here = current.as_ref() == Some(name);
                                let target = name.clone();
                                row("branch", index)
                                    .child(div().w(px(12.)).child(if here { "✓" } else { "" }))
                                    .child(div().min_w_0().truncate().child(name.clone()))
                                    .when(!here, |row| {
                                        row.on_click(cx.listener(move |view, _, window, cx| {
                                            view.switch(target.clone(), window, cx)
                                        }))
                                    })
                            }),
                    )
                    .children(create),
            )
            .child(
                div()
                    .px_2()
                    .text_color(rgb(theme::muted()))
                    .child(upstream.unwrap_or_default()),
            )
    }

    pub(super) fn sync_buttons(&self, cx: &mut Context<Self>) -> gpui::Div {
        let buttons = div().px_2().py_1().flex().gap_1();
        if let Some(label) = self.syncing {
            return buttons
                .child(
                    div()
                        .flex_1()
                        .child(trf!("Running {label}…", "{label} を実行中…")),
                )
                .child(
                    bordered("stop", tr("Cancel", "中止"))
                        .on_click(cx.listener(|view, _, _, cx| view.cancel(cx))),
                );
        }
        let sync = |label: &'static str, operation: Operation, cx: &mut Context<Self>| {
            bordered(label, label)
                .on_click(cx.listener(move |view, _, window, cx| view.sync(operation, window, cx)))
        };
        buttons
            .child(sync("fetch", Operation::Fetch, cx))
            .child(sync("pull", Operation::Pull, cx))
            .child(sync("push", Operation::Push, cx))
    }
}

fn row(id: &'static str, index: usize) -> gpui::Stateful<gpui::Div> {
    div()
        .id((id, index))
        .px_2()
        .flex()
        .gap_1()
        .hover(|style| style.bg(rgb(theme::raised())))
}
