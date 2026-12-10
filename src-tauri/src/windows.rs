//! ウィンドウの作成、指定の受け渡し、メニュー、終了の確認（MW3、MW4）

use crate::core::{i18n::AppLanguage, open_request::OpenRequest};
use crate::workspaces::{without_open_folder, Workspaces};
use crate::{desktop_menu, AppRecentFolders};
use tauri::{Emitter, Manager, WebviewWindowBuilder};

/// 前のウィンドウからずらす量（論理ピクセル）
const CASCADE: f64 = 28.0;

pub(crate) fn rebuild_menu(app: &tauri::AppHandle) -> Result<(), String> {
    let folders = app
        .state::<AppRecentFolders>()
        .0
        .lock()
        .map_err(|error| error.to_string())?
        .clone();
    let state = match app.state::<Workspaces>().front() {
        Some((_, workspace)) => workspace
            .menu
            .lock()
            .map_err(|error| error.to_string())?
            .clone(),
        None => desktop_menu::MenuState::default(),
    };
    let ja = app.state::<AppLanguage>().is_ja();
    let menu =
        desktop_menu::build_menu(app, ja, &folders, &state).map_err(|error| error.to_string())?;
    app.set_menu(menu).map_err(|error| error.to_string())?;
    Ok(())
}

pub(crate) fn focus(app: &tauri::AppHandle, label: &str) {
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// 新しいウィンドウを開く。メインスレッドからは呼ばない（Windows で停止するため）
pub(crate) fn open_window(
    app: &tauri::AppHandle,
    request: Option<OpenRequest>,
) -> Result<(), String> {
    let mut config = app
        .config()
        .app
        .windows
        .first()
        .cloned()
        .ok_or("The window configuration is missing.")?;
    let previous = app
        .state::<Workspaces>()
        .front()
        .and_then(|(label, _)| app.get_webview_window(&label));
    let workspaces = app.state::<Workspaces>();
    config.label = workspaces.next_label();
    // 画面の読み込みが始まる前に、状態と指定を用意する
    let workspace = workspaces.insert(&config.label);
    if let Some(request) = request.filter(|request| !request.is_empty()) {
        workspace
            .pending
            .lock()
            .map_err(|error| error.to_string())?
            .push(request);
    }
    let placement = previous.and_then(|window| {
        let scale = window.scale_factor().ok()?;
        Some((
            window.outer_position().ok()?.to_logical::<f64>(scale),
            window.inner_size().ok()?.to_logical::<f64>(scale),
        ))
    });
    if let Some((position, size)) = placement {
        config.x = Some(position.x + CASCADE);
        config.y = Some(position.y + CASCADE);
        config.width = size.width;
        config.height = size.height;
    }
    let built = WebviewWindowBuilder::from_config(app, &config).and_then(|builder| builder.build());
    if let Err(error) = built {
        workspaces.remove(&config.label);
        return Err(error.to_string());
    }
    focus(app, &config.label);
    Ok(())
}

/// コマンドラインやほかの起動からの指定を、対応するウィンドウへ渡す
pub(crate) fn deliver(app: &tauri::AppHandle, request: OpenRequest) -> Result<(), String> {
    let workspaces = app.state::<Workspaces>();
    let target = workspaces
        .route(&request)
        .and_then(|label| Some((workspaces.get(&label)?, label)));
    let Some((workspace, label)) = target else {
        return open_window(app, Some(request));
    };
    focus(app, &label);
    let root = workspace
        .root
        .lock()
        .map_err(|error| error.to_string())?
        .clone();
    let request = without_open_folder(request, root.as_deref());
    if !request.is_empty() {
        workspace
            .pending
            .lock()
            .map_err(|error| error.to_string())?
            .push(request);
        app.emit_to(label.as_str(), "workspace:open-external", ())
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

/// ウィンドウに、閉じてよいかを確認させる
pub(crate) fn request_close(app: &tauri::AppHandle, label: &str) {
    let _ = app.emit_to(label, "workspace:close-requested", ());
}

/// すべてのウィンドウを順に確認して終了する
pub(crate) fn request_quit(app: &tauri::AppHandle) {
    if let Some(label) = app.state::<Workspaces>().begin_quit() {
        focus(app, &label);
        request_close(app, &label);
    }
}

/// ウィンドウが閉じることを承諾した後の処理
pub(crate) fn close_accepted(app: &tauri::AppHandle, label: &str) -> Result<(), String> {
    let workspaces = app.state::<Workspaces>();
    if let Some(next) = workspaces.accept_quit(label) {
        match next {
            Some(next) => {
                focus(app, &next);
                request_close(app, &next);
            }
            None => app.exit(0),
        }
        return Ok(());
    }
    if workspaces.count() <= 1 {
        app.exit(0);
        return Ok(());
    }
    if let Some(workspace) = workspaces.remove(label) {
        workspace.shutdown();
    }
    if let Some(window) = app.get_webview_window(label) {
        window.destroy().map_err(|error| error.to_string())?;
    }
    rebuild_menu(app)
}

/// タイトルバーには出さず、ウィンドウの一覧で区別できる名前にする
pub(crate) fn set_title(app: &tauri::AppHandle, label: &str, root: &std::path::Path) {
    let name = root
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    if let Some(window) = app.get_webview_window(label) {
        let title = name.map_or_else(|| "sdedit".to_owned(), |name| format!("{name} — sdedit"));
        let _ = window.set_title(&title);
    }
}
