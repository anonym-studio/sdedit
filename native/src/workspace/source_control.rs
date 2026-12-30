//! 「Git の変更」のタブ（GT1）。

use super::tools;
use super::*;

use crate::diff_view::{DiffEvent, DiffView, Target};
use crate::git_panel::GitPanel;
use crate::git_view::{GitEvent, GitView};

impl Workspace {
    /// Explorer に Git の変更の印を出す。
    pub(super) fn mark_changes(&mut self, cx: &mut Context<Self>) {
        let (Some(git), Some(explorer), Some(root)) = (&self.git, &self.explorer, &self.folder)
        else {
            return;
        };
        let files = git
            .read(cx)
            .status
            .iter()
            .flat_map(|status| &status.files)
            .map(|file| {
                let letter = match (file.index, file.worktree) {
                    ('?', _) => 'U',
                    (index, ' ') => index,
                    (_, worktree) => worktree,
                };
                (root.join(&file.path), letter)
            })
            .collect();
        explorer.update(cx, |explorer, cx| explorer.show_changes(files, cx));
    }

    pub(super) fn show_git(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.folder.is_none() {
            return;
        }
        match &self.git {
            Some(view) => view.clone().update(cx, |view, cx| view.refresh(cx)),
            None => self.create_git(window, cx),
        }
        self.open_git(window, cx);
    }

    /// 「Git の変更」のタブを開くか、そこに移る。
    fn open_git(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(list) = self.git.clone() else {
            return;
        };
        let panel = self
            .git_panel
            .get_or_insert_with(|| cx.new(|cx| GitPanel::new(list, cx)))
            .clone();
        self.open_tool(tools::GIT, panel, window, cx);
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
                    workspace.mark_changes(cx);
                    workspace.load_bases(cx);
                    if view.read(cx).trusted {
                        workspace.reload_diff(cx);
                    } else {
                        workspace.close_diff(cx);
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
        self.open_git(window, cx);
        if let Some(diff) = &self.diff {
            diff.update(cx, |diff, cx| diff.show(target, cx));
            return;
        }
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
        if let Some(panel) = &self.git_panel {
            panel.update(cx, |panel, cx| panel.show_diff(Some(diff), cx));
        }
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
            .chain(self.tools.iter().map(|tool| tool.id))
            // これから入れるタブは数えない。
            .filter(|id| self.node_of(*id, cx).is_some())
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

    /// 差分を消す。信頼を取り消した時に使う。
    pub(super) fn close_diff(&mut self, cx: &mut Context<Self>) {
        self.diff = None;
        if let Some(panel) = &self.git_panel {
            panel.update(cx, |panel, cx| panel.show_diff(None, cx));
        }
    }
}
