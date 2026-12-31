//! RL-12、RL-17: すでに起動中の sdedit インスタンスへ CLI 引数のフォルダーとファイルを渡す仕組み

use crate::open_request::OpenRequest;
use std::path::PathBuf;

/// 受け付ける1件の指定の上限（バイト）
#[cfg(unix)]
const MAX_MESSAGE: u64 = 256 * 1024;

#[cfg(unix)]
mod imp {
    use super::*;
    use std::path::Path;
    use std::{
        io::{BufRead, BufReader, Read, Write},
        os::unix::{
            fs::{MetadataExt, PermissionsExt},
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
        /// 自分が作ったソケットの (デバイス, inode)
        identity: Option<(u64, u64)>,
        stopped: Arc<AtomicBool>,
    }

    fn default_socket_path() -> PathBuf {
        let uid = unsafe { libc::geteuid() };
        std::env::temp_dir()
            .join(format!("sdedit-instance-{uid}"))
            .join("open.sock")
    }

    fn identity(path: &Path) -> Option<(u64, u64)> {
        let metadata = std::fs::symlink_metadata(path).ok()?;
        Some((metadata.dev(), metadata.ino()))
    }

    /// 既存インスタンスが待ち受けていれば指定を渡し、受け付けられたら true を返す
    pub fn try_forward_to_existing(request: &OpenRequest) -> bool {
        try_forward_at(&default_socket_path(), request)
    }

    pub fn try_forward_at(socket_path: &Path, request: &OpenRequest) -> bool {
        let Ok(mut stream) = UnixStream::connect(socket_path) else {
            return false;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
        let Ok(mut message) = serde_json::to_value(request) else {
            return false;
        };
        // v0.1.3 以前のアプリはフォルダーを `path` で受ける
        if request.files.is_empty() && request.missing.is_empty() {
            message["path"] = message["folder"].clone();
        }
        let payload = message.to_string();
        if stream.write_all(payload.as_bytes()).is_err() || stream.write_all(b"\n").is_err() {
            return false;
        }
        let mut reply = String::new();
        let mut reader = BufReader::new(stream);
        reader.read_line(&mut reply).is_ok() && reply.trim() == "ok"
    }

    impl InstanceServer {
        pub fn start(on_open: impl Fn(OpenRequest) + Send + 'static) -> std::io::Result<Self> {
            Self::start_at(default_socket_path(), on_open)
        }

        pub fn start_at(
            socket_path: PathBuf,
            on_open: impl Fn(OpenRequest) + Send + 'static,
        ) -> std::io::Result<Self> {
            if let Some(parent) = socket_path.parent() {
                std::fs::create_dir_all(parent)?;
                std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700))?;
            }
            // 接続できないソケットだけを古いものとして置き換える。起動中のアプリのものは残す
            if UnixStream::connect(&socket_path).is_ok() {
                return Err(std::io::ErrorKind::AddrInUse.into());
            }
            if socket_path.exists() {
                let _ = std::fs::remove_file(&socket_path);
            }
            let listener = UnixListener::bind(&socket_path)?;
            let identity = identity(&socket_path);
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
                                let ok = BufReader::new((&stream).take(MAX_MESSAGE))
                                    .read_line(&mut line)
                                    .ok()
                                    .and_then(|_| parse_message(&line))
                                    .map(&on_open)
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
                identity,
                stopped,
            })
        }
    }

    impl Drop for InstanceServer {
        fn drop(&mut self) {
            self.stopped.store(true, Ordering::Release);
            if self.identity.is_some() && identity(&self.socket_path) == self.identity {
                let _ = std::fs::remove_file(&self.socket_path);
            }
        }
    }

    fn parse_message(line: &str) -> Option<OpenRequest> {
        let value: serde_json::Value = serde_json::from_str(line).ok()?;
        let legacy = value
            .get("path")
            .and_then(|path| path.as_str())
            .map(PathBuf::from);
        let complete = value.get("files").is_some();
        let mut request: OpenRequest = serde_json::from_value(value).ok()?;
        request.folder = request.folder.or(legacy);
        if request.folder.as_ref().is_some_and(|path| !path.is_dir()) {
            return None;
        }
        // 指定のない起動（新しいウィンドウの要求）は、完全な形の空の指定だけを受け付ける
        (complete || !request.is_empty()).then_some(request)
    }
}

#[cfg(not(unix))]
mod imp {
    use super::*;

    pub struct InstanceServer;

    pub fn try_forward_at(_socket_path: &std::path::Path, _request: &OpenRequest) -> bool {
        false
    }

    pub fn try_forward_to_existing(_request: &OpenRequest) -> bool {
        false
    }

    impl InstanceServer {
        pub fn start(_on_open: impl Fn(OpenRequest) + Send + 'static) -> std::io::Result<Self> {
            Ok(Self)
        }
    }
}

pub use imp::{try_forward_at, try_forward_to_existing, InstanceServer};

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::open_request::OpenFile;
    use std::{
        io::{BufRead, BufReader, Write},
        os::unix::net::UnixStream,
        path::Path,
        sync::mpsc,
        time::Duration,
    };

    fn folder(path: &Path) -> OpenRequest {
        OpenRequest {
            folder: Some(path.to_path_buf()),
            ..OpenRequest::default()
        }
    }

    fn server(sock: &Path) -> (imp::InstanceServer, mpsc::Receiver<OpenRequest>) {
        let (tx, rx) = mpsc::channel();
        let server = imp::InstanceServer::start_at(sock.to_path_buf(), move |request| {
            let _ = tx.send(request);
        })
        .unwrap();
        (server, rx)
    }

    fn received(rx: &mpsc::Receiver<OpenRequest>) -> OpenRequest {
        rx.recv_timeout(Duration::from_secs(2)).unwrap()
    }

    #[test]
    fn forwards_directory_to_running_instance_and_recovers_stale_socket() {
        let tmp = tempfile::tempdir().unwrap();
        let sock = tmp.path().join("open.sock");
        let request = folder(tmp.path());

        // 起動前は転送失敗
        assert!(!imp::try_forward_at(&sock, &request));

        // 古いファイルが残っていてもサーバーを起動できる
        std::fs::write(&sock, b"stale").unwrap();
        let (_server, rx) = server(&sock);

        assert!(imp::try_forward_at(&sock, &request));
        assert_eq!(received(&rx), request);
    }

    #[test]
    fn forwards_files_with_positions_and_unresolved_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let sock = tmp.path().join("open.sock");
        let (_server, rx) = server(&sock);
        let request = OpenRequest {
            folder: None,
            files: vec![OpenFile {
                path: tmp.path().join("a.txt"),
                line: Some(3),
                column: Some(2),
                create: false,
            }],
            missing: vec!["none".into()],
        };
        assert!(imp::try_forward_at(&sock, &request));
        assert_eq!(received(&rx), request);
    }

    #[test]
    fn mw3_forwards_a_launch_without_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let sock = tmp.path().join("open.sock");
        let (_server, rx) = server(&sock);
        assert!(imp::try_forward_at(&sock, &OpenRequest::default()));
        assert_eq!(received(&rx), OpenRequest::default());
    }

    #[test]
    fn accepts_the_previous_folder_message_and_rejects_empty_ones() {
        let tmp = tempfile::tempdir().unwrap();
        let sock = tmp.path().join("open.sock");
        let (_server, rx) = server(&sock);
        let send = |payload: String| {
            let mut stream = UnixStream::connect(&sock).unwrap();
            stream.write_all(payload.as_bytes()).unwrap();
            stream.write_all(b"\n").unwrap();
            let mut reply = String::new();
            BufReader::new(stream).read_line(&mut reply).unwrap();
            reply
        };
        assert_eq!(
            send(serde_json::json!({ "path": tmp.path() }).to_string()),
            "ok\n"
        );
        assert_eq!(received(&rx), folder(tmp.path()));
        assert_eq!(send("{}".into()), "err\n");
    }

    #[test]
    fn second_start_and_exit_keep_the_first_instance_reachable() {
        let tmp = tempfile::tempdir().unwrap();
        let sock = tmp.path().join("open.sock");
        let (_first, rx) = server(&sock);

        // 2つ目の起動と、その終了
        drop(imp::InstanceServer::start_at(sock.clone(), |_| {}));

        assert!(imp::try_forward_at(&sock, &folder(tmp.path())));
        received(&rx);
    }

    #[test]
    fn exit_removes_only_the_socket_it_created() {
        let tmp = tempfile::tempdir().unwrap();
        let sock = tmp.path().join("open.sock");
        let (first, _first_rx) = server(&sock);
        // ソケットのファイルが外部で消され、別のインスタンスが作り直した場合
        std::fs::remove_file(&sock).unwrap();
        let (second, rx) = server(&sock);
        drop(first);

        assert!(imp::try_forward_at(&sock, &folder(tmp.path())));
        received(&rx);
        drop(second);
        assert!(!sock.exists());
    }
}
