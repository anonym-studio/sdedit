//! 言語サーバー（LG1、LG2）。`core` のクライアントを、エディタの部品の機能につなぐ。

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use anyhow::{anyhow, Result};
use async_channel::{Receiver, Sender};
use gpui::{App, Task, Window};
use gpui_kit::component::{
    input::{
        CompletionProvider, DefinitionProvider, HoverProvider, RenameProvider,
        SignatureHelpProvider,
    },
    Rope, RopeExt as _,
};
use lsp_types::{
    CompletionContext, CompletionResponse, Hover, LocationLink, Position, SignatureHelp,
    SignatureHelpContext, TextEdit, Uri,
};
use sdedit_core::lsp::{Event, Folder, Language, LanguageServers, Query, Status};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};

use crate::words::Words;

/// `Output` に残す行数。
const LOG_LINES: usize = 500;

/// `.app` に同梱した TypeScript（`Contents/Resources/typescript/lib/tsc`）。
pub fn bundled_typescript() -> Option<PathBuf> {
    let program = std::env::current_exe()
        .ok()?
        .parent()?
        .parent()?
        .join("Resources/typescript/lib/tsc");
    program.is_file().then_some(program)
}

/// 画面に伝える内容。
pub enum Message {
    Server(Event),
    /// 定義の移動先を開く（行と列は0始まり）。
    Open(PathBuf, Position),
    /// 名前の変更が、ほかのファイルに及ぶ。
    Edit(Vec<(PathBuf, Vec<TextEdit>)>),
}

pub struct Languages {
    pub servers: Arc<LanguageServers>,
    pub sender: Sender<Message>,
    pub config_dir: Option<PathBuf>,
    pub statuses: BTreeMap<Language, Status>,
    pub diagnostics: BTreeMap<PathBuf, Vec<lsp_types::Diagnostic>>,
    pub log: VecDeque<String>,
}

impl Languages {
    pub fn new(root: &Path, config_dir: Option<PathBuf>) -> (Self, Receiver<Message>) {
        let (sender, received) = async_channel::unbounded();
        let servers = LanguageServers::new();
        let events = sender.clone();
        servers.open_folder(Folder {
            root: root.to_path_buf(),
            config_dir: config_dir.clone(),
            search_path: sdedit_core::pty_manager::program_search_path,
            home: std::env::var_os("HOME").map(PathBuf::from),
            sink: Arc::new(move |event| {
                let _ = events.send_blocking(Message::Server(event));
            }),
        });
        let languages = Self {
            servers,
            sender,
            config_dir,
            statuses: BTreeMap::new(),
            diagnostics: BTreeMap::new(),
            log: VecDeque::new(),
        };
        (languages, received)
    }

    pub fn configure(&self, settings: &HashMap<String, Value>) {
        let mut settings = settings.clone();
        // 指定がなければ、同梱の TypeScript を使う。
        if let Some(bundled) = bundled_typescript() {
            let typescript = settings
                .entry("typescript".into())
                .or_insert_with(|| json!({}));
            if typescript["path"].as_str().is_none_or(str::is_empty) {
                typescript["path"] = json!(bundled);
            }
        }
        match serde_json::from_value(json!(settings)) {
            Ok(settings) => self.servers.configure(settings),
            Err(error) => eprintln!("configure the language servers: {error}"),
        }
    }

    /// 通知を記録する。
    pub fn record(&mut self, event: Event) {
        match event {
            Event::Status(language, status) => {
                // 止まったサーバーの診断は、残さない。
                if status.features.is_empty() {
                    self.diagnostics
                        .retain(|path, _| Language::of(path) != Some(language));
                }
                self.statuses.insert(language, status);
            }
            Event::Diagnostics {
                path, diagnostics, ..
            } => {
                let found: Vec<lsp_types::Diagnostic> = diagnostics
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|item| serde_json::from_value(item.clone()).ok())
                    .collect();
                if found.is_empty() {
                    self.diagnostics.remove(&path);
                } else {
                    self.diagnostics.insert(path, found);
                }
            }
            Event::Log(language, text) => {
                for line in text.lines() {
                    self.log.push_back(format!("[{}] {line}", language.name()));
                }
                while self.log.len() > LOG_LINES {
                    self.log.pop_front();
                }
            }
        }
    }
}

pub fn file_uri(path: &Path) -> Option<Uri> {
    let mut uri = String::from("file://");
    for byte in path.to_string_lossy().bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            uri.push(byte as char);
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri.parse().ok()
}

fn uri_path(uri: &Uri) -> Option<PathBuf> {
    let text = uri.as_str().strip_prefix("file://")?;
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            decoded.push(u8::from_str_radix(text.get(at + 1..at + 3)?, 16).ok()?);
            at += 3;
        } else {
            decoded.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(decoded).ok().map(PathBuf::from)
}

/// 応答の位置の一覧（`{path, start}`）。
pub fn locations(found: &Value) -> Vec<(PathBuf, Position)> {
    found
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            Some((
                PathBuf::from(item["path"].as_str()?),
                serde_json::from_value(item["start"].clone()).ok()?,
            ))
        })
        .collect()
}

/// 1つのファイルの、言語サーバーへの要求。
#[derive(Clone)]
pub struct Provider {
    pub servers: Arc<LanguageServers>,
    pub sender: Sender<Message>,
    pub path: PathBuf,
}

impl Provider {
    /// 応答を待つため、画面のスレッドでは呼ばない。
    pub fn ask(&self, query: Query, params: Value, cx: &App) -> Task<Result<Value>> {
        let (servers, path) = (self.servers.clone(), self.path.clone());
        cx.background_executor().spawn(async move {
            servers
                .query(&path, query, params)
                .map_err(|error| anyhow!(error))
        })
    }

    fn typed<T: DeserializeOwned + Send + 'static>(
        &self,
        query: Query,
        params: Value,
        cx: &App,
    ) -> Task<Result<Option<T>>> {
        let found = self.ask(query, params, cx);
        cx.background_executor().spawn(async move {
            let found = found.await?;
            Ok(match found.is_null() {
                true => None,
                false => Some(serde_json::from_value(found)?),
            })
        })
    }

    fn at(text: &Rope, offset: usize) -> Value {
        json!({"position": text.offset_to_position(offset)})
    }
}

impl CompletionProvider for Provider {
    /// サーバーが使えない間は、ファイル内の単語を出す。
    fn completions(
        &self,
        text: &Rope,
        offset: usize,
        trigger: CompletionContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Task<Result<CompletionResponse>> {
        let mut params = Self::at(text, offset);
        params["context"] = json!(trigger);
        let found = self.typed::<CompletionResponse>(Query::Completion, params, cx);
        let words = Words.completions(text, offset, trigger, window, cx);
        cx.background_executor().spawn(async move {
            match found.await {
                Ok(Some(found)) => Ok(found),
                _ => words.await,
            }
        })
    }

    fn is_completion_trigger(&self, offset: usize, new_text: &str, cx: &mut App) -> bool {
        new_text.ends_with('.')
            || new_text.ends_with("::")
            || Words.is_completion_trigger(offset, new_text, cx)
    }
}

impl HoverProvider for Provider {
    fn hover(
        &self,
        text: &Rope,
        offset: usize,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Option<Hover>>> {
        self.typed(Query::Hover, Self::at(text, offset), cx)
    }
}

impl SignatureHelpProvider for Provider {
    fn signature_help(
        &self,
        text: &Rope,
        offset: usize,
        _: SignatureHelpContext,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Option<SignatureHelp>>> {
        self.typed(Query::Signature, Self::at(text, offset), cx)
    }

    fn is_signature_help_trigger(&self, _: usize, new_text: &str, _: &mut App) -> bool {
        new_text.ends_with('(') || new_text.ends_with(',')
    }
}

impl DefinitionProvider for Provider {
    fn definitions(
        &self,
        text: &Rope,
        offset: usize,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Vec<LocationLink>>> {
        let found = self.ask(Query::Definition, Self::at(text, offset), cx);
        cx.background_executor().spawn(async move {
            Ok(locations(&found.await?)
                .into_iter()
                .filter_map(|(path, start)| {
                    let range = lsp_types::Range::new(start, start);
                    Some(LocationLink {
                        origin_selection_range: None,
                        target_uri: file_uri(&path)?,
                        target_range: range,
                        target_selection_range: range,
                    })
                })
                .collect())
        })
    }
}

impl RenameProvider for Provider {
    fn rename(
        &self,
        text: &Rope,
        offset: usize,
        new_name: &str,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Vec<TextEdit>>> {
        let mut params = Self::at(text, offset);
        params["newName"] = json!(new_name);
        let found = self.ask(Query::Rename, params, cx);
        let (sender, current) = (self.sender.clone(), self.path.clone());
        cx.background_executor().spawn(async move {
            let found = found.await?;
            let mut here = Vec::new();
            let mut others = Vec::new();
            for file in found.as_array().into_iter().flatten() {
                let path = PathBuf::from(file["path"].as_str().unwrap_or_default());
                let edits: Vec<TextEdit> = serde_json::from_value(file["edits"].clone())?;
                if path == current {
                    here = edits;
                } else {
                    others.push((path, edits));
                }
            }
            if !others.is_empty() {
                sender.send(Message::Edit(others)).await?;
            }
            Ok(here)
        })
    }
}

/// エディタの部品に、言語サーバーの機能を登録する。
pub fn attach(state: &mut gpui_kit::component::input::EditorState, provider: Provider) {
    let sender = provider.sender.clone();
    let provider = Rc::new(provider);
    let lsp = state.lsp_mut();
    lsp.completion_provider = Some(provider.clone());
    lsp.hover_provider = Some(provider.clone());
    lsp.definition_provider = Some(provider.clone());
    lsp.signature_help_provider = Some(provider.clone());
    lsp.rename_provider = Some(provider);
    // ほかのファイルの定義は、タブで開く。
    lsp.show_document = Some(Rc::new(move |params, _, _| {
        let Some(path) = uri_path(&params.uri) else {
            return false;
        };
        let position = params
            .selection
            .map(|range| range.start)
            .unwrap_or_default();
        sender.try_send(Message::Open(path, position)).is_ok()
    }));
}

/// サーバーの編集（元の内容の位置）を、後ろから適用できる順にする。
pub fn ordered(mut edits: Vec<TextEdit>) -> Vec<TextEdit> {
    // 同じ位置への挿入は、逆順に入れると元の順になる。
    edits.reverse();
    edits.sort_by_key(|edit| std::cmp::Reverse(edit.range.start));
    edits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_paths_to_uris_and_back() {
        let path = Path::new("/tmp/日本 語/a#b.rs");
        assert_eq!(uri_path(&file_uri(path).unwrap()).unwrap(), path);
    }

    #[test]
    fn edits_are_ordered_from_the_end_of_the_file() {
        let edit = |line, text: &str| {
            let at = Position::new(line, 0);
            TextEdit::new(lsp_types::Range::new(at, at), text.into())
        };
        let ordered = ordered(vec![edit(0, "a"), edit(2, "b"), edit(2, "c")]);
        let texts: Vec<_> = ordered.iter().map(|edit| edit.new_text.as_str()).collect();
        assert_eq!(texts, ["c", "b", "a"]);
    }
}
