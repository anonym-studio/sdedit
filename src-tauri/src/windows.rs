//! ウィンドウの作成、指定の受け渡し、メニュー、終了の確認（MW3、MW4）

use crate::core::{
    i18n::AppLanguage,
    open_request::OpenRequest,
    session::{self, SavedWindow},
    window_state::{self, WindowBounds},
};
use crate::workspaces::{without_open_folder, Workspaces};
use crate::{desktop_menu, AppRecentFolders};
use std::sync::atomic::{AtomicBool, Ordering};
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

/// 通常の大きさのウィンドウの位置と大きさ。最小化と最大化の間は `None`
fn bounds(app: &tauri::AppHandle, label: &str) -> Option<WindowBounds> {
    let window = app.get_webview_window(label)?;
    if window.is_minimized().ok()? || window.is_maximized().ok()? {
        return None;
    }
    let position = window.outer_position().ok()?;
    let size = window.inner_size().ok()?;
    Some(WindowBounds {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
    })
}

/// 位置と大きさを、今の画面の範囲に収めて適用する
pub(crate) fn place(window: &tauri::WebviewWindow, saved: WindowBounds) {
    let Ok(monitors) = window.available_monitors() else {
        return;
    };
    let rects: Vec<_> = monitors
        .into_iter()
        .map(|monitor| window_state::MonitorRect {
            x: monitor.position().x,
            y: monitor.position().y,
            width: monitor.size().width,
            height: monitor.size().height,
        })
        .collect();
    if let Some(fitted) = window_state::fit_to_monitors(saved, &rects) {
        let _ = window.set_size(tauri::PhysicalSize::new(fitted.width, fitted.height));
        let _ = window.set_position(tauri::PhysicalPosition::new(fitted.x, fitted.y));
    }
}

/// 開いているウィンドウを保存する。強制終了に備え、変化のたびに呼ぶ
pub(crate) fn save_session(app: &tauri::AppHandle) {
    let Ok(config_dir) = app.path().app_config_dir() else {
        return;
    };
    let Some(mut current) = app
        .state::<Workspaces>()
        .session(|label| bounds(app, label))
    else {
        return;
    };
    // 最小化や最大化の間は、前に保存した位置を残す
    let previous = session::load(&config_dir);
    for window in &mut current.windows {
        if window.bounds.is_none() {
            window.bounds = previous
                .windows
                .iter()
                .find(|saved| saved.folder == window.folder)
                .and_then(|saved| saved.bounds);
        }
    }
    if current != previous {
        let _ = session::save(&config_dir, &current);
    }
}

/// 移動と大きさの変更は続けて届くため、1秒後にまとめて保存する
pub(crate) fn schedule_session_save(app: &tauri::AppHandle) {
    static SCHEDULED: AtomicBool = AtomicBool::new(false);
    if SCHEDULED.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(1));
        SCHEDULED.store(false, Ordering::Release);
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || save_session(&handle));
    });
}

/// 保存してから終了する
pub(crate) fn exit(app: &tauri::AppHandle) {
    save_session(app);
    app.state::<Workspaces>().set_exiting();
    app.exit(0);
}

/// 前回のウィンドウを開き直す。最初の1つは起動時のウィンドウを使う
pub(crate) fn restore_session(
    app: &tauri::AppHandle,
    saved: Vec<SavedWindow>,
) -> Result<(), String> {
    let folder_request = |folder| OpenRequest {
        folder: Some(folder),
        ..OpenRequest::default()
    };
    let mut saved = saved.into_iter();
    let Some(first) = saved.next() else {
        return Ok(());
    };
    let workspaces = app.state::<Workspaces>();
    let Some((main_label, main)) = workspaces.front() else {
        return Ok(());
    };
    main.pending
        .lock()
        .map_err(|error| error.to_string())?
        .push(folder_request(first.folder));
    if let (Some(window), Some(bounds)) = (app.get_webview_window(&main_label), first.bounds) {
        place(&window, bounds);
    }
    for window in saved {
        let label = open_window(app, Some(folder_request(window.folder)))?;
        if let (Some(opened), Some(bounds)) = (app.get_webview_window(&label), window.bounds) {
            place(&opened, bounds);
        }
    }
    workspaces.focus(&main_label);
    focus(app, &main_label);
    Ok(())
}

/// 新しいウィンドウを開く。メインスレッドからは呼ばない（Windows で停止するため）
pub(crate) fn open_window(
    app: &tauri::AppHandle,
    request: Option<OpenRequest>,
) -> Result<String, String> {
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
    Ok(config.label)
}

/// コマンドラインやほかの起動からの指定を、対応するウィンドウへ渡す
pub(crate) fn deliver(app: &tauri::AppHandle, request: OpenRequest) -> Result<(), String> {
    let workspaces = app.state::<Workspaces>();
    let target = workspaces
        .route(&request)
        .and_then(|label| Some((workspaces.get(&label)?, label)));
    let Some((workspace, label)) = target else {
        return open_window(app, Some(request)).map(|_| ());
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
            None => exit(app),
        }
        return Ok(());
    }
    if workspaces.count() <= 1 {
        exit(app);
        return Ok(());
    }
    if let Some(workspace) = workspaces.remove(label) {
        workspace.shutdown();
    }
    if let Some(window) = app.get_webview_window(label) {
        window.destroy().map_err(|error| error.to_string())?;
    }
    save_session(app);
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
