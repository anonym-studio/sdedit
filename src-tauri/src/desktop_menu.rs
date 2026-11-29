use tauri::{
    menu::{Menu, MenuBuilder, SubmenuBuilder},
    AppHandle, Emitter, Wry,
};

pub fn build(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    build_for_language(app, false)
}

pub fn build_for_language(app: &AppHandle, ja: bool) -> tauri::Result<Menu<Wry>> {
    let t = |en: &'static str, jp: &'static str| if ja { jp } else { en };
    let menu = MenuBuilder::new(app);
    #[cfg(target_os = "macos")]
    let quit = tauri::menu::MenuItemBuilder::with_id("exit", t("Quit sdedit", "sdedit を終了"))
        .accelerator("Cmd+Q")
        .build(app)?;
    #[cfg(target_os = "macos")]
    let application = SubmenuBuilder::new(app, "sdedit")
        .about(None)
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

    let file = SubmenuBuilder::new(app, t("File", "ファイル"))
        .text("open-folder", t("Open Folder…", "フォルダーを開く…"))
        .text("new-file", t("New Untitled File", "無題の新規ファイル"))
        .text("quick-open", t("Quick Open…", "ファイルをすばやく開く…"))
        .text(
            "command-palette",
            t("Command Palette…", "コマンドパレット…"),
        )
        .separator()
        .text("save", t("Save", "保存"))
        .text("save-as", t("Save As…", "名前を付けて保存…"))
        .text("save-all", t("Save All", "すべて保存"))
        .text("close-tab", t("Close Tab", "タブを閉じる"));
    #[cfg(not(target_os = "macos"))]
    let file = file.separator().text("exit", t("Exit", "終了"));
    let file = file.build()?;
    let edit = SubmenuBuilder::new(app, t("Edit", "編集"))
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;
    let view = SubmenuBuilder::new(app, t("View", "表示"))
        .text(
            "toggle-explorer",
            t("Toggle Explorer", "エクスプローラーを切り替え"),
        )
        .text(
            "toggle-status-bar",
            t("Toggle Status Bar", "ステータスバーを切り替え"),
        )
        .separator()
        .text(
            "toggle-word-wrap",
            t("Toggle Word Wrap", "行の折り返しを切り替え"),
        )
        .text(
            "toggle-whitespace",
            t("Toggle Render Whitespace", "空白文字の表示を切り替え"),
        )
        .text("go-to-line", t("Go to Line…", "行へ移動…"))
        .separator()
        .text("zoom-in", t("Zoom In", "拡大"))
        .text("zoom-out", t("Zoom Out", "縮小"))
        .text("zoom-reset", t("Reset Zoom", "拡大率をリセット"))
        .separator()
        .text("navigate-back", t("Navigate Back", "前の位置へ戻る"))
        .text("navigate-forward", t("Navigate Forward", "次の位置へ進む"))
        .separator()
        .text("search", t("Search in Files", "ファイル内を検索"))
        .text("diff", t("Git Changes", "Git の変更"))
        .text("problems", t("Problems", "問題"))
        .text("output", t("Output", "出力"))
        .build()?;
    let terminal = SubmenuBuilder::new(app, t("Terminal", "ターミナル"))
        .text("terminal", t("New Terminal", "新しい端末"))
        .text("terminal-status", t("Terminal Status", "端末の状態一覧"))
        .text(
            "next-attention",
            t("Next Terminal Notification", "次の端末通知"),
        )
        .separator()
        .text(
            "install-agent-skill",
            t(
                "Install Agent Skill…",
                "エージェント用スキルをインストール…",
            ),
        )
        .build()?;
    let window = SubmenuBuilder::new(app, t("Window", "ウィンドウ"))
        .minimize()
        .separator()
        .text("split-right", t("Split Right", "右に分割"))
        .text("split-below", t("Split Below", "下に分割"))
        .text(
            "previous-pane",
            t("Focus Previous Pane", "前のペインへ移動"),
        )
        .text("next-pane", t("Focus Next Pane", "次のペインへ移動"))
        .text(
            "zoom-pane",
            t("Maximize or Restore Pane", "ペインを最大化・復元"),
        )
        .separator()
        .text("about", t("About sdedit", "sdedit について"))
        .build()?;
    menu.items(&[&file, &edit, &view, &terminal, &window])
        .build()
}

pub fn dispatch(app: &AppHandle, id: &str) {
    match id {
        "exit" => {
            let _ = app.emit("workspace:close-requested", ());
        }
        "open-folder"
        | "new-file"
        | "quick-open"
        | "command-palette"
        | "save"
        | "save-as"
        | "save-all"
        | "close-tab"
        | "toggle-explorer"
        | "toggle-status-bar"
        | "toggle-word-wrap"
        | "toggle-whitespace"
        | "go-to-line"
        | "zoom-in"
        | "zoom-out"
        | "zoom-reset"
        | "navigate-back"
        | "navigate-forward"
        | "search"
        | "diff"
        | "problems"
        | "output"
        | "terminal"
        | "terminal-status"
        | "next-attention"
        | "install-agent-skill"
        | "split-right"
        | "split-below"
        | "previous-pane"
        | "next-pane"
        | "zoom-pane"
        | "about" => {
            let _ = app.emit("desktop:menu-action", id);
        }
        _ => {}
    }
}
