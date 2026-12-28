//! US3: `agy usage --json` を実行して読む

use super::{now, parse_utc, window, Failure, Group, Host, Outcome, Reading, Window};
use crate::core::{
    git,
    lsp::servers::{find_program, Missing},
};
use serde::Deserialize;
use std::{process::Command, sync::atomic::AtomicBool, time::Duration};

const TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Deserialize)]
struct Report {
    command: ReportCommand,
}

#[derive(Deserialize)]
struct ReportCommand {
    data: ReportData,
}

#[derive(Deserialize)]
struct ReportData {
    groups: Vec<ReportGroup>,
}

#[derive(Deserialize)]
struct ReportGroup {
    name: Option<String>,
    #[serde(default)]
    buckets: Vec<Bucket>,
}

#[derive(Deserialize)]
struct Bucket {
    name: Option<String>,
    window: Option<String>,
    remaining_fraction: Option<f64>,
    reset_time: Option<String>,
}

pub(super) fn read(configured: &str, host: &Host, cancel: &AtomicBool) -> Outcome {
    read_within(configured, host, cancel, TIMEOUT)
}

fn read_within(configured: &str, host: &Host, cancel: &AtomicBool, timeout: Duration) -> Outcome {
    let search_path = (host.search_path)();
    let program = match find_program(
        &["agy"],
        configured,
        search_path.as_deref(),
        host.home.as_deref(),
        &(host.roots)(),
        |_| true,
    ) {
        Ok(program) => program,
        Err(Missing::NotFound) => return Outcome::NotFound,
        Err(Missing::NotRunnable(_)) => return Outcome::Failed(Failure::Failed),
    };
    let mut command = Command::new(program);
    command
        .args(["usage", "--json"])
        // 開いているフォルダーの設定を読ませない
        .current_dir(std::env::temp_dir());
    if let Some(path) = search_path {
        command.env("PATH", path);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = match git::run(command, timeout, Some(cancel)) {
        Ok(output) => output,
        Err(error) if error.ends_with("timed out.") => return Outcome::Failed(Failure::TimedOut),
        Err(_) => return Outcome::Failed(Failure::Failed),
    };
    if !output.status.success() {
        // 出力の本文は、種類の判定だけに使う
        let signed_out = String::from_utf8_lossy(&output.stderr)
            .to_ascii_lowercase()
            .contains("sign in");
        return Outcome::Failed(if signed_out {
            Failure::SignedOut
        } else {
            Failure::Failed
        });
    }
    parse(&output.stdout).map_or(Outcome::Failed(Failure::Unreadable), Outcome::Read)
}

fn parse(output: &[u8]) -> Option<Reading> {
    let report: Report = serde_json::from_slice(output).ok()?;
    let groups: Vec<Group> = report
        .command
        .data
        .groups
        .into_iter()
        .filter_map(|group| {
            let mut windows: Vec<Window> = group
                .buckets
                .into_iter()
                .filter_map(bucket_window)
                .collect();
            windows.sort_by_key(|window| window.minutes.unwrap_or(u32::MAX));
            (!windows.is_empty()).then_some(Group {
                name: group.name,
                windows,
            })
        })
        .collect();
    (!groups.is_empty()).then(|| Reading {
        observed_at: now(),
        groups,
    })
}

fn bucket_window(bucket: Bucket) -> Option<Window> {
    let remaining = bucket
        .remaining_fraction
        .filter(|value| (0.0..=1.0).contains(value))?;
    let (minutes, label) = match bucket.window.as_deref() {
        Some("5h") => (Some(300), None),
        Some("weekly") => (Some(10_080), None),
        _ => (None, bucket.window.or(bucket.name)),
    };
    window(
        minutes,
        label,
        (1.0 - remaining) * 100.0,
        bucket.reset_time.as_deref().and_then(parse_utc),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPORT: &str = r#"{"command":{"name":"usage","data":{"groups":[
        {"name":"Models A","buckets":[
            {"id":"a-weekly","name":"Weekly","window":"weekly","remaining_fraction":0.75,"reset_time":"2026-12-29T00:00:00Z"},
            {"id":"a-5h","name":"5h","window":"5h","remaining_fraction":1}]},
        {"name":"Models B","buckets":[
            {"id":"b","name":"Daily","window":"daily","remaining_fraction":0.5},
            {"id":"bad","name":"Bad","window":"5h","remaining_fraction":7}]},
        {"name":"Empty","buckets":[]}]}}}"#;

    #[test]
    fn us3_turns_the_remaining_fraction_into_usage() {
        let reading = parse(REPORT.as_bytes()).unwrap();
        assert_eq!(reading.groups.len(), 2);
        let first = &reading.groups[0].windows;
        assert_eq!((first[0].minutes, first[0].used_percent), (Some(300), 0.0));
        assert_eq!(first[0].resets_at, None);
        assert_eq!(first[1].used_percent, 25.0);
        assert_eq!(first[1].resets_at, Some(1_798_502_400));
        let second = &reading.groups[1].windows;
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].label.as_deref(), Some("daily"));
        assert!(parse(b"{}").is_none());
        assert!(parse(br#"{"command":{"data":{"groups":[]}}}"#).is_none());
    }

    #[cfg(unix)]
    mod fake {
        use super::super::super::tests::{host, wait_until};
        use super::super::super::{AntigravitySetting, Settings, State, Usage};
        use super::*;
        use std::{
            fs,
            os::unix::fs::PermissionsExt,
            path::{Path, PathBuf},
            sync::{
                atomic::{AtomicBool as Flag, Ordering},
                Arc,
            },
            time::Instant,
        };

        fn agy(directory: &Path, body: &str) -> PathBuf {
            fs::create_dir_all(directory).unwrap();
            let path = directory.join("agy");
            fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
            path
        }

        fn run(body: &str, timeout: Duration) -> Outcome {
            let base = tempfile::tempdir().unwrap();
            let path = agy(base.path(), body);
            read_within(
                path.to_str().unwrap(),
                &host(None),
                &AtomicBool::new(false),
                timeout,
            )
        }

        fn failure(body: &str) -> Option<Failure> {
            match run(body, TIMEOUT) {
                Outcome::Failed(error) => Some(error),
                _ => None,
            }
        }

        #[test]
        fn us3_tells_failures_apart() {
            let good = format!(
                "[ \"$1 $2\" = 'usage --json' ] || exit 9\n[ -z \"$(cat)\" ] || exit 8\ncat <<'JSON'\n{REPORT}\nJSON"
            );
            assert!(matches!(run(&good, TIMEOUT), Outcome::Read(_)));
            assert_eq!(
                failure("echo 'Error: Please sign in to view account usage.' >&2; exit 1"),
                Some(Failure::SignedOut)
            );
            assert_eq!(failure("exit 3"), Some(Failure::Failed));
            assert_eq!(failure("echo not json"), Some(Failure::Unreadable));
            let missing = read("", &host(None), &AtomicBool::new(false));
            assert!(matches!(missing, Outcome::NotFound));
        }

        #[test]
        fn us3_a_timeout_leaves_no_process() {
            let base = tempfile::tempdir().unwrap();
            let pid = base.path().join("pid");
            let body = format!("sleep 60 &\necho $! > '{}'\nwait", pid.display());
            assert!(matches!(
                run(&body, Duration::from_millis(500)),
                Outcome::Failed(Failure::TimedOut)
            ));
            let pid: i32 = fs::read_to_string(pid).unwrap().trim().parse().unwrap();
            // SAFETY: 信号0は、プロセスがあるかを調べるだけ
            wait_until(|| unsafe { libc::kill(pid, 0) } != 0);
        }

        #[test]
        fn us3_does_not_run_a_program_from_an_open_folder() {
            let base = tempfile::tempdir().unwrap();
            let ran = base.path().join("ran");
            agy(
                &base.path().join(".local/bin"),
                &format!("touch '{}'", ran.display()),
            );
            let root = base.path().to_path_buf();
            let mut host = host(Some(root.clone()));
            host.roots = Box::new(move || vec![root.clone()]);
            assert!(matches!(
                read("", &host, &AtomicBool::new(false)),
                Outcome::NotFound
            ));
            assert!(!ran.exists());
        }

        #[test]
        fn us3_waits_for_a_visible_window_and_stops_when_turned_off() {
            let base = tempfile::tempdir().unwrap();
            let ran = base.path().join("ran");
            let path = agy(base.path(), &format!("touch '{}'\nsleep 60", ran.display()));
            let visible = Arc::new(Flag::new(false));
            let shown = visible.clone();
            let mut host = host(None);
            host.visible = Box::new(move || shown.load(Ordering::Relaxed));
            let usage = Usage::new(host);
            usage.configure(Settings {
                antigravity: AntigravitySetting {
                    enabled: true,
                    path: path.to_str().unwrap().into(),
                    minutes: 15,
                },
                ..Settings::default()
            });
            std::thread::sleep(Duration::from_millis(300));
            assert!(!ran.exists());
            // 「更新」は、利用者の操作のためすぐに実行する
            usage.refresh();
            wait_until(|| ran.exists());
            let started = Instant::now();
            usage.configure(Settings::default());
            usage.shutdown();
            assert!(started.elapsed() < Duration::from_secs(1));
            assert_eq!(usage.snapshot()[2].state, State::Off);
        }
    }
}
