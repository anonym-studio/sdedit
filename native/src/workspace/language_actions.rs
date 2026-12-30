//! エディタと言語サーバーの連携（LG1、LG2）。

use gpui_kit::component::input::RopeExt as _;
use lsp_types::{DiagnosticSeverity, Position, TextEdit};
use sdedit_core::lsp::{trust, Language, Query, State};
use serde_json::json;

use super::*;
use crate::language::{self, Languages, Message, Provider};
use crate::language_view::{LanguageEvent, LanguageView, Mode, Row, ServerAction, ServerRow};

impl Workspace {
    pub(super) fn start_languages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.folder.clone() else {
            return;
        };
        let config = self.store.as_ref().map(|store| store.dir().to_path_buf());
        let (languages, received) = Languages::new(&root, config);
        languages.configure(&crate::settings::get(cx).language_servers);
        self.languages = Some(languages);
        cx.spawn_in(window, async move |workspace, cx| {
            while let Ok(message) = received.recv().await {
                let applied = workspace.update_in(cx, |workspace, window, cx| {
                    workspace.language_message(message, window, cx)
                });
                if applied.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn language_message(&mut self, message: Message, window: &mut Window, cx: &mut Context<Self>) {
        match message {
            Message::Server(event) => {
                let Some(languages) = &mut self.languages else {
                    return;
                };
                languages.record(event);
                self.allow_bundled();
                for editor in self.editors.clone() {
                    self.show_diagnostics(&editor, cx);
                }
                self.refresh_problems(cx);
                cx.notify();
            }
            Message::Open(path, position) => self.open_position(&path, position, window, cx),
            Message::Edit(files) => {
                for (path, edits) in files {
                    self.edit_file(&path, edits, window, cx);
                }
            }
        }
    }

    /// 同梱の TypeScript はアプリの一部のため、許可を尋ねない。
    fn allow_bundled(&self) {
        let (Some(languages), Some(root)) = (&self.languages, &self.folder) else {
            return;
        };
        let Some(bundled) = language::bundled_typescript() else {
            return;
        };
        let servers = &languages.servers;
        if servers.untrusted_program(Language::TypeScript).as_ref() != Some(&bundled) {
            return;
        }
        let entry = trust::Entry {
            path: root.clone(),
            language: Language::TypeScript,
            program: bundled,
        };
        let allowed = languages
            .config_dir
            .as_ref()
            .map(|config| trust::add(config, entry));
        if let Some(Ok(())) = allowed {
            servers.restart(Language::TypeScript);
        }
    }

    pub(super) fn open_position(
        &mut self,
        path: &Path,
        position: Position,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_file(path, Some((position.line + 1, 1)), window, cx);
        if let Some(editor) = self.editor_for(path, cx) {
            editor.update(cx, |editor, cx| {
                editor.state.update(cx, |state, cx| {
                    state.set_cursor_position(position, window, cx)
                })
            });
        }
    }

    fn editor_for(&self, path: &Path, cx: &App) -> Option<Entity<EditorTab>> {
        self.editors
            .iter()
            .find(|tab| tab.read(cx).document.path == path)
            .cloned()
    }

    /// ファイルを開いて編集する。保存はしない。
    fn edit_file(
        &mut self,
        path: &Path,
        edits: Vec<TextEdit>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.editor_for(path, cx).is_none() {
            self.open_file(path, None, window, cx);
        }
        if let Some(editor) = self.editor_for(path, cx) {
            editor.update(cx, |editor, cx| editor.apply_edits(edits, window, cx));
        }
    }

    /// エディタを言語サーバーに結び付ける。開いた内容と、その後の変更を伝える。
    pub(super) fn connect_language(
        &mut self,
        tab: &Entity<EditorTab>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(languages) = &self.languages else {
            return;
        };
        let path = tab.read(cx).document.path.clone();
        if Language::of(&path).is_none() || tab.read(cx).document.untitled {
            return;
        }
        let provider = Provider {
            servers: languages.servers.clone(),
            sender: languages.sender.clone(),
            path: path.clone(),
            diagnostics: languages.diagnostics.clone(),
        };
        let servers = languages.servers.clone();
        let state = tab.read(cx).state.clone();
        state.update(cx, |state, _| language::attach(state, provider));
        servers.open(path.clone(), state.read(cx).value().to_string());
        self.show_diagnostics(tab, cx);
        let changed = servers.clone();
        let changed_path = path.clone();
        cx.observe_in(&state, window, move |_, state, _, cx| {
            changed.change(&changed_path, state.read(cx).value().to_string());
        })
        .detach();
        // 保存した内容になった時に伝える。
        let mut dirty = tab.read(cx).dirty;
        let saved = (servers.clone(), path.clone());
        cx.observe(tab, move |_, tab, cx| {
            let now = tab.read(cx).dirty;
            if dirty && !now {
                saved.0.save(&saved.1);
            }
            dirty = now;
        })
        .detach();
        cx.observe_release(tab, move |_, _, _| servers.close(&path))
            .detach();
    }

    fn show_diagnostics(&self, editor: &Entity<EditorTab>, cx: &mut Context<Self>) {
        let Some(languages) = &self.languages else {
            return;
        };
        let path = &editor.read(cx).document.path;
        if Language::of(path).is_none() {
            return;
        }
        let found = languages
            .diagnostics
            .borrow()
            .get(path)
            .cloned()
            .unwrap_or_default();
        let state = editor.read(cx).state.clone();
        state.update(cx, |state, cx| {
            let text = state.text().clone();
            if let Some(diagnostics) = state.diagnostics_mut() {
                diagnostics.reset(&text);
                diagnostics.extend(found);
                cx.notify();
            }
        });
    }

    /// ステータスバーに出す、言語サーバーの状態。使える時は出さない。
    pub(super) fn language_notice(&self, path: &Path) -> Option<String> {
        let language = Language::of(path)?;
        let state = self.languages.as_ref()?.statuses.get(&language)?.state;
        let text = match state {
            State::Untrusted => tr("needs permission", "許可が必要"),
            State::Unavailable => tr("not found", "未検出"),
            State::Starting | State::Preparing => tr("starting…", "準備中…"),
            State::Failed => tr("stopped", "停止"),
            _ => return None,
        };
        Some(format!("{}: {text}", language.name()))
    }

    fn language_view(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<LanguageView> {
        if let Some(view) = &self.language_view {
            return view.clone();
        }
        let view = cx.new(|cx| LanguageView::new(window, cx));
        cx.subscribe_in(
            &view,
            window,
            |workspace, _, event, window, cx| match event {
                LanguageEvent::Open(path, position) => {
                    workspace.open_position(path, *position, window, cx)
                }
                LanguageEvent::Server(language, action) => {
                    workspace.server_action(*language, *action, window, cx)
                }
                LanguageEvent::Show(mode) => workspace.show_language(*mode, window, cx),
            },
        )
        .detach();
        self.language_view = Some(view.clone());
        view
    }

    pub(super) fn relative(&self, path: &Path) -> String {
        self.folder
            .as_ref()
            .and_then(|root| path.strip_prefix(root).ok())
            .unwrap_or(path)
            .display()
            .to_string()
    }

    pub(super) fn problem_rows(&self) -> Vec<Row> {
        let Some(languages) = &self.languages else {
            return Vec::new();
        };
        let diagnostics = languages.diagnostics.borrow();
        diagnostics
            .iter()
            .flat_map(|(path, found)| {
                found.iter().map(move |diagnostic| {
                    let kind = match diagnostic.severity {
                        Some(DiagnosticSeverity::ERROR) => tr("error", "エラー"),
                        Some(DiagnosticSeverity::WARNING) => tr("warning", "警告"),
                        _ => tr("info", "情報"),
                    };
                    let start = diagnostic.range.start;
                    let message = diagnostic.message.lines().next().unwrap_or_default();
                    Row {
                        text: format!(
                            "{kind}  {}:{}  {message}",
                            self.relative(path),
                            start.line + 1
                        ),
                        target: Some((path.clone(), start)),
                    }
                })
            })
            .collect()
    }

    fn server_rows(&self) -> Vec<ServerRow> {
        let Some(languages) = &self.languages else {
            return Vec::new();
        };
        languages
            .statuses
            .iter()
            .map(|(language, status)| {
                let state = match status.state {
                    State::Stopped => tr("stopped", "停止"),
                    State::Disabled => tr("disabled", "無効"),
                    State::Unavailable => tr("not found", "見つかりません"),
                    State::Untrusted => tr("needs permission", "許可が必要です"),
                    State::Starting => tr("starting", "起動中"),
                    State::Preparing => tr("loading the project", "プロジェクトを読み込み中"),
                    State::Ready => tr("ready", "使用できます"),
                    State::Failed => tr("stopped with an error", "異常終了"),
                };
                let program = status
                    .program
                    .as_ref()
                    .map(|path| format!(" — {}", path.display()))
                    .unwrap_or_default();
                let actions = match status.state {
                    State::Untrusted => vec![(tr("Allow", "許可する"), ServerAction::Allow)],
                    State::Starting | State::Preparing | State::Ready => vec![
                        (tr("Restart", "再起動"), ServerAction::Restart),
                        (tr("Revoke", "許可を取り消す"), ServerAction::Revoke),
                    ],
                    _ => vec![(tr("Retry", "再試行"), ServerAction::Restart)],
                };
                ServerRow {
                    language: *language,
                    text: format!("{}: {state}{program}", language.name()),
                    actions,
                }
            })
            .collect()
    }

    pub(super) fn show_language(
        &mut self,
        mode: Mode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = self.language_view(window, cx);
        let rows = match mode {
            Mode::Problems => self.problem_rows(),
            Mode::References => match view.read(cx).mode {
                Mode::References => view.read(cx).rows.clone(),
                _ => Vec::new(),
            },
            Mode::Output => self
                .languages
                .iter()
                .flat_map(|languages| languages.log.iter())
                .map(|line| Row {
                    text: line.clone(),
                    target: None,
                })
                .collect(),
        };
        let servers = self.server_rows();
        view.update(cx, |view, cx| view.show(mode, rows, servers, cx));
        self.open_tool(tools::LANGUAGE, view, window, cx);
    }

    /// 開いている一覧を、新しい状態にする。
    fn refresh_problems(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self.language_view.clone() else {
            return;
        };
        let mode = view.read(cx).mode;
        let rows = match mode {
            Mode::Problems => self.problem_rows(),
            _ => view.read(cx).rows.clone(),
        };
        let servers = self.server_rows();
        view.update(cx, |view, cx| view.show(mode, rows, servers, cx));
    }

    fn server_action(
        &mut self,
        language: Language,
        action: ServerAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(languages), Some(root)) = (&self.languages, self.folder.clone()) else {
            return;
        };
        let servers = languages.servers.clone();
        let Some(config) = languages.config_dir.clone() else {
            return;
        };
        match action {
            ServerAction::Restart => servers.restart(language),
            ServerAction::Revoke => match trust::remove(&config, &root, language) {
                Ok(_) => servers.revoke(&root, language),
                Err(error) => {
                    editing::report(tr("Cannot revoke", "取り消せません"), &error, window, cx)
                }
            },
            ServerAction::Allow => {
                let Some(program) = servers.untrusted_program(language) else {
                    return;
                };
                let message = trf!(
                    "Run the {} language server in this folder?",
                    "このフォルダーで {} の言語サーバーを実行しますか",
                    language.name()
                );
                let detail = format!(
                    "{}\n{}\n\n{}",
                    program.display(),
                    root.display(),
                    tr(
                        "A language server can run code from the folder.",
                        "言語サーバーは、フォルダー内のコードを実行することがあります。",
                    )
                );
                let answer = window.prompt(
                    PromptLevel::Warning,
                    &message,
                    Some(&detail),
                    &[tr("Allow", "許可する"), tr("Cancel", "キャンセル")],
                    cx,
                );
                cx.spawn_in(window, async move |_, _| {
                    if answer.await != Ok(0) {
                        return;
                    }
                    let entry = trust::Entry {
                        path: root,
                        language,
                        program,
                    };
                    match trust::add(&config, entry) {
                        Ok(()) => servers.restart(language),
                        Err(error) => eprintln!("allow the language server: {error}"),
                    }
                })
                .detach();
            }
        }
    }

    /// 保存時の整形を行う場合は、その要求。
    pub(super) fn format_before_save(
        &self,
        editor: &Entity<EditorTab>,
        cx: &App,
    ) -> Option<gpui::Task<anyhow::Result<serde_json::Value>>> {
        if !crate::settings::get(cx).editor_format_on_save {
            return None;
        }
        let languages = self.languages.as_ref()?;
        let editor = editor.read(cx);
        let path = editor.document.path.clone();
        let status = languages.statuses.get(&Language::of(&path)?)?;
        let ready = matches!(status.state, State::Ready | State::Preparing);
        if !ready || !status.features.contains(&"format") {
            return None;
        }
        let (tab_size, spaces) = editor.indent();
        let provider = Provider {
            servers: languages.servers.clone(),
            sender: languages.sender.clone(),
            path,
            diagnostics: languages.diagnostics.clone(),
        };
        let params = json!({"options": {"tabSize": tab_size, "insertSpaces": spaces}});
        Some(provider.ask(Query::Format, params, cx))
    }

    pub(super) fn find_references(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((provider, position)) = self.language_target(window, cx) else {
            return;
        };
        let found = provider.ask(
            Query::References,
            json!({"position": position, "context": {"includeDeclaration": true}}),
            cx,
        );
        cx.spawn_in(window, async move |workspace, cx| {
            let found = found.await;
            let _ = workspace.update_in(cx, |workspace, window, cx| {
                let rows = match found {
                    Ok(found) => language::locations(&found)
                        .into_iter()
                        .map(|(path, start)| Row {
                            text: format!("{}:{}", workspace.relative(&path), start.line + 1),
                            target: Some((path, start)),
                        })
                        .collect(),
                    Err(error) => vec![Row {
                        text: error.to_string(),
                        target: None,
                    }],
                };
                let view = workspace.language_view(window, cx);
                let servers = workspace.server_rows();
                view.update(cx, |view, cx| {
                    view.show(Mode::References, rows, servers, cx)
                });
                workspace.open_tool(tools::LANGUAGE, view, window, cx);
            });
        })
        .detach();
    }

    pub(super) fn go_to_symbol(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((provider, _)) = self.language_target(window, cx) else {
            return;
        };
        let path = provider.path.clone();
        let found = provider.ask(Query::Symbols, json!({}), cx);
        cx.spawn_in(window, async move |workspace, cx| {
            let found = found.await;
            let _ = workspace.update_in(cx, |workspace, window, cx| {
                // 応答を待つ間にタブを移った場合は出さない。
                let same = workspace
                    .current_editor(window, cx)
                    .is_some_and(|editor| editor.read(cx).document.path == path);
                if !same {
                    return;
                }
                workspace.pick_symbol(found.map(|found| language::symbols(&found)), window, cx);
            });
        })
        .detach();
    }

    pub(super) fn format_document(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((provider, _)) = self.language_target(window, cx) else {
            return;
        };
        let Some(editor) = self.editor_for(&provider.path, cx) else {
            return;
        };
        let before = editor.read(cx).text(cx);
        let (tab_size, spaces) = editor.read(cx).indent();
        let found = provider.ask(
            Query::Format,
            json!({"options": {"tabSize": tab_size, "insertSpaces": spaces}}),
            cx,
        );
        cx.spawn_in(window, async move |workspace, cx| {
            let found = found.await;
            let _ = workspace.update_in(cx, |_, window, cx| {
                // 待っている間に編集した場合は、適用しない。
                if editor.read(cx).text(cx) != before {
                    return;
                }
                match found.map(serde_json::from_value::<Option<Vec<TextEdit>>>) {
                    Ok(Ok(Some(edits))) => {
                        editor.update(cx, |editor, cx| editor.apply_edits(edits, window, cx))
                    }
                    Ok(Ok(None)) => {}
                    Ok(Err(error)) => eprintln!("format: {error}"),
                    Err(error) => editing::report(
                        tr("Cannot format", "整形できません"),
                        &error.to_string(),
                        window,
                        cx,
                    ),
                }
            });
        })
        .detach();
    }

    /// 今のエディタの、要求の相手とカーソルの位置。
    fn language_target(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(Provider, Position)> {
        let editor = self.current_editor(window, cx)?;
        let languages = self.languages.as_ref()?;
        let editor = editor.read(cx);
        let state = editor.state.read(cx);
        let position = state.text().offset_to_position(state.cursor());
        Some((
            Provider {
                servers: languages.servers.clone(),
                sender: languages.sender.clone(),
                path: editor.document.path.clone(),
                diagnostics: languages.diagnostics.clone(),
            },
            position,
        ))
    }
}
