//! エディタのタブ（ED1）。

use crate::i18n::tr;
use crate::theme;
use crate::trf;
use crate::workspace::{
    AddComment, FindReferences, FormatDocument, Save, SendSelection, ShowPreview,
};
use std::path::Path;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    div, px, relative, rgb, App, Context, Entity, EventEmitter, FocusHandle, Focusable,
    HighlightStyle, Window,
};
use gpui_kit::component::{
    dock::{BasePanel, Panel, PanelEvent, PanelState},
    input::{
        default_context_menu, Editor, EditorState, GoToDefinition, InputEvent, LineDecoration,
        LineDecorationCollection, LineDecorationProvider, Position, RangeDecoration,
        RangeDecorationCollection, RangeDecorationStyle, TabSize, TextDecoration,
        TextDecorationCollection, ToggleCodeActions,
    },
};

use crate::backup::{Backups, Draft};
use crate::changes::{self, Change, Choice, Conflict, Hunk};
use crate::document::{self, Document, SaveError, Stale, Update};
use crate::editorconfig::{self, Rules};
use crate::layout::{SavedEditor, EDITOR_PANEL};

/// 画面の通知などから、ウィンドウに求める操作。
pub enum EditorEvent {
    Compare,
}

pub struct Summary {
    pub line: u32,
    pub column: u32,
    pub newline: &'static str,
    pub indent: String,
    pub language: &'static str,
}

pub struct EditorTab {
    /// 仮開き。次の仮開きで置き換わる。
    pub preview: bool,
    pub pinned: bool,
    /// 配置と対応させるためのID。
    pub key: String,
    pub document: Document,
    pub state: Entity<EditorState>,
    pub dirty: bool,
    /// 色分けの言語。利用者が変えられる。
    language: &'static str,
    rules: Rules,
    /// 字下げ。内容と `.editorconfig` から決め、ステータスバーで替えられる。
    indent: TabSize,
    /// HEAD の内容。信頼していないか、未追跡なら持たない。
    base: Option<String>,
    pub hunks: Vec<Hunk>,
    pub conflicts: Vec<Conflict>,
    marks: LineDecorationCollection,
    depths: TextDecorationCollection,
    sides: RangeDecorationCollection,
    /// 行内に blame を出しているか。
    pub blame: bool,
    /// コメントのある行（0始まり）。
    commented: Vec<usize>,
    backups: Option<Backups>,
    /// 退避していない変更がある。
    pending: bool,
    /// 直近の失敗。
    error: Option<String>,
}

impl EditorTab {
    /// 退避した内容があれば、それを開く。
    pub fn new(
        key: String,
        root: &Path,
        path: &Path,
        backups: Option<Backups>,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Entity<Self>, String> {
        let draft = backups.as_ref().and_then(|backups| backups.load(path));
        let (mut document, disk) = match Document::open(root, path) {
            Ok(opened) => opened,
            // ファイルが削除されていても、退避した内容は開く。
            Err(error) if draft.is_some() && !path.exists() && path.starts_with(root) => {
                eprintln!("{}: {error}", path.display());
                (Document::deleted(root, path), String::new())
            }
            Err(error) => return Err(error),
        };
        let restored = draft.filter(|draft| !document.read_only && draft.content != disk);
        let text = match restored {
            Some(draft) => {
                document.restore(&draft.base);
                draft.content
            }
            None => {
                if let Some(backups) = &backups {
                    backups.remove(&document.path);
                }
                disk
            }
        };
        Ok(Self::build(key, document, text, backups, window, cx))
    }

    pub fn untitled(
        key: String,
        document: Document,
        backups: Option<Backups>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        Self::build(key, document, String::new(), backups, window, cx)
    }

    fn build(
        key: String,
        document: Document,
        text: String,
        backups: Option<Backups>,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let dirty = document.dirty(&text);
        let conflicts = changes::conflicts(&text);
        let language = document::language(&document.path, &text);
        let rules = editorconfig::rules(document.root(), &document.path);
        let tab_size = indent_of(&rules, &text, language);
        let settings = crate::settings::get(cx);
        let state = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(language)
                .tab_size(tab_size)
                .line_number(true)
                .folding(true)
                .searchable(true)
                .soft_wrap(settings.editor_word_wrap)
                .indent_guides(settings.editor_indent_guides)
                .show_whitespaces(settings.editor_render_whitespace)
                .default_value(text)
        });
        let (marks, depths, sides) = state.update(cx, |state, cx| {
            state.lsp_mut().completion_provider = Some(Rc::new(crate::words::Words));
            (
                state.create_line_decorations_collection(
                    Rc::new(Marks(Default::default(), Default::default())),
                    cx,
                ),
                state.create_decorations_collection(Vec::new(), cx),
                state.create_range_decorations_collection(Vec::new(), cx),
            )
        });
        cx.new(|cx| {
            cx.subscribe(&state, |tab: &mut Self, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    tab.check(cx);
                }
            })
            .detach();
            let mut tab = Self {
                preview: false,
                pinned: false,
                key,
                document,
                state,
                dirty,
                language,
                rules,
                indent: tab_size,
                base: None,
                hunks: Vec::new(),
                conflicts,
                marks,
                depths,
                sides,
                blame: false,
                commented: Vec::new(),
                backups,
                pending: false,
                error: None,
            };
            tab.mark(cx);
            tab
        })
    }

    pub fn name(&self) -> String {
        self.document
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub fn text(&self, cx: &App) -> String {
        self.state.read(cx).value().to_string()
    }

    fn check(&mut self, cx: &mut Context<Self>) {
        self.dirty = self.document.dirty(&self.text(cx));
        self.mark(cx);
        // 編集した仮開きは、固定する。
        self.preview &= !self.dirty;
        // 変更がなくなった時の退避は、すぐに消す。
        match self.dirty {
            true => self.pending = true,
            false => self.discard(),
        }
        cx.notify();
    }

    pub fn set_base(&mut self, base: Option<String>, cx: &mut Context<Self>) {
        if self.base != base {
            self.base = base;
            self.mark(cx);
            cx.notify();
        }
    }

    /// 行の末尾の blame を出すか、消す。
    pub fn set_blame(&mut self, blame: Option<crate::blame::Blame>, cx: &mut Context<Self>) {
        self.blame = blame.is_some();
        let hints = crate::blame::Hints(blame.map(Rc::new));
        self.state.update(cx, |state, cx| {
            state.lsp_mut().inlay_hint_provider = Some(Rc::new(hints));
            state.refresh(cx);
        });
    }

    pub fn set_commented(&mut self, rows: Vec<usize>, cx: &mut Context<Self>) {
        if self.commented != rows {
            self.commented = rows;
            self.mark(cx);
            cx.notify();
        }
    }

    /// 変更と競合の位置を読み直して、行の印を更新する。
    fn mark(&mut self, cx: &mut Context<Self>) {
        let text = self.text(cx);
        self.conflicts = changes::conflicts(&text);
        self.hunks = self
            .base
            .as_ref()
            .map(|base| changes::hunks(base, &text))
            .unwrap_or_default();
        let marks = Marks(Rc::new(self.hunks.clone()), Rc::new(self.commented.clone()));
        self.marks.set_provider(Rc::new(marks), cx);
        // 深さで3色を繰り返す。
        let depths = crate::brackets::brackets(&text, self.language)
            .into_iter()
            .map(|(at, depth)| {
                let color = [0xc9912e_u32, 0xb569c4, 0x3d8fd1][depth % 3];
                let style = HighlightStyle {
                    color: Some(rgb(color).into()),
                    ..Default::default()
                };
                TextDecoration::new(at..at + 1, style)
            })
            .collect();
        self.depths.set(depths, cx);
        // 競合の、現在の側と取り込む側を塗る。
        let starts: Vec<usize> = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(at, _)| at + 1))
            .collect();
        let line = |number: usize| starts.get(number).copied().unwrap_or(text.len());
        let sides = self
            .conflicts
            .iter()
            .flat_map(|conflict| {
                let middle = conflict.base.unwrap_or(conflict.middle);
                [
                    (conflict.start..middle, theme::diff_added()),
                    (conflict.middle + 1..conflict.end + 1, theme::accent_bg()),
                ]
            })
            .map(|(lines, color)| {
                RangeDecoration::new(line(lines.start)..line(lines.end))
                    .with_style(RangeDecorationStyle::Fill)
                    .with_color(rgb(color).into())
            })
            .collect();
        self.sides.set(sides, cx);
    }

    /// カーソルの行の変更を、HEAD の内容に戻す。
    pub fn revert_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let row = self.state.read(cx).cursor_position().line as usize;
        let Some(base) = self.base.clone().filter(|_| !self.document.read_only) else {
            return;
        };
        if let Some(hunk) = self.hunks.iter().find(|hunk| hunk.covers(row)) {
            let next = changes::revert(&base, &self.text(cx), hunk);
            self.set_text(next, window, cx);
            self.check(cx);
        }
    }

    /// 言語サーバーの編集を適用する。保存はしない。
    pub fn apply_edits(
        &mut self,
        edits: Vec<lsp_types::TextEdit>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.document.read_only {
            return;
        }
        let edits = crate::language::ordered(edits);
        self.state
            .update(cx, |state, cx| state.apply_lsp_edits(&edits, window, cx));
        self.check(cx);
    }

    /// 字下げの幅と、空白を使うか。
    pub fn indent(&self) -> (u32, bool) {
        (self.indent.tab_size as u32, !self.indent.hard_tabs)
    }

    pub fn cycle_indent(&mut self, cx: &mut Context<Self>) {
        self.indent = crate::indent::next(self.indent);
        self.state
            .update(cx, |state, cx| state.set_tab_size(self.indent, cx));
        cx.notify();
    }

    /// カーソル以降の競合（なければ最初）を、選んだ側にする。
    pub fn resolve_conflict(
        &mut self,
        choice: Choice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let row = self.state.read(cx).cursor_position().line as usize;
        let found = self
            .conflicts
            .iter()
            .find(|conflict| conflict.end >= row)
            .or(self.conflicts.first())
            .cloned();
        if let Some(conflict) = found.filter(|_| !self.document.read_only) {
            let next = changes::resolve(&self.text(cx), &conflict, choice);
            self.set_text(next, window, cx);
            self.check(cx);
        }
    }

    /// 退避していない変更を書き出す。入力のたびには書かず、ウィンドウが間隔を置いて呼ぶ。
    pub fn back_up(&mut self, cx: &mut Context<Self>) {
        let Some(backups) = self.backups.as_ref().filter(|_| self.pending) else {
            return;
        };
        let draft = Draft {
            path: self.document.path.clone(),
            content: self.text(cx),
            base: self.document.revision().to_owned(),
        };
        match backups.save(&draft) {
            Ok(()) => self.pending = false,
            Err(error) => {
                self.error = Some(trf!(
                    "Cannot back up unsaved changes: {error}",
                    "未保存の内容を退避できません: {error}"
                ));
                cx.notify();
            }
        }
    }

    /// 名前の変更と移動に追従する。退避は新しいパスに移す。
    pub fn retarget(&mut self, path: std::path::PathBuf, cx: &mut Context<Self>) {
        self.discard();
        self.document.retarget(path);
        self.pending = self.dirty;
        self.back_up(cx);
        cx.notify();
    }

    /// 保存したか、利用者が破棄した内容の退避を消す。
    pub fn discard(&mut self) {
        self.pending = false;
        if let Some(backups) = &self.backups {
            backups.remove(&self.document.path);
        }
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
    /// 設定の変更を反映する。
    pub fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = crate::settings::get(cx);
        self.state.update(cx, |state, cx| {
            state.set_soft_wrap(settings.editor_word_wrap, window, cx);
            state.set_indent_guides(settings.editor_indent_guides, window, cx);
            state.set_show_whitespaces(settings.editor_render_whitespace, window, cx);
        });
        cx.notify();
    }

    /// 保存の前の整形を、エディタの内容に反映する。
    pub fn tidy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = crate::settings::get(cx);
        let text = self.text(cx);
        // `.editorconfig` の指定は、設定より優先する。
        let mut next = document::tidy(
            &text,
            self.rules
                .trim
                .unwrap_or(settings.editor_trim_trailing_whitespace),
            self.rules
                .final_newline
                .unwrap_or(settings.editor_insert_final_newline),
        );
        if let Some(end) = self.rules.end_of_line {
            next = with_line_ends(&next, end);
        }
        if next != text && !self.document.read_only {
            self.state.update(cx, |state, cx| {
                let position = state.cursor_position();
                state.replace_all(next, window, cx);
                state.set_cursor_position(position, window, cx);
            });
        }
    }

    fn set_text(&mut self, next: String, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let position = state.cursor_position();
            state.replace_all(next, window, cx);
            state.set_cursor_position(position, window, cx);
        });
    }

    /// 改行の種類を LF と CRLF で切り替える。
    pub fn toggle_line_ends(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.document.read_only {
            return;
        }
        let text = self.text(cx);
        let end = if text.contains("\r\n") { "\n" } else { "\r\n" };
        // 保存の時に `.editorconfig` で戻さない。
        self.rules.end_of_line = None;
        self.set_text(with_line_ends(&text, end), window, cx);
        self.check(cx);
    }

    pub fn set_language(&mut self, language: &'static str, cx: &mut Context<Self>) {
        self.language = language;
        self.state
            .update(cx, |state, cx| state.set_highlighter(language, cx));
        cx.notify();
    }

    /// 選択している行を、下に複製する。
    pub fn duplicate_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.document.read_only {
            return;
        }
        let (text, range, position) = {
            let state = self.state.read(cx);
            (
                state.value().to_string(),
                state.selected_range(),
                state.cursor_position(),
            )
        };
        let (next, lines) = duplicate_lines(&text, range);
        self.state.update(cx, |state, cx| {
            state.replace_all(next, window, cx);
            let moved = Position::new(position.line + lines, position.character);
            state.set_cursor_position(moved, window, cx);
        });
        self.check(cx);
    }

    /// 選んだ場所に保存して、そのファイルのタブにする。
    pub fn write_to(
        &mut self,
        root: &Path,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.rules = editorconfig::rules(root, path);
        self.tidy(window, cx);
        let text = self.text(cx);
        let expected = match path.exists() {
            true => Some(sdedit_core::files::read(root, path)?.revision),
            false => None,
        };
        sdedit_core::files::write(root, path, &text, expected.as_deref())?;
        self.discard();
        self.document = Document::open(root, path)?.0;
        self.error = None;
        self.set_language(document::language(path, &text), cx);
        self.check(cx);
        Ok(())
    }

    /// ディスクの内容に戻す。読めなければ `false`。
    pub fn revert(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Ok((document, content)) = Document::open(self.document.root(), &self.document.path)
        else {
            return false;
        };
        self.discard();
        self.document = document;
        self.error = None;
        self.set_text(content, window, cx);
        self.check(cx);
        true
    }

    /// 自動保存できる状態。競合と削除は、利用者が決める。
    pub fn can_auto_save(&self) -> bool {
        self.dirty
            && self.document.stale.is_none()
            && !self.document.read_only
            && !self.document.untitled
    }

    pub fn save(&mut self, overwrite: bool, cx: &mut Context<Self>) -> Result<(), SaveError> {
        let text = self.text(cx);
        let result = self.document.save(&text, overwrite);
        self.error = match &result {
            Err(SaveError::Failed(error)) => {
                Some(trf!("Cannot save: {error}", "保存できません: {error}"))
            }
            _ => None,
        };
        self.check(cx);
        result
    }

    /// 指定の行と列（1始まり）へ移る。
    /// ステータスバーに出す内容。行と列は1始まり。
    pub fn summary(&self, cx: &App) -> Summary {
        let state = self.state.read(cx);
        let position = state.cursor_position();
        let text = state.value();
        Summary {
            line: position.line + 1,
            column: position.character + 1,
            newline: if text.contains("\r\n") { "CRLF" } else { "LF" },
            language: self.language,
            indent: crate::indent::label(self.indent),
        }
    }

    pub fn go_to(&mut self, line: u32, column: u32, window: &mut Window, cx: &mut Context<Self>) {
        let line = line.saturating_sub(1);
        let text = self.text(cx);
        let row = text.split('\n').nth(line as usize).unwrap_or_default();
        let position = Position::new(line, characters(row, column.saturating_sub(1)));
        self.state.update(cx, |state, cx| {
            state.set_cursor_position(position, window, cx)
        });
    }
}

/// `.editorconfig` の指定がない項目は、内容から推定する。
fn indent_of(rules: &Rules, text: &str, language: &str) -> TabSize {
    let detected = crate::indent::detect(text, language);
    TabSize {
        tab_size: rules
            .indent_size
            .or(rules.tab_width)
            .unwrap_or(detected.tab_size),
        hard_tabs: rules.tabs.unwrap_or(detected.hard_tabs),
    }
}

fn with_line_ends(text: &str, end: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', end)
}

/// `range`（バイト位置）がかかる行を、下に複製する。戻り値は、本文と増えた行数。
fn duplicate_lines(text: &str, range: std::ops::Range<usize>) -> (String, u32) {
    let start = text[..range.start].rfind('\n').map_or(0, |at| at + 1);
    // 次の行の先頭で終わる選択は、その行を含めない。
    let last = match range.end > range.start && text[..range.end].ends_with('\n') {
        true => range.end - 1,
        false => range.end,
    };
    let end = text[last..].find('\n').map_or(text.len(), |at| last + at);
    let block = &text[start..end];
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let next = format!(
        "{}{newline}{}{}",
        text[..end].trim_end_matches('\r'),
        block.trim_end_matches('\r'),
        &text[text[..end].trim_end_matches('\r').len()..]
    );
    (next, block.matches('\n').count() as u32 + 1)
}

/// 行番号の横の、変更の印。
/// 変更の印と、コメントのある行の印。
struct Marks(Rc<Vec<Hunk>>, Rc<Vec<usize>>);

impl LineDecorationProvider for Marks {
    fn line_decorations(&self, rows: std::ops::Range<usize>, _: &App) -> Vec<LineDecoration> {
        rows.filter_map(|row| {
            let hunk = self.0.iter().find(|hunk| hunk.covers(row));
            let color = match hunk.map(|hunk| hunk.change) {
                Some(Change::Added) => theme::added_mark(),
                Some(Change::Modified) => theme::modified_mark(),
                Some(Change::Deleted) => theme::danger(),
                None if self.1.contains(&row) => theme::accent(),
                None => return None,
            };
            Some(
                LineDecoration::new(row)
                    .with_gutter_icon(crate::assets::CHANGE_BAR, rgb(color).into()),
            )
        })
        .collect()
    }

    fn has_gutter_icons(&self) -> bool {
        true
    }
}

/// 列の指定は UTF-16 の位置（今の版と同じ）。エディタの部品は文字数で数える。
fn characters(row: &str, utf16: u32) -> u32 {
    let mut seen = 0;
    row.chars()
        .take_while(|character| {
            seen += character.len_utf16() as u32;
            seen <= utf16
        })
        .count() as u32
}

impl EventEmitter<PanelEvent> for EditorTab {}
impl EventEmitter<EditorEvent> for EditorTab {}

impl Focusable for EditorTab {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        Focusable::focus_handle(self.state.read(cx), cx)
    }
}

impl Render for EditorTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = crate::settings::get(cx);
        let family = settings.editor_font_family.clone();
        let notice = self.error.clone().or_else(|| match self.document.stale {
            Some(Stale::Changed) => Some(
                tr(
                    "The file changed on disk. Saving asks before overwriting.",
                    "ディスクの内容が変わりました。保存すると、上書きの確認が出ます。",
                )
                .into(),
            ),
            Some(Stale::Deleted) => Some(
                tr(
                    "The file was deleted. Saving creates it again.",
                    "ファイルが削除されました。保存すると、作り直します。",
                )
                .into(),
            ),
            None => None,
        });
        div()
            .key_context("FileEditor")
            .size_full()
            .flex()
            .flex_col()
            .when(settings.editor_show_toolbar, |view| {
                view.child(self.toolbar(cx))
            })
            .when(!self.conflicts.is_empty(), |view| {
                let count = self.conflicts.len();
                let choose = |id: &'static str, label: &'static str, choice: Choice| {
                    div().id(id).underline().child(label).on_click(cx.listener(
                        move |tab, _, window, cx| tab.resolve_conflict(choice, window, cx),
                    ))
                };
                view.child(
                    div()
                        .flex()
                        .gap_3()
                        .px_2()
                        .py_1()
                        .bg(rgb(theme::notice_bg()))
                        .text_color(rgb(theme::notice_fg()))
                        .child(div().flex_1().child(trf!(
                            "{count} merge conflicts. The one at the cursor:",
                            "マージの競合が{count}か所あります。カーソルの位置の競合:"
                        )))
                        .child(choose(
                            "conflict-current",
                            tr("Accept Current", "現在の内容"),
                            Choice::Current,
                        ))
                        .child(choose(
                            "conflict-incoming",
                            tr("Accept Incoming", "取り込む内容"),
                            Choice::Incoming,
                        ))
                        .child(choose(
                            "conflict-both",
                            tr("Accept Both", "両方"),
                            Choice::Both,
                        )),
                )
            })
            .when_some(notice, |view, notice| {
                view.child(
                    div()
                        .px_2()
                        .py_1()
                        .bg(rgb(theme::notice_bg()))
                        .text_color(rgb(theme::notice_fg()))
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .child(div().flex_1().child(notice))
                                .when(self.document.stale == Some(Stale::Changed), |row| {
                                    row.child(
                                        div()
                                            .id("compare")
                                            .flex_none()
                                            .underline()
                                            .child(tr("Compare", "比較する"))
                                            .on_click(cx.listener(|_, _, _, cx| {
                                                cx.emit(EditorEvent::Compare)
                                            })),
                                    )
                                }),
                        ),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .text_size(px(settings.editor_font_size as f32))
                    .when(!family.is_empty(), |view| view.font_family(family))
                    .child(
                        Editor::new(&self.state)
                            .context_menu({
                                let state = self.state.clone();
                                move |menu, _, cx| {
                                    let found = state.read(cx).context_menu_capabilities();
                                    default_context_menu(menu, found)
                                        .separator()
                                        .menu(
                                            tr("Find References", "参照を検索"),
                                            Box::new(FindReferences),
                                        )
                                        .menu(
                                            tr("Format Document", "ドキュメントの整形"),
                                            Box::new(FormatDocument),
                                        )
                                        .separator()
                                        .menu(
                                            tr(
                                                "Send Selection to Terminal…",
                                                "選択範囲を端末へ送る…",
                                            ),
                                            Box::new(SendSelection),
                                        )
                                        .menu(
                                            tr("Add Comment to Line", "行にコメント"),
                                            Box::new(AddComment),
                                        )
                                }
                            })
                            .disabled(self.document.read_only)
                            .h(relative(1.)),
                    ),
            )
    }
}

impl EditorTab {
    /// 保存、整形などのボタン。押すと、エディタにフォーカスを移して同じ操作を行う。
    fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let markdown = self.language == "markdown";
        let symbols = self.state.read(cx).lsp().definition_provider.is_some();
        let button = |id: &'static str,
                      label: &'static str,
                      action: Box<dyn gpui::Action>,
                      cx: &mut Context<Self>| {
            div()
                .id(id)
                .px_2()
                .rounded(px(5.))
                .hover(|style| style.bg(rgb(theme::raised())))
                .child(label)
                .on_click(cx.listener(move |tab, _, window, cx| {
                    let focus = tab.state.focus_handle(cx);
                    window.focus(&focus, cx);
                    window.dispatch_action(action.boxed_clone(), cx);
                }))
        };
        let mut bar = div()
            .flex()
            .flex_none()
            .gap_1()
            .px_2()
            .py_0p5()
            .text_size(px(12.))
            .border_b_1()
            .border_color(rgb(theme::line()))
            .child(button("save", tr("Save", "保存"), Box::new(Save), cx));
        if symbols {
            bar = bar
                .child(button(
                    "format",
                    tr("Format", "整形"),
                    Box::new(FormatDocument),
                    cx,
                ))
                .child(button(
                    "definition",
                    tr("Definition", "定義"),
                    Box::new(GoToDefinition),
                    cx,
                ))
                .child(button(
                    "references",
                    tr("References", "参照"),
                    Box::new(FindReferences),
                    cx,
                ))
                .child(button(
                    "quick-fix",
                    tr("Quick Fix", "クイックフィックス"),
                    Box::new(ToggleCodeActions),
                    cx,
                ));
        }
        if markdown {
            bar = bar.child(button(
                "preview",
                tr("Preview", "プレビュー"),
                Box::new(ShowPreview),
                cx,
            ));
        }
        bar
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
            pinned: self.pinned,
        }
        .state()
    }
}

impl Panel for EditorTab {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = cx.entity_id();
        let title = {
            let mut title = self.name();
            if self.document.read_only {
                title.push_str(tr(" (read-only)", "（読み取り専用）"));
            }
            if self.dirty {
                title.push_str(" ●");
            }
            if self.pinned {
                title.insert_str(0, "📌 ");
            }
            div().when(self.preview, |view| view.italic()).child(title)
        };
        crate::tab_close::title(id, title)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn duplicates_the_lines_of_the_selection() {
        let dup = |text, range| super::duplicate_lines(text, range);
        assert_eq!(dup("a\nb\nc", 2..2), ("a\nb\nb\nc".into(), 1));
        assert_eq!(dup("a\nb", 0..3), ("a\nb\na\nb".into(), 2));
        assert_eq!(dup("a\r\nb\r\n", 0..3), ("a\r\na\r\nb\r\n".into(), 1));
    }

    #[test]
    fn counts_characters_up_to_a_utf16_column() {
        assert_eq!(super::characters("abc", 2), 2);
        assert_eq!(super::characters("😀ab", 3), 2);
        assert_eq!(super::characters("日本", 1), 1);
        assert_eq!(super::characters("a", 9), 1);
    }
}
