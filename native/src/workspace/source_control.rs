//! Git の一覧と差分のタブ（GT1）。

use super::*;

use crate::diff_view::{DiffEvent, DiffView, Target};
use crate::git_view::{GitEvent, GitView};

impl Workspace {
    pub(super) fn show_git(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.folder.is_none() {
            return;
        }
        match &self.git {
            Some(view) => view.clone().update(cx, |view, cx| view.refresh(cx)),
            None => self.create_git(window, cx),
        }
        self.sidebar = true;
        self.side = Side::Git;
        cx.notify();
    }

    /// ステータスバーにブランチを出すため、フォルダーを開いた時に作る。
    /// 信頼していなければ、`git` は実行しない。
    pub(super) fn create_git(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.folder.clone() else {
            return;
        };
        let data_dir = self.store.as_ref().map(|store| store.dir().to_path_buf());
        let view = cx.new(|cx| GitView::new(root, data_dir, window, cx));
        cx.subscribe_in(
            &view,
            window,
            |workspace, view, event: &GitEvent, window, cx| match event {
                GitEvent::Show(target) => workspace.show_diff(target.clone(), window, cx),
                GitEvent::Changed => {
                    if view.read(cx).trusted {
                        workspace.reload_diff(cx);
                    } else {
                        workspace.close_diff(window, cx);
                    }
                }
            },
        )
        .detach();
        self.git = Some(view);
        cx.observe(self.git.as_ref().unwrap(), |_, _, cx| cx.notify())
            .detach();
    }

    fn show_diff(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.folder.clone() else {
            return;
        };
        // 信頼していない場合は、`git` を実行しない。
        if !self.git.as_ref().is_some_and(|git| git.read(cx).trusted) {
            return;
        }
        if let Some(diff) = self.diff.clone() {
            diff.update(cx, |diff, cx| diff.show(target, cx));
            self.focus_panel(PanelId::from(diff.entity_id()), window, cx);
            return;
        }
        let (node, split) = self.editor_place(window, cx);
        let diff = cx.new(|cx| DiffView::new(root, target, cx));
        cx.subscribe_in(
            &diff,
            window,
            |workspace, _, DiffEvent::OpenFile(path), window, cx| {
                workspace.open_file(path, None, window, cx)
            },
        )
        .detach();
        self.diff = Some(diff.clone());
        let id = PanelId::from(diff.entity_id());
        let panel: Arc<dyn BasePanelView> = Arc::new(PanelHandle::new(diff));
        self.insert(panel, id, node, split, window, cx);
    }

    /// エディタと差分を置く場所。なければ、最初の端末の左に作る。
    pub(super) fn editor_place(
        &self,
        window: &Window,
        cx: &App,
    ) -> (Option<NodeId>, Option<Placement>) {
        let held: Vec<_> = self
            .editors
            .iter()
            .map(|tab| PanelId::from(tab.entity_id()))
            .chain(self.diff.iter().map(|tab| PanelId::from(tab.entity_id())))
            .collect();
        let current = self.current(window, cx).filter(|id| held.contains(id));
        match current.or_else(|| held.first().copied()) {
            Some(panel) => (self.node_of(panel, cx), None),
            None => {
                let terminal = self.tabs.first().map(|tab| PanelId::from(tab.entity_id()));
                (
                    terminal.and_then(|id| self.node_of(id, cx)),
                    Some(Placement::Left),
                )
            }
        }
    }

    pub(super) fn reload_diff(&mut self, cx: &mut Context<Self>) {
        if let Some(diff) = &self.diff {
            diff.update(cx, |diff, cx| diff.load(cx));
        }
    }

    pub(super) fn close_diff(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(diff) = self.diff.take() else {
            return;
        };
        self.area
            .update(cx, |area, cx| area.remove_panel(diff, window, cx));
        self.focus_remaining(window, cx);
    }
}
