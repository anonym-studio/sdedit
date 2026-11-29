use crate::core::paths::canonicalize;
use serde::Serialize;
use std::{
    collections::{BTreeSet, HashSet},
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

const MAX_FILE_BYTES: u64 = 1024 * 1024;
// 依存パッケージの単一型定義ファイル（例: lucide-react 約 2.5 MiB）を読み込めるよう 4 MiB まで許可する
const MAX_DEPENDENCY_TYPE_FILE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_PROJECT_BYTES: usize = 16 * 1024 * 1024;
const MAX_DEPENDENCY_BYTES: usize = 32 * 1024 * 1024;
const MAX_FILES: usize = 4_000;
const MAX_DEPENDENCY_FILES: usize = 8_000;

#[derive(Serialize)]
pub(crate) struct ProjectFile {
    path: String,
    content: String,
}

#[derive(Serialize)]
pub(crate) struct LanguageProject {
    files: Vec<ProjectFile>,
    truncated: bool,
}

fn configuration(name: &str) -> bool {
    matches!(name, "tsconfig.json" | "jsconfig.json" | "package.json")
        || (name.starts_with("tsconfig.") && name.ends_with(".json"))
}

fn is_declaration_file(name: &str) -> bool {
    name.ends_with(".d.ts") || name.ends_with(".d.mts") || name.ends_with(".d.cts")
}

fn read_source(
    root: &Path,
    candidate: &Path,
    max_bytes: u64,
    truncated: &mut bool,
) -> Option<ProjectFile> {
    let canonical = canonicalize(candidate).ok()?;
    if !canonical.starts_with(root) || !fs::metadata(&canonical).ok()?.is_file() {
        return None;
    }
    let relative = candidate.strip_prefix(root).ok()?.to_str()?;
    let file = File::open(canonical).ok()?;
    let mut bytes = Vec::new();
    file.take(max_bytes + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > max_bytes {
        *truncated = true;
        return None;
    }
    let content = String::from_utf8(bytes).ok()?;
    let path = if cfg!(windows) {
        relative.replace('\\', "/")
    } else {
        relative.to_owned()
    };
    Some(ProjectFile { path, content })
}

pub(crate) fn snapshot(root: &Path) -> LanguageProject {
    let mut project = LanguageProject {
        files: Vec::new(),
        truncated: false,
    };
    let mut total = 0;
    let mut dependency_roots = BTreeSet::from([root.join("node_modules")]);
    for entry in ignore::WalkBuilder::new(root)
        .require_git(false)
        .filter_entry(|entry| entry.file_name() != "node_modules")
        .build()
        .flatten()
    {
        if !entry.file_type().is_some_and(|kind| kind.is_file()) {
            continue;
        }
        let Some(name) = entry.file_name().to_str() else {
            continue;
        };
        let extension = entry
            .path()
            .extension()
            .and_then(|extension| extension.to_str());
        if !matches!(
            extension,
            Some("ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs")
        ) && !configuration(name)
        {
            continue;
        }
        let Some(file) = read_source(root, entry.path(), MAX_FILE_BYTES, &mut project.truncated)
        else {
            continue;
        };
        if project.files.len() == MAX_FILES || total + file.content.len() > MAX_PROJECT_BYTES {
            project.truncated = true;
            break;
        }
        total += file.content.len();
        for parent in entry
            .path()
            .ancestors()
            .skip(1)
            .take_while(|path| path.starts_with(root))
        {
            let modules = parent.join("node_modules");
            if modules.is_dir() {
                dependency_roots.insert(modules);
            }
        }
        project.files.push(file);
    }
    read_dependencies(root, dependency_roots, &mut project);
    project
}

fn read_dependencies(root: &Path, roots: BTreeSet<PathBuf>, project: &mut LanguageProject) {
    let mut total = 0;
    let mut seen = HashSet::new();
    for directory in roots {
        if !canonicalize(&directory).is_ok_and(|path| path.starts_with(root) && path.is_dir()) {
            continue;
        }
        let root_path = root.to_path_buf();
        for entry in ignore::WalkBuilder::new(&directory)
            .standard_filters(false)
            .follow_links(true)
            .filter_entry(move |entry| {
                !matches!(entry.file_name().to_str(), Some(".bin" | ".git" | ".cache"))
                    && canonicalize(entry.path()).is_ok_and(|path| path.starts_with(&root_path))
            })
            .build()
            .flatten()
        {
            let Some(name) = entry.file_name().to_str() else {
                continue;
            };
            if !(configuration(name) || is_declaration_file(name))
                || !entry.file_type().is_some_and(|kind| kind.is_file())
                || !seen.insert(entry.path().to_path_buf())
            {
                continue;
            }
            let max_bytes = if is_declaration_file(name) {
                MAX_DEPENDENCY_TYPE_FILE_BYTES
            } else {
                MAX_FILE_BYTES
            };
            let Some(file) = read_source(root, entry.path(), max_bytes, &mut project.truncated)
            else {
                continue;
            };
            if seen.len() > MAX_DEPENDENCY_FILES
                || total + file.content.len() > MAX_DEPENDENCY_BYTES
            {
                project.truncated = true;
                return;
            }
            total += file.content.len();
            project.files.push(file);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshots_project_and_dependency_types_but_skips_ignored_sources_and_dependency_code() {
        let directory = tempfile::tempdir().unwrap();
        let root = canonicalize(directory.path()).unwrap();
        fs::create_dir_all(root.join("node_modules/pkg")).unwrap();
        fs::write(root.join(".gitignore"), "generated.ts\nnode_modules\n").unwrap();
        for file in [
            "main.ts",
            "main.jsx",
            "tsconfig.build.json",
            "package.json",
            "generated.ts",
            "node_modules/pkg/package.json",
            "node_modules/pkg/index.d.ts",
            "node_modules/pkg/index.js",
        ] {
            fs::write(root.join(file), "").unwrap();
        }
        #[cfg(unix)]
        {
            let outside = tempfile::tempdir().unwrap();
            fs::write(outside.path().join("not-readable.d.ts"), "outside").unwrap();
            std::os::unix::fs::symlink(outside.path(), root.join("node_modules/outside")).unwrap();
            let result = snapshot(&root);
            assert!(!result
                .files
                .iter()
                .any(|file| file.path.contains("outside")));
        }
        let result = snapshot(&root);
        let mut paths: Vec<_> = result.files.iter().map(|file| file.path.as_str()).collect();
        paths.sort_unstable();
        assert_eq!(
            paths,
            [
                "main.jsx",
                "main.ts",
                "node_modules/pkg/index.d.ts",
                "node_modules/pkg/package.json",
                "package.json",
                "tsconfig.build.json"
            ]
        );
        assert!(!result.truncated);
    }

    #[test]
    fn loads_dependency_declaration_files_over_one_mib_up_to_four_mib() {
        let directory = tempfile::tempdir().unwrap();
        let root = canonicalize(directory.path()).unwrap();
        fs::create_dir_all(root.join("node_modules/large-pkg")).unwrap();
        fs::write(root.join("main.ts"), "export const x = 1;\n").unwrap();
        // 1 MiB を超えるが 4 MiB 以下の型定義は読み込まれる
        let large_dts = format!("export declare const a: string;\n{}", " ".repeat(1_500_000));
        fs::write(root.join("node_modules/large-pkg/index.d.ts"), &large_dts).unwrap();

        let result = snapshot(&root);
        assert!(result
            .files
            .iter()
            .any(|file| file.path == "node_modules/large-pkg/index.d.ts"));
        assert!(!result.truncated);

        // 4 MiB を超える型定義はスキップされ truncated になる
        let oversized_dts = " ".repeat((MAX_DEPENDENCY_TYPE_FILE_BYTES as usize) + 1);
        fs::write(
            root.join("node_modules/large-pkg/oversized.d.ts"),
            &oversized_dts,
        )
        .unwrap();
        let result = snapshot(&root);
        assert!(!result
            .files
            .iter()
            .any(|file| file.path == "node_modules/large-pkg/oversized.d.ts"));
        assert!(result.truncated);
    }
}
