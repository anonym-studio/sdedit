//! エージェントの使用量の操作（AG-16）。収集は `core::usage` にあり、アプリに1つ

use crate::core::{
    pty_manager::program_search_path,
    usage::{AgentUsage, Host, Settings, Usage},
};
use crate::workspaces::Workspaces;
use tauri::{Emitter, Manager, State};

/// 収集を、アプリのウィンドウとフォルダーにつなぐ
pub(crate) fn create(app: &tauri::AppHandle) -> Usage {
    let (roots, visible, changed) = (app.clone(), app.clone(), app.clone());
    Usage::new(Host {
        home: app.path().home_dir().ok(),
        codex_home: std::env::var_os("CODEX_HOME")
            .map(std::path::PathBuf::from)
            .filter(|path| path.is_absolute()),
        search_path: program_search_path,
        roots: Box::new(move || {
            roots
                .state::<Workspaces>()
                .all()
                .into_iter()
                .filter_map(|(_, workspace)| workspace.root.lock().ok()?.clone())
                .collect()
        }),
        visible: Box::new(move || {
            visible.webview_windows().values().any(|window| {
                window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false)
            })
        }),
        changed: Box::new(move |values| {
            let _ = changed.emit("usage:changed", values);
        }),
    })
}

#[tauri::command]
pub(crate) fn usage_configure(usage: State<'_, Usage>, settings: Settings) {
    usage.configure(settings);
}

#[tauri::command]
pub(crate) fn usage_snapshot(usage: State<'_, Usage>) -> Vec<AgentUsage> {
    usage.snapshot()
}

#[tauri::command]
pub(crate) fn usage_refresh(usage: State<'_, Usage>) {
    usage.refresh();
}
