#[cfg(any(unix, windows))]
mod statusline;

#[cfg(any(unix, windows))]
const USAGE: &str = "Usage:
  wsctl ping
  wsctl list
  wsctl status [PANE]
  wsctl wait PANE [--state STATES] [--timeout SECONDS]
  wsctl open FILE [LINE [COLUMN]]
  wsctl notify KIND MESSAGE [PANE]
  wsctl hook AGENT EVENT [ARGS...]
  wsctl statusline claude [COMMAND]
  wsctl send [--enter] [--to TITLE | PANE] TEXT
  wsctl split DIRECTION [PROGRAM [ARGS...]]
  wsctl --help | --version";

#[cfg(any(unix, windows))]
fn parse_hook_args(
    agent: &str,
    event: &str,
) -> Result<(sdedit_control::NoticeKind, &'static str, bool), &'static str> {
    let agent_label = match agent {
        "claude" => "Claude Code",
        "gemini" => "Gemini CLI",
        "codex" => "Codex CLI",
        _ => return Err("Expected agent: claude, gemini, or codex."),
    };
    let (kind, message) = match (agent_label, event) {
        ("Claude Code", "waiting") => (
            sdedit_control::NoticeKind::Notice,
            "Claude Code needs input",
        ),
        ("Claude Code", "completed") => (
            sdedit_control::NoticeKind::Completed,
            "Claude Code finished",
        ),
        ("Claude Code", "error") => (
            sdedit_control::NoticeKind::Error,
            "Claude Code reported an error",
        ),
        ("Gemini CLI", "waiting") => (sdedit_control::NoticeKind::Notice, "Gemini CLI needs input"),
        ("Gemini CLI", "completed") => {
            (sdedit_control::NoticeKind::Completed, "Gemini CLI finished")
        }
        ("Gemini CLI", "error") => (
            sdedit_control::NoticeKind::Error,
            "Gemini CLI reported an error",
        ),
        ("Codex CLI", "waiting") => (sdedit_control::NoticeKind::Notice, "Codex CLI needs input"),
        ("Codex CLI", "completed") => (sdedit_control::NoticeKind::Completed, "Codex CLI finished"),
        ("Codex CLI", "error") => (
            sdedit_control::NoticeKind::Error,
            "Codex CLI reported an error",
        ),
        _ => return Err("Expected event: waiting, completed, or error."),
    };
    Ok((kind, message, agent == "gemini"))
}

#[cfg(any(unix, windows))]
fn wait_for_pane(
    target_id: &str,
    timeout: std::time::Duration,
    interval: std::time::Duration,
    mut status_fn: impl FnMut() -> Result<Option<sdedit_control::TerminalSummary>, String>,
) -> Result<(), String> {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        if status_fn()?.is_some_and(|status| status.id == target_id) {
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            return Err(format!(
                "Timed out waiting for split terminal \"{target_id}\" to start."
            ));
        }
        std::thread::sleep(interval);
    }
}

#[cfg(any(unix, windows))]
fn wait_for_status(
    pane: &str,
    states: &[String],
    timeout: std::time::Duration,
    interval: std::time::Duration,
    mut fetch_fn: impl FnMut() -> Result<sdedit_control::TerminalSummary, String>,
) -> Result<sdedit_control::TerminalSummary, String> {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        let summary = fetch_fn()?;
        let current = summary.state.as_deref().unwrap_or("running");
        if states.iter().any(|s| s == current) {
            return Ok(summary);
        }
        if std::time::Instant::now() >= deadline {
            return Err(format!(
                "Timed out waiting for terminal \"{pane}\" to reach state [{}] (current: {current}).",
                states.join(",")
            ));
        }
        std::thread::sleep(interval);
    }
}

#[cfg(any(unix, windows))]
fn run() -> Result<(), Box<dyn std::error::Error>> {
    use sdedit_control::{Direction, Launch, NoticeKind, Request, PANE_ENV, SOCKET_ENV};

    let mut args = std::env::args_os().skip(1);
    let command = args.next();
    match command.as_deref().and_then(std::ffi::OsStr::to_str) {
        Some("--help" | "-h" | "help") => {
            println!("{USAGE}");
            return Ok(());
        }
        Some("--version" | "-V") => {
            println!("wsctl {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some("hook") => {
            let agent = args
                .next()
                .ok_or("Expected agent name (claude, gemini, or codex).")?
                .into_string()
                .map_err(|_| "Expected UTF-8 agent name.")?;
            let event = args
                .next()
                .ok_or("Expected event name (waiting, completed, or error).")?
                .into_string()
                .map_err(|_| "Expected UTF-8 event name.")?;
            // B2: Codex などが末尾に渡す追加引数（JSON 等）は受け入れて無視する
            let (kind, message, emit_empty_json) = parse_hook_args(&agent, &event)?;
            if let (Some(socket), Ok(pane)) =
                (std::env::var_os(SOCKET_ENV), std::env::var(PANE_ENV))
            {
                if !pane.is_empty() {
                    let request = Request::Notify {
                        pane,
                        kind,
                        message: message.into(),
                    };
                    let _ = send_request(&socket, &request);
                }
            }
            if emit_empty_json {
                println!("{{}}");
            }
            return Ok(());
        }
        Some("statusline") => {
            if args.next().as_deref() != Some(std::ffi::OsStr::new("claude")) {
                return Err("Expected agent: claude.".into());
            }
            let command = args.next();
            if args.next().is_some() {
                return Err("Quote the status line command as one argument.".into());
            }
            std::process::exit(statusline::run(command));
        }
        Some("wait") => {
            let pane = args
                .next()
                .ok_or("Usage: wsctl wait PANE [--state STATES] [--timeout SECONDS]")?
                .into_string()
                .map_err(|_| "Invalid pane ID.")?;
            let mut states: Vec<String> =
                vec!["completed".into(), "waiting".into(), "error".into()];
            let mut timeout_secs: u64 = 300;
            while let Some(arg) = args.next() {
                let text = arg.into_string().map_err(|_| "Expected UTF-8 arguments.")?;
                match text.as_str() {
                    "--state" => {
                        let raw = args
                            .next()
                            .ok_or("Expected comma-separated states after --state.")?
                            .into_string()
                            .map_err(|_| "Expected UTF-8 states.")?;
                        states = raw
                            .split(',')
                            .map(|s| s.trim().to_owned())
                            .filter(|s| !s.is_empty())
                            .collect();
                        if states.is_empty()
                            || !states.iter().all(|s| {
                                matches!(
                                    s.as_str(),
                                    "idle" | "running" | "waiting" | "completed" | "error"
                                )
                            })
                        {
                            return Err("States must be one or more of: idle, running, waiting, completed, error.".into());
                        }
                    }
                    "--timeout" => {
                        let raw = args
                            .next()
                            .ok_or("Expected seconds after --timeout.")?
                            .into_string()
                            .map_err(|_| "Expected numeric timeout.")?;
                        timeout_secs = raw.parse().map_err(|_| "Invalid timeout seconds.")?;
                    }
                    _ => return Err("Unexpected argument for wsctl wait.".into()),
                }
            }
            let path =
                std::env::var_os(SOCKET_ENV).ok_or("Run wsctl inside an sdedit terminal.")?;
            let summary = wait_for_status(
                &pane,
                &states,
                std::time::Duration::from_secs(timeout_secs),
                std::time::Duration::from_millis(500),
                || {
                    let res = send_request(
                        &path,
                        &Request::Status {
                            pane: Some(pane.clone()),
                        },
                    )
                    .map_err(|e| e.to_string())?;
                    if let Some(error) = res.error {
                        return Err(error);
                    }
                    res.status
                        .ok_or_else(|| "Missing status in response.".to_owned())
                },
            )?;
            println!(
                "{}\tstate={}\telapsed={}s",
                summary.id,
                summary.state.as_deref().unwrap_or("running"),
                summary.elapsed_secs.unwrap_or(0)
            );
            return Ok(());
        }
        _ => {}
    }
    let request = match command.as_deref().and_then(std::ffi::OsStr::to_str) {
        Some("ping") => Request::Ping,
        Some("list") => Request::List,
        Some("status") => {
            let pane = match args.next() {
                Some(arg) => Some(arg.into_string().map_err(|_| "Invalid pane ID.")?),
                None => std::env::var(PANE_ENV).ok(),
            };
            Request::Status { pane }
        }
        Some("open") => {
            let path = args.next().ok_or("Expected a file path.")?;
            let path = std::env::current_dir()?.join(path);
            let mut number = || -> Result<Option<u32>, Box<dyn std::error::Error>> {
                args.next()
                    .map(|value| {
                        let value: u32 =
                            value.to_str().ok_or("Invalid line or column.")?.parse()?;
                        if value == 0 {
                            return Err("Line and column start at 1.".into());
                        }
                        Ok(value)
                    })
                    .transpose()
            };
            Request::Open {
                pane: std::env::var(PANE_ENV).ok(),
                path,
                line: number()?,
                column: number()?,
            }
        }
        Some("notify") => {
            let kind = match args.next().as_deref().and_then(std::ffi::OsStr::to_str) {
                Some("notice") => NoticeKind::Notice,
                Some("completed") => NoticeKind::Completed,
                Some("error") => NoticeKind::Error,
                _ => return Err("Expected notice, completed, or error.".into()),
            };
            let message = args
                .next()
                .ok_or("Expected a notification message.")?
                .into_string()
                .map_err(|_| "Expected a UTF-8 notification message.")?;
            let pane = match args.next() {
                Some(pane) => pane.into_string().map_err(|_| "Invalid pane ID.")?,
                None => std::env::var(PANE_ENV)
                    .map_err(|_| "Specify a pane ID or run from an sdedit terminal.")?,
            };
            Request::Notify {
                pane,
                kind,
                message,
            }
        }
        Some("split") => {
            let direction = match args.next().as_deref().and_then(std::ffi::OsStr::to_str) {
                Some("left") => Direction::Left,
                Some("right") => Direction::Right,
                Some("up") => Direction::Above,
                Some("down") => Direction::Below,
                _ => return Err("Expected left, right, up, or down.".into()),
            };
            let launch = if let Some(program) = args.next() {
                let program = program
                    .into_string()
                    .map_err(|_| "Expected a UTF-8 executable name.")?;
                let arguments = args
                    .by_ref()
                    .map(|arg| arg.into_string().map_err(|_| "Expected UTF-8 arguments."))
                    .collect::<Result<Vec<_>, _>>()?;
                Some(Launch {
                    program,
                    args: arguments,
                })
            } else {
                None
            };
            Request::Split {
                pane: std::env::var(PANE_ENV)?,
                direction,
                cwd: std::env::current_dir()?,
                launch,
            }
        }
        Some("send") => {
            let mut enter = false;
            let mut to: Option<String> = None;
            let mut positional = Vec::new();
            while let Some(arg) = args.next() {
                let text = arg
                    .into_string()
                    .map_err(|_| "Expected UTF-8 arguments.")?;
                match text.as_str() {
                    "--enter" => enter = true,
                    "--to" => {
                        let name = args
                            .next()
                            .ok_or("Expected a terminal title after --to.")?
                            .into_string()
                            .map_err(|_| "Expected a UTF-8 terminal title.")?;
                        to = Some(name);
                    }
                    _ => positional.push(text),
                }
            }
            let (pane, text) = if to.is_some() {
                if positional.len() != 1 {
                    return Err("Usage: wsctl send [--enter] --to TITLE TEXT".into());
                }
                (None, positional.remove(0))
            } else {
                if positional.len() != 2 {
                    return Err("Usage: wsctl send [--enter] PANE TEXT".into());
                }
                let pane = positional.remove(0);
                let text = positional.remove(0);
                (Some(pane), text)
            };
            Request::Send {
                pane,
                to,
                text,
                enter,
            }
        }
        _ => {
            return Err("Usage: wsctl ping | wsctl list | wsctl open FILE [LINE [COLUMN]] | wsctl notify KIND MESSAGE [PANE] | wsctl send [--enter] [--to TITLE | PANE] TEXT | wsctl split DIRECTION [PROGRAM [ARGS...]]".into())
        }
    };
    if args.next().is_some() {
        return Err("Unexpected argument.".into());
    }
    let path = std::env::var_os(SOCKET_ENV).ok_or("Run wsctl inside an sdedit terminal.")?;
    let response = send_request(&path, &request)?;
    if let Some(error) = response.error {
        return Err(error.into());
    }
    if let Some(terminals) = response.terminals {
        for terminal in terminals {
            let enter_flag = if terminal.allow_enter { "on" } else { "off" };
            let state = terminal.state.as_deref().unwrap_or("running");
            println!(
                "{}\t{}\tenter={}\tstate={}",
                terminal.id, terminal.title, enter_flag, state
            );
        }
    } else if let Some(status) = response.status {
        println!(
            "{}\tstate={}\telapsed={}s",
            status.id,
            status.state.as_deref().unwrap_or("running"),
            status.elapsed_secs.unwrap_or(0)
        );
    } else if let Some(pane) = response.pane {
        // B3/C3: split で返された ID が status に現れるまで待機する
        wait_for_pane(
            &pane,
            std::time::Duration::from_secs(5),
            std::time::Duration::from_millis(100),
            || {
                let res = send_request(
                    &path,
                    &Request::Status {
                        pane: Some(pane.clone()),
                    },
                )
                .map_err(|e| e.to_string())?;
                if let Some(error) = res.error {
                    if error == "Terminal session has ended or does not exist." {
                        return Ok(None);
                    }
                    return Err(error);
                }
                res.status
                    .map(Some)
                    .ok_or_else(|| "Missing status in response.".into())
            },
        )?;
        println!("{pane}");
    } else {
        println!("ok");
    }
    Ok(())
}

#[cfg(unix)]
fn send_request(
    path: &std::ffi::OsStr,
    request: &sdedit_control::Request,
) -> std::io::Result<sdedit_control::Response> {
    use std::{os::unix::net::UnixStream, time::Duration};
    let mut stream = UnixStream::connect(path)?;
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    sdedit_control::write_message(&mut stream, request)?;
    sdedit_control::read_response(stream)
}

#[cfg(windows)]
use sdedit_control::windows_pipe::request as send_request;

#[cfg(not(any(unix, windows)))]
fn run() -> Result<(), Box<dyn std::error::Error>> {
    Err("This build does not support local control on this platform.".into())
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("wsctl: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(all(test, any(unix, windows)))]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn parses_hook_agents_and_events_with_expected_json_output_flag() {
        let (_, msg, json) = parse_hook_args("claude", "waiting").unwrap();
        assert!(msg.contains("Claude Code"));
        assert!(!json);

        let (_, msg, json) = parse_hook_args("gemini", "completed").unwrap();
        assert!(msg.contains("Gemini CLI"));
        assert!(json);

        let (_, msg, json) = parse_hook_args("codex", "completed").unwrap();
        assert!(msg.contains("Codex CLI"));
        assert!(!json);

        assert!(parse_hook_args("unknown", "completed").is_err());
        assert!(parse_hook_args("claude", "unknown").is_err());
    }

    #[test]
    fn wait_for_pane_polls_until_split_terminal_registers_or_times_out() {
        let mut attempts = 0usize;
        let ok = wait_for_pane(
            "pane-new",
            Duration::from_millis(200),
            Duration::from_millis(5),
            || {
                attempts += 1;
                if attempts < 3 {
                    Ok(None)
                } else {
                    Ok(Some(sdedit_control::TerminalSummary {
                        id: "pane-new".into(),
                        title: "Terminal".into(),
                        allow_enter: false,
                        state: Some("running".into()),
                        elapsed_secs: Some(0),
                    }))
                }
            },
        );
        assert!(ok.is_ok());
        assert_eq!(attempts, 3);

        let timed_out = wait_for_pane(
            "never",
            Duration::from_millis(20),
            Duration::from_millis(5),
            || Ok(None),
        );
        assert!(timed_out.is_err());

        let failed = wait_for_pane(
            "pane-new",
            Duration::from_millis(200),
            Duration::from_millis(5),
            || Err("Permission denied.".into()),
        );
        assert_eq!(failed.unwrap_err(), "Permission denied.");
    }

    #[test]
    fn wait_for_status_returns_when_matching_state_arrives() {
        let mut polls = 0usize;
        let result = wait_for_status(
            "p1",
            &["completed".into(), "waiting".into()],
            Duration::from_millis(200),
            Duration::from_millis(5),
            || {
                polls += 1;
                Ok(sdedit_control::TerminalSummary {
                    id: "p1".into(),
                    title: "agent".into(),
                    allow_enter: false,
                    state: Some(if polls < 3 { "running" } else { "completed" }.into()),
                    elapsed_secs: Some(polls as u64),
                })
            },
        )
        .unwrap();
        assert_eq!(result.state.as_deref(), Some("completed"));
        assert_eq!(polls, 3);
    }
}
