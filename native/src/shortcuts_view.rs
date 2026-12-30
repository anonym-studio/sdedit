//! キー割り当ての変更、解除、リセット、JSON の書き出しと読み込み（AP1）。

use gpui::prelude::*;
use gpui::{
    div, px, rgb, App, ClipboardItem, Context, EventEmitter, FocusHandle, Focusable, Subscription,
    Window,
};
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};

use crate::commands::{self, Overrides, COMMANDS};
use crate::i18n::tr;
use crate::{theme, trf};

pub struct ShortcutsView {
    /// キーの入力を待っているコマンドの位置と、受け取り。
    recording: Option<(usize, Subscription)>,
    pub message: String,
    focus: FocusHandle,
}

impl EventEmitter<PanelEvent> for ShortcutsView {}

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

impl ShortcutsView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            recording: None,
            message: String::new(),
            focus: cx.focus_handle(),
        }
    }

    pub fn replace(&mut self, overrides: Overrides, cx: &mut Context<Self>) {
        let pane = crate::settings::get(cx).terminal_pane_shortcuts;
        self.message = commands::set(overrides, pane, cx).err().unwrap_or_default();
        cx.notify();
    }

    /// 次に押すキーを、そのコマンドに割り当てる。Esc は取りやめ。
    pub fn record(&mut self, index: usize, cx: &mut Context<Self>) {
        let view = cx.weak_entity();
        let listening = cx.intercept_keystrokes(move |event, _, cx| {
            let stroke = event.keystroke.clone();
            cx.stop_propagation();
            let _ = view.update(cx, |view, cx| {
                view.recording = None;
                if stroke.key != "escape" {
                    let mut overrides = commands::overrides(cx);
                    overrides.insert(
                        COMMANDS[index].id.into(),
                        vec![stroke.unparse(gpui::OperatingSystem::Mac)],
                    );
                    view.replace(overrides, cx);
                }
                cx.notify();
            });
        });
        self.recording = Some((index, listening));
        self.message.clear();
        cx.notify();
    }

    fn import(&mut self, cx: &mut Context<Self>) {
        let text = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default();
        match serde_json::from_str::<Overrides>(&text) {
            Ok(overrides) => self.replace(overrides, cx),
            Err(error) => {
                self.message = trf!(
                    "The clipboard is not a shortcut file: {error}",
                    "クリップボードの内容はキー割り当てではありません: {error}"
                );
                cx.notify();
            }
        }
    }
}

impl Focusable for ShortcutsView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ShortcutsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let overrides = commands::overrides(cx);
        let recording = self.recording.as_ref().map(|(index, _)| *index);
        let rows: Vec<_> = COMMANDS
            .iter()
            .enumerate()
            .map(|(index, command)| {
                let changed = overrides.contains_key(command.id);
                let keys = match recording == Some(index) {
                    true => tr(
                        "Press a key (Esc to cancel)",
                        "キーを押す（Esc で取りやめ）",
                    )
                    .to_owned(),
                    false => commands::keys(command, cx).join("  "),
                };
                let id = command.id;
                div()
                    .flex()
                    .gap_2()
                    .child(div().flex_1().min_w_0().truncate().child(command.name()))
                    .child(div().w(px(180.)).child(keys))
                    .child(
                        button(("change", index), tr("Change", "変更"))
                            .on_click(cx.listener(move |view, _, _, cx| view.record(index, cx))),
                    )
                    .child(
                        button(("unbind", index), tr("Unbind", "解除")).on_click(cx.listener(
                            move |view, _, _, cx| {
                                let mut overrides = commands::overrides(cx);
                                overrides.insert(id.into(), Vec::new());
                                view.replace(overrides, cx);
                            },
                        )),
                    )
                    .child(
                        button(("reset", index), tr("Reset", "既定に戻す"))
                            .when(!changed, |button| button.opacity(0.4))
                            .on_click(cx.listener(move |view, _, _, cx| {
                                let mut overrides = commands::overrides(cx);
                                overrides.remove(id);
                                view.replace(overrides, cx);
                            })),
                    )
            })
            .collect();
        div()
            .id("shortcuts")
            .track_focus(&self.focus)
            .size_full()
            .overflow_y_scroll()
            .p_2()
            .flex()
            .flex_col()
            .gap_1()
            .text_size(px(12.))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        button("reset-all", tr("Reset All", "すべて既定に戻す")).on_click(
                            cx.listener(|view, _, _, cx| view.replace(Overrides::new(), cx)),
                        ),
                    )
                    .child(
                        button("export", tr("Copy as JSON", "JSON をコピー")).on_click(
                            cx.listener(|view, _, _, cx| {
                                let json = serde_json::to_string_pretty(&commands::overrides(cx))
                                    .unwrap_or_default();
                                cx.write_to_clipboard(ClipboardItem::new_string(json));
                                view.message = tr("Copied.", "コピーしました。").into();
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        button("import", tr("Paste JSON", "JSON を読み込む"))
                            .on_click(cx.listener(|view, _, _, cx| view.import(cx))),
                    ),
            )
            .when(!self.message.is_empty(), |view| {
                view.child(
                    div()
                        .text_color(rgb(theme::danger()))
                        .child(self.message.clone()),
                )
            })
            .children(rows)
    }
}

impl BasePanel for ShortcutsView {
    fn panel_name(&self) -> &'static str {
        "Shortcuts"
    }

    // 閉じる操作は `CloseTab` にそろえる。
    fn closable(&self, _: &App) -> bool {
        false
    }
}

impl Panel for ShortcutsView {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = cx.entity_id();
        let title = { tr("Keyboard Shortcuts", "キー割り当て") };
        crate::tab_close::title(id, title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}
