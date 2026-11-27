use crate::core::paths::canonicalize;
use serde::Serialize;
use std::{
    ffi::OsStr,
    path::{Component, Path, PathBuf},
    process::{Command, Output},
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GitFileStatus {
    path: PathBuf,
    relative_path: String,
    index: char,
    worktree: char,
}

#[derive(Serialize)]
pub(crate) struct GitStatus {
    branch: Option<String>,
    files: Vec<GitFileStatus>,
}

fn git(root: &Path, args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> Result<Output, String> {
    Command::new("git")
        .current_dir(root)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_LITERAL_PATHSPECS", "1")
        .args(["-c", "core.fsmonitor=false"])
        .args(args)
        .output()
        .map_err(|error| format!("Could not run Git: {error}"))
}

fn stdout(output: Output) -> Result<Vec<u8>, String> {
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

fn branch(root: &Path) -> Option<String> {
    let bytes = stdout(git(root, ["symbolic-ref", "--quiet", "--short", "HEAD"]).ok()?).ok()?;
    String::from_utf8(bytes)
        .ok()
        .map(|name| name.trim_end_matches(['\r', '\n']).to_owned())
}

pub(crate) fn worktree(root: &Path) -> (Option<String>, Option<String>) {
    let metadata = git(
        root,
        [
            "rev-parse",
            "--absolute-git-dir",
            "--git-common-dir",
            "--show-toplevel",
        ],
    )
    .ok()
    .and_then(|output| stdout(output).ok())
    .and_then(|bytes| String::from_utf8(bytes).ok());
    let Some(metadata) = metadata else {
        return (None, None);
    };
    let mut lines = metadata.lines();
    let (Some(git_dir), Some(common), Some(top_level)) = (lines.next(), lines.next(), lines.next())
    else {
        return (None, None);
    };
    let common = canonicalize(root.join(common)).ok();
    let directory = Path::new(git_dir);
    let name = if common
        .as_deref()
        .is_some_and(|common| directory.starts_with(common.join("worktrees")))
    {
        directory.file_name()
    } else {
        Path::new(top_level).file_name()
    };
    (
        branch(root),
        name.and_then(OsStr::to_str).map(str::to_owned),
    )
}

pub(crate) fn status(root: &Path) -> Result<GitStatus, String> {
    let prefix = stdout(git(root, ["rev-parse", "--show-prefix"])?)?;
    let prefix = prefix.strip_suffix(b"\n").unwrap_or(&prefix);
    let branch = branch(root);
    let records = stdout(git(
        root,
        [
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--no-renames",
            "--",
            ".",
        ],
    )?)?;
    let mut files = Vec::new();
    let mut records = records.split(|byte| *byte == 0);
    while let Some(record) = records.next() {
        let [index, worktree, b' ', path @ ..] = record else {
            continue;
        };
        if matches!(index, b'R' | b'C') || matches!(worktree, b'R' | b'C') {
            records.next();
        }
        let Some(path) = path.strip_prefix(prefix) else {
            continue;
        };
        let Ok(relative_path) = std::str::from_utf8(path) else {
            continue;
        };
        files.push(GitFileStatus {
            path: root.join(relative_path.split('/').collect::<PathBuf>()),
            relative_path: relative_path.to_owned(),
            index: *index as char,
            worktree: *worktree as char,
        });
    }
    Ok(GitStatus { branch, files })
}

fn workspace_file<'a>(root: &Path, file: &'a Path) -> Result<&'a Path, String> {
    let relative = file
        .strip_prefix(root)
        .map_err(|_| "Path is outside the workspace.")?;
    if relative.as_os_str().is_empty()
        || !relative
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
    {
        return Err("Select a workspace file.".into());
    }

    // The file itself may have been deleted. Validate the first existing parent.
    for ancestor in file.ancestors() {
        match canonicalize(ancestor) {
            Ok(path) if path.starts_with(root) => break,
            Ok(_) => return Err("Path is outside the workspace.".into()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.to_string()),
        }
    }

    Ok(relative)
}

pub(crate) fn set_staged(root: &Path, file: &Path, staged: bool) -> Result<(), String> {
    let relative = workspace_file(root, file)?;
    if file.is_dir() || !status(root)?.files.iter().any(|entry| entry.path == file) {
        return Err("Select a changed file.".into());
    }

    let args: &[&str] = if staged {
        &["add", "--"]
    } else if git(root, ["rev-parse", "--verify", "HEAD"])?
        .status
        .success()
    {
        &["reset", "--quiet", "HEAD", "--"]
    } else {
        &["rm", "--cached", "--force", "--ignore-unmatch", "--"]
    };
    let args = args.iter().map(OsStr::new).chain([relative.as_os_str()]);
    stdout(git(root, args)?).map(|_| ())
}

pub(crate) fn commit(root: &Path, message: &str) -> Result<(), String> {
    let message = message.trim();
    if message.is_empty() {
        return Err("Enter a commit message.".into());
    }
    stdout(git(root, ["commit", "-m", message])?).map(|_| ())
}

pub(crate) fn discard(root: &Path, file: &Path, untracked: bool) -> Result<(), String> {
    let relative = workspace_file(root, file)?;
    if file.is_dir() || !status(root)?.files.iter().any(|entry| entry.path == file) {
        return Err("Select a changed file.".into());
    }
    if untracked {
        std::fs::remove_file(file).map_err(|error| error.to_string())?;
        return Ok(());
    }
    let args = [
        OsStr::new("checkout"),
        OsStr::new("--"),
        relative.as_os_str(),
    ];
    stdout(git(root, args)?).map(|_| ())
}

pub(crate) fn diff(
    root: &Path,
    file: &Path,
    staged: bool,
    untracked: bool,
) -> Result<String, String> {
    let relative = workspace_file(root, file)?;

    let mut args: Vec<&OsStr> = [
        "diff",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--no-renames",
        "--relative",
    ]
    .into_iter()
    .map(OsStr::new)
    .collect();
    if staged {
        args.push(OsStr::new("--cached"));
    } else if untracked {
        args.push(OsStr::new("--no-index"));
    }
    args.push(OsStr::new("--"));
    if untracked && !staged {
        args.push(OsStr::new(if cfg!(windows) { "NUL" } else { "/dev/null" }));
    }
    args.push(relative.as_os_str());

    let output = git(root, args)?;
    let bytes = if untracked && !staged && output.status.code() == Some(1) {
        output.stdout
    } else {
        stdout(output)?
    };
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub(crate) fn compare(root: &Path, before: &Path, after: &Path) -> Result<String, String> {
    let before_path = workspace_file(root, before)?;
    let after_path = workspace_file(root, after)?;
    if !before.is_file() || !after.is_file() {
        return Err("Select two regular files.".into());
    }
    let args = [
        "diff",
        "--no-index",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--",
    ];
    let output = git(
        root,
        args.into_iter()
            .map(OsStr::new)
            .chain([before_path.as_os_str(), after_path.as_os_str()]),
    )?;
    let bytes = if output.status.code() == Some(1) {
        output.stdout
    } else {
        stdout(output)?
    };
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn git_command_disables_filesystem_monitor_even_if_configured() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        stdout(git(root, ["init", "-q"]).unwrap()).unwrap();
        stdout(git(root, ["config", "--local", "core.fsmonitor", "true"]).unwrap()).unwrap();
        let value = stdout(git(root, ["config", "--get", "core.fsmonitor"]).unwrap()).unwrap();
        assert_eq!(value, b"false\n");
    }

    #[test]
    fn git_status_and_diff_work_from_a_nested_workspace_with_literal_paths() {
        let directory = tempfile::tempdir().unwrap();
        let repository = canonicalize(directory.path()).unwrap();
        let root = repository.join("nested");
        fs::create_dir(&root).unwrap();
        stdout(git(&repository, ["init", "-q"]).unwrap()).unwrap();
        let file = root.join("[日本語].txt");
        fs::write(&file, "first\n").unwrap();
        let status = super::status(&root).unwrap();
        assert_eq!(status.files.len(), 1);
        assert_eq!(status.files[0].relative_path, "[日本語].txt");
        assert!(diff(&root, &file, false, true).unwrap().contains("+first"));
        set_staged(&root, &file, true).unwrap();
        fs::write(&file, "second\n").unwrap();
        assert!(diff(&root, &file, true, false).unwrap().contains("+first"));
        assert!(diff(&root, &file, false, false)
            .unwrap()
            .contains("+second"));
        let comparison = root.join("comparison.txt");
        fs::write(&comparison, "comparison\n").unwrap();
        let patch = compare(&root, &file, &comparison).unwrap();
        assert!(patch.contains("-second") && patch.contains("+comparison"));
        assert!(compare(&root, &file, &repository).is_err());
        fs::remove_file(comparison).unwrap();
        assert!(diff(&root, &root.join("../other"), false, false).is_err());
        set_staged(&root, &file, false).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "second\n");
        assert_eq!(super::status(&root).unwrap().files[0].index, '?');
        set_staged(&root, &file, true).unwrap();
        stdout(
            git(
                &repository,
                [
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.invalid",
                    "commit",
                    "-qm",
                    "Initial",
                ],
            )
            .unwrap(),
        )
        .unwrap();
        fs::write(&file, "third\n").unwrap();
        set_staged(&root, &file, true).unwrap();
        set_staged(&root, &file, false).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "third\n");
        assert_eq!(super::status(&root).unwrap().files[0].index, ' ');
        let checkout = tempfile::tempdir().unwrap();
        let linked = checkout.path().join("linked");
        stdout(
            git(
                &repository,
                [
                    OsStr::new("worktree"),
                    OsStr::new("add"),
                    OsStr::new("-qb"),
                    OsStr::new("test-branch"),
                    linked.as_os_str(),
                ],
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(
            worktree(&linked),
            (Some("test-branch".into()), Some("linked".into()))
        );
    }

    #[test]
    fn git_commit_and_discard_work_inside_workspace() {
        let directory = tempfile::tempdir().unwrap();
        let root = canonicalize(directory.path()).unwrap();
        stdout(git(&root, ["init", "-q"]).unwrap()).unwrap();
        stdout(git(&root, ["config", "user.name", "Test"]).unwrap()).unwrap();
        stdout(git(&root, ["config", "user.email", "test@example.invalid"]).unwrap()).unwrap();

        let tracked = root.join("app.txt");
        fs::write(&tracked, "v1\n").unwrap();
        set_staged(&root, &tracked, true).unwrap();
        assert!(commit(&root, "   ").is_err());
        commit(&root, "Initial commit").unwrap();
        assert!(status(&root).unwrap().files.is_empty());

        fs::write(&tracked, "v2\n").unwrap();
        discard(&root, &tracked, false).unwrap();
        assert_eq!(fs::read_to_string(&tracked).unwrap(), "v1\n");

        let temp = root.join("temp.txt");
        fs::write(&temp, "untracked\n").unwrap();
        discard(&root, &temp, true).unwrap();
        assert!(!temp.exists());
    }
}
