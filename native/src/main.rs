//! sdedit の GPUI 版（`v0.2.0`、開発中）。今は指定したフォルダーの端末を、分割とタブで並べる。
//!
//! `cargo run --manifest-path native/Cargo.toml -- <フォルダー>`

mod agent;
mod agent_view;
mod agents_view;
mod app;
mod assets;
mod backup;
mod changes;
mod color;
mod compare_view;
mod control;
mod diff;
mod diff_view;
mod document;
mod editor;
mod editorconfig;
mod explorer;
mod git_panel;
mod git_view;
mod history;
mod history_view;
mod i18n;
mod language;
mod language_view;
mod layout;
mod preview_view;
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
mod words;
mod workspace;

use crate::i18n::tr;
use gpui::{App, KeyBinding, Menu, MenuItem};
use gpui_kit::component::dock::ToggleZoom;
use sdedit_core::{
    instance_lock::{try_forward_at, InstanceServer},
    open_request::parse_args,
};

use crate::terminal::{Copy, Find, Paste, SelectAll};
use crate::workspace::{
    AddComment, CloseGroup, CloseTab, CloseWindow, DuplicateLine, FindReferences, FormatDocument,
    GoToLine, MoveDown, MoveLeft, MoveRight, MoveToNextGroup, MoveUp, NavigateBack,
    NavigateForward, NewFile, NewGroup, NewTerminal, NewWindow, NextGroup, NextNotification,
    NextPane, NextTab, OpenFolder, OpenSettings, PreviousGroup, PreviousPane, PreviousTab,
    QuickOpenFile, Quit, RenameGroup, RenameTerminal, ReopenClosed, RevertChange, Save, SaveAll,
    SaveAs, SearchFolder, SendProblems, SendSelection, ShowAgents, ShowBlame, ShowComments,
    ShowExplorer, ShowFileHistory, ShowGit, ShowLog, ShowPreview, ShowProblems, ShowTerminals,
    SplitDown, SplitLeft, SplitRight, SplitUp, ToggleEnter, TogglePin, ToggleSidebar,
};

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
            KeyBinding::new("cmd-n", NewFile, None),
            KeyBinding::new("cmd-shift-s", SaveAs, None),
            KeyBinding::new("cmd-alt-s", SaveAll, None),
            KeyBinding::new("ctrl-g", GoToLine, Some("FileEditor")),
            KeyBinding::new("cmd-shift-d", DuplicateLine, Some("FileEditor")),
            KeyBinding::new("cmd-shift-v", ShowPreview, Some("FileEditor")),
            KeyBinding::new("cmd-shift-m", ShowProblems, None),
            KeyBinding::new("cmd-alt-m", AddComment, Some("FileEditor")),
            KeyBinding::new("cmd-alt-enter", SendSelection, None),
            KeyBinding::new("shift-f12", FindReferences, Some("FileEditor")),
            KeyBinding::new("shift-alt-f", FormatDocument, Some("FileEditor")),
            KeyBinding::new(
                "f12",
                gpui_kit::component::input::GoToDefinition,
                Some("FileEditor"),
            ),
            KeyBinding::new("f2", gpui_kit::component::input::Rename, Some("FileEditor")),
            KeyBinding::new("cmd-w", CloseTab, None),
            KeyBinding::new("cmd-shift-w", CloseWindow, None),
            KeyBinding::new("cmd-shift-n", NewWindow, None),
            KeyBinding::new("cmd-o", OpenFolder, None),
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
            KeyBinding::new("cmd-alt-left", PreviousGroup, None),
            KeyBinding::new("cmd-alt-right", NextGroup, None),
            KeyBinding::new("alt-shift-left", MoveLeft, None),
            KeyBinding::new("alt-shift-right", MoveRight, None),
            KeyBinding::new("alt-shift-up", MoveUp, None),
            KeyBinding::new("alt-shift-down", MoveDown, None),
            KeyBinding::new("alt-pageup", PreviousPane, None),
            KeyBinding::new("alt-pagedown", NextPane, None),
            KeyBinding::new("ctrl-shift-tab", PreviousTab, None),
            KeyBinding::new("ctrl-tab", NextTab, None),
        ]);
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
                MenuItem::action(tr("Settings…", "設定…"), OpenSettings),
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
                MenuItem::action("Explorer", ShowExplorer),
                MenuItem::action(tr("Search in Folder", "フォルダー内を検索"), SearchFolder),
                MenuItem::action(tr("Git Changes", "Git の変更"), ShowGit),
                MenuItem::action(tr("Markdown Preview", "Markdown のプレビュー"), ShowPreview),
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
                MenuItem::action(tr("Format Document", "ドキュメントの整形"), FormatDocument),
                MenuItem::action(tr("Commit History", "コミットの履歴"), ShowLog),
                MenuItem::action(tr("File History", "ファイルの履歴"), ShowFileHistory),
                MenuItem::action("Blame", ShowBlame),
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
