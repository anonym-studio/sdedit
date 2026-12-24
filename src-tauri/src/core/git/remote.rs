//! GS1: fetch、pull（fast-forward のみ）、push。強制 push は行わない

use super::{branch, command_with_programs, git, run, stdout};
use serde::Deserialize;
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard,
    },
    time::Duration,
};

const NETWORK_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Operation {
    Fetch,
    Pull,
    Push,
}

/// ウィンドウで実行中の操作。同時に1つだけ実行し、別のスレッドから中止できる
#[derive(Default)]
pub(crate) struct Running(Mutex<Option<Arc<AtomicBool>>>);

impl Running {
    fn lock(&self) -> MutexGuard<'_, Option<Arc<AtomicBool>>> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(crate) fn start(&self) -> Result<Arc<AtomicBool>, String> {
        let mut current = self.lock();
        if current.is_some() {
            return Err("Another Git operation is running.".into());
        }
        Ok(current.insert(Arc::default()).clone())
    }

    pub(crate) fn cancel(&self) {
        if let Some(cancel) = self.lock().as_ref() {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    /// フォルダーを切り替える場合。中止し、終わるのを待たずに次の操作を受け付ける
    pub(crate) fn abandon(&self) {
        self.cancel();
        self.lock().take();
    }

    /// 切り替えの後に始まった、別の操作の記録は消さない
    pub(crate) fn finish(&self, operation: &Arc<AtomicBool>) {
        let mut current = self.lock();
        if current
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, operation))
        {
            current.take();
        }
    }
}

/// push の内容。先に調べて、上流を設定する場合は利用者に確認する
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Push {
    pub(crate) remote: String,
    pub(crate) branch: String,
    pub(crate) set_upstream: bool,
}

pub(crate) fn plan_push(root: &Path) -> Result<Push, String> {
    let branch = branch(root).ok_or("Switch to a branch before pushing.")?;
    let reference = format!("refs/heads/{branch}");
    let bytes = stdout(git(
        root,
        [
            "for-each-ref",
            "--format=%(refname)%00%(upstream:remotename)%00%(upstream:remoteref)%00%(push:remotename)",
            &reference,
        ],
    )?)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut fields = text
        .lines()
        .find_map(|line| line.strip_prefix(reference.as_str())?.strip_prefix('\0'))
        .ok_or("Create a commit before pushing.")?
        .split('\0')
        .map(str::to_owned);
    let mut next = || fields.next().unwrap_or_default();
    let (mut upstream, upstream_ref, push) = (next(), next(), next());
    if upstream == "." {
        // ローカルのブランチを追跡している。リモートへの公開は初めてとして扱い、確認する
        upstream.clear();
    }
    let remotes = stdout(git(root, ["remote"])?)?;
    let remotes = String::from_utf8_lossy(&remotes);
    let remotes: Vec<_> = remotes.lines().collect();
    let remote = if remotes.contains(&push.as_str()) {
        push
    } else if remotes.contains(&upstream.as_str()) {
        upstream.clone()
    } else if let [only] = remotes[..] {
        only.to_owned()
    } else {
        return Err("No remote to push to was found. Set it up in a terminal.".into());
    };
    // 名前の違う上流へ、意図せず書き込まない
    if remote == upstream && upstream_ref != reference {
        return Err(format!(
            "The upstream branch has a different name ({}). Push from a terminal.",
            upstream_ref.trim_start_matches("refs/heads/")
        ));
    }
    Ok(Push {
        remote,
        branch,
        set_upstream: upstream.is_empty(),
    })
}

/// 標準出力と標準エラーをまとめて返す。どちらも、URL の認証部分を伏せる
pub(crate) fn execute(
    root: &Path,
    operation: Operation,
    push: Option<&Push>,
    cancel: &AtomicBool,
) -> Result<String, String> {
    let mut command = command_with_programs(root);
    if let Some(ssh) = ssh_command(root) {
        command.env("GIT_SSH_COMMAND", ssh);
    }
    match operation {
        Operation::Fetch => {
            command.arg("fetch");
        }
        Operation::Pull => {
            command.args(["pull", "--ff-only", "--no-rebase"]);
        }
        Operation::Push => {
            let push = push.ok_or("Nothing to push.")?;
            command.arg("push");
            if push.set_upstream {
                command.arg("--set-upstream");
            }
            // `+` を付けない参照を明示し、設定による強制 push も避ける
            command.args(["--no-force", "--", &push.remote]);
            command.arg(format!("refs/heads/{0}:refs/heads/{0}", push.branch));
        }
    }
    let output = run(command, NETWORK_TIMEOUT, Some(cancel))?;
    let text = [&output.stdout, &output.stderr]
        .map(|bytes| String::from_utf8_lossy(bytes).trim().to_owned())
        .into_iter()
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let text = mask_credentials(&text);
    if output.status.success() {
        Ok(text)
    } else {
        Err(text)
    }
}

/// 利用者の ssh の設定を残したまま、対話を無効にする。ssh 以外のプログラムには渡さない
fn ssh_command(root: &Path) -> Option<String> {
    let configured = std::env::var("GIT_SSH_COMMAND").ok().or_else(|| {
        let bytes = stdout(git(root, ["config", "--get", "core.sshCommand"]).ok()?).ok()?;
        Some(String::from_utf8_lossy(&bytes).trim().to_owned())
    });
    let base = match configured {
        Some(command) if !command.is_empty() => command,
        _ if std::env::var_os("GIT_SSH").is_some() => return None,
        _ => "ssh".to_owned(),
    };
    let program = base.split_whitespace().next()?.trim_matches(['"', '\'']);
    let name = program.rsplit(['/', '\\']).next()?;
    matches!(name, "ssh" | "ssh.exe").then(|| format!("{base} -o BatchMode=yes"))
}

fn mask_credentials(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(index) = rest.find("://") {
        let (before, after) = rest.split_at(index + 3);
        result.push_str(before);
        let end = after
            .find(|c: char| c == '/' || c.is_whitespace() || matches!(c, '\'' | '"'))
            .unwrap_or(after.len());
        if let Some(at) = after[..end].rfind('@') {
            result.push_str("***");
            rest = &after[at..];
        } else {
            rest = after;
        }
    }
    result.push_str(rest);
    result
}

#[cfg(test)]
mod tests {
    use super::super::{
        branches,
        test_support::{commit_file, repository},
    };
    use super::*;
    use std::{fs, path::PathBuf, time::Instant};

    fn sync(root: &Path, operation: Operation) -> Result<String, String> {
        let push = (operation == Operation::Push)
            .then(|| plan_push(root))
            .transpose()?;
        execute(root, operation, push.as_ref(), &AtomicBool::new(false))
    }

    fn configure(root: &Path) {
        for (key, value) in [
            ("user.name", "Test"),
            ("user.email", "test@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.autocrlf", "false"),
        ] {
            stdout(git(root, ["config", key, value]).unwrap()).unwrap();
        }
    }

    /// 遠隔（ベア）と、それを共有する2つの作業フォルダー
    fn shared() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let (directory, first) = repository();
        let bare = first.with_file_name("bare.git");
        let second = first.with_file_name("second");
        stdout(
            git(
                &first,
                ["init", "-q", "--bare", "-b", "main", "../bare.git"],
            )
            .unwrap(),
        )
        .unwrap();
        stdout(git(&first, ["remote", "add", "origin", bare.to_str().unwrap()]).unwrap()).unwrap();
        commit_file(&first, "a.txt", "one\n", "first");
        assert!(plan_push(&first).unwrap().set_upstream);
        sync(&first, Operation::Push).unwrap();
        stdout(git(&first, ["clone", "-q", "../bare.git", "../second"]).unwrap()).unwrap();
        configure(&second);
        (directory, first, second)
    }

    #[test]
    fn changes_travel_through_a_remote_and_diverged_pulls_change_nothing() {
        let (_directory, first, second) = shared();
        assert!(!plan_push(&first).unwrap().set_upstream);
        assert_eq!(
            branches::list(&first).unwrap().upstream.as_deref(),
            Some("origin/main")
        );
        commit_file(&second, "a.txt", "two\n", "second");
        sync(&second, Operation::Push).unwrap();

        sync(&first, Operation::Fetch).unwrap();
        assert_eq!(
            branches::list(&first).unwrap().track.as_deref(),
            Some("behind 1")
        );
        assert_eq!(fs::read_to_string(first.join("a.txt")).unwrap(), "one\n");
        sync(&first, Operation::Pull).unwrap();
        assert_eq!(fs::read_to_string(first.join("a.txt")).unwrap(), "two\n");

        // 両側に別のコミットがある場合、push は拒否され、pull は何も変えない
        commit_file(&second, "a.txt", "three\n", "third");
        sync(&second, Operation::Push).unwrap();
        commit_file(&first, "b.txt", "mine\n", "mine");
        stdout(git(&first, ["config", "pull.rebase", "true"]).unwrap()).unwrap();
        stdout(
            git(
                &first,
                ["config", "remote.origin.push", "+refs/heads/*:refs/heads/*"],
            )
            .unwrap(),
        )
        .unwrap();
        let before = branches::short_head(&first);
        assert!(sync(&first, Operation::Push).is_err());
        assert!(sync(&first, Operation::Pull).is_err());
        assert_eq!(branches::short_head(&first), before);
        assert_eq!(fs::read_to_string(first.join("a.txt")).unwrap(), "two\n");
        assert!(super::super::status(&first).unwrap().files.is_empty());
    }

    #[test]
    fn pushing_needs_a_branch_and_an_upstream_of_the_same_name() {
        let (_directory, first, _second) = shared();
        stdout(git(&first, ["switch", "-qc", "topic", "--track", "origin/main"]).unwrap()).unwrap();
        assert!(plan_push(&first).unwrap_err().contains("main"));
        stdout(git(&first, ["switch", "-q", "--detach"]).unwrap()).unwrap();
        assert!(plan_push(&first).is_err());
        let (_other, alone) = repository();
        assert!(plan_push(&alone).is_err());
        commit_file(&alone, "a.txt", "x\n", "x");
        assert!(plan_push(&alone).unwrap_err().contains("remote"));
    }

    #[test]
    fn a_tag_with_the_name_of_the_branch_does_not_stop_a_push() {
        let (_directory, first, _second) = shared();
        stdout(git(&first, ["switch", "-qc", "v1"]).unwrap()).unwrap();
        stdout(git(&first, ["tag", "v1"]).unwrap()).unwrap();
        assert_eq!(
            branches::list(&first).unwrap().current.as_deref(),
            Some("v1")
        );
        assert_eq!(
            plan_push(&first).unwrap(),
            Push {
                remote: "origin".into(),
                branch: "v1".into(),
                set_upstream: true
            }
        );
        sync(&first, Operation::Push).unwrap();
        branches::switch(&first, "main").unwrap();
        branches::switch(&first, "v1").unwrap();
    }

    #[test]
    fn publishing_a_branch_that_follows_a_local_branch_is_confirmed() {
        let (_directory, first, _second) = shared();
        stdout(git(&first, ["switch", "-qc", "topic", "--track", "main"]).unwrap()).unwrap();
        assert!(plan_push(&first).unwrap().set_upstream);
        sync(&first, Operation::Push).unwrap();
        assert_eq!(
            branches::list(&first).unwrap().upstream.as_deref(),
            Some("origin/topic")
        );
        assert!(!plan_push(&first).unwrap().set_upstream);
    }

    #[test]
    fn an_abandoned_operation_does_not_block_or_clear_the_next_one() {
        let running = Running::default();
        let first = running.start().unwrap();
        assert!(running.start().is_err());
        running.cancel();
        assert!(first.load(Ordering::Relaxed));
        // 中止しただけでは、終わるまで次を始めない
        assert!(running.start().is_err());
        running.abandon();
        let second = running.start().unwrap();
        running.finish(&first);
        assert!(running.start().is_err());
        assert!(!second.load(Ordering::Relaxed));
        running.finish(&second);
        assert!(running.start().is_ok());
    }

    #[test]
    fn a_stuck_connection_can_be_cancelled() {
        // 応答しないサーバー
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let (_directory, root) = repository();
        let url = format!("http://user:secret@127.0.0.1:{port}/x.git");
        stdout(git(&root, ["remote", "add", "origin", &url]).unwrap()).unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let other = cancel.clone();
        let started = Instant::now();
        let thread = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            other.store(true, Ordering::Relaxed);
        });
        let error = execute(&root, Operation::Fetch, None, &cancel).unwrap_err();
        thread.join().unwrap();
        assert_eq!(error, "Cancelled.");
        assert!(started.elapsed() < Duration::from_secs(20));
    }

    #[test]
    fn credentials_in_addresses_are_hidden() {
        assert_eq!(
            mask_credentials(
                "fatal: 'https://me:p@ss@example.com/a.git/' https://x.test/a@b ssh://git@h/x"
            ),
            "fatal: 'https://***@example.com/a.git/' https://x.test/a@b ssh://***@h/x"
        );
        assert_eq!(mask_credentials("git@github.com:a/b"), "git@github.com:a/b");
    }
}
