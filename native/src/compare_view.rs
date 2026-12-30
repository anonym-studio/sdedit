//! 2つの内容の比較。ディスクと編集中の内容の競合で使う。

use std::path::PathBuf;

use gpui::prelude::*;
use gpui::{
    div, px, rgb, uniform_list, App, Context, EventEmitter, FocusHandle, Focusable, Window,
};
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use similar::TextDiff;

use crate::diff::{self, Diff, Kind};
use crate::i18n::tr;
use crate::theme;

#[derive(Debug)]
pub enum CompareEvent {
    /// ディスクの内容を読み直し、編集中の変更を捨てる。
    UseDisk(PathBuf),
    /// 編集中の内容で上書きする。
    KeepMine(PathBuf),
}

pub struct CompareView {
    pub path: PathBuf,
    pub diff: Diff,
    /// 競合の解決で開いた。どちらを残すかを選べる。
    pub choosable: bool,
    focus: FocusHandle,
}

impl EventEmitter<CompareEvent> for CompareView {}
impl EventEmitter<PanelEvent> for CompareView {}

/// 変更前から変更後への、行の差分。
pub fn compare(before: &str, after: &str) -> Diff {
    let patch = TextDiff::from_lines(before, after)
        .unified_diff()
        .context_radius(3)
        .header("before", "after")
        .to_string();
    diff::parse(&patch)
}

impl CompareView {
    pub fn new(path: PathBuf, disk: &str, mine: &str, cx: &mut Context<Self>) -> Self {
        Self {
            path,
            diff: compare(disk, mine),
            choosable: true,
            focus: cx.focus_handle(),
        }
    }

    pub fn show(&mut self, path: PathBuf, disk: &str, mine: &str, cx: &mut Context<Self>) {
        self.path = path;
        self.diff = compare(disk, mine);
        cx.notify();
    }
}

impl Focusable for CompareView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for CompareView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .px_2()
                .rounded(px(5.))
                .border_1()
                .border_color(rgb(theme::line()))
                .hover(|style| style.bg(rgb(theme::raised())))
                .child(label)
        };
        let rows = self.diff.lines.len();
        div()
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .when(self.choosable, |row| {
                        row.child(
                            div()
                                .flex_1()
                                .text_color(rgb(theme::muted()))
                                .child(tr("- on disk, + being edited", "- がディスク、+ が編集中")),
                        )
                        .child(
                            button(
                                "use-disk",
                                tr("Use the Disk Version", "ディスクの内容にする"),
                            )
                            .on_click(cx.listener(|view, _, _, cx| {
                                cx.emit(CompareEvent::UseDisk(view.path.clone()))
                            })),
                        )
                        .child(
                            button(
                                "keep-mine",
                                tr("Overwrite with Mine", "編集中の内容で上書き"),
                            )
                            .on_click(cx.listener(|view, _, _, cx| {
                                cx.emit(CompareEvent::KeepMine(view.path.clone()))
                            })),
                        )
                    }),
            )
            .child(
                uniform_list(
                    "compare",
                    rows,
                    cx.processor(|view, range: std::ops::Range<usize>, _, _| {
                        range
                            .filter_map(|index| view.diff.lines.get(index))
                            .map(|line| {
                                let (mark, background) = match line.kind {
                                    Kind::Added => ("+", Some(theme::diff_added())),
                                    Kind::Removed => ("-", Some(theme::diff_removed())),
                                    _ => (" ", None),
                                };
                                div()
                                    .h(px(18.))
                                    .px_2()
                                    .whitespace_nowrap()
                                    .font_family("Menlo")
                                    .text_size(px(12.))
                                    .when_some(background, |row, color| row.bg(rgb(color)))
                                    .child(format!("{mark} {}", line.text))
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .flex_1(),
            )
    }
}

impl BasePanel for CompareView {
    fn panel_name(&self) -> &'static str {
        "Compare"
    }

    // 閉じる操作は `CloseTab` にそろえる。
    fn closable(&self, _: &App) -> bool {
        false
    }
}

impl Panel for CompareView {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = cx.entity_id();
        let title = {
            let name = self.path.file_name().unwrap_or_default().to_string_lossy();
            format!("{}: {name}", tr("Compare", "比較"))
        };
        crate::tab_close::title(id, title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn lists_the_changed_lines() {
        let diff = super::compare("a\nb\n", "a\nc\n");
        let changed: Vec<_> = diff
            .lines
            .iter()
            .filter(|line| line.kind != crate::diff::Kind::Context)
            .filter(|line| line.kind != crate::diff::Kind::Hunk)
            .map(|line| line.text.as_str())
            .collect();
        assert_eq!(changed, ["b", "c"]);
    }
}
