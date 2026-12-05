use crate::core::i18n::{self, AppLanguage};
use crate::{core::files, ExternalAccess, Workspace};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use tauri::{Manager, State};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogResult};

/// 読み込みと保存の検証に使うディレクトリ。コマンドラインで指定して許可した
/// フォルダー外のファイルは、そのファイルの親ディレクトリを使う（CL3）
fn document_root(
    workspace: &State<'_, Workspace>,
    external: &State<'_, ExternalAccess>,
    path: &Path,
) -> Result<PathBuf, String> {
    let root = workspace
        .0
        .lock()
        .map_err(|error| error.to_string())?
        .clone();
    let inside = root
        .as_ref()
        .is_some_and(|root| files::resolve(root, path).is_ok());
    if !inside {
        if let Some(parent) = external
            .0
            .lock()
            .map_err(|error| error.to_string())?
            .root_for(path)
        {
            return Ok(parent);
        }
    }
    root.ok_or_else(|| "No workspace is open.".into())
}

#[tauri::command]
pub(crate) async fn fs_read_file(
    workspace: State<'_, Workspace>,
    external: State<'_, ExternalAccess>,
    path: PathBuf,
) -> Result<files::FileContent, String> {
    files::read(&document_root(&workspace, &external, &path)?, &path)
}

#[tauri::command]
pub(crate) async fn fs_read_image(
    workspace: State<'_, Workspace>,
    external: State<'_, ExternalAccess>,
    path: PathBuf,
) -> Result<files::ImageFile, String> {
    files::read_image(&document_root(&workspace, &external, &path)?, &path)
}

#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum ExpectedRevision {
    Existing(String),
    Create(()),
}

#[tauri::command]
pub(crate) async fn fs_write_file(
    workspace: State<'_, Workspace>,
    external: State<'_, ExternalAccess>,
    path: PathBuf,
    content: String,
    expected_revision: ExpectedRevision,
) -> Result<files::SavedFile, String> {
    files::write(
        &document_root(&workspace, &external, &path)?,
        &path,
        &content,
        match &expected_revision {
            ExpectedRevision::Existing(revision) => Some(revision),
            ExpectedRevision::Create(()) => None,
        },
    )
}

#[tauri::command]
pub(crate) async fn fs_create_dir(
    workspace: State<'_, Workspace>,
    path: PathBuf,
) -> Result<(), String> {
    let root = workspace.0.lock().map_err(|error| error.to_string())?;
    files::create_directory(root.as_deref().ok_or("No workspace is open.")?, &path)
}

#[tauri::command]
pub(crate) async fn fs_rename(
    workspace: State<'_, Workspace>,
    from: PathBuf,
    to: PathBuf,
) -> Result<(), String> {
    let root = workspace.0.lock().map_err(|error| error.to_string())?;
    files::rename(root.as_deref().ok_or("No workspace is open.")?, &from, &to)
}

#[tauri::command]
pub(crate) async fn fs_copy(
    workspace: State<'_, Workspace>,
    path: PathBuf,
) -> Result<PathBuf, String> {
    let root = workspace.0.lock().map_err(|error| error.to_string())?;
    files::duplicate(root.as_deref().ok_or("No workspace is open.")?, &path)
}

#[tauri::command]
pub(crate) async fn fs_copy_to(
    workspace: State<'_, Workspace>,
    source: PathBuf,
    target_dir: PathBuf,
) -> Result<PathBuf, String> {
    let root = workspace.0.lock().map_err(|error| error.to_string())?;
    files::copy_to_dir(
        root.as_deref().ok_or("No workspace is open.")?,
        &source,
        &target_dir,
    )
}

#[tauri::command]
pub(crate) async fn fs_reveal_in_os(
    workspace: State<'_, Workspace>,
    path: PathBuf,
) -> Result<(), String> {
    let root = workspace
        .0
        .lock()
        .map_err(|error| error.to_string())?
        .clone()
        .ok_or("No workspace is open.")?;
    let target = files::resolve(&root, &path)?;
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("/usr/bin/open")
            .arg("-R")
            .arg(&target)
            .spawn()
            .map_err(|error| error.to_string())?;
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
            target.parent().unwrap_or(&root)
        };
        open::that_detached(directory).map_err(|error| error.to_string())
    }
}

#[tauri::command]
pub(crate) async fn fs_remove(
    app: tauri::AppHandle,
    workspace: State<'_, Workspace>,
    lang: State<'_, AppLanguage>,
    path: PathBuf,
    dirty_files: Option<Vec<String>>,
) -> Result<bool, String> {
    let root = workspace
        .0
        .lock()
        .map_err(|error| error.to_string())?
        .clone()
        .ok_or("No workspace is open.")?;
    let target = files::mutation_target(&root, &path)?;
    let ja = lang.is_ja();
    let message = i18n::confirm_trash(ja, &target, dirty_files.as_deref());
    if !app
        .dialog()
        .message(message)
        .buttons(MessageDialogButtons::OkCancel)
        .blocking_show()
    {
        return Ok(false);
    }
    {
        let active = workspace.0.lock().map_err(|error| error.to_string())?;
        if active.as_ref() != Some(&root) {
            return Err("The workspace has changed.".into());
        }
    }
    // NV-12: まずごみ箱へ移動し、移動できない環境では確認のうえ完全削除へフォールバックする
    if let Err(trash_error) = files::move_to_trash(&root, &target) {
        let fallback = i18n::confirm_permanent_delete_fallback(ja, &trash_error, &target);
        if !app
            .dialog()
            .message(fallback)
            .buttons(MessageDialogButtons::OkCancel)
            .blocking_show()
        {
            return Ok(false);
        }
        let active = workspace.0.lock().map_err(|error| error.to_string())?;
        if active.as_ref() != Some(&root) {
            return Err("The workspace has changed.".into());
        }
        files::remove(&root, &target)?;
    }
    Ok(true)
}

#[tauri::command]
pub(crate) async fn fs_find_files(
    workspace: State<'_, Workspace>,
    query: String,
) -> Result<Vec<files::FileMatch>, String> {
    let root = workspace
        .0
        .lock()
        .map_err(|error| error.to_string())?
        .clone()
        .ok_or("No workspace is open.")?;
    tauri::async_runtime::spawn_blocking(move || files::find(&root, &query))
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub(crate) async fn confirm_document_close(
    app: tauri::AppHandle,
    lang: State<'_, AppLanguage>,
    name: String,
) -> Result<&'static str, String> {
    let (message, save_label, discard_label, cancel_label) =
        i18n::confirm_document_close(lang.is_ja(), &name);
    let result = app
        .dialog()
        .message(message)
        .buttons(MessageDialogButtons::YesNoCancelCustom(
            save_label.into(),
            discard_label.into(),
            cancel_label.into(),
        ))
        .blocking_show_with_result();
    Ok(match result {
        MessageDialogResult::Yes => "save",
        MessageDialogResult::No => "discard",
        MessageDialogResult::Custom(label) if label == save_label => "save",
        MessageDialogResult::Custom(label) if label == discard_label => "discard",
        _ => "cancel",
    })
}

#[tauri::command]
pub(crate) async fn confirm_document_reload(app: tauri::AppHandle, name: String) -> bool {
    let ja = app.state::<AppLanguage>().is_ja();
    app.dialog()
        .message(i18n::confirm_document_reload(ja, &name))
        .buttons(MessageDialogButtons::OkCancel)
        .blocking_show()
}

#[tauri::command]
pub(crate) async fn resolve_terminal_file(
    workspace: State<'_, Workspace>,
    cwd: PathBuf,
    path: PathBuf,
) -> Result<PathBuf, String> {
    let path = if path.is_absolute() {
        path
    } else {
        cwd.join(path)
    };
    let path = crate::workspace_path(&workspace, path)?;
    if !path.is_file() {
        return Err("Select a regular file inside the workspace.".into());
    }
    Ok(path)
}

#[tauri::command]
pub(crate) async fn pick_document_copy(
    app: tauri::AppHandle,
    path: PathBuf,
    default_name: Option<String>,
) -> Result<Option<PathBuf>, String> {
    let parent = path.parent().ok_or("Select a file path.")?;
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("document");
    let suggested = default_name.unwrap_or_else(|| format!("{name}.copy"));
    app.dialog()
        .file()
        .set_directory(parent)
        .set_file_name(suggested)
        .blocking_save_file()
        .map(|file| file.into_path().map_err(|error| error.to_string()))
        .transpose()
}

#[tauri::command]
pub(crate) async fn confirm_document_replace(
    app: tauri::AppHandle,
    path: PathBuf,
    recreate: bool,
) -> bool {
    let ja = app.state::<AppLanguage>().is_ja();
    app.dialog()
        .message(i18n::confirm_document_replace(ja, recreate, &path))
        .buttons(MessageDialogButtons::OkCancel)
        .blocking_show()
}
