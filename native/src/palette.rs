//! コマンドパレット（AP1）。

use gpui::prelude::*;
use gpui::{div, px, rgb, App, Context, Entity, EventEmitter, FocusHandle, Focusable, Window};
use gpui_kit::component::input::{Input, InputEvent, InputState};

use crate::commands::{self, Command, COMMANDS};
use crate::i18n::tr;
use crate::theme;

const SHOWN: usize = 12;

pub enum PaletteEvent {
    /// `COMMANDS` の位置。
    Run(usize),
    Close,
}

pub struct Palette {
    input: Entity<InputState>,
    pub results: Vec<usize>,
    active: usize,
}

impl EventEmitter<PaletteEvent> for Palette {}

/// 名前か ID に、入力した語がすべて含まれるもの。
fn matching(query: &str) -> Vec<usize> {
    let words: Vec<_> = query.split_whitespace().map(str::to_lowercase).collect();
    let found = |command: &Command| {
        let text = format!("{} {}", command.name(), command.id).to_lowercase();
        words.iter().all(|word| text.contains(word.as_str()))
    };
    COMMANDS
        .iter()
        .enumerate()
        .filter(|(_, command)| command.listed && found(command))
        .map(|(index, _)| index)
        .collect()
}

impl Palette {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Command", "コマンド")));
        cx.subscribe(
            &input,
            |panel: &mut Self, input, event: &InputEvent, cx| match event {
                InputEvent::Change => {
                    panel.results = matching(&input.read(cx).value());
                    panel.active = 0;
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => panel.choose(panel.active, cx),
                InputEvent::Blur => cx.emit(PaletteEvent::Close),
                _ => {}
            },
        )
        .detach();
        input.update(cx, |input, cx| input.focus(window, cx));
        Self {
            input,
            results: matching(""),
            active: 0,
        }
    }

    fn choose(&mut self, at: usize, cx: &mut Context<Self>) {
        if let Some(index) = self.results.get(at) {
            cx.emit(PaletteEvent::Run(*index));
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

impl Focusable for Palette {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        Focusable::focus_handle(self.input.read(cx), cx)
    }
}

impl Render for Palette {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let first = self.active.saturating_sub(SHOWN - 1);
        let rows: Vec<_> = self
            .results
            .iter()
            .enumerate()
            .skip(first)
            .take(SHOWN)
            .map(|(at, index)| {
                let command = &COMMANDS[*index];
                (at, command.name(), commands::keys(command, cx).join("  "))
            })
            .collect();
        div()
            .id("palette")
            .occlude()
            .w(px(520.))
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(rgb(theme::line()))
            .bg(rgb(theme::chrome()))
            .text_size(px(12.))
            .on_key_down(cx.listener(|panel, event: &gpui::KeyDownEvent, _, cx| {
                match event.keystroke.key.as_str() {
                    "down" => panel.step(true, cx),
                    "up" => panel.step(false, cx),
                    "escape" => cx.emit(PaletteEvent::Close),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(Input::new(&self.input))
            .children(rows.into_iter().map(|(at, name, keys)| {
                div()
                    .id(("command", at))
                    .flex()
                    .justify_between()
                    .px_2()
                    .py_0p5()
                    .rounded(px(4.))
                    .when(at == self.active, |row| row.bg(rgb(theme::raised())))
                    .child(name)
                    .child(div().text_color(rgb(theme::muted())).child(keys))
                    .on_click(cx.listener(move |panel, _, _, cx| panel.choose(at, cx)))
            }))
    }
}
