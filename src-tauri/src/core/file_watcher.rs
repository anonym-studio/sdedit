use super::paths::canonicalize;
use crate::workspaces::Workspaces;
use notify::{event::ModifyKind, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager};

/// 最初の変更から、まとめて送るまでの時間（FW1）
const BATCH_WINDOW: Duration = Duration::from_millis(150);
/// これより多くのパスが変わった場合は、全体の読み直しの1件にする
const BATCH_LIMIT: usize = 500;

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

/// 監視の通知1件を、アプリが扱う内容にしたもの
#[derive(Debug, Default)]
struct Change {
    kind: Option<&'static str>,
    paths: Vec<PathBuf>,
    git: bool,
    rescan: bool,
    /// 作成、削除、名前の変更。ファイル名の索引を作り直す
    structural: bool,
}

/// 集めている間の変更
#[derive(Default)]
struct Batch {
    paths: BTreeSet<PathBuf>,
    created: bool,
    removed_only: bool,
    modified: bool,
    git: bool,
    rescan: bool,
}

impl Batch {
    fn add(&mut self, change: Change) {
        self.git |= change.git;
        self.rescan |= change.rescan;
        if change.paths.is_empty() {
            return;
        }
        match change.kind {
            Some("create") => self.created = true,
            Some("remove") => self.removed_only = true,
            _ => self.modified = true,
        }
        if !self.rescan {
            self.paths.extend(change.paths);
            self.rescan = self.paths.len() > BATCH_LIMIT;
        }
    }

    fn files(&self, root: &Path) -> Option<FileChange> {
        let (kind, paths) = if self.rescan {
            ("rescan", vec![root.to_path_buf()])
        } else if self.paths.is_empty() {
            return None;
        } else {
            let kind = if self.created {
                "create"
            } else if self.removed_only && !self.modified {
                "remove"
            } else {
                "modify"
            };
            (kind, self.paths.iter().cloned().collect())
        };
        Some(FileChange {
            root: root.to_path_buf(),
            paths,
            kind,
        })
    }
}

/// 最初の変更を待ち、そこから `window` の間の変更をまとめる。後続の変更で待ち時間は延ばさない。
/// 送り手がなくなった場合は `None`
fn collect(changes: &Receiver<Change>, window: Duration) -> Option<Batch> {
    let mut batch = Batch::default();
    batch.add(changes.recv().ok()?);
    let deadline = Instant::now() + window;
    loop {
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            return Some(batch);
        };
        match changes.recv_timeout(remaining) {
            Ok(change) => batch.add(change),
            Err(RecvTimeoutError::Timeout) => return Some(batch),
            Err(RecvTimeoutError::Disconnected) => return Some(batch),
        }
    }
}

/// 通知を分類する。対象外の場合は `None`
fn describe(root: &Path, git_dirs: &[PathBuf], result: notify::Result<Event>) -> Option<Change> {
    let event = match result {
        Ok(event) if !event.need_rescan() => event,
        _ => {
            return Some(Change {
                git: true,
                rescan: true,
                ..Change::default()
            })
        }
    };
    let kind = match event.kind {
        EventKind::Create(_) => "create",
        EventKind::Remove(_) => "remove",
        EventKind::Modify(_) | EventKind::Any | EventKind::Other => "modify",
        EventKind::Access(_) => return None,
    };
    // 依存フォルダー自体は、作成、削除、名前の変更だけを伝える
    let structural = matches!(
        event.kind,
        EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_))
    );
    let mut change = Change {
        kind: Some(kind),
        structural,
        ..Change::default()
    };
    for path in event.paths {
        match classify_path(root, git_dirs, &path) {
            Some(ChangeCategory::Workspace)
                if structural || path.file_name().is_none_or(|name| name != "node_modules") =>
            {
                change.paths.push(path);
            }
            Some(ChangeCategory::Workspace) => {}
            Some(ChangeCategory::Git) => change.git = true,
            None => {}
        }
    }
    (change.git || !change.paths.is_empty()).then_some(change)
}

pub(crate) fn watch_workspace(
    app: tauri::AppHandle,
    window: String,
    root: &Path,
) -> Result<RecommendedWatcher, String> {
    let watched_root = root.to_path_buf();
    let git_dirs = resolve_git_dirs(root);
    let watched_git_dirs = git_dirs.clone();
    let (sender, receiver) = mpsc::channel::<Change>();
    let emitted_root = watched_root.clone();
    // 監視を終了すると送り手がなくなり、このスレッドも終了する
    std::thread::Builder::new()
        .name("fs-changes".into())
        .spawn(move || {
            while let Some(batch) = collect(&receiver, BATCH_WINDOW) {
                if let Some(files) = batch.files(&emitted_root) {
                    // 言語サーバーに、ディスクの変更を伝える（LS2）
                    if let Some(workspace) = app.state::<Workspaces>().get(&window) {
                        workspace.languages.files_changed(
                            &files.paths,
                            files.kind == "create",
                            files.kind == "rescan",
                        );
                    }
                    let _ = app.emit_to(window.as_str(), "fs:changed", files);
                }
                if batch.git {
                    let _ = app.emit_to(window.as_str(), "git:changed", &emitted_root);
                }
            }
        })
        .map_err(|error| error.to_string())?;
    let mut watcher = notify::recommended_watcher(move |result: notify::Result<Event>| {
        let Some(change) = describe(&watched_root, &watched_git_dirs, result) else {
            return;
        };
        if change.rescan || (change.structural && !change.paths.is_empty()) {
            super::files::invalidate_index(&watched_root);
        }
        let _ = sender.send(change);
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
        let mut components = relative.components().peekable();
        while let Some(component) = components.next() {
            match component.as_os_str().to_str() {
                Some(".git") => return false,
                // FW5: 配下は伝えず、フォルダー自体は伝える
                Some("node_modules") if components.peek().is_some() => return false,
                _ => {}
            }
        }
        true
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

    fn change(kind: &'static str, paths: &[String]) -> Change {
        Change {
            kind: Some(kind),
            paths: paths.iter().map(PathBuf::from).collect(),
            ..Change::default()
        }
    }

    #[test]
    fn fw1_merges_repeated_paths_into_one_change() {
        let (sender, receiver) = mpsc::channel();
        for _ in 0..20 {
            sender.send(change("modify", &["/w/a".into()])).unwrap();
        }
        sender.send(change("create", &["/w/b".into()])).unwrap();
        let batch = collect(&receiver, Duration::from_millis(20)).unwrap();
        let files = batch.files(Path::new("/w")).unwrap();
        assert_eq!(files.paths, [PathBuf::from("/w/a"), PathBuf::from("/w/b")]);
        assert_eq!(files.kind, "create");
        assert!(!batch.git);
    }

    #[test]
    fn fw1_replaces_a_large_batch_with_a_rescan() {
        let mut batch = Batch::default();
        for index in 0..=BATCH_LIMIT {
            batch.add(change("create", &[format!("/w/{index}")]));
        }
        let files = batch.files(Path::new("/w")).unwrap();
        assert_eq!(files.kind, "rescan");
        assert_eq!(files.paths, [PathBuf::from("/w")]);
    }

    #[test]
    fn fw1_does_not_wait_longer_while_changes_keep_arriving() {
        let (sender, receiver) = mpsc::channel();
        let writer = std::thread::spawn(move || {
            for index in 0..100 {
                if sender
                    .send(change("modify", &[format!("/w/{index}")]))
                    .is_err()
                {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        });
        let started = Instant::now();
        let batch = collect(&receiver, Duration::from_millis(50)).unwrap();
        assert!(started.elapsed() < Duration::from_millis(500));
        assert!(batch.paths.len() < 100);
        drop(receiver);
        writer.join().unwrap();
    }

    #[test]
    fn fw1_ends_when_the_watcher_is_dropped() {
        let (sender, receiver) = mpsc::channel::<Change>();
        drop(sender);
        assert!(collect(&receiver, Duration::from_millis(10)).is_none());
    }

    #[test]
    fn fw1_treats_a_rename_as_a_structural_change() {
        let root = Path::new("/w");
        let renamed = Event::new(EventKind::Modify(ModifyKind::Name(
            notify::event::RenameMode::Any,
        )))
        .add_path(root.join("src/new.ts"));
        assert!(describe(root, &[], Ok(renamed)).unwrap().structural);
        let written = Event::new(EventKind::Modify(ModifyKind::Any)).add_path(root.join("a"));
        assert!(!describe(root, &[], Ok(written)).unwrap().structural);
    }

    #[test]
    fn fw5_reports_the_dependency_folder_itself() {
        let root = Path::new("workspace");
        assert!(should_notify(root, &root.join("node_modules")));
        assert!(should_notify(root, &root.join("packages/a/node_modules")));
        assert!(!should_notify(root, &root.join("node_modules/pkg")));
        assert!(!should_notify(root, &root.join(".git")));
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
