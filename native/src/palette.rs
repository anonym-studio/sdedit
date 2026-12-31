//! コマンドパレット（AP1）。

use gpui::prelude::*;
use gpui::{div, px, rgb, App, Context, Entity, EventEmitter, FocusHandle, Focusable, Window};
use gpui_kit::component::input::{Input, InputEvent, InputState};

use crate::commands::{self, Command, COMMANDS};
use crate::theme;

const SHOWN: usize = 12;

pub enum PaletteEvent {
    /// 選んだ行の `Item::index`。
    Run(usize),
    Close,
}

/// 選べる1行。`index` は呼び出し側の一覧の位置。
#[derive(Clone)]
pub struct Item {
    pub index: usize,
    pub name: String,
    pub keys: String,
    /// 入力した語を探す文字列。
    pub search: String,
}

pub struct Palette {
    input: Entity<InputState>,
    items: Vec<Item>,
    /// `items` の位置。
    pub results: Vec<usize>,
    active: usize,
}

impl EventEmitter<PaletteEvent> for Palette {}

/// 入力した語がすべて含まれるもの。
fn matching(items: &[Item], query: &str) -> Vec<usize> {
    let words: Vec<_> = query.split_whitespace().map(str::to_lowercase).collect();
    items
        .iter()
        .enumerate()
        .filter(|(_, item)| {
            let text = item.search.to_lowercase();
            words.iter().all(|word| text.contains(word.as_str()))
        })
        .map(|(at, _)| at)
        .collect()
}

/// コマンドの一覧。名前と ID で探す。
pub fn command_items(cx: &App) -> Vec<Item> {
    COMMANDS
        .iter()
        .enumerate()
        .filter(|(_, command)| command.listed)
        .map(|(index, command): (usize, &Command)| Item {
            index,
            name: command.name().to_owned(),
            keys: commands::keys(command, cx).join("  "),
            search: format!("{} {}", command.name(), command.id),
        })
        .collect()
}

impl Palette {
    pub fn new(
        items: Vec<Item>,
        placeholder: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        cx.subscribe(
            &input,
            |panel: &mut Self, input, event: &InputEvent, cx| match event {
                InputEvent::Change => {
                    panel.results = matching(&panel.items, &input.read(cx).value());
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
            results: matching(&items, ""),
            items,
            active: 0,
        }
    }

    fn choose(&mut self, at: usize, cx: &mut Context<Self>) {
        if let Some(at) = self.results.get(at) {
            cx.emit(PaletteEvent::Run(self.items[*at].index));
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
                let item = &self.items[*index];
                (at, item.name.clone(), item.keys.clone())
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
