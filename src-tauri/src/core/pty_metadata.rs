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
    metadata.ports = listening_ports(shell, foreground);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
type ProcessTree = std::collections::HashMap<u32, Vec<u32>>;

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn parse_process_tree(listing: &str) -> ProcessTree {
    let mut children = ProcessTree::new();
    for line in listing.lines() {
        let mut fields = line.split_whitespace().map(str::parse::<u32>);
        if let (Some(Ok(pid)), Some(Ok(parent))) = (fields.next(), fields.next()) {
            children.entry(parent).or_default().push(pid);
        }
    }
    children
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
type PortMap = std::collections::HashMap<u32, Vec<u16>>;

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn process_tree() -> std::sync::Arc<ProcessTree> {
    use std::{
        process::Command,
        sync::{Arc, Mutex},
        time::{Duration, Instant},
    };
    static CACHE: Mutex<Option<(Instant, Arc<ProcessTree>)>> = Mutex::new(None);
    let Ok(mut cache) = CACHE.lock() else {
        return Arc::default();
    };
    if let Some((when, tree)) = cache.as_ref() {
        if when.elapsed() < Duration::from_secs(2) {
            return Arc::clone(tree);
        }
    }
    let tree = Command::new("ps")
        .args(["-axo", "pid=,ppid="])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| parse_process_tree(&String::from_utf8_lossy(&output.stdout)))
        .unwrap_or_default();
    let tree = Arc::new(tree);
    *cache = Some((Instant::now(), tree.clone()));
    tree
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn listening_port_snapshot() -> Option<std::sync::Arc<PortMap>> {
    use std::{
        process::Command,
        sync::{Arc, Mutex},
        time::{Duration, Instant},
    };
    type Snapshot = Option<(Instant, Option<Arc<PortMap>>)>;
    static CACHE: Mutex<Snapshot> = Mutex::new(None);
    let Ok(mut cache) = CACHE.lock() else {
        return None;
    };
    if let Some((when, snapshot)) = cache.as_ref() {
        if when.elapsed() < Duration::from_secs(2) {
            return snapshot.clone();
        }
    }
    // 全端末の待ち受けポートを1回の lsof 呼び出しで取得して共有する（N11）
    let output = Command::new(if cfg!(target_os = "macos") {
        "/usr/sbin/lsof"
    } else {
        "lsof"
    })
    .args(["-nP", "-iTCP", "-sTCP:LISTEN", "-Fpn"])
    .output()
    .ok();
    let snapshot = output.and_then(|output| {
        if !output.status.success() && !output.stderr.is_empty() {
            None
        } else {
            Some(Arc::new(parse_ports_by_pid(&String::from_utf8_lossy(
                &output.stdout,
            ))))
        }
    });
    *cache = Some((Instant::now(), snapshot.clone()));
    snapshot
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn listening_ports(shell: u32, foreground: u32) -> Option<Vec<u16>> {
    use std::collections::{HashSet, VecDeque};

    let by_parent = process_tree();
    let mut pending = VecDeque::from([shell, foreground]);
    let mut ids = HashSet::new();
    while let Some(pid) = pending.pop_front() {
        if ids.len() == 256 {
            break;
        }
        if ids.insert(pid) {
            pending.extend(by_parent.get(&pid).into_iter().flatten().copied());
        }
    }

    let snapshot = listening_port_snapshot()?;
    let mut ports = Vec::new();
    for pid in ids {
        if let Some(pid_ports) = snapshot.get(&pid) {
            ports.extend_from_slice(pid_ports);
        }
    }
    ports.sort_unstable();
    ports.dedup();
    Some(ports)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn parse_ports_by_pid(output: &str) -> PortMap {
    let mut by_pid = PortMap::new();
    let mut current_pid: Option<u32> = None;
    for line in output.lines() {
        if let Some(pid) = line.strip_prefix('p') {
            current_pid = pid.parse().ok();
        } else if let (Some(pid), Some(address)) = (current_pid, line.strip_prefix('n')) {
            if let Some(port) = address.rsplit_once(':').and_then(|(_, p)| p.parse().ok()) {
                by_pid.entry(pid).or_default().push(port);
            }
        }
    }
    for ports in by_pid.values_mut() {
        ports.sort_unstable();
        ports.dedup();
    }
    by_pid
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
mod tests {
    use super::{parse_ports_by_pid, parse_process_tree};

    #[test]
    fn process_tree_ignores_invalid_rows() {
        let result = parse_process_tree("   10 1\n   11 1\n12 10\ninvalid 30 10\n");
        assert_eq!(result[&1], [10, 11]);
        assert_eq!(result[&10], [12]);
    }

    #[test]
    fn reads_ipv4_and_ipv6_listener_ports_and_deduplicates_them() {
        let by_pid = parse_ports_by_pid(
            "p123\nn[::1]:8080\nn127.0.0.1:8080\np124\nn*:3000\nn127.0.0.1:5173\n",
        );
        assert_eq!(by_pid[&123], [8080]);
        assert_eq!(by_pid[&124], [3000, 5173]);
    }
}
