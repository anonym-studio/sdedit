//! 「Git の変更」のタブ。左に変更の一覧、右に選んだファイルの差分を出す（今の版と同じ）。

use crate::i18n::tr;
use gpui::prelude::*;
use gpui::{
    canvas, div, px, relative, rgb, App, Context, Entity, EventEmitter, FocusHandle, Focusable,
    Window,
};
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};

use crate::diff_view::DiffView;
use crate::git_view::GitView;
use crate::theme;

const LIST_WIDTH: f32 = 280.;
/// これより狭い欄では、一覧と差分を上下に並べる。
const STACK_WIDTH: f32 = 640.;

pub struct GitPanel {
    list: Entity<GitView>,
    diff: Option<Entity<DiffView>>,
    focus: FocusHandle,
    stacked: bool,
}

impl GitPanel {
    pub fn new(list: Entity<GitView>, cx: &mut Context<Self>) -> Self {
        Self {
            list,
            diff: None,
            focus: cx.focus_handle(),
            stacked: false,
        }
    }

    pub fn show_diff(&mut self, diff: Option<Entity<DiffView>>, cx: &mut Context<Self>) {
        self.diff = diff;
        cx.notify();
    }
}

impl GitPanel {
    fn fit(&mut self, width: f32, cx: &mut Context<Self>) {
        let stacked = width < STACK_WIDTH;
        if self.stacked != stacked {
            self.stacked = stacked;
            cx.notify();
        }
    }
}

impl EventEmitter<PanelEvent> for GitPanel {}

impl Focusable for GitPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for GitPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let stacked = self.stacked;
        let view = cx.entity().downgrade();
        let list = div()
            .flex_none()
            .border_color(rgb(theme::line()))
            .bg(rgb(theme::sidebar()))
            .map(|list| match stacked {
                true => list.w_full().h(relative(0.45)).border_b_1(),
                false => list.w(px(LIST_WIDTH)).h_full().border_r_1(),
            })
            .child(self.list.clone());
        let diff = div().flex_1().min_w_0().min_h_0();
        let diff = match &self.diff {
            Some(view) => diff.child(view.clone()),
            None => diff
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(theme::muted()))
                .child(tr(
                    "Select a file to see its changes",
                    "ファイルを選ぶと、差分を表示します",
                )),
        };
        div()
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            // 欄の幅を測る。描画の途中では状態を変えられないため、後で反映する。
            .child(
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
                .h(px(0.)),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .when(stacked, |body| body.flex_col())
                    .child(list)
                    .child(diff),
            )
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
