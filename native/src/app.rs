//! アプリ全体の状態。ウィンドウを開く、閉じる、終了する、前回のウィンドウを開き直す。

use std::{
    fs,
    path::{Path, PathBuf},
};

use gpui::{
    point, px, size, App, AppContext as _, Bounds, Entity, Global, Task, TitlebarOptions,
    WindowBounds, WindowHandle, WindowOptions,
};
use gpui_kit::component::Root;
use sdedit_core::{
    open_request::OpenRequest,
    paths::canonicalize,
    pty_manager::PtyManager,
    window_state::{self, MonitorRect},
};
use serde::{Deserialize, Serialize};

use crate::layout::Store;
use crate::startup;
use crate::workspace::Workspace;

const SESSION_FILE: &str = "windows.json";
const RECENT_FILE: &str = "recent.json";
const MAX_RECENT: usize = 8;

/// 前回開いていたウィンドウ。
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct SavedWindow {
    pub folder: Option<PathBuf>,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Default)]
struct Shell {
    data_dir: Option<PathBuf>,
    windows: Vec<(WindowHandle<Root>, Entity<Workspace>)>,
    /// 終了の途中。閉じたウィンドウの次も閉じる。
    quitting: bool,
}

impl Global for Shell {}

pub fn init(data_dir: Option<PathBuf>, cx: &mut App) {
    cx.set_global(Shell {
        data_dir,
        ..Default::default()
    });
}

fn read<T: serde::de::DeserializeOwned + Default>(dir: Option<&Path>, name: &str) -> T {
    dir.and_then(|dir| fs::read(dir.join(name)).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write<T: Serialize>(dir: Option<&Path>, name: &str, value: &T) {
    let Some(dir) = dir else {
        return;
    };
    let result = fs::create_dir_all(dir).and_then(|()| {
        let partial = dir.join(format!("{name}.part"));
        fs::write(&partial, serde_json::to_vec_pretty(value)?)?;
        fs::rename(partial, dir.join(name))
    });
    if let Err(error) = result {
        eprintln!("write {name}: {error}");
    }
}

/// 最近開いたフォルダー（新しい順）。
pub fn recent_folders(cx: &App) -> Vec<PathBuf> {
    let dir = cx
        .try_global::<Shell>()
        .and_then(|shell| shell.data_dir.clone());
    read(dir.as_deref(), RECENT_FILE)
}

fn remember_folder(folder: &Path, dir: Option<&Path>) {
    let mut recent: Vec<PathBuf> = read(dir, RECENT_FILE);
    recent.retain(|seen| seen != folder);
    recent.insert(0, folder.to_path_buf());
    recent.truncate(MAX_RECENT);
    write(dir, RECENT_FILE, &recent);
}

/// 最近のフォルダーの一覧から外す。フォルダーは変えない。
pub fn forget_folder(folder: &Path, cx: &App) {
    let dir = cx
        .try_global::<Shell>()
        .and_then(|shell| shell.data_dir.clone());
    forget(folder, dir.as_deref());
}

fn forget(folder: &Path, dir: Option<&Path>) {
    let mut recent: Vec<PathBuf> = read(dir, RECENT_FILE);
    recent.retain(|seen| seen != folder);
    write(dir, RECENT_FILE, &recent);
}

pub fn saved_windows(cx: &App) -> Vec<SavedWindow> {
    let dir = cx.global::<Shell>().data_dir.clone();
    read(dir.as_deref(), SESSION_FILE)
}

fn save_session(cx: &mut App) {
    let shell = cx.global::<Shell>();
    let dir = shell.data_dir.clone();
    let saved: Vec<_> = shell
        .windows
        .iter()
        .map(|(_, workspace)| {
            let workspace = workspace.read(cx);
            let bounds = workspace.bounds;
            SavedWindow {
                folder: workspace.folder().map(Path::to_path_buf),
                x: bounds.origin.x.into(),
                y: bounds.origin.y.into(),
                width: bounds.size.width.into(),
                height: bounds.size.height.into(),
            }
        })
        .collect();
    if !saved.is_empty() {
        write(dir.as_deref(), SESSION_FILE, &saved);
    }
}

/// ウィンドウを開く。`files` は開いた後に表示する（パス、行と列）。
pub fn open_window(
    folder: Option<PathBuf>,
    files: Vec<(PathBuf, Option<(u32, u32)>)>,
    saved: Option<&SavedWindow>,
    cx: &mut App,
) {
    spawn_window(folder, files, saved, cx).detach();
}

/// `open_window` と同じ。ウィンドウは後から作られるので、できたかどうかを返す。
pub fn spawn_window(
    folder: Option<PathBuf>,
    files: Vec<(PathBuf, Option<(u32, u32)>)>,
    saved: Option<&SavedWindow>,
    cx: &mut App,
) -> Task<bool> {
    let folder = folder.map(|folder| canonicalize(&folder).unwrap_or(folder));
    let dir = cx.global::<Shell>().data_dir.clone();
    if let Some(folder) = &folder {
        remember_folder(folder, dir.as_deref());
    }
    // 外したディスプレイの位置は使わない。
    let monitors: Vec<_> = cx
        .displays()
        .iter()
        .map(|display| {
            let bounds = display.bounds();
            MonitorRect {
                x: f32::from(bounds.origin.x) as i32,
                y: f32::from(bounds.origin.y) as i32,
                width: f32::from(bounds.size.width) as u32,
                height: f32::from(bounds.size.height) as u32,
            }
        })
        .collect();
    let fitted = saved.and_then(|saved| {
        let bounds = window_state::WindowBounds {
            x: saved.x as i32,
            y: saved.y as i32,
            width: saved.width as u32,
            height: saved.height as u32,
        };
        window_state::fit_to_monitors(bounds, &monitors)
    });
    let bounds = match fitted {
        Some(fitted) => Bounds::new(
            point(px(fitted.x as f32), px(fitted.y as f32)),
            size(px(fitted.width as f32), px(fitted.height as f32)),
        ),
        None => Bounds::centered(
            None,
            startup::window_size(std::env::var("SDEDIT_WINDOW_SIZE").ok().as_deref()),
            cx,
        ),
    };
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        // 今の版と同じく、タイトルバーの中身はアプリが描く。
        titlebar: Some(TitlebarOptions {
            title: Some(startup::window_title(folder.as_deref()).into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(14.), px(12.))),
        }),
        app_owns_titlebar_drag: true,
        ..Default::default()
    };
    // フォルダーのないウィンドウは、配置を保存しない。
    let store = folder.as_ref().and(dir.as_deref()).map(Store::new);
    let created = std::rc::Rc::new(std::cell::RefCell::new(None));
    let made = created.clone();
    let opened = gpui_kit::open_window(options, cx, move |window, cx| {
        // 端末はウィンドウごとに分ける。`wsctl` はほかのウィンドウの端末を操作しない。
        let pty = PtyManager::default();
        let workspace = cx.new(|cx| Workspace::new(folder, pty, store, window, cx));
        for (path, position) in &files {
            workspace.update(cx, |workspace, cx| {
                workspace.open_path(path, *position, window, cx)
            });
        }
        *made.borrow_mut() = Some(workspace.clone());
        workspace
    });
    cx.spawn(async move |cx| match opened.await {
        Ok((handle, _)) => cx.update(|cx| {
            let handle = handle.downcast::<Root>();
            if let (Some(handle), Some(workspace)) = (handle, created.borrow_mut().take()) {
                cx.global_mut::<Shell>().windows.push((handle, workspace));
            }
            true
        }),
        Err(error) => {
            eprintln!("open a window: {error}");
            false
        }
    })
}

/// ウィンドウが閉じた後に呼ぶ。
pub fn window_closed(cx: &mut App) {
    let open = cx.windows();
    let (kept, closed): (Vec<_>, Vec<_>) = std::mem::take(&mut cx.global_mut::<Shell>().windows)
        .into_iter()
        .partition(|(handle, _)| open.contains(&(*handle).into()));
    cx.global_mut::<Shell>().windows = kept;
    for (_, workspace) in closed {
        workspace.update(cx, |workspace, _| workspace.end());
    }
    if cx.global::<Shell>().quitting {
        quit(cx);
    } else if open.is_empty() {
        cx.quit();
    } else {
        save_session(cx);
    }
}

/// 終了時に、すべてのウィンドウの端末を終える。
pub fn end_all(cx: &mut App) {
    let windows = cx.global::<Shell>().windows.clone();
    for (_, workspace) in windows {
        workspace.update(cx, |workspace, _| workspace.end());
    }
}

pub fn manages_windows(cx: &App) -> bool {
    cx.try_global::<Shell>()
        .is_some_and(|shell| !shell.windows.is_empty())
}

/// 利用者が確認で取り消した。
pub fn cancel_quit(cx: &mut App) {
    if cx.has_global::<Shell>() {
        cx.global_mut::<Shell>().quitting = false;
    }
}

/// 最後のウィンドウを閉じる前と、終了を始める前に、開いているウィンドウを記録する。
pub fn remember_session(cx: &mut App) {
    if cx.has_global::<Shell>() {
        let shell = cx.global::<Shell>();
        if !shell.quitting && shell.windows.len() <= 1 {
            save_session(cx);
        }
    }
}

/// すべてのウィンドウを順に閉じて終了する。確認が要るウィンドウがあれば、答えを待つ。
pub fn quit(cx: &mut App) {
    if !cx.has_global::<Shell>() {
        cx.quit();
        return;
    }
    if !cx.global::<Shell>().quitting {
        save_session(cx);
        cx.global_mut::<Shell>().quitting = true;
    }
    loop {
        let Some((handle, workspace)) = cx.global::<Shell>().windows.first().cloned() else {
            cx.quit();
            return;
        };
        let closed = handle.update(cx, |_, window, cx| {
            let ready = workspace.update(cx, |workspace, cx| workspace.may_close(window, cx));
            if ready {
                window.remove_window();
            } else {
                window.activate_window();
            }
            ready
        });
        match closed {
            // 閉じたことは `window_closed` が処理する。
            Ok(_) => return,
            Err(_) => {
                cx.global_mut::<Shell>().windows.remove(0);
            }
        }
    }
}

/// 起動の指定（引数、後からの起動、ドロップ）を開く。
pub fn open_request(request: OpenRequest, cx: &mut App) {
    let files: Vec<_> = request
        .files
        .iter()
        .map(|file| {
            let position = file.line.map(|line| (line, file.column.unwrap_or(1)));
            (file.path.clone(), position)
        })
        .collect();
    let folder = request.folder.clone().or_else(|| {
        files
            .first()
            .and_then(|(path, _)| path.parent().map(Path::to_path_buf))
    });
    // 同じフォルダーのウィンドウがあれば、そこで開く。
    let existing = cx
        .global::<Shell>()
        .windows
        .iter()
        .find(|(_, workspace)| {
            folder.as_deref().is_some_and(|folder| {
                workspace.read(cx).folder().is_some_and(|open| {
                    open == folder || (request.folder.is_none() && folder.starts_with(open))
                })
            })
        })
        .cloned();
    match existing {
        Some((handle, workspace)) => {
            let _ = handle.update(cx, |_, window, cx| {
                window.activate_window();
                workspace.update(cx, |workspace, cx| {
                    for (path, position) in &files {
                        workspace.open_path(path, *position, window, cx);
                    }
                });
            });
        }
        None => open_window(folder, files, None, cx),
    }
    cx.activate(true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_recent_folders_newest_first_without_duplicates() {
        let dir = tempfile::tempdir().unwrap();
        for index in 0..10 {
            remember_folder(&PathBuf::from(format!("/w/{index}")), Some(dir.path()));
        }
        remember_folder(Path::new("/w/5"), Some(dir.path()));
        let recent: Vec<PathBuf> = read(Some(dir.path()), RECENT_FILE);
        assert_eq!(recent.len(), MAX_RECENT);
        assert_eq!(recent[..2], [PathBuf::from("/w/5"), PathBuf::from("/w/9")]);
        forget(Path::new("/w/5"), Some(dir.path()));
        let recent: Vec<PathBuf> = read(Some(dir.path()), RECENT_FILE);
        assert_eq!(recent.len(), MAX_RECENT - 1);
        assert_eq!(recent[0], PathBuf::from("/w/9"));
    }

    #[gpui::test]
    fn opens_windows_and_restores_them_after_quitting(cx: &mut gpui::TestAppContext) {
        let data = tempfile::tempdir().unwrap();
        let folder = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        // ファイルの監視と端末の出力は、別のスレッドから届く。
        cx.executor().allow_parking();
        cx.update(|cx| {
            gpui_kit::init(cx);
            init(Some(data.path().into()), cx);
            open_window(Some(root.clone()), Vec::new(), None, cx);
        });
        cx.run_until_parked();
        cx.update(|cx| open_window(None, Vec::new(), None, cx));
        cx.run_until_parked();
        assert_eq!(cx.update(|cx| cx.windows().len()), 2);
        // 同じフォルダーの指定は、開いているウィンドウを使う。
        let request = OpenRequest {
            folder: Some(root.clone()),
            ..Default::default()
        };
        cx.update(|cx| open_request(request, cx));
        cx.run_until_parked();
        assert_eq!(cx.update(|cx| cx.windows().len()), 2);
        cx.update(quit);
        cx.update(window_closed);
        cx.run_until_parked();
        cx.update(window_closed);
        cx.run_until_parked();
        let saved = cx.update(|cx| saved_windows(cx));
        let folders: Vec<_> = saved.iter().map(|window| window.folder.clone()).collect();
        assert_eq!(folders, [Some(root.clone()), None]);
        assert_eq!(cx.update(|cx| recent_folders(cx)), [root]);
    }
}
