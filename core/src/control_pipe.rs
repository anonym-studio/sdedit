use sdedit_control::{
    windows_pipe::{serve, PipeSecurity, PIPE_PREFIX},
    Request, Response,
};
use std::{io, path::PathBuf};
use tokio::runtime::Runtime;

pub struct ControlServer {
    path: PathBuf,
    runtime: Option<Runtime>,
}

impl ControlServer {
    pub fn start(
        handle: impl Fn(Request, Option<u32>) -> Response + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let random = tempfile::Builder::new().rand_bytes(24).tempdir()?;
        let suffix = random.path().file_name().unwrap().to_string_lossy();
        let path = PathBuf::from(format!("{PIPE_PREFIX}{suffix}"));
        let security = PipeSecurity::current_user()?;
        // 呼び出し側の実行環境に依存しないように、待ち受け用の実行環境を持つ。
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()?;
        let guard = runtime.enter();
        let mut listener = security.create(&path, true)?;
        let listen_path = path.clone();
        runtime.spawn(async move {
            while listener.connect().await.is_ok() {
                let Ok(next) = security.create(&listen_path, false) else {
                    break;
                };
                let connected = std::mem::replace(&mut listener, next);
                let _ = serve(connected, &handle).await;
            }
        });
        drop(guard);
        Ok(Self {
            path,
            runtime: Some(runtime),
        })
    }

    pub fn socket_path(&self) -> PathBuf {
        self.path.clone()
    }
}

impl Drop for ControlServer {
    fn drop(&mut self) {
        // 非同期の処理の中から破棄される場合があるため、終了を待たない。
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sdedit_control::windows_pipe::request;

    #[test]
    fn accepts_successive_clients_and_closes_on_drop() {
        let server = ControlServer::start(|message, _| match message {
            Request::Ping => Response::ok(),
            _ => Response::err("Unexpected request."),
        })
        .unwrap();
        let endpoint = server.socket_path();
        for _ in 0..2 {
            assert!(request(endpoint.as_os_str(), &Request::Ping)
                .unwrap()
                .error
                .is_none());
        }
        drop(server);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            if request(endpoint.as_os_str(), &Request::Ping)
                .is_err_and(|error| error.kind() == io::ErrorKind::NotFound)
            {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "Named pipe is still accepting connections"
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}
