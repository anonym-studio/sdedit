//! GH1、GH2: コミットの履歴、コミットの内容、行ごとの最終変更。読み取りだけを行う

use super::{git, stdout, workspace_file};
use serde::Serialize;
use std::{
    collections::HashMap,
    ffi::OsStr,
    path::{Component, Path},
};

const PAGE: usize = 200;
/// これより大きい差分は表示しない
const MAX_PATCH: usize = 1024 * 1024;
const MAX_FILES: usize = 5000;
/// 画面の Git ガターと同じ制限
const MAX_BLAME_LINES: usize = 4000;

#[derive(Serialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Commit {
    hash: String,
    short_hash: String,
    subject: String,
    author: String,
    /// ISO 8601
    date: String,
    /// ファイルの履歴の場合の、そのコミットでのパス（名前の変更をたどる）
    relative_path: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct History {
    commits: Vec<Commit>,
    has_more: bool,
}

#[derive(Serialize, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CommitFile {
    status: char,
    relative_path: String,
    old_path: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CommitDetails {
    commit: Commit,
    message: String,
    files: Vec<CommitFile>,
    /// ファイルが多いため、一部だけを返した
    truncated: bool,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BlameCommit {
    hash: String,
    short_hash: String,
    author: String,
    /// UNIX 時間（秒）
    time: i64,
    summary: String,
    /// まだコミットしていない行
    uncommitted: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Blame {
    commits: Vec<BlameCommit>,
    /// 行ごとの `commits` の位置
    lines: Vec<usize>,
}

const FORMAT: &str = "--format=%x1e%H%x00%h%x00%s%x00%an%x00%aI%x00";

fn commit_from(record: &str) -> Option<Commit> {
    let mut fields = record.splitn(6, '\0').map(str::to_owned);
    Some(Commit {
        hash: fields.next()?,
        short_hash: fields.next()?,
        subject: fields.next()?,
        author: fields.next()?,
        date: fields.next()?,
        relative_path: fields
            .next()
            .map(|rest| rest.trim_matches(['\0', '\n']).to_owned())
            .filter(|path| !path.is_empty()),
    })
}

pub(crate) fn log(root: &Path, file: Option<&Path>, skip: usize) -> Result<History, String> {
    if !git(root, ["rev-parse", "--verify", "--quiet", "HEAD"])?
        .status
        .success()
    {
        return Ok(History {
            commits: Vec::new(),
            has_more: false,
        });
    }
    let base = ["log", "-z", "--no-show-signature", "--no-color", FORMAT];
    let mut args: Vec<String> = base.map(str::to_owned).to_vec();
    if let Some(file) = file {
        let relative = workspace_file(root, file)?;
        // `--follow` では `--skip` の数え方が変わるため、先頭から読んで除く
        args.push(format!("--max-count={}", skip + PAGE + 1));
        args.extend(["--follow", "--name-only", "--relative", "--"].map(str::to_owned));
        let args = args
            .iter()
            .map(OsStr::new)
            .chain([relative.as_os_str()])
            .collect::<Vec<_>>();
        return Ok(page(&stdout(git(root, args)?)?, skip));
    }
    args.push(format!("--skip={skip}"));
    args.push(format!("--max-count={}", PAGE + 1));
    // リポジトリの一部を開いている場合は、その中の変更だけを示す
    if stdout(git(root, ["rev-parse", "--show-prefix"])?)?.len() > 1 {
        args.extend(["--", "."].map(str::to_owned));
    }
    Ok(page(&stdout(git(root, args)?)?, 0))
}

fn page(bytes: &[u8], skip: usize) -> History {
    let text = String::from_utf8_lossy(bytes);
    let mut commits: Vec<_> = text
        .split('\u{1e}')
        .skip(1)
        .filter_map(commit_from)
        .skip(skip)
        .collect();
    let has_more = commits.len() > PAGE;
    commits.truncate(PAGE);
    History { commits, has_more }
}

fn check_hash(hash: &str) -> Result<(), String> {
    if (4..=64).contains(&hash.len()) && hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err("Invalid commit.".into())
    }
}

pub(crate) fn details(root: &Path, hash: &str) -> Result<CommitDetails, String> {
    check_hash(hash)?;
    let format = format!("{FORMAT}%B");
    let head = stdout(git(
        root,
        [
            "show",
            "-s",
            "--no-show-signature",
            "--no-color",
            &format,
            hash,
            "--",
        ],
    )?)?;
    let head = String::from_utf8_lossy(&head);
    let mut commit = commit_from(head.trim_start_matches('\u{1e}')).ok_or("Invalid commit.")?;
    commit.relative_path = None;
    let message = head.splitn(6, '\0').nth(5).unwrap_or_default().trim();

    // マージは、最初の親との差を示す
    let names = stdout(git(
        root,
        [
            "show",
            "--format=",
            "--no-show-signature",
            "-m",
            "--first-parent",
            "--name-status",
            "--find-renames",
            "--relative",
            "-z",
            hash,
            "--",
        ],
    )?)?;
    let names = String::from_utf8_lossy(&names);
    let mut fields = names
        .split('\0')
        .map(|field| field.trim_start_matches('\n'))
        .filter(|field| !field.is_empty());
    let mut files = Vec::new();
    while let Some(status) = fields.next().and_then(|field| field.chars().next()) {
        let Some(path) = fields.next() else { break };
        let (old_path, relative_path) = if matches!(status, 'R' | 'C') {
            let Some(next) = fields.next() else { break };
            (Some(path.to_owned()), next.to_owned())
        } else {
            (None, path.to_owned())
        };
        files.push(CommitFile {
            status,
            relative_path,
            old_path,
        });
    }
    let truncated = files.len() > MAX_FILES;
    files.truncate(MAX_FILES);
    Ok(CommitDetails {
        commit,
        message: message.to_owned(),
        files,
        truncated,
    })
}

/// コミットの中の1ファイルの差分。大きすぎる場合は `None`
pub(crate) fn patch(
    root: &Path,
    hash: &str,
    relative_path: &str,
    old_path: Option<&str>,
) -> Result<Option<String>, String> {
    check_hash(hash)?;
    let paths: Vec<&str> = old_path.into_iter().chain([relative_path]).collect();
    if paths.iter().any(|path| {
        path.is_empty()
            || !Path::new(path)
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
    }) {
        return Err("Path is outside the workspace.".into());
    }
    let args = [
        "show",
        "--format=",
        "--no-show-signature",
        "-m",
        "--first-parent",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--find-renames",
        "--relative",
        hash,
        "--",
    ];
    let bytes = stdout(git(root, args.into_iter().chain(paths))?)?;
    Ok((bytes.len() <= MAX_PATCH).then(|| String::from_utf8_lossy(&bytes).into_owned()))
}

pub(crate) fn blame(root: &Path, file: &Path) -> Result<Blame, String> {
    let relative = workspace_file(root, file)?;
    let content = std::fs::read(file).map_err(|error| error.to_string())?;
    if content.iter().filter(|byte| **byte == b'\n').count() > MAX_BLAME_LINES {
        return Err(format!(
            "Blame is not available for files with more than {MAX_BLAME_LINES} lines."
        ));
    }
    let args = ["blame", "--porcelain", "--no-textconv", "--"].map(OsStr::new);
    let bytes = stdout(git(root, args.into_iter().chain([relative.as_os_str()]))?)?;
    Ok(parse_blame(&String::from_utf8_lossy(&bytes)))
}

fn parse_blame(text: &str) -> Blame {
    let mut blame = Blame {
        commits: Vec::new(),
        lines: Vec::new(),
    };
    let mut known: HashMap<String, usize> = HashMap::new();
    let mut current = 0;
    let mut header = true;
    for line in text.split('\n') {
        if header {
            let Some(hash) = line.split(' ').next().filter(|hash| hash.len() >= 40) else {
                continue;
            };
            current = *known.entry(hash.to_owned()).or_insert_with(|| {
                blame.commits.push(BlameCommit {
                    hash: hash.to_owned(),
                    short_hash: hash[..8].to_owned(),
                    author: String::new(),
                    time: 0,
                    summary: String::new(),
                    uncommitted: hash.bytes().all(|byte| byte == b'0'),
                });
                blame.commits.len() - 1
            });
            header = false;
        } else if line.starts_with('\t') {
            blame.lines.push(current);
            header = true;
        } else if let Some((key, value)) = line.split_once(' ') {
            let commit = &mut blame.commits[current];
            match key {
                "author" => commit.author = value.to_owned(),
                "author-time" => commit.time = value.parse().unwrap_or(0),
                "summary" => commit.summary = value.to_owned(),
                _ => {}
            }
        }
    }
    blame
}

#[cfg(test)]
mod tests {
    use super::super::{
        branches,
        test_support::{commit_file, repository},
    };
    use super::*;
    use std::fs;

    #[test]
    fn history_follows_renames_and_shows_each_commit() {
        let (_directory, root) = repository();
        assert!(log(&root, None, 0).unwrap().commits.is_empty());
        commit_file(&root, "古い.txt", "a\nb\nc\nd\n", "最初の\n\n本文 \"引用\"");
        commit_file(&root, "other.txt", "x\n", "other");
        stdout(git(&root, ["mv", "古い.txt", "新しい.txt"]).unwrap()).unwrap();
        commit_file(&root, "新しい.txt", "a\nb\nc\nD\n", "rename");

        let all = log(&root, None, 0).unwrap();
        assert!(!all.has_more);
        let subjects: Vec<_> = all.commits.iter().map(|c| c.subject.as_str()).collect();
        assert_eq!(subjects, ["rename", "other", "最初の"]);
        assert_eq!(log(&root, None, 2).unwrap().commits.len(), 1);

        let file = log(&root, Some(&root.join("新しい.txt")), 0)
            .unwrap()
            .commits;
        let paths: Vec<_> = file.iter().map(|c| c.relative_path.as_deref()).collect();
        assert_eq!(paths, [Some("新しい.txt"), Some("古い.txt")]);
        let rest = log(&root, Some(&root.join("新しい.txt")), 1).unwrap();
        assert_eq!(rest.commits[0].subject, "最初の");

        let first = details(&root, &file[1].hash).unwrap();
        assert_eq!(first.message, "最初の\n\n本文 \"引用\"");
        assert_eq!(first.files[0].status, 'A');
        let renamed = details(&root, &file[0].hash).unwrap();
        assert_eq!(
            renamed.files,
            [CommitFile {
                status: 'R',
                relative_path: "新しい.txt".into(),
                old_path: Some("古い.txt".into()),
            }]
        );
        let diff = patch(&root, &file[0].hash, "新しい.txt", Some("古い.txt"))
            .unwrap()
            .unwrap();
        assert!(diff.contains("-d") && diff.contains("+D") && !diff.contains("+a"));

        assert!(details(&root, "--output=x").is_err());
        assert!(patch(&root, &file[0].hash, "../x", None).is_err());
    }

    #[test]
    fn history_has_pages_and_leaves_out_huge_patches() {
        let (_directory, root) = repository();
        commit_file(&root, "big.txt", &"0123456789\n".repeat(120_000), "big");
        let big = log(&root, None, 0).unwrap().commits[0].hash.clone();
        assert_eq!(details(&root, &big).unwrap().files.len(), 1);
        assert_eq!(patch(&root, &big, "big.txt", None).unwrap(), None);

        // 201件のコミットを、まとめて作る
        let mut stream = String::new();
        for index in 0..201 {
            stream.push_str(&format!(
                "commit refs/heads/many\ncommitter T <t@example.invalid> {} +0000\ndata 1\nx\nM 644 inline a.txt\ndata 3\n{index:03}\n",
                1_700_000_000 + index
            ));
        }
        let input = root.join(".git/import");
        fs::write(&input, stream).unwrap();
        assert!(std::process::Command::new("git")
            .current_dir(&root)
            .args(["fast-import", "--quiet"])
            .stdin(fs::File::open(&input).unwrap())
            .status()
            .unwrap()
            .success());
        branches::switch(&root, "many", &Default::default()).unwrap();
        for file in [None, Some(root.join("a.txt"))] {
            let first = log(&root, file.as_deref(), 0).unwrap();
            assert_eq!((first.commits.len(), first.has_more), (200, true));
            let last = log(&root, file.as_deref(), 200).unwrap();
            assert_eq!((last.commits.len(), last.has_more), (1, false));
        }
    }

    #[test]
    fn a_merge_shows_the_changes_it_brought_in() {
        let (_directory, root) = repository();
        commit_file(&root, "a.txt", "a\n", "base");
        branches::create(&root, "topic", &Default::default()).unwrap();
        commit_file(&root, "topic.txt", "t\n", "topic");
        branches::switch(&root, "main", &Default::default()).unwrap();
        commit_file(&root, "b.txt", "b\n", "main");
        stdout(git(&root, ["merge", "-q", "--no-edit", "topic"]).unwrap()).unwrap();
        let merge = &log(&root, None, 0).unwrap().commits[0];
        let details = details(&root, &merge.hash).unwrap();
        assert_eq!(details.files.len(), 1);
        assert_eq!(details.files[0].relative_path, "topic.txt");
        assert!(patch(&root, &merge.hash, "topic.txt", None)
            .unwrap()
            .unwrap()
            .contains("+t"));
    }

    #[test]
    fn only_the_opened_part_of_a_repository_is_shown() {
        let (_directory, root) = repository();
        commit_file(&root, "outside.txt", "x\n", "outside");
        fs::create_dir(root.join("sub")).unwrap();
        commit_file(&root, "sub/a.txt", "x\n", "inside");
        let sub = root.join("sub");
        let commits = log(&sub, None, 0).unwrap().commits;
        assert_eq!(commits.len(), 1);
        let details = details(&sub, &commits[0].hash).unwrap();
        assert_eq!(details.files[0].relative_path, "a.txt");
        assert!(patch(&sub, &commits[0].hash, "a.txt", None)
            .unwrap()
            .unwrap()
            .contains("+x"));
        let file = log(&sub, Some(&sub.join("a.txt")), 0).unwrap().commits;
        assert_eq!(file[0].relative_path.as_deref(), Some("a.txt"));
    }

    #[test]
    fn blame_names_the_commit_of_each_line() {
        let (_directory, root) = repository();
        commit_file(&root, "名前.txt", "one\n\ttwo\n", "first");
        commit_file(&root, "名前.txt", "one\n\ttwo\nthree\n", "second");
        let file = root.join("名前.txt");
        fs::write(&file, "one\n\ttwo\nthree\nfour\n").unwrap();
        let blame = blame(&root, &file).unwrap();
        let summary = |line: usize| blame.commits[blame.lines[line]].summary.as_str();
        assert_eq!(blame.lines.len(), 4);
        assert_eq!(
            (summary(0), summary(1), summary(2)),
            ("first", "first", "second")
        );
        let last = &blame.commits[blame.lines[3]];
        assert!(last.uncommitted);
        assert_eq!(blame.commits[0].author, "Test");
        assert!(blame.commits[0].time > 0);

        fs::write(&file, "x\n".repeat(4001)).unwrap();
        assert!(super::blame(&root, &file).is_err());
    }
}
