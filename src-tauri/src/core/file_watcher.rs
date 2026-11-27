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

pub(crate) fn watch_workspace(
    app: tauri::AppHandle,
    root: &Path,
) -> Result<RecommendedWatcher, String> {
    let watched_root = root.to_path_buf();
    let mut watcher = notify::recommended_watcher(move |result: notify::Result<Event>| {
        let (kind, paths) = match result {
            Ok(event) if !event.need_rescan() => {
                let kind = match event.kind {
                    EventKind::Create(_) => "create",
                    EventKind::Remove(_) => "remove",
                    EventKind::Modify(_) | EventKind::Any | EventKind::Other => "modify",
                    EventKind::Access(_) => return,
                };
                let paths = event
                    .paths
                    .into_iter()
                    .filter(|path| should_notify(&watched_root, path))
                    .collect::<Vec<_>>();
                (kind, paths)
            }
            _ => ("rescan", vec![watched_root.clone()]),
        };
        if !paths.is_empty() {
            let _ = app.emit(
                "fs:changed",
                FileChange {
                    root: watched_root.clone(),
                    paths,
                    kind,
                },
            );
        }
    })
    .map_err(|error| error.to_string())?;
    watcher
        .watch(root, RecursiveMode::Recursive)
        .map_err(|error| error.to_string())?;
    Ok(watcher)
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
}
