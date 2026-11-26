#[cfg(unix)]
fn run() -> Result<(), Box<dyn std::error::Error>> {
    use sdedit_control::{Request, Response, MAX_MESSAGE, SOCKET_ENV};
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
                path,
                line: number()?,
                column: number()?,
            }
        }
        _ => return Err("Usage: wsctl ping | wsctl open FILE [LINE [COLUMN]]".into()),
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
