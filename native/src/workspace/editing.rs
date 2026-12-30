//! ファイルを開く、保存する、閉じる操作と、ディスクの変更の反映（ED1、FS1）。

use super::*;

use std::path::Path;

use crate::backup::Backups;
use crate::document::SaveError;

impl Workspace {
    /// フォルダーの一覧を作り、監視を始める。
    pub(super) fn watch_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.folder.clone() else {
            return;
        };
        let explorer = cx.new(|cx| Explorer::new(root.clone(), cx));
        cx.subscribe_in(
            &explorer,
            window,
            |workspace, _, OpenFile(path), window, cx| workspace.open_file(path, None, window, cx),
        )
        .detach();
        self.explorer = Some(explorer);
        let (sender, changes) = async_channel::unbounded();
        self.watcher = file_watcher::watch_workspace(&root, move |notice| {
            if let Notice::Files(change) = notice {
                let _ = sender.send_blocking(change);
            }
        })
        .map_err(|error| eprintln!("watch the folder: {error}"))
        .ok();
        cx.spawn_in(window, async move |workspace, cx| {
            while let Ok(change) = changes.recv().await {
                let all = change.kind == "rescan";
                let applied = workspace.update_in(cx, |workspace, window, cx| {
                    workspace.files_changed(&change.paths, all, window, cx)
                });
                if applied.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn files_changed(
        &mut self,
        paths: &[PathBuf],
        all: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for editor in self.editors.clone() {
            // 上のフォルダーの移動と削除も含める。
            let path = editor.read(cx).document.path.clone();
            if all || paths.iter().any(|changed| path.starts_with(changed)) {
                editor.update(cx, |editor, cx| editor.refresh(window, cx));
            }
        }
        if let Some(explorer) = &self.explorer {
            explorer.update(cx, |explorer, cx| explorer.reload(cx));
        }
    }

    pub(super) fn editor(&self, panel: PanelId) -> Option<Entity<EditorTab>> {
        self.editors
            .iter()
            .find(|tab| PanelId::from(tab.entity_id()) == panel)
            .cloned()
    }

    fn backups(&self) -> Option<Backups> {
        self.store.as_ref().map(|store| Backups::new(store.dir()))
    }

    pub(super) fn back_up(&mut self, cx: &mut Context<Self>) {
        for editor in &self.editors {
            editor.update(cx, |editor, cx| editor.back_up(cx));
        }
    }

    /// 配置に含まれなかった退避も開く。内容を失わないため。
    pub(super) fn reopen_drafts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(backups), Some(root)) = (self.backups(), self.folder.clone()) else {
            return;
        };
        for path in backups.under(&root) {
            let open = |tab: &Entity<EditorTab>| tab.read(cx).document.path == path;
            if !self.editors.iter().any(open) {
                self.open_file(&path, None, window, cx);
            }
        }
    }

    /// エディタのタブを用意する。ドックには呼び出し側が入れる。
    pub(super) fn create_editor(
        &mut self,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Entity<EditorTab>, String> {
        let root = self.folder.clone().ok_or("No folder")?;
        let backups = self.backups();
        let tab = EditorTab::new(generate_session_id(), &root, path, backups, window, cx)?;
        // タブの帯はドックが描くため、ドックにも描き直しを伝える。
        cx.observe(&tab, |workspace, _, cx| {
            workspace.area.update(cx, |_, cx| cx.notify())
        })
        .detach();
        self.editors.push(tab.clone());
        Ok(tab)
    }

    /// 開いていなければ、エディタのあるペインにタブで開く。エディタがなければ、端末の左に開く。
    pub(super) fn open_file(
        &mut self,
        path: &Path,
        position: Option<(u32, u32)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let open = self
            .editors
            .iter()
            .find(|tab| tab.read(cx).document.path == path)
            .cloned();
        let tab = match open {
            Some(tab) => {
                self.focus_panel(PanelId::from(tab.entity_id()), window, cx);
                tab
            }
            None => {
                let current = self.current(window, cx);
                let editor = current.filter(|id| self.editor(*id).is_some()).or_else(|| {
                    self.editors
                        .first()
                        .map(|tab| PanelId::from(tab.entity_id()))
                });
                let terminal = self.tabs.first().map(|tab| PanelId::from(tab.entity_id()));
                let (target, split) = match editor {
                    Some(editor) => (self.node_of(editor, cx), None),
                    None => (
                        terminal.and_then(|id| self.node_of(id, cx)),
                        Some(Placement::Left),
                    ),
                };
                let tab = match self.create_editor(&path, window, cx) {
                    Ok(tab) => tab,
                    Err(error) => {
                        // 閉じるだけなので、答えは待たない。
                        drop(window.prompt(
                            PromptLevel::Warning,
                            "ファイルを開けません",
                            Some(&error),
                            &["閉じる"],
                            cx,
                        ));
                        return;
                    }
                };
                let panel: Arc<dyn BasePanelView> = Arc::new(PanelHandle::new(tab.clone()));
                let id = PanelId::from(tab.entity_id());
                self.insert(panel, id, target, split, window, cx);
                tab
            }
        };
        if let Some((line, column)) = position {
            tab.update(cx, |tab, cx| tab.go_to(line, column, window, cx));
        }
    }

    pub(super) fn save_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = self.current(window, cx).and_then(|id| self.editor(id)) {
            self.save_editor(editor, false, window, cx);
        }
    }

    /// 保存する。ディスクが変わっていれば、上書きを確認する。`then_close` は保存の後に閉じる。
    fn save_editor(
        &mut self,
        editor: Entity<EditorTab>,
        then_close: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match editor.update(cx, |editor, cx| editor.save(false, cx)) {
            Ok(()) if then_close => self.remove_editor(editor, window, cx),
            Ok(()) | Err(SaveError::Failed(_)) => {}
            Err(SaveError::Conflict) => {
                let answer = window.prompt(
                    PromptLevel::Warning,
                    "ディスクの内容が変わっています",
                    Some("上書きすると、ほかで加えた変更は失われます。"),
                    &["上書きする", "キャンセル"],
                    cx,
                );
                cx.spawn_in(window, async move |workspace, cx| {
                    if answer.await != Ok(0) {
                        return;
                    }
                    let _ = workspace.update_in(cx, |workspace, window, cx| {
                        let saved = editor.update(cx, |editor, cx| editor.save(true, cx));
                        if saved.is_ok() && then_close {
                            workspace.remove_editor(editor, window, cx);
                        }
                    });
                })
                .detach();
            }
        }
    }

    pub(super) fn close_editor(
        &mut self,
        editor: Entity<EditorTab>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !editor.read(cx).dirty {
            self.remove_editor(editor, window, cx);
            return;
        }
        let message = format!("{} の変更を保存しますか", editor.read(cx).name());
        let answer = window.prompt(
            PromptLevel::Warning,
            &message,
            None,
            &["保存する", "破棄する", "キャンセル"],
            cx,
        );
        cx.spawn_in(window, async move |workspace, cx| {
            let answer = answer.await;
            let _ = workspace.update_in(cx, |workspace, window, cx| match answer {
                Ok(0) => workspace.save_editor(editor, true, window, cx),
                Ok(1) => {
                    editor.update(cx, |editor, _| editor.discard());
                    workspace.remove_editor(editor, window, cx)
                }
                _ => {}
            });
        })
        .detach();
    }

    fn remove_editor(
        &mut self,
        editor: Entity<EditorTab>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editors.retain(|held| *held != editor);
        self.area
            .update(cx, |area, cx| area.remove_panel(editor, window, cx));
        self.focus_remaining(window, cx);
    }

    fn unsaved(&self, cx: &App) -> Vec<Entity<EditorTab>> {
        self.editors
            .iter()
            .filter(|tab| tab.read(cx).dirty)
            .cloned()
            .collect()
    }

    pub(super) fn quit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.may_close(window, cx) {
            cx.quit();
        }
    }

    /// 閉じてよければ `true`。未保存のファイルがあれば確認して、後で閉じる。
    pub(super) fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.back_up(cx);
        self.save(cx);
        let unsaved = self.unsaved(cx);
        if unsaved.is_empty() {
            return true;
        }
        let names: Vec<_> = unsaved.iter().map(|tab| tab.read(cx).name()).collect();
        let answer = window.prompt(
            PromptLevel::Warning,
            "未保存の変更があります",
            Some(&names.join("\n")),
            &["すべて保存して終了", "破棄して終了", "キャンセル"],
            cx,
        );
        cx.spawn_in(window, async move |workspace, cx| {
            let answer = answer.await;
            let _ = workspace.update_in(cx, |_, window, cx| {
                let close = match answer {
                    // 競合や失敗があれば閉じない。各タブに理由が出る。
                    Ok(0) => {
                        let mut saved = true;
                        for tab in &unsaved {
                            saved &= tab.update(cx, |tab, cx| tab.save(false, cx)).is_ok();
                        }
                        saved
                    }
                    Ok(1) => {
                        for tab in &unsaved {
                            tab.update(cx, |tab, _| tab.discard());
                        }
                        true
                    }
                    _ => false,
                };
                if close {
                    window.remove_window();
                }
            });
        })
        .detach();
        false
    }
}
