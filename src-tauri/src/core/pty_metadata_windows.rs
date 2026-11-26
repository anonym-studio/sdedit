use super::PtyMetadata;
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    mem::{align_of, offset_of, size_of},
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::Path,
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::{ERROR_INSUFFICIENT_BUFFER, INVALID_HANDLE_VALUE},
    NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCP6TABLE_OWNER_PID, MIB_TCPROW_OWNER_PID,
        MIB_TCPTABLE_OWNER_PID, MIB_TCP_STATE_LISTEN, TCP_TABLE_OWNER_PID_LISTENER,
    },
    Networking::WinSock::{AF_INET, AF_INET6},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        },
        Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION},
    },
};

pub fn read_windows(shell: u32, include_details: bool) -> PtyMetadata {
    PtyMetadata {
        process: process_name(shell),
        ports: if include_details {
            listening_ports(shell)
        } else {
            None
        },
        ..Default::default()
    }
}

fn process_name(pid: u32) -> Option<String> {
    // Query access is sufficient to read the executable name.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return None;
    }
    let handle = unsafe { OwnedHandle::from_raw_handle(handle) };
    let mut path = vec![0u16; 32768];
    let mut len = path.len() as u32;
    if unsafe { QueryFullProcessImageNameW(handle.as_raw_handle(), 0, path.as_mut_ptr(), &mut len) }
        == 0
    {
        return None;
    }
    let path = String::from_utf16_lossy(&path[..len as usize]);
    Path::new(&path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
}

fn process_tree(root: u32) -> Option<HashSet<u32>> {
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return None;
    }
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot) };
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    if unsafe { Process32FirstW(snapshot.as_raw_handle(), &mut entry) } == 0 {
        return None;
    }
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    loop {
        children
            .entry(entry.th32ParentProcessID)
            .or_default()
            .push(entry.th32ProcessID);
        if unsafe { Process32NextW(snapshot.as_raw_handle(), &mut entry) } == 0 {
            break;
        }
    }
    let mut ids = HashSet::new();
    let mut pending = vec![root];
    while let Some(pid) = pending.pop() {
        if ids.insert(pid) {
            pending.extend(children.remove(&pid).unwrap_or_default());
        }
    }
    Some(ids)
}

fn tcp_rows<T: Copy>(family: u16, offset: usize) -> Option<Vec<T>> {
    if align_of::<T>() > align_of::<u32>() || !offset.is_multiple_of(align_of::<T>()) {
        return None;
    }
    let mut bytes = 0;
    let mut buffer = Vec::<u32>::new();
    for _ in 0..4 {
        let pointer = if buffer.is_empty() {
            null_mut()
        } else {
            buffer.as_mut_ptr().cast()
        };
        // The API writes at most the given byte size. A u32 buffer is aligned for the Windows TCP tables.
        let status = unsafe {
            GetExtendedTcpTable(
                pointer,
                &mut bytes,
                0,
                u32::from(family),
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            )
        };
        if status == ERROR_INSUFFICIENT_BUFFER {
            buffer.resize((bytes as usize).div_ceil(size_of::<u32>()), 0);
            continue;
        }
        let count = *buffer.first()? as usize;
        if status != 0
            || (bytes as usize).min(buffer.len() * size_of::<u32>())
                < offset.checked_add(count.checked_mul(size_of::<T>())?)?
        {
            return None;
        }
        // The caller pairs each address family with the documented row type and table offset.
        let rows = unsafe {
            std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>().add(offset).cast::<T>(), count)
        };
        return Some(rows.to_vec());
    }
    None
}

fn listening_ports(shell: u32) -> Option<Vec<u16>> {
    let ids = process_tree(shell)?;
    let ipv4 = tcp_rows::<MIB_TCPROW_OWNER_PID>(AF_INET, offset_of!(MIB_TCPTABLE_OWNER_PID, table));
    let ipv6 =
        tcp_rows::<MIB_TCP6ROW_OWNER_PID>(AF_INET6, offset_of!(MIB_TCP6TABLE_OWNER_PID, table));
    if ipv4.is_none() && ipv6.is_none() {
        return None;
    }
    let ports: BTreeSet<_> = ipv4
        .into_iter()
        .flatten()
        .filter(|row| row.dwState == MIB_TCP_STATE_LISTEN as u32)
        .map(|row| (row.dwOwningPid, row.dwLocalPort))
        .chain(
            ipv6.into_iter()
                .flatten()
                .filter(|row| row.dwState == MIB_TCP_STATE_LISTEN as u32)
                .map(|row| (row.dwOwningPid, row.dwLocalPort)),
        )
        .filter_map(|(pid, port)| ids.contains(&pid).then(|| u16::from_be(port as u16)))
        .collect();
    Some(ports.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_process_name_and_ipv4_and_ipv6_listeners() {
        let ipv4 = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let ipv6 = std::net::TcpListener::bind(("::1", 0)).unwrap();
        let metadata = read_windows(std::process::id(), true);
        assert!(metadata.process.is_some());
        let ports = metadata.ports.unwrap();
        for listener in [ipv4, ipv6] {
            assert!(ports.contains(&listener.local_addr().unwrap().port()));
        }
    }
}
