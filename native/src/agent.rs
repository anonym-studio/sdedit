//! エージェントに送る内容の書式と、行へのコメント（AI1）。画面に依存しない。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Comment {
    pub relative_path: String,
    /// 1始まり。
    pub line: u32,
    /// コメントを付けた時の行の内容。位置のずれを見つけるために使う。
    pub text: String,
    pub body: String,
    #[serde(default)]
    pub sent: bool,
}

impl Comment {
    /// 付けた行の内容が変わったか。ファイルを読めない場合も、変わったものとする。
    /// 行は自動では動かさない。
    pub fn moved(&self, root: &Path) -> bool {
        let Ok(content) = std::fs::read_to_string(root.join(&self.relative_path)) else {
            return true;
        };
        let line = (self.line as usize)
            .checked_sub(1)
            .and_then(|index| content.lines().nth(index));
        line.is_none_or(|line| line.trim_end() != self.text.trim_end())
    }
}

/// フォルダーごとに、アプリの保存先へ置く（プロジェクトには書かない）。
pub struct Comments {
    file: PathBuf,
    root: String,
}

impl Comments {
    pub fn new(dir: &Path, root: &Path) -> Self {
        Self {
            file: dir.join("comments.json"),
            root: root.to_string_lossy().into_owned(),
        }
    }

    fn all(&self) -> Result<BTreeMap<String, Vec<Comment>>, String> {
        match std::fs::read(&self.file) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| error.to_string()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(error) => Err(error.to_string()),
        }
    }

    pub fn load(&self) -> Vec<Comment> {
        self.all()
            .unwrap_or_default()
            .remove(&self.root)
            .unwrap_or_default()
    }

    /// 読めないファイルは上書きしない。
    pub fn change(&self, change: impl FnOnce(&mut Vec<Comment>)) -> Result<(), String> {
        let mut all = self.all()?;
        let comments = all.entry(self.root.clone()).or_default();
        change(comments);
        comments.sort_by(|a, b| (&a.relative_path, a.line).cmp(&(&b.relative_path, b.line)));
        if comments.is_empty() {
            all.remove(&self.root);
        }
        let json = serde_json::to_vec_pretty(&all).map_err(|error| error.to_string())?;
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
        }
        std::fs::write(&self.file, json).map_err(|error| error.to_string())
    }
}

/// 内容のバッククォートより長い囲みを使う。
fn fenced(text: &str) -> String {
    let longest = text
        .split(|c| c != '`')
        .map(str::len)
        .max()
        .unwrap_or(0)
        .max(2);
    let fence = "`".repeat(longest + 1);
    format!("{fence}\n{}\n{fence}", text.trim_end_matches('\n'))
}

pub fn selection(path: &str, from: u32, to: u32, text: &str) -> String {
    let range = match to > from {
        true => format!("-{to}"),
        false => String::new(),
    };
    format!("{path}:{from}{range}\n\n{}\n", fenced(text))
}

/// 画面の幅を埋める行末の空白は除く。
pub fn terminal_output(title: &str, text: &str) -> String {
    let lines: Vec<_> = text
        .split('\n')
        .map(|line| line.trim_end_matches([' ', '\t', '\u{a0}']))
        .collect();
    format!("{title}\n\n{}\n", fenced(&lines.join("\n")))
}

pub fn comments(comments: &[Comment]) -> String {
    let each = comments.iter().map(|comment| {
        let quote = match comment.text.trim() {
            "" => String::new(),
            text => format!("> {text}\n"),
        };
        format!(
            "{}:{}\n{quote}\n{}\n",
            comment.relative_path,
            comment.line,
            comment.body.trim()
        )
    });
    each.collect::<Vec<_>>().join("\n")
}

#[derive(Debug, PartialEq)]
pub enum Problem {
    Empty,
    Control,
    Ended,
    /// 括弧付き貼り付けがない端末では、改行が実行になる。
    Multiline,
}

/// 送ってよいかを調べる。`bracketed` は、送り先がなければ `None`。
pub fn check(text: &str, bracketed: Option<bool>) -> Option<Problem> {
    let control = |c: char| c.is_control() && !matches!(c, '\t' | '\n' | '\r');
    if text.trim().is_empty() {
        Some(Problem::Empty)
    } else if text.chars().any(control) {
        Some(Problem::Control)
    } else if bracketed.is_none() {
        Some(Problem::Ended)
    } else if bracketed == Some(false) && text.trim_end().contains(['\n', '\r']) {
        Some(Problem::Multiline)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_with_a_fence_longer_than_the_content() {
        assert_eq!(
            selection("a.md", 1, 3, "```\nx\n```\n"),
            "a.md:1-3\n\n````\n```\nx\n```\n````\n"
        );
        assert_eq!(terminal_output("zsh", "a   \nb"), "zsh\n\n```\na\nb\n```\n");
    }

    #[test]
    fn refuses_text_that_would_run_or_control_the_terminal() {
        assert_eq!(check("a\nb", Some(false)), Some(Problem::Multiline));
        assert_eq!(check("a\nb", Some(true)), None);
        assert_eq!(check("a\n", Some(false)), None);
        assert_eq!(check("a\x1b[201~", Some(true)), Some(Problem::Control));
        assert_eq!(check(" ", Some(true)), Some(Problem::Empty));
        assert_eq!(check("a", None), Some(Problem::Ended));
    }

    #[test]
    fn keeps_comments_per_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (one, two) = (
            Comments::new(dir.path(), Path::new("/one")),
            Comments::new(dir.path(), Path::new("/two")),
        );
        let comment = Comment {
            relative_path: "a.rs".into(),
            line: 2,
            text: "  let a;".into(),
            body: "why".into(),
            sent: false,
        };
        one.change(|list| list.push(comment.clone())).unwrap();
        assert_eq!(one.load(), std::slice::from_ref(&comment));
        assert!(two.load().is_empty());
        assert_eq!(super::comments(&[comment]), "a.rs:2\n> let a;\n\nwhy\n");
    }

    #[test]
    fn reports_a_comment_whose_line_changed() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("a.txt"), "one\r\ntwo\r\n").unwrap();
        let comment = |line, text: &str| Comment {
            relative_path: "a.txt".into(),
            line,
            text: text.into(),
            body: "b".into(),
            sent: false,
        };
        assert!(!comment(2, "two").moved(root.path()));
        assert!(comment(1, "two").moved(root.path()));
        assert!(comment(3, "two").moved(root.path()));
        assert!(comment(0, "one").moved(root.path()));
    }
}
