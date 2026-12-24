//! 言語サーバー1つのプロセスと通信（LS2）

use super::rpc;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Read},
    process::{Child, Command, ExitStatus, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicI64, Ordering},
        mpsc::{self, RecvTimeoutError, Sender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

/// 終了の依頼から、強制終了までの時間
const STOP_WAIT: Duration = Duration::from_millis(1000);

/// サーバーから届いたもの
pub(super) enum Incoming {
    Notification(String, Value),
    Log(String),
    /// 接続が切れた。こちらが終了させた場合は送らない
    Exited(Option<ExitStatus>),
}

type Reply = Result<Value, String>;
type Pending = Arc<Mutex<HashMap<i64, Sender<Reply>>>>;

pub(super) struct Client {
    /// 書き込みは別スレッドで行い、サーバーが読まない場合も呼び出し元を止めない
    outgoing: Mutex<Option<Sender<Value>>>,
    pending: Pending,
    next: AtomicI64,
    child: Mutex<Child>,
    stopping: Arc<AtomicBool>,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Client {
    /// `configuration` は、サーバーが設定を求めた時に、項目名から値を返す
    pub(super) fn spawn(
        mut command: Command,
        configuration: impl Fn(&str) -> Value + Send + 'static,
        receive: impl Fn(Incoming) + Send + Sync + 'static,
    ) -> Result<Arc<Self>, String> {
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            // サーバーが起動した子プロセス（cargo など）も、まとめて終了できるようにする
            command.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| error.to_string())?;
        let mut stdin = child.stdin.take().ok_or("no stdin")?;
        let stdout = child.stdout.take().ok_or("no stdout")?;
        let stderr = child.stderr.take().ok_or("no stderr")?;
        let (outgoing, messages) = mpsc::channel::<Value>();
        let client = Arc::new(Self {
            outgoing: Mutex::new(Some(outgoing.clone())),
            pending: Pending::default(),
            next: AtomicI64::new(1),
            child: Mutex::new(child),
            stopping: Arc::default(),
        });
        let receive = Arc::new(receive);

        thread::spawn(move || {
            while let Ok(message) = messages.recv() {
                if rpc::write_message(&mut stdin, &message).is_err() {
                    break;
                }
            }
        });

        let log = receive.clone();
        thread::spawn(move || {
            // 改行のない大量の出力でも、1行の上限で区切る
            let mut reader = BufReader::new(stderr);
            let mut line = Vec::new();
            while let Ok(count) = reader.by_ref().take(4096).read_until(b'\n', &mut line) {
                if count == 0 {
                    break;
                }
                let text = String::from_utf8_lossy(&line).trim_end().to_owned();
                if !text.is_empty() {
                    log(Incoming::Log(text));
                }
                line.clear();
            }
        });

        let pending = client.pending.clone();
        let stopping = client.stopping.clone();
        let weak = Arc::downgrade(&client);
        thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let message = match rpc::read_message(&mut reader) {
                    Ok(Some(message)) => message,
                    Ok(None) => break,
                    Err(error) => {
                        receive(Incoming::Log(format!("invalid message: {error}")));
                        break;
                    }
                };
                let method = message.get("method").and_then(Value::as_str);
                let id = message.get("id").filter(|id| !id.is_null());
                match (method, id) {
                    (Some(method), Some(id)) => {
                        let reply = answer(method, &message["params"], &configuration);
                        let _ = outgoing.send(match reply {
                            Some(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
                            None => json!({"jsonrpc": "2.0", "id": id, "error": {
                                "code": -32601, "message": "Not supported."
                            }}),
                        });
                    }
                    (Some(method), None) => receive(Incoming::Notification(
                        method.to_owned(),
                        message.get("params").cloned().unwrap_or_default(),
                    )),
                    (None, Some(id)) => {
                        let sender = id.as_i64().and_then(|id| lock(&pending).remove(&id));
                        if let Some(sender) = sender {
                            let _ = sender.send(reply(&message));
                        }
                    }
                    (None, None) => {}
                }
            }
            // 待っている要求を、時間切れを待たずに終える
            lock(&pending).clear();
            if !stopping.load(Ordering::SeqCst) {
                let status = weak.upgrade().and_then(|client| client.finish());
                receive(Incoming::Exited(status));
            }
        });
        Ok(client)
    }

    fn send(&self, message: Value) -> bool {
        lock(&self.outgoing)
            .as_ref()
            .is_some_and(|outgoing| outgoing.send(message).is_ok())
    }

    pub(super) fn notify(&self, method: &str, params: Value) {
        self.send(json!({"jsonrpc": "2.0", "method": method, "params": params}));
    }

    /// 応答を待つ。呼び出し元のスレッドを止めるため、画面のスレッドから呼ばない
    pub(super) fn request(&self, method: &str, params: Value, timeout: Duration) -> Reply {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (sender, receiver) = mpsc::channel();
        lock(&self.pending).insert(id, sender);
        if !self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})) {
            lock(&self.pending).remove(&id);
            return Err("The language server is not running.".into());
        }
        match receiver.recv_timeout(timeout) {
            Ok(reply) => reply,
            Err(RecvTimeoutError::Timeout) => {
                lock(&self.pending).remove(&id);
                self.notify("$/cancelRequest", json!({"id": id}));
                Err("The language server did not respond in time.".into())
            }
            Err(RecvTimeoutError::Disconnected) => Err("The language server stopped.".into()),
        }
    }

    /// 出力が閉じたプロセスの終了を待ち、残っていれば終了させる
    fn finish(&self) -> Option<ExitStatus> {
        lock(&self.outgoing).take();
        let mut child = lock(&self.child);
        let deadline = Instant::now() + STOP_WAIT;
        while Instant::now() < deadline {
            match child.try_wait() {
                Ok(Some(status)) => return Some(status),
                Ok(None) => thread::sleep(Duration::from_millis(10)),
                Err(_) => break,
            }
        }
        kill_group(&mut child);
        child.wait().ok()
    }

    /// 終了を依頼し、応じない場合は強制終了する
    pub(super) fn stop(&self) {
        if self.stopping.swap(true, Ordering::SeqCst) {
            return;
        }
        if self.request("shutdown", Value::Null, STOP_WAIT).is_ok() {
            self.notify("exit", Value::Null);
        } else {
            kill_group(&mut lock(&self.child));
        }
        self.finish();
    }

    #[cfg(test)]
    pub(super) fn process_id(&self) -> u32 {
        lock(&self.child).id()
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let child = self
            .child
            .get_mut()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if matches!(child.try_wait(), Ok(None)) {
            kill_group(child);
            let _ = child.wait();
        }
    }
}

/// 終了していないことを確認してから呼ぶ（番号の再利用で、別のプロセスを終了しない）
fn kill_group(child: &mut Child) {
    if !matches!(child.try_wait(), Ok(None)) {
        return;
    }
    #[cfg(unix)]
    if let Ok(pid) = i32::try_from(child.id()) {
        // SAFETY: 起動時に作ったプロセスグループへ信号を送るだけで、メモリには触れない
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
    }
    let _ = child.kill();
}

fn reply(message: &Value) -> Reply {
    match message.get("error") {
        Some(error) => Err(error["message"]
            .as_str()
            .unwrap_or("The language server returned an error.")
            .to_owned()),
        None => Ok(message.get("result").cloned().unwrap_or_default()),
    }
}

/// サーバーからの要求への応答。`None` は対応していない要求
fn answer(method: &str, params: &Value, configuration: &impl Fn(&str) -> Value) -> Option<Value> {
    match method {
        "workspace/configuration" => Some(
            params["items"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|item| configuration(item["section"].as_str().unwrap_or_default()))
                .collect(),
        ),
        // 変更は、確認の画面を通したものだけを適用する
        "workspace/applyEdit" => Some(json!({"applied": false})),
        "client/registerCapability"
        | "client/unregisterCapability"
        | "window/workDoneProgress/create"
        | "window/showMessageRequest"
        | "workspace/diagnostic/refresh" => Some(Value::Null),
        _ => None,
    }
}
