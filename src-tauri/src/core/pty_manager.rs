use super::pty_metadata::PtyMetadata;
use portable_pty::{native_pty_system, ChildKiller, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use std::{
    collections::HashMap,
    io::{Read, Write},
    path::Path,
    sync::{mpsc, Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

type Sessions = Arc<Mutex<HashMap<String, Session>>>;

#[derive(Clone, Default)]
pub struct PtyManager {
    sessions: Sessions,
}

/// AG-15: 端末の前面のプロセス。`shell` は、起動したシェルがプロンプト側にあること
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Foreground {
    pub shell: bool,
    pub group: u32,
}

struct Session {
    #[cfg(any(unix, windows))]
    shell_pid: Option<u32>,
    /// シェルとして起動した端末だけが前面の判定の対象
    #[cfg_attr(windows, allow(dead_code))]
    is_shell: bool,
    /// 最初に Enter が入力された時のシェルのプロセス名。`exec` で置き換わると一致しなくなる
    #[cfg_attr(windows, allow(dead_code))]
    shell_name: Option<String>,
    master: Box<dyn MasterPty + Send>,
    input: Arc<Mutex<Box<dyn Write + Send>>>,
    killer: Box<dyn ChildKiller + Send + Sync>,
}

impl Session {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn foreground(&self) -> Option<Foreground> {
        if !self.is_shell {
            return None;
        }
        let shell = self.shell_pid?;
        let group = u32::try_from(self.master.process_group_leader()?).ok()?;
        let unchanged = || {
            self.shell_name.as_ref().is_none_or(|name| {
                super::pty_metadata::read(shell, shell).process.as_ref() == Some(name)
            })
        };
        Some(Foreground {
            shell: group == shell && unchanged(),
            group,
        })
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    fn foreground(&self) -> Option<Foreground> {
        None
    }

    fn remember_shell_name(&mut self, data: &str) {
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if self.is_shell && self.shell_name.is_none() && data.contains('\r') {
            if let Some(shell) = self.shell_pid {
                self.shell_name = super::pty_metadata::read(shell, shell).process;
            }
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        let _ = data;
    }

    fn terminate(&mut self) -> Result<(), PtyError> {
        #[cfg(unix)]
        if let Some(shell) = self
            .shell_pid
            .and_then(|pid| libc::pid_t::try_from(pid).ok())
        {
            return terminate_unix_session(shell).or_else(|_| self.killer.kill().map_err(failed));
        }
        self.killer.kill().map_err(failed)
    }
}

#[cfg(unix)]
const TERMINATE_GRACE_PERIOD: Duration = Duration::from_millis(1500);
#[cfg(unix)]
const TERMINATE_POLL_INTERVAL: Duration = Duration::from_millis(50);

#[cfg(unix)]
fn terminate_unix_session(sid: libc::pid_t) -> Result<(), PtyError> {
    use std::{io, process::Command};

    fn collect_session_groups(sid: libc::pid_t) -> HashMap<libc::pid_t, libc::pid_t> {
        let listing = Command::new("/bin/ps").args(["-axo", "pid="]).output();
        let mut groups = HashMap::new();
        let process_ids = listing
            .as_ref()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout))
            .unwrap_or_default();
        for pid in std::iter::once(sid).chain(
            process_ids
                .split_whitespace()
                .filter_map(|pid| pid.parse::<libc::pid_t>().ok()),
        ) {
            // Check session membership before signaling so a separate terminal is never targeted.
            unsafe {
                if pid > 0 && libc::getsid(pid) == sid {
                    let group = libc::getpgid(pid);
                    if group > 0 && libc::getsid(pid) == sid {
                        groups.insert(group, pid);
                    }
                }
            }
        }
        groups
    }

    fn signal_session(sid: libc::pid_t, signal: libc::c_int) -> io::Result<bool> {
        let groups = collect_session_groups(sid);
        let mut signaled = false;
        for (&group, &member) in &groups {
            if unsafe { libc::getsid(member) != sid || libc::getpgid(member) != group } {
                continue;
            }
            if unsafe { libc::kill(-group, signal) } == -1 {
                let error = io::Error::last_os_error();
                if error.raw_os_error() != Some(libc::ESRCH) {
                    return Err(error);
                }
            } else {
                signaled = true;
            }
        }
        Ok(signaled)
    }

    if signal_session(sid, libc::SIGHUP).map_err(failed)? {
        let deadline = Instant::now() + TERMINATE_GRACE_PERIOD;
        // SIGHUP で正常終了するプロセスは即座に完了し、保存処理等にも猶予を与える（N12）
        while Instant::now() < deadline {
            thread::sleep(TERMINATE_POLL_INTERVAL);
            if !signal_session(sid, 0).unwrap_or(false) {
                return Ok(());
            }
        }
        signal_session(sid, libc::SIGKILL).map_err(failed)?;
    }
    Ok(())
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

const PTY_READ_BYTES: usize = 8192;
const PTY_BATCH_BYTES: usize = 64 * 1024;
const PTY_BATCH_INTERVAL: Duration = Duration::from_millis(8);

fn send_output(queue: mpsc::Receiver<Vec<u8>>, send: impl Fn(PtyEvent) -> bool) -> bool {
    let Ok(first) = queue.recv() else { return true };
    if !send(PtyEvent::Output { data: first }) {
        return false;
    }
    let mut last_sent = Instant::now();
    while let Ok(mut batch) = queue.recv() {
        let now = Instant::now();
        // 直前の送信から間が空いている場合は対話エコーの遅延を防ぐため待たずに送る（N10）
        if now.saturating_duration_since(last_sent) >= PTY_BATCH_INTERVAL {
            while batch.len() <= PTY_BATCH_BYTES - PTY_READ_BYTES {
                let Ok(chunk) = queue.try_recv() else {
                    break;
                };
                batch.extend(chunk);
            }
        } else {
            let deadline = last_sent + PTY_BATCH_INTERVAL;
            while batch.len() <= PTY_BATCH_BYTES - PTY_READ_BYTES {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    break;
                }
                let Ok(chunk) = queue.recv_timeout(remaining) else {
                    break;
                };
                batch.extend(chunk);
            }
        }
        if !send(PtyEvent::Output { data: batch }) {
            return false;
        }
        last_sent = Instant::now();
    }
    true
}

#[cfg(test)]
#[test]
fn pty_output_sends_interactive_chunks_immediately_after_idle_gap() {
    let (sender, queue) = mpsc::channel();
    let (sent_tx, sent_rx) = mpsc::channel();
    let worker = thread::spawn(move || {
        send_output(queue, |event| {
            if let PtyEvent::Output { data } = event {
                let _ = sent_tx.send((Instant::now(), data));
            }
            true
        })
    });

    sender.send(b"a".to_vec()).unwrap();
    let (_, first) = sent_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    assert_eq!(first, b"a");

    // 集約間隔以上空けてから単発のキーエコーを送ると、8ms 待たずに即座に届く
    thread::sleep(PTY_BATCH_INTERVAL + Duration::from_millis(8));
    let started = Instant::now();
    sender.send(b"b".to_vec()).unwrap();
    let (arrived, second) = sent_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    assert_eq!(second, b"b");
    assert!(
        arrived.saturating_duration_since(started) < PTY_BATCH_INTERVAL,
        "interactive echo waited too long: {:?}",
        arrived.saturating_duration_since(started)
    );

    drop(sender);
    assert!(worker.join().unwrap());
}

#[cfg(test)]
#[test]
fn pty_output_batches_preserve_bytes_and_send_the_first_chunk_separately() {
    let (sender, queue) = mpsc::channel();
    let chunks: Vec<_> = (0..20).map(|byte| vec![byte; PTY_READ_BYTES]).collect();
    for chunk in &chunks {
        sender.send(chunk.clone()).unwrap();
    }
    drop(sender);
    let received = std::cell::RefCell::new(Vec::new());
    assert!(send_output(queue, |event| {
        if let PtyEvent::Output { data } = event {
            received.borrow_mut().push(data);
        }
        true
    }));
    let received = received.into_inner();
    assert_eq!(&received[0], &chunks[0]);
    assert_eq!(received.len(), 4);
    assert!(received.iter().all(|batch| batch.len() <= PTY_BATCH_BYTES));
    assert_eq!(received.concat(), chunks.concat());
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

pub enum PtyLaunch {
    DefaultShell,
    Shell(String),
    Program(sdedit_control::Launch),
}

fn build_command(target: PtyLaunch) -> Result<CommandBuilder, PtyError> {
    match target {
        PtyLaunch::Program(launch) => {
            if launch.program.is_empty() {
                return Err(failed("Expected an executable name."));
            }
            let mut command = CommandBuilder::new(launch.program);
            command.args(launch.args);
            Ok(command)
        }
        PtyLaunch::Shell(shell) => {
            if shell.is_empty() {
                return Err(failed("Expected a shell executable path."));
            }
            #[cfg(windows)]
            {
                let name = Path::new(&shell)
                    .file_name()
                    .and_then(|value| value.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                let mut command = CommandBuilder::new(shell);
                if matches!(
                    name.as_str(),
                    "powershell.exe" | "powershell" | "pwsh.exe" | "pwsh"
                ) {
                    command.args([
                        "-NoLogo",
                        "-NoExit",
                        "-Command",
                        include_str!("powershell_prompt.ps1"),
                    ]);
                }
                Ok(command)
            }
            #[cfg(not(windows))]
            {
                // 指定シェルは既定シェルと同様にログインシェルとして起動する
                let mut command = CommandBuilder::new(shell);
                command.arg("-l");
                Ok(command)
            }
        }
        PtyLaunch::DefaultShell => {
            if cfg!(windows) {
                let mut command = CommandBuilder::new("powershell.exe");
                command.args([
                    "-NoLogo",
                    "-NoExit",
                    "-Command",
                    include_str!("powershell_prompt.ps1"),
                ]);
                Ok(command)
            } else {
                Ok(CommandBuilder::new_default_prog())
            }
        }
    }
}

impl PtyManager {
    pub fn create(
        &self,
        id: String,
        cwd: &Path,
        cols: u16,
        rows: u16,
        control: Option<std::path::PathBuf>,
        launch: PtyLaunch,
        send: impl Fn(PtyEvent) -> bool + Send + 'static,
    ) -> Result<(), PtyError> {
        let is_program = matches!(launch, PtyLaunch::Program(_));
        let mut command = build_command(launch)?;
        command.cwd(cwd);
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        command.env_remove(sdedit_control::SOCKET_ENV);
        // B4: macOS の GUI 起動時はアプリ本体の PATH が狭いため、Program 直接起動時のみログインシェルの PATH を補完する（引数はシェル解釈しない）
        #[cfg(unix)]
        if is_program {
            if let Some(merged) = merge_program_path(command.get_env("PATH"), login_shell_path()) {
                command.env("PATH", merged);
            }
        }
        #[cfg(not(unix))]
        let _ = is_program;
        if let Some(socket) = control {
            command.env(sdedit_control::SOCKET_ENV, socket);
            command.env(sdedit_control::PANE_ENV, &id);
            if let Ok(executable) = std::env::current_exe() {
                if let Some(path) = bundled_control_path(&executable, command.get_env("PATH")) {
                    command.env("PATH", path);
                }
            }
        }
        self.spawn(id, cols, rows, command, !is_program, send)
    }

    pub fn foreground(&self, id: &str) -> Option<Foreground> {
        self.sessions.lock().ok()?.get(id)?.foreground()
    }

    pub fn foregrounds(&self) -> Vec<(String, Foreground)> {
        self.sessions
            .lock()
            .map(|sessions| {
                sessions
                    .iter()
                    .filter_map(|(id, session)| Some((id.clone(), session.foreground()?)))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn spawn(
        &self,
        id: String,
        cols: u16,
        rows: u16,
        command: CommandBuilder,
        is_shell: bool,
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
                #[cfg(any(unix, windows))]
                shell_pid: child.process_id(),
                is_shell,
                shell_name: None,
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
                    let (enqueue, queue) = mpsc::sync_channel(16);
                    let reader = scope.spawn(move || {
                        let mut buffer = [0; PTY_READ_BYTES];
                        loop {
                            match reader.read(&mut buffer) {
                                Ok(0) => break,
                                Ok(count) => {
                                    if enqueue.send(buffer[..count].to_vec()).is_err() {
                                        break;
                                    }
                                }
                                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {
                                    continue
                                }
                                Err(_) => break,
                            }
                        }
                    });
                    if !send_output(queue, &send) {
                        let _ = reader_killer.kill();
                    }
                    let _ = reader.join();
                    waiter.join().ok().flatten()
                });
                send(PtyEvent::Exit { exit_code });
            });
        if let Err(error) = result {
            if let Some(mut session) = sessions.remove(&id) {
                let _ = session.terminate();
            }
            return Err(failed(error));
        }
        Ok(())
    }

    pub fn write(&self, id: &str, data: &str) -> Result<(), PtyError> {
        let input = {
            let mut sessions = self.sessions.lock().map_err(failed)?;
            let session = sessions.get_mut(id).ok_or(PtyError::SessionEnded)?;
            session.remember_shell_name(data);
            Arc::clone(&session.input)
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
            session.terminate()?;
        }
        Ok(())
    }

    #[cfg(any(unix, windows))]
    pub fn has_session(&self, id: &str) -> bool {
        self.sessions
            .lock()
            .is_ok_and(|sessions| sessions.contains_key(id))
    }

    #[cfg(any(unix, windows))]
    pub fn active_session_ids(&self) -> Vec<String> {
        self.sessions
            .lock()
            .map(|sessions| sessions.keys().cloned().collect())
            .unwrap_or_default()
    }

    #[cfg(any(unix, windows))]
    pub fn active_session_pids(&self) -> Vec<(String, u32)> {
        self.sessions
            .lock()
            .map(|sessions| {
                sessions
                    .iter()
                    .filter_map(|(id, session)| session.shell_pid.map(|pid| (id.clone(), pid)))
                    .collect()
            })
            .unwrap_or_default()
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
            // 複数端末の終了猶予が直列に積み上がらないよう並行して終了する（N12）
            thread::scope(|scope| {
                for (_, mut session) in sessions {
                    scope.spawn(move || {
                        let _ = session.terminate();
                    });
                }
            });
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

/// ログインシェルの `PATH` を補った、プログラムの検索先。初回はシェルの起動を待つ
pub(crate) fn program_search_path() -> Option<std::ffi::OsString> {
    let inherited = std::env::var_os("PATH");
    #[cfg(unix)]
    return merge_program_path(inherited.as_deref(), login_shell_path());
    #[cfg(not(unix))]
    inherited
}

#[cfg(unix)]
fn login_shell_path() -> Option<&'static std::ffi::OsStr> {
    use std::{
        ffi::OsString,
        process::{Command, Stdio},
        sync::OnceLock,
    };
    static CACHED: OnceLock<Option<OsString>> = OnceLock::new();
    CACHED
        .get_or_init(|| {
            let shell = std::env::var("SHELL")
                .ok()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "/bin/sh".to_owned());
            let mut child = Command::new(&shell)
                .args(["-lc", "printf '%s' \"$PATH\""])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .ok()?;
            let deadline = Instant::now() + Duration::from_secs(2);
            loop {
                match child.try_wait() {
                    Ok(Some(status)) => {
                        if !status.success() {
                            return None;
                        }
                        let mut buf = Vec::new();
                        if let Some(mut stdout) = child.stdout.take() {
                            let _ = stdout.read_to_end(&mut buf);
                        }
                        let value = String::from_utf8(buf).ok()?;
                        if value.trim().is_empty() {
                            return None;
                        }
                        return Some(OsString::from(value));
                    }
                    Ok(None) if Instant::now() < deadline => {
                        thread::sleep(Duration::from_millis(20));
                    }
                    _ => {
                        let _ = child.kill();
                        let _ = child.wait();
                        return None;
                    }
                }
            }
        })
        .as_deref()
}

#[cfg(unix)]
fn merge_program_path(
    inherited: Option<&std::ffi::OsStr>,
    login_path: Option<&std::ffi::OsStr>,
) -> Option<std::ffi::OsString> {
    let mut seen = std::collections::HashSet::new();
    let mut merged = Vec::new();
    for source in [inherited, login_path].into_iter().flatten() {
        for dir in std::env::split_paths(source) {
            if !dir.as_os_str().is_empty() && seen.insert(dir.clone()) {
                merged.push(dir);
            }
        }
    }
    #[cfg(target_os = "macos")]
    for fallback in ["/opt/homebrew/bin", "/usr/local/bin"] {
        let dir = std::path::PathBuf::from(fallback);
        if dir.is_dir() && seen.insert(dir.clone()) {
            merged.push(dir);
        }
    }
    if merged.is_empty() {
        None
    } else {
        std::env::join_paths(merged).ok()
    }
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
            PtyLaunch::DefaultShell,
            move |event| send.send(event).is_ok(),
        )
        .unwrap();

    let wait_for = |needle: &str, limit: Duration| {
        let deadline = Instant::now() + limit;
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
    // A cold PowerShell start on a hosted runner once took longer than 12 seconds
    // (run 46159792807), so only the first report gets the longer limit.
    let result = wait_for("", Duration::from_secs(60))
        .map_err(|output| format!("PowerShell did not report its initial directory: {output:?}"))
        .and_then(|()| {
            manager
                .write("prompt", "Set-Location -LiteralPath 'sub dir'\r")
                .map_err(|error| format!("Could not change the PowerShell directory: {error:?}"))
        })
        .and_then(|()| {
            wait_for("\\sub dir", Duration::from_secs(12)).map_err(|output| {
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
            .spawn("test".into(), 80, 24, shell, false, move |event| {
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
                PtyLaunch::Program(sdedit_control::Launch {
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
        let text = String::from_utf8(output).unwrap();
        assert_eq!(text.trim_end_matches(['\r', '\n']), "日本語 ; $HOME");
    }

    #[test]
    fn configured_shell_uses_login_flag_while_explicit_program_launch_does_not() {
        let shell = build_command(PtyLaunch::Shell("/bin/zsh".into())).unwrap();
        let argv: Vec<_> = shell
            .get_argv()
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(argv, vec!["/bin/zsh", "-l"]);

        let program = build_command(PtyLaunch::Program(sdedit_control::Launch {
            program: "/bin/zsh".into(),
            args: vec![],
        }))
        .unwrap();
        let program_argv: Vec<_> = program
            .get_argv()
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(program_argv, vec!["/bin/zsh"]);
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn reports_whether_the_launched_shell_is_in_the_foreground() {
        let home = tempfile::tempdir().unwrap();
        let manager = PtyManager::default();
        let (send, receive) = mpsc::channel();
        let mut shell = CommandBuilder::new("/bin/sh");
        shell.arg("-i");
        shell.env("HOME", home.path());
        shell.cwd(home.path());
        manager
            .spawn("shell".into(), 80, 24, shell, true, move |event| {
                send.send(event).is_ok()
            })
            .unwrap();
        let mut program = CommandBuilder::new("/bin/sleep");
        program.arg("30");
        manager
            .spawn("program".into(), 80, 24, program, false, |_| true)
            .unwrap();
        assert_eq!(manager.foreground("program"), None);

        let wait_for = |expected: bool| {
            let deadline = Instant::now() + Duration::from_secs(10);
            while manager.foreground("shell").map(|value| value.shell) != Some(expected) {
                assert!(Instant::now() < deadline, "foreground shell != {expected}");
                thread::sleep(Duration::from_millis(20));
            }
        };
        // プロンプトが出るまで待ってから入力する
        receive.recv_timeout(Duration::from_secs(10)).unwrap();
        wait_for(true);
        manager.write("shell", "/bin/sleep 1\r").unwrap();
        wait_for(false);
        wait_for(true);
        // シェルを置き換えたプログラムは、同じプロセスでもシェルとして扱わない
        manager.write("shell", "exec /bin/sleep 30\r").unwrap();
        wait_for(false);
        thread::sleep(Duration::from_millis(500));
        assert_eq!(
            manager.foreground("shell").map(|value| value.shell),
            Some(false)
        );
        manager.kill_all();
    }

    #[test]
    fn closing_a_terminal_stops_descendants_that_ignore_hangup() {
        let manager = PtyManager::default();
        let (send, receive) = mpsc::channel();
        let mut shell = CommandBuilder::new("/bin/sh");
        shell.args(["-c", "trap '' HUP; /bin/sleep 30 & printf '%s\\n' $!; wait"]);
        manager
            .spawn("hangup".into(), 80, 24, shell, false, move |event| {
                send.send(event).is_ok()
            })
            .unwrap();
        let mut output = Vec::new();
        while !output.contains(&b'\n') {
            match receive.recv_timeout(Duration::from_secs(5)).unwrap() {
                PtyEvent::Output { data } => output.extend(data),
                PtyEvent::Exit { .. } => panic!("Terminal exited before producing a child PID."),
            }
        }
        let pid = String::from_utf8(output)
            .unwrap()
            .trim()
            .parse::<u32>()
            .unwrap();
        manager.kill("hangup").unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if let PtyEvent::Exit { .. } = receive.recv_timeout(remaining).unwrap() {
                break;
            }
        }
        if let Ok(process) = std::process::Command::new("/bin/ps")
            .args(["-o", "stat=", "-p", &pid.to_string()])
            .output()
        {
            let state = String::from_utf8_lossy(&process.stdout);
            assert!(
                state.trim().is_empty() || state.trim().starts_with('Z'),
                "{state}"
            );
        }
    }

    #[test]
    fn kill_all_terminates_multiple_sessions_in_parallel() {
        let manager = PtyManager::default();
        let mut receivers = Vec::new();
        for index in 0..2 {
            let (send, receive) = mpsc::channel();
            let mut shell = CommandBuilder::new("/bin/sh");
            shell.args(["-c", "trap '' HUP; printf 'ready\\n'; /bin/sleep 30"]);
            manager
                .spawn(
                    format!("parallel-{index}"),
                    80,
                    24,
                    shell,
                    false,
                    move |event| send.send(event).is_ok(),
                )
                .unwrap();
            let mut output = Vec::new();
            while !output.contains(&b'\n') {
                match receive.recv_timeout(Duration::from_secs(5)).unwrap() {
                    PtyEvent::Output { data } => output.extend(data),
                    PtyEvent::Exit { .. } => panic!("Terminal exited before becoming ready."),
                }
            }
            receivers.push(receive);
        }

        let started = Instant::now();
        manager.kill_all();
        let elapsed = started.elapsed();
        assert!(
            elapsed < TERMINATE_GRACE_PERIOD * 2 - Duration::from_millis(200),
            "kill_all appeared to terminate sessions serially: {elapsed:?}"
        );
        for receive in receivers {
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if let PtyEvent::Exit { .. } = receive.recv_timeout(remaining).unwrap() {
                    break;
                }
            }
        }
    }

    #[test]
    fn merge_program_path_appends_login_entries_without_duplicates() {
        let inherited = std::ffi::OsStr::new("/usr/bin:/bin");
        let login = std::ffi::OsStr::new("/opt/custom/bin:/usr/bin:/Users/test/.local/bin");
        let merged = merge_program_path(Some(inherited), Some(login)).unwrap();
        let entries: Vec<_> = std::env::split_paths(&merged).collect();
        assert_eq!(entries[0], std::path::PathBuf::from("/usr/bin"));
        assert_eq!(entries[1], std::path::PathBuf::from("/bin"));
        assert_eq!(entries[2], std::path::PathBuf::from("/opt/custom/bin"));
        assert_eq!(
            entries[3],
            std::path::PathBuf::from("/Users/test/.local/bin")
        );
        // /usr/bin が重複しないこと
        assert_eq!(
            entries
                .iter()
                .filter(|p| *p == &std::path::PathBuf::from("/usr/bin"))
                .count(),
            1
        );
    }
}
