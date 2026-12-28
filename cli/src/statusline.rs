//! US1: Claude Code のステータスラインから、利用枠の割合とリセット時刻だけを sdedit に送る。
//! 元のコマンドの表示と終了コードを変えないため、失敗しても何も表示しない

use sdedit_control::{Request, UsageWindow, PANE_ENV, SOCKET_ENV};
use serde_json::Value;
use std::{
    ffi::{OsStr, OsString},
    io::{Read, Write},
    process::{Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

/// 送信がステータスラインを遅らせてよい時間
const SEND_LIMIT: Duration = Duration::from_millis(200);

pub fn run(command: Option<OsString>) -> i32 {
    let mut input = Vec::new();
    let _ = std::io::stdin().lock().read_to_end(&mut input);
    let deadline = Instant::now() + SEND_LIMIT;
    let sent = std::env::var(PANE_ENV)
        .ok()
        .filter(|pane| !pane.is_empty())
        .zip(std::env::var_os(SOCKET_ENV))
        .and_then(|(pane, socket)| Some((request(pane, &input)?, socket)))
        .map(|(request, socket)| {
            let (done, sent) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = crate::send_request(&socket, &request);
                let _ = done.send(());
            });
            sent
        });
    let code = command.map_or(0, |command| run_command(&command, input));
    if let Some(sent) = sent {
        let _ = sent.recv_timeout(deadline.saturating_duration_since(Instant::now()));
    }
    code
}

fn request(pane: String, input: &[u8]) -> Option<Request> {
    let input: Value = serde_json::from_slice(input).ok()?;
    let window = |name: &str| {
        let window = &input["rate_limits"][name];
        Some(UsageWindow {
            used_percent: window["used_percentage"].as_f64()?,
            resets_at: window["resets_at"]
                .as_i64()
                .or_else(|| window["resets_at"].as_f64().map(|time| time as i64)),
        })
    };
    let (five_hour, seven_day) = (window("five_hour"), window("seven_day"));
    (five_hour.is_some() || seven_day.is_some()).then_some(Request::Usage {
        pane,
        five_hour,
        seven_day,
    })
}

fn run_command(command: &OsStr, input: Vec<u8>) -> i32 {
    let child = Command::new("sh")
        .arg("-c")
        .arg(command)
        .stdin(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(error) => {
            eprintln!("wsctl: could not run sh: {error}");
            return 127;
        }
    };
    if let Some(mut stdin) = child.stdin.take() {
        // 標準入力を読まないコマンドもあるため、書き込みの失敗は無視する
        std::thread::spawn(move || {
            let _ = stdin.write_all(&input);
        });
    }
    let Ok(status) = child.wait() else {
        return 1;
    };
    #[cfg(unix)]
    if let Some(signal) = std::os::unix::process::ExitStatusExt::signal(&status) {
        return 128 + signal;
    }
    status.code().unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn us1_sends_only_percentages_and_reset_times() {
        let input = br#"{"session_id":"secret","cwd":"/private","model":{"id":"m"},"cost":{"total_cost_usd":1},
            "rate_limits":{"five_hour":{"used_percentage":42.5,"resets_at":1798520000},"seven_day":{"used_percentage":7}}}"#;
        let request = request("pane".into(), input).unwrap();
        assert_eq!(
            serde_json::to_value(&request).unwrap(),
            serde_json::json!({
                "action": "usage",
                "pane": "pane",
                "five_hour": {"used_percent": 42.5, "resets_at": 1_798_520_000},
                "seven_day": {"used_percent": 7.0},
            })
        );
    }

    #[test]
    fn us1_sends_nothing_without_limits() {
        for input in [
            &b""[..],
            b"not json",
            br#"{"rate_limits":null}"#,
            br#"{"rate_limits":{"five_hour":{"used_percentage":"42"}}}"#,
        ] {
            assert!(request("pane".into(), input).is_none());
        }
    }
}
