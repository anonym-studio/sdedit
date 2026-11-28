//! RL-12: すでに起動中の sdedit インスタンスへ CLI 引数のフォルダー転送を行う仕組み

use std::path::{Path, PathBuf};

#[cfg(unix)]
mod imp {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Write},
        os::unix::{
            fs::PermissionsExt,
            net::{UnixListener, UnixStream},
        },
        sync::{
            atomic::{AtomicBool, Ordering},
            Arc,
        },
        thread,
        time::Duration,
    };

    pub struct InstanceServer {
        socket_path: PathBuf,
        stopped: Arc<AtomicBool>,
    }

    fn default_socket_path() -> PathBuf {
        let uid = unsafe { libc::geteuid() };
        std::env::temp_dir()
            .join(format!("sdedit-instance-{uid}"))
            .join("open.sock")
    }

    /// 既存インスタンスが待ち受けていればフォルダーパスを転送し true を返す
    pub fn try_forward_to_existing(dir: &Path) -> bool {
        try_forward_at(&default_socket_path(), dir)
    }

    pub(crate) fn try_forward_at(socket_path: &Path, dir: &Path) -> bool {
        let Ok(mut stream) = UnixStream::connect(socket_path) else {
            return false;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
        let payload = serde_json::json!({ "path": dir }).to_string();
        if stream.write_all(payload.as_bytes()).is_err() || stream.write_all(b"\n").is_err() {
            return false;
        }
        let mut reply = String::new();
        let mut reader = BufReader::new(stream);
        reader.read_line(&mut reply).is_ok() && reply.trim() == "ok"
    }

    impl InstanceServer {
        pub fn start(on_open: impl Fn(PathBuf) + Send + 'static) -> std::io::Result<Self> {
            Self::start_at(default_socket_path(), on_open)
        }

        pub(crate) fn start_at(
            socket_path: PathBuf,
            on_open: impl Fn(PathBuf) + Send + 'static,
        ) -> std::io::Result<Self> {
            if let Some(parent) = socket_path.parent() {
                std::fs::create_dir_all(parent)?;
                std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))?;
            }
            // 古いソケットが残っている場合は削除してからバインドする
            if socket_path.exists() {
                let _ = std::fs::remove_file(&socket_path);
            }
            let listener = UnixListener::bind(&socket_path)?;
            listener.set_nonblocking(true)?;
            let stopped = Arc::new(AtomicBool::new(false));
            let worker = stopped.clone();
            thread::Builder::new()
                .name("sdedit-instance".into())
                .spawn(move || {
                    while !worker.load(Ordering::Acquire) {
                        match listener.accept() {
                            Ok((mut stream, _)) => {
                                // macOS では accept した接続も非ブロッキングを継承するため明示的に戻す
                                let _ = stream.set_nonblocking(false);
                                let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
                                let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
                                let mut line = String::new();
                                let ok = BufReader::new(&stream)
                                    .read_line(&mut line)
                                    .ok()
                                    .and_then(|_| {
                                        serde_json::from_str::<serde_json::Value>(&line).ok()
                                    })
                                    .and_then(|val| val.get("path")?.as_str().map(PathBuf::from))
                                    .filter(|path| path.is_dir())
                                    .map(|path| {
                                        on_open(path);
                                    })
                                    .is_some();
                                let _ = stream.write_all(if ok { b"ok\n" } else { b"err\n" });
                            }
                            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                                thread::sleep(Duration::from_millis(50));
                            }
                            Err(_) => break,
                        }
                    }
                })?;
            Ok(Self {
                socket_path,
                stopped,
            })
        }
    }

    impl Drop for InstanceServer {
        fn drop(&mut self) {
            self.stopped.store(true, Ordering::Release);
            let _ = std::fs::remove_file(&self.socket_path);
        }
    }
}

#[cfg(not(unix))]
mod imp {
    use super::*;

    pub struct InstanceServer;

    pub fn try_forward_to_existing(_dir: &Path) -> bool {
        false
    }

    impl InstanceServer {
        pub fn start(_on_open: impl Fn(PathBuf) + Send + 'static) -> std::io::Result<Self> {
            Ok(Self)
        }
    }
}

pub use imp::{try_forward_to_existing, InstanceServer};

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::sync::{mpsc, Arc};
    use std::time::Duration;

    #[test]
    fn forwards_directory_to_running_instance_and_recovers_stale_socket() {
        let tmp = tempfile::tempdir().unwrap();
        let sock = tmp.path().join("open.sock");
        let target_dir = tmp.path().join("project");
        std::fs::create_dir_all(&target_dir).unwrap();

        // 起動前は転送失敗
        assert!(!imp::try_forward_at(&sock, &target_dir));

        // 古いファイルが残っていてもサーバーを起動できる
        std::fs::write(&sock, b"stale").unwrap();

        let (tx, rx) = mpsc::channel();
        let tx = Arc::new(std::sync::Mutex::new(tx));
        let _server = imp::InstanceServer::start_at(sock.clone(), move |path| {
            let _ = tx.lock().unwrap().send(path);
        })
        .unwrap();

        assert!(imp::try_forward_at(&sock, &target_dir));
        let received = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(received, target_dir);
    }
}
