use serde::Serialize;

#[cfg(windows)]
#[path = "pty_metadata_windows.rs"]
mod windows;
#[cfg(windows)]
pub use windows::read_windows;

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PtyMetadata {
    pub cwd: Option<String>,
    pub process: Option<String>,
    pub git_branch: Option<String>,
    pub git_worktree: Option<String>,
    pub ports: Option<Vec<u16>>,
}

#[cfg(target_os = "linux")]
pub fn read(shell: u32, foreground: u32) -> PtyMetadata {
    PtyMetadata {
        cwd: std::fs::read_link(format!("/proc/{shell}/cwd"))
            .ok()
            .map(|path| path.to_string_lossy().into_owned()),
        process: std::fs::read_to_string(format!("/proc/{foreground}/comm"))
            .ok()
            .map(|name| name.trim_end_matches('\n').to_owned()),
        ..Default::default()
    }
}

#[cfg(target_os = "macos")]
pub fn read(shell: u32, foreground: u32) -> PtyMetadata {
    let mut info = std::mem::MaybeUninit::<libc::proc_vnodepathinfo>::uninit();
    let len = std::mem::size_of::<libc::proc_vnodepathinfo>() as libc::c_int;
    // proc_pidinfo writes the vnode structure when it returns its full size.
    let bytes = unsafe {
        libc::proc_pidinfo(
            shell as _,
            libc::PROC_PIDVNODEPATHINFO,
            0,
            info.as_mut_ptr().cast(),
            len,
        )
    };
    let cwd = (bytes == len).then(|| {
        let info = unsafe { info.assume_init() };
        let path: Vec<u8> = info
            .pvi_cdir
            .vip_path
            .iter()
            .flatten()
            .map(|byte| *byte as u8)
            .collect();
        let end = path
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(path.len());
        String::from_utf8_lossy(&path[..end]).into_owned()
    });
    let mut name = [0u8; 256];
    // The process name buffer is writable for the declared number of bytes.
    let len =
        unsafe { libc::proc_name(foreground as _, name.as_mut_ptr().cast(), name.len() as _) };
    let process = (len > 0).then(|| {
        let end = name
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(name.len());
        String::from_utf8_lossy(&name[..end]).into_owned()
    });
    PtyMetadata {
        cwd,
        process,
        ..Default::default()
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn add_details(metadata: &mut PtyMetadata, shell: u32, foreground: u32) {
    if let Some(cwd) = metadata.cwd.as_deref() {
        (metadata.git_branch, metadata.git_worktree) =
            super::git::worktree(std::path::Path::new(cwd));
    }
    metadata.ports = listening_ports(shell, foreground);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn listening_ports(shell: u32, foreground: u32) -> Option<Vec<u16>> {
    use std::{
        collections::{HashMap, HashSet, VecDeque},
        process::Command,
    };

    let mut by_parent: HashMap<u32, Vec<u32>> = HashMap::new();
    if let Ok(output) = Command::new("ps").args(["-axo", "pid=,ppid="]).output() {
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            let mut fields = line.split_whitespace().flat_map(str::parse::<u32>);
            if let (Some(pid), Some(parent)) = (fields.next(), fields.next()) {
                by_parent.entry(parent).or_default().push(pid);
            }
        }
    }
    let mut pending = VecDeque::from([shell, foreground]);
    let mut ids = HashSet::new();
    while let Some(pid) = pending.pop_front() {
        if ids.len() == 256 {
            break;
        }
        if ids.insert(pid) {
            pending.extend(by_parent.remove(&pid).unwrap_or_default());
        }
    }

    let pids = ids
        .into_iter()
        .map(|pid| pid.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let output = Command::new(if cfg!(target_os = "macos") {
        "/usr/sbin/lsof"
    } else {
        "lsof"
    })
    .args(["-nP", "-a", "-p", &pids, "-iTCP", "-sTCP:LISTEN", "-Fn"])
    .output()
    .ok()?;
    if !output.status.success() && !output.stderr.is_empty() {
        return None;
    }
    Some(parse_ports(&String::from_utf8_lossy(&output.stdout)))
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn parse_ports(output: &str) -> Vec<u16> {
    let mut ports = output
        .lines()
        .filter_map(|line| {
            let address = line.strip_prefix('n')?;
            address.rsplit_once(':')?.1.parse().ok()
        })
        .collect::<Vec<_>>();
    ports.sort_unstable();
    ports.dedup();
    ports
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
mod tests {
    use super::parse_ports;

    #[test]
    fn reads_ipv4_and_ipv6_listener_ports_and_deduplicates_them() {
        assert_eq!(
            parse_ports("p123\nn[::1]:8080\np124\nn*:3000\nn127.0.0.1:8080\n"),
            [3000, 8080]
        );
    }
}
