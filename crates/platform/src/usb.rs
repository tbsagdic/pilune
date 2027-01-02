//! Drives plugged in over USB or a card reader: which ones are there, and taking one out safely.

use std::ffi::c_void;

use pilune_core::data::Stick;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_ListW,
    CM_Get_Device_Interface_PropertyW, CM_Get_Parent, CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW,
    CM_Request_Device_EjectW, CR_SUCCESS, PNP_VETO_TYPE, PNP_VetoWindowsApp, PNP_VetoWindowsService,
};
use windows::Win32::Devices::Properties::{DEVPKEY_Device_InstanceId, DEVPROPTYPE};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{
    BusTypeMmc, BusTypeSd, BusTypeUsb, CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::{
    GUID_DEVINTERFACE_DISK, IOCTL_STORAGE_GET_DEVICE_NUMBER, IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery,
    STORAGE_DEVICE_DESCRIPTOR, STORAGE_DEVICE_NUMBER, STORAGE_PROPERTY_QUERY, StorageDeviceProperty,
};
use windows::Win32::System::WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOVABLE};
use windows::core::{HSTRING, PCWSTR};

struct Device(HANDLE);

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: The handle comes from `CreateFileW` and is closed once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

impl Device {
    /// Opens for questions only, so it needs no rights and never keeps a drive busy for long.
    fn open(path: &str) -> Option<Self> {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
        // SAFETY: The path is a live NUL-terminated string and no access to the contents is asked for.
        unsafe { CreateFileW(&HSTRING::from(path), 0, share, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) }.ok().map(Self)
    }

    fn ask<Q, A: Copy>(&self, code: u32, question: Option<&Q>, answer: &mut A) -> bool {
        let mut got = 0;
        // SAFETY: Both buffers live across the call and their real sizes are passed.
        unsafe {
            DeviceIoControl(
                self.0,
                code,
                question.map(|q| std::ptr::from_ref(q).cast::<c_void>()),
                question.map_or(0, |_| size_of::<Q>() as u32),
                Some(std::ptr::from_mut(answer).cast()),
                size_of::<A>() as u32,
                Some(&mut got),
                None,
            )
        }
        .is_ok()
    }

    fn removable(&self) -> bool {
        let query = STORAGE_PROPERTY_QUERY { PropertyId: StorageDeviceProperty, QueryType: PropertyStandardQuery, ..Default::default() };
        let mut about = STORAGE_DEVICE_DESCRIPTOR::default();
        self.ask(IOCTL_STORAGE_QUERY_PROPERTY, Some(&query), &mut about)
            && [BusTypeUsb, BusTypeSd, BusTypeMmc].contains(&about.BusType)
    }

    fn number(&self) -> Option<(u32, u32)> {
        let mut n = STORAGE_DEVICE_NUMBER::default();
        self.ask(IOCTL_STORAGE_GET_DEVICE_NUMBER, None::<&u32>, &mut n).then_some((n.DeviceType, n.DeviceNumber))
    }
}

fn candidate(letter: &str, system: &str) -> bool {
    matches!(letter.as_bytes(), [b'A'..=b'Z', b':']) && !letter.eq_ignore_ascii_case(system)
}

pub fn list() -> Vec<Stick> {
    let system = crate::widgets::disks::system_drive();
    // SAFETY: Returns a mask of the 26 drive letters.
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8).filter(|i| mask & (1 << i) != 0).filter_map(|i| {
        let letter = format!("{}:", char::from(b'A' + i));
        if !candidate(&letter, &system) { return None; }
        let root = HSTRING::from(format!("{letter}\\"));
        // SAFETY: `root` is a live NUL-terminated string.
        if ![DRIVE_FIXED, DRIVE_REMOVABLE].contains(&unsafe { GetDriveTypeW(&root) })
            || !Device::open(&format!(r"\\.\{letter}"))?.removable()
        {
            return None;
        }
        let mut total = 0;
        // SAFETY: The output is valid for the call. An empty card reader fails here and is left out.
        unsafe { GetDiskFreeSpaceExW(&root, None, Some(&mut total), None) }.ok()?;
        let mut label = [0u16; 64];
        // SAFETY: The label buffer is valid for the call and its length is passed.
        let named = unsafe { GetVolumeInformationW(&root, Some(&mut label), None, None, None, None) }.is_ok();
        let end = if named { label.iter().position(|&c| c == 0).unwrap_or(label.len()) } else { 0 };
        Some(Stick { letter, name: String::from_utf16_lossy(&label[..end]).trim().to_owned(), total })
    }).collect()
}

/// Asks Windows to let go of the drive. The error names the app that still uses it, when Windows says so.
pub fn eject(letter: &str) -> Result<(), String> {
    if !candidate(letter, &crate::widgets::disks::system_drive()) { return Err(String::new()); }
    let wanted = Device::open(&format!(r"\\.\{letter}")).filter(Device::removable).and_then(|d| d.number()).ok_or("")?;
    let node = disks().into_iter()
        .find(|path| Device::open(path).and_then(|d| d.number()) == Some(wanted))
        .and_then(|path| node(&path)).ok_or("")?;
    let mut port = 0;
    // SAFETY: Writes one node number and reads no pointers.
    if unsafe { CM_Get_Parent(&mut port, node, 0) } != CR_SUCCESS { return Err(String::new()); }
    let mut why = PNP_VETO_TYPE::default();
    let mut who = [0u16; 260];
    for _ in 0..3 {
        // SAFETY: Both outputs are valid for the call. Passing them keeps Windows from showing its own message.
        if unsafe { CM_Request_Device_EjectW(port, Some(&mut why), Some(&mut who), 0) } == CR_SUCCESS {
            return Ok(());
        }
        // A file that was just copied is often still being written.
        std::thread::sleep(std::time::Duration::from_millis(400));
    }
    let end = who.iter().position(|&c| c == 0).unwrap_or(who.len());
    let who = String::from_utf16_lossy(&who[..end]);
    Err(if [PNP_VetoWindowsApp, PNP_VetoWindowsService].contains(&why) {
        who.rsplit('\\').next().unwrap_or_default().trim_end_matches(".exe").to_owned()
    } else {
        String::new()
    })
}

fn disks() -> Vec<String> {
    let (class, flags) = (&GUID_DEVINTERFACE_DISK, CM_GET_DEVICE_INTERFACE_LIST_PRESENT);
    let mut len = 0;
    // SAFETY: Writes the needed length only.
    if unsafe { CM_Get_Device_Interface_List_SizeW(&mut len, class, PCWSTR::null(), flags) } != CR_SUCCESS {
        return vec![];
    }
    let mut buf = vec![0u16; len as usize];
    // SAFETY: `buf` has the length Windows asked for.
    if unsafe { CM_Get_Device_Interface_ListW(class, PCWSTR::null(), &mut buf, flags) } != CR_SUCCESS {
        return vec![];
    }
    buf.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

fn node(path: &str) -> Option<u32> {
    let mut id = [0u16; 260];
    let mut size = size_of_val(&id) as u32 - 2;
    let (mut kind, mut node) = (DEVPROPTYPE::default(), 0);
    // SAFETY: The buffer keeps its last NUL, and every output is valid for its call.
    unsafe {
        let got = CM_Get_Device_Interface_PropertyW(
            &HSTRING::from(path), &DEVPKEY_Device_InstanceId, &mut kind, Some(id.as_mut_ptr().cast()), &mut size, 0,
        );
        (got == CR_SUCCESS && CM_Locate_DevNodeW(&mut node, PCWSTR(id.as_ptr()), CM_LOCATE_DEVNODE_NORMAL) == CR_SUCCESS)
            .then_some(node)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_non_system_drive_letters_can_be_ejected() {
        for invalid in ["C:", "?", "AA:", "A", "E:/folder", ""] {
            assert!(!super::candidate(invalid, "c:"));
        }
        assert!(super::candidate("E:", "C:"));
    }
}
