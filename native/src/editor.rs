//! エディタのタブ（ED1）。

use std::path::Path;

use gpui::prelude::*;
use gpui::{
    div, relative, rgb, App, Context, Entity, EventEmitter, FocusHandle, Focusable, Window,
};
use gpui_kit::component::{
    dock::{BasePanel, Panel, PanelEvent, PanelState},
    input::{Editor, EditorState, InputEvent, Position},
};

use crate::document::{self, Document, SaveError, Stale, Update};
use crate::layout::{SavedEditor, EDITOR_PANEL};

pub struct EditorTab {
    /// 配置と対応させるためのID。
    pub key: String,
    pub document: Document,
    pub state: Entity<EditorState>,
    pub dirty: bool,
    /// 直近の失敗。
    error: Option<String>,
}

impl EditorTab {
    pub fn new(
        key: String,
        root: &Path,
        path: &Path,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Entity<Self>, String> {
        let (document, text) = Document::open(root, path)?;
        let language = document::language(&document.path, &text);
        let state = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(language)
                .line_number(true)
                .folding(true)
                .default_value(text)
        });
        Ok(cx.new(|cx| {
            cx.subscribe(&state, |tab: &mut Self, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    tab.check(cx);
                }
            })
            .detach();
            Self {
                key,
                document,
                state,
                dirty: false,
                error: None,
            }
        }))
    }

    pub fn name(&self) -> String {
        self.document
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    fn text(&self, cx: &App) -> String {
        self.state.read(cx).value().to_string()
    }

    fn check(&mut self, cx: &mut Context<Self>) {
        self.dirty = self.document.dirty(&self.text(cx));
        cx.notify();
    }

    /// ディスクの変更を反映する。
    pub fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.text(cx);
        if let Update::Reload(content) = self.document.refresh(&text) {
            self.state.update(cx, |state, cx| {
                let cursor = state.cursor_position();
                let focused = Focusable::focus_handle(state, cx).is_focused(window);
                let previous = window.focused(cx);
                state.set_value(content, window, cx);
                state.set_cursor_position(cursor, window, cx);
                // カーソルの移動はフォーカスも移すため、元に戻す。
                if let (false, Some(previous)) = (focused, previous) {
                    window.focus(&previous, cx);
                }
            });
        }
        self.check(cx);
    }

    /// 保存する。競合は呼び出し側で確認する。
    pub fn save(&mut self, overwrite: bool, cx: &mut Context<Self>) -> Result<(), SaveError> {
        let text = self.text(cx);
        let result = self.document.save(&text, overwrite);
        self.error = match &result {
            Err(SaveError::Failed(error)) => Some(format!("保存できません: {error}")),
            _ => None,
        };
        self.check(cx);
        result
    }

    /// 指定の行と列（1始まり）へ移る。
    pub fn go_to(&mut self, line: u32, column: u32, window: &mut Window, cx: &mut Context<Self>) {
        let position = Position::new(line.saturating_sub(1), column.saturating_sub(1));
        self.state.update(cx, |state, cx| {
            state.set_cursor_position(position, window, cx)
        });
    }
}

impl EventEmitter<PanelEvent> for EditorTab {}

impl Focusable for EditorTab {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        Focusable::focus_handle(self.state.read(cx), cx)
    }
}

impl Render for EditorTab {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let notice = self.error.clone().or_else(|| match self.document.stale {
            Some(Stale::Changed) => {
                Some("ディスクの内容が変わりました。保存すると、上書きの確認が出ます。".into())
            }
            Some(Stale::Deleted) => {
                Some("ファイルが削除されました。保存すると、作り直します。".into())
            }
            None => None,
        });
        div()
            .key_context("FileEditor")
            .size_full()
            .flex()
            .flex_col()
            .when_some(notice, |view, notice| {
                view.child(
                    div()
                        .px_2()
                        .py_1()
                        .bg(rgb(0x4d3800))
                        .text_color(rgb(0xffe08a))
                        .child(notice),
                )
            })
            .child(
                div().flex_1().min_h_0().child(
                    Editor::new(&self.state)
                        .disabled(self.document.read_only)
                        .h(relative(1.)),
                ),
            )
    }
}

impl BasePanel for EditorTab {
    fn panel_name(&self) -> &'static str {
        EDITOR_PANEL
    }

    // 閉じる操作は、未保存の確認があるため `CloseTab` だけにする。
    fn closable(&self, _: &App) -> bool {
        false
    }

    fn dump(&self, _: &App) -> PanelState {
        SavedEditor {
            key: self.key.clone(),
            path: self.document.path.clone(),
        }
        .state()
    }
}

impl Panel for EditorTab {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut title = self.name();
        if self.document.read_only {
            title.push_str("（読み取り専用）");
        }
        if self.dirty {
            title.push_str(" ●");
        }
        title
    }
}
