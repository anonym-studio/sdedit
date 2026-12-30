//! フォルダーの一覧（FS1）。開いたフォルダーの中身だけを読む。

use crate::i18n::tr;
use crate::theme;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::prelude::*;
use gpui::{
    div, px, rgb, App, ClipboardItem, Context, Entity, EventEmitter, SharedString, WeakEntity,
    Window,
};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    input::{Input, InputEvent, InputState},
    list::ListItem,
    menu::{PopupMenu, PopupMenuItem},
    tree::{tree, TreeEntry, TreeEvent, TreeItem, TreeState},
    Icon, Sizable as _,
};
use sdedit_core::files;

/// ファイルの操作。開いているエディタを追従させるため、ウィンドウが実行する。
#[derive(Debug, PartialEq)]
pub enum FileOp {
    Create {
        dir: PathBuf,
        name: String,
        folder: bool,
    },
    Rename {
        from: PathBuf,
        name: String,
    },
    Duplicate(PathBuf),
    Trash(Vec<PathBuf>),
    Paste {
        from: Vec<PathBuf>,
        dir: PathBuf,
        cut: bool,
    },
}

#[derive(Debug)]
pub enum ExplorerEvent {
    /// `true` は仮開き（1回のクリック）。
    Open(PathBuf, bool),
    Do(FileOp),
    /// 選んだ2つのファイルを比べる。
    Compare(PathBuf, PathBuf),
}

impl EventEmitter<ExplorerEvent> for Explorer {}

/// 一覧の項目をドラッグしている値。端末はパスを入力する。
#[derive(Clone)]
pub struct DraggedPaths(pub Vec<PathBuf>);

impl Render for DraggedPaths {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let label = match self.0.as_slice() {
            [path] => path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            paths => paths.len().to_string(),
        };
        div()
            .px_2()
            .rounded(px(5.))
            .bg(rgb(theme::raised()))
            .text_color(rgb(theme::text()))
            .text_size(px(12.))
            .child(label)
    }
}

/// 右クリックメニューの項目の処理。
type MenuAction = Box<dyn Fn(&mut Explorer, &mut Window, &mut Context<Explorer>)>;

/// 階層1つ分の字下げ。
const INDENT: f32 = 15.;

/// 名前を入力して行う操作。
#[derive(Clone)]
pub enum Ask {
    NewFile(PathBuf),
    NewFolder(PathBuf),
    Rename(PathBuf),
}

struct Prompt {
    ask: Ask,
    input: Entity<InputState>,
}

pub struct Explorer {
    root: PathBuf,
    pub(crate) tree: Entity<TreeState>,
    expanded: BTreeSet<SharedString>,
    /// 表示中の項目。中身が変わった時だけ作り直す。
    shown: Vec<(SharedString, bool)>,
    prompt: Option<Prompt>,
    /// 切り取りかコピーをしたパス。`true` は切り取り。
    clipboard: Option<(Vec<PathBuf>, bool)>,
    /// `⌘クリック` で複数選んだ項目。
    marked: BTreeSet<SharedString>,
    /// `⇧クリック` で範囲を選ぶ時の起点。
    anchor: Option<SharedString>,
    /// Git の変更の印。フォルダーには、中に変更があることを示す。
    git: Rc<BTreeMap<PathBuf, char>>,
}

impl Explorer {
    pub fn new(root: PathBuf, cx: &mut Context<Self>) -> Self {
        let tree = cx.new(|cx| TreeState::new(cx));
        cx.subscribe(&tree, |explorer, _, event: &TreeEvent, cx| {
            match event {
                TreeEvent::Expanded(id) => explorer.expanded.insert(id.clone()),
                TreeEvent::Collapsed(id) => explorer.expanded.remove(id),
            };
            explorer.reload(cx);
        })
        .detach();
        let mut explorer = Self {
            root,
            tree,
            expanded: BTreeSet::new(),
            shown: Vec::new(),
            prompt: None,
            clipboard: None,
            marked: BTreeSet::new(),
            anchor: None,
            git: Rc::default(),
        };
        explorer.reload(cx);
        explorer
    }

    /// 開いているフォルダーを読み直す。
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let mut shown = Vec::new();
        let items = self.items(&self.root, &mut shown);
        if shown == self.shown {
            return;
        }
        self.shown = shown;
        self.tree.update(cx, |tree, cx| {
            let selected = tree.selected_item().map(|item| item.id.clone());
            tree.set_items(items, cx);
            if let Some(id) = selected {
                tree.set_selected_item(Some(&TreeItem::new(id, "")), cx);
            }
        });
        cx.notify();
    }

    /// 変更のあるファイル（絶対パスと印の文字）を受け取る。
    pub fn show_changes(&mut self, files: Vec<(PathBuf, char)>, cx: &mut Context<Self>) {
        let mut marks = BTreeMap::new();
        for (path, letter) in files {
            let mut parent = path.parent();
            while let Some(folder) = parent.filter(|folder| folder.starts_with(&self.root)) {
                marks.entry(folder.to_path_buf()).or_insert('•');
                parent = folder.parent();
            }
            marks.insert(path, letter);
        }
        if *self.git != marks {
            self.git = Rc::new(marks);
            cx.notify();
        }
    }

    #[cfg(test)]
    pub fn mark_of(&self, path: &Path) -> Option<char> {
        self.git.get(path).copied()
    }

    /// 操作の対象。`path` を複数選択に含むなら、選んだ全部。中の項目は、親に含める。
    fn targets(&self, path: &Path) -> Vec<PathBuf> {
        if !self.marked.contains(path.to_string_lossy().as_ref()) {
            return vec![path.to_path_buf()];
        }
        let mut targets: Vec<PathBuf> = Vec::new();
        for id in &self.marked {
            let path = PathBuf::from(id.as_ref());
            if path.exists() && !targets.iter().any(|held| path.starts_with(held)) {
                targets.push(path);
            }
        }
        targets
    }

    pub fn toggle_mark(&mut self, id: SharedString, cx: &mut Context<Self>) {
        // 最初の `⌘クリック` は、選択中の項目も含める。
        if self.marked.is_empty() {
            if let Some(selected) = self.tree.read(cx).selected_item() {
                self.marked.insert(selected.id.clone());
            }
        }
        if !self.marked.remove(&id) {
            self.marked.insert(id.clone());
        }
        self.anchor = Some(id);
        cx.notify();
    }

    /// 起点から `id` まで、表示している順に選ぶ。
    pub fn mark_range(&mut self, id: SharedString, cx: &mut Context<Self>) {
        let position = |id: &SharedString| self.shown.iter().position(|(shown, _)| shown == id);
        let Some(end) = position(&id) else {
            return;
        };
        let start = self.anchor.as_ref().and_then(position).unwrap_or(end);
        self.marked = self.shown[start.min(end)..=start.max(end)]
            .iter()
            .map(|(id, _)| id.clone())
            .collect();
        cx.notify();
    }

    fn selected_path(&self, cx: &App) -> Option<PathBuf> {
        self.tree
            .read(cx)
            .selected_item()
            .map(|item| PathBuf::from(item.id.as_ref()))
    }

    /// 選択中の項目へのキー操作。扱ったら `true`。
    fn key(&mut self, key: &gpui::Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(path) = self.selected_path(cx) else {
            return false;
        };
        let command = key.modifiers.platform;
        match key.key.as_str() {
            "f2" => self.ask(Ask::Rename(path), window, cx),
            "enter" if path.is_file() => cx.emit(ExplorerEvent::Open(path, false)),
            "backspace" if command => {
                let targets = self.targets(&path);
                cx.emit(ExplorerEvent::Do(FileOp::Trash(targets)))
            }
            "c" | "x" if command => self.clipboard = Some((self.targets(&path), key.key == "x")),
            "v" if command => {
                let dir = self.target_folder(cx);
                self.paste(dir, cx)
            }
            _ => return false,
        }
        true
    }

    /// 次に作り直した時に、このフォルダーを展開する。
    pub fn expand(&mut self, folder: &Path, cx: &mut Context<Self>) {
        let mut current = Some(folder);
        while let Some(folder) = current.filter(|folder| *folder != self.root) {
            let id = folder.to_string_lossy().into_owned();
            self.expanded.insert(id.into());
            current = folder.parent();
        }
        self.reload(cx);
    }

    /// 新しい項目を作るフォルダー。選択しているフォルダーか、選択したファイルのあるフォルダー。
    fn target_folder(&self, cx: &App) -> PathBuf {
        let selected = self.tree.read(cx).selected_item();
        let path = selected.map(|item| PathBuf::from(item.id.as_ref()));
        match path {
            Some(path) if path.is_dir() => path,
            Some(path) => path.parent().unwrap_or(&self.root).to_path_buf(),
            None => self.root.clone(),
        }
    }

    /// 名前の入力欄を開く。
    pub fn ask(&mut self, ask: Ask, window: &mut Window, cx: &mut Context<Self>) {
        let initial = match &ask {
            Ask::Rename(path) => path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            _ => String::new(),
        };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(initial));
        cx.subscribe_in(&input, window, |explorer, _, event: &InputEvent, _, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                explorer.confirm(cx);
            }
        })
        .detach();
        input.update(cx, |input, cx| input.focus(window, cx));
        self.prompt = Some(Prompt { ask, input });
        cx.notify();
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        let Some(prompt) = self.prompt.take() else {
            return;
        };
        cx.notify();
        let name = prompt.input.read(cx).value().trim().to_owned();
        if name.is_empty() {
            return;
        }
        let op = match prompt.ask {
            Ask::NewFile(dir) => FileOp::Create {
                dir,
                name,
                folder: false,
            },
            Ask::NewFolder(dir) => FileOp::Create {
                dir,
                name,
                folder: true,
            },
            Ask::Rename(from) => FileOp::Rename { from, name },
        };
        cx.emit(ExplorerEvent::Do(op));
    }

    fn menu(
        explorer: WeakEntity<Self>,
        entry: &TreeEntry,
        menu: PopupMenu,
        cx: &mut App,
    ) -> PopupMenu {
        let path = PathBuf::from(entry.item().id.as_ref());
        let dir = match entry.is_folder() {
            true => path.clone(),
            false => path.parent().map(Path::to_path_buf).unwrap_or_default(),
        };
        let pasteable = explorer
            .upgrade()
            .is_some_and(|explorer| explorer.read(cx).clipboard.is_some());
        let item = |label: &'static str, action: MenuAction| {
            let explorer = explorer.clone();
            PopupMenuItem::new(label).on_click(move |_, window, cx| {
                let _ = explorer.update(cx, |explorer, cx| action(explorer, window, cx));
            })
        };
        let ask = |label: &'static str, ask: Ask| {
            item(
                label,
                Box::new(move |explorer, window, cx| explorer.ask(ask.clone(), window, cx)),
            )
        };
        let act = |label: &'static str, op: fn(&Self, PathBuf) -> FileOp| {
            let path = path.clone();
            item(
                label,
                Box::new(move |explorer, _, cx| {
                    cx.emit(ExplorerEvent::Do(op(explorer, path.clone())))
                }),
            )
        };
        let hold = |label: &'static str, cut: bool| {
            let path = path.clone();
            item(
                label,
                Box::new(move |explorer, _, _| {
                    explorer.clipboard = Some((explorer.targets(&path), cut))
                }),
            )
        };
        let paste = {
            let dir = dir.clone();
            item(
                tr("Paste", "貼り付け"),
                Box::new(move |explorer, _, cx| explorer.paste(dir.clone(), cx)),
            )
        };
        let copy_path = |label: &'static str, path: String| {
            item(
                label,
                Box::new(move |_, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(path.clone()))
                }),
            )
        };
        let root = explorer
            .upgrade()
            .map(|explorer| explorer.read(cx).root.clone())
            .unwrap_or_default();
        let relative = path.strip_prefix(&root).unwrap_or(&path);
        let pair = explorer
            .upgrade()
            .map(|explorer| explorer.read(cx).targets(&path))
            .filter(|targets| targets.len() == 2 && targets.iter().all(|path| path.is_file()));
        let compare = pair.map(|pair| {
            item(
                tr("Compare Selected", "選んだ2つを比較"),
                Box::new(move |_, _, cx| {
                    cx.emit(ExplorerEvent::Compare(pair[0].clone(), pair[1].clone()))
                }),
            )
        });
        let reveal = {
            let path = path.clone();
            item(
                tr("Reveal in Finder", "Finder で表示"),
                Box::new(move |_, _, cx| cx.reveal_path(&path)),
            )
        };
        menu.item(ask(
            tr("New File…", "新しいファイル…"),
            Ask::NewFile(dir.clone()),
        ))
        .item(ask(
            tr("New Folder…", "新しいフォルダー…"),
            Ask::NewFolder(dir.clone()),
        ))
        .separator()
        .item(ask(tr("Rename…", "名前を変更…"), Ask::Rename(path.clone())))
        .item(act(tr("Duplicate", "複製"), |_, path| {
            FileOp::Duplicate(path)
        }))
        .item(act(
            tr("Move to Trash…", "ごみ箱に移動…"),
            |explorer, path| FileOp::Trash(explorer.targets(&path)),
        ))
        .separator()
        .item(hold(tr("Cut", "切り取り"), true))
        .item(hold(tr("Copy", "コピー"), false))
        .item(paste.disabled(!pasteable))
        .separator()
        .item(copy_path(
            tr("Copy Path", "パスをコピー"),
            path.to_string_lossy().into_owned(),
        ))
        .item(copy_path(
            tr("Copy Relative Path", "相対パスをコピー"),
            relative.to_string_lossy().into_owned(),
        ))
        .item(reveal)
        .when_some(compare, |menu, compare| menu.item(compare))
    }

    fn paste(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        let Some((from, cut)) = self.clipboard.clone() else {
            return;
        };
        self.marked.clear();
        // 切り取りは1回だけ貼り付ける。
        if cut {
            self.clipboard = None;
        }
        cx.emit(ExplorerEvent::Do(FileOp::Paste { from, dir, cut }));
    }

    /// ドラッグで、フォルダーへ移動する。今の場所と、自身の中へは移さない。
    fn move_into(&mut self, from: Vec<PathBuf>, dir: PathBuf, cx: &mut Context<Self>) {
        let from: Vec<_> = from
            .into_iter()
            .filter(|path| path.parent() != Some(&dir) && !dir.starts_with(path))
            .collect();
        if from.is_empty() {
            return;
        }
        self.marked.clear();
        cx.emit(ExplorerEvent::Do(FileOp::Paste {
            from,
            dir,
            cut: true,
        }));
    }

    fn items(&self, folder: &Path, shown: &mut Vec<(SharedString, bool)>) -> Vec<TreeItem> {
        let Ok(entries) = files::read_dir(&self.root, folder, true) else {
            return Vec::new();
        };
        entries
            .into_iter()
            .map(|entry| {
                let id = SharedString::from(entry.path.to_string_lossy().into_owned());
                let expanded = entry.is_directory && self.expanded.contains(&id);
                shown.push((id.clone(), expanded));
                let item = TreeItem::new(id, entry.name)
                    .folder(entry.is_directory)
                    .expanded(expanded);
                match expanded {
                    true => item.children(self.items(&entry.path, shown)),
                    false => item,
                }
            })
            .collect()
    }

    #[cfg(test)]
    pub fn names(&self) -> Vec<String> {
        self.shown
            .iter()
            .filter_map(|(id, _)| {
                let name = Path::new(id.as_ref()).strip_prefix(&self.root).ok()?;
                Some(name.to_string_lossy().into_owned())
            })
            .collect()
    }
}

impl Render for Explorer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let explorer = cx.weak_entity();
        let menu_explorer = explorer.clone();
        let git = self.git.clone();
        let marked = self.marked.clone();
        let dragged: BTreeMap<SharedString, Vec<PathBuf>> = marked
            .iter()
            .map(|id| (id.clone(), self.targets(Path::new(id.as_ref()))))
            .collect();
        let header_button = |id: &'static str, icon: IconName| {
            div()
                .id(id)
                .size(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(5.))
                .hover(|style| style.bg(rgb(theme::raised())))
                .child(Icon::new(icon).with_size(px(14.)))
        };
        let prompt = self.prompt.as_ref().map(|prompt| {
            let title = match prompt.ask {
                Ask::NewFile(_) => tr(
                    "New file (Return to create, Esc to cancel)",
                    "新しいファイル（Return で作成、Esc で取り消し）",
                ),
                Ask::NewFolder(_) => tr(
                    "New folder (Return to create, Esc to cancel)",
                    "新しいフォルダー（Return で作成、Esc で取り消し）",
                ),
                Ask::Rename(_) => tr(
                    "Rename (Return to save, Esc to cancel)",
                    "名前を変更（Return で保存、Esc で取り消し）",
                ),
            };
            div()
                .px_2()
                .pb_1()
                .child(div().text_color(rgb(theme::muted())).child(title))
                .child(Input::new(&prompt.input))
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .text_size(px(12.))
            .on_key_down(
                cx.listener(|explorer, event: &gpui::KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        explorer.prompt = None;
                        explorer.marked.clear();
                        cx.notify();
                    } else if explorer.prompt.is_none()
                        && explorer.key(&event.keystroke, window, cx)
                    {
                        cx.stop_propagation();
                    }
                }),
            )
            .child(
                div()
                    .flex_none()
                    .h(px(31.))
                    .flex()
                    .items_center()
                    .gap(px(1.))
                    .pl(px(11.))
                    .pr(px(6.))
                    .border_b_1()
                    .border_color(rgb(theme::line()))
                    // 見出しを押すと選択を外し、次の作成先をルートにする。
                    .child(
                        div()
                            .id("title")
                            .flex_1()
                            .text_size(px(10.5))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(rgb(theme::muted()))
                            .child(tr("EXPLORER", "エクスプローラー"))
                            .on_click(cx.listener(|explorer, _, _, cx| {
                                explorer
                                    .tree
                                    .update(cx, |tree, cx| tree.set_selected_index(None, cx))
                            })),
                    )
                    .child(
                        header_button("new-file", IconName::FilePlus).on_click(cx.listener(
                            |explorer, _, window, cx| {
                                let dir = explorer.target_folder(cx);
                                explorer.ask(Ask::NewFile(dir), window, cx)
                            },
                        )),
                    )
                    .child(header_button("new-folder", IconName::FolderPlus).on_click(
                        cx.listener(|explorer, _, window, cx| {
                            let dir = explorer.target_folder(cx);
                            explorer.ask(Ask::NewFolder(dir), window, cx)
                        }),
                    )),
            )
            .when_some(prompt, |view, prompt| view.child(prompt))
            .child(
                div().flex_1().min_h_0().child(
                    tree(&self.tree, move |ix, entry, _, _, _| {
                        let item = entry.item();
                        let chevron = entry.is_folder().then(|| match entry.is_expanded() {
                            true => IconName::ChevronDown,
                            false => IconName::ChevronRight,
                        });
                        let (icon, tint) = match (entry.is_folder(), entry.is_expanded()) {
                            (true, true) => (IconName::FolderOpen, theme::accent()),
                            (true, false) => (IconName::Folder, theme::accent()),
                            _ => (IconName::FileText, theme::muted()),
                        };
                        let depth = entry.depth();
                        let (explorer, id, folder) =
                            (explorer.clone(), item.id.clone(), entry.is_folder());
                        // 階層の線。親の矢印の下に引く。
                        let guides = (0..depth).map(|level| {
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .left(px(15. + INDENT * level as f32))
                                .w(px(1.))
                                .bg(rgb(theme::line()))
                        });
                        let path = PathBuf::from(id.as_ref());
                        let mark = git.get(&path).copied();
                        let paths = dragged
                            .get(&id)
                            .cloned()
                            .unwrap_or_else(|| vec![path.clone()]);
                        let into = folder.then(|| path.clone());
                        let dropped = explorer.clone();
                        ListItem::new(ix)
                            .h(px(24.))
                            .px_0()
                            .py_0()
                            .child(
                                div()
                                    .id(("entry", ix))
                                    .relative()
                                    .when(marked.contains(&id), |row| {
                                        row.bg(rgb(theme::accent_bg()))
                                    })
                                    .on_drag(DraggedPaths(paths), |paths, _, _, cx| {
                                        cx.new(|_| paths.clone())
                                    })
                                    .when_some(into, |row, into| {
                                        row.drag_over::<DraggedPaths>(|style, _, _, _| {
                                            style.bg(rgb(theme::raised()))
                                        })
                                        .on_drop(
                                            move |paths: &DraggedPaths, _, cx| {
                                                let (from, dir) = (paths.0.clone(), into.clone());
                                                let _ = dropped.update(cx, |explorer, cx| {
                                                    explorer.move_into(from, dir, cx)
                                                });
                                            },
                                        )
                                    })
                                    .h(px(24.))
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .pl(px(10. + INDENT * depth as f32))
                                    .pr(px(5.))
                                    .text_size(px(12.5))
                                    .children(guides)
                                    .child(div().w(px(11.)).flex_none().children(chevron.map(
                                        |chevron| {
                                            Icon::new(chevron)
                                                .with_size(px(11.))
                                                .text_color(rgb(theme::muted()))
                                        },
                                    )))
                                    .child(Icon::new(icon).with_size(px(14.)).text_color(rgb(tint)))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .child(item.label.clone()),
                                    )
                                    .children(mark.map(|mark| {
                                        let color = match mark {
                                            'A' | 'U' => theme::added_mark(),
                                            'D' => theme::danger(),
                                            _ => theme::modified_mark(),
                                        };
                                        div()
                                            .flex_none()
                                            .text_color(rgb(color))
                                            .child(mark.to_string())
                                    })),
                            )
                            .on_click(move |event, _, cx| {
                                if event.modifiers().platform {
                                    let _ = explorer.update(cx, |explorer, cx| {
                                        explorer.toggle_mark(id.clone(), cx)
                                    });
                                    return;
                                }
                                if event.modifiers().shift {
                                    let _ = explorer.update(cx, |explorer, cx| {
                                        explorer.mark_range(id.clone(), cx)
                                    });
                                    return;
                                }
                                let _ = explorer.update(cx, |explorer, cx| {
                                    explorer.anchor = Some(id.clone());
                                    explorer.marked.clear();
                                    cx.notify();
                                });
                                if !folder {
                                    let path = PathBuf::from(id.as_ref());
                                    let preview = event.click_count() < 2;
                                    let _ = explorer.update(cx, |_, cx| {
                                        cx.emit(ExplorerEvent::Open(path, preview))
                                    });
                                }
                            })
                    })
                    .context_menu(move |_, entry, menu, _, cx| {
                        Self::menu(menu_explorer.clone(), entry, menu, cx)
                    }),
                ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn marks_the_visible_range_from_the_anchor(cx: &mut gpui::TestAppContext) {
        cx.update(gpui_kit::init);
        let folder = tempfile::tempdir().unwrap();
        let root = sdedit_core::paths::canonicalize(folder.path()).unwrap();
        for name in ["a", "b", "c", "d"] {
            std::fs::write(root.join(name), "").unwrap();
        }
        let explorer = cx.add_window(|_, cx| Explorer::new(root.clone(), cx));
        let id = |name: &str| SharedString::from(root.join(name).to_string_lossy().into_owned());
        explorer
            .update(cx, |explorer, _, cx| {
                explorer.toggle_mark(id("c"), cx);
                explorer.mark_range(id("a"), cx);
                assert_eq!(explorer.marked, [id("a"), id("b"), id("c")].into());
                explorer.mark_range(id("d"), cx);
                assert_eq!(explorer.marked, [id("c"), id("d")].into());
            })
            .unwrap();
    }
}
