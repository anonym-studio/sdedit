//! `wsctl` の要求の処理（CT1）。受け付けは制御の待ち受けのスレッドで行い、画面の操作は
//! [`Command`] にしてウィンドウに渡す。権限の確認は今の版と同じ。

use std::{path::PathBuf, sync::Arc};

use async_channel::Sender;
use sdedit_control::{Direction, Launch, NoticeKind, Request, Response};
use sdedit_core::{
    paths::canonicalize,
    pty_manager::PtyManager,
    terminal_control::{generate_session_id, resolve_sender_session, TerminalControl},
    usage::Usage,
};

use crate::status::State;

/// ウィンドウで行う操作。
pub enum Command {
    Split {
        pane: String,
        new_pane: String,
        direction: Direction,
        cwd: PathBuf,
        launch: Option<Launch>,
    },
    Notify {
        pane: String,
        state: State,
        message: String,
    },
    Send {
        pane: String,
        text: String,
        enter: bool,
    },
    Open {
        path: PathBuf,
        line: u32,
        column: u32,
    },
}

pub struct Handler {
    pub pty: PtyManager,
    pub control: Arc<TerminalControl>,
    pub root: PathBuf,
    pub commands: Sender<Command>,
    pub usage: Arc<Usage>,
}

const ENDED: &str = "Terminal session has ended or does not exist.";

impl Handler {
    /// 呼び出し元が、このウィンドウの端末の中で動いていることを確かめる。
    fn origin(&self, peer_pid: Option<u32>) -> Result<String, String> {
        if !self.control.is_enabled() {
            return Err("Inter-terminal control is disabled in Settings.".into());
        }
        resolve_sender_session(peer_pid, &self.pty.active_session_pids()).ok_or_else(|| {
            "Only processes running inside an sdedit terminal may run this command.".to_owned()
        })
    }

    fn pane(&self, pane: &str) -> Result<(), String> {
        self.pty
            .has_session(pane)
            .then_some(())
            .ok_or_else(|| ENDED.to_owned())
    }

    fn deliver(&self, command: Command) -> Result<(), String> {
        self.commands
            .send_blocking(command)
            .map_err(|_| "The window has been closed.".to_owned())
    }

    pub fn handle(&self, request: Request, peer_pid: Option<u32>) -> Response {
        self.respond(request, peer_pid)
            .unwrap_or_else(Response::err)
    }

    fn respond(&self, request: Request, peer_pid: Option<u32>) -> Result<Response, String> {
        match request {
            Request::Ping => Ok(Response::ok()),
            Request::List => {
                self.origin(peer_pid)?;
                let active = self.pty.active_session_ids();
                Ok(Response {
                    terminals: Some(self.control.list_terminals(&active)),
                    ..Response::ok()
                })
            }
            Request::Status { pane } => {
                let sender = self.origin(peer_pid)?;
                let active = self.pty.active_session_ids();
                let status = self.control.get_status(&active, &pane.unwrap_or(sender))?;
                Ok(Response {
                    status: Some(status),
                    ..Response::ok()
                })
            }
            Request::Split {
                pane,
                direction,
                cwd,
                launch,
            } => {
                self.origin(peer_pid)?;
                self.pane(&pane)?;
                let cwd = canonicalize(cwd).map_err(|error| error.to_string())?;
                if !cwd.starts_with(&self.root) || !cwd.is_dir() {
                    return Err("Select a working directory inside the workspace.".into());
                }
                let new_pane = generate_session_id();
                self.deliver(Command::Split {
                    pane,
                    new_pane: new_pane.clone(),
                    direction,
                    cwd,
                    launch,
                })?;
                Ok(Response {
                    pane: Some(new_pane),
                    ..Response::ok()
                })
            }
            Request::Notify {
                pane,
                kind,
                message,
            } => {
                self.pane(&pane)?;
                let state = match kind {
                    NoticeKind::Notice => State::Waiting,
                    NoticeKind::Completed => State::Completed,
                    NoticeKind::Error => State::Error,
                };
                let message = message
                    .chars()
                    .filter(|char| !char.is_control())
                    .take(300)
                    .collect();
                self.control.set_status(&pane, state.name());
                self.deliver(Command::Notify {
                    pane,
                    state,
                    message,
                })?;
                Ok(Response::ok())
            }
            Request::Send {
                pane,
                to,
                text,
                enter,
            } => {
                self.origin(peer_pid)?;
                if text.is_empty() || text.chars().any(char::is_control) {
                    return Err("Send expects nonempty, single-line printable text.".into());
                }
                let active = self.pty.active_session_ids();
                let pane = match (pane, to) {
                    (Some(pane), None) => pane,
                    (None, Some(title)) => self.control.resolve_by_title(&active, &title)?,
                    _ => return Err("Specify either a pane ID or --to TITLE.".into()),
                };
                self.pane(&pane)?;
                if enter && !self.control.is_enter_allowed(&pane) {
                    return Err("Enter submission is not allowed for the target terminal. Enable it from the terminal's context menu.".into());
                }
                self.control.accept_send(&pane, enter);
                self.deliver(Command::Send { pane, text, enter })?;
                Ok(Response::ok())
            }
            Request::Open {
                pane,
                path,
                line,
                column,
            } => {
                if let Some(pane) = &pane {
                    self.pane(pane)?;
                }
                if !path.is_absolute() {
                    return Err("Expected an absolute file path.".into());
                }
                let path = canonicalize(path).map_err(|error| error.to_string())?;
                if !path.starts_with(&self.root) || !path.is_file() {
                    return Err("Select a file inside the workspace.".into());
                }
                if line == Some(0) || column == Some(0) {
                    return Err("Line and column start at 1.".into());
                }
                self.deliver(Command::Open {
                    path,
                    line: line.unwrap_or(1),
                    column: column.unwrap_or(1),
                })?;
                Ok(Response::ok())
            }
            Request::Usage {
                pane,
                five_hour,
                seven_day,
            } => {
                self.pane(&pane)?;
                let value = |window: Option<sdedit_control::UsageWindow>| {
                    window.map(|window| (window.used_percent, window.resets_at))
                };
                self.usage.report_claude(value(five_hour), value(seven_day));
                Ok(Response::ok())
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use sdedit_core::pty_manager::PtyLaunch;

    struct Fixture {
        handler: Handler,
        commands: async_channel::Receiver<Command>,
        folder: tempfile::TempDir,
        pid: u32,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            self.handler.pty.kill_all();
        }
    }

    fn fixture() -> Fixture {
        let folder = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        let pty = PtyManager::default();
        pty.create(
            "one".into(),
            &root,
            40,
            5,
            None,
            PtyLaunch::Program(Launch {
                program: "/bin/sleep".into(),
                args: vec!["30".into()],
            }),
            |_| true,
        )
        .unwrap();
        let pid = pty.active_session_pids()[0].1;
        let (sender, commands) = async_channel::unbounded();
        let handler = Handler {
            pty,
            control: Arc::default(),
            root,
            commands: sender,
            usage: Arc::new(Usage::new(sdedit_core::usage::Host {
                home: None,
                codex_home: None,
                search_path: || None,
                roots: Box::new(Vec::new),
                visible: Box::new(|| false),
                changed: Box::new(|_| {}),
            })),
        };
        Fixture {
            handler,
            commands,
            folder,
            pid,
        }
    }

    fn send(enter: bool, text: &str) -> Request {
        Request::Send {
            pane: Some("one".into()),
            to: None,
            text: text.into(),
            enter,
        }
    }

    #[test]
    fn only_processes_inside_a_terminal_may_control_other_terminals() {
        let fixture = fixture();
        let handler = &fixture.handler;
        assert!(handler.handle(Request::Ping, None).error.is_none());
        let outside = std::process::id();
        for request in [Request::List, send(false, "echo")] {
            let error = handler.handle(request, Some(outside)).error.unwrap();
            assert!(error.contains("inside an sdedit terminal"), "{error}");
        }
        let listed = handler.handle(Request::List, Some(fixture.pid));
        assert_eq!(listed.terminals.unwrap()[0].id, "one");
        handler.control.set_enabled(false);
        let error = handler.handle(Request::List, Some(fixture.pid)).error;
        assert!(error.unwrap().contains("disabled"));
        assert!(fixture.commands.is_empty());
    }

    #[test]
    fn enter_needs_permission_and_text_must_be_one_printable_line() {
        let fixture = fixture();
        let (handler, pid) = (&fixture.handler, Some(fixture.pid));
        assert!(handler.handle(send(true, "ls"), pid).error.is_some());
        assert!(handler.handle(send(false, "ls\nrm"), pid).error.is_some());
        assert!(handler.handle(send(false, ""), pid).error.is_some());
        assert!(fixture.commands.is_empty());
        handler.control.set_enter_allowed("one", true);
        assert!(handler.handle(send(true, "ls"), pid).error.is_none());
        assert!(matches!(
            fixture.commands.try_recv(),
            Ok(Command::Send { enter: true, .. })
        ));
        // 直後の `wsctl wait` が、前の状態で戻らない。
        let status = handler.handle(Request::Status { pane: None }, pid).status;
        assert_eq!(status.unwrap().state.as_deref(), Some("running"));
    }

    #[test]
    fn splits_only_inside_the_folder_and_passes_notices_on() {
        let fixture = fixture();
        let (handler, pid) = (&fixture.handler, Some(fixture.pid));
        let split = |cwd: PathBuf| Request::Split {
            pane: "one".into(),
            direction: Direction::Right,
            cwd,
            launch: None,
        };
        let outside = handler.handle(split("/".into()), pid);
        assert!(outside.error.unwrap().contains("inside the workspace"));
        let inside = handler.handle(split(fixture.folder.path().into()), pid);
        assert!(inside.pane.is_some());
        assert!(matches!(
            fixture.commands.try_recv(),
            Ok(Command::Split { .. })
        ));
        let notify = |pane: &str| Request::Notify {
            pane: pane.into(),
            kind: NoticeKind::Completed,
            message: "done\x1b[31m".into(),
        };
        assert!(handler.handle(notify("gone"), None).error.is_some());
        assert!(handler.handle(notify("one"), None).error.is_none());
        assert!(matches!(
            fixture.commands.try_recv(),
            Ok(Command::Notify { state: State::Completed, message, .. }) if message == "done[31m"
        ));
    }

    #[test]
    fn opens_only_files_inside_the_folder() {
        let fixture = fixture();
        let handler = &fixture.handler;
        let inside = fixture.folder.path().join("a.txt");
        std::fs::write(&inside, "a").unwrap();
        let open = |path: PathBuf, line: Option<u32>| {
            handler.handle(
                Request::Open {
                    pane: None,
                    path,
                    line,
                    column: None,
                },
                None,
            )
        };
        assert!(open("/etc/hosts".into(), None).error.is_some());
        assert!(open("a.txt".into(), None).error.is_some());
        assert!(open(inside.clone(), Some(0)).error.is_some());
        assert!(open(inside, Some(3)).error.is_none());
        assert!(matches!(
            fixture.commands.try_recv(),
            Ok(Command::Open {
                line: 3,
                column: 1,
                ..
            })
        ));
    }
}
