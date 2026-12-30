//! 言語サーバー（LS2）。ウィンドウごとに1つ持ち、言語ごとにサーバーを起動する。
//! サーバーは、その言語のファイルを開いた時に、許可がある場合だけ起動する

mod client;
mod rpc;
pub mod servers;
pub mod trust;
mod uri;

pub use servers::{detect, Language, Missing};

use client::{Client, Incoming};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap},
    ffi::OsString,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex, MutexGuard, Weak},
    thread,
    time::{Duration, SystemTime},
};

const START_TIMEOUT: Duration = Duration::from_secs(60);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// ワークスペース全体を調べる要求（参照、名前の変更）
const SEARCH_TIMEOUT: Duration = Duration::from_secs(60);
/// その言語のタブがすべて閉じてから、サーバーを終了するまでの時間
const IDLE_STOP: Duration = Duration::from_secs(5 * 60);
/// 最後の変更から、cargo の検査を始めるまでの時間
const CHECK_DELAY: Duration = Duration::from_millis(800);
/// 変更が多い場合に、サーバーへ伝えるファイルの上限
const FILE_LIMIT: usize = 5_000;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Setting {
    enabled: bool,
    path: String,
}

impl Default for Setting {
    fn default() -> Self {
        Self {
            enabled: true,
            path: String::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    /// まだ使っていない、または終了した
    #[default]
    Stopped,
    Disabled,
    /// 実行ファイルが見つからない、または実行できない
    Unavailable,
    /// 利用者の許可がない
    Untrusted,
    Starting,
    /// 起動し、プロジェクトを読み込んでいる
    Preparing,
    Ready,
    /// 起動に失敗した、または異常終了した。自動では再起動しない
    Failed,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub state: State,
    pub program: Option<PathBuf>,
    pub message: Option<String>,
    /// 使える機能（`hover`、`completion` など）
    pub features: Vec<&'static str>,
    pub triggers: Vec<String>,
}

pub enum Event {
    Status(Language, Status),
    Diagnostics {
        language: Language,
        path: PathBuf,
        diagnostics: Value,
    },
    Log(Language, String),
}

type Sink = Arc<dyn Fn(Event) + Send + Sync>;

/// 開いているフォルダーと、起動に必要なもの
#[derive(Clone)]
pub struct Folder {
    pub root: PathBuf,
    /// 許可を記録するディレクトリ。`None` の場合は起動しない
    pub config_dir: Option<PathBuf>,
    pub search_path: fn() -> Option<OsString>,
    pub home: Option<PathBuf>,
    pub sink: Sink,
}

struct Document {
    version: i64,
    content: String,
}

/// 変更を見分けるための、更新日時と大きさ
type Stamp = Option<(SystemTime, u64)>;

#[derive(Default)]
struct Slot {
    documents: BTreeMap<PathBuf, Document>,
    client: Option<Arc<Client>>,
    status: Status,
    /// 監視の通知では分からない削除を伝えるために覚えておく、ディスク上の対象のファイル
    files: BTreeMap<PathBuf, Stamp>,
    /// 起動のたびに変わる。前のサーバーからの通知を区別する
    epoch: u64,
    /// タブがすべて閉じてからの、終了の予約
    idle: u64,
    check: u64,
    /// 診断を通知せず、要求された時に返すサーバー（TypeScript 7）
    pulls: bool,
    pull: u64,
}

#[derive(Default)]
struct Inner {
    folder: Option<Folder>,
    settings: HashMap<Language, Setting>,
    slots: HashMap<Language, Slot>,
    /// `epoch` などの番号。フォルダーを切り替えても戻さず、前のフォルダーのものと重ならない
    last_ticket: u64,
    closed: bool,
}

pub struct LanguageServers {
    inner: Mutex<Inner>,
    this: Weak<Self>,
    idle_stop: Duration,
    check_delay: Duration,
}

/// 画面から呼べる要求。ここにないものは送らない
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Query {
    Hover,
    Completion,
    Resolve,
    Signature,
    Definition,
    References,
    Rename,
    Format,
    CodeActions,
    Symbols,
}

impl Query {
    const ALL: [Self; 9] = [
        Self::Hover,
        Self::Completion,
        Self::Signature,
        Self::Definition,
        Self::References,
        Self::Rename,
        Self::Format,
        Self::CodeActions,
        Self::Symbols,
    ];

    fn method(self) -> &'static str {
        match self {
            Self::Hover => "textDocument/hover",
            Self::Completion => "textDocument/completion",
            Self::Resolve => "completionItem/resolve",
            Self::Signature => "textDocument/signatureHelp",
            Self::Definition => "textDocument/definition",
            Self::References => "textDocument/references",
            Self::Rename => "textDocument/rename",
            Self::Format => "textDocument/formatting",
            Self::CodeActions => "textDocument/codeAction",
            Self::Symbols => "textDocument/documentSymbol",
        }
    }

    /// 画面での機能名と、サーバーの対応を示す項目
    fn feature(self) -> (&'static str, &'static str) {
        match self {
            Self::Hover => ("hover", "hoverProvider"),
            Self::Completion | Self::Resolve => ("completion", "completionProvider"),
            Self::Signature => ("signature", "signatureHelpProvider"),
            Self::Definition => ("definition", "definitionProvider"),
            Self::References => ("references", "referencesProvider"),
            Self::Rename => ("rename", "renameProvider"),
            Self::Format => ("format", "documentFormattingProvider"),
            Self::CodeActions => ("codeActions", "codeActionProvider"),
            Self::Symbols => ("symbols", "documentSymbolProvider"),
        }
    }
}

impl LanguageServers {
    pub fn new() -> Arc<Self> {
        Self::with_delays(IDLE_STOP, CHECK_DELAY)
    }

    fn with_delays(idle_stop: Duration, check_delay: Duration) -> Arc<Self> {
        Arc::new_cyclic(|this| Self {
            inner: Mutex::default(),
            this: this.clone(),
            idle_stop,
            check_delay,
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// フォルダーを切り替える。前のフォルダーのサーバーは終了する
    pub fn open_folder(&self, folder: Folder) {
        let previous = {
            let mut inner = self.lock();
            inner.folder = Some(folder);
            std::mem::take(&mut inner.slots)
        };
        stop_in_background(previous.into_values().filter_map(|slot| slot.client));
    }

    /// ウィンドウを閉じる時と、アプリの終了時。サーバーの終了を待つ
    pub fn shutdown(&self) {
        let slots = {
            let mut inner = self.lock();
            inner.closed = true;
            inner.folder = None;
            std::mem::take(&mut inner.slots)
        };
        thread::scope(|scope| {
            for client in slots.into_values().filter_map(|slot| slot.client) {
                scope.spawn(move || client.stop());
            }
        });
    }

    pub fn statuses(&self) -> Vec<(Language, Status)> {
        let inner = self.lock();
        Language::ALL
            .into_iter()
            .filter_map(|language| Some((language, inner.slots.get(&language)?.status.clone())))
            .collect()
    }

    pub fn configure(&self, settings: HashMap<Language, Setting>) {
        let changed: Vec<_> = {
            let mut inner = self.lock();
            let changed = Language::ALL
                .into_iter()
                .filter(|language| {
                    inner.settings.get(language).cloned().unwrap_or_default()
                        != settings.get(language).cloned().unwrap_or_default()
                })
                .collect();
            inner.settings = settings;
            changed
        };
        for language in changed {
            self.restart(language);
        }
    }

    pub fn open(&self, path: PathBuf, content: String) {
        let Some(language) = Language::of(&path) else {
            return;
        };
        let start = {
            let mut inner = self.lock();
            if inner.folder.is_none() {
                return;
            }
            let ticket = inner.ticket();
            let slot = inner.slots.entry(language).or_default();
            slot.idle = ticket;
            if slot.documents.contains_key(&path) {
                drop(inner);
                self.change(&path, content);
                return;
            }
            let document = Document {
                version: 1,
                content,
            };
            if let Some(client) = slot.running() {
                did_open(client, language, &path, &document);
            }
            slot.documents.insert(path, document);
            slot.status.state == State::Stopped
        };
        if start {
            self.start(language);
        } else {
            self.schedule_pull(language, self.check_delay);
        }
    }

    pub fn change(&self, path: &Path, content: String) {
        let Some(language) = Language::of(path) else {
            return;
        };
        let mut inner = self.lock();
        let Some(slot) = inner.slots.get_mut(&language) else {
            return;
        };
        let Some(document) = slot.documents.get_mut(path) else {
            return;
        };
        if document.content == content {
            return;
        }
        document.version += 1;
        document.content = content;
        let params = json!({
            "textDocument": {"uri": uri::from_path(path), "version": document.version},
            "contentChanges": [{"text": document.content}],
        });
        if let Some(client) = slot.running() {
            client.notify("textDocument/didChange", params);
        }
        drop(inner);
        self.schedule_pull(language, self.check_delay);
    }

    pub fn save(&self, path: &Path) {
        self.notify_document(path, "textDocument/didSave");
    }

    pub fn close(&self, path: &Path) {
        let Some(language) = Language::of(path) else {
            return;
        };
        self.notify_document(path, "textDocument/didClose");
        let mut inner = self.lock();
        let ticket = inner.ticket();
        let Some(slot) = inner.slots.get_mut(&language) else {
            return;
        };
        if slot.documents.remove(path).is_none() || !slot.documents.is_empty() {
            return;
        }
        slot.idle = ticket;
        let (idle, this, delay) = (ticket, self.this.clone(), self.idle_stop);
        if slot.client.is_none() {
            // 検出の途中であれば、起動を取りやめる。次に開いた時に、検出からやり直す
            slot.epoch = ticket;
            slot.status = Status::default();
            inner.emit_status(language);
            return;
        }
        drop(inner);
        thread::spawn(move || {
            thread::sleep(delay);
            if let Some(this) = this.upgrade() {
                this.stop_if(language, |slot| slot.idle == idle);
            }
        });
    }

    fn notify_document(&self, path: &Path, method: &str) {
        let Some(language) = Language::of(path) else {
            return;
        };
        let inner = self.lock();
        let Some(slot) = inner.slots.get(&language) else {
            return;
        };
        if let (true, Some(client)) = (slot.documents.contains_key(path), slot.running()) {
            client.notify(
                method,
                json!({"textDocument": {"uri": uri::from_path(path)}}),
            );
        }
    }

    fn stop_if(&self, language: Language, condition: impl Fn(&Slot) -> bool) {
        let mut inner = self.lock();
        let ticket = inner.ticket();
        let Some(slot) = inner
            .slots
            .get_mut(&language)
            .filter(|slot| condition(slot))
        else {
            return;
        };
        slot.epoch = ticket;
        slot.status = Status::default();
        let client = slot.client.take();
        inner.emit_status(language);
        drop(inner);
        stop_in_background(client);
    }

    /// 起動し直す。開いているファイルがない場合は、終了だけを行う
    pub fn restart(&self, language: Language) {
        self.stop_if(language, |_| true);
        let used = self
            .lock()
            .slots
            .get(&language)
            .is_some_and(|slot| !slot.documents.is_empty());
        if used {
            self.start(language);
        }
    }

    /// 許可を取り消した場合。許可の記録を消してから呼ぶ
    pub fn revoke(&self, root: &Path, language: Language) {
        let matches = self
            .lock()
            .folder
            .as_ref()
            .is_some_and(|folder| folder.root == root);
        if matches {
            self.restart(language);
        }
    }

    pub fn root(&self) -> Option<PathBuf> {
        Some(self.lock().folder.as_ref()?.root.clone())
    }

    /// 許可を求める対象の実行ファイル
    pub fn untrusted_program(&self, language: Language) -> Option<PathBuf> {
        let inner = self.lock();
        let status = &inner.slots.get(&language)?.status;
        (status.state == State::Untrusted).then(|| status.program.clone())?
    }

    fn start(&self, language: Language) {
        let (folder, setting, epoch) = {
            let mut inner = self.lock();
            let Some(folder) = inner.folder.clone() else {
                return;
            };
            let setting = inner.settings.get(&language).cloned().unwrap_or_default();
            let epoch = inner.ticket();
            let slot = inner.slots.entry(language).or_default();
            if slot.client.is_some() || slot.status.state == State::Starting {
                return;
            }
            slot.epoch = epoch;
            slot.status = Status {
                state: if setting.enabled {
                    State::Starting
                } else {
                    State::Disabled
                },
                ..Status::default()
            };
            inner.emit_status(language);
            (folder, setting, epoch)
        };
        if !setting.enabled {
            return;
        }
        let this = self.this.clone();
        thread::spawn(move || {
            let search_path = (folder.search_path)();
            let detected = detect(
                language,
                &setting.path,
                search_path.as_deref(),
                folder.home.as_deref(),
                &folder.root,
            );
            let Some(this) = this.upgrade() else { return };
            let program = match detected {
                Ok(program) => program,
                Err(missing) => {
                    let program = match missing {
                        Missing::NotFound => None,
                        Missing::NotRunnable(program) => Some(program),
                    };
                    this.set_status(
                        language,
                        epoch,
                        Status {
                            state: State::Unavailable,
                            program,
                            ..Status::default()
                        },
                    );
                    return;
                }
            };
            let trusted = folder.config_dir.as_ref().is_some_and(|dir| {
                trust::list(dir).contains(&trust::Entry {
                    path: folder.root.clone(),
                    language,
                    program: program.clone(),
                })
            });
            if !trusted {
                this.set_status(
                    language,
                    epoch,
                    Status {
                        state: State::Untrusted,
                        program: Some(program),
                        ..Status::default()
                    },
                );
                return;
            }
            let mut command = Command::new(&program);
            command.args(language.arguments()).current_dir(&folder.root);
            if let Some(path) = search_path {
                // サーバーが cargo や node を見つけられるようにする
                command.env("PATH", path);
            }
            if let Err(message) = this.launch(language, epoch, &folder.root, &program, command) {
                let failed = this.set_status(
                    language,
                    epoch,
                    Status {
                        state: State::Failed,
                        program: Some(program),
                        message: Some(message),
                        ..Status::default()
                    },
                );
                if failed {
                    let client = this.take_client(language, epoch);
                    stop_in_background(client);
                }
            }
        });
    }

    fn take_client(&self, language: Language, epoch: u64) -> Option<Arc<Client>> {
        let mut inner = self.lock();
        let slot = inner.slots.get_mut(&language)?;
        (slot.epoch == epoch).then(|| slot.client.take())?
    }

    /// 起動してから時間がたち、別のサーバーに替わっている場合は何もしない
    fn set_status(&self, language: Language, epoch: u64, status: Status) -> bool {
        let mut inner = self.lock();
        match inner.slots.get_mut(&language) {
            Some(slot) if slot.epoch == epoch => slot.status = status,
            _ => return false,
        }
        inner.emit_status(language);
        true
    }

    fn launch(
        &self,
        language: Language,
        epoch: u64,
        root: &Path,
        program: &Path,
        command: Command,
    ) -> Result<(), String> {
        let this = self.this.clone();
        let client = Client::spawn(
            command,
            move |section| language.configuration(section),
            move |incoming| {
                if let Some(this) = this.upgrade() {
                    this.receive(language, epoch, incoming);
                }
            },
        )?;
        {
            // 起動中に閉じられた場合も終了できるように、初期化の前に登録する
            let mut inner = self.lock();
            let closed = inner.closed;
            match inner.slots.get_mut(&language) {
                Some(slot) if slot.epoch == epoch && !closed => slot.client = Some(client.clone()),
                _ => {
                    drop(inner);
                    client.stop();
                    return Ok(());
                }
            }
        }
        let result = client.request("initialize", initialize(language, root), START_TIMEOUT)?;
        let capabilities = &result["capabilities"];
        let features = Query::ALL
            .into_iter()
            .map(Query::feature)
            .filter(|(_, provider)| {
                !matches!(&capabilities[provider], Value::Null | Value::Bool(false))
            })
            .map(|(feature, _)| feature)
            .collect();
        let triggers = capabilities["completionProvider"]["triggerCharacters"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|value| value.as_str().map(str::to_owned))
            .collect();
        let files = sources(root, |_| true)
            .into_iter()
            .filter(|(path, _)| language.watches(path))
            .collect();
        // 準備の完了がすぐに届いても、状態を整えてから受け取るように、ロックを持ったまま始める
        let mut inner = self.lock();
        if let Some(slot) = inner.slots.get_mut(&language) {
            if slot.epoch == epoch && slot.client.is_some() {
                client.notify("initialized", json!({}));
                client.notify(
                    "workspace/didChangeConfiguration",
                    json!({"settings": language.configuration("")}),
                );
                slot.files = files;
                slot.pulls = !capabilities["diagnosticProvider"].is_null()
                    && language == Language::TypeScript;
                slot.status = Status {
                    state: if language == Language::Rust {
                        State::Preparing
                    } else {
                        State::Ready
                    },
                    program: Some(program.to_path_buf()),
                    message: None,
                    features,
                    triggers,
                };
                for (path, document) in &slot.documents {
                    did_open(&client, language, path, document);
                }
                inner.emit_status(language);
            }
        }
        drop(inner);
        self.schedule_pull(language, Duration::ZERO);
        Ok(())
    }

    /// 変更が落ち着いてから、開いているすべての文書の診断を取り直す。ほかの文書の変更でも結果が変わる
    fn schedule_pull(&self, language: Language, delay: Duration) {
        let ticket = {
            let mut inner = self.lock();
            let ticket = inner.ticket();
            match inner.slots.get_mut(&language) {
                Some(slot) if slot.pulls => slot.pull = ticket,
                _ => return,
            }
            ticket
        };
        let this = self.this.clone();
        thread::spawn(move || {
            thread::sleep(delay);
            let Some(this) = this.upgrade() else { return };
            let (client, documents, sink) = {
                let inner = this.lock();
                let Some(slot) = inner
                    .slots
                    .get(&language)
                    .filter(|slot| slot.pull == ticket)
                else {
                    return;
                };
                let (Some(client), Some(folder)) = (slot.running(), &inner.folder) else {
                    return;
                };
                let documents: Vec<_> = slot.documents.keys().cloned().collect();
                (client.clone(), documents, folder.sink.clone())
            };
            for path in documents {
                let params = json!({"textDocument": {"uri": uri::from_path(&path)}});
                let Ok(report) = client.request("textDocument/diagnostic", params, REQUEST_TIMEOUT)
                else {
                    continue;
                };
                // 待つ間に変更された場合は、次の取得に任せる
                let current =
                    this.lock().slots.get(&language).is_some_and(|slot| {
                        slot.pull == ticket && slot.documents.contains_key(&path)
                    });
                if current && report["items"].is_array() {
                    sink(Event::Diagnostics {
                        language,
                        path,
                        diagnostics: report["items"].clone(),
                    });
                }
            }
        });
    }

    fn receive(&self, language: Language, epoch: u64, incoming: Incoming) {
        let mut inner = self.lock();
        let Some(folder) = inner.folder.clone() else {
            return;
        };
        let Some(slot) = inner.slots.get_mut(&language) else {
            return;
        };
        if slot.epoch != epoch {
            return;
        }
        match incoming {
            Incoming::Log(text) => {
                drop(inner);
                (folder.sink)(Event::Log(language, text));
            }
            Incoming::Exited(exit) => {
                slot.client = None;
                slot.status = Status {
                    state: State::Failed,
                    program: slot.status.program.clone(),
                    message: Some(exit.map_or_else(
                        || "The language server stopped.".to_owned(),
                        |exit| format!("The language server stopped ({exit})."),
                    )),
                    ..Status::default()
                };
                inner.emit_status(language);
            }
            Incoming::Notification(method, params) => match method.as_str() {
                "textDocument/publishDiagnostics" => {
                    drop(inner);
                    let path = params["uri"].as_str().and_then(uri::to_path);
                    if let Some(path) = path.filter(|path| path.starts_with(&folder.root)) {
                        (folder.sink)(Event::Diagnostics {
                            language,
                            path,
                            diagnostics: params["diagnostics"].clone(),
                        });
                    }
                }
                // rust-analyzer の拡張。プロジェクトの読み込みが終わったことを知らせる
                "experimental/serverStatus" => {
                    let ready = params["quiescent"].as_bool().unwrap_or(true);
                    let first = ready && slot.status.state == State::Preparing;
                    let message = params["message"].as_str().map(str::to_owned);
                    let status = Status {
                        state: if ready {
                            State::Ready
                        } else {
                            State::Preparing
                        },
                        message: message.clone(),
                        ..slot.status.clone()
                    };
                    let changed = status != slot.status;
                    let log = message.filter(|_| slot.status.message != status.message);
                    slot.status = status;
                    if changed {
                        inner.emit_status(language);
                    }
                    drop(inner);
                    if let Some(text) = log {
                        (folder.sink)(Event::Log(language, text));
                    }
                    if first {
                        self.schedule_check(Duration::ZERO);
                    }
                }
                "window/showMessage" => {
                    drop(inner);
                    if let Some(text) = params["message"].as_str() {
                        (folder.sink)(Event::Log(language, text.to_owned()));
                    }
                }
                _ => {}
            },
        }
    }

    /// 監視の通知を、起動しているサーバーに伝える。`rescan` は、個別のパスが分からない場合。
    /// フォルダーの移動では、中のファイルは個別に通知されないため、ここで調べる。
    /// ビルドの生成物の変更は伝えるが、検査は始めない（検査が生成物を書き、繰り返しになるため）
    pub fn files_changed(&self, paths: &[PathBuf], created: bool, rescan: bool) {
        let (root, running) = {
            let inner = self.lock();
            let Some(folder) = &inner.folder else { return };
            let running: Vec<_> = inner
                .slots
                .iter()
                .filter(|(_, slot)| slot.running().is_some())
                .map(|(language, slot)| (*language, slot.epoch))
                .collect();
            (folder.root.clone(), running)
        };
        if running.is_empty() {
            return;
        }
        // 変更されたもののうち、`.gitignore` の対象やビルドの生成物ではないファイル
        let found = if rescan {
            sources(&root, |_| true)
        } else {
            let targets: Vec<_> = paths
                .iter()
                .filter(|path| **path != root && path.exists())
                .cloned()
                .collect();
            if targets.is_empty() {
                BTreeMap::new()
            } else {
                sources(&root, move |path| {
                    targets
                        .iter()
                        .any(|target| target.starts_with(path) || path.starts_with(target))
                })
            }
        };
        for (language, epoch) in running {
            let mut inner = self.lock();
            let Some(slot) = inner
                .slots
                .get_mut(&language)
                .filter(|slot| slot.epoch == epoch)
            else {
                continue;
            };
            // パスと、作成（1）、変更（2）、削除（3）
            let mut changes = BTreeMap::new();
            if rescan {
                changes.extend(
                    slot.files
                        .keys()
                        .filter(|path| !path.exists())
                        .map(|path| (path.clone(), 3)),
                );
            } else {
                for path in paths {
                    let exists = path.exists();
                    if language.watches(path) {
                        let kind = match (exists, created) {
                            (false, _) => 3,
                            (true, true) => 1,
                            (true, false) => 2,
                        };
                        changes.insert(path.clone(), kind);
                    } else if !exists {
                        changes.extend(
                            slot.files
                                .keys()
                                .filter(|file| file.starts_with(path))
                                .map(|file| (file.clone(), 3)),
                        );
                    }
                }
            }
            for (path, stamp) in found.iter().filter(|(path, _)| language.watches(path)) {
                match slot.files.get(path) {
                    None => {
                        changes.entry(path.clone()).or_insert(1);
                    }
                    Some(known) if rescan && known != stamp => {
                        changes.entry(path.clone()).or_insert(2);
                    }
                    Some(_) => {}
                }
            }
            let mut check = false;
            for (path, kind) in &changes {
                if *kind == 3 {
                    check |= slot.files.remove(path).is_some();
                } else if let Some(stamp) = found.get(path) {
                    slot.files.insert(path.clone(), *stamp);
                    check = true;
                }
            }
            let (Some(client), false) = (slot.running(), changes.is_empty()) else {
                continue;
            };
            let changes: Vec<_> = changes
                .iter()
                .map(|(path, kind)| json!({"uri": uri::from_path(path), "type": kind}))
                .collect();
            client.notify(
                "workspace/didChangeWatchedFiles",
                json!({"changes": changes}),
            );
            drop(inner);
            self.schedule_pull(language, self.check_delay);
            if check && language == Language::Rust {
                self.schedule_check(self.check_delay);
            }
        }
    }

    /// Rust の型の検査は、cargo がディスクの内容で行う。続けて変更される間は待つ
    fn schedule_check(&self, delay: Duration) {
        let check = {
            let mut inner = self.lock();
            let ticket = inner.ticket();
            let Some(slot) = inner.slots.get_mut(&Language::Rust) else {
                return;
            };
            slot.check = ticket;
            ticket
        };
        let this = self.this.clone();
        thread::spawn(move || {
            thread::sleep(delay);
            let Some(this) = this.upgrade() else { return };
            let inner = this.lock();
            if let Some(slot) = inner
                .slots
                .get(&Language::Rust)
                .filter(|slot| slot.check == check)
            {
                if let Some(client) = slot.running() {
                    client.notify("rust-analyzer/runFlycheck", json!({"textDocument": null}));
                }
            }
        });
    }

    /// 要求を送り、応答を待つ。`params` の文書の指定は、開いているファイルに置き換える。
    /// 応答の URI は、パスに置き換える
    pub fn query(&self, path: &Path, query: Query, params: Value) -> Result<Value, String> {
        let language = Language::of(path).ok_or("This language is not supported.")?;
        let client = {
            let inner = self.lock();
            let slot = inner
                .slots
                .get(&language)
                .filter(|slot| slot.documents.contains_key(path))
                .ok_or("The file is not open.")?;
            if !slot.status.features.contains(&query.feature().0) {
                return Err("The language server does not support this action.".into());
            }
            slot.running()
                .ok_or("The language server is not ready.")?
                .clone()
        };
        let mut params = match params {
            Value::Object(params) => params,
            _ => serde_json::Map::new(),
        };
        if !matches!(query, Query::Resolve) {
            params.insert("textDocument".into(), json!({"uri": uri::from_path(path)}));
        }
        let timeout = match query {
            Query::References | Query::Rename => SEARCH_TIMEOUT,
            _ => REQUEST_TIMEOUT,
        };
        let result = client.request(query.method(), Value::Object(params), timeout)?;
        Ok(match query {
            Query::Definition | Query::References => locations(&result),
            Query::Rename => edited_files(&result)?,
            _ => result,
        })
    }
}

impl Slot {
    /// 初期化が終わったサーバー
    fn running(&self) -> Option<&Arc<Client>> {
        matches!(self.status.state, State::Preparing | State::Ready)
            .then_some(self.client.as_ref())
            .flatten()
    }
}

impl Inner {
    fn ticket(&mut self) -> u64 {
        self.last_ticket += 1;
        self.last_ticket
    }

    /// 順序を保つため、ロックを持ったまま送る。`sink` から戻って呼び出さない
    fn emit_status(&self, language: Language) {
        if let (Some(folder), Some(slot)) = (&self.folder, self.slots.get(&language)) {
            (folder.sink)(Event::Status(language, slot.status.clone()));
        }
    }
}

/// 言語サーバーが見るファイル。`.gitignore` の対象と、キャッシュの目印（cargo の `target` など）が
/// あるフォルダーは除く。`enter` が偽のものには入らない
fn sources(
    root: &Path,
    enter: impl Fn(&Path) -> bool + Send + Sync + 'static,
) -> BTreeMap<PathBuf, Stamp> {
    super::files::workspace_walk(root)
        .filter_entry(move |entry| {
            entry.file_name() != ".git"
                && enter(entry.path())
                && !(entry.file_type().is_some_and(|kind| kind.is_dir())
                    && entry.path().join("CACHEDIR.TAG").exists())
        })
        .build()
        .flatten()
        .filter(|entry| entry.file_type().is_some_and(|kind| !kind.is_dir()))
        .map(ignore::DirEntry::into_path)
        .filter(|path| Language::ALL.iter().any(|language| language.watches(path)))
        .take(FILE_LIMIT)
        .map(|path| {
            let stamp = path
                .metadata()
                .ok()
                .and_then(|data| Some((data.modified().ok()?, data.len())));
            (path, stamp)
        })
        .collect()
}

fn stop_in_background(clients: impl IntoIterator<Item = Arc<Client>>) {
    for client in clients {
        thread::spawn(move || client.stop());
    }
}

fn did_open(client: &Client, language: Language, path: &Path, document: &Document) {
    client.notify(
        "textDocument/didOpen",
        json!({"textDocument": {
            "uri": uri::from_path(path),
            "languageId": language.id(path),
            "version": document.version,
            "text": document.content,
        }}),
    );
}

fn initialize(language: Language, root: &Path) -> Value {
    let uri = uri::from_path(root);
    json!({
        "processId": std::process::id(),
        "clientInfo": {"name": "sdedit"},
        "rootUri": uri,
        "workspaceFolders": [{"uri": uri, "name": root.file_name().map(|name| name.to_string_lossy())}],
        "initializationOptions": language.configuration(""),
        "capabilities": {
            "general": {"positionEncodings": ["utf-16"]},
            "workspace": {
                "configuration": true,
                "workspaceFolders": true,
                "didChangeWatchedFiles": {"dynamicRegistration": true},
                "workspaceEdit": {"documentChanges": true},
            },
            "textDocument": {
                "synchronization": {"didSave": true},
                "publishDiagnostics": {"versionSupport": true},
                "hover": {"contentFormat": ["markdown", "plaintext"]},
                "completion": {
                    "contextSupport": true,
                    "completionItem": {
                        "snippetSupport": false,
                        "documentationFormat": ["plaintext"],
                        "labelDetailsSupport": true,
                        "resolveSupport": {"properties": ["additionalTextEdits"]},
                    },
                },
                "signatureHelp": {"signatureInformation": {
                    "documentationFormat": ["plaintext"],
                    "activeParameterSupport": true,
                    "parameterInformation": {"labelOffsetSupport": true},
                }},
                "definition": {"linkSupport": true},
                "references": {},
                "rename": {},
                "formatting": {},
                // 編集を含む形で受け取る。コマンドだけの操作は使わない
                "codeAction": {"codeActionLiteralSupport": {"codeActionKind": {"valueSet": ["quickfix"]}}},
            },
            "window": {"workDoneProgress": false},
            "experimental": {"serverStatusNotification": true},
        },
    })
}

/// `Location`、`Location[]`、`LocationLink[]` を、パスと開始位置（0始まり、UTF-16）にする
fn locations(result: &Value) -> Value {
    let one = std::slice::from_ref(result);
    result
        .as_array()
        .map_or(one, Vec::as_slice)
        .iter()
        .filter_map(|item| {
            let (uri, range) = if item["targetUri"].is_string() {
                (&item["targetUri"], &item["targetSelectionRange"])
            } else {
                (&item["uri"], &item["range"])
            };
            Some(json!({"path": uri::to_path(uri.as_str()?)?, "start": range["start"]}))
        })
        .collect()
}

fn edited_files(result: &Value) -> Result<Value, String> {
    let mut files: BTreeMap<PathBuf, Vec<Value>> = BTreeMap::new();
    let mut add = |uri: &str, edits: &Value| {
        let path = uri::to_path(uri).ok_or("The edit targets an unsupported location.")?;
        files
            .entry(path)
            .or_default()
            .extend(edits.as_array().into_iter().flatten().cloned());
        Ok::<_, String>(())
    };
    if let Some(changes) = result["documentChanges"].as_array() {
        for change in changes {
            // ファイルの作成、削除、名前の変更を含むものは適用しない
            let uri = change["textDocument"]["uri"]
                .as_str()
                .ok_or("The edit renames or creates files, which is not supported.")?;
            add(uri, &change["edits"])?;
        }
    } else if let Some(changes) = result["changes"].as_object() {
        for (uri, edits) in changes {
            add(uri, edits)?;
        }
    }
    Ok(files
        .into_iter()
        .map(|(path, edits)| json!({"path": path, "edits": edits}))
        .collect())
}

#[cfg(test)]
mod tests;
