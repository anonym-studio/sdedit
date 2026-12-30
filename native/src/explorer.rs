//! フォルダーの一覧（FS1）。開いたフォルダーの中身だけを読む。

use crate::i18n::tr;
use crate::theme;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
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
    Trash(PathBuf),
    Paste {
        from: PathBuf,
        dir: PathBuf,
        cut: bool,
    },
}

#[derive(Debug)]
pub enum ExplorerEvent {
    /// `true` は仮開き（1回のクリック）。
    Open(PathBuf, bool),
    Do(FileOp),
}

impl EventEmitter<ExplorerEvent> for Explorer {}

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
    clipboard: Option<(PathBuf, bool)>,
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
        let item =
            |label: &'static str,
             action: Box<dyn Fn(&mut Self, &mut Window, &mut Context<Self>)>| {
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
        let act = |label: &'static str, op: fn(PathBuf) -> FileOp| {
            let path = path.clone();
            item(
                label,
                Box::new(move |_, _, cx| cx.emit(ExplorerEvent::Do(op(path.clone())))),
            )
        };
        let hold = |label: &'static str, cut: bool| {
            let path = path.clone();
            item(
                label,
                Box::new(move |explorer, _, _| explorer.clipboard = Some((path.clone(), cut))),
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
        .item(act(tr("Duplicate", "複製"), FileOp::Duplicate))
        .item(act(tr("Move to Trash…", "ごみ箱に移動…"), FileOp::Trash))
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
    }

    fn paste(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        let Some((from, cut)) = self.clipboard.clone() else {
            return;
        };
        // 切り取りは1回だけ貼り付ける。
        if cut {
            self.clipboard = None;
        }
        cx.emit(ExplorerEvent::Do(FileOp::Paste { from, dir, cut }));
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
            .on_key_down(cx.listener(|explorer, event: &gpui::KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && explorer.prompt.take().is_some() {
                    cx.notify();
                }
            }))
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
                        ListItem::new(ix)
                            .h(px(24.))
                            .px_0()
                            .py_0()
                            .child(
                                div()
                                    .relative()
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
                                    .child(div().min_w_0().truncate().child(item.label.clone())),
                            )
                            .on_click(move |event, _, cx| {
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
