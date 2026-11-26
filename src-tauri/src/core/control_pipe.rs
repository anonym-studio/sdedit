use sdedit_control::{
    windows_pipe::{serve, PipeSecurity, PIPE_PREFIX},
    Request,
};
use std::{io, path::PathBuf};
use tauri::async_runtime::JoinHandle;

pub struct ControlServer {
    path: PathBuf,
    worker: JoinHandle<()>,
}

impl ControlServer {
    pub fn start(
        handle: impl Fn(Request) -> Result<(), String> + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let random = tempfile::Builder::new().rand_bytes(24).tempdir()?;
        let suffix = random.path().file_name().unwrap().to_string_lossy();
        let path = PathBuf::from(format!("{PIPE_PREFIX}{suffix}"));
        let security = PipeSecurity::current_user()?;
        let mut listener = security.create(&path, true)?;
        let listen_path = path.clone();
        let worker = tauri::async_runtime::spawn(async move {
            while listener.connect().await.is_ok() {
                let Ok(next) = security.create(&listen_path, false) else {
                    break;
                };
                let connected = std::mem::replace(&mut listener, next);
                let _ = serve(connected, &handle).await;
            }
        });
        Ok(Self { path, worker })
    }

    pub fn socket_path(&self) -> PathBuf {
        self.path.clone()
    }
}

impl Drop for ControlServer {
    fn drop(&mut self) {
        self.worker.abort();
    }
}
