#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::Serialize;
use std::{fs, io::Read, path::PathBuf, sync::Mutex};
mod commands;
mod core;

use commands::pty::*;
use core::pty_manager::PtyManager;
use tauri::{Manager, State};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

#[derive(Default)]
struct Workspace(Mutex<Option<PathBuf>>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FileNode {
    name: String,
    path: PathBuf,
    is_directory: bool,
}

#[tauri::command]
async fn open_workspace(
    app: tauri::AppHandle,
    workspace: State<'_, Workspace>,
    ptys: State<'_, PtyManager>,
) -> Result<Option<PathBuf>, String> {
    let Some(folder) = app.dialog().file().blocking_pick_folder() else {
        return Ok(None);
    };
    let root = folder
        .into_path()
        .and_then(|path| path.canonicalize().map_err(Into::into))
        .map_err(|error| error.to_string())?;
    if ptys.has_sessions()
        && !app
            .dialog()
            .message("Close running terminals and switch folders?")
            .buttons(MessageDialogButtons::OkCancel)
            .blocking_show()
    {
        return Ok(None);
    }
    let mut workspace = workspace.0.lock().map_err(|error| error.to_string())?;
    ptys.kill_all();
    *workspace = Some(root.clone());
    Ok(Some(root))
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
        if kind.is_symlink() || (!show_hidden && name.to_string_lossy().starts_with('.')) {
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
    let path = path.canonicalize().map_err(|error| error.to_string())?;
    if !root.is_some_and(|root| path.starts_with(root)) {
        return Err("Path is outside the workspace.".into());
    }
    Ok(path)
}

#[tauri::command]
async fn preview_file(path: PathBuf, workspace: State<'_, Workspace>) -> Result<String, String> {
    const MAX_BYTES: u64 = 1024 * 1024;
    let path = workspace_path(&workspace, path)?;
    if !path.is_file() {
        return Err("Select a regular file.".into());
    }
    let file = fs::File::open(path).map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("This file exceeds the 1 MiB preview limit.".into());
    }
    if bytes.contains(&0) {
        return Err("This file is not supported as text.".into());
    }
    String::from_utf8(bytes)
        .map(|text| text.trim_start_matches('\u{feff}').to_owned())
        .map_err(|_| "Only UTF-8 text files can be previewed.".into())
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Workspace::default())
        .manage(PtyManager::default())
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.state::<PtyManager>().has_sessions() {
                    api.prevent_close();
                    let window = window.clone();
                    window
                        .dialog()
                        .message("Close running terminals and exit sdedit?")
                        .buttons(MessageDialogButtons::OkCancel)
                        .show(move |confirmed| {
                            if confirmed {
                                window.app_handle().exit(0);
                            }
                        });
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            open_workspace,
            fs_read_dir,
            preview_file,
            pty_create,
            pty_write,
            pty_resize,
            pty_kill,
            pty_metadata
        ])
        .build(tauri::generate_context!())
        .expect("failed to build sdedit")
        .run(|app, event| match event {
            tauri::RunEvent::ExitRequested {
                code: None, api, ..
            } if app.state::<PtyManager>().has_sessions() => {
                api.prevent_exit();
                let app = app.clone();
                app.dialog()
                    .message("Close running terminals and exit sdedit?")
                    .buttons(MessageDialogButtons::OkCancel)
                    .show(move |confirmed| {
                        if confirmed {
                            app.exit(0);
                        }
                    });
            }
            tauri::RunEvent::Exit => app.state::<PtyManager>().kill_all(),
            _ => {}
        });
}
