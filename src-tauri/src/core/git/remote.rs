//! GS1: fetch、pull（fast-forward のみ）、push。強制 push は行わない

use super::{branch, branches::SWITCH_TIMEOUT, command_with_programs, git, run, stdout};
use serde::Deserialize;
use std::{
    path::Path,
    process::Output,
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
pub(crate) struct Running(Mutex<Option<Active>>);

struct Active {
    cancel: Arc<AtomicBool>,
    /// 途中で止めても、作業フォルダーのファイルが変わらない
    harmless: bool,
}

impl Running {
    fn lock(&self) -> MutexGuard<'_, Option<Active>> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// fetch、pull、push
    pub(crate) fn start(&self) -> Result<Arc<AtomicBool>, String> {
        self.begin(true)
    }

    /// ブランチの切り替え。途中で止めると、一部のファイルだけが変わることがある
    pub(crate) fn start_switch(&self) -> Result<Arc<AtomicBool>, String> {
        self.begin(false)
    }

    fn begin(&self, harmless: bool) -> Result<Arc<AtomicBool>, String> {
        let mut current = self.lock();
        if current.is_some() {
            return Err("Another Git operation is running.".into());
        }
        let cancel = Arc::<AtomicBool>::default();
        *current = Some(Active {
            cancel: cancel.clone(),
            harmless,
        });
        Ok(cancel)
    }

    /// 利用者が中止を選んだ場合
    pub(crate) fn cancel(&self) {
        if let Some(active) = self.lock().as_ref() {
            active.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// フォルダーの切り替えと、ウィンドウを閉じる場合。終わるのを待たずに次の操作を受け付ける。
    /// ブランチの切り替えは、ファイルが中途半端に変わらないように、そのまま続ける
    pub(crate) fn abandon(&self) {
        if let Some(active) = self.lock().take() {
            if active.harmless {
                active.cancel.store(true, Ordering::Relaxed);
            }
        }
    }

    /// 切り替えの後に始まった、別の操作の記録は消さない
    pub(crate) fn finish(&self, operation: &Arc<AtomicBool>) {
        let mut current = self.lock();
        if current
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(&current.cancel, operation))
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
    let value = |key: &str| {
        let bytes = stdout(git(root, ["config", "--get", key]).ok()?).ok()?;
        let value = String::from_utf8_lossy(&bytes).trim().to_owned();
        (!value.is_empty() && value != ".").then_some(value)
    };
    let tracked = value(&format!("branch.{branch}.remote"));
    let configured = value(&format!("branch.{branch}.pushRemote"))
        .or_else(|| value("remote.pushDefault"))
        .or_else(|| tracked.clone());
    // 送り先を URL などで指定している。`origin` などの別のリモートへは送らない
    if let Some(address) = configured.filter(|name| !remotes.contains(&name.as_str())) {
        if tracked.as_ref() == Some(&address) {
            if let Some(merge) = value(&format!("branch.{branch}.merge")) {
                same_name(&merge, &reference)?;
            }
        }
        return Ok(Push {
            remote: address,
            branch,
            set_upstream: false,
        });
    }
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
    if remote == upstream {
        same_name(&upstream_ref, &reference)?;
    }
    Ok(Push {
        remote,
        branch,
        set_upstream: upstream.is_empty(),
    })
}

fn same_name(upstream: &str, reference: &str) -> Result<(), String> {
    if upstream == reference {
        return Ok(());
    }
    Err(format!(
        "The upstream branch has a different name ({}). Push from a terminal.",
        upstream.trim_start_matches("refs/heads/")
    ))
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
            let merge = branch(root).map(|branch| format!("branch.{branch}.merge"));
            if !merge.is_some_and(|key| {
                git(root, ["config", "--get", &key]).is_ok_and(|output| output.status.success())
            }) {
                return Err("There is no upstream branch to pull from.".into());
            }
            command.arg("fetch");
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
    let fetched = report(run(command, NETWORK_TIMEOUT, Some(cancel))?)?;
    if operation != Operation::Pull {
        return Ok(fetched);
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("Cancelled.".into());
    }
    // ファイルの書き換えは途中で止めない。一部だけが新しくなり、次の pull もできなくなる
    let mut command = command_with_programs(root);
    command.args(["merge", "--ff-only", "FETCH_HEAD"]);
    let merged = report(run(command, SWITCH_TIMEOUT, Some(&AtomicBool::new(false)))?)?;
    Ok([fetched, merged]
        .into_iter()
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n"))
}

fn report(output: Output) -> Result<String, String> {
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
        branches::switch(&first, "main", &AtomicBool::new(false)).unwrap();
        branches::switch(&first, "v1", &AtomicBool::new(false)).unwrap();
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

    #[cfg(unix)]
    #[test]
    fn cancelling_a_pull_never_leaves_files_half_updated() {
        let (_directory, first, second) = shared();
        fs::write(second.join(".gitattributes"), "*.big filter=slow\n").unwrap();
        fs::write(second.join("z.big"), "large\n").unwrap();
        fs::write(second.join("a.txt"), "two\n").unwrap();
        stdout(git(&second, ["add", "."]).unwrap()).unwrap();
        stdout(git(&second, ["commit", "-qm", "second"]).unwrap()).unwrap();
        sync(&second, Operation::Push).unwrap();
        stdout(git(&first, ["config", "filter.slow.smudge", "sleep 2; cat"]).unwrap()).unwrap();

        // 取得が終わり、ファイルを書き換えている間に中止する
        let cancel = Arc::new(AtomicBool::new(false));
        let other = cancel.clone();
        let thread = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1_200));
            other.store(true, Ordering::Relaxed);
        });
        execute(&first, Operation::Pull, None, &cancel).unwrap();
        thread.join().unwrap();
        assert!(super::super::status(&first).unwrap().files.is_empty());
        assert_eq!(fs::read_to_string(first.join("z.big")).unwrap(), "large\n");

        // 取得の前に中止した場合は、何も変えない
        commit_file(&second, "a.txt", "three\n", "third");
        sync(&second, Operation::Push).unwrap();
        assert!(execute(&first, Operation::Pull, None, &cancel).is_err());
        assert_eq!(fs::read_to_string(first.join("a.txt")).unwrap(), "two\n");
    }

    #[test]
    fn a_pull_needs_an_upstream() {
        let (_directory, first, _second) = shared();
        stdout(git(&first, ["switch", "-qc", "topic"]).unwrap()).unwrap();
        let error = sync(&first, Operation::Pull).unwrap_err();
        assert!(error.contains("upstream"), "{error}");
        stdout(git(&first, ["switch", "-q", "--detach"]).unwrap()).unwrap();
        assert!(sync(&first, Operation::Pull).is_err());
    }

    #[test]
    fn a_push_goes_to_the_configured_address_and_nowhere_else() {
        let (_directory, first, _second) = shared();
        let fork = first.with_file_name("fork.git");
        let address = fork.to_str().unwrap();
        stdout(git(&first, ["init", "-q", "--bare", address]).unwrap()).unwrap();
        stdout(git(&first, ["switch", "-qc", "feature"]).unwrap()).unwrap();
        sync(&first, Operation::Push).unwrap();
        commit_file(&first, "a.txt", "two\n", "second");
        let head = |root: &Path, name: &str| {
            stdout(git(root, ["rev-parse", "--verify", "--quiet", name]).unwrap()).ok()
        };
        let published = head(&first, "origin/feature");

        stdout(git(&first, ["config", "branch.feature.pushRemote", address]).unwrap()).unwrap();
        let push = plan_push(&first).unwrap();
        assert_eq!((push.remote.as_str(), push.set_upstream), (address, false));
        sync(&first, Operation::Push).unwrap();
        assert_eq!(head(&fork, "refs/heads/feature"), head(&first, "HEAD"));
        sync(&first, Operation::Fetch).unwrap();
        assert_eq!(head(&first, "origin/feature"), published);

        // 上流も URL で指定している場合。名前の違う上流へは送らない
        for (key, value) in [
            ("branch.feature.remote", address),
            ("branch.feature.merge", "refs/heads/other"),
        ] {
            stdout(git(&first, ["config", key, value]).unwrap()).unwrap();
        }
        stdout(git(&first, ["config", "--unset", "branch.feature.pushRemote"]).unwrap()).unwrap();
        assert!(plan_push(&first).unwrap_err().contains("other"));
        let merge = ["config", "branch.feature.merge", "refs/heads/feature"];
        stdout(git(&first, merge).unwrap()).unwrap();
        let push = plan_push(&first).unwrap();
        assert_eq!((push.remote.as_str(), push.set_upstream), (address, false));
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
        // ブランチの切り替えは、フォルダーを切り替えても続け、利用者が選んだ時だけ中止する
        let switching = running.start_switch().unwrap();
        assert!(running.start().is_err());
        running.abandon();
        assert!(!switching.load(Ordering::Relaxed));
        let switching = running.start_switch().unwrap();
        running.cancel();
        assert!(switching.load(Ordering::Relaxed));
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
