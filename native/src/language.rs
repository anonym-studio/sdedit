//! 言語サーバー（LG1、LG2）。`core` のクライアントを、エディタの部品の機能につなぐ。

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use anyhow::{anyhow, Result};
use async_channel::{Receiver, Sender};
use gpui::{App, Entity, SharedString, Task, Window};
use gpui_kit::component::{
    input::{
        CodeActionProvider, CompletionProvider, DefinitionProvider, EditorState, HoverProvider,
        RenameProvider, SignatureHelpProvider,
    },
    Rope, RopeExt as _,
};
use lsp_types::{
    CodeAction, CompletionContext, CompletionResponse, Hover, LocationLink, Position,
    SignatureHelp, SignatureHelpContext, TextEdit, Uri,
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

/// サーバーが返した診断。クイックフィックスの要求にも使う。
pub type Diagnostics = Rc<RefCell<BTreeMap<PathBuf, Vec<lsp_types::Diagnostic>>>>;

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
    pub diagnostics: Diagnostics,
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
            diagnostics: Default::default(),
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
                        .borrow_mut()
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
                let mut diagnostics = self.diagnostics.borrow_mut();
                if found.is_empty() {
                    diagnostics.remove(&path);
                } else {
                    diagnostics.insert(path, found);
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
/// ファイル内のシンボル。階層の形と、平らな形の両方を読む。名前は深さで字下げする。
pub fn symbols(found: &Value) -> Vec<(String, Position)> {
    fn walk(items: &[Value], depth: usize, out: &mut Vec<(String, Position)>) {
        for item in items {
            let range = item
                .get("selectionRange")
                .unwrap_or(&item["location"]["range"]);
            let start = serde_json::from_value(range["start"].clone());
            if let (Some(name), Ok(start)) = (item["name"].as_str(), start) {
                out.push((format!("{}{name}", "  ".repeat(depth)), start));
            }
            if let Some(children) = item["children"].as_array() {
                walk(children, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    if let Some(items) = found.as_array() {
        walk(items, 0, &mut out);
    }
    out
}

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
    pub diagnostics: Diagnostics,
}

/// 追加の編集を取り寄せる、自動 import の候補の上限。
const IMPORTS: usize = 20;

/// サーバーは候補を絞らずに返し、部品は届いた順に出す。打った文字で絞り、
/// 前方一致を先にして、サーバーの順序（`sortText`）に並べる。
fn narrow(typed: &str, found: &mut Value) {
    let items = match found {
        Value::Array(items) => items,
        found => match found["items"].as_array_mut() {
            Some(items) => items,
            None => return,
        },
    };
    let typed = typed.to_lowercase();
    let name = |item: &Value| {
        let name = item["filterText"].as_str().or(item["label"].as_str());
        name.unwrap_or_default().to_lowercase()
    };
    items.retain(|item| {
        let name = name(item);
        let mut rest = name.chars();
        typed.chars().all(|c| rest.any(|found| found == c))
    });
    items.sort_by_cached_key(|item| {
        let order = item["sortText"].as_str().or(item["label"].as_str());
        let prefix = name(item).starts_with(&typed);
        (!prefix, order.unwrap_or_default().to_owned())
    });
}

/// TypeScript の自動 import の候補は、追加する行を後から返す。
/// エディタの部品は後から取り寄せないため、打った文字で始まるものを先に取り寄せる。
fn resolve_imports(servers: &LanguageServers, path: &Path, typed: &str, found: &mut Value) {
    let items = match found {
        Value::Array(items) => items,
        found => match found["items"].as_array_mut() {
            Some(items) => items,
            None => return,
        },
    };
    let typed = typed.to_lowercase();
    let wanted = items.iter_mut().filter(|item| {
        let label = item["label"].as_str().unwrap_or_default().to_lowercase();
        !typed.is_empty() && item["data"]["autoImport"].is_object() && label.starts_with(&typed)
    });
    for item in wanted.take(IMPORTS) {
        if let Ok(resolved) = servers.query(path, Query::Resolve, item.clone()) {
            item["additionalTextEdits"] = resolved["additionalTextEdits"].clone();
        }
    }
}

/// 部品は打った文字をそのまま「トリガー文字」にする。サーバーが知らない文字を送ると、
/// TypeScript 7 は要求に失敗するため、区切りの文字だけをそのまま伝える。
fn completion_context(path: &Path, trigger: &CompletionContext) -> Value {
    let last = trigger
        .trigger_character
        .as_deref()
        .and_then(|text| text.chars().last());
    match last {
        Some('.') => json!({"triggerKind": 2, "triggerCharacter": "."}),
        Some(':') if Language::of(path) == Some(Language::Rust) => {
            json!({"triggerKind": 2, "triggerCharacter": ":"})
        }
        _ => json!({"triggerKind": 1}),
    }
}

/// サーバーの編集を、ファイルごとにする。
fn workspace_edits(edit: &lsp_types::WorkspaceEdit) -> Vec<(PathBuf, Vec<TextEdit>)> {
    let mut files: BTreeMap<PathBuf, Vec<TextEdit>> = BTreeMap::new();
    for (uri, edits) in edit.changes.iter().flatten() {
        if let Some(path) = uri_path(uri) {
            files.entry(path).or_default().extend(edits.clone());
        }
    }
    if let Some(lsp_types::DocumentChanges::Edits(documents)) = &edit.document_changes {
        for document in documents {
            if let Some(path) = uri_path(&document.text_document.uri) {
                let edits = document.edits.iter().map(|edit| match edit {
                    lsp_types::OneOf::Left(edit) => edit.clone(),
                    lsp_types::OneOf::Right(annotated) => annotated.text_edit.clone(),
                });
                files.entry(path).or_default().extend(edits);
            }
        }
    }
    files.into_iter().collect()
}

impl CodeActionProvider for Provider {
    fn id(&self) -> SharedString {
        "language-server".into()
    }

    /// 編集を含む操作だけを出す。
    fn code_actions(
        &self,
        state: Entity<EditorState>,
        range: std::ops::Range<usize>,
        _: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Vec<CodeAction>>> {
        let text = state.read(cx).text().clone();
        let range = lsp_types::Range::new(
            text.offset_to_position(range.start),
            text.offset_to_position(range.end),
        );
        let near: Vec<_> = self
            .diagnostics
            .borrow()
            .get(&self.path)
            .into_iter()
            .flatten()
            .filter(|found| {
                found.range.start.line <= range.end.line && found.range.end.line >= range.start.line
            })
            .cloned()
            .collect();
        let found = self.ask(
            Query::CodeActions,
            json!({"range": range, "context": {"diagnostics": near}}),
            cx,
        );
        cx.background_executor().spawn(async move {
            Ok(found
                .await?
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|item| serde_json::from_value::<CodeAction>(item.clone()).ok())
                .filter(|action| action.edit.is_some())
                .collect())
        })
    }

    fn perform_code_action(
        &self,
        state: Entity<EditorState>,
        action: CodeAction,
        _: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Task<Result<()>> {
        let mut others = Vec::new();
        for (path, edits) in action.edit.iter().flat_map(workspace_edits) {
            if path == self.path {
                let edits = ordered(edits);
                state.update(cx, |state, cx| state.apply_lsp_edits(&edits, window, cx));
            } else {
                others.push((path, edits));
            }
        }
        if !others.is_empty() {
            let _ = self.sender.try_send(Message::Edit(others));
        }
        Task::ready(Ok(()))
    }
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
        params["context"] = completion_context(&self.path, &trigger);
        let found = self.ask(Query::Completion, params, cx);
        let typed: String = {
            let before = text.slice(0..offset).to_string();
            let word = |c: &char| c.is_alphanumeric() || *c == '_' || *c == '$';
            let mut typed: Vec<_> = before.chars().rev().take_while(word).collect();
            typed.reverse();
            typed.into_iter().collect()
        };
        let (servers, path) = (self.servers.clone(), self.path.clone());
        let words = Words.completions(text, offset, trigger, window, cx);
        cx.background_executor().spawn(async move {
            let found = found.await.ok().and_then(|mut found| {
                narrow(&typed, &mut found);
                resolve_imports(&servers, &path, &typed, &mut found);
                serde_json::from_value::<Option<CompletionResponse>>(found).ok()?
            });
            match found {
                Some(found) => Ok(found),
                None => words.await,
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
pub fn attach(state: &mut EditorState, provider: Provider) {
    let sender = provider.sender.clone();
    let provider = Rc::new(provider);
    let lsp = state.lsp_mut();
    lsp.completion_provider = Some(provider.clone());
    lsp.code_action_providers = vec![provider.clone()];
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
    fn reads_nested_and_flat_symbols() {
        let range = serde_json::json!({"start": {"line": 2, "character": 4}, "end": {"line": 2, "character": 5}});
        let nested = serde_json::json!([
            {"name": "A", "selectionRange": range, "children": [{"name": "b", "selectionRange": range}]}
        ]);
        let names: Vec<_> = symbols(&nested).into_iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["A", "  b"]);
        let flat =
            serde_json::json!([{"name": "c", "location": {"uri": "file:///a", "range": range}}]);
        assert_eq!(symbols(&flat), [("c".to_owned(), Position::new(2, 4))]);
        assert!(symbols(&serde_json::Value::Null).is_empty());
    }

    #[test]
    fn completions_are_narrowed_to_the_typed_word() {
        let mut found = json!({"items": [
            {"label": "globalThis", "sortText": "15"},
            {"label": "agree", "sortText": "01"},
            {"label": "greet", "sortText": "16"},
            {"label": "Array", "sortText": "15"},
        ]});
        narrow("gre", &mut found);
        let labels: Vec<_> = found["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["label"].as_str().unwrap())
            .collect();
        assert_eq!(labels, ["greet", "agree"]);
    }

    #[test]
    fn typed_words_are_not_sent_as_trigger_characters() {
        let typed = |text: &str| CompletionContext {
            trigger_kind: lsp_types::CompletionTriggerKind::TRIGGER_CHARACTER,
            trigger_character: Some(text.into()),
        };
        let ts = Path::new("a.ts");
        assert_eq!(
            completion_context(ts, &typed("e")),
            json!({"triggerKind": 1})
        );
        assert_eq!(
            completion_context(ts, &typed(":")),
            json!({"triggerKind": 1})
        );
        assert_eq!(completion_context(ts, &typed("."))["triggerCharacter"], ".");
        let rust = completion_context(Path::new("a.rs"), &typed("::"));
        assert_eq!(rust["triggerCharacter"], ":");
    }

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
