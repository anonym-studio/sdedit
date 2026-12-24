//! ウィンドウごとの状態と、指定を渡すウィンドウの選び方（MW1、MW3）

use crate::commands::pty::OutputFlows;
use crate::core::{
    external_files::ExternalFiles,
    lsp::LanguageServers,
    open_request::OpenRequest,
    pty_manager::PtyManager,
    session::{SavedWindow, Session},
    terminal_control::TerminalControl,
    window_state::WindowBounds,
};
use crate::desktop_menu::MenuState;
use std::{
    collections::HashSet,
    ops::Deref,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, MutexGuard,
    },
};
use tauri::Manager;

/// 起動時のウィンドウのラベル。`tauri.conf.json` の最初のウィンドウ
pub(crate) const MAIN_WINDOW: &str = "main";

pub(crate) struct Languages(Arc<LanguageServers>);

impl Default for Languages {
    fn default() -> Self {
        Self(LanguageServers::new())
    }
}

impl Deref for Languages {
    type Target = Arc<LanguageServers>;

    fn deref(&self) -> &Arc<LanguageServers> {
        &self.0
    }
}

/// 1つのウィンドウが持つ状態。ほかのウィンドウの端末、ファイル、権限には触れない
#[derive(Default)]
pub(crate) struct Workspace {
    pub(crate) root: Mutex<Option<PathBuf>>,
    pub(crate) watcher: Mutex<Option<notify::RecommendedWatcher>>,
    /// Git の実行を許可しているフォルダー
    pub(crate) git_trust: Mutex<Option<PathBuf>>,
    /// 実行中の fetch、pull、push を中止する合図（GS1）
    pub(crate) git_sync: Mutex<Option<Arc<AtomicBool>>>,
    #[cfg(any(unix, windows))]
    pub(crate) control: Mutex<Option<crate::core::control_server::ControlServer>>,
    /// 開いているフォルダーの外で、読み書きを許可しているファイル（CL3）
    pub(crate) external: Mutex<ExternalFiles>,
    /// 言語サーバー（LS2）
    pub(crate) languages: Languages,
    pub(crate) ptys: PtyManager,
    pub(crate) flows: OutputFlows,
    pub(crate) terminals: TerminalControl,
    /// 画面がまだ受け取っていない指定（起動時と、起動中に渡されたもの）
    pub(crate) pending: Mutex<Vec<OpenRequest>>,
    /// OS がこのウィンドウにドロップしたパス（SE4）
    pub(crate) dropped: Mutex<Vec<PathBuf>>,
    pub(crate) menu: Mutex<MenuState>,
}

impl Workspace {
    /// 開いているフォルダー。受け取り前の指定があれば、それを開く予定として扱う
    fn intended_root(&self) -> Option<PathBuf> {
        let current = self.root.lock().ok().and_then(|root| root.clone());
        current.or_else(|| {
            self.pending
                .lock()
                .ok()?
                .iter()
                .find_map(|request| request.folder.clone())
        })
    }

    /// 実行中の Git のネットワーク操作を中止する
    pub(crate) fn cancel_git_sync(&self) {
        if let Ok(sync) = self.git_sync.lock() {
            if let Some(cancel) = sync.as_ref() {
                cancel.store(true, Ordering::Relaxed);
            }
        }
    }

    /// 端末、監視、言語サーバーを終了する
    pub(crate) fn shutdown(&self) {
        self.cancel_git_sync();
        self.flows.cancel_all();
        self.ptys.kill_all();
        self.terminals.clear_sessions();
        #[cfg(any(unix, windows))]
        if let Ok(mut control) = self.control.lock() {
            control.take();
        }
        if let Ok(mut watcher) = self.watcher.lock() {
            watcher.take();
        }
        self.languages.shutdown();
    }
}

#[derive(Default)]
struct Registry {
    /// 最後に使ったウィンドウが先頭
    windows: Vec<(String, Arc<Workspace>)>,
    next: u32,
    control_disabled: bool,
    /// 起動時に前回のウィンドウを開き直す設定
    restore_off: bool,
    /// 終了を始めたため、保存した一覧を変えない
    exiting: bool,
    /// アプリの終了の確認中に、閉じることを承諾したウィンドウ
    quit: Option<HashSet<String>>,
}

#[derive(Default)]
pub(crate) struct Workspaces(Mutex<Registry>);

impl Workspaces {
    fn registry(&self) -> MutexGuard<'_, Registry> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub(crate) fn insert(&self, label: &str) -> Arc<Workspace> {
        let mut registry = self.registry();
        let workspace = Arc::new(Workspace::default());
        workspace.terminals.set_enabled(!registry.control_disabled);
        registry.windows.retain(|(existing, _)| existing != label);
        registry.windows.push((label.to_owned(), workspace.clone()));
        workspace
    }

    pub(crate) fn get(&self, label: &str) -> Option<Arc<Workspace>> {
        self.registry()
            .windows
            .iter()
            .find(|(existing, _)| existing == label)
            .map(|(_, workspace)| workspace.clone())
    }

    pub(crate) fn remove(&self, label: &str) -> Option<Arc<Workspace>> {
        let mut registry = self.registry();
        let index = registry
            .windows
            .iter()
            .position(|(existing, _)| existing == label)?;
        Some(registry.windows.remove(index).1)
    }

    /// 最後に使った順の一覧
    pub(crate) fn all(&self) -> Vec<(String, Arc<Workspace>)> {
        self.registry().windows.clone()
    }

    pub(crate) fn count(&self) -> usize {
        self.registry().windows.len()
    }

    pub(crate) fn front(&self) -> Option<(String, Arc<Workspace>)> {
        self.registry().windows.first().cloned()
    }

    pub(crate) fn focus(&self, label: &str) {
        let mut registry = self.registry();
        if let Some(index) = registry
            .windows
            .iter()
            .position(|(existing, _)| existing == label)
        {
            let entry = registry.windows.remove(index);
            registry.windows.insert(0, entry);
        }
    }

    pub(crate) fn next_label(&self) -> String {
        let mut registry = self.registry();
        registry.next += 1;
        format!("window-{}", registry.next + 1)
    }

    pub(crate) fn set_control_enabled(&self, enabled: bool) {
        let mut registry = self.registry();
        registry.control_disabled = !enabled;
        for (_, workspace) in &registry.windows {
            workspace.terminals.set_enabled(enabled);
        }
    }

    pub(crate) fn set_restore(&self, restore: bool) {
        self.registry().restore_off = !restore;
    }

    /// 次の起動で開き直す一覧。`bounds` はウィンドウの位置と大きさを返す。
    /// 終了を始めた後は `None`（閉じる途中の状態で上書きしない）
    pub(crate) fn session(&self, bounds: impl Fn(&str) -> Option<WindowBounds>) -> Option<Session> {
        let (windows, restore, exiting) = {
            let registry = self.registry();
            (
                registry.windows.clone(),
                !registry.restore_off,
                registry.exiting,
            )
        };
        if exiting {
            return None;
        }
        let windows = windows
            .iter()
            .filter_map(|(label, workspace)| {
                Some(SavedWindow {
                    folder: workspace.intended_root()?,
                    bounds: bounds(label),
                })
            })
            .collect();
        Some(Session { restore, windows })
    }

    pub(crate) fn set_exiting(&self) {
        self.registry().exiting = true;
    }

    /// 同じフォルダーを開いている、ほかのウィンドウ
    pub(crate) fn other_window_with(&self, root: &Path, label: &str) -> Option<String> {
        self.all()
            .into_iter()
            .find(|(existing, workspace)| {
                existing != label && workspace.intended_root().as_deref() == Some(root)
            })
            .map(|(existing, _)| existing)
    }

    /// 指定を渡すウィンドウ。`None` は新しいウィンドウ
    pub(crate) fn route(&self, request: &OpenRequest) -> Option<String> {
        let windows: Vec<_> = self
            .all()
            .into_iter()
            .map(|(label, workspace)| (label, workspace.intended_root()))
            .collect();
        route(&windows, request)
    }

    /// アプリの終了の確認を始める。次に確認するウィンドウを返す
    pub(crate) fn begin_quit(&self) -> Option<String> {
        let mut registry = self.registry();
        registry.quit = Some(HashSet::new());
        registry.windows.first().map(|(label, _)| label.clone())
    }

    pub(crate) fn cancel_quit(&self) {
        self.registry().quit = None;
    }

    /// 終了の確認中の場合に、このウィンドウの承諾を記録する。
    /// `Some(None)` はすべて承諾済み、`None` は終了の確認中ではない
    pub(crate) fn accept_quit(&self, label: &str) -> Option<Option<String>> {
        let mut registry = self.registry();
        let Registry { windows, quit, .. } = &mut *registry;
        let accepted = quit.as_mut()?;
        accepted.insert(label.to_owned());
        Some(
            windows
                .iter()
                .map(|(existing, _)| existing)
                .find(|existing| !accepted.contains(*existing))
                .cloned(),
        )
    }
}

/// `windows` は最後に使った順の（ラベル, 開いているフォルダー）
fn route(windows: &[(String, Option<PathBuf>)], request: &OpenRequest) -> Option<String> {
    let blank = || {
        windows
            .iter()
            .find(|(_, root)| root.is_none())
            .map(|(label, _)| label.clone())
    };
    if let Some(folder) = &request.folder {
        return windows
            .iter()
            .find(|(_, root)| root.as_ref() == Some(folder))
            .map(|(label, _)| label.clone())
            .or_else(blank);
    }
    if let Some(file) = request.files.first() {
        let containing = windows
            .iter()
            .filter_map(|(label, root)| {
                let root = root.as_ref().filter(|root| file.path.starts_with(root))?;
                Some((root.components().count(), label))
            })
            // 同じ深さでは、最後に使ったウィンドウを残す
            .reduce(|best, next| if next.0 > best.0 { next } else { best });
        return containing
            .map(|(_, label)| label.clone())
            .or_else(|| windows.first().map(|(label, _)| label.clone()));
    }
    if !request.missing.is_empty() {
        return windows.first().map(|(label, _)| label.clone());
    }
    // 指定のない起動は、新しいウィンドウ
    blank()
}

/// すでに開いているフォルダーは開き直さない（端末を終了しないため）
pub(crate) fn without_open_folder(mut request: OpenRequest, root: Option<&Path>) -> OpenRequest {
    if root.is_some() && request.folder.as_deref() == root {
        request.folder = None;
    }
    request
}

/// コマンドを呼び出したウィンドウの状態。画面から渡された値ではなく、呼び出し元で決まる
pub(crate) struct Current {
    pub(crate) label: String,
    workspace: Arc<Workspace>,
}

impl Current {
    pub(crate) fn shared(&self) -> Arc<Workspace> {
        self.workspace.clone()
    }
}

impl Deref for Current {
    type Target = Workspace;

    fn deref(&self) -> &Workspace {
        &self.workspace
    }
}

impl<'de, R: tauri::Runtime> tauri::ipc::CommandArg<'de, R> for Current {
    fn from_command(
        command: tauri::ipc::CommandItem<'de, R>,
    ) -> Result<Self, tauri::ipc::InvokeError> {
        let webview = command.message.webview_ref();
        let label = webview.label().to_owned();
        let workspace = webview
            .state::<Workspaces>()
            .get(&label)
            .ok_or_else(|| tauri::ipc::InvokeError::from("The window is closing."))?;
        Ok(Self { label, workspace })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::open_request::OpenFile;

    fn windows(list: &[(&str, Option<&str>)]) -> Vec<(String, Option<PathBuf>)> {
        list.iter()
            .map(|(label, root)| (label.to_string(), root.map(PathBuf::from)))
            .collect()
    }

    fn folder(path: &str) -> OpenRequest {
        OpenRequest {
            folder: Some(path.into()),
            ..OpenRequest::default()
        }
    }

    fn file(path: &str) -> OpenRequest {
        OpenRequest {
            files: vec![OpenFile {
                path: path.into(),
                line: None,
                column: None,
                create: false,
            }],
            ..OpenRequest::default()
        }
    }

    #[test]
    fn mw3_a_folder_goes_to_its_window_or_a_blank_one_or_a_new_one() {
        let open = windows(&[("main", Some("/a")), ("window-2", Some("/b"))]);
        assert_eq!(route(&open, &folder("/b")).as_deref(), Some("window-2"));
        assert_eq!(route(&open, &folder("/c")), None);
        let blank = windows(&[("main", Some("/a")), ("window-2", None)]);
        assert_eq!(route(&blank, &folder("/c")).as_deref(), Some("window-2"));
        assert_eq!(route(&blank, &folder("/a")).as_deref(), Some("main"));
    }

    #[test]
    fn mw3_a_file_goes_to_the_deepest_folder_containing_it() {
        let open = windows(&[
            ("window-3", Some("/x")),
            ("main", Some("/a")),
            ("window-2", Some("/a/inner")),
        ]);
        assert_eq!(
            route(&open, &file("/a/inner/f")).as_deref(),
            Some("window-2")
        );
        assert_eq!(route(&open, &file("/a/f")).as_deref(), Some("main"));
        // 含むフォルダーがなければ、最後に使ったウィンドウ
        assert_eq!(route(&open, &file("/other/f")).as_deref(), Some("window-3"));
    }

    #[test]
    fn mw3_a_launch_without_paths_opens_a_new_window_unless_one_is_blank() {
        let none = OpenRequest::default();
        assert_eq!(route(&windows(&[("main", Some("/a"))]), &none), None);
        let blank = windows(&[("main", Some("/a")), ("window-2", None)]);
        assert_eq!(route(&blank, &none).as_deref(), Some("window-2"));
    }

    #[test]
    fn mw3_the_folder_already_open_in_the_window_is_not_opened_again() {
        let open = Path::new("/a");
        let mut request = folder("/a");
        request.files = file("/a/f").files;
        let rest = without_open_folder(request, Some(open));
        assert_eq!(rest, file("/a/f"));
        assert!(without_open_folder(folder("/a"), Some(open)).is_empty());
        assert_eq!(without_open_folder(folder("/b"), Some(open)), folder("/b"));
        assert_eq!(without_open_folder(folder("/a"), None), folder("/a"));
    }

    #[test]
    fn mw1_each_window_has_its_own_state() {
        let all = Workspaces::default();
        let first = all.insert(MAIN_WINDOW);
        let label = all.next_label();
        let second = all.insert(&label);
        assert_ne!(label, MAIN_WINDOW);
        *first.root.lock().unwrap() = Some("/a".into());
        *second.root.lock().unwrap() = Some("/b".into());
        first.terminals.set_enter_allowed("one", true);
        assert!(!second.terminals.is_enter_allowed("one"));
        assert_eq!(
            all.other_window_with(Path::new("/a"), &label).as_deref(),
            Some(MAIN_WINDOW)
        );
        assert_eq!(all.other_window_with(Path::new("/a"), MAIN_WINDOW), None);
        all.set_control_enabled(false);
        assert!(!first.terminals.is_enabled() && !second.terminals.is_enabled());
        assert!(!all.insert("window-9").terminals.is_enabled());
    }

    #[cfg(unix)]
    #[test]
    fn mw1_a_window_cannot_reach_another_windows_terminal() {
        let all = Workspaces::default();
        let first = all.insert(MAIN_WINDOW);
        let second = all.insert("window-2");
        let directory = tempfile::tempdir().unwrap();
        first
            .ptys
            .create(
                "one".into(),
                directory.path(),
                80,
                24,
                None,
                crate::core::pty_manager::PtyLaunch::DefaultShell,
                |_| true,
            )
            .unwrap();
        assert!(first.ptys.has_session("one"));
        assert!(!second.ptys.has_session("one"));
        assert!(second.ptys.write("one", "x").is_err());
        assert!(second.ptys.kill("one").is_err() || first.ptys.has_session("one"));
        // 一方を終了しても、他方の端末は残る
        second.shutdown();
        assert!(first.ptys.has_session("one"));
        first.shutdown();
    }

    #[test]
    fn se1_the_session_lists_open_folders_until_exit_begins() {
        let all = Workspaces::default();
        let first = all.insert(MAIN_WINDOW);
        all.insert("window-2");
        let third = all.insert("window-3");
        *first.root.lock().unwrap() = Some("/a".into());
        *third.root.lock().unwrap() = Some("/c".into());
        all.focus("window-3");
        let session = all.session(|_| None).unwrap();
        let folders: Vec<_> = session.windows.iter().map(|w| w.folder.clone()).collect();
        // フォルダーを開いていないウィンドウは含めず、最後に使った順
        assert_eq!(folders, [PathBuf::from("/c"), PathBuf::from("/a")]);
        assert!(session.restore);
        all.set_restore(false);
        assert!(!all.session(|_| None).unwrap().restore);
        all.set_exiting();
        assert_eq!(all.session(|_| None), None);
    }

    #[test]
    fn mw4_quit_asks_every_window_and_stops_when_one_refuses() {
        let all = Workspaces::default();
        all.insert(MAIN_WINDOW);
        all.insert("window-2");
        assert_eq!(all.accept_quit(MAIN_WINDOW), None);
        assert_eq!(all.begin_quit().as_deref(), Some(MAIN_WINDOW));
        assert_eq!(
            all.accept_quit(MAIN_WINDOW),
            Some(Some("window-2".to_owned()))
        );
        all.cancel_quit();
        assert_eq!(all.accept_quit("window-2"), None);
        all.begin_quit();
        all.accept_quit(MAIN_WINDOW);
        assert_eq!(all.accept_quit("window-2"), Some(None));
    }
}
