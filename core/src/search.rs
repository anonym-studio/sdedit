use crate::paths::canonicalize;
use regex::{Regex, RegexBuilder};
use serde::Serialize;
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

const MAX_FILE_BYTES: u64 = 1024 * 1024;
const MAX_MATCHES: usize = 500;
const MAX_PREVIEW_BYTES: usize = 8 * 1024 * 1024;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchMatch {
    pub path: PathBuf,
    pub relative_path: String,
    pub line: usize,
    /// UTF-16 の位置（1始まり）
    pub column: usize,
    pub text: String,
    replacement: Option<ReplacementPreview>,
}

#[derive(Serialize)]
struct ReplacementPreview {
    before: String,
    after: String,
}

#[derive(Serialize)]
struct ReplacementEdit {
    from: usize,
    to: usize,
    insert: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplacementFile {
    pub relative_path: String,
    expected: String,
    edits: Vec<ReplacementEdit>,
}

#[derive(Serialize)]
pub struct SearchResult {
    pub matches: Vec<SearchMatch>,
    pub truncated: bool,
    pub replacements: Vec<ReplacementFile>,
}

impl SearchMatch {
    /// 置換モードの、置き換える前と後の表示。
    pub fn preview(&self) -> Option<(&str, &str)> {
        self.replacement
            .as_ref()
            .map(|preview| (preview.before.as_str(), preview.after.as_str()))
    }
}

/// 検索した時の内容のままなら、置換して保存する。BOM と改行コードは保つ。
pub fn apply_replacement(root: &Path, file: &ReplacementFile) -> Result<(), String> {
    let path = root.join(&file.relative_path);
    let current = super::files::read(root, &path)?;
    let bom = current.content.starts_with('\u{feff}');
    let body = current
        .content
        .strip_prefix('\u{feff}')
        .unwrap_or(&current.content);
    let crlf = body.contains("\r\n");
    let normalized = body.replace("\r\n", "\n").replace('\r', "\n");
    if current.read_only || normalized != file.expected {
        return Err("conflict".into());
    }
    let mut units: Vec<u16> = normalized.encode_utf16().collect();
    // 後ろから置き換えると、前の位置がずれない。
    for edit in file.edits.iter().rev() {
        units.splice(edit.from..edit.to, edit.insert.encode_utf16());
    }
    let mut content = String::from_utf16(&units).map_err(|error| error.to_string())?;
    if crlf {
        content = content.replace('\n', "\r\n");
    }
    if bom {
        content.insert(0, '\u{feff}');
    }
    super::files::write(root, &path, &content, Some(&current.revision)).map(|_| ())
}

fn compile_glob_list(raw: Option<&str>) -> Result<Vec<Regex>, String> {
    let Some(raw) = raw else {
        return Ok(Vec::new());
    };
    let mut patterns = Vec::new();
    for entry in raw.split(',') {
        let trimmed = entry.trim().replace('\\', "/");
        if trimmed.is_empty() {
            continue;
        }
        let trailing_slash = trimmed.ends_with('/');
        let normalized = trimmed.trim_start_matches('/').trim_end_matches('/');
        if normalized.is_empty() {
            continue;
        }
        let has_slash = normalized.contains('/');
        let has_glob =
            normalized.contains('*') || normalized.contains('?') || normalized.contains('{');
        let mut regex = String::from("^");
        if !has_slash {
            regex.push_str("(?:.+/)?");
        }
        let chars: Vec<char> = normalized.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            match chars[i] {
                '*' => {
                    if i + 1 < chars.len() && chars[i + 1] == '*' {
                        regex.push_str(".*");
                        i += 2;
                    } else {
                        regex.push_str("[^/]*");
                        i += 1;
                    }
                }
                '?' => {
                    regex.push_str("[^/]");
                    i += 1;
                }
                '{' => {
                    if let Some(rel_close) = chars[i + 1..].iter().position(|&c| c == '}') {
                        let body: String = chars[i + 1..i + 1 + rel_close].iter().collect();
                        let parts: Vec<String> = body.split(',').map(regex::escape).collect();
                        regex.push_str("(?:");
                        regex.push_str(&parts.join("|"));
                        regex.push(')');
                        i += rel_close + 2;
                    } else {
                        regex.push_str("\\{");
                        i += 1;
                    }
                }
                other => {
                    regex.push_str(&regex::escape(&other.to_string()));
                    i += 1;
                }
            }
        }
        // R3-10: フォルダー名の指定（例: src、src/、src/core）は配下のファイルにも一致させる
        if trailing_slash {
            regex.push_str("/.*$");
        } else if !has_glob {
            regex.push_str("(?:/.*)?$");
        } else {
            regex.push('$');
        }
        patterns.push(
            RegexBuilder::new(&regex)
                .case_insensitive(cfg!(windows))
                .build()
                .map_err(|error| error.to_string())?,
        );
    }
    Ok(patterns)
}

pub fn search(
    root: &Path,
    query: &str,
    is_regex: bool,
    case_sensitive: bool,
    whole_word: bool,
    include: Option<&str>,
    exclude: Option<&str>,
    replacement: Option<&str>,
) -> Result<SearchResult, String> {
    let mut result = SearchResult {
        matches: Vec::new(),
        truncated: false,
        replacements: Vec::new(),
    };
    if query.is_empty() {
        return Ok(result);
    }
    let include_globs = compile_glob_list(include)?;
    let exclude_globs = compile_glob_list(exclude)?;
    let mut pattern = if is_regex {
        query.to_owned()
    } else {
        regex::escape(query)
    };
    if whole_word {
        // R3-10: 単語文字の側にだけ単語境界を付与し、foo() や $value 等の記号境界でも一致させる
        let is_word = |ch: char| ch.is_alphanumeric() || ch == '_';
        let left = if !is_regex && !query.chars().next().is_some_and(is_word) {
            ""
        } else {
            r"\b"
        };
        let right = if !is_regex && !query.chars().last().is_some_and(is_word) {
            ""
        } else {
            r"\b"
        };
        pattern = format!("{left}(?:{pattern}){right}");
    }
    let regex = RegexBuilder::new(&pattern)
        .case_insensitive(!case_sensitive)
        .build()
        .map_err(|error| error.to_string())?;
    let mut preview_bytes = 0;
    for entry in super::files::visible_workspace_files(root).flatten() {
        if !entry.file_type().is_some_and(|kind| kind.is_file()) {
            continue;
        }
        let Ok(path) = canonicalize(entry.path()) else {
            continue;
        };
        let Ok(relative) = path.strip_prefix(root) else {
            continue;
        };
        let Some(relative_path) = relative.to_str() else {
            continue;
        };
        let relative_path = if cfg!(windows) {
            relative_path.replace('\\', "/")
        } else {
            relative_path.to_owned()
        };
        if !include_globs.is_empty() && !include_globs.iter().any(|g| g.is_match(&relative_path)) {
            continue;
        }
        if exclude_globs.iter().any(|g| g.is_match(&relative_path)) {
            continue;
        }
        let Some(content) = read_text(&path) else {
            continue;
        };
        let content = content.strip_prefix('\u{feff}').unwrap_or(&content);
        let content = content.replace("\r\n", "\n").replace('\r', "\n");
        let mut offset = 0;
        let mut edits = Vec::new();
        for (index, line) in content.split('\n').enumerate() {
            // Convert byte offsets once per matching line, including surrogate pairs.
            let mut cursor = 0;
            let mut column = 0;
            for captures in regex.captures_iter(line) {
                let found = captures.get(0).expect("a match always has a full capture");
                column += line[cursor..found.start()].encode_utf16().count();
                let length = found.as_str().encode_utf16().count();
                cursor = found.end();
                if result.matches.len() == MAX_MATCHES {
                    result.truncated = true;
                    return Ok(result);
                }
                if replacement.is_some_and(|value| {
                    let budget = MAX_PREVIEW_BYTES.saturating_sub(preview_bytes);
                    value.len() > budget
                        || (is_regex
                            && value.contains('$')
                            && value.len().saturating_mul(found.as_str().len().max(1)) > budget)
                }) {
                    result.truncated = true;
                    return Ok(result);
                }
                let replacement_preview = replacement.map(|replacement| {
                    let mut insert = String::new();
                    if is_regex {
                        captures.expand(replacement, &mut insert);
                    } else {
                        insert.push_str(replacement);
                    }
                    let insert = insert.replace("\r\n", "\n").replace('\r', "\n");
                    let preview = ReplacementPreview {
                        before: found.as_str().chars().take(240).collect(),
                        after: insert.chars().take(240).collect(),
                    };
                    preview_bytes += insert.len();
                    edits.push(ReplacementEdit {
                        from: offset + column,
                        to: offset + column + length,
                        insert,
                    });
                    preview
                });
                result.matches.push(SearchMatch {
                    path: path.clone(),
                    relative_path: relative_path.clone(),
                    line: index + 1,
                    column: column + 1,
                    text: line.trim().chars().take(240).collect(),
                    replacement: replacement_preview,
                });
                column += length;
                if preview_bytes > MAX_PREVIEW_BYTES {
                    result.truncated = true;
                    return Ok(result);
                }
            }
            offset += line.encode_utf16().count() + 1;
        }
        if !edits.is_empty() {
            preview_bytes += content.len();
            if preview_bytes > MAX_PREVIEW_BYTES {
                result.truncated = true;
                return Ok(result);
            }
            result.replacements.push(ReplacementFile {
                relative_path,
                expected: content,
                edits,
            });
        }
    }
    Ok(result)
}

fn read_text(path: &Path) -> Option<String> {
    let metadata = path.metadata().ok()?;
    if !metadata.is_file() || metadata.len() > MAX_FILE_BYTES {
        return None;
    }
    let file = File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_FILE_BYTES || bytes.contains(&0) {
        return None;
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn search_honors_ignore_case_literal_patterns_and_utf16_columns() {
        let directory = tempfile::tempdir().unwrap();
        let root = canonicalize(directory.path()).unwrap();
        fs::write(root.join(".gitignore"), "ignored.txt\n").unwrap();
        fs::write(root.join("ignored.txt"), "a.b").unwrap();
        fs::write(root.join("file.txt"), "\u{feff}😀a.B\r\naXb\r\n").unwrap();
        let result = search(&root, "a.b", false, false, false, None, None, None).unwrap();
        assert_eq!(result.matches.len(), 1);
        let found = &result.matches[0];
        assert_eq!(
            (&*found.relative_path, found.line, found.column),
            ("file.txt", 1, 3)
        );
        assert_eq!(
            search(&root, "a.b", true, true, false, None, None, None)
                .unwrap()
                .matches
                .len(),
            1
        );
        assert!(search(&root, "[", true, true, false, None, None, None).is_err());
    }

    #[test]
    fn search_includes_hidden_sources_but_excludes_git_metadata() {
        let directory = tempfile::tempdir().unwrap();
        let root = canonicalize(directory.path()).unwrap();
        fs::create_dir(root.join(".github")).unwrap();
        fs::create_dir(root.join(".git")).unwrap();
        fs::write(root.join(".github/config"), "needle").unwrap();
        fs::write(root.join(".git/config"), "needle").unwrap();
        let result = search(&root, "needle", false, true, false, None, None, None).unwrap();
        assert_eq!(result.matches.len(), 1);
        assert_eq!(result.matches[0].relative_path, ".github/config");
    }

    #[test]
    fn search_honors_whole_word_and_include_exclude_globs() {
        let directory = tempfile::tempdir().unwrap();
        let root = canonicalize(directory.path()).unwrap();
        fs::create_dir(root.join("src")).unwrap();
        fs::create_dir(root.join("docs")).unwrap();
        fs::write(root.join("src/main.ts"), "foo foobar foo\n").unwrap();
        fs::write(root.join("src/ignore.min.ts"), "foo\n").unwrap();
        fs::write(root.join("docs/readme.md"), "foo\n").unwrap();

        let whole = search(
            &root,
            "foo",
            false,
            true,
            true,
            Some("src/**"),
            Some("*.min.ts"),
            None,
        )
        .unwrap();
        assert_eq!(whole.matches.len(), 2);
        assert!(whole
            .matches
            .iter()
            .all(|m| m.relative_path == "src/main.ts"));

        // R3-10: フォルダー名のみの指定と、記号を含む単語単位検索
        fs::write(
            root.join("src/symbols.ts"),
            "foo() barfoo() $value $values\n",
        )
        .unwrap();
        let folder_only = search(
            &root,
            "foo",
            false,
            true,
            true,
            Some("src"),
            Some("docs"),
            None,
        )
        .unwrap();
        assert!(folder_only
            .matches
            .iter()
            .any(|m| m.relative_path == "src/main.ts"));
        assert!(!folder_only
            .matches
            .iter()
            .any(|m| m.relative_path == "docs/readme.md"));

        let call = search(&root, "foo()", false, true, true, Some("src"), None, None).unwrap();
        assert_eq!(call.matches.len(), 1);
        assert_eq!(call.matches[0].column, 1);

        let dollar = search(&root, "$value", false, true, true, Some("src"), None, None).unwrap();
        assert_eq!(dollar.matches.len(), 1);
        assert_eq!(dollar.matches[0].column, 16);
    }

    #[test]
    fn replacement_preview_expands_captures_with_normalized_utf16_offsets() {
        let directory = tempfile::tempdir().unwrap();
        let root = canonicalize(directory.path()).unwrap();
        let path = root.join("file.txt");
        fs::write(&path, "\u{feff}😀a12\r\na34").unwrap();
        let result = search(&root, "a(\\d+)", true, true, false, None, None, Some("b$1")).unwrap();
        let file = &result.replacements[0];
        assert_eq!(file.expected, "😀a12\na34");
        assert_eq!(
            (
                file.edits[0].from,
                file.edits[0].to,
                file.edits[0].insert.as_str()
            ),
            (2, 5, "b12")
        );
        assert_eq!(file.edits[1].from, 6);
        assert!(!result.truncated);
        assert_eq!(fs::read_to_string(path).unwrap(), "\u{feff}😀a12\r\na34");
    }

    #[test]
    fn replaces_only_unchanged_files_and_keeps_line_ends() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::paths::canonicalize(dir.path()).unwrap();
        let path = root.join("a.txt");
        let original = "\u{feff}one 😀 two\r\ntwo\r\n";
        std::fs::write(&path, original).unwrap();
        let find =
            || crate::search::search(&root, "two", false, true, false, None, None, Some("2"));
        let plan = find().unwrap();
        std::fs::write(&path, "changed two").unwrap();
        assert!(crate::search::apply_replacement(&root, &plan.replacements[0]).is_err());
        std::fs::write(&path, original).unwrap();
        crate::search::apply_replacement(&root, &find().unwrap().replacements[0]).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "\u{feff}one 😀 2\r\n2\r\n"
        );
    }
}
