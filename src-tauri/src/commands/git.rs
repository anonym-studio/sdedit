use crate::{core::git, Workspace};
use std::path::PathBuf;
use tauri::State;

fn active_root(workspace: &Workspace) -> Result<PathBuf, String> {
    workspace
        .0
        .lock()
        .map_err(|error| error.to_string())?
        .clone()
        .ok_or_else(|| "No workspace is open.".into())
}

#[tauri::command]
pub(crate) async fn git_status(workspace: State<'_, Workspace>) -> Result<git::GitStatus, String> {
    let root = active_root(&workspace)?;
    tauri::async_runtime::spawn_blocking(move || git::status(&root))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn git_diff(
    workspace: State<'_, Workspace>,
    file_path: PathBuf,
    staged: bool,
    untracked: bool,
) -> Result<String, String> {
    let root = active_root(&workspace)?;
    tauri::async_runtime::spawn_blocking(move || git::diff(&root, &file_path, staged, untracked))
        .await
        .map_err(|error| error.to_string())?
}
