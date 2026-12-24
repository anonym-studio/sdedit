use super::*;
use std::{fs, time::Instant};

/// 模擬のサーバーを `rust-analyzer` として置いたフォルダー
struct Fixture {
    base: tempfile::TempDir,
    root: PathBuf,
    program: PathBuf,
    events: Arc<Mutex<Vec<String>>>,
    servers: Arc<LanguageServers>,
}

const WAIT: Duration = Duration::from_secs(10);

fn wait_until(what: &str, condition: impl Fn() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !condition() {
        assert!(Instant::now() < deadline, "timed out: {what}");
        thread::sleep(Duration::from_millis(5));
    }
}

impl Fixture {
    fn new(idle: Duration) -> Self {
        let base = tempfile::tempdir().unwrap();
        let top = crate::core::paths::canonicalize(base.path()).unwrap();
        let root = top.join("作業 1");
        fs::create_dir(&root).unwrap();
        let program = Self::program(&top, "");
        let fixture = Self {
            base,
            root,
            program,
            events: Arc::default(),
            servers: LanguageServers::with_delays(idle, Duration::from_millis(50)),
        };
        fixture.open_folder();
        fixture.use_program(&fixture.program);
        fixture
    }

    /// `variables` は、模擬のサーバーの動作を変える環境変数
    fn program(top: &Path, variables: &str) -> PathBuf {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/mock_language_server.mjs");
        let log = top.join("log");
        let name = format!("server{}", variables.replace('=', "-"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let path = top.join(name);
            let body = format!(
                "#!/bin/sh\nMOCK_LOG='{}' {variables} exec node '{}'\n",
                log.display(),
                script.display()
            );
            fs::write(&path, body).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
            path
        }
        #[cfg(windows)]
        {
            let path = top.join(format!("{name}.cmd"));
            let set = if variables.is_empty() {
                String::new()
            } else {
                format!("set {variables}\r\n")
            };
            let body = format!(
                "@echo off\r\nset MOCK_LOG={}\r\n{set}node \"{}\"\r\n",
                log.display(),
                script.display()
            );
            fs::write(&path, body).unwrap();
            path
        }
    }

    fn config_dir(&self) -> PathBuf {
        self.base.path().join("config")
    }

    fn open_folder(&self) {
        self.open_folder_with(|| std::env::var_os("PATH"));
    }

    fn open_folder_with(&self, search_path: fn() -> Option<OsString>) {
        let events = self.events.clone();
        self.servers.open_folder(Folder {
            root: self.root.clone(),
            config_dir: Some(self.config_dir()),
            search_path,
            home: None,
            sink: Arc::new(move |event| {
                events.lock().unwrap().push(match event {
                    Event::Status(language, status) => format!("{language:?} {:?}", status.state),
                    Event::Diagnostics {
                        path, diagnostics, ..
                    } => format!(
                        "diagnostics {} {}",
                        path.file_name().unwrap().to_string_lossy(),
                        diagnostics
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|item| item["range"]["start"].to_string())
                            .collect::<String>()
                    ),
                    Event::Log(_, text) => format!("log {text}"),
                });
            }),
        });
    }

    fn use_program(&self, program: &Path) {
        self.servers.configure(HashMap::from([(
            Language::Rust,
            Setting {
                enabled: true,
                path: program.to_str().unwrap().into(),
            },
        )]));
    }

    fn trust(&self, program: &Path) {
        trust::add(
            &self.config_dir(),
            trust::Entry {
                path: self.root.clone(),
                language: Language::Rust,
                program: program.to_path_buf(),
            },
        )
        .unwrap();
    }

    fn state(&self) -> State {
        self.servers
            .statuses()
            .first()
            .map(|(_, status)| status.state)
            .unwrap_or_default()
    }

    fn wait_state(&self, state: State) {
        wait_until(&format!("{state:?}"), || self.state() == state);
    }

    /// 許可してファイルを開き、使えるようになるまで待つ
    fn ready(&self, content: &str) -> PathBuf {
        self.trust(&self.program);
        let file = self.root.join("a.rs");
        self.servers.open(file.clone(), content.into());
        self.wait_state(State::Ready);
        file
    }

    /// サーバーに届いたもののうち、`method` の内容
    fn received(&self, method: &str) -> Vec<Value> {
        fs::read_to_string(self.base.path().join("log"))
            .unwrap_or_default()
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .filter(|entry| entry["method"] == method)
            .collect()
    }

    fn wait_event(&self, event: &str) {
        wait_until(event, || {
            self.events.lock().unwrap().iter().any(|item| item == event)
        });
    }

    fn process(&self) -> u32 {
        self.servers.lock().slots[&Language::Rust]
            .client
            .as_ref()
            .unwrap()
            .process_id()
    }
}

#[cfg(unix)]
fn alive(pid: u32) -> bool {
    // SAFETY: 信号 0 は存在の確認だけを行う
    unsafe { libc::kill(pid as i32, 0) == 0 }
}

#[test]
fn ls2_does_not_start_without_permission_or_a_file() {
    let fixture = Fixture::new(IDLE_STOP);
    // Git の信頼は、言語サーバーの許可にならない
    crate::core::trusted_folders::add(&fixture.config_dir(), &fixture.root).unwrap();
    fixture.servers.open(fixture.root.join("a.txt"), "x".into());
    assert!(fixture.servers.statuses().is_empty());

    fixture.servers.open(fixture.root.join("a.rs"), "x".into());
    fixture.wait_state(State::Untrusted);
    assert_eq!(
        fixture.servers.untrusted_program(Language::Rust),
        Some(fixture.program.clone())
    );
    assert!(fixture.received("initialize").is_empty());

    fixture.trust(&fixture.program);
    fixture.servers.restart(Language::Rust);
    fixture.wait_state(State::Ready);
    // 使っていない Python のサーバーは起動しない
    assert_eq!(fixture.servers.statuses().len(), 1);
    fixture.servers.shutdown();
}

#[test]
fn ls2_starts_and_answers_the_server() {
    let fixture = Fixture::new(IDLE_STOP);
    fixture.ready("x");
    let params = &fixture.received("initialize")[0]["params"];
    assert_eq!(
        params["rootUri"].as_str().and_then(uri::to_path),
        Some(fixture.root.clone())
    );
    wait_until("configuration", || {
        fixture
            .received("response")
            .iter()
            .any(|entry| entry["params"][0]["cargo"]["targetDir"] == true)
    });
    let status = fixture.servers.statuses()[0].1.clone();
    assert_eq!(
        status.features,
        ["hover", "completion", "definition", "rename"]
    );
    assert_eq!(status.triggers, ["."]);
    // 読み込みが終わったら、cargo の検査を始める
    wait_until("check", || {
        !fixture.received("rust-analyzer/runFlycheck").is_empty()
    });
    fixture.servers.shutdown();
}

#[test]
fn ls2_sends_unsaved_edits_and_reports_utf16_positions() {
    let fixture = Fixture::new(IDLE_STOP);
    let file = fixture.ready("ok");
    let text = "fn a() {}\nlet 日本 = \"😀\"; BAD";
    fixture.servers.change(&file, text.into());
    // 絵文字は2つと数える
    fixture.wait_event(r#"diagnostics a.rs {"character":15,"line":1}"#);
    assert!(!file.exists());

    let hover = fixture
        .servers
        .query(
            &file,
            Query::Hover,
            json!({"position": {"line": 1, "character": 15}}),
        )
        .unwrap();
    assert_eq!(hover["contents"], text);
    // 同じ内容は送り直さない
    let sent = fixture.received("textDocument/didChange").len();
    fixture.servers.change(&file, text.into());
    fixture.servers.change(&file, "ok".into());
    fixture.wait_event("diagnostics a.rs ");
    wait_until("change", || {
        fixture.received("textDocument/didChange").len() == sent + 1
    });
    fixture.servers.shutdown();
}

#[test]
fn ls2_converts_locations_and_edits() {
    let fixture = Fixture::new(IDLE_STOP);
    let file = fixture.ready("ok");
    let query = |query, params| fixture.servers.query(&file, query, params);
    let start = json!({"line": 0, "character": 1});
    assert_eq!(
        query(Query::Definition, json!({"position": start})).unwrap(),
        json!([{"path": file, "start": start}])
    );
    let edits = query(Query::Rename, json!({"position": start, "newName": "b"})).unwrap();
    assert_eq!(edits[0]["path"], json!(file));
    assert_eq!(edits[0]["edits"][0]["newText"], "b");
    // ファイルの名前の変更を含む場合と、サーバーが対応していない機能
    assert!(query(Query::Rename, json!({"position": start, "newName": "move"})).is_err());
    assert!(query(Query::References, json!({"position": start})).is_err());
    assert!(fixture
        .servers
        .query(&fixture.root.join("other.rs"), Query::Hover, json!({}))
        .is_err());
    fixture.servers.shutdown();
}

#[test]
fn ls2_gives_up_on_a_slow_answer() {
    let fixture = Fixture::new(IDLE_STOP);
    let file = fixture.ready("SLOW");
    let client = fixture.servers.lock().slots[&Language::Rust]
        .client
        .clone()
        .unwrap();
    let error = client
        .request(
            "textDocument/hover",
            json!({"textDocument": {"uri": uri::from_path(&file)}}),
            Duration::from_millis(100),
        )
        .unwrap_err();
    assert!(error.contains("in time"), "{error}");
    wait_until("cancel", || !fixture.received("$/cancelRequest").is_empty());
    drop(client);
    fixture.servers.shutdown();
}

#[test]
fn ls2_reports_a_crash_and_restarts_only_on_request() {
    let fixture = Fixture::new(IDLE_STOP);
    let file = fixture.ready("ok");
    fixture.servers.change(&file, "CRASH".into());
    fixture.wait_state(State::Failed);
    fixture.wait_event("log crashing");
    // 編集や、別のファイルを開いても、起動し直さない
    fixture.servers.change(&file, "ok".into());
    fixture.servers.open(fixture.root.join("b.rs"), "b".into());
    assert_eq!(fixture.state(), State::Failed);
    assert_eq!(fixture.received("initialize").len(), 1);

    fixture.servers.restart(Language::Rust);
    fixture.wait_state(State::Ready);
    // 開いているファイルを、今の内容で開き直す
    wait_until("reopened", || {
        fixture.received("textDocument/didOpen").len() == 3
    });
    assert_eq!(fixture.received("initialize").len(), 2);
    fixture.servers.shutdown();
}

#[test]
fn ls2_reports_a_server_that_cannot_start() {
    let fixture = Fixture::new(IDLE_STOP);
    let program = Fixture::program(fixture.program.parent().unwrap(), "MOCK_FAIL=1");
    fixture.use_program(&program);
    fixture.trust(&program);
    fixture.servers.open(fixture.root.join("a.rs"), "x".into());
    fixture.wait_state(State::Failed);
    fixture.wait_event("log cannot start");

    fixture.use_program(&fixture.base.path().join("missing"));
    fixture.wait_state(State::Unavailable);
    fixture.servers.shutdown();
}

#[test]
fn ls2_tells_the_server_about_files_changed_on_disk() {
    let fixture = Fixture::new(IDLE_STOP);
    fixture.ready("ok");
    wait_until("first check", || {
        fixture.received("rust-analyzer/runFlycheck").len() == 1
    });
    let other = fixture.root.join("other.rs");
    fs::write(&other, "x").unwrap();
    let gone = fixture.root.join("gone.rs");
    let ignored = fixture.root.join("notes.txt");
    fixture
        .servers
        .files_changed(&[other.clone(), gone, ignored.clone()], false, false);
    // 続けて変更された場合は、検査を1回にまとめる
    fixture
        .servers
        .files_changed(std::slice::from_ref(&other), false, false);
    fixture.servers.files_changed(&[ignored], false, false);
    wait_until("second check", || {
        fixture.received("rust-analyzer/runFlycheck").len() == 2
    });
    let changes = fixture.received("workspace/didChangeWatchedFiles");
    assert_eq!(changes.len(), 2);
    assert_eq!(changes[0]["params"]["changes"][0]["type"], 3);
    assert_eq!(changes[0]["params"]["changes"][1]["type"], 2);
    assert_eq!(changes[0]["params"]["changes"].as_array().unwrap().len(), 2);
    // 個別のパスが分からない場合は、変わったファイルを調べて伝える
    fs::write(fixture.root.join("late.rs"), "x").unwrap();
    fixture
        .servers
        .files_changed(std::slice::from_ref(&fixture.root), false, true);
    wait_until("rescan", || {
        fixture.received("workspace/didChangeWatchedFiles").len() == 3
    });
    fixture.servers.shutdown();
    assert_eq!(fixture.received("rust-analyzer/runFlycheck").len(), 2);
}

#[cfg(unix)]
#[test]
fn ls2_stops_after_the_last_file_is_closed() {
    let fixture = Fixture::new(Duration::from_millis(150));
    let file = fixture.ready("ok");
    let pid = fixture.process();
    fixture.servers.close(&file);
    // 時間内に開き直した場合は、そのまま使う
    fixture.servers.open(file.clone(), "ok".into());
    thread::sleep(Duration::from_millis(300));
    assert_eq!(fixture.process(), pid);

    fixture.servers.close(&file);
    fixture.wait_state(State::Stopped);
    wait_until("exit", || !alive(pid));
    fixture.servers.open(file, "ok".into());
    fixture.wait_state(State::Ready);
    assert_ne!(fixture.process(), pid);
    fixture.servers.shutdown();
}

#[cfg(unix)]
#[test]
fn ls2_ends_the_process_when_the_window_or_folder_closes() {
    let fixture = Fixture::new(IDLE_STOP);
    fixture.ready("ok");
    let first = fixture.process();
    fixture.open_folder();
    wait_until("folder", || !alive(first));

    // 終了の依頼に応じないサーバーも残さない
    let program = Fixture::program(fixture.program.parent().unwrap(), "MOCK_HANG=1");
    fixture.use_program(&program);
    fixture.trust(&program);
    fixture.servers.open(fixture.root.join("a.rs"), "x".into());
    fixture.wait_state(State::Ready);
    let second = fixture.process();
    fixture.servers.shutdown();
    assert!(!alive(second));
    // 閉じた後は起動しない
    fixture.servers.open(fixture.root.join("a.rs"), "x".into());
    assert!(fixture.servers.statuses().is_empty());
}

#[test]
fn ls2_stops_when_permission_is_revoked_or_disabled() {
    let fixture = Fixture::new(IDLE_STOP);
    fixture.ready("ok");
    trust::remove(&fixture.config_dir(), &fixture.root, Language::Rust).unwrap();
    fixture.servers.revoke(Path::new("/other"), Language::Rust);
    assert_eq!(fixture.state(), State::Ready);
    fixture.servers.revoke(&fixture.root, Language::Rust);
    fixture.wait_state(State::Untrusted);

    fixture.servers.configure(HashMap::from([(
        Language::Rust,
        Setting {
            enabled: false,
            path: String::new(),
        },
    )]));
    fixture.wait_state(State::Disabled);
    fixture.servers.shutdown();
}

#[test]
fn ls2_a_server_from_the_previous_folder_does_not_affect_the_next_one() {
    let fixture = Fixture::new(IDLE_STOP);
    let slow = Fixture::program(fixture.program.parent().unwrap(), "MOCK_WAIT=1");
    fixture.use_program(&slow);
    fixture.trust(&slow);
    fixture.servers.open(fixture.root.join("a.rs"), "x".into());
    wait_until("first server", || fixture.received("initialize").len() == 1);

    // 初期化の応答を待っている間に、フォルダーを切り替える
    fixture.open_folder();
    fixture.use_program(&fixture.program);
    fixture.ready("ok");
    wait_until("first server ends", || !fixture.received("exit").is_empty());
    thread::sleep(Duration::from_millis(300));
    assert_eq!(fixture.state(), State::Ready);
    assert!(!fixture
        .events
        .lock()
        .unwrap()
        .contains(&"Rust Failed".to_owned()));
    fixture.servers.shutdown();
}

#[test]
fn ls2_does_not_start_after_the_file_was_closed_during_detection() {
    let fixture = Fixture::new(IDLE_STOP);
    fixture.open_folder_with(|| {
        thread::sleep(Duration::from_millis(300));
        std::env::var_os("PATH")
    });
    fixture.trust(&fixture.program);
    let file = fixture.root.join("a.rs");
    fixture.servers.open(file.clone(), "x".into());
    fixture.servers.close(&file);
    assert_eq!(fixture.state(), State::Stopped);
    thread::sleep(Duration::from_millis(900));
    assert_eq!(fixture.state(), State::Stopped);
    assert!(fixture.received("initialize").is_empty());
    // 開き直した場合は起動する
    fixture.servers.open(file, "x".into());
    fixture.wait_state(State::Ready);
    fixture.servers.shutdown();
}

#[test]
fn ls2_reports_files_in_moved_folders_and_files_removed_before_a_rescan() {
    let fixture = Fixture::new(IDLE_STOP);
    let (net, http) = (fixture.root.join("src/net"), fixture.root.join("src/http"));
    fs::create_dir_all(&net).unwrap();
    fs::write(net.join("x.rs"), "x").unwrap();
    fs::write(net.join("notes.txt"), "x").unwrap();
    fs::write(fixture.root.join("old.rs"), "x").unwrap();
    fs::write(fixture.root.join(".gitignore"), "target/\n").unwrap();
    fs::create_dir_all(fixture.root.join("target/out")).unwrap();
    fs::write(fixture.root.join("target/out/gen.rs"), "x").unwrap();
    fixture.ready("ok");

    let changes = |count: usize| {
        wait_until("changes", || {
            fixture.received("workspace/didChangeWatchedFiles").len() == count
        });
        fixture.received("workspace/didChangeWatchedFiles")[count - 1]["params"]["changes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|change| {
                let path = uri::to_path(change["uri"].as_str().unwrap()).unwrap();
                (path, change["type"].as_u64().unwrap())
            })
            .collect::<Vec<_>>()
    };
    fs::rename(&net, &http).unwrap();
    // 監視は、移動したフォルダーだけを伝える。無視するフォルダーの中は数えない
    let target = fixture.root.join("target");
    fixture
        .servers
        .files_changed(&[net.clone(), http.clone(), target], false, false);
    let mut moved = changes(1);
    moved.sort();
    assert_eq!(moved, [(http.join("x.rs"), 1), (net.join("x.rs"), 3)]);

    fs::remove_file(fixture.root.join("old.rs")).unwrap();
    fs::write(http.join("x.rs"), "changed").unwrap();
    fixture
        .servers
        .files_changed(std::slice::from_ref(&fixture.root), false, true);
    let mut rescanned = changes(2);
    rescanned.sort();
    assert_eq!(
        rescanned,
        [(fixture.root.join("old.rs"), 3), (http.join("x.rs"), 2)]
    );
    fixture.servers.shutdown();
}

#[test]
fn ls2_build_output_does_not_start_another_check() {
    let fixture = Fixture::new(IDLE_STOP);
    // cargo の `target` には、`.gitignore` がなくても目印のファイルがある
    let (ignored, tagged) = (fixture.root.join("gen"), fixture.root.join("target/out"));
    fs::create_dir_all(&ignored).unwrap();
    fs::create_dir_all(&tagged).unwrap();
    fs::write(fixture.root.join(".gitignore"), "gen/\n").unwrap();
    fs::write(fixture.root.join("target/CACHEDIR.TAG"), "x").unwrap();
    fs::write(fixture.root.join("lib.rs"), "x").unwrap();
    fixture.ready("ok");
    let checks = || fixture.received("rust-analyzer/runFlycheck").len();
    wait_until("first check", || checks() == 1);
    let outputs = [ignored.join("a.rs"), tagged.join("b.rs")];
    for output in &outputs {
        fs::write(output, "x").unwrap();
    }
    fixture.servers.files_changed(&outputs, false, false);
    // 生成したコードを読み直せるように、変更は伝える
    wait_until("changes", || {
        fixture.received("workspace/didChangeWatchedFiles").len() == 1
    });
    // ビルドで多くのファイルが変わり、まとめて通知された場合
    fixture
        .servers
        .files_changed(std::slice::from_ref(&fixture.root), false, true);
    fs::remove_file(&outputs[1]).unwrap();
    fixture.servers.files_changed(&outputs[1..], false, false);
    thread::sleep(Duration::from_millis(400));
    assert_eq!(checks(), 1);

    fs::write(fixture.root.join("lib.rs"), "changed").unwrap();
    fixture
        .servers
        .files_changed(&[fixture.root.join("lib.rs")], false, false);
    wait_until("second check", || checks() == 2);
    fixture.servers.shutdown();
}

#[test]
fn ls2_keeps_a_ready_notice_that_arrives_while_files_are_listed() {
    let fixture = Fixture::new(IDLE_STOP);
    for index in 0..3_000 {
        fs::write(fixture.root.join(format!("f{index}.txt")), "").unwrap();
    }
    let program = Fixture::program(fixture.program.parent().unwrap(), "MOCK_QUICK=1");
    fixture.use_program(&program);
    fixture.trust(&program);
    fixture.servers.open(fixture.root.join("a.rs"), "ok".into());
    wait_until("check", || {
        !fixture.received("rust-analyzer/runFlycheck").is_empty()
    });
    thread::sleep(Duration::from_millis(200));
    assert_eq!(fixture.state(), State::Ready);
    assert!(!fixture.servers.statuses()[0].1.features.is_empty());
    assert_eq!(fixture.received("textDocument/didOpen").len(), 1);
    fixture.servers.shutdown();
}
