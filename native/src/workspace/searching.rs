//! クイックオープンと全文検索の表示（FS1）。

use super::*;

use crate::quick_open::{QuickOpen, QuickOpenEvent};
use crate::search_view::{SearchEvent, SearchView};

/// クイックオープンに出す、最近のファイルの数。
const RECENT: usize = 10;

impl Workspace {
    pub(super) fn remember(&mut self, path: &std::path::Path) {
        self.recent.retain(|seen| seen != path);
        self.recent.insert(0, path.to_path_buf());
        self.recent.truncate(RECENT);
    }

    pub(super) fn quick_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.quick_open.is_some() {
            self.close_quick_open(window, cx);
            return;
        }
        let Some(root) = self.folder.clone() else {
            return;
        };
        let previous = window.focused(cx);
        let recent = self.recent.clone();
        let panel = cx.new(|cx| QuickOpen::new(root, recent, window, cx));
        cx.subscribe_in(
            &panel,
            window,
            |workspace, _, event: &QuickOpenEvent, window, cx| match event {
                QuickOpenEvent::Open(path, position) => {
                    workspace.close_quick_open(window, cx);
                    workspace.open_file(path, *position, window, cx);
                }
                QuickOpenEvent::Close => workspace.close_quick_open(window, cx),
            },
        )
        .detach();
        self.quick_open = Some((panel, previous));
        cx.notify();
    }

    /// 開く前のフォーカスに戻して閉じる。
    pub(super) fn close_quick_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, previous)) = self.quick_open.take() else {
            return;
        };
        let focus = previous.unwrap_or_else(|| self.focus.clone());
        window.focus(&focus, cx);
        cx.notify();
    }

    /// 検索のタブを開き、入力欄に移る。
    pub(super) fn show_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.folder.clone() else {
            return;
        };
        let view = match &self.search {
            Some(view) => view.clone(),
            None => {
                let view = cx.new(|cx| SearchView::new(root, window, cx));
                cx.subscribe_in(
                    &view,
                    window,
                    |workspace, _, SearchEvent::Open(path, line, column), window, cx| {
                        workspace.open_file(path, Some((*line, *column)), window, cx)
                    },
                )
                .detach();
                self.search = Some(view.clone());
                view
            }
        };
        let id = PanelId::from(view.entity_id());
        if self.node_of(id, cx).is_none() {
            let (node, split) = self.editor_place(window, cx);
            let panel: Arc<dyn BasePanelView> = Arc::new(PanelHandle::new(view.clone()));
            self.insert(panel, id, node, split, window, cx);
        } else {
            self.focus_panel(id, window, cx);
        }
        view.update(cx, |view, cx| view.focus(window, cx));
        cx.notify();
    }

    pub(super) fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.search.take() else {
            return;
        };
        self.area
            .update(cx, |area, cx| area.remove_panel(view, window, cx));
        self.focus_remaining(window, cx);
    }

    pub(super) fn show_explorer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar = true;
        window.focus(&self.focus, cx);
        self.focus_remaining(window, cx);
    }
}
