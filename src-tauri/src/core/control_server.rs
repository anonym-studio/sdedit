use sdedit_control::{Request, Response, MAX_MESSAGE};
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::Duration,
};

pub struct ControlServer {
    directory: tempfile::TempDir,
    stopped: Arc<AtomicBool>,
}

impl ControlServer {
    pub fn start(
        handle: impl Fn(Request) -> Result<(), String> + Send + 'static,
    ) -> std::io::Result<Self> {
        let directory = tempfile::Builder::new()
            .prefix("sdedit-")
            .tempdir_in("/tmp")?;
        std::fs::set_permissions(directory.path(), std::fs::Permissions::from_mode(0o700))?;
        let listener = UnixListener::bind(directory.path().join("control.sock"))?;
        listener.set_nonblocking(true)?;
        let stopped = Arc::new(AtomicBool::new(false));
        let worker = stopped.clone();
        thread::Builder::new()
            .name("sdedit-control".into())
            .spawn(move || {
                while !worker.load(Ordering::Acquire) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let _ = serve(stream, &|request| {
                                if worker.load(Ordering::Acquire) {
                                    return Err("The control socket is closed.".into());
                                }
                                handle(request)
                            });
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(20))
                        }
                        Err(_) => break,
                    }
                }
            })?;
        Ok(Self { directory, stopped })
    }

    pub fn socket_path(&self) -> std::path::PathBuf {
        self.directory.path().join(Path::new("control.sock"))
    }
}

impl Drop for ControlServer {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
    }
}

fn serve(
    mut stream: UnixStream,
    handle: &impl Fn(Request) -> Result<(), String>,
) -> std::io::Result<()> {
    let timeout = Some(Duration::from_secs(1));
    stream.set_read_timeout(timeout)?;
    stream.set_write_timeout(timeout)?;
    let mut line = Vec::new();
    BufReader::new(&stream)
        .take(MAX_MESSAGE)
        .read_until(b'\n', &mut line)?;
    let outcome = if line.last() == Some(&b'\n') {
        serde_json::from_slice(&line)
            .map_err(|error| error.to_string())
            .and_then(handle)
    } else {
        Err("Missing newline or request exceeds size limit.".into())
    };
    serde_json::to_writer(
        &mut stream,
        &Response {
            error: outcome.err(),
        },
    )?;
    stream.write_all(b"\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_one_json_request_and_removes_the_socket_on_drop() {
        let server = ControlServer::start(|request| match request {
            Request::Ping => Ok(()),
            _ => Err("Unexpected request.".into()),
        })
        .unwrap();
        let path = server.socket_path();
        assert_eq!(
            std::fs::metadata(path.parent().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        let mut client = UnixStream::connect(&path).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        client.write_all(b"{\"action\":\"ping\"}\n").unwrap();
        let mut reply = String::new();
        BufReader::new(client).read_line(&mut reply).unwrap();
        assert!(serde_json::from_str::<Response>(&reply)
            .unwrap()
            .error
            .is_none());
        drop(server);
        assert!(!path.exists());
    }
}
