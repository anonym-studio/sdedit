//! MG1: `v0.2.0` へ引き継ぐ内容を、アプリの設定の場所に書き出す。元の内容は変えない

use std::{collections::BTreeMap, io::Write, path::Path};
use tauri::Manager;

const FILE_NAME: &str = "export-v1.json";

/// 未保存の内容を含むため、本人だけが読める一時ファイルに書いてから置き換える
fn write(dir: &Path, items: &BTreeMap<String, String>) -> Result<std::path::PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|error| error.to_string())?;
    let json = serde_json::to_vec(&serde_json::json!({"version": 1, "items": items}))
        .map_err(|error| error.to_string())?;
    let mut partial = tempfile::NamedTempFile::new_in(dir).map_err(|error| error.to_string())?;
    partial
        .write_all(&json)
        .and_then(|()| partial.as_file().sync_all())
        .map_err(|error| error.to_string())?;
    let path = dir.join(FILE_NAME);
    partial.persist(&path).map_err(|error| error.to_string())?;
    Ok(path)
}

#[tauri::command]
pub async fn migration_export(
    app: tauri::AppHandle,
    items: BTreeMap<String, String>,
) -> Result<std::path::PathBuf, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|error| error.to_string())?;
    let path = write(&dir, &items)?;
    // 書き出したことが分かるように、場所を示す
    #[cfg(target_os = "macos")]
    std::process::Command::new("/usr/bin/open")
        .arg("-R")
        .arg(&path)
        .spawn()
        .map_err(|error| error.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_private_file_and_replaces_the_previous_one() {
        let dir = tempfile::tempdir().unwrap();
        let items = BTreeMap::from([("sdedit.settings".to_owned(), "{}".to_owned())]);
        write(dir.path(), &BTreeMap::new()).unwrap();
        let path = write(dir.path(), &items).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("sdedit.settings"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0);
        }
    }
}
