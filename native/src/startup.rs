//! 起動時のウィンドウの名前と大きさ、保存先。

use gpui::{px, size, Pixels, Size};
use std::path::{Path, PathBuf};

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
    fn names_the_window_after_the_folder() {
        assert_eq!(
            window_title(Some(Path::new("/w/project"))),
            "project — sdedit"
        );
        assert_eq!(window_title(Some(Path::new("/"))), "sdedit");
        assert_eq!(window_title(None), "sdedit");
    }
}
