//! 確認と通知のダイアログ。OS 標準の表示の代わりに、今の版と同じ見た目で描く。
//! `window.prompt` を呼ぶ側は変えない。

use gpui::prelude::*;
use gpui::{
    div, px, rgb, rgba, App, Context, EventEmitter, FocusHandle, Focusable, FontWeight,
    PromptButton, PromptHandle, PromptLevel, PromptResponse, RenderablePromptHandle, Window,
};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::Sizable;

use crate::theme;
use crate::workspace::Quit;

/// これより多いボタンは、縦に並べる。
const ROW: usize = 3;

pub fn init(cx: &mut App) {
    cx.set_prompt_builder(build);
}

fn build(
    level: PromptLevel,
    message: &str,
    detail: Option<&str>,
    actions: &[PromptButton],
    handle: PromptHandle,
    window: &mut Window,
    cx: &mut App,
) -> RenderablePromptHandle {
    let view = cx.new(|cx| Prompt {
        level,
        message: message.to_owned(),
        detail: detail.filter(|text| !text.is_empty()).map(str::to_owned),
        buttons: actions.to_vec(),
        active: 0,
        focus: cx.focus_handle(),
    });
    handle.with_view(view, window, cx)
}

struct Prompt {
    level: PromptLevel,
    message: String,
    detail: Option<String>,
    buttons: Vec<PromptButton>,
    /// Enter で選ぶボタン。最初は、OS 標準と同じく先頭。
    active: usize,
    focus: FocusHandle,
}

impl EventEmitter<PromptResponse> for Prompt {}

impl Focusable for Prompt {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Esc で選ぶボタン。取り消しがなければ、閉じるだけのボタン。
fn escape(buttons: &[PromptButton]) -> Option<usize> {
    let find = |labels: [&str; 2]| {
        buttons
            .iter()
            .position(|button| labels.contains(&button.label().as_ref()))
    };
    find(["Cancel", "キャンセル"])
        .or_else(|| find(["Close", "閉じる"]))
        .or((buttons.len() == 1).then_some(0))
}

impl Prompt {
    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let count = self.buttons.len();
        if count > 0 {
            self.active = (self.active + if forward { 1 } else { count - 1 }) % count;
            cx.notify();
        }
    }
}

impl Render for Prompt {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let stacked = self.buttons.len() > ROW;
        let buttons: Vec<_> = self
            .buttons
            .iter()
            .enumerate()
            .map(|(at, button)| {
                let shown = Button::new(("prompt", at))
                    .small()
                    .label(button.label().clone())
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.stop_propagation();
                        cx.emit(PromptResponse(at));
                    }));
                if at == self.active {
                    shown.primary()
                } else {
                    shown.outline()
                }
            })
            .collect();
        let title = div()
            .font_weight(FontWeight::SEMIBOLD)
            .text_size(px(13.))
            .when(self.level == PromptLevel::Critical, |title| {
                title.text_color(rgb(theme::danger()))
            })
            .child(self.message.clone());

        let panel = div()
            .w(px(440.))
            .max_w_full()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded(px(11.))
            .border_1()
            .border_color(rgb(theme::line()))
            .bg(rgb(theme::chrome()))
            .text_color(rgb(theme::text()))
            .text_size(px(12.))
            .shadow_lg()
            .child(title)
            .children(self.detail.clone().map(|detail| {
                div()
                    .id("prompt-detail")
                    .max_h(px(320.))
                    .overflow_y_scroll()
                    .text_color(rgb(theme::muted()))
                    .child(detail)
            }))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .pt_1()
                    .map(|row| {
                        if stacked {
                            row.flex_col()
                        } else {
                            // 先頭のボタンを右端に置く。
                            row.flex_row_reverse()
                        }
                    })
                    .children(buttons),
            );

        div()
            .id("prompt")
            .track_focus(&self.focus)
            .occlude()
            .size_full()
            .flex()
            .justify_center()
            .items_start()
            .pt(px(80.))
            .px_4()
            .bg(rgba(0x101017a8))
            // 答える前に終了すると、未保存の確認を飛ばす。
            .on_action(|_: &Quit, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(|prompt, event: &gpui::KeyDownEvent, _, cx| {
                let shift = event.keystroke.modifiers.shift;
                match event.keystroke.key.as_str() {
                    "enter" | "space" => cx.emit(PromptResponse(prompt.active)),
                    "escape" => {
                        if let Some(at) = escape(&prompt.buttons) {
                            cx.emit(PromptResponse(at));
                        }
                    }
                    // 横並びは右から数えるので、右矢印は前のボタン。
                    "tab" => prompt.step(!shift, cx),
                    "down" | "left" => prompt.step(true, cx),
                    "up" | "right" => prompt.step(false, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(panel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Empty, TestAppContext};
    use std::{cell::Cell, rc::Rc};

    #[gpui::test]
    fn answers_prompts_from_the_keyboard_and_keeps_the_app_running(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            init(cx);
        });
        let quits = Rc::new(Cell::new(0));
        let counted = quits.clone();
        cx.update(|cx| {
            cx.on_action(move |_: &Quit, _| counted.set(counted.get() + 1));
        });
        let (_, cx) = cx.add_window_view(|_, _| Empty);

        let buttons = ["移動する", "キャンセル"];
        for (keys, answer) in [("enter", 0), ("escape", 1), ("tab enter", 1)] {
            let mut answered = cx.update(|window, cx| {
                window.prompt(PromptLevel::Warning, "確認", None, &buttons, cx)
            });
            cx.run_until_parked();
            cx.dispatch_action(Quit);
            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
            assert_eq!(answered.try_recv(), Ok(Some(answer)), "{keys}");
        }
        assert_eq!(quits.get(), 0);
    }
}
