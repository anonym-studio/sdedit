use super::paths::canonicalize;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::Emitter;

#[derive(Clone, Serialize)]
struct FileChange {
    root: PathBuf,
    paths: Vec<PathBuf>,
    kind: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChangeCategory {
    Workspace,
    Git,
}

pub(crate) fn watch_workspace(
    app: tauri::AppHandle,
    root: &Path,
) -> Result<RecommendedWatcher, String> {
    let watched_root = root.to_path_buf();
    let git_dirs = resolve_git_dirs(root);
    let watched_git_dirs = git_dirs.clone();
    let mut watcher = notify::recommended_watcher(move |result: notify::Result<Event>| {
        let (kind, paths, git_changed) = match result {
            Ok(event) if !event.need_rescan() => {
                let kind = match event.kind {
                    EventKind::Create(_) => "create",
                    EventKind::Remove(_) => "remove",
                    EventKind::Modify(_) | EventKind::Any | EventKind::Other => "modify",
                    EventKind::Access(_) => return,
                };
                let mut workspace_paths = Vec::new();
                let mut git_changed = false;
                for path in event.paths {
                    match classify_path(&watched_root, &watched_git_dirs, &path) {
                        Some(ChangeCategory::Workspace) => workspace_paths.push(path),
                        Some(ChangeCategory::Git) => git_changed = true,
                        None => {}
                    }
                }
                (kind, workspace_paths, git_changed)
            }
            _ => ("rescan", vec![watched_root.clone()], true),
        };
        if !paths.is_empty() {
            if matches!(kind, "create" | "remove" | "rescan") {
                super::files::invalidate_index(&watched_root);
            }
            let _ = app.emit(
                "fs:changed",
                FileChange {
                    root: watched_root.clone(),
                    paths,
                    kind,
                },
            );
        }
        if git_changed {
            let _ = app.emit("git:changed", &watched_root);
        }
    })
    .map_err(|error| error.to_string())?;
    watcher
        .watch(root, RecursiveMode::Recursive)
        .map_err(|error| error.to_string())?;
    for dir in &git_dirs {
        if !dir.starts_with(root) && dir.is_dir() {
            let _ = watcher.watch(dir, RecursiveMode::Recursive);
        }
    }
    Ok(watcher)
}

fn resolve_git_dirs(root: &Path) -> Vec<PathBuf> {
    let mut current = Some(root);
    while let Some(directory) = current {
        let dot_git = directory.join(".git");
        if dot_git.is_dir() {
            let resolved = canonicalize(&dot_git).unwrap_or(dot_git);
            return vec![resolved];
        }
        if dot_git.is_file() {
            if let Ok(content) = std::fs::read_to_string(&dot_git) {
                if let Some(raw) = content
                    .lines()
                    .find_map(|line| line.trim().strip_prefix("gitdir:"))
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                {
                    let candidate = Path::new(raw);
                    let git_dir = if candidate.is_absolute() {
                        candidate.to_path_buf()
                    } else {
                        directory.join(candidate)
                    };
                    let git_dir = canonicalize(&git_dir).unwrap_or(git_dir);
                    let mut dirs = vec![git_dir.clone()];
                    if let Ok(common_raw) = std::fs::read_to_string(git_dir.join("commondir")) {
                        let trimmed = common_raw.trim();
                        if !trimmed.is_empty() {
                            let common_candidate = Path::new(trimmed);
                            let common_dir = if common_candidate.is_absolute() {
                                common_candidate.to_path_buf()
                            } else {
                                git_dir.join(common_candidate)
                            };
                            let common_dir = canonicalize(&common_dir).unwrap_or(common_dir);
                            if !dirs.contains(&common_dir) {
                                dirs.push(common_dir);
                            }
                        }
                    }
                    return dirs;
                }
            }
            return Vec::new();
        }
        current = directory.parent();
    }
    Vec::new()
}

fn is_git_state_path(relative: &Path) -> bool {
    matches!(
        relative
            .components()
            .next()
            .and_then(|c| c.as_os_str().to_str()),
        Some(
            "HEAD"
                | "index"
                | "packed-refs"
                | "refs"
                | "MERGE_HEAD"
                | "REBASE_HEAD"
                | "CHERRY_PICK_HEAD"
                | "REVERT_HEAD"
                | "ORIG_HEAD"
                | "FETCH_HEAD"
        )
    )
}

fn classify_path(root: &Path, git_dirs: &[PathBuf], path: &Path) -> Option<ChangeCategory> {
    for git_dir in git_dirs {
        if let Ok(relative) = path.strip_prefix(git_dir) {
            return is_git_state_path(relative).then_some(ChangeCategory::Git);
        }
    }
    should_notify(root, path).then_some(ChangeCategory::Workspace)
}

fn should_notify(root: &Path, path: &Path) -> bool {
    path.strip_prefix(root).is_ok_and(|relative| {
        !relative.components().any(|component| {
            matches!(
                component.as_os_str().to_str(),
                Some(".git" | "node_modules")
            )
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn omits_repository_metadata_and_dependency_descendants() {
        let root = Path::new("workspace");
        assert!(should_notify(root, &root.join("src/index.ts")));
        assert!(should_notify(
            root,
            &root.join(".github/workflows/check.yml")
        ));
        assert!(!should_notify(
            root,
            &root.join("packages/a/node_modules/pkg/index.js")
        ));
        assert!(!should_notify(root, &root.join(".git/index")));
        assert!(!should_notify(root, Path::new("other/file")));
    }

    #[test]
    fn classifies_git_state_changes_separately_from_git_objects() {
        let root = Path::new("workspace");
        let git_dirs = vec![root.join(".git")];
        assert_eq!(
            classify_path(root, &git_dirs, &root.join(".git/HEAD")),
            Some(ChangeCategory::Git)
        );
        assert_eq!(
            classify_path(root, &git_dirs, &root.join(".git/index")),
            Some(ChangeCategory::Git)
        );
        assert_eq!(
            classify_path(root, &git_dirs, &root.join(".git/refs/heads/main")),
            Some(ChangeCategory::Git)
        );
        assert_eq!(
            classify_path(root, &git_dirs, &root.join(".git/objects/ab/cdef")),
            None
        );
        assert_eq!(
            classify_path(root, &git_dirs, &root.join("src/main.rs")),
            Some(ChangeCategory::Workspace)
        );
    }

    #[test]
    fn resolves_linked_worktree_git_dir_and_commondir() {
        let temp = tempfile::tempdir().unwrap();
        let main_git = temp.path().join("repo/.git");
        let worktree_git = main_git.join("worktrees/feature");
        let worktree_root = temp.path().join("feature-wt");
        std::fs::create_dir_all(&worktree_git).unwrap();
        std::fs::create_dir_all(&worktree_root).unwrap();
        std::fs::write(worktree_git.join("commondir"), "../..\n").unwrap();
        std::fs::write(
            worktree_root.join(".git"),
            format!("gitdir: {}\n", worktree_git.display()),
        )
        .unwrap();

        let resolved = resolve_git_dirs(&worktree_root);
        let expected_wt = canonicalize(&worktree_git).unwrap();
        let expected_main = canonicalize(&main_git).unwrap();
        assert_eq!(resolved, vec![expected_wt.clone(), expected_main.clone()]);
        assert_eq!(
            classify_path(&worktree_root, &resolved, &expected_wt.join("index")),
            Some(ChangeCategory::Git)
        );
        assert_eq!(
            classify_path(
                &worktree_root,
                &resolved,
                &expected_main.join("refs/heads/main")
            ),
            Some(ChangeCategory::Git)
        );
    }
}
