//! 未保存の内容の退避（ED1、今の版の ED-06 と同じ扱い）。ファイルごとに1つ保存する。
//! 利用者のファイルの内容を含むため、本人だけが読める権限で書く。

use std::{
    fs, io,
    io::Write,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, PartialEq, Deserialize, Serialize)]
pub struct Draft {
    pub path: PathBuf,
    pub content: String,
    /// 編集を始めた時のディスクの版。違っていれば競合にする。
    pub base: String,
}

#[derive(Clone)]
pub struct Backups {
    dir: PathBuf,
}

impl Backups {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            dir: data_dir.join("backups"),
        }
    }

    fn file(&self, path: &Path) -> PathBuf {
        let name = Sha256::digest(path.as_os_str().as_encoded_bytes());
        self.dir.join(format!("{name:x}.json"))
    }

    /// 書き込みの途中で終了しても、前の退避が残るように置き換える。
    pub fn save(&self, draft: &Draft) -> io::Result<()> {
        fs::create_dir_all(&self.dir)?;
        let mut partial = tempfile::NamedTempFile::new_in(&self.dir)?;
        partial.write_all(&serde_json::to_vec(draft)?)?;
        partial.as_file().sync_all()?;
        partial
            .persist(self.file(&draft.path))
            .map_err(|error| error.error)?;
        Ok(())
    }

    fn read(file: &Path) -> Option<Draft> {
        serde_json::from_slice(&fs::read(file).ok()?).ok()
    }

    pub fn load(&self, path: &Path) -> Option<Draft> {
        Self::read(&self.file(path)).filter(|draft| draft.path == path)
    }

    pub fn remove(&self, path: &Path) {
        if let Err(error) = fs::remove_file(self.file(path)) {
            if error.kind() != io::ErrorKind::NotFound {
                eprintln!("remove a backup: {error}");
            }
        }
    }

    /// `root` の中のファイルのうち、退避があるもの。
    pub fn under(&self, root: &Path) -> Vec<PathBuf> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut paths: Vec<_> = entries
            .filter_map(|entry| Self::read(&entry.ok()?.path()))
            .map(|draft| draft.path)
            .filter(|path| path.starts_with(root))
            .collect();
        paths.sort();
        paths.dedup();
        paths
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_one_private_draft_per_file_and_folder() {
        let data = tempfile::tempdir().unwrap();
        let backups = Backups::new(data.path());
        let draft = |path: &str, content: &str| Draft {
            path: path.into(),
            content: content.into(),
            base: "1".into(),
        };
        assert!(backups.under(Path::new("/w")).is_empty());
        backups.save(&draft("/w/a", "old")).unwrap();
        backups.save(&draft("/w/a", "new")).unwrap();
        backups.save(&draft("/other/b", "x")).unwrap();
        assert_eq!(backups.load(Path::new("/w/a")), Some(draft("/w/a", "new")));
        assert_eq!(backups.under(Path::new("/w")), [PathBuf::from("/w/a")]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(backups.file(Path::new("/w/a")))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        backups.remove(Path::new("/w/a"));
        backups.remove(Path::new("/w/a"));
        assert!(backups.load(Path::new("/w/a")).is_none());
    }
}
