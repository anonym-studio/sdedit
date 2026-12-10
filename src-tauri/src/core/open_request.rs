//! RL-12、RL-17: コマンドライン引数で指定されたフォルダーとファイル（CL2、CL5）

use crate::core::paths::canonicalize;
use serde::{Deserialize, Serialize};
use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

/// 1回の指定で受け付けるファイルと、見つからないパスの上限
const MAX_ENTRIES: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenFile {
    pub path: PathBuf,
    pub line: Option<u32>,
    pub column: Option<u32>,
    /// まだないファイル。保存するまで作らない
    #[serde(default)]
    pub create: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenRequest {
    /// 開くフォルダー。複数指定した場合は最初のもの
    pub folder: Option<PathBuf>,
    #[serde(default)]
    pub files: Vec<OpenFile>,
    /// 解決できなかった指定
    #[serde(default)]
    pub missing: Vec<String>,
}

impl OpenRequest {
    pub fn is_empty(&self) -> bool {
        self.folder.is_none() && self.files.is_empty() && self.missing.is_empty()
    }
}

/// ウィンドウにドロップされたパスは、`-` で始まる名前もパスとして扱う（SE4）
pub fn from_dropped(paths: Vec<PathBuf>) -> OpenRequest {
    let args =
        std::iter::once(OsString::from("--")).chain(paths.into_iter().map(PathBuf::into_os_string));
    parse_args(args, Path::new("/"))
}

/// `-` で始まる引数は無視する。`--` より後はすべてパスとして扱う。
/// 相対パスは `cwd`（コマンドを実行したディレクトリ）を基準にする。
pub fn parse_args(args: impl IntoIterator<Item = OsString>, cwd: &Path) -> OpenRequest {
    let mut request = OpenRequest::default();
    let mut only_paths = false;
    for arg in args {
        if !only_paths {
            if arg == "--" {
                only_paths = true;
                continue;
            }
            if arg.to_string_lossy().starts_with('-') {
                continue;
            }
        }
        if arg.is_empty() {
            continue;
        }
        match resolve(&arg, cwd) {
            Some((path, None, _)) if path.is_dir() => {
                request.folder.get_or_insert(path);
            }
            Some((path, line, column)) if path.is_file() => {
                if request.files.len() < MAX_ENTRIES {
                    request.files.push(OpenFile {
                        path,
                        line,
                        column,
                        create: false,
                    });
                }
            }
            None if new_file(&arg, cwd).is_some() => {
                if let Some(path) = new_file(&arg, cwd) {
                    if request.files.len() < MAX_ENTRIES {
                        request.files.push(OpenFile {
                            path,
                            line: None,
                            column: None,
                            create: true,
                        });
                    }
                }
            }
            _ => {
                if request.missing.len() < MAX_ENTRIES {
                    request.missing.push(arg.to_string_lossy().into_owned());
                }
            }
        }
    }
    request
}

type Resolved = (PathBuf, Option<u32>, Option<u32>);

/// 指定どおりのパスを優先し、なければ末尾の `:行` または `:行:列` を分けて解決する
fn resolve(arg: &OsString, cwd: &Path) -> Option<Resolved> {
    if let Ok(path) = canonicalize(cwd.join(arg)) {
        return Some((path, None, None));
    }
    let (rest, last) = split_position(arg.to_str()?)?;
    if let Some((base, line)) = split_position(rest) {
        if let Ok(path) = canonicalize(cwd.join(base)) {
            return Some((path, Some(line), Some(last)));
        }
    }
    let path = canonicalize(cwd.join(rest)).ok()?;
    Some((path, Some(last), None))
}

/// 親ディレクトリがあるパスは、新しいファイルとして扱う。
/// 末尾が区切り文字や `:行` のもの、リンク切れのシンボリックリンクは対象にしない
fn new_file(arg: &OsString, cwd: &Path) -> Option<PathBuf> {
    let text = arg.to_string_lossy();
    if text.ends_with(std::path::is_separator) || split_position(&text).is_some() {
        return None;
    }
    let path = cwd.join(arg);
    if std::fs::symlink_metadata(&path).is_ok() {
        return None;
    }
    let parent = canonicalize(path.parent()?).ok()?;
    let name = path.file_name()?;
    parent.is_dir().then(|| parent.join(name))
}

fn split_position(text: &str) -> Option<(&str, u32)> {
    let (rest, number) = text.rsplit_once(':')?;
    let number: u32 = number.parse().ok()?;
    (number > 0 && !rest.is_empty()).then_some((rest, number))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(cwd: &Path, args: &[&str]) -> OpenRequest {
        parse_args(args.iter().map(OsString::from), cwd)
    }

    fn fixture() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let root = canonicalize(tmp.path()).unwrap();
        std::fs::create_dir(root.join("sub")).unwrap();
        std::fs::write(root.join("sub/a b.txt"), "x").unwrap();
        (tmp, root)
    }

    #[test]
    fn resolves_relative_files_and_folders_against_the_caller_directory() {
        let (_tmp, root) = fixture();
        let request = parse(&root, &["./sub", "sub/a b.txt", "."]);
        assert_eq!(request.folder, Some(root.join("sub")));
        assert_eq!(
            request.files,
            [OpenFile {
                path: root.join("sub/a b.txt"),
                line: None,
                column: None,
                create: false
            }]
        );
        assert!(request.missing.is_empty());
    }

    #[test]
    fn reads_line_and_column_suffixes() {
        let (_tmp, root) = fixture();
        let request = parse(&root, &["sub/a b.txt:12", "sub/a b.txt:3:7"]);
        let positions: Vec<_> = request.files.iter().map(|f| (f.line, f.column)).collect();
        assert_eq!(positions, [(Some(12), None), (Some(3), Some(7))]);
    }

    #[cfg(unix)]
    #[test]
    fn prefers_a_file_whose_name_contains_a_colon() {
        let (_tmp, root) = fixture();
        std::fs::write(root.join("log:12"), "x").unwrap();
        let request = parse(&root, &["log:12"]);
        assert_eq!(request.files[0].path, root.join("log:12"));
        assert_eq!(request.files[0].line, None);
    }

    #[test]
    fn reports_unresolved_paths_and_skips_options() {
        let (_tmp, root) = fixture();
        let request = parse(&root, &["-psn_0_1", "no/dir.txt", "sub:3", "trail/"]);
        assert_eq!(request.missing, ["no/dir.txt", "sub:3", "trail/"]);
        assert!(request.folder.is_none() && request.files.is_empty());
        assert!(parse(&root, &[]).is_empty());
    }

    #[test]
    fn treats_a_missing_file_in_an_existing_folder_as_new_without_creating_it() {
        let (_tmp, root) = fixture();
        let request = parse(&root, &["sub/new.txt", "--", "-x"]);
        let files: Vec<_> = request.files.iter().map(|f| (&f.path, f.create)).collect();
        assert_eq!(
            files,
            [(&root.join("sub/new.txt"), true), (&root.join("-x"), true)]
        );
        assert!(!root.join("sub/new.txt").exists());
    }

    #[test]
    fn se4_dropped_paths_become_the_same_request_as_arguments() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::core::paths::canonicalize(dir.path()).unwrap();
        std::fs::write(root.join("-a.txt"), "a").unwrap();
        std::fs::create_dir(root.join("sub")).unwrap();
        let request = from_dropped(vec![root.join("sub"), root.join("-a.txt")]);
        assert_eq!(request.folder, Some(root.join("sub")));
        assert_eq!(request.files.len(), 1);
        assert_eq!(request.files[0].path, root.join("-a.txt"));
        assert!(from_dropped(Vec::new()).is_empty());
    }
}
