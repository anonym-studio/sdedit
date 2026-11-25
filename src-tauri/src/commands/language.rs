use crate::{
    core::language_project::{snapshot, LanguageProject},
    Workspace,
};
use tauri::State;

#[tauri::command]
pub(crate) async fn language_project(
    workspace: State<'_, Workspace>,
) -> Result<LanguageProject, String> {
    let root = workspace
        .0
        .lock()
        .map_err(|error| error.to_string())?
        .clone()
        .ok_or("No workspace is open.")?;
    tauri::async_runtime::spawn_blocking(move || snapshot(&root))
        .await
        .map_err(|error| error.to_string())
}
