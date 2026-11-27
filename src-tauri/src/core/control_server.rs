use sdedit_control::{read_message, write_message, Request, Response};
use std::{
    io::{self, Read},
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
    time::{Duration, Instant},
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
    let timeout = Duration::from_secs(1);
    stream.set_nonblocking(false)?;
    stream.set_write_timeout(Some(timeout))?;
    let outcome = read_message(DeadlineReader {
        stream: &stream,
        deadline: Instant::now() + timeout,
    })
    .map_err(|error| error.to_string())
    .and_then(handle);
    write_message(
        &mut stream,
        &Response {
            error: outcome.err(),
        },
    )
}

struct DeadlineReader<'a> {
    stream: &'a UnixStream,
    deadline: Instant,
}

impl Read for DeadlineReader<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(remaining))?;
        self.stream.read(buffer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};

    #[test]
    fn retires_an_idle_connection_and_serves_the_next_request() {
        let server = ControlServer::start(|request| match request {
            Request::Ping => Ok(()),
            _ => Err("Unexpected request.".into()),
        })
        .unwrap();
        let idle = UnixStream::connect(server.socket_path()).unwrap();
        idle.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
        let mut idle = BufReader::new(idle);
        let mut response = String::new();
        idle.read_line(&mut response).unwrap();
        assert!(serde_json::from_str::<Response>(&response)
            .unwrap()
            .error
            .is_some());
        response.clear();
        assert_eq!(idle.read_line(&mut response).unwrap(), 0);

        let mut next = UnixStream::connect(server.socket_path()).unwrap();
        next.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        write_message(&mut next, &Request::Ping).unwrap();
        assert!(read_message::<Response>(next).unwrap().error.is_none());
    }

    #[test]
    fn accepts_delayed_and_fragmented_requests() {
        let server = ControlServer::start(|request| match request {
            Request::Ping => Ok(()),
            _ => Err("Unexpected request.".into()),
        })
        .unwrap();
        for delay in [100, 300] {
            let mut client = UnixStream::connect(server.socket_path()).unwrap();
            client
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            thread::sleep(Duration::from_millis(delay));
            client.write_all(&[b' '; 9 * 1024]).unwrap();
            thread::sleep(Duration::from_millis(20));
            client.write_all(b"{\"action\":\"ping\"}\n").unwrap();
            let mut reply = String::new();
            BufReader::new(client).read_line(&mut reply).unwrap();
            assert!(serde_json::from_str::<Response>(&reply)
                .unwrap()
                .error
                .is_none());
        }
    }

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
