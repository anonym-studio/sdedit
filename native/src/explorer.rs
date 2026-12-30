//! フォルダーの一覧（FS1）。開いたフォルダーの中身だけを読む。

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use gpui::prelude::*;
use gpui::{div, px, rgb, Context, Entity, EventEmitter, SharedString, Window};
use gpui_kit::component::{
    list::ListItem,
    tree::{tree, TreeEvent, TreeItem, TreeState},
};
use sdedit_core::files;

/// ファイルが選ばれた。
pub struct OpenFile(pub PathBuf);

impl EventEmitter<OpenFile> for Explorer {}

pub struct Explorer {
    root: PathBuf,
    pub(crate) tree: Entity<TreeState>,
    expanded: BTreeSet<SharedString>,
    /// 表示中の項目。中身が変わった時だけ作り直す。
    shown: Vec<(SharedString, bool)>,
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
        div()
            .size_full()
            .flex()
            .flex_col()
            .text_size(px(12.))
            .child(
                div()
                    .px_2()
                    .py_1()
                    .text_color(rgb(0x999999))
                    .child("EXPLORER"),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(tree(&self.tree, move |ix, entry, _, _, _| {
                        let item = entry.item();
                        let mark = match (entry.is_folder(), entry.is_expanded()) {
                            (true, true) => "▾",
                            (true, false) => "▸",
                            _ => "",
                        };
                        let (explorer, id, folder) =
                            (explorer.clone(), item.id.clone(), entry.is_folder());
                        ListItem::new(ix)
                            .pl(px(8. + 12. * entry.depth() as f32))
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .child(div().w(px(10.)).child(mark))
                                    .child(item.label.clone()),
                            )
                            .on_click(move |_, _, cx| {
                                if !folder {
                                    let path = PathBuf::from(id.as_ref());
                                    let _ = explorer.update(cx, |_, cx| cx.emit(OpenFile(path)));
                                }
                            })
                    })),
            )
    }
}
