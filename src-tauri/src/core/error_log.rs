// エラーログの安全な記録とローテーション（RL-11）
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_LOG_BYTES: u64 = 1024 * 1024;
const MAX_ENTRY_CHARS: usize = 4000;
const LOG_FILE_NAME: &str = "sdedit-errors.log";

pub(crate) fn log_file_path(dir: &Path) -> PathBuf {
    dir.join(LOG_FILE_NAME)
}

fn sanitize(input: &str) -> String {
    input
        .chars()
        .take(MAX_ENTRY_CHARS)
        .map(|ch| {
            if ch == '\n' || ch == '\t' || !ch.is_control() {
                ch
            } else {
                ' '
            }
        })
        .collect()
}

pub(crate) fn append_error(dir: &Path, source: &str, message: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    let path = log_file_path(dir);
    if fs::metadata(&path).is_ok_and(|meta| meta.len() >= MAX_LOG_BYTES) {
        let backup = dir.join(format!("{LOG_FILE_NAME}.1"));
        let _ = fs::remove_file(&backup);
        let _ = fs::rename(&path, &backup);
    }
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let source = sanitize(source).replace('\n', " ");
    let message = sanitize(message);
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|error| error.to_string())?;
    writeln!(file, "[{timestamp}] [{source}] {message}").map_err(|error| error.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn append_error_writes_sanitized_entry_and_rotates() {
        let dir = tempfile::tempdir().unwrap();
        let path = append_error(dir.path(), "react", "boom\x00\x07line").unwrap();
        let content = fs::read_to_string(&path).unwrap();
        assert!(content.contains("[react] boom  line"));

        // 1 MiB 以上の既存ログがある場合は .1 へローテーションされる
        fs::write(&path, vec![b'a'; (MAX_LOG_BYTES + 16) as usize]).unwrap();
        append_error(dir.path(), "window", "after-rotate").unwrap();
        assert!(dir.path().join("sdedit-errors.log.1").exists());
        let next = fs::read_to_string(&path).unwrap();
        assert!(next.contains("after-rotate"));
        assert!(next.len() < 256);
    }
}
