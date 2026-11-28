use crate::{core::files, Workspace};
use serde::Deserialize;
use std::path::PathBuf;
use tauri::State;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogResult};

#[tauri::command]
pub(crate) async fn fs_read_file(
    workspace: State<'_, Workspace>,
    path: PathBuf,
) -> Result<files::FileContent, String> {
    let root = workspace.0.lock().map_err(|error| error.to_string())?;
    files::read(root.as_deref().ok_or("No workspace is open.")?, &path)
}

#[tauri::command]
pub(crate) async fn fs_read_image(
    workspace: State<'_, Workspace>,
    path: PathBuf,
) -> Result<files::ImageFile, String> {
    let root = workspace.0.lock().map_err(|error| error.to_string())?;
    files::read_image(root.as_deref().ok_or("No workspace is open.")?, &path)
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
    path: PathBuf,
    content: String,
    expected_revision: ExpectedRevision,
) -> Result<files::SavedFile, String> {
    let root = workspace.0.lock().map_err(|error| error.to_string())?;
    files::write(
        root.as_deref().ok_or("No workspace is open.")?,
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
    let mut message = format!(
        "Move this item and any contents to Trash?\n\n{}",
        target.display()
    );
    if let Some(dirty) = dirty_files.filter(|list| !list.is_empty()) {
        let preview = dirty.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
        let suffix = if dirty.len() > 5 {
            format!(" (+{} more)", dirty.len() - 5)
        } else {
            String::new()
        };
        message.push_str(&format!(
            "\n\nWarning: Unsaved changes in open tab(s): {preview}{suffix}"
        ));
    }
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
        let fallback = format!(
            "Could not move this item to Trash ({trash_error}).\nPermanently delete it instead?\n\n{}",
            target.display()
        );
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
pub(crate) async fn confirm_document_close(app: tauri::AppHandle, name: String) -> &'static str {
    let result = app
        .dialog()
        .message(format!("Save changes to \"{name}\" before closing?"))
        .buttons(MessageDialogButtons::YesNoCancelCustom(
            "Save".into(),
            "Discard".into(),
            "Cancel".into(),
        ))
        .blocking_show_with_result();
    match result {
        MessageDialogResult::Yes => "save",
        MessageDialogResult::No => "discard",
        MessageDialogResult::Custom(label) if label == "Save" => "save",
        MessageDialogResult::Custom(label) if label == "Discard" => "discard",
        _ => "cancel",
    }
}

#[tauri::command]
pub(crate) async fn confirm_document_reload(app: tauri::AppHandle, name: String) -> bool {
    app.dialog()
        .message(format!(
            "Discard unsaved changes to \"{name}\" and reload from disk?"
        ))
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
    let action = if recreate {
        "Re-create the missing file"
    } else {
        "Overwrite the current disk version"
    };
    app.dialog()
        .message(format!("{action}?\n\n{}", path.display()))
        .buttons(MessageDialogButtons::OkCancel)
        .blocking_show()
}
