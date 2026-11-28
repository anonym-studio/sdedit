// フォルダー単位の信頼の永続化と取り消し（ST-04）
use crate::core::paths::canonicalize;
use std::{
    fs,
    path::{Path, PathBuf},
};

const FILE_NAME: &str = "trusted-folders.json";

fn store_path(dir: &Path) -> PathBuf {
    dir.join(FILE_NAME)
}

pub(crate) fn list(dir: &Path) -> Vec<PathBuf> {
    let Ok(raw) = fs::read_to_string(store_path(dir)) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<PathBuf>>(&raw).unwrap_or_default()
}

fn save(dir: &Path, paths: &[PathBuf]) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    let json = serde_json::to_string_pretty(paths).map_err(|error| error.to_string())?;
    fs::write(store_path(dir), json).map_err(|error| error.to_string())
}

pub(crate) fn is_trusted(dir: &Path, folder: &Path) -> bool {
    let target = canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    list(dir).into_iter().any(|entry| entry == target)
}

pub(crate) fn add(dir: &Path, folder: &Path) -> Result<Vec<PathBuf>, String> {
    let target = canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    let mut entries = list(dir);
    if !entries.contains(&target) {
        entries.push(target);
        save(dir, &entries)?;
    }
    Ok(entries)
}

pub(crate) fn remove(dir: &Path, folder: &Path) -> Result<Vec<PathBuf>, String> {
    let target = canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    let mut entries = list(dir);
    entries.retain(|entry| entry != &target && entry != folder);
    save(dir, &entries)?;
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trusted_folders_add_check_and_revoke() {
        let store = tempfile::tempdir().unwrap();
        let ws = tempfile::tempdir().unwrap();
        let ws_path = canonicalize(ws.path()).unwrap();

        assert!(!is_trusted(store.path(), &ws_path));
        add(store.path(), &ws_path).unwrap();
        assert!(is_trusted(store.path(), &ws_path));
        assert_eq!(list(store.path()), vec![ws_path.clone()]);

        // 重複追加しても 1 件のまま
        add(store.path(), &ws_path).unwrap();
        assert_eq!(list(store.path()).len(), 1);

        // 取り消し
        remove(store.path(), &ws_path).unwrap();
        assert!(!is_trusted(store.path(), &ws_path));
        assert!(list(store.path()).is_empty());
    }
}
