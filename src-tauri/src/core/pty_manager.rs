use super::pty_metadata::PtyMetadata;
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use std::{
    collections::HashMap,
    io::{Read, Write},
    path::Path,
    sync::{Arc, Mutex},
    thread,
};

type Sessions = Arc<Mutex<HashMap<String, Session>>>;

#[derive(Clone, Default)]
pub struct PtyManager {
    sessions: Sessions,
}

struct Session {
    #[cfg(any(target_os = "macos", target_os = "linux", windows))]
    shell_pid: Option<u32>,
    master: Box<dyn MasterPty + Send>,
    input: Arc<Mutex<Box<dyn Write + Send>>>,
    killer: Box<dyn ChildKiller + Send + Sync>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "code", content = "params", rename_all = "snake_case")]
pub enum PtyError {
    SessionEnded,
    InvalidSize,
    OperationFailed(String),
}

fn failed(error: impl ToString) -> PtyError {
    PtyError::OperationFailed(error.to_string())
}

#[derive(Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PtyEvent {
    Output { data: Vec<u8> },
    Exit { exit_code: Option<u32> },
}

fn size(cols: u16, rows: u16) -> Result<PtySize, PtyError> {
    if cols == 0 || rows == 0 {
        return Err(PtyError::InvalidSize);
    }
    Ok(PtySize {
        cols,
        rows,
        pixel_width: 0,
        pixel_height: 0,
    })
}

impl PtyManager {
    pub fn create(
        &self,
        id: String,
        cwd: &Path,
        cols: u16,
        rows: u16,
        control: Option<std::path::PathBuf>,
        launch: Option<sdedit_control::Launch>,
        send: impl Fn(PtyEvent) -> bool + Send + 'static,
    ) -> Result<(), PtyError> {
        let mut command = if let Some(launch) = launch {
            if launch.program.is_empty() {
                return Err(failed("Expected an executable name."));
            }
            let mut command = CommandBuilder::new(launch.program);
            command.args(launch.args);
            command
        } else if cfg!(windows) {
            let mut command = CommandBuilder::new("powershell.exe");
            command.args([
                "-NoLogo",
                "-NoExit",
                "-Command",
                include_str!("powershell_prompt.ps1"),
            ]);
            command
        } else {
            CommandBuilder::new_default_prog()
        };
        command.cwd(cwd);
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        command.env_remove(sdedit_control::SOCKET_ENV);
        if let Some(socket) = control {
            command.env(sdedit_control::SOCKET_ENV, socket);
            command.env(sdedit_control::PANE_ENV, &id);
            if let Ok(executable) = std::env::current_exe() {
                if let Some(path) = bundled_control_path(&executable, command.get_env("PATH")) {
                    command.env("PATH", path);
                }
            }
        }
        self.spawn(id, cols, rows, command, send)
    }

    fn spawn(
        &self,
        id: String,
        cols: u16,
        rows: u16,
        command: CommandBuilder,
        send: impl Fn(PtyEvent) -> bool + Send + 'static,
    ) -> Result<(), PtyError> {
        let mut sessions = self.sessions.lock().map_err(failed)?;
        if sessions.contains_key(&id) {
            return Err(failed("Duplicate terminal session ID."));
        }
        let pair = native_pty_system()
            .openpty(size(cols, rows)?)
            .map_err(failed)?;
        let mut reader = pair.master.try_clone_reader().map_err(failed)?;
        let input = pair.master.take_writer().map_err(failed)?;
        let mut child = pair.slave.spawn_command(command).map_err(failed)?;
        drop(pair.slave);
        let mut reader_killer = child.clone_killer();
        let input = Arc::new(Mutex::new(input));
        let worker_input = Arc::downgrade(&input);
        sessions.insert(
            id.clone(),
            Session {
                #[cfg(any(target_os = "macos", target_os = "linux", windows))]
                shell_pid: child.process_id(),
                master: pair.master,
                input,
                killer: child.clone_killer(),
            },
        );

        let sessions_ref = Arc::clone(&self.sessions);
        let worker_id = id.clone();
        let result = thread::Builder::new()
            .name("sdedit-pty".into())
            .spawn(move || {
                let exit_code = thread::scope(|scope| {
                    let waiter = scope.spawn(move || {
                        let exit_code = child.wait().ok().map(|status| status.exit_code());
                        if let Ok(mut sessions) = sessions_ref.lock() {
                            if sessions.get(&worker_id).is_some_and(|session| {
                                std::ptr::eq(Arc::as_ptr(&session.input), worker_input.as_ptr())
                            }) {
                                let session = sessions.remove(&worker_id);
                                drop(sessions);
                                // Closing the ConPTY master lets the output-reader reach EOF on Windows.
                                drop(session);
                            }
                        }
                        exit_code
                    });
                    let mut buffer = [0; 8192];
                    loop {
                        match reader.read(&mut buffer) {
                            Ok(0) => break,
                            Ok(count) => {
                                if !send(PtyEvent::Output {
                                    data: buffer[..count].to_vec(),
                                }) {
                                    let _ = reader_killer.kill();
                                    break;
                                }
                            }
                            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {
                                continue
                            }
                            Err(_) => break,
                        }
                    }
                    drop(reader);
                    waiter.join().ok().flatten()
                });
                send(PtyEvent::Exit { exit_code });
            });
        if let Err(error) = result {
            if let Some(mut session) = sessions.remove(&id) {
                let _ = session.killer.kill();
            }
            return Err(failed(error));
        }
        Ok(())
    }

    pub fn write(&self, id: &str, data: &str) -> Result<(), PtyError> {
        let input = {
            let sessions = self.sessions.lock().map_err(failed)?;
            Arc::clone(&sessions.get(id).ok_or(PtyError::SessionEnded)?.input)
        };
        let mut input = input.lock().map_err(failed)?;
        input.write_all(data.as_bytes()).map_err(failed)
    }

    pub fn resize(&self, id: &str, cols: u16, rows: u16) -> Result<(), PtyError> {
        let sessions = self.sessions.lock().map_err(failed)?;
        sessions
            .get(id)
            .ok_or(PtyError::SessionEnded)?
            .master
            .resize(size(cols, rows)?)
            .map_err(failed)
    }

    pub fn metadata(&self, id: &str, _include_details: bool) -> Result<PtyMetadata, PtyError> {
        let sessions = self.sessions.lock().map_err(failed)?;
        let _session = sessions.get(id).ok_or(PtyError::SessionEnded)?;
        #[cfg(windows)]
        if let Some(shell) = _session.shell_pid {
            drop(sessions);
            return Ok(super::pty_metadata::read_windows(shell, _include_details));
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if let Some(shell) = _session.shell_pid {
            let foreground = _session
                .master
                .process_group_leader()
                .map(|id| id as u32)
                .unwrap_or(shell);
            drop(sessions);
            let mut metadata = super::pty_metadata::read(shell, foreground);
            if _include_details {
                super::pty_metadata::add_details(&mut metadata, shell, foreground);
            }
            return Ok(metadata);
        }
        Ok(PtyMetadata::default())
    }

    pub fn kill(&self, id: &str) -> Result<(), PtyError> {
        let session = self.sessions.lock().map_err(failed)?.remove(id);
        if let Some(mut session) = session {
            session.killer.kill().map_err(failed)?;
        }
        Ok(())
    }

    #[cfg(any(unix, windows))]
    pub fn has_session(&self, id: &str) -> bool {
        self.sessions
            .lock()
            .is_ok_and(|sessions| sessions.contains_key(id))
    }

    pub fn has_sessions(&self) -> bool {
        self.sessions
            .lock()
            .is_ok_and(|sessions| !sessions.is_empty())
    }

    pub fn kill_all(&self) {
        let sessions = self
            .sessions
            .lock()
            .map(|mut sessions| std::mem::take(&mut *sessions));
        if let Ok(sessions) = sessions {
            for (_, mut session) in sessions {
                let _ = session.killer.kill();
            }
        }
    }
}

fn bundled_control_path(
    executable: &Path,
    inherited: Option<&std::ffi::OsStr>,
) -> Option<std::ffi::OsString> {
    let directory = executable.parent()?;
    if !directory
        .join(if cfg!(windows) { "wsctl.exe" } else { "wsctl" })
        .is_file()
    {
        return None;
    }
    let inherited_paths = inherited.into_iter().flat_map(std::env::split_paths);
    std::env::join_paths(
        std::iter::once(directory.to_path_buf())
            .chain(inherited_paths.filter(|path| path != directory)),
    )
    .ok()
}

#[cfg(all(test, windows))]
#[test]
fn default_powershell_reports_directory_changes() {
    use std::{
        sync::mpsc,
        time::{Duration, Instant},
    };

    let manager = PtyManager::default();
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir(root.path().join("sub dir")).unwrap();
    let (send, receive) = mpsc::channel();
    manager
        .create(
            "prompt".into(),
            root.path(),
            100,
            30,
            None,
            None,
            move |event| send.send(event).is_ok(),
        )
        .unwrap();

    let wait_for = |needle: &str| {
        let deadline = Instant::now() + Duration::from_secs(12);
        let mut output = Vec::new();
        let mut answered_queries = 0;
        while let Ok(PtyEvent::Output { data }) =
            receive.recv_timeout(deadline.saturating_duration_since(Instant::now()))
        {
            output.extend(data);
            let text = String::from_utf8_lossy(&output);
            // PowerShell waits for the terminal's cursor-position response at startup.
            let queries = text.matches("\u{1b}[6n").count();
            for _ in answered_queries..queries {
                manager
                    .write("prompt", "\u{1b}[1;1R")
                    .map_err(|error| format!("Could not answer the cursor query: {error:?}"))?;
            }
            answered_queries = queries;
            if text.split("\u{1b}]9;9;").skip(1).any(|sequence| {
                sequence
                    .split_once(['\u{7}', '\u{1b}'])
                    .is_some_and(|(path, _)| path.trim_end_matches('"').ends_with(needle))
            }) {
                return Ok(());
            }
            if Instant::now() >= deadline {
                break;
            }
        }
        Err(String::from_utf8_lossy(&output).into_owned())
    };
    let result = wait_for("")
        .map_err(|output| format!("PowerShell did not report its initial directory: {output:?}"))
        .and_then(|()| {
            manager
                .write("prompt", "Set-Location -LiteralPath 'sub dir'\r")
                .map_err(|error| format!("Could not change the PowerShell directory: {error:?}"))
        })
        .and_then(|()| {
            wait_for("\\sub dir").map_err(|output| {
                format!("PowerShell did not report the changed directory: {output:?}")
            })
        });
    let _ = manager.kill("prompt");
    assert!(result.is_ok(), "{}", result.unwrap_err());
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};

    #[test]
    fn adds_the_app_directory_only_when_a_sibling_cli_exists() {
        let release = tempfile::tempdir().unwrap();
        let executable = release.path().join("sdedit");
        let inherited = std::env::join_paths([Path::new("/usr/bin"), release.path()]).unwrap();

        assert!(bundled_control_path(&executable, Some(&inherited)).is_none());
        std::fs::File::create(release.path().join("wsctl")).unwrap();

        let path = bundled_control_path(&executable, Some(&inherited)).unwrap();
        assert_eq!(
            std::env::split_paths(&path).collect::<Vec<_>>(),
            [release.path(), Path::new("/usr/bin")]
        );
        let path = bundled_control_path(&executable, None).unwrap();
        assert_eq!(
            std::env::split_paths(&path).collect::<Vec<_>>(),
            [release.path()]
        );
    }

    #[test]
    fn streams_startup_and_final_output_and_resizes_the_session() {
        let manager = PtyManager::default();
        let (send, receive) = mpsc::channel();
        let mut shell = CommandBuilder::new("/bin/sh");
        shell.args([
            "-c",
            "printf 'startup\\n'; IFS= read -r line; stty size; printf '%s\\n' \"$line\"; exit 7",
        ]);
        manager
            .spawn("test".into(), 80, 24, shell, move |event| {
                send.send(event).is_ok()
            })
            .unwrap();
        manager.resize("test", 100, 35).unwrap();
        manager.write("test", "日本語\n").unwrap();

        let mut output = Vec::new();
        loop {
            match receive.recv_timeout(Duration::from_secs(5)).unwrap() {
                PtyEvent::Output { data } => output.extend(data),
                PtyEvent::Exit { exit_code } => {
                    assert_eq!(exit_code, Some(7));
                    break;
                }
            }
        }

        let output = String::from_utf8(output).unwrap();
        assert!(output.contains("startup"), "{output:?}");
        assert!(output.contains("35 100"), "{output:?}");
        assert!(output.trim_end().ends_with("日本語"), "{output:?}");
        assert!(matches!(
            manager.write("test", "ignored"),
            Err(PtyError::SessionEnded)
        ));
        manager.kill("test").unwrap();
    }
    #[test]
    fn launches_a_program_with_literal_arguments() {
        let manager = PtyManager::default();
        let (send, receive) = mpsc::channel();
        let root = tempfile::tempdir().unwrap();
        manager
            .create(
                "launch".into(),
                root.path(),
                80,
                24,
                None,
                Some(sdedit_control::Launch {
                    program: "/usr/bin/printf".into(),
                    args: vec!["%s".into(), "日本語 ; $HOME".into()],
                }),
                move |event| send.send(event).is_ok(),
            )
            .unwrap();

        let mut output = Vec::new();
        loop {
            match receive.recv_timeout(Duration::from_secs(5)).unwrap() {
                PtyEvent::Output { data } => output.extend(data),
                PtyEvent::Exit { exit_code } => {
                    assert_eq!(exit_code, Some(0));
                    break;
                }
            }
        }
        assert_eq!(String::from_utf8(output).unwrap(), "日本語 ; $HOME");
    }
}
