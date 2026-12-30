//! 端末1つ分の表示と入力。

use super::header;
use super::paste;
use crate::i18n::tr;
use crate::theme;
use crate::trf;
use std::{
    ops::Range,
    path::{Path, PathBuf},
};

use gpui::prelude::*;
use gpui::{
    actions, anchored, canvas, deferred, div, fill, font, point, px, rgb, size, App, Bounds,
    ClipboardItem, Context, ElementInputHandler, Entity, EntityInputHandler, EventEmitter,
    FocusHandle, Focusable, Font, FontStyle, FontWeight, Hsla, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, Pixels, Point, ScrollEvent, SharedString, TextAlign, TextRun,
    UTF16Selection, UnderlineStyle, Window,
};
use libghostty_vt::{
    color::Rgb,
    render::{CellIterator, CursorViewport, RowIterator},
    screen::CellWide,
    style::Underline,
    terminal::ScrollViewport,
    RenderState,
};

use sdedit_core::pty_manager::{PtyEvent, PtyLaunch, PtyManager};

use super::{
    find, keys, links,
    screen::{Screen, Signal},
    select,
};
use crate::color::Color;
use crate::workspace::{
    CloseTab, RenameTerminal, SendSelection, SplitDown, SplitRight, ToggleEnter, Workspace,
};

const FONT: &str = "Menlo";
// 今の版の端末の初期値（14px、スクロールバック1000行）に合わせる。設定は未実装。

actions!(terminal, [Copy, Paste, SelectAll, Find]);

/// ウィンドウに知らせる出来事。
pub enum TerminalEvent {
    /// Enter を送った。
    Input,
    Signal(Signal),
    /// 名前の入力を確定した。空なら、自動の名前に戻す。
    Rename(String),
    Color(Option<Color>),
    /// 画面のパスを開く。
    Open(PathBuf, u32, u32),
}

impl EventEmitter<TerminalEvent> for TerminalView {}

pub struct TerminalView {
    id: String,
    pty: PtyManager,
    screen: Screen,
    render_state: RenderState<'static>,
    rows: RowIterator<'static>,
    cells: CellIterator<'static>,
    focus: FocusHandle,
    grid: (u16, u16),
    cell_width: Pixels,
    bounds: Bounds<Pixels>,
    cursor: Point<Pixels>,
    marked: String,
    exited: bool,
    /// `send --enter` を受け付けるか。右クリックのメニューの表示に使う。
    pub allow_enter: bool,
    /// ウィンドウが調べた、状態やブランチなど。
    pub info: header::Info,
    /// 今の作業ディレクトリ。メニューからコピーする。
    pub cwd: PathBuf,
    /// 名前の入力中の文字列。入力した文字はここに入る。
    rename: Option<String>,
    /// ドラッグ中の始点。
    anchor: Option<select::Anchor>,
    /// 設定の文字。
    face: Face,
    /// 右クリックのメニューの位置。
    menu: Option<Point<Pixels>>,
    /// 検索中の状態。開いている間は、入力した文字が検索語になる。
    find: Option<find::Find>,
    /// マウスが指しているセル。リンクの上なら下線を引く。
    hover: Option<select::Cell>,
}

impl TerminalView {
    pub fn new(
        id: String,
        pty: PtyManager,
        folder: &Path,
        launch: PtyLaunch,
        control: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) -> Result<Entity<Self>, String> {
        let grid = (80, 24);
        let settings = crate::settings::get(cx);
        let face = Face::new(&settings);
        let screen =
            Screen::new(grid.0, grid.1, settings.scrollback as usize).map_err(|e| e.to_string())?;

        let render_state = RenderState::new().map_err(|e| e.to_string())?;
        let rows = RowIterator::new().map_err(|e| e.to_string())?;
        let cells = CellIterator::new().map_err(|e| e.to_string())?;
        let (sender, receiver) = async_channel::bounded::<PtyEvent>(4);
        pty.create(
            id.clone(),
            folder,
            grid.0,
            grid.1,
            control,
            launch,
            move |event| sender.send_blocking(event).is_ok(),
        )
        .map_err(|e| format!("{e:?}"))?;

        let cwd = folder.to_path_buf();
        let view = cx.new(|cx| Self {
            id,
            pty,
            screen,
            render_state,
            rows,
            cells,
            focus: cx.focus_handle(),
            grid,
            cell_width: px(8.),
            bounds: Bounds::default(),
            cursor: Point::default(),
            marked: String::new(),
            exited: false,
            allow_enter: false,
            info: header::Info::default(),
            cwd,
            rename: None,
            face,
            anchor: None,
            menu: None,
            find: None,
            hover: None,
        });
        view.update(cx, |_, cx| {
            cx.spawn_in(window, async move |view, cx| {
                while let Ok(event) = receiver.recv().await {
                    if view.update(cx, |view, cx| view.receive(event, cx)).is_err() {
                        break;
                    }
                }
            })
            .detach();
        });
        Ok(view)
    }

    /// 設定の変更を反映する。
    pub fn apply(&mut self, settings: &crate::settings::Settings, cx: &mut Context<Self>) {
        self.face = Face::new(settings);
        self.screen.recolor();
        self.screen.set_scrollback(settings.scrollback as usize);
        // 次の描画で、セルの大きさから行と列を決め直す。
        self.grid = (0, 0);
        cx.notify();
    }

    fn receive(&mut self, event: PtyEvent, cx: &mut Context<Self>) {
        match event {
            PtyEvent::Output { data } => {
                let replies = self.screen.feed(&data);
                if !replies.is_empty() {
                    self.send(&replies);
                }
                for signal in self.screen.signals() {
                    cx.emit(TerminalEvent::Signal(signal));
                }
            }
            _ => self.exited = true,
        }
        cx.notify();
    }

    fn send(&self, bytes: &[u8]) {
        // `PtyManager::write` は文字列を受け取る。試作で送るバイト列は UTF-8。
        if let Ok(text) = std::str::from_utf8(bytes) {
            let _ = self.pty.write(&self.id, text);
        }
    }

    fn type_text(&mut self, text: &str) {
        select::clear(&self.screen.terminal);
        let _ = self.screen.terminal.scroll_viewport(ScrollViewport::Bottom);
        self.send(text.as_bytes());
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        // 変換中のキーは IME が処理する。
        if !self.marked.is_empty() {
            return;
        }
        if self.rename.is_some() {
            self.rename_key(stroke, cx);
            return;
        }
        if self.find.is_some() {
            self.find_key(stroke, cx);
            return;
        }
        if let Some(bytes) = keys::encode(&self.screen.terminal, stroke) {
            select::clear(&self.screen.terminal);
            let _ = self.screen.terminal.scroll_viewport(ScrollViewport::Bottom);
            self.send(&bytes);
            if stroke.key == "enter" {
                cx.emit(TerminalEvent::Input);
            }
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn open_find(&mut self, _: &Find, _: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.rename = None;
        if self.find.is_none() {
            self.find = find::Find::new(&self.screen.terminal).ok();
        }
        cx.notify();
    }

    /// 検索中のキー。Return で古い方、⇧Return で新しい方、Esc で閉じる。
    fn find_key(&mut self, stroke: &gpui::Keystroke, cx: &mut Context<Self>) {
        match stroke.key.as_str() {
            "escape" => {
                self.find = None;
                select::clear(&self.screen.terminal);
            }
            "enter" => {
                if let Some(find) = &mut self.find {
                    let _ = find.step(&self.screen.terminal, stroke.modifiers.shift);
                }
            }
            "backspace" => {
                if let Some(mut query) = self.find.as_ref().map(|find| find.query.clone()) {
                    query.pop();
                    self.search_for(query);
                }
            }
            // 文字は IME の経路（`replace_text_in_range`）で受け取る。
            _ if keys::encode(&self.screen.terminal, stroke).is_none() => return,
            _ => {}
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub fn start_rename(&mut self, current: String, cx: &mut Context<Self>) {
        self.menu = None;
        self.find = None;
        self.rename = Some(current);
        cx.notify();
    }

    /// 名前の入力中のキー。Return で確定、Esc で取り消し。
    fn rename_key(&mut self, stroke: &gpui::Keystroke, cx: &mut Context<Self>) {
        match stroke.key.as_str() {
            "escape" => self.rename = None,
            "enter" => {
                if let Some(name) = self.rename.take() {
                    cx.emit(TerminalEvent::Rename(name));
                }
            }
            "backspace" => {
                if let Some(name) = &mut self.rename {
                    name.pop();
                }
            }
            // 文字は IME の経路で受け取る。
            _ if keys::encode(&self.screen.terminal, stroke).is_none() => return,
            _ => {}
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn search_for(&mut self, query: String) {
        if let Some(find) = &mut self.find {
            if let Err(error) = find.set(&mut self.screen.terminal, query) {
                eprintln!("search: {error}");
            }
        }
    }

    fn input(&mut self, text: &str) {
        if let Some(name) = &mut self.rename {
            name.extend(text.chars().filter(|char| !char.is_control()));
            return;
        }
        match &self.find {
            Some(find) => {
                let query = format!("{}{text}", find.query);
                self.search_for(query);
            }
            None => self.type_text(text),
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        if let Ok(Some(text)) = select::text(&self.screen.terminal) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
        cx.notify();
    }

    /// 制御文字は貼り付けない。改行があれば、確認してから貼り付ける。
    fn paste_checked(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        if text.is_empty() || self.exited {
            return;
        }
        if paste::has_controls(&text) {
            drop(window.prompt(
                gpui::PromptLevel::Warning,
                tr(
                    "Cannot paste text that contains terminal control characters.",
                    "端末の制御文字を含む文字列は、貼り付けられません。",
                ),
                None,
                &[tr("Close", "閉じる")],
                cx,
            ));
            return;
        }
        if !text.contains(['\n', '\r']) {
            self.insert(&text, cx);
            return;
        }
        let answer = window.prompt(
            gpui::PromptLevel::Warning,
            tr(
                "Paste multiple lines into the terminal?",
                "複数の行を端末に貼り付けますか？",
            ),
            Some(&paste::preview(&text)),
            &[tr("Paste", "貼り付け"), tr("Cancel", "キャンセル")],
            cx,
        );
        cx.spawn(async move |view, cx| {
            if answer.await == Ok(0) {
                let _ = view.update(cx, |view, cx| view.insert(&text, cx));
            }
        })
        .detach();
    }

    fn clear_scrollback(&mut self, cx: &mut Context<Self>) {
        self.menu = None;
        self.screen.feed(b"\x1b[3J");
        cx.notify();
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            if self.find.is_some() || self.rename.is_some() {
                self.input(text.lines().next().unwrap_or_default());
                cx.notify();
                return;
            }
            self.paste_checked(text, window, cx);
        }
        cx.notify();
    }

    pub fn selected_text(&self) -> Option<String> {
        select::text(&self.screen.terminal)
            .ok()
            .flatten()
            .filter(|text| !text.is_empty())
    }

    pub fn bracketed_paste(&self) -> bool {
        self.screen.bracketed_paste()
    }

    /// 貼り付けと同じ方法で入力する。
    pub fn insert(&mut self, text: &str, cx: &mut Context<Self>) {
        let text = self.screen.paste(text);
        self.type_text(&text);
        // 括弧付き貼り付けでなければ、改行は Enter と同じ。
        if !text.starts_with("\x1b[200~") && text.contains('\r') {
            cx.emit(TerminalEvent::Input);
        }
    }

    /// Enter を送る。
    pub fn submit(&mut self, cx: &mut Context<Self>) {
        self.type_text("\r");
        cx.emit(TerminalEvent::Input);
    }

    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        let _ = select::all(&self.screen.terminal);
        cx.notify();
    }

    /// 画面の位置を、表示中の (列, 行) にする。
    fn cell_at(&self, position: Point<Pixels>) -> select::Cell {
        let x = ((position.x - self.bounds.origin.x) / self.cell_width).max(0.);
        let y = ((position.y - self.bounds.origin.y) / px(self.face.line)).max(0.);
        (
            (x as u16).min(self.grid.0 - 1),
            (y as u32).min(u32::from(self.grid.1) - 1),
        )
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.menu = None;
        select::clear(&self.screen.terminal);
        let cell = self.cell_at(event.position);
        // ⌘クリックはリンクを開く。
        if event.modifiers.platform {
            self.anchor = None;
            if let Some(link) = links::at(&self.screen.terminal, cell, self.grid.0, &self.cwd) {
                match link.target {
                    links::Target::Url(url) => cx.open_url(&url),
                    links::Target::File { path, line, column } => {
                        cx.emit(TerminalEvent::Open(path, line, column))
                    }
                }
            }
            return;
        }
        if event.click_count > 1 {
            self.anchor = None;
            let _ = select::expand(&self.screen.terminal, cell, event.click_count);
        } else {
            self.anchor = select::anchor(&self.screen.terminal, cell).ok();
        }
        cx.notify();
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.anchor = None;
            let cell = Some(self.cell_at(event.position));
            if cell != self.hover {
                self.hover = cell;
                cx.notify();
            }
            return;
        }
        if let Some(anchor) = &self.anchor {
            let head = self.cell_at(event.position);
            let _ = select::drag(&self.screen.terminal, anchor, head);
            cx.notify();
        }
    }

    fn open_menu(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.menu = Some(event.position);
        cx.notify();
    }

    /// 右クリックのメニューから、ウィンドウの操作を呼ぶ。
    fn dispatch(
        &mut self,
        action: Box<dyn gpui::Action>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.menu = None;
        window.focus(&self.focus, cx);
        window.dispatch_action(action, cx);
        cx.notify();
    }

    fn copy_value(&mut self, value: String, cx: &mut Context<Self>) {
        self.menu = None;
        cx.write_to_clipboard(ClipboardItem::new_string(value));
        cx.notify();
    }

    /// 色の選択。左端は色なし。
    fn color_row(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let choices = std::iter::once(None).chain(Color::ALL.into_iter().map(Some));
        div()
            .px_3()
            .py_1()
            .flex()
            .gap_2()
            .children(choices.enumerate().map(|(index, color)| {
                div()
                    .id(("color", index))
                    .size(px(14.))
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(theme::muted()))
                    .when_some(color, |dot, color| dot.bg(rgb(color.rgb())))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.menu = None;
                        cx.emit(TerminalEvent::Color(color));
                        cx.notify();
                    }))
            }))
    }

    fn menu_items(&self, at: Point<Pixels>, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = matches!(self.screen.terminal.selection(), Ok(Some(_)));
        let item = |label: &'static str, enabled: bool| {
            div()
                .id(label)
                .px_3()
                .py_1()
                .text_color(rgb(if enabled {
                    theme::text()
                } else {
                    theme::muted()
                }))
                .hover(|style| style.bg(rgb(theme::terminal_selection())))
                .child(label)
        };
        anchored().position(at).snap_to_window().child(
            div()
                .occlude()
                .w(px(200.))
                .py_1()
                .text_size(px(12.))
                .bg(rgb(theme::chrome()))
                .border_1()
                .border_color(rgb(theme::line()))
                .rounded_md()
                .on_mouse_down_out(cx.listener(|view, _, _, cx| {
                    view.menu = None;
                    cx.notify();
                }))
                .child(
                    item(tr("Copy  ⌘C", "コピー  ⌘C"), selected)
                        .on_click(cx.listener(|view, _, window, cx| view.copy(&Copy, window, cx))),
                )
                .child(
                    item(tr("Paste  ⌘V", "貼り付け  ⌘V"), true).on_click(
                        cx.listener(|view, _, window, cx| view.paste(&Paste, window, cx)),
                    ),
                )
                .child(item(tr("Select All  ⌘A", "すべて選択  ⌘A"), true).on_click(
                    cx.listener(|view, _, window, cx| view.select_all(&SelectAll, window, cx)),
                ))
                .child(div().my_1().h(px(1.)).bg(rgb(theme::line())))
                .child(
                    item(
                        tr("Send Selection to Terminal…", "選択範囲を端末へ送る…"),
                        selected,
                    )
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.dispatch(Box::new(SendSelection), window, cx)
                    })),
                )
                .child(
                    item(tr("Split Right", "右に分割"), true).on_click(cx.listener(
                        |view, _, window, cx| view.dispatch(Box::new(SplitRight), window, cx),
                    )),
                )
                .child(
                    item(tr("Split Down", "下に分割"), true).on_click(cx.listener(
                        |view, _, window, cx| view.dispatch(Box::new(SplitDown), window, cx),
                    )),
                )
                .child(
                    item(
                        if self.allow_enter {
                            tr("Disallow Enter Sending", "Enter 送信を禁止")
                        } else {
                            tr("Allow Enter Sending", "Enter 送信を許可")
                        },
                        !self.exited,
                    )
                    .on_click(cx.listener(|view, _, window, cx| {
                        view.dispatch(Box::new(ToggleEnter), window, cx)
                    })),
                )
                .child(div().my_1().h(px(1.)).bg(rgb(theme::line())))
                .child(
                    item(tr("Rename…", "名前を変更…"), true).on_click(cx.listener(
                        |view, _, window, cx| view.dispatch(Box::new(RenameTerminal), window, cx),
                    )),
                )
                .child(self.color_row(cx))
                .child(
                    item(tr("Copy Terminal ID", "端末 ID をコピー"), true).on_click(
                        cx.listener(|view, _, _, cx| view.copy_value(view.id.clone(), cx)),
                    ),
                )
                .child(
                    item(
                        tr("Copy Working Directory", "作業ディレクトリをコピー"),
                        true,
                    )
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.copy_value(view.cwd.to_string_lossy().into_owned(), cx)
                    })),
                )
                .child(
                    item(
                        tr(
                            "Reveal Working Directory in Finder",
                            "作業ディレクトリを Finder で表示",
                        ),
                        true,
                    )
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.menu = None;
                        cx.reveal_path(&view.cwd);
                        cx.notify();
                    })),
                )
                .child(
                    item(tr("Clear Scrollback", "スクロールバックを消去"), true)
                        .on_click(cx.listener(|view, _, _, cx| view.clear_scrollback(cx))),
                )
                .child(div().my_1().h(px(1.)).bg(rgb(theme::line())))
                .child(
                    item(tr("Close Terminal", "端末を閉じる"), true).on_click(cx.listener(
                        |view, _, window, cx| view.dispatch(Box::new(CloseTab), window, cx),
                    )),
                ),
        )
    }

    fn scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let lines = event.delta.pixel_delta(px(self.face.line)).y / px(self.face.line);
        let lines = if lines.abs() < 1. {
            lines.signum() as isize * isize::from(lines != 0.)
        } else {
            lines.round() as isize
        };
        if lines != 0 {
            let _ = self
                .screen
                .terminal
                .scroll_viewport(ScrollViewport::Delta(-lines));
            cx.notify();
        }
    }

    /// マウスが指しているリンク。出力やスクロールで変わるため、毎回調べる。
    fn hovered_link(&self) -> Option<(u32, links::Link)> {
        let cell = self.hover?;
        links::at(&self.screen.terminal, cell, self.grid.0, &self.cwd).map(|link| (cell.1, link))
    }

    /// 帯の代わりに出す文。入力中の検索語や名前、リンクの行き先。
    fn prompt(&self) -> Option<String> {
        // 表示の文字と行き先が違うリンクもあるため、開く前に行き先を出す。
        if let Some((_, link)) = self.hovered_link() {
            return Some(trf!(
                "⌘-click to open: {}",
                "⌘クリックで開く: {}",
                link.target.label()
            ));
        }
        if let Some(name) = &self.rename {
            return Some(trf!(
                "Name: {name}▏ Return to save, Esc to cancel",
                "名前: {name}▏ Return で保存、Esc で取り消し"
            ));
        }
        let find = self.find.as_ref()?;
        Some(trf!(
            "Find: {}▏ {}",
            "検索: {}▏ {}",
            find.query,
            find.status
        ))
    }

    fn fit(&mut self, bounds: Bounds<Pixels>, window: &mut Window) {
        let line = shape(
            window,
            "M",
            &self.face,
            self.face.font(),
            gpui::white(),
            None,
            None,
        );
        self.cell_width = line.width;
        let cols = ((bounds.size.width / self.cell_width) as u16).max(2);
        let rows = ((bounds.size.height / px(self.face.line)) as u16).max(2);
        self.bounds = bounds;
        if (cols, rows) != self.grid {
            self.grid = (cols, rows);
            let _ = self.screen.terminal.resize(
                cols,
                rows,
                f32::from(self.cell_width) as u32,
                self.face.line as u32,
            );
            let _ = self.pty.resize(&self.id, cols, rows);
        }
    }

    fn paint(&mut self, window: &mut Window, cx: &mut App) -> libghostty_vt::error::Result<()> {
        let origin = self.bounds.origin;
        let cell_width = self.cell_width;
        let link = self.hovered_link();
        let snapshot = self.render_state.update(&self.screen.terminal)?;
        let colors = snapshot.colors()?;
        window.paint_quad(fill(self.bounds, color(colors.background)));

        let mut row_iter = self.rows.update(&snapshot)?;
        let mut y = origin.y;
        while let Some(row) = row_iter.next() {
            let mut cell_iter = self.cells.update(row)?;
            let mut column = 0u16;
            let mut run = Run::default();
            while let Some(cell) = cell_iter.next() {
                let x = column;
                column += 1;
                let wide = cell.raw_cell()?.wide()?;
                if wide == CellWide::SpacerTail {
                    continue;
                }
                let style = cell.style()?;
                let mut fg = cell.fg_color()?.unwrap_or(colors.foreground);
                let mut bg = cell.bg_color()?;
                if style.inverse {
                    let previous = fg;
                    fg = bg.unwrap_or(colors.background);
                    bg = Some(previous);
                }
                let width = if wide == CellWide::Wide { 2. } else { 1. };
                let bg = if cell.is_selected()? {
                    Some(rgb(theme::terminal_selection()).into())
                } else {
                    bg.map(color)
                };
                if let Some(bg) = bg {
                    window.paint_quad(fill(
                        Bounds::new(
                            point(origin.x + cell_width * f32::from(x), y),
                            size(cell_width * width, px(self.face.line)),
                        ),
                        bg,
                    ));
                }
                let graphemes = cell.graphemes()?;
                let blank = style.invisible || graphemes.is_empty();
                let attributes = Attributes {
                    fg,
                    bold: style.bold,
                    italic: style.italic,
                    faint: style.faint,
                    underline: style.underline != Underline::None,
                };
                // 1文字ずつ形を作ると遅いため、同じ属性の半角の並びはまとめる。
                // 全角と、複数の符号でできた文字は、位置がずれないように単独で描く。
                let single = wide == CellWide::Wide || graphemes.len() > 1;
                if single || (!run.text.is_empty() && run.attributes != attributes) {
                    run.paint(origin.x, y, cell_width, &self.face, window, cx);
                }
                if run.text.is_empty() {
                    if blank {
                        continue;
                    }
                    run.start = x;
                    run.attributes = attributes;
                }
                if blank {
                    run.text.push(' ');
                } else {
                    run.text.extend(graphemes.iter());
                }
                if single {
                    run.paint_free(origin.x, y, cell_width, &self.face, window, cx);
                }
            }
            run.paint(origin.x, y, cell_width, &self.face, window, cx);
            y += px(self.face.line);
        }

        if let Some((row, link)) = link {
            let (first, last) = link.cols;
            let at = point(
                origin.x + cell_width * f32::from(first),
                origin.y + px(self.face.line) * (row as f32 + 1.) - px(2.),
            );
            let width = cell_width * f32::from(last - first + 1);
            window.paint_quad(fill(
                Bounds::new(at, size(width, px(1.))),
                color(colors.foreground),
            ));
        }

        if let Some(CursorViewport { x, y, .. }) = snapshot.cursor_viewport()? {
            let at = point(
                origin.x + cell_width * f32::from(x),
                origin.y + px(self.face.line) * f32::from(y),
            );
            self.cursor = at;
            if snapshot.cursor_visible()? && self.marked.is_empty() {
                let focused = self.focus.is_focused(window);
                let width = if focused { cell_width } else { px(2.) };
                let mut cursor = color(colors.cursor.unwrap_or(colors.foreground));
                cursor.a = 0.5;
                window.paint_quad(fill(
                    Bounds::new(at, size(width, px(self.face.line))),
                    cursor,
                ));
            }
        }
        if !self.marked.is_empty() {
            // 変換中の文字列は、カーソルの位置に下線付きで重ねる。
            let line = shape(
                window,
                &self.marked,
                &self.face,
                self.face.font(),
                color(colors.foreground),
                Some(UnderlineStyle {
                    thickness: px(1.),
                    color: None,
                    wavy: false,
                }),
                None,
            );
            window.paint_quad(fill(
                Bounds::new(self.cursor, size(line.width, px(self.face.line))),
                color(colors.background),
            ));
            let _ = line.paint(
                self.cursor,
                px(self.face.line),
                TextAlign::Left,
                None,
                window,
                cx,
            );
        }
        Ok(())
    }
}

#[derive(Clone, PartialEq)]
struct Attributes {
    fg: Rgb,
    bold: bool,
    italic: bool,
    faint: bool,
    underline: bool,
}

impl Default for Attributes {
    fn default() -> Self {
        Self {
            fg: Rgb { r: 0, g: 0, b: 0 },
            bold: false,
            italic: false,
            faint: false,
            underline: false,
        }
    }
}

#[derive(Default)]
struct Run {
    start: u16,
    text: String,
    attributes: Attributes,
}

impl Run {
    /// 半角の並びを、セルの幅にそろえて描く。
    fn paint(
        &mut self,
        x: Pixels,
        y: Pixels,
        cell: Pixels,
        face: &Face,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.draw(x, y, cell, Some(cell), face, window, cx);
    }

    /// 全角などを、フォントの幅のまま描く。
    fn paint_free(
        &mut self,
        x: Pixels,
        y: Pixels,
        cell: Pixels,
        face: &Face,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.draw(x, y, cell, None, face, window, cx);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw(
        &mut self,
        x: Pixels,
        y: Pixels,
        cell: Pixels,
        force_width: Option<Pixels>,
        style: &Face,
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.text.is_empty() {
            return;
        }
        let mut face = style.font();
        if self.attributes.bold {
            face.weight = FontWeight::BOLD;
        }
        if self.attributes.italic {
            face.style = FontStyle::Italic;
        }
        let mut fg = color(self.attributes.fg);
        if self.attributes.faint {
            fg.a = 0.6;
        }
        let underline = self.attributes.underline.then_some(UnderlineStyle {
            thickness: px(1.),
            color: None,
            wavy: false,
        });
        let line = shape(window, &self.text, style, face, fg, underline, force_width);
        let _ = line.paint(
            point(x + cell * f32::from(self.start), y),
            px(style.line),
            TextAlign::Left,
            None,
            window,
            cx,
        );
        self.text.clear();
    }
}

/// 端末の文字。
#[derive(Clone)]
struct Face {
    family: SharedString,
    size: f32,
    line: f32,
}

impl Face {
    fn new(settings: &crate::settings::Settings) -> Self {
        let family = settings.terminal_font_family.clone();
        let size = settings.font_size as f32;
        Self {
            family: if family.is_empty() {
                FONT.into()
            } else {
                family.into()
            },
            size,
            line: (size * 1.21).round(),
        }
    }

    fn font(&self) -> Font {
        font(self.family.clone())
    }
}

fn color(value: Rgb) -> Hsla {
    rgb(u32::from(value.r) << 16 | u32::from(value.g) << 8 | u32::from(value.b)).into()
}

fn shape(
    window: &mut Window,
    text: &str,
    style: &Face,
    face: Font,
    fg: Hsla,
    underline: Option<UnderlineStyle>,
    force_width: Option<Pixels>,
) -> gpui::ShapedLine {
    let text = SharedString::from(text.to_owned());
    let run = TextRun {
        len: text.len(),
        font: face,
        color: fg,
        background_color: None,
        underline,
        strikethrough: None,
    };
    window
        .text_system()
        .shape_line(text, px(style.size), &[run], force_width)
}

impl EntityInputHandler for TerminalView {
    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let end = self.marked.encode_utf16().count();
        Some(UTF16Selection {
            range: end..end,
            reversed: false,
        })
    }

    fn set_selected_text_range(&mut self, _: Range<usize>, _: &mut Window, _: &mut Context<Self>) {}

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.marked.encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        (!self.marked.is_empty()).then(|| 0..self.marked.encode_utf16().count())
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked.clear();
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked.clear();
        self.input(text);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.marked = text.to_owned();
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        // IME の候補の位置。
        Some(Bounds::new(
            self.cursor,
            size(self.cell_width, px(self.face.line)),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range, bounds, window, cx)
            .into_iter()
            .collect()
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}

impl Focusable for TerminalView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view: Entity<Self> = cx.entity();
        let border = if self.focus.is_focused(window) {
            rgb(theme::accent_bg())
        } else {
            rgb(theme::canvas())
        };
        let menu = self.menu.map(|at| deferred(self.menu_items(at, cx)));
        div()
            .key_context("Terminal")
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::open_find))
            .on_key_down(cx.listener(Self::key_down))
            .on_scroll(cx.listener(Self::scroll))
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .border_1()
            .border_color(border)
            .bg(rgb(theme::terminal_bg()))
            .child(
                div()
                    .flex_none()
                    .px(px(10.))
                    .py(px(4.))
                    .border_b_1()
                    .border_color(rgb(theme::line()))
                    .text_size(px(11.))
                    .text_color(rgb(theme::muted()))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .map(|bar| match self.prompt() {
                        Some(text) => bar.child(text),
                        None => {
                            bar.child(header::render(&self.info, self.allow_enter, self.exited))
                        }
                    }),
            )
            .children(menu)
            .child(
                div()
                    .id("screen")
                    // Finder などから落としたファイルは、パスを入力する。
                    .on_drop(
                        cx.listener(|view, paths: &gpui::ExternalPaths, window, cx| {
                            let text =
                                paste::quote_paths(paths.paths().iter().map(|path| path.as_path()));
                            window.focus(&view.focus, cx);
                            view.paste_checked(text, window, cx);
                        }),
                    )
                    // Explorer からドラッグした項目も、同じように扱う。
                    .on_drop(cx.listener(
                        |view, paths: &crate::explorer::DraggedPaths, window, cx| {
                            let text =
                                paste::quote_paths(paths.0.iter().map(|path| path.as_path()));
                            window.focus(&view.focus, cx);
                            view.paste_checked(text, window, cx);
                        },
                    ))
                    .mx(px(9.))
                    .mb(px(7.))
                    .flex_1()
                    .when(self.hovered_link().is_some(), |screen| {
                        screen.cursor_pointer()
                    })
                    .on_hover(cx.listener(|view, inside: &bool, _, cx| {
                        if !inside && view.hover.take().is_some() {
                            cx.notify();
                        }
                    }))
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
                    .on_mouse_down(MouseButton::Right, cx.listener(Self::open_menu))
                    .on_mouse_move(cx.listener(Self::mouse_move))
                    .child(
                        canvas(
                            |_, _, _| {},
                            move |bounds, _, window, cx| {
                                let focus = view.read(cx).focus.clone();
                                window.handle_input(
                                    &focus,
                                    ElementInputHandler::new(bounds, view.clone()),
                                    cx,
                                );
                                view.update(cx, |view, cx| {
                                    view.fit(bounds, window);
                                    if let Err(error) = view.paint(window, cx) {
                                        eprintln!("paint: {error}");
                                    }
                                });
                            },
                        )
                        .size_full(),
                    ),
            )
    }
}
