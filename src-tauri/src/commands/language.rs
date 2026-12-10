use crate::{
    core::language_project::{snapshot, LanguageProject},
    workspaces::Current,
};

#[tauri::command]
pub(crate) async fn language_project(workspace: Current) -> Result<LanguageProject, String> {
    let root = workspace
        .root
        .lock()
        .map_err(|error| error.to_string())?
        .clone()
        .ok_or("No workspace is open.")?;
    tauri::async_runtime::spawn_blocking(move || snapshot(&root))
        .await
        .map_err(|error| error.to_string())
}
