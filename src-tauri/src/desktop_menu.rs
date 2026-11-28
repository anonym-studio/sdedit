use tauri::{
    menu::{Menu, MenuBuilder, SubmenuBuilder},
    AppHandle, Emitter, Wry,
};

pub fn build(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let menu = MenuBuilder::new(app);
    #[cfg(target_os = "macos")]
    let quit = tauri::menu::MenuItemBuilder::with_id("exit", "Quit sdedit")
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

    let file = SubmenuBuilder::new(app, "File")
        .text("open-folder", "Open Folder…")
        .text("new-file", "New Untitled File")
        .text("quick-open", "Quick Open…")
        .text("command-palette", "Command Palette…")
        .separator()
        .text("save", "Save")
        .text("save-as", "Save As…")
        .text("save-all", "Save All")
        .text("close-tab", "Close Tab");
    #[cfg(not(target_os = "macos"))]
    let file = file.separator().text("exit", "Exit");
    let file = file.build()?;
    let edit = SubmenuBuilder::new(app, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;
    let view = SubmenuBuilder::new(app, "View")
        .text("toggle-explorer", "Toggle Explorer")
        .text("toggle-status-bar", "Toggle Status Bar")
        .separator()
        .text("toggle-word-wrap", "Toggle Word Wrap")
        .text("toggle-whitespace", "Toggle Render Whitespace")
        .text("go-to-line", "Go to Line…")
        .separator()
        .text("zoom-in", "Zoom In")
        .text("zoom-out", "Zoom Out")
        .text("zoom-reset", "Reset Zoom")
        .separator()
        .text("navigate-back", "Navigate Back")
        .text("navigate-forward", "Navigate Forward")
        .separator()
        .text("search", "Search in Files")
        .text("diff", "Git Changes")
        .text("problems", "Problems")
        .text("output", "Output")
        .build()?;
    let terminal = SubmenuBuilder::new(app, "Terminal")
        .text("terminal", "New Terminal")
        .text("next-attention", "Next Terminal Notification")
        .build()?;
    let window = SubmenuBuilder::new(app, "Window")
        .minimize()
        .separator()
        .text("split-right", "Split Right")
        .text("split-below", "Split Below")
        .text("previous-pane", "Focus Previous Pane")
        .text("next-pane", "Focus Next Pane")
        .text("zoom-pane", "Maximize or Restore Pane")
        .separator()
        .text("about", "About sdedit")
        .build()?;
    menu.items(&[&file, &edit, &view, &terminal, &window])
        .build()
}

pub fn dispatch(app: &AppHandle, id: &str) {
    match id {
        "exit" => {
            let _ = app.emit("workspace:close-requested", ());
        }
        "open-folder" | "new-file" | "quick-open" | "command-palette" | "save" | "save-as"
        | "save-all" | "close-tab" | "toggle-explorer" | "toggle-status-bar"
        | "toggle-word-wrap" | "toggle-whitespace" | "go-to-line" | "zoom-in" | "zoom-out"
        | "zoom-reset" | "navigate-back" | "navigate-forward" | "search" | "diff" | "problems"
        | "output" | "terminal" | "next-attention" | "split-right" | "split-below"
        | "previous-pane" | "next-pane" | "zoom-pane" | "about" => {
            let _ = app.emit("desktop:menu-action", id);
        }
        _ => {}
    }
}
