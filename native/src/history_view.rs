//! コミットの履歴、コミットの内容、行ごとの最終変更（GH1、GH2）。読み取りだけを行う。

use std::path::PathBuf;

use gpui::prelude::*;
use gpui::{
    div, px, rgb, uniform_list, App, Context, EventEmitter, FocusHandle, Focusable, Window,
};
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use sdedit_core::git::history;
use serde_json::Value;

use crate::diff::{self, Kind};
use crate::i18n::tr;
use crate::{theme, trf};

/// 表示する内容。
#[derive(Clone, Debug, PartialEq)]
pub enum Subject {
    Repository,
    File(PathBuf),
    Blame(PathBuf),
}

#[derive(Clone)]
pub enum Row {
    Commit {
        hash: String,
        text: String,
    },
    /// 開いたコミットの変更ファイル。
    File {
        hash: String,
        path: String,
        old: Option<String>,
        text: String,
    },
    Text {
        kind: Kind,
        text: String,
    },
    /// 続きのコミットを読む。
    More,
}

pub struct HistoryView {
    root: PathBuf,
    subject: Subject,
    pub rows: Vec<Row>,
    /// 選んだファイルの差分。
    pub patch: Vec<Row>,
    message: String,
    generation: u64,
    focus: FocusHandle,
}

impl EventEmitter<PanelEvent> for HistoryView {}

fn field(value: &Value, name: &str) -> String {
    value[name].as_str().unwrap_or_default().to_owned()
}

fn commit_row(commit: &Value) -> Row {
    let date: String = field(commit, "date").chars().take(10).collect();
    Row::Commit {
        hash: field(commit, "hash"),
        text: format!(
            "{}  {date}  {}  {}",
            field(commit, "shortHash"),
            field(commit, "author"),
            field(commit, "subject")
        ),
    }
}

fn load(root: &std::path::Path, subject: &Subject) -> Result<Vec<Row>, String> {
    let value = |result: Result<Value, serde_json::Error>| result.map_err(|e| e.to_string());
    match subject {
        Subject::Repository | Subject::File(_) => commits(root, subject, 0),
        Subject::Blame(path) => {
            let found = value(serde_json::to_value(history::blame(root, path)?))?;
            let content = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            let commits = &found["commits"];
            Ok(found["lines"]
                .as_array()
                .into_iter()
                .flatten()
                .zip(content.lines())
                .enumerate()
                .map(|(number, (index, line))| {
                    let commit = &commits[index.as_u64().unwrap_or(0) as usize];
                    let who = match commit["uncommitted"].as_bool() {
                        Some(true) => tr("not committed", "未コミット").to_owned(),
                        _ => format!("{} {}", field(commit, "shortHash"), field(commit, "author")),
                    };
                    let text = format!("{:>5}  {who:<24.24}  {line}", number + 1);
                    match commit["uncommitted"].as_bool() {
                        Some(true) => Row::Text {
                            kind: Kind::Context,
                            text,
                        },
                        _ => Row::Commit {
                            hash: field(commit, "hash"),
                            text,
                        },
                    }
                })
                .collect())
        }
    }
}

/// 行内に出す blame。
pub fn blame(
    root: &std::path::Path,
    path: &std::path::Path,
) -> Result<crate::blame::Blame, String> {
    let found = serde_json::to_value(history::blame(root, path)?).map_err(|e| e.to_string())?;
    let saved = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let commits = &found["commits"];
    let lines = found["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|index| {
            let commit = &commits[index.as_u64().unwrap_or(0) as usize];
            (commit["uncommitted"].as_bool() != Some(true)).then(|| {
                format!(
                    "{}, {}  {}",
                    field(commit, "author"),
                    field(commit, "shortHash"),
                    field(commit, "summary")
                )
            })
        })
        .collect();
    Ok(crate::blame::Blame { saved, lines })
}

/// `skip` 件より後のコミット。
fn commits(root: &std::path::Path, subject: &Subject, skip: usize) -> Result<Vec<Row>, String> {
    let file = match subject {
        Subject::File(path) => Some(path.as_path()),
        _ => None,
    };
    let found = serde_json::to_value(history::log(root, file, skip)?).map_err(|e| e.to_string())?;
    let mut rows: Vec<_> = found["commits"]
        .as_array()
        .into_iter()
        .flatten()
        .map(commit_row)
        .collect();
    if found["hasMore"].as_bool() == Some(true) {
        rows.push(Row::More);
    }
    Ok(rows)
}

impl HistoryView {
    pub fn new(root: PathBuf, subject: Subject, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            root,
            subject: subject.clone(),
            rows: Vec::new(),
            patch: Vec::new(),
            message: String::new(),
            generation: 0,
            focus: cx.focus_handle(),
        };
        view.show(subject, cx);
        view
    }

    pub fn show(&mut self, subject: Subject, cx: &mut Context<Self>) {
        self.subject = subject.clone();
        self.rows.clear();
        self.patch.clear();
        self.message = tr("Loading…", "読み込み中…").into();
        self.generation += 1;
        let (generation, root) = (self.generation, self.root.clone());
        let found = cx
            .background_executor()
            .spawn(async move { load(&root, &subject) });
        cx.spawn(async move |view, cx| {
            let found = found.await;
            let _ = view.update(cx, |view, cx| {
                if view.generation != generation {
                    return;
                }
                match found {
                    Ok(rows) => {
                        view.message = match rows.is_empty() {
                            true => tr("No commits", "コミットはありません").into(),
                            false => String::new(),
                        };
                        view.rows = rows;
                    }
                    Err(error) => view.message = error,
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// 末尾の「続きを読む」を、次のコミットに置き換える。
    fn more(&mut self, cx: &mut Context<Self>) {
        let skip = self
            .rows
            .iter()
            .filter(|row| matches!(row, Row::Commit { .. }))
            .count();
        match commits(&self.root, &self.subject, skip) {
            Ok(rows) => {
                self.rows.retain(|row| !matches!(row, Row::More));
                self.rows.extend(rows);
            }
            Err(error) => self.message = error,
        }
        cx.notify();
    }

    /// コミットを選ぶと変更ファイルを下に出し、ファイルを選ぶと差分を出す。
    pub fn choose(&mut self, index: usize, cx: &mut Context<Self>) {
        match self.rows.get(index).cloned() {
            Some(Row::Commit { hash, .. }) => {
                if matches!(self.rows.get(index + 1), Some(Row::File { .. })) {
                    while matches!(self.rows.get(index + 1), Some(Row::File { .. })) {
                        self.rows.remove(index + 1);
                    }
                } else {
                    match history::details(&self.root, &hash)
                        .and_then(|d| serde_json::to_value(d).map_err(|e| e.to_string()))
                    {
                        Ok(details) => {
                            let files = details["files"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .map(|file| Row::File {
                                    hash: hash.clone(),
                                    path: field(file, "relativePath"),
                                    old: file["oldPath"].as_str().map(str::to_owned),
                                    text: format!(
                                        "    {} {}",
                                        field(file, "status"),
                                        field(file, "relativePath")
                                    ),
                                })
                                .collect::<Vec<_>>();
                            self.rows.splice(index + 1..index + 1, files);
                        }
                        Err(error) => self.message = error,
                    }
                }
            }
            Some(Row::File {
                hash, path, old, ..
            }) => match history::patch(&self.root, &hash, &path, old.as_deref()) {
                Ok(patch) => {
                    self.patch = diff::parse(patch.as_deref().unwrap_or_default())
                        .lines
                        .into_iter()
                        .map(|line| Row::Text {
                            kind: line.kind,
                            text: line.text,
                        })
                        .collect();
                    if self.patch.is_empty() {
                        self.message =
                            trf!("No text changes: {path}", "文字の変更はありません: {path}");
                    }
                }
                Err(error) => self.message = error,
            },
            Some(Row::More) => self.more(cx),
            _ => {}
        }
        cx.notify();
    }

    fn list(
        &self,
        id: &'static str,
        count: usize,
        patch: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        uniform_list(
            id,
            count,
            cx.processor(move |view, range: std::ops::Range<usize>, _, cx| {
                let rows = if patch { &view.patch } else { &view.rows };
                range
                    .filter_map(|index| rows.get(index).map(|row| (index, row.clone())))
                    .map(|(index, row)| {
                        let base = div()
                            .id(index)
                            .h(px(18.))
                            .px_2()
                            .whitespace_nowrap()
                            .font_family("Menlo")
                            .text_size(px(12.));
                        match row {
                            Row::More => base
                                .text_color(rgb(theme::accent()))
                                .hover(|style| style.bg(rgb(theme::raised())))
                                .on_click(cx.listener(move |view, _, _, cx| view.choose(index, cx)))
                                .child(tr("Load more…", "続きを読む…")),
                            Row::Commit { text, .. } | Row::File { text, .. } => base
                                .hover(|style| style.bg(rgb(theme::raised())))
                                .on_click(cx.listener(move |view, _, _, cx| view.choose(index, cx)))
                                .child(text),
                            Row::Text { kind, text } => base
                                .when(kind == Kind::Added, |row| row.bg(rgb(theme::diff_added())))
                                .when(kind == Kind::Removed, |row| {
                                    row.bg(rgb(theme::diff_removed()))
                                })
                                .child(text),
                        }
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .flex_1()
        .min_h_0()
    }
}

impl Focusable for HistoryView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for HistoryView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (rows, patch) = (self.rows.len(), self.patch.len());
        div()
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .when(!self.message.is_empty(), |view| {
                view.child(
                    div()
                        .px_2()
                        .text_color(rgb(theme::muted()))
                        .child(self.message.clone()),
                )
            })
            .child(self.list("history", rows, false, cx))
            .when(patch > 0, |view| {
                view.child(div().h(px(1.)).flex_none().bg(rgb(theme::line())))
                    .child(self.list("history-patch", patch, true, cx))
            })
    }
}

impl BasePanel for HistoryView {
    fn panel_name(&self) -> &'static str {
        "History"
    }

    // 閉じる操作は `CloseTab` にそろえる。
    fn closable(&self, _: &App) -> bool {
        false
    }
}

impl Panel for HistoryView {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = cx.entity_id();
        let title = {
            let name = |path: &PathBuf| {
                path.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            };
            match &self.subject {
                Subject::Repository => tr("History", "履歴").to_owned(),
                Subject::File(path) => format!("{}: {}", tr("History", "履歴"), name(path)),
                Subject::Blame(path) => format!("Blame: {}", name(path)),
            }
        };
        crate::tab_close::title(id, title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}
