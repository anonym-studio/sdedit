//! 貼り付けとドロップの規則（今の版の `terminalPaste.ts` と同じ）。

use std::path::Path;

/// 端末の操作に使われる制御文字。含むものは貼り付けない。
pub fn has_controls(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(c, '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{7f}'..='\u{9f}')
    })
}

/// 確認の画面に出す、行数と文字数と、先頭と末尾。
pub fn preview(text: &str) -> String {
    const HEAD: usize = 320;
    const TAIL: usize = 160;
    let lines = text.replace("\r\n", "\n").split(['\n', '\r']).count();
    let characters: Vec<char> = text.chars().collect();
    let header = crate::trf!(
        "{lines} lines, {} characters",
        "{lines} 行、{} 文字",
        characters.len()
    );
    if characters.len() <= HEAD + TAIL {
        return format!("{header}\n\n{text}");
    }
    let head: String = characters[..HEAD].iter().collect();
    let tail: String = characters[characters.len() - TAIL..].iter().collect();
    let omitted = crate::trf!(
        "… ({} characters omitted) …",
        "…（{} 文字を省略）…",
        characters.len() - HEAD - TAIL
    );
    format!("{header}\n\n{head}\n{omitted}\n{tail}")
}

/// シェルに渡せる形にして並べる。
pub fn quote_paths<'a>(paths: impl IntoIterator<Item = &'a Path>) -> String {
    paths
        .into_iter()
        .map(|path| {
            let path = path.to_string_lossy();
            let plain = path
                .chars()
                .all(|c| c.is_alphanumeric() || "_./-".contains(c));
            if plain && !path.is_empty() {
                path.into_owned()
            } else {
                format!("'{}'", path.replace('\'', "'\\''"))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_control_characters_but_not_newlines_and_tabs() {
        assert!(!has_controls("a\tb\r\n日本"));
        assert!(has_controls("a\x1b[201~b"));
        assert!(has_controls("a\u{9b}"));
    }

    #[test]
    fn quotes_paths_for_the_shell() {
        let paths = [Path::new("/a/b.txt"), Path::new("/a b/it's")];
        assert_eq!(quote_paths(paths), "/a/b.txt '/a b/it'\\''s'");
    }

    #[test]
    fn summarizes_long_text() {
        let text = format!("first\n{}last", "x".repeat(1000));
        let shown = preview(&text);
        assert!(shown.contains("first") && shown.ends_with("last"));
        assert!(shown.len() < 700);
    }
}
