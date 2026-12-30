//! `.editorconfig`（ED-03）。解釈と一致の規則は、今の版の `editorConfig.ts` と同じ。

use std::path::Path;

use regex::Regex;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rules {
    pub tabs: Option<bool>,
    pub indent_size: Option<usize>,
    pub tab_width: Option<usize>,
    pub end_of_line: Option<&'static str>,
    pub trim: Option<bool>,
    pub final_newline: Option<bool>,
}

/// `*`、`**`、`?`、`[...]`、`{a,b}`、`{1..3}` を正規表現にする。
fn fragment(glob: &str) -> String {
    let chars: Vec<char> = glob.chars().collect();
    let mut regex = String::new();
    let mut index = 0;
    while index < chars.len() {
        let close = |end: char| {
            chars[index + 1..]
                .iter()
                .position(|c| *c == end)
                .map(|at| at + index + 1)
        };
        match chars[index] {
            '\\' if index + 1 < chars.len() => {
                regex.push_str(&regex::escape(&chars[index + 1].to_string()));
                index += 2;
                continue;
            }
            '*' if chars.get(index + 1) == Some(&'*') => {
                if chars.get(index + 2) == Some(&'/') {
                    regex.push_str("(?:.*/)?");
                    index += 3;
                } else {
                    regex.push_str(".*");
                    index += 2;
                }
                continue;
            }
            '*' => regex.push_str("[^/]*"),
            '?' => regex.push_str("[^/]"),
            '{' => match close('}') {
                Some(end) => {
                    let body: String = chars[index + 1..end].iter().collect();
                    let range = body
                        .split_once("..")
                        .and_then(|(a, b)| Some((a.parse::<i64>().ok()?, b.parse::<i64>().ok()?)));
                    let parts: Vec<String> = match range {
                        Some((a, b)) if a.abs_diff(b) <= 100 => (a.min(b)..=a.max(b))
                            .map(|number| number.to_string())
                            .collect(),
                        _ => body.split(',').map(fragment).collect(),
                    };
                    regex.push_str(&format!("(?:{})", parts.join("|")));
                    index = end + 1;
                    continue;
                }
                None => regex.push_str("\\{"),
            },
            '[' => match close(']') {
                Some(end) => {
                    let body: String = chars[index + 1..end].iter().collect();
                    let body = match body.strip_prefix('!') {
                        Some(rest) => format!("^{rest}"),
                        None => body,
                    };
                    regex.push_str(&format!("[{body}]"));
                    index = end + 1;
                    continue;
                }
                None => regex.push_str("\\["),
            },
            other => regex.push_str(&regex::escape(&other.to_string())),
        }
        index += 1;
    }
    regex
}

fn matches(pattern: &str, relative: &str) -> bool {
    let anywhere = if pattern.contains('/') {
        ""
    } else {
        "(?:.+/)?"
    };
    let pattern = pattern.strip_prefix('/').unwrap_or(pattern);
    Regex::new(&format!("^{anywhere}{}$", fragment(pattern)))
        .is_ok_and(|regex| regex.is_match(relative))
}

/// 1つの設定ファイルのうち、`relative` に当てはまる分を重ねる。`root = true` なら `true`。
fn apply(source: &str, relative: &str, rules: &mut Rules) -> bool {
    let mut root = false;
    let mut section: Option<bool> = None;
    for line in source.lines().map(str::trim) {
        if line.is_empty() || line.starts_with(['#', ';']) {
            continue;
        }
        if let Some(pattern) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = Some(matches(pattern.trim(), relative));
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (
            key.trim().to_ascii_lowercase(),
            value.trim().to_ascii_lowercase(),
        );
        let number = value.parse().ok().filter(|n| (1..=16).contains(n));
        let boolean = value.parse::<bool>().ok();
        match (section, key.as_str()) {
            (None, "root") => root = value == "true",
            (Some(true), "indent_style") if value == "tab" => rules.tabs = Some(true),
            (Some(true), "indent_style") if value == "space" => rules.tabs = Some(false),
            (Some(true), "indent_size") => {
                rules.indent_size = number.or(rules.indent_size);
                if value == "tab" {
                    rules.indent_size = rules.tab_width;
                }
            }
            (Some(true), "tab_width") => rules.tab_width = number.or(rules.tab_width),
            (Some(true), "end_of_line") => {
                rules.end_of_line = match value.as_str() {
                    "lf" => Some("\n"),
                    "crlf" => Some("\r\n"),
                    "cr" => Some("\r"),
                    _ => rules.end_of_line,
                }
            }
            (Some(true), "trim_trailing_whitespace") => rules.trim = boolean.or(rules.trim),
            (Some(true), "insert_final_newline") => {
                rules.final_newline = boolean.or(rules.final_newline)
            }
            _ => {}
        }
    }
    root
}

/// ファイルに当てはまる規則。`root` より上は読まない。近い設定を優先する。
pub fn rules(root: &Path, path: &Path) -> Rules {
    let mut found = Vec::new();
    for dir in path
        .ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(root))
    {
        let Ok(source) = std::fs::read_to_string(dir.join(".editorconfig")) else {
            continue;
        };
        let top = apply(&source, "", &mut Rules::default());
        found.push((dir, source));
        if top {
            break;
        }
    }
    let mut rules = Rules::default();
    for (dir, source) in found.into_iter().rev() {
        if let Ok(relative) = path.strip_prefix(dir) {
            apply(&source, &relative.to_string_lossy(), &mut rules);
        }
    }
    rules
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_patterns_of_the_current_app() {
        for (pattern, path, expected) in [
            ("*.rs", "src/a.rs", true),
            ("src/*.rs", "src/deep/a.rs", false),
            ("src/**/*.rs", "src/a.rs", true),
            ("*.{js,ts}", "a.ts", true),
            ("file{1..3}.txt", "file2.txt", true),
            ("[!a]*", "apple", false),
        ] {
            assert_eq!(matches(pattern, path), expected, "{pattern} {path}");
        }
    }

    #[test]
    fn lets_the_nearest_file_win_and_stops_at_the_root_file() {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path();
        std::fs::create_dir_all(top.join("a/b")).unwrap();
        std::fs::write(top.join(".editorconfig"), "[*]\nindent_style=tab\n").unwrap();
        std::fs::write(
            top.join("a/.editorconfig"),
            "root = true\n[*]\nindent_size = 4\nend_of_line = crlf\n",
        )
        .unwrap();
        std::fs::write(top.join("a/b/.editorconfig"), "[*.txt]\nindent_size=8\n").unwrap();
        let found = rules(top, &top.join("a/b/x.txt"));
        assert_eq!(
            (found.tabs, found.indent_size, found.end_of_line),
            (None, Some(8), Some("\r\n"))
        );
    }
}
