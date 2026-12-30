//! TV2: フォルダーを1つ開き、端末を4つ分割して表示する試作。
//!
//! `cargo run --release -- <フォルダー>`

#[allow(dead_code)]
mod core;
mod find;
mod keys;
mod links;
mod select;
mod view;

use std::path::PathBuf;

use gpui::prelude::*;
use gpui::{
    actions, div, px, size, App, Bounds, Context, Entity, KeyBinding, TitlebarOptions, Window,
    WindowBounds, WindowOptions,
};
use gpui_platform::application;

use crate::core::pty_manager::PtyManager;
use crate::view::{Copy, Find, Paste, SelectAll, TerminalView};

actions!(spike, [Quit]);

struct Workspace {
    terminals: Vec<Entity<TerminalView>>,
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .size_full()
            .children(self.terminals.chunks(2).map(|pair| {
                div().flex().flex_1().min_h_0().children(
                    pair.iter()
                        .map(|terminal| div().flex_1().min_w_0().child(terminal.clone())),
                )
            }))
    }
}

fn main() {
    let folder = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .expect("a folder to open");
    // 速度の比較用: 端末の数（1〜4）とウィンドウの大きさ（幅x高さ）。
    let panes = std::env::var("SPIKE_PANES")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|count| (1..=4).contains(count))
        .unwrap_or(4);
    let (width, height) = std::env::var("SPIKE_SIZE")
        .ok()
        .and_then(|value| {
            let (width, height) = value.split_once('x')?;
            Some((width.parse::<f32>().ok()?, height.parse::<f32>().ok()?))
        })
        .unwrap_or((1200., 800.));
    let pty = PtyManager::default();
    let owner = pty.clone();

    application().run(move |cx: &mut App| {
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.bind_keys([
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-c", Copy, Some("Terminal")),
            KeyBinding::new("cmd-v", Paste, Some("Terminal")),
            KeyBinding::new("cmd-a", SelectAll, Some("Terminal")),
            KeyBinding::new("cmd-f", Find, Some("Terminal")),
        ]);
        let children = owner.clone();
        cx.on_app_quit(move |_| {
            children.kill_all();
            async {}
        })
        .detach();
        cx.on_window_closed(|cx, _| cx.quit()).detach();

        let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("GPUI terminal spike".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let (owner, folder) = (owner.clone(), folder.clone());
        let opening = cx.open_window(options, move |window, cx| {
            let terminals: Vec<_> = (1..=panes)
                .map(|number| {
                    cx.new(|cx| {
                        TerminalView::new(
                            format!("term-{number}"),
                            owner.clone(),
                            &folder,
                            window,
                            cx,
                        )
                        .expect("start a terminal")
                    })
                })
                .collect();
            let first = terminals[0].clone();
            let focus = gpui::Focusable::focus_handle(first.read(cx), cx);
            window.focus(&focus, cx);
            cx.new(|_| Workspace { terminals })
        });
        cx.spawn(async move |cx| {
            if let Err(error) = opening.await {
                eprintln!("open the window: {error:#}");
                std::process::exit(1);
            }
            cx.update(|cx| cx.activate(true));
        })
        .detach();
    });
}
