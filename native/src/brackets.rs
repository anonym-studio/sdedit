//! 括弧の深さの色分け（ED1）。文字列と行コメントの中の括弧は数えない。画面に依存しない。

/// 色分けする内容の大きさの上限。
const LIMIT: usize = 300_000;

/// 括弧の位置（バイト）と深さ。`language` は色分けの言語名。
pub fn brackets(text: &str, language: &str) -> Vec<(usize, usize)> {
    if text.len() > LIMIT || matches!(language, "plaintext" | "markdown" | "diff" | "html") {
        return Vec::new();
    }
    let hash = matches!(
        language,
        "python" | "ruby" | "bash" | "yaml" | "toml" | "make" | "cmake"
    );
    let slash = !hash && !matches!(language, "json" | "css" | "lua" | "sql");
    let dash = matches!(language, "lua" | "sql");
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut depth = 0usize;
    let mut quote = None;
    let mut block = false;
    let mut at = 0;
    while at < bytes.len() {
        let (byte, next) = (bytes[at], bytes.get(at + 1).copied());
        if block {
            if byte == b'*' && next == Some(b'/') {
                block = false;
                at += 1;
            }
        } else if let Some(open) = quote {
            if byte == b'\\' {
                at += 1;
            } else if byte == open || (byte == b'\n' && open != b'`') {
                quote = None;
            }
        } else if (slash && byte == b'/' && next == Some(b'/'))
            || (hash && byte == b'#')
            || (dash && byte == b'-' && next == Some(b'-'))
        {
            at += bytes[at..]
                .iter()
                .take_while(|byte| **byte != b'\n')
                .count();
            continue;
        } else if (slash || language == "css") && byte == b'/' && next == Some(b'*') {
            block = true;
            at += 1;
        } else if byte == b'"' || byte == b'`' {
            quote = Some(byte);
        } else if byte == b'\'' {
            // Rust のライフタイムは文字列の始まりにしない。
            let literal = language != "rust"
                || next == Some(b'\\')
                || text[at + 1..].chars().nth(1) == Some('\'');
            if literal {
                quote = Some(byte);
            }
        } else if matches!(byte, b'(' | b'[' | b'{') {
            found.push((at, depth));
            depth += 1;
        } else if matches!(byte, b')' | b']' | b'}') {
            depth = depth.saturating_sub(1);
            found.push((at, depth));
        }
        at += 1;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_depth_outside_strings_and_comments() {
        let depths = |text: &str, language: &str| {
            brackets(text, language)
                .into_iter()
                .map(|(at, depth)| format!("{}{depth}", &text[at..at + 1]))
                .collect::<Vec<_>>()
                .join(" ")
        };
        let rust = "f(a['('], \"}\") // )\n/* ( */ fn g<'a>(x: &'a [u8]) {}";
        assert_eq!(depths(rust, "rust"), "(0 [1 ]1 )0 (0 [1 ]1 )0 {0 }0");
        assert_eq!(depths("x = {'#': 1}  # )", "python"), "{0 }0");
        assert!(brackets("(a)", "plaintext").is_empty());
    }
}
