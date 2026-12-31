//! ファイル名で開くパネル（FS1）。`path:行:列` で位置も指定できる。

use crate::i18n::tr;
use crate::theme;
use std::path::{Path, PathBuf};

use gpui::prelude::*;
use gpui::{div, px, rgb, App, Context, Entity, EventEmitter, FocusHandle, Focusable, Window};
use gpui_kit::component::input::{Escape, Input, InputEvent, InputState, MoveDown, MoveUp};
use sdedit_core::files;

/// 一覧に出す件数。
const SHOWN: usize = 12;

#[derive(Debug)]
pub enum QuickOpenEvent {
    Open(PathBuf, Option<(u32, u32)>),
    Close,
}

#[derive(Clone)]
pub struct Candidate {
    pub path: PathBuf,
    pub relative: String,
    pub recent: bool,
}

pub struct QuickOpen {
    root: PathBuf,
    recent: Vec<PathBuf>,
    pub input: Entity<InputState>,
    pub results: Vec<Candidate>,
    pub active: usize,
    position: Option<(u32, u32)>,
    /// 一覧を作った入力。検索の結果が追いつく前の `Return` は待たせる。
    searched: Option<String>,
    confirm: bool,
}

impl EventEmitter<QuickOpenEvent> for QuickOpen {}

/// `path:行` と `path:行:列` を分ける。列がなければ1。
pub fn parse(raw: &str) -> (&str, Option<(u32, u32)>) {
    let raw = raw.trim();
    let number = |text: &str| text.parse::<u32>().ok().filter(|number| *number > 0);
    let Some((head, last)) = raw.rsplit_once(':') else {
        return (raw, None);
    };
    let Some(last) = number(last) else {
        return (raw, None);
    };
    match head.rsplit_once(':') {
        Some((path, line)) if number(line).is_some() => {
            (path.trim(), number(line).map(|line| (line, last)))
        }
        _ => (head.trim(), Some((last, 1))),
    }
}

impl QuickOpen {
    /// `recent` は、新しい順。
    pub fn new(
        root: PathBuf,
        recent: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr("File name (:line:column)", "ファイル名（:行:列）"))
        });
        cx.subscribe(
            &input,
            |panel: &mut Self, _, event: &InputEvent, cx| match event {
                InputEvent::Change => panel.find(cx),
                InputEvent::PressEnter { .. } => panel.choose(panel.active, cx),
                _ => {}
            },
        )
        .detach();
        input.update(cx, |input, cx| input.focus(window, cx));
        let mut panel = Self {
            root,
            recent,
            input,
            results: Vec::new(),
            active: 0,
            position: None,
            searched: None,
            confirm: false,
        };
        panel.find(cx);
        panel
    }

    fn query(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }

    /// 大きいフォルダーで入力が止まらないように、別のスレッドで探す。
    fn find(&mut self, cx: &mut Context<Self>) {
        let typed = self.query(cx);
        let (name, position) = parse(&typed);
        self.position = position;
        self.confirm = false;
        let (root, name, recent) = (self.root.clone(), name.to_owned(), self.recent.clone());
        let found = cx
            .background_executor()
            .spawn(async move { candidates(&root, &name, &recent) });
        cx.spawn(async move |panel, cx| {
            let results = found.await;
            let _ = panel.update(cx, |panel, cx| {
                // 後の入力がある場合は捨てる。
                if panel.query(cx) != typed {
                    return;
                }
                panel.results = results;
                panel.active = 0;
                panel.searched = Some(typed);
                if panel.confirm {
                    panel.choose(0, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn choose(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.searched.as_deref() != Some(self.query(cx).as_str()) {
            self.confirm = true;
            return;
        }
        if let Some(found) = self.results.get(index) {
            cx.emit(QuickOpenEvent::Open(found.path.clone(), self.position));
        }
    }

    fn step(&mut self, down: bool, cx: &mut Context<Self>) {
        let count = self.results.len();
        if count > 0 {
            self.active = (self.active + if down { 1 } else { count - 1 }) % count;
            cx.notify();
        }
    }
}

fn candidates(root: &Path, name: &str, recent: &[PathBuf]) -> Vec<Candidate> {
    let found = |path: PathBuf, relative: String, recent| Candidate {
        path,
        relative,
        recent,
    };
    let mut results = Vec::new();
    // 何も入力していなければ、最近のファイルを先に出す。
    if name.is_empty() {
        results.extend(
            recent
                .iter()
                .filter(|path| path.is_file())
                .filter_map(|path| {
                    let relative = path.strip_prefix(root).ok()?;
                    Some(found(
                        path.clone(),
                        relative.to_string_lossy().into_owned(),
                        true,
                    ))
                }),
        );
    }
    for file in files::find(root, name) {
        if results.iter().all(|seen| seen.path != file.path) {
            results.push(found(file.path, file.relative_path, false));
        }
    }
    results
}

impl Focusable for QuickOpen {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        Focusable::focus_handle(self.input.read(cx), cx)
    }
}

impl Render for QuickOpen {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // 選択中の項目が見える範囲を出す。
        let first = self.active.saturating_sub(SHOWN - 1);
        let rows = self.results.iter().enumerate().skip(first).take(SHOWN);
        let empty = self.results.is_empty() && self.searched.is_some();
        div()
            .id("quick-open")
            .occlude()
            .w(px(520.))
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(rgb(theme::line()))
            .bg(rgb(theme::chrome()))
            .text_size(px(12.))
            // 入力欄のカーソル移動の代わりに、一覧の選択を動かす。
            .capture_action(cx.listener(|panel, _: &MoveUp, _, cx| {
                cx.stop_propagation();
                panel.step(false, cx)
            }))
            .capture_action(cx.listener(|panel, _: &MoveDown, _, cx| {
                cx.stop_propagation();
                panel.step(true, cx)
            }))
            .capture_action(cx.listener(|_, _: &Escape, _, cx| {
                cx.stop_propagation();
                cx.emit(QuickOpenEvent::Close)
            }))
            .child(Input::new(&self.input))
            .when(empty, |panel| {
                panel.child(
                    div()
                        .p_1()
                        .child(tr("No matching files", "一致するファイルがありません")),
                )
            })
            .children(rows.map(|(index, found)| {
                div()
                    .id(index)
                    .flex()
                    .justify_between()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .when(index == self.active, |row| row.bg(rgb(theme::accent_bg())))
                    .hover(|style| style.bg(rgb(theme::raised())))
                    .on_click(cx.listener(move |panel, _, _, cx| panel.choose(index, cx)))
                    .child(div().truncate().child(found.relative.clone()))
                    .when(found.recent, |row| {
                        row.child(
                            div()
                                .text_color(rgb(theme::muted()))
                                .child(tr("Recent", "最近")),
                        )
                    })
            }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_line_and_column_after_a_name() {
        assert_eq!(parse(" src/a.rs "), ("src/a.rs", None));
        assert_eq!(parse("a.rs:12"), ("a.rs", Some((12, 1))));
        assert_eq!(parse("a.rs:12:3"), ("a.rs", Some((12, 3))));
        assert_eq!(parse("a.rs:"), ("a.rs:", None));
        assert_eq!(parse("a.rs:0"), ("a.rs:0", None));
        assert_eq!(parse("a:b"), ("a:b", None));
    }
}
