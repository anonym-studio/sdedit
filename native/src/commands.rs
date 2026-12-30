//! コマンドの一覧と、キー割り当て（AP1）。ID は今の版（`keybindingService.ts`）にそろえる。
//! メニュー以外の場所（コマンドパレット、キー割り当ての画面）も、ここから作る。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use gpui::{
    Action, App, BorrowAppContext as _, Global, KeyBinding, KeyBindingContextPredicate, Keystroke,
    NoAction, OperatingSystem,
};
use gpui_kit::component::{
    dock::ToggleZoom,
    input::{GoToDefinition, Rename},
};

use crate::terminal::{Copy, Find, Paste, SelectAll};
use crate::workspace::*;

pub const FILE_NAME: &str = "keybindings.json";

pub struct Command {
    pub id: &'static str,
    english: &'static str,
    japanese: &'static str,
    /// 有効な場所。`None` はどこでも。
    context: Option<&'static str>,
    keys: &'static [&'static str],
    pub action: fn() -> Box<dyn Action>,
    /// パレットに出す。端末やエディタの中の操作は出さない。
    pub listed: bool,
    /// ペインの分割と移動。端末では、設定で無効にできる。
    pane: bool,
}

impl Command {
    pub fn name(&self) -> &'static str {
        crate::i18n::tr(self.english, self.japanese)
    }
}

macro_rules! commands {
    ($($id:literal, $english:literal, $japanese:literal, $action:ident, $context:expr, [$($key:literal),*] $(, $flag:ident)*;)*) => {
        pub const COMMANDS: &[Command] = &[$(Command {
            id: $id,
            english: $english,
            japanese: $japanese,
            context: $context,
            keys: &[$($key),*],
            action: || Box::new($action),
            listed: true $(&& commands!(@listed $flag))*,
            pane: false $(|| commands!(@pane $flag))*,
        }),*];
    };
    (@listed hidden) => { false };
    (@listed pane) => { true };
    (@pane pane) => { true };
    (@pane hidden) => { false };
}

const EDITOR: Option<&str> = Some("FileEditor");
const TERMINAL: Option<&str> = Some("Terminal");

commands! {
    "palette", "Command Palette", "コマンドパレット", ShowPalette, None, ["cmd-shift-p"], hidden;
    "quit", "Quit sdedit", "sdedit を終了", Quit, None, ["cmd-q"];
    "settings", "Settings", "設定", OpenSettings, None, ["cmd-,"];
    "keyboard-shortcuts", "Keyboard Shortcuts", "キー割り当て", ShowShortcuts, None, [];
    "new-window", "New Window", "新しいウィンドウ", NewWindow, None, ["cmd-shift-n"];
    "open-folder", "Open Folder…", "フォルダーを開く…", OpenFolder, None, ["cmd-o"];
    "close-window", "Close Window", "ウィンドウを閉じる", CloseWindow, None, ["cmd-shift-w"];
    "new-file", "New File", "新しいファイル", NewFile, None, ["cmd-n"];
    "quick-open", "Quick Open…", "ファイル名で開く…", QuickOpenFile, None, ["cmd-p"];
    "save", "Save", "保存", Save, None, ["cmd-s"];
    "save-as", "Save As…", "名前を付けて保存…", SaveAs, None, ["cmd-shift-s"];
    "save-all", "Save All", "すべて保存", SaveAll, None, ["cmd-alt-s"];
    "close-tab", "Close Tab", "タブを閉じる", CloseTab, None, ["cmd-w"];
    "restore-closed-tab", "Reopen Closed Tab", "閉じたタブを開き直す", ReopenClosed, None, ["cmd-shift-t"];
    "pin-tab", "Pin or Unpin Tab", "タブのピン留めを切り替え", TogglePin, None, [];
    "go-to-line", "Go to Line…", "行へ移動…", GoToLine, EDITOR, ["ctrl-g"];
    "duplicate-line", "Duplicate Line", "行を複製", DuplicateLine, EDITOR, ["cmd-shift-d"];
    "markdown-preview", "Markdown Preview to the Side", "Markdown のプレビューを横に開く", ShowPreview, EDITOR, ["cmd-shift-v"];
    "markdown-preview-tab", "Markdown Preview as a Tab", "Markdown のプレビューをタブで開く", ShowPreviewTab, EDITOR, [];
    "navigate-back", "Go Back", "戻る", NavigateBack, None, ["ctrl--"];
    "navigate-forward", "Go Forward", "進む", NavigateForward, None, ["ctrl-shift--"];
    "go-to-definition", "Go to Definition", "定義へ移動", GoToDefinition, EDITOR, ["f12"];
    "rename-symbol", "Rename Symbol", "名前を変更（シンボル）", Rename, EDITOR, ["f2"];
    "go-to-symbol", "Go to Symbol in File…", "ファイル内のシンボルへ移動…", GoToSymbol, EDITOR, [];
    "find-references", "Find References", "参照を検索", FindReferences, EDITOR, ["shift-f12"];
    "format-document", "Format Document", "ドキュメントの整形", FormatDocument, EDITOR, ["shift-alt-f"];
    "problems", "Problems", "問題", ShowProblems, None, [];
    "add-comment", "Add Comment to Line", "行にコメント", AddComment, EDITOR, ["cmd-alt-m"];
    "comments", "Comments", "コメント一覧", ShowComments, None, [];
    "send-to-terminal", "Send Selection to Terminal…", "選択範囲を端末へ送る…", SendSelection, None, ["cmd-alt-enter"];
    "send-problems", "Send Problems to Terminal…", "問題を端末へ送る…", SendProblems, None, [];
    "toggle-explorer", "Toggle Sidebar", "サイドバーの表示を切り替え", ToggleSidebar, None, ["cmd-b"];
    "explorer", "Explorer", "エクスプローラー", ShowExplorer, None, [];
    "toggle-word-wrap", "Toggle Word Wrap", "行の折り返しを切り替え", ToggleWordWrap, None, ["alt-z"];
    "zoom-in", "Increase Editor Font Size", "エディタの文字を大きく", EditorZoomIn, None, ["cmd-="];
    "zoom-out", "Decrease Editor Font Size", "エディタの文字を小さく", EditorZoomOut, None, ["cmd--"];
    "zoom-reset", "Reset Editor Font Size", "エディタの文字の大きさを戻す", EditorZoomReset, None, ["cmd-0"];
    "search", "Search in Folder", "フォルダー内を検索", SearchFolder, None, ["cmd-shift-f"];
    "diff", "Git Changes", "Git の変更", ShowGit, None, ["cmd-shift-g"];
    "git-history", "Commit History", "コミットの履歴", ShowLog, None, [];
    "file-history", "File History", "ファイルの履歴", ShowFileHistory, None, [];
    "toggle-blame", "Toggle Blame in Editor", "行内の Blame を切り替え", ShowBlame, None, [];
    "blame-list", "Blame List", "Blame の一覧", ShowBlameList, None, [];
    "revert-change", "Revert Change at Cursor", "カーソル位置の変更を戻す", RevertChange, None, [];
    "terminal", "New Terminal", "新しい端末", NewTerminal, None, [];
    "rename-terminal", "Rename Terminal…", "端末の名前を変更…", RenameTerminal, None, [];
    "terminal-status", "Terminal Status", "端末の状態", ShowTerminals, None, [];
    "agent-integration", "Agent Integration", "エージェント連携", ShowAgents, None, [];
    "next-attention", "Go to Next Notification", "次の通知へ移動", NextNotification, None, ["cmd-shift-j"];
    "toggle-enter", "Toggle Enter Sending", "Enter 送信の許可を切り替え", ToggleEnter, None, [];
    "terminal-copy", "Copy (Terminal)", "コピー（端末）", Copy, TERMINAL, ["cmd-c"];
    "terminal-paste", "Paste (Terminal)", "貼り付け（端末）", Paste, TERMINAL, ["cmd-v"];
    "terminal-select-all", "Select All (Terminal)", "すべて選択（端末）", SelectAll, TERMINAL, ["cmd-a"];
    "terminal-find", "Find (Terminal)", "検索（端末）", Find, TERMINAL, ["cmd-f"];
    "split-left", "Split Left", "左に分割", SplitLeft, None, [], pane;
    "split-right", "Split Right", "右に分割", SplitRight, None, [], pane;
    "split-above", "Split Up", "上に分割", SplitUp, None, [], pane;
    "split-below", "Split Down", "下に分割", SplitDown, None, [], pane;
    "move-left", "Move Tab Left", "タブを左へ移動", MoveLeft, None, ["alt-shift-left"], pane;
    "move-right", "Move Tab Right", "タブを右へ移動", MoveRight, None, ["alt-shift-right"], pane;
    "move-up", "Move Tab Up", "タブを上へ移動", MoveUp, None, ["alt-shift-up"], pane;
    "move-down", "Move Tab Down", "タブを下へ移動", MoveDown, None, ["alt-shift-down"], pane;
    "previous-pane", "Previous Pane", "前のペイン", PreviousPane, None, ["alt-pageup"], pane;
    "next-pane", "Next Pane", "次のペイン", NextPane, None, ["alt-pagedown"], pane;
    "previous-tab", "Previous Tab", "前のタブ", PreviousTab, None, ["ctrl-shift-tab"];
    "next-tab", "Next Tab", "次のタブ", NextTab, None, ["ctrl-tab"];
    "zoom-pane", "Maximize or Restore Pane", "ペインを最大化・復元", ToggleZoom, None, ["cmd-shift-m"];
    "workset-switch", "Switch Tab Group…", "タブグループを切り替え…", SwitchGroup, None, ["cmd-shift-e"];
    "workset-select-1", "Switch to Tab Group 1", "タブグループ 1 に切り替え", SelectGroup1, None, ["cmd-1"], hidden;
    "workset-select-2", "Switch to Tab Group 2", "タブグループ 2 に切り替え", SelectGroup2, None, ["cmd-2"], hidden;
    "workset-select-3", "Switch to Tab Group 3", "タブグループ 3 に切り替え", SelectGroup3, None, ["cmd-3"], hidden;
    "workset-select-4", "Switch to Tab Group 4", "タブグループ 4 に切り替え", SelectGroup4, None, ["cmd-4"], hidden;
    "workset-select-5", "Switch to Tab Group 5", "タブグループ 5 に切り替え", SelectGroup5, None, ["cmd-5"], hidden;
    "workset-select-6", "Switch to Tab Group 6", "タブグループ 6 に切り替え", SelectGroup6, None, ["cmd-6"], hidden;
    "workset-select-7", "Switch to Tab Group 7", "タブグループ 7 に切り替え", SelectGroup7, None, ["cmd-7"], hidden;
    "workset-select-8", "Switch to Tab Group 8", "タブグループ 8 に切り替え", SelectGroup8, None, ["cmd-8"], hidden;
    "workset-select-9", "Switch to Tab Group 9", "タブグループ 9 に切り替え", SelectGroup9, None, ["cmd-9"], hidden;
    "workset-new", "New Tab Group", "新しいタブグループ", NewGroup, None, [];
    "workset-rename", "Rename Tab Group…", "タブグループ名を変更…", RenameGroup, None, [];
    "workset-prev", "Previous Tab Group", "前のタブグループ", PreviousGroup, None, ["cmd-alt-left"];
    "workset-next", "Next Tab Group", "次のタブグループ", NextGroup, None, ["cmd-alt-right"];
    "workset-move", "Move Tab to Next Group", "タブを次のグループへ移動", MoveToNextGroup, None, [];
    "workset-close", "Close Tab Group", "タブグループを閉じる", CloseGroup, None, [];
    "install-command", "Install the sdedit Command…", "sdedit コマンドを導入…", InstallCommand, None, [];
    "import-data", "Import from sdedit 0.1…", "今の版から引き継ぐ…", ImportData, None, [];
    "about", "About sdedit", "sdedit について", ShowAbout, None, [];
}

/// 利用者が変えた割り当て。空の一覧は、割り当てなし。
pub type Overrides = BTreeMap<String, Vec<String>>;

#[derive(Default)]
struct Keys {
    overrides: Overrides,
    dir: Option<PathBuf>,
    /// 今割り当てているキーと場所。次に割り当て直す時に外す。
    bound: Vec<(String, Option<&'static str>)>,
}

impl Global for Keys {}

pub fn init(dir: Option<PathBuf>, pane_in_terminal: bool, cx: &mut App) {
    let overrides = dir.as_deref().map(load).unwrap_or_default();
    cx.set_global(Keys {
        overrides,
        dir,
        bound: Vec::new(),
    });
    apply(pane_in_terminal, cx);
}

fn load(dir: &Path) -> Overrides {
    std::fs::read(dir.join(FILE_NAME))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Overrides>(&bytes).ok())
        .filter(|overrides| check_all(overrides).is_ok())
        .unwrap_or_default()
}

/// 今の割り当て。
pub fn keys(command: &Command, cx: &App) -> Vec<String> {
    let overrides = cx.try_global::<Keys>().map(|keys| &keys.overrides);
    effective(command, overrides.unwrap_or(&Overrides::new()))
}

fn effective(command: &Command, overrides: &Overrides) -> Vec<String> {
    match overrides.get(command.id) {
        Some(keys) => keys.clone(),
        None => command.keys.iter().map(|key| (*key).to_owned()).collect(),
    }
}

/// 実行時に決まるキーの割り当てを作る。
fn binding(
    key: &str,
    action: Box<dyn Action>,
    context: Option<&str>,
    cx: &App,
) -> Option<KeyBinding> {
    let context = context
        .and_then(|context| KeyBindingContextPredicate::parse(context).ok())
        .map(Into::into);
    KeyBinding::load(key, action, context, false, None, cx)
        .map_err(|error| eprintln!("bind {key}: {error}"))
        .ok()
}

/// 割り当てをやり直す。`pane_in_terminal` が偽なら、端末ではペインのキーを端末に渡す。
pub fn apply(pane_in_terminal: bool, cx: &mut App) {
    let Some(keys) = cx.try_global::<Keys>() else {
        return;
    };
    let mut bindings: Vec<KeyBinding> = keys
        .bound
        .iter()
        .filter_map(|(key, context)| binding(key, Box::new(NoAction), *context, cx))
        .collect();
    let mut bound = Vec::new();
    for command in COMMANDS {
        for key in effective(command, &keys.overrides) {
            bindings.extend(binding(&key, (command.action)(), command.context, cx));
            bound.push((key.clone(), command.context));
            if command.pane && !pane_in_terminal {
                bindings.extend(binding(&key, Box::new(NoAction), TERMINAL, cx));
                bound.push((key, TERMINAL));
            }
        }
    }
    cx.bind_keys(bindings);
    cx.update_global::<Keys, _>(|keys, _| keys.bound = bound);
}

/// 2つの場所が、同じキー入力を受けることがあるか。
fn overlaps(a: Option<&str>, b: Option<&str>) -> bool {
    a.is_none() || b.is_none() || a == b
}

/// アプリや macOS が使うため、割り当てられないキー。
fn reserved(key: &str) -> bool {
    ["cmd-h", "cmd-alt-h", "cmd-tab", "cmd-space", "cmd-`"].contains(&key)
}

/// 1つのキーを確かめる。
fn check_key(key: &str) -> Result<(), String> {
    let stroke =
        Keystroke::parse_with_os(key, OperatingSystem::Mac).map_err(|error| error.to_string())?;
    let function = stroke.key.len() > 1
        && stroke.key.starts_with('f')
        && stroke.key[1..].parse::<u8>().is_ok();
    let modified = stroke.modifiers.platform || stroke.modifiers.control || stroke.modifiers.alt;
    if reserved(key) {
        Err(format!("{key}: reserved"))
    } else if !modified && !function {
        Err(format!("{key}: needs ⌘, ⌃ or ⌥"))
    } else {
        Ok(())
    }
}

/// 全体を確かめる。変えた割り当てが、ほかのコマンドと重ならないこと。
pub fn check_all(overrides: &Overrides) -> Result<(), String> {
    for (id, keys) in overrides {
        let command = COMMANDS
            .iter()
            .find(|command| command.id == id)
            .ok_or_else(|| format!("{id}: unknown command"))?;
        for key in keys {
            check_key(key)?;
            let same: BTreeSet<_> = COMMANDS
                .iter()
                .filter(|other| other.id != command.id)
                .filter(|other| overlaps(command.context, other.context))
                .filter(|other| effective(other, overrides).contains(key))
                .map(|other| other.id)
                .collect();
            if let Some(other) = same.first() {
                return Err(format!("{key}: already used by {other}"));
            }
        }
    }
    Ok(())
}

/// 割り当てを置き換えて、保存する。
pub fn set(overrides: Overrides, pane_in_terminal: bool, cx: &mut App) -> Result<(), String> {
    check_all(&overrides)?;
    let dir = cx.try_global::<Keys>().and_then(|keys| keys.dir.clone());
    if let Some(dir) = dir {
        let json = serde_json::to_vec_pretty(&overrides).map_err(|error| error.to_string())?;
        std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
        std::fs::write(dir.join(FILE_NAME), json).map_err(|error| error.to_string())?;
    }
    cx.update_global::<Keys, _>(|keys, _| keys.overrides = overrides);
    apply(pane_in_terminal, cx);
    Ok(())
}

pub fn overrides(cx: &App) -> Overrides {
    cx.try_global::<Keys>()
        .map(|keys| keys.overrides.clone())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_keys_do_not_collide() {
        let mut seen: Vec<(&str, Option<&str>, &str)> = Vec::new();
        for command in COMMANDS {
            for key in command.keys {
                check_key(key).unwrap();
                for (other, context, id) in &seen {
                    assert!(
                        key != other || !overlaps(command.context, *context),
                        "{key}: {} and {id}",
                        command.id
                    );
                }
                seen.push((key, command.context, command.id));
            }
        }
        let ids: BTreeSet<_> = COMMANDS.iter().map(|command| command.id).collect();
        assert_eq!(ids.len(), COMMANDS.len());
    }

    #[test]
    fn refuses_reserved_bare_and_duplicated_keys() {
        let change = |id: &str, key: &str| {
            check_all(&Overrides::from([(id.to_owned(), vec![key.to_owned()])]))
        };
        assert!(change("problems", "cmd-shift-u").is_ok());
        assert!(change("problems", "f9").is_ok());
        for key in ["a", "shift-a", "cmd-h", "cmd-s", "not a key"] {
            assert!(change("problems", key).is_err(), "{key}");
        }
        assert!(change("unknown", "cmd-shift-u").is_err());
        // ほかのキーを外せば、そのキーを使える。
        let moved = Overrides::from([
            ("save".to_owned(), vec![]),
            ("problems".to_owned(), vec!["cmd-s".to_owned()]),
        ]);
        assert!(check_all(&moved).is_ok());
    }
}
