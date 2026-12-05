#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use crate::core::paths::canonicalize;
use serde::Serialize;
use std::{fs, path::PathBuf, sync::Mutex};
mod commands;
mod core;
mod desktop_menu;

use core::external_files::ExternalFiles;
use core::file_watcher::watch_workspace;
use core::i18n::{self, AppLanguage};
use core::open_request::{self, OpenRequest};

use commands::{files::*, pty::*};
use core::pty_manager::Foreground;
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
    app.state::<ExternalAccess>()
        .0
        .lock()
        .map_err(|error| error.to_string())?
        .revoke_all();
    app.state::<OutputFlows>().cancel_all();
    ptys.kill_all();
    app.state::<core::terminal_control::TerminalControl>()
        .clear_sessions();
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
    /// A local debug build, whose version is not synced from a release tag.
    debug: bool,
    os: &'static str,
    arch: &'static str,
    log_path: PathBuf,
}

fn app_log_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path().app_log_dir().map_err(|error| error.to_string())
}

/// 開いているフォルダーの外で、読み書きを許可しているファイル（CL3）
#[derive(Default)]
pub(crate) struct ExternalAccess(pub(crate) Mutex<ExternalFiles>);

/// コマンドラインで指定され、画面がまだ受け取っていない要求（起動時と、起動中に渡されたもの）
#[derive(Default)]
struct PendingOpens(Mutex<Vec<OpenRequest>>);

#[derive(Default)]
struct InstanceHandle(Mutex<Option<core::instance_lock::InstanceServer>>);

#[derive(Default)]
struct AppRecentFolders(Mutex<Vec<String>>);

#[derive(Default)]
struct AppMenuState(Mutex<desktop_menu::MenuState>);

fn rebuild_app_menu(
    app: &tauri::AppHandle,
    lang: &AppLanguage,
    recent: &AppRecentFolders,
    menu_state: &AppMenuState,
) -> Result<(), String> {
    let folders = recent.0.lock().map_err(|error| error.to_string())?.clone();
    let state = menu_state
        .0
        .lock()
        .map_err(|error| error.to_string())?
        .clone();
    let menu = desktop_menu::build_menu(app, lang.is_ja(), &folders, &state)
        .map_err(|error| error.to_string())?;
    app.set_menu(menu).map_err(|error| error.to_string())?;
    Ok(())
}

#[tauri::command]
fn take_open_requests(
    pending: State<'_, PendingOpens>,
    external: State<'_, ExternalAccess>,
) -> Result<Vec<OpenRequest>, String> {
    let requests = std::mem::take(&mut *pending.0.lock().map_err(|error| error.to_string())?);
    let mut external = external.0.lock().map_err(|error| error.to_string())?;
    for file in requests.iter().flat_map(|request| &request.files) {
        external.offer(&file.path);
    }
    Ok(requests)
}

#[tauri::command]
fn allow_external_file(external: State<'_, ExternalAccess>, path: PathBuf) -> Result<(), String> {
    external
        .0
        .lock()
        .map_err(|error| error.to_string())?
        .allow(&path)
}

#[tauri::command]
fn release_external_file(external: State<'_, ExternalAccess>, path: PathBuf) -> Result<(), String> {
    external
        .0
        .lock()
        .map_err(|error| error.to_string())?
        .release(&path);
    Ok(())
}

#[tauri::command]
fn get_app_info(app: tauri::AppHandle) -> Result<AppInfo, String> {
    let log_dir = app_log_dir(&app)?;
    Ok(AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        debug: cfg!(debug_assertions),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        log_path: core::error_log::log_file_path(&log_dir),
    })
}

#[cfg(target_os = "macos")]
fn command_context(app: &tauri::AppHandle) -> Result<(PathBuf, PathBuf), String> {
    let home = app.path().home_dir().map_err(|error| error.to_string())?;
    let executable = std::env::current_exe().map_err(|error| error.to_string())?;
    Ok((home, executable))
}

#[cfg(target_os = "macos")]
#[tauri::command]
fn sdedit_command_info(
    app: tauri::AppHandle,
) -> Result<core::command_installer::CommandInstallInfo, String> {
    let (home, executable) = command_context(&app)?;
    core::command_installer::info(&home, &executable)
}

#[cfg(target_os = "macos")]
#[tauri::command]
fn sdedit_command_install(app: tauri::AppHandle, target_id: String) -> Result<(), String> {
    let (home, executable) = command_context(&app)?;
    let path = core::command_installer::target(&target_id, &home)?;
    let content = core::command_installer::launcher_content(&executable)?;
    core::command_installer::install(&path, &content)
}

#[cfg(target_os = "macos")]
#[tauri::command]
fn sdedit_command_uninstall(app: tauri::AppHandle, target_id: String) -> Result<(), String> {
    let (home, executable) = command_context(&app)?;
    let path = core::command_installer::target(&target_id, &home)?;
    let content = core::command_installer::launcher_content(&executable)?;
    core::command_installer::uninstall(&path, &content)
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
async fn reveal_error_log(app: tauri::AppHandle) -> Result<(), String> {
    let log_dir = app_log_dir(&app)?;
    std::fs::create_dir_all(&log_dir).map_err(|error| error.to_string())?;
    let log_file = core::error_log::log_file_path(&log_dir);
    let target = if log_file.exists() { log_file } else { log_dir };
    #[cfg(target_os = "macos")]
    {
        let mut command = std::process::Command::new("/usr/bin/open");
        if target.is_file() {
            command.arg("-R");
        }
        command.arg(&target);
        command.spawn().map_err(|error| error.to_string())?;
        Ok(())
    }
    #[cfg(windows)]
    {
        let mut command = std::process::Command::new("explorer.exe");
        if target.is_dir() {
            command.arg(&target);
        } else {
            let mut arg = std::ffi::OsString::from("/select,");
            arg.push(&target);
            command.arg(arg);
        }
        command.spawn().map_err(|error| error.to_string())?;
        Ok(())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let directory = if target.is_dir() {
            target.as_path()
        } else {
            target.parent().unwrap_or(target.as_path())
        };
        open::that_detached(directory).map_err(|error| error.to_string())
    }
}

#[tauri::command]
fn set_display_language(
    app: tauri::AppHandle,
    lang: State<'_, AppLanguage>,
    recent: State<'_, AppRecentFolders>,
    menu_state: State<'_, AppMenuState>,
    language: String,
) -> Result<(), String> {
    lang.set(&language);
    rebuild_app_menu(&app, &lang, &recent, &menu_state)
}

#[tauri::command]
fn set_recent_folders(
    app: tauri::AppHandle,
    lang: State<'_, AppLanguage>,
    recent: State<'_, AppRecentFolders>,
    menu_state: State<'_, AppMenuState>,
    folders: Vec<String>,
) -> Result<(), String> {
    let trimmed: Vec<String> = folders
        .into_iter()
        .filter(|path| !path.trim().is_empty())
        .take(desktop_menu::MAX_RECENT_FOLDERS)
        .collect();
    *recent.0.lock().map_err(|error| error.to_string())? = trimmed;
    rebuild_app_menu(&app, &lang, &recent, &menu_state)
}

#[tauri::command]
fn set_menu_state(
    app: tauri::AppHandle,
    lang: State<'_, AppLanguage>,
    recent: State<'_, AppRecentFolders>,
    menu_state: State<'_, AppMenuState>,
    state: desktop_menu::MenuState,
) -> Result<(), String> {
    {
        let mut guard = menu_state.0.lock().map_err(|error| error.to_string())?;
        if *guard == state {
            return Ok(());
        }
        *guard = state;
    }
    rebuild_app_menu(&app, &lang, &recent, &menu_state)
}

#[tauri::command]
fn set_terminal_control_enabled(
    control: State<'_, core::terminal_control::TerminalControl>,
    enabled: bool,
) {
    control.set_enabled(enabled);
}

#[tauri::command]
fn set_terminal_allow_enter(
    control: State<'_, core::terminal_control::TerminalControl>,
    session_id: String,
    allow: bool,
) {
    control.set_enter_allowed(&session_id, allow);
}

#[tauri::command]
fn set_terminal_title(
    control: State<'_, core::terminal_control::TerminalControl>,
    session_id: String,
    title: String,
    is_custom: bool,
) {
    control.set_title(&session_id, &title, is_custom);
}

#[tauri::command]
fn set_terminal_status(
    control: State<'_, core::terminal_control::TerminalControl>,
    session_id: String,
    state: String,
) {
    control.set_status(&session_id, &state);
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ForegroundEvent {
    session_id: String,
    #[serde(flatten)]
    foreground: Foreground,
}

/// AG-15: 端末の前面のプロセスが変化した時に画面へ知らせる（macOS／Linux）。表示中かどうかに依存しない
fn watch_terminal_foregrounds(app: tauri::AppHandle) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("sdedit-foreground".into())
        .spawn(move || {
            let mut previous = std::collections::HashMap::new();
            loop {
                std::thread::sleep(std::time::Duration::from_millis(500));
                let current: std::collections::HashMap<_, _> = app
                    .state::<PtyManager>()
                    .foregrounds()
                    .into_iter()
                    .collect();
                for (session_id, foreground) in &current {
                    if previous.get(session_id) != Some(foreground) {
                        let _ = app.emit(
                            "pty:foreground",
                            ForegroundEvent {
                                session_id: session_id.clone(),
                                foreground: *foreground,
                            },
                        );
                    }
                }
                previous = current;
            }
        })?;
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
fn emit_control_audit(
    app: &tauri::AppHandle,
    action: &str,
    sender: Option<&str>,
    target: Option<&str>,
    enter: bool,
    outcome: &str,
) {
    let _ = app.emit(
        "control:audit-log",
        serde_json::json!({
            "action": action,
            "sender": sender.unwrap_or("unknown"),
            "target": target.unwrap_or("-"),
            "enter": enter,
            "outcome": outcome,
        }),
    );
}

#[cfg(any(unix, windows))]
fn verify_control_origin(
    app: &tauri::AppHandle,
    peer_pid: Option<u32>,
) -> Result<Option<String>, String> {
    let control = app.state::<core::terminal_control::TerminalControl>();
    if !control.is_enabled() {
        return Err("Inter-terminal control is disabled in Settings.".into());
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        let sessions = app.state::<PtyManager>().active_session_pids();
        let sender = core::terminal_control::resolve_sender_session(peer_pid, &sessions)
            .ok_or_else(|| {
                "Only processes running inside an sdedit terminal may run this command.".to_owned()
            })?;
        Ok(Some(sender))
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = peer_pid;
        Ok(None)
    }
}

#[cfg(any(unix, windows))]
fn start_control(
    app: &tauri::AppHandle,
    root: &std::path::Path,
) -> Result<core::control_server::ControlServer, String> {
    use sdedit_control::{Request, Response};
    let app = app.clone();
    let root = root.to_path_buf();
    core::control_server::ControlServer::start(move |request, peer_pid| {
        let workspace = app.state::<Workspace>();
        let Ok(current) = workspace.0.lock() else {
            return Response::err("Failed to lock workspace state.");
        };
        if current.as_ref() != Some(&root) {
            return Response::err("The workspace has changed.");
        }
        drop(current);
        match request {
            Request::Ping => Response::ok(),
            Request::List => {
                if let Err(error) = verify_control_origin(&app, peer_pid) {
                    return Response::err(error);
                }
                let active = app.state::<PtyManager>().active_session_ids();
                let terminals = app
                    .state::<core::terminal_control::TerminalControl>()
                    .list_terminals(&active);
                Response {
                    error: None,
                    pane: None,
                    terminals: Some(terminals),
                    status: None,
                }
            }
            Request::Status { pane } => {
                let sender = match verify_control_origin(&app, peer_pid) {
                    Ok(sender) => sender,
                    Err(error) => return Response::err(error),
                };
                let target_id = match pane.or(sender) {
                    Some(id) => id,
                    None => return Response::err("Specify a pane ID."),
                };
                let active = app.state::<PtyManager>().active_session_ids();
                match app
                    .state::<core::terminal_control::TerminalControl>()
                    .get_status(&active, &target_id)
                {
                    Ok(summary) => Response {
                        error: None,
                        pane: None,
                        terminals: None,
                        status: Some(summary),
                    },
                    Err(error) => Response::err(error),
                }
            }
            Request::Split {
                pane,
                direction,
                cwd,
                launch,
            } => {
                let sender = match verify_control_origin(&app, peer_pid) {
                    Ok(sender) => sender,
                    Err(error) => {
                        emit_control_audit(&app, "split", None, Some(&pane), false, &format!("denied: {error}"));
                        return Response::err(error);
                    }
                };
                if !app.state::<PtyManager>().has_session(&pane) {
                    let msg = "Terminal session has ended or does not exist.";
                    emit_control_audit(&app, "split", sender.as_deref(), Some(&pane), false, msg);
                    return Response::err(msg);
                }
                let cwd = match canonicalize(cwd) {
                    Ok(path) => path,
                    Err(error) => return Response::err(error.to_string()),
                };
                if !cwd.starts_with(&root) || !cwd.is_dir() {
                    let msg = "Select a working directory inside the workspace.";
                    emit_control_audit(&app, "split", sender.as_deref(), Some(&pane), false, msg);
                    return Response::err(msg);
                }
                let new_pane = core::terminal_control::generate_session_id();
                match app.emit(
                    "control:action",
                    serde_json::json!({
                        "action": "split",
                        "root": root,
                        "pane": pane,
                        "newPane": new_pane,
                        "direction": direction,
                        "cwd": cwd,
                        "launch": launch,
                    }),
                ) {
                    Ok(()) => {
                        emit_control_audit(&app, "split", sender.as_deref(), Some(&new_pane), false, "ok");
                        Response {
                            error: None,
                            pane: Some(new_pane),
                            terminals: None,
                            status: None,
                        }
                    }
                    Err(error) => Response::err(error.to_string()),
                }
            }
            Request::Notify {
                pane,
                kind,
                message,
            } => {
                if !app.state::<PtyManager>().has_session(&pane) {
                    return Response::err("Terminal session has ended or does not exist.");
                }
                let message: String = message
                    .chars()
                    .filter(|char| !char.is_control())
                    .take(300)
                    .collect();
                match app.emit(
                    "control:terminal-notify",
                    serde_json::json!({
                        "pane": pane, "kind": kind, "message": message,
                    }),
                ) {
                    Ok(()) => Response::ok(),
                    Err(error) => Response::err(error.to_string()),
                }
            }
            Request::Send {
                pane,
                to,
                text,
                enter,
            } => {
                let sender = match verify_control_origin(&app, peer_pid) {
                    Ok(sender) => sender,
                    Err(error) => {
                        emit_control_audit(&app, "send", None, pane.as_deref().or(to.as_deref()), enter, &format!("denied: {error}"));
                        return Response::err(error);
                    }
                };
                if text.is_empty() || text.chars().any(char::is_control) {
                    let msg = "Send expects nonempty, single-line printable text.";
                    emit_control_audit(&app, "send", sender.as_deref(), pane.as_deref().or(to.as_deref()), enter, msg);
                    return Response::err(msg);
                }
                let active = app.state::<PtyManager>().active_session_ids();
                let control = app.state::<core::terminal_control::TerminalControl>();
                let target_pane = match (pane, to) {
                    (Some(id), None) => id,
                    (None, Some(title)) => match control.resolve_by_title(&active, &title) {
                        Ok(id) => id,
                        Err(error) => {
                            emit_control_audit(&app, "send", sender.as_deref(), Some(&title), enter, &error);
                            return Response::err(error);
                        }
                    },
                    _ => return Response::err("Specify either a pane ID or --to TITLE."),
                };
                if !app.state::<PtyManager>().has_session(&target_pane) {
                    let msg = "Terminal session has ended or does not exist.";
                    emit_control_audit(&app, "send", sender.as_deref(), Some(&target_pane), enter, msg);
                    return Response::err(msg);
                }
                if enter && !control.is_enter_allowed(&target_pane) {
                    let msg = "Enter submission is not allowed for the target terminal. Enable it from the terminal's context menu.";
                    emit_control_audit(&app, "send", sender.as_deref(), Some(&target_pane), true, "denied: enter not allowed");
                    return Response::err(msg);
                }
                match app.emit(
                    "control:terminal-send",
                    serde_json::json!({ "pane": target_pane, "text": text, "enter": enter }),
                ) {
                    Ok(()) => {
                        control.accept_send(&target_pane, enter);
                        emit_control_audit(&app, "send", sender.as_deref(), Some(&target_pane), enter, "ok");
                        Response::ok()
                    }
                    Err(error) => Response::err(error.to_string()),
                }
            }
            Request::Open {
                pane,
                path,
                line,
                column,
            } => {
                if pane
                    .as_ref()
                    .is_some_and(|id| !app.state::<PtyManager>().has_session(id))
                {
                    return Response::err("Terminal session has ended or does not exist.");
                }
                if !path.is_absolute() {
                    return Response::err("Expected an absolute file path.");
                }
                let path = match canonicalize(path) {
                    Ok(path) => path,
                    Err(error) => return Response::err(error.to_string()),
                };
                if !path.starts_with(&root) || !path.is_file() {
                    return Response::err("Select a file inside the workspace.");
                }
                if line == Some(0) || column == Some(0) {
                    return Response::err("Line and column start at 1.");
                }
                match app.emit(
                    "control:action",
                    serde_json::json!({
                        "action": "open", "root": root, "path": path, "pane": pane,
                        "line": line.unwrap_or(1), "column": column.unwrap_or(1),
                    }),
                ) {
                    Ok(()) => Response::ok(),
                    Err(error) => Response::err(error.to_string()),
                }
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
async fn confirm_workset_close(
    app: tauri::AppHandle,
    name: String,
    tab_count: usize,
    pinned_count: usize,
) -> bool {
    let ja = app.state::<AppLanguage>().is_ja();
    app.dialog()
        .message(i18n::confirm_workset_close(
            ja,
            &name,
            tab_count,
            pinned_count,
        ))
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
    // RL-12、RL-17: コマンドラインでパスが指定された場合は、起動中のアプリへ渡すか、起動後に開く
    let cwd = std::env::current_dir().unwrap_or_default();
    let initial = open_request::parse_args(std::env::args_os().skip(1), &cwd);
    if !initial.is_empty() && core::instance_lock::try_forward_to_existing(&initial) {
        return;
    }
    let initial: Vec<_> = Some(initial)
        .filter(|request| !request.is_empty())
        .into_iter()
        .collect();
    tauri::Builder::default()
        .menu(desktop_menu::build)
        .on_menu_event(|app, event| desktop_menu::dispatch(app, event.id().as_ref()))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(Workspace::default())
        .manage(AppLanguage::default())
        .manage(AppRecentFolders::default())
        .manage(AppMenuState::default())
        .manage(PendingOpens(Mutex::new(initial)))
        .manage(ExternalAccess::default())
        .manage(InstanceHandle::default())
        .manage(PtyManager::default())
        .manage(core::terminal_control::TerminalControl::default())
        .manage(OutputFlows::default())
        .setup(|app| {
            watch_terminal_foregrounds(app.handle().clone())?;
            // RL-12、RL-17: 後続起動された sdedit <パス> からの要求を受け付ける
            let handle = app.handle().clone();
            if let Ok(server) = core::instance_lock::InstanceServer::start(move |request| {
                if let Some(window) = handle.get_webview_window("main") {
                    let _ = window.unminimize();
                    let _ = window.show();
                    let _ = window.set_focus();
                }
                if let Ok(mut pending) = handle.state::<PendingOpens>().0.lock() {
                    pending.push(request);
                }
                let _ = handle.emit("workspace:open-external", ());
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
            #[cfg(target_os = "macos")]
            sdedit_command_info,
            #[cfg(target_os = "macos")]
            sdedit_command_install,
            #[cfg(target_os = "macos")]
            sdedit_command_uninstall,
            log_client_error,
            reveal_error_log,
            set_display_language,
            set_recent_folders,
            set_menu_state,
            set_terminal_control_enabled,
            set_terminal_allow_enter,
            set_terminal_title,
            set_terminal_status,
            take_open_requests,
            allow_external_file,
            release_external_file,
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
            fs_copy_to,
            fs_reveal_in_os,
            fs_remove,
            fs_find_files,
            commands::search::search_text,
            commands::skills::agent_skill_status,
            commands::skills::agent_skill_install,
            commands::language::language_project,
            commands::git::git_status,
            commands::git::git_enable,
            commands::git::git_is_enabled,
            commands::git::git_list_trusted,
            commands::git::git_revoke_trust,
            commands::git::git_diff,
            commands::git::git_head_content,
            commands::git::git_set_staged,
            commands::git::git_set_all_staged,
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
            confirm_workset_close,
            normalize_terminal_drop_paths,
            open_http_url,
            commands::notification::notify_terminal_background,
            pty_create,
            pty_write,
            pty_resize,
            pty_kill,
            pty_send_enter,
            pty_foreground,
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
