use crate::{
    core::pty_manager::{PtyError, PtyEvent, PtyManager},
    Workspace,
};
use std::path::PathBuf;
use tauri::{ipc::Channel, State};

#[tauri::command]
pub async fn pty_create(
    cwd: PathBuf,
    session_id: String,
    cols: u16,
    rows: u16,
    events: Channel<PtyEvent>,
    workspace: State<'_, Workspace>,
    ptys: State<'_, PtyManager>,
) -> Result<(), PtyError> {
    let root = workspace
        .0
        .lock()
        .map_err(|error| PtyError::OperationFailed(error.to_string()))?;
    let cwd = cwd
        .canonicalize()
        .map_err(|error| PtyError::OperationFailed(error.to_string()))?;
    if !cwd.is_dir() || !root.as_ref().is_some_and(|root| cwd.starts_with(root)) {
        return Err(PtyError::OperationFailed(
            "Select a directory in the workspace.".into(),
        ));
    }
    ptys.create(session_id, &cwd, cols, rows, move |event| {
        events.send(event).is_ok()
    })
}

#[tauri::command]
pub async fn pty_write(
    session_id: String,
    data: String,
    ptys: State<'_, PtyManager>,
) -> Result<(), PtyError> {
    let ptys = ptys.inner().clone();
    tauri::async_runtime::spawn_blocking(move || ptys.write(&session_id, &data))
        .await
        .map_err(|error| PtyError::OperationFailed(error.to_string()))?
}

#[tauri::command]
pub async fn pty_resize(
    session_id: String,
    cols: u16,
    rows: u16,
    ptys: State<'_, PtyManager>,
) -> Result<(), PtyError> {
    ptys.resize(&session_id, cols, rows)
}

#[tauri::command]
pub async fn pty_kill(session_id: String, ptys: State<'_, PtyManager>) -> Result<(), PtyError> {
    ptys.kill(&session_id)
}

#[tauri::command]
pub async fn pty_metadata(
    session_id: String,
    ptys: State<'_, PtyManager>,
) -> Result<crate::core::pty_metadata::PtyMetadata, PtyError> {
    ptys.metadata(&session_id)
}
