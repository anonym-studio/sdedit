//! 対応する言語と、サーバーの検出（LS1、LS2）

use crate::paths::canonicalize;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Rust,
    Python,
    /// TypeScript と JavaScript（TypeScript 7 の `tsc --lsp`）
    TypeScript,
}

impl Language {
    pub const ALL: [Self; 3] = [Self::Rust, Self::Python, Self::TypeScript];

    pub fn of(path: &Path) -> Option<Self> {
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "rs" => Some(Self::Rust),
            "py" | "pyi" => Some(Self::Python),
            "ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs" => Some(Self::TypeScript),
            _ => None,
        }
    }

    /// サーバーに伝える、ファイルごとの言語の ID
    pub(super) fn id(self, path: &Path) -> &'static str {
        let extension = path
            .extension()
            .and_then(OsStr::to_str)
            .unwrap_or_default()
            .to_ascii_lowercase();
        match (self, extension.as_str()) {
            (Self::Rust, _) => "rust",
            (Self::Python, _) => "python",
            (Self::TypeScript, "tsx") => "typescriptreact",
            (Self::TypeScript, "jsx") => "javascriptreact",
            (Self::TypeScript, "js" | "mjs" | "cjs") => "javascript",
            (Self::TypeScript, _) => "typescript",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Rust => "Rust",
            Self::Python => "Python",
            Self::TypeScript => "TypeScript",
        }
    }

    /// 変更をサーバーに伝えるファイル
    pub(super) fn watches(self, path: &Path) -> bool {
        if Self::of(path) == Some(self) {
            return true;
        }
        let name = path.file_name().and_then(OsStr::to_str).unwrap_or_default();
        match self {
            Self::Rust => ["Cargo.toml", "Cargo.lock", "rust-project.json"].contains(&name),
            Self::Python => ["pyrightconfig.json", "pyproject.toml"].contains(&name),
            Self::TypeScript => ["tsconfig.json", "jsconfig.json", "package.json"].contains(&name),
        }
    }

    /// 検出する名前。前にあるものを優先する
    fn programs(self) -> &'static [&'static str] {
        match self {
            Self::Rust => &["rust-analyzer"],
            // 計測の結果から Pyright を優先する（`docs/test_results/2026-12-24_macOS.md`）
            Self::Python => &["pyright-langserver", "basedpyright-langserver"],
            Self::TypeScript => &["tsc"],
        }
    }

    pub(super) fn arguments(self) -> &'static [&'static str] {
        match self {
            Self::Rust => &[],
            Self::Python => &["--stdio"],
            Self::TypeScript => &["--lsp", "--stdio"],
        }
    }

    /// サーバーが求めた設定の値。`section` が空の場合は初期化の設定
    pub(super) fn configuration(self, section: &str) -> Value {
        match (self, section) {
            // cargo の検査は、ファイルの変更をまとめてからアプリが始める。
            // 出力先を分けて、端末で動く cargo のロックを待たせない
            (Self::Rust, "" | "rust-analyzer") => {
                json!({"cargo": {"targetDir": true}, "checkOnSave": false})
            }
            (Self::Python, "basedpyright.analysis") => json!({"typeCheckingMode": "standard"}),
            (Self::Python, "basedpyright") => {
                json!({"analysis": {"typeCheckingMode": "standard"}})
            }
            _ => Value::Null,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Missing {
    NotFound,
    /// 見つかったが起動できない（rustup の中継だけがある場合など）
    NotRunnable(PathBuf),
}

/// サーバーの実行ファイルを探す。`configured` が空でなければ、それだけを使う。
/// フォルダーの中にあるものは、設定で指定された場合だけ使う
pub fn detect(
    language: Language,
    configured: &str,
    search_path: Option<&OsStr>,
    home: Option<&Path>,
    root: &Path,
) -> Result<PathBuf, Missing> {
    find_program(
        language.programs(),
        configured,
        search_path,
        home,
        &[root.to_path_buf()],
        |path| match language {
            Language::Rust => version(path).is_some(),
            // `--lsp` は、版 7 以降にある
            Language::TypeScript => version(path).is_some_and(|text| {
                text.split_whitespace()
                    .last()
                    .and_then(|version| version.split('.').next()?.parse::<u32>().ok())
                    .is_some_and(|major| major >= 7)
            }),
            Language::Python => true,
        },
    )
}

/// 開いているフォルダー（`roots`）の外から、実行ファイルを探す。使用量の取得（US3）でも使う
pub fn find_program(
    names: &[&str],
    configured: &str,
    search_path: Option<&OsStr>,
    home: Option<&Path>,
    roots: &[PathBuf],
    accept: impl Fn(&Path) -> bool,
) -> Result<PathBuf, Missing> {
    if !configured.is_empty() {
        let path = PathBuf::from(configured);
        return if path.is_absolute() && is_program(&path) {
            Ok(path)
        } else {
            Err(Missing::NotRunnable(path))
        };
    }
    let mut dirs: Vec<PathBuf> = search_path
        .into_iter()
        .flat_map(std::env::split_paths)
        .collect();
    if let Some(home) = home {
        dirs.extend([".cargo/bin", ".local/bin"].map(|dir| home.join(dir)));
    }
    // 同じフォルダーを別の名前（シンボリックリンクなど）で指していても、除けるようにする
    let real_roots: Vec<PathBuf> = roots
        .iter()
        .map(|root| canonicalize(root).unwrap_or_else(|_| root.clone()))
        .collect();
    let in_project = |path: &Path| {
        roots.iter().any(|root| path.starts_with(root))
            || canonicalize(path)
                .is_ok_and(|path| real_roots.iter().any(|root| path.starts_with(root)))
    };
    let mut broken = None;
    for name in names {
        for dir in &dirs {
            if !dir.is_absolute() || in_project(dir) {
                continue;
            }
            for file in file_names(name) {
                let path = dir.join(file);
                if !is_program(&path) || in_project(&path) {
                    continue;
                }
                if accept(&path) {
                    return Ok(path);
                }
                broken.get_or_insert(path);
            }
        }
    }
    Err(broken.map_or(Missing::NotFound, Missing::NotRunnable))
}

fn file_names(name: &str) -> Vec<String> {
    if cfg!(windows) {
        vec![format!("{name}.exe"), format!("{name}.cmd")]
    } else {
        vec![name.to_owned()]
    }
}

fn is_program(path: &Path) -> bool {
    let Ok(metadata) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    metadata.is_file()
}

/// rustup の中継は、本体が入っていなくても存在するため、実行して確かめる。
/// 開いているフォルダーの `rust-toolchain.toml` を読まないように、別の場所で実行する
fn version(program: &Path) -> Option<String> {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let Ok(mut child) = command
        .arg("--version")
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return None;
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut text = String::new();
                // 版の表示は短く、パイプに収まる
                std::io::Read::read_to_string(&mut child.stdout.take()?, &mut text).ok()?;
                return status.success().then_some(text);
            }
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    fn program(dir: &Path, name: &str, body: &str) -> PathBuf {
        fs::create_dir_all(dir).unwrap();
        let path = dir.join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[test]
    fn ls2_skips_a_proxy_without_the_component() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("project");
        let proxy = program(
            &base.path().join("home/.cargo/bin"),
            "rust-analyzer",
            "exit 1",
        );
        let home = base.path().join("home");
        assert_eq!(
            detect(Language::Rust, "", None, Some(&home), &root),
            Err(Missing::NotRunnable(proxy))
        );
        let real = program(&base.path().join("bin"), "rust-analyzer", "exit 0");
        let path = base.path().join("bin").into_os_string();
        assert_eq!(
            detect(Language::Rust, "", Some(&path), Some(&home), &root),
            Ok(real)
        );
    }

    #[test]
    fn ls2_does_not_pick_up_a_program_from_the_project() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("project");
        let inside = program(&root.join("bin"), "pyright-langserver", "exit 0");
        let path = root.join("bin").into_os_string();
        assert_eq!(
            detect(Language::Python, "", Some(&path), None, &root),
            Err(Missing::NotFound)
        );
        // 設定で指定した場合は使う
        assert_eq!(
            detect(
                Language::Python,
                inside.to_str().unwrap(),
                None,
                None,
                &root
            ),
            Ok(inside)
        );
        assert!(detect(Language::Python, "bin/pyright", None, None, &root).is_err());
    }

    #[test]
    fn ls2_does_not_run_a_project_program_reached_through_a_link() {
        let base = tempfile::tempdir().unwrap();
        let top = crate::paths::canonicalize(base.path()).unwrap();
        let root = top.join("project");
        let ran = top.join("ran");
        let inside = program(
            &root.join("bin"),
            "rust-analyzer",
            &format!("touch '{}'", ran.display()),
        );
        std::os::unix::fs::symlink(&root, top.join("link")).unwrap();
        fs::create_dir(top.join("tools")).unwrap();
        std::os::unix::fs::symlink(&inside, top.join("tools/rust-analyzer")).unwrap();
        // フォルダーを別の名前で指す場合と、外側のリンクがフォルダーの中を指す場合
        for dir in ["link/bin", "tools"] {
            let path = top.join(dir).into_os_string();
            assert_eq!(
                detect(Language::Rust, "", Some(&path), None, &root),
                Err(Missing::NotFound),
                "{dir}"
            );
            assert!(!ran.exists(), "{dir}");
        }
    }

    #[test]
    fn ls2_prefers_pyright_over_basedpyright() {
        let base = tempfile::tempdir().unwrap();
        let based = program(&base.path().join("a"), "basedpyright-langserver", "exit 0");
        let root = base.path().join("project");
        let path = std::env::join_paths([base.path().join("a"), base.path().join("b")]).unwrap();
        assert_eq!(
            detect(Language::Python, "", Some(&path), None, &root),
            Ok(based)
        );
        let pyright = program(&base.path().join("b"), "pyright-langserver", "exit 0");
        assert_eq!(
            detect(Language::Python, "", Some(&path), None, &root),
            Ok(pyright)
        );
    }
}
