//! 言語サーバーの操作（LS2〜LS5）

use crate::core::{
    files,
    i18n::{self, AppLanguage},
    lsp::{trust, Event, Folder, Language, Query, Setting, Status},
    pty_manager::program_search_path,
};
use crate::workspaces::{Current, Workspace, Workspaces};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};
use tauri::{Emitter, Manager, State};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

/// ウィンドウで開いたフォルダーを、言語サーバーに渡す形にする
pub(crate) fn folder(app: &tauri::AppHandle, label: &str, root: &Path) -> Folder {
    let (handle, label) = (app.clone(), label.to_owned());
    let event_root = root.to_path_buf();
    Folder {
        root: root.to_path_buf(),
        config_dir: app.path().app_config_dir().ok(),
        search_path: program_search_path,
        home: app.path().home_dir().ok(),
        sink: Arc::new(move |event| {
            let (name, payload) = match event {
                Event::Status(language, status) => (
                    "lsp:status",
                    json!({"root": event_root, "language": language, "status": status}),
                ),
                Event::Diagnostics {
                    language,
                    path,
                    diagnostics,
                } => (
                    "lsp:diagnostics",
                    json!({"root": event_root, "language": language, "path": path, "diagnostics": diagnostics}),
                ),
                Event::Log(language, text) => (
                    "lsp:log",
                    json!({"root": event_root, "language": language, "text": text}),
                ),
            };
            let _ = handle.emit_to(label.as_str(), name, payload);
        }),
    }
}

/// 開いているフォルダーの中のファイルだけを扱う
fn workspace_file(workspace: &Workspace, path: &Path) -> Result<(), String> {
    let root = workspace.languages.root().ok_or("No workspace is open.")?;
    if path.starts_with(&root) && files::resolve(&root, path).is_ok() {
        Ok(())
    } else {
        Err("Path is outside the workspace.".into())
    }
}

#[derive(Serialize)]
pub(crate) struct LanguageStatus {
    language: Language,
    status: Status,
}

#[tauri::command]
pub(crate) fn lsp_configure(workspace: Current, settings: HashMap<Language, Setting>) {
    workspace.languages.configure(settings);
}

#[tauri::command]
pub(crate) fn lsp_statuses(workspace: Current) -> Vec<LanguageStatus> {
    workspace
        .languages
        .statuses()
        .into_iter()
        .map(|(language, status)| LanguageStatus { language, status })
        .collect()
}

/// ファイルを開いたこと、または未保存の内容の変更を伝える
#[tauri::command]
pub(crate) fn lsp_sync(workspace: Current, path: PathBuf, content: String) -> Result<(), String> {
    workspace_file(&workspace, &path)?;
    workspace.languages.open(path, content);
    Ok(())
}

#[tauri::command]
pub(crate) fn lsp_save(workspace: Current, path: PathBuf) {
    workspace.languages.save(&path);
}

#[tauri::command]
pub(crate) fn lsp_close(workspace: Current, path: PathBuf) {
    workspace.languages.close(&path);
}

#[tauri::command]
pub(crate) async fn lsp_request(
    workspace: Current,
    path: PathBuf,
    query: Query,
    params: Value,
) -> Result<Value, String> {
    let shared = workspace.shared();
    let result =
        tauri::async_runtime::spawn_blocking(move || shared.languages.query(&path, query, params))
            .await
            .map_err(|error| error.to_string())??;
    if let (Query::Definition | Query::References, Some(root)) = (query, workspace.languages.root())
    {
        // 定義や参照がフォルダーの外（標準ライブラリなど）にある場合は、読み込みだけを許可する
        let mut external = workspace
            .external
            .lock()
            .map_err(|error| error.to_string())?;
        for item in result.as_array().into_iter().flatten() {
            if let Some(path) = item["path"].as_str().map(Path::new) {
                if !path.starts_with(&root) {
                    external.allow_reading(path);
                }
            }
        }
    }
    Ok(result)
}

/// 実行の許可を確認し、起動する
#[tauri::command]
pub(crate) async fn lsp_enable(
    app: tauri::AppHandle,
    workspace: Current,
    lang: State<'_, AppLanguage>,
    language: Language,
) -> Result<bool, String> {
    let root = workspace.languages.root().ok_or("No workspace is open.")?;
    let program = workspace
        .languages
        .untrusted_program(language)
        .ok_or("The language server is not waiting for permission.")?;
    if !app
        .dialog()
        .message(i18n::confirm_language_server(
            lang.is_ja(),
            language.name(),
            &program,
            &root,
        ))
        .buttons(MessageDialogButtons::OkCancel)
        .blocking_show()
    {
        return Ok(false);
    }
    // 確認した実行ファイルとフォルダーの組だけを許可する。起動時に、もう一度照合する
    let config_dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    trust::add(
        &config_dir,
        trust::Entry {
            path: root,
            language,
            program,
        },
    )?;
    workspace.languages.restart(language);
    Ok(true)
}

#[tauri::command]
pub(crate) fn lsp_restart(workspace: Current, language: Language) {
    workspace.languages.restart(language);
}

#[tauri::command]
pub(crate) fn lsp_list_trusted(app: tauri::AppHandle) -> Result<Vec<trust::Entry>, String> {
    let config_dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    Ok(trust::list(&config_dir))
}

#[tauri::command]
pub(crate) fn lsp_revoke_trust(
    app: tauri::AppHandle,
    workspaces: State<'_, Workspaces>,
    path: PathBuf,
    language: Language,
) -> Result<Vec<trust::Entry>, String> {
    let config_dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
    let remaining = trust::remove(&config_dir, &path, language)?;
    for (_, workspace) in workspaces.all() {
        workspace.languages.revoke(&path, language);
    }
    Ok(remaining)
}
