use regex::RegexBuilder;
use serde::Serialize;
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

const MAX_FILE_BYTES: u64 = 1024 * 1024;
const MAX_MATCHES: usize = 500;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SearchMatch {
    path: PathBuf,
    relative_path: String,
    line: usize,
    column: usize,
    text: String,
}

#[derive(Serialize)]
pub(crate) struct SearchResult {
    matches: Vec<SearchMatch>,
    truncated: bool,
}

pub(crate) fn search(
    root: &Path,
    query: &str,
    is_regex: bool,
    case_sensitive: bool,
) -> Result<SearchResult, String> {
    let mut result = SearchResult {
        matches: Vec::new(),
        truncated: false,
    };
    if query.is_empty() {
        return Ok(result);
    }
    let pattern = if is_regex {
        query.to_owned()
    } else {
        regex::escape(query)
    };
    let regex = RegexBuilder::new(&pattern)
        .case_insensitive(!case_sensitive)
        .build()
        .map_err(|error| error.to_string())?;
    for entry in ignore::WalkBuilder::new(root)
        .require_git(false)
        .build()
        .flatten()
    {
        if !entry.file_type().is_some_and(|kind| kind.is_file()) {
            continue;
        }
        let Ok(path) = entry.path().canonicalize() else {
            continue;
        };
        let Ok(relative) = path.strip_prefix(root) else {
            continue;
        };
        let Some(relative_path) = relative.to_str() else {
            continue;
        };
        let Some(content) = read_text(&path) else {
            continue;
        };
        let content = content.strip_prefix('\u{feff}').unwrap_or(&content);
        let content = content.replace("\r\n", "\n").replace('\r', "\n");
        for (index, line) in content.split('\n').enumerate() {
            for found in regex.find_iter(line) {
                if result.matches.len() == MAX_MATCHES {
                    result.truncated = true;
                    return Ok(result);
                }
                result.matches.push(SearchMatch {
                    path: path.clone(),
                    relative_path: relative_path.to_owned(),
                    line: index + 1,
                    column: line[..found.start()].encode_utf16().count() + 1,
                    text: line.trim().chars().take(240).collect(),
                });
            }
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
        let root = directory.path().canonicalize().unwrap();
        fs::write(root.join(".gitignore"), "ignored.txt\n").unwrap();
        fs::write(root.join("ignored.txt"), "a.b").unwrap();
        fs::write(root.join("file.txt"), "\u{feff}😀a.B\r\naXb\r\n").unwrap();
        let result = search(&root, "a.b", false, false).unwrap();
        assert_eq!(result.matches.len(), 1);
        let found = &result.matches[0];
        assert_eq!(
            (&*found.relative_path, found.line, found.column),
            ("file.txt", 1, 3)
        );
        assert_eq!(search(&root, "a.b", true, true).unwrap().matches.len(), 1);
        assert!(search(&root, "[", true, true).is_err());
    }
}
