//! ウィンドウの中身。端末をドックに並べ、分割、タブ、最大化、フォーカスの移動を扱う（LY1）。

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::*;
use gpui::{
    actions, div, rgb, App, Context, Entity, EventEmitter, FocusHandle, Focusable, PromptLevel,
    SharedString, Window,
};
use gpui_kit::component::dock::{
    BasePanel, BasePanelView, DockArea, DockPlacement, DockSkin, InsertTarget, NodeId, PaneRef,
    Panel, PanelEvent, PanelHandle, PanelId, PanelStyle,
};
use gpui_kit::component::Placement;
use sdedit_core::{i18n, pty_manager::PtyManager};

use crate::terminal::TerminalView;

actions!(
    terminal,
    [
        NewTerminal,
        SplitRight,
        SplitDown,
        CloseTerminal,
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

/// ドックの1枚分。
pub struct TerminalTab {
    title: SharedString,
    id: String,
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
        "Terminal"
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
        self.title.clone()
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

pub struct Workspace {
    folder: Option<PathBuf>,
    pty: PtyManager,
    area: Entity<DockArea>,
    _skin: Rc<DockSkin>,
    tabs: Vec<Entity<TerminalTab>>,
    opened: usize,
    focus: FocusHandle,
}

impl Workspace {
    pub fn new(
        folder: Option<PathBuf>,
        pty: PtyManager,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (area, skin) = DockSkin::dock_area("workspace", None, window, cx);
        skin.set_panel_style(PanelStyle::TabBar, cx);
        area.update(cx, |area, cx| area.set_center_emptiable(true, window, cx));
        let mut workspace = Self {
            folder,
            pty,
            area,
            _skin: skin,
            tabs: Vec::new(),
            opened: 0,
            focus: cx.focus_handle(),
        };
        window.focus(&workspace.focus, cx);
        workspace.open(None, window, cx);
        workspace
    }

    /// 端末を開く。`split` があれば、今の端末の横か下に分ける。なければ同じ場所のタブにする。
    fn open(&mut self, split: Option<Placement>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        let target = self.current(window, cx).and_then(|id| self.node_of(id, cx));
        self.opened += 1;
        let id = format!("term-{}", self.opened);
        let view = match TerminalView::new(id.clone(), self.pty.clone(), &folder, window, cx) {
            Ok(view) => view,
            Err(error) => {
                eprintln!("start a terminal: {error}");
                return;
            }
        };
        let tab = cx.new(|_| TerminalTab {
            title: id.clone().into(),
            id,
            pty: self.pty.clone(),
            view,
        });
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
        self.tabs.push(tab);
        self.focus_panel(panel_id, window, cx);
        cx.notify();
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
        // PTY の出力は別のスレッドから届く。
        cx.executor().allow_parking();
        cx.update(gpui_kit::init);
        let folder = tempfile::tempdir().unwrap();
        let pty = PtyManager::default();
        let (workspace, cx) = cx.add_window_view(|window, cx| {
            Workspace::new(Some(folder.path().into()), pty.clone(), window, cx)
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
}
