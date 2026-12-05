//! CL4: Install an opt-in launcher for Terminal.app without changing shell startup files.

use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandTarget {
    pub id: &'static str,
    pub path: PathBuf,
    pub state: &'static str,
    pub existing_content: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandInstallInfo {
    pub targets: Vec<CommandTarget>,
    pub content: String,
}

fn shell_quote(path: &Path) -> Result<String, String> {
    let path = path.to_str().ok_or("The application path is not UTF-8.")?;
    if path.contains('\n') || path.contains('\r') {
        return Err("The application path contains a line break.".into());
    }
    Ok(format!("'{}'", path.replace('\'', "'\\''")))
}

pub fn launcher_content(executable: &Path) -> Result<String, String> {
    Ok(format!(
        "#!/bin/sh\n# sdedit command launcher v1\n/usr/bin/nohup {} \"$@\" </dev/null >/dev/null 2>&1 &\n",
        shell_quote(executable)?
    ))
}

fn is_managed_launcher(content: &str) -> bool {
    let Some(quoted) = content
        .strip_prefix("#!/bin/sh\n# sdedit command launcher v1\n/usr/bin/nohup ")
        .and_then(|rest| rest.strip_suffix(" \"$@\" </dev/null >/dev/null 2>&1 &\n"))
    else {
        return false;
    };
    let Some(encoded) = quoted
        .strip_prefix('\'')
        .and_then(|rest| rest.strip_suffix('\''))
    else {
        return false;
    };
    let path = encoded.replace("'\\''", "'");
    if !Path::new(&path).is_absolute()
        || Path::new(&path)
            .file_name()
            .is_none_or(|name| name != "sdedit")
    {
        return false;
    }
    launcher_content(Path::new(&path)).ok().as_deref() == Some(content)
}

fn target_path(id: &str, home: &Path) -> Result<PathBuf, String> {
    match id {
        "user" => Ok(home.join(".local/bin/sdedit")),
        "system" => Ok(PathBuf::from("/usr/local/bin/sdedit")),
        _ => Err("Unknown command installation target.".into()),
    }
}

fn state(path: &Path, content: &str) -> Result<&'static str, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if !metadata.file_type().is_file() => Ok("occupied"),
        #[cfg(unix)]
        Ok(metadata)
            if {
                use std::os::unix::fs::PermissionsExt;
                metadata.permissions().mode() & 0o111 == 0
            } =>
        {
            Ok("occupied")
        }
        Ok(_) => match fs::read_to_string(path) {
            Ok(existing) if existing == content => Ok("installed"),
            Ok(existing) if is_managed_launcher(&existing) => Ok("outdated"),
            _ => Ok("occupied"),
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok("available"),
        Err(error) => Err(error.to_string()),
    }
}

pub fn info(home: &Path, executable: &Path) -> Result<CommandInstallInfo, String> {
    let content = launcher_content(executable)?;
    let mut targets = Vec::new();
    for id in ["user", "system"] {
        let path = target_path(id, home)?;
        let current_state = state(&path, &content)?;
        targets.push(CommandTarget {
            id,
            state: current_state,
            existing_content: match current_state {
                "installed" | "outdated" => fs::read_to_string(&path).ok(),
                _ => None,
            },
            path,
        });
    }
    Ok(CommandInstallInfo { targets, content })
}

fn reject_symlink_parents(path: &Path) -> Result<(), String> {
    let parent = path.parent().ok_or("Invalid installation path.")?;
    for part in [parent.parent(), Some(parent)].into_iter().flatten() {
        match fs::symlink_metadata(part) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                return Err("The installation directory contains a symbolic link.".into());
            }
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    Ok(())
}

fn validate_parent(path: &Path) -> Result<(), String> {
    reject_symlink_parents(path)?;
    let parent = path.parent().ok_or("Invalid installation path.")?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    if !fs::symlink_metadata(parent)
        .map_err(|error| error.to_string())?
        .is_dir()
    {
        return Err("The installation directory is not a directory.".into());
    }
    Ok(())
}

pub fn install(path: &Path, content: &str) -> Result<(), String> {
    validate_parent(path)?;
    match state(path, content)? {
        "installed" => return Ok(()),
        "occupied" | "outdated" => {
            return Err(
                "The destination already contains another file. Nothing was changed.".into(),
            )
        }
        _ => {}
    }
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| error.to_string())?;
    file.write_all(content.as_bytes())
        .map_err(|error| error.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub fn uninstall(path: &Path, content: &str) -> Result<(), String> {
    reject_symlink_parents(path)?;
    match state(path, content)? {
        "available" => Ok(()),
        "installed" | "outdated" => fs::remove_file(path).map_err(|error| error.to_string()),
        _ => Err("The destination has changed. Nothing was removed.".into()),
    }
}

pub fn target(id: &str, home: &Path) -> Result<PathBuf, String> {
    target_path(id, home)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launcher_preserves_arguments_and_returns_immediately() {
        let content =
            launcher_content(Path::new("/Applications/sd'edit.app/Contents/MacOS/sdedit")).unwrap();
        assert!(content.contains("sd'\\''edit.app"));
        assert!(content.contains("\"$@\" </dev/null >/dev/null 2>&1 &"));
    }

    #[test]
    fn install_refuses_existing_files_and_uninstall_refuses_changed_content() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bin/sdedit");
        install(&path, "script one").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "script one");
        assert!(install(&path, "script two").is_err());
        assert!(uninstall(&path, "script two").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "script one");
        uninstall(&path, "script one").unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn launcher_forwards_relative_paths_from_the_callers_directory() {
        use std::os::unix::fs::PermissionsExt;
        use std::time::{Duration, Instant};

        let dir = tempfile::tempdir().unwrap();
        let fake_app = dir.path().join("fake app");
        fs::write(
            &fake_app,
            "#!/bin/sh\nprintf '%s\\n' \"$PWD\" \"$@\" > \"$SDEDIT_TEST_OUTPUT\"\n",
        )
        .unwrap();
        fs::set_permissions(&fake_app, fs::Permissions::from_mode(0o755)).unwrap();
        let launcher = dir.path().join("bin/sdedit");
        install(&launcher, &launcher_content(&fake_app).unwrap()).unwrap();
        let output = dir.path().join("received");
        let started = Instant::now();
        let result = std::process::Command::new(&launcher)
            .current_dir(dir.path())
            .env("SDEDIT_TEST_OUTPUT", &output)
            .args(["./file with space:3:2", "other.txt"])
            .output()
            .unwrap();
        assert!(result.status.success());
        assert!(started.elapsed() < Duration::from_secs(2));
        while !output.exists() && started.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(10));
        }
        let actual_cwd = crate::core::paths::canonicalize(dir.path()).unwrap();
        assert_eq!(
            fs::read_to_string(output).unwrap(),
            format!(
                "{}\n./file with space:3:2\nother.txt\n",
                actual_cwd.display()
            )
        );
    }

    #[test]
    fn non_executable_file_is_not_reported_as_installed() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sdedit");
        fs::write(&path, "launcher").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(state(&path, "launcher").unwrap(), "occupied");
    }

    #[test]
    fn install_rejects_symlink_in_destination_directory() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let actual = dir.path().join("actual");
        fs::create_dir(&actual).unwrap();
        symlink(&actual, dir.path().join("link")).unwrap();
        let path = dir.path().join("link/bin/sdedit");
        assert!(install(&path, "launcher").is_err());
        assert!(!actual.join("bin/sdedit").exists());
    }

    #[test]
    fn launcher_from_a_previous_app_location_can_be_removed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bin/sdedit");
        let previous = launcher_content(Path::new("/Applications/old/sdedit")).unwrap();
        let current = launcher_content(Path::new("/Applications/new/sdedit")).unwrap();
        install(&path, &previous).unwrap();
        assert_eq!(state(&path, &current).unwrap(), "outdated");
        assert!(install(&path, &current).is_err());
        uninstall(&path, &current).unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn modified_launcher_is_not_removed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bin/sdedit");
        let current = launcher_content(Path::new("/Applications/sdedit")).unwrap();
        install(&path, &current).unwrap();
        fs::write(&path, format!("{current}echo modified\n")).unwrap();
        assert_eq!(state(&path, &current).unwrap(), "occupied");
        assert!(uninstall(&path, &current).is_err());
        assert!(path.exists());
    }

    #[test]
    fn uninstall_rejects_symlink_in_destination_directory() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let actual = dir.path().join("actual");
        let content = launcher_content(Path::new("/Applications/sdedit")).unwrap();
        let actual_path = actual.join("bin/sdedit");
        install(&actual_path, &content).unwrap();
        symlink(&actual, dir.path().join("link")).unwrap();
        let linked_path = dir.path().join("link/bin/sdedit");
        assert!(uninstall(&linked_path, &content).is_err());
        assert!(actual_path.exists());
    }
}
