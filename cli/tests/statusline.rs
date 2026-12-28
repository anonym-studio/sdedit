//! US1: `wsctl statusline` を通しても、元のコマンドの動作が変わらないこと
#![cfg(unix)]

use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixListener,
    path::PathBuf,
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};

const INPUT: &str = r#"{"cwd":"/private","rate_limits":{"five_hour":{"used_percentage":42,"resets_at":1798520000}}}"#;

fn run(mut command: Command, input: &str) -> Output {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let input = input.to_owned();
    // 出力を読みながら書く。大きな入力を返すコマンドと待ち合わないようにする
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(input.as_bytes());
    });
    let output = child.wait_with_output().unwrap();
    writer.join().unwrap();
    output
}

fn wsctl(command: Option<&str>, socket: Option<&PathBuf>) -> Command {
    let mut wsctl = Command::new(env!("CARGO_BIN_EXE_wsctl"));
    wsctl.args(["statusline", "claude"]).args(command);
    wsctl
        .env_remove("APP_PANE_ID")
        .env_remove("APP_CONTROL_SOCKET");
    if let Some(socket) = socket {
        wsctl
            .env("APP_PANE_ID", "pane")
            .env("APP_CONTROL_SOCKET", socket);
    }
    wsctl
}

fn socket_path(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("wsctl-{}-{name}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path
}

#[test]
fn us1_keeps_the_input_output_and_exit_code() {
    let missing = socket_path("missing");
    let large = format!(r#"{{"text":"{}"}}"#, "あ".repeat(100_000));
    for command in [
        "cat",
        "wc -c",
        "printf 'out'; printf 'err' >&2; exit 7",
        "true",
        "printf '%s' \"it's\" '$HOME'",
        "kill -TERM $$",
    ] {
        for input in [INPUT, "", "not json", large.as_str()] {
            let mut direct = Command::new("sh");
            direct.args(["-c", command]);
            let expected = run(direct, input);
            for socket in [None, Some(&missing)] {
                let actual = run(wsctl(Some(command), socket), input);
                assert_eq!(actual.stdout, expected.stdout, "{command}");
                assert_eq!(actual.stderr, expected.stderr, "{command}");
                // シェルが信号で終わった場合は、シェルと同じ 128 + 番号にする
                assert_eq!(
                    actual.status.code(),
                    expected.status.code().or(Some(143)),
                    "{command}"
                );
            }
        }
    }
    let silent = run(wsctl(None, None), INPUT);
    assert!(silent.status.success() && silent.stdout.is_empty() && silent.stderr.is_empty());
}

#[test]
fn us1_sends_the_limits_to_the_app() {
    let path = socket_path("app");
    let listener = UnixListener::bind(&path).unwrap();
    let app = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(stream.try_clone().unwrap())
            .read_line(&mut line)
            .unwrap();
        stream.write_all(b"{\"error\":null}\n").unwrap();
        line
    });
    let output = run(wsctl(Some("printf ok"), Some(&path)), INPUT);
    assert_eq!(output.stdout, b"ok");
    let received = app.join().unwrap();
    assert!(received.contains(r#""action":"usage""#) && received.contains("42"));
    assert!(!received.contains("private"));
    let _ = std::fs::remove_file(path);
}

#[test]
fn us1_an_app_that_does_not_answer_does_not_hold_the_status_line() {
    let path = socket_path("silent");
    let _listener = UnixListener::bind(&path).unwrap();
    let started = Instant::now();
    let output = run(wsctl(Some("printf ok"), Some(&path)), INPUT);
    assert_eq!(output.stdout, b"ok");
    // 応答の時間制限（3秒）まで待たない。上限は、遅い計算機での起動の時間を含む
    assert!(started.elapsed() < Duration::from_secs(2));
    let _ = std::fs::remove_file(path);
}
