//! ウィンドウの中身。端末をドックに並べ、分割、タブ、最大化、フォーカスの移動を扱う（LY1）。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{
    actions, div, rgb, App, Context, Entity, EventEmitter, FocusHandle, Focusable, Global,
    PromptLevel, SharedString, Window,
};
use gpui_kit::component::dock::{
    register_panel, BasePanel, BasePanelView, DockArea, DockAreaState, DockPlacement, DockSkin,
    InsertTarget, NodeId, PaneRef, Panel, PanelEvent, PanelHandle, PanelId, PanelState, PanelStyle,
};
use gpui_kit::component::Placement;
use sdedit_control::Direction;
use sdedit_core::{
    control_server::ControlServer,
    i18n,
    pty_manager::{PtyLaunch, PtyManager},
    terminal_control::{generate_session_id, TerminalControl},
};

use crate::control::{Command, Handler};
use crate::layout::{self, SavedTerminal, Store, TERMINAL_PANEL};
use crate::status::{Activity, Event, State};
use crate::terminal::{Signal, TerminalEvent, TerminalView};

/// 前面のプロセスを調べる間隔。
const FOREGROUND_INTERVAL: Duration = Duration::from_millis(500);

actions!(
    terminal,
    [
        NewTerminal,
        SplitRight,
        SplitDown,
        CloseTerminal,
        ToggleEnter,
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
    name: SharedString,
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
            name: self.name.to_string(),
            cwd: self.cwd.clone(),
        }
        .state()
    }

    // 閉じる操作は、実行中の確認があるため `CloseTerminal` だけにする。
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

impl Panel for TerminalTab {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        format!("{} · {}", self.name, self.activity.state.label())
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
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
    _skin: Rc<DockSkin>,
    tabs: Vec<Entity<TerminalTab>>,
    opened: usize,
    focus: FocusHandle,
    control: Arc<TerminalControl>,
    /// `wsctl` の待ち受け。ウィンドウと一緒に閉じる。
    server: Option<ControlServer>,
    started: Instant,
    store: Option<Store>,
    /// 最後に保存した配置。変わった時だけ書き込む。
    saved: Option<DockAreaState>,
}

impl Workspace {
    pub fn new(
        folder: Option<PathBuf>,
        pty: PtyManager,
        store: Option<Store>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (area, skin) = DockSkin::dock_area("workspace", None, window, cx);
        skin.set_panel_style(PanelStyle::TabBar, cx);
        area.update(cx, |area, cx| area.set_center_emptiable(true, window, cx));
        let control: Arc<TerminalControl> = Arc::default();
        let (commands, received) = async_channel::unbounded();
        let server = folder.as_ref().and_then(|root| {
            let handler = Handler {
                pty: pty.clone(),
                control: control.clone(),
                root: root.clone(),
                commands,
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
        cx.spawn(async move |workspace, cx| loop {
            cx.background_executor().timer(FOREGROUND_INTERVAL).await;
            if workspace
                .update(cx, |workspace, cx| workspace.watch(cx))
                .is_err()
            {
                break;
            }
        })
        .detach();
        let mut workspace = Self {
            folder,
            pty,
            area,
            _skin: skin,
            tabs: Vec::new(),
            opened: 0,
            focus: cx.focus_handle(),
            control,
            server,
            started: Instant::now(),
            store,
            saved: None,
        };
        window.focus(&workspace.focus, cx);
        if !workspace.restore(window, cx) {
            workspace.open(None, window, cx);
        }
        cx.on_app_quit(|workspace, cx| {
            workspace.save(cx);
            async {}
        })
        .detach();
        let this = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            let _ = this.update(cx, |workspace, cx| workspace.save(cx));
            true
        });
        workspace
    }

    /// 保存した配置があれば、端末を開き直して並べる。
    fn restore(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let (Some(store), Some(folder)) = (&self.store, self.folder.clone()) else {
            return false;
        };
        let Some(mut state) = store.load(&folder) else {
            return false;
        };
        let mut panels = HashMap::new();
        let mut opened = 0;
        for saved in layout::terminals(&state.center) {
            // 消えたフォルダーや、ワークスペースの外は、ルートで開く。
            let cwd = if saved.cwd.starts_with(&folder) && saved.cwd.is_dir() {
                saved.cwd.clone()
            } else {
                folder.clone()
            };
            let id = generate_session_id();
            let number = saved.name.rsplit('-').next();
            opened = opened.max(number.and_then(|n| n.parse().ok()).unwrap_or(0));
            let launch = PtyLaunch::DefaultShell;
            if let Some(tab) = self.spawn(id, saved.name.into(), cwd, launch, window, cx) {
                let panel: Arc<dyn BasePanelView> = Arc::new(PanelHandle::new(tab));
                panels.insert(saved.key, panel);
            }
        }
        let Some(center) = layout::prune(&state.center, &|key| panels.contains_key(key)) else {
            return false;
        };
        state.center = center;
        self.opened = opened.max(self.tabs.len());
        cx.set_global(Restoring(panels));
        register_panel(cx, TERMINAL_PANEL, |context, _, cx| {
            let saved = SavedTerminal::read(context.state());
            saved
                .and_then(|saved| cx.global_mut::<Restoring>().0.remove(&saved.key))
                .expect("every terminal in the pruned layout was prepared")
        });
        let loaded = self
            .area
            .update(cx, |area, cx| area.load(state, window, cx));
        if let Err(error) = loaded {
            eprintln!("restore the layout: {error}");
        }
        if let Some((panels, active)) = self.groups(cx).first() {
            self.focus_panel(panels[*active], window, cx);
        }
        !self.tabs.is_empty()
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let (Some(store), Some(folder)) = (&self.store, &self.folder) else {
            return;
        };
        let state = self.area.read(cx).dump(cx);
        if self.saved.as_ref() == Some(&state) {
            return;
        }
        match store.save(folder, &state) {
            Ok(()) => self.saved = Some(state),
            Err(error) => eprintln!("save the layout: {error}"),
        }
    }

    /// 端末を開く。`split` があれば、今の端末の横か下に分ける。なければ同じ場所のタブにする。
    fn open(&mut self, split: Option<Placement>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        let request = Open {
            target: self.current(window, cx),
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
        let name = format!("term-{}", self.opened + 1);
        let Some(tab) = self.spawn(id, name.into(), cwd, launch, window, cx) else {
            return;
        };
        self.opened += 1;
        let panel: Arc<dyn BasePanelView> = Arc::new(PanelHandle::new(tab.clone()));
        let panel_id = PanelId::from(tab.entity_id());
        self.area.update(cx, |area, cx| {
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
        name: SharedString,
        cwd: PathBuf,
        launch: PtyLaunch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Entity<TerminalTab>> {
        let socket = self.server.as_ref().map(ControlServer::socket_path);
        let pty = self.pty.clone();
        let view = TerminalView::new(id.clone(), pty, &cwd, launch, socket, window, cx)
            .map_err(|error| eprintln!("start a terminal: {error}"))
            .ok()?;
        self.control.set_title(&id, &name, false);
        cx.subscribe(&view, {
            let id = id.clone();
            move |workspace, _, event: &TerminalEvent, cx| workspace.observe(&id, event, cx)
        })
        .detach();
        let tab = cx.new(|_| TerminalTab {
            name,
            activity: Activity::new("Terminal started"),
            id,
            cwd,
            pty: self.pty.clone(),
            view,
        });
        self.tabs.push(tab.clone());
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
        let changed = tab.update(cx, |tab, cx| {
            let before = tab.activity.state;
            tab.activity.advance(event, now);
            (before != tab.activity.state).then(|| {
                cx.notify();
                tab.activity.state
            })
        });
        if let Some(state) = changed {
            self.control.set_status(session, state.name());
            // タブの帯はドックが描くため、ドックにも描き直しを伝える。
            self.area.update(cx, |_, cx| cx.notify());
        }
    }

    fn observe(&mut self, session: &str, event: &TerminalEvent, cx: &mut Context<Self>) {
        let event = match event {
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
    fn watch(&mut self, cx: &mut Context<Self>) {
        for (session, foreground) in self.pty.foregrounds() {
            self.advance(&session, Event::Foreground(foreground), cx);
            self.advance(&session, Event::Tick, cx);
            self.follow_cwd(&session, cx);
        }
        self.save(cx);
    }

    fn follow_cwd(&mut self, session: &str, cx: &mut Context<Self>) {
        let cwd = self
            .pty
            .metadata(session, false)
            .ok()
            .and_then(|metadata| metadata.cwd);
        if let (Some(cwd), Some(tab)) = (cwd, self.tab(session, cx)) {
            tab.update(cx, |tab, _| tab.cwd = Path::new(&cwd).into());
        }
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
            } => self.advance(&pane, Event::Signal(state, message), cx),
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
        let Some(current) = self.current(window, cx) else {
            return;
        };
        let Some(tab) = self
            .tabs
            .iter()
            .find(|tab| PanelId::from(tab.entity_id()) == current)
        else {
            return;
        };
        let (session, view) = (tab.read(cx).id.clone(), tab.read(cx).view.clone());
        let allow = !self.control.is_enter_allowed(&session);
        self.control.set_enter_allowed(&session, allow);
        view.update(cx, |view, _| view.allow_enter = allow);
    }

    /// フォーカスのある端末。
    fn current(&self, window: &Window, cx: &App) -> Option<PanelId> {
        self.tabs
            .iter()
            .find(|tab| Focusable::focus_handle(tab.read(cx), cx).contains_focused(window, cx))
            .map(|tab| PanelId::from(tab.entity_id()))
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
        self.area
            .update(cx, |area, cx| area.select_panel(panel, window, cx));
        if let Some(tab) = self
            .tabs
            .iter()
            .find(|tab| PanelId::from(tab.entity_id()) == panel)
        {
            let focus = Focusable::focus_handle(tab.read(cx), cx);
            window.focus(&focus, cx);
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
        let Some(current) = self.current(window, cx) else {
            return;
        };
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
            i18n::confirm_terminal_close(true),
            None,
            &["閉じる", "キャンセル"],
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
        self.area
            .update(cx, |area, cx| area.remove_panel(tab, window, cx));
        // 残った端末のうち、表示中のものにフォーカスを移す。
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let base = div()
            .size_full()
            .track_focus(&self.focus)
            .key_context("Workspace")
            .on_action(cx.listener(|this, _: &NewTerminal, window, cx| this.open(None, window, cx)))
            .on_action(cx.listener(|this, _: &SplitRight, window, cx| {
                this.open(Some(Placement::Right), window, cx)
            }))
            .on_action(cx.listener(|this, _: &SplitDown, window, cx| {
                this.open(Some(Placement::Bottom), window, cx)
            }))
            .on_action(cx.listener(|this, _: &CloseTerminal, window, cx| this.close(window, cx)))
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
            .bg(rgb(0x1f2329))
            .text_color(rgb(0xc9d1d9));
        if !self.tabs.is_empty() {
            return base.child(self.area.clone());
        }
        let hint = if self.folder.is_some() {
            "端末はありません。メニューの「ターミナル」から開きます"
        } else {
            "No folder"
        };
        base.flex().items_center().justify_center().child(hint)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualTestContext};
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
            cx.dispatch_action(CloseTerminal);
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
        first.update(window, |workspace, cx| workspace.watch(cx));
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
                    (tab.name.to_string(), tab.cwd.clone())
                })
                .collect()
        });
        assert_eq!(
            restored,
            [
                ("term-1".into(), root.clone()),
                ("term-2".into(), root.clone()),
                ("term-3".into(), root.join("sub")),
            ]
        );
        // 続きの番号で開く。
        window.dispatch_action(NewTerminal);
        let name = second.read_with(window, |workspace, cx| {
            workspace.tabs[3].read(cx).name.to_string()
        });
        assert_eq!(name, "term-4");
        pty.kill_all();
    }
}
