//! エディタの操作（ED1）。名前を付けて保存、すべて保存、無題、行へ移動、競合の比較。

use super::*;
use crate::compare_view::{CompareEvent, CompareView};
use crate::document::Document;

impl Workspace {
    pub(super) fn current_editor(&self, window: &Window, cx: &App) -> Option<Entity<EditorTab>> {
        self.current(window, cx).and_then(|id| self.editor(id))
    }

    /// 画像か Markdown のプレビューのタブ。1つを使い回す。
    pub(super) fn show_preview(
        &mut self,
        path: PathBuf,
        text: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let root = self.root_for(&path);
        let view = match &self.preview_view {
            Some(view) => {
                view.update(cx, |view, cx| view.show(root, path, text, cx));
                view.clone()
            }
            None => {
                let view = cx.new(|cx| PreviewView::new(root, path, text, cx));
                cx.subscribe_in(&view, window, |workspace, _, event, window, cx| {
                    let PreviewEvent::Open(path) = event;
                    workspace.open_file(path, None, window, cx)
                })
                .detach();
                self.preview_view = Some(view.clone());
                view
            }
        };
        self.open_tool(tools::PREVIEW, view, window, cx);
    }

    /// プレビューを、エディタのスクロールに合わせる。
    pub(super) fn follow_preview(&mut self, editor: &Entity<EditorTab>, cx: &mut Context<Self>) {
        let Some(view) = &self.preview_view else {
            return;
        };
        let editor = editor.read(cx);
        if view.read(cx).path != editor.document.path {
            return;
        }
        let Some(rows) = editor.state.read(cx).visible_row_range() else {
            return;
        };
        view.update(cx, |view, cx| view.follow(rows.start, cx));
    }

    /// 今の Markdown のプレビューを開く。`split` なら、エディタの右に分ける。
    pub(super) fn show_markdown(
        &mut self,
        split: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = self.current_editor(window, cx) else {
            return;
        };
        let (path, text) = {
            let editor = editor.read(cx);
            (editor.document.path.clone(), editor.text(cx))
        };
        let extension = path
            .extension()
            .map(|extension| extension.to_string_lossy().to_ascii_lowercase());
        if !matches!(extension.as_deref(), Some("md" | "markdown" | "mdx")) {
            return;
        }
        let new = self.preview_view.is_none();
        self.show_preview(path, Some(text), window, cx);
        if new && split {
            self.split_off(Placement::Right, window, cx);
        }
    }

    /// 開いているプレビューを、編集中の内容に合わせる。
    pub(super) fn update_preview(&mut self, editor: &Entity<EditorTab>, cx: &mut Context<Self>) {
        let Some(view) = &self.preview_view else {
            return;
        };
        let editor = editor.read(cx);
        let path = &editor.document.path;
        if view.read(cx).path != *path || view.read(cx).text.is_none() {
            return;
        }
        let (path, text) = (path.clone(), editor.text(cx));
        if view.read(cx).text.as_deref() != Some(text.as_str()) {
            let root = self.root_for(&path);
            view.update(cx, |view, cx| view.show(root, path, Some(text), cx));
        }
    }

    /// 無題のファイル。保存する時に場所を決める。
    pub(super) fn new_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.folder.clone() else {
            return;
        };
        let path = (1..)
            .map(|number| root.join(format!("Untitled-{number}")))
            .find(|path| {
                !path.exists()
                    && self
                        .editors
                        .iter()
                        .all(|tab| tab.read(cx).document.path != *path)
            })
            .expect("an unused number exists");
        let tab = EditorTab::untitled(
            generate_session_id(),
            Document::untitled(&root, &path),
            self.backups(),
            window,
            cx,
        );
        self.add_editor(tab, window, cx);
    }

    /// まだないファイル。保存すると、その場所に作る。
    pub(super) fn new_file_at(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return;
        };
        let Ok(parent) = canonicalize(parent) else {
            return;
        };
        let path = parent.join(name);
        let open = self
            .editors
            .iter()
            .find(|tab| tab.read(cx).document.path == path)
            .cloned();
        if let Some(tab) = open {
            self.focus_panel(PanelId::from(tab.entity_id()), window, cx);
            return;
        }
        let root = self.root_for(&path);
        self.intended.insert(path.clone());
        let tab = EditorTab::untitled(
            generate_session_id(),
            Document::untitled(&root, &path),
            self.backups(),
            window,
            cx,
        );
        self.add_editor(tab, window, cx);
    }

    /// 保存する場所を選んでから保存する。`then_close` は保存の後に閉じる。
    pub(super) fn save_as(
        &mut self,
        editor: Entity<EditorTab>,
        then_close: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (dir, name) = {
            let path = &editor.read(cx).document.path;
            (
                path.parent().map(Path::to_path_buf).unwrap_or_default(),
                path.file_name()
                    .map(|name| name.to_string_lossy().into_owned()),
            )
        };
        let chosen = cx.prompt_for_new_path(&dir, name.as_deref());
        cx.spawn_in(window, async move |workspace, cx| {
            let Ok(Ok(Some(path))) = chosen.await else {
                return;
            };
            let _ = workspace.update_in(cx, |workspace, window, cx| {
                match workspace.write_as(&editor, &path, window, cx) {
                    Ok(()) if then_close => workspace.close_editor(editor, window, cx),
                    Ok(()) => {}
                    Err(error) => editing::report(
                        tr("Cannot save the file", "保存できません"),
                        &error,
                        window,
                        cx,
                    ),
                }
            });
        })
        .detach();
    }

    pub(super) fn write_as(
        &mut self,
        editor: &Entity<EditorTab>,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let path = match (path.parent(), path.file_name()) {
            (Some(parent), Some(name)) => canonicalize(parent)
                .map_err(|error| error.to_string())?
                .join(name),
            _ => return Err("Select a file path.".into()),
        };
        let other = self
            .editors
            .iter()
            .any(|tab| tab != editor && tab.read(cx).document.path == path);
        if other {
            return Err(tr(
                "The file is open in another tab.",
                "そのファイルは、別のタブで開いています。",
            )
            .into());
        }
        let root = self.root_for(&path);
        editor.update(cx, |editor, cx| editor.write_to(&root, &path, window, cx))?;
        sdedit_core::files::invalidate_index(&root);
        self.files_changed(&[path], false, window, cx);
        Ok(())
    }

    /// フォルダーの外のファイルは、そのファイルのフォルダーを範囲にする。
    pub(super) fn root_for(&self, path: &Path) -> PathBuf {
        match &self.folder {
            Some(root) if path.starts_with(root) => root.clone(),
            _ => path.parent().map(Path::to_path_buf).unwrap_or_default(),
        }
    }

    /// 無題を除く、変更のあるファイルを保存する。競合は1つずつ確認する。
    pub(super) fn save_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dirty: Vec<_> = self
            .editors
            .iter()
            .filter(|tab| {
                let tab = tab.read(cx);
                tab.dirty && !tab.document.untitled
            })
            .cloned()
            .collect();
        for editor in dirty {
            self.save_editor(editor, false, window, cx);
        }
    }

    pub(super) fn duplicate_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = self.current_editor(window, cx) {
            editor.update(cx, |editor, cx| editor.duplicate_line(window, cx));
        }
    }

    pub(super) fn ask_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.current_editor(window, cx) else {
            return;
        };
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr("Line (:column)", "行（:列）")));
        cx.subscribe_in(
            &input,
            window,
            move |workspace, input, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => {
                    let text = input.read(cx).value().to_string();
                    workspace.line_prompt = None;
                    let mut parts = text.splitn(2, ':').map(|part| part.trim().parse::<u32>());
                    if let Some(Ok(line)) = parts.next() {
                        let column = parts.next().and_then(Result::ok).unwrap_or(1);
                        editor.update(cx, |editor, cx| editor.go_to(line, column, window, cx));
                        let id = PanelId::from(editor.entity_id());
                        workspace.focus_panel(id, window, cx);
                    }
                    cx.notify();
                }
                InputEvent::Blur => {
                    workspace.line_prompt = None;
                    cx.notify();
                }
                _ => {}
            },
        )
        .detach();
        input.update(cx, |input, cx| input.focus(window, cx));
        self.line_prompt = Some(input);
        cx.notify();
    }

    /// ディスクの内容と編集中の内容を並べて、どちらを残すか選ぶ。
    pub(super) fn compare_with_disk(
        &mut self,
        editor: Entity<EditorTab>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (path, mine) = {
            let editor = editor.read(cx);
            (editor.document.path.clone(), editor.text(cx))
        };
        let root = self.root_for(&path);
        let disk = sdedit_core::files::read(&root, &path)
            .map(|file| file.content)
            .unwrap_or_default();
        let view = match &self.compare {
            Some(view) => {
                view.update(cx, |view, cx| view.show(path, &disk, &mine, cx));
                view.clone()
            }
            None => {
                let view = cx.new(|cx| CompareView::new(path, &disk, &mine, cx));
                cx.subscribe_in(
                    &view,
                    window,
                    |workspace, _, event: &CompareEvent, window, cx| {
                        workspace.resolve_conflict(event, window, cx)
                    },
                )
                .detach();
                self.compare = Some(view.clone());
                view
            }
        };
        self.open_tool(tools::COMPARE, view, window, cx);
    }

    fn resolve_conflict(
        &mut self,
        event: &CompareEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (path, keep) = match event {
            CompareEvent::UseDisk(path) => (path, false),
            CompareEvent::KeepMine(path) => (path, true),
        };
        let Some(editor) = self
            .editors
            .iter()
            .find(|tab| tab.read(cx).document.path == *path)
            .cloned()
        else {
            return;
        };
        let id = PanelId::from(editor.entity_id());
        let done = editor.update(cx, |editor, cx| match keep {
            true => editor.save(true, cx).is_ok(),
            false => editor.revert(window, cx),
        });
        if done {
            if let Some(view) = &self.compare {
                let tool = PanelId::from(view.entity_id());
                self.close_tool(tool, window, cx);
            }
            self.focus_panel(id, window, cx);
        }
    }
}
