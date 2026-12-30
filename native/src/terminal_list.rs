//! 端末の状態の一覧（Terminal Status）。行を押すと、その端末に移る。

use gpui::prelude::*;
use gpui::{
    div, px, rgb, App, ClipboardItem, Context, EventEmitter, FocusHandle, Focusable, Window,
};
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};

use crate::i18n::tr;
use crate::theme;

/// 端末1つ分の表示。
#[derive(Clone, PartialEq)]
pub struct Row {
    pub session: String,
    pub title: String,
    pub state: &'static str,
    pub reason: String,
    pub cwd: String,
    pub branch: Option<String>,
    pub ports: Vec<u16>,
    pub unread: bool,
}

pub enum ListEvent {
    Select(String),
}

pub struct TerminalList {
    rows: Vec<Row>,
    focus: FocusHandle,
}

impl EventEmitter<PanelEvent> for TerminalList {}
impl EventEmitter<ListEvent> for TerminalList {}

impl TerminalList {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            rows: Vec::new(),
            focus: cx.focus_handle(),
        }
    }

    pub fn show(&mut self, rows: Vec<Row>, cx: &mut Context<Self>) {
        if self.rows != rows {
            self.rows = rows;
            cx.notify();
        }
    }

    #[cfg(test)]
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }
}

impl Focusable for TerminalList {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for TerminalList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.rows.iter().enumerate().map(|(index, row)| {
            let session = row.session.clone();
            let ports: Vec<_> = row.ports.iter().map(u16::to_string).collect();
            let ports = ports.join(", ");
            let place = match &row.branch {
                Some(branch) => format!("{}  ({branch})", row.cwd),
                None => row.cwd.clone(),
            };
            div()
                .id(("terminal-row", index))
                .px_3()
                .py_1()
                .border_b_1()
                .border_color(rgb(theme::line()))
                .hover(|style| style.bg(rgb(theme::raised())))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(div().flex_1().child(row.title.clone()))
                        .when(row.unread, |line| {
                            line.child(div().text_color(rgb(theme::accent())).child("◆"))
                        })
                        .child(row.state),
                )
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .text_color(rgb(theme::muted()))
                        .text_size(px(11.5))
                        .child(div().flex_1().min_w_0().truncate().child(place))
                        .child(row.reason.clone())
                        .when(!ports.is_empty(), |line| {
                            let copied = ports.clone();
                            line.child(
                                div()
                                    .id(("ports", index))
                                    .text_color(rgb(theme::accent()))
                                    .child(format!("{} {ports}", tr("Ports", "ポート")))
                                    .on_click(move |_, _, cx| {
                                        cx.stop_propagation();
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            copied.clone(),
                                        ));
                                    }),
                            )
                        }),
                )
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(ListEvent::Select(session.clone()));
                }))
        });
        div()
            .id("terminal-list")
            .track_focus(&self.focus)
            .size_full()
            .overflow_y_scroll()
            .text_size(px(12.5))
            .children(rows)
    }
}

impl BasePanel for TerminalList {
    fn panel_name(&self) -> &'static str {
        "Terminals"
    }

    // 閉じる操作は `CloseTab` にそろえる。
    fn closable(&self, _: &App) -> bool {
        false
    }
}

impl Panel for TerminalList {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = cx.entity_id();
        let title = { tr("Terminal Status", "端末の状態") };
        crate::tab_close::title(id, title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}
