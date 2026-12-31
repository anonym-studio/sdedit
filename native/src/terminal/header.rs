//! 端末の上の情報の帯（今の版と同じ並び）。状態の印に続けて、使用量、ブランチ、
//! Worktree、待ち受けポートを区切り線で並べる。作業ディレクトリと状態の根拠は、
//! 帯には出さない（根拠は状態の印に重ねると出る）。

use gpui::prelude::*;
use gpui::{div, px, rgb, rgba, AnyElement, ClipboardItem, FontWeight, SharedString};
use gpui_kit::component::tooltip::Tooltip;

use crate::i18n::tr;
use crate::status::State;
use crate::theme;
use crate::usage::Item;

#[derive(Clone, Default, PartialEq)]
pub struct Info {
    pub state: Option<State>,
    pub reason: String,
    pub usage: Vec<Item>,
    /// 「ブランチ · Worktree」。
    pub branch: Option<String>,
    pub ports: Vec<u16>,
}

/// 状態の印の文字色と背景色（今の版の配色）。
fn colors(state: State) -> (u32, u32) {
    match state {
        State::Idle => (0x94a3b8, 0x94a3b829),
        State::Running => (0x60a5fa, 0x60a5fa29),
        State::Waiting => (0xfbbf24, 0xfbbf242e),
        State::Completed => (0x4ade80, 0x4ade8029),
        State::Error => (0xf87171, 0xf871712e),
    }
}

fn badge(text: impl Into<SharedString>, color: u32, background: u32) -> gpui::Div {
    div()
        .px(px(6.))
        .py(px(1.))
        .rounded(px(4.))
        .text_color(rgb(color))
        .bg(rgba(background))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}

fn usage(items: &[Item]) -> AnyElement {
    div()
        .flex()
        .gap(px(10.))
        .children(items.iter().map(|item| {
            // 70% と 90% で目立たせる。
            let strong = div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(format!("{}%", item.percent));
            let strong = match item.percent {
                90.. => strong
                    .px_1()
                    .rounded(px(3.))
                    .text_color(rgb(0xffffff))
                    .bg(rgb(0xb3322e)),
                70.. => strong
                    .px_1()
                    .rounded(px(3.))
                    .text_color(rgb(0xffffff))
                    .bg(rgb(0x94600c)),
                _ => strong,
            };
            div()
                .flex()
                .gap_1()
                .child(item.name.clone())
                .child(strong)
                .children(item.remaining.as_ref().map(|left| format!("↻ {left}")))
        }))
        .into_any_element()
}

fn ports(ports: &[u16]) -> AnyElement {
    div()
        .flex()
        .gap_1()
        .child(tr("Listening ports:", "待ち受けポート:"))
        .children(ports.iter().map(|&port| {
            let address = format!("http://localhost:{port}");
            let copy = address.clone();
            div()
                .id(("port", port as usize))
                .underline()
                .cursor_pointer()
                .child(port.to_string())
                .tooltip(move |window, cx| {
                    let text = format!("{} {address}", tr("Copy", "コピー:"));
                    Tooltip::new(text).build(window, cx)
                })
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))
                })
        }))
        .into_any_element()
}

/// `enter` は、`send --enter` を受け付ける端末の印。
pub fn render(info: &Info, enter: bool, exited: bool) -> AnyElement {
    let mut items: Vec<AnyElement> = Vec::new();
    if let Some(state) = info.state {
        let (color, background) = colors(state);
        let reason = info.reason.clone();
        items.push(
            badge(state.label(), color, background)
                .id("state")
                .tooltip(move |window, cx| Tooltip::new(reason.clone()).build(window, cx))
                .into_any_element(),
        );
    }
    if enter {
        items.push(
            badge(tr("Enter allowed", "Enter 許可中"), 0xefcb96, 0xefcb9624).into_any_element(),
        );
    }
    if !info.usage.is_empty() {
        items.push(usage(&info.usage));
    }
    for name in info.branch.iter().flat_map(|branch| branch.split(" · ")) {
        items.push(div().child(name.to_owned()).into_any_element());
    }
    if !info.ports.is_empty() {
        items.push(ports(&info.ports));
    }
    if exited {
        items.push(div().child(tr("Exited", "終了")).into_any_element());
    }
    div()
        .flex()
        .items_center()
        .gap_2()
        .children(items.into_iter().enumerate().map(|(at, item)| {
            div()
                .flex_none()
                .when(at > 0, |cell| {
                    cell.pl_2().border_l_1().border_color(rgb(theme::line()))
                })
                .child(item)
        }))
        .into_any_element()
}
