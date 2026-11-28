#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use crate::core::paths::canonicalize;
use serde::Serialize;
use std::{fs, path::PathBuf, sync::Mutex};
mod commands;
mod core;
mod desktop_menu;

use core::file_watcher::watch_workspace;
use core::i18n::{self, AppLanguage};

use commands::{files::*, pty::*};
use core::pty_manager::PtyManager;
use tauri::{Emitter, Manager, State};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

#[derive(Default)]
struct Workspace(
    Mutex<Option<PathBuf>>,
    Mutex<Option<notify::RecommendedWatcher>>,
    Mutex<Option<PathBuf>>,
    #[cfg(any(unix, windows))] Mutex<Option<core::control_server::ControlServer>>,
);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FileNode {
    name: String,
    path: PathBuf,
    is_directory: bool,
}

fn activate_workspace(
    app: &tauri::AppHandle,
    workspace: &State<'_, Workspace>,
    ptys: &State<'_, PtyManager>,
    lang: &State<'_, AppLanguage>,
    root: PathBuf,
) -> Result<Option<PathBuf>, String> {
    if !root.is_dir() {
        return Err("Selected folder does not exist.".into());
    }
    if ptys.has_sessions()
        && !app
            .dialog()
            .message(i18n::confirm_switch_workspace(lang.is_ja()))
            .buttons(MessageDialogButtons::OkCancel)
            .blocking_show()
    {
        return Ok(None);
    }
    let watcher = watch_workspace(app.clone(), &root)?;
    #[cfg(any(unix, windows))]
    let control = start_control(app, &root)?;
    let mut active_root = workspace.0.lock().map_err(|error| error.to_string())?;
    let mut active_watcher = workspace.1.lock().map_err(|error| error.to_string())?;
    let mut git_trust = workspace.2.lock().map_err(|error| error.to_string())?;
    *git_trust = None;
    app.state::<OutputFlows>().cancel_all();
    ptys.kill_all();
    *active_root = Some(root.clone());
    *active_watcher = Some(watcher);
    #[cfg(any(unix, windows))]
    {
        *workspace.3.lock().map_err(|error| error.to_string())? = Some(control);
    }
    Ok(Some(root))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    version: &'static str,
    os: &'static str,
    arch: &'static str,
    log_path: PathBuf,
}

fn app_log_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path().app_log_dir().map_err(|error| error.to_string())
}

#[derive(Default)]
struct InitialWorkspace(Mutex<Option<PathBuf>>);

#[derive(Default)]
struct InstanceHandle(Mutex<Option<core::instance_lock::InstanceServer>>);

#[tauri::command]
fn take_initial_workspace(initial: State<'_, InitialWorkspace>) -> Result<Option<PathBuf>, String> {
    Ok(initial.0.lock().map_err(|error| error.to_string())?.take())
}

#[tauri::command]
fn get_app_info(app: tauri::AppHandle) -> Result<AppInfo, String> {
    let log_dir = app_log_dir(&app)?;
    Ok(AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        log_path: core::error_log::log_file_path(&log_dir),
    })
}

#[tauri::command]
fn log_client_error(
    app: tauri::AppHandle,
    source: String,
    message: String,
) -> Result<PathBuf, String> {
    let log_dir = app_log_dir(&app)?;
    core::error_log::append_error(&log_dir, &source, &message)
}

#[tauri::command]
fn set_display_language(
    app: tauri::AppHandle,
    lang: State<'_, AppLanguage>,
    language: String,
) -> Result<(), String> {
    lang.set(&language);
    let menu =
        desktop_menu::build_for_language(&app, lang.is_ja()).map_err(|error| error.to_string())?;
    app.set_menu(menu).map_err(|error| error.to_string())?;
    Ok(())
}

#[tauri::command]
async fn open_workspace(
    app: tauri::AppHandle,
    workspace: State<'_, Workspace>,
    ptys: State<'_, PtyManager>,
    lang: State<'_, AppLanguage>,
) -> Result<Option<PathBuf>, String> {
    let Some(folder) = app.dialog().file().blocking_pick_folder() else {
        return Ok(None);
    };
    let root = folder
        .into_path()
        .and_then(|path| canonicalize(path).map_err(Into::into))
        .map_err(|error| error.to_string())?;
    activate_workspace(&app, &workspace, &ptys, &lang, root)
}

#[tauri::command]
async fn open_workspace_path(
    app: tauri::AppHandle,
    workspace: State<'_, Workspace>,
    ptys: State<'_, PtyManager>,
    lang: State<'_, AppLanguage>,
    path: PathBuf,
) -> Result<Option<PathBuf>, String> {
    let root = canonicalize(path).map_err(|error| error.to_string())?;
    activate_workspace(&app, &workspace, &ptys, &lang, root)
}

#[cfg(any(unix, windows))]
fn start_control(
    app: &tauri::AppHandle,
    root: &std::path::Path,
) -> Result<core::control_server::ControlServer, String> {
    use sdedit_control::Request;
    let app = app.clone();
    let root = root.to_path_buf();
    core::control_server::ControlServer::start(move |request| {
        let workspace = app.state::<Workspace>();
        let current = workspace.0.lock().map_err(|error| error.to_string())?;
        if current.as_ref() != Some(&root) {
            return Err("The workspace has changed.".into());
        }
        match request {
            Request::Ping => Ok(()),
            Request::Split { pane, direction, cwd, launch } => {
                if !app.state::<PtyManager>().has_session(&pane) {
                    return Err("Terminal session has ended or does not exist.".into());
                }
                let cwd = canonicalize(cwd).map_err(|error| error.to_string())?;
                if !cwd.starts_with(&root) || !cwd.is_dir() {
                    return Err("Select a working directory inside the workspace.".into());
                }
                app.emit("control:action", serde_json::json!({
                    "action": "split", "root": root, "pane": pane, "direction": direction, "cwd": cwd, "launch": launch,
                })).map_err(|error| error.to_string())
            }
            Request::Notify {
                pane,
                kind,
                message,
            } => {
                if !app.state::<PtyManager>().has_session(&pane) {
                    return Err("Terminal session has ended or does not exist.".into());
                }
                let message: String = message
                    .chars()
                    .filter(|char| !char.is_control())
                    .take(300)
                    .collect();
                app.emit(
                    "control:terminal-notify",
                    serde_json::json!({
                        "pane": pane, "kind": kind, "message": message,
                    }),
                )
                .map_err(|error| error.to_string())
            }
            Request::Send { pane, text } => {
                if text.is_empty() || text.chars().any(char::is_control) {
                    return Err("Send expects nonempty, single-line printable text.".into());
                }
                if !app.state::<PtyManager>().has_session(&pane) {
                    return Err("Terminal session has ended or does not exist.".into());
                }
                app.emit(
                    "control:terminal-send",
                    serde_json::json!({ "pane": pane, "text": text }),
                )
                .map_err(|error| error.to_string())
            }
            Request::Open { pane, path, line, column } => {
                if pane.as_ref().is_some_and(|id| !app.state::<PtyManager>().has_session(id)) {
                    return Err("Terminal session has ended or does not exist.".into());
                }
                if !path.is_absolute() {
                    return Err("Expected an absolute file path.".into());
                }
                let path = canonicalize(path).map_err(|error| error.to_string())?;
                if !path.starts_with(&root) || !path.is_file() {
                    return Err("Select a file inside the workspace.".into());
                }
                if line == Some(0) || column == Some(0) {
                    return Err("Line and column start at 1.".into());
                }
                app.emit(
                    "control:action",
                    serde_json::json!({
                        "action": "open", "root": root, "path": path, "pane": pane,
                        "line": line.unwrap_or(1), "column": column.unwrap_or(1),
                    }),
                )
                .map_err(|error| error.to_string())
            }
        }
    })
    .map_err(|error| error.to_string())
}

#[tauri::command]
async fn fs_read_dir(
    path: PathBuf,
    show_hidden: bool,
    workspace: State<'_, Workspace>,
) -> Result<Vec<FileNode>, String> {
    let path = workspace_path(&workspace, path)?;
    let mut nodes = Vec::new();
    for entry in fs::read_dir(path).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let name = entry.file_name();
        let kind = entry.file_type().map_err(|error| error.to_string())?;
        if name == ".git"
            || kind.is_symlink()
            || (!show_hidden && name.to_string_lossy().starts_with('.'))
        {
            continue;
        }
        let Ok(name) = name.into_string() else {
            continue;
        };
        nodes.push(FileNode {
            name,
            path: entry.path(),
            is_directory: kind.is_dir(),
        });
    }
    nodes.sort_by(|a, b| {
        b.is_directory
            .cmp(&a.is_directory)
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(nodes)
}

fn workspace_path(workspace: &Workspace, path: PathBuf) -> Result<PathBuf, String> {
    let root = workspace
        .0
        .lock()
        .map_err(|error| error.to_string())?
        .clone();
    let path = canonicalize(path).map_err(|error| error.to_string())?;
    if !root.is_some_and(|root| path.starts_with(root)) {
        return Err("Path is outside the workspace.".into());
    }
    Ok(path)
}

#[tauri::command]
async fn exit_workspace(
    app: tauri::AppHandle,
    ptys: State<'_, PtyManager>,
    lang: State<'_, AppLanguage>,
) -> Result<(), String> {
    if !ptys.has_sessions()
        || app
            .dialog()
            .message(i18n::confirm_exit_workspace(lang.is_ja()))
            .buttons(MessageDialogButtons::OkCancel)
            .blocking_show()
    {
        app.exit(0);
    }
    Ok(())
}

#[tauri::command]
async fn normalize_terminal_drop_paths(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    #[cfg(windows)]
    let paths = paths
        .into_iter()
        .map(core::paths::normalize_drop_path)
        .collect();
    paths
}

#[tauri::command]
async fn confirm_terminal_close(
    app: tauri::AppHandle,
    ptys: State<'_, PtyManager>,
    lang: State<'_, AppLanguage>,
    session_id: String,
) -> Result<bool, String> {
    Ok(!ptys.has_session(&session_id)
        || app
            .dialog()
            .message(i18n::confirm_terminal_close(lang.is_ja()))
            .buttons(MessageDialogButtons::OkCancel)
            .blocking_show())
}

#[tauri::command]
async fn confirm_terminal_paste(app: tauri::AppHandle, preview: String) -> bool {
    let ja = app.state::<AppLanguage>().is_ja();
    app.dialog()
        .message(i18n::confirm_terminal_paste(ja, &preview))
        .buttons(MessageDialogButtons::OkCancel)
        .blocking_show()
}

#[tauri::command]
async fn open_http_url(url: String) -> Result<(), String> {
    let url = tauri::Url::parse(&url).map_err(|error| error.to_string())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("Only HTTP and HTTPS links can be opened.".into());
    }
    open::that_detached(url.as_str()).map_err(|error| error.to_string())
}

fn main() {
    // RL-12: コマンドライン引数に既存ディレクトリが渡された場合は、起動中インスタンスへ転送するか初期ワークスペースとして記録する
    let initial_dir = std::env::args_os().skip(1).find_map(|arg| {
        let candidate = PathBuf::from(arg);
        canonicalize(candidate).ok().filter(|path| path.is_dir())
    });
    if let Some(ref dir) = initial_dir {
        if core::instance_lock::try_forward_to_existing(dir) {
            return;
        }
    }
    tauri::Builder::default()
        .menu(desktop_menu::build)
        .on_menu_event(|app, event| desktop_menu::dispatch(app, event.id().as_ref()))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(Workspace::default())
        .manage(AppLanguage::default())
        .manage(InitialWorkspace(Mutex::new(initial_dir)))
        .manage(InstanceHandle::default())
        .manage(PtyManager::default())
        .manage(OutputFlows::default())
        .setup(|app| {
            // RL-12: 後続起動された sdedit <dir> からのフォルダーオープン要求を受け付ける
            let handle = app.handle().clone();
            if let Ok(server) = core::instance_lock::InstanceServer::start(move |path| {
                if let Some(window) = handle.get_webview_window("main") {
                    let _ = window.unminimize();
                    let _ = window.show();
                    let _ = window.set_focus();
                }
                let _ = handle.emit("workspace:open-external", path);
            }) {
                if let Ok(mut guard) = app.state::<InstanceHandle>().0.lock() {
                    *guard = Some(server);
                }
            }
            // RL-13: 前回のウィンドウ位置・サイズを現在のモニター範囲内に収まる場合のみ復元する
            if let (Some(window), Ok(config_dir)) =
                (app.get_webview_window("main"), app.path().app_config_dir())
            {
                if let Some(saved) = core::window_state::load_bounds(&config_dir) {
                    if let Ok(monitors) = window.available_monitors() {
                        let rects: Vec<_> = monitors
                            .into_iter()
                            .map(|monitor| core::window_state::MonitorRect {
                                x: monitor.position().x,
                                y: monitor.position().y,
                                width: monitor.size().width,
                                height: monitor.size().height,
                            })
                            .collect();
                        if let Some(fitted) = core::window_state::fit_to_monitors(saved, &rects) {
                            let _ = window
                                .set_size(tauri::PhysicalSize::new(fitted.width, fitted.height));
                            let _ = window
                                .set_position(tauri::PhysicalPosition::new(fitted.x, fitted.y));
                        }
                    }
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if !window.is_minimized().unwrap_or(false)
                    && !window.is_maximized().unwrap_or(false)
                {
                    if let (Ok(pos), Ok(size), Ok(config_dir)) = (
                        window.outer_position(),
                        window.outer_size(),
                        window.app_handle().path().app_config_dir(),
                    ) {
                        let _ = core::window_state::save_bounds(
                            &config_dir,
                            core::window_state::WindowBounds {
                                x: pos.x,
                                y: pos.y,
                                width: size.width,
                                height: size.height,
                            },
                        );
                    }
                }
                api.prevent_close();
                let _ = window.emit("workspace:close-requested", ());
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            log_client_error,
            set_display_language,
            take_initial_workspace,
            open_workspace,
            open_workspace_path,
            exit_workspace,
            fs_read_dir,
            fs_read_file,
            fs_read_image,
            resolve_terminal_file,
            fs_write_file,
            fs_create_dir,
            fs_rename,
            fs_copy,
            fs_reveal_in_os,
            fs_remove,
            fs_find_files,
            commands::search::search_text,
            commands::language::language_project,
            commands::git::git_status,
            commands::git::git_enable,
            commands::git::git_is_enabled,
            commands::git::git_list_trusted,
            commands::git::git_revoke_trust,
            commands::git::git_diff,
            commands::git::git_set_staged,
            commands::git::git_commit,
            commands::git::git_discard,
            commands::git::git_pick_comparison_file,
            commands::git::git_compare_files,
            confirm_document_close,
            confirm_document_reload,
            pick_document_copy,
            confirm_document_replace,
            confirm_terminal_paste,
            confirm_terminal_close,
            normalize_terminal_drop_paths,
            open_http_url,
            commands::notification::notify_terminal_background,
            pty_create,
            pty_write,
            pty_resize,
            pty_kill,
            pty_ack_output,
            pty_metadata
        ])
        .build(tauri::generate_context!())
        .expect("failed to build sdedit")
        .run(|app, event| match event {
            tauri::RunEvent::ExitRequested {
                code: None, api, ..
            } if app.get_webview_window("main").is_some() => {
                api.prevent_exit();
                let _ = app.emit("workspace:close-requested", ());
            }
            tauri::RunEvent::Exit => {
                app.state::<OutputFlows>().cancel_all();
                app.state::<PtyManager>().kill_all();
                if let Ok(mut instance) = app.state::<InstanceHandle>().0.lock() {
                    instance.take();
                }
                #[cfg(any(unix, windows))]
                if let Ok(mut control) = app.state::<Workspace>().3.lock() {
                    control.take();
                }
            }
            _ => {}
        });
}
