//! クイックオープンと全文検索の表示（FS1）。

use super::tools;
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
        if let (Some(store), Some(folder)) = (&self.store, &self.folder) {
            if let Err(error) = store.save_recent_files(folder, &self.recent) {
                eprintln!("save the recent files: {error}");
            }
        }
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
                    |workspace, _, event: &SearchEvent, window, cx| match event {
                        SearchEvent::Open(path, line, column) => {
                            workspace.open_file(path, Some((*line, *column)), window, cx)
                        }
                        SearchEvent::Replace => workspace.confirm_replace(window, cx),
                    },
                )
                .detach();
                self.search = Some(view.clone());
                view
            }
        };
        self.open_tool(tools::SEARCH, view.clone(), window, cx);
        view.update(cx, |view, cx| view.focus(window, cx));
    }

    /// 確認してから、表示中の結果を置換する。
    pub(super) fn confirm_replace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.search.clone() else {
            return;
        };
        let count = view.read(cx).plan.len();
        if count == 0 {
            return;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            &trf!(
                "Replace in {count} files? This saves the files.",
                "{count}個のファイルを置換しますか？ファイルは保存されます。"
            ),
            None,
            &[tr("Replace", "置換する"), tr("Cancel", "キャンセル")],
            cx,
        );
        cx.spawn_in(window, async move |workspace, cx| {
            if answer.await == Ok(0) {
                let _ = workspace.update_in(cx, |workspace, window, cx| {
                    workspace.replace(view, window, cx)
                });
            }
        })
        .detach();
    }

    fn replace(&mut self, view: Entity<SearchView>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.folder.clone() else {
            return;
        };
        let plan = std::mem::take(&mut view.update(cx, |view, _| std::mem::take(&mut view.plan)));
        let mut changed = Vec::new();
        let mut skipped = Vec::new();
        for file in &plan {
            let path = root.join(&file.relative_path);
            // 未保存の変更があるファイルは、上書きしない。
            let unsaved = self.editors.iter().any(|tab| {
                let tab = tab.read(cx);
                tab.dirty && tab.document.path == path
            });
            match !unsaved && sdedit_core::search::apply_replacement(&root, file).is_ok() {
                true => changed.push(path),
                false => skipped.push(file.relative_path.clone()),
            }
        }
        self.files_changed(&changed, false, window, cx);
        view.update(cx, |view, cx| view.search(cx));
        if !skipped.is_empty() {
            drop(window.prompt(
                PromptLevel::Warning,
                tr(
                    "Some files were not replaced (changed or unsaved)",
                    "置換しなかったファイルがあります（変更されたか、未保存）",
                ),
                Some(&skipped.join("\n")),
                &[tr("Close", "閉じる")],
                cx,
            ));
        }
    }

    pub(super) fn show_explorer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sidebar = true;
        window.focus(&self.focus, cx);
        self.focus_remaining(window, cx);
    }
}
