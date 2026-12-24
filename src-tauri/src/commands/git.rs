use crate::core::{
    i18n::{self, AppLanguage},
    paths::canonicalize,
    trusted_folders,
};
use crate::{
    core::git,
    workspaces::{Current, Workspace, Workspaces},
};
use std::{
    path::{Path, PathBuf},
    sync::{atomic::AtomicBool, Arc},
};
use tauri::{Emitter, Manager, State};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

fn active_root(workspace: &Workspace) -> Result<PathBuf, String> {
    workspace
        .root
        .lock()
        .map_err(|error| error.to_string())?
        .clone()
        .ok_or_else(|| "No workspace is open.".into())
}

const GIT_DISABLED: &str = "Git is disabled until you trust this folder.";

pub(crate) fn trusted_root(workspace: &Workspace) -> Result<PathBuf, String> {
    let active = workspace.root.lock().map_err(|error| error.to_string())?;
    let root = active.as_ref().ok_or("No workspace is open.")?;
    let trust = workspace
        .git_trust
        .lock()
        .map_err(|error| error.to_string())?;
    if trust.as_ref() == Some(root) {
        Ok(root.clone())
    } else {
        Err(GIT_DISABLED.into())
    }
}

#[tauri::command]
pub(crate) async fn git_enable(
    app: tauri::AppHandle,
    workspace: Current,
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
    let current = workspace.root.lock().map_err(|error| error.to_string())?;
    if current.as_ref() != Some(&root) {
        return Err("The workspace has changed.".into());
    }
    *workspace
        .git_trust
        .lock()
        .map_err(|error| error.to_string())? = Some(root.clone());
    if let Ok(config_dir) = app.path().app_config_dir() {
        let _ = trusted_folders::add(&config_dir, &root);
    }
    let _ = app.emit_to(workspace.label.as_str(), "git:changed", &root);
    Ok(true)
}

#[tauri::command]
pub(crate) fn git_is_enabled(app: tauri::AppHandle, workspace: Current) -> bool {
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
        if let Ok(mut trust) = workspace.git_trust.lock() {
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
    workspaces: State<'_, Workspaces>,
    path: PathBuf,
) -> Result<Vec<PathBuf>, String> {
    let config_dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    let remaining = trusted_folders::remove(&config_dir, &path)?;
    let target = canonicalize(&path).unwrap_or(path);
    for (label, workspace) in workspaces.all() {
        let removed = workspace.git_trust.lock().ok().and_then(|mut trust| {
            if trust.as_ref() == Some(&target) {
                trust.take()
            } else {
                None
            }
        });
        if let Some(root) = removed {
            let _ = app.emit_to(label.as_str(), "git:changed", &root);
        }
    }
    Ok(remaining)
}

#[tauri::command]
pub(crate) async fn git_status(workspace: Current) -> Result<git::GitStatus, String> {
    let root = trusted_root(&workspace)?;
    tauri::async_runtime::spawn_blocking(move || git::status(&root))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn git_diff(
    workspace: Current,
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
    workspace: Current,
    file_path: PathBuf,
) -> Result<Option<String>, String> {
    let root = trusted_root(&workspace)?;
    tauri::async_runtime::spawn_blocking(move || git::head_content(&root, &file_path))
        .await
        .map_err(|error| error.to_string())?
}

/// 競合の記号が残るファイルをステージする前に確認する（GC1）
async fn confirm_conflicts(
    app: &tauri::AppHandle,
    ja: bool,
    root: &Path,
    file: Option<PathBuf>,
) -> Result<bool, String> {
    let root = root.to_owned();
    let files = blocking(move || git::conflicts::unresolved(&root, file.as_deref())).await?;
    Ok(files.is_empty()
        || app
            .dialog()
            .message(i18n::confirm_stage_conflicts(ja, &files))
            .buttons(MessageDialogButtons::OkCancel)
            .blocking_show())
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())?
}

fn check_root(workspace: &Workspace, root: &Path) -> Result<(), String> {
    if active_root(workspace)? == root {
        Ok(())
    } else {
        Err("The workspace has changed.".into())
    }
}

#[tauri::command]
pub(crate) async fn git_branches(workspace: Current) -> Result<git::branches::Branches, String> {
    let root = trusted_root(&workspace)?;
    blocking(move || git::branches::list(&root)).await
}

#[tauri::command]
pub(crate) async fn git_create_branch(
    app: tauri::AppHandle,
    workspace: Current,
    name: String,
) -> Result<(), String> {
    let root = trusted_root(&workspace)?;
    let target = root.clone();
    let result = blocking(move || git::branches::create(&target, &name)).await;
    let _ = app.emit_to(workspace.label.as_str(), "git:changed", &root);
    result
}

/// 未コミットの変更がある場合は確認する。取り消した場合は `false`
#[tauri::command]
pub(crate) async fn git_switch_branch(
    app: tauri::AppHandle,
    workspace: Current,
    lang: State<'_, AppLanguage>,
    name: String,
) -> Result<bool, String> {
    let root = trusted_root(&workspace)?;
    let target = root.clone();
    if blocking(move || git::branches::has_changes(&target)).await?
        && !app
            .dialog()
            .message(i18n::confirm_branch_switch(lang.is_ja(), &name))
            .buttons(MessageDialogButtons::OkCancel)
            .blocking_show()
    {
        return Ok(false);
    }
    check_root(&workspace, &root)?;
    let target = root.clone();
    let result = blocking(move || git::branches::switch(&target, &name)).await;
    let _ = app.emit_to(workspace.label.as_str(), "git:changed", &root);
    result.map(|()| true)
}

/// 結果は Git の出力。上流の設定を取り消した場合は `None`
#[tauri::command]
pub(crate) async fn git_sync(
    app: tauri::AppHandle,
    workspace: Current,
    lang: State<'_, AppLanguage>,
    operation: git::remote::Operation,
) -> Result<Option<String>, String> {
    let root = trusted_root(&workspace)?;
    let push = if operation == git::remote::Operation::Push {
        let target = root.clone();
        let push = blocking(move || git::remote::plan_push(&target)).await?;
        if push.set_upstream
            && !app
                .dialog()
                .message(i18n::confirm_push_upstream(
                    lang.is_ja(),
                    &push.branch,
                    &push.remote,
                ))
                .buttons(MessageDialogButtons::OkCancel)
                .blocking_show()
        {
            return Ok(None);
        }
        check_root(&workspace, &root)?;
        Some(push)
    } else {
        None
    };
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut sync = workspace
            .git_sync
            .lock()
            .map_err(|error| error.to_string())?;
        if sync.is_some() {
            return Err("Another Git operation is running.".into());
        }
        *sync = Some(cancel.clone());
    }
    let target = root.clone();
    let result =
        blocking(move || git::remote::execute(&target, operation, push.as_ref(), &cancel)).await;
    if let Ok(mut sync) = workspace.git_sync.lock() {
        sync.take();
    }
    let _ = app.emit_to(workspace.label.as_str(), "git:changed", &root);
    result.map(Some)
}

#[tauri::command]
pub(crate) fn git_cancel_sync(workspace: Current) {
    workspace.cancel_git_sync();
}

#[tauri::command]
pub(crate) async fn git_log(
    workspace: Current,
    file_path: Option<PathBuf>,
    skip: usize,
) -> Result<git::history::History, String> {
    let root = trusted_root(&workspace)?;
    blocking(move || git::history::log(&root, file_path.as_deref(), skip)).await
}

#[tauri::command]
pub(crate) async fn git_commit_details(
    workspace: Current,
    hash: String,
) -> Result<git::history::CommitDetails, String> {
    let root = trusted_root(&workspace)?;
    blocking(move || git::history::details(&root, &hash)).await
}

#[tauri::command]
pub(crate) async fn git_commit_patch(
    workspace: Current,
    hash: String,
    relative_path: String,
    old_path: Option<String>,
) -> Result<Option<String>, String> {
    let root = trusted_root(&workspace)?;
    blocking(move || git::history::patch(&root, &hash, &relative_path, old_path.as_deref())).await
}

#[tauri::command]
pub(crate) async fn git_blame(
    workspace: Current,
    file_path: PathBuf,
) -> Result<git::history::Blame, String> {
    let root = trusted_root(&workspace)?;
    blocking(move || git::history::blame(&root, &file_path)).await
}

#[tauri::command]
pub(crate) async fn git_set_staged(
    app: tauri::AppHandle,
    workspace: Current,
    lang: State<'_, AppLanguage>,
    file_path: PathBuf,
    staged: bool,
) -> Result<(), String> {
    let root = trusted_root(&workspace)?;
    if staged && !confirm_conflicts(&app, lang.is_ja(), &root, Some(file_path.clone())).await? {
        return Ok(());
    }
    let current = workspace.shared();
    let label = workspace.label.clone();
    tauri::async_runtime::spawn_blocking(move || {
        {
            let current_root = current.root.lock().map_err(|error| error.to_string())?;
            if current_root.as_ref() != Some(&root) {
                return Err("The workspace has changed.".into());
            }
        }
        git::set_staged(&root, &file_path, staged)?;
        let _ = app.emit_to(label.as_str(), "git:changed", &root);
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn git_set_all_staged(
    app: tauri::AppHandle,
    workspace: Current,
    lang: State<'_, AppLanguage>,
    staged: bool,
) -> Result<(), String> {
    let root = trusted_root(&workspace)?;
    if staged && !confirm_conflicts(&app, lang.is_ja(), &root, None).await? {
        return Ok(());
    }
    let current = workspace.shared();
    let label = workspace.label.clone();
    tauri::async_runtime::spawn_blocking(move || {
        {
            let current_root = current.root.lock().map_err(|error| error.to_string())?;
            if current_root.as_ref() != Some(&root) {
                return Err("The workspace has changed.".into());
            }
        }
        git::set_all_staged(&root, staged)?;
        let _ = app.emit_to(label.as_str(), "git:changed", &root);
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn git_commit(
    app: tauri::AppHandle,
    workspace: Current,
    message: String,
) -> Result<(), String> {
    let root = trusted_root(&workspace)?;
    let current = workspace.shared();
    let label = workspace.label.clone();
    tauri::async_runtime::spawn_blocking(move || {
        {
            let current_root = current.root.lock().map_err(|error| error.to_string())?;
            if current_root.as_ref() != Some(&root) {
                return Err("The workspace has changed.".into());
            }
        }
        git::commit(&root, &message)?;
        let _ = app.emit_to(label.as_str(), "git:changed", &root);
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn git_discard(
    app: tauri::AppHandle,
    workspace: Current,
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
    let current = workspace.shared();
    let label = workspace.label.clone();
    tauri::async_runtime::spawn_blocking(move || {
        {
            let current_root = current.root.lock().map_err(|error| error.to_string())?;
            if current_root.as_ref() != Some(&root) {
                return Err("The workspace has changed.".into());
            }
        }
        git::discard(&root, &file_path, untracked)?;
        let _ = app.emit_to(label.as_str(), "git:changed", &root);
        Ok(true)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn git_pick_comparison_file(
    app: tauri::AppHandle,
    workspace: Current,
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
    workspace: Current,
    before: PathBuf,
    after: PathBuf,
) -> Result<String, String> {
    let root = trusted_root(&workspace)?;
    tauri::async_runtime::spawn_blocking(move || git::compare(&root, &before, &after))
        .await
        .map_err(|error| error.to_string())?
}
