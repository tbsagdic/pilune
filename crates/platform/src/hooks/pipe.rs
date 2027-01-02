use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Security::{Authorization::*, *},
        Storage::FileSystem::*,
        System::{IO::*, Pipes::*, Threading::*},
    },
    core::{HSTRING, PWSTR, Result},
};

const SIZE: usize = 8192;
pub(super) fn name() -> Result<String> {
    Ok(format!(r"\\.\pipe\pilune-{}", user()?))
}
#[cfg(test)]
pub(crate) fn test_name(label: &str) -> String {
    format!("{}-{}-{label}", name().unwrap(), std::process::id())
}

fn sid_string(sid: PSID) -> Result<String> {
    let mut text = PWSTR::null();
    // SAFETY: SID thuộc token hoặc mô tả bảo mật còn sống trong lời gọi.
    unsafe {
        ConvertSidToStringSidW(sid, &mut text)?;
        let s = text.to_string();
        LocalFree(Some(HLOCAL(text.0.cast())));
        Ok(s?)
    }
}

pub(crate) fn user() -> Result<String> {
    // SAFETY: The pseudo-handle is valid in this process.
    process_user(unsafe { GetCurrentProcess() })
}

pub(crate) fn process_user(process: HANDLE) -> Result<String> {
    let mut token = HANDLE::default();
    let mut buf = [0usize; 32];
    let mut len = 0;
    // SAFETY: Bộ đệm căn theo con trỏ, Windows kiểm tra độ dài trước khi ghi TOKEN_USER.
    unsafe {
        OpenProcessToken(process, TOKEN_QUERY, &mut token)?;
        let _token = OwnedHandle::from_raw_handle(token.0);
        GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            size_of_val(&buf) as u32,
            &mut len,
        )?;
        sid_string((*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid)
    }
}

pub(crate) fn owner(file: &File) -> Result<String> {
    let mut sid = PSID::default();
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: SID nằm trong sd, chỉ giải phóng sau khi sao chép chuỗi.
    unsafe {
        GetSecurityInfo(
            HANDLE(file.as_raw_handle()),
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut sid),
            None,
            None,
            None,
            Some(&mut sd),
        )
        .ok()?;
        let result = sid_string(sid);
        LocalFree(Some(HLOCAL(sd.0)));
        result
    }
}

fn create(name: &str, size: usize) -> Result<OwnedHandle> {
    let sid = user()?;
    let sddl = HSTRING::from(format!("O:{sid}D:P(A;;GA;;;{sid})"));
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: Mô tả bảo mật sống qua CreateNamedPipeW, chuyển quyền sở hữu handle đúng một lần.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &sddl,
            SDDL_REVISION_1,
            &mut sd,
            None,
        )?;
        let security = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0,
            bInheritHandle: false.into(),
        };
        let h = CreateNamedPipeW(
            &HSTRING::from(name),
            PIPE_ACCESS_INBOUND | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            0,
            size as u32,
            10,
            Some(&security),
        );
        let error = h.is_invalid().then(windows::core::Error::from_thread);
        LocalFree(Some(HLOCAL(sd.0)));
        if let Some(error) = error {
            return Err(error);
        }
        Ok(OwnedHandle::from_raw_handle(h.0))
    }
}

pub(crate) struct Server {
    stop: Arc<OwnedHandle>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        // SAFETY: Luồng nhận và nơi phát cùng giữ sự kiện tới khi dừng.
        unsafe {
            let _ = SetEvent(HANDLE(self.stop.as_raw_handle()));
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn event() -> Result<OwnedHandle> {
    // SAFETY: Tạo sự kiện riêng, chuyển quyền đóng cho OwnedHandle.
    unsafe {
        Ok(OwnedHandle::from_raw_handle(
            CreateEventW(None, true, false, None)?.0,
        ))
    }
}

pub(super) fn listen(
    name: &str,
    receive: impl FnMut(&[u8]) + Send + 'static,
) -> Result<Server> {
    listen_sized(name, SIZE, receive)
}

pub(crate) fn listen_sized(
    name: &str,
    size: usize,
    mut receive: impl FnMut(&[u8]) + Send + 'static,
) -> Result<Server> {
    let pipe = create(name, size)?;
    let done = event()?;
    let stop = Arc::new(event()?);
    let quit = stop.clone();
    let thread = thread::Builder::new()
        .name("hook".into())
        .spawn(move || {
            let h = HANDLE(pipe.as_raw_handle());
            let handles = [HANDLE(quit.as_raw_handle()), HANDLE(done.as_raw_handle())];
            let mut buf = vec![0; size];
            // SAFETY: Giữ nguyên buf và OVERLAPPED đến khi Windows xác nhận hoàn tất, kể cả khi huỷ.
            unsafe {
                while WaitForSingleObject(handles[0], 0) == WAIT_TIMEOUT {
                    for connect in [true, false] {
                        let mut ov = OVERLAPPED {
                            hEvent: handles[1],
                            ..Default::default()
                        };
                        let mut count = 0;
                        let result = if connect {
                            ConnectNamedPipe(h, Some(&mut ov))
                        } else {
                            ReadFile(h, Some(&mut buf), Some(&mut count), Some(&mut ov))
                        };
                        if let Err(e) = result {
                            // Máy khách có thể đã ghi và đóng giữa hai lần chờ.
                            if connect
                                && (e.code() == ERROR_PIPE_CONNECTED.to_hresult()
                                    || e.code() == ERROR_NO_DATA.to_hresult())
                            {
                                continue;
                            }
                            if e.code() != ERROR_IO_PENDING.to_hresult() {
                                break;
                            }
                            let timeout = if connect { INFINITE } else { 300 };
                            if WaitForMultipleObjects(&handles, false, timeout) != WAIT_EVENT(1) {
                                let _ = CancelIoEx(h, Some(&ov));
                            }
                            if GetOverlappedResult(h, &ov, &mut count, true).is_err() {
                                break;
                            }
                        }
                        if !connect && count > 0 {
                            receive(&buf[..count as usize]);
                        }
                    }
                    let _ = DisconnectNamedPipe(h);
                }
            }
        })
        .map_err(|_| windows::core::Error::from(E_FAIL))?;
    Ok(Server {
        stop,
        thread: Some(thread),
    })
}

pub(super) fn send(name: &str, tool: &str, input: impl Read) {
    let start = Instant::now();
    send_while(name, tool, input, || start.elapsed() < Duration::from_millis(80));
}

pub(super) fn send_while(name: &str, tool: &str, input: impl Read, mut can_open: impl FnMut() -> bool) {
    let wide = HSTRING::from(name);
    // SAFETY: Chuỗi UTF-16 còn sống trong lúc Windows kiểm tra pipe.
    if !unsafe { WaitNamedPipeW(&wide, 60) }.as_bool() {
        return;
    }
    let mut bytes = Vec::new();
    if input.take(1_048_576).read_to_end(&mut bytes).is_err() {
        return;
    }
    let Some(data) = super::message(tool, &bytes).filter(|m| m.len() <= SIZE) else {
        return;
    };
    let Ok(me) = user() else { return };
    while can_open() {
        match OpenOptions::new()
            .write(true)
            .security_qos_flags(SECURITY_ANONYMOUS.0)
            .open(name)
        {
            Ok(mut file) => {
                if owner(&file).ok() == Some(me) && file.write_all(&data).is_ok() {
                    let _ = file.sync_all();
                }
                break;
            }
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) => {
                // SAFETY: Tên pipe hợp lệ trong suốt thời gian chờ.
                let _ = unsafe { WaitNamedPipeW(&wide, 10) };
            }
            Err(_) => break,
        }
    }
}
