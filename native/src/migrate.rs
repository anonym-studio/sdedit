//! 今の版（`v0.1.x`）からの引き継ぎ（MG1）。今の版の保存先は読むだけで、変えない。
//! 画面の内容は今の版の書き出し（`export-v1.json`）から、許可の記録はファイルから読む。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use gpui::{px, Axis};
use gpui_kit::component::dock::{DockAreaState, PanelInfo, PanelState};
use sdedit_core::{lsp::trust, paths::canonicalize, trusted_folders};
use serde_json::Value;

use crate::agent::{Comment, Comments};
use crate::backup::{Backups, Draft};
use crate::color::Color;
use crate::commands::{self, Overrides};
use crate::layout::{SavedEditor, SavedGroup, SavedLayout, SavedTerminal, Store};
use crate::settings::Settings;

pub const EXPORT: &str = "export-v1.json";

/// 今の版の保存先。
pub fn source_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/studio.anonym.sdedit"))
}

#[derive(Debug, Default)]
pub struct Imported {
    /// 設定と割り当ては、呼び出し側が反映する。
    pub settings: Option<Settings>,
    pub shortcuts: Option<Overrides>,
    pub recent: usize,
    pub drafts: usize,
    pub comments: usize,
    pub trusted: usize,
    /// 配置を引き継いだフォルダー。
    pub layouts: usize,
    /// 引き継げなかったもの。
    pub skipped: Vec<String>,
}

/// `source` の内容を `dest` に加える。`dest` にあるものは残す。
pub fn import(source: &Path, dest: &Path) -> Result<Imported, String> {
    let bytes = std::fs::read(source.join(EXPORT)).map_err(|error| error.to_string())?;
    let export: Value = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    if export["version"] != 1 {
        return Err("Unknown export version.".into());
    }
    let items: BTreeMap<String, String> =
        serde_json::from_value(export["items"].clone()).map_err(|error| error.to_string())?;
    let mut imported = Imported::default();

    if let Some(raw) = items.get("sdedit.settings") {
        match serde_json::from_str::<Settings>(raw) {
            Ok(settings) => imported.settings = Some(settings),
            Err(error) => imported.skipped.push(format!("settings: {error}")),
        }
    }
    if let Some(raw) = items.get("sdedit.shortcuts.v2") {
        imported.shortcuts = Some(shortcuts(raw, &mut imported.skipped));
    }
    if let Some(raw) = items.get("sdedit.recentWorkspaces") {
        imported.recent = recent(raw, dest)?;
    }

    let backups = Backups::new(dest);
    for (key, raw) in &items {
        if let Some(path) = key.strip_prefix("sdedit.hotExit.v2:") {
            let found = serde_json::from_str::<Value>(raw).ok();
            let draft = found.as_ref().and_then(|value| {
                Some(Draft {
                    path: PathBuf::from(path),
                    content: value["content"].as_str()?.to_owned(),
                    base: value["baseRevision"].as_str()?.to_owned(),
                })
            });
            let untitled = found.is_some_and(|value| value["untitled"] == true);
            match draft.filter(|draft| !untitled && draft.path.is_absolute()) {
                Some(draft) if backups.load(&draft.path).is_none() => {
                    backups.save(&draft).map_err(|error| error.to_string())?;
                    imported.drafts += 1;
                }
                Some(_) => {}
                None => imported.skipped.push(format!("unsaved: {path}")),
            }
        } else if let Some(root) = key.strip_prefix("sdedit.comments.v1:") {
            imported.comments += comments(raw, Path::new(root), dest)?;
        }
    }

    imported.layouts = layouts(&items, dest, &mut imported.skipped)?;

    for folder in trusted_folders::list(source) {
        if !trusted_folders::is_trusted(dest, &folder) {
            trusted_folders::add(dest, &folder)?;
            imported.trusted += 1;
        }
    }
    for entry in trust::list(source) {
        if !trust::list(dest).contains(&entry) {
            trust::add(dest, entry)?;
            imported.trusted += 1;
        }
    }
    Ok(imported)
}

fn recent(raw: &str, dest: &Path) -> Result<usize, String> {
    let file = dest.join("recent.json");
    let mut kept: Vec<PathBuf> = std::fs::read(&file)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    let before = kept.len();
    for folder in serde_json::from_str::<Vec<PathBuf>>(raw).unwrap_or_default() {
        if !kept.contains(&folder) {
            kept.push(folder);
        }
    }
    kept.truncate(8);
    let added = kept.len().saturating_sub(before);
    std::fs::create_dir_all(dest).map_err(|error| error.to_string())?;
    let json = serde_json::to_vec(&kept).map_err(|error| error.to_string())?;
    std::fs::write(file, json).map_err(|error| error.to_string())?;
    Ok(added)
}

fn comments(raw: &str, root: &Path, dest: &Path) -> Result<usize, String> {
    let old = serde_json::from_str::<Vec<Value>>(raw).unwrap_or_default();
    let found: Vec<Comment> = old
        .iter()
        .filter_map(|item| {
            Some(Comment {
                relative_path: item["relativePath"].as_str()?.to_owned(),
                line: item["line"].as_u64()?.try_into().ok()?,
                text: item["text"].as_str()?.to_owned(),
                body: item["body"].as_str()?.to_owned(),
                sent: item["sent"].as_bool()?,
            })
        })
        .collect();
    let mut added = 0;
    Comments::new(dest, root).change(|list| {
        for comment in found {
            if !list.contains(&comment) {
                list.push(comment);
                added += 1;
            }
        }
    })?;
    Ok(added)
}

/// フォルダーごとの配置。今の版の複数グループの形式を優先し、ここにある配置は変えない。
fn layouts(
    items: &BTreeMap<String, String>,
    dest: &Path,
    skipped: &mut Vec<String>,
) -> Result<usize, String> {
    let store = Store::new(dest);
    let mut added = 0;
    for prefix in ["sdedit.workspace.v2:", "sdedit.workspace.v1:"] {
        for (key, raw) in items {
            let Some(root) = key.strip_prefix(prefix) else {
                continue;
            };
            let folder = canonicalize(root).unwrap_or_else(|_| PathBuf::from(root));
            if store.load(&folder).is_some() {
                continue;
            }
            let saved = serde_json::from_str::<Value>(raw).unwrap_or_default();
            match layout(&saved, &folder) {
                Some(layout) => {
                    store
                        .save(&folder, &layout)
                        .map_err(|error| error.to_string())?;
                    added += 1;
                }
                None => skipped.push(format!("layout: {root}")),
            }
        }
    }
    Ok(added)
}

fn layout(saved: &Value, folder: &Path) -> Option<SavedLayout> {
    let single = std::slice::from_ref(saved);
    let worksets = saved["worksets"].as_array().map_or(single, Vec::as_slice);
    let mut groups = Vec::new();
    let mut active = 0;
    for workset in worksets {
        let grid = &workset["dockviewLayout"]["grid"];
        let tabs: BTreeMap<&str, &Value> = workset["tabs"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|tab| Some((tab["id"].as_str()?, tab)))
            .collect();
        let vertical = grid["orientation"] == "VERTICAL";
        let Some(mut center) = node(&grid["root"], vertical, &tabs, folder) else {
            continue;
        };
        // 中心は、分割の入れ物にする。
        if center.panel_name != "StackPanel" {
            center = PanelState {
                panel_name: "StackPanel".into(),
                children: vec![center],
                info: PanelInfo::stack(vec![px(1000.)], Axis::Horizontal),
            };
        }
        if !workset["id"].is_null() && workset["id"] == saved["activeWorksetId"] {
            active = groups.len();
        }
        groups.push(SavedGroup {
            name: workset["name"].as_str().unwrap_or_default().to_owned(),
            state: DockAreaState {
                version: None,
                center,
                left_dock: None,
                right_dock: None,
                bottom_dock: None,
            },
        });
    }
    (!groups.is_empty()).then_some(SavedLayout { groups, active })
}

/// 分割の節は、深さごとに向きが入れ替わる。引き継ぐタブのない場所は除く。
fn node(
    value: &Value,
    vertical: bool,
    tabs: &BTreeMap<&str, &Value>,
    folder: &Path,
) -> Option<PanelState> {
    let data = &value["data"];
    if value["type"] == "branch" {
        let (children, sizes): (Vec<_>, Vec<_>) = data
            .as_array()?
            .iter()
            .filter_map(|child| {
                let size = child["size"].as_f64().unwrap_or(500.) as f32;
                Some((node(child, !vertical, tabs, folder)?, px(size)))
            })
            .unzip();
        let axis = if vertical {
            Axis::Vertical
        } else {
            Axis::Horizontal
        };
        return (!children.is_empty()).then(|| PanelState {
            panel_name: "StackPanel".into(),
            children,
            info: PanelInfo::stack(sizes, axis),
        });
    }
    let mut active = 0;
    let mut children = Vec::new();
    for id in data["views"].as_array()?.iter().filter_map(Value::as_str) {
        let Some(panel) = tabs.get(id).and_then(|tab| panel(tab, folder)) else {
            continue;
        };
        if data["activeView"] == id {
            active = children.len();
        }
        children.push(panel);
    }
    (!children.is_empty()).then(|| PanelState {
        panel_name: "TabPanel".into(),
        children,
        info: PanelInfo::tabs(active),
    })
}

/// 端末と、保存してあるファイルのエディタだけを引き継ぐ。
fn panel(tab: &Value, folder: &Path) -> Option<PanelState> {
    let key = tab["id"].as_str()?.to_owned();
    match tab["kind"].as_str()? {
        "terminal" => Some(
            SavedTerminal {
                key,
                title: tab["customTitle"].as_str().map(str::to_owned),
                color: serde_json::from_value::<Color>(tab["terminalColor"].clone()).ok(),
                cwd: tab["initialCwd"]
                    .as_str()
                    .map_or_else(|| folder.to_path_buf(), PathBuf::from),
            }
            .state(),
        ),
        "editor" if tab["isUntitled"] != true => Some(
            SavedEditor {
                key,
                path: folder.join(tab["filePath"].as_str()?),
                pinned: tab["isPinned"] == true,
            }
            .state(),
        ),
        _ => None,
    }
}

/// `Meta+Shift+KeyD` の形を、`cmd-shift-d` にする。
fn keystroke(binding: &str) -> Option<String> {
    let mut parts: Vec<&str> = binding.split('+').collect();
    let code = parts.pop()?;
    let mut key = String::new();
    for (name, short) in [
        ("Control", "ctrl-"),
        ("Alt", "alt-"),
        ("Shift", "shift-"),
        ("Meta", "cmd-"),
    ] {
        if parts.contains(&name) {
            key.push_str(short);
        }
    }
    let code = match code {
        "Minus" => "-",
        "Equal" => "=",
        "Period" => ".",
        "Comma" => ",",
        "Slash" => "/",
        "Backslash" => "\\",
        "Semicolon" => ";",
        "Quote" => "'",
        "Backquote" => "`",
        "BracketLeft" => "[",
        "BracketRight" => "]",
        "ArrowLeft" => "left",
        "ArrowRight" => "right",
        "ArrowUp" => "up",
        "ArrowDown" => "down",
        _ => "",
    };
    let code = match code {
        "" => {
            let original = binding.rsplit('+').next()?;
            original
                .strip_prefix("Key")
                .or_else(|| original.strip_prefix("Digit"))
                .unwrap_or(original)
                .to_ascii_lowercase()
        }
        known => known.to_owned(),
    };
    Some(key + &code)
}

/// 対応するコマンドがあり、重ならない割り当てだけを引き継ぐ。
fn shortcuts(raw: &str, skipped: &mut Vec<String>) -> Overrides {
    let value: Value = serde_json::from_str(raw).unwrap_or_default();
    let mut kept = Overrides::new();
    let bindings = value["bindings"].as_object().cloned().unwrap_or_default();
    // 解除を先に入れると、そのキーをほかのコマンドに移せる。
    let mut ordered: Vec<_> = bindings.into_iter().collect();
    ordered.sort_by_key(|(_, binding)| !binding.is_null());
    for (id, binding) in ordered {
        let keys: Vec<_> = binding.as_str().and_then(keystroke).into_iter().collect();
        if binding.is_string() && keys.is_empty() {
            skipped.push(format!("shortcut: {id}"));
            continue;
        }
        let mut next = kept.clone();
        next.insert(id.clone(), keys);
        match commands::check_all(&next) {
            Ok(()) => kept = next,
            Err(error) => skipped.push(format!("shortcut: {id} ({error})")),
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn converts_shortcut_names() {
        for (old, new) in [
            ("Meta+Shift+KeyD", "shift-cmd-d"),
            ("Control+Minus", "ctrl--"),
            ("Alt+ArrowLeft", "alt-left"),
            ("Meta+Digit1", "cmd-1"),
            ("F12", "f12"),
        ] {
            assert_eq!(keystroke(old).unwrap(), new, "{old}");
        }
    }

    #[test]
    fn adds_exported_data_without_changing_the_source_or_replacing_drafts() {
        let source = tempfile::tempdir().unwrap();
        let dest = tempfile::tempdir().unwrap();
        let items = json!({
            "sdedit.settings": r#"{"fontSize":16,"language":"ja","unknown":1}"#,
            "sdedit.shortcuts.v2": r#"{"version":2,"bindings":{"problems":"Meta+Shift+KeyU","gone":"F9","save":null}}"#,
            "sdedit.recentWorkspaces": r#"["/w/a","/w/b"]"#,
            "sdedit.hotExit.v2:/w/a/x": r#"{"content":"new","baseRevision":"r1","updatedAt":1}"#,
            "sdedit.hotExit.v2:/w/a/kept": r#"{"content":"old","baseRevision":"r1","updatedAt":1}"#,
            "sdedit.comments.v1:/w/a": r#"[{"id":"1","relativePath":"x","line":2,"text":"t","body":"b","sent":false}]"#,
        });
        let export = serde_json::to_vec(&json!({"version": 1, "items": items})).unwrap();
        std::fs::write(source.path().join(EXPORT), &export).unwrap();
        trusted_folders::add(source.path(), Path::new("/w/a")).unwrap();
        let backups = Backups::new(dest.path());
        let kept = Draft {
            path: "/w/a/kept".into(),
            content: "mine".into(),
            base: "r2".into(),
        };
        backups.save(&kept).unwrap();

        let imported = import(source.path(), dest.path()).unwrap();
        assert_eq!(imported.settings.unwrap().font_size, 16);
        let shortcuts = imported.shortcuts.unwrap();
        assert_eq!(shortcuts["problems"], ["shift-cmd-u"]);
        assert!(shortcuts["save"].is_empty());
        assert_eq!(imported.skipped.len(), 1);
        assert_eq!(
            (
                imported.recent,
                imported.drafts,
                imported.comments,
                imported.trusted
            ),
            (2, 1, 1, 1)
        );
        assert_eq!(backups.load(Path::new("/w/a/kept")), Some(kept));
        assert_eq!(std::fs::read(source.path().join(EXPORT)).unwrap(), export);
        // もう一度実行しても、増えない。
        let again = import(source.path(), dest.path()).unwrap();
        assert_eq!(
            (again.recent, again.drafts, again.comments, again.trusted),
            (0, 0, 0, 0)
        );
    }

    #[test]
    fn converts_the_saved_layout_of_each_folder() {
        let saved = json!({
            "version": 2,
            "activeWorksetId": "b",
            "worksets": [
                {"id": "a", "name": "one", "dockviewLayout": null, "tabs": []},
                {"id": "b", "name": "two",
                 "tabs": [
                    {"id": "t1", "kind": "terminal", "customTitle": "build", "terminalColor": "blue"},
                    {"id": "e1", "kind": "editor", "filePath": "/w/x", "isPinned": true},
                    {"id": "e2", "kind": "editor", "filePath": "/w/new", "isUntitled": true},
                    {"id": "s", "kind": "settings"}
                 ],
                 "dockviewLayout": {"grid": {"orientation": "VERTICAL", "root": {"type": "branch", "data": [
                    {"type": "leaf", "size": 300, "data": {"views": ["e1", "e2"], "activeView": "e1"}},
                    {"type": "leaf", "size": 200, "data": {"views": ["t1"]}},
                    {"type": "leaf", "size": 100, "data": {"views": ["s"]}}
                 ]}}}}
            ]
        });
        let found = layout(&saved, Path::new("/w")).unwrap();
        // 引き継ぐタブのないグループは、作らない。
        assert_eq!((found.groups.len(), found.active), (1, 0));
        let center = &found.groups[0].state.center;
        assert_eq!(
            center.info,
            PanelInfo::stack(vec![px(300.), px(200.)], Axis::Vertical)
        );
        let panels = crate::layout::panels(center);
        let keys: Vec<_> = panels.iter().map(|panel| panel.key()).collect();
        assert_eq!(keys, ["e1", "t1"]);
    }
}
