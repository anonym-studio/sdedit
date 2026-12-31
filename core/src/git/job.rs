//! GS1: Windows で、Git が起動した ssh や `git-remote-https` も一緒に終了する

use std::{
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    process::Child,
    ptr::null,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject,
};

pub(super) struct Job(OwnedHandle);

impl Job {
    /// `child` と、その後に起動される子プロセスを含むジョブ。閉じるだけでは、プロセスを終了しない
    pub(super) fn containing(child: &Child) -> Option<Self> {
        // SAFETY: 戻り値が有効なハンドルである場合だけ所有する
        let job = unsafe {
            let handle = CreateJobObjectW(null(), null());
            if handle.is_null() {
                return None;
            }
            Self(OwnedHandle::from_raw_handle(handle))
        };
        // SAFETY: どちらのハンドルも、この呼び出しの間は有効
        let assigned =
            unsafe { AssignProcessToJobObject(job.0.as_raw_handle(), child.as_raw_handle()) };
        (assigned != 0).then_some(job)
    }

    pub(super) fn terminate(&self) {
        // SAFETY: 所有しているジョブのハンドルを渡す
        unsafe {
            TerminateJobObject(self.0.as_raw_handle(), 1);
        }
    }
}
