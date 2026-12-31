//! タブの閉じるボタン。ドックの × は確認を通さずに閉じるため使わず、
//! `CloseTab` と同じ処理をする自前のボタンを、タブの見出しに付ける。

use gpui::prelude::*;
use gpui::{div, px, rgb, Action, AnyElement, EntityId, MouseButton};

use crate::theme;

/// このタブを閉じる。
#[derive(Clone, PartialEq, Action)]
#[action(namespace = sdedit, no_json)]
pub struct CloseThisTab(pub EntityId);

pub fn title(id: EntityId, title: impl IntoElement) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .child(title)
        .child(
            div()
                .id(("close-tab", id))
                .debug_selector(move || format!("close-tab-{id}"))
                .flex_none()
                .w(px(16.))
                .h(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .text_color(rgb(theme::muted()))
                .hover(|style| style.bg(rgb(theme::raised())))
                .child("×")
                // タブの選択や移動を始めない。
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    window.dispatch_action(Box::new(CloseThisTab(id)), cx);
                }),
        )
        .into_any_element()
}
