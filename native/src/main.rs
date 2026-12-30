//! sdedit の GPUI 版（`v0.2.0`、開発中）。今は指定したフォルダーの端末を、分割とタブで並べる。
//!
//! `cargo run --manifest-path native/Cargo.toml -- <フォルダー>`

mod agents_view;
mod assets;
mod backup;
mod color;
mod control;
mod diff;
mod diff_view;
mod document;
mod editor;
mod explorer;
mod git_panel;
mod git_view;
mod history;
mod i18n;
mod layout;
mod quick_open;
mod search_view;
mod settings;
mod settings_view;
mod startup;
mod status;
mod terminal;
mod terminal_list;
mod theme;
mod usage;
mod workspace;

use crate::i18n::tr;
use gpui::{
    px, App, AppContext as _, Bounds, KeyBinding, Menu, MenuItem, TitlebarOptions, WindowBounds,
    WindowOptions,
};
use gpui_kit::component::dock::ToggleZoom;
use sdedit_core::pty_manager::PtyManager;

use crate::terminal::{Copy, Find, Paste, SelectAll};
use crate::workspace::{
    CloseTab, MoveDown, MoveLeft, MoveRight, MoveUp, NavigateBack, NavigateForward, NewTerminal,
    NextNotification, NextPane, NextTab, OpenSettings, PreviousPane, PreviousTab, QuickOpenFile,
    Quit, RenameTerminal, ReopenClosed, Save, SearchFolder, ShowAgents, ShowExplorer, ShowGit,
    ShowTerminals, SplitDown, SplitLeft, SplitRight, SplitUp, ToggleEnter, TogglePin,
    ToggleSidebar, Workspace,
};

fn main() {
    let cwd = std::env::current_dir().unwrap_or_else(|_| "/".into());
    let folder = startup::folder(std::env::args_os().skip(1), &cwd);

    let pty = PtyManager::default();

    let app = gpui_kit::application().with_assets(assets::AppAssets);
    app.run(move |cx: &mut App| {
        gpui_kit::init(cx);
        settings::init(startup::data_dir(), cx);
        theme::apply(&settings::get(cx), None, cx);
        // ウィンドウがない場合の終了。ウィンドウがあれば、未保存の確認を先にする。
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.bind_keys([
            KeyBinding::new("cmd-q", Quit, None),
            KeyBinding::new("cmd-,", OpenSettings, None),
            KeyBinding::new("cmd-s", Save, None),
            KeyBinding::new("cmd-w", CloseTab, None),
            KeyBinding::new("cmd-b", ToggleSidebar, None),
            KeyBinding::new("cmd-p", QuickOpenFile, None),
            KeyBinding::new("cmd-shift-f", SearchFolder, None),
            KeyBinding::new("cmd-shift-e", ShowExplorer, None),
            KeyBinding::new("cmd-shift-g", ShowGit, None),
            KeyBinding::new("cmd-c", Copy, Some("Terminal")),
            KeyBinding::new("cmd-v", Paste, Some("Terminal")),
            KeyBinding::new("cmd-a", SelectAll, Some("Terminal")),
            KeyBinding::new("cmd-f", Find, Some("Terminal")),
            // 今の版の既定の割り当て。設定での変更は未実装。
            KeyBinding::new("cmd-shift-m", ToggleZoom, None),
            KeyBinding::new("cmd-shift-j", NextNotification, None),
            KeyBinding::new("ctrl--", NavigateBack, None),
            KeyBinding::new("ctrl-shift--", NavigateForward, None),
            KeyBinding::new("cmd-shift-t", ReopenClosed, None),
            KeyBinding::new("alt-shift-left", MoveLeft, None),
            KeyBinding::new("alt-shift-right", MoveRight, None),
            KeyBinding::new("alt-shift-up", MoveUp, None),
            KeyBinding::new("alt-shift-down", MoveDown, None),
            KeyBinding::new("alt-pageup", PreviousPane, None),
            KeyBinding::new("alt-pagedown", NextPane, None),
            KeyBinding::new("ctrl-shift-tab", PreviousTab, None),
            KeyBinding::new("ctrl-tab", NextTab, None),
        ]);
        let children = pty.clone();
        cx.on_app_quit(move |_| {
            children.kill_all();
            async {}
        })
        .detach();
        set_menus(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                startup::window_size(std::env::var("SDEDIT_WINDOW_SIZE").ok().as_deref()),
                cx,
            ))),
            // 今の版と同じく、タイトルバーの中身はアプリが描く。
            titlebar: Some(TitlebarOptions {
                title: Some(startup::window_title(folder.as_deref()).into()),
                appears_transparent: true,
                traffic_light_position: Some(gpui::point(px(14.), px(12.))),
            }),
            app_owns_titlebar_drag: true,
            ..Default::default()
        };
        let (pty, folder) = (pty.clone(), folder.clone());
        let store = startup::data_dir().map(|dir| layout::Store::new(&dir));
        gpui_kit::open_window(options, cx, move |window, cx| {
            cx.new(|cx| Workspace::new(folder, pty, store, window, cx))
        })
        .detach();
        cx.activate(true);
    });
}

/// 表示言語を変えた時にも呼ぶ。
pub fn set_menus(cx: &mut App) {
    let menu = |name: &'static str, items| Menu {
        name: name.into(),
        items,
        disabled: false,
    };
    cx.set_menus(vec![
        menu(
            "sdedit",
            vec![
                MenuItem::action(tr("Settings…", "設定…"), OpenSettings),
                MenuItem::separator(),
                MenuItem::action(tr("Quit sdedit", "sdedit を終了"), Quit),
            ],
        ),
        menu(
            tr("File", "ファイル"),
            vec![
                MenuItem::action(tr("Quick Open…", "ファイル名で開く…"), QuickOpenFile),
                MenuItem::action(tr("Save", "保存"), Save),
                MenuItem::action(
                    tr("Reopen Closed Tab", "閉じたタブを開き直す"),
                    ReopenClosed,
                ),
                MenuItem::action(
                    tr("Pin or Unpin Tab", "タブのピン留めを切り替え"),
                    TogglePin,
                ),
            ],
        ),
        menu(
            tr("Terminal", "ターミナル"),
            vec![
                MenuItem::action(tr("New Terminal", "新しい端末"), NewTerminal),
                MenuItem::action(tr("Split Left", "左に分割"), SplitLeft),
                MenuItem::action(tr("Split Right", "右に分割"), SplitRight),
                MenuItem::action(tr("Split Up", "上に分割"), SplitUp),
                MenuItem::action(tr("Split Down", "下に分割"), SplitDown),
                MenuItem::separator(),
                MenuItem::action(tr("Rename…", "名前を変更…"), RenameTerminal),
                MenuItem::action(
                    tr("Go to Next Notification", "次の通知へ移動"),
                    NextNotification,
                ),
                MenuItem::action(tr("Terminal Status", "端末の状態"), ShowTerminals),
                MenuItem::action(tr("Agent Integration", "エージェント連携"), ShowAgents),
                MenuItem::separator(),
                MenuItem::action(
                    tr("Toggle Enter Sending", "Enter 送信の許可を切り替え"),
                    ToggleEnter,
                ),
                MenuItem::action(tr("Close Tab", "タブを閉じる"), CloseTab),
            ],
        ),
        menu(
            tr("View", "表示"),
            vec![
                MenuItem::action("Explorer", ShowExplorer),
                MenuItem::action(tr("Search in Folder", "フォルダー内を検索"), SearchFolder),
                MenuItem::action(tr("Git Changes", "Git の変更"), ShowGit),
                MenuItem::action(
                    tr("Toggle Sidebar", "サイドバーの表示を切り替え"),
                    ToggleSidebar,
                ),
                MenuItem::action(
                    tr("Maximize or Restore Pane", "ペインを最大化・復元"),
                    ToggleZoom,
                ),
            ],
        ),
    ]);
}
