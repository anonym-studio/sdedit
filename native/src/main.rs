//! sdedit の GPUI 版（`v0.2.0`、開発中）。今は指定したフォルダーで端末を1つ開くだけ。
//!
//! `cargo run --manifest-path native/Cargo.toml -- <フォルダー>`

mod startup;
mod terminal;

use gpui::prelude::*;
use gpui::{
    actions, div, px, rgb, size, App, Bounds, Context, Entity, Focusable, KeyBinding, Menu,
    MenuItem, SharedString, TitlebarOptions, Window, WindowBounds, WindowOptions,
};
use gpui_platform::application;
use sdedit_core::pty_manager::PtyManager;

use crate::terminal::{Copy, Find, Paste, SelectAll, TerminalView};

actions!(sdedit, [Quit]);

struct Workspace {
    /// フォルダーの指定がない場合は、その旨を表示する。
    terminal: Option<Entity<TerminalView>>,
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let base = div()
            .flex()
            .size_full()
            .bg(rgb(0x1f2329))
            .text_color(rgb(0xc9d1d9));
        match &self.terminal {
            Some(terminal) => base.child(terminal.clone()),
            None => base
                .items_center()
                .justify_center()
                .child(SharedString::from("No folder")),
        }
    }
}

fn main() {
    let cwd = std::env::current_dir().unwrap_or_else(|_| "/".into());
    let folder = startup::folder(std::env::args_os().skip(1), &cwd);

    let pty = PtyManager::default();

    application().run(move |cx: &mut App| {
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.bind_keys([
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-c", Copy, Some("Terminal")),
            KeyBinding::new("cmd-v", Paste, Some("Terminal")),
            KeyBinding::new("cmd-a", SelectAll, Some("Terminal")),
            KeyBinding::new("cmd-f", Find, Some("Terminal")),
        ]);
        let children = pty.clone();
        cx.on_app_quit(move |_| {
            children.kill_all();
            async {}
        })
        .detach();
        cx.set_menus(vec![Menu {
            name: "sdedit".into(),
            items: vec![MenuItem::action("Quit sdedit", Quit)],
            disabled: false,
        }]);
        cx.on_window_closed(|cx, _| cx.quit()).detach();

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(1200.), px(800.)),
                cx,
            ))),
            titlebar: Some(TitlebarOptions {
                title: Some(startup::window_title(folder.as_deref()).into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let (pty, folder) = (pty.clone(), folder.clone());
        let opening = cx.open_window(options, move |window, cx| {
            let terminal = folder.map(|folder| {
                cx.new(|cx| {
                    TerminalView::new("term-1".into(), pty, &folder, window, cx)
                        .expect("start a terminal")
                })
            });
            if let Some(terminal) = &terminal {
                let focus = terminal.read(cx).focus_handle(cx);
                window.focus(&focus, cx);
            }
            cx.new(|_| Workspace { terminal })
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
