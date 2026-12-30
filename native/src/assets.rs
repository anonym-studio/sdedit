//! GPUI Kit の既定のアイコンに、画面で使う Lucide のアイコンを加える。

use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};
use gpui_kit::assets::{icon_assets, Assets as Default};

icon_assets!(
    Added,
    [
        BellRing,
        Bot,
        ChevronDown,
        ChevronRight,
        FileDiff,
        FilePlus,
        FileText,
        Folder,
        FolderOpen,
        FolderPlus,
        GitBranch,
        ListTree,
        Maximize2,
        PanelLeft,
        PanelsTopLeft,
        Search,
        SquareTerminal,
        X,
    ]
);

/// 行番号の横の、変更の印。
pub const CHANGE_BAR: &str = "icons/change-bar.svg";

pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == CHANGE_BAR {
            return Ok(Some(Cow::Borrowed(
                br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect x="9" y="0" width="5" height="24"/></svg>"#,
            )));
        }
        match Added.load(path)? {
            Some(found) => Ok(Some(found)),
            None => Default.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut found = Default.list(path)?;
        found.extend(Added.list(path)?);
        found.sort();
        found.dedup();
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::assets::IconName;

    #[test]
    fn every_icon_on_screen_is_embedded() {
        for icon in [
            IconName::BellRing,
            IconName::Bot,
            IconName::ChevronDown,
            IconName::ChevronRight,
            IconName::FileDiff,
            IconName::FilePlus,
            IconName::FileText,
            IconName::Folder,
            IconName::FolderOpen,
            IconName::FolderPlus,
            IconName::GitBranch,
            IconName::ListTree,
            IconName::Maximize2,
            IconName::PanelLeft,
            IconName::PanelsTopLeft,
            IconName::Search,
            IconName::Settings2,
            IconName::SquareTerminal,
            IconName::X,
        ] {
            let path = icon.path();
            assert!(AppAssets.load(&path).unwrap().is_some(), "{path}");
        }
    }
}
