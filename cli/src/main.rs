#[cfg(any(unix, windows))]
fn run() -> Result<(), Box<dyn std::error::Error>> {
    use sdedit_control::{Direction, Launch, NoticeKind, Request, PANE_ENV, SOCKET_ENV};

    let mut args = std::env::args_os().skip(1);
    let command = args.next();
    let request = match command.as_deref().and_then(std::ffi::OsStr::to_str) {
        Some("ping") => Request::Ping,
        Some("list") => Request::List,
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
            println!("{}\t{}\tenter={}", terminal.id, terminal.title, enter_flag);
        }
    } else if let Some(pane) = response.pane {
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
    sdedit_control::read_message(stream)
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
