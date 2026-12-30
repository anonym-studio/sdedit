//! エディタと Git の連携（GT1）。行の印の基準、戻す操作、履歴、2ファイルの比較。

use super::*;
use crate::compare_view::CompareView;
use crate::history_view::{HistoryView, Subject};

impl Workspace {
    /// 開いているファイルの HEAD の内容を読み直す。信頼していなければ `git` を実行しない。
    pub(super) fn load_bases(&mut self, cx: &mut Context<Self>) {
        for editor in self.editors.clone() {
            self.load_base(&editor, cx);
        }
    }

    pub(super) fn load_base(&mut self, editor: &Entity<EditorTab>, cx: &mut Context<Self>) {
        let trusted = self.git.as_ref().is_some_and(|git| git.read(cx).trusted);
        let path = editor.read(cx).document.path.clone();
        let root = self
            .folder
            .clone()
            .filter(|root| trusted && path.starts_with(root));
        let Some(root) = root else {
            editor.update(cx, |editor, cx| editor.set_base(None, cx));
            return;
        };
        let found = cx
            .background_executor()
            .spawn(async move { sdedit_core::git::head_content(&root, &path).unwrap_or_default() });
        let editor = editor.downgrade();
        cx.spawn(async move |_, cx| {
            let found = found.await;
            let _ = editor.update(cx, |editor, cx| editor.set_base(found, cx));
        })
        .detach();
    }

    pub(super) fn revert_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = self.current_editor(window, cx) {
            editor.update(cx, |editor, cx| editor.revert_change(window, cx));
        }
    }

    /// `which` は、今のファイルから表示する内容を作る。なければリポジトリ全体。
    pub(super) fn show_history(
        &mut self,
        which: Option<fn(PathBuf) -> Subject>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = self.folder.clone() else {
            return;
        };
        // 信頼していない場合は、`git` を実行しない。
        if !self.git.as_ref().is_some_and(|git| git.read(cx).trusted) {
            self.show_git(window, cx);
            return;
        }
        let subject = match which {
            None => Subject::Repository,
            Some(make) => match self.current_editor(window, cx) {
                Some(editor) => make(editor.read(cx).document.path.clone()),
                None => return,
            },
        };
        let view = match &self.history_view {
            Some(view) => {
                view.update(cx, |view, cx| view.show(subject, cx));
                view.clone()
            }
            None => {
                let view = cx.new(|cx| HistoryView::new(root, subject, cx));
                self.history_view = Some(view.clone());
                view
            }
        };
        self.open_tool(tools::HISTORY, view, window, cx);
    }

    /// Explorer で選んだ2つのファイルを比べる。
    pub(super) fn compare_files(
        &mut self,
        before: &Path,
        after: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let read = |path: &Path| sdedit_core::files::read(&self.root_for(path), path);
        let (before_text, after_text) = match (read(before), read(after)) {
            (Ok(before), Ok(after)) => (before.content, after.content),
            (Err(error), _) | (_, Err(error)) => {
                editing::report(
                    tr("Cannot compare the files", "比較できません"),
                    &error,
                    window,
                    cx,
                );
                return;
            }
        };
        if let Some(view) = &self.compare {
            let tool = PanelId::from(view.entity_id());
            self.close_tool(tool, window, cx);
        }
        let path = after.to_path_buf();
        let view = cx.new(|cx| {
            let mut view = CompareView::new(path, &before_text, &after_text, cx);
            view.choosable = false;
            view
        });
        self.compare = Some(view.clone());
        self.open_tool(tools::COMPARE, view, window, cx);
    }
}
