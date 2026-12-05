use crate::core::paths::canonicalize;
use crate::{
    core::pty_manager::{PtyError, PtyEvent, PtyLaunch, PtyManager},
    Workspace,
};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Condvar, Mutex},
};
use tauri::{
    ipc::{Channel, InvokeResponseBody},
    State,
};

const OUTPUT_WINDOW: usize = 256 * 1024;

#[derive(Clone, Default)]
pub struct OutputFlows(Arc<Mutex<HashMap<String, Arc<OutputFlow>>>>);

impl OutputFlows {
    pub(crate) fn cancel_all(&self) {
        if let Ok(active) = self.0.lock() {
            for flow in active.values() {
                flow.cancel();
            }
        }
    }
}

struct OutputFlow {
    pending: Mutex<Option<usize>>,
    changed: Condvar,
}

#[cfg(test)]
#[test]
fn output_window_reopens_on_acknowledgement_and_wakes_on_close() {
    use std::{sync::mpsc, thread, time::Duration};
    let flow = OutputFlow {
        pending: Mutex::new(Some(0)),
        changed: Condvar::new(),
    };
    assert!(flow.reserve(OUTPUT_WINDOW));
    thread::scope(|scope| {
        let (sent, result) = mpsc::channel();
        let flow = &flow;
        scope.spawn(move || sent.send(flow.reserve(1024)).unwrap());
        assert!(result.recv_timeout(Duration::from_millis(20)).is_err());
        flow.acknowledge(1024);
        assert!(result.recv_timeout(Duration::from_secs(1)).unwrap());
    });
    thread::scope(|scope| {
        let (sent, result) = mpsc::channel();
        let flow = &flow;
        scope.spawn(move || sent.send(flow.reserve(1024)).unwrap());
        assert!(result.recv_timeout(Duration::from_millis(20)).is_err());
        flow.cancel();
        assert!(!result.recv_timeout(Duration::from_secs(1)).unwrap());
    });
}

#[cfg(all(test, unix))]
#[test]
fn stalled_output_resumes_without_terminating_pty_when_acknowledged() {
    use std::{sync::mpsc, time::Duration};

    let manager = PtyManager::default();
    let flow = Arc::new(OutputFlow {
        pending: Mutex::new(Some(0)),
        changed: Condvar::new(),
    });
    let (send, receive) = mpsc::channel();
    let root = tempfile::tempdir().unwrap();
    let total_bytes = 1024 * 1024;
    let script = format!("head -c {total_bytes} /dev/zero");
    let flow_for_pty = Arc::clone(&flow);
    manager
        .create(
            "stalled".into(),
            root.path(),
            80,
            24,
            None,
            PtyLaunch::Program(sdedit_control::Launch {
                program: "/bin/sh".into(),
                args: vec!["-c".into(), script],
            }),
            move |event| {
                if let PtyEvent::Output { data } = &event {
                    if !flow_for_pty.reserve(data.len()) {
                        return false;
                    }
                }
                send.send(event).is_ok()
            },
        )
        .unwrap();

    // ウィンドウ上限に近づいて送信がブロックされるまで受信確認を返さずに読む
    let mut received_bytes = 0usize;
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let remaining = deadline
            .saturating_duration_since(std::time::Instant::now())
            .min(Duration::from_millis(150));
        assert!(
            !remaining.is_zero(),
            "Timed out waiting for output flow to stall."
        );
        match receive.recv_timeout(remaining) {
            Ok(PtyEvent::Output { data }) => received_bytes += data.len(),
            Ok(PtyEvent::Exit { .. }) => panic!("PTY exited before reaching the flow window."),
            Err(mpsc::RecvTimeoutError::Timeout) if received_bytes > 0 => break,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(error) => panic!("Unexpected receive error while stalling: {error}"),
        }
    }
    assert!(received_bytes <= OUTPUT_WINDOW);
    assert!(manager.has_session("stalled"));

    // 受信確認を返すと残りの出力と正常終了が届く
    flow.acknowledge(received_bytes);
    let exit_code = loop {
        let remaining = Duration::from_secs(5);
        match receive.recv_timeout(remaining).unwrap() {
            PtyEvent::Output { data } => {
                received_bytes += data.len();
                flow.acknowledge(data.len());
            }
            PtyEvent::Exit { exit_code } => break exit_code,
        }
    };
    assert_eq!(exit_code, Some(0));
    assert_eq!(received_bytes, total_bytes);
}

impl OutputFlow {
    fn reserve(&self, bytes: usize) -> bool {
        let Ok(pending) = self.pending.lock() else {
            return false;
        };
        let Ok(mut pending) = self.changed.wait_while(pending, |pending| {
            pending.is_some_and(|total| total > 0 && total + bytes > OUTPUT_WINDOW)
        }) else {
            return false;
        };
        match *pending {
            Some(total) if total == 0 || total + bytes <= OUTPUT_WINDOW => {
                *pending = Some(total + bytes);
                true
            }
            _ => false,
        }
    }

    fn acknowledge(&self, bytes: usize) {
        if let Ok(mut pending) = self.pending.lock() {
            if let Some(total) = pending.as_mut() {
                *total = total.saturating_sub(bytes);
                self.changed.notify_one();
            }
        }
    }

    fn cancel(&self) {
        if let Ok(mut pending) = self.pending.lock() {
            *pending = None;
            self.changed.notify_one();
        }
    }
}

struct OutputRegistration {
    flows: OutputFlows,
    session_id: String,
    flow: Arc<OutputFlow>,
}

impl Drop for OutputRegistration {
    fn drop(&mut self) {
        if let Ok(mut flows) = self.flows.0.lock() {
            flows.remove(&self.session_id);
        }
    }
}

#[tauri::command]
pub async fn pty_create(
    cwd: PathBuf,
    session_id: String,
    cols: u16,
    rows: u16,
    events: Channel<InvokeResponseBody>,
    fallback_to_root: Option<bool>,
    launch: Option<sdedit_control::Launch>,
    shell: Option<String>,
    workspace: State<'_, Workspace>,
    ptys: State<'_, PtyManager>,
    flows: State<'_, OutputFlows>,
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
    let flow = Arc::new(OutputFlow {
        pending: Mutex::new(Some(0)),
        changed: Condvar::new(),
    });
    {
        let mut active = flows
            .0
            .lock()
            .map_err(|error| PtyError::OperationFailed(error.to_string()))?;
        if active.contains_key(&session_id) {
            return Err(PtyError::OperationFailed(
                "Duplicate terminal session ID.".into(),
            ));
        }
        active.insert(session_id.clone(), flow.clone());
    }
    let registration = OutputRegistration {
        flows: flows.inner().clone(),
        session_id: session_id.clone(),
        flow,
    };
    let target = match (launch, shell) {
        (Some(launch), _) => PtyLaunch::Program(launch),
        (None, Some(shell)) if !shell.is_empty() => PtyLaunch::Shell(shell),
        _ => PtyLaunch::DefaultShell,
    };
    ptys.create(
        session_id,
        &cwd,
        cols,
        rows,
        control,
        target,
        move |event| {
            let registration = &registration;
            if let PtyEvent::Output { data } = &event {
                if !registration.flow.reserve(data.len()) {
                    return false;
                }
            }
            encode_event(event).is_ok_and(|message| events.send(message).is_ok())
        },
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
pub async fn pty_kill(
    session_id: String,
    ptys: State<'_, PtyManager>,
    flows: State<'_, OutputFlows>,
    control: State<'_, crate::core::terminal_control::TerminalControl>,
) -> Result<(), PtyError> {
    control.remove_session(&session_id);
    if let Ok(active) = flows.0.lock() {
        if let Some(flow) = active.get(&session_id) {
            flow.cancel();
        }
    }
    let ptys = ptys.inner().clone();
    tauri::async_runtime::spawn_blocking(move || ptys.kill(&session_id))
        .await
        .map_err(|error| PtyError::OperationFailed(error.to_string()))?
}

/// AG-05: 受け側端末の Enter 送信許可を Rust 側で再確認した上で CR を書き込む
#[tauri::command]
pub fn pty_send_enter(
    session_id: String,
    ptys: State<'_, PtyManager>,
    control: State<'_, crate::core::terminal_control::TerminalControl>,
) -> Result<(), PtyError> {
    if !control.is_enabled() || !control.is_enter_allowed(&session_id) {
        return Err(PtyError::OperationFailed(
            "Enter submission is not allowed for this terminal.".into(),
        ));
    }
    ptys.write(&session_id, "\r")
}

#[tauri::command]
pub fn pty_foreground(
    session_id: String,
    ptys: State<'_, PtyManager>,
) -> Option<crate::core::pty_manager::Foreground> {
    ptys.foreground(&session_id)
}

#[tauri::command]
pub fn pty_ack_output(session_id: String, bytes: usize, flows: State<'_, OutputFlows>) {
    if let Ok(active) = flows.0.lock() {
        if let Some(flow) = active.get(&session_id) {
            flow.acknowledge(bytes);
        }
    }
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
