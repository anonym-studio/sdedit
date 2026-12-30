//! 開いているファイル1つの、保存と外部の変更の扱い（ED1）。画面に依存しない。
//!
//! 未保存の変更がなければ外部の変更を読み直し、あれば内容を保持して競合にする。
//! 自分の保存は版が一致するため、読み直さない。

use crate::i18n::tr;
use gpui_kit::component::highlighter::{GrammarConfig, LanguageRegistry};
use std::path::{Path, PathBuf};

use sdedit_core::files;

/// ディスクの内容が、開いた内容から離れた理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stale {
    Changed,
    Deleted,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Update {
    Unchanged,
    /// 画面の内容を置き換える。
    Reload(String),
    /// 画面の内容は保持する。
    Conflict,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SaveError {
    /// ディスクの内容が変わっている。上書きには利用者の確認が要る。
    Conflict,
    Failed(String),
}

pub struct Document {
    root: PathBuf,
    pub path: PathBuf,
    revision: String,
    saved: String,
    pub read_only: bool,
    pub stale: Option<Stale>,
    /// まだ場所を決めていないファイル。`path` は仮の名前。
    pub untitled: bool,
}

impl Document {
    /// ファイルを読み、画面に出す内容と一緒に返す。
    pub fn open(root: &Path, path: &Path) -> Result<(Self, String), String> {
        let path = files::resolve(root, path)?;
        let file = files::read(root, &path)?;
        let document = Self {
            root: root.to_path_buf(),
            path,
            revision: file.revision,
            saved: file.content.clone(),
            read_only: file.read_only,
            stale: None,
            untitled: false,
        };
        Ok((document, file.content))
    }

    /// 削除されたファイルの、退避した内容を開くための状態。
    pub fn deleted(root: &Path, path: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            path: path.to_path_buf(),
            revision: String::new(),
            saved: String::new(),
            read_only: false,
            stale: Some(Stale::Deleted),
            untitled: false,
        }
    }

    /// 空の新しいファイル。
    pub fn untitled(root: &Path, path: &Path) -> Self {
        Self {
            revision: String::new(),
            stale: None,
            untitled: true,
            ..Self::deleted(root, path)
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 名前の変更と移動に追従する。
    pub fn retarget(&mut self, path: PathBuf) {
        self.path = path;
    }

    pub fn revision(&self) -> &str {
        &self.revision
    }

    /// 退避した内容を開く時に呼ぶ。退避した後にディスクが変わっていれば競合にする。
    pub fn restore(&mut self, base: &str) {
        if self.stale.is_none() && base != self.revision {
            // 版は退避の時のままにする。次の通知で競合を取り消さないため。
            self.revision = base.to_owned();
            self.stale = Some(Stale::Changed);
        }
    }

    pub fn dirty(&self, text: &str) -> bool {
        self.stale == Some(Stale::Deleted) || text != self.saved
    }

    fn adopt(&mut self, revision: String, content: &str) {
        self.revision = revision;
        self.saved = content.to_owned();
        self.stale = None;
    }

    /// ディスクの変更の通知を受けた時に呼ぶ。`text` は画面の内容。
    pub fn refresh(&mut self, text: &str) -> Update {
        if self.untitled {
            return Update::Unchanged;
        }
        match files::read(&self.root, &self.path) {
            Ok(file) if file.revision == self.revision => {
                self.stale = None;
                Update::Unchanged
            }
            Ok(file) if file.content == text => {
                self.adopt(file.revision, &file.content);
                Update::Unchanged
            }
            Ok(file) if !self.dirty(text) => {
                self.adopt(file.revision, &file.content);
                self.read_only = file.read_only;
                Update::Reload(file.content)
            }
            Ok(_) => {
                self.stale = Some(Stale::Changed);
                Update::Conflict
            }
            Err(error) => {
                self.stale = Some(if error == "not_found" {
                    Stale::Deleted
                } else {
                    Stale::Changed
                });
                Update::Conflict
            }
        }
    }

    /// `overwrite` は、ディスクの変更を置き換えることを利用者が確認した場合に指定する。
    pub fn save(&mut self, text: &str, overwrite: bool) -> Result<(), SaveError> {
        if self.read_only {
            return Err(SaveError::Failed(
                tr("This file is read-only.", "読み取り専用のファイルです。").into(),
            ));
        }
        let expected = match self.stale {
            Some(Stale::Changed) if !overwrite => return Err(SaveError::Conflict),
            // 削除されたファイルは作り直す。
            Some(Stale::Deleted) if !self.path.exists() => None,
            _ if overwrite => Some(
                files::read(&self.root, &self.path)
                    .map_err(SaveError::Failed)?
                    .revision,
            ),
            _ => Some(self.revision.clone()),
        };
        match files::write(&self.root, &self.path, text, expected.as_deref()) {
            Ok(file) => {
                self.adopt(file.revision, text);
                Ok(())
            }
            Err(error) if error == "conflict" => Err(SaveError::Conflict),
            Err(error) => Err(SaveError::Failed(error)),
        }
    }
}

/// 保存の前の整形（行末の空白の削除、最終行の改行）。改行の種類は保つ。
pub fn tidy(text: &str, trim: bool, final_newline: bool) -> String {
    let mut next = if trim {
        text.split('\n')
            .map(|line| match line.strip_suffix('\r') {
                Some(line) => format!("{}\r", line.trim_end_matches([' ', '\t'])),
                None => line.trim_end_matches([' ', '\t']).to_owned(),
            })
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        text.to_owned()
    };
    if final_newline && !next.is_empty() && !next.ends_with('\n') {
        next.push_str(if next.contains("\r\n") { "\r\n" } else { "\n" });
    }
    next
}

/// 色分けに使う言語の名前。拡張子で決め、なければ shebang を見る。
/// GPUI Kit にない言語の文法を登録する。
pub fn register_languages() {
    LanguageRegistry::singleton().register(
        "powershell",
        &GrammarConfig::new(
            "powershell",
            tree_sitter_powershell::LANGUAGE.into(),
            vec![],
            tree_sitter_powershell::HIGHLIGHTS_QUERY,
            "",
            "",
        ),
    );
}

pub fn language(path: &Path, content: &str) -> &'static str {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match name.as_str() {
        "makefile" | "gnumakefile" => return "make",
        "cmakelists.txt" => return "cmake",
        "dockerfile" | "containerfile" => return "bash",
        _ => {}
    }
    let extension = name.rsplit_once('.').map(|(_, extension)| extension);
    let extension = extension.unwrap_or_else(|| shebang(content));
    match extension {
        "rs" => "rust",
        "ts" | "mts" | "cts" => "typescript",
        "tsx" => "tsx",
        "js" | "mjs" | "cjs" | "jsx" => "javascript",
        "json" | "jsonc" => "json",
        "py" => "python",
        "rb" => "ruby",
        "sh" | "bash" | "zsh" => "bash",
        "md" | "markdown" | "mdx" => "markdown",
        // 専用の色分けがない形式は、近い構文で色分けする。
        "html" | "htm" | "vue" | "xml" | "svg" | "plist" => "html",
        "css" | "scss" | "sass" | "less" => "css",
        "yaml" | "yml" => "yaml",
        "toml" | "ini" | "cfg" | "conf" => "toml",
        "go" => "go",
        "c" | "h" => "c",
        "cpp" | "cc" | "cxx" | "hpp" => "cpp",
        "cs" => "csharp",
        "java" => "java",
        "kt" | "kts" => "kotlin",
        "swift" => "swift",
        "php" => "php",
        "sql" => "sql",
        "lua" => "lua",
        "ps1" | "psm1" | "psd1" => "powershell",
        "svelte" => "svelte",
        "diff" | "patch" => "diff",
        _ => "plaintext",
    }
}

fn shebang(content: &str) -> &'static str {
    let Some(line) = content
        .strip_prefix("#!")
        .and_then(|rest| rest.lines().next())
    else {
        return "";
    };
    // `/usr/bin/env python3` と `/bin/sh` のどちらも、単語で判定する。
    line.split(|char: char| !char.is_ascii_alphanumeric())
        .find_map(|word| match word {
            "python" | "python3" => Some("py"),
            "node" | "deno" | "bun" => Some("js"),
            "bash" | "sh" | "zsh" | "dash" | "ksh" => Some("sh"),
            "ruby" => Some("rb"),
            "lua" => Some("lua"),
            _ => None,
        })
        .unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tidies_line_ends_and_the_final_newline() {
        assert_eq!(tidy("a  \r\nb\t", true, true), "a\r\nb\r\n");
        assert_eq!(tidy("a  \n\n", true, false), "a\n\n");
        assert_eq!(tidy("", true, true), "");
        assert_eq!(tidy("a ", false, false), "a ");
    }
    use std::fs;

    fn fixture(content: &str) -> (tempfile::TempDir, Document) {
        let folder = tempfile::tempdir().unwrap();
        let root = sdedit_core::paths::canonicalize(folder.path()).unwrap();
        fs::write(root.join("a.txt"), content).unwrap();
        let (document, _) = Document::open(&root, &root.join("a.txt")).unwrap();
        (folder, document)
    }

    #[test]
    fn reloads_only_when_there_are_no_unsaved_changes() {
        let (_folder, mut document) = fixture("one");
        fs::write(&document.path, "two").unwrap();
        assert_eq!(document.refresh("one"), Update::Reload("two".into()));
        fs::write(&document.path, "three").unwrap();
        assert_eq!(document.refresh("mine"), Update::Conflict);
        assert_eq!(document.stale, Some(Stale::Changed));
        assert_eq!(document.save("mine", false), Err(SaveError::Conflict));
        assert_eq!(fs::read_to_string(&document.path).unwrap(), "three");
        document.save("mine", true).unwrap();
        assert_eq!(fs::read_to_string(&document.path).unwrap(), "mine");
        // 自分の保存の通知では、読み直さない。
        assert_eq!(document.refresh("mine, edited"), Update::Unchanged);
    }

    #[test]
    fn a_change_that_was_not_yet_notified_is_not_overwritten() {
        let (_folder, mut document) = fixture("one");
        fs::write(&document.path, "two").unwrap();
        assert_eq!(document.save("mine", false), Err(SaveError::Conflict));
        assert_eq!(fs::read_to_string(&document.path).unwrap(), "two");
    }

    #[test]
    fn a_deleted_file_stays_unsaved_and_can_be_written_again() {
        let (_folder, mut document) = fixture("one");
        fs::remove_file(&document.path).unwrap();
        assert_eq!(document.refresh("one"), Update::Conflict);
        assert!(document.dirty("one"));
        document.save("one", false).unwrap();
        assert!(!document.dirty("one"));
        assert_eq!(fs::read_to_string(&document.path).unwrap(), "one");
    }

    #[test]
    fn a_restored_draft_conflicts_when_the_file_changed_meanwhile() {
        let (_folder, mut document) = fixture("one");
        let base = document.revision().to_owned();
        document.restore(&base);
        assert_eq!(document.stale, None);
        fs::write(&document.path, "two").unwrap();
        let root = document.root.clone();
        let (mut reopened, _) = Document::open(&root, &document.path).unwrap();
        reopened.restore(&base);
        assert_eq!(reopened.stale, Some(Stale::Changed));
        // 後の通知でも、競合のまま。
        assert_eq!(reopened.refresh("draft"), Update::Conflict);
        assert_eq!(reopened.save("draft", false), Err(SaveError::Conflict));
        assert_eq!(fs::read_to_string(&reopened.path).unwrap(), "two");
    }

    #[test]
    fn chooses_the_language_by_name_then_by_shebang() {
        let of = |name: &str, content: &str| language(Path::new(name), content);
        assert_eq!(of("src/Main.RS", ""), "rust");
        assert_eq!(of("run", "#!/usr/bin/env python3\n"), "python");
        assert_eq!(of("run", "#!/bin/sh\n"), "bash");
        assert_eq!(of("Makefile", ""), "make");
        assert_eq!(of("notes", "text"), "plaintext");
    }

    #[test]
    fn highlights_powershell_with_the_registered_grammar() {
        use gpui_kit::component::highlighter::{HighlightTheme, SyntaxHighlighter};
        register_languages();
        assert_eq!(language(Path::new("a.ps1"), ""), "powershell");
        let text = "function Get-X { param($a) return \"x\" }";
        let mut highlighter = SyntaxHighlighter::new("powershell");
        highlighter.update(None, &text.into(), None);
        let styles = highlighter.styles(&(0..text.len()), &*HighlightTheme::default_dark());
        assert!(styles.iter().any(|(_, style)| style.color.is_some()));
    }
}
