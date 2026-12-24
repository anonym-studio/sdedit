//! GB1: ローカルブランチの一覧、作成、切り替え

use super::{branch, command_with_programs, git, run, stdout};
use serde::Serialize;
use std::{path::Path, sync::atomic::AtomicBool, time::Duration};

/// 大きなリポジトリや、LFS のファイルの取得を、途中で打ち切らないための時間
pub(super) const SWITCH_TIMEOUT: Duration = Duration::from_secs(30 * 60);

#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Branches {
    pub(crate) current: Option<String>,
    /// 現在のコミットの短い名前。最初のコミットの前は `None`
    pub(crate) commit: Option<String>,
    /// 最近コミットした順
    pub(crate) names: Vec<String>,
    pub(crate) upstream: Option<String>,
    /// 上流との差（`ahead 1, behind 2` の形）。最後に fetch した時点のもの
    pub(crate) track: Option<String>,
}

pub(super) fn short_head(root: &Path) -> Option<String> {
    let bytes = stdout(git(root, ["rev-parse", "--short", "--verify", "HEAD"]).ok()?).ok()?;
    Some(String::from_utf8_lossy(&bytes).trim().to_owned())
}

pub(crate) fn list(root: &Path) -> Result<Branches, String> {
    let bytes = stdout(git(
        root,
        [
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(HEAD)%00%(refname:lstrip=2)%00%(upstream:lstrip=2)%00%(upstream:track,nobracket)",
            "refs/heads",
        ],
    )?)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut result = Branches {
        current: branch(root),
        commit: short_head(root),
        names: Vec::new(),
        upstream: None,
        track: None,
    };
    for line in text.lines() {
        let mut fields = line.split('\0');
        let head = fields.next();
        let Some(name) = fields.next() else { continue };
        if head == Some("*") {
            let mut value = || fields.next().filter(|v| !v.is_empty()).map(str::to_owned);
            result.upstream = value();
            result.track = value();
        }
        result.names.push(name.to_owned());
    }
    Ok(result)
}

/// 未コミットの変更（未追跡のファイルを含む）があるか
pub(crate) fn has_changes(root: &Path) -> Result<bool, String> {
    Ok(!stdout(git(root, ["status", "--porcelain=v1", "-z"])?)?.is_empty())
}

pub(crate) fn create(root: &Path, name: &str, cancel: &AtomicBool) -> Result<(), String> {
    let name = name.trim();
    let reference = format!("refs/heads/{name}");
    if name.starts_with('-')
        || name == "HEAD"
        || !git(root, ["check-ref-format", &reference])?
            .status
            .success()
    {
        return Err(format!("'{name}' is not a valid branch name."));
    }
    switch_within(root, &["--create", name], SWITCH_TIMEOUT, cancel)
}

/// 途中で中止すると、一部のファイルだけが変わることがある
pub(crate) fn switch(root: &Path, name: &str, cancel: &AtomicBool) -> Result<(), String> {
    // 一覧にある名前だけを受け付け、`-` や遠隔のブランチ名として解釈させない
    if !list(root)?.names.iter().any(|existing| existing == name) {
        return Err(format!("Branch '{name}' was not found."));
    }
    switch_within(root, &["--no-guess", name], SWITCH_TIMEOUT, cancel)
}

fn switch_within(
    root: &Path,
    args: &[&str],
    timeout: Duration,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let mut command = command_with_programs(root);
    command.args(["switch", "--quiet"]).args(args);
    stdout(run(command, timeout, Some(cancel))?).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::super::test_support::{commit_file, repository};
    use super::*;
    use std::fs;

    fn create(root: &Path, name: &str) -> Result<(), String> {
        super::create(root, name, &AtomicBool::new(false))
    }

    fn switch(root: &Path, name: &str) -> Result<(), String> {
        super::switch(root, name, &AtomicBool::new(false))
    }

    #[test]
    fn branches_are_created_listed_and_switched_without_losing_changes() {
        let (_directory, root) = repository();
        commit_file(&root, "a.txt", "one\n", "first");
        let first = list(&root).unwrap();
        assert_eq!(first.current.as_deref(), Some("main"));
        assert_eq!(first.names, ["main"]);

        create(&root, "機能/a").unwrap();
        assert_eq!(list(&root).unwrap().current.as_deref(), Some("機能/a"));
        commit_file(&root, "a.txt", "two\n", "second");
        assert!(!has_changes(&root).unwrap());

        for name in [
            "-f", "--force", "a b", "a..b", "x.lock", "@{-1}", "", "HEAD",
        ] {
            assert!(create(&root, name).is_err(), "{name}");
        }
        assert!(create(&root, "main").is_err());
        assert!(switch(&root, "-").is_err());
        assert!(switch(&root, "missing").is_err());

        // 上書きされる変更があれば、Git のエラーを返し、何も変えない
        fs::write(root.join("a.txt"), "edited\n").unwrap();
        assert!(has_changes(&root).unwrap());
        assert!(switch(&root, "main").unwrap_err().contains("a.txt"));
        assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), "edited\n");
        assert_eq!(list(&root).unwrap().current.as_deref(), Some("機能/a"));

        fs::write(root.join("a.txt"), "two\n").unwrap();
        switch(&root, "main").unwrap();
        assert_eq!(fs::read_to_string(root.join("a.txt")).unwrap(), "one\n");
    }

    #[test]
    fn a_detached_head_is_shown_as_a_short_commit() {
        let (_directory, root) = repository();
        assert_eq!(list(&root).unwrap().commit, None);
        commit_file(&root, "a.txt", "one\n", "first");
        stdout(git(&root, ["switch", "-q", "--detach"]).unwrap()).unwrap();
        let status = super::super::status(&root).unwrap();
        assert_eq!(status.branch, None);
        assert_eq!(status.commit, short_head(&root));
        assert!(status.commit.unwrap().len() >= 4);
        assert_eq!(list(&root).unwrap().current, None);
    }

    #[cfg(unix)]
    #[test]
    fn a_switch_that_takes_too_long_leaves_the_repository_usable() {
        let (_directory, root) = repository();
        commit_file(&root, ".gitattributes", "*.big filter=slow\n", "first");
        create(&root, "topic").unwrap();
        commit_file(&root, "a.big", "large\n", "second");
        switch(&root, "main").unwrap();
        // 終わらないフィルター（大きな LFS のファイルの代わり）
        stdout(git(&root, ["config", "filter.slow.smudge", "sleep 30"]).unwrap()).unwrap();
        let never = AtomicBool::new(false);
        let limit = Duration::from_millis(500);
        let error = switch_within(&root, &["topic"], limit, &never).unwrap_err();
        assert!(error.contains("timed out"), "{error}");
        assert!(!root.join(".git/index.lock").exists());
        // 利用者が中止した場合
        let error = super::switch(&root, "topic", &AtomicBool::new(true)).unwrap_err();
        assert_eq!(error, "Cancelled.");
        assert!(!root.join(".git/index.lock").exists());
        stdout(git(&root, ["config", "--unset", "filter.slow.smudge"]).unwrap()).unwrap();
        switch(&root, "topic").unwrap();
        assert_eq!(fs::read_to_string(root.join("a.big")).unwrap(), "large\n");
    }
}
