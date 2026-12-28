//! US2: Codex CLI のログの末尾から、最後に記録された `rate_limits` を読む。
//! 会話の内容を含むため、数値と時刻のほかは取り出さない

use super::{parse_utc, window, Failure, Group, Host, Outcome, Reading, Window};
use serde::Deserialize;
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::SystemTime,
};

const MAX_FILES: usize = 5;
const MAX_TAIL: u64 = 4 * 1024 * 1024;

type Entry = (SystemTime, u64, PathBuf);

#[derive(Default)]
pub(super) struct Reader {
    seen: Option<Vec<Entry>>,
}

#[derive(Deserialize)]
struct Line {
    timestamp: String,
    payload: Payload,
}

#[derive(Deserialize)]
struct Payload {
    #[serde(rename = "type")]
    kind: String,
    rate_limits: Option<RateLimits>,
}

#[derive(Deserialize)]
struct RateLimits {
    limit_id: Option<String>,
    primary: Option<Limit>,
    secondary: Option<Limit>,
}

#[derive(Deserialize)]
struct Limit {
    used_percent: f64,
    window_minutes: Option<u32>,
    resets_at: Option<i64>,
}

impl Reader {
    pub(super) fn read(&mut self, configured: &str, host: &Host) -> Outcome {
        let base = if configured.is_empty() {
            host.codex_home
                .clone()
                .or_else(|| host.home.as_ref().map(|home| home.join(".codex")))
        } else {
            Some(PathBuf::from(configured))
        };
        let Some(sessions) = base.map(|base| base.join("sessions")) else {
            return Outcome::NotFound;
        };
        let mut files = Vec::new();
        collect(&sessions, 0, &mut files);
        files.sort_by(|a, b| b.cmp(a));
        files.truncate(MAX_FILES);
        if files.is_empty() {
            self.seen = None;
            return Outcome::NotFound;
        }
        if self.seen.as_ref() == Some(&files) {
            return Outcome::Unchanged;
        }
        let newest = files
            .iter()
            .filter_map(|(_, _, path)| last_limits(path))
            .max_by_key(|reading| reading.observed_at);
        self.seen = Some(files);
        newest.map_or(Outcome::Failed(Failure::Unreadable), Outcome::Read)
    }
}

/// `sessions/年/月/日/*.jsonl` の更新日時と大きさだけを調べる。シンボリックリンクはたどらない
fn collect(directory: &Path, depth: usize, files: &mut Vec<Entry>) {
    for entry in fs::read_dir(directory).into_iter().flatten().flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() && depth < 3 {
            collect(&path, depth + 1, files);
        } else if kind.is_file() && path.extension().is_some_and(|name| name == "jsonl") {
            if let Ok(metadata) = entry.metadata() {
                if let Ok(modified) = metadata.modified() {
                    files.push((modified, metadata.len(), path));
                }
            }
        }
    }
}

fn last_limits(path: &Path) -> Option<Reading> {
    let mut file = File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    let start = length.saturating_sub(MAX_TAIL);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut tail = Vec::new();
    file.take(MAX_TAIL).read_to_end(&mut tail).ok()?;
    // 途中から読んだ場合の最初の行と、書き込み中の最後の行は、JSON として読めないため除かれる
    tail.rsplit(|byte| *byte == b'\n').find_map(parse)
}

fn parse(line: &[u8]) -> Option<Reading> {
    const MARK: &[u8] = b"\"token_count\"";
    if !line.windows(MARK.len()).any(|part| part == MARK) {
        return None;
    }
    let line: Line = serde_json::from_slice(line).ok()?;
    let limits = line.payload.rate_limits?;
    if line.payload.kind != "token_count" || limits.limit_id.is_some_and(|id| id != "codex") {
        return None;
    }
    let windows: Vec<Window> = [limits.primary, limits.secondary]
        .into_iter()
        .flatten()
        .filter_map(|limit| {
            window(
                limit.window_minutes,
                None,
                limit.used_percent,
                limit.resets_at,
            )
        })
        .collect();
    if windows.is_empty() {
        return None;
    }
    Some(Reading {
        observed_at: parse_utc(&line.timestamp)?,
        groups: vec![Group {
            name: None,
            windows,
        }],
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::host;
    use super::*;

    fn line(minute: u32, used: f64) -> String {
        format!(
            r#"{{"timestamp":"2026-12-29T00:{minute:02}:00.000Z","ordinal":1,"type":"event_msg","payload":{{"type":"token_count","info":null,"rate_limits":{{"limit_id":"codex","primary":{{"used_percent":{used},"window_minutes":300,"resets_at":1798520000}},"secondary":{{"used_percent":7.5,"window_minutes":10080,"resets_at":1799000000}},"plan_type":"x"}}}}}}"#
        )
    }

    fn write(home: &Path, name: &str, content: &str) -> PathBuf {
        let directory = home.join(".codex/sessions/2026/12/29");
        fs::create_dir_all(&directory).unwrap();
        let path = directory.join(name);
        fs::write(&path, content).unwrap();
        path
    }

    fn used(outcome: Outcome) -> Option<f64> {
        match outcome {
            Outcome::Read(reading) => Some(reading.groups[0].windows[0].used_percent),
            _ => None,
        }
    }

    #[test]
    fn us2_uses_the_newest_record_and_skips_broken_lines() {
        let home = tempfile::tempdir().unwrap();
        let host = host(Some(home.path().into()));
        let mut reader = Reader::default();
        assert!(matches!(reader.read("", &host), Outcome::NotFound));
        // 会話の中の同じ語、制限のない行、不正な行、書き込み中の行を除く
        let content = [
            line(1, 10.0),
            line(5, 42.0),
            r#"{"timestamp":"2026-12-29T00:06:00Z","payload":{"type":"message","text":"\"token_count\""}}"#.into(),
            r#"{"timestamp":"2026-12-29T00:07:00Z","payload":{"type":"token_count","rate_limits":null}}"#.into(),
            line(8, 90.0).replace(r#""codex""#, r#""other""#),
            "{\"token_count\"".into(),
        ]
        .join("\n");
        write(home.path(), "a.jsonl", &content);
        write(home.path(), "b.jsonl", &line(3, 20.0));
        let Outcome::Read(reading) = reader.read("", &host) else {
            panic!("no reading");
        };
        assert_eq!(reading.observed_at, 1_798_502_700);
        let windows = &reading.groups[0].windows;
        assert_eq!(windows[0].used_percent, 42.0);
        assert_eq!(windows[0].minutes, Some(300));
        assert_eq!(windows[1].resets_at, Some(1_799_000_000));
        assert!(matches!(reader.read("", &host), Outcome::Unchanged));
        write(
            home.path(),
            "b.jsonl",
            &format!("{}\n{}\n", line(3, 20.0), line(9, 55.0)),
        );
        assert_eq!(used(reader.read("", &host)), Some(55.0));
    }

    #[test]
    fn us2_reads_only_the_end_of_a_large_log() {
        let home = tempfile::tempdir().unwrap();
        let host = host(Some(home.path().into()));
        let filler = format!("{{\"text\":\"{}\"}}\n", "あ".repeat(40_000)).repeat(45);
        assert!(filler.len() as u64 > MAX_TAIL);
        write(
            home.path(),
            "a.jsonl",
            &format!("{}\n{filler}", line(1, 10.0)),
        );
        assert!(matches!(
            Reader::default().read("", &host),
            Outcome::Failed(Failure::Unreadable)
        ));
        write(
            home.path(),
            "a.jsonl",
            &format!("{filler}{}\n", line(2, 30.0)),
        );
        assert_eq!(used(Reader::default().read("", &host)), Some(30.0));
    }

    #[test]
    fn us2_the_folder_in_settings_comes_first() {
        let home = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        write(home.path(), "a.jsonl", &line(1, 10.0));
        write(other.path(), "a.jsonl", &line(1, 60.0));
        let mut host = host(Some(home.path().into()));
        host.codex_home = Some(home.path().join("missing"));
        assert!(matches!(
            Reader::default().read("", &host),
            Outcome::NotFound
        ));
        let configured = other.path().join(".codex");
        assert_eq!(
            used(Reader::default().read(configured.to_str().unwrap(), &host)),
            Some(60.0)
        );
    }

    #[cfg(unix)]
    #[test]
    fn us2_does_not_follow_links() {
        let home = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let outside = write(other.path(), "a.jsonl", &line(1, 60.0));
        let directory = home.path().join(".codex/sessions/2026");
        fs::create_dir_all(&directory).unwrap();
        std::os::unix::fs::symlink(outside, directory.join("a.jsonl")).unwrap();
        std::os::unix::fs::symlink(other.path().join(".codex/sessions"), directory.join("12"))
            .unwrap();
        assert!(matches!(
            Reader::default().read("", &host(Some(home.path().into()))),
            Outcome::NotFound
        ));
    }
}
