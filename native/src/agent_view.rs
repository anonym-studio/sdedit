//! 送る内容の確認と、コメントの一覧（AI1）。

use std::path::Path;

use gpui::prelude::*;
use gpui::{
    div, px, rgb, App, Context, Entity, EventEmitter, FocusHandle, Focusable, WeakEntity, Window,
};
use gpui_kit::component::{
    dock::{BasePanel, Panel, PanelEvent},
    input::{Textarea, TextareaState},
};

use crate::agent::{self, Comment, Problem};
use crate::i18n::tr;
use crate::terminal::TerminalView;
use crate::{theme, trf};

fn button(id: impl Into<gpui::ElementId>, label: impl IntoElement) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .px_2()
        .rounded(px(5.))
        .border_1()
        .border_color(rgb(theme::line()))
        .hover(|style| style.bg(rgb(theme::raised())))
        .child(label)
}

/// 送り先の端末。
pub struct Target {
    pub title: String,
    pub view: WeakEntity<TerminalView>,
}

#[derive(Debug)]
pub enum SendEvent {
    /// 送った。コメントの番号は、送ったことを記録する。
    Sent,
    Cancel,
}

/// 内容と宛先を確認する。ここで承認した場合だけ端末に入力し、Enter は送らない。
pub struct SendDialog {
    pub text: Entity<TextareaState>,
    targets: Vec<Target>,
    pub selected: usize,
}

impl EventEmitter<SendEvent> for SendDialog {}

impl SendDialog {
    pub fn new(
        text: String,
        targets: Vec<Target>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let text = cx.new(|cx| TextareaState::new(window, cx).default_value(text));
        cx.observe(&text, |_, _, cx| cx.notify()).detach();
        text.update(cx, |text, cx| text.focus(window, cx));
        Self {
            text,
            targets,
            selected: 0,
        }
    }

    pub fn problem(&self, cx: &App) -> Option<Problem> {
        let bracketed = self
            .targets
            .get(self.selected)
            .and_then(|target| target.view.upgrade())
            .map(|view| view.read(cx).bracketed_paste());
        agent::check(&self.text.read(cx).value(), bracketed)
    }

    pub fn send(&mut self, cx: &mut Context<Self>) {
        if self.problem(cx).is_some() {
            return;
        }
        let text = self.text.read(cx).value().trim_end().to_owned();
        if let Some(view) = self.targets[self.selected].view.upgrade() {
            view.update(cx, |view, cx| view.insert(&text, cx));
            cx.emit(SendEvent::Sent);
        }
    }
}

impl Render for SendDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let problem = self.problem(cx).map(|problem| match problem {
            Problem::Empty => tr("Nothing to send.", "送る内容がありません。"),
            Problem::Control => tr(
                "The text contains control characters.",
                "制御文字が含まれています。",
            ),
            Problem::Ended => tr("No running terminal.", "送り先の端末がありません。"),
            Problem::Multiline => tr(
                "This terminal would run each line. Send a single line.",
                "この端末では改行が実行になります。1行にしてください。",
            ),
        });
        let value = self.text.read(cx).value();
        let trimmed = value.trim_end();
        let (lines, characters) = (trimmed.split('\n').count(), trimmed.chars().count());
        div()
            .w(px(640.))
            .p_3()
            .flex()
            .flex_col()
            .gap_2()
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(theme::line()))
            .bg(rgb(theme::raised()))
            .text_size(px(12.))
            .child(div().child(tr("Send to Terminal", "端末へ送る")))
            .child(div().flex().flex_wrap().gap_2().children(
                self.targets.iter().enumerate().map(|(index, target)| {
                    button(("target", index), target.title.clone())
                        .when(index == self.selected, |button| {
                            button.bg(rgb(theme::sidebar()))
                        })
                        .on_click(cx.listener(move |dialog, _, _, cx| {
                            dialog.selected = index;
                            cx.notify();
                        }))
                }),
            ))
            .child(Textarea::new(&self.text).h(px(240.)))
            .child(div().text_color(rgb(theme::muted())).child(trf!(
                "{lines} lines, {characters} characters. Enter is not sent. Check for secrets before sending.",
                "{lines}行、{characters}文字。Enter は送りません。秘密情報が含まれていないか確認してください。"
            )))
            .children(problem.map(|problem| div().text_color(rgb(theme::danger())).child(problem)))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        button("send-cancel", tr("Cancel", "キャンセル"))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(SendEvent::Cancel))),
                    )
                    .child(
                        button("send", tr("Send", "送る"))
                            .when(problem.is_some(), |button| button.opacity(0.4))
                            .on_click(cx.listener(|dialog, _, _, cx| dialog.send(cx))),
                    ),
            )
    }
}

#[derive(Debug)]
pub enum CommentsEvent {
    Open(usize),
    Delete(usize),
    Edit(usize),
    SendUnsent,
}

pub struct CommentsView {
    pub comments: Vec<Comment>,
    /// 行の内容が変わったコメント。
    moved: Vec<bool>,
    focus: FocusHandle,
}

impl EventEmitter<PanelEvent> for CommentsView {}
impl EventEmitter<CommentsEvent> for CommentsView {}

impl CommentsView {
    pub fn new(comments: Vec<Comment>, root: &Path, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            comments: Vec::new(),
            moved: Vec::new(),
            focus: cx.focus_handle(),
        };
        view.set(comments, root);
        view
    }

    pub fn set(&mut self, comments: Vec<Comment>, root: &Path) {
        self.moved = comments.iter().map(|comment| comment.moved(root)).collect();
        self.comments = comments;
    }
}

impl Focusable for CommentsView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for CommentsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let unsent = self.comments.iter().filter(|comment| !comment.sent).count();
        div()
            .id("comments")
            .track_focus(&self.focus)
            .size_full()
            .overflow_y_scroll()
            .p_2()
            .flex()
            .flex_col()
            .gap_2()
            .text_size(px(12.))
            .child(
                div().flex().child(
                    button(
                        "send-comments",
                        trf!("Send {unsent} unsent", "未送信の{unsent}件を送る"),
                    )
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(CommentsEvent::SendUnsent))),
                ),
            )
            .children(self.comments.iter().enumerate().map(|(index, comment)| {
                let place = format!("{}:{}", comment.relative_path, comment.line);
                let sent = match comment.sent {
                    true => tr("  (sent)", "（送信済み）"),
                    false => "",
                };
                let moved = match self.moved.get(index) {
                    Some(true) => tr("  (the line has changed)", "（行の内容が変わりました）"),
                    _ => "",
                };
                div()
                    .flex()
                    .gap_2()
                    .child(
                        div()
                            .id(("comment", index))
                            .flex_1()
                            .min_w_0()
                            .hover(|style| style.bg(rgb(theme::raised())))
                            .child(format!("{place}{sent}{moved}"))
                            .child(
                                div()
                                    .truncate()
                                    .text_color(rgb(theme::muted()))
                                    .child(comment.text.trim().to_owned()),
                            )
                            .child(comment.body.clone())
                            .on_click(
                                cx.listener(move |_, _, _, cx| cx.emit(CommentsEvent::Open(index))),
                            ),
                    )
                    .child(
                        button(("edit-comment", index), tr("Edit", "編集")).on_click(
                            cx.listener(move |_, _, _, cx| cx.emit(CommentsEvent::Edit(index))),
                        ),
                    )
                    .child(
                        button(("delete-comment", index), tr("Delete", "削除")).on_click(
                            cx.listener(move |_, _, _, cx| cx.emit(CommentsEvent::Delete(index))),
                        ),
                    )
            }))
    }
}

impl BasePanel for CommentsView {
    fn panel_name(&self) -> &'static str {
        "Comments"
    }

    // 閉じる操作は `CloseTab` にそろえる。
    fn closable(&self, _: &App) -> bool {
        false
    }
}

impl Panel for CommentsView {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = cx.entity_id();
        let title = { tr("Comments", "コメント") };
        crate::tab_close::title(id, title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}
