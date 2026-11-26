#[cfg(unix)]
fn run() -> Result<(), Box<dyn std::error::Error>> {
    use sdedit_control::{
        Direction, Launch, NoticeKind, Request, Response, MAX_MESSAGE, PANE_ENV, SOCKET_ENV,
    };
    use std::{
        io::{BufRead, BufReader, Read, Write},
        os::unix::net::UnixStream,
        time::Duration,
    };

    let mut args = std::env::args_os().skip(1);
    let command = args.next();
    let request = match command.as_deref().and_then(std::ffi::OsStr::to_str) {
        Some("ping") => Request::Ping,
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
            let message = args.next().ok_or("Expected a notification message.")?.into_string()
                .map_err(|_| "Expected a UTF-8 notification message.")?;
            let pane = match args.next() {
                Some(pane) => pane.into_string().map_err(|_| "Invalid pane ID.")?,
                None => std::env::var(PANE_ENV).map_err(|_| "Specify a pane ID or run from an sdedit terminal.")?,
            };
            Request::Notify { pane, kind, message }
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
                let program = program.into_string().map_err(|_| "Expected a UTF-8 executable name.")?;
                let arguments = args.by_ref().map(|arg| arg.into_string().map_err(|_| "Expected UTF-8 arguments."))
                    .collect::<Result<Vec<_>, _>>()?;
                Some(Launch { program, args: arguments })
            } else { None };
            Request::Split { pane: std::env::var(PANE_ENV)?, direction, cwd: std::env::current_dir()?, launch }
        }
        Some("send") => {
            let pane = args.next().ok_or("Expected a pane ID.")?.into_string().map_err(|_| "Invalid pane ID.")?;
            let text = args.next().ok_or("Expected text to send.")?.into_string().map_err(|_| "Expected UTF-8 text.")?;
            Request::Send { pane, text }
        }
        _ => return Err("Usage: wsctl ping | wsctl open FILE [LINE [COLUMN]] | wsctl notify KIND MESSAGE [PANE] | wsctl send PANE TEXT | wsctl split DIRECTION [PROGRAM [ARGS...]]".into()),
    };
    if args.next().is_some() {
        return Err("Unexpected argument.".into());
    }
    let path = std::env::var_os(SOCKET_ENV).ok_or("Run wsctl inside an sdedit terminal.")?;
    let mut stream = UnixStream::connect(path)?;
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    let message = serde_json::to_vec(&request)?;
    if message.len() as u64 >= MAX_MESSAGE {
        return Err("Request is too large.".into());
    }
    stream.write_all(&message)?;
    stream.write_all(b"\n")?;
    let mut response = String::new();
    BufReader::new(stream)
        .take(MAX_MESSAGE)
        .read_line(&mut response)?;
    let response: Response = serde_json::from_str(&response)?;
    if let Some(error) = response.error {
        return Err(error.into());
    }
    println!("ok");
    Ok(())
}

#[cfg(not(unix))]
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
