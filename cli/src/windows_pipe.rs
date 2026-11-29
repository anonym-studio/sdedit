use crate::{decode_message, encode_message, Request, Response, MAX_MESSAGE, MAX_RESPONSE};
use std::{
    ffi::{c_void, OsStr},
    io,
    mem::{size_of, size_of_val},
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::{null_mut, read},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::windows::named_pipe::{ClientOptions, NamedPipeServer, ServerOptions},
    time::{sleep, timeout},
};
use windows_sys::Win32::{
    Foundation::{LocalFree, ERROR_PIPE_BUSY},
    Security::{
        Authorization::{
            ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
            SDDL_REVISION_1,
        },
        GetTokenInformation, TokenUser, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    },
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};

pub const PIPE_PREFIX: &str = r"\\.\pipe\sdedit-";

pub fn request(path: &OsStr, request: &Request) -> io::Result<Response> {
    if !path
        .to_str()
        .is_some_and(|name| name.starts_with(PIPE_PREFIX))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected a local sdedit pipe.",
        ));
    }
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            timeout(Duration::from_secs(3), async {
                let mut pipe = loop {
                    match ClientOptions::new().open(path) {
                        Ok(pipe) => break pipe,
                        Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) => {
                            sleep(Duration::from_millis(20)).await;
                        }
                        Err(error) => return Err(error),
                    }
                };
                pipe.write_all(&encode_message(request, MAX_MESSAGE)?)
                    .await?;
                let mut line = Vec::new();
                BufReader::new((&mut pipe).take(MAX_RESPONSE))
                    .read_until(b'\n', &mut line)
                    .await?;
                decode_message(line)
            })
            .await?
        })
}

pub async fn serve(
    mut pipe: NamedPipeServer,
    handle: &impl Fn(Request, Option<u32>) -> Response,
) -> io::Result<()> {
    timeout(Duration::from_secs(1), async {
        let mut line = Vec::new();
        BufReader::new((&mut pipe).take(MAX_MESSAGE))
            .read_until(b'\n', &mut line)
            .await?;
        let response = match decode_message(line) {
            Ok(request) => handle(request, None),
            Err(error) => Response::err(error.to_string()),
        };
        pipe.write_all(&encode_message(&response, MAX_RESPONSE)?)
            .await
    })
    .await?
}

pub struct PipeSecurity(Vec<u16>);

impl PipeSecurity {
    pub fn current_user() -> io::Result<Self> {
        let mut token = null_mut();
        // The process pseudo-handle is borrowed. Own the returned token handle.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let token = unsafe { OwnedHandle::from_raw_handle(token) };
        let mut bytes = 0;
        unsafe { GetTokenInformation(token.as_raw_handle(), TokenUser, null_mut(), 0, &mut bytes) };
        if (bytes as usize) < size_of::<TOKEN_USER>() {
            return Err(io::Error::last_os_error());
        }
        let mut buffer = vec![0usize; (bytes as usize).div_ceil(size_of::<usize>())];
        if unsafe {
            GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                buffer.as_mut_ptr().cast(),
                bytes,
                &mut bytes,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        // The aligned buffer holds TOKEN_USER and the SID that it references.
        let user = unsafe { read(buffer.as_ptr().cast::<TOKEN_USER>()) };
        let mut sid = null_mut();
        if unsafe { ConvertSidToStringSidW(user.User.Sid, &mut sid) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let _sid_allocation = LocalAllocation(sid.cast());
        let length = (0..)
            .find(|&index| unsafe { *sid.add(index) == 0 })
            .unwrap();
        let sid = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(sid, length) });
        let descriptor = format!("D:P(A;;GA;;;{sid})")
            .encode_utf16()
            .chain([0])
            .collect();
        Ok(Self(descriptor))
    }

    pub fn create(&self, path: impl AsRef<OsStr>, first: bool) -> io::Result<NamedPipeServer> {
        let mut descriptor = null_mut();
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                self.0.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let _descriptor_allocation = LocalAllocation(descriptor);
        let mut attributes = SECURITY_ATTRIBUTES {
            nLength: size_of_val(&SECURITY_ATTRIBUTES::default()) as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        // CreateNamedPipe copies the security descriptor during this call.
        unsafe {
            ServerOptions::new()
                .first_pipe_instance(first)
                .reject_remote_clients(true)
                .out_buffer_size(MAX_RESPONSE as u32)
                .in_buffer_size(MAX_MESSAGE as u32)
                .create_with_security_attributes_raw(
                    path,
                    (&mut attributes as *mut SECURITY_ATTRIBUTES).cast(),
                )
        }
    }
}

struct LocalAllocation(*mut c_void);

impl Drop for LocalAllocation {
    fn drop(&mut self) {
        unsafe { LocalFree(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exchanges_a_request_on_a_local_named_pipe() {
        let path = format!("{PIPE_PREFIX}test-{}", std::process::id());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let server = PipeSecurity::current_user()
                .unwrap()
                .create(&path, true)
                .unwrap();
            let client = std::thread::spawn(move || request(OsStr::new(&path), &Request::Ping));
            timeout(Duration::from_secs(3), server.connect())
                .await
                .unwrap()
                .unwrap();
            serve(server, &|message, _| match message {
                Request::Ping => Response::ok(),
                _ => Response::err("Unexpected request."),
            })
            .await
            .unwrap();
            assert!(client.join().unwrap().unwrap().error.is_none());
        });
    }
}
