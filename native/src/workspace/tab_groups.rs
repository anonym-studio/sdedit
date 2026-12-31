//! タブグループ。グループごとに配置を持ち、表示するのは1つ。
//! 隠れたグループの端末とエディタは、そのまま動き続ける。

use std::rc::Rc;

use super::*;

const MAX_NAME: usize = 40;

pub(super) struct TabGroup {
    pub name: String,
    pub area: Entity<DockArea>,
    /// ドックの見た目。ドックと同じ間だけ持つ。
    _skin: Rc<DockSkin>,
}

fn next_name(groups: &[TabGroup]) -> String {
    let prefix = tr("Group", "グループ");
    (groups.len() + 1..)
        .map(|number| format!("{prefix} {number}"))
        .find(|name| groups.iter().all(|group| group.name != *name))
        .expect("an unused number exists")
}

pub(super) fn new_group(
    groups: &[TabGroup],
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> TabGroup {
    let (area, skin) = DockSkin::dock_area("workspace", None, window, cx);
    skin.set_panel_style(PanelStyle::TabBar, cx);
    area.update(cx, |area, cx| area.set_center_emptiable(true, window, cx));
    TabGroup {
        name: next_name(groups),
        area,
        _skin: skin,
    }
}

fn contains(area: &Entity<DockArea>, panel: PanelId, cx: &App) -> bool {
    area.read(cx)
        .layout(DockPlacement::Center)
        .is_some_and(|tree| tree.find_panel_node(panel).is_some())
}

impl Workspace {
    pub(super) fn group_of(&self, panel: PanelId, cx: &App) -> Option<usize> {
        self.sets
            .iter()
            .position(|group| contains(&group.area, panel, cx))
    }

    /// パネルを持つグループのドック。どこにもなければ表示中のもの。
    pub(super) fn area_of(&self, panel: PanelId, cx: &App) -> Entity<DockArea> {
        match self.group_of(panel, cx) {
            Some(index) => self.sets[index].area.clone(),
            None => self.area.clone(),
        }
    }

    pub(super) fn show_group(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(group) = self.sets.get(index) else {
            return;
        };
        self.set = index;
        self.area = group.area.clone();
        window.focus(&self.focus, cx);
        match self.groups(cx).first() {
            Some((panels, active)) => self.focus_panel(panels[*active], window, cx),
            None => window.focus(&self.focus, cx),
        }
        cx.notify();
    }

    /// `index` 番目のグループに切り替える。なければ何もしない。
    pub(super) fn select_group(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if index < self.sets.len() && index != self.set {
            self.show_group(index, window, cx);
        }
    }

    pub(super) fn add_group(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.folder.is_none() {
            return;
        }
        let group = new_group(&self.sets, window, cx);
        self.sets.push(group);
        self.show_group(self.sets.len() - 1, window, cx);
    }

    pub(super) fn step_group(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let len = self.sets.len();
        let step = if forward { 1 } else { len - 1 };
        self.show_group((self.set + step) % len, window, cx);
    }

    /// 今のタブを次のグループへ移す。グループが1つなら、新しいグループを作る。
    pub(super) fn move_to_next_group(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(current) = self.current(window, cx) else {
            return;
        };
        let terminal = self
            .tabs
            .iter()
            .find(|tab| PanelId::from(tab.entity_id()) == current)
            .cloned();
        let panel: Arc<dyn BasePanelView> = match (&terminal, self.editor(current)) {
            (Some(tab), _) => Arc::new(PanelHandle::new(tab.clone())),
            (None, Some(editor)) => Arc::new(PanelHandle::new(editor)),
            // 検索や設定などの道具のタブは、移さない。
            (None, None) => return,
        };
        if self.sets.len() == 1 {
            let group = new_group(&self.sets, window, cx);
            self.sets.push(group);
        }
        let target = (self.set + 1) % self.sets.len();
        match (terminal, self.editor(current)) {
            (Some(tab), _) => self
                .area
                .update(cx, |area, cx| area.remove_panel(tab, window, cx)),
            (None, Some(editor)) => self
                .area
                .update(cx, |area, cx| area.remove_panel(editor, window, cx)),
            (None, None) => return,
        }
        self.show_group(target, window, cx);
        let node = self.groups(cx).first().map(|(panels, _)| panels[0]);
        let node = node.and_then(|panel| self.node_of(panel, cx));
        self.insert(panel, current, node, None, window, cx);
    }

    /// グループを閉じる。端末は終了し、未保存のファイルは確認する。
    pub(super) fn close_group(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sets.len() <= 1 || index >= self.sets.len() {
            return;
        }
        let area = self.sets[index].area.clone();
        let inside = |id: PanelId, cx: &App| contains(&area, id, cx);
        let unsaved = self
            .editors
            .iter()
            .any(|tab| tab.read(cx).dirty && inside(PanelId::from(tab.entity_id()), cx));
        if unsaved {
            self.show_group(index, window, cx);
            drop(window.prompt(
                PromptLevel::Warning,
                tr(
                    "Save or close the unsaved files first",
                    "先に未保存のファイルを保存するか閉じてください",
                ),
                None,
                &[tr("Close", "閉じる")],
                cx,
            ));
            return;
        }
        let running = self.tabs.iter().any(|tab| {
            inside(PanelId::from(tab.entity_id()), cx)
                && self
                    .pty
                    .foreground(&tab.read(cx).id)
                    .is_some_and(|foreground| !foreground.shell)
        });
        if !running {
            self.drop_group(index, window, cx);
            return;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            tr(
                "Close the group and end its running terminals?",
                "グループを閉じて、実行中の端末を終了しますか？",
            ),
            None,
            &[
                tr("Close Group", "グループを閉じる"),
                tr("Cancel", "キャンセル"),
            ],
            cx,
        );
        let name = self.sets[index].name.clone();
        cx.spawn_in(window, async move |workspace, cx| {
            if answer.await == Ok(0) {
                let _ = workspace.update_in(cx, |workspace, window, cx| {
                    // 答えを待つ間に並びが変わることがある。
                    if let Some(index) = workspace.sets.iter().position(|set| set.name == name) {
                        workspace.drop_group(index, window, cx);
                    }
                });
            }
        })
        .detach();
    }

    fn drop_group(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.sets.len() <= 1 {
            return;
        }
        self.show_group(index, window, cx);
        let panels: Vec<_> = self
            .groups(cx)
            .into_iter()
            .flat_map(|(panels, _)| panels)
            .collect();
        for panel in panels {
            if self.close_tool(panel, window, cx) {
                continue;
            }
            if let Some(editor) = self.editor(panel) {
                self.close_editor(editor, window, cx);
                continue;
            }
            let terminal = self
                .tabs
                .iter()
                .find(|tab| PanelId::from(tab.entity_id()) == panel)
                .cloned();
            if let Some(tab) = terminal {
                self.pty.kill(&tab.read(cx).id).ok();
                self.remove(tab, window, cx);
            }
        }
        self.sets.remove(index);
        self.show_group(index.min(self.sets.len() - 1), window, cx);
    }

    pub(super) fn start_group_rename(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(name) = self.sets.get(index).map(|group| group.name.clone()) else {
            return;
        };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name));
        cx.subscribe_in(
            &input,
            window,
            move |workspace, input, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    let name = input.read(cx).value().trim().to_owned();
                    workspace.finish_group_rename(index, &name, window, cx);
                }
            },
        )
        .detach();
        input.update(cx, |input, cx| input.focus(window, cx));
        self.renaming = Some((index, input));
        cx.notify();
    }

    /// 空の名前は、元のままにする。
    pub(super) fn finish_group_rename(
        &mut self,
        index: usize,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.renaming.take().is_none() {
            return;
        }
        if let Some(group) = self.sets.get_mut(index) {
            if !name.is_empty() {
                group.name = name.chars().take(MAX_NAME).collect();
            }
        }
        self.show_group(self.set, window, cx);
    }

    /// グループが2つ以上ある時の切り替えの帯。件数と、未保存の印を出す。
    pub(super) fn group_bar(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if self.sets.len() <= 1 {
            return None;
        }
        let chips = self.sets.iter().enumerate().map(|(index, group)| {
            let ids: Vec<_> = group
                .area
                .read(cx)
                .layout(DockPlacement::Center)
                .map(|tree| {
                    let mut ids = Vec::new();
                    tree.root().walk(&mut |node| {
                        if let PaneRef::Tabs { panels, .. } = node.kind() {
                            ids.extend_from_slice(panels);
                        }
                    });
                    ids
                })
                .unwrap_or_default();
            let unsaved = self
                .editors
                .iter()
                .any(|tab| tab.read(cx).dirty && ids.contains(&PanelId::from(tab.entity_id())));
            let renaming = self
                .renaming
                .as_ref()
                .filter(|(renaming, _)| *renaming == index)
                .map(|(_, input)| input.clone());
            let label = format!(
                "{} ({}){}",
                group.name,
                ids.len(),
                if unsaved { " •" } else { "" }
            );
            div()
                .id(("tab-group", index))
                .flex()
                .items_center()
                .gap_1()
                .px_2()
                .flex_none()
                .rounded(px(5.))
                .when(index == self.set, |chip| {
                    chip.bg(rgb(theme::accent_bg()))
                        .text_color(rgb(theme::accent()))
                })
                .map(|chip| match renaming {
                    Some(input) => chip.child(div().w(px(160.)).child(Input::new(&input))),
                    None => chip
                        .hover(|style| style.bg(rgb(theme::raised())))
                        .child(label)
                        .on_click(
                            cx.listener(move |workspace, event: &ClickEvent, window, cx| {
                                if event.click_count() > 1 {
                                    workspace.start_group_rename(index, window, cx);
                                } else {
                                    workspace.show_group(index, window, cx);
                                }
                            }),
                        )
                        .child(
                            div()
                                .id(("close-group", index))
                                .text_color(rgb(theme::muted()))
                                .child("×")
                                .on_click(cx.listener(move |workspace, _, window, cx| {
                                    cx.stop_propagation();
                                    workspace.close_group(index, window, cx);
                                })),
                        ),
                })
        });
        Some(
            div()
                .flex()
                .items_center()
                .gap_1()
                .px_2()
                .py_1()
                .border_b_1()
                .border_color(rgb(theme::line()))
                .bg(rgb(theme::chrome()))
                .children(chips.collect::<Vec<_>>())
                .child(
                    div()
                        .id("add-group")
                        .px_2()
                        .rounded(px(5.))
                        .hover(|style| style.bg(rgb(theme::raised())))
                        .child("+")
                        .on_click(
                            cx.listener(|workspace, _, window, cx| workspace.add_group(window, cx)),
                        ),
                ),
        )
    }
}
