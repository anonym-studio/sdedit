#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use crate::core::paths::canonicalize;
use serde::Serialize;
use std::{fs, path::PathBuf, sync::Mutex};
mod commands;
use sdedit_core as core;
mod desktop_menu;
mod windows;
mod workspaces;

use core::file_watcher::{watch_workspace, Notice};
use core::i18n::{self, AppLanguage};
use core::open_request::{self, OpenRequest};

use commands::{files::*, pty::*};
use core::pty_manager::Foreground;
use tauri::{Emitter, Manager, State};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
use workspaces::{Current, Workspaces, MAIN_WINDOW};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FileNode {
    name: String,
    path: PathBuf,
    is_directory: bool,
}

fn activate_workspace(
    app: &tauri::AppHandle,
    workspace: &Current,
    lang: &State<'_, AppLanguage>,
    root: PathBuf,
) -> Result<Option<PathBuf>, String> {
    if !root.is_dir() {
        return Err("Selected folder does not exist.".into());
    }
    // 同じフォルダーは2つのウィンドウで開かず、既存のウィンドウを前に出す
    if let Some(other) = app
        .state::<Workspaces>()
        .other_window_with(&root, &workspace.label)
    {
        windows::focus(app, &other);
        return Ok(None);
    }
    if workspace.ptys.has_sessions()
        && !app
            .dialog()
            .message(i18n::confirm_switch_workspace(lang.is_ja()))
            .buttons(MessageDialogButtons::OkCancel)
            .blocking_show()
    {
        return Ok(None);
    }
    let watcher = watch_workspace(&root, forward_changes(app.clone(), workspace.label.clone()))?;
    #[cfg(any(unix, windows))]
    let control = start_control(app, &workspace.label, &root)?;
    let mut active_root = workspace.root.lock().map_err(|error| error.to_string())?;
    let mut active_watcher = workspace
        .watcher
        .lock()
        .map_err(|error| error.to_string())?;
    let mut git_trust = workspace
        .git_trust
        .lock()
        .map_err(|error| error.to_string())?;
    *git_trust = None;
    workspace
        .external
        .lock()
        .map_err(|error| error.to_string())?
        .revoke_all();
    workspace.git_sync.abandon();
    workspace.flows.cancel_all();
    workspace.ptys.kill_all();
    workspace.terminals.clear_sessions();
    workspace
        .languages
        .open_folder(commands::language_server::folder(
            app,
            &workspace.label,
            &root,
        ));
    *active_root = Some(root.clone());
    *active_watcher = Some(watcher);
    #[cfg(any(unix, windows))]
    {
        *workspace
            .control
            .lock()
            .map_err(|error| error.to_string())? = Some(control);
    }
    windows::set_title(app, &workspace.label, &root);
    // 保存で読むロックを先に放す
    drop((active_root, active_watcher, git_trust));
    windows::schedule_session_save(app);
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

#[derive(Default)]
struct InstanceHandle(Mutex<Option<core::instance_lock::InstanceServer>>);

#[derive(Default)]
struct AppRecentFolders(Mutex<Vec<String>>);

#[tauri::command]
fn take_open_requests(workspace: Current) -> Result<Vec<OpenRequest>, String> {
    let requests = std::mem::take(
        &mut *workspace
            .pending
            .lock()
            .map_err(|error| error.to_string())?,
    );
    let mut external = workspace
        .external
        .lock()
        .map_err(|error| error.to_string())?;
    for file in requests.iter().flat_map(|request| &request.files) {
        external.offer(&file.path);
    }
    Ok(requests)
}

#[tauri::command]
fn allow_external_file(workspace: Current, path: PathBuf) -> Result<(), String> {
    workspace
        .external
        .lock()
        .map_err(|error| error.to_string())?
        .allow(&path)
}

#[tauri::command]
fn release_external_file(workspace: Current, path: PathBuf) -> Result<(), String> {
    workspace
        .external
        .lock()
        .map_err(|error| error.to_string())?
        .release(&path);
    Ok(())
}

#[tauri::command]
async fn new_window(app: tauri::AppHandle) -> Result<(), String> {
    windows::open_window(&app, None).map(|_| ())
}

/// 直前にこのウィンドウへドロップされたパスを開く。パスは画面から受け取らない
#[tauri::command]
async fn open_dropped_paths(app: tauri::AppHandle, workspace: Current) -> Result<(), String> {
    let paths = std::mem::take(
        &mut *workspace
            .dropped
            .lock()
            .map_err(|error| error.to_string())?,
    );
    let request = open_request::from_dropped(paths);
    if request.is_empty() {
        return Ok(());
    }
    // 含むウィンドウがないファイルは、ドロップしたウィンドウで開く
    app.state::<Workspaces>().focus(&workspace.label);
    windows::deliver(&app, request)
}

#[tauri::command]
fn set_restore_windows(app: tauri::AppHandle, workspaces: State<'_, Workspaces>, enabled: bool) {
    workspaces.set_restore(enabled);
    windows::schedule_session_save(&app);
}

/// 選んだフォルダーを、このウィンドウを変えずに開く
#[tauri::command]
async fn open_folder_in_new_window(app: tauri::AppHandle) -> Result<(), String> {
    let Some(folder) = app.dialog().file().blocking_pick_folder() else {
        return Ok(());
    };
    let root = folder
        .into_path()
        .and_then(|path| canonicalize(path).map_err(Into::into))
        .map_err(|error| error.to_string())?;
    windows::deliver(
        &app,
        OpenRequest {
            folder: Some(root),
            ..OpenRequest::default()
        },
    )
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
    language: String,
) -> Result<(), String> {
    lang.set(&language);
    windows::rebuild_menu(&app)
}

#[tauri::command]
fn set_recent_folders(
    app: tauri::AppHandle,
    recent: State<'_, AppRecentFolders>,
    folders: Vec<String>,
) -> Result<(), String> {
    let trimmed: Vec<String> = folders
        .into_iter()
        .filter(|path| !path.trim().is_empty())
        .take(desktop_menu::MAX_RECENT_FOLDERS)
        .collect();
    *recent.0.lock().map_err(|error| error.to_string())? = trimmed;
    windows::rebuild_menu(&app)
}

#[tauri::command]
fn set_menu_state(
    app: tauri::AppHandle,
    workspace: Current,
    state: desktop_menu::MenuState,
) -> Result<(), String> {
    {
        let mut guard = workspace.menu.lock().map_err(|error| error.to_string())?;
        if *guard == state {
            return Ok(());
        }
        *guard = state;
    }
    // メニューは、最後に使ったウィンドウの状態を表示する
    let front = app.state::<Workspaces>().front();
    if front.is_some_and(|(label, _)| label == workspace.label) {
        windows::rebuild_menu(&app)?;
    }
    Ok(())
}

#[tauri::command]
fn set_terminal_control_enabled(workspaces: State<'_, Workspaces>, enabled: bool) {
    workspaces.set_control_enabled(enabled);
}

#[tauri::command]
fn set_terminal_allow_enter(workspace: Current, session_id: String, allow: bool) {
    workspace.terminals.set_enter_allowed(&session_id, allow);
}

#[tauri::command]
fn set_terminal_title(workspace: Current, session_id: String, title: String, is_custom: bool) {
    workspace
        .terminals
        .set_title(&session_id, &title, is_custom);
}

#[tauri::command]
fn set_terminal_status(workspace: Current, session_id: String, state: String) {
    workspace.terminals.set_status(&session_id, &state);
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
                let mut current = std::collections::HashMap::new();
                for (label, workspace) in app.state::<Workspaces>().all() {
                    for (session_id, foreground) in workspace.ptys.foregrounds() {
                        let key = (label.clone(), session_id);
                        if previous.get(&key) != Some(&foreground) {
                            let _ = app.emit_to(
                                label.as_str(),
                                "pty:foreground",
                                ForegroundEvent {
                                    session_id: key.1.clone(),
                                    foreground,
                                },
                            );
                        }
                        current.insert(key, foreground);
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
    workspace: Current,
    lang: State<'_, AppLanguage>,
) -> Result<Option<PathBuf>, String> {
    let Some(folder) = app.dialog().file().blocking_pick_folder() else {
        return Ok(None);
    };
    let root = folder
        .into_path()
        .and_then(|path| canonicalize(path).map_err(Into::into))
        .map_err(|error| error.to_string())?;
    activate_workspace(&app, &workspace, &lang, root)
}

#[tauri::command]
async fn open_workspace_path(
    app: tauri::AppHandle,
    workspace: Current,
    lang: State<'_, AppLanguage>,
    path: PathBuf,
) -> Result<Option<PathBuf>, String> {
    let root = canonicalize(path).map_err(|error| error.to_string())?;
    activate_workspace(&app, &workspace, &lang, root)
}

#[cfg(any(unix, windows))]
fn emit_control_audit(
    app: &tauri::AppHandle,
    label: &str,
    action: &str,
    sender: Option<&str>,
    target: Option<&str>,
    enter: bool,
    outcome: &str,
) {
    let _ = app.emit_to(
        label,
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
    workspace: &workspaces::Workspace,
    peer_pid: Option<u32>,
) -> Result<Option<String>, String> {
    if !workspace.terminals.is_enabled() {
        return Err("Inter-terminal control is disabled in Settings.".into());
    }
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        let sessions = workspace.ptys.active_session_pids();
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

/// 制御ソケットは1つのウィンドウに対応し、そのウィンドウの端末だけを扱う
/// 監視の通知を、そのウィンドウと言語サーバーに伝える。
fn forward_changes(app: tauri::AppHandle, window: String) -> impl Fn(Notice) + Send + 'static {
    move |notice| match notice {
        Notice::Files(files) => {
            // 言語サーバーに、ディスクの変更を伝える（LS2）
            if let Some(workspace) = app.state::<Workspaces>().get(&window) {
                workspace.languages.files_changed(
                    &files.paths,
                    files.kind == "create",
                    files.kind == "rescan",
                );
            }
            let _ = app.emit_to(window.as_str(), "fs:changed", files);
        }
        Notice::Git(root) => {
            let _ = app.emit_to(window.as_str(), "git:changed", &root);
        }
    }
}

#[cfg(any(unix, windows))]
fn start_control(
    app: &tauri::AppHandle,
    label: &str,
    root: &std::path::Path,
) -> Result<core::control_server::ControlServer, String> {
    use sdedit_control::{Request, Response};
    let app = app.clone();
    let label = label.to_owned();
    let root = root.to_path_buf();
    core::control_server::ControlServer::start(move |request, peer_pid| {
        let Some(workspace) = app.state::<Workspaces>().get(&label) else {
            return Response::err("The window has been closed.");
        };
        let Ok(current) = workspace.root.lock() else {
            return Response::err("Failed to lock workspace state.");
        };
        if current.as_ref() != Some(&root) {
            return Response::err("The workspace has changed.");
        }
        drop(current);
        match request {
            Request::Ping => Response::ok(),
            Request::List => {
                if let Err(error) = verify_control_origin(&workspace, peer_pid) {
                    return Response::err(error);
                }
                let active = workspace.ptys.active_session_ids();
                let terminals = workspace.terminals.list_terminals(&active);
                Response {
                    error: None,
                    pane: None,
                    terminals: Some(terminals),
                    status: None,
                }
            }
            Request::Status { pane } => {
                let sender = match verify_control_origin(&workspace, peer_pid) {
                    Ok(sender) => sender,
                    Err(error) => return Response::err(error),
                };
                let target_id = match pane.or(sender) {
                    Some(id) => id,
                    None => return Response::err("Specify a pane ID."),
                };
                let active = workspace.ptys.active_session_ids();
                match workspace.terminals.get_status(&active, &target_id)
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
                let sender = match verify_control_origin(&workspace, peer_pid) {
                    Ok(sender) => sender,
                    Err(error) => {
                        emit_control_audit(&app, &label, "split", None, Some(&pane), false, &format!("denied: {error}"));
                        return Response::err(error);
                    }
                };
                if !workspace.ptys.has_session(&pane) {
                    let msg = "Terminal session has ended or does not exist.";
                    emit_control_audit(&app, &label, "split", sender.as_deref(), Some(&pane), false, msg);
                    return Response::err(msg);
                }
                let cwd = match canonicalize(cwd) {
                    Ok(path) => path,
                    Err(error) => return Response::err(error.to_string()),
                };
                if !cwd.starts_with(&root) || !cwd.is_dir() {
                    let msg = "Select a working directory inside the workspace.";
                    emit_control_audit(&app, &label, "split", sender.as_deref(), Some(&pane), false, msg);
                    return Response::err(msg);
                }
                let new_pane = core::terminal_control::generate_session_id();
                match app.emit_to(
                    label.as_str(),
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
                        emit_control_audit(&app, &label, "split", sender.as_deref(), Some(&new_pane), false, "ok");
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
                if !workspace.ptys.has_session(&pane) {
                    return Response::err("Terminal session has ended or does not exist.");
                }
                let message: String = message
                    .chars()
                    .filter(|char| !char.is_control())
                    .take(300)
                    .collect();
                match app.emit_to(
                    label.as_str(),
                    "control:terminal-notify",
                    serde_json::json!({
                        "pane": pane, "kind": kind, "message": message,
                    }),
                ) {
                    Ok(()) => Response::ok(),
                    Err(error) => Response::err(error.to_string()),
                }
            }
            Request::Usage {
                pane,
                five_hour,
                seven_day,
            } => {
                if !workspace.ptys.has_session(&pane) {
                    return Response::err("Terminal session has ended or does not exist.");
                }
                let value = |window: Option<sdedit_control::UsageWindow>| {
                    window.map(|window| (window.used_percent, window.resets_at))
                };
                app.state::<core::usage::Usage>()
                    .report_claude(value(five_hour), value(seven_day));
                Response::ok()
            }
            Request::Send {
                pane,
                to,
                text,
                enter,
            } => {
                let sender = match verify_control_origin(&workspace, peer_pid) {
                    Ok(sender) => sender,
                    Err(error) => {
                        emit_control_audit(&app, &label, "send", None, pane.as_deref().or(to.as_deref()), enter, &format!("denied: {error}"));
                        return Response::err(error);
                    }
                };
                if text.is_empty() || text.chars().any(char::is_control) {
                    let msg = "Send expects nonempty, single-line printable text.";
                    emit_control_audit(&app, &label, "send", sender.as_deref(), pane.as_deref().or(to.as_deref()), enter, msg);
                    return Response::err(msg);
                }
                let active = workspace.ptys.active_session_ids();
                let control = &workspace.terminals;
                let target_pane = match (pane, to) {
                    (Some(id), None) => id,
                    (None, Some(title)) => match control.resolve_by_title(&active, &title) {
                        Ok(id) => id,
                        Err(error) => {
                            emit_control_audit(&app, &label, "send", sender.as_deref(), Some(&title), enter, &error);
                            return Response::err(error);
                        }
                    },
                    _ => return Response::err("Specify either a pane ID or --to TITLE."),
                };
                if !workspace.ptys.has_session(&target_pane) {
                    let msg = "Terminal session has ended or does not exist.";
                    emit_control_audit(&app, &label, "send", sender.as_deref(), Some(&target_pane), enter, msg);
                    return Response::err(msg);
                }
                if enter && !control.is_enter_allowed(&target_pane) {
                    let msg = "Enter submission is not allowed for the target terminal. Enable it from the terminal's context menu.";
                    emit_control_audit(&app, &label, "send", sender.as_deref(), Some(&target_pane), true, "denied: enter not allowed");
                    return Response::err(msg);
                }
                match app.emit_to(
                    label.as_str(),
                    "control:terminal-send",
                    serde_json::json!({ "pane": target_pane, "text": text, "enter": enter }),
                ) {
                    Ok(()) => {
                        control.accept_send(&target_pane, enter);
                        emit_control_audit(&app, &label, "send", sender.as_deref(), Some(&target_pane), enter, "ok");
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
                    .is_some_and(|id| !workspace.ptys.has_session(id))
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
                match app.emit_to(
                    label.as_str(),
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
    workspace: Current,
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

fn workspace_path(workspace: &workspaces::Workspace, path: PathBuf) -> Result<PathBuf, String> {
    let root = workspace
        .root
        .lock()
        .map_err(|error| error.to_string())?
        .clone();
    let path = canonicalize(path).map_err(|error| error.to_string())?;
    if !root.is_some_and(|root| path.starts_with(root)) {
        return Err("Path is outside the workspace.".into());
    }
    Ok(path)
}

/// このウィンドウを閉じる。最後のウィンドウか、終了の確認中の場合はアプリを終了する
#[tauri::command]
async fn exit_workspace(
    app: tauri::AppHandle,
    workspace: Current,
    lang: State<'_, AppLanguage>,
) -> Result<(), String> {
    let last = app.state::<Workspaces>().count() <= 1;
    let message = if last {
        i18n::confirm_exit_workspace(lang.is_ja())
    } else {
        i18n::confirm_close_window(lang.is_ja())
    };
    if !workspace.ptys.has_sessions()
        || app
            .dialog()
            .message(message)
            .buttons(MessageDialogButtons::OkCancel)
            .blocking_show()
    {
        windows::close_accepted(&app, &workspace.label)
    } else {
        app.state::<Workspaces>().cancel_quit();
        Ok(())
    }
}

/// 画面の確認で閉じるのをやめた
#[tauri::command]
fn cancel_window_close(workspaces: State<'_, Workspaces>) {
    workspaces.cancel_quit();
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
    workspace: Current,
    lang: State<'_, AppLanguage>,
    session_id: String,
) -> Result<bool, String> {
    Ok(!workspace.ptys.has_session(&session_id)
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
    // 起動中のアプリがあれば指定を渡して終了する。指定がなければ新しいウィンドウになる
    if core::instance_lock::try_forward_to_existing(&initial) {
        return;
    }
    let workspaces = Workspaces::default();
    let first = workspaces.insert(MAIN_WINDOW);
    // SE1: 指定のない起動だけ、前回のウィンドウを開き直す
    let reopen = initial.is_empty();
    if !initial.is_empty() {
        if let Ok(mut pending) = first.pending.lock() {
            pending.push(initial);
        }
    }
    tauri::Builder::default()
        .menu(desktop_menu::build)
        .on_menu_event(|app, event| desktop_menu::dispatch(app, event.id().as_ref()))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .manage(workspaces)
        .manage(AppLanguage::default())
        .manage(AppRecentFolders::default())
        .manage(InstanceHandle::default())
        .setup(move |app| {
            app.manage(commands::usage::create(app.handle()));
            watch_terminal_foregrounds(app.handle().clone())?;
            // RL-12、RL-17: 後続起動された sdedit <パス> からの要求を受け付ける
            let handle = app.handle().clone();
            if let Ok(server) = core::instance_lock::InstanceServer::start(move |request| {
                let app = handle.clone();
                // ウィンドウの作成を伴うため、メインスレッドの外で処理する
                std::thread::spawn(move || {
                    if let Err(error) = windows::deliver(&app, request) {
                        eprintln!("failed to open the request: {error}");
                    }
                });
            }) {
                if let Ok(mut guard) = app.state::<InstanceHandle>().0.lock() {
                    *guard = Some(server);
                }
            }
            // RL-13: 前回のウィンドウ位置・サイズを現在のモニター範囲内に収まる場合のみ復元する
            if let (Some(window), Ok(config_dir)) = (
                app.get_webview_window(MAIN_WINDOW),
                app.path().app_config_dir(),
            ) {
                if let Some(saved) = core::window_state::load_bounds(&config_dir) {
                    windows::place(&window, saved);
                }
            }
            if let Ok(config_dir) = app.path().app_config_dir() {
                let session = core::session::load(&config_dir);
                app.state::<Workspaces>().set_restore(session.restore);
                if reopen {
                    if let Err(error) = windows::restore_session(app.handle(), session.restorable())
                    {
                        eprintln!("failed to reopen windows: {error}");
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
                window.app_handle().state::<Workspaces>().cancel_quit();
                windows::request_close(window.app_handle(), window.label());
            }
            if matches!(
                event,
                tauri::WindowEvent::Moved(_)
                    | tauri::WindowEvent::Resized(_)
                    | tauri::WindowEvent::Focused(_)
            ) {
                windows::schedule_session_save(window.app_handle());
            }
            if let tauri::WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) = event {
                let workspaces = window.app_handle().state::<Workspaces>();
                if let Some(workspace) = workspaces.get(window.label()) {
                    if let Ok(mut dropped) = workspace.dropped.lock() {
                        dropped.clone_from(paths);
                    }
                }
            }
            if let tauri::WindowEvent::Focused(true) = event {
                let app = window.app_handle();
                app.state::<Workspaces>().focus(window.label());
                let _ = windows::rebuild_menu(app);
            }
            if let tauri::WindowEvent::Destroyed = event {
                if let Some(workspace) = window
                    .app_handle()
                    .state::<Workspaces>()
                    .remove(window.label())
                {
                    workspace.shutdown();
                }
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
            new_window,
            set_restore_windows,
            open_dropped_paths,
            open_folder_in_new_window,
            exit_workspace,
            cancel_window_close,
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
            fs_remove_many,
            fs_find_files,
            commands::search::search_text,
            commands::skills::agent_skill_status,
            commands::skills::agent_skill_install,
            commands::language::language_project,
            commands::language_server::lsp_configure,
            commands::language_server::lsp_statuses,
            commands::language_server::lsp_sync,
            commands::language_server::lsp_save,
            commands::language_server::lsp_close,
            commands::language_server::lsp_request,
            commands::language_server::lsp_enable,
            commands::language_server::lsp_restart,
            commands::language_server::lsp_list_trusted,
            commands::language_server::lsp_revoke_trust,
            commands::usage::usage_configure,
            commands::usage::usage_snapshot,
            commands::usage::usage_refresh,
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
            commands::git::git_branches,
            commands::git::git_create_branch,
            commands::git::git_switch_branch,
            commands::git::git_sync,
            commands::git::git_cancel_sync,
            commands::git::git_log,
            commands::git::git_commit_details,
            commands::git::git_commit_patch,
            commands::git::git_blame,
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
            } if app.state::<Workspaces>().count() > 0 => {
                api.prevent_exit();
                windows::request_quit(app);
            }
            tauri::RunEvent::Exit => {
                let open = app.state::<Workspaces>().all();
                std::thread::scope(|scope| {
                    scope.spawn(|| app.state::<core::usage::Usage>().shutdown());
                    for (_, workspace) in &open {
                        scope.spawn(|| workspace.shutdown());
                    }
                });
                if let Ok(mut instance) = app.state::<InstanceHandle>().0.lock() {
                    instance.take();
                }
            }
            _ => {}
        });
}
