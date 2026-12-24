//! RL-17（CL3）: 開いているフォルダーの外にある、コマンドラインで指定されたファイルの読み書きの許可

use crate::core::paths::canonicalize;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

/// 許可の対象はファイル単位で、読み込みと保存にだけ使う。
/// 画面は、コマンドラインで指定されたパス（候補）を許可に変えることだけができる。
#[derive(Default)]
pub struct ExternalFiles {
    offered: HashSet<PathBuf>,
    granted: HashSet<PathBuf>,
    /// 言語サーバーが示した定義の場所。読み込みだけを許可する（LS3）
    readable: HashSet<PathBuf>,
}

impl ExternalFiles {
    /// コマンドラインで指定されたパスを候補にする。パスは解決済みのもの
    pub fn offer(&mut self, path: &Path) {
        self.offered.insert(path.to_path_buf());
    }

    pub fn allow(&mut self, path: &Path) -> Result<(), String> {
        if self.offered.remove(path) {
            self.granted.insert(path.to_path_buf());
        }
        if self.granted.contains(path) {
            Ok(())
        } else {
            Err("Only files named on the command line can be opened outside the folder.".into())
        }
    }

    pub fn allow_reading(&mut self, path: &Path) {
        if let Ok(path) = canonicalize(path) {
            self.readable.insert(path);
        }
    }

    /// 読み込みだけを許可したファイルの、検証に使う親ディレクトリ
    pub fn readable_root_for(&self, path: &Path) -> Option<PathBuf> {
        let target = canonicalize(path).ok()?;
        self.readable
            .contains(&target)
            .then(|| target.parent().map(Path::to_path_buf))
            .flatten()
    }

    pub fn release(&mut self, path: &Path) {
        self.readable.remove(path);
        self.granted.remove(path);
    }

    /// フォルダーを切り替えると、開いていたタブは閉じるため、許可を取り消す
    pub fn revoke_all(&mut self) {
        self.granted.clear();
        self.readable.clear();
    }

    /// 許可したファイルであれば、読み書きの検証に使う親ディレクトリを返す
    pub fn root_for(&self, path: &Path) -> Option<PathBuf> {
        let target = canonicalize(path).ok().or_else(|| {
            // まだないファイル。リンク切れのシンボリックリンクは対象にしない
            if std::fs::symlink_metadata(path).is_ok() {
                return None;
            }
            Some(canonicalize(path.parent()?).ok()?.join(path.file_name()?))
        })?;
        self.granted
            .contains(&target)
            .then(|| target.parent().map(Path::to_path_buf))
            .flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::files;

    fn fixture() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let root = canonicalize(tmp.path()).unwrap();
        std::fs::write(root.join("named.txt"), "named").unwrap();
        std::fs::write(root.join("sibling.txt"), "sibling").unwrap();
        (tmp, root)
    }

    #[test]
    fn grants_only_paths_named_on_the_command_line() {
        let (_tmp, root) = fixture();
        let named = root.join("named.txt");
        let sibling = root.join("sibling.txt");
        let mut external = ExternalFiles::default();
        assert!(external.allow(&named).is_err());
        assert!(external.root_for(&named).is_none());

        external.offer(&named);
        assert!(external.root_for(&named).is_none());
        external.allow(&named).unwrap();
        external.allow(&named).unwrap();
        assert!(external.allow(&sibling).is_err());
        assert!(external.root_for(&sibling).is_none());
        assert!(external.root_for(&root).is_none());

        let parent = external.root_for(&named).unwrap();
        let revision = files::write(&parent, &named, "changed", None);
        assert!(
            revision.is_err(),
            "an existing file is never replaced blindly"
        );
        files::read(&parent, &named).unwrap();

        external.release(&named);
        assert!(external.root_for(&named).is_none());
        assert!(external.allow(&named).is_err());
    }

    #[test]
    fn ls3_reads_but_does_not_save_a_definition_outside_the_folder() {
        let (_dir, path) = fixture();
        let mut external = ExternalFiles::default();
        assert_eq!(external.readable_root_for(&path), None);
        external.allow_reading(&path);
        assert_eq!(external.readable_root_for(&path).as_deref(), path.parent());
        assert_eq!(external.root_for(&path), None);
        external.release(&path);
        assert_eq!(external.readable_root_for(&path), None);
    }

    #[test]
    fn creates_a_named_file_that_does_not_exist_yet() {
        let (_tmp, root) = fixture();
        let new = root.join("new.txt");
        let mut external = ExternalFiles::default();
        external.offer(&new);
        external.allow(&new).unwrap();
        let parent = external.root_for(&new).unwrap();
        files::write(&parent, &new, "created", None).unwrap();
        assert_eq!(std::fs::read_to_string(&new).unwrap(), "created");
        external.revoke_all();
        assert!(external.root_for(&new).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_a_link_that_replaced_the_named_file() {
        let (_tmp, root) = fixture();
        let named = root.join("named.txt");
        let mut external = ExternalFiles::default();
        external.offer(&named);
        external.allow(&named).unwrap();
        std::fs::remove_file(&named).unwrap();
        std::os::unix::fs::symlink(root.join("sibling.txt"), &named).unwrap();
        assert!(external.root_for(&named).is_none());
        std::fs::remove_file(&named).unwrap();
        std::os::unix::fs::symlink(root.join("absent.txt"), &named).unwrap();
        assert!(external.root_for(&named).is_none());
    }
}
