use crate::core::paths::canonicalize;
use crate::{
    core::pty_manager::{PtyError, PtyEvent, PtyManager},
    Workspace,
};
use std::path::PathBuf;
use tauri::{
    ipc::{Channel, InvokeResponseBody},
    State,
};

#[tauri::command]
pub async fn pty_create(
    cwd: PathBuf,
    session_id: String,
    cols: u16,
    rows: u16,
    events: Channel<InvokeResponseBody>,
    fallback_to_root: Option<bool>,
    launch: Option<sdedit_control::Launch>,
    workspace: State<'_, Workspace>,
    ptys: State<'_, PtyManager>,
) -> Result<PathBuf, PtyError> {
    let root = workspace
        .0
        .lock()
        .map_err(|error| PtyError::OperationFailed(error.to_string()))?;
    let root = root
        .as_ref()
        .ok_or_else(|| PtyError::OperationFailed("No workspace is open.".into()))?;
    let cwd = match canonicalize(cwd) {
        Ok(path) if path.is_dir() && path.starts_with(root) => path,
        _ if fallback_to_root == Some(true) => root.clone(),
        Err(error) => return Err(PtyError::OperationFailed(error.to_string())),
        Ok(_) => {
            return Err(PtyError::OperationFailed(
                "Select a directory in the workspace.".into(),
            ))
        }
    };
    #[cfg(any(unix, windows))]
    let control = workspace
        .3
        .lock()
        .map_err(|error| PtyError::OperationFailed(error.to_string()))?
        .as_ref()
        .map(|server| server.socket_path());
    #[cfg(not(any(unix, windows)))]
    let control = None;
    ptys.create(
        session_id,
        &cwd,
        cols,
        rows,
        control,
        launch,
        move |event| encode_event(event).is_ok_and(|message| events.send(message).is_ok()),
    )?;
    Ok(cwd)
}

fn encode_event(event: PtyEvent) -> serde_json::Result<InvokeResponseBody> {
    match event {
        PtyEvent::Output { data } => Ok(InvokeResponseBody::Raw(data)),
        exit @ PtyEvent::Exit { .. } => serde_json::to_string(&exit).map(InvokeResponseBody::Json),
    }
}

#[cfg(test)]
#[test]
fn terminal_channel_sends_raw_bytes_and_json_exit() {
    let data = vec![0, 128, 255];
    assert!(
        matches!(encode_event(PtyEvent::Output { data: data.clone() }).unwrap(),
        InvokeResponseBody::Raw(bytes) if bytes == data)
    );
    assert!(
        matches!(encode_event(PtyEvent::Exit { exit_code: Some(7) }).unwrap(),
        InvokeResponseBody::Json(body) if body == r#"{"type":"exit","exitCode":7}"#)
    );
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
    include_details: Option<bool>,
    reported_cwd: Option<PathBuf>,
    workspace: State<'_, Workspace>,
    ptys: State<'_, PtyManager>,
) -> Result<crate::core::pty_metadata::PtyMetadata, PtyError> {
    let root = if cfg!(windows) && reported_cwd.is_some() {
        workspace
            .0
            .lock()
            .map_err(|error| PtyError::OperationFailed(error.to_string()))?
            .clone()
    } else {
        None
    };
    let trusted_root = super::git::trusted_root(&workspace).ok();
    let ptys = ptys.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let include_details = include_details.unwrap_or(false);
        let mut metadata = ptys.metadata(&session_id, include_details)?;
        if let (Some(root), Some(cwd)) = (root, reported_cwd) {
            if let Some(cwd) = Some(cwd)
                .filter(|cwd| cwd.is_absolute())
                .and_then(|cwd| canonicalize(cwd).ok())
                .filter(|cwd| cwd.starts_with(root) && cwd.is_dir())
            {
                metadata.cwd = Some(cwd.to_string_lossy().into_owned());
            }
        }
        if let Some(cwd) = trusted_root
            .filter(|_| include_details)
            .zip(metadata.cwd.as_deref())
            .and_then(|(root, cwd)| canonicalize(cwd).ok().filter(|cwd| cwd.starts_with(root)))
        {
            (metadata.git_branch, metadata.git_worktree) = crate::core::git::worktree(&cwd);
        }
        Ok(metadata)
    })
    .await
    .map_err(|error| PtyError::OperationFailed(error.to_string()))?
}
