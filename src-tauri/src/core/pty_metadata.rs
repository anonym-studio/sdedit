use serde::Serialize;

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PtyMetadata {
    pub cwd: Option<String>,
    pub process: Option<String>,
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
    PtyMetadata { cwd, process }
}
