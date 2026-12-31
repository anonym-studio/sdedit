//! ウィンドウの中身。端末をドックに並べ、分割、タブ、最大化、フォーカスの移動を扱う（LY1）。

use crate::i18n::tr;
use crate::theme;
use crate::trf;
use std::collections::HashMap;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{
    actions, div, px, rgb, App, Bounds, ClickEvent, Context, Entity, EntityId, EventEmitter,
    FocusHandle, Focusable, Global, PathPromptOptions, Pixels, PromptLevel, SharedString, Window,
};
use gpui_kit::component::dock::{
    register_panel, BasePanel, BasePanelView, DockArea, DockAreaState, DockPlacement, DockSkin,
    InsertTarget, NodeId, PaneRef, Panel, PanelEvent, PanelHandle, PanelId, PanelState, PanelStyle,
};
use gpui_kit::component::Placement;
use notify::RecommendedWatcher;
use sdedit_control::Direction;
use sdedit_core::{
    control_server::ControlServer,
    file_watcher::{self, Notice},
    i18n,
    paths::canonicalize,
    pty_manager::{PtyLaunch, PtyManager},
    terminal_control::{generate_session_id, TerminalControl},
    usage::{Host, Usage},
};

use crate::agent_view::{CommentsView, SendDialog};
use crate::agents_view::{AgentsEvent, AgentsView};
use crate::color::Color;
use crate::compare_view::CompareView;
use crate::control::{Command, Handler};
use crate::diff_view::DiffView;
use crate::editor::EditorTab;
use crate::explorer::{Explorer, ExplorerEvent, FileOp};
use crate::git_panel::GitPanel;
use crate::git_view::GitView;
use crate::history::{History, Location};
use crate::history_view::{HistoryView, Subject};
use crate::language::Languages;
use crate::language_view::{LanguageView, Mode as LanguageMode};
use crate::layout::{self, Saved, SavedTerminal, Store, EDITOR_PANEL, TERMINAL_PANEL};
use crate::layout::{SavedGroup, SavedLayout};
use crate::palette::Palette;
use crate::preview_view::{self, PreviewEvent, PreviewView};
use crate::quick_open::QuickOpen;
use crate::search_view::SearchView;
use crate::settings::AgentSetting;
use crate::settings_view::SettingsView;
use crate::shortcuts_view::ShortcutsView;
use crate::status::{Activity, Event, State};
use crate::tab_close::CloseThisTab;
use crate::terminal::{Signal, TerminalEvent, TerminalView};
use crate::terminal_list::{ListEvent, Row, TerminalList};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use tab_groups::TabGroup;

mod agent_actions;
mod app_actions;
mod chrome;
pub(crate) use chrome::app_mark;
mod editing;
mod editor_actions;
mod git_actions;
mod language_actions;
mod searching;
mod source_control;
mod tab_groups;
mod tools;

const SIDEBAR_WIDTH: f32 = 240.;
/// 前面のプロセスを調べる間隔。
const FOREGROUND_INTERVAL: Duration = Duration::from_millis(500);
/// 待ち受けポートを調べる間隔。外部コマンドを使うため、画面の処理とは別に実行する。
const PORT_INTERVAL: Duration = Duration::from_secs(5);

actions!(
    terminal,
    [
        NewTerminal,
        OpenSettings,
        ShowTerminals,
        ShowAgents,
        NewGroup,
        SwitchGroup,
        SelectGroup1,
        SelectGroup2,
        SelectGroup3,
        SelectGroup4,
        SelectGroup5,
        SelectGroup6,
        SelectGroup7,
        SelectGroup8,
        SelectGroup9,
        ToggleWordWrap,
        EditorZoomIn,
        EditorZoomOut,
        EditorZoomReset,
        NewFile,
        SaveAs,
        SaveAll,
        DuplicateLine,
        RevertChange,
        ShowPreview,
        ShowPreviewTab,
        ShowProblems,
        FindReferences,
        GoToSymbol,
        FormatDocument,
        AddComment,
        ShowComments,
        SendSelection,
        SendProblems,
        ShowPalette,
        ShowShortcuts,
        ShowAbout,
        InstallCommand,
        ImportData,
        ShowLog,
        ShowFileHistory,
        ShowBlame,
        ShowBlameList,
        GoToLine,
        NextGroup,
        PreviousGroup,
        MoveToNextGroup,
        RenameGroup,
        CloseGroup,
        NewWindow,
        OpenFolder,
        CloseWindow,
        NavigateBack,
        NavigateForward,
        ReopenClosed,
        TogglePin,
        Quit,
        Save,
        ToggleSidebar,
        QuickOpenFile,
        SearchFolder,
        ShowExplorer,
        ShowGit,
        SplitLeft,
        SplitRight,
        SplitUp,
        SplitDown,
        CloseTab,
        ToggleEnter,
        RenameTerminal,
        NextNotification,
        MoveLeft,
        MoveRight,
        MoveUp,
        MoveDown,
        NextPane,
        PreviousPane,
        NextTab,
        PreviousTab
    ]
);

/// 配置を読み込む間、用意した端末をドックに渡すための置き場。
#[derive(Default)]
struct Restoring(HashMap<String, Arc<dyn BasePanelView>>);

impl Global for Restoring {}

/// ドックの1枚分。
pub struct TerminalTab {
    /// 利用者が付けた名前。
    custom: Option<String>,
    color: Option<Color>,
    /// 前面のプロセスの名前。
    process: String,
    ports: Vec<u16>,
    /// 前面のエージェントの使用量。
    usage: Vec<crate::usage::Item>,
    /// 作業ディレクトリのブランチと Worktree の名前。フォルダーを信頼している場合だけ調べる。
    branch: Option<String>,
    /// 見ていない間に届いた通知がある。
    unread: bool,
    /// 今の状態になった時刻（起動からのミリ秒）。
    since: u64,
    activity: Activity,
    id: String,
    /// 今の作業ディレクトリ。配置と一緒に保存する。
    cwd: PathBuf,
    pty: PtyManager,
    view: Entity<TerminalView>,
}

impl EventEmitter<PanelEvent> for TerminalTab {}

impl Focusable for TerminalTab {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.view.read(cx).focus_handle(cx)
    }
}

impl Render for TerminalTab {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.view.clone())
    }
}

impl BasePanel for TerminalTab {
    fn panel_name(&self) -> &'static str {
        TERMINAL_PANEL
    }

    fn dump(&self, _: &App) -> PanelState {
        SavedTerminal {
            key: self.id.clone(),
            title: self.custom.clone(),
            color: self.color,
            cwd: self.cwd.clone(),
        }
        .state()
    }

    // ドックの × は確認を通さないため使わない（見出しの × は `tab_close`）。
    fn closable(&self, _: &App) -> bool {
        false
    }

    fn on_removed(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let (pty, id) = (self.pty.clone(), self.id.clone());
        // 終了の猶予を待つため、画面の処理とは別に実行する。
        cx.background_spawn(async move {
            let _ = pty.kill(&id);
        })
        .detach();
    }
}

impl TerminalTab {
    /// `name` があればその名前、なければプロセスとフォルダーの名前。
    fn label(&self) -> String {
        if let Some(custom) = &self.custom {
            return custom.clone();
        }
        let process = if self.process.is_empty() {
            "Terminal"
        } else {
            &self.process
        };
        match self.cwd.file_name() {
            Some(folder) => format!("{process} · {}", folder.to_string_lossy()),
            None => process.to_owned(),
        }
    }

    /// 端末の上の帯に出す内容。
    fn info(&self) -> crate::terminal::header::Info {
        crate::terminal::header::Info {
            state: Some(self.activity.state),
            reason: self.activity.reason.to_string(),
            usage: self.usage.clone(),
            branch: self.branch.clone(),
            ports: self.ports.clone(),
        }
    }
}

impl Panel for TerminalTab {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = cx.entity_id();
        let title = {
            div()
                .flex()
                .gap_1()
                .when_some(self.color, |title, color| {
                    title.child(div().text_color(rgb(color.rgb())).child("●"))
                })
                .child(format!(
                    "{} · {}",
                    self.label(),
                    self.activity.state.label()
                ))
                .when(self.unread, |title| {
                    let color = match self.activity.state {
                        State::Error => 0xf87171,
                        State::Completed => 0xa9d9b3,
                        _ => 0xefcb96,
                    };
                    title.child(div().text_color(rgb(color)).child("◆"))
                })
        };
        crate::tab_close::title(id, title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

/// ウィンドウが前面にない間の OS の通知（今の版と同じ文面）。端末の出力は含めない。
/// エディタの文字の大きさを1段階変える。`None` は既定に戻す。
fn zoom_editor(step: Option<i32>, cx: &mut App) {
    crate::settings::update(cx, |settings| {
        let (min, max) = crate::settings::FONT_SIZES;
        settings.editor_font_size = match step {
            Some(step) => settings
                .editor_font_size
                .saturating_add_signed(step)
                .clamp(min, max),
            None => crate::settings::Settings::default().editor_font_size,
        };
    });
}

fn notify_in_background(state: State) {
    let body = match state {
        State::Completed => tr(
            "A terminal command completed.",
            "端末のコマンドが完了しました。",
        ),
        State::Error => tr(
            "A terminal command ended with an error.",
            "端末のコマンドがエラーで終了しました。",
        ),
        _ => tr(
            "A terminal requested your attention.",
            "端末が確認を求めています。",
        ),
    };
    // テストでは、利用者の通知を出さない。
    if cfg!(test) {
        return;
    }
    crate::notify::send(body);
}

/// 使用量の収集。開いているフォルダーの中の実行ファイルは使わない。
fn collect_usage(folder: Option<PathBuf>) -> Usage {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    Usage::new(Host {
        home,
        codex_home: std::env::var_os("CODEX_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute()),
        search_path: sdedit_core::pty_manager::program_search_path,
        roots: Box::new(move || folder.clone().into_iter().collect()),
        visible: Box::new(|| true),
        // 値はウィンドウが間隔を置いて読む。
        changed: Box::new(|_| {}),
    })
}

/// 開く端末の指定。
struct Open {
    target: Option<PanelId>,
    split: Option<Placement>,
    id: String,
    cwd: PathBuf,
    launch: PtyLaunch,
}

pub struct Workspace {
    folder: Option<PathBuf>,
    pty: PtyManager,
    area: Entity<DockArea>,
    /// タブグループ。`area` は表示中のグループのドック。
    sets: Vec<TabGroup>,
    set: usize,
    renaming: Option<(usize, Entity<InputState>)>,
    tabs: Vec<Entity<TerminalTab>>,
    editors: Vec<Entity<EditorTab>>,
    explorer: Option<Entity<Explorer>>,
    search: Option<Entity<SearchView>>,
    /// 変更の一覧。ステータスバーに出すため、タブを開く前に作る。
    git: Option<Entity<GitView>>,
    /// 「Git の変更」のタブと、その中の差分。
    git_panel: Option<Entity<GitPanel>>,
    diff: Option<Entity<DiffView>>,
    settings_tab: Option<Entity<SettingsView>>,
    terminal_list: Option<Entity<TerminalList>>,
    /// 開いている道具のタブ。
    tools: Vec<tools::Tool>,
    agents: Option<Entity<AgentsView>>,
    compare: Option<Entity<CompareView>>,
    history_view: Option<Entity<HistoryView>>,
    preview_view: Option<Entity<PreviewView>>,
    /// 直前にフォーカスがあったタブ。
    last_focused: Option<PanelId>,
    language_view: Option<Entity<LanguageView>>,
    languages: Option<Languages>,
    comments_view: Option<Entity<CommentsView>>,
    send_dialog: Option<Entity<SendDialog>>,
    last_sent: Option<EntityId>,
    /// コマンドラインで指定した、まだないファイル。
    intended: std::collections::HashSet<PathBuf>,
    palette: Option<(Entity<Palette>, Option<FocusHandle>)>,
    about: Option<(Entity<crate::about::AboutView>, Option<FocusHandle>)>,
    /// 一覧に出しているシンボルの位置。
    symbols: Vec<lsp_types::Position>,
    shortcuts_view: Option<Entity<ShortcutsView>>,
    line_prompt: Option<Entity<InputState>>,
    history: History,
    /// このウィンドウの位置と大きさ。終了時に記録する。
    pub bounds: Bounds<Pixels>,
    /// エージェントの使用量の収集。
    usage: Arc<Usage>,
    usage_snapshot: serde_json::Value,
    /// 実行中の端末があっても終了すると、利用者が答えた。
    quit_confirmed: bool,
    /// 表示中のクイックオープンと、閉じた時に戻すフォーカス。
    quick_open: Option<(Entity<QuickOpen>, Option<FocusHandle>)>,
    /// 最近開いたファイル（新しい順）。起動している間だけ持つ。
    recent: Vec<PathBuf>,
    /// ごみ箱への移動。テストでは、利用者のごみ箱を使わないように差し替える。
    trash: fn(&std::path::Path, &std::path::Path) -> Result<(), String>,
    sidebar: bool,
    /// フォルダーの監視。ウィンドウと一緒に止まる。
    watcher: Option<RecommendedWatcher>,
    focus: FocusHandle,
    control: Arc<TerminalControl>,
    /// `wsctl` の待ち受け。ウィンドウと一緒に閉じる。
    server: Option<ControlServer>,
    started: Instant,
    store: Option<Store>,
    /// 最後に保存した配置。変わった時だけ書き込む。
    saved: Option<SavedLayout>,
}

impl Workspace {
    pub fn new(
        folder: Option<PathBuf>,
        pty: PtyManager,
        store: Option<Store>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let first_group = tab_groups::new_group(&[], window, cx);
        let area = first_group.area.clone();
        let folder = folder.map(|folder| canonicalize(&folder).unwrap_or(folder));
        let control: Arc<TerminalControl> = Arc::default();
        let (commands, received) = async_channel::unbounded();
        let usage = Arc::new(collect_usage(folder.clone()));
        let server = folder.as_ref().and_then(|root| {
            let handler = Handler {
                pty: pty.clone(),
                control: control.clone(),
                root: root.clone(),
                commands,
                usage: usage.clone(),
            };
            ControlServer::start(move |request, peer| handler.handle(request, peer))
                .map_err(|error| eprintln!("start the control server: {error}"))
                .ok()
        });
        cx.spawn_in(window, async move |workspace, cx| {
            while let Ok(command) = received.recv().await {
                let applied = workspace.update_in(cx, |workspace, window, cx| {
                    workspace.apply(command, window, cx)
                });
                if applied.is_err() {
                    break;
                }
            }
        })
        .detach();
        cx.spawn_in(window, async move |workspace, cx| loop {
            cx.background_executor().timer(FOREGROUND_INTERVAL).await;
            if workspace
                .update_in(cx, |workspace, window, cx| workspace.watch(window, cx))
                .is_err()
            {
                break;
            }
        })
        .detach();
        cx.spawn(async move |workspace, cx| loop {
            cx.background_executor().timer(PORT_INTERVAL).await;
            let Ok((pty, sessions, root)) = workspace.read_with(cx, |workspace, cx| {
                let sessions: Vec<_> = workspace
                    .tabs
                    .iter()
                    .map(|tab| (tab.read(cx).id.clone(), tab.read(cx).cwd.clone()))
                    .collect();
                // 信頼していないフォルダーでは、`git` を実行しない。
                let root = workspace
                    .git
                    .as_ref()
                    .filter(|git| git.read(cx).trusted)
                    .and_then(|_| workspace.folder.clone());
                (workspace.pty.clone(), sessions, root)
            }) else {
                break;
            };
            let found = cx
                .background_spawn(async move {
                    sessions
                        .into_iter()
                        .filter_map(|(session, cwd)| {
                            let metadata = pty.metadata(&session, true).ok()?;
                            let branch = root
                                .as_ref()
                                .filter(|root| cwd.starts_with(root))
                                .and_then(|_| match sdedit_core::git::worktree(&cwd) {
                                    (Some(branch), Some(name)) => {
                                        Some(format!("{branch} · {name}"))
                                    }
                                    (branch, name) => branch.or(name),
                                });
                            Some((session, metadata.ports.unwrap_or_default(), branch))
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            let updated = workspace.update(cx, |workspace, cx| {
                for (session, ports, branch) in found {
                    if let Some(tab) = workspace.tab(&session, cx) {
                        tab.update(cx, |tab, _| (tab.ports, tab.branch) = (ports, branch));
                        workspace.refresh(&session, cx);
                    }
                }
            });
            if updated.is_err() {
                break;
            }
        })
        .detach();
        let mut workspace = Self {
            folder,
            pty,
            area,
            sets: vec![first_group],
            set: 0,
            renaming: None,
            tabs: Vec::new(),
            editors: Vec::new(),
            explorer: None,
            search: None,
            git: None,
            git_panel: None,
            diff: None,
            settings_tab: None,
            terminal_list: None,
            tools: Vec::new(),
            quit_confirmed: false,
            agents: None,
            compare: None,
            history_view: None,
            preview_view: None,
            last_focused: None,
            language_view: None,
            languages: None,
            comments_view: None,
            send_dialog: None,
            last_sent: None,
            intended: Default::default(),
            palette: None,
            about: None,
            symbols: Vec::new(),
            shortcuts_view: None,
            line_prompt: None,
            history: History::default(),
            bounds: window.bounds(),
            usage,
            usage_snapshot: serde_json::Value::Null,
            quick_open: None,
            recent: Vec::new(),
            trash: sdedit_core::files::move_to_trash,
            sidebar: true,
            watcher: None,
            focus: cx.focus_handle(),
            control,
            server,
            started: Instant::now(),
            store,
            saved: None,
        };
        if let (Some(store), Some(folder)) = (&workspace.store, &workspace.folder) {
            workspace.recent = store.recent_files(folder);
        }
        window.focus(&workspace.focus, cx);
        workspace
            .control
            .set_enabled(crate::settings::get(cx).terminal_control_enabled);
        workspace.configure_usage(&crate::settings::get(cx));
        crate::settings::observe(cx, window, Workspace::apply_settings).detach();
        workspace.watch_folder(window, cx);
        let restored = workspace.restore(window, cx);
        workspace.reopen_drafts(window, cx);
        if !restored && workspace.editors.is_empty() {
            workspace.open(None, window, cx);
        }
        cx.on_app_quit(|workspace, cx| {
            workspace.usage.shutdown();
            workspace.back_up(cx);
            workspace.save(cx);
            async {}
        })
        .detach();
        let this = cx.weak_entity();
        cx.observe_window_bounds(window, |workspace, window, _| {
            workspace.bounds = window.bounds()
        })
        .detach();
        window.on_window_should_close(cx, move |window, cx| {
            crate::app::remember_session(cx);
            this.update(cx, |workspace, cx| workspace.may_close(window, cx))
                .unwrap_or(true)
        });
        workspace
    }

    /// 開始画面の操作。フォルダーの選択と、最近開いたフォルダー。
    fn start_actions(cx: &mut Context<Self>) -> impl IntoElement {
        let row = |id: SharedString, label: SharedString| {
            div()
                .id(id)
                .px_3()
                .py_1()
                .rounded(px(5.))
                .hover(|style| style.bg(rgb(theme::raised())))
                .child(label)
        };
        let recent = crate::app::recent_folders(cx)
            .into_iter()
            .filter(|folder| folder.is_dir())
            .map(|folder| {
                let label: SharedString = folder.display().to_string().into();
                let forgotten = folder.clone();
                let remove = div()
                    .id(SharedString::from(format!("forget-{label}")))
                    .px_1()
                    .text_color(rgb(theme::muted()))
                    .hover(|style| style.text_color(rgb(theme::text())))
                    .child("×")
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.stop_propagation();
                        crate::app::forget_folder(&forgotten, cx);
                        cx.notify();
                    }));
                row(label.clone(), label)
                    .flex()
                    .gap_2()
                    .text_color(rgb(theme::muted()))
                    .on_click(cx.listener(move |workspace, _, window, cx| {
                        workspace.open_in_place(folder.clone(), window, cx)
                    }))
                    .child(remove)
            })
            .collect::<Vec<_>>();
        div()
            .flex()
            .flex_col()
            .items_center()
            .child(
                row(
                    "open-folder".into(),
                    tr("Open Folder…", "フォルダーを開く…").into(),
                )
                .border_1()
                .border_color(rgb(theme::line()))
                .on_click(cx.listener(|this, _, window, cx| this.choose_folder(window, cx))),
            )
            .children(recent)
    }

    /// フォルダーを新しいウィンドウで開く。何も開いていないウィンドウは閉じる。
    fn open_in_place(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let empty = self.folder.is_none();
        let handle = window.window_handle();
        cx.defer(move |cx| {
            let opened = crate::app::spawn_window(Some(folder), Vec::new(), None, cx);
            cx.spawn(async move |cx| {
                // 先に閉じるとウィンドウがなくなり、アプリが終了する。
                if opened.await && empty {
                    let _ = handle.update(cx, |_, window, _| window.remove_window());
                }
            })
            .detach();
        });
    }

    fn choose_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });
        cx.spawn_in(window, async move |workspace, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                return;
            };
            if let Some(folder) = paths.into_iter().next() {
                let _ = workspace.update_in(cx, |workspace, window, cx| {
                    workspace.open_in_place(folder, window, cx)
                });
            }
        })
        .detach();
    }

    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    pub fn open_path(
        &mut self,
        path: &Path,
        position: Option<(u32, u32)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !path.exists() {
            self.new_file_at(path, window, cx);
            return;
        }
        self.open_file(path, position, window, cx);
    }

    /// ウィンドウを閉じた後に、このウィンドウの端末を終える。
    pub fn end(&mut self) {
        self.usage.shutdown();
        if let Some(languages) = &self.languages {
            languages.servers.shutdown();
        }
        self.pty.kill_all();
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = self
            .settings_tab
            .get_or_insert_with(|| cx.new(|cx| SettingsView::new(window, cx)))
            .clone();
        self.open_tool(tools::SETTINGS, view, window, cx);
    }

    fn configure_usage(&self, settings: &crate::settings::Settings) {
        let value = serde_json::to_value(&settings.usage).unwrap_or_default();
        match serde_json::from_value(value) {
            Ok(settings) => self.usage.configure(settings),
            Err(error) => eprintln!("configure the usage: {error}"),
        }
    }

    /// 値が変わっていれば、表示に反映する。
    fn update_usage(&mut self, cx: &mut Context<Self>) {
        let snapshot = serde_json::to_value(self.usage.snapshot()).unwrap_or_default();
        if snapshot == self.usage_snapshot {
            return;
        }
        self.usage_snapshot = snapshot.clone();
        if let Some(view) = &self.agents {
            view.update(cx, |view, cx| view.show(snapshot, cx));
        }
        for tab in &self.tabs {
            let id = tab.read(cx).id.clone();
            self.refresh_usage(&id, cx);
        }
        cx.notify();
    }

    /// 端末の見出しに出す使用量。
    fn refresh_usage(&self, session: &str, cx: &mut Context<Self>) {
        let Some(tab) = self.tab(session, cx) else {
            return;
        };
        let settings = crate::settings::get(cx);
        let usage = self
            .usage_agent(tab.read(cx), &settings, |setting| setting.terminal)
            .map(|agent| crate::usage::items(&self.usage_snapshot, agent, crate::usage::now()))
            .unwrap_or_default();
        tab.update(cx, |tab, _| tab.usage = usage);
    }

    /// 端末の前面がエージェントで、表示する設定なら、その名前。
    fn usage_agent(
        &self,
        tab: &TerminalTab,
        settings: &crate::settings::Settings,
        shown: fn(&AgentSetting) -> bool,
    ) -> Option<&'static str> {
        let agent = crate::usage::agent_for_process(&tab.process)?;
        let setting = match agent {
            "claude" => &settings.usage.claude,
            "codex" => &settings.usage.codex,
            _ => &settings.usage.antigravity,
        };
        (setting.enabled && shown(setting)).then_some(agent)
    }

    /// `usage_agent` の使用量を1行にする。
    fn usage_line(
        &self,
        tab: &TerminalTab,
        settings: &crate::settings::Settings,
        shown: fn(&AgentSetting) -> bool,
    ) -> Option<String> {
        let agent = self.usage_agent(tab, settings, shown)?;
        crate::usage::line(&self.usage_snapshot, agent, crate::usage::now())
    }

    fn open_agents(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.folder.clone() else {
            return;
        };
        let view = match &self.agents {
            Some(view) => view.clone(),
            None => {
                let home = std::env::var_os("HOME").map(PathBuf::from);
                let snapshot = self.usage_snapshot.clone();
                let view = cx.new(|cx| {
                    let mut view = AgentsView::new(root, home, cx);
                    view.show(snapshot, cx);
                    view
                });
                cx.subscribe(&view, |workspace, _, AgentsEvent::Refresh, _| {
                    workspace.usage.refresh()
                })
                .detach();
                self.agents = Some(view.clone());
                view
            }
        };
        self.open_tool(tools::AGENTS, view, window, cx);
    }

    fn open_terminal_list(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = match &self.terminal_list {
            Some(view) => view.clone(),
            None => {
                let view = cx.new(TerminalList::new);
                cx.subscribe_in(
                    &view,
                    window,
                    |workspace, _, ListEvent::Select(session), window, cx| {
                        if let Some(tab) = workspace.tab(session, cx) {
                            let id = PanelId::from(tab.entity_id());
                            workspace.focus_panel(id, window, cx);
                            workspace.acknowledge(id, cx);
                        }
                    },
                )
                .detach();
                self.terminal_list = Some(view.clone());
                view
            }
        };
        self.update_terminal_list(cx);
        self.open_tool(tools::TERMINALS, view, window, cx);
    }

    fn update_terminal_list(&mut self, cx: &mut Context<Self>) {
        let Some(view) = self.terminal_list.clone() else {
            return;
        };
        let rows = self
            .tabs
            .iter()
            .map(|tab| {
                let tab = tab.read(cx);
                Row {
                    session: tab.id.clone(),
                    title: tab.label(),
                    state: tab.activity.state.label(),
                    reason: tab.activity.reason.clone(),
                    cwd: tab.cwd.to_string_lossy().into_owned(),
                    branch: tab.branch.clone(),
                    ports: tab.ports.clone(),
                    unread: tab.unread,
                }
            })
            .collect();
        view.update(cx, |view, cx| view.show(rows, cx));
    }

    /// 設定の変更を、開いている画面に反映する。
    fn apply_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = crate::settings::get(cx);
        self.control.set_enabled(settings.terminal_control_enabled);
        self.configure_usage(&settings);
        if let Some(languages) = &self.languages {
            languages.configure(&settings.language_servers);
        }
        crate::theme::apply(&settings, Some(window), cx);
        crate::set_menus(cx);
        crate::commands::apply(settings.terminal_pane_shortcuts, cx);
        for tab in self.tabs.clone() {
            let view = tab.read(cx).view.clone();
            view.update(cx, |view, cx| view.apply(&settings, cx));
        }
        for editor in self.editors.clone() {
            editor.update(cx, |editor, cx| editor.apply(window, cx));
        }
        cx.notify();
    }

    /// 保存した配置があれば、端末を開き直して並べる。
    fn restore(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let (Some(store), Some(folder)) = (&self.store, self.folder.clone()) else {
            return false;
        };
        let Some(saved) = store.load(&folder) else {
            return false;
        };
        for (index, group) in saved.groups.into_iter().enumerate() {
            if index > 0 {
                let added = tab_groups::new_group(&self.sets, window, cx);
                self.sets.push(added);
            }
            if !group.name.is_empty() {
                self.sets[index].name = group.name;
            }
            self.restore_group(index, group.state, &folder, window, cx);
        }
        let active = saved.active.min(self.sets.len() - 1);
        self.show_group(active, window, cx);
        !self.tabs.is_empty() || !self.editors.is_empty()
    }

    fn restore_group(
        &mut self,
        index: usize,
        mut state: DockAreaState,
        folder: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut panels = HashMap::new();
        for saved in layout::panels(&state.center) {
            match saved {
                Saved::Terminal(saved) => {
                    // 消えたフォルダーや、ワークスペースの外は、ルートで開く。
                    let cwd = if saved.cwd.starts_with(folder) && saved.cwd.is_dir() {
                        saved.cwd.clone()
                    } else {
                        folder.to_path_buf()
                    };
                    let id = generate_session_id();
                    let launch = PtyLaunch::DefaultShell;
                    if let Some(tab) = self.spawn(id.clone(), cwd, launch, window, cx) {
                        tab.update(cx, |tab, _| {
                            tab.custom = saved.title;
                            tab.color = saved.color;
                        });
                        self.refresh(&id, cx);
                        let panel: Arc<dyn BasePanelView> = Arc::new(PanelHandle::new(tab));
                        panels.insert(saved.key, panel);
                    }
                }
                Saved::Editor(saved) => {
                    // 開けなくなったファイルは戻さない。
                    if let Ok(tab) = self.create_editor(&saved.path, window, cx) {
                        tab.update(cx, |tab, _| tab.pinned = saved.pinned);
                        let panel: Arc<dyn BasePanelView> = Arc::new(PanelHandle::new(tab));
                        panels.insert(saved.key, panel);
                    }
                }
            }
        }
        let Some(center) = layout::prune(&state.center, &|key| panels.contains_key(key)) else {
            return;
        };
        state.center = center;
        cx.set_global(Restoring(panels));
        for name in [TERMINAL_PANEL, EDITOR_PANEL] {
            register_panel(cx, name, |context, _, cx| {
                let saved = Saved::read(context.state());
                saved
                    .and_then(|saved| cx.global_mut::<Restoring>().0.remove(saved.key()))
                    .expect("every panel in the pruned layout was prepared")
            });
        }
        let loaded = self.sets[index]
            .area
            .update(cx, |area, cx| area.load(state, window, cx));
        if let Err(error) = loaded {
            eprintln!("restore the layout: {error}");
        }
    }

    /// 配置が変わっていれば保存する。
    fn save(&mut self, cx: &mut Context<Self>) {
        let (Some(store), Some(folder)) = (&self.store, &self.folder) else {
            return;
        };
        let layout = SavedLayout {
            groups: self
                .sets
                .iter()
                .map(|group| SavedGroup {
                    name: group.name.clone(),
                    state: group.area.read(cx).dump(cx),
                })
                .collect(),
            active: self.set,
        };
        if self.saved.as_ref() == Some(&layout) {
            return;
        }
        match store.save(folder, &layout) {
            Ok(()) => self.saved = Some(layout),
            Err(error) => eprintln!("save the layout: {error}"),
        }
    }

    /// 端末を開く。`split` があれば、今の端末の横か下に分ける。なければ同じ場所のタブにする。
    fn open(&mut self, split: Option<Placement>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        let first = self.tabs.first().map(|tab| PanelId::from(tab.entity_id()));
        let request = Open {
            target: self.current(window, cx).or(first),
            split,
            id: generate_session_id(),
            cwd: folder,
            launch: PtyLaunch::DefaultShell,
        };
        self.open_terminal(request, window, cx);
    }

    fn open_terminal(&mut self, request: Open, window: &mut Window, cx: &mut Context<Self>) {
        let Open {
            target,
            split,
            id,
            cwd,
            launch,
        } = request;
        let target = target.and_then(|id| self.node_of(id, cx));
        let Some(tab) = self.spawn(id, cwd, launch, window, cx) else {
            return;
        };
        let panel: Arc<dyn BasePanelView> = Arc::new(PanelHandle::new(tab.clone()));
        let panel_id = PanelId::from(tab.entity_id());
        self.insert(panel, panel_id, target, split, window, cx);
    }

    /// パネルをドックに入れて、フォーカスを移す。
    fn insert(
        &mut self,
        panel: Arc<dyn BasePanelView>,
        panel_id: PanelId,
        target: Option<NodeId>,
        split: Option<Placement>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.area.update(cx, |area, cx| {
            // 最大化している間は、別のペインに開くと隠れる。
            if area.is_zoomed() && (split.is_some() || target != area.zoomed_group()) {
                area.set_zoomed_out(window, cx);
            }
            area.add_panel_view(panel, DockPlacement::Center, None, window, cx);
            match (target, split) {
                (Some(node), Some(placement)) => {
                    area.split_at(node, panel_id, placement, window, cx)
                }
                (Some(node), None) => area.move_panel(
                    panel_id,
                    InsertTarget::Tabs {
                        node,
                        ix: None,
                        activate: true,
                    },
                    window,
                    cx,
                ),
                (None, _) => {}
            }
        });
        self.focus_panel(panel_id, window, cx);
        cx.notify();
    }

    /// 端末を起動して、タブを用意する。ドックには呼び出し側が入れる。
    fn spawn(
        &mut self,
        id: String,
        cwd: PathBuf,
        launch: PtyLaunch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<TerminalTab>> {
        let settings = crate::settings::get(cx);
        let launch = match launch {
            PtyLaunch::DefaultShell if !settings.shell_path.is_empty() => {
                PtyLaunch::Shell(settings.shell_path.clone())
            }
            other => other,
        };
        let socket = self
            .server
            .as_ref()
            .filter(|_| settings.terminal_control_enabled)
            .map(ControlServer::socket_path);
        let pty = self.pty.clone();
        let view = TerminalView::new(id.clone(), pty, &cwd, launch, socket, window, cx)
            .map_err(|error| eprintln!("start a terminal: {error}"))
            .ok()?;
        cx.subscribe_in(&view, window, {
            let id = id.clone();
            move |workspace, _, event: &TerminalEvent, window, cx| {
                if let TerminalEvent::Open(path, line, column) = event {
                    workspace.open_file(path, Some((*line, *column)), window, cx);
                    return;
                }
                workspace.observe(&id, event, cx);
                if matches!(event, TerminalEvent::Signal(_)) {
                    workspace.mark_unread(&id, window, cx);
                }
            }
        })
        .detach();
        let session = id.clone();
        let tab = cx.new(|_| TerminalTab {
            custom: None,
            color: None,
            process: String::new(),
            ports: Vec::new(),
            branch: None,
            usage: Vec::new(),
            unread: false,
            since: 0,
            activity: Activity::new("Terminal started"),
            id,
            cwd,
            pty: self.pty.clone(),
            view,
        });
        self.tabs.push(tab.clone());
        self.refresh(&session, cx);
        Some(tab)
    }

    fn tab(&self, session: &str, cx: &App) -> Option<Entity<TerminalTab>> {
        self.tabs
            .iter()
            .find(|tab| tab.read(cx).id == session)
            .cloned()
    }

    /// 状態の判定に出来事を渡し、表示と `wsctl` が返す状態を更新する。
    fn advance(&mut self, session: &str, event: Event, cx: &mut Context<Self>) {
        let now = self.started.elapsed().as_millis() as u64;
        let Some(tab) = self.tab(session, cx) else {
            return;
        };
        let changed = tab.update(cx, |tab, _| {
            let before = tab.activity.state;
            tab.activity.advance(event, now);
            (before != tab.activity.state).then(|| {
                tab.since = now;
                tab.activity.state
            })
        });
        if let Some(state) = changed {
            self.control.set_status(session, state.name());
        }
        self.refresh(session, cx);
    }

    /// 端末の名前と詳細の表示を更新する。変わった場合だけ描き直す。
    fn refresh(&mut self, session: &str, cx: &mut Context<Self>) {
        self.update_terminal_list(cx);
        let Some(tab) = self.tab(session, cx) else {
            return;
        };
        let (label, custom, info, cwd, view) = {
            let tab = tab.read(cx);
            (
                tab.label(),
                tab.custom.is_some(),
                tab.info(),
                tab.cwd.clone(),
                tab.view.clone(),
            )
        };
        self.control.set_title(session, &label, custom);
        view.update(cx, |view, cx| {
            view.cwd = cwd;
            if view.info != info {
                view.info = info;
                cx.notify();
            }
        });
        tab.update(cx, |_, cx| cx.notify());
        // タブの帯はドックが描くため、ドックにも描き直しを伝える。
        self.area.update(cx, |_, cx| cx.notify());
    }

    fn observe(&mut self, session: &str, event: &TerminalEvent, cx: &mut Context<Self>) {
        let event = match event {
            TerminalEvent::Rename(name) => {
                let name = name.trim();
                let custom = (!name.is_empty()).then(|| name.to_owned());
                if let Some(tab) = self.tab(session, cx) {
                    tab.update(cx, |tab, _| tab.custom = custom);
                    self.refresh(session, cx);
                }
                return;
            }
            TerminalEvent::Color(color) => {
                if let Some(tab) = self.tab(session, cx) {
                    tab.update(cx, |tab, _| tab.color = *color);
                    self.refresh(session, cx);
                }
                return;
            }
            TerminalEvent::Open(..) => return,
            TerminalEvent::Input => Event::Input,
            TerminalEvent::Signal(Signal::Bell) => {
                let ignored = self
                    .tab(session, cx)
                    .is_none_or(|tab| tab.read(cx).activity.ignores_bell());
                if ignored {
                    return;
                }
                Event::Signal(State::Waiting, "Terminal bell".into())
            }
            TerminalEvent::Signal(Signal::Notice(message)) => {
                Event::Signal(State::Waiting, message.clone())
            }
            TerminalEvent::Signal(Signal::Exit(code)) => Event::Signal(
                if *code == 0 {
                    State::Completed
                } else {
                    State::Error
                },
                format!("Command exited with code {code}"),
            ),
        };
        self.advance(session, event, cx);
    }

    /// 前面のプロセスを調べ、待ち時間の経過を確かめる。
    fn watch(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.update_usage(cx);
        // 表示してフォーカスのある端末の通知は、見たものとする。
        if window.is_window_active() {
            if let Some(current) = self.current(window, cx) {
                self.acknowledge(current, cx);
            }
        }
        for (session, foreground) in self.pty.foregrounds() {
            self.advance(&session, Event::Foreground(foreground), cx);
            self.advance(&session, Event::Tick, cx);
            self.follow_process(&session, cx);
        }
        self.back_up(cx);
        self.save(cx);
    }

    fn follow_process(&mut self, session: &str, cx: &mut Context<Self>) {
        let Ok(metadata) = self.pty.metadata(session, false) else {
            return;
        };
        let Some(tab) = self.tab(session, cx) else {
            return;
        };
        let changed = tab.update(cx, |tab, _| {
            let cwd = metadata.cwd.map(PathBuf::from).unwrap_or(tab.cwd.clone());
            let process = metadata.process.unwrap_or_default();
            let changed = cwd != tab.cwd || process != tab.process;
            (tab.cwd, tab.process) = (cwd, process);
            changed
        });
        if changed {
            self.refresh_usage(session, cx);
            self.refresh(session, cx);
        }
    }

    /// 通知のある端末へ移る。見ていない通知が先で、次に入力待ちと異常を待った順に回る。
    fn next_notification(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut waiting: Vec<_> = self
            .tabs
            .iter()
            .filter_map(|tab| {
                let id = PanelId::from(tab.entity_id());
                let tab = tab.read(cx);
                let state = tab.activity.state;
                (tab.unread || matches!(state, State::Waiting | State::Error))
                    .then(|| ((!tab.unread, state.priority(), tab.since), id))
            })
            .collect();
        waiting.sort_by_key(|(order, _)| *order);
        let current = self.current(window, cx);
        let at = waiting.iter().position(|(_, id)| Some(*id) == current);
        let next = at.map_or(0, |at| (at + 1) % waiting.len());
        if let Some((_, id)) = waiting.get(next) {
            self.focus_panel(*id, window, cx);
            self.acknowledge(*id, cx);
        }
    }

    fn acknowledge(&mut self, panel: PanelId, cx: &mut Context<Self>) {
        let tab = self
            .tabs
            .iter()
            .find(|tab| PanelId::from(tab.entity_id()) == panel)
            .cloned();
        if let Some(tab) = tab {
            if tab.read(cx).unread {
                let session = tab.update(cx, |tab, _| {
                    tab.unread = false;
                    tab.id.clone()
                });
                self.refresh(&session, cx);
            }
        }
    }

    /// 見ていない端末の通知に印を付ける。
    fn mark_unread(&mut self, session: &str, window: &Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tab(session, cx) else {
            return;
        };
        let seen = window.is_window_active()
            && self.current(window, cx) == Some(PanelId::from(tab.entity_id()));
        if !window.is_window_active() {
            notify_in_background(tab.read(cx).activity.state);
        }
        if !seen {
            tab.update(cx, |tab, _| tab.unread = true);
            self.refresh(session, cx);
        }
    }

    fn rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.current_tab(window, cx) else {
            return;
        };
        let (name, view) = {
            let tab = tab.read(cx);
            (tab.custom.clone().unwrap_or_default(), tab.view.clone())
        };
        view.update(cx, |view, cx| view.start_rename(name, cx));
    }

    fn current_tab(&self, window: &Window, cx: &App) -> Option<Entity<TerminalTab>> {
        let current = self.current(window, cx)?;
        self.tabs
            .iter()
            .find(|tab| PanelId::from(tab.entity_id()) == current)
            .cloned()
    }

    /// `wsctl` の要求による操作。
    fn apply(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        match command {
            Command::Split {
                pane,
                new_pane,
                direction,
                cwd,
                launch,
            } => {
                let Some(tab) = self.tab(&pane, cx) else {
                    return;
                };
                let placement = match direction {
                    Direction::Left => Placement::Left,
                    Direction::Right => Placement::Right,
                    Direction::Above => Placement::Top,
                    Direction::Below => Placement::Bottom,
                };
                let request = Open {
                    target: Some(PanelId::from(tab.entity_id())),
                    split: Some(placement),
                    id: new_pane,
                    cwd,
                    launch: launch.map_or(PtyLaunch::DefaultShell, PtyLaunch::Program),
                };
                self.open_terminal(request, window, cx);
            }
            Command::Notify {
                pane,
                state,
                message,
            } => {
                self.advance(&pane, Event::Signal(state, message), cx);
                self.mark_unread(&pane, window, cx);
            }
            Command::Open { path, line, column } => {
                self.open_file(&path, Some((line, column)), window, cx)
            }
            Command::Send { pane, text, enter } => {
                let Some(tab) = self.tab(&pane, cx) else {
                    return;
                };
                let view = tab.read(cx).view.clone();
                view.update(cx, |view, cx| {
                    view.insert(&text, cx);
                    if enter {
                        view.submit(cx);
                    }
                });
            }
        }
    }

    fn toggle_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.current_tab(window, cx) else {
            return;
        };
        let (session, view) = (tab.read(cx).id.clone(), tab.read(cx).view.clone());
        let allow = !self.control.is_enter_allowed(&session);
        self.control.set_enter_allowed(&session, allow);
        view.update(cx, |view, cx| {
            view.allow_enter = allow;
            cx.notify();
        });
    }

    /// 端末とエディタの、パネルIDとフォーカス。
    fn focus_handles(&self, cx: &App) -> Vec<(PanelId, FocusHandle)> {
        let terminals = self.tabs.iter().map(|tab| {
            let handle = Focusable::focus_handle(tab.read(cx), cx);
            (PanelId::from(tab.entity_id()), handle)
        });
        let editors = self.editors.iter().map(|tab| {
            let handle = Focusable::focus_handle(tab.read(cx), cx);
            (PanelId::from(tab.entity_id()), handle)
        });
        let tools = self.tools.iter().map(|tool| (tool.id, tool.focus.clone()));
        terminals.chain(editors).chain(tools).collect()
    }

    /// フォーカスのある端末かエディタ。
    fn current(&self, window: &Window, cx: &App) -> Option<PanelId> {
        self.focus_handles(cx)
            .into_iter()
            .find(|(_, handle)| handle.contains_focused(window, cx))
            .map(|(id, _)| id)
    }

    /// タブをドラッグで移すと、どこにもフォーカスがない状態になり、最大化などの
    /// 操作が届かなくなる。その場合は、直前のタブに戻す。入力欄などにある間は動かさない。
    fn keep_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(current) = self.current(window, cx) {
            self.last_focused = Some(current);
        } else if window.focused(cx).is_none() {
            cx.defer_in(window, |workspace, window, cx| {
                if window.focused(cx).is_some() {
                    return;
                }
                match workspace.last_focused {
                    Some(panel) if workspace.group_of(panel, cx).is_some() => {
                        workspace.focus_panel(panel, window, cx)
                    }
                    _ => workspace.focus_remaining(window, cx),
                }
            });
        }
    }

    fn node_of(&self, panel: PanelId, cx: &App) -> Option<NodeId> {
        self.area
            .read(cx)
            .layout(DockPlacement::Center)?
            .find_panel_node(panel)
    }

    /// 画面の並び順の、タブの集まり。それぞれの端末と、表示中の位置。
    fn groups(&self, cx: &App) -> Vec<(Vec<PanelId>, usize)> {
        let mut groups = Vec::new();
        if let Some(tree) = self.area.read(cx).layout(DockPlacement::Center) {
            tree.root().walk(&mut |node| {
                if let PaneRef::Tabs { panels, active_ix } = node.kind() {
                    if !panels.is_empty() {
                        groups.push((panels.to_vec(), active_ix));
                    }
                }
            });
        }
        groups
    }

    fn focus_panel(&mut self, panel: PanelId, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(index) = self.group_of(panel, cx).filter(|index| *index != self.set) {
            self.set = index;
            self.area = self.sets[index].area.clone();
            cx.notify();
        }
        self.area
            .update(cx, |area, cx| area.select_panel(panel, window, cx));
        let found = self
            .focus_handles(cx)
            .into_iter()
            .find(|(id, _)| *id == panel);
        if let Some((_, handle)) = found {
            window.focus(&handle, cx);
        }
    }

    /// 前後のペインか、同じペインの前後のタブにフォーカスを移す。
    fn step(&mut self, tabs: bool, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(current) = self.current(window, cx) else {
            return;
        };
        let groups = self.groups(cx);
        let Some(group) = groups
            .iter()
            .position(|(panels, _)| panels.contains(&current))
        else {
            return;
        };
        let next = |index: usize, len: usize| (index + if forward { 1 } else { len - 1 }) % len;
        let panel = if tabs {
            let panels = &groups[group].0;
            let index = panels.iter().position(|panel| *panel == current);
            panels[next(index.unwrap_or(0), panels.len())]
        } else {
            let (panels, active) = &groups[next(group, groups.len())];
            panels[*active]
        };
        self.focus_panel(panel, window, cx);
    }

    /// 今のタブを、同じペインの隣に分ける。タブが1つだけの場合は何もしない。
    fn split_off(&mut self, placement: Placement, window: &mut Window, cx: &mut Context<Self>) {
        let Some(current) = self.current(window, cx) else {
            return;
        };
        let alone = self
            .groups(cx)
            .iter()
            .any(|(panels, _)| panels.len() == 1 && panels[0] == current);
        let (false, Some(node)) = (alone, self.node_of(current, cx)) else {
            return;
        };
        self.area.update(cx, |area, cx| {
            area.split_at(node, current, placement, window, cx)
        });
        self.focus_panel(current, window, cx);
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(current) = self.current(window, cx) {
            self.close_panel(current, window, cx);
        }
    }

    /// 指定したタブを閉じる。未保存や実行中の場合は、確認する。
    fn close_panel(&mut self, current: PanelId, window: &mut Window, cx: &mut Context<Self>) {
        if self.close_tool(current, window, cx) {
            return;
        }
        if let Some(editor) = self.editor(current) {
            self.close_editor(editor, window, cx);
            return;
        }
        let Some(tab) = self
            .tabs
            .iter()
            .find(|tab| PanelId::from(tab.entity_id()) == current)
            .cloned()
        else {
            return;
        };
        // シェルがプロンプトで待っているだけなら、確認しない。
        let busy = self
            .pty
            .foreground(&tab.read(cx).id)
            .is_some_and(|foreground| !foreground.shell);
        if !busy {
            self.remove(tab, window, cx);
            return;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            i18n::confirm_terminal_close(!crate::i18n::english()),
            None,
            &[tr("Close", "閉じる"), tr("Cancel", "キャンセル")],
            cx,
        );
        cx.spawn_in(window, async move |workspace, cx| {
            if answer.await == Ok(0) {
                let _ = workspace.update_in(cx, |workspace, window, cx| {
                    workspace.remove(tab, window, cx)
                });
            }
        })
        .detach();
    }

    fn remove(&mut self, tab: Entity<TerminalTab>, window: &mut Window, cx: &mut Context<Self>) {
        self.control.remove_session(&tab.read(cx).id);
        self.tabs.retain(|held| *held != tab);
        self.area_of(PanelId::from(tab.entity_id()), cx)
            .update(cx, |area, cx| area.remove_panel(tab, window, cx));
        self.focus_remaining(window, cx);
    }

    fn focus_remaining(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // 残ったパネルのうち、表示中のものにフォーカスを移す。
        if self.current(window, cx).is_none() {
            match self.groups(cx).first() {
                Some((panels, active)) => self.focus_panel(panels[*active], window, cx),
                None => window.focus(&self.focus, cx),
            }
        }
        cx.notify();
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.keep_focus(window, cx);
        let base = div()
            .size_full()
            .track_focus(&self.focus)
            .key_context("Workspace")
            .on_action(cx.listener(|this, _: &NewTerminal, window, cx| this.open(None, window, cx)))
            .on_action(cx.listener(|this, _: &SplitRight, window, cx| {
                this.open(Some(Placement::Right), window, cx)
            }))
            .on_action(cx.listener(|this, _: &SplitLeft, window, cx| {
                this.open(Some(Placement::Left), window, cx)
            }))
            .on_action(cx.listener(|this, _: &SplitUp, window, cx| {
                this.open(Some(Placement::Top), window, cx)
            }))
            .on_action(cx.listener(|this, _: &SplitDown, window, cx| {
                this.open(Some(Placement::Bottom), window, cx)
            }))
            .on_action(cx.listener(|this, _: &CloseTab, window, cx| this.close(window, cx)))
            .on_action(cx.listener(|this, action: &CloseThisTab, window, cx| {
                this.close_panel(PanelId::from(action.0), window, cx)
            }))
            .on_action(cx.listener(|this, _: &Save, window, cx| this.save_current(window, cx)))
            .on_action(cx.listener(|this, _: &Quit, window, cx| {
                // アプリが管理していないウィンドウは、自身の確認だけをする。
                if crate::app::manages_windows(cx) {
                    cx.defer(crate::app::quit);
                } else if this.may_close(window, cx) {
                    cx.quit();
                }
            }))
            .on_action(cx.listener(|_, _: &NewWindow, _, cx| {
                cx.defer(|cx| crate::app::open_window(None, Vec::new(), None, cx))
            }))
            .on_action(
                cx.listener(|this, _: &OpenFolder, window, cx| this.choose_folder(window, cx)),
            )
            .on_action(cx.listener(|this, _: &CloseWindow, window, cx| {
                crate::app::remember_session(cx);
                if this.may_close(window, cx) {
                    window.remove_window();
                }
            }))
            .on_action(
                cx.listener(|this, _: &QuickOpenFile, window, cx| this.quick_open(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &SearchFolder, window, cx| this.show_search(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ShowExplorer, window, cx| this.show_explorer(window, cx)),
            )
            .on_action(cx.listener(|this, _: &ShowGit, window, cx| this.show_git(window, cx)))
            .on_action(
                cx.listener(|this, _: &OpenSettings, window, cx| this.open_settings(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &NavigateBack, window, cx| this.navigate(false, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &NavigateForward, window, cx| {
                    this.navigate(true, window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &ReopenClosed, window, cx| this.reopen_closed(window, cx)),
            )
            .on_action(cx.listener(|this, _: &TogglePin, window, cx| this.toggle_pin(window, cx)))
            .on_action(cx.listener(|this, _: &NewFile, window, cx| this.new_file(window, cx)))
            .on_action(cx.listener(|this, _: &SaveAll, window, cx| this.save_all(window, cx)))
            .on_action(cx.listener(|this, _: &SaveAs, window, cx| {
                if let Some(editor) = this.current_editor(window, cx) {
                    this.save_as(editor, false, window, cx);
                }
            }))
            .on_action(
                cx.listener(|this, _: &DuplicateLine, window, cx| this.duplicate_line(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ShowPalette, window, cx| this.show_palette(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ShowShortcuts, window, cx| this.show_shortcuts(window, cx)),
            )
            .on_action(cx.listener(|this, _: &ShowAbout, window, cx| this.show_about(window, cx)))
            .on_action(
                cx.listener(|this, _: &InstallCommand, window, cx| {
                    this.install_command(window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &ImportData, window, cx| this.import_data(window, cx)))
            .on_drop(
                cx.listener(|this, paths: &gpui::ExternalPaths, _, cx| {
                    this.open_dropped(paths, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &AddComment, window, cx| this.add_comment(window, cx)))
            .on_action(
                cx.listener(|this, _: &ShowComments, window, cx| this.show_comments(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &SendSelection, window, cx| this.send_selection(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &SendProblems, window, cx| this.send_problems(window, cx)),
            )
            .on_action(cx.listener(|this, _: &ShowProblems, window, cx| {
                this.show_language(LanguageMode::Problems, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &FindReferences, window, cx| {
                    this.find_references(window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &FormatDocument, window, cx| {
                    this.format_document(window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &ShowPreview, window, cx| {
                    this.show_markdown(true, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &ShowPreviewTab, window, cx| {
                this.show_markdown(false, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &RevertChange, window, cx| this.revert_change(window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ShowLog, window, cx| this.show_history(None, window, cx)),
            )
            .on_action(cx.listener(|this, _: &ShowFileHistory, window, cx| {
                this.show_history(Some(Subject::File), window, cx)
            }))
            .on_action(cx.listener(|this, _: &ShowBlame, window, cx| this.toggle_blame(window, cx)))
            .on_action(cx.listener(|this, _: &ShowBlameList, window, cx| {
                this.show_history(Some(Subject::Blame), window, cx)
            }))
            .on_action(cx.listener(|this, _: &GoToLine, window, cx| this.ask_line(window, cx)))
            .on_action(cx.listener(|this, _: &NewGroup, window, cx| this.add_group(window, cx)))
            .on_action(
                cx.listener(|this, _: &GoToSymbol, window, cx| this.go_to_symbol(window, cx)),
            )
            .on_action(cx.listener(|this, _: &SwitchGroup, window, cx| this.pick_group(window, cx)))
            .on_action(
                cx.listener(|this, _: &SelectGroup1, window, cx| this.select_group(0, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &SelectGroup2, window, cx| this.select_group(1, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &SelectGroup3, window, cx| this.select_group(2, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &SelectGroup4, window, cx| this.select_group(3, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &SelectGroup5, window, cx| this.select_group(4, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &SelectGroup6, window, cx| this.select_group(5, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &SelectGroup7, window, cx| this.select_group(6, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &SelectGroup8, window, cx| this.select_group(7, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &SelectGroup9, window, cx| this.select_group(8, window, cx)),
            )
            .on_action(cx.listener(|_, _: &ToggleWordWrap, _, cx| {
                crate::settings::update(cx, |settings| {
                    settings.editor_word_wrap = !settings.editor_word_wrap;
                })
            }))
            .on_action(cx.listener(|_, _: &EditorZoomIn, _, cx| zoom_editor(Some(1), cx)))
            .on_action(cx.listener(|_, _: &EditorZoomOut, _, cx| zoom_editor(Some(-1), cx)))
            .on_action(cx.listener(|_, _: &EditorZoomReset, _, cx| zoom_editor(None, cx)))
            .on_action(
                cx.listener(|this, _: &NextGroup, window, cx| this.step_group(true, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &PreviousGroup, window, cx| {
                    this.step_group(false, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &MoveToNextGroup, window, cx| {
                this.move_to_next_group(window, cx)
            }))
            .on_action(cx.listener(|this, _: &RenameGroup, window, cx| {
                this.start_group_rename(this.set, window, cx)
            }))
            .on_action(cx.listener(|this, _: &CloseGroup, window, cx| {
                this.close_group(this.set, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ShowAgents, window, cx| this.open_agents(window, cx)))
            .on_action(cx.listener(|this, _: &ShowTerminals, window, cx| {
                this.open_terminal_list(window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| {
                this.sidebar = !this.sidebar;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &MoveLeft, window, cx| {
                this.split_off(Placement::Left, window, cx)
            }))
            .on_action(cx.listener(|this, _: &MoveRight, window, cx| {
                this.split_off(Placement::Right, window, cx)
            }))
            .on_action(cx.listener(|this, _: &MoveUp, window, cx| {
                this.split_off(Placement::Top, window, cx)
            }))
            .on_action(cx.listener(|this, _: &MoveDown, window, cx| {
                this.split_off(Placement::Bottom, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &NextPane, window, cx| this.step(false, true, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &PreviousPane, window, cx| {
                    this.step(false, false, window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &NextTab, window, cx| this.step(true, true, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &PreviousTab, window, cx| this.step(true, false, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ToggleEnter, window, cx| this.toggle_enter(window, cx)),
            )
            .on_action(cx.listener(|this, _: &RenameTerminal, window, cx| this.rename(window, cx)))
            .on_action(cx.listener(|this, _: &NextNotification, window, cx| {
                this.next_notification(window, cx)
            }))
            .bg(rgb(theme::canvas()))
            .text_color(rgb(theme::text()))
            .text_size(px(12.5));
        let main = div().flex_1().min_h_0();
        let main = if !self.tabs.is_empty() || !self.editors.is_empty() || !self.tools.is_empty() {
            main.child(self.area.clone())
        } else {
            let (heading, hint) = if self.folder.is_some() {
                (
                    tr("Open a file or a terminal", "ファイルまたは端末を開きます"),
                    tr(
                        "Open a file from the Explorer, or press Terminal above.",
                        "Explorer からファイルを開くか、上の「ターミナル」を押します。",
                    ),
                )
            } else {
                (
                    tr("Open a workspace", "ワークスペースを開く"),
                    tr(
                        "Choose a folder to work in.",
                        "作業するフォルダーを選んでください。",
                    ),
                )
            };
            main.flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_3()
                .child(
                    div()
                        .text_size(px(20.))
                        .font_weight(gpui::FontWeight::BOLD)
                        .child(heading),
                )
                .child(div().text_color(rgb(theme::muted())).child(hint))
                .children(self.folder.is_none().then(|| Self::start_actions(cx)))
        };
        let sidebar = self.explorer.clone().filter(|_| self.sidebar);
        let quick_open = self.quick_open.as_ref().map(|(panel, _)| panel.clone());
        let title = self.title_bar(cx);
        let group_bar = self.group_bar(cx);
        let status = crate::settings::get(cx)
            .show_status_bar
            .then(|| self.status_bar(window, cx));
        let line_prompt = self.line_prompt.clone();
        let palette = self.palette.as_ref().map(|(panel, _)| panel.clone());
        let about = self.about.as_ref().map(|(view, _)| view.clone());
        base.flex()
            .flex_col()
            .relative()
            .child(title)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .when_some(sidebar, |body, view| {
                        body.child(
                            div()
                                .w(px(SIDEBAR_WIDTH))
                                .h_full()
                                .flex_none()
                                .flex()
                                .flex_col()
                                .border_r_1()
                                .border_color(rgb(theme::line()))
                                .bg(rgb(theme::sidebar()))
                                .child(div().flex_1().min_h_0().child(view)),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .flex_col()
                            .when(self.folder.is_some(), |column| column.child(self.toolbar()))
                            .children(group_bar)
                            .child(main),
                    ),
            )
            .children(status)
            .when_some(line_prompt, |base, input| {
                base.child(
                    div()
                        .absolute()
                        .top(px(80.))
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .w(px(240.))
                                .p_1()
                                .rounded(px(5.))
                                .border_1()
                                .border_color(rgb(theme::line()))
                                .bg(rgb(theme::raised()))
                                .child(Input::new(&input)),
                        ),
                )
            })
            .when_some(self.send_dialog.clone(), |base, dialog| {
                base.child(
                    div()
                        .id("send-overlay")
                        .occlude()
                        .absolute()
                        .inset_0()
                        .flex()
                        .justify_center()
                        .items_start()
                        .pt(px(80.))
                        .child(dialog),
                )
            })
            .when_some(palette, |base, panel| {
                base.child(
                    div()
                        .absolute()
                        .top(px(60.))
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .child(panel),
                )
            })
            .when_some(quick_open, |base, panel| {
                base.child(
                    div()
                        .id("overlay")
                        .absolute()
                        .inset_0()
                        .flex()
                        .justify_center()
                        .items_start()
                        .pt(px(100.))
                        .bg(gpui::rgba(0x101017a8))
                        // パネルの外を押すと閉じる。
                        .occlude()
                        .on_click(
                            cx.listener(|this, _, window, cx| this.close_quick_open(window, cx)),
                        )
                        .child(
                            div()
                                .id("panel")
                                .on_click(|_, _, cx| cx.stop_propagation())
                                .child(panel),
                        ),
                )
            })
            .when_some(about, |base, view| {
                base.child(
                    div()
                        .id("about-overlay")
                        .absolute()
                        .inset_0()
                        .flex()
                        .justify_center()
                        .items_start()
                        .pt(px(80.))
                        .bg(gpui::rgba(0x101017a8))
                        // 画面の外を押すと閉じる。
                        .occlude()
                        .on_click(cx.listener(|this, _, window, cx| this.close_about(window, cx)))
                        .child(
                            div()
                                .id("about-panel")
                                .on_click(|_, _, cx| cx.stop_propagation())
                                .child(view),
                        ),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::Backups;
    use crate::compare_view::CompareEvent;
    use crate::diff::Kind;
    use crate::document::Stale;
    use crate::explorer::Ask;
    use crate::git_view::GitEvent;
    use gpui::{Modifiers, TestAppContext, VisualTestContext};
    use gpui_kit::component::tree::TreeEvent;
    use sdedit_core::git::remote::Operation;
    use sdedit_core::trusted_folders;
    use std::time::{Duration, Instant};

    /// 利用者のシェルの設定を読まない。起動が遅くなり、途中で終了させると設定側のロックが残る。
    fn init(cx: &mut TestAppContext) {
        static SHELL: std::sync::Once = std::sync::Once::new();
        SHELL.call_once(|| {
            std::env::set_var("SHELL", "/bin/zsh");
            std::env::set_var("ZDOTDIR", "/var/empty");
        });
        // PTY の出力は別のスレッドから届く。
        cx.executor().allow_parking();
        cx.update(gpui_kit::init);
    }

    fn sizes(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) -> Vec<usize> {
        workspace.read_with(cx, |workspace, cx| {
            workspace
                .groups(cx)
                .iter()
                .map(|(panels, _)| panels.len())
                .collect()
        })
    }

    #[gpui::test]
    fn opens_a_chosen_folder_in_place_of_an_empty_window(cx: &mut TestAppContext) {
        init(cx);
        cx.update(|cx| crate::app::init(None, cx));
        let folder = tempfile::tempdir().unwrap();
        let pty = PtyManager::default();
        let (workspace, cx) =
            cx.add_window_view(|window, cx| Workspace::new(None, pty.clone(), None, window, cx));
        // 閉じた時点で別のウィンドウがなければ、アプリは終了する。
        let left = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = left.clone();
        let _closed = cx.cx.update(|cx| {
            cx.on_window_closed(move |cx, _| seen.borrow_mut().push(cx.windows().len()))
        });
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.open_in_place(folder.path().into(), window, cx)
        });
        cx.run_until_parked();
        assert_eq!(*left.borrow(), [1]);
        // 空のウィンドウは閉じ、フォルダーを開いたウィンドウだけが残る。
        // 元のウィンドウは閉じているので、アプリ側の文脈で調べる。
        assert_eq!(cx.cx.update(|cx| cx.windows().len()), 1);
        cx.cx.update(crate::app::end_all);
    }

    #[gpui::test]
    fn shows_the_about_screen_over_the_window(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(folder.path().into()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        let before = cx.update(|window, cx| window.focused(cx));
        workspace.update_in(cx, |workspace, window, cx| workspace.show_about(window, cx));
        cx.run_until_parked();
        assert!(workspace.read_with(cx, |w, _| w.about.is_some()));
        cx.simulate_keystrokes("escape");
        assert!(workspace.read_with(cx, |w, _| w.about.is_none()));
        // 元の場所に戻る。
        assert!(cx.update(|window, cx| window.focused(cx)) == before);
        assert!(crate::about::information().contains(env!("CARGO_PKG_VERSION")));
        pty.kill_all();
    }

    #[gpui::test]
    fn opens_splits_moves_and_closes_terminals(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(folder.path().into()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        assert_eq!(sizes(&workspace, cx), [1]);

        cx.dispatch_action(SplitRight);
        cx.dispatch_action(NewTerminal);
        assert_eq!(sizes(&workspace, cx), [1, 2]);
        assert_eq!(pty.foregrounds().len(), 3);

        let focused = |cx: &mut VisualTestContext| {
            workspace.update_in(cx, |workspace, window, cx| workspace.current(window, cx))
        };
        let third = focused(cx).unwrap();
        cx.dispatch_action(PreviousTab);
        let second = focused(cx).unwrap();
        assert_ne!(second, third);
        cx.dispatch_action(NextPane);
        let first = focused(cx).unwrap();
        assert!(first != second && first != third);
        cx.dispatch_action(PreviousPane);
        assert_eq!(focused(cx), Some(second));

        cx.dispatch_action(MoveDown);
        assert_eq!(sizes(&workspace, cx), [1, 1, 1]);
        // タブが1つだけのペインは分けない。
        cx.dispatch_action(MoveDown);
        assert_eq!(sizes(&workspace, cx), [1, 1, 1]);

        // 確認のいらない状態まで、シェルの起動を待つ。
        let wait = |check: &dyn Fn() -> bool| {
            let deadline = Instant::now() + Duration::from_secs(30);
            while !check() {
                assert!(Instant::now() < deadline, "timed out");
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        for remaining in [2, 1, 0] {
            wait(&|| pty.foregrounds().iter().all(|(_, process)| process.shell));
            cx.dispatch_action(CloseTab);
            cx.run_until_parked();
            assert_eq!(sizes(&workspace, cx).len(), remaining);
            wait(&|| pty.foregrounds().len() == remaining);
        }
        // 端末がなくなった後も、開き直せる。
        cx.dispatch_action(NewTerminal);
        assert_eq!(sizes(&workspace, cx), [1]);
        pty.kill_all();
    }

    #[gpui::test]
    fn a_notice_from_wsctl_reaches_the_tab(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(folder.path().into()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        let (socket, session) = workspace.read_with(cx, |workspace, cx| {
            let server = workspace.server.as_ref().unwrap();
            (server.socket_path(), workspace.tabs[0].read(cx).id.clone())
        });
        let stream = std::os::unix::net::UnixStream::connect(socket).unwrap();
        sdedit_control::write_message(
            &stream,
            &sdedit_control::Request::Notify {
                pane: session,
                kind: sdedit_control::NoticeKind::Notice,
                message: "needs input".into(),
            },
        )
        .unwrap();
        let response = sdedit_control::read_response(&stream).unwrap();
        assert!(response.error.is_none());
        cx.run_until_parked();
        let activity = workspace.read_with(cx, |workspace, cx| {
            workspace.tabs[0].read(cx).activity.clone()
        });
        assert_eq!(activity.state, State::Waiting);
        assert_eq!(activity.reason, "needs input");
        pty.kill_all();
    }

    #[gpui::test]
    fn restores_the_layout_names_and_directories(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let root = sdedit_core::paths::canonicalize(folder.path()).unwrap();
        std::fs::create_dir(root.join("sub")).unwrap();
        let store = Store::new(data.path());
        let pty = PtyManager::default();
        let (first, window) = cx.add_window_view(|window, cx| {
            Workspace::new(
                Some(root.clone()),
                pty.clone(),
                Some(store.clone()),
                window,
                cx,
            )
        });
        window.run_until_parked();
        window.dispatch_action(SplitRight);
        window.dispatch_action(NewTerminal);
        let session = first.read_with(window, |workspace, cx| {
            workspace.tabs[2].read(cx).id.clone()
        });
        pty.write(&session, "cd sub\r").unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            assert!(Instant::now() < deadline, "timed out");
            let cwd = pty.metadata(&session, false).unwrap().cwd;
            if cwd.is_some_and(|cwd| cwd.ends_with("sub")) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        first.update_in(window, |workspace, window, cx| {
            workspace.watch(window, cx);
            let named = workspace.tabs[1].read(cx).id.clone();
            workspace.observe(&named, &TerminalEvent::Rename(" build ".into()), cx);
            workspace.observe(&named, &TerminalEvent::Color(Some(Color::Rose)), cx);
            workspace.save(cx);
        });
        pty.kill_all();

        let pty = PtyManager::default();
        let (second, window) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), Some(store), window, cx)
        });
        window.run_until_parked();
        assert_eq!(sizes(&second, window), [1, 2]);
        let restored: Vec<_> = second.read_with(window, |workspace, cx| {
            workspace
                .tabs
                .iter()
                .map(|tab| {
                    let tab = tab.read(cx);
                    (tab.custom.clone(), tab.color, tab.cwd.clone())
                })
                .collect()
        });
        assert_eq!(
            restored,
            [
                (None, None, root.clone()),
                (Some("build".into()), Some(Color::Rose), root.clone()),
                (None, None, root.join("sub")),
            ]
        );
        // 付けた名前は、`wsctl send --to` で指定できる。
        second.read_with(window, |workspace, _| {
            let active = workspace.pty.active_session_ids();
            assert!(workspace.control.resolve_by_title(&active, "build").is_ok());
        });
        pty.kill_all();
    }

    #[gpui::test]
    fn jumps_to_the_terminals_that_want_attention(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(folder.path().into()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        cx.dispatch_action(SplitRight);
        cx.dispatch_action(SplitRight);
        let ids: Vec<_> = workspace.read_with(cx, |workspace, cx| {
            workspace
                .tabs
                .iter()
                .map(|tab| (tab.read(cx).id.clone(), PanelId::from(tab.entity_id())))
                .collect()
        });
        // 完了の通知より、入力待ちが先。
        for (index, state) in [(0, State::Completed), (1, State::Waiting)] {
            let pane = ids[index].0.clone();
            workspace.update_in(cx, |workspace, window, cx| {
                let message = String::new();
                workspace.apply(
                    Command::Notify {
                        pane,
                        state,
                        message,
                    },
                    window,
                    cx,
                );
            });
        }
        let jump = |cx: &mut VisualTestContext| {
            cx.dispatch_action(NextNotification);
            workspace.update_in(cx, |workspace, window, cx| workspace.current(window, cx))
        };
        assert_eq!(jump(cx), Some(ids[1].1));
        assert_eq!(jump(cx), Some(ids[0].1));
        // 見た後は、入力待ちだけが残る。
        assert_eq!(jump(cx), Some(ids[1].1));
        assert_eq!(jump(cx), Some(ids[1].1));
        pty.kill_all();
    }

    #[gpui::test]
    fn edits_saves_and_keeps_unsaved_changes_over_outside_ones(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        std::fs::create_dir(root.join("src")).unwrap();
        let path = root.join("src/a.rs");
        std::fs::write(&path, "one\r\ntwo\r\n").unwrap();
        let store = Store::new(data.path());
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(
                Some(root.clone()),
                pty.clone(),
                Some(store.clone()),
                window,
                cx,
            )
        });
        cx.run_until_parked();
        let names = workspace.read_with(cx, |workspace, cx| {
            workspace.explorer.as_ref().unwrap().read(cx).names()
        });
        assert_eq!(names, ["src"]);
        // フォルダーを展開すると、中身が並ぶ。
        let explorer = workspace.read_with(cx, |w, _| w.explorer.clone().unwrap());
        let folder_id = root.join("src").to_string_lossy().into_owned();
        explorer.update(cx, |explorer, cx| {
            explorer
                .tree
                .update(cx, |_, cx| cx.emit(TreeEvent::Expanded(folder_id.into())))
        });
        cx.run_until_parked();
        let names = explorer.read_with(cx, |explorer, _| explorer.names());
        assert_eq!(names, ["src", "src/a.rs"]);

        workspace.update_in(cx, |workspace, window, cx| {
            workspace.open_file(&path, None, window, cx)
        });
        cx.run_until_parked();
        let editor = workspace.read_with(cx, |workspace, _| workspace.editors[0].clone());
        let state = |cx: &mut VisualTestContext| {
            editor.read_with(cx, |editor, cx| {
                (editor.dirty, editor.state.read(cx).value().to_string())
            })
        };
        // CRLF のファイルを開いただけでは、変更にならない。
        assert_eq!(state(cx), (false, "one\r\ntwo\r\n".to_owned()));
        // 端末の左のペインに開く。
        assert_eq!(sizes(&workspace, cx), [1, 1]);

        // 未保存の変更がなければ、外部の変更を読み直す。
        std::fs::write(&path, "three\r\n").unwrap();
        let changed = vec![path.clone()];
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.files_changed(&changed, false, window, cx)
        });
        assert_eq!(state(cx), (false, "three\r\n".to_owned()));

        cx.simulate_input("x");
        assert!(state(cx).0, "typing marks the file as changed");
        cx.dispatch_action(Save);
        cx.run_until_parked();
        assert!(!state(cx).0);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "xthree\r\n");

        // 未保存の変更があれば、外部の変更があっても内容を保持する。
        cx.simulate_input("y");
        std::fs::write(&path, "outside").unwrap();
        workspace.update_in(cx, |workspace, window, cx| {
            workspace.files_changed(&changed, false, window, cx)
        });
        assert_eq!(state(cx), (true, "xythree\r\n".to_owned()));
        // 閉じる操作は確認を出し、キャンセルすれば残る。
        cx.dispatch_action(CloseTab);
        cx.run_until_parked();
        assert!(cx.has_pending_prompt());
        cx.simulate_prompt_answer("キャンセル");
        cx.run_until_parked();
        assert_eq!(workspace.read_with(cx, |w, _| w.editors.len()), 1);
        // 保存は上書きの確認を出す。
        cx.dispatch_action(Save);
        cx.run_until_parked();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "outside");
        cx.simulate_prompt_answer("上書きする");
        cx.run_until_parked();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "xythree\r\n");

        // 配置には、開いていたファイルも残る。
        workspace.update(cx, |workspace, cx| workspace.save(cx));
        let saved = layout::panels(&store.load(&root).unwrap().groups[0].state.center);
        assert!(saved
            .iter()
            .any(|panel| matches!(panel, Saved::Editor(editor) if editor.path == path)));

        // 未保存のまま終了しようとすると、確認する。
        cx.simulate_input("z");
        cx.dispatch_action(Quit);
        cx.run_until_parked();
        assert!(cx.has_pending_prompt());
        cx.simulate_prompt_answer("キャンセル");
        cx.run_until_parked();
        assert!(state(cx).0);
        pty.kill_all();

        let pty = PtyManager::default();
        let (second, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), Some(store), window, cx)
        });
        cx.run_until_parked();
        let restored = second.read_with(cx, |workspace, cx| {
            let editor = workspace.editors[0].read(cx);
            (editor.document.path.clone(), editor.dirty)
        });
        // 保存していない内容は、退避から戻る。
        assert_eq!(restored, (path, true));
        assert_eq!(sizes(&second, cx), [1, 1]);
        pty.kill_all();
    }

    #[gpui::test]
    fn unsaved_edits_come_back_after_the_app_stops(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        let (changed, gone) = (root.join("changed"), root.join("gone"));
        std::fs::write(&changed, "one").unwrap();
        std::fs::write(&gone, "two").unwrap();
        let store = Store::new(data.path());
        let backups = Backups::new(data.path());

        // 保存せず、確認もせずに止まる。
        let window = |cx: &mut TestAppContext| {
            let (root, store) = (root.clone(), store.clone());
            let pty = PtyManager::default();
            let window = cx.add_window(|window, cx| {
                Workspace::new(Some(root), pty.clone(), Some(store), window, cx)
            });
            (window, pty)
        };
        let (first, pty) = window(cx);
        {
            let mut cx = VisualTestContext::from_window(first.into(), cx);
            cx.run_until_parked();
            for path in [&changed, &gone] {
                first
                    .update(&mut cx, |workspace, window, cx| {
                        workspace.open_file(path, None, window, cx)
                    })
                    .unwrap();
                cx.run_until_parked();
                cx.simulate_input("mine ");
            }
            first
                .update(&mut cx, |workspace, window, cx| workspace.watch(window, cx))
                .unwrap();
        }
        pty.kill_all();
        assert_eq!(backups.under(&root), [changed.clone(), gone.clone()]);
        std::fs::write(&changed, "outside").unwrap();
        std::fs::remove_file(&gone).unwrap();

        let (second, pty) = window(cx);
        let mut cx = VisualTestContext::from_window(second.into(), cx);
        cx.run_until_parked();
        let mut restored = second
            .update(&mut cx, |workspace, _, cx| {
                workspace
                    .editors
                    .iter()
                    .map(|editor| {
                        let editor = editor.read(cx);
                        (
                            editor.name(),
                            editor.state.read(cx).value().to_string(),
                            editor.dirty,
                            editor.document.stale,
                        )
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap();
        restored.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            restored,
            [
                (
                    "changed".into(),
                    "mine one".into(),
                    true,
                    Some(Stale::Changed)
                ),
                ("gone".into(), "mine two".into(), true, Some(Stale::Deleted)),
            ]
        );
        assert_eq!(std::fs::read_to_string(&changed).unwrap(), "outside");

        // 破棄して閉じると、退避も消える。
        second
            .update(&mut cx, |workspace, window, cx| {
                workspace.open_file(&changed, None, window, cx)
            })
            .unwrap();
        cx.run_until_parked();
        cx.dispatch_action(CloseTab);
        cx.run_until_parked();
        cx.simulate_prompt_answer("破棄する");
        cx.run_until_parked();
        assert_eq!(backups.under(&root), std::slice::from_ref(&gone));
        // 保存すると、作り直して退避を消す。
        second
            .update(&mut cx, |workspace, window, cx| {
                workspace.open_file(&gone, None, window, cx)
            })
            .unwrap();
        cx.run_until_parked();
        cx.dispatch_action(Save);
        cx.run_until_parked();
        assert_eq!(std::fs::read_to_string(&gone).unwrap(), "mine two");
        assert!(backups.under(&root).is_empty());
        pty.kill_all();
    }

    #[gpui::test]
    fn explorer_operations_keep_open_files_with_their_paths(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        let store = Store::new(data.path());
        let backups = Backups::new(data.path());
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), Some(store), window, cx)
        });
        cx.run_until_parked();
        workspace.update(cx, |workspace, _| {
            workspace.trash = sdedit_core::files::remove;
        });
        let run = |cx: &mut VisualTestContext, op: FileOp| {
            workspace.update_in(cx, |workspace, window, cx| {
                workspace.file_op(&op, window, cx)
            });
            cx.run_until_parked();
        };
        let open = |cx: &mut VisualTestContext| {
            workspace.read_with(cx, |workspace, cx| {
                workspace
                    .editors
                    .iter()
                    .map(|tab| {
                        let tab = tab.read(cx);
                        let path = tab.document.path.strip_prefix(&root).unwrap();
                        (path.to_string_lossy().into_owned(), tab.dirty)
                    })
                    .collect::<Vec<_>>()
            })
        };

        // Explorer の入力欄から、フォルダーを作る。
        let explorer = workspace.read_with(cx, |w, _| w.explorer.clone().unwrap());
        explorer.update_in(cx, |explorer, window, cx| {
            explorer.ask(Ask::NewFolder(root.clone()), window, cx)
        });
        cx.run_until_parked();
        cx.simulate_input("src");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(root.join("src").is_dir());

        let create = |name: &str| FileOp::Create {
            dir: root.join("src"),
            name: name.into(),
            folder: false,
        };
        run(cx, create("a.txt"));
        assert_eq!(open(cx), [("src/a.txt".into(), false)]);
        // 同じ名前や、区切りを含む名前は作らない。
        for name in ["a.txt", "../out", "x/y"] {
            run(cx, create(name));
            assert!(cx.has_pending_prompt(), "{name}");
            cx.simulate_prompt_answer("閉じる");
            cx.run_until_parked();
        }

        // 開いて編集中のファイルは、名前の変更に追従し、退避も移る。
        cx.simulate_input("mine");
        run(
            cx,
            FileOp::Rename {
                from: root.join("src"),
                name: "lib".into(),
            },
        );
        assert_eq!(open(cx), [("lib/a.txt".into(), true)]);
        assert_eq!(backups.under(&root), [root.join("lib/a.txt")]);

        run(cx, FileOp::Duplicate(root.join("lib/a.txt")));
        assert_eq!(std::fs::read_dir(root.join("lib")).unwrap().count(), 2);
        run(
            cx,
            FileOp::Paste {
                from: vec![root.join("lib/a.txt")],
                dir: root.clone(),
                cut: true,
            },
        );
        assert_eq!(open(cx), [("a.txt".into(), true)]);
        assert!(!root.join("lib/a.txt").exists());

        // 未保存の変更があるファイルは、ごみ箱に移しても開いたまま残る。
        run(cx, FileOp::Trash(vec![root.join("a.txt")]));
        assert!(root.join("a.txt").exists());
        cx.simulate_prompt_answer("移動する");
        cx.run_until_parked();
        assert!(!root.join("a.txt").exists());
        assert_eq!(open(cx), [("a.txt".into(), true)]);
        cx.dispatch_action(Save);
        cx.run_until_parked();
        assert_eq!(std::fs::read_to_string(root.join("a.txt")).unwrap(), "mine");
        // 変更のないファイルは、一緒に閉じる。
        run(cx, FileOp::Trash(vec![root.join("a.txt")]));
        cx.simulate_prompt_answer("移動する");
        cx.run_until_parked();
        assert!(open(cx).is_empty());
        assert!(backups.under(&root).is_empty());
        pty.kill_all();
    }

    #[gpui::test]
    fn finds_files_and_text_and_opens_them_at_the_position(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        std::fs::create_dir(root.join("src")).unwrap();
        std::fs::write(root.join("src/alpha.rs"), "one\n😀 needle\n").unwrap();
        std::fs::write(root.join("src/beta.rs"), "needle\n").unwrap();
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        let cursor = |cx: &mut VisualTestContext| {
            workspace.update_in(cx, |workspace, window, cx| {
                let id = workspace.current(window, cx).unwrap();
                let tab = workspace.editor(id).unwrap();
                let tab = tab.read(cx);
                let position = tab.state.read(cx).cursor_position();
                (tab.name(), position.line, position.character)
            })
        };
        let panel = |cx: &mut VisualTestContext| {
            workspace.read_with(cx, |workspace, _| {
                workspace
                    .quick_open
                    .as_ref()
                    .map(|(panel, _)| panel.clone())
            })
        };

        // 名前と位置を指定して開く。列は UTF-16 の位置。
        cx.dispatch_action(QuickOpenFile);
        cx.run_until_parked();
        cx.simulate_input("alpha:2:4");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(panel(cx).is_none());
        assert_eq!(cursor(cx), ("alpha.rs".into(), 1, 2));

        // 何も入力しなければ、最近のファイルが先頭。矢印で選ぶ。
        cx.dispatch_action(QuickOpenFile);
        cx.run_until_parked();
        let shown = panel(cx).unwrap().read_with(cx, |panel, _| {
            panel
                .results
                .iter()
                .map(|found| (found.relative.clone(), found.recent))
                .collect::<Vec<_>>()
        });
        assert_eq!(
            shown,
            [("src/alpha.rs".into(), true), ("src/beta.rs".into(), false)]
        );
        cx.simulate_keystrokes("down");
        assert_eq!(panel(cx).unwrap().read_with(cx, |panel, _| panel.active), 1);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(cursor(cx).0, "beta.rs");

        // Esc で閉じ、元のエディタに戻る。
        cx.dispatch_action(QuickOpenFile);
        cx.run_until_parked();
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(panel(cx).is_none());
        assert_eq!(cursor(cx).0, "beta.rs");

        // 全文検索の結果から、その位置を開く。
        cx.dispatch_action(SearchFolder);
        cx.run_until_parked();
        cx.simulate_input("needle");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        let search = workspace.read_with(cx, |w, _| w.search.clone().unwrap());
        let status = search.read_with(cx, |search, _| search.status.clone());
        assert_eq!(status, "2件");
        search.update(cx, |search, cx| {
            let index = search
                .matches
                .iter()
                .position(|found| found.relative_path == "src/alpha.rs")
                .unwrap();
            search.open(index, cx)
        });
        cx.run_until_parked();
        assert_eq!(cursor(cx), ("alpha.rs".into(), 1, 2));
        cx.dispatch_action(ShowExplorer);
        assert!(workspace.read_with(cx, |w, _| w.sidebar));
        pty.kill_all();
    }

    #[gpui::test]
    fn lists_changes_and_shows_diffs_only_in_a_trusted_folder(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        let git = |args: &[&str]| {
            let done = std::process::Command::new("git")
                .current_dir(&root)
                .args([
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.invalid",
                ])
                .args(["-c", "commit.gpgsign=false"])
                .args(args)
                .output()
                .unwrap();
            assert!(done.status.success(), "{args:?}");
        };
        git(&["init", "-q", "-b", "main"]);
        std::fs::write(root.join("a.txt"), "one\n").unwrap();
        git(&["add", "a.txt"]);
        git(&["commit", "-q", "-m", "first"]);
        std::fs::write(root.join("a.txt"), "two\n").unwrap();
        std::fs::write(root.join("new.txt"), "new\n").unwrap();
        let store = Store::new(data.path());
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), Some(store), window, cx)
        });
        cx.run_until_parked();
        cx.dispatch_action(ShowGit);
        cx.run_until_parked();
        let view = workspace.read_with(cx, |w, _| w.git.clone().unwrap());
        // 信頼するまで、状態を読まない。
        assert!(view.read_with(cx, |view, _| !view.trusted && view.status.is_none()));
        view.update_in(cx, |view, window, cx| view.ask_trust(window, cx));
        cx.run_until_parked();
        cx.simulate_prompt_answer("キャンセル");
        cx.run_until_parked();
        assert!(view.read_with(cx, |view, _| view.status.is_none()));
        view.update_in(cx, |view, window, cx| view.ask_trust(window, cx));
        cx.run_until_parked();
        cx.simulate_prompt_answer("信頼する");
        cx.run_until_parked();
        assert!(trusted_folders::is_trusted(data.path(), &root));
        let names = |cx: &mut VisualTestContext, staged| {
            view.read_with(cx, |view, _| {
                view.changes(staged)
                    .into_iter()
                    .map(|(mark, target)| format!("{mark} {}", target.relative))
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(names(cx, false), ["M a.txt", "? new.txt"]);
        assert!(names(cx, true).is_empty());

        // 差分を開き、別のファイルでは同じタブを使う。
        let open = |cx: &mut VisualTestContext, index: usize| {
            view.update(cx, |view, cx| {
                let target = view.changes(false)[index].1.clone();
                cx.emit(GitEvent::Show(target));
            });
            cx.run_until_parked();
        };
        let shown = |cx: &mut VisualTestContext| {
            let diff = workspace.read_with(cx, |w, _| w.diff.clone().unwrap());
            diff.read_with(cx, |diff, _| {
                diff.diff
                    .lines
                    .iter()
                    .filter(|line| line.kind != Kind::Hunk && line.kind != Kind::Note)
                    .map(|line| (line.kind, line.text.clone()))
                    .collect::<Vec<_>>()
            })
        };
        open(cx, 0);
        assert_eq!(
            shown(cx),
            [(Kind::Removed, "one".into()), (Kind::Added, "two".into())]
        );
        let first = workspace.read_with(cx, |w, _| w.diff.as_ref().unwrap().entity_id());
        open(cx, 1);
        assert_eq!(shown(cx), [(Kind::Added, "new".into())]);
        assert_eq!(
            workspace.read_with(cx, |w, _| w.diff.as_ref().unwrap().entity_id()),
            first
        );

        // ステージした状態を、読み直す。
        git(&["add", "new.txt"]);
        workspace.update(cx, |workspace, cx| workspace.refresh_git(cx));
        cx.run_until_parked();
        assert_eq!(names(cx, true), ["A new.txt"]);

        cx.dispatch_action(CloseTab);
        cx.run_until_parked();
        assert!(workspace.read_with(cx, |w, _| w.diff.is_none()));

        // 取り消すと、一覧と差分を消す。
        open(cx, 0);
        view.update(cx, |view, cx| view.revoke(cx));
        cx.run_until_parked();
        assert!(!trusted_folders::is_trusted(data.path(), &root));
        assert!(view.read_with(cx, |view, _| view.status.is_none()));
        assert!(workspace.read_with(cx, |w, _| w.diff.is_none()));
        pty.kill_all();
    }

    #[gpui::test]
    fn stages_commits_and_discards_only_after_confirming(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        let git = |args: &[&str]| {
            let done = std::process::Command::new("git")
                .current_dir(&root)
                .args(args)
                .output()
                .unwrap();
            (
                done.status.success(),
                String::from_utf8(done.stdout).unwrap(),
            )
        };
        // コミットは利用者の設定に左右されないように、リポジトリの設定で決める。
        let ok = |args: &[&str]| assert!(git(args).0, "{args:?}");
        ok(&["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.name", "Test"),
            ("user.email", "test@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.hooksPath", "/var/empty"),
        ] {
            ok(&["config", key, value]);
        }
        let write = |name: &str, text: &str| std::fs::write(root.join(name), text).unwrap();
        let read = |name: &str| std::fs::read_to_string(root.join(name)).unwrap();
        write("a.txt", "one\n");
        ok(&["add", "."]);
        ok(&["commit", "-q", "-m", "first"]);
        write("a.txt", "two\n");
        write("new.txt", "new\n");
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        cx.dispatch_action(ShowGit);
        cx.run_until_parked();
        let view = workspace.read_with(cx, |w, _| w.git.clone().unwrap());
        // 信頼する前は、ステージしない。
        view.update_in(cx, |view, window, cx| view.stage(None, window, cx));
        cx.run_until_parked();
        assert_eq!(git(&["diff", "--cached", "--name-only"]).1, "");
        view.update_in(cx, |view, window, cx| view.ask_trust(window, cx));
        cx.run_until_parked();
        cx.simulate_prompt_answer("信頼する");
        cx.run_until_parked();

        macro_rules! run {
            (|$view:ident, $window:ident, $cx:ident| $body:expr) => {{
                view.update_in(cx, |$view, $window, $cx| $body);
                cx.run_until_parked();
            }};
        }
        let count = |cx: &mut VisualTestContext| {
            view.read_with(cx, |view, _| {
                (view.changes(true).len(), view.changes(false).len())
            })
        };
        run!(|view, window, cx| view.stage(Some(root.join("a.txt")), window, cx));
        assert_eq!(count(cx), (1, 1));
        run!(|view, window, cx| view.unstage(None, window, cx));
        assert_eq!(count(cx), (0, 2));
        run!(|view, window, cx| view.stage(None, window, cx));
        assert_eq!(count(cx), (2, 0));

        // メッセージがなければ、コミットしない。
        run!(|view, window, cx| view.commit(window, cx));
        assert_eq!(count(cx), (2, 0));
        cx.update(|window, cx| {
            let input = view.read(cx).input.clone();
            input.update(cx, |input, cx| input.focus(window, cx));
        });
        cx.simulate_input("second");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(git(&["log", "-1", "--format=%s"]).1, "second\n");
        assert_eq!(count(cx), (0, 0));
        assert_eq!(
            view.read_with(cx, |view, cx| view.input.read(cx).value()),
            ""
        );

        // 破棄は、確認してから。
        write("a.txt", "three\n");
        write("junk.txt", "junk\n");
        for (name, button) in [("a.txt", "破棄する"), ("junk.txt", "削除する")] {
            run!(|view, window, cx| view.discard(root.join(name), window, cx));
            cx.simulate_prompt_answer("キャンセル");
            cx.run_until_parked();
            assert!(root.join(name).exists() && read(name) != "two\n");
            run!(|view, window, cx| view.discard(root.join(name), window, cx));
            cx.simulate_prompt_answer(button);
            cx.run_until_parked();
        }
        assert_eq!(read("a.txt"), "two\n");
        assert!(!root.join("junk.txt").exists());

        // 競合の記号が残るファイルは、確認してからステージする。
        ok(&["checkout", "-q", "-b", "other"]);
        write("a.txt", "theirs\n");
        ok(&["commit", "-q", "-am", "theirs"]);
        ok(&["checkout", "-q", "main"]);
        write("a.txt", "ours\n");
        ok(&["commit", "-q", "-am", "ours"]);
        assert!(!git(&["merge", "other"]).0);
        run!(|view, _window, cx| view.refresh(cx));
        run!(|view, window, cx| view.stage(Some(root.join("a.txt")), window, cx));
        cx.simulate_prompt_answer("キャンセル");
        cx.run_until_parked();
        assert!(git(&["ls-files", "--unmerged"]).1.contains("a.txt"));
        run!(|view, window, cx| view.stage(None, window, cx));
        cx.simulate_prompt_answer("ステージする");
        cx.run_until_parked();
        assert_eq!(git(&["ls-files", "--unmerged"]).1, "");
        pty.kill_all();
    }

    #[gpui::test]
    fn switches_branches_and_syncs_without_forcing(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let base = canonicalize(folder.path()).unwrap();
        let (root, bare, peer) = (
            base.join("work"),
            base.join("remote.git"),
            base.join("peer"),
        );
        let git_in = |dir: &std::path::Path, args: &[&str]| {
            let done = std::process::Command::new("git")
                .current_dir(dir)
                .args([
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.invalid",
                ])
                .args([
                    "-c",
                    "commit.gpgsign=false",
                    "-c",
                    "core.hooksPath=/var/empty",
                ])
                .args(args)
                .output()
                .unwrap();
            (
                done.status.success(),
                String::from_utf8(done.stdout).unwrap(),
            )
        };
        let ok = |dir: &std::path::Path, args: &[&str]| assert!(git_in(dir, args).0, "{args:?}");
        let commit = |dir: &std::path::Path, name: &str| {
            std::fs::write(dir.join(name), name).unwrap();
            ok(dir, &["add", "."]);
            ok(dir, &["commit", "-q", "-m", name]);
        };
        ok(&base, &["init", "-q", "--bare", "-b", "main", "remote.git"]);
        ok(&base, &["init", "-q", "-b", "main", "work"]);
        commit(&root, "first");
        ok(&root, &["remote", "add", "origin", bare.to_str().unwrap()]);
        let remote_head = || git_in(&bare, &["log", "-1", "--format=%s", "main"]).1;

        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        cx.dispatch_action(ShowGit);
        cx.run_until_parked();
        let view = workspace.read_with(cx, |w, _| w.git.clone().unwrap());
        view.update_in(cx, |view, window, cx| view.ask_trust(window, cx));
        cx.run_until_parked();
        cx.simulate_prompt_answer("信頼する");
        cx.run_until_parked();
        let answer = |cx: &mut VisualTestContext, button: &str| {
            cx.simulate_prompt_answer(button);
            cx.run_until_parked();
        };
        let sync = |cx: &mut VisualTestContext, operation| {
            view.update_in(cx, |view, window, cx| view.sync(operation, window, cx));
            cx.run_until_parked();
        };
        let notice = |cx: &mut VisualTestContext| view.read_with(cx, |view, _| view.notice.clone());

        // 上流を作る push は、確認してから。
        sync(cx, Operation::Push);
        answer(cx, "キャンセル");
        assert_eq!(remote_head(), "");
        sync(cx, Operation::Push);
        answer(cx, "push する");
        assert_eq!(remote_head(), "first\n");
        assert!(notice(cx).starts_with("完了しました"), "{}", notice(cx));

        // 別の場所の変更を、fast-forward で取り込む。
        ok(&base, &["clone", "-q", "remote.git", "peer"]);
        commit(&peer, "theirs");
        ok(&peer, &["push", "-q"]);
        sync(cx, Operation::Fetch);
        assert!(!root.join("theirs").exists());
        sync(cx, Operation::Pull);
        assert!(root.join("theirs").exists(), "{}", notice(cx));

        // 両側にコミットがある場合は、取り込まず、強制もしない。
        commit(&peer, "more");
        ok(&peer, &["push", "-q"]);
        commit(&root, "mine");
        sync(cx, Operation::Pull);
        assert!(notice(cx).contains("fast-forward"), "{}", notice(cx));
        assert!(!root.join("more").exists());
        sync(cx, Operation::Push);
        assert_eq!(remote_head(), "more\n");

        // ブランチの作成と、変更がある場合の切り替えの確認。
        let current = || git_in(&root, &["branch", "--show-current"]).1;
        view.update_in(cx, |view, window, cx| view.toggle_branches(window, cx));
        cx.run_until_parked();
        cx.simulate_input("feature");
        cx.run_until_parked();
        view.update(cx, |view, cx| view.create("feature".into(), cx));
        cx.run_until_parked();
        assert_eq!(current(), "feature\n");
        let names = view.read_with(cx, |view, _| view.branches.as_ref().unwrap().names.clone());
        assert!(names.contains(&"main".to_owned()) && names.contains(&"feature".to_owned()));
        std::fs::write(root.join("first"), "edited").unwrap();
        let switch = |cx: &mut VisualTestContext| {
            view.update_in(cx, |view, window, cx| {
                view.switch("main".into(), window, cx)
            });
            cx.run_until_parked();
        };
        switch(cx);
        answer(cx, "キャンセル");
        assert_eq!(current(), "feature\n");
        switch(cx);
        answer(cx, "切り替える");
        assert_eq!(current(), "main\n");
        assert_eq!(
            std::fs::read_to_string(root.join("first")).unwrap(),
            "edited"
        );
        view.update(cx, |view, cx| view.create("-bad".into(), cx));
        cx.run_until_parked();
        assert!(notice(cx).contains("not a valid branch name"));
        assert!(view.read_with(cx, |view, _| view.syncing.is_none()));
        pty.kill_all();
    }

    #[gpui::test]
    fn toolbar_buttons_act_on_the_focused_terminal(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let pty = PtyManager::default();
        let root = canonicalize(folder.path()).unwrap();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        let focused = |cx: &mut VisualTestContext| {
            workspace.update_in(cx, |workspace, window, cx| workspace.current(window, cx))
        };
        let press = |cx: &mut VisualTestContext, id: &'static str| {
            let bounds = cx.debug_bounds(id).unwrap();
            cx.simulate_click(bounds.center(), Modifiers::none());
            cx.run_until_parked();
        };
        let before = focused(cx);
        assert!(before.is_some());
        // ボタンを押しても、端末のフォーカスは移らない。
        press(cx, "zoom");
        assert_eq!(focused(cx), before);
        press(cx, "search");
        assert!(workspace.read_with(cx, |w, _| w.search.is_some()));
        // 閉じると、端末に戻る。
        cx.dispatch_action(CloseTab);
        cx.run_until_parked();
        assert!(workspace.read_with(cx, |w, _| w.search.is_none()));
        assert_eq!(focused(cx), before);
        press(cx, "toggle-sidebar");
        assert!(workspace.read_with(cx, |w, _| !w.sidebar));
        press(cx, "new-terminal");
        assert_eq!(workspace.read_with(cx, |w, _| w.tabs.len()), 2);
        pty.kill_all();
    }

    #[gpui::test]
    fn applies_settings_to_saving_and_new_terminals(cx: &mut TestAppContext) {
        init(cx);
        cx.update(|cx| {
            crate::settings::update(cx, |settings| {
                settings.editor_trim_trailing_whitespace = true;
                settings.editor_insert_final_newline = true;
                settings.editor_auto_save = "afterDelay".into();
            })
        });
        let folder = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        let path = root.join("note.txt");
        std::fs::write(&path, "\n").unwrap();
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        cx.update(|window, cx| {
            workspace.update(cx, |workspace, cx| {
                workspace.open_file(&path, None, window, cx)
            })
        });
        cx.run_until_parked();
        cx.simulate_input("two  ");
        // 入力が止まるまでは保存しない。
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "\n");
        cx.executor().advance_clock(Duration::from_secs(2));
        cx.run_until_parked();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "two\n");

        // 設定のタブを開いて閉じる。
        cx.dispatch_action(OpenSettings);
        cx.run_until_parked();
        assert!(workspace.read_with(cx, |w, _| w.settings_tab.is_some()));
        cx.dispatch_action(CloseTab);
        cx.run_until_parked();
        assert!(workspace.read_with(cx, |w, _| w.settings_tab.is_none()));

        // `wsctl` を無効にすると、待ち受けも拒否する。
        cx.update(|_, cx| {
            crate::settings::update(cx, |settings| settings.terminal_control_enabled = false)
        });
        cx.run_until_parked();
        assert!(!workspace.read_with(cx, |w, _| w.control.is_enabled()));
        pty.kill_all();
    }

    #[gpui::test]
    fn opens_tool_tabs_beside_the_terminal(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        cx.dispatch_action(SearchFolder);
        cx.run_until_parked();
        assert_eq!(sizes(&workspace, cx), [1, 1]);
        cx.dispatch_action(OpenSettings);
        cx.run_until_parked();
        // 2つ目は、同じ場所のタブになる。
        assert_eq!(sizes(&workspace, cx), [2, 1]);
        pty.kill_all();
    }

    #[gpui::test]
    fn lists_terminals_and_returns_to_the_chosen_one(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        cx.dispatch_action(ShowTerminals);
        cx.run_until_parked();
        let list = workspace.read_with(cx, |w, _| w.terminal_list.clone().unwrap());
        let session = list.read_with(cx, |list, _| {
            assert_eq!(list.rows().len(), 1);
            list.rows()[0].session.clone()
        });
        list.update(cx, |_, cx| cx.emit(ListEvent::Select(session.clone())));
        cx.run_until_parked();
        let current =
            workspace.update_in(cx, |workspace, window, cx| workspace.current(window, cx));
        let terminal = workspace.read_with(cx, |w, _| PanelId::from(w.tabs[0].entity_id()));
        assert_eq!(current, Some(terminal));
        pty.kill_all();
    }

    #[gpui::test]
    fn installs_the_bundled_skill_from_the_integration_tab(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        cx.dispatch_action(ShowAgents);
        cx.run_until_parked();
        let view = workspace.read_with(cx, |w, _| w.agents.clone().unwrap());
        let installed = root.join(".claude/skills/wsctl-terminals/SKILL.md");
        cx.update(|window, cx| {
            view.update(cx, |view, cx| view.install("workspace-claude", window, cx))
        });
        cx.run_until_parked();
        assert!(
            installed.is_file(),
            "{}",
            view.read_with(cx, |v, _| v.message.clone())
        );
        // 変更したファイルは、確認せずに上書きしない。
        std::fs::write(&installed, "mine").unwrap();
        cx.update(|window, cx| {
            view.update(cx, |view, cx| view.install("workspace-claude", window, cx))
        });
        cx.run_until_parked();
        cx.simulate_prompt_answer("キャンセル");
        cx.run_until_parked();
        assert_eq!(std::fs::read_to_string(&installed).unwrap(), "mine");
        pty.kill_all();
    }

    #[gpui::test]
    fn replaces_the_preview_tab_and_walks_the_history(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        let names = ["a.txt", "b.txt", "c.txt"];
        for name in names {
            std::fs::write(root.join(name), "x\n").unwrap();
        }
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        let explorer = workspace.read_with(cx, |w, _| w.explorer.clone().unwrap());
        let click = |cx: &mut VisualTestContext, name: &str, preview: bool| {
            let path = root.join(name);
            explorer.update(cx, |_, cx| cx.emit(ExplorerEvent::Open(path, preview)));
            cx.run_until_parked();
        };
        let open = |cx: &mut VisualTestContext| {
            workspace.read_with(cx, |w, cx| {
                w.editors
                    .iter()
                    .map(|tab| (tab.read(cx).name(), tab.read(cx).preview))
                    .collect::<Vec<_>>()
            })
        };
        let named = |name: &str, preview| (name.to_owned(), preview);
        click(cx, "a.txt", true);
        click(cx, "b.txt", true);
        assert_eq!(open(cx), [named("b.txt", true)]);
        // 2回目のクリックで固定する。
        click(cx, "b.txt", false);
        click(cx, "c.txt", true);
        assert_eq!(open(cx), [named("b.txt", false), named("c.txt", true)]);
        // 編集した仮開きは、固定する。
        cx.simulate_input("y");
        cx.run_until_parked();
        assert_eq!(open(cx)[1], named("c.txt", false));
        cx.dispatch_action(NavigateBack);
        cx.run_until_parked();
        let shown = workspace.update_in(cx, |w, window, cx| {
            let current = w.current(window, cx).and_then(|id| w.editor(id));
            current.map(|tab| tab.read(cx).name())
        });
        assert_eq!(shown.as_deref(), Some("b.txt"));
        cx.dispatch_action(CloseTab);
        cx.run_until_parked();
        assert_eq!(open(cx).len(), 1);
        cx.dispatch_action(ReopenClosed);
        cx.run_until_parked();
        assert_eq!(open(cx).len(), 2);
        pty.kill_all();
    }

    #[gpui::test]
    fn keeps_terminals_in_tab_groups_and_restores_them(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        let store = Store::new(data.path());
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(
                Some(root.clone()),
                pty.clone(),
                Some(store.clone()),
                window,
                cx,
            )
        });
        cx.run_until_parked();
        let state = |cx: &mut VisualTestContext| {
            (
                workspace.read_with(cx, |w, _| (w.sets.len(), w.set)),
                sizes(&workspace, cx),
            )
        };
        cx.dispatch_action(NewTerminal);
        cx.dispatch_action(NewGroup);
        cx.run_until_parked();
        assert_eq!(state(cx), ((2, 1), vec![]));
        cx.dispatch_action(NewTerminal);
        cx.run_until_parked();
        cx.dispatch_action(PreviousGroup);
        cx.run_until_parked();
        assert_eq!(state(cx), ((2, 0), vec![2]));
        // 今の端末を、次のグループへ移す。
        cx.dispatch_action(MoveToNextGroup);
        cx.run_until_parked();
        assert_eq!(state(cx), ((2, 1), vec![2]));
        cx.dispatch_action(RenameGroup);
        cx.run_until_parked();
        workspace.update_in(cx, |w, window, cx| {
            w.finish_group_rename(1, "build", window, cx);
            w.save(cx);
        });
        cx.run_until_parked();
        let saved = store.load(&root).unwrap();
        assert_eq!((saved.groups[1].name.as_str(), saved.active), ("build", 1));
        // 隠れたグループの端末へ移ると、そのグループを表示する。
        let hidden = workspace.read_with(cx, |w, cx| {
            let tab = w
                .tabs
                .iter()
                .find(|tab| w.group_of(PanelId::from(tab.entity_id()), cx) == Some(0));
            PanelId::from(tab.unwrap().entity_id())
        });
        workspace.update_in(cx, |w, window, cx| w.focus_panel(hidden, window, cx));
        cx.run_until_parked();
        assert_eq!(state(cx), ((2, 0), vec![1]));
        pty.kill_all();

        let pty = PtyManager::default();
        let (second, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), Some(store), window, cx)
        });
        cx.run_until_parked();
        assert_eq!(second.read_with(cx, |w, _| w.sets.len()), 2);
        assert_eq!(second.read_with(cx, |w, _| w.sets[1].name.clone()), "build");
        assert_eq!(second.read_with(cx, |w, _| w.tabs.len()), 3);
        second.update_in(cx, |w, window, cx| w.close_group(1, window, cx));
        cx.run_until_parked();
        if cx.has_pending_prompt() {
            cx.simulate_prompt_answer("グループを閉じる");
            cx.run_until_parked();
        }
        assert_eq!(
            second.read_with(cx, |w, _| (w.sets.len(), w.tabs.len())),
            (1, 1)
        );
        pty.kill_all();
    }

    #[gpui::test]
    fn replaces_in_the_folder_only_after_confirming(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        std::fs::write(root.join("a.txt"), "old\n").unwrap();
        std::fs::write(root.join("b.txt"), "old\n").unwrap();
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        // 未保存の変更があるファイルは、置換しない。
        workspace.update_in(cx, |w, window, cx| {
            w.open_file(&root.join("b.txt"), None, window, cx)
        });
        cx.run_until_parked();
        cx.simulate_input("mine ");
        cx.run_until_parked();
        cx.dispatch_action(SearchFolder);
        cx.run_until_parked();
        let view = workspace.read_with(cx, |w, _| w.search.clone().unwrap());
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.replacing = true;
                view.query
                    .update(cx, |input, cx| input.set_value("old", window, cx));
                view.replacement
                    .update(cx, |input, cx| input.set_value("new", window, cx));
                view.search(cx);
            })
        });
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |v, _| v.plan.len()), 2);
        workspace.update_in(cx, |w, window, cx| w.confirm_replace(window, cx));
        cx.run_until_parked();
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "old\n"
        );
        cx.simulate_prompt_answer("置換する");
        cx.run_until_parked();
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "new\n"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("b.txt")).unwrap(),
            "old\n"
        );
        pty.kill_all();
    }

    #[gpui::test]
    fn moves_several_marked_items_and_shows_git_marks(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        std::fs::create_dir(root.join("dest")).unwrap();
        for name in ["a.txt", "b.txt"] {
            std::fs::write(root.join(name), "x").unwrap();
        }
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        let explorer = workspace.read_with(cx, |w, _| w.explorer.clone().unwrap());
        explorer.update(cx, |explorer, cx| {
            explorer.show_changes(vec![(root.join("dest/new.rs"), 'U')], cx)
        });
        let marks = explorer.read_with(cx, |explorer, _| {
            (
                explorer.mark_of(&root.join("dest/new.rs")),
                explorer.mark_of(&root.join("dest")),
                explorer.mark_of(&root),
                explorer.mark_of(&root.join("a.txt")),
            )
        });
        assert_eq!(marks, (Some('U'), Some('•'), Some('•'), None));
        workspace.update_in(cx, |w, window, cx| {
            let op = FileOp::Paste {
                from: vec![root.join("a.txt"), root.join("b.txt")],
                dir: root.join("dest"),
                cut: true,
            };
            w.file_op(&op, window, cx)
        });
        cx.run_until_parked();
        assert!(root.join("dest/a.txt").is_file() && root.join("dest/b.txt").is_file());
        pty.kill_all();
    }

    #[gpui::test]
    fn saves_untitled_files_and_resolves_conflicts_by_comparing(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        std::fs::write(
            root.join(".editorconfig"),
            "[*]\nend_of_line=crlf\ninsert_final_newline=true\n",
        )
        .unwrap();
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        cx.dispatch_action(NewFile);
        cx.run_until_parked();
        cx.simulate_input("one");
        cx.run_until_parked();
        cx.dispatch_action(Save);
        cx.run_until_parked();
        cx.simulate_new_path_selection(|dir| Some(dir.join("new.txt")));
        cx.run_until_parked();
        let path = root.join("new.txt");
        // `.editorconfig` の改行で保存し、そのファイルのタブになる。
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\r\n");
        let editor = workspace.read_with(cx, |w, _| w.editors[0].clone());
        assert_eq!(
            editor.read_with(cx, |e, _| (e.name(), e.dirty)),
            ("new.txt".into(), false)
        );

        cx.simulate_input("mine");
        std::fs::write(&path, "theirs").unwrap();
        workspace.update_in(cx, |w, window, cx| {
            w.files_changed(std::slice::from_ref(&path), false, window, cx);
            w.compare_with_disk(editor.clone(), window, cx);
        });
        cx.run_until_parked();
        let view = workspace.read_with(cx, |w, _| w.compare.clone().unwrap());
        view.update(cx, |_, cx| cx.emit(CompareEvent::UseDisk(path.clone())));
        cx.run_until_parked();
        assert_eq!(
            editor.read_with(cx, |e, cx| (e.text(cx), e.dirty)),
            ("theirs".into(), false)
        );
        assert!(workspace.read_with(cx, |w, _| w.compare.is_none()));

        // フォルダーの外のファイルも開ける。
        let outside = tempfile::tempdir().unwrap();
        let file = canonicalize(outside.path()).unwrap().join("o.txt");
        std::fs::write(&file, "out").unwrap();
        workspace.update_in(cx, |w, window, cx| w.open_file(&file, None, window, cx));
        cx.run_until_parked();
        assert_eq!(workspace.read_with(cx, |w, _| w.editors.len()), 2);
        pty.kill_all();
    }

    #[gpui::test]
    fn marks_changes_and_shows_history_in_a_trusted_folder(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        let git = |args: &[&str]| {
            let output = std::process::Command::new("git")
                .current_dir(&root)
                .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
                .args(["-c", "commit.gpgsign=false"])
                .args(args)
                .output()
                .unwrap();
            assert!(output.status.success(), "{args:?}");
        };
        git(&["init", "-q", "-b", "main"]);
        let file = root.join("a.txt");
        std::fs::write(&file, "one\ntwo\n").unwrap();
        git(&["add", "a.txt"]);
        git(&["commit", "-qm", "first"]);
        std::fs::write(&file, "one\nTWO\n").unwrap();
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        workspace.update_in(cx, |w, window, cx| w.open_file(&file, None, window, cx));
        cx.run_until_parked();
        let editor = workspace.read_with(cx, |w, _| w.editors[0].clone());
        // 信頼するまでは、`git` を実行しない。
        assert!(editor.read_with(cx, |e, _| e.hunks.is_empty()));
        cx.dispatch_action(ShowGit);
        cx.run_until_parked();
        let view = workspace.read_with(cx, |w, _| w.git.clone().unwrap());
        cx.update(|window, cx| view.update(cx, |view, cx| view.ask_trust(window, cx)));
        cx.run_until_parked();
        cx.simulate_prompt_answer("信頼する");
        cx.run_until_parked();
        assert_eq!(editor.read_with(cx, |e, _| e.hunks.len()), 1);
        cx.update(|window, cx| {
            editor.update(cx, |e, cx| {
                e.go_to(2, 1, window, cx);
                e.revert_change(window, cx)
            })
        });
        cx.run_until_parked();
        assert_eq!(editor.read_with(cx, |e, cx| e.text(cx)), "one\ntwo\n");
        workspace.update_in(cx, |w, window, cx| w.show_history(None, window, cx));
        cx.run_until_parked();
        let history = workspace.read_with(cx, |w, _| w.history_view.clone().unwrap());
        history.update(cx, |history, cx| history.choose(0, cx));
        history.update(cx, |history, cx| history.choose(1, cx));
        assert!(history.read_with(cx, |h, _| h.rows.len() == 2 && !h.patch.is_empty()));
        workspace.update_in(cx, |w, window, cx| {
            w.focus_panel(PanelId::from(editor.entity_id()), window, cx)
        });
        cx.run_until_parked();
        cx.dispatch_action(ShowBlame);
        cx.run_until_parked();
        assert!(editor.read_with(cx, |e, _| e.blame));
        let blame = crate::history_view::blame(&root, &file).unwrap();
        assert!(blame.lines[0].as_ref().unwrap().starts_with("t, "));
        cx.dispatch_action(ShowBlame);
        assert!(editor.read_with(cx, |e, _| !e.blame));
        pty.kill_all();
    }

    #[gpui::test]
    fn previews_markdown_beside_the_editor_and_images_without_one(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        std::fs::write(root.join("a.md"), "# title\n").unwrap();
        std::fs::write(root.join("b.png"), b"\x89PNG\r\n\x1a\n").unwrap();
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        workspace.update_in(cx, |w, window, cx| {
            w.open_file(&root.join("a.md"), None, window, cx)
        });
        cx.run_until_parked();
        cx.dispatch_action(ShowPreview);
        cx.run_until_parked();
        assert_eq!(sizes(&workspace, cx), [1, 1, 1]);
        let editor = workspace.read_with(cx, |w, _| w.editors[0].clone());
        workspace.update_in(cx, |w, window, cx| {
            w.focus_panel(PanelId::from(editor.entity_id()), window, cx)
        });
        cx.run_until_parked();
        cx.simulate_input("more ");
        cx.run_until_parked();
        let preview = workspace.read_with(cx, |w, _| w.preview_view.clone().unwrap());
        assert!(preview.read_with(cx, |p, _| p.text.as_ref().unwrap().contains("more")));
        workspace.update_in(cx, |w, window, cx| {
            w.open_file(&root.join("b.png"), None, window, cx)
        });
        cx.run_until_parked();
        assert_eq!(
            preview.read_with(cx, |p, _| (p.text.is_none(), p.path.clone())),
            (true, root.join("b.png"))
        );
        assert_eq!(workspace.read_with(cx, |w, _| w.editors.len()), 1);
        pty.kill_all();
    }

    /// 診断、定義、整形に答える、試験用の言語サーバー。
    const FAKE_SERVER: &str = r#"#!/usr/bin/env python3
import json, sys
def send(message):
    body = json.dumps(dict(jsonrpc="2.0", **message)).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(body) + body)
    sys.stdout.buffer.flush()
def position(line, character):
    return {"line": line, "character": character}
span = {"start": position(0, 0), "end": position(0, 1)}
while True:
    length = 0
    while True:
        line = sys.stdin.buffer.readline()
        if not line: sys.exit()
        if line == b"\r\n": break
        name, value = line.split(b":", 1)
        if name.lower() == b"content-length": length = int(value)
    message = json.loads(sys.stdin.buffer.read(length))
    method = message.get("method")
    if method == "initialize":
        send({"id": message["id"], "result": {"capabilities": {"documentFormattingProvider": True}}})
    elif method == "textDocument/didOpen":
        uri = message["params"]["textDocument"]["uri"]
        send({"method": "textDocument/publishDiagnostics", "params": {"uri": uri, "diagnostics": [{"range": span, "severity": 1, "message": "broken"}]}})
    elif method == "textDocument/formatting":
        send({"id": message["id"], "result": [{"range": span, "newText": "X"}]})
    elif "id" in message:
        send({"id": message["id"], "result": None})
"#;

    #[gpui::test]
    fn an_allowed_language_server_reports_problems_and_formats(cx: &mut TestAppContext) {
        use sdedit_core::lsp::State;
        use std::os::unix::fs::PermissionsExt as _;
        init(cx);
        cx.executor().allow_parking();
        let folder = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let tools = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        let file = root.join("a.py");
        std::fs::write(&file, "a = 1\n").unwrap();
        let server = tools.path().join("server");
        std::fs::write(&server, FAKE_SERVER).unwrap();
        std::fs::set_permissions(&server, std::fs::Permissions::from_mode(0o755)).unwrap();
        cx.update(|cx| {
            crate::settings::update(cx, |settings| {
                settings.language_servers.insert(
                    "python".into(),
                    serde_json::json!({"enabled": true, "path": server}),
                );
            })
        });
        let pty = PtyManager::default();
        let store = Store::new(data.path());
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), Some(store), window, cx)
        });
        cx.run_until_parked();
        workspace.update_in(cx, |w, window, cx| w.open_file(&file, None, window, cx));
        let wait = |cx: &mut VisualTestContext, done: &dyn Fn(&Workspace) -> bool| {
            for _ in 0..500 {
                cx.run_until_parked();
                if workspace.read_with(cx, |w, _| done(w)) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("the language server did not answer");
        };
        let state = |w: &Workspace| {
            let languages = w.languages.as_ref().unwrap();
            languages
                .statuses
                .values()
                .next()
                .map(|status| status.state)
        };
        // 許可するまでは起動しない。
        wait(cx, &|w| state(w) == Some(State::Untrusted));
        cx.dispatch_action(ShowProblems);
        cx.run_until_parked();
        let view = workspace.read_with(cx, |w, _| w.language_view.clone().unwrap());
        cx.update(|_, cx| {
            view.update(cx, |_, cx| {
                cx.emit(crate::language_view::LanguageEvent::Server(
                    sdedit_core::lsp::Language::Python,
                    crate::language_view::ServerAction::Allow,
                ))
            })
        });
        cx.run_until_parked();
        cx.simulate_prompt_answer("許可する");
        wait(cx, &|w| {
            !w.languages
                .as_ref()
                .unwrap()
                .diagnostics
                .borrow()
                .is_empty()
        });
        assert_eq!(view.read_with(cx, |view, _| view.rows.len()), 1);
        let editor = workspace.read_with(cx, |w, _| w.editors[0].clone());
        workspace.update_in(cx, |w, window, cx| {
            w.focus_panel(PanelId::from(editor.entity_id()), window, cx)
        });
        cx.run_until_parked();
        cx.dispatch_action(FormatDocument);
        for _ in 0..500 {
            cx.run_until_parked();
            if editor.read_with(cx, |e, cx| e.text(cx)) == "X = 1\n" {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(editor.read_with(cx, |e, cx| e.text(cx)), "X = 1\n");
        workspace.update(cx, |w, _| w.end());
    }

    /// 実際のサーバーでの確認。場所を環境変数で渡して `--ignored` で実行する。
    #[gpui::test]
    #[ignore = "needs installed language servers"]
    fn real_language_servers_answer(cx: &mut TestAppContext) {
        use sdedit_core::lsp::{trust, Language, Query, State};
        init(cx);
        cx.executor().allow_parking();
        for (variable, name, language, file, source) in [
            (
                "SDEDIT_TSC",
                "typescript",
                Language::TypeScript,
                "a.ts",
                "export function add(a: number) { return a; }\nconst total: string = add(1);\n",
            ),
            (
                "SDEDIT_PYRIGHT",
                "python",
                Language::Python,
                "a.py",
                "def add(a: int) -> int: return a\ntotal: str = add(1)\n",
            ),
        ] {
            let Ok(program) = std::env::var(variable) else {
                continue;
            };
            let program = std::path::PathBuf::from(program);
            let folder = tempfile::tempdir().unwrap();
            let data = tempfile::tempdir().unwrap();
            let root = canonicalize(folder.path()).unwrap();
            let file = root.join(file);
            std::fs::write(&file, source).unwrap();
            let entry = trust::Entry {
                path: root.clone(),
                language,
                program: program.clone(),
            };
            trust::add(data.path(), entry).unwrap();
            cx.update(|cx| {
                crate::settings::update(cx, |settings| {
                    settings
                        .language_servers
                        .insert(name.into(), serde_json::json!({"path": program}));
                })
            });
            let pty = PtyManager::default();
            let store = Store::new(data.path());
            let (workspace, cx) = cx.add_window_view(|window, cx| {
                Workspace::new(Some(root.clone()), pty.clone(), Some(store), window, cx)
            });
            cx.run_until_parked();
            workspace.update_in(cx, |w, window, cx| w.open_file(&file, None, window, cx));
            let mut ready = false;
            for _ in 0..3000 {
                cx.run_until_parked();
                ready = workspace.read_with(cx, |w, _| {
                    let languages = w.languages.as_ref().unwrap();
                    !languages.diagnostics.borrow().is_empty()
                        && languages
                            .statuses
                            .get(&language)
                            .is_some_and(|status| status.state == State::Ready)
                });
                if ready {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            let servers = workspace.read_with(cx, |w, _| {
                let languages = w.languages.as_ref().unwrap();
                eprintln!("{name}: {:?}", languages.statuses);
                eprintln!("{name}: {:?}", languages.diagnostics);
                languages.servers.clone()
            });
            assert!(ready, "{name} did not report problems");
            // 2行目の `add` の呼び出し。
            let at = serde_json::json!({
                "position": {"line": 1, "character": source.lines().nth(1).unwrap().find("add").unwrap() + 1}
            });
            for query in [Query::Hover, Query::Definition, Query::References] {
                let mut params = at.clone();
                params["context"] = serde_json::json!({"includeDeclaration": true});
                let found = servers.query(&file, query, params);
                eprintln!("{name} {query:?}: {found:?}");
                assert!(
                    found.is_ok_and(|found| !found.is_null()),
                    "{name} {query:?}"
                );
            }
            let found = servers.query(&file, Query::Symbols, serde_json::json!({}));
            let symbols = crate::language::symbols(&found.expect("symbols"));
            assert!(
                symbols.iter().any(|(name, _)| name.trim() == "add"),
                "{name} {symbols:?}"
            );
            workspace.update(cx, |w, _| w.end());
        }
    }

    #[gpui::test]
    fn comments_are_sent_to_a_terminal_only_after_confirmation(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        let file = root.join("a.txt");
        std::fs::write(&file, "one\ntwo\n").unwrap();
        let pty = PtyManager::default();
        let store = Store::new(data.path());
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), Some(store), window, cx)
        });
        cx.run_until_parked();
        workspace.update_in(cx, |w, window, cx| w.open_file(&file, None, window, cx));
        cx.run_until_parked();
        cx.dispatch_action(AddComment);
        cx.run_until_parked();
        cx.simulate_input("why");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        let view = workspace.read_with(cx, |w, _| w.comments_view.clone().unwrap());
        assert_eq!(view.read_with(cx, |v, _| v.comments.len()), 1);
        cx.update(|_, cx| {
            view.update(cx, |_, cx| {
                cx.emit(crate::agent_view::CommentsEvent::SendUnsent)
            })
        });
        cx.run_until_parked();
        let dialog = workspace.read_with(cx, |w, _| w.send_dialog.clone().unwrap());
        assert!(dialog.read_with(cx, |d, cx| d.text.read(cx).value().contains("a.txt:1")));
        let set = |cx: &mut VisualTestContext, value: &'static str| {
            cx.update(|window, cx| {
                let text = dialog.read(cx).text.clone();
                text.update(cx, |text, cx| text.set_value(value, window, cx));
            })
        };
        // 送れない内容では、閉じない。
        set(cx, " ");
        dialog.update(cx, |dialog, cx| dialog.send(cx));
        cx.run_until_parked();
        assert!(workspace.read_with(cx, |w, _| w.send_dialog.is_some()));
        set(cx, "a.txt:1 why");
        dialog.update(cx, |dialog, cx| dialog.send(cx));
        cx.run_until_parked();
        assert!(workspace.read_with(cx, |w, _| w.send_dialog.is_none()));
        assert!(view.read_with(cx, |v, _| v.comments[0].sent));
        pty.kill_all();
    }

    #[gpui::test]
    fn the_palette_and_changed_keys_run_commands(cx: &mut TestAppContext) {
        init(cx);
        cx.update(|cx| crate::commands::init(None, true, cx));
        let folder = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        let shown =
            |cx: &mut VisualTestContext| workspace.read_with(cx, |w, _| w.shortcuts_view.is_some());
        cx.simulate_keystrokes("cmd-shift-p");
        cx.run_until_parked();
        cx.simulate_input("keyboard short");
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(shown(cx));
        assert!(workspace.read_with(cx, |w, _| w.palette.is_none()));
        let view = workspace.read_with(cx, |w, _| w.shortcuts_view.clone().unwrap());
        let index = crate::commands::COMMANDS
            .iter()
            .position(|command| command.id == "toggle-explorer")
            .unwrap();
        // 押したキーは、割り当てだけに使い、今の操作は実行しない。
        view.update(cx, |view, cx| view.record(index, cx));
        cx.simulate_keystrokes("cmd-shift-u");
        cx.run_until_parked();
        let sidebar = |cx: &mut VisualTestContext| workspace.read_with(cx, |w, _| w.sidebar);
        assert!(sidebar(cx));
        cx.simulate_keystrokes("cmd-shift-u");
        cx.run_until_parked();
        assert!(!sidebar(cx));
        // 前のキーは外れる。
        cx.simulate_keystrokes("cmd-b");
        cx.run_until_parked();
        assert!(!sidebar(cx));
        // 使われているキーは、割り当てない。
        view.update(cx, |view, cx| view.record(index, cx));
        cx.simulate_keystrokes("cmd-s");
        cx.run_until_parked();
        assert!(view.read_with(cx, |view, _| view.message.contains("save")));
        view.update(cx, |view, cx| view.replace(Default::default(), cx));
        cx.simulate_keystrokes("cmd-b");
        cx.run_until_parked();
        assert!(sidebar(cx));
        pty.kill_all();
    }

    #[gpui::test]
    fn a_new_file_from_the_command_line_is_saved_without_asking(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        let file = root.join("new.txt");
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        workspace.update_in(cx, |w, window, cx| w.open_path(&file, None, window, cx));
        cx.run_until_parked();
        assert!(!file.exists());
        cx.simulate_input("hello");
        cx.dispatch_action(Save);
        cx.run_until_parked();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "hello");
        pty.kill_all();
    }

    /// TypeScript の自動 import の補完とクイックフィックスの応答を確かめる。
    #[gpui::test]
    #[ignore = "needs installed language servers"]
    fn real_typescript_offers_imports(cx: &mut TestAppContext) {
        use sdedit_core::lsp::{trust, Language, Query, State};
        init(cx);
        cx.executor().allow_parking();
        let program = std::path::PathBuf::from(std::env::var("SDEDIT_TSC").unwrap());
        let folder = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        std::fs::write(root.join("tsconfig.json"), "{}").unwrap();
        std::fs::write(root.join("lib.ts"), "export function greet() {}\n").unwrap();
        let file = root.join("a.ts");
        std::fs::write(&file, "gree\ngreet();\n").unwrap();
        trust::add(
            data.path(),
            trust::Entry {
                path: root.clone(),
                language: Language::TypeScript,
                program: program.clone(),
            },
        )
        .unwrap();
        cx.update(|cx| {
            crate::settings::update(cx, |settings| {
                settings
                    .language_servers
                    .insert("typescript".into(), serde_json::json!({"path": program}));
            })
        });
        let pty = PtyManager::default();
        let store = Store::new(data.path());
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), Some(store), window, cx)
        });
        cx.run_until_parked();
        workspace.update_in(cx, |w, window, cx| w.open_file(&file, None, window, cx));
        for _ in 0..3000 {
            cx.run_until_parked();
            if workspace.read_with(cx, |w, _| {
                let languages = w.languages.as_ref().unwrap();
                !languages.diagnostics.borrow().is_empty()
                    && languages
                        .statuses
                        .get(&Language::TypeScript)
                        .is_some_and(|status| status.state == State::Ready)
            }) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let (servers, diagnostics) = workspace.read_with(cx, |w, _| {
            let languages = w.languages.as_ref().unwrap();
            (
                languages.servers.clone(),
                languages.diagnostics.borrow()[&file].clone(),
            )
        });
        let found = servers
            .query(
                &file,
                Query::Completion,
                serde_json::json!({"position": {"line": 0, "character": 4}}),
            )
            .unwrap();
        let item = found["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["label"] == "greet")
            .cloned()
            .expect("an auto import item");
        eprintln!("item: {item}");
        let resolved = servers.query(&file, Query::Resolve, item);
        eprintln!("resolved: {resolved:?}");
        let diagnostic = diagnostics
            .iter()
            .find(|diagnostic| diagnostic.range.start.line == 1)
            .unwrap();
        let actions = servers.query(
            &file,
            Query::CodeActions,
            serde_json::json!({
                "range": diagnostic.range,
                "context": {"diagnostics": [diagnostic]},
            }),
        );
        eprintln!("actions: {actions:?}");
        // エディタで補完を確定すると、import の行も入る。
        let editor = workspace.read_with(cx, |w, _| w.editors[0].clone());
        cx.update(|window, cx| {
            editor.update(cx, |editor, cx| {
                editor.state.update(cx, |state, cx| {
                    state.set_cursor_position(lsp_types::Position::new(0, 3), window, cx);
                    state.focus(window, cx);
                })
            })
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("delete");
        cx.simulate_input("e");
        for _ in 0..50 {
            cx.run_until_parked();
            std::thread::sleep(Duration::from_millis(10));
        }
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        let text = editor.read_with(cx, |e, cx| e.text(cx));
        assert!(text.contains("import { greet } from \"./lib\";"), "{text}");
        workspace.update(cx, |w, _| w.end());
    }

    /// 実際の `wsctl` を端末の中で実行する。
    #[gpui::test]
    #[ignore = "needs a built wsctl"]
    fn real_wsctl_commands_run_inside_a_terminal(cx: &mut TestAppContext) {
        init(cx);
        cx.executor().allow_parking();
        let wsctl = std::env::var("SDEDIT_WSCTL").unwrap();
        let folder = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        std::fs::write(root.join("a.txt"), "one\ntwo\n").unwrap();
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        let session = workspace.read_with(cx, |w, cx| w.tabs[0].read(cx).id.clone());
        let script = r#"
w="$1"; exec > out.txt 2>&1
echo "ping $($w ping)"
echo "list $($w list | wc -l | tr -d ' ')"
$w status
$w open a.txt 2 1
new=$($w split right) && echo "split $new"
$w split left; $w split up; $w split down /bin/sleep 30
$w notify completed done
$w wait "$APP_PANE_ID" --timeout 5
echo "hook $(echo '{}' | $w hook gemini waiting)"
$w status
echo "count $($w list | wc -l | tr -d ' ')"
$w send "$new" "echo sent > sent.txt" && echo send-ok
$w send --enter "$new" x
echo done
"#;
        std::fs::write(root.join("run.sh"), script).unwrap();
        std::thread::sleep(Duration::from_secs(2));
        pty.write(&session, &format!("/bin/sh run.sh '{wsctl}'\r"))
            .unwrap();
        let output = || std::fs::read_to_string(root.join("out.txt")).unwrap_or_default();
        for _ in 0..3000 {
            cx.run_until_parked();
            if output().ends_with("done\n") {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let output = output();
        let (terminals, opened) = workspace.read_with(cx, |w, cx| {
            let opened = w
                .editors
                .iter()
                .map(|tab| tab.read(cx).document.path.clone());
            (w.tabs.len(), opened.collect::<Vec<_>>())
        });
        for expected in [
            "ping ok",
            "split ",
            "state=completed",
            "hook {}",
            "state=waiting",
            "count 5",
            "send-ok",
            "Enter submission is not allowed",
            "done",
        ] {
            assert!(output.contains(expected), "{expected}: {output}");
        }
        assert_eq!(terminals, 5, "{output}");
        assert_eq!(opened, [root.join("a.txt")], "{output}");
        pty.kill_all();
    }

    #[gpui::test]
    fn pinned_tabs_move_to_the_left(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        for name in ["a", "b", "c"] {
            std::fs::write(root.join(name), name).unwrap();
        }
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        for name in ["a", "b", "c"] {
            workspace.update_in(cx, |w, window, cx| {
                w.open_path(&root.join(name), None, window, cx)
            });
            cx.run_until_parked();
        }
        let order = |cx: &mut gpui::VisualTestContext| {
            workspace.read_with(cx, |w, cx| {
                let (panels, _) = w
                    .groups(cx)
                    .into_iter()
                    .find(|(panels, _)| w.editor(panels[0]).is_some())
                    .unwrap();
                panels
                    .into_iter()
                    .map(|id| w.editor(id).unwrap().read(cx).name())
                    .collect::<String>()
            })
        };
        assert_eq!(order(cx), "abc");
        cx.dispatch_action(TogglePin);
        cx.run_until_parked();
        assert_eq!(order(cx), "cab");
        workspace.update_in(cx, |w, window, cx| {
            w.open_path(&root.join("b"), None, window, cx)
        });
        cx.run_until_parked();
        cx.dispatch_action(TogglePin);
        cx.run_until_parked();
        assert_eq!(order(cx), "cba");
        pty.kill_all();
    }

    #[gpui::test]
    fn restores_a_layout_imported_from_the_current_version(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let source = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        std::fs::write(root.join("a.txt"), "a").unwrap();
        let tab = |id: &str, kind: &str| serde_json::json!({"id": id, "kind": kind, "filePath": root.join("a.txt")});
        let leaf =
            |id: &str| serde_json::json!({"type": "leaf", "size": 400, "data": {"views": [id]}});
        let workset = |id: &str, views: &[(&str, &str)]| {
            serde_json::json!({"id": id, "name": id,
                "tabs": views.iter().map(|(id, kind)| tab(id, kind)).collect::<Vec<_>>(),
                "dockviewLayout": {"grid": {"orientation": "HORIZONTAL", "root": {"type": "branch",
                    "data": views.iter().map(|(id, _)| leaf(id)).collect::<Vec<_>>()}}}})
        };
        let saved = serde_json::json!({"version": 2, "activeWorksetId": "second", "worksets": [
            workset("first", &[("e", "editor"), ("t", "terminal")]),
            workset("second", &[("u", "terminal")]),
        ]});
        let key = format!("sdedit.workspace.v2:{}", root.display());
        let export = serde_json::json!({"version": 1, "items": {key: saved.to_string()}});
        std::fs::write(
            source.path().join(crate::migrate::EXPORT),
            export.to_string(),
        )
        .unwrap();
        let imported = crate::migrate::import(source.path(), data.path()).unwrap();
        assert_eq!(imported.layouts, 1);
        let pty = PtyManager::default();
        let store = Store::new(data.path());
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), Some(store), window, cx)
        });
        cx.run_until_parked();
        workspace.read_with(cx, |w, cx| {
            assert_eq!((w.sets.len(), w.set), (2, 1));
            assert_eq!((w.tabs.len(), w.editors.len()), (2, 1));
            assert_eq!(w.groups(cx).len(), 1);
        });
        pty.kill_all();
    }

    #[gpui::test]
    fn closes_the_tab_whose_button_is_clicked(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let root = canonicalize(folder.path()).unwrap();
        std::fs::write(root.join("a.txt"), "a\n").unwrap();
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        workspace.update_in(cx, |w, window, cx| {
            w.open_file(&root.join("a.txt"), None, window, cx)
        });
        cx.run_until_parked();
        let id = workspace.read_with(cx, |w, _| w.editors[0].entity_id());
        let selector: &'static str = format!("close-tab-{id}").leak();
        let button = cx.debug_bounds(selector).expect("close button");
        cx.simulate_click(button.center(), gpui::Modifiers::none());
        cx.run_until_parked();
        assert_eq!(workspace.read_with(cx, |w, _| w.editors.len()), 0);
        pty.kill_all();
    }

    #[gpui::test]
    fn maximizes_the_pane_after_a_tab_is_dragged_to_split(cx: &mut TestAppContext) {
        init(cx);
        let folder = tempfile::tempdir().unwrap();
        let pty = PtyManager::default();
        let root = canonicalize(folder.path()).unwrap();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        cx.dispatch_action(NewTerminal);
        cx.run_until_parked();
        let tab = cx.debug_bounds("dock-tab-1").expect("tab");
        let zoom = cx.debug_bounds("zoom").unwrap();
        let to = cx.update(|window, _| {
            let size = window.viewport_size();
            gpui::point(size.width - px(20.), size.height / 2.)
        });
        let (left, none) = (gpui::MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_down(tab.center(), left, none);
        cx.simulate_mouse_move(tab.center() + gpui::point(px(20.), px(20.)), left, none);
        cx.simulate_mouse_move(to, left, none);
        cx.simulate_mouse_up(to, left, none);
        cx.run_until_parked();
        assert_eq!(workspace.read_with(cx, |w, cx| w.groups(cx).len()), 2);
        cx.simulate_click(zoom.center(), none);
        cx.run_until_parked();
        assert!(workspace.read_with(cx, |w, cx| w.area.read(cx).is_zoomed()));
        pty.kill_all();
    }

    #[gpui::test]
    fn switches_groups_wraps_and_zooms_from_the_keyboard(cx: &mut TestAppContext) {
        init(cx);
        cx.update(|cx| crate::commands::init(None, true, cx));
        let folder = tempfile::tempdir().unwrap();
        let pty = PtyManager::default();
        let root = canonicalize(folder.path()).unwrap();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(root.clone()), pty.clone(), None, window, cx)
        });
        cx.run_until_parked();
        cx.dispatch_action(NewGroup);
        cx.run_until_parked();
        let shown = |cx: &mut VisualTestContext| workspace.read_with(cx, |w, _| w.set);
        assert_eq!(shown(cx), 1);
        cx.simulate_keystrokes("cmd-1");
        assert_eq!(shown(cx), 0);
        cx.simulate_keystrokes("cmd-9");
        assert_eq!(shown(cx), 0);
        cx.simulate_keystrokes("cmd-shift-e");
        cx.run_until_parked();
        cx.simulate_input("2");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(shown(cx), 1);
        let settings = |cx: &mut VisualTestContext| cx.update(|_, cx| crate::settings::get(cx));
        let size = settings(cx).editor_font_size;
        // 実際のキーボードでは ⌥Z に文字「Ω」が付く。入力にせず、割り当てを実行する。
        cx.simulate_keystrokes("alt-z->Ω cmd-= cmd-=");
        assert!(settings(cx).editor_word_wrap);
        assert_eq!(settings(cx).editor_font_size, size + 2);
        cx.simulate_keystrokes("cmd-- cmd-0");
        assert_eq!(settings(cx).editor_font_size, size);
        // エディタに入力できる状態でも、文字を入れずに割り当てを実行する。
        let file = root.join("a.txt");
        std::fs::write(&file, "abc\n").unwrap();
        workspace.update_in(cx, |w, window, cx| w.open_file(&file, None, window, cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("alt-z->Ω");
        assert!(!settings(cx).editor_word_wrap);
        let text = workspace.update_in(cx, |w, window, cx| {
            let editor = w.current_editor(window, cx).unwrap();
            editor.read(cx).state.read(cx).value().to_string()
        });
        assert_eq!(text, "abc\n");
        pty.kill_all();
    }
}
