//! GC1: 途中のマージなどの状態と、競合の記号の確認

use super::{git, status, stdout, workspace_file};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

pub(super) fn operation(git_dir: &Path) -> Option<&'static str> {
    [
        ("rebase-merge", "rebase"),
        ("rebase-apply", "rebase"),
        ("MERGE_HEAD", "merge"),
        ("CHERRY_PICK_HEAD", "cherry-pick"),
        ("REVERT_HEAD", "revert"),
    ]
    .into_iter()
    .find_map(|(name, operation)| git_dir.join(name).exists().then_some(operation))
}

fn unmerged(index: char, worktree: char) -> bool {
    index == 'U' || worktree == 'U' || matches!((index, worktree), ('A', 'A') | ('D', 'D'))
}

/// 開始と終了の記号がそろっているか。`=======` だけでは、文書の見出しと区別できない
fn has_markers(content: &[u8]) -> bool {
    let mut lines = content.split(|byte| *byte == b'\n');
    lines.any(|line| line.starts_with(b"<<<<<<< "))
        && lines.any(|line| line.starts_with(b">>>>>>> "))
}

/// 未マージのファイルのうち、競合の記号が残っているもの。`file` を渡すと、そのファイルだけを調べる
pub(crate) fn unresolved(root: &Path, file: Option<&Path>) -> Result<Vec<PathBuf>, String> {
    if let Some(file) = file {
        workspace_file(root, file)?;
        let relative = file.strip_prefix(root).map_err(|error| error.to_string())?;
        let args = ["ls-files", "--unmerged", "-z", "--"].map(OsStr::new);
        if stdout(git(root, args.into_iter().chain([relative.as_os_str()]))?)?.is_empty() {
            return Ok(Vec::new());
        }
    }
    Ok(status(root)?
        .files
        .into_iter()
        .filter(|entry| unmerged(entry.index, entry.worktree))
        .filter(|entry| file.is_none_or(|file| entry.path == file))
        .filter(|entry| {
            entry
                .path
                .symlink_metadata()
                .is_ok_and(|metadata| metadata.is_file())
                && std::fs::read(&entry.path).is_ok_and(|content| has_markers(&content))
        })
        .map(|entry| entry.path)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::super::{
        branches, set_staged,
        test_support::{commit_file, repository},
    };
    use super::*;
    use std::fs;

    #[test]
    fn a_conflicted_file_is_reported_until_its_markers_are_gone() {
        let (_directory, root) = repository();
        commit_file(&root, "名前.txt", "base\n", "base");
        branches::create(&root, "other", &Default::default()).unwrap();
        commit_file(&root, "名前.txt", "theirs\n", "theirs");
        branches::switch(&root, "main", &Default::default()).unwrap();
        commit_file(&root, "名前.txt", "ours\n", "ours");
        assert_eq!(status(&root).unwrap().operation, None);
        assert!(!git(&root, ["merge", "other"]).unwrap().status.success());

        let file = root.join("名前.txt");
        let current = status(&root).unwrap();
        assert_eq!(current.operation, Some("merge"));
        assert_eq!(
            (current.files[0].index, current.files[0].worktree),
            ('U', 'U')
        );
        let expected = std::slice::from_ref(&file);
        assert_eq!(unresolved(&root, None).unwrap(), expected);
        assert_eq!(unresolved(&root, Some(&file)).unwrap(), expected);

        fs::write(&file, "ours\ntheirs\n").unwrap();
        assert!(unresolved(&root, Some(&file)).unwrap().is_empty());
        set_staged(&root, &file, true).unwrap();
        assert_eq!(status(&root).unwrap().files[0].index, 'M');
        assert_eq!(status(&root).unwrap().operation, Some("merge"));
    }

    #[test]
    fn a_heading_underline_is_not_a_conflict() {
        assert!(!has_markers(b"Title\n=======\n"));
        assert!(!has_markers(b">>>>>>> b\n<<<<<<< a\n"));
        assert!(has_markers(
            b"<<<<<<< a\r\nx\r\n=======\r\ny\r\n>>>>>>> b\r\n"
        ));
    }
}
