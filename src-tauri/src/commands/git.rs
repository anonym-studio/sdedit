use crate::core::{
    i18n::{self, AppLanguage},
    paths::canonicalize,
    trusted_folders,
};
use crate::{core::git, Workspace};
use std::path::PathBuf;
use tauri::{Emitter, Manager, State};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

fn active_root(workspace: &Workspace) -> Result<PathBuf, String> {
    workspace
        .0
        .lock()
        .map_err(|error| error.to_string())?
        .clone()
        .ok_or_else(|| "No workspace is open.".into())
}

const GIT_DISABLED: &str = "Git is disabled until you trust this folder.";

pub(crate) fn trusted_root(workspace: &Workspace) -> Result<PathBuf, String> {
    let active = workspace.0.lock().map_err(|error| error.to_string())?;
    let root = active.as_ref().ok_or("No workspace is open.")?;
    let trust = workspace.2.lock().map_err(|error| error.to_string())?;
    if trust.as_ref() == Some(root) {
        Ok(root.clone())
    } else {
        Err(GIT_DISABLED.into())
    }
}

#[tauri::command]
pub(crate) async fn git_enable(
    app: tauri::AppHandle,
    workspace: State<'_, Workspace>,
    lang: State<'_, AppLanguage>,
    root: PathBuf,
) -> Result<bool, String> {
    if active_root(&workspace)? != root {
        return Err("The workspace has changed.".into());
    }
    if !app
        .dialog()
        .message(i18n::confirm_git_trust(lang.is_ja(), &root))
        .buttons(MessageDialogButtons::OkCancel)
        .blocking_show()
    {
        return Ok(false);
    }
    let current = workspace.0.lock().map_err(|error| error.to_string())?;
    if current.as_ref() != Some(&root) {
        return Err("The workspace has changed.".into());
    }
    *workspace.2.lock().map_err(|error| error.to_string())? = Some(root.clone());
    if let Ok(config_dir) = app.path().app_config_dir() {
        let _ = trusted_folders::add(&config_dir, &root);
    }
    let _ = app.emit("git:changed", &root);
    Ok(true)
}

#[tauri::command]
pub(crate) fn git_is_enabled(app: tauri::AppHandle, workspace: State<'_, Workspace>) -> bool {
    if trusted_root(&workspace).is_ok() {
        return true;
    }
    // ST-04: 永続化された信頼済みフォルダーに一致すればセッション信頼へ昇格する
    let Ok(root) = active_root(&workspace) else {
        return false;
    };
    let Ok(config_dir) = app.path().app_config_dir() else {
        return false;
    };
    if trusted_folders::is_trusted(&config_dir, &root) {
        if let Ok(mut trust) = workspace.2.lock() {
            *trust = Some(root);
        }
        return true;
    }
    false
}

#[tauri::command]
pub(crate) fn git_list_trusted(app: tauri::AppHandle) -> Result<Vec<PathBuf>, String> {
    let config_dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    Ok(trusted_folders::list(&config_dir))
}

#[tauri::command]
pub(crate) fn git_revoke_trust(
    app: tauri::AppHandle,
    workspace: State<'_, Workspace>,
    path: PathBuf,
) -> Result<Vec<PathBuf>, String> {
    let config_dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    let remaining = trusted_folders::remove(&config_dir, &path)?;
    let target = canonicalize(&path).unwrap_or(path);
    let mut should_emit = None;
    if let Ok(mut trust) = workspace.2.lock() {
        if trust.as_ref() == Some(&target) {
            should_emit = trust.take();
        }
    }
    if let Some(root) = should_emit {
        let _ = app.emit("git:changed", &root);
    }
    Ok(remaining)
}

#[tauri::command]
pub(crate) async fn git_status(workspace: State<'_, Workspace>) -> Result<git::GitStatus, String> {
    let root = trusted_root(&workspace)?;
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
    let root = trusted_root(&workspace)?;
    tauri::async_runtime::spawn_blocking(move || git::diff(&root, &file_path, staged, untracked))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn git_head_content(
    workspace: State<'_, Workspace>,
    file_path: PathBuf,
) -> Result<Option<String>, String> {
    let root = trusted_root(&workspace)?;
    tauri::async_runtime::spawn_blocking(move || git::head_content(&root, &file_path))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn git_set_staged(
    app: tauri::AppHandle,
    workspace: State<'_, Workspace>,
    file_path: PathBuf,
    staged: bool,
) -> Result<(), String> {
    let root = trusted_root(&workspace)?;
    tauri::async_runtime::spawn_blocking(move || {
        {
            let workspace = app.state::<Workspace>();
            let current_root = workspace.0.lock().map_err(|error| error.to_string())?;
            if current_root.as_ref() != Some(&root) {
                return Err("The workspace has changed.".into());
            }
        }
        git::set_staged(&root, &file_path, staged)?;
        let _ = app.emit("git:changed", &root);
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn git_set_all_staged(
    app: tauri::AppHandle,
    workspace: State<'_, Workspace>,
    staged: bool,
) -> Result<(), String> {
    let root = trusted_root(&workspace)?;
    tauri::async_runtime::spawn_blocking(move || {
        {
            let workspace = app.state::<Workspace>();
            let current_root = workspace.0.lock().map_err(|error| error.to_string())?;
            if current_root.as_ref() != Some(&root) {
                return Err("The workspace has changed.".into());
            }
        }
        git::set_all_staged(&root, staged)?;
        let _ = app.emit("git:changed", &root);
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn git_commit(
    app: tauri::AppHandle,
    workspace: State<'_, Workspace>,
    message: String,
) -> Result<(), String> {
    let root = trusted_root(&workspace)?;
    tauri::async_runtime::spawn_blocking(move || {
        {
            let workspace = app.state::<Workspace>();
            let current_root = workspace.0.lock().map_err(|error| error.to_string())?;
            if current_root.as_ref() != Some(&root) {
                return Err("The workspace has changed.".into());
            }
        }
        git::commit(&root, &message)?;
        let _ = app.emit("git:changed", &root);
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn git_discard(
    app: tauri::AppHandle,
    workspace: State<'_, Workspace>,
    lang: State<'_, AppLanguage>,
    file_path: PathBuf,
    untracked: bool,
) -> Result<bool, String> {
    let root = trusted_root(&workspace)?;
    let check_root = root.clone();
    let check_path = file_path.clone();
    let actually_untracked =
        tauri::async_runtime::spawn_blocking(move || git::is_untracked(&check_root, &check_path))
            .await
            .map_err(|error| error.to_string())??;
    if !app
        .dialog()
        .message(i18n::confirm_git_discard(
            lang.is_ja(),
            actually_untracked,
            &file_path,
        ))
        .buttons(MessageDialogButtons::OkCancel)
        .blocking_show()
    {
        return Ok(false);
    }
    tauri::async_runtime::spawn_blocking(move || {
        {
            let workspace = app.state::<Workspace>();
            let current_root = workspace.0.lock().map_err(|error| error.to_string())?;
            if current_root.as_ref() != Some(&root) {
                return Err("The workspace has changed.".into());
            }
        }
        git::discard(&root, &file_path, untracked)?;
        let _ = app.emit("git:changed", &root);
        Ok(true)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn git_pick_comparison_file(
    app: tauri::AppHandle,
    workspace: State<'_, Workspace>,
) -> Result<Option<PathBuf>, String> {
    let root = trusted_root(&workspace)?;
    let Some(file) = app
        .dialog()
        .file()
        .set_directory(&root)
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let file = canonicalize(file.into_path().map_err(|error| error.to_string())?)
        .map_err(|error| error.to_string())?;
    if !file.starts_with(root) || !file.is_file() {
        return Err("Select a regular file inside the workspace.".into());
    }
    Ok(Some(file))
}

#[tauri::command]
pub(crate) async fn git_compare_files(
    workspace: State<'_, Workspace>,
    before: PathBuf,
    after: PathBuf,
) -> Result<String, String> {
    let root = trusted_root(&workspace)?;
    tauri::async_runtime::spawn_blocking(move || git::compare(&root, &before, &after))
        .await
        .map_err(|error| error.to_string())?
}
