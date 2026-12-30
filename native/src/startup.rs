//! 起動の指定の解釈。解釈の規則は今のアプリと同じ（`sdedit_core::open_request`）。

use gpui::{px, size, Pixels, Size};
use sdedit_core::open_request::parse_args;
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

/// 引数で指定されたフォルダー。指定がないか、見つからない場合は `None`。
pub fn folder(args: impl IntoIterator<Item = OsString>, cwd: &Path) -> Option<PathBuf> {
    parse_args(args, cwd).folder
}

pub fn window_title(folder: Option<&Path>) -> String {
    match folder.and_then(Path::file_name) {
        Some(name) => format!("{} — sdedit", name.to_string_lossy()),
        None => "sdedit".to_owned(),
    }
}

/// ウィンドウの大きさ。速さの計測では `幅x高さ` を指定して、端末の大きさをそろえる。
pub fn window_size(value: Option<&str>) -> Size<Pixels> {
    let parsed = value
        .and_then(|value| value.split_once('x'))
        .and_then(|(width, height)| Some((width.parse().ok()?, height.parse().ok()?)));
    let (width, height): (f32, f32) = parsed.unwrap_or((1200., 800.));
    size(px(width), px(height))
}

/// このアプリの保存先。開発中は、今の版と分ける。
pub fn data_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join("Library/Application Support/sdedit-native"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_an_existing_folder_relative_to_the_working_directory() {
        let base = tempfile::tempdir().unwrap();
        let top = sdedit_core::paths::canonicalize(base.path()).unwrap();
        std::fs::create_dir(top.join("project")).unwrap();
        let args = |list: &[&str]| list.iter().map(OsString::from).collect::<Vec<_>>();
        assert_eq!(folder(args(&["project"]), &top), Some(top.join("project")));
        assert_eq!(folder(args(&["missing"]), &top), None);
        assert_eq!(folder(args(&["--flag"]), &top), None);
        assert_eq!(folder(args(&[]), &top), None);
    }

    #[test]
    fn names_the_window_after_the_folder() {
        assert_eq!(
            window_title(Some(Path::new("/w/project"))),
            "project — sdedit"
        );
        assert_eq!(window_title(Some(Path::new("/"))), "sdedit");
        assert_eq!(window_title(None), "sdedit");
    }
}
