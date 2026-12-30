//! フォルダーごとの配置の保存と復元（LY1）。ドックの書き出し形式を、フォルダーを鍵に
//! 1つのファイルに保存する。

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use gpui_kit::component::dock::{DockAreaState, PanelInfo, PanelState};
use serde::{Deserialize, Serialize};

use crate::color::Color;

pub const TERMINAL_PANEL: &str = "Terminal";
pub const EDITOR_PANEL: &str = "Editor";
const FILE_NAME: &str = "layouts.json";

/// 端末1つ分の保存内容。
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct SavedTerminal {
    /// 保存した時のセッションID。復元の時に配置と端末を対応させる。
    pub key: String,
    /// 利用者が付けた名前。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    pub cwd: PathBuf,
}

impl SavedTerminal {
    pub fn state(&self) -> PanelState {
        let mut state = PanelState::new(TERMINAL_PANEL);
        state.info = PanelInfo::panel(serde_json::to_value(self).unwrap_or_default());
        state
    }

    pub fn read(state: &PanelState) -> Option<Self> {
        match &state.info {
            PanelInfo::Panel(value) if state.panel_name == TERMINAL_PANEL => {
                serde_json::from_value(value.clone()).ok()
            }
            _ => None,
        }
    }
}

/// エディタ1つ分の保存内容。内容は保存しない。
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct SavedEditor {
    pub key: String,
    pub path: PathBuf,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
}

impl SavedEditor {
    pub fn state(&self) -> PanelState {
        let mut state = PanelState::new(EDITOR_PANEL);
        state.info = PanelInfo::panel(serde_json::to_value(self).unwrap_or_default());
        state
    }

    pub fn read(state: &PanelState) -> Option<Self> {
        match &state.info {
            PanelInfo::Panel(value) if state.panel_name == EDITOR_PANEL => {
                serde_json::from_value(value.clone()).ok()
            }
            _ => None,
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Saved {
    Terminal(SavedTerminal),
    Editor(SavedEditor),
}

impl Saved {
    pub fn read(state: &PanelState) -> Option<Self> {
        SavedTerminal::read(state)
            .map(Self::Terminal)
            .or_else(|| SavedEditor::read(state).map(Self::Editor))
    }

    pub fn key(&self) -> &str {
        match self {
            Self::Terminal(terminal) => &terminal.key,
            Self::Editor(editor) => &editor.key,
        }
    }
}

/// 配置の中の端末とエディタを、並び順に返す。
pub fn panels(state: &PanelState) -> Vec<Saved> {
    match Saved::read(state) {
        Some(panel) => vec![panel],
        None => state.children.iter().flat_map(panels).collect(),
    }
}

/// `keep` が受け付けない端末と、それで空になった場所を取り除く。
pub fn prune(state: &PanelState, keep: &dyn Fn(&str) -> bool) -> Option<PanelState> {
    if matches!(state.info, PanelInfo::Panel(_)) {
        return Saved::read(state)
            .filter(|panel| keep(panel.key()))
            .map(|_| state.clone());
    }
    let kept: Vec<_> = state
        .children
        .iter()
        .enumerate()
        .filter_map(|(index, child)| prune(child, keep).map(|child| (index, child)))
        .collect();
    if kept.is_empty() {
        return None;
    }
    let mut next = state.clone();
    match &mut next.info {
        PanelInfo::Stack { sizes, .. } => {
            *sizes = kept
                .iter()
                .filter_map(|(index, _)| sizes.get(*index).copied())
                .collect();
        }
        PanelInfo::Tabs { active_index } => {
            *active_index = kept
                .iter()
                .position(|(index, _)| index == active_index)
                .unwrap_or(0);
        }
        PanelInfo::Panel(_) => {}
    }
    next.children = kept.into_iter().map(|(_, child)| child).collect();
    Some(next)
}

/// タブグループ1つ分の配置。
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct SavedGroup {
    pub name: String,
    pub state: DockAreaState,
}

/// フォルダー1つ分の配置。
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct SavedLayout {
    pub groups: Vec<SavedGroup>,
    pub active: usize,
}

/// グループがない版の保存内容も読む。
#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum Stored {
    Grouped(SavedLayout),
    Single(Box<DockAreaState>),
}

#[derive(Clone)]
pub struct Store {
    path: PathBuf,
}

impl Store {
    pub fn new(dir: &Path) -> Self {
        Self {
            path: dir.join(FILE_NAME),
        }
    }

    /// このアプリのデータを置くフォルダー。
    pub fn dir(&self) -> &Path {
        self.path.parent().unwrap_or(Path::new("."))
    }

    fn read(&self) -> BTreeMap<String, Stored> {
        fs::read(&self.path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    fn recent(&self) -> BTreeMap<String, Vec<PathBuf>> {
        fs::read(self.dir().join("recent-files.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// フォルダーごとの、最近開いたファイル（新しい順）。
    pub fn recent_files(&self, folder: &Path) -> Vec<PathBuf> {
        self.recent()
            .remove(folder.to_string_lossy().as_ref())
            .unwrap_or_default()
    }

    pub fn save_recent_files(&self, folder: &Path, files: &[PathBuf]) -> io::Result<()> {
        let mut recent = self.recent();
        recent.insert(folder.to_string_lossy().into_owned(), files.to_vec());
        fs::create_dir_all(self.dir())?;
        let partial = self.dir().join("recent-files.json.part");
        fs::write(&partial, serde_json::to_vec(&recent)?)?;
        fs::rename(partial, self.dir().join("recent-files.json"))
    }

    pub fn load(&self, folder: &Path) -> Option<SavedLayout> {
        match self.read().remove(folder.to_string_lossy().as_ref())? {
            Stored::Grouped(layout) => Some(layout),
            Stored::Single(state) => Some(SavedLayout {
                groups: vec![SavedGroup {
                    name: String::new(),
                    state: *state,
                }],
                active: 0,
            }),
        }
    }

    /// 書き込みの途中で終了しても壊れないように、別のファイルに書いてから置き換える。
    pub fn save(&self, folder: &Path, layout: &SavedLayout) -> io::Result<()> {
        let mut layouts = self.read();
        layouts.insert(
            folder.to_string_lossy().into_owned(),
            Stored::Grouped(layout.clone()),
        );
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir)?;
        }
        let partial = self.path.with_extension("json.part");
        fs::write(&partial, serde_json::to_vec(&layouts)?)?;
        fs::rename(partial, &self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{px, Axis};

    fn terminal(key: &str) -> PanelState {
        SavedTerminal {
            key: key.into(),
            title: None,
            color: None,
            cwd: "/".into(),
        }
        .state()
    }

    fn node(name: &str, info: PanelInfo, children: Vec<PanelState>) -> PanelState {
        PanelState {
            panel_name: name.into(),
            children,
            info,
        }
    }

    #[test]
    fn pruning_keeps_the_sizes_and_the_shown_tab_of_what_remains() {
        let state = node(
            "StackPanel",
            PanelInfo::stack(vec![px(100.), px(200.), px(300.)], Axis::Horizontal),
            vec![
                node("TabPanel", PanelInfo::tabs(0), vec![terminal("gone")]),
                node(
                    "TabPanel",
                    PanelInfo::tabs(2),
                    vec![terminal("a"), terminal("gone"), terminal("b")],
                ),
                node("TabPanel", PanelInfo::tabs(0), vec![terminal("c")]),
            ],
        );
        let pruned = prune(&state, &|key| key != "gone").unwrap();
        assert_eq!(
            pruned.info,
            PanelInfo::stack(vec![px(200.), px(300.)], Axis::Horizontal)
        );
        assert_eq!(pruned.children[0].info, PanelInfo::tabs(1));
        let keys: Vec<_> = panels(&pruned)
            .iter()
            .map(|panel| panel.key().to_owned())
            .collect();
        assert_eq!(keys, ["a", "b", "c"]);
        assert!(prune(&state, &|_| false).is_none());
    }

    #[test]
    fn keeps_a_layout_for_each_folder_and_ignores_a_broken_file() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(&dir.path().join("data"));
        assert!(store.load(Path::new("/one")).is_none());
        let state = |key: &str| SavedLayout {
            groups: vec![SavedGroup {
                name: "g".into(),
                state: DockAreaState {
                    center: terminal(key),
                    ..Default::default()
                },
            }],
            active: 0,
        };
        store.save(Path::new("/one"), &state("a")).unwrap();
        store.save(Path::new("/two"), &state("b")).unwrap();
        assert_eq!(store.load(Path::new("/one")), Some(state("a")));
        assert_eq!(store.load(Path::new("/two")), Some(state("b")));
        fs::write(&store.path, "{broken").unwrap();
        assert!(store.load(Path::new("/one")).is_none());
    }
}
