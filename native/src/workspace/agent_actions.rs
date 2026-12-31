//! 行へのコメントと、端末へ送る操作（AI1）。

use gpui_kit::component::input::RopeExt as _;

use super::*;
use crate::agent::{self, Comment, Comments};
use crate::agent_view::{CommentsEvent, CommentsView, SendDialog, SendEvent, Target};

impl Workspace {
    fn comment_store(&self) -> Option<Comments> {
        let dir = self.store.as_ref()?.dir();
        Some(Comments::new(dir, self.folder.as_ref()?))
    }

    /// カーソルの行に付けるコメントを、入力してもらう。
    pub(super) fn add_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.current_editor(window, cx) else {
            return;
        };
        let (path, line, text) = {
            let editor = editor.read(cx);
            let state = editor.state.read(cx);
            let row = state.cursor_position().line;
            let text = state
                .value()
                .split('\n')
                .nth(row as usize)
                .unwrap_or_default()
                .trim_end_matches('\r')
                .to_owned();
            (editor.document.path.clone(), row + 1, text)
        };
        let relative_path = self.relative(&path);
        let placeholder = trf!("Comment on line {line}", "{line}行目へのコメント");
        self.prompt_comment(
            placeholder,
            String::new(),
            window,
            cx,
            move |workspace, body, window, cx| {
                let comment = Comment {
                    relative_path: relative_path.clone(),
                    line,
                    text: text.clone(),
                    body,
                    sent: false,
                };
                workspace.change_comments(|list| list.push(comment), window, cx);
                workspace.show_comments(window, cx);
            },
        );
    }

    /// 1行の入力欄を出し、Enter で確定する。空の場合は何もしない。
    fn prompt_comment(
        &mut self,
        placeholder: String,
        body: String,
        window: &mut Window,
        cx: &mut Context<Self>,
        done: impl Fn(&mut Self, String, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .default_value(body)
        });
        cx.subscribe_in(
            &input,
            window,
            move |workspace, input, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => {
                    let body = input.read(cx).value().to_string();
                    workspace.line_prompt = None;
                    if !body.trim().is_empty() {
                        done(workspace, body, window, cx);
                    }
                    cx.notify();
                }
                InputEvent::Blur => {
                    workspace.line_prompt = None;
                    cx.notify();
                }
                _ => {}
            },
        )
        .detach();
        input.update(cx, |input, cx| input.focus(window, cx));
        self.line_prompt = Some(input);
        cx.notify();
    }

    /// コメントのある行を、開いているエディタの行番号の横に示す。
    pub(super) fn mark_comments(&mut self, cx: &mut Context<Self>) {
        let comments = self
            .comment_store()
            .map_or_else(Vec::new, |store| store.load());
        for editor in self.editors.clone() {
            let path = editor.read(cx).document.path.clone();
            let relative = self.relative(&path);
            let rows = comments
                .iter()
                .filter(|comment| comment.relative_path == relative)
                .filter_map(|comment| (comment.line as usize).checked_sub(1))
                .collect();
            editor.update(cx, |editor, cx| editor.set_commented(rows, cx));
        }
    }

    fn change_comments(
        &mut self,
        change: impl FnOnce(&mut Vec<Comment>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(store) = self.comment_store() else {
            return;
        };
        if let Err(error) = store.change(change) {
            editing::report(
                tr("Cannot save the comment", "コメントを保存できません"),
                &error,
                window,
                cx,
            );
        }
        let root = self.folder.clone().unwrap_or_default();
        if let Some(view) = &self.comments_view {
            let comments = store.load();
            view.update(cx, |view, cx| {
                view.set(comments, &root);
                cx.notify();
            });
        }
        self.mark_comments(cx);
    }

    pub(super) fn show_comments(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(store) = self.comment_store() else {
            return;
        };
        let view = match &self.comments_view {
            // 開き直した時は、行の内容を確かめ直す。
            Some(view) => {
                let root = self.folder.clone().unwrap_or_default();
                view.update(cx, |view, cx| {
                    view.set(store.load(), &root);
                    cx.notify();
                });
                view.clone()
            }
            None => {
                let root = self.folder.clone().unwrap_or_default();
                let view = cx.new(|cx| CommentsView::new(store.load(), &root, cx));
                cx.subscribe_in(&view, window, |workspace, view, event, window, cx| {
                    let comments = view.read(cx).comments.clone();
                    match event {
                        CommentsEvent::Open(index) => {
                            let (Some(comment), Some(root)) =
                                (comments.get(*index), workspace.folder.clone())
                            else {
                                return;
                            };
                            let position =
                                lsp_types::Position::new(comment.line.saturating_sub(1), 0);
                            let path = root.join(&comment.relative_path);
                            workspace.open_position(&path, position, window, cx);
                        }
                        CommentsEvent::Edit(index) => {
                            let Some(old) = comments.get(*index).cloned() else {
                                return;
                            };
                            let placeholder = tr("Comment", "コメント").to_owned();
                            workspace.prompt_comment(
                                placeholder,
                                old.body.clone(),
                                window,
                                cx,
                                move |workspace, body, window, cx| {
                                    workspace.change_comments(
                                        |list| {
                                            for comment in list.iter_mut().filter(|c| **c == old) {
                                                comment.body = body.clone();
                                                comment.sent = false;
                                            }
                                        },
                                        window,
                                        cx,
                                    );
                                },
                            );
                        }
                        CommentsEvent::Delete(index) => {
                            let Some(gone) = comments.get(*index).cloned() else {
                                return;
                            };
                            workspace.change_comments(
                                |list| list.retain(|comment| *comment != gone),
                                window,
                                cx,
                            );
                        }
                        CommentsEvent::SendUnsent => {
                            let unsent: Vec<_> = comments
                                .into_iter()
                                .filter(|comment| !comment.sent)
                                .collect();
                            if !unsent.is_empty() {
                                let text = agent::comments(&unsent);
                                workspace.confirm_send(text, unsent, window, cx);
                            }
                        }
                    }
                })
                .detach();
                self.comments_view = Some(view.clone());
                view
            }
        };
        self.open_tool(tools::COMMENTS, view, window, cx);
    }

    /// 今のエディタか端末の選択範囲を送る。
    pub(super) fn send_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.current(window, cx);
        let terminal = current.and_then(|panel| {
            self.tabs
                .iter()
                .find(|tab| PanelId::from(tab.entity_id()) == panel)
        });
        let text = if let Some(tab) = terminal {
            let tab = tab.read(cx);
            tab.view
                .read(cx)
                .selected_text()
                .map(|text| agent::terminal_output(&tab.label(), &text))
        } else if let Some(editor) = self.current_editor(window, cx) {
            let editor = editor.read(cx);
            let state = editor.state.read(cx);
            let selected = state.selected_text().to_string();
            let range = state.selections().first().map(|(range, _)| range.clone());
            range.filter(|_| !selected.is_empty()).map(|range| {
                let text = state.text();
                let from = text.offset_to_position(range.start).line;
                let end = text.offset_to_position(range.end);
                // 行の先頭で終わる選択は、その行を含めない。
                let to = match end.character {
                    0 => end.line.saturating_sub(1).max(from),
                    _ => end.line,
                };
                let path = self.relative(&editor.document.path);
                agent::selection(&path, from + 1, to + 1, &selected)
            })
        } else {
            None
        };
        if let Some(text) = text {
            self.confirm_send(text, Vec::new(), window, cx);
        }
    }

    pub(super) fn send_problems(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rows: Vec<_> = self
            .problem_rows()
            .into_iter()
            .map(|row| row.text)
            .collect();
        if !rows.is_empty() {
            self.confirm_send(rows.join("\n") + "\n", Vec::new(), window, cx);
        }
    }

    pub(super) fn confirm_send(
        &mut self,
        text: String,
        comments: Vec<Comment>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // 最後に送った端末を先頭にする。
        let mut tabs = self.tabs.clone();
        tabs.sort_by_key(|tab| Some(tab.entity_id()) != self.last_sent);
        let ids: Vec<_> = tabs.iter().map(|tab| tab.entity_id()).collect();
        let targets = tabs
            .iter()
            .map(|tab| {
                let tab = tab.read(cx);
                Target {
                    title: tab.label(),
                    view: tab.view.downgrade(),
                }
            })
            .collect();
        let dialog = cx.new(|cx| SendDialog::new(text, targets, window, cx));
        cx.subscribe_in(
            &dialog,
            window,
            move |workspace, dialog, event, window, cx| {
                workspace.send_dialog = None;
                if let SendEvent::Sent = event {
                    let target = ids.get(dialog.read(cx).selected).copied();
                    workspace.last_sent = target;
                    if !comments.is_empty() {
                        let sent = comments.clone();
                        workspace.change_comments(
                            |list| {
                                for comment in list.iter_mut() {
                                    comment.sent |= sent.contains(comment);
                                }
                            },
                            window,
                            cx,
                        );
                    }
                    if let Some(id) = target {
                        workspace.focus_panel(PanelId::from(id), window, cx);
                    }
                }
                cx.notify();
            },
        )
        .detach();
        self.send_dialog = Some(dialog);
        cx.notify();
    }
}
