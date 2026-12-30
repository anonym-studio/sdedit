use crate::paths::canonicalize;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, Permissions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const MAX_BYTES: u64 = 1024 * 1024;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileContent {
    pub content: String,
    pub revision: String,
    pub read_only: bool,
    total_bytes: u64,
    truncated: bool,
}

#[derive(Serialize)]
pub struct SavedFile {
    pub revision: String,
}

fn io_error(error: io::Error) -> String {
    match error.kind() {
        io::ErrorKind::NotFound => "not_found".into(),
        _ => error.to_string(),
    }
}

fn within_root(root: &Path, path: PathBuf) -> Result<PathBuf, String> {
    if path.starts_with(root) {
        Ok(path)
    } else {
        Err("Path is outside the workspace.".into())
    }
}

pub fn resolve(root: &Path, path: &Path) -> Result<PathBuf, String> {
    within_root(root, canonicalize(path).map_err(io_error)?)
}

/// Explorer の1件。
pub struct DirEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_directory: bool,
}

/// フォルダーの中身を、フォルダーが先で名前の順に返す。`.git`、シンボリックリンク、
/// 文字列にできない名前は含めない。
pub fn read_dir(root: &Path, path: &Path, show_hidden: bool) -> Result<Vec<DirEntry>, String> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(resolve(root, path)?).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let name = entry.file_name();
        let kind = entry.file_type().map_err(|error| error.to_string())?;
        if name == ".git"
            || kind.is_symlink()
            || (!show_hidden && name.to_string_lossy().starts_with('.'))
        {
            continue;
        }
        let Ok(name) = name.into_string() else {
            continue;
        };
        entries.push(DirEntry {
            name,
            path: entry.path(),
            is_directory: kind.is_dir(),
        });
    }
    entries.sort_by(|a, b| {
        b.is_directory
            .cmp(&a.is_directory)
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(entries)
}

fn validate_content(content: &str) -> Result<(), String> {
    if content.len() as u64 > MAX_BYTES {
        return Err("This file exceeds the 1 MiB text limit.".into());
    }
    if content.contains('\0') {
        return Err("This file is not supported as text.".into());
    }
    Ok(())
}

fn revision(content: &str) -> String {
    format!("{:x}", Sha256::digest(content.as_bytes()))
}

fn read_text(path: &Path) -> Result<(FileContent, Permissions), String> {
    let metadata = fs::metadata(path).map_err(io_error)?;
    if !metadata.is_file() {
        return Err("Select a regular file.".into());
    }
    let total_bytes = metadata.len();

    let mut bytes = Vec::new();
    File::open(path)
        .map_err(io_error)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(io_error)?;

    // NV-05: 1 MiB を超える UTF-8 ファイルは先頭 1 MiB の文字境界まで読み取り専用で返す
    let truncated = bytes.len() as u64 > MAX_BYTES;
    if truncated {
        bytes.truncate(MAX_BYTES as usize);
        if bytes.contains(&0) {
            return Err("This file is not supported as text.".into());
        }
        let valid_len = match std::str::from_utf8(&bytes) {
            Ok(_) => bytes.len(),
            Err(error) if error.error_len().is_none() => error.valid_up_to(),
            Err(_) => return Err("Only UTF-8 text files are supported.".into()),
        };
        bytes.truncate(valid_len);
    }
    let content = String::from_utf8(bytes).map_err(|_| "Only UTF-8 text files are supported.")?;
    if !truncated {
        validate_content(&content)?;
    }

    let revision = revision(&content);
    Ok((
        FileContent {
            content,
            revision,
            read_only: truncated,
            total_bytes,
            truncated,
        },
        metadata.permissions(),
    ))
}

pub fn read(root: &Path, path: &Path) -> Result<FileContent, String> {
    read_text(&resolve(root, path)?).map(|(file, _)| file)
}

/// 保存を許可していないファイル（LS3）
pub fn read_only(root: &Path, path: &Path) -> Result<FileContent, String> {
    read(root, path).map(|file| FileContent {
        read_only: true,
        ..file
    })
}

fn existing_file(
    root: &Path,
    path: &Path,
    expected_revision: &str,
) -> Result<(PathBuf, Permissions), String> {
    let resolved = resolve(root, path).map_err(|error| {
        if error == "not_found" {
            "conflict".into()
        } else {
            error
        }
    })?;
    match read_text(&resolved) {
        Ok((file, permissions)) if !file.read_only && file.revision == expected_revision => {
            Ok((resolved, permissions))
        }
        _ => Err("conflict".into()),
    }
}

fn resolve_new(root: &Path, path: &Path) -> Result<PathBuf, String> {
    let parent = path.parent().ok_or("Select a file path.")?;
    let name = path.file_name().ok_or("Select a file path.")?;
    Ok(resolve(root, parent)?.join(name))
}

pub fn create_directory(root: &Path, path: &Path) -> Result<(), String> {
    fs::create_dir(resolve_new(root, path)?).map_err(io_error)
}

pub fn mutation_target(root: &Path, path: &Path) -> Result<PathBuf, String> {
    let target = resolve_new(root, path)?;
    let metadata = fs::symlink_metadata(&target).map_err(io_error)?;
    if metadata.file_type().is_symlink() {
        return Err("Symbolic links cannot be renamed or removed from Explorer.".into());
    }
    Ok(target)
}

pub fn rename(root: &Path, from: &Path, to: &Path) -> Result<(), String> {
    let from = mutation_target(root, from)?;
    let to = resolve_new(root, to)?;
    if from.is_dir() && (to == from || to.starts_with(&from)) {
        return Err("Cannot move a folder into itself.".into());
    }
    rename_without_replace(&from, &to).map_err(|error| {
        if error.kind() == io::ErrorKind::AlreadyExists {
            "conflict".into()
        } else {
            io_error(error)
        }
    })?;
    invalidate_index(root);
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageFile {
    mime: &'static str,
    data_url: String,
    bytes: u64,
}

const MAX_IMAGE_BYTES: u64 = 10 * 1024 * 1024;

fn image_mime(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "bmp" => Some("image/bmp"),
        "ico" => Some("image/x-icon"),
        "avif" => Some("image/avif"),
        "svg" => Some("image/svg+xml"),
        _ => None,
    }
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut output = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        output.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        output.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        output.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        output.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    output
}

// ワークスペース内の画像ファイルを検証し、最大 10 MiB まで Data URL として返す（NV-07）
pub fn read_image(root: &Path, path: &Path) -> Result<ImageFile, String> {
    let target = resolve(root, path)?;
    let mime = image_mime(&target).ok_or_else(|| "unsupported_file_type".to_owned())?;
    let metadata = fs::metadata(&target).map_err(io_error)?;
    if !metadata.is_file() {
        return Err("Select a regular file inside the workspace.".into());
    }
    if metadata.len() > MAX_IMAGE_BYTES {
        return Err("file_too_large".into());
    }
    let bytes = fs::read(&target).map_err(io_error)?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err("file_too_large".into());
    }
    let data_url = format!("data:{mime};base64,{}", encode_base64(&bytes));
    Ok(ImageFile {
        mime,
        data_url,
        bytes: bytes.len() as u64,
    })
}

// NV-12: ワークスペース内のファイル・ディレクトリを OS のごみ箱へ移動する
pub fn move_to_trash(root: &Path, path: &Path) -> Result<(), String> {
    let path = mutation_target(root, path)?;
    trash::delete(&path).map_err(|error| error.to_string())?;
    invalidate_index(root);
    Ok(())
}

pub fn remove(root: &Path, path: &Path) -> Result<(), String> {
    let path = mutation_target(root, path)?;
    let result = if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    };
    result.map_err(io_error)?;
    invalidate_index(root);
    Ok(())
}

// ワークスペース内のファイルまたはディレクトリを同階層へ重複しない名前で複製する（NV-01）
pub fn duplicate(root: &Path, path: &Path) -> Result<PathBuf, String> {
    let source = resolve(root, path)?;
    if source == root {
        return Err("Cannot duplicate the workspace root.".into());
    }
    let parent = source
        .parent()
        .ok_or_else(|| "Select a file or folder inside the workspace.".to_owned())?;
    let name = source
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| "Invalid file name.".to_owned())?;
    let (stem, extension) = if source.is_dir() {
        (name.to_owned(), None)
    } else if let Some(dot) = name.rfind('.').filter(|&idx| idx > 0) {
        (name[..dot].to_owned(), Some(&name[dot..]))
    } else {
        (name.to_owned(), None)
    };

    let mut destination = None;
    for index in 1..=999usize {
        let suffix = if index == 1 {
            " copy".to_owned()
        } else {
            format!(" copy {index}")
        };
        let candidate_name = match extension {
            Some(ext) => format!("{stem}{suffix}{ext}"),
            None => format!("{stem}{suffix}"),
        };
        let candidate = parent.join(candidate_name);
        if !candidate.exists() {
            destination = Some(candidate);
            break;
        }
    }
    let destination = destination.ok_or_else(|| "Could not choose a copy name.".to_owned())?;

    if source.is_dir() {
        let mut remaining = 1000usize;
        if let Err(error) = copy_dir_recursive(&source, &destination, &mut remaining) {
            // R3-8: 複製が途中で失敗した場合は作成途中のディレクトリを削除する
            let _ = fs::remove_dir_all(&destination);
            return Err(error);
        }
    } else {
        fs::copy(&source, &destination).map_err(io_error)?;
    }
    invalidate_index(root);
    Ok(destination)
}

/// E8: ワークスペース内のファイルまたはディレクトリを指定ディレクトリ配下へコピーする
pub fn copy_to_dir(root: &Path, source: &Path, target_dir: &Path) -> Result<PathBuf, String> {
    let source = resolve(root, source)?;
    if source == root {
        return Err("Cannot copy the workspace root.".into());
    }
    let target_dir = resolve(root, target_dir)?;
    if !target_dir.is_dir() {
        return Err("Select a destination folder inside the workspace.".into());
    }
    if source.is_dir() && (target_dir == source || target_dir.starts_with(&source)) {
        return Err("Cannot copy a folder into itself.".into());
    }
    let name = source
        .file_name()
        .and_then(|value| value.to_str())
        .ok_or_else(|| "Invalid file name.".to_owned())?;

    let direct = target_dir.join(name);
    let destination = if !direct.exists() {
        direct
    } else {
        let (stem, extension) = if source.is_dir() {
            (name.to_owned(), None)
        } else if let Some(dot) = name.rfind('.').filter(|&idx| idx > 0) {
            (name[..dot].to_owned(), Some(&name[dot..]))
        } else {
            (name.to_owned(), None)
        };
        let mut chosen = None;
        for index in 1..=999usize {
            let suffix = if index == 1 {
                " copy".to_owned()
            } else {
                format!(" copy {index}")
            };
            let candidate_name = match extension {
                Some(ext) => format!("{stem}{suffix}{ext}"),
                None => format!("{stem}{suffix}"),
            };
            let candidate = target_dir.join(candidate_name);
            if !candidate.exists() {
                chosen = Some(candidate);
                break;
            }
        }
        chosen.ok_or_else(|| "Could not choose a copy name.".to_owned())?
    };

    if source.is_dir() {
        let mut remaining = 1000usize;
        if let Err(error) = copy_dir_recursive(&source, &destination, &mut remaining) {
            let _ = fs::remove_dir_all(&destination);
            return Err(error);
        }
    } else {
        fs::copy(&source, &destination).map_err(io_error)?;
    }
    invalidate_index(root);
    Ok(destination)
}

fn copy_dir_recursive(
    source: &Path,
    destination: &Path,
    remaining: &mut usize,
) -> Result<(), String> {
    if *remaining == 0 {
        return Err("Directory is too large to duplicate.".into());
    }
    *remaining -= 1;
    fs::create_dir(destination).map_err(io_error)?;
    for entry in fs::read_dir(source).map_err(io_error)? {
        let entry = entry.map_err(io_error)?;
        let file_type = entry.file_type().map_err(io_error)?;
        if file_type.is_symlink() {
            continue;
        }
        let target = destination.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_recursive(&entry.path(), &target, remaining)?;
        } else if file_type.is_file() {
            if *remaining == 0 {
                return Err("Directory is too large to duplicate.".into());
            }
            *remaining -= 1;
            fs::copy(entry.path(), target).map_err(io_error)?;
        }
    }
    Ok(())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn rename_without_replace(from: &Path, to: &Path) -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let from = CString::new(from.as_os_str().as_bytes())?;
    let to = CString::new(to.as_os_str().as_bytes())?;
    // Both paths are nul-terminated and remain valid throughout the syscall.
    let result = unsafe {
        #[cfg(target_os = "macos")]
        let result = libc::renameatx_np(
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_EXCL,
        );
        #[cfg(target_os = "linux")]
        let result = libc::renameat2(
            libc::AT_FDCWD,
            from.as_ptr(),
            libc::AT_FDCWD,
            to.as_ptr(),
            libc::RENAME_NOREPLACE,
        );
        result
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(windows)]
fn rename_without_replace(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    let from: Vec<_> = from.as_os_str().encode_wide().chain([0]).collect();
    let to: Vec<_> = to.as_os_str().encode_wide().chain([0]).collect();
    if from[..from.len() - 1].contains(&0) || to[..to.len() - 1].contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // Zero flags makes an existing destination an error.
    if unsafe {
        windows_sys::Win32::Storage::FileSystem::MoveFileExW(from.as_ptr(), to.as_ptr(), 0)
    } != 0
    {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileMatch {
    pub name: String,
    pub path: PathBuf,
    pub relative_path: String,
}

/// `.gitignore` に従ってフォルダーの中をたどる設定
pub fn workspace_walk(root: &Path) -> ignore::WalkBuilder {
    let mut walk = ignore::WalkBuilder::new(root);
    walk.hidden(false).require_git(false);
    walk
}

pub fn visible_workspace_files(root: &Path) -> ignore::Walk {
    workspace_walk(root)
        .filter_entry(|entry| entry.depth() == 0 || entry.file_name() != ".git")
        .build()
}

struct IndexedFile {
    name: String,
    name_lower: String,
    path: PathBuf,
    relative_path: String,
    relative_lower: String,
}

type IndexMap =
    std::collections::HashMap<PathBuf, (std::time::Instant, std::sync::Arc<Vec<IndexedFile>>)>;

static FILE_INDEX_CACHE: std::sync::LazyLock<std::sync::Mutex<IndexMap>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashMap::new()));
const FILE_INDEX_TTL: std::time::Duration = std::time::Duration::from_secs(10);

pub fn invalidate_index(root: &Path) {
    if let Ok(mut cache) = FILE_INDEX_CACHE.lock() {
        cache.remove(root);
    }
}

fn indexed_files(root: &Path) -> std::sync::Arc<Vec<IndexedFile>> {
    if let Ok(cache) = FILE_INDEX_CACHE.lock() {
        if let Some((when, files)) = cache.get(root) {
            if when.elapsed() < FILE_INDEX_TTL {
                return std::sync::Arc::clone(files);
            }
        }
    }
    let mut files = Vec::new();
    for entry in visible_workspace_files(root).flatten() {
        if !entry.file_type().is_some_and(|kind| kind.is_file()) {
            continue;
        }
        let (Some(name), Some(relative_path)) = (
            entry.file_name().to_str(),
            entry.path().strip_prefix(root).ok().and_then(Path::to_str),
        ) else {
            continue;
        };
        files.push(IndexedFile {
            name: name.to_owned(),
            name_lower: name.to_lowercase(),
            path: entry.path().to_path_buf(),
            relative_path: relative_path.to_owned(),
            relative_lower: relative_path.to_lowercase(),
        });
    }
    let files = std::sync::Arc::new(files);
    if let Ok(mut cache) = FILE_INDEX_CACHE.lock() {
        cache.retain(|_, (when, _)| when.elapsed() < FILE_INDEX_TTL);
        if cache.len() >= 8 {
            if let Some(oldest) = cache
                .iter()
                .min_by_key(|(_, (when, _))| *when)
                .map(|(path, _)| path.clone())
            {
                cache.remove(&oldest);
            }
        }
        cache.insert(
            root.to_path_buf(),
            (std::time::Instant::now(), std::sync::Arc::clone(&files)),
        );
    }
    files
}

pub fn find(root: &Path, query: &str) -> Vec<FileMatch> {
    let query = query.to_lowercase();
    let files = indexed_files(root);
    let mut matches = Vec::new();
    for entry in files.iter() {
        let Some(position) = entry.relative_lower.find(&query) else {
            continue;
        };
        let rank = if query.is_empty() || entry.relative_lower == query || entry.name_lower == query
        {
            0
        } else if entry.name_lower.starts_with(&query) {
            1
        } else if entry.name_lower.contains(&query) {
            2
        } else {
            3
        };
        matches.push((
            (rank, position),
            FileMatch {
                name: entry.name.clone(),
                path: entry.path.clone(),
                relative_path: entry.relative_path.clone(),
            },
        ));
    }
    matches.sort_unstable_by(|(first_rank, first), (second_rank, second)| {
        first_rank
            .cmp(second_rank)
            .then_with(|| first.relative_path.cmp(&second.relative_path))
    });
    matches
        .into_iter()
        .take(100)
        .map(|(_, file)| file)
        .collect()
}

pub fn write(
    root: &Path,
    path: &Path,
    content: &str,
    expected_revision: Option<&str>,
) -> Result<SavedFile, String> {
    validate_content(content)?;
    let (target, permissions) = if let Some(expected) = expected_revision {
        let (target, permissions) = existing_file(root, path, expected)?;
        (target, Some(permissions))
    } else {
        (resolve_new(root, path)?, None)
    };

    let parent = target.parent().ok_or("Select a file path.")?;
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    if permissions.is_none() {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o666));
    }
    let mut temporary = builder.tempfile_in(parent).map_err(io_error)?;
    temporary.write_all(content.as_bytes()).map_err(io_error)?;
    if let Some(permissions) = permissions {
        temporary
            .as_file()
            .set_permissions(permissions)
            .map_err(io_error)?;
    }
    temporary.as_file().sync_all().map_err(io_error)?;

    if let Some(expected) = expected_revision {
        if existing_file(root, path, expected)?.0 != target {
            return Err("conflict".into());
        }
        temporary
            .persist(&target)
            .map_err(|error| io_error(error.error))?;
    } else {
        if resolve(root, path.parent().ok_or("Select a file path.")?)? != parent {
            return Err("conflict".into());
        }
        temporary.persist_noclobber(&target).map_err(|error| {
            if error.error.kind() == io::ErrorKind::AlreadyExists {
                "conflict".into()
            } else {
                io_error(error.error)
            }
        })?;
    }

    Ok(SavedFile {
        revision: revision(content),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rename_keeps_existing_destinations_and_remove_rejects_workspace_root() {
        let workspace = tempfile::tempdir().unwrap();
        let root = canonicalize(workspace.path()).unwrap();
        let from = root.join("from");
        let occupied = root.join("occupied");
        let renamed = root.join("renamed");
        fs::create_dir(&from).unwrap();
        fs::write(from.join("child.txt"), "source").unwrap();
        fs::create_dir(&occupied).unwrap();
        assert!(rename(&root, &from, &occupied).is_err());
        assert!(occupied.is_dir());
        assert!(from.join("child.txt").is_file());
        assert!(remove(&root, &root).is_err());
        assert!(rename(&root, &root, &renamed).is_err());
        rename(&root, &from, &renamed).unwrap();
        assert!(!from.exists());
        assert_eq!(
            fs::read_to_string(renamed.join("child.txt")).unwrap(),
            "source"
        );
        remove(&root, &renamed).unwrap();
        assert!(!renamed.exists());
        assert!(occupied.is_dir());
    }

    #[test]
    fn duplicate_copies_files_and_directories_with_unique_names() {
        let workspace = tempfile::tempdir().unwrap();
        let root = canonicalize(workspace.path()).unwrap();
        let file = root.join("note.md");
        fs::write(&file, "hello").unwrap();

        let copy1 = duplicate(&root, &file).unwrap();
        assert_eq!(copy1.file_name().unwrap(), "note copy.md");
        assert_eq!(fs::read_to_string(&copy1).unwrap(), "hello");

        let copy2 = duplicate(&root, &file).unwrap();
        assert_eq!(copy2.file_name().unwrap(), "note copy 2.md");

        let dir = root.join("folder");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("a.txt"), "nested").unwrap();
        let dir_copy = duplicate(&root, &dir).unwrap();
        assert_eq!(dir_copy.file_name().unwrap(), "folder copy");
        assert_eq!(
            fs::read_to_string(dir_copy.join("a.txt")).unwrap(),
            "nested"
        );
        assert!(duplicate(&root, &root).is_err());

        // R3-8: 上限を超える大きいディレクトリの複製が失敗しても不完全な複製が残らない
        let big = root.join("big");
        fs::create_dir(&big).unwrap();
        for index in 0..1005 {
            fs::write(big.join(format!("f{index}.txt")), "x").unwrap();
        }
        assert!(duplicate(&root, &big).is_err());
        assert!(!root.join("big copy").exists());
    }

    #[test]
    fn read_image_returns_data_url_and_rejects_unknown_extensions() {
        let workspace = tempfile::tempdir().unwrap();
        let root = canonicalize(workspace.path()).unwrap();
        let png = root.join("pixel.png");
        fs::write(&png, b"\x89PNG\r\n\x1a\n").unwrap();
        let image = read_image(&root, &png).unwrap();
        assert_eq!(image.mime, "image/png");
        assert_eq!(image.bytes, 8);
        assert!(image.data_url.starts_with("data:image/png;base64,"));

        let text = root.join("note.txt");
        fs::write(&text, "plain").unwrap();
        assert_eq!(
            read_image(&root, &text).err().as_deref(),
            Some("unsupported_file_type")
        );
    }

    #[test]
    fn read_large_utf8_file_returns_truncated_read_only_preview() {
        let workspace = tempfile::tempdir().unwrap();
        let root = canonicalize(workspace.path()).unwrap();
        let path = root.join("large.log");
        // マルチバイト文字が 1 MiB 境界にまたがっても安全に切り詰められること（NV-05）
        let chunk = "あいうえお12345\n";
        let repeat = (MAX_BYTES as usize / chunk.len()) + 50;
        let payload = chunk.repeat(repeat);
        fs::write(&path, &payload).unwrap();

        let opened = read(&root, &path).unwrap();
        assert!(opened.read_only);
        assert!(opened.truncated);
        assert_eq!(opened.total_bytes, payload.len() as u64);
        assert!(opened.content.len() as u64 <= MAX_BYTES);
        assert!(opened.content.starts_with(chunk));
        // 読み取り専用の大きいファイルは上書きできない
        assert_eq!(
            write(&root, &path, "overwrite", Some(&opened.revision))
                .err()
                .as_deref(),
            Some("conflict")
        );
    }

    #[cfg(unix)]
    #[test]
    fn new_files_use_the_same_permissions_as_standard_creation() {
        use std::os::unix::fs::PermissionsExt;

        let workspace = tempfile::tempdir().unwrap();
        let root = canonicalize(workspace.path()).unwrap();
        let standard = root.join("standard.txt");
        let created = root.join("created.txt");
        fs::File::create(&standard).unwrap();
        write(&root, &created, "new file", None).unwrap();
        assert_eq!(
            fs::metadata(created).unwrap().permissions().mode() & 0o777,
            fs::metadata(standard).unwrap().permissions().mode() & 0o777,
        );
    }

    #[test]
    fn save_preserves_exact_text_and_returns_the_new_revision() {
        let workspace = tempfile::tempdir().unwrap();
        let root = canonicalize(workspace.path()).unwrap();
        let path = root.join("example.txt");
        let original = "\u{feff}一行目\r\n";
        let updated = "\u{feff}二行目\r\n";

        let created = write(&root, &path, original, None).unwrap();
        let opened = read(&root, &path).unwrap();
        assert_eq!(opened.revision, created.revision);
        assert_eq!(opened.content, original);
        let saved = write(&root, &path, updated, Some(&opened.revision)).unwrap();
        assert_ne!(saved.revision, opened.revision);
        assert_eq!(read(&root, &path).unwrap().revision, saved.revision);
        assert_eq!(fs::read(path).unwrap(), updated.as_bytes());
    }

    #[test]
    fn save_detects_changes_and_never_recreates_a_deleted_file() {
        let workspace = tempfile::tempdir().unwrap();
        let root = canonicalize(workspace.path()).unwrap();
        let path = root.join("example.txt");
        let opened = write(&root, &path, "original", None).unwrap();
        fs::write(&path, b"external edit").unwrap();

        for expected in [Some(opened.revision.as_str()), None] {
            assert_eq!(
                write(&root, &path, "editor change", expected)
                    .err()
                    .as_deref(),
                Some("conflict")
            );
        }
        assert_eq!(fs::read(&path).unwrap(), b"external edit");
        fs::remove_file(&path).unwrap();
        assert_eq!(
            write(&root, &path, "editor change", Some(&opened.revision))
                .err()
                .as_deref(),
            Some("conflict")
        );
        assert_eq!(read(&root, &path).err().as_deref(), Some("not_found"));
    }

    #[test]
    fn invalid_utf8_cannot_be_read_or_overwritten() {
        let workspace = tempfile::tempdir().unwrap();
        let root = canonicalize(workspace.path()).unwrap();
        let path = root.join("binary");
        fs::write(&path, [0xff]).unwrap();

        assert!(read(&root, &path).is_err());
        assert!(write(&root, &path, "replacement", None).is_err());
        assert_eq!(fs::read(path).unwrap(), [0xff]);
    }
    #[cfg(unix)]
    #[test]
    fn existing_files_and_creation_parents_cannot_escape_through_symlinks() {
        use std::os::unix::fs::symlink;

        let workspace = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let root = canonicalize(workspace.path()).unwrap();
        let outside_file = outside.path().join("outside.txt");
        fs::write(&outside_file, b"outside").unwrap();
        symlink(outside.path(), root.join("link")).unwrap();

        assert!(read(&root, &root.join("link/outside.txt")).is_err());
        assert!(write(&root, &root.join("link/new.txt"), "new", None).is_err());
        assert!(create_directory(&root, &root.join("link/new")).is_err());
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 1);
    }

    #[test]
    fn quick_open_filters_by_relative_path_and_respects_ignore_rules() {
        let workspace = tempfile::tempdir().unwrap();
        let root = canonicalize(workspace.path()).unwrap();
        fs::create_dir(root.join("src")).unwrap();
        fs::write(root.join(".gitignore"), "src/generated.ts\n").unwrap();
        fs::write(root.join("src/generated.ts"), "").unwrap();
        fs::write(root.join("src/index.ts"), "").unwrap();
        fs::write(root.join("README.md"), "").unwrap();

        let matches = find(&root, "SRC");
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].path, root.join("src/index.ts"));
        fs::create_dir(root.join(".git")).unwrap();
        fs::write(root.join(".git/hidden"), "").unwrap();
        assert_eq!(find(&root, ".git")[0].relative_path, ".gitignore");
        assert!(find(&root, "hidden").is_empty());
    }

    #[test]
    fn quick_open_ranks_exact_matches_before_limiting_results() {
        let workspace = tempfile::tempdir().unwrap();
        let root = workspace.path();
        for index in 0..110 {
            fs::write(root.join(format!("prefix-target-{index}")), "").unwrap();
        }
        fs::write(root.join(".target"), "").unwrap();
        let matches = find(root, ".target");
        assert_eq!(matches[0].relative_path, ".target");
        fs::write(root.join("target"), "").unwrap();
        invalidate_index(root);
        let matches = find(root, "target");
        assert_eq!(matches.len(), 100);
        assert_eq!(matches[0].relative_path, "target");
    }

    #[test]
    fn quick_open_reuses_cached_index_until_invalidated() {
        let workspace = tempfile::tempdir().unwrap();
        let root = canonicalize(workspace.path()).unwrap();
        fs::write(root.join("alpha.ts"), "").unwrap();

        assert_eq!(find(&root, "alpha").len(), 1);
        fs::write(root.join("beta.ts"), "").unwrap();
        assert!(find(&root, "beta").is_empty());

        invalidate_index(&root);
        let matches = find(&root, "beta");
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].relative_path, "beta.ts");
    }

    #[test]
    fn copy_to_dir_and_rename_validate_target_and_prevent_self_nesting() {
        let workspace = tempfile::tempdir().unwrap();
        let root = canonicalize(workspace.path()).unwrap();
        let dir_a = root.join("dir_a");
        let dir_b = root.join("dir_b");
        fs::create_dir(&dir_a).unwrap();
        fs::create_dir(&dir_b).unwrap();
        let file = dir_a.join("hello.txt");
        fs::write(&file, "hello").unwrap();

        // 別フォルダへコピー（初回はそのまま、2回目は " copy" で衝突回避）
        let first = copy_to_dir(&root, &file, &dir_b).unwrap();
        assert_eq!(first, dir_b.join("hello.txt"));
        assert_eq!(fs::read_to_string(&first).unwrap(), "hello");
        let second = copy_to_dir(&root, &file, &dir_b).unwrap();
        assert_eq!(second, dir_b.join("hello copy.txt"));

        // フォルダ自身やその配下へのコピー・移動は拒否
        assert!(copy_to_dir(&root, &dir_a, &dir_a).is_err());
        assert!(rename(&root, &dir_a, &dir_a.join("nested")).is_err());

        // 別フォルダへの移動と同名衝突検出
        assert_eq!(
            rename(&root, &file, &dir_b.join("hello.txt"))
                .err()
                .as_deref(),
            Some("conflict")
        );
        let moved = dir_b.join("moved.txt");
        rename(&root, &file, &moved).unwrap();
        assert!(!file.exists());
        assert_eq!(fs::read_to_string(&moved).unwrap(), "hello");
    }
}
