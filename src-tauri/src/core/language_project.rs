use serde::Serialize;
use std::{fs::File, io::Read, path::Path};

const MAX_FILE_BYTES: u64 = 1024 * 1024;
const MAX_PROJECT_BYTES: usize = 16 * 1024 * 1024;
const MAX_FILES: usize = 4_000;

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

pub(crate) fn snapshot(root: &Path) -> LanguageProject {
    let mut project = LanguageProject {
        files: Vec::new(),
        truncated: false,
    };
    let mut total = 0;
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
        ) && !(name == "tsconfig.json"
            || name == "jsconfig.json"
            || name == "package.json"
            || (name.starts_with("tsconfig.") && name.ends_with(".json")))
        {
            continue;
        }
        let Ok(path) = entry.path().canonicalize() else {
            continue;
        };
        let Ok(relative) = path.strip_prefix(root) else {
            continue;
        };
        let Some(relative) = relative.to_str() else {
            continue;
        };
        let Ok(file) = File::open(&path) else {
            continue;
        };
        let mut bytes = Vec::new();
        if file
            .take(MAX_FILE_BYTES + 1)
            .read_to_end(&mut bytes)
            .is_err()
        {
            continue;
        }
        if bytes.len() as u64 > MAX_FILE_BYTES {
            project.truncated = true;
            continue;
        }
        if project.files.len() == MAX_FILES || total + bytes.len() > MAX_PROJECT_BYTES {
            project.truncated = true;
            break;
        }
        let Ok(content) = String::from_utf8(bytes) else {
            continue;
        };
        total += content.len();
        let path = if cfg!(windows) {
            relative.replace('\\', "/")
        } else {
            relative.to_owned()
        };
        project.files.push(ProjectFile { path, content });
    }
    project
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn snapshots_project_sources_and_config_without_ignored_or_dependency_files() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        fs::create_dir(root.join("node_modules")).unwrap();
        fs::write(root.join(".gitignore"), "generated.ts\n").unwrap();
        for file in [
            "main.ts",
            "main.jsx",
            "tsconfig.build.json",
            "package.json",
            "generated.ts",
            "node_modules/dependency.d.ts",
            "README.md",
        ] {
            fs::write(root.join(file), "").unwrap();
        }
        let result = snapshot(&root);
        let mut paths: Vec<_> = result.files.iter().map(|file| file.path.as_str()).collect();
        paths.sort_unstable();
        assert_eq!(
            paths,
            ["main.jsx", "main.ts", "package.json", "tsconfig.build.json"]
        );
        assert!(!result.truncated);
    }
}
