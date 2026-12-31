use std::{path::Path, sync::Mutex};

/// アプリ全体の表示言語状態（"en" または "ja"）
#[derive(Default)]
pub struct AppLanguage(Mutex<String>);

impl AppLanguage {
    pub fn set(&self, code: &str) {
        let normalized = if code == "ja" { "ja" } else { "en" };
        if let Ok(mut guard) = self.0.lock() {
            *guard = normalized.to_owned();
        }
    }

    pub fn is_ja(&self) -> bool {
        self.0
            .lock()
            .map(|guard| guard.as_str() == "ja")
            .unwrap_or(false)
    }
}

pub fn confirm_switch_workspace(ja: bool) -> &'static str {
    if ja {
        "実行中の端末を閉じてフォルダーを切り替えますか？"
    } else {
        "Close running terminals and switch folders?"
    }
}

pub fn confirm_exit_workspace(ja: bool) -> &'static str {
    if ja {
        "実行中の端末を閉じて sdedit を終了しますか？"
    } else {
        "Close running terminals and exit sdedit?"
    }
}

pub fn confirm_close_window(ja: bool) -> &'static str {
    if ja {
        "実行中の端末を閉じてこのウィンドウを閉じますか？"
    } else {
        "Close running terminals and close this window?"
    }
}

pub fn confirm_terminal_close(ja: bool) -> &'static str {
    if ja {
        "この実行中の端末を閉じますか？"
    } else {
        "Close this running terminal?"
    }
}

pub fn confirm_workset_close(
    ja: bool,
    name: &str,
    tab_count: usize,
    pinned_count: usize,
) -> String {
    if ja {
        if pinned_count > 0 {
            format!(
                "タブグループ \"{name}\"（タブ {tab_count} 件、うちピン留め {pinned_count} 件）を閉じますか？\n\nピン留めしたタブも含めて順番に閉じます。"
            )
        } else {
            format!("タブグループ \"{name}\"（タブ {tab_count} 件）を閉じますか？")
        }
    } else if pinned_count > 0 {
        format!(
            "Close tab group \"{name}\" ({tab_count} tabs, including {pinned_count} pinned)?\n\nPinned tabs will also be closed."
        )
    } else {
        format!("Close tab group \"{name}\" ({tab_count} tabs)?")
    }
}

pub fn confirm_terminal_paste(ja: bool, preview: &str) -> String {
    if ja {
        format!("改行を含む次のテキストを貼り付けますか？\n\n{preview}")
    } else {
        format!("Paste this text with line breaks?\n\n{preview}")
    }
}

pub fn confirm_trash(ja: bool, target: &Path, dirty_files: Option<&[String]>) -> String {
    let mut message = if ja {
        format!(
            "この項目と中身をごみ箱へ移動しますか？\n\n{}",
            target.display()
        )
    } else {
        format!(
            "Move this item and any contents to Trash?\n\n{}",
            target.display()
        )
    };
    message.push_str(&unsaved_warning(ja, dirty_files));
    message
}

fn unsaved_warning(ja: bool, dirty_files: Option<&[String]>) -> String {
    let mut message = String::new();
    if let Some(dirty) = dirty_files.filter(|list| !list.is_empty()) {
        let preview = dirty.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
        let suffix = if dirty.len() > 5 {
            if ja {
                format!("（ほか {} 件）", dirty.len() - 5)
            } else {
                format!(" (+{} more)", dirty.len() - 5)
            }
        } else {
            String::new()
        };
        if ja {
            message.push_str(&format!(
                "\n\n警告: 開いているタブに未保存の変更があります: {preview}{suffix}"
            ));
        } else {
            message.push_str(&format!(
                "\n\nWarning: Unsaved changes in open tab(s): {preview}{suffix}"
            ));
        }
    }
    message
}

/// 対象の一覧。多い場合は先頭だけを表示する
fn path_list(ja: bool, targets: &[std::path::PathBuf]) -> String {
    const SHOWN: usize = 8;
    let mut list: Vec<_> = targets
        .iter()
        .take(SHOWN)
        .map(|target| target.display().to_string())
        .collect();
    if targets.len() > SHOWN {
        let rest = targets.len() - SHOWN;
        list.push(if ja {
            format!("ほか {rest} 件")
        } else {
            format!("+{rest} more")
        });
    }
    list.join("\n")
}

pub fn confirm_trash_many(
    ja: bool,
    targets: &[std::path::PathBuf],
    dirty_files: Option<&[String]>,
) -> String {
    let count = targets.len();
    let list = path_list(ja, targets);
    let mut message = if ja {
        format!("{count} 件の項目と中身をごみ箱へ移動しますか？\n\n{list}")
    } else {
        format!("Move these {count} items and any contents to Trash?\n\n{list}")
    };
    message.push_str(&unsaved_warning(ja, dirty_files));
    message
}

pub fn confirm_permanent_delete_many(
    ja: bool,
    trash_error: &str,
    targets: &[std::path::PathBuf],
) -> String {
    let list = path_list(ja, targets);
    if ja {
        format!("ごみ箱へ移動できませんでした（{trash_error}）。\n代わりに完全に削除しますか？\n\n{list}")
    } else {
        format!("Could not move to Trash ({trash_error}).\nDelete permanently instead?\n\n{list}")
    }
}

pub fn confirm_permanent_delete_fallback(ja: bool, trash_error: &str, target: &Path) -> String {
    if ja {
        format!(
            "ごみ箱へ移動できませんでした（{trash_error}）。\n代わりに完全に削除しますか？\n\n{}",
            target.display()
        )
    } else {
        format!(
            "Could not move this item to Trash ({trash_error}).\nPermanently delete it instead?\n\n{}",
            target.display()
        )
    }
}

pub fn confirm_document_close(
    ja: bool,
    name: &str,
) -> (String, &'static str, &'static str, &'static str) {
    if ja {
        (
            format!("閉じる前に \"{name}\" への変更を保存しますか？"),
            "保存",
            "破棄",
            "キャンセル",
        )
    } else {
        (
            format!("Save changes to \"{name}\" before closing?"),
            "Save",
            "Discard",
            "Cancel",
        )
    }
}

pub fn confirm_document_reload(ja: bool, name: &str) -> String {
    if ja {
        format!("\"{name}\" の未保存の変更を破棄してディスクから再読み込みしますか？")
    } else {
        format!("Discard unsaved changes to \"{name}\" and reload from disk?")
    }
}

pub fn confirm_document_replace(ja: bool, recreate: bool, path: &Path) -> String {
    if ja {
        let action = if recreate {
            "削除されたファイルを再作成しますか？"
        } else {
            "ディスク上の現在のファイルを上書きしますか？"
        };
        format!("{action}\n\n{}", path.display())
    } else {
        let action = if recreate {
            "Re-create the missing file"
        } else {
            "Overwrite the current disk version"
        };
        format!("{action}?\n\n{}", path.display())
    }
}

pub fn confirm_git_trust(ja: bool, root: &Path) -> String {
    if ja {
        format!(
            "このフォルダーの Git 設定を信頼して記憶しますか？Git 設定はローカルのプログラムを実行できます。設定画面からいつでも取り消せます。\n\n{}",
            root.display()
        )
    } else {
        format!(
            "Trust Git settings for this folder and remember this choice? Git settings can run local programs. You can revoke trust anytime in Settings.\n\n{}",
            root.display()
        )
    }
}

pub fn confirm_language_server(ja: bool, language: &str, program: &Path, root: &Path) -> String {
    if ja {
        format!(
            "このフォルダーで {language} の言語サーバーを実行し、記憶しますか？言語サーバーは、プロジェクトのコード（ビルドスクリプト、マクロ、設定された環境など）を実行することがあります。Git の信頼とは別の許可で、設定画面からいつでも取り消せます。\n\n実行ファイル: {}\nフォルダー: {}",
            program.display(),
            root.display()
        )
    } else {
        format!(
            "Run the {language} language server in this folder and remember this choice? A language server can run code from the project, such as build scripts, macros, and configured environments. This is separate from Git trust, and you can revoke it anytime in Settings.\n\nProgram: {}\nFolder: {}",
            program.display(),
            root.display()
        )
    }
}

pub fn confirm_git_discard(ja: bool, untracked: bool, path: &Path) -> String {
    if ja {
        let action = if untracked {
            "この未追跡ファイルを完全に削除しますか？"
        } else {
            "このファイルの未ステージ変更をすべて破棄しますか？"
        };
        format!("{action}\n\n{}", path.display())
    } else {
        let action = if untracked {
            "Delete this untracked file permanently?"
        } else {
            "Discard all unstaged changes in this file?"
        };
        format!("{action}\n\n{}", path.display())
    }
}

pub fn confirm_branch_switch(ja: bool, name: &str) -> String {
    if ja {
        format!("コミットしていない変更があります。変更を残したまま、ブランチを「{name}」に切り替えますか？\n\n実行中の端末とエージェントは停止しません。切り替え後のファイルを扱うことになります。")
    } else {
        format!("There are uncommitted changes. Switch to the branch “{name}” and keep them?\n\nRunning terminals and agents are not stopped and will see the files of the new branch.")
    }
}

pub fn confirm_push_upstream(ja: bool, branch: &str, remote: &str) -> String {
    if ja {
        format!("ブランチ「{branch}」には上流がありません。「{remote}」に同じ名前のブランチを作成して push し、上流に設定しますか？")
    } else {
        format!("The branch “{branch}” has no upstream. Push it to a branch of the same name on “{remote}” and set that as the upstream?")
    }
}

pub fn confirm_stage_conflicts(ja: bool, files: &[std::path::PathBuf]) -> String {
    let mut names: Vec<_> = files
        .iter()
        .take(5)
        .map(|path| path.display().to_string())
        .collect();
    if files.len() > names.len() {
        names.push("…".into());
    }
    let names = names.join("\n");
    if ja {
        format!(
            "競合の記号（<<<<<<< と >>>>>>>）が残っています。このままステージしますか？\n\n{names}"
        )
    } else {
        format!(
            "Conflict markers (<<<<<<< and >>>>>>>) are still present. Stage anyway?\n\n{names}"
        )
    }
}

pub fn confirm_skill_install(ja: bool, path: &Path, modified: bool) -> String {
    if ja {
        if modified {
            format!(
                "既存のスキルファイルは利用者によって変更されています。内容を上書きしてインストールしますか？\n\n{}",
                path.display()
            )
        } else {
            format!(
                "エージェント用スキル（wsctl-terminals）を次の場所へインストールしますか？他の設定ファイルは変更しません。\n\n{}",
                path.display()
            )
        }
    } else if modified {
        format!(
            "The existing skill file has local modifications. Overwrite it with the bundled version?\n\n{}",
            path.display()
        )
    } else {
        format!(
            "Install the sdedit agent skill (wsctl-terminals) to this location? No other settings will be modified.\n\n{}",
            path.display()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_between_english_and_japanese() {
        let lang = AppLanguage::default();
        assert!(!lang.is_ja());
        lang.set("ja");
        assert!(lang.is_ja());
        lang.set("fr");
        assert!(!lang.is_ja());
    }

    #[test]
    fn formats_dialog_messages_in_both_languages() {
        let path = Path::new("/tmp/sample.txt");
        assert!(confirm_trash(false, path, None).contains("Move this item"));
        assert!(confirm_trash(true, path, None).contains("ごみ箱へ移動"));
        let (msg_ja, save, discard, cancel) = confirm_document_close(true, "a.ts");
        assert!(msg_ja.contains("保存しますか"));
        assert_eq!((save, discard, cancel), ("保存", "破棄", "キャンセル"));
    }
}

#[cfg(test)]
#[test]
fn se2_lists_the_items_and_warns_about_unsaved_files() {
    let targets: Vec<std::path::PathBuf> = (0..10).map(|n| format!("/w/{n}").into()).collect();
    let dirty = vec!["a.txt".to_owned()];
    let message = confirm_trash_many(true, &targets, Some(&dirty));
    assert!(message.starts_with("10 件"));
    assert!(message.contains("/w/7") && !message.contains("/w/8"));
    assert!(message.contains("ほか 2 件") && message.contains("a.txt"));
}
