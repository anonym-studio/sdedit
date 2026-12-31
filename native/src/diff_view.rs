//! 1ファイルの差分のタブ（GT1）。左右と Unified を切り替え、変更箇所を前後に移動する。

use crate::i18n::tr;
use crate::theme;
use crate::trf;
use std::{ops::Range, path::PathBuf};

use gpui::prelude::*;
use gpui::{
    canvas, div, list, px, rgb, AnyElement, App, ClipboardItem, Context, EventEmitter, FocusHandle,
    Focusable, HighlightStyle, KeyDownEvent, ListAlignment, ListOffset, ListState, MouseButton,
    StyledText, WeakEntity, Window,
};
use gpui_kit::component::highlighter::{HighlightTheme, SyntaxHighlighter};
use gpui_kit::component::{ActiveTheme as _, Rope};
use sdedit_core::git;

use crate::diff::{self, Diff, Kind, Line};

/// 表示する差分。
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub path: PathBuf,
    pub relative: String,
    pub staged: bool,
    pub untracked: bool,
}

/// 行ごとの、言語の色分け。
type Colors = Vec<Vec<(Range<usize>, HighlightStyle)>>;

/// 追加した側と削除した側を、それぞれ1つの内容にまとめて色分けする。前後の行は
/// 追加した側で色分けする。
fn colors(diff: &Diff, language: &str, theme: &HighlightTheme) -> Colors {
    let mut found = vec![Vec::new(); diff.lines.len()];
    if language == "plaintext" {
        return found;
    }
    for old in [true, false] {
        let mut text = String::new();
        let mut places = Vec::new();
        for (index, line) in diff.lines.iter().enumerate() {
            let taken = match line.kind {
                Kind::Removed => old,
                Kind::Added => !old,
                Kind::Context => true,
                Kind::Hunk | Kind::Note => false,
            };
            if taken {
                places.push((index, text.len()..text.len() + line.text.len()));
                text.push_str(&line.text);
                text.push('\n');
            }
        }
        let mut highlighter = SyntaxHighlighter::new(language);
        highlighter.update(None, &Rope::from(text.as_str()), None);
        let styles = highlighter.styles(&(0..text.len()), theme);
        for (index, place) in places {
            // 両方に入れた行は、後で処理する追加した側を使う。
            found[index] = styles
                .iter()
                .filter_map(|(range, style)| {
                    let start = range.start.max(place.start);
                    let end = range.end.min(place.end);
                    (start < end && *style != HighlightStyle::default())
                        .then(|| (start - place.start..end - place.start, *style))
                })
                .collect();
        }
    }
    found
}

/// 選んでいる文字。列は、左右表示の旧側（`Some(true)`）か新側、Unified なら `None`。
/// 位置は、`Diff::lines` の番号とバイト位置。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Selection {
    column: Option<bool>,
    anchor: (usize, usize),
    head: (usize, usize),
}

impl Selection {
    /// `line` のうち、選んでいる範囲。
    fn range(&self, line: usize, kind: Kind, length: usize) -> Option<Range<usize>> {
        let shown = !matches!(
            (self.column, kind),
            (_, Kind::Hunk | Kind::Note) | (Some(true), Kind::Added) | (Some(false), Kind::Removed)
        );
        let (from, to) = (self.anchor.min(self.head), self.anchor.max(self.head));
        if !shown || line < from.0 || line > to.0 {
            return None;
        }
        let start = if line == from.0 { from.1 } else { 0 };
        let end = if line == to.0 { to.1 } else { length };
        Some(start.min(length)..end.min(length))
    }

    fn text(&self, diff: &Diff) -> String {
        let lines: Vec<_> = diff
            .lines
            .iter()
            .enumerate()
            .filter_map(|(index, line)| {
                let range = self.range(index, line.kind, line.text.len())?;
                line.text.get(range)
            })
            .collect();
        lines.join("\n")
    }
}

/// これより狭い欄では、左右表示をやめる（行が数文字ごとに折り返すため）。
const SIDE_WIDTH: f32 = 520.;

#[derive(Debug)]
pub enum DiffEvent {
    OpenFile(PathBuf),
}

pub struct DiffView {
    root: PathBuf,
    pub target: Target,
    pub diff: Diff,
    colors: Colors,
    selection: Option<Selection>,
    pub side: bool,
    /// 利用者が表示の形を選んだか。選ぶまでは、欄の幅に合わせる。
    chosen: bool,
    pub message: String,
    list: ListState,
    focus: FocusHandle,
    generation: u64,
}

impl EventEmitter<DiffEvent> for DiffView {}

impl DiffView {
    pub fn new(root: PathBuf, target: Target, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            root,
            target,
            diff: Diff::default(),
            colors: Vec::new(),
            selection: None,
            side: true,
            chosen: false,
            message: tr("Loading…", "読み込み中…").into(),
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
            self.message = tr("Loading…", "読み込み中…").into();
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
                            (true, _) => tr("No changes", "変更はありません").into(),
                            (false, true) => tr(
                                "Large diff: showing the beginning only",
                                "大きいため、先頭だけを表示しています",
                            )
                            .into(),
                            (false, false) => String::new(),
                        };
                        let path = &view.target.path;
                        let language = crate::document::language(path, "");
                        view.colors = colors(&found, language, &cx.theme().highlight_theme);
                        view.selection = None;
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

    fn fit(&mut self, width: f32, cx: &mut Context<Self>) {
        let side = width >= SIDE_WIDTH;
        if !self.chosen && self.side != side {
            self.side = side;
            self.selection = None;
            self.reset_rows(ListOffset::default());
            cx.notify();
        }
    }

    pub fn toggle_side(&mut self, cx: &mut Context<Self>) {
        self.chosen = true;
        self.side = !self.side;
        self.selection = None;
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

    /// 行番号の欄の幅。いちばん大きい番号の桁数に合わせる。
    fn number_width(&self) -> f32 {
        let last = self
            .diff
            .lines
            .iter()
            .filter_map(|line| line.old.max(line.new))
            .max()
            .unwrap_or(0);
        last.max(1).to_string().len() as f32 * 8. + 4.
    }

    /// マウスの位置まで選ぶ。`start` なら、そこから選び直す。
    fn select(&mut self, column: Option<bool>, at: (usize, usize), start: bool) {
        match &mut self.selection {
            _ if start => {
                self.selection = Some(Selection {
                    column,
                    anchor: at,
                    head: at,
                })
            }
            Some(selection) if selection.column == column => selection.head = at,
            _ => {}
        }
    }

    fn copy(&self, cx: &mut App) {
        let text = self.selection.map(|selection| selection.text(&self.diff));
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    /// 行番号と本文。`number` は、出す行番号。
    fn cell(
        &self,
        line: Option<usize>,
        column: Option<bool>,
        numbers: &[Option<u32>],
        view: &WeakEntity<Self>,
    ) -> AnyElement {
        let index = line.unwrap_or_default();
        let syntax = line.and_then(|line| self.colors.get(line)).cloned();
        let line: Option<&Line> = line.and_then(|line| self.diff.lines.get(line));
        let cell = div().flex_1().min_w_0().flex().gap_2().px_1();
        let Some(line) = line else {
            return cell.bg(rgb(theme::sidebar())).into_any_element();
        };
        let (mark, background, strong) = match line.kind {
            Kind::Added => ("+", Some(theme::diff_added()), theme::diff_added_strong()),
            Kind::Removed => (
                "-",
                Some(theme::diff_removed()),
                theme::diff_removed_strong(),
            ),
            Kind::Hunk => ("", Some(theme::sidebar()), 0),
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
        let selected = self
            .selection
            .filter(|selection| selection.column == column)
            .and_then(|selection| selection.range(index, line.kind, line.text.len()))
            .filter(|range| !range.is_empty())
            .map(|range| {
                let style = HighlightStyle {
                    background_color: Some(rgb(theme::terminal_selection()).into()),
                    ..Default::default()
                };
                (range, style)
            });
        let styled = StyledText::new(line.text.clone()).with_highlights(gpui::combine_highlights(
            gpui::combine_highlights(syntax.unwrap_or_default(), highlight),
            selected,
        ));
        let layout = styled.layout().clone();
        let pointed = move |position| match layout.index_for_position(position) {
            Ok(at) | Err(at) => at,
        };
        let pointed_down = pointed.clone();
        let (down, moved) = (view.clone(), view.clone());
        cell.when_some(background, |cell, color| cell.bg(rgb(color)))
            .children(numbers.iter().map(|number| {
                div()
                    .w(px(self.number_width()))
                    .flex_none()
                    .text_color(rgb(theme::muted()))
                    .child(number.map(|number| number.to_string()).unwrap_or_default())
            }))
            .child(div().w(px(8.)).flex_none().child(mark))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .cursor_text()
                    .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                        let at = (index, pointed_down(event.position));
                        let _ = down.update(cx, |view, cx| {
                            window.focus(&view.focus, cx);
                            view.select(column, at, !event.modifiers.shift);
                            cx.notify();
                        });
                    })
                    .on_mouse_move(move |event, _, cx| {
                        if event.pressed_button != Some(MouseButton::Left) {
                            return;
                        }
                        let at = (index, pointed(event.position));
                        let _ = moved.update(cx, |view, cx| {
                            view.select(column, at, false);
                            cx.notify();
                        });
                    })
                    .child(styled),
            )
            .into_any_element()
    }

    fn row(&self, row: usize, view: &WeakEntity<Self>) -> AnyElement {
        let row_of = |line: Option<usize>| line.and_then(|line| self.diff.lines.get(line));
        let full = div().w_full().flex();
        if !self.side {
            let line = self.diff.lines.get(row);
            let numbers = line.map(|line| [line.old, line.new]).unwrap_or_default();
            return full
                .child(self.cell(line.map(|_| row), None, &numbers, view))
                .into_any_element();
        }
        let Some(&(left, right)) = self.diff.pairs.get(row) else {
            return full.into_any_element();
        };
        let (left_line, right_line) = (row_of(left), row_of(right));
        // 見出しは、幅全体に出す。
        if left == right
            && left_line.is_some_and(|line| matches!(line.kind, Kind::Hunk | Kind::Note))
        {
            return full
                .child(self.cell(left, Some(true), &[], view))
                .into_any_element();
        }
        full.child(self.cell(
            left,
            Some(true),
            &[left_line.and_then(|line| line.old)],
            view,
        ))
        .child(div().w(px(1.)).bg(rgb(theme::line())))
        .child(self.cell(
            right,
            Some(false),
            &[right_line.and_then(|line| line.new)],
            view,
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
                .border_color(rgb(theme::line()))
                .hover(|style| style.bg(rgb(theme::raised())))
                .child(label)
        };
        let kind = match (self.target.staged, self.target.untracked) {
            (true, _) => tr("Staged", "ステージ済み"),
            (false, true) => tr("Untracked", "未追跡"),
            (false, false) => tr("Unstaged", "未ステージ"),
        };
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, _, cx| {
                let key = &event.keystroke;
                if key.modifiers.platform && key.key == "c" {
                    view.copy(cx);
                    cx.stop_propagation();
                }
            }))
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
                    .flex_wrap()
                    .gap_2()
                    .child(div().flex_1().min_w_0().truncate().child(trf!(
                        "{} ({kind})",
                        "{}（{kind}）",
                        self.target.relative
                    )))
                    .child(
                        button(
                            "layout",
                            if self.side {
                                "Unified"
                            } else {
                                tr("Side by side", "左右")
                            },
                        )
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
                    .child(button("open", tr("Open file", "ファイルを開く")).on_click(
                        cx.listener(|view, _, _, cx| {
                            cx.emit(DiffEvent::OpenFile(view.target.path.clone()))
                        }),
                    )),
            )
            // 欄の幅を測る。描画の途中では状態を変えられないため、後で反映する。
            .child({
                let view = cx.entity().downgrade();
                canvas(
                    move |bounds, _, cx| {
                        let width = f32::from(bounds.size.width);
                        cx.defer(move |cx| {
                            let _ = view.update(cx, |view, cx| view.fit(width, cx));
                        });
                    },
                    |_, _, _, _| {},
                )
                .w_full()
                .h(px(0.))
            })
            .when(!self.message.is_empty(), |view| {
                view.child(
                    div()
                        .px_2()
                        .text_color(rgb(theme::muted()))
                        .child(self.message.clone()),
                )
            })
            .child(
                list(
                    self.list.clone(),
                    cx.processor(|view, row, _, cx| view.row(row, &cx.entity().downgrade())),
                )
                .flex_1(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_each_side_of_the_diff_as_code() {
        let diff = diff::parse("@@ -1,2 +1,2 @@\n fn main() {\n-let a = \"x\";\n+let b = 1;\n");
        let found = colors(&diff, "rust", &HighlightTheme::default_dark());
        assert_eq!(found.len(), diff.lines.len());
        // 見出しには色を付けず、ほかの行にはキーワードなどの色が付く。
        assert!(found[0].is_empty());
        assert!(found[1..].iter().all(|line| !line.is_empty()), "{found:?}");
        for (colors, line) in found.iter().zip(&diff.lines) {
            assert!(colors.iter().all(|(range, _)| range.end <= line.text.len()));
        }
        assert!(colors(&diff, "plaintext", &HighlightTheme::default_dark())
            .iter()
            .all(Vec::is_empty));
    }

    #[test]
    fn copies_the_selected_text_of_one_column() {
        let diff = diff::parse("@@ -1,2 +1,2 @@\n abc\n-def\n+xyz\n");
        let copy = |column, anchor, head| {
            Selection {
                column,
                anchor,
                head,
            }
            .text(&diff)
        };
        // 旧側は追加の行を、新側は削除の行を含めない。逆向きに選んでも同じ。
        assert_eq!(copy(Some(true), (1, 1), (2, 2)), "bc\nde");
        assert_eq!(copy(Some(false), (3, 2), (1, 1)), "bc\nxy");
        assert_eq!(copy(None, (2, 1), (3, 1)), "ef\nx");
    }
}
