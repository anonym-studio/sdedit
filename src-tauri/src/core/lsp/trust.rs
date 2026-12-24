//! 言語サーバーの実行の許可（LS2）。Git の信頼（`trusted_folders`）とは別に扱う。
//! 許可は、フォルダー、言語、実行ファイルの組で記憶し、どれかが変わったら確認し直す

use super::Language;
use crate::core::paths::canonicalize;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

const FILE_NAME: &str = "language-server-folders.json";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub(crate) path: PathBuf,
    pub(crate) language: Language,
    pub(crate) program: PathBuf,
}

pub(crate) fn list(dir: &Path) -> Vec<Entry> {
    fs::read_to_string(dir.join(FILE_NAME))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save(dir: &Path, entries: &[Entry]) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    let json = serde_json::to_string_pretty(entries).map_err(|error| error.to_string())?;
    fs::write(dir.join(FILE_NAME), json).map_err(|error| error.to_string())
}

pub(crate) fn add(dir: &Path, entry: Entry) -> Result<(), String> {
    let mut entries = list(dir);
    entries.retain(|item| item.path != entry.path || item.language != entry.language);
    entries.push(entry);
    save(dir, &entries)
}

pub(crate) fn remove(dir: &Path, folder: &Path, language: Language) -> Result<Vec<Entry>, String> {
    let target = canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    let mut entries = list(dir);
    entries
        .retain(|item| item.language != language || (item.path != target && item.path != folder));
    save(dir, &entries)?;
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ls2_trust_covers_one_language_and_one_program() {
        let store = tempfile::tempdir().unwrap();
        let entry = |language, program: &str| Entry {
            path: "/work".into(),
            language,
            program: program.into(),
        };
        add(store.path(), entry(Language::Rust, "/bin/a")).unwrap();
        assert!(list(store.path()).contains(&entry(Language::Rust, "/bin/a")));
        assert!(!list(store.path()).contains(&entry(Language::Python, "/bin/a")));
        // 実行ファイルが変わると、前の許可は使わない
        add(store.path(), entry(Language::Rust, "/bin/b")).unwrap();
        add(store.path(), entry(Language::Python, "/bin/p")).unwrap();
        assert_eq!(list(store.path()).len(), 2);
        assert!(!list(store.path()).contains(&entry(Language::Rust, "/bin/a")));
        let left = remove(store.path(), Path::new("/work"), Language::Rust).unwrap();
        assert_eq!(left, vec![entry(Language::Python, "/bin/p")]);
        // Git の信頼とは別のファイルに記録する
        assert!(crate::core::trusted_folders::list(store.path()).is_empty());
    }
}
