//! TV2: GPUI Kit のドックに、端末4つとエディタを並べる試作。分割とタブを確かめる。
//!
//! `cargo run --release -- <フォルダー>`
//!
//! 端末の部分は `../gpui-terminal` のコードをそのまま読み込む。

#[allow(dead_code)]
#[path = "../../gpui-terminal/src/core/mod.rs"]
mod core;
#[path = "../../gpui-terminal/src/find.rs"]
mod find;
#[path = "../../gpui-terminal/src/keys.rs"]
mod keys;
#[path = "../../gpui-terminal/src/links.rs"]
mod links;
#[path = "../../gpui-terminal/src/select.rs"]
mod select;
#[path = "../../gpui-terminal/src/view.rs"]
mod view;

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::component::dock::{DockLayout, DockSkin, Panel, PanelHandle, PanelStyle, ToggleZoom};
use gpui_kit::component::input::{Editor, EditorState};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    actions, div, px, relative, size, App, AppContext as _, Bounds, Context, Entity, EventEmitter,
    FocusHandle, Focusable, IntoElement, KeyBinding, ParentElement as _, Render, SharedString,
    Styled as _, TitlebarOptions, Window, WindowBounds, WindowOptions,
};

use crate::core::pty_manager::PtyManager;
use crate::view::{Copy, Find, Paste, SelectAll, TerminalView};

actions!(spike, [Quit]);

/// ドックに置く1枚分。中身は端末かエディタ。
struct Tab {
    title: SharedString,
    content: Content,
}

enum Content {
    Terminal(Entity<TerminalView>),
    Editor(Entity<EditorState>),
}

impl Focusable for Tab {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.content {
            Content::Terminal(terminal) => terminal.read(cx).focus_handle(cx),
            Content::Editor(editor) => editor.read(cx).focus_handle(cx),
        }
    }
}

impl EventEmitter<gpui_kit::component::dock::PanelEvent> for Tab {}

impl Render for Tab {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let content = match &self.content {
            Content::Terminal(terminal) => div().size_full().child(terminal.clone()),
            Content::Editor(editor) => div()
                .size_full()
                .child(Editor::new(editor).h(relative(1.)).bordered(false)),
        };
        content
    }
}

impl gpui_kit::component::dock::BasePanel for Tab {
    fn panel_name(&self) -> &'static str {
        "SpikeTab"
    }
}

impl Panel for Tab {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.title.clone()
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

struct Workspace {
    area: Entity<gpui_kit::component::dock::DockArea>,
    _skin: std::rc::Rc<DockSkin>,
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(self.area.clone())
    }
}

const SAMPLE: &str = "// 試作のエディタ。保存はしない。\nfn main() {\n    println!(\"こんにちは\");\n}\n";

fn main() {
    let folder = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .expect("a folder to open");
    let pty = PtyManager::default();
    let owner = pty.clone();

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx: &mut App| {
            gpui_kit::init(cx);
            cx.on_action(|_: &Quit, cx| cx.quit());
            cx.bind_keys([
                KeyBinding::new("cmd-q", Quit, None),
                KeyBinding::new("cmd-shift-enter", ToggleZoom, None),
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

            let bounds = Bounds::centered(None, size(px(1300.), px(850.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("GPUI dock spike".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let (owner, folder) = (owner.clone(), folder.clone());
            gpui_kit::open_window(options, cx, move |window, cx| {
                let mut tabs: Vec<Arc<dyn gpui_kit::component::dock::BasePanelView>> = Vec::new();
                for number in 1..=4 {
                    let id = format!("term-{number}");
                    let terminal = cx.new(|cx| {
                        TerminalView::new(id.clone(), owner.clone(), &folder, window, cx)
                            .expect("start a terminal")
                    });
                    let tab = cx.new(|_| Tab {
                        title: id.into(),
                        content: Content::Terminal(terminal),
                    });
                    tabs.push(Arc::new(PanelHandle::new(tab)));
                }
                let editor = cx.new(|cx| {
                    EditorState::new(window, cx)
                        .language("rust")
                        .line_number(true)
                        .default_value(SAMPLE)
                });
                let tab = cx.new(|_| Tab {
                    title: "sample.rs".into(),
                    content: Content::Editor(editor),
                });
                let editor: Arc<dyn gpui_kit::component::dock::BasePanelView> =
                    Arc::new(PanelHandle::new(tab));

                let (area, skin) = DockSkin::dock_area("spike", None, window, cx);
                skin.set_panel_style(PanelStyle::TabBar, cx);
                let group = |panel: &Arc<dyn gpui_kit::component::dock::BasePanelView>,
                             cx: &App| {
                    DockLayout::tabs().panel_view(panel.clone(), cx)
                };
                // 左にエディタ、右に端末を2×2。
                let terminals = DockLayout::v_split()
                    .child(
                        DockLayout::h_split()
                            .child(group(&tabs[0], cx), None)
                            .child(group(&tabs[1], cx), None),
                        None,
                    )
                    .child(
                        DockLayout::h_split()
                            .child(group(&tabs[2], cx), None)
                            .child(group(&tabs[3], cx), None),
                        None,
                    );
                let layout = DockLayout::h_split()
                    .child(group(&editor, cx), Some(px(450.)))
                    .child(terminals, None);
                area.update(cx, |area, cx| area.set_center(layout, window, cx));
                cx.new(|_| Workspace { area, _skin: skin })
            })
            .detach();
            cx.activate(true);
        });
}
