use sdedit_control::{read_message, write_response, Request, Response};
use std::{
    io::{self, Read},
    os::unix::{
        fs::PermissionsExt,
        io::AsRawFd,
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
        handle: impl Fn(Request, Option<u32>) -> Response + Send + 'static,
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
                            let _ = serve(stream, &|request, peer| {
                                if worker.load(Ordering::Acquire) {
                                    return Response::err("The control socket is closed.");
                                }
                                handle(request, peer)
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

#[cfg(target_os = "macos")]
fn peer_pid(stream: &UnixStream) -> Option<u32> {
    let mut pid: libc::pid_t = 0;
    let mut len = std::mem::size_of::<libc::pid_t>() as libc::socklen_t;
    let ret = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            0, // SOL_LOCAL
            libc::LOCAL_PEERPID,
            (&mut pid as *mut libc::pid_t).cast(),
            &mut len,
        )
    };
    if ret == 0 && pid > 0 {
        u32::try_from(pid).ok()
    } else {
        None
    }
}

#[cfg(target_os = "linux")]
fn peer_pid(stream: &UnixStream) -> Option<u32> {
    let mut cred = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let ret = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut cred as *mut libc::ucred).cast(),
            &mut len,
        )
    };
    if ret == 0 && cred.pid > 0 {
        u32::try_from(cred.pid).ok()
    } else {
        None
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn peer_pid(_stream: &UnixStream) -> Option<u32> {
    None
}

fn serve(
    mut stream: UnixStream,
    handle: &impl Fn(Request, Option<u32>) -> Response,
) -> std::io::Result<()> {
    let timeout = Duration::from_secs(1);
    stream.set_nonblocking(false)?;
    stream.set_write_timeout(Some(timeout))?;
    let peer = peer_pid(&stream);
    let response = match read_message(DeadlineReader {
        stream: &stream,
        deadline: Instant::now() + timeout,
    }) {
        Ok(request) => handle(request, peer),
        Err(error) => Response::err(error.to_string()),
    };
    write_response(&mut stream, &response)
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
        let server = ControlServer::start(|request, _| match request {
            Request::Ping => Response::ok(),
            _ => Response::err("Unexpected request."),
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
        sdedit_control::write_message(&mut next, &Request::Ping).unwrap();
        assert!(read_message::<Response>(next).unwrap().error.is_none());
    }

    #[test]
    fn accepts_delayed_and_fragmented_requests() {
        let server = ControlServer::start(|request, _| match request {
            Request::Ping => Response::ok(),
            _ => Response::err("Unexpected request."),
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
        let server = ControlServer::start(|request, _| match request {
            Request::Ping => Response::ok(),
            _ => Response::err("Unexpected request."),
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
