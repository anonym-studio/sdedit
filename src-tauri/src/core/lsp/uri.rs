//! パスと `file:` の URI の変換（LS2）

use std::path::{Path, PathBuf};

pub(super) fn from_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    let text = if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.into_owned()
    };
    let mut uri = String::from("file://");
    if !text.starts_with('/') {
        uri.push('/');
    }
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            uri.push(byte as char);
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

pub(super) fn to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    let bytes = rest.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let digits = std::str::from_utf8(bytes.get(index + 1..index + 3)?).ok()?;
            decoded.push(u8::from_str_radix(digits, 16).ok()?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    let text = String::from_utf8(decoded).ok()?;
    if cfg!(windows) {
        let mut text = text.trim_start_matches('/').replace('/', "\\");
        // サーバーはドライブ名を小文字で返すことがある
        if text.as_bytes().get(1) == Some(&b':') {
            text[..1].make_ascii_uppercase();
        }
        return Some(text.into());
    }
    Some(text.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ls2_converts_paths_with_spaces_and_japanese() {
        let path = if cfg!(windows) {
            Path::new("C:\\仕事 1\\a#b%.rs")
        } else {
            Path::new("/tmp/仕事 1/a#b%.rs")
        };
        let uri = from_path(path);
        assert!(uri.starts_with("file:///"), "{uri}");
        assert!(!uri.contains([' ', '#', '仕']), "{uri}");
        assert_eq!(to_path(&uri).as_deref(), Some(path));
    }

    #[test]
    fn ls2_ignores_uris_that_are_not_local_files() {
        for uri in [
            "untitled:a",
            "https://example.com/a",
            "file://host/a",
            "file:///%zz",
            "file:///%",
        ] {
            assert_eq!(to_path(uri), None, "{uri}");
        }
    }
}
