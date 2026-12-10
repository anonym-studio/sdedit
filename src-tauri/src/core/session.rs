//! 開いていたウィンドウの保存と、次の起動での開き直し（SE1）

use super::window_state::WindowBounds;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

const FILE_NAME: &str = "windows.json";
/// 1回の起動で開き直すウィンドウの上限
const MAX_WINDOWS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SavedWindow {
    pub(crate) folder: PathBuf,
    #[serde(default)]
    pub(crate) bounds: Option<WindowBounds>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Session {
    pub(crate) restore: bool,
    /// 最後に使ったウィンドウが先頭
    pub(crate) windows: Vec<SavedWindow>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            restore: true,
            windows: Vec::new(),
        }
    }
}

impl Session {
    /// 開き直すウィンドウ。なくなったフォルダーと重複は除く
    pub(crate) fn restorable(&self) -> Vec<SavedWindow> {
        if !self.restore {
            return Vec::new();
        }
        let mut result: Vec<SavedWindow> = Vec::new();
        for window in &self.windows {
            if window.folder.is_dir() && result.iter().all(|seen| seen.folder != window.folder) {
                result.push(window.clone());
            }
        }
        result.truncate(MAX_WINDOWS);
        result
    }
}

pub(crate) fn load(dir: &Path) -> Session {
    fs::read_to_string(dir.join(FILE_NAME))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

/// 書き込みの途中で終了しても前の内容が残るように、置き換えて保存する
pub(crate) fn save(dir: &Path, session: &Session) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    let json = serde_json::to_string(session).map_err(|error| error.to_string())?;
    let temporary = dir.join(format!("{FILE_NAME}.tmp"));
    fs::write(&temporary, json).map_err(|error| error.to_string())?;
    fs::rename(&temporary, dir.join(FILE_NAME)).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(folder: &Path) -> SavedWindow {
        SavedWindow {
            folder: folder.to_path_buf(),
            bounds: Some(WindowBounds {
                x: 10,
                y: 20,
                width: 900,
                height: 600,
            }),
        }
    }

    #[test]
    fn se1_restoring_is_on_by_default_and_survives_a_broken_file() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(dir.path()), Session::default());
        assert!(load(dir.path()).restore);
        fs::write(dir.path().join(FILE_NAME), "not json").unwrap();
        assert_eq!(load(dir.path()), Session::default());
    }

    #[test]
    fn se1_saved_windows_are_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let session = Session {
            restore: true,
            windows: vec![window(dir.path())],
        };
        save(dir.path(), &session).unwrap();
        assert_eq!(load(dir.path()), session);
    }

    #[test]
    fn se1_missing_and_repeated_folders_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let session = Session {
            restore: true,
            windows: vec![
                window(&dir.path().join("gone")),
                window(dir.path()),
                window(dir.path()),
            ],
        };
        assert_eq!(session.restorable(), [window(dir.path())]);
        let off = Session {
            restore: false,
            ..session
        };
        assert!(off.restorable().is_empty());
    }
}
