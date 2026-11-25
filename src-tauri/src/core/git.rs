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

pub(crate) fn status(root: &Path) -> Result<GitStatus, String> {
    let prefix = stdout(git(root, ["rev-parse", "--show-prefix"])?)?;
    let prefix = prefix.strip_suffix(b"\n").unwrap_or(&prefix);
    let branch_command = git(root, ["symbolic-ref", "--quiet", "--short", "HEAD"])?;
    let branch = branch_command.status.success().then(|| {
        String::from_utf8_lossy(&branch_command.stdout)
            .trim_end_matches(['\r', '\n'])
            .to_owned()
    });
    let records = stdout(git(
        root,
        [
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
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
            path: root.join(relative_path),
            relative_path: relative_path.to_owned(),
            index: *index as char,
            worktree: *worktree as char,
        });
    }
    Ok(GitStatus { branch, files })
}

pub(crate) fn diff(
    root: &Path,
    file: &Path,
    staged: bool,
    untracked: bool,
) -> Result<String, String> {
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
        match ancestor.canonicalize() {
            Ok(path) if path.starts_with(root) => break,
            Ok(_) => return Err("Path is outside the workspace.".into()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.to_string()),
        }
    }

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn git_status_and_diff_work_from_a_nested_workspace_with_literal_paths() {
        let directory = tempfile::tempdir().unwrap();
        let repository = directory.path().canonicalize().unwrap();
        let root = repository.join("nested");
        fs::create_dir(&root).unwrap();
        stdout(git(&repository, ["init", "-q"]).unwrap()).unwrap();
        let file = root.join("[日本語].txt");
        fs::write(&file, "first\n").unwrap();
        let status = super::status(&root).unwrap();
        assert_eq!(status.files.len(), 1);
        assert_eq!(status.files[0].relative_path, "[日本語].txt");
        assert!(diff(&root, &file, false, true).unwrap().contains("+first"));
        stdout(git(&root, ["add", "--", "[日本語].txt"]).unwrap()).unwrap();
        fs::write(&file, "second\n").unwrap();
        assert!(diff(&root, &file, true, false).unwrap().contains("+first"));
        assert!(diff(&root, &file, false, false)
            .unwrap()
            .contains("+second"));
        assert!(diff(&root, &root.join("../other"), false, false).is_err());
    }
}
