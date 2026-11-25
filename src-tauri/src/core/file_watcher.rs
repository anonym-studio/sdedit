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
        let Ok(event) = result else { return };
        let kind = match event.kind {
            EventKind::Create(_) => "create",
            EventKind::Remove(_) => "remove",
            EventKind::Modify(_) | EventKind::Any | EventKind::Other => "modify",
            EventKind::Access(_) => return,
        };
        let paths = event
            .paths
            .into_iter()
            .filter(|path| {
                path.strip_prefix(&watched_root).is_ok_and(|relative| {
                    !relative
                        .components()
                        .any(|component| component.as_os_str() == ".git")
                })
            })
            .collect::<Vec<_>>();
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
