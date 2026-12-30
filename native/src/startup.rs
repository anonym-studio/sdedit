//! 起動の指定の解釈。解釈の規則は今のアプリと同じ（`sdedit_core::open_request`）。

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
