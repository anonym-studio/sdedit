//! ドックに出す道具のタブ（検索、Git の変更、設定、端末の状態など）の開閉。

use super::*;

/// 閉じる操作に渡す、パネルの取り除き方。
type Remove = Box<dyn Fn(&mut DockArea, &mut Window, &mut Context<DockArea>)>;

pub(super) struct Tool {
    key: &'static str,
    pub(super) id: PanelId,
    pub(super) focus: FocusHandle,
    remove: Remove,
}

pub(super) const SEARCH: &str = "search";
pub(super) const GIT: &str = "git";
pub(super) const SETTINGS: &str = "settings";
pub(super) const TERMINALS: &str = "terminals";
pub(super) const AGENTS: &str = "agents";
pub(super) const COMPARE: &str = "compare";
pub(super) const HISTORY: &str = "history";
pub(super) const PREVIEW: &str = "preview";
pub(super) const LANGUAGE: &str = "language";
pub(super) const COMMENTS: &str = "comments";
pub(super) const SHORTCUTS: &str = "shortcuts";

impl Workspace {
    /// タブを開くか、開いていればそこに移る。
    pub(super) fn open_tool<P: Panel + Focusable>(
        &mut self,
        key: &'static str,
        view: Entity<P>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = PanelId::from(view.entity_id());
        if !self.tools.iter().any(|tool| tool.id == id) {
            let focus = Focusable::focus_handle(view.read(cx), cx);
            let held = view.clone();
            self.tools.push(Tool {
                key,
                id,
                focus,
                remove: Box::new(move |area, window, cx| {
                    area.remove_panel(held.clone(), window, cx)
                }),
            });
        }
        if self.group_of(id, cx).is_none() {
            let (node, split) = self.editor_place(window, cx);
            let panel: Arc<dyn BasePanelView> = Arc::new(PanelHandle::new(view));
            self.insert(panel, id, node, split, window, cx);
        } else {
            self.focus_panel(id, window, cx);
        }
        cx.notify();
    }

    pub(super) fn has_tool(&self, key: &str) -> bool {
        self.tools.iter().any(|tool| tool.key == key)
    }

    /// `id` が道具のタブなら閉じて `true`。
    pub(super) fn close_tool(
        &mut self,
        id: PanelId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(index) = self.tools.iter().position(|tool| tool.id == id) else {
            return false;
        };
        let tool = self.tools.remove(index);
        match tool.key {
            SEARCH => self.search = None,
            GIT => {
                self.close_diff(cx);
                self.git_panel = None;
            }
            SETTINGS => self.settings_tab = None,
            TERMINALS => self.terminal_list = None,
            AGENTS => self.agents = None,
            COMPARE => self.compare = None,
            HISTORY => self.history_view = None,
            PREVIEW => self.preview_view = None,
            LANGUAGE => self.language_view = None,
            COMMENTS => self.comments_view = None,
            SHORTCUTS => self.shortcuts_view = None,
            _ => {}
        }
        self.area_of(id, cx)
            .update(cx, |area, cx| (tool.remove)(area, window, cx));
        self.focus_remaining(window, cx);
        true
    }
}
