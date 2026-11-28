#![cfg(windows)]

use sdedit_control::{
    windows_pipe::{serve, PipeSecurity, PIPE_PREFIX},
    Request, Response, PANE_ENV, SOCKET_ENV,
};
use std::{path::PathBuf, process::Command, time::Duration};

#[test]
fn wsctl_open_forwards_the_current_pane_and_position() {
    let endpoint = format!("{PIPE_PREFIX}cli-test-{}", std::process::id());
    let cwd = std::env::current_dir().unwrap();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            let pipe = PipeSecurity::current_user()
                .unwrap()
                .create(&endpoint, true)
                .unwrap();
            let client = std::thread::spawn(move || {
                Command::new(env!("CARGO_BIN_EXE_wsctl"))
                    .args(["open", "test file.md", "12", "3"])
                    .env(SOCKET_ENV, endpoint)
                    .env(PANE_ENV, "test-terminal")
                    .output()
                    .unwrap()
            });
            tokio::time::timeout(Duration::from_secs(5), pipe.connect())
                .await
                .unwrap()
                .unwrap();
            serve(pipe, &|message, _| match message {
                Request::Open {
                    pane,
                    path,
                    line: Some(12),
                    column: Some(3),
                } if pane.as_deref() == Some("test-terminal")
                    && path == cwd.join(PathBuf::from("test file.md")) =>
                {
                    Response::ok()
                }
                _ => Response::err("Unexpected wsctl request."),
            })
            .await
            .unwrap();
            let output = client.join().unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "ok");
        });
}
