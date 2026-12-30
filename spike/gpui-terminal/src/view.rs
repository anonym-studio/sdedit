//! 端末1つ分の表示と入力。

use std::{ops::Range, path::Path};

use gpui::prelude::*;
use gpui::{
    actions, anchored, canvas, deferred, div, fill, font, point, px, rgb, size, App, Bounds,
    ClipboardItem, Context, ElementInputHandler, Entity, EntityInputHandler, FocusHandle,
    Focusable, Font, FontStyle, FontWeight, Hsla, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, Pixels, Point, ScrollEvent, SharedString, TextAlign, TextRun, UTF16Selection,
    UnderlineStyle, Window,
};
use libghostty_vt::{
    color::Rgb,
    effect::{
        DesktopNotification, OnBell, OnDesktopNotification, OnPtyWrite, OnSemanticPrompt,
        SemanticPrompt,
    },
    mode::Mode,
    render::{CellIterator, CursorViewport, RowIterator},
    screen::CellWide,
    style::Underline,
    terminal::ScrollViewport,
    RenderState, Terminal,
};

use crate::core::pty_manager::{PtyEvent, PtyLaunch, PtyManager};
use crate::{find, keys, links, select};

const FONT: &str = "Menlo";
// 速度の比較のため、今の版の端末の初期値（14px、スクロールバック1000行）に合わせる。
const FONT_SIZE: f32 = 14.;
const LINE_HEIGHT: f32 = 17.;
const SELECTION: u32 = 0x2f5a8f;

actions!(terminal, [Copy, Paste, SelectAll, Find]);

pub struct TerminalView {
    id: String,
    pty: PtyManager,
    terminal: Terminal<'static>,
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
    /// ドラッグ中の始点。
    anchor: Option<select::Anchor>,
    /// 右クリックのメニューの位置。
    menu: Option<Point<Pixels>>,
    /// 検索中の状態。開いている間は、入力した文字が検索語になる。
    find: Option<find::Find>,
    /// マウスが指しているセル。リンクの上なら下線を引く。
    hover: Option<select::Cell>,
}

/// 端末のプログラムからの通知。libghostty が `vt_write` の中で呼ぶ。
#[derive(Default)]
struct Effects {
    /// 端末が問い合わせに返すバイト列。`vt_write` の後に PTY へ書く。
    replies: Vec<u8>,
    /// 最後に届いた通知。OSC 9／777／133 とベル。
    notice: String,
}

impl OnPtyWrite for Effects {
    fn on_pty_write<'t>(&mut self, _: &'t Terminal<'_>, data: &'t [u8]) {
        self.replies.extend_from_slice(data);
    }
}

impl OnBell for Effects {
    fn on_bell(&mut self, _: &Terminal<'_>) {
        self.notice = "bell".into();
    }
}

impl OnDesktopNotification for Effects {
    fn on_desktop_notification<'t>(
        &mut self,
        _: &'t Terminal<'_>,
        notification: DesktopNotification<'t>,
    ) {
        self.notice = format!(
            "notification: {} {}",
            String::from_utf8_lossy(notification.title()),
            String::from_utf8_lossy(notification.body())
        );
    }
}

impl OnSemanticPrompt for Effects {
    fn on_semantic_prompt<'t>(&mut self, _: &'t Terminal<'_>, prompt: SemanticPrompt<'t>) {
        if let Ok(kind) = prompt.kind() {
            self.notice = format!("prompt: {kind:?} {:?}", prompt.exit_code());
        }
    }
}

impl TerminalView {
    pub fn new(
        id: String,
        pty: PtyManager,
        folder: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Self, String> {
        let grid = (80, 24);
        let mut terminal = Terminal::new(grid.0, grid.1).map_err(|e| e.to_string())?;
        terminal
            .set_scrollback_max_lines(Some(1000))
            .map_err(|e| e.to_string())?;
        terminal
            .register_effects(Effects::default())
            .and_then(|effects| effects.with_on_pty_write())
            .and_then(|effects| effects.with_on_bell())
            .and_then(|effects| effects.with_on_desktop_notification())
            .and_then(|effects| effects.with_on_semantic_prompt())
            .map_err(|e| e.to_string())?;

        let (sender, receiver) = async_channel::bounded::<PtyEvent>(4);
        pty.create(
            id.clone(),
            folder,
            grid.0,
            grid.1,
            None,
            PtyLaunch::DefaultShell,
            move |event| sender.send_blocking(event).is_ok(),
        )
        .map_err(|e| format!("{e:?}"))?;

        // 試験用: `SPIKE_SEND_<番号>` の内容を、起動の後にコマンドとして送る。
        let number = id.rsplit('-').next().unwrap_or_default();
        if let Ok(line) = std::env::var(format!("SPIKE_SEND_{number}")) {
            let (pty, id) = (pty.clone(), id.clone());
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(2));
                let _ = pty.write(&id, &format!("{line}\r"));
            });
        }

        cx.spawn_in(window, async move |view, cx| {
            while let Ok(event) = receiver.recv().await {
                if view.update(cx, |view, cx| view.receive(event, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();

        Ok(Self {
            id,
            pty,
            terminal,
            render_state: RenderState::new().map_err(|e| e.to_string())?,
            rows: RowIterator::new().map_err(|e| e.to_string())?,
            cells: CellIterator::new().map_err(|e| e.to_string())?,
            focus: cx.focus_handle(),
            grid,
            cell_width: px(8.),
            bounds: Bounds::default(),
            cursor: Point::default(),
            marked: String::new(),
            exited: false,
            anchor: None,
            menu: None,
            find: None,
            hover: None,
        })
    }

    fn receive(&mut self, event: PtyEvent, cx: &mut Context<Self>) {
        match event {
            PtyEvent::Output { data } => {
                self.terminal.vt_write(&data);
                let replies = self
                    .terminal
                    .effect_handler_mut::<Effects>()
                    .map(|effects| std::mem::take(&mut effects.replies))
                    .unwrap_or_default();
                if !replies.is_empty() {
                    self.send(&replies);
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
        select::clear(&self.terminal);
        let _ = self.terminal.scroll_viewport(ScrollViewport::Bottom);
        self.send(text.as_bytes());
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        // 変換中のキーは IME が処理する。
        if !self.marked.is_empty() {
            return;
        }
        if self.find.is_some() {
            self.find_key(stroke, cx);
            return;
        }
        if let Some(bytes) = keys::encode(&self.terminal, stroke) {
            select::clear(&self.terminal);
            let _ = self.terminal.scroll_viewport(ScrollViewport::Bottom);
            self.send(&bytes);
            cx.stop_propagation();
            cx.notify();
        }
    }

    fn open_find(&mut self, _: &Find, _: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        if self.find.is_none() {
            self.find = find::Find::new(&self.terminal).ok();
        }
        cx.notify();
    }

    /// 検索中のキー。Return で古い方、⇧Return で新しい方、Esc で閉じる。
    fn find_key(&mut self, stroke: &gpui::Keystroke, cx: &mut Context<Self>) {
        match stroke.key.as_str() {
            "escape" => {
                self.find = None;
                select::clear(&self.terminal);
            }
            "enter" => {
                if let Some(find) = &mut self.find {
                    let _ = find.step(&self.terminal, stroke.modifiers.shift);
                }
            }
            "backspace" => {
                if let Some(mut query) = self.find.as_ref().map(|find| find.query.clone()) {
                    query.pop();
                    self.search_for(query);
                }
            }
            // 文字は IME の経路（`replace_text_in_range`）で受け取る。
            _ if keys::encode(&self.terminal, stroke).is_none() => return,
            _ => {}
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn search_for(&mut self, query: String) {
        if let Some(find) = &mut self.find {
            if let Err(error) = find.set(&mut self.terminal, query) {
                eprintln!("search: {error}");
            }
        }
    }

    fn input(&mut self, text: &str) {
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
        if let Ok(Some(text)) = select::text(&self.terminal) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
        cx.notify();
    }

    fn paste(&mut self, _: &Paste, _: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            if self.find.is_some() {
                self.input(text.lines().next().unwrap_or_default());
                cx.notify();
                return;
            }
            // 貼り付けに含まれる終端の列は取り除く。
            let text = text.replace("\x1b[201~", "");
            if self.terminal.mode(Mode::BRACKETED_PASTE).unwrap_or(false) {
                self.type_text(&format!("\x1b[200~{text}\x1b[201~"));
            } else {
                self.type_text(&text.replace('\n', "\r"));
            }
        }
        cx.notify();
    }

    fn select_all(&mut self, _: &SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        let _ = select::all(&self.terminal);
        cx.notify();
    }

    /// 画面の位置を、表示中の (列, 行) にする。
    fn cell_at(&self, position: Point<Pixels>) -> select::Cell {
        let x = ((position.x - self.bounds.origin.x) / self.cell_width).max(0.);
        let y = ((position.y - self.bounds.origin.y) / px(LINE_HEIGHT)).max(0.);
        (
            (x as u16).min(self.grid.0 - 1),
            (y as u32).min(u32::from(self.grid.1) - 1),
        )
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.menu = None;
        select::clear(&self.terminal);
        let cell = self.cell_at(event.position);
        // ⌘クリックはリンクを開く。
        if event.modifiers.platform {
            self.anchor = None;
            if let Some(link) = links::at(&self.terminal, cell, self.grid.0) {
                cx.open_url(&link.url);
            }
            return;
        }
        if event.click_count > 1 {
            self.anchor = None;
            let _ = select::expand(&self.terminal, cell, event.click_count);
        } else {
            self.anchor = select::anchor(&self.terminal, cell).ok();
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
            let _ = select::drag(&self.terminal, anchor, head);
            cx.notify();
        }
    }

    fn open_menu(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.menu = Some(event.position);
        cx.notify();
    }

    fn menu_items(&self, at: Point<Pixels>, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = matches!(self.terminal.selection(), Ok(Some(_)));
        let item = |label: &'static str, enabled: bool| {
            div()
                .id(label)
                .px_3()
                .py_1()
                .text_color(rgb(if enabled { 0xeeeeee } else { 0x666666 }))
                .hover(|style| style.bg(rgb(SELECTION)))
                .child(label)
        };
        anchored().position(at).snap_to_window().child(
            div()
                .occlude()
                .w(px(200.))
                .py_1()
                .text_size(px(12.))
                .bg(rgb(0x252526))
                .border_1()
                .border_color(rgb(0x454545))
                .rounded_md()
                .on_mouse_down_out(cx.listener(|view, _, _, cx| {
                    view.menu = None;
                    cx.notify();
                }))
                .child(
                    item("コピー  ⌘C", selected)
                        .on_click(cx.listener(|view, _, window, cx| view.copy(&Copy, window, cx))),
                )
                .child(
                    item("貼り付け  ⌘V", true).on_click(
                        cx.listener(|view, _, window, cx| view.paste(&Paste, window, cx)),
                    ),
                )
                .child(item("すべて選択  ⌘A", true).on_click(
                    cx.listener(|view, _, window, cx| view.select_all(&SelectAll, window, cx)),
                )),
        )
    }

    fn scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let lines = event.delta.pixel_delta(px(LINE_HEIGHT)).y / px(LINE_HEIGHT);
        let lines = if lines.abs() < 1. {
            lines.signum() as isize * isize::from(lines != 0.)
        } else {
            lines.round() as isize
        };
        if lines != 0 {
            let _ = self.terminal.scroll_viewport(ScrollViewport::Delta(-lines));
            cx.notify();
        }
    }

    /// マウスが指しているリンク。出力やスクロールで変わるため、毎回調べる。
    fn hovered_link(&self) -> Option<(u32, links::Link)> {
        let cell = self.hover?;
        links::at(&self.terminal, cell, self.grid.0).map(|link| (cell.1, link))
    }

    fn header(&self) -> String {
        let mut parts = vec![self.id.clone()];
        for value in [self.terminal.title(), self.terminal.pwd()] {
            if let Ok(value) = value {
                if !value.is_empty() {
                    parts.push(String::from_utf8_lossy(value).into_owned());
                }
            }
        }
        if let Ok(effects) = self.terminal.effect_handler::<Effects>() {
            if !effects.notice.is_empty() {
                parts.push(effects.notice.clone());
            }
        }
        if let Some(find) = &self.find {
            parts = vec![format!("検索: {}▏ {}", find.query, find.status)];
        }
        // 表示の文字と行き先が違うリンクもあるため、開く前に行き先を出す。
        if let Some((_, link)) = self.hovered_link() {
            parts = vec![format!("⌘クリックで開く: {}", link.url)];
        }
        if self.exited {
            parts.push("(exited)".into());
        }
        parts.join("  ")
    }

    fn fit(&mut self, bounds: Bounds<Pixels>, window: &mut Window) {
        let line = shape(window, "M", base_font(), gpui::white(), None, None);
        self.cell_width = line.width;
        let cols = ((bounds.size.width / self.cell_width) as u16).max(2);
        let rows = ((bounds.size.height / px(LINE_HEIGHT)) as u16).max(2);
        self.bounds = bounds;
        if (cols, rows) != self.grid {
            self.grid = (cols, rows);
            let _ = self.terminal.resize(
                cols,
                rows,
                f32::from(self.cell_width) as u32,
                LINE_HEIGHT as u32,
            );
            let _ = self.pty.resize(&self.id, cols, rows);
        }
    }

    fn paint(&mut self, window: &mut Window, cx: &mut App) -> libghostty_vt::error::Result<()> {
        let origin = self.bounds.origin;
        let cell_width = self.cell_width;
        let link = self.hovered_link();
        let snapshot = self.render_state.update(&self.terminal)?;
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
                    Some(rgb(SELECTION).into())
                } else {
                    bg.map(color)
                };
                if let Some(bg) = bg {
                    window.paint_quad(fill(
                        Bounds::new(
                            point(origin.x + cell_width * f32::from(x), y),
                            size(cell_width * width, px(LINE_HEIGHT)),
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
                    run.paint(origin.x, y, cell_width, window, cx);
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
                    run.paint_free(origin.x, y, cell_width, window, cx);
                }
            }
            run.paint(origin.x, y, cell_width, window, cx);
            y += px(LINE_HEIGHT);
        }

        if let Some((row, link)) = link {
            let (first, last) = link.cols;
            let at = point(
                origin.x + cell_width * f32::from(first),
                origin.y + px(LINE_HEIGHT) * (row as f32 + 1.) - px(2.),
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
                origin.y + px(LINE_HEIGHT) * f32::from(y),
            );
            self.cursor = at;
            if snapshot.cursor_visible()? && self.marked.is_empty() {
                let focused = self.focus.is_focused(window);
                let width = if focused { cell_width } else { px(2.) };
                let mut cursor = color(colors.cursor.unwrap_or(colors.foreground));
                cursor.a = 0.5;
                window.paint_quad(fill(Bounds::new(at, size(width, px(LINE_HEIGHT))), cursor));
            }
        }
        if !self.marked.is_empty() {
            // 変換中の文字列は、カーソルの位置に下線付きで重ねる。
            let line = shape(
                window,
                &self.marked,
                base_font(),
                color(colors.foreground),
                Some(UnderlineStyle {
                    thickness: px(1.),
                    color: None,
                    wavy: false,
                }),
                None,
            );
            window.paint_quad(fill(
                Bounds::new(self.cursor, size(line.width, px(LINE_HEIGHT))),
                color(colors.background),
            ));
            let _ = line.paint(
                self.cursor,
                px(LINE_HEIGHT),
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
    fn paint(&mut self, x: Pixels, y: Pixels, cell: Pixels, window: &mut Window, cx: &mut App) {
        self.draw(x, y, cell, Some(cell), window, cx);
    }

    /// 全角などを、フォントの幅のまま描く。
    fn paint_free(
        &mut self,
        x: Pixels,
        y: Pixels,
        cell: Pixels,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.draw(x, y, cell, None, window, cx);
    }

    fn draw(
        &mut self,
        x: Pixels,
        y: Pixels,
        cell: Pixels,
        force_width: Option<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if self.text.is_empty() {
            return;
        }
        let mut face = base_font();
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
        let line = shape(window, &self.text, face, fg, underline, force_width);
        let _ = line.paint(
            point(x + cell * f32::from(self.start), y),
            px(LINE_HEIGHT),
            TextAlign::Left,
            None,
            window,
            cx,
        );
        self.text.clear();
    }
}

fn base_font() -> Font {
    font(FONT)
}

fn color(value: Rgb) -> Hsla {
    rgb(u32::from(value.r) << 16 | u32::from(value.g) << 8 | u32::from(value.b)).into()
}

fn shape(
    window: &mut Window,
    text: &str,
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
        .shape_line(text, px(FONT_SIZE), &[run], force_width)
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
            size(self.cell_width, px(LINE_HEIGHT)),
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
            rgb(0x4c8dff)
        } else {
            rgb(0x333333)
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
            .bg(rgb(0x000000))
            .child(
                div()
                    .px_1()
                    .text_size(px(11.))
                    .text_color(rgb(0x999999))
                    .whitespace_nowrap()
                    .child(self.header()),
            )
            .children(menu)
            .child(
                div()
                    .id("screen")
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
