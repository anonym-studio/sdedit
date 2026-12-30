//! sdedit の GPUI 版（`v0.2.0`、開発中）。今はウィンドウを1つ開くだけ。
//!
//! `cargo run --manifest-path native/Cargo.toml -- <フォルダー>`

mod startup;

use gpui::prelude::*;
use gpui::{
    actions, div, px, rgb, size, App, Bounds, Context, KeyBinding, Menu, MenuItem, SharedString,
    TitlebarOptions, Window, WindowBounds, WindowOptions,
};
use gpui_platform::application;

actions!(sdedit, [Quit]);

struct Workspace {
    folder: SharedString,
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .size_full()
            .items_center()
            .justify_center()
            .bg(rgb(0x1f2329))
            .text_color(rgb(0xc9d1d9))
            .child(self.folder.clone())
    }
}

fn main() {
    let cwd = std::env::current_dir().unwrap_or_else(|_| "/".into());
    let folder = startup::folder(std::env::args_os().skip(1), &cwd);

    application().run(move |cx: &mut App| {
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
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
        let label: SharedString = folder
            .as_deref()
            .map_or_else(|| "No folder".to_owned(), |path| path.display().to_string())
            .into();
        let opening = cx.open_window(options, move |_, cx| {
            cx.new(|_| Workspace { folder: label })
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
