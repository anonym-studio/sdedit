//! ファイルを開く、保存する、閉じる操作と、ディスクの変更の反映（ED1、FS1）。

use super::*;
use crate::editor::EditorEvent;
use crate::i18n::tr;
use crate::trf;

use std::path::Path;

use sdedit_core::files;

use crate::backup::Backups;
use crate::document::SaveError;
use gpui_kit::component::input::InputEvent;

/// 入力が止まってから自動保存するまで（今の版と同じ）。
const AUTO_SAVE_DELAY: Duration = Duration::from_millis(1500);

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
            |workspace, _, event: &ExplorerEvent, window, cx| match event {
                ExplorerEvent::Open(path, preview) => {
                    workspace.open_from_explorer(path, *preview, window, cx)
                }
                ExplorerEvent::Do(op) => workspace.file_op(op, window, cx),
                ExplorerEvent::Compare(before, after) => {
                    workspace.compare_files(before, after, window, cx)
                }
            },
        )
        .detach();
        self.explorer = Some(explorer);
        self.create_git(window, cx);
        self.start_languages(window, cx);
        let (sender, changes) = async_channel::unbounded();
        self.watcher = file_watcher::watch_workspace(&root, move |notice| {
            let _ = sender.send_blocking(notice);
        })
        .map_err(|error| eprintln!("watch the folder: {error}"))
        .ok();
        cx.spawn_in(window, async move |workspace, cx| {
            while let Ok(notice) = changes.recv().await {
                let applied = workspace.update_in(cx, |workspace, window, cx| match notice {
                    Notice::Files(change) => {
                        let all = change.kind == "rescan";
                        workspace.files_changed(&change.paths, all, window, cx)
                    }
                    // インデックスやブランチが変わった。
                    Notice::Git(_) => workspace.refresh_git(cx),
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
        if let Some(languages) = &self.languages {
            languages.servers.files_changed(paths, false, all);
        }
        // 次のクイックオープンで、一覧を作り直す。
        if let Some(root) = &self.folder {
            files::invalidate_index(root);
        }
        self.refresh_git(cx);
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

    pub(super) fn refresh_git(&mut self, cx: &mut Context<Self>) {
        if let Some(git) = &self.git {
            git.update(cx, |git, cx| git.refresh(cx));
        }
    }

    pub(super) fn editor(&self, panel: PanelId) -> Option<Entity<EditorTab>> {
        self.editors
            .iter()
            .find(|tab| PanelId::from(tab.entity_id()) == panel)
            .cloned()
    }

    pub(super) fn backups(&self) -> Option<Backups> {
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
        let root = if path.starts_with(&root) {
            root
        } else {
            self.root_for(path)
        };
        let tab = EditorTab::new(generate_session_id(), &root, path, backups, window, cx)?;
        self.watch_editor(&tab, window, cx);
        Ok(tab)
    }

    /// 作ったエディタを、エディタのあるペインに入れる。
    pub(super) fn add_editor(
        &mut self,
        tab: Entity<EditorTab>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.watch_editor(&tab, window, cx);
        let (target, split) = self.editor_place(window, cx);
        let id = PanelId::from(tab.entity_id());
        let panel: Arc<dyn BasePanelView> = Arc::new(PanelHandle::new(tab));
        self.insert(panel, id, target, split, window, cx);
    }

    fn watch_editor(
        &mut self,
        tab: &Entity<EditorTab>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.subscribe_in(
            tab,
            window,
            |workspace, tab, event, window, cx| match event {
                EditorEvent::Compare => workspace.compare_with_disk(tab.clone(), window, cx),
            },
        )
        .detach();
        // ステータスバーの行と列を更新する。
        let state = tab.read(cx).state.clone();
        let watched = tab.downgrade();
        cx.observe(&state, move |workspace, _, cx| {
            if let Some(tab) = watched.upgrade() {
                workspace.follow_preview(&tab, cx);
            }
            cx.notify()
        })
        .detach();
        self.auto_save(tab, window, cx);
        // タブの帯はドックが描くため、ドックにも描き直しを伝える。
        cx.observe(tab, |workspace, tab, cx| {
            workspace.update_preview(&tab, cx);
            workspace.area.update(cx, |_, cx| cx.notify())
        })
        .detach();
        self.editors.push(tab.clone());
        self.load_base(tab, cx);
        self.connect_language(tab, window, cx);
        self.mark_comments(cx);
    }

    /// Explorer の1回のクリックは仮開き、2回目で固定する。
    fn open_from_explorer(
        &mut self,
        path: &Path,
        preview: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let open = self
            .editors
            .iter()
            .any(|tab| tab.read(cx).document.path == path);
        let previous = self
            .editors
            .iter()
            .find(|tab| {
                let tab = tab.read(cx);
                preview && !open && tab.preview && !tab.dirty && !tab.pinned
            })
            .cloned();
        self.open_file(&path, None, window, cx);
        let Some(tab) = self
            .editors
            .iter()
            .find(|tab| tab.read(cx).document.path == path)
            .cloned()
        else {
            return;
        };
        tab.update(cx, |tab, cx| {
            tab.preview = preview && (!open || tab.preview);
            cx.notify();
        });
        // 前の仮開きは、新しいタブを入れてから閉じる。場所が空にならないようにする。
        if let Some(previous) = previous.filter(|_| !open) {
            self.drop_editor(previous, window, cx);
            self.focus_panel(PanelId::from(tab.entity_id()), window, cx);
        }
    }

    pub(super) fn navigate(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(location) = self.history.step(forward) else {
            return;
        };
        self.open_at(
            &location.path,
            Some((location.line, location.column)),
            window,
            cx,
        );
    }

    pub(super) fn reopen_closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while let Some(path) = self.history.reopen() {
            if path.is_file() {
                self.open_file(&path, None, window, cx);
                return;
            }
        }
    }

    /// ピン留めしたタブは、同じタブの集まりの左に寄せる。
    pub(super) fn toggle_pin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.current(window, cx).and_then(|id| self.editor(id)) else {
            return;
        };
        editor.update(cx, |editor, cx| {
            editor.pinned = !editor.pinned;
            editor.preview = false;
            cx.notify();
        });
        let id = PanelId::from(editor.entity_id());
        let Some(node) = self.node_of(id, cx) else {
            return;
        };
        let group = self
            .groups(cx)
            .into_iter()
            .find(|(panels, _)| panels.contains(&id));
        let ahead = group.map_or(0, |(panels, _)| {
            panels
                .into_iter()
                .filter(|other| *other != id)
                .filter(|other| self.editor(*other).is_some_and(|tab| tab.read(cx).pinned))
                .count()
        });
        let target = InsertTarget::Tabs {
            node,
            ix: Some(ahead),
            activate: true,
        };
        self.area
            .update(cx, |area, cx| area.move_panel(id, target, window, cx));
        self.focus_panel(id, window, cx);
    }

    /// 開いていなければ、エディタのあるペインにタブで開く。エディタがなければ、端末の左に開く。
    pub(super) fn open_file(
        &mut self,
        path: &Path,
        position: Option<(u32, u32)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let found = canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if found.is_file() {
            let (line, column) = position.unwrap_or((1, 1));
            self.history.push(Location {
                path: found,
                line,
                column,
            });
        }
        // 画像は、テキストとして開かずにプレビューする。
        if preview_view::is_image(path) && path.is_file() {
            let path = canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
            self.show_preview(path, None, window, cx);
            return;
        }
        self.open_at(path, position, window, cx);
    }

    /// 履歴に積まずに開く。
    fn open_at(
        &mut self,
        path: &Path,
        position: Option<(u32, u32)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if path.is_file() {
            self.remember(&path);
        }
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
                let (target, split) = self.editor_place(window, cx);
                let tab = match self.create_editor(&path, window, cx) {
                    Ok(tab) => tab,
                    Err(error) => {
                        report(
                            tr("Cannot open the file", "ファイルを開けません"),
                            &error,
                            window,
                            cx,
                        );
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

    /// Explorer の操作を実行し、開いているエディタを追従させる。
    pub(super) fn file_op(&mut self, op: &FileOp, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.folder.clone() else {
            return;
        };
        let result = match op {
            FileOp::Create { dir, name, folder } => {
                checked_name(name).and_then(|name| match folder {
                    true => {
                        files::create_directory(&root, &dir.join(name)).map(|()| Some(dir.clone()))
                    }
                    false => files::write(&root, &dir.join(name), "", None).map(|_| {
                        self.open_file(&dir.join(name), None, window, cx);
                        Some(dir.clone())
                    }),
                })
            }
            FileOp::Rename { from, name } => checked_name(name).and_then(|name| {
                let to = from.with_file_name(name);
                if to == *from {
                    return Ok(None);
                }
                files::rename(&root, from, &to)?;
                self.follow_move(from, &to, cx);
                self.history.rename(from, &to);
                Ok(None)
            }),
            FileOp::Duplicate(path) => files::duplicate(&root, path).map(|_| None),
            FileOp::Paste { from, dir, cut } => {
                // 失敗した項目があっても、残りは処理する。
                let mut result = Ok(Some(dir.clone()));
                for from in from {
                    let done = self.paste_one(&root, from, dir, *cut, cx);
                    if let Err(error) = done {
                        result = Err(error);
                    }
                }
                result
            }
            FileOp::Trash(paths) => {
                self.confirm_trash(paths.clone(), window, cx);
                return;
            }
        };
        files::invalidate_index(&root);
        match result {
            Ok(expand) => {
                if let Some(explorer) = &self.explorer {
                    explorer.update(cx, |explorer, cx| match expand {
                        Some(folder) => explorer.expand(&folder, cx),
                        None => explorer.reload(cx),
                    });
                }
            }
            Err(error) => report(
                tr("Cannot complete the operation", "操作できません"),
                &error,
                window,
                cx,
            ),
        }
    }

    fn paste_one(
        &mut self,
        root: &Path,
        from: &Path,
        dir: &Path,
        cut: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Some(name) = from.file_name().filter(|_| cut) else {
            return files::copy_to_dir(root, from, dir).map(|_| ());
        };
        let to = dir.join(name);
        if to != from {
            files::rename(root, from, &to)?;
            self.follow_move(from, &to, cx);
            self.history.rename(from, &to);
        }
        Ok(())
    }

    fn editors_under(&self, path: &Path, cx: &App) -> Vec<Entity<EditorTab>> {
        self.editors
            .iter()
            .filter(|tab| tab.read(cx).document.path.starts_with(path))
            .cloned()
            .collect()
    }

    fn follow_move(&mut self, from: &Path, to: &Path, cx: &mut Context<Self>) {
        for editor in self.editors_under(from, cx) {
            let path = editor.read(cx).document.path.clone();
            let moved = match path.strip_prefix(from) {
                Ok(rest) if !rest.as_os_str().is_empty() => to.join(rest),
                _ => to.to_path_buf(),
            };
            editor.update(cx, |editor, cx| editor.retarget(moved, cx));
        }
    }

    /// 確認してから、ごみ箱に移動する。
    fn confirm_trash(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let name = match paths.as_slice() {
            [] => return,
            [path] => path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            paths => trf!("{} items", "{}項目", paths.len()),
        };
        let unsaved = paths
            .iter()
            .flat_map(|path| self.editors_under(path, cx))
            .any(|tab| tab.read(cx).dirty);
        let detail = unsaved.then_some(tr(
            "Files with unsaved changes stay open.",
            "未保存の変更があるファイルは、開いたまま残ります。",
        ));
        let answer = window.prompt(
            PromptLevel::Warning,
            &trf!(
                "Move \"{name}\" to the Trash?",
                "「{name}」をごみ箱に移動しますか"
            ),
            detail,
            &[tr("Move", "移動する"), tr("Cancel", "キャンセル")],
            cx,
        );
        cx.spawn_in(window, async move |workspace, cx| {
            if answer.await != Ok(0) {
                return;
            }
            let _ = workspace.update_in(cx, |workspace, window, cx| {
                for path in &paths {
                    workspace.trash_path(path, window, cx);
                }
            });
        })
        .detach();
    }

    fn trash_path(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.folder.clone() else {
            return;
        };
        let open = self.editors_under(path, cx);
        if let Err(error) = (self.trash)(&root, path) {
            report(
                tr("Cannot move to the Trash", "ごみ箱に移動できません"),
                &error,
                window,
                cx,
            );
            return;
        }
        for editor in open {
            // 変更のないタブは閉じ、変更のあるタブは削除されたものとして残す。
            if editor.read(cx).dirty {
                editor.update(cx, |editor, cx| editor.refresh(window, cx));
            } else {
                self.remove_editor(editor, window, cx);
            }
        }
        if let Some(explorer) = &self.explorer {
            explorer.update(cx, |explorer, cx| explorer.reload(cx));
        }
    }

    pub(super) fn save_current(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = self.current(window, cx).and_then(|id| self.editor(id)) {
            self.save_editor(editor, false, window, cx);
        }
    }

    /// 設定に応じて、入力が止まった後か、フォーカスが外れた時に保存する。
    fn auto_save(&mut self, tab: &Entity<EditorTab>, window: &mut Window, cx: &mut Context<Self>) {
        let state = tab.read(cx).state.clone();
        let editor = tab.downgrade();
        let mut typed = 0u64;
        let generation = std::rc::Rc::new(std::cell::Cell::new(typed));
        cx.subscribe_in(
            &state,
            window,
            move |_, _, event: &InputEvent, window, cx| {
                let mode = crate::settings::get(cx).editor_auto_save;
                let delay = match event {
                    InputEvent::Change if mode == "afterDelay" => AUTO_SAVE_DELAY,
                    InputEvent::Blur if mode == "onFocusChange" => Duration::ZERO,
                    _ => return,
                };
                typed += 1;
                generation.set(typed);
                let (editor, generation, at) = (editor.clone(), generation.clone(), typed);
                cx.spawn_in(window, async move |_, cx| {
                    cx.background_executor().timer(delay).await;
                    if generation.get() != at {
                        return;
                    }
                    let _ = editor.update_in(cx, |editor, window, cx| {
                        if editor.can_auto_save() {
                            editor.tidy(window, cx);
                            let _ = editor.save(false, cx);
                        }
                    });
                })
                .detach();
            },
        )
        .detach();
    }

    /// 保存する。ディスクが変わっていれば、上書きを確認する。`then_close` は保存の後に閉じる。
    pub(super) fn save_editor(
        &mut self,
        editor: Entity<EditorTab>,
        then_close: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if editor.read(cx).document.untitled {
            // コマンドラインで指定した新しいファイルは、その場所に保存する。
            let path = editor.read(cx).document.path.clone();
            if self.intended.contains(&path) {
                match self.write_as(&editor, &path, window, cx) {
                    Ok(()) if then_close => self.remove_editor(editor, window, cx),
                    Ok(()) => {}
                    Err(error) => report(
                        tr("Cannot save the file", "保存できません"),
                        &error,
                        window,
                        cx,
                    ),
                }
            } else {
                self.save_as(editor, then_close, window, cx);
            }
            return;
        }
        if let Some(format) = self.format_before_save(&editor, cx) {
            let before = editor.read(cx).text(cx);
            cx.spawn_in(window, async move |workspace, cx| {
                let found = format.await;
                let _ = workspace.update_in(cx, |workspace, window, cx| {
                    // 待つ間に編集した場合は、整形せずに保存する。
                    if let Ok(found) = found {
                        let edits = serde_json::from_value::<Option<Vec<_>>>(found);
                        if let (Ok(Some(edits)), true) = (edits, editor.read(cx).text(cx) == before)
                        {
                            editor.update(cx, |editor, cx| editor.apply_edits(edits, window, cx));
                        }
                    }
                    workspace.save_now(editor, then_close, window, cx);
                });
            })
            .detach();
            return;
        }
        self.save_now(editor, then_close, window, cx);
    }

    fn save_now(
        &mut self,
        editor: Entity<EditorTab>,
        then_close: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let saved = editor.update(cx, |editor, cx| {
            editor.tidy(window, cx);
            editor.save(false, cx)
        });
        if saved.is_ok() && !then_close && editor.read(cx).blame {
            self.load_blame(editor.clone(), window, cx);
        }
        match saved {
            Ok(()) if then_close => self.remove_editor(editor, window, cx),
            Ok(()) | Err(SaveError::Failed(_)) => {}
            Err(SaveError::Conflict) => {
                let answer = window.prompt(
                    PromptLevel::Warning,
                    tr("The file changed on disk", "ディスクの内容が変わっています"),
                    Some(tr(
                        "Overwriting discards the changes made elsewhere.",
                        "上書きすると、ほかで加えた変更は失われます。",
                    )),
                    &[tr("Overwrite", "上書きする"), tr("Cancel", "キャンセル")],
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
        let message = trf!(
            "Save changes to {}?",
            "{} の変更を保存しますか",
            editor.read(cx).name()
        );
        let answer = window.prompt(
            PromptLevel::Warning,
            &message,
            None,
            &[
                tr("Save", "保存する"),
                tr("Discard", "破棄する"),
                tr("Cancel", "キャンセル"),
            ],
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
        self.history.close(editor.read(cx).document.path.clone());
        self.drop_editor(editor, window, cx);
    }

    /// 閉じたタブに数えずに取り除く。
    fn drop_editor(
        &mut self,
        editor: Entity<EditorTab>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editors.retain(|held| *held != editor);
        self.area_of(PanelId::from(editor.entity_id()), cx)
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

    /// 実行中の端末があれば確認して、後で閉じる。
    fn may_end_terminals(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let busy = self.tabs.iter().any(|tab| {
            self.pty
                .foreground(&tab.read(cx).id)
                .is_some_and(|foreground| !foreground.shell)
        });
        if !busy || self.quit_confirmed {
            return true;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            tr(
                "Quit while terminals are still running?",
                "実行中の端末があります。終了しますか？",
            ),
            None,
            &[tr("Quit", "終了"), tr("Cancel", "キャンセル")],
            cx,
        );
        cx.spawn_in(window, async move |workspace, cx| {
            if answer.await == Ok(0) {
                let _ = workspace.update_in(cx, |workspace, _, _| {
                    workspace.quit_confirmed = true;
                });
                let _ = cx.update(|window, _| window.remove_window());
            } else {
                let _ = cx.update(|_, cx| crate::app::cancel_quit(cx));
            }
        })
        .detach();
        false
    }

    /// 閉じてよければ `true`。未保存のファイルがあれば確認して、後で閉じる。
    pub(crate) fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.back_up(cx);
        self.save(cx);
        let unsaved = self.unsaved(cx);
        if unsaved.is_empty() {
            return self.may_end_terminals(window, cx);
        }
        let names: Vec<_> = unsaved.iter().map(|tab| tab.read(cx).name()).collect();
        let answer = window.prompt(
            PromptLevel::Warning,
            tr("You have unsaved changes", "未保存の変更があります"),
            Some(&names.join("\n")),
            &[
                tr("Save All and Quit", "すべて保存して終了"),
                tr("Discard and Quit", "破棄して終了"),
                tr("Cancel", "キャンセル"),
            ],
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
                } else {
                    crate::app::cancel_quit(cx);
                }
            });
        })
        .detach();
        false
    }
}

/// 名前だけを受け付ける。ほかのフォルダーへの移動は、切り取りと貼り付けで行う。
fn checked_name(name: &str) -> Result<&str, String> {
    if name == "." || name == ".." || name.contains(['/', '\\', '\0']) {
        return Err(tr(
            "The name contains characters that cannot be used.",
            "名前に使えない文字が含まれています。",
        )
        .into());
    }
    Ok(name)
}

pub(super) fn report(title: &str, detail: &str, window: &mut Window, cx: &mut Context<Workspace>) {
    if let Some(dir) = crate::settings::dir(cx) {
        let message = format!("{title}: {detail}");
        let _ = sdedit_core::error_log::append_error(&dir, "app", &message);
    }
    // 閉じるだけなので、答えは待たない。
    drop(window.prompt(
        PromptLevel::Warning,
        title,
        Some(detail),
        &[tr("Close", "閉じる")],
        cx,
    ));
}
