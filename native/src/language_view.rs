//! 診断の一覧、参照の一覧、言語サーバーの状態と出力（LG1、LG2）。

use std::path::PathBuf;

use gpui::prelude::*;
use gpui::{
    div, px, rgb, uniform_list, App, Context, Entity, EventEmitter, FocusHandle, Focusable, Window,
};
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use lsp_types::Position;
use sdedit_core::lsp::Language;

use crate::i18n::tr;
use crate::theme;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Problems,
    References,
    Output,
}

#[derive(Clone)]
pub struct Row {
    pub text: String,
    /// 押すと開く場所。
    pub target: Option<(PathBuf, Position)>,
}

#[derive(Clone)]
pub struct ServerRow {
    pub language: Language,
    pub text: String,
    /// 押すと行う操作。
    pub actions: Vec<(&'static str, ServerAction)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ServerAction {
    Allow,
    Revoke,
    Restart,
}

#[derive(Debug)]
pub enum LanguageEvent {
    Open(PathBuf, Position),
    Server(Language, ServerAction),
    Show(Mode),
}

pub struct LanguageView {
    pub mode: Mode,
    pub rows: Vec<Row>,
    pub servers: Vec<ServerRow>,
    /// 行の絞り込み。
    filter: Entity<InputState>,
    focus: FocusHandle,
}

impl EventEmitter<PanelEvent> for LanguageView {}
impl EventEmitter<LanguageEvent> for LanguageView {}

impl LanguageView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Filter", "絞り込み")));
        cx.subscribe(&filter, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        crate::settings::observe(cx, window, |view: &mut Self, window, cx| {
            view.filter.update(cx, |input, cx| {
                input.set_placeholder(tr("Filter", "絞り込み"), window, cx)
            });
        })
        .detach();
        Self {
            filter,
            mode: Mode::Problems,
            rows: Vec::new(),
            servers: Vec::new(),
            focus: cx.focus_handle(),
        }
    }

    pub fn show(
        &mut self,
        mode: Mode,
        rows: Vec<Row>,
        servers: Vec<ServerRow>,
        cx: &mut Context<Self>,
    ) {
        self.mode = mode;
        self.rows = rows;
        self.servers = servers;
        cx.notify();
    }
}

impl LanguageView {
    /// 絞り込みに合う行の番号。
    pub fn shown(&self, cx: &App) -> Vec<usize> {
        let filter = self.filter.read(cx).value().to_lowercase();
        (0..self.rows.len())
            .filter(|index| self.rows[*index].text.to_lowercase().contains(&filter))
            .collect()
    }
}

impl Focusable for LanguageView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn button(id: impl Into<gpui::ElementId>, label: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .px_2()
        .rounded(px(5.))
        .border_1()
        .border_color(rgb(theme::line()))
        .hover(|style| style.bg(rgb(theme::raised())))
        .child(label)
}

impl Render for LanguageView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs = [
            (Mode::Problems, "problems", tr("Problems", "問題")),
            (Mode::References, "references", tr("References", "参照")),
            (Mode::Output, "output", tr("Output", "出力")),
        ];
        let mode = self.mode;
        let count = self.shown(cx).len();
        div()
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .text_size(px(12.))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .children(tabs.map(|(target, id, label)| {
                        button(id, label)
                            .when(mode == target, |button| button.bg(rgb(theme::raised())))
                            .on_click(
                                cx.listener(move |_, _, _, cx| {
                                    cx.emit(LanguageEvent::Show(target))
                                }),
                            )
                    }))
                    .child(div().flex_1())
                    .child(div().w(px(220.)).child(Input::new(&self.filter))),
            )
            .children(self.servers.iter().enumerate().map(|(index, server)| {
                let language = server.language;
                div()
                    .flex()
                    .gap_2()
                    .px_2()
                    .py_0p5()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(rgb(theme::muted()))
                            .child(server.text.clone()),
                    )
                    .children(
                        server
                            .actions
                            .iter()
                            .enumerate()
                            .map(|(at, (label, action))| {
                                let action = *action;
                                button(("server", index * 8 + at), label).on_click(cx.listener(
                                    move |_, _, _, cx| {
                                        cx.emit(LanguageEvent::Server(language, action))
                                    },
                                ))
                            }),
                    )
            }))
            .child(
                uniform_list(
                    "language-rows",
                    count,
                    cx.processor(|view, range: std::ops::Range<usize>, _, cx| {
                        let shown = view.shown(cx);
                        range
                            .filter_map(|index| shown.get(index).map(|at| (index, &view.rows[*at])))
                            .map(|(index, row)| {
                                let target = row.target.clone();
                                div()
                                    .id(index)
                                    .h(px(18.))
                                    .px_2()
                                    .whitespace_nowrap()
                                    .child(row.text.clone())
                                    .when_some(target, |row, (path, position)| {
                                        row.hover(|style| style.bg(rgb(theme::raised()))).on_click(
                                            cx.listener(move |_, _, _, cx| {
                                                cx.emit(LanguageEvent::Open(path.clone(), position))
                                            }),
                                        )
                                    })
                            })
                            .collect::<Vec<_>>()
                    }),
                )
                .flex_1()
                .min_h_0(),
            )
    }
}

impl BasePanel for LanguageView {
    fn panel_name(&self) -> &'static str {
        "Language"
    }

    // 閉じる操作は `CloseTab` にそろえる。
    fn closable(&self, _: &App) -> bool {
        false
    }
}

impl Panel for LanguageView {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = cx.entity_id();
        let title = { tr("Problems", "問題") };
        crate::tab_close::title(id, title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}
