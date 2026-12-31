//! sdedit の GPUI 版（`v0.2.0`、開発中）。対象は macOS だけ。
//!
//! `cargo run --manifest-path native/Cargo.toml -- <フォルダー>`

mod about;
mod agent;
mod agent_view;
mod agents_view;
mod app;
mod assets;
mod backup;
mod blame;
mod brackets;
mod changes;
mod color;
mod commands;
mod compare_view;
mod control;
mod diff;
mod diff_view;
mod document;
mod editor;
mod editor_themes;
mod editorconfig;
mod explorer;
mod git_panel;
mod git_view;
mod history;
mod history_view;
mod i18n;
mod indent;
mod language;
mod language_view;
mod layout;
mod migrate;
mod notify;
mod outline;
mod palette;
mod preview_view;
mod prompt;
mod quick_open;
mod search_view;
mod settings;
mod settings_view;
mod shortcuts_view;
mod startup;
mod status;
mod tab_close;
mod terminal;
mod terminal_list;
mod theme;
mod usage;
mod words;
mod workspace;

use crate::i18n::tr;
use gpui::{App, Menu, MenuItem};
use gpui_kit::component::dock::ToggleZoom;
use sdedit_core::{
    instance_lock::{try_forward_at, InstanceServer},
    open_request::parse_args,
};

use crate::workspace::*;

fn main() {
    let cwd = std::env::current_dir().unwrap_or_else(|_| "/".into());
    let request = parse_args(std::env::args_os().skip(1), &cwd);
    // 起動中のアプリがあれば指定を渡して終了する。今の版とは別の待ち受けを使う。
    let socket = startup::data_dir().map(|dir| dir.join("instance/open.sock"));
    if socket
        .as_deref()
        .is_some_and(|socket| try_forward_at(socket, &request))
    {
        return;
    }
    let (sender, requests) = async_channel::unbounded();
    let _server = socket.and_then(|socket| {
        InstanceServer::start_at(socket, move |request| {
            let _ = sender.send_blocking(request);
        })
        .map_err(|error| eprintln!("accept later launches: {error}"))
        .ok()
    });

    // 落ちた原因を、後から調べられるようにする。
    if let Some(dir) = startup::data_dir() {
        let default = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let _ = sdedit_core::error_log::append_error(&dir, "panic", &info.to_string());
            default(info);
        }));
    }

    let app = gpui_kit::application().with_assets(assets::AppAssets);
    app.run(move |cx: &mut App| {
        gpui_kit::init(cx);
        prompt::init(cx);
        document::register_languages();
        settings::init(startup::data_dir(), cx);
        theme::apply(&settings::get(cx), None, cx);
        // ウィンドウがない場合の終了。ウィンドウがあれば、未保存の確認を先にする。
        cx.on_action(|_: &Quit, cx| cx.quit());
        commands::init(
            startup::data_dir(),
            settings::get(cx).terminal_pane_shortcuts,
            cx,
        );
        app::init(startup::data_dir(), cx);
        cx.on_app_quit(|cx| {
            app::end_all(cx);
            async {}
        })
        .detach();
        set_menus(cx);
        cx.on_window_closed(|cx, _| app::window_closed(cx)).detach();
        cx.spawn(async move |cx| {
            while let Ok(request) = requests.recv().await {
                cx.update(|cx| app::open_request(request, cx));
            }
        })
        .detach();
        // 指定のない起動は、前回のウィンドウを開き直す。
        let saved = match request.is_empty() && settings::get(cx).restore_windows {
            true => app::saved_windows(cx),
            false => Vec::new(),
        };
        if saved.is_empty() {
            if request.is_empty() {
                app::open_window(None, Vec::new(), None, cx);
            } else {
                app::open_request(request.clone(), cx);
            }
        }
        for window in &saved {
            app::open_window(window.folder.clone(), Vec::new(), Some(window), cx);
        }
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
                MenuItem::action(tr("About sdedit", "sdedit について"), ShowAbout),
                MenuItem::separator(),
                MenuItem::action(tr("Settings…", "設定…"), OpenSettings),
                MenuItem::action(tr("Keyboard Shortcuts", "キー割り当て"), ShowShortcuts),
                MenuItem::action(
                    tr("Import from sdedit 0.1…", "今の版から引き継ぐ…"),
                    ImportData,
                ),
                MenuItem::action(
                    tr("Install the sdedit Command…", "sdedit コマンドを導入…"),
                    InstallCommand,
                ),
                MenuItem::separator(),
                MenuItem::action(tr("Quit sdedit", "sdedit を終了"), Quit),
            ],
        ),
        menu(
            tr("File", "ファイル"),
            vec![
                MenuItem::action(tr("New Window", "新しいウィンドウ"), NewWindow),
                MenuItem::action(tr("Open Folder…", "フォルダーを開く…"), OpenFolder),
                MenuItem::action(tr("Close Window", "ウィンドウを閉じる"), CloseWindow),
                MenuItem::action(tr("Quick Open…", "ファイル名で開く…"), QuickOpenFile),
                MenuItem::action(tr("Save", "保存"), Save),
                MenuItem::action(tr("Save As…", "名前を付けて保存…"), SaveAs),
                MenuItem::action(tr("Save All", "すべて保存"), SaveAll),
                MenuItem::action(tr("New File", "新しいファイル"), NewFile),
                MenuItem::action(tr("Go to Line…", "行へ移動…"), GoToLine),
                MenuItem::action(tr("Duplicate Line", "行を複製"), DuplicateLine),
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
            tr("Tab Groups", "タブグループ"),
            vec![
                MenuItem::action(tr("New Tab Group", "新しいタブグループ"), NewGroup),
                MenuItem::action(
                    tr("Rename Tab Group…", "タブグループ名を変更…"),
                    RenameGroup,
                ),
                MenuItem::action(tr("Previous Tab Group", "前のタブグループ"), PreviousGroup),
                MenuItem::action(tr("Next Tab Group", "次のタブグループ"), NextGroup),
                MenuItem::action(
                    tr("Move Tab to Next Group", "タブを次のグループへ移動"),
                    MoveToNextGroup,
                ),
                MenuItem::action(tr("Close Tab Group", "タブグループを閉じる"), CloseGroup),
            ],
        ),
        menu(
            tr("View", "表示"),
            vec![
                MenuItem::action(tr("Command Palette…", "コマンドパレット…"), ShowPalette),
                MenuItem::action("Explorer", ShowExplorer),
                MenuItem::action(tr("Search in Folder", "フォルダー内を検索"), SearchFolder),
                MenuItem::action(tr("Git Changes", "Git の変更"), ShowGit),
                MenuItem::action(
                    tr(
                        "Markdown Preview to the Side",
                        "Markdown のプレビューを横に開く",
                    ),
                    ShowPreview,
                ),
                MenuItem::action(
                    tr(
                        "Markdown Preview as a Tab",
                        "Markdown のプレビューをタブで開く",
                    ),
                    ShowPreviewTab,
                ),
                MenuItem::action(tr("Problems", "問題"), ShowProblems),
                MenuItem::action(tr("Add Comment to Line", "行にコメント"), AddComment),
                MenuItem::action(tr("Comments", "コメント一覧"), ShowComments),
                MenuItem::action(
                    tr("Send Selection to Terminal…", "選択範囲を端末へ送る…"),
                    SendSelection,
                ),
                MenuItem::action(
                    tr("Send Problems to Terminal…", "問題を端末へ送る…"),
                    SendProblems,
                ),
                MenuItem::action(tr("Find References", "参照を検索"), FindReferences),
                MenuItem::action(
                    tr("Go to Symbol in File…", "ファイル内のシンボルへ移動…"),
                    GoToSymbol,
                ),
                MenuItem::action(tr("Format Document", "ドキュメントの整形"), FormatDocument),
                MenuItem::action(tr("Commit History", "コミットの履歴"), ShowLog),
                MenuItem::action(tr("File History", "ファイルの履歴"), ShowFileHistory),
                MenuItem::action(
                    tr("Toggle Blame in Editor", "行内の Blame を切り替え"),
                    ShowBlame,
                ),
                MenuItem::action(tr("Blame List", "Blame の一覧"), ShowBlameList),
                MenuItem::action(
                    tr("Revert Change at Cursor", "カーソル位置の変更を戻す"),
                    RevertChange,
                ),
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
