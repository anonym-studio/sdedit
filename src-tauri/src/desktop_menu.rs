use serde::Deserialize;
use std::path::Path;
use tauri::{
    menu::{CheckMenuItemBuilder, Menu, MenuBuilder, MenuItemBuilder, SubmenuBuilder},
    AppHandle, Emitter, Manager, Wry,
};

pub const MAX_RECENT_FOLDERS: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuState {
    pub has_workspace: bool,
    pub has_panel: bool,
    pub has_editor: bool,
    pub has_active_file: bool,
    pub has_language_service: bool,
    pub has_terminal: bool,
    pub can_close_workset: bool,
    pub explorer_visible: bool,
    pub status_bar_visible: bool,
    pub word_wrap: bool,
    pub render_whitespace: bool,
    pub indent_guides: bool,
}

impl Default for MenuState {
    fn default() -> Self {
        Self {
            has_workspace: false,
            has_panel: false,
            has_editor: false,
            has_active_file: false,
            has_language_service: false,
            has_terminal: false,
            can_close_workset: false,
            explorer_visible: true,
            status_bar_visible: true,
            word_wrap: false,
            render_whitespace: false,
            indent_guides: true,
        }
    }
}

pub fn build(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    build_menu(app, false, &[], &MenuState::default())
}

pub fn build_menu(
    app: &AppHandle,
    ja: bool,
    recent_folders: &[String],
    state: &MenuState,
) -> tauri::Result<Menu<Wry>> {
    let t = |en: &'static str, jp: &'static str| if ja { jp } else { en };
    let item = |id: &str, label: &str, enabled: bool| {
        MenuItemBuilder::with_id(id, label)
            .enabled(enabled)
            .build(app)
    };
    let check_item = |id: &str, label: &str, checked: bool, enabled: bool| {
        CheckMenuItemBuilder::with_id(id, label)
            .checked(checked)
            .enabled(enabled)
            .build(app)
    };
    let menu = MenuBuilder::new(app);
    #[cfg(target_os = "macos")]
    let quit = MenuItemBuilder::with_id("exit", t("Quit sdedit", "sdedit を終了"))
        .accelerator("Cmd+Q")
        .build(app)?;
    #[cfg(target_os = "macos")]
    let application = SubmenuBuilder::new(app, "sdedit")
        .text("about", t("About sdedit", "sdedit について"))
        .separator()
        .text("settings", t("Settings…", "設定…"))
        .separator()
        .services()
        .separator()
        .hide()
        .hide_others()
        .show_all()
        .separator()
        .item(&quit)
        .build()?;
    #[cfg(target_os = "macos")]
    let menu = menu.item(&application);

    let mut recent_submenu = SubmenuBuilder::new(app, t("Open Recent", "最近開いたフォルダー"));
    let recent_items = recent_folder_entries(recent_folders);
    if recent_items.is_empty() {
        let empty = item(
            "recent-folder-empty",
            t("No Recent Folders", "最近開いたフォルダーはありません"),
            false,
        )?;
        recent_submenu = recent_submenu.item(&empty);
    } else {
        for (id, label) in recent_items {
            recent_submenu = recent_submenu.text(id, label);
        }
    }
    let recent_submenu = recent_submenu.build()?;

    let reveal_active_label = if cfg!(target_os = "macos") {
        t(
            "Reveal Active File in Finder",
            "開いているファイルを Finder で表示",
        )
    } else if cfg!(windows) {
        t(
            "Show Active File in File Explorer",
            "開いているファイルをエクスプローラーで表示",
        )
    } else {
        t(
            "Show Active File in File Manager",
            "開いているファイルをファイルマネージャーで表示",
        )
    };

    let ws = state.has_workspace;
    let has_panel = state.has_panel;
    let has_editor = state.has_editor;
    let has_lang = state.has_language_service;
    let has_term = state.has_terminal;

    let file = SubmenuBuilder::new(app, t("File", "ファイル"))
        .item(&item(
            "new-file",
            t("New Untitled File", "無題の新規ファイル"),
            ws,
        )?)
        .text("open-folder", t("Open Folder…", "フォルダーを開く…"))
        .text("new-window", t("New Window", "新しいウィンドウ"))
        .text(
            "open-folder-new-window",
            t(
                "Open Folder in New Window…",
                "フォルダーを新しいウィンドウで開く…",
            ),
        )
        .item(&recent_submenu)
        .item(&item(
            "quick-open",
            t("Quick Open…", "ファイルをすばやく開く…"),
            ws,
        )?)
        .separator()
        .item(&item("save", t("Save", "保存"), has_editor)?)
        .item(&item(
            "save-as",
            t("Save As…", "名前を付けて保存…"),
            has_editor,
        )?)
        .item(&item("save-all", t("Save All", "すべて保存"), ws)?)
        .item(&item(
            "reveal-active-file",
            reveal_active_label,
            state.has_active_file,
        )?)
        .separator()
        .item(&item(
            "close-tab",
            t("Close Tab", "タブを閉じる"),
            has_panel,
        )?)
        .text(
            "restore-closed-tab",
            t("Restore Closed Tab", "閉じたタブを復元"),
        );
    #[cfg(not(target_os = "macos"))]
    let file = file
        .separator()
        .text("settings", t("Settings…", "設定…"))
        .text("exit", t("Exit", "終了"));
    let file = file.build()?;

    let edit = SubmenuBuilder::new(app, t("Edit", "編集"))
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .separator()
        .item(&item("find", t("Find", "検索"), has_editor || has_term)?)
        .item(&item(
            "search",
            t("Search in Files", "ファイル内を検索"),
            ws,
        )?)
        .item(&item(
            "go-to-line",
            t("Go to Line…", "行へ移動…"),
            has_editor,
        )?)
        .separator()
        .item(&item(
            "rename-symbol",
            t("Rename Symbol…", "シンボルの名前変更…"),
            has_lang,
        )?)
        .item(&item(
            "format-document",
            t("Format Document", "ドキュメントを整形"),
            has_lang,
        )?)
        .item(&item(
            "quick-fix",
            t("Quick Fix", "クイックフィックス"),
            has_lang,
        )?)
        .build()?;

    let go = SubmenuBuilder::new(app, t("Go", "移動"))
        .item(&item(
            "go-quick-open",
            t("Quick Open…", "ファイルをすばやく開く…"),
            ws,
        )?)
        .item(&item(
            "go-to-line-nav",
            t("Go to Line…", "行へ移動…"),
            has_editor,
        )?)
        .separator()
        .item(&item(
            "navigate-back",
            t("Navigate Back", "前の位置へ戻る"),
            ws,
        )?)
        .item(&item(
            "navigate-forward",
            t("Navigate Forward", "次の位置へ進む"),
            ws,
        )?)
        .separator()
        .item(&item(
            "go-to-definition",
            t("Go to Definition", "定義へ移動"),
            has_lang,
        )?)
        .item(&item(
            "find-references",
            t("Find References", "参照を一覧"),
            has_lang,
        )?)
        .build()?;

    let tab_groups = SubmenuBuilder::new(app, t("Tab Group", "タブグループ"))
        .item(&item(
            "workset-new",
            t("New Tab Group", "新しいタブグループ"),
            ws,
        )?)
        .item(&item(
            "workset-rename",
            t("Rename Tab Group…", "タブグループ名を変更…"),
            ws,
        )?)
        .separator()
        .item(&item(
            "workset-prev",
            t("Previous Tab Group", "前のタブグループ"),
            ws,
        )?)
        .item(&item(
            "workset-next",
            t("Next Tab Group", "次のタブグループ"),
            ws,
        )?)
        .separator()
        .item(&item(
            "workset-close",
            t("Close Tab Group", "タブグループを閉じる"),
            ws && state.can_close_workset,
        )?)
        .build()?;

    let view = SubmenuBuilder::new(app, t("View", "表示"))
        .text(
            "command-palette",
            t("Command Palette…", "コマンドパレット…"),
        )
        .separator()
        .item(&check_item(
            "toggle-explorer",
            t("Toggle Explorer", "エクスプローラーを切り替え"),
            state.explorer_visible,
            ws,
        )?)
        .item(&check_item(
            "toggle-status-bar",
            t("Toggle Status Bar", "ステータスバーを切り替え"),
            state.status_bar_visible,
            true,
        )?)
        .separator()
        .item(&check_item(
            "toggle-word-wrap",
            t("Toggle Word Wrap", "行の折り返しを切り替え"),
            state.word_wrap,
            true,
        )?)
        .item(&check_item(
            "toggle-whitespace",
            t("Toggle Render Whitespace", "空白文字の表示を切り替え"),
            state.render_whitespace,
            true,
        )?)
        .item(&check_item(
            "toggle-indent-guides",
            t("Toggle Indent Guides", "インデントガイドを切り替え"),
            state.indent_guides,
            true,
        )?)
        .separator()
        .text("zoom-in", t("Zoom In", "拡大"))
        .text("zoom-out", t("Zoom Out", "縮小"))
        .text("zoom-reset", t("Reset Zoom", "拡大率をリセット"))
        .separator()
        .item(&item("diff", t("Git Changes", "Git の変更"), ws)?)
        .item(&item(
            "git-branches",
            t("Git Branches and Sync", "Git のブランチと同期"),
            ws,
        )?)
        .item(&item("problems", t("Problems", "問題"), ws)?)
        .item(&item("output", t("Output", "出力"), ws)?)
        .item(&item("comments", t("Comments", "コメント"), ws)?)
        .item(&item(
            "usage",
            t("Agent Usage", "エージェントの使用量"),
            ws,
        )?)
        .separator()
        .item(&tab_groups);
    #[cfg(target_os = "macos")]
    let view = view.separator().fullscreen();
    let view = view.build()?;

    let terminal = SubmenuBuilder::new(app, t("Terminal", "ターミナル"))
        .item(&item("terminal", t("New Terminal", "ターミナル"), ws)?)
        .item(&item(
            "split-terminal-right",
            t("Split Terminal Right", "右に分割して端末"),
            ws,
        )?)
        .item(&item(
            "split-terminal-below",
            t("Split Terminal Below", "下に分割して端末"),
            ws,
        )?)
        .separator()
        .item(&item(
            "terminal-status",
            t("Terminal Status", "端末の状態一覧"),
            ws,
        )?)
        .item(&item(
            "next-attention",
            t("Next Terminal Notification", "次の端末通知"),
            ws,
        )?)
        .separator()
        .item(&item(
            "terminal-find",
            t("Find in Terminal", "端末内を検索"),
            has_term,
        )?)
        .item(&item(
            "rename-terminal",
            t("Rename Terminal…", "端末名を変更…"),
            has_term,
        )?)
        .item(&item(
            "clear-scrollback",
            t("Clear Scrollback", "スクロールバックを消去"),
            has_term,
        )?)
        .separator()
        .text(
            "install-agent-skill",
            t(
                "Install Agent Skill…",
                "エージェント用スキルをインストール…",
            ),
        );
    #[cfg(target_os = "macos")]
    let terminal = terminal.separator().text(
        "install-sdedit-command",
        t("Install sdedit Command…", "sdedit コマンドをインストール…"),
    );
    let terminal = terminal.build()?;

    let window = SubmenuBuilder::new(app, t("Window", "ウィンドウ"))
        .minimize()
        .maximize()
        .separator()
        .item(&item("split-left", t("Split Left", "左に分割"), has_panel)?)
        .item(&item(
            "split-right",
            t("Split Right", "右に分割"),
            has_panel,
        )?)
        .item(&item("split-above", t("Split Up", "上に分割"), has_panel)?)
        .item(&item(
            "split-below",
            t("Split Below", "下に分割"),
            has_panel,
        )?)
        .separator()
        .item(&item(
            "previous-pane",
            t("Focus Previous Pane", "前のペインへ移動"),
            has_panel,
        )?)
        .item(&item(
            "next-pane",
            t("Focus Next Pane", "次のペインへ移動"),
            has_panel,
        )?)
        .item(&item(
            "previous-tab",
            t("Previous Tab", "前のタブ"),
            has_panel,
        )?)
        .item(&item("next-tab", t("Next Tab", "次のタブ"), has_panel)?)
        .item(&item(
            "zoom-pane",
            t("Maximize or Restore Pane", "ペインを最大化・復元"),
            has_panel,
        )?)
        .build()?;

    let help = SubmenuBuilder::new(app, t("Help", "ヘルプ"))
        .text("help-manual", t("Online Manual", "オンラインマニュアル"))
        .text(
            "help-shortcuts",
            t("Keyboard Shortcuts", "キーボードショートカット"),
        )
        .text(
            "help-limitations",
            t("Current Limitations", "現在できないこと"),
        )
        .separator()
        .text(
            "help-releases",
            t("Check for Latest Release", "最新版を確認"),
        )
        .text("help-report-issue", t("Report an Issue", "不具合を報告"))
        .text(
            "help-error-log",
            t("Show Error Log Location", "エラーログの場所を表示"),
        );
    #[cfg(not(target_os = "macos"))]
    let help = help
        .separator()
        .text("about", t("About sdedit", "sdedit について"));
    let help = help.build()?;

    menu.items(&[&file, &edit, &go, &view, &terminal, &window, &help])
        .build()
}

pub fn recent_folder_entries(recent_folders: &[String]) -> Vec<(String, String)> {
    recent_folders
        .iter()
        .filter(|path| !path.trim().is_empty())
        .take(MAX_RECENT_FOLDERS)
        .enumerate()
        .map(|(index, path)| {
            let name = Path::new(path)
                .file_name()
                .and_then(|value| value.to_str())
                .filter(|value| !value.is_empty())
                .unwrap_or(path.as_str());
            let label = if name == path {
                name.to_string()
            } else {
                format!("{name} — {path}")
            };
            (format!("recent-folder:{index}"), label)
        })
        .collect()
}

pub fn resolve_menu_action(id: &str) -> Option<&str> {
    if let Some(rest) = id.strip_prefix("recent-folder:") {
        if rest
            .parse::<usize>()
            .is_ok_and(|index| index < MAX_RECENT_FOLDERS)
        {
            return Some(id);
        }
        return None;
    }
    match id {
        "go-quick-open" => Some("quick-open"),
        "go-to-line-nav" => Some("go-to-line"),
        "about"
        | "settings"
        | "open-folder"
        | "open-folder-new-window"
        | "new-file"
        | "quick-open"
        | "command-palette"
        | "save"
        | "save-as"
        | "save-all"
        | "reveal-active-file"
        | "close-tab"
        | "restore-closed-tab"
        | "find"
        | "search"
        | "go-to-line"
        | "rename-symbol"
        | "format-document"
        | "quick-fix"
        | "navigate-back"
        | "navigate-forward"
        | "go-to-definition"
        | "find-references"
        | "toggle-explorer"
        | "toggle-status-bar"
        | "toggle-word-wrap"
        | "toggle-whitespace"
        | "toggle-indent-guides"
        | "zoom-in"
        | "zoom-out"
        | "zoom-reset"
        | "diff"
        | "git-branches"
        | "problems"
        | "output"
        | "comments"
        | "usage"
        | "workset-new"
        | "workset-rename"
        | "workset-prev"
        | "workset-next"
        | "workset-close"
        | "terminal"
        | "split-terminal-right"
        | "split-terminal-below"
        | "terminal-status"
        | "next-attention"
        | "terminal-find"
        | "rename-terminal"
        | "clear-scrollback"
        | "install-agent-skill"
        | "install-sdedit-command"
        | "split-left"
        | "split-right"
        | "split-above"
        | "split-below"
        | "previous-pane"
        | "next-pane"
        | "previous-tab"
        | "next-tab"
        | "zoom-pane"
        | "help-manual"
        | "help-shortcuts"
        | "help-limitations"
        | "help-releases"
        | "help-report-issue"
        | "help-error-log" => Some(id),
        _ => None,
    }
}

pub fn dispatch(app: &AppHandle, id: &str) {
    if id == "exit" {
        crate::windows::request_quit(app);
        return;
    }
    if id == "new-window" {
        let app = app.clone();
        std::thread::spawn(move || {
            if let Err(error) = crate::windows::open_window(&app, None).map(|_| ()) {
                eprintln!("failed to open a window: {error}");
            }
        });
        return;
    }
    if let Some(action) = resolve_menu_action(id) {
        let front = app.state::<crate::workspaces::Workspaces>().front();
        if let Some((label, _)) = front {
            let _ = app.emit_to(label.as_str(), "desktop:menu-action", action);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_folder_entries_limits_count_and_formats_labels() {
        let folders: Vec<String> = (0..12).map(|i| format!("/workspace/project-{i}")).collect();
        let entries = recent_folder_entries(&folders);
        assert_eq!(entries.len(), MAX_RECENT_FOLDERS);
        assert_eq!(
            entries[0],
            (
                "recent-folder:0".to_string(),
                "project-0 — /workspace/project-0".to_string()
            )
        );
        assert_eq!(entries[7].0, "recent-folder:7");
    }

    #[test]
    fn resolve_menu_action_normalizes_aliases_and_validates_recent_indices() {
        assert_eq!(resolve_menu_action("go-quick-open"), Some("quick-open"));
        assert_eq!(resolve_menu_action("go-to-line-nav"), Some("go-to-line"));
        assert_eq!(
            resolve_menu_action("recent-folder:0"),
            Some("recent-folder:0")
        );
        assert_eq!(
            resolve_menu_action("recent-folder:7"),
            Some("recent-folder:7")
        );
        assert_eq!(resolve_menu_action("recent-folder:8"), None);
        assert_eq!(resolve_menu_action("recent-folder-empty"), None);
        assert_eq!(resolve_menu_action("help-manual"), Some("help-manual"));
        assert_eq!(resolve_menu_action("settings"), Some("settings"));
        assert_eq!(resolve_menu_action("unknown-item"), None);
    }
}
