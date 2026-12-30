//! 1ファイルの差分のタブ（GT1）。左右と Unified を切り替え、変更箇所を前後に移動する。

use crate::theme;
use std::{ops::Range, path::PathBuf};

use gpui::prelude::*;
use gpui::{
    div, list, px, rgb, AnyElement, App, Context, EventEmitter, FocusHandle, Focusable,
    HighlightStyle, ListAlignment, ListOffset, ListState, StyledText, Window,
};
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use sdedit_core::git;

use crate::diff::{self, Diff, Kind, Line};

pub const DIFF_PANEL: &str = "Diff";

/// 表示する差分。
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub path: PathBuf,
    pub relative: String,
    pub staged: bool,
    pub untracked: bool,
}

#[derive(Debug)]
pub enum DiffEvent {
    OpenFile(PathBuf),
}

pub struct DiffView {
    root: PathBuf,
    pub target: Target,
    pub diff: Diff,
    pub side: bool,
    pub message: String,
    list: ListState,
    focus: FocusHandle,
    generation: u64,
}

impl EventEmitter<PanelEvent> for DiffView {}
impl EventEmitter<DiffEvent> for DiffView {}

impl DiffView {
    pub fn new(root: PathBuf, target: Target, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            root,
            target,
            diff: Diff::default(),
            side: true,
            message: "読み込み中…".into(),
            list: ListState::new(0, ListAlignment::Top, px(200.)),
            focus: cx.focus_handle(),
            generation: 0,
        };
        view.load(cx);
        view
    }

    pub fn show(&mut self, target: Target, cx: &mut Context<Self>) {
        if self.target != target {
            self.target = target;
            self.diff = Diff::default();
            self.message = "読み込み中…".into();
            self.reset_rows(ListOffset::default());
        }
        self.load(cx);
    }

    /// 呼び出し元が、フォルダーを信頼していることを確かめる。
    pub fn load(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        let (root, target) = (self.root.clone(), self.target.clone());
        let found = cx.background_executor().spawn(async move {
            git::diff(&root, &target.path, target.staged, target.untracked)
                .map(|patch| diff::parse(&patch))
        });
        cx.spawn(async move |view, cx| {
            let found = found.await;
            let _ = view.update(cx, |view, cx| {
                if view.generation != generation {
                    return;
                }
                // 読み直しでは、見ている位置を保つ。
                let top = view.list.logical_scroll_top();
                match found {
                    Ok(found) => {
                        view.message = match (found.lines.is_empty(), found.truncated) {
                            (true, _) => "変更はありません".into(),
                            (false, true) => "大きいため、先頭だけを表示しています".into(),
                            (false, false) => String::new(),
                        };
                        view.diff = found;
                    }
                    Err(error) => {
                        view.diff = Diff::default();
                        view.message = error;
                    }
                }
                view.reset_rows(top);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn rows(&self) -> usize {
        if self.side {
            self.diff.pairs.len()
        } else {
            self.diff.lines.len()
        }
    }

    fn reset_rows(&mut self, top: ListOffset) {
        self.list.reset(self.rows());
        self.list.scroll_to(top);
    }

    pub fn toggle_side(&mut self, cx: &mut Context<Self>) {
        self.side = !self.side;
        self.reset_rows(ListOffset::default());
        cx.notify();
    }

    /// 変更箇所の見出しがある行。
    fn hunks(&self) -> Vec<usize> {
        let hunk = |line: &usize| self.diff.lines[*line].kind == Kind::Hunk;
        (0..self.rows())
            .filter(|&row| match self.side {
                true => self.diff.pairs[row].0.is_some_and(|line| hunk(&line)),
                false => hunk(&row),
            })
            .collect()
    }

    pub fn step(&mut self, next: bool, cx: &mut Context<Self>) {
        let top = self.list.logical_scroll_top().item_ix;
        let hunks = self.hunks();
        let found = match next {
            true => hunks.into_iter().find(|&row| row > top),
            false => hunks.into_iter().rev().find(|&row| row < top),
        };
        if let Some(row) = found {
            self.list.scroll_to(ListOffset {
                item_ix: row,
                offset_in_item: px(0.),
            });
            cx.notify();
        }
    }

    fn name(&self) -> String {
        self.target
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// 行番号と本文。`number` は、出す行番号。
    fn cell(line: Option<&Line>, numbers: &[Option<u32>]) -> AnyElement {
        let cell = div().flex_1().min_w_0().flex().gap_2().px_1();
        let Some(line) = line else {
            return cell.bg(rgb(theme::SIDEBAR)).into_any_element();
        };
        let (mark, background, strong) = match line.kind {
            Kind::Added => ("+", Some(theme::DIFF_ADDED), theme::DIFF_ADDED_STRONG),
            Kind::Removed => ("-", Some(theme::DIFF_REMOVED), theme::DIFF_REMOVED_STRONG),
            Kind::Hunk => ("", Some(theme::SIDEBAR), 0),
            Kind::Context | Kind::Note => ("", None, 0),
        };
        let highlight =
            line.changed
                .clone()
                .filter(|range| !range.is_empty())
                .map(|range: Range<usize>| {
                    let style = HighlightStyle {
                        background_color: Some(rgb(strong).into()),
                        ..Default::default()
                    };
                    (range, style)
                });
        cell.when_some(background, |cell, color| cell.bg(rgb(color)))
            .children(numbers.iter().map(|number| {
                div()
                    .w(px(36.))
                    .flex_none()
                    .text_color(rgb(theme::MUTED))
                    .child(number.map(|number| number.to_string()).unwrap_or_default())
            }))
            .child(div().w(px(8.)).flex_none().child(mark))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(StyledText::new(line.text.clone()).with_highlights(highlight)),
            )
            .into_any_element()
    }

    fn row(&self, row: usize) -> AnyElement {
        let row_of = |line: Option<usize>| line.and_then(|line| self.diff.lines.get(line));
        let full = div().w_full().flex();
        if !self.side {
            let line = self.diff.lines.get(row);
            let numbers = line.map(|line| [line.old, line.new]).unwrap_or_default();
            return full.child(Self::cell(line, &numbers)).into_any_element();
        }
        let Some(&(left, right)) = self.diff.pairs.get(row) else {
            return full.into_any_element();
        };
        let (left_line, right_line) = (row_of(left), row_of(right));
        // 見出しは、幅全体に出す。
        if left == right
            && left_line.is_some_and(|line| matches!(line.kind, Kind::Hunk | Kind::Note))
        {
            return full.child(Self::cell(left_line, &[])).into_any_element();
        }
        full.child(Self::cell(
            left_line,
            &[left_line.and_then(|line| line.old)],
        ))
        .child(div().w(px(1.)).bg(rgb(theme::LINE)))
        .child(Self::cell(
            right_line,
            &[right_line.and_then(|line| line.new)],
        ))
        .into_any_element()
    }
}

impl Focusable for DiffView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for DiffView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .px_2()
                .rounded_sm()
                .border_1()
                .border_color(rgb(theme::LINE))
                .hover(|style| style.bg(rgb(theme::RAISED)))
                .child(label)
        };
        let kind = match (self.target.staged, self.target.untracked) {
            (true, _) => "ステージ済み",
            (false, true) => "未追跡",
            (false, false) => "未ステージ",
        };
        div()
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .text_size(px(12.))
            .font_family("Menlo")
            .child(
                div()
                    .px_2()
                    .py_1()
                    .flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(format!("{}（{kind}）", self.target.relative)),
                    )
                    .child(
                        button("layout", if self.side { "Unified" } else { "左右" })
                            .on_click(cx.listener(|view, _, _, cx| view.toggle_side(cx))),
                    )
                    .child(
                        button("previous", "↑")
                            .on_click(cx.listener(|view, _, _, cx| view.step(false, cx))),
                    )
                    .child(
                        button("next", "↓")
                            .on_click(cx.listener(|view, _, _, cx| view.step(true, cx))),
                    )
                    .child(button("open", "ファイルを開く").on_click(cx.listener(
                        |view, _, _, cx| cx.emit(DiffEvent::OpenFile(view.target.path.clone())),
                    ))),
            )
            .when(!self.message.is_empty(), |view| {
                view.child(
                    div()
                        .px_2()
                        .text_color(rgb(theme::MUTED))
                        .child(self.message.clone()),
                )
            })
            .child(
                list(
                    self.list.clone(),
                    cx.processor(|view, row, _, _| view.row(row)),
                )
                .flex_1(),
            )
    }
}

impl BasePanel for DiffView {
    fn panel_name(&self) -> &'static str {
        DIFF_PANEL
    }

    // 閉じる操作は `CloseTab` にそろえる。
    fn closable(&self, _: &App) -> bool {
        false
    }
}

impl Panel for DiffView {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        format!("差分: {}", self.name())
    }
}
