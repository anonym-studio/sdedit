use crate::core::{paths::canonicalize, pty_manager::program_search_path};
use serde::Serialize;
use std::{
    ffi::OsStr,
    io::Read,
    path::{Component, Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant},
};

pub(crate) mod branches;
pub(crate) mod conflicts;
pub(crate) mod history;
#[cfg(windows)]
mod job;
pub(crate) mod remote;

const GIT_TIMEOUT: Duration = Duration::from_secs(30);
/// Git の終了後、残ったプロセスが持ち続ける出力を待つ時間
const LEFTOVER_WAIT: Duration = Duration::from_secs(1);
/// 中止と時間切れで、Git が片付けるのを待つ時間
#[cfg(unix)]
const CLEANUP_WAIT: Duration = Duration::from_secs(5);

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
    /// ブランチにいない場合（デタッチ状態）の、短いコミット名
    commit: Option<String>,
    /// 途中の操作。`merge`、`rebase`、`cherry-pick`、`revert`
    operation: Option<&'static str>,
    files: Vec<GitFileStatus>,
}

fn git(root: &Path, args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> Result<Output, String> {
    let mut command = command(root);
    command.args(args);
    run(command, GIT_TIMEOUT, None)
}

fn command(root: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .current_dir(root)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_LITERAL_PATHSPECS", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(["-c", "core.fsmonitor=false"]);
    command
}

/// 利用者の設定したプログラム（ssh、フィルター、フックなど）を、ログインシェルと同じ場所から探す。
/// Finder から起動したアプリの `PATH` には、Homebrew などの場所が含まれない
fn command_with_programs(root: &Path) -> Command {
    let mut command = command(root);
    if let Some(path) = program_search_path() {
        command.env("PATH", path);
    }
    command
}

/// `cancel` を渡すと、別のスレッドから中止できる。その場合は、中止と時間切れの時に、
/// Git に片付けさせてから、Git が起動した ssh なども一緒に終了する。
/// 使用量の取得（US3）でも、`agy` の実行に使う
pub(crate) fn run(
    mut command: Command,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> Result<Output, String> {
    #[cfg(unix)]
    if cancel.is_some() {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("Could not run Git: {error}"))?;
    #[cfg(windows)]
    let job = cancel.and_then(|_| job::Job::containing(&child));

    let stdout_reader = Reader::start(child.stdout.take());
    let stderr_reader = Reader::start(child.stderr.take());

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                let cancelled = cancel.is_some_and(|cancel| cancel.load(Ordering::Relaxed));
                if cancelled || Instant::now() >= deadline {
                    #[cfg(unix)]
                    if cancel.is_some() {
                        end_group(&child);
                    }
                    #[cfg(windows)]
                    if let Some(job) = &job {
                        job.terminate();
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                    // 残った子プロセスが出力を持ち続けても待たないように、読み取りのスレッドは待たない
                    return Err(if cancelled {
                        "Cancelled.".into()
                    } else {
                        "Git command timed out.".into()
                    });
                }
                thread::sleep(Duration::from_millis(15));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Could not wait for Git: {error}"));
            }
        }
    };

    // Git が起動して残ったプロセス（ssh の接続の共有など）が出力を持ち続けても、待ち続けない
    let mut received = 0;
    let mut quiet_since = Instant::now();
    while !(stdout_reader.finished() && stderr_reader.finished()) {
        let length = stdout_reader.length() + stderr_reader.length();
        if length != received {
            received = length;
            quiet_since = Instant::now();
        } else if quiet_since.elapsed() >= LEFTOVER_WAIT {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    Ok(Output {
        status,
        stdout: stdout_reader.take(),
        stderr: stderr_reader.take(),
    })
}

/// 出力を別のスレッドで読む。終わりを待たずに、届いた分を取り出せる
struct Reader {
    buffer: Arc<Mutex<Vec<u8>>>,
    thread: thread::JoinHandle<()>,
}

impl Reader {
    fn start(pipe: Option<impl Read + Send + 'static>) -> Self {
        let buffer = Arc::<Mutex<Vec<u8>>>::default();
        let shared = buffer.clone();
        let thread = thread::spawn(move || {
            let Some(mut pipe) = pipe else { return };
            let mut chunk = vec![0; 64 * 1024];
            loop {
                match pipe.read(&mut chunk) {
                    Ok(0) => return,
                    Ok(length) => lock(&shared).extend_from_slice(&chunk[..length]),
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(_) => return,
                }
            }
        });
        Self { buffer, thread }
    }

    fn finished(&self) -> bool {
        self.thread.is_finished()
    }

    fn length(&self) -> usize {
        lock(&self.buffer).len()
    }

    fn take(&self) -> Vec<u8> {
        std::mem::take(&mut lock(&self.buffer))
    }
}

fn lock(buffer: &Mutex<Vec<u8>>) -> MutexGuard<'_, Vec<u8>> {
    buffer
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Git にロックファイルなどを片付けさせてから、残ったプロセスも終了する。
/// 番号が再利用されないように、`child` の終了は確認するだけで、回収は呼び出し元で行う
#[cfg(unix)]
fn end_group(child: &std::process::Child) {
    let Ok(pid) = i32::try_from(child.id()) else {
        return;
    };
    // SAFETY: 起動時に作ったプロセスグループへ信号を送るだけで、メモリには触れない
    unsafe {
        libc::kill(-pid, libc::SIGTERM);
    }
    let deadline = Instant::now() + CLEANUP_WAIT;
    while Instant::now() < deadline {
        // SAFETY: `info` は、この呼び出しの間だけ書き込まれる
        let ended = unsafe {
            let mut info: libc::siginfo_t = std::mem::zeroed();
            let result = libc::waitid(
                libc::P_PID,
                child.id(),
                &mut info,
                libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
            );
            result != 0 || info.si_pid() == pid
        };
        if ended {
            break;
        }
        thread::sleep(Duration::from_millis(15));
    }
    // SAFETY: 上と同じ。`child` を回収していないため、番号は再利用されていない
    unsafe {
        libc::kill(-pid, libc::SIGKILL);
    }
}

fn stdout(output: Output) -> Result<Vec<u8>, String> {
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// `--short` は、同じ名前のタグがあると `heads/` を付けるため、使わない
fn branch(root: &Path) -> Option<String> {
    let bytes = stdout(git(root, ["symbolic-ref", "--quiet", "HEAD"]).ok()?).ok()?;
    String::from_utf8(bytes).ok().map(|name| {
        let name = name.trim_end_matches(['\r', '\n']);
        name.strip_prefix("refs/heads/").unwrap_or(name).to_owned()
    })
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
    let location = stdout(git(
        root,
        ["rev-parse", "--absolute-git-dir", "--show-prefix"],
    )?)?;
    let location = location.strip_suffix(b"\n").unwrap_or(&location);
    let split = location
        .iter()
        .position(|byte| *byte == b'\n')
        .unwrap_or(location.len());
    let prefix = location.get(split + 1..).unwrap_or_default();
    let operation = std::str::from_utf8(&location[..split])
        .ok()
        .and_then(|directory| conflicts::operation(Path::new(directory)));
    let branch = branch(root);
    let commit = if branch.is_none() {
        branches::short_head(root)
    } else {
        None
    };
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
    Ok(GitStatus {
        branch,
        commit,
        operation,
        files,
    })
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

/// E1: ワークスペース配下（`.`）のみを一括ステージまたは一括解除する（外側のファイルは対象外）
pub(crate) fn set_all_staged(root: &Path, staged: bool) -> Result<(), String> {
    let args: &[&str] = if staged {
        &["add", "-A", "--", "."]
    } else if git(root, ["rev-parse", "--verify", "HEAD"])?
        .status
        .success()
    {
        &["reset", "--quiet", "HEAD", "--", "."]
    } else {
        &[
            "rm",
            "--cached",
            "--force",
            "-r",
            "--ignore-unmatch",
            "--",
            ".",
        ]
    };
    stdout(git(root, args)?).map(|_| ())
}

/// E7: HEAD 時点のファイル内容（UTF-8・1 MiB 以下）を返す。未追跡・初回コミット前・バイナリは None
pub(crate) fn head_content(root: &Path, file: &Path) -> Result<Option<String>, String> {
    let relative = workspace_file(root, file)?;
    let prefix_bytes = match stdout(git(root, ["rev-parse", "--show-prefix"])?) {
        Ok(bytes) => bytes,
        Err(_) => return Ok(None),
    };
    let prefix = String::from_utf8_lossy(prefix_bytes.strip_suffix(b"\n").unwrap_or(&prefix_bytes));
    let rel_posix = relative
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/");
    let spec = format!("HEAD:{prefix}{rel_posix}");
    let output = git(root, ["show", &spec])?;
    if !output.status.success() {
        return Ok(None);
    }
    if output.stdout.len() > 1024 * 1024 || output.stdout.contains(&0) {
        return Ok(None);
    }
    Ok(String::from_utf8(output.stdout).ok())
}

pub(crate) fn commit(root: &Path, message: &str) -> Result<(), String> {
    let message = message.trim();
    if message.is_empty() {
        return Err("Enter a commit message.".into());
    }
    // ワークスペースがリポジトリのサブディレクトリの場合、外側のステージ済み変更を誤ってコミットしない（R3-4）
    let prefix_bytes = stdout(git(root, ["rev-parse", "--show-prefix"])?)?;
    let prefix = String::from_utf8_lossy(prefix_bytes.strip_suffix(b"\n").unwrap_or(&prefix_bytes))
        .into_owned();
    if !prefix.is_empty() {
        let staged_bytes = stdout(git(root, ["diff", "--cached", "--name-only", "-z"])?)?;
        let outside: Vec<String> = staged_bytes
            .split(|&b| b == 0)
            .filter(|entry| !entry.is_empty())
            .map(|entry| String::from_utf8_lossy(entry).into_owned())
            .filter(|path| !path.starts_with(&prefix))
            .collect();
        if !outside.is_empty() {
            let preview = outside
                .iter()
                .take(5)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            let more = if outside.len() > 5 {
                format!(" (+{} more)", outside.len() - 5)
            } else {
                String::new()
            };
            return Err(format!(
                "Cannot commit because staged changes exist outside this workspace: {preview}{more}"
            ));
        }
    }
    stdout(git(root, ["commit", "-m", message])?).map(|_| ())
}

pub(crate) fn is_untracked(root: &Path, file: &Path) -> Result<bool, String> {
    let _ = workspace_file(root, file)?;
    let entry = status(root)?
        .files
        .into_iter()
        .find(|entry| entry.path == file)
        .ok_or_else(|| "Select a changed file.".to_owned())?;
    Ok(entry.index == '?' && entry.worktree == '?')
}

pub(crate) fn discard(root: &Path, file: &Path, _untracked_hint: bool) -> Result<(), String> {
    let relative = workspace_file(root, file)?;
    if file.is_dir() {
        return Err("Select a changed file.".into());
    }
    // 実行直前の Git 状態を取得し、純粋な未追跡 (??) のときだけ削除する（R3-5）
    let entry = status(root)?
        .files
        .into_iter()
        .find(|entry| entry.path == file)
        .ok_or_else(|| "Select a changed file.".to_owned())?;
    if entry.index == '?' && entry.worktree == '?' {
        std::fs::remove_file(file).map_err(|error| error.to_string())?;
        return Ok(());
    }
    if entry.worktree == ' ' {
        return Err("No unstaged changes to discard.".into());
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
mod test_support {
    use super::{canonicalize, commit, git, set_staged, stdout, Path, PathBuf};

    /// 一時フォルダーの中の、空のリポジトリ
    pub(super) fn repository() -> (tempfile::TempDir, PathBuf) {
        let directory = tempfile::tempdir().unwrap();
        let root = canonicalize(directory.path()).unwrap().join("work");
        std::fs::create_dir(&root).unwrap();
        stdout(git(&root, ["init", "-q", "-b", "main"]).unwrap()).unwrap();
        for (key, value) in [
            ("user.name", "Test"),
            ("user.email", "test@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
            stdout(git(&root, ["config", key, value]).unwrap()).unwrap();
        }
        (directory, root)
    }

    pub(super) fn commit_file(root: &Path, name: &str, content: &str, message: &str) {
        std::fs::write(root.join(name), content).unwrap();
        set_staged(root, &root.join(name), true).unwrap();
        commit(root, message).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[cfg(unix)]
    #[test]
    fn a_process_left_behind_does_not_hold_up_a_finished_command() {
        for cancel in [None, Some(AtomicBool::new(false))] {
            let mut command = Command::new("sh");
            // ssh の接続の共有（ControlPersist）のように、標準エラーを持ち続ける
            command.args(["-c", "sleep 5 >/dev/null & echo done; echo note >&2"]);
            let started = Instant::now();
            let output = run(command, GIT_TIMEOUT, cancel.as_ref()).unwrap();
            assert!(started.elapsed() < Duration::from_secs(3));
            assert!(output.status.success());
            assert_eq!(output.stdout, b"done\n");
            assert_eq!(output.stderr, b"note\n");
        }
    }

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
        stdout(git(&root, ["config", "core.autocrlf", "false"]).unwrap()).unwrap();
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

        // R3-5: 追跡済みファイルに対して untracked_hint=true が渡されても削除せず checkout で復元する
        fs::write(&tracked, "modified\n").unwrap();
        discard(&root, &tracked, true).unwrap();
        assert!(tracked.exists());
        assert_eq!(fs::read_to_string(&tracked).unwrap(), "v1\n");
    }

    #[test]
    fn git_commit_rejects_staged_changes_outside_nested_workspace() {
        let directory = tempfile::tempdir().unwrap();
        let repo = canonicalize(directory.path()).unwrap();
        stdout(git(&repo, ["init", "-q"]).unwrap()).unwrap();
        stdout(git(&repo, ["config", "user.name", "Test"]).unwrap()).unwrap();
        stdout(git(&repo, ["config", "user.email", "test@example.invalid"]).unwrap()).unwrap();

        let sub = repo.join("sub");
        fs::create_dir(&sub).unwrap();
        let outside = repo.join("outside.txt");
        let inside = sub.join("inside.txt");
        fs::write(&outside, "out\n").unwrap();
        fs::write(&inside, "in\n").unwrap();

        set_staged(&repo, &outside, true).unwrap();
        set_staged(&sub, &inside, true).unwrap();

        // R3-4: サブディレクトリをワークスペースとしたコミットは外側のステージ変更があると拒否される
        let err = commit(&sub, "Should fail").unwrap_err();
        assert!(err.contains("outside.txt"));

        // 外側のステージを解除すればコミット成功
        set_staged(&repo, &outside, false).unwrap();
        commit(&sub, "Inside only").unwrap();
        assert!(status(&sub).unwrap().files.is_empty());
    }

    #[test]
    fn set_all_staged_only_affects_files_inside_workspace() {
        let directory = tempfile::tempdir().unwrap();
        let repo = canonicalize(directory.path()).unwrap();
        stdout(git(&repo, ["init", "-q"]).unwrap()).unwrap();
        stdout(git(&repo, ["config", "user.name", "Test"]).unwrap()).unwrap();
        stdout(git(&repo, ["config", "user.email", "test@example.invalid"]).unwrap()).unwrap();

        let sub = repo.join("sub");
        fs::create_dir(&sub).unwrap();
        fs::write(repo.join("outside.txt"), "out\n").unwrap();
        fs::write(sub.join("a.txt"), "a\n").unwrap();
        fs::write(sub.join("b.txt"), "b\n").unwrap();

        set_all_staged(&sub, true).unwrap();
        let repo_files = status(&repo).unwrap().files;
        assert!(repo_files
            .iter()
            .any(|f| f.relative_path == "outside.txt" && f.index == '?'));
        assert!(repo_files
            .iter()
            .any(|f| f.relative_path == "sub/a.txt" && f.index == 'A'));
        assert!(repo_files
            .iter()
            .any(|f| f.relative_path == "sub/b.txt" && f.index == 'A'));

        set_all_staged(&sub, false).unwrap();
        let after = status(&sub).unwrap().files;
        assert!(after.iter().all(|f| f.index == '?'));
    }

    #[test]
    fn head_content_returns_head_text_and_none_for_untracked() {
        let directory = tempfile::tempdir().unwrap();
        let repo = canonicalize(directory.path()).unwrap();
        stdout(git(&repo, ["init", "-q"]).unwrap()).unwrap();
        stdout(git(&repo, ["config", "user.name", "Test"]).unwrap()).unwrap();
        stdout(git(&repo, ["config", "user.email", "test@example.invalid"]).unwrap()).unwrap();

        let sub = repo.join("sub");
        fs::create_dir(&sub).unwrap();
        let tracked = sub.join("tracked.txt");
        let untracked = sub.join("new.txt");
        fs::write(&tracked, "line1\nline2\n").unwrap();
        fs::write(&untracked, "fresh\n").unwrap();

        // 初回コミット前は None
        assert_eq!(head_content(&sub, &tracked).unwrap(), None);

        set_staged(&sub, &tracked, true).unwrap();
        commit(&sub, "Initial").unwrap();
        fs::write(&tracked, "line1\nchanged\n").unwrap();

        // サブディレクトリをワークスペースにしても正しく HEAD 内容が取れる
        assert_eq!(
            head_content(&sub, &tracked).unwrap().as_deref(),
            Some("line1\nline2\n")
        );
        assert_eq!(head_content(&sub, &untracked).unwrap(), None);
    }
}
