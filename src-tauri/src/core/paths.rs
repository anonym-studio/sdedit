use std::{
    io,
    path::{Path, PathBuf},
};

pub(crate) fn canonicalize(path: impl AsRef<Path>) -> io::Result<PathBuf> {
    let canonical = dunce::canonicalize(path)?;
    #[cfg(windows)]
    if let Some(ordinary) = canonical.to_str().and_then(ordinary_unc) {
        // Win32 can interpret components differently without the verbatim prefix.
        // Keep it whenever the ordinary spelling fails to resolve to the same path.
        if std::fs::canonicalize(&ordinary).is_ok_and(|resolved| resolved == canonical) {
            return Ok(ordinary);
        }
    }
    Ok(canonical)
}

#[cfg(windows)]
pub(crate) fn normalize_drop_path(path: PathBuf) -> PathBuf {
    let simplified = dunce::simplified(&path);
    if simplified != path {
        return simplified.to_path_buf();
    }
    if let Some(ordinary) = path.to_str().and_then(ordinary_unc) {
        if let Ok(original_target) = std::fs::canonicalize(&path) {
            if std::fs::canonicalize(&ordinary).is_ok_and(|target| target == original_target) {
                return ordinary;
            }
        }
    }
    path
}

#[cfg(any(windows, test))]
fn ordinary_unc(path: &str) -> Option<PathBuf> {
    let text = path.strip_prefix(r"\\?\")?;
    let prefix = text.get(..4)?;
    if !prefix.eq_ignore_ascii_case("UNC\\") {
        return None;
    }
    Some(PathBuf::from(format!(r"\\{}", &text[4..])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_verbatim_network_paths_only() {
        assert_eq!(
            ordinary_unc(r"\\?\UNC\server\share\folder"),
            Some(PathBuf::from(r"\\server\share\folder"))
        );
        assert_eq!(ordinary_unc(r"\\?\C:\folder"), None);
        assert_eq!(ordinary_unc(r"\\server\share\folder"), None);
    }

    #[cfg(windows)]
    #[test]
    fn canonical_local_folder_uses_the_drive_path() {
        let directory = tempfile::tempdir().unwrap();
        let path = canonicalize(directory.path()).unwrap();
        assert!(!path.to_string_lossy().starts_with(r"\\?\"));
        let verbatim = std::fs::canonicalize(directory.path()).unwrap();
        assert_eq!(normalize_drop_path(verbatim), path);
        let child = path.join("space 日本語.txt");
        std::fs::write(&child, "test").unwrap();
        assert_eq!(canonicalize(&child).unwrap(), child);
    }
}
