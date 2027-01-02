//! Keep Media Foundation optional on Windows N and unload it after the last sample.
use super::*;
use std::ffi::c_void;
use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{GUID, HRESULT, PCSTR, PCWSTR, s, w};

struct Library(HMODULE);
impl Library {
    fn open(name: PCWSTR) -> Result<Self> {
        // SAFETY: Only system DLL names from static wide literals are passed here.
        unsafe { LoadLibraryExW(name, None, LOAD_LIBRARY_SEARCH_SYSTEM32).map(Self) }
    }
    fn symbol(&self, name: PCSTR) -> Result<unsafe extern "system" fn() -> isize> {
        // SAFETY: The module stays loaded for the lifetime of the function table.
        unsafe { GetProcAddress(self.0, name).ok_or_else(Error::from_thread) }
    }
}
impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: Balance our own LoadLibraryExW reference.
        unsafe {
            let _ = FreeLibrary(self.0);
        }
    }
}

type Raw = *mut c_void;
type Out<T> = *mut Option<T>;
macro_rules! foundation {
    ($platform:ident,$writer:ident; $($field:ident : $lib:ident.$name:literal ($($arg:ty),*)),*) => {
        pub(super) struct Mf {
            $(pub(super) $field: unsafe extern "system" fn($($arg),*) -> HRESULT,)*
            active: bool,
            _writer: Library,
            _platform: Library,
        }
        impl Mf {
            pub(super) fn start() -> Result<Self> {
                let $platform=Library::open(w!("mfplat.dll"))?;
                let $writer=Library::open(w!("mfreadwrite.dll"))?;
                // SAFETY: The declarations below match the system ABI. Option<Interface>
                // is a nullable COM pointer. Both modules outlive all calls and samples.
                unsafe {
                    let mut api=Self {
                        $($field: std::mem::transmute::<unsafe extern "system" fn()->isize, unsafe extern "system" fn($($arg),*) -> HRESULT>($lib.symbol(s!($name))?),)*
                        active:false,_writer:$writer,_platform:$platform,
                    };
                    (api.startup)(MF_VERSION,MFSTARTUP_LITE).ok()?;
                    api.active=true;
                    Ok(api)
                }
            }
        }
    }
}
foundation! { platform,writer;
    startup:platform."MFStartup"(u32,u32),
    shutdown:platform."MFShutdown"(),
    attributes:platform."MFCreateAttributes"(Out<IMFAttributes>,u32),
    media:platform."MFCreateMediaType"(Out<IMFMediaType>),
    sample:platform."MFCreateSample"(Out<IMFSample>),
    memory:platform."MFCreateMemoryBuffer"(u32,Out<IMFMediaBuffer>),
    manager:platform."MFCreateDXGIDeviceManager"(*mut u32,Out<IMFDXGIDeviceManager>),
    surface:platform."MFCreateDXGISurfaceBuffer"(*const GUID,Raw,u32,i32,Out<IMFMediaBuffer>),
    sink:writer."MFCreateSinkWriterFromURL"(PCWSTR,Raw,Raw,Out<IMFSinkWriter>)
}
impl Drop for Mf {
    fn drop(&mut self) {
        if self.active {
            // SAFETY: All writer objects borrow this table and have been released.
            unsafe {
                let _ = (self.shutdown)();
            }
        }
    }
}
impl Mf {
    pub(super) fn media_type(&self) -> Result<IMFMediaType> {
        let mut value = None;
        // SAFETY: Valid out pointer for a new media type.
        unsafe {
            (self.media)(&mut value).ok()?;
        }
        value.ok_or_else(failed)
    }
    pub(super) fn bytes(&self, data: &[u8]) -> Result<IMFMediaBuffer> {
        let len = u32::try_from(data.len()).map_err(|_| failed())?;
        let mut buffer = None;
        // SAFETY: Buffer is locked for exactly one copy of its allocated length.
        unsafe {
            (self.memory)(len, &mut buffer).ok()?;
            let buffer = buffer.ok_or_else(failed)?;
            let mut dst = std::ptr::null_mut();
            buffer.Lock(&mut dst, None, None)?;
            std::ptr::copy_nonoverlapping(data.as_ptr(), dst, data.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(len)?;
            Ok(buffer)
        }
    }
}
