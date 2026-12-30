//! 「Git の変更」のタブ。左に変更の一覧、右に選んだファイルの差分を出す（今の版と同じ）。

use crate::i18n::tr;
use gpui::prelude::*;
use gpui::{div, px, rgb, App, Context, Entity, EventEmitter, FocusHandle, Focusable, Window};
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};

use crate::diff_view::DiffView;
use crate::git_view::GitView;
use crate::theme;

const LIST_WIDTH: f32 = 280.;

pub struct GitPanel {
    list: Entity<GitView>,
    diff: Option<Entity<DiffView>>,
    focus: FocusHandle,
}

impl GitPanel {
    pub fn new(list: Entity<GitView>, cx: &mut Context<Self>) -> Self {
        Self {
            list,
            diff: None,
            focus: cx.focus_handle(),
        }
    }

    pub fn show_diff(&mut self, diff: Option<Entity<DiffView>>, cx: &mut Context<Self>) {
        self.diff = diff;
        cx.notify();
    }
}

impl EventEmitter<PanelEvent> for GitPanel {}

impl Focusable for GitPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for GitPanel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .child(
                div()
                    .w(px(LIST_WIDTH))
                    .h_full()
                    .flex_none()
                    .border_r_1()
                    .border_color(rgb(theme::line()))
                    .bg(rgb(theme::sidebar()))
                    .child(self.list.clone()),
            )
            .child(match &self.diff {
                Some(diff) => div().flex_1().min_w_0().h_full().child(diff.clone()),
                None => div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(rgb(theme::muted()))
                    .child(tr(
                        "Select a file to see its changes",
                        "ファイルを選ぶと、差分を表示します",
                    )),
            })
    }
}

impl BasePanel for GitPanel {
    fn panel_name(&self) -> &'static str {
        "GitChanges"
    }

    // 閉じる操作は `CloseTab` にそろえる。
    fn closable(&self, _: &App) -> bool {
        false
    }
}

impl Panel for GitPanel {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = cx.entity_id();
        let title = { tr("Git Changes", "Git の変更") };
        crate::tab_close::title(id, title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}
