//! フォルダー内の全文検索（FS1）。今の版と同じ `core::search` を使う。置換の確認もできる。

use crate::i18n::tr;
use crate::theme;
use crate::trf;
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use std::path::PathBuf;

use gpui::prelude::*;
use gpui::{
    div, px, rgb, uniform_list, App, Context, Entity, EventEmitter, FocusHandle, Focusable, Window,
};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use sdedit_core::search::{self, ReplacementFile, SearchMatch};

#[derive(Debug)]
pub enum SearchEvent {
    Open(PathBuf, u32, u32),
    /// 置換の適用を、利用者が求めた。
    Replace,
}

#[derive(Clone, Copy)]
enum Flag {
    Case,
    Word,
    Regex,
}

enum Row {
    File(String),
    Match(usize),
}

pub struct SearchView {
    root: PathBuf,
    pub query: Entity<InputState>,
    include: Entity<InputState>,
    exclude: Entity<InputState>,
    pub replacement: Entity<InputState>,
    /// 置換の入力欄を出している。
    pub replacing: bool,
    /// 表示中の結果の置換の計画。打ち切った結果には持たない。
    pub plan: Vec<ReplacementFile>,
    case_sensitive: bool,
    whole_word: bool,
    regex: bool,
    pub matches: Vec<SearchMatch>,
    rows: Vec<Row>,
    /// 結果の件数か、失敗の理由。
    pub status: String,
    /// 後から始めた検索だけを反映する。
    generation: u64,
    /// タブ全体のフォーカス。入力欄や結果にある間も、このタブと分かる。
    tab_focus: FocusHandle,
}

impl EventEmitter<SearchEvent> for SearchView {}
impl EventEmitter<PanelEvent> for SearchView {}

impl Focusable for SearchView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.tab_focus.clone()
    }
}

impl BasePanel for SearchView {
    fn panel_name(&self) -> &'static str {
        "Search"
    }

    // 閉じる操作は `CloseTab` にそろえる。
    fn closable(&self, _: &App) -> bool {
        false
    }
}

impl Panel for SearchView {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = cx.entity_id();
        let title = { tr("Search", "検索") };
        crate::tab_close::title(id, title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

/// 検索、対象、除外、置換の欄の案内文。
fn placeholders() -> [&'static str; 4] {
    [
        tr("Search (Return to run)", "検索（Return で実行）"),
        tr("Include (e.g. src, *.rs)", "対象（例: src, *.rs）"),
        tr("Exclude", "除外"),
        tr("Replace with", "置換後の文字列"),
    ]
}

impl SearchView {
    pub fn new(root: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = |placeholder: &'static str| {
            let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
            cx.subscribe(&input, |view: &mut Self, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    view.search(cx);
                }
            })
            .detach();
            input
        };
        let [query, include, exclude, replacement] = placeholders().map(input);
        crate::settings::observe(cx, window, |view: &mut Self, window, cx| {
            let inputs = [&view.query, &view.include, &view.exclude, &view.replacement];
            for (input, text) in inputs.into_iter().zip(placeholders()) {
                input.update(cx, |input, cx| input.set_placeholder(text, window, cx));
            }
        })
        .detach();
        Self {
            tab_focus: cx.focus_handle(),
            root,
            query,
            include,
            exclude,
            replacement,
            replacing: false,
            plan: Vec::new(),
            case_sensitive: false,
            whole_word: false,
            regex: false,
            matches: Vec::new(),
            rows: Vec::new(),
            status: String::new(),
            generation: 0,
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.query.update(cx, |input, cx| input.focus(window, cx));
    }

    fn toggle(&mut self, flag: Flag, cx: &mut Context<Self>) {
        let value = match flag {
            Flag::Case => &mut self.case_sensitive,
            Flag::Word => &mut self.whole_word,
            Flag::Regex => &mut self.regex,
        };
        *value = !*value;
        if !self.status.is_empty() {
            self.search(cx);
        }
        cx.notify();
    }

    pub fn search(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        self.matches.clear();
        self.rows.clear();
        self.plan.clear();
        let text = |input: &Entity<InputState>| input.read(cx).value().to_string();
        let query = text(&self.query);
        let (include, exclude) = (text(&self.include), text(&self.exclude));
        if query.is_empty() {
            self.status.clear();
            cx.notify();
            return;
        }
        self.status = tr("Searching…", "検索中…").into();
        let root = self.root.clone();
        let (regex, case, word) = (self.regex, self.case_sensitive, self.whole_word);
        let replacement = self.replacing.then(|| text(&self.replacement));
        let found = cx.background_executor().spawn(async move {
            search::search(
                &root,
                &query,
                regex,
                case,
                word,
                Some(&include),
                Some(&exclude),
                replacement.as_deref(),
            )
        });
        cx.spawn(async move |view, cx| {
            let found = found.await;
            let _ = view.update(cx, |view, cx| {
                if view.generation != generation {
                    return;
                }
                match found {
                    Ok(found) => {
                        // 一部だけの置換はしない。
                        if !found.truncated {
                            view.plan = found.replacements;
                        }
                        view.show(found.matches, found.truncated)
                    }
                    Err(error) => view.status = error,
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn show(&mut self, matches: Vec<SearchMatch>, truncated: bool) {
        let mut file = None;
        for (index, found) in matches.iter().enumerate() {
            if file != Some(&found.relative_path) {
                file = Some(&found.relative_path);
                self.rows.push(Row::File(found.relative_path.clone()));
            }
            self.rows.push(Row::Match(index));
        }
        self.status = match (matches.len(), truncated) {
            (0, _) => tr("No matches", "一致はありません").into(),
            (count, true) => trf!("First {count} matches", "先頭の{count}件"),
            (count, false) => trf!("{count} matches", "{count}件"),
        };
        self.matches = matches;
    }

    pub fn open(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(found) = self.matches.get(index) {
            cx.emit(SearchEvent::Open(
                found.path.clone(),
                found.line as u32,
                found.column as u32,
            ));
        }
    }

    fn row(&self, index: usize, cx: &mut Context<Self>) -> gpui::AnyElement {
        let row = div().id(index).h(px(20.)).w_full().px_2().truncate();
        match self.rows.get(index) {
            Some(Row::File(path)) => row
                .text_color(rgb(theme::muted()))
                .child(path.clone())
                .into_any_element(),
            Some(&Row::Match(found)) => {
                let text = &self.matches[found];
                let shown = match text.preview() {
                    Some((before, after)) => format!("{}: {before} → {after}", text.line),
                    None => format!("{}: {}", text.line, text.text),
                };
                row.pl_4()
                    .hover(|style| style.bg(rgb(theme::raised())))
                    .on_click(cx.listener(move |view, _, _, cx| view.open(found, cx)))
                    .child(shown)
                    .into_any_element()
            }
            None => row.into_any_element(),
        }
    }
}

impl Render for SearchView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let flag = |id: &'static str, label: &'static str, on: bool| {
            div()
                .id(id)
                .px_1()
                .rounded_sm()
                .border_1()
                .border_color(rgb(if on { 0x58a6ff } else { 0x333333 }))
                .child(label)
        };
        div()
            .track_focus(&self.tab_focus)
            .size_full()
            .flex()
            .flex_col()
            .gap_1()
            .text_size(px(12.))
            .child(div().px_2().pt_1().child(Input::new(&self.query)))
            .child(
                div()
                    .px_2()
                    .flex()
                    .gap_1()
                    .child(
                        flag("case", tr("Match case", "大小を区別"), self.case_sensitive)
                            .on_click(cx.listener(|view, _, _, cx| view.toggle(Flag::Case, cx))),
                    )
                    .child(
                        flag("word", tr("Whole word", "単語"), self.whole_word)
                            .on_click(cx.listener(|view, _, _, cx| view.toggle(Flag::Word, cx))),
                    )
                    .child(
                        flag("regex", tr("Regex", "正規表現"), self.regex)
                            .on_click(cx.listener(|view, _, _, cx| view.toggle(Flag::Regex, cx))),
                    )
                    .child(
                        flag("replace", tr("Replace", "置換"), self.replacing).on_click(
                            cx.listener(|view, _, _, cx| {
                                view.replacing = !view.replacing;
                                view.search(cx);
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .when(self.replacing, |view| {
                view.child(div().px_2().child(Input::new(&self.replacement)))
                    .when(!self.plan.is_empty(), |view| {
                        view.child(
                            div().px_2().flex().child(
                                flag("apply", tr("Replace All…", "すべて置換…"), false).on_click(
                                    cx.listener(|_, _, _, cx| cx.emit(SearchEvent::Replace)),
                                ),
                            ),
                        )
                    })
            })
            .child(div().px_2().child(Input::new(&self.include)))
            .child(div().px_2().child(Input::new(&self.exclude)))
            .child(
                div()
                    .px_2()
                    .text_color(rgb(theme::muted()))
                    .child(self.status.clone()),
            )
            .child(
                uniform_list(
                    "matches",
                    self.rows.len(),
                    cx.processor(|view, range: std::ops::Range<usize>, _, cx| {
                        range.map(|index| view.row(index, cx)).collect::<Vec<_>>()
                    }),
                )
                .flex_1(),
            )
    }
}

#[cfg(test)]
mod language_tests {
    use super::*;
    use gpui::TestAppContext;

    #[gpui::test]
    #[ignore = "表示言語はプロセス全体で共有するため、単独で実行する"]
    fn placeholders_follow_the_display_language(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::settings::update(cx, |settings| settings.language = "ja".into());
        });
        let (view, cx) =
            cx.add_window_view(|window, cx| SearchView::new(std::env::temp_dir(), window, cx));
        cx.update(|_, cx| crate::settings::update(cx, |settings| settings.language = "en".into()));
        cx.run_until_parked();
        view.read_with(cx, |view, cx| {
            assert_eq!(
                view.exclude.read(cx).presentation().placeholder().as_ref(),
                "Exclude"
            );
        });
    }
}
