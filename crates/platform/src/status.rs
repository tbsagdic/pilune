//! Trạng thái máy cho cụm góc phải: giờ, mạng, âm lượng, pin, micro/camera, bàn phím, khoá máy, hiệu ứng động.
//!
//! Mọi nguồn đều theo sự kiện: một cửa sổ ẩn duy nhất trên luồng giao diện (dùng chung với `wallpaper`)
//! nhận tin của Windows, còn callback của Core Audio, mạng và registry chạy trên luồng của Windows rồi gọi `emit`.

use std::cell::RefCell;
use std::collections::HashSet;
use std::ffi::c_void;
use std::mem::size_of;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering, fence};
use std::sync::{Arc, Condvar, Mutex, Once};

use std::path::Path;
use std::time::Duration;

use pilune_core::data::{Battery, Clock, Net, Privacy, Volume};
use pilune_core::msg::{Emit, Event};
use windows::Win32::Foundation::{
    CloseHandle, E_NOINTERFACE, E_POINTER, ERROR_BUFFER_OVERFLOW, ERROR_INSUFFICIENT_BUFFER,
    ERROR_SUCCESS, FILETIME, HANDLE, HINSTANCE, HWND, INVALID_HANDLE_VALUE,
    LPARAM, LRESULT, PROPERTYKEY, S_OK, SYSTEMTIME, WPARAM,
};
use windows::Win32::Globalization::LCIDToLocaleName;
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Vtbl,
    IAudioMeterInformation,
};
use windows::Win32::Media::Audio::{
    AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, EDataFlow, ERole, IMMDevice,
    IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Vtbl, MMDeviceEnumerator,
    PlaySoundW, SND_ALIAS, SND_ASYNC, eConsole, eRender,
};
use windows::Win32::NetworkManagement::IpHelper::{
    CancelMibChangeNotify2, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST,
    GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, GetIfEntry2,
    IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211, IP_ADAPTER_ADDRESSES_LH, MIB_IF_ROW2,
    MIB_IPFORWARD_ROW2, MIB_IPINTERFACE_ROW, MIB_NOTIFICATION_TYPE, NotifyIpInterfaceChange,
    NotifyRouteChange2,
};
use windows::Win32::NetworkManagement::Ndis::{
    IfOperStatusUp, NdisPhysicalMediumNative802_11, NdisPhysicalMediumWirelessLan,
};
use windows::Win32::NetworkManagement::WiFi::{
    L2_NOTIFICATION_DATA, WLAN_CONNECTION_ATTRIBUTES, WLAN_INTERFACE_INFO_LIST,
    WLAN_NOTIFICATION_ACM, WLAN_NOTIFICATION_MSM, WLAN_NOTIFICATION_SOURCE_ACM,
    WLAN_NOTIFICATION_SOURCE_MSM, WLAN_NOTIFICATION_SOURCE_NONE, WlanCloseHandle,
    WlanEnumInterfaces, WlanFreeMemory, WlanOpenHandle, WlanQueryInterface,
    WlanRegisterNotification, wlan_interface_state_connected, wlan_intf_opcode_current_connection,
    wlan_notification_acm_connection_complete, wlan_notification_acm_disconnected,
    wlan_notification_acm_interface_arrival, wlan_notification_acm_interface_removal,
    wlan_notification_acm_network_not_available, wlan_notification_acm_operational_state_change,
    wlan_notification_msm_adapter_removal, wlan_notification_msm_connected,
    wlan_notification_msm_disconnected, wlan_notification_msm_radio_state_change,
    wlan_notification_msm_signal_quality_change,
};
use windows::Win32::Networking::WinSock::AF_UNSPEC;
use windows::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FindCloseChangeNotification,
    FindFirstChangeNotificationW, FindNextChangeNotification, GetFileVersionInfoSizeW,
    GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::Storage::Packaging::Appx::GetPackageFamilyName;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{
    GetSystemPowerStatus, HPOWERNOTIFY, POWERBROADCAST_SETTING, RegisterPowerSettingNotification,
    RegisterSuspendResumeNotification, SYSTEM_POWER_STATUS, UnregisterPowerSettingNotification,
    UnregisterSuspendResumeNotification,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_NOTIFY, KEY_READ, REG_NOTIFY_CHANGE_LAST_SET,
    REG_NOTIFY_CHANGE_NAME, REG_NOTIFY_THREAD_AGNOSTIC, RRF_RT_REG_DWORD, RRF_RT_REG_QWORD,
    RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW, RegNotifyChangeKeyValue, RegOpenKeyExW,
};
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::SystemServices::{
    GUID_ACDC_POWER_SOURCE, GUID_BATTERY_PERCENTAGE_REMAINING, GUID_CONSOLE_DISPLAY_STATE,
    GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS,
};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentThreadId, INFINITE, OpenProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW,
    RegisterWaitForSingleObject, UnregisterWaitEx, WT_EXECUTEDEFAULT, WT_EXECUTEINWAITTHREAD, WT_EXECUTEONLYONCE,
};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, GetKeyboardLayoutList, HKL, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS,
    KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_LWIN, VK_SPACE,
};
use windows::Win32::UI::Shell::SHLoadIndirectString;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DEVICE_NOTIFY_WINDOW_HANDLE, DefWindowProcW, DestroyWindow,
    EVENT_OBJECT_FOCUS, EVENT_SYSTEM_FOREGROUND, EnumWindows, GW_OWNER, GUITHREADINFO, GWL_EXSTYLE, GetForegroundWindow, GetGUIThreadInfo, GetWindow,
    GetWindowLongW, GetWindowThreadProcessId, IsWindowVisible, KillTimer, PBT_APMPOWERSTATUSCHANGE,
    PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PBT_POWERSETTINGCHANGE, PostMessageW,
    RegisterClassW, SPI_GETCLIENTAREAANIMATION, SPI_SETDESKWALLPAPER,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetCoalescableTimer, SetTimer, SystemParametersInfoW,
    WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_APP, WM_INPUTLANGCHANGE,
    WM_POWERBROADCAST, WM_SETTINGCHANGE, WM_TIMECHANGE, WM_TIMER,
    WM_WTSSESSION_CHANGE, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
    WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};
use windows::core::{BOOL, GUID, HSTRING, HRESULT, IUnknown, IUnknown_Vtbl, Interface, PCWSTR, PWSTR, w};

use crate::worker::Worker;

/// Ngữ cảnh riêng của Pilune khi gọi `set_volume`, để callback Core Audio không dội ngược gây giật.
const PILUNE_VOLUME_CTX: GUID = GUID::from_u128(0x7c8e_5a3d_91b4_4f20_a83c_51e6_90d2_4b17);

const HOST_CLASS: PCWSTR = w!("Pilune.StatusHost");
const TIMER_CLOCK: usize = 1;
const TIMER_WALLPAPER: usize = 2;
const TIMER_KEYBOARD: usize = 3;
const KEYBOARD_REREAD_MS: u32 = 80;
const KEYBOARD_REREADS: u8 = 5;
const WALLPAPER_DEBOUNCE_MS: u32 = 300;
const CLOCK_COALESCE_MS: u32 = 500;
const WM_APP_AUDIO_REBIND: u32 = WM_APP + 1;
const WM_APP_DROP_STATUS: u32 = WM_APP + 2;
const WM_APP_DROP_WALLPAPER: u32 = WM_APP + 3;
const WM_APP_WALLPAPER: u32 = WM_APP + 4;
const WM_APP_LAYOUT: u32 = WM_APP + 6;
static LAYOUT_HOST: AtomicIsize = AtomicIsize::new(0);
const WM_APP_DROP_RESUME: u32 = WM_APP + 5;

static NEXT_TOKEN: AtomicU64 = AtomicU64::new(1);
static REGISTER_CLASS: Once = Once::new();
/// Cờ đọc không khoá cho hook bàn phím biết máy có loa mặc định hay không.
static HAS_AUDIO_OUTPUT: AtomicBool = AtomicBool::new(false);

pub(crate) fn has_audio_output() -> bool {
    HAS_AUDIO_OUTPUT.load(Ordering::Relaxed)
}

/// Khởi tạo COM STA trên luồng hiện tại và tự `CoUninitialize` đúng quy tắc khi rơi khỏi phạm vi.
pub(crate) struct ComGuard(bool);

impl ComGuard {
    pub(crate) fn init() -> Self {
        // SAFETY: Khởi tạo COM STA trên luồng hiện tại; chỉ gọi CoUninitialize khi trả S_OK/S_FALSE.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        Self(hr.is_ok())
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: Khớp 1-1 với lời gọi CoInitializeEx thành công trong ComGuard::init.
            unsafe { CoUninitialize() };
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn utf16_z(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Gói handle Win32 để giữ trong struct `Send` sau khi đã đồng bộ huỷ an toàn.
#[derive(Clone, Copy)]
struct RawHandle(isize);

impl RawHandle {
    const INVALID: Self = Self(0);

    fn from_handle(h: HANDLE) -> Self {
        Self(h.0 as isize)
    }

    fn as_handle(self) -> HANDLE {
        HANDLE(self.0 as *mut c_void)
    }

    fn is_valid(self) -> bool {
        self.0 != 0 && self.as_handle() != INVALID_HANDLE_VALUE
    }
}

#[derive(Clone, Copy)]
struct RawHkey(isize);

impl RawHkey {
    fn from_hkey(h: HKEY) -> Self {
        Self(h.0 as isize)
    }

    fn as_hkey(self) -> HKEY {
        HKEY(self.0 as *mut c_void)
    }

    fn is_valid(self) -> bool {
        self.0 != 0
    }
}

// ================================================================================================
// Cửa sổ ẩn dùng chung trên luồng giao diện (Status + Wallpaper)
// ================================================================================================

struct PeakCache {
    meter: IAudioMeterInformation,
    _com: ComGuard,
}

struct HostInner {
    hwnd: HWND,
    status_slots: Vec<Rc<RefCell<StatusUi>>>,
    wallpaper_slots: Vec<(u64, Rc<dyn Fn()>)>,
    resume_slots: Vec<(u64, Rc<dyn Fn()>)>,
    layout_hooks: [Option<HWINEVENTHOOK>; 2],
    peak: Option<PeakCache>,
}

thread_local! {
    static HOST: RefCell<Option<HostInner>> = const { RefCell::new(None) };
    /// Còn đọc lại bàn phím bao nhiêu lần sau khi Windows báo đổi.
    static KEYBOARD_READS: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}

fn ensure_host_hwnd() -> Option<HWND> {
    HOST.with(|cell| {
        if let Some(inner) = cell.borrow().as_ref() {
            return Some(inner.hwnd);
        }
        let hwnd = create_host_window()?;
        *cell.borrow_mut() = Some(HostInner {
            hwnd,
            status_slots: Vec::new(),
            wallpaper_slots: Vec::new(),
            resume_slots: Vec::new(),
            layout_hooks: [None; 2],
            peak: None,
        });
        Some(hwnd)
    })
}

/// Dừng sóng hoặc đổi thiết bị thì trả bộ đo ngay trên chính luồng đã mở.
pub fn release_peak() {
    let meter = HOST.with_borrow_mut(|host| host.as_mut()?.peak.take());
    drop(meter);
}

fn create_host_window() -> Option<HWND> {
    // SAFETY: Đăng ký lớp cửa sổ tĩnh một lần cho tiến trình.
    let hinst = unsafe { HINSTANCE(GetModuleHandleW(None).ok()?.0) };
    REGISTER_CLASS.call_once(|| {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(host_wnd_proc),
            hInstance: hinst,
            lpszClassName: HOST_CLASS,
            ..Default::default()
        };
        // SAFETY: Tên lớp tĩnh và hàm xử lý cửa sổ sống suốt tiến trình.
        unsafe {
            let _ = RegisterClassW(&wc);
        }
    });
    // Cửa sổ top-level ẩn (không dùng HWND_MESSAGE) để nhận đủ tin quảng bá WM_SETTINGCHANGE,
    // WM_TIMECHANGE, WM_POWERBROADCAST và WM_WTSSESSION_CHANGE.
    // SAFETY: Tạo cửa sổ ẩn 0×0 không hiện trên taskbar và không cướp tiêu điểm.
    unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            HOST_CLASS,
            None,
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinst),
            None,
        )
        .ok()
    }
}

fn maybe_destroy_host() {
    let to_destroy = HOST.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let inner = borrow.as_mut()?;
        if inner.status_slots.is_empty() && inner.wallpaper_slots.is_empty() && inner.resume_slots.is_empty() {
            inner.peak = None;
            for hook in inner.layout_hooks.into_iter().flatten() {
                // SAFETY: Gỡ WinEventHook do chính luồng này cài.
                unsafe {
                    let _ = UnhookWinEvent(hook);
                }
            }
            let hwnd = inner.hwnd;
            *borrow = None;
            Some(hwnd)
        } else {
            None
        }
    });
    if let Some(hwnd) = to_destroy {
        // SAFETY: Đã bỏ mọi khoá RefCell trước khi gọi DestroyWindow trên luồng chủ sở hữu.
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}

/// Return the host that can receive delayed keyboard updates.
fn sync_fg_hook_on_ui_thread(multiple: bool) -> Option<HWND> {
    HOST.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let inner = borrow.as_mut()?;
        let need_hook = multiple && !inner.status_slots.is_empty();
        if need_hook {
            LAYOUT_HOST.store(inner.hwnd.0 as isize, Ordering::Release);
        } else {
            let _ = LAYOUT_HOST.compare_exchange(inner.hwnd.0 as isize, 0, Ordering::AcqRel, Ordering::Acquire);
        }
        if !need_hook && KEYBOARD_READS.replace(0) != 0 {
            // SAFETY: Timer belongs to the hidden window on this thread.
            unsafe {
                let _ = KillTimer(Some(inner.hwnd), TIMER_KEYBOARD);
            }
        }
        // Focus can move to a different input thread without changing the UWP frame.
        // Subscribe separately so unrelated accessibility events never wake the host.
        let events = [EVENT_SYSTEM_FOREGROUND, EVENT_OBJECT_FOCUS];
        for (slot, event) in inner.layout_hooks.iter_mut().zip(events) {
            if need_hook && slot.is_none() {
                // SAFETY: The UI thread owns the callback and removes both hooks before teardown.
                let hook = unsafe {
                    SetWinEventHook(
                        event, event, None, Some(fg_win_event_proc), 0, 0,
                        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                    )
                };
                if !hook.is_invalid() {
                    *slot = Some(hook);
                }
            } else if !need_hook && let Some(hook) = slot.take() {
                // SAFETY: Installed on this thread and removed exactly once.
                unsafe { let _ = UnhookWinEvent(hook); }
            }
        }
        need_hook.then_some(inner.hwnd)
    })
}

unsafe extern "system" fn fg_win_event_proc(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    // An asynchronous foreground event may refer to an old window or a UWP frame.
    check_keyboard();
}

fn is_wallpaper_setting_change(wparam: usize, lparam: isize) -> bool {
    if wparam == SPI_SETDESKWALLPAPER.0 as usize {
        return true;
    }
    if wparam == 0 && lparam != 0 {
        let ptr = lparam as *const u16;
        let mut len = 0usize;
        // SAFETY: Trong WM_SETTINGCHANGE, lParam khác 0 là chuỗi UTF-16 kết thúc NUL của Windows.
        unsafe {
            while len < 64 && *ptr.add(len) != 0 {
                len += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
            return s.eq_ignore_ascii_case("Control Panel\\Desktop")
                || s.eq_ignore_ascii_case("Desktop");
        }
    }
    false
}

/// Đặt lại bộ hẹn 300 ms để gộp các tin đổi hình nền liên tiếp của Windows.
fn wallpaper_touched(hwnd: HWND) {
    if HOST.with(|c| c.borrow().as_ref().is_some_and(|h| !h.wallpaper_slots.is_empty())) {
        // SAFETY: Hẹn giờ trên cửa sổ ẩn của chính luồng này.
        unsafe {
            let _ = SetTimer(Some(hwnd), TIMER_WALLPAPER, WALLPAPER_DEBOUNCE_MS, None);
        }
    }
}

/// Đính một bộ nghe đổi hình nền vào cửa sổ ẩn dùng chung trên luồng giao diện (gộp trong 300 ms).
pub(crate) struct WallpaperHook {
    /// Đổi riêng hình nền một màn hình thì Windows không gửi tin nào, chỉ ghi vào khoá này.
    _watch: Option<RegWatch>,
    _we_reg: Option<RegWatch>,
    _we_dir: Option<DirWatch>,
    token: u64,
    ui_tid: u32,
    hwnd: isize,
}

pub(crate) fn register_wallpaper_hook(on_change: impl Fn() + 'static) -> Option<WallpaperHook> {
    let hwnd = ensure_host_hwnd()?;
    let token = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
    let cb: Rc<dyn Fn()> = Rc::new(on_change);
    HOST.with(|cell| {
        if let Some(inner) = cell.borrow_mut().as_mut() {
            inner.wallpaper_slots.push((token, cb));
        }
    });
    // SAFETY: Đọc mã luồng hiện tại.
    let ui_tid = unsafe { GetCurrentThreadId() };
    let host = hwnd.0 as isize;
    let post: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        // SAFETY: Chỉ gửi một tin số nguyên. Cửa sổ đã huỷ thì Windows trả lỗi, không sao cả.
        unsafe {
            let _ = PostMessageW(Some(HWND(host as *mut c_void)), WM_APP_WALLPAPER, WPARAM(0), LPARAM(0));
        }
    });
    let watch = RegWatch::start(HKEY_CURRENT_USER, r"Control Panel\Desktop", false, Arc::new(AtomicBool::new(false)), {
        let post = post.clone();
        move || post()
    });
    let (we_reg, we_dir) = crate::wallpaper_engine::install_dir().map_or((None, None), |dir| {
        let (on_reg, on_file) = (post.clone(), post.clone());
        let dead = Arc::new(AtomicBool::new(false));
        // Wallpaper Engine writes to its key as it starts, and to config.json when the wallpaper changes.
        let reg = RegWatch::start(HKEY_CURRENT_USER, r"Software\WallpaperEngine", false, dead, move || on_reg());
        (reg, DirWatch::start(&dir, move || on_file()))
    });
    Some(WallpaperHook { _watch: watch, _we_reg: we_reg, _we_dir: we_dir, token, ui_tid, hwnd: host })
}

fn remove_wallpaper_slot(token: u64) {
    let kill_hwnd = HOST.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let inner = borrow.as_mut()?;
        inner.wallpaper_slots.retain(|(t, _)| *t != token);
        inner.wallpaper_slots.is_empty().then_some(inner.hwnd)
    });
    if let Some(hwnd) = kill_hwnd {
        // SAFETY: Không còn bộ nghe hình nền nào, huỷ bộ hẹn gộp 300 ms.
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_WALLPAPER);
        }
    }
    maybe_destroy_host();
}

impl Drop for WallpaperHook {
    fn drop(&mut self) {
        // SAFETY: Kiểm tra có đang ở cùng luồng giao diện tạo cửa sổ ẩn không.
        if unsafe { GetCurrentThreadId() } == self.ui_tid {
            remove_wallpaper_slot(self.token);
        } else if self.hwnd != 0 {
            // SAFETY: Báo luồng giao diện gỡ slot và huỷ cửa sổ nếu trống.
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(self.hwnd as *mut c_void)),
                    WM_APP_DROP_WALLPAPER,
                    WPARAM(self.token as usize),
                    LPARAM(0),
                );
            }
        }
    }
}

/// Đính một bộ nghe máy ngủ dậy (`PBT_APMRESUMEAUTOMATIC` / `PBT_APMRESUMESUSPEND`) vào cửa sổ ẩn dùng chung.
pub(crate) struct ResumeHook {
    token: u64,
    ui_tid: u32,
    hwnd: isize,
}

pub(crate) fn register_resume_hook(on_resume: impl Fn() + 'static) -> Option<ResumeHook> {
    let hwnd = ensure_host_hwnd()?;
    let token = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
    let cb: Rc<dyn Fn()> = Rc::new(on_resume);
    HOST.with(|cell| {
        if let Some(inner) = cell.borrow_mut().as_mut() {
            inner.resume_slots.push((token, cb));
        }
    });
    // SAFETY: Đọc mã luồng hiện tại.
    let ui_tid = unsafe { GetCurrentThreadId() };
    Some(ResumeHook { token, ui_tid, hwnd: hwnd.0 as isize })
}

fn remove_resume_slot(token: u64) {
    HOST.with(|cell| {
        if let Some(inner) = cell.borrow_mut().as_mut() {
            inner.resume_slots.retain(|(t, _)| *t != token);
        }
    });
    maybe_destroy_host();
}

impl Drop for ResumeHook {
    fn drop(&mut self) {
        // SAFETY: Kiểm tra có đang ở cùng luồng giao diện tạo cửa sổ ẩn không.
        if unsafe { GetCurrentThreadId() } == self.ui_tid {
            remove_resume_slot(self.token);
        } else if self.hwnd != 0 {
            // SAFETY: Báo luồng giao diện gỡ slot và huỷ cửa sổ nếu trống.
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(self.hwnd as *mut c_void)),
                    WM_APP_DROP_RESUME,
                    WPARAM(self.token as usize),
                    LPARAM(0),
                );
            }
        }
    }
}

fn remove_status_slot(token: u64) {
    let (removed, kill_clock_hwnd) = HOST.with(|cell| {
        let mut borrow = cell.borrow_mut();
        let Some(inner) = borrow.as_mut() else {
            return (None, None);
        };
        let Some(pos) = inner.status_slots.iter().position(|s| s.borrow().token == token) else {
            return (None, None);
        };
        let slot = inner.status_slots.remove(pos);
        let kill_hwnd = inner.status_slots.is_empty().then_some(inner.hwnd);
        (Some(slot), kill_hwnd)
    });
    if let Some(hwnd) = kill_clock_hwnd {
        // SAFETY: Chỉ huỷ bộ hẹn đồng hồ khi không còn Status nào trên cửa sổ ẩn này.
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_CLOCK);
        }
    }
    if let Some(slot) = removed {
        slot.borrow_mut().teardown();
    }
    sync_fg_hook_on_ui_thread(keyboard_layout_count() >= 2);
    maybe_destroy_host();
}

unsafe extern "system" fn host_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TIMER => {
            if wparam.0 == TIMER_CLOCK {
                let slots = HOST.with(|c| {
                    c.borrow()
                        .as_ref()
                        .map(|h| h.status_slots.clone())
                        .unwrap_or_default()
                });
                for slot in slots {
                    let ev = slot.borrow_mut().on_clock_timer();
                    if let Some((emit, clock)) = ev {
                        emit(Event::Clock(clock));
                    }
                }
                return LRESULT(0);
            }
            if wparam.0 == TIMER_KEYBOARD {
                let Some(left) = KEYBOARD_READS.get().checked_sub(1) else {
                    return LRESULT(0); // Already queued when the timer was cancelled.
                };
                KEYBOARD_READS.set(left);
                if left == 0 {
                    // SAFETY: Gỡ hẹn giờ của chính cửa sổ này.
                    unsafe {
                        let _ = KillTimer(Some(hwnd), TIMER_KEYBOARD);
                    }
                }
                check_keyboard();
                return LRESULT(0);
            }
            if wparam.0 == TIMER_WALLPAPER {
                // SAFETY: Bộ hẹn một lần cho gộp 300 ms đổi hình nền.
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_WALLPAPER);
                }
                let cbs = HOST.with(|c| {
                    c.borrow()
                        .as_ref()
                        .map(|h| h.wallpaper_slots.iter().map(|(_, f)| f.clone()).collect::<Vec<_>>())
                        .unwrap_or_default()
                });
                for cb in cbs {
                    cb();
                }
                return LRESULT(0);
            }
        }
        WM_TIMECHANGE => {
            let slots = HOST.with(|c| {
                c.borrow()
                    .as_ref()
                    .map(|h| h.status_slots.clone())
                    .unwrap_or_default()
            });
            for slot in slots {
                let ev = slot.borrow_mut().on_clock_forced();
                if let Some((emit, clock)) = ev {
                    emit(Event::Clock(clock));
                }
            }
            return LRESULT(0);
        }
        // DBT_DEVNODES_CHANGED cũng tới khi cắm UPS vào máy trước đó không có pin.
        windows::Win32::UI::WindowsAndMessaging::WM_DEVICECHANGE if wparam.0 == 7 => {
            let slots = HOST.with(|c| c.borrow().as_ref().map(|h| h.status_slots.clone()).unwrap_or_default());
            for slot in slots {
                let ev = slot.borrow_mut().poll_battery();
                if let Some((emit, bat)) = ev {
                    emit(Event::Battery(bat));
                }
            }
        }
        WM_POWERBROADCAST => {
            let slots = HOST.with(|c| {
                c.borrow()
                    .as_ref()
                    .map(|h| h.status_slots.clone())
                    .unwrap_or_default()
            });
            let code = wparam.0 as u32;
            match code {
                PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => {
                    for slot in slots {
                        let reset = {
                            let mut st = slot.borrow_mut();
                            std::mem::take(&mut st.brightness_seen).then(|| st.emit.clone())
                        };
                        if let Some(emit) = reset {
                            emit(Event::Brightness(None));
                        }
                        let (clock_ev, bat_ev) = {
                            let mut st = slot.borrow_mut();
                            (st.on_clock_forced(), has_battery().then(|| st.poll_battery()).flatten())
                        };
                        if let Some((emit, clock)) = clock_ev {
                            emit(Event::Clock(clock));
                        }
                        if let Some((emit, bat)) = bat_ev {
                            emit(Event::Battery(bat));
                        }
                    }
                    let resume_cbs = HOST.with(|c| {
                        c.borrow()
                            .as_ref()
                            .map(|h| h.resume_slots.iter().map(|(_, f)| f.clone()).collect::<Vec<_>>())
                            .unwrap_or_default()
                    });
                    for cb in resume_cbs {
                        cb();
                    }
                }
                PBT_APMPOWERSTATUSCHANGE => {
                    for slot in slots {
                        let ev = slot.borrow_mut().poll_battery();
                        if let Some((emit, bat)) = ev {
                            emit(Event::Battery(bat));
                        }
                    }
                }
                PBT_POWERSETTINGCHANGE if lparam.0 != 0 => {
                    // SAFETY: Windows truyền con trỏ POWERBROADCAST_SETTING hợp lệ suốt WM_POWERBROADCAST.
                    let (guid, display_val) = unsafe {
                        let p = &*(lparam.0 as *const POWERBROADCAST_SETTING);
                        let val = if p.DataLength >= 4 {
                            let bytes = std::slice::from_raw_parts(p.Data.as_ptr(), 4);
                            Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
                        } else {
                            None
                        };
                        (p.PowerSetting, val)
                    };
                    if guid == GUID_BATTERY_PERCENTAGE_REMAINING || guid == GUID_ACDC_POWER_SOURCE {
                        for slot in slots {
                            let ev = slot.borrow_mut().poll_battery();
                            if let Some((emit, bat)) = ev {
                                emit(Event::Battery(bat));
                            }
                        }
                    } else if guid == GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS
                        && let Some(level @ 0..=100) = display_val
                    {
                        for slot in slots {
                            let emit = {
                                let mut st = slot.borrow_mut();
                                st.brightness_seen = true;
                                st.emit.clone()
                            };
                            emit(Event::Brightness(Some(level as u8)));
                        }
                    } else if guid == GUID_CONSOLE_DISPLAY_STATE
                        && let Some(state) = display_val
                    {
                        let off = state == 0;
                        for slot in slots {
                            let ev = slot.borrow_mut().set_display_off(off);
                            if let Some((emit, away)) = ev {
                                emit(Event::Away(away));
                            }
                        }
                    }
                }
                _ => {}
            }
            return LRESULT(1);
        }
        WM_WTSSESSION_CHANGE => {
            let locked = match wparam.0 as u32 {
                WTS_SESSION_LOCK => Some(true),
                WTS_SESSION_UNLOCK => Some(false),
                _ => None,
            };
            if let Some(on) = locked {
                let slots = HOST.with(|c| {
                    c.borrow()
                        .as_ref()
                        .map(|h| h.status_slots.clone())
                        .unwrap_or_default()
                });
                for slot in slots {
                    let ev = slot.borrow_mut().set_session_locked(on);
                    if let Some((emit, away)) = ev {
                        emit(Event::Away(away));
                    }
                }
            }
            return LRESULT(0);
        }
        WM_SETTINGCHANGE => {
            if is_wallpaper_setting_change(wparam.0, lparam.0) {
                wallpaper_touched(hwnd);
            }
            let count = keyboard_layout_count();
            sync_fg_hook_on_ui_thread(count >= 2);
            let keyboard = read_keyboard(count);
            let slots = HOST.with(|c| {
                c.borrow()
                    .as_ref()
                    .map(|h| h.status_slots.clone())
                    .unwrap_or_default()
            });
            for slot in slots {
                let (rm_ev, kb_ev) = {
                    let mut st = slot.borrow_mut();
                    (st.poll_reduced_motion(), st.poll_keyboard(&keyboard))
                };
                if let Some((emit, rm)) = rm_ev {
                    emit(Event::ReducedMotion(rm));
                }
                if let Some((emit, kb)) = kb_ev {
                    emit(Event::Keyboard(kb));
                }
            }
            return LRESULT(0);
        }
        WM_INPUTLANGCHANGE | WM_APP_LAYOUT => {
            keyboard_changed();
        }
        WM_APP_AUDIO_REBIND => {
            release_peak();
            let token = wparam.0 as u64;
            let slot = HOST.with(|c| {
                c.borrow()
                    .as_ref()
                    .and_then(|h| h.status_slots.iter().find(|s| s.borrow().token == token).cloned())
            });
            if let Some(slot) = slot {
                let ev = slot.borrow_mut().rebind_audio();
                if let Some((emit, vol)) = ev {
                    emit(Event::Volume(vol));
                }
            }
            return LRESULT(0);
        }
        WM_APP_DROP_STATUS => {
            remove_status_slot(wparam.0 as u64);
            return LRESULT(0);
        }
        WM_APP_WALLPAPER => {
            wallpaper_touched(hwnd);
            return LRESULT(0);
        }
        WM_APP_DROP_WALLPAPER => {
            remove_wallpaper_slot(wparam.0 as u64);
            return LRESULT(0);
        }
        WM_APP_DROP_RESUME => {
            remove_resume_slot(wparam.0 as u64);
            return LRESULT(0);
        }
        _ => {}
    }
    // SAFETY: Chuyển các tin còn lại cho hàm xử lý mặc định của Windows.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

// ================================================================================================
// Phần trên luồng giao diện của Status (giờ, pin, khoá/tắt màn, hiệu ứng động, bàn phím, Core Audio)
// ================================================================================================

struct StatusUi {
    token: u64,
    hwnd: HWND,
    emit: Emit,
    dead: Arc<AtomicBool>,
    _com: ComGuard,
    wts_registered: bool,
    power_handles: Vec<HPOWERNOTIFY>,
    battery_handles: Vec<HPOWERNOTIFY>,
    suspend_handle: Option<HPOWERNOTIFY>,
    last_clock: Option<Clock>,
    last_battery: Option<Option<Battery>>,
    session_locked: bool,
    display_off: bool,
    last_away: Option<bool>,
    brightness_seen: bool,
    last_reduced: Option<bool>,
    last_keyboard: Option<Option<String>>,
    audio: Option<AudioBinding>,
}

struct AudioBinding {
    enumerator: IMMDeviceEnumerator,
    notif_client: IMMNotificationClient,
    endpoint: Option<IAudioEndpointVolume>,
    vol_callback: IAudioEndpointVolumeCallback,
    last_volume: Arc<Mutex<Option<Volume>>>,
}

/// Asks Windows to send `PBT_POWERSETTINGCHANGE` for `guid` to the window.
///
/// `PowerSettingRegisterNotification` takes only a service or a callback, not a window.
fn register_power(h: HWND, guid: windows::core::GUID, handles: &mut Vec<HPOWERNOTIFY>) {
    // SAFETY: Cửa sổ ẩn còn sống, mỗi đăng ký thành công được gỡ khi dừng.
    if let Ok(reg) = unsafe { RegisterPowerSettingNotification(HANDLE(h.0), &guid, DEVICE_NOTIFY_WINDOW_HANDLE) } {
        handles.push(reg);
    }
}

fn register_battery(h: HWND, handles: &mut Vec<HPOWERNOTIFY>) {
    register_power(h, GUID_BATTERY_PERCENTAGE_REMAINING, handles);
    register_power(h, GUID_ACDC_POWER_SOURCE, handles);
}

impl StatusUi {
    fn arm_clock_timer(&self, sec: u8, millis: u16) {
        // Cộng thêm 20 ms để tránh bộ đếm tick 15,6 ms đánh thức sớm ngay trước giây :00.
        let delay = ms_until_next_minute(sec, millis).saturating_add(20);
        // SAFETY: Bộ hẹn có thể gộp tối đa 500 ms (sai lệch luôn dưới 1 giây).
        unsafe {
            SetCoalescableTimer(
                Some(self.hwnd),
                TIMER_CLOCK,
                delay,
                None,
                CLOCK_COALESCE_MS,
            );
        }
    }

    fn on_clock_timer(&mut self) -> Option<(Emit, Clock)> {
        let (clock, sec, ms) = read_clock();
        self.arm_clock_timer(sec, ms);
        if self.dead.load(Ordering::Acquire) {
            return None;
        }
        let minute_changed = self.last_clock.is_none_or(|prev| {
            prev.year != clock.year
                || prev.month != clock.month
                || prev.day != clock.day
                || prev.hour != clock.hour
                || prev.minute != clock.minute
        });
        if minute_changed {
            self.last_clock = Some(clock);
            Some((self.emit.clone(), clock))
        } else {
            None
        }
    }

    fn on_clock_forced(&mut self) -> Option<(Emit, Clock)> {
        let (clock, sec, ms) = read_clock();
        self.arm_clock_timer(sec, ms);
        if self.dead.load(Ordering::Acquire) || self.last_clock == Some(clock) {
            return None;
        }
        self.last_clock = Some(clock);
        Some((self.emit.clone(), clock))
    }

    fn poll_battery(&mut self) -> Option<(Emit, Option<Battery>)> {
        if self.dead.load(Ordering::Acquire) {
            return None;
        }
        let bat = read_battery();
        if has_battery() && self.battery_handles.is_empty() {
            register_battery(self.hwnd, &mut self.battery_handles);
        } else if !has_battery() {
            for h in self.battery_handles.drain(..) {
                // SAFETY: Chỉ gỡ đăng ký pin của cửa sổ này một lần.
                unsafe { let _ = UnregisterPowerSettingNotification(h); }
            }
        }
        if self.last_battery == Some(bat) {
            return None;
        }
        self.last_battery = Some(bat);
        Some((self.emit.clone(), bat))
    }

    fn set_session_locked(&mut self, locked: bool) -> Option<(Emit, bool)> {
        self.session_locked = locked;
        self.check_away()
    }

    fn set_display_off(&mut self, off: bool) -> Option<(Emit, bool)> {
        self.display_off = off;
        self.check_away()
    }

    fn check_away(&mut self) -> Option<(Emit, bool)> {
        if self.dead.load(Ordering::Acquire) {
            return None;
        }
        let away = self.session_locked || self.display_off;
        if self.last_away == Some(away) {
            return None;
        }
        self.last_away = Some(away);
        Some((self.emit.clone(), away))
    }

    fn poll_reduced_motion(&mut self) -> Option<(Emit, bool)> {
        if self.dead.load(Ordering::Acquire) {
            return None;
        }
        let reduced = read_reduced_motion();
        if self.last_reduced == Some(reduced) {
            return None;
        }
        self.last_reduced = Some(reduced);
        Some((self.emit.clone(), reduced))
    }

    fn poll_keyboard(&mut self, kbd: &Option<String>) -> Option<(Emit, Option<String>)> {
        if self.dead.load(Ordering::Acquire) {
            return None;
        }
        if self.last_keyboard.as_ref() == Some(kbd) {
            return None;
        }
        self.last_keyboard = Some(kbd.clone());
        Some((self.emit.clone(), kbd.clone()))
    }

    fn rebind_audio(&mut self) -> Option<(Emit, Volume)> {
        if self.dead.load(Ordering::Acquire) {
            return None;
        }
        let audio = self.audio.as_mut()?;
        if let Some(old) = audio.endpoint.take() {
            // SAFETY: Gỡ callback khỏi loa mặc định cũ trước khi bỏ tham chiếu.
            unsafe {
                let _ = old.UnregisterControlChangeNotify(&audio.vol_callback);
            }
        }
        let vol = bind_default_endpoint(&audio.enumerator, &audio.vol_callback)
            .map(|(ep, vol)| {
                audio.endpoint = Some(ep);
                vol
            })
            .unwrap_or(Volume { level: 0, muted: true });
        HAS_AUDIO_OUTPUT.store(audio.endpoint.is_some(), Ordering::Release);

        let mut last = audio.last_volume.lock().unwrap();
        if *last == Some(vol) {
            return None;
        }
        *last = Some(vol);
        Some((self.emit.clone(), vol))
    }

    fn teardown(&mut self) {
        self.dead.store(true, Ordering::Release);
        if self.wts_registered {
            self.wts_registered = false;
            // SAFETY: Gỡ đăng ký nhận sự kiện khoá phiên WTS.
            unsafe {
                let _ = WTSUnRegisterSessionNotification(self.hwnd);
            }
        }
        for h in self.power_handles.drain(..).chain(self.battery_handles.drain(..)) {
            // SAFETY: Gỡ từng đăng ký RegisterPowerSettingNotification đã cấp.
            unsafe {
                let _ = UnregisterPowerSettingNotification(h);
            }
        }
        if let Some(h) = self.suspend_handle.take() {
            // SAFETY: Gỡ đăng ký nhận sự kiện ngủ/thức Modern Standby.
            unsafe {
                let _ = UnregisterSuspendResumeNotification(h);
            }
        }
        if let Some(mut audio) = self.audio.take() {
            HAS_AUDIO_OUTPUT.store(false, Ordering::Release);
            if let Some(ep) = audio.endpoint.take() {
                // SAFETY: Gỡ callback âm lượng trước khi thả IAudioEndpointVolume.
                unsafe {
                    let _ = ep.UnregisterControlChangeNotify(&audio.vol_callback);
                }
            }
            // SAFETY: Gỡ IMMNotificationClient khỏi IMMDeviceEnumerator trước khi thả.
            unsafe {
                let _ = audio
                    .enumerator
                    .UnregisterEndpointNotificationCallback(&audio.notif_client);
            }
        }
    }
}

// ================================================================================================
// Core Audio callbacks (chạy trên luồng của Windows, chỉ gọi emit hoặc PostMessageW)
// ================================================================================================

/// Đối tượng COM tối giản dùng trực tiếp vtable của crate `windows` (không cần crate `windows-core` rời).
#[repr(C)]
struct ComObj<V: 'static, T> {
    vtbl: &'static V,
    refs: AtomicU32,
    data: T,
}

unsafe extern "system" fn com_query<V: 'static, T, I: Interface>(
    this: *mut c_void,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    if out.is_null() {
        return E_POINTER;
    }
    if iid.is_null() {
        // SAFETY: `out` vừa kiểm tra khác null.
        unsafe { *out = std::ptr::null_mut() };
        return E_POINTER;
    }
    // SAFETY: `iid` hợp lệ trong lời gọi COM QueryInterface.
    let target = unsafe { *iid };
    if target == IUnknown::IID || target == I::IID {
        // SAFETY: `this` trỏ tới ComObj<V, T> sống; tăng refcount theo quy tắc COM.
        unsafe {
            let obj = &*(this as *const ComObj<V, T>);
            obj.refs.fetch_add(1, Ordering::Relaxed);
            *out = this;
        }
        S_OK
    } else {
        // SAFETY: `out` khác null, ghi null khi không hỗ trợ interface.
        unsafe { *out = std::ptr::null_mut() };
        E_NOINTERFACE
    }
}

unsafe extern "system" fn com_add_ref<V: 'static, T>(this: *mut c_void) -> u32 {
    // SAFETY: `this` trỏ tới ComObj<V, T> sống.
    let obj = unsafe { &*(this as *const ComObj<V, T>) };
    obj.refs.fetch_add(1, Ordering::Relaxed) + 1
}

unsafe extern "system" fn com_release<V: 'static, T>(this: *mut c_void) -> u32 {
    // SAFETY: `this` trỏ tới ComObj<V, T> được cấp phát bằng Box::into_raw; khi ref về 0 thì thu hồi.
    unsafe {
        let prev = (*(this as *const ComObj<V, T>)).refs.fetch_sub(1, Ordering::Release);
        if prev == 1 {
            fence(Ordering::Acquire);
            drop(Box::from_raw(this as *mut ComObj<V, T>));
        }
        prev - 1
    }
}

struct VolumeCbData {
    emit: Emit,
    dead: Arc<AtomicBool>,
    last: Arc<Mutex<Option<Volume>>>,
}

static VOLUME_CB_VTBL: IAudioEndpointVolumeCallback_Vtbl = IAudioEndpointVolumeCallback_Vtbl {
    base__: IUnknown_Vtbl {
        QueryInterface: com_query::<IAudioEndpointVolumeCallback_Vtbl, VolumeCbData, IAudioEndpointVolumeCallback>,
        AddRef: com_add_ref::<IAudioEndpointVolumeCallback_Vtbl, VolumeCbData>,
        Release: com_release::<IAudioEndpointVolumeCallback_Vtbl, VolumeCbData>,
    },
    OnNotify: volume_cb_on_notify,
};

unsafe extern "system" fn volume_cb_on_notify(
    this: *mut c_void,
    pnotify: *mut AUDIO_VOLUME_NOTIFICATION_DATA,
) -> HRESULT {
    if this.is_null() || pnotify.is_null() {
        return S_OK;
    }
    // SAFETY: `this` là ComObj của VolumeCbData; `pnotify` do Core Audio cấp hợp lệ suốt OnNotify.
    let (obj, data) = unsafe {
        (&*(this as *const ComObj<IAudioEndpointVolumeCallback_Vtbl, VolumeCbData>), &*pnotify)
    };
    if obj.data.dead.load(Ordering::Acquire) {
        return S_OK;
    }
    let next = volume_from_scalar(data.fMasterVolume, data.bMuted.as_bool());
    let should_emit = {
        let mut last = obj.data.last.lock().unwrap();
        volume_callback_should_emit(data.guidEventContext, PILUNE_VOLUME_CTX, next, &mut last)
    };
    if should_emit {
        (obj.data.emit)(Event::Volume(next));
    }
    S_OK
}

fn new_volume_callback(
    emit: Emit,
    dead: Arc<AtomicBool>,
    last: Arc<Mutex<Option<Volume>>>,
) -> IAudioEndpointVolumeCallback {
    let raw = Box::into_raw(Box::new(ComObj {
        vtbl: &VOLUME_CB_VTBL,
        refs: AtomicU32::new(1),
        data: VolumeCbData { emit, dead, last },
    })) as *mut c_void;
    // SAFETY: `raw` tuân thủ ABI IAudioEndpointVolumeCallback với refs = 1, giao quyền sở hữu cho wrapper.
    unsafe { IAudioEndpointVolumeCallback::from_raw(raw) }
}

struct DeviceCbData {
    hwnd: isize,
    token: u64,
    dead: Arc<AtomicBool>,
}

static DEVICE_CB_VTBL: IMMNotificationClient_Vtbl = IMMNotificationClient_Vtbl {
    base__: IUnknown_Vtbl {
        QueryInterface: com_query::<IMMNotificationClient_Vtbl, DeviceCbData, IMMNotificationClient>,
        AddRef: com_add_ref::<IMMNotificationClient_Vtbl, DeviceCbData>,
        Release: com_release::<IMMNotificationClient_Vtbl, DeviceCbData>,
    },
    OnDeviceStateChanged: device_cb_state_changed,
    OnDeviceAdded: device_cb_added_or_removed,
    OnDeviceRemoved: device_cb_added_or_removed,
    OnDefaultDeviceChanged: device_cb_default_changed,
    OnPropertyValueChanged: device_cb_prop_changed,
};

unsafe extern "system" fn device_cb_state_changed(
    _this: *mut c_void,
    _id: PCWSTR,
    _state: DEVICE_STATE,
) -> HRESULT {
    S_OK
}

unsafe extern "system" fn device_cb_added_or_removed(_this: *mut c_void, _id: PCWSTR) -> HRESULT {
    S_OK
}

unsafe extern "system" fn device_cb_default_changed(
    this: *mut c_void,
    flow: EDataFlow,
    role: ERole,
    _id: PCWSTR,
) -> HRESULT {
    if this.is_null() {
        return S_OK;
    }
    // SAFETY: `this` là ComObj của DeviceCbData còn sống suốt lời gọi COM.
    let obj = unsafe { &*(this as *const ComObj<IMMNotificationClient_Vtbl, DeviceCbData>) };
    if obj.data.dead.load(Ordering::Acquire) {
        return S_OK;
    }
    // Không gọi lại COM Core Audio ngay trên luồng RPC này để tránh deadlock; báo luồng giao diện đổi loa.
    if flow == eRender && role == eConsole && obj.data.hwnd != 0 {
        // SAFETY: PostMessageW an toàn gọi từ luồng khác tới cửa sổ ẩn.
        unsafe {
            let _ = PostMessageW(
                Some(HWND(obj.data.hwnd as *mut c_void)),
                WM_APP_AUDIO_REBIND,
                WPARAM(obj.data.token as usize),
                LPARAM(0),
            );
        }
    }
    S_OK
}

unsafe extern "system" fn device_cb_prop_changed(
    _this: *mut c_void,
    _id: PCWSTR,
    _key: PROPERTYKEY,
) -> HRESULT {
    S_OK
}

fn new_device_callback(hwnd: isize, token: u64, dead: Arc<AtomicBool>) -> IMMNotificationClient {
    let raw = Box::into_raw(Box::new(ComObj {
        vtbl: &DEVICE_CB_VTBL,
        refs: AtomicU32::new(1),
        data: DeviceCbData { hwnd, token, dead },
    })) as *mut c_void;
    // SAFETY: `raw` tuân thủ ABI IMMNotificationClient với refs = 1, giao quyền sở hữu cho wrapper.
    unsafe { IMMNotificationClient::from_raw(raw) }
}

fn bind_default_endpoint(
    enumerator: &IMMDeviceEnumerator,
    vol_cb: &IAudioEndpointVolumeCallback,
) -> Option<(IAudioEndpointVolume, Volume)> {
    // SAFETY: Đọc loa mặc định (eRender, eConsole), kích hoạt IAudioEndpointVolume và gắn callback.
    unsafe {
        let dev: IMMDevice = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        let ep: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None).ok()?;
        let scalar = ep.GetMasterVolumeLevelScalar().ok()?;
        let muted = ep.GetMute().ok()?.as_bool();
        ep.RegisterControlChangeNotify(vol_cb).ok()?;
        Some((ep, volume_from_scalar(scalar, muted)))
    }
}

fn setup_audio(
    hwnd: HWND,
    token: u64,
    emit: &Emit,
    dead: &Arc<AtomicBool>,
) -> Option<(AudioBinding, Volume)> {
    // SAFETY: Tạo IMMDeviceEnumerator trên luồng giao diện đã khởi tạo COM.
    let enumerator: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()? };
    let last_volume = Arc::new(Mutex::new(None));
    let vol_callback = new_volume_callback(emit.clone(), dead.clone(), last_volume.clone());
    let notif_client = new_device_callback(hwnd.0 as isize, token, dead.clone());
    // SAFETY: Đăng ký nhận thông báo khi người dùng đổi loa mặc định.
    if unsafe { enumerator.RegisterEndpointNotificationCallback(&notif_client) }.is_err() {
        return None;
    }
    let (endpoint, vol) = match bind_default_endpoint(&enumerator, &vol_callback) {
        Some((ep, v)) => (Some(ep), v),
        None => (None, Volume { level: 0, muted: true }),
    };
    HAS_AUDIO_OUTPUT.store(endpoint.is_some(), Ordering::Release);
    *last_volume.lock().unwrap() = Some(vol);
    Some((
        AudioBinding { enumerator, notif_client, endpoint, vol_callback, last_volume },
        vol,
    ))
}

// ================================================================================================
// Theo dõi mạng (NotifyIpInterfaceChange + NotifyRouteChange2 + WLAN + chế độ máy bay)
// ================================================================================================

struct NetCtx {
    worker: Worker,
    emit: Emit,
    dead: Arc<AtomicBool>,
    pending: AtomicBool,
    last: Mutex<Option<Net>>,
}

impl NetCtx {
    fn schedule(self: &Arc<Self>) {
        if self.dead.load(Ordering::Acquire) {
            return;
        }
        if self.pending.swap(true, Ordering::AcqRel) {
            return;
        }
        let ctx = self.clone();
        self.worker.run(move || {
            ctx.pending.store(false, Ordering::Release);
            if ctx.dead.load(Ordering::Acquire) {
                return;
            }
            let net = query_net();
            let changed = {
                let mut last = ctx.last.lock().unwrap();
                if *last == Some(net) {
                    false
                } else {
                    *last = Some(net);
                    true
                }
            };
            if changed && !ctx.dead.load(Ordering::Acquire) {
                (ctx.emit)(Event::Net(net));
            }
        });
    }
}

unsafe extern "system" fn ip_interface_cb(
    caller_ctx: *const c_void,
    _row: *const MIB_IPINTERFACE_ROW,
    _notif: MIB_NOTIFICATION_TYPE,
) {
    if caller_ctx.is_null() {
        return;
    }
    // SAFETY: Con trỏ trỏ tới Arc<NetCtx> sống cho tới sau khi CancelMibChangeNotify2 trả về.
    let ctx = unsafe { &*(caller_ctx as *const NetCtx) };
    schedule_raw_net(ctx);
}

unsafe extern "system" fn ip_route_cb(
    caller_ctx: *const c_void,
    _row: *const MIB_IPFORWARD_ROW2,
    _notif: MIB_NOTIFICATION_TYPE,
) {
    if caller_ctx.is_null() {
        return;
    }
    // SAFETY: Con trỏ trỏ tới Arc<NetCtx> sống cho tới sau khi CancelMibChangeNotify2 trả về.
    let ctx = unsafe { &*(caller_ctx as *const NetCtx) };
    schedule_raw_net(ctx);
}

#[allow(non_upper_case_globals)]
unsafe extern "system" fn wlan_notif_cb(data: *mut L2_NOTIFICATION_DATA, caller_ctx: *mut c_void) {
    if data.is_null() || caller_ctx.is_null() {
        return;
    }
    // SAFETY: Windows cấp L2_NOTIFICATION_DATA hợp lệ trong suốt callback WLAN.
    let (source, code) = unsafe { ((*data).NotificationSource, (*data).NotificationCode) };
    let relevant = if source == WLAN_NOTIFICATION_SOURCE_ACM {
        matches!(
            WLAN_NOTIFICATION_ACM(code as i32),
            wlan_notification_acm_connection_complete
                | wlan_notification_acm_disconnected
                | wlan_notification_acm_interface_arrival
                | wlan_notification_acm_interface_removal
                | wlan_notification_acm_network_not_available
                | wlan_notification_acm_operational_state_change
        )
    } else if source == WLAN_NOTIFICATION_SOURCE_MSM {
        matches!(
            WLAN_NOTIFICATION_MSM(code as i32),
            wlan_notification_msm_connected
                | wlan_notification_msm_disconnected
                | wlan_notification_msm_radio_state_change
                | wlan_notification_msm_signal_quality_change
                | wlan_notification_msm_adapter_removal
        )
    } else {
        false
    };
    if !relevant {
        return;
    }
    // SAFETY: Con trỏ trỏ tới Arc<NetCtx> sống cho tới sau khi WlanCloseHandle trả về.
    let ctx = unsafe { &*(caller_ctx as *const NetCtx) };
    schedule_raw_net(ctx);
}

fn schedule_raw_net(ctx: &NetCtx) {
    if ctx.dead.load(Ordering::Acquire) || ctx.pending.swap(true, Ordering::AcqRel) {
        return;
    }
    // SAFETY: NetCtx nằm trong Arc của NetWatcher và mọi callback đều bị chờ xong trước khi Arc drop;
    // tăng refcount trước khi đưa sang luồng worker.
    let arc = unsafe {
        Arc::increment_strong_count(ctx as *const NetCtx);
        Arc::from_raw(ctx as *const NetCtx)
    };
    let worker = arc.worker.clone();
    worker.run(move || {
        arc.pending.store(false, Ordering::Release);
        if arc.dead.load(Ordering::Acquire) {
            return;
        }
        let net = query_net();
        let changed = {
            let mut last = arc.last.lock().unwrap();
            if *last == Some(net) {
                false
            } else {
                *last = Some(net);
                true
            }
        };
        if changed && !arc.dead.load(Ordering::Acquire) {
            (arc.emit)(Event::Net(net));
        }
    });
}

struct NetWatcher {
    ctx: Arc<NetCtx>,
    ip_handle: RawHandle,
    route_handle: RawHandle,
    wlan_handle: RawHandle,
    radio_watch: Option<RegWatch>,
}

impl NetWatcher {
    fn start(worker: &Worker, emit: &Emit, dead: &Arc<AtomicBool>) -> Self {
        let ctx = Arc::new(NetCtx {
            worker: worker.clone(),
            emit: emit.clone(),
            dead: dead.clone(),
            pending: AtomicBool::new(false),
            last: Mutex::new(None),
        });
        let raw_ctx = Arc::as_ptr(&ctx) as *const c_void;

        let mut ip_h = HANDLE::default();
        // SAFETY: Đăng ký nhận thay đổi giao diện IP; Drop gọi CancelMibChangeNotify2 trước khi thả ctx.
        let ip_handle = unsafe {
            if NotifyIpInterfaceChange(AF_UNSPEC, Some(ip_interface_cb), Some(raw_ctx), 0, &mut ip_h)
                == ERROR_SUCCESS
            {
                RawHandle::from_handle(ip_h)
            } else {
                RawHandle::INVALID
            }
        };

        let mut route_h = HANDLE::default();
        // SAFETY: Đăng ký nhận thay đổi bảng định tuyến (DHCP cấp/thu gateway); Drop huỷ trước khi thả ctx.
        let route_handle = unsafe {
            if NotifyRouteChange2(AF_UNSPEC, Some(ip_route_cb), raw_ctx, 0, &mut route_h)
                == ERROR_SUCCESS
            {
                RawHandle::from_handle(route_h)
            } else {
                RawHandle::INVALID
            }
        };

        let mut negotiated = 0u32;
        let mut wlan_h = HANDLE::default();
        // SAFETY: Mở handle WLAN để nghe sự kiện kết nối và vạch sóng; Drop gỡ và đóng trước khi thả ctx.
        let wlan_handle = unsafe {
            if wlan_ok("WlanOpenHandle", WlanOpenHandle(2, None, &mut negotiated, &mut wlan_h)) {
                let register = |source| WlanRegisterNotification(
                    wlan_h,
                    source,
                    true,
                    Some(wlan_notif_cb),
                    Some(raw_ctx),
                    None,
                    None,
                );
                let rc = register(WLAN_NOTIFICATION_SOURCE_ACM | WLAN_NOTIFICATION_SOURCE_MSM);
                if wlan_ok("WlanRegisterNotification", rc)
                    || (rc == 5 && wlan_ok("WlanRegisterNotification", register(WLAN_NOTIFICATION_SOURCE_ACM)))
                {
                    RawHandle::from_handle(wlan_h)
                } else {
                    wlan_ok("WlanCloseHandle", WlanCloseHandle(wlan_h, None));
                    RawHandle::INVALID
                }
            } else {
                RawHandle::INVALID
            }
        };

        let net_for_radio = ctx.clone();
        let radio_watch = RegWatch::start(
            HKEY_LOCAL_MACHINE,
            r"SYSTEM\CurrentControlSet\Control\RadioManagement",
            false,
            dead.clone(),
            move || net_for_radio.schedule(),
        );

        ctx.schedule();
        Self { ctx, ip_handle, route_handle, wlan_handle, radio_watch }
    }
}

impl Drop for NetWatcher {
    fn drop(&mut self) {
        self.ctx.dead.store(true, Ordering::Release);
        // Huỷ mọi callback và chờ các lần đang chạy kết thúc trước khi thả Arc<NetCtx>.
        self.radio_watch.take();
        if self.wlan_handle.is_valid() {
            let h = self.wlan_handle.as_handle();
            self.wlan_handle = RawHandle::INVALID;
            // SAFETY: Gỡ thông báo và đóng handle WLAN; không giữ khoá nào mà callback dùng.
            unsafe {
                wlan_ok("WlanRegisterNotification", WlanRegisterNotification(
                    h,
                    WLAN_NOTIFICATION_SOURCE_NONE,
                    true,
                    None,
                    None,
                    None,
                    None,
                ));
                wlan_ok("WlanCloseHandle", WlanCloseHandle(h, None));
            }
        }
        if self.route_handle.is_valid() {
            let h = self.route_handle.as_handle();
            self.route_handle = RawHandle::INVALID;
            // SAFETY: Huỷ NotifyRouteChange2 và chờ callback đang chạy xong.
            unsafe {
                let _ = CancelMibChangeNotify2(h);
            }
        }
        if self.ip_handle.is_valid() {
            let h = self.ip_handle.as_handle();
            self.ip_handle = RawHandle::INVALID;
            // SAFETY: Huỷ NotifyIpInterfaceChange và chờ callback đang chạy xong.
            unsafe {
                let _ = CancelMibChangeNotify2(h);
            }
        }
    }
}

type WlanLog = Box<dyn Fn(&str, &str) + Send>;
static WLAN_LOG: Mutex<Option<WlanLog>> = Mutex::new(None);

pub fn set_wlan_logger(log: impl Fn(&str, &str) + Send + 'static) {
    *WLAN_LOG.lock().unwrap() = Some(Box::new(log));
}

pub(crate) fn wlan_ok(api: &'static str, code: u32) -> bool {
    if code == 0 { return true; }
    static SEEN: std::sync::LazyLock<Mutex<HashSet<(&str, u32)>>> = std::sync::LazyLock::new(Default::default);
    if SEEN.lock().unwrap().insert((api, code))
        && let Some(log) = WLAN_LOG.lock().unwrap().as_ref()
    {
        log(api, &code.to_string());
    }
    false
}

pub(crate) fn wifi_profile(id: &windows::core::GUID) -> Option<windows::Networking::Connectivity::ConnectionProfile> {
    use windows::Networking::Connectivity::NetworkInformation;
    NetworkInformation::GetConnectionProfiles().ok()?.into_iter().find(|p| {
        p.IsWlanConnectionProfile() == Ok(true)
            && p.NetworkAdapter().and_then(|a| a.NetworkAdapterId()) == Ok(*id)
    })
}

/// Whether this PC has a Wi-Fi card, even when the WLAN service is stopped.
pub(crate) fn has_wifi_card() -> bool {
    use windows::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2};
    let mut table = std::ptr::null_mut();
    // SAFETY: Windows allocates the table with NumEntries rows. It is freed after the last read.
    unsafe {
        if GetIfTable2(&mut table) != ERROR_SUCCESS || table.is_null() {
            return false;
        }
        let rows = std::slice::from_raw_parts(std::ptr::addr_of!((*table).Table).cast::<MIB_IF_ROW2>(), (*table).NumEntries as usize);
        let found = rows.iter().any(|r| r.Type == IF_TYPE_IEEE80211);
        FreeMibTable(table.cast());
        found
    }
}

fn query_net() -> Net {
    let (has_ethernet, has_wifi_iface) = scan_ip_adapters();
    if has_ethernet {
        return Net::Ethernet;
    }
    if let Some(quality) = query_wlan_signal() {
        return Net::Wifi(wifi_bars(quality));
    }
    if has_wifi_iface {
        return Net::Wifi(0);
    }
    if read_airplane_mode() {
        return Net::Airplane;
    }
    Net::Offline
}

fn scan_ip_adapters() -> (bool, bool) {
    let flags = GAA_FLAG_INCLUDE_GATEWAYS
        | GAA_FLAG_SKIP_ANYCAST
        | GAA_FLAG_SKIP_MULTICAST
        | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size = 16_384u32;
    let mut buf = vec![0u8; size as usize];
    for attempt in 0..3 {
        // SAFETY: Truyền vùng đệm đúng kích thước `size` cho GetAdaptersAddresses.
        let rc = unsafe {
            GetAdaptersAddresses(
                AF_UNSPEC.0 as u32,
                flags,
                None,
                Some(buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>()),
                &mut size,
            )
        };
        if rc == ERROR_SUCCESS.0 {
            break;
        }
        if rc == ERROR_BUFFER_OVERFLOW.0 && attempt < 2 {
            buf.resize(size as usize, 0);
            continue;
        }
        return (false, false);
    }

    let mut has_ethernet = false;
    let mut has_wifi = false;
    let mut ptr = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
    while !ptr.is_null() {
        // SAFETY: Con trỏ nằm trong vùng đệm hợp lệ do GetAdaptersAddresses ghi.
        let a = unsafe { &*ptr };
        if a.OperStatus == IfOperStatusUp && !a.FirstGatewayAddress.is_null() {
            if a.IfType == IF_TYPE_ETHERNET_CSMACD {
                // Kiểm tra card mạng phần cứng có cổng kết nối thật, loại bỏ vEthernet (WSL/Hyper-V/VPN).
                let mut row = MIB_IF_ROW2 { InterfaceLuid: a.Luid, ..Default::default() };
                // SAFETY: Đọc MIB_IF_ROW2 theo InterfaceLuid hợp lệ.
                if unsafe { GetIfEntry2(&mut row) } == ERROR_SUCCESS {
                    let flags_bits = row.InterfaceAndOperStatusFlags._bitfield;
                    let is_hw = (flags_bits & 0x01) != 0;
                    let is_filter = (flags_bits & 0x02) != 0;
                    let has_connector = (flags_bits & 0x04) != 0;
                    let not_connected = (flags_bits & 0x10) != 0;
                    let is_wireless = row.PhysicalMediumType == NdisPhysicalMediumNative802_11
                        || row.PhysicalMediumType == NdisPhysicalMediumWirelessLan;
                    if is_hw && !is_filter && has_connector && !not_connected && !is_wireless {
                        has_ethernet = true;
                    }
                }
            } else if a.IfType == IF_TYPE_IEEE80211 {
                has_wifi = true;
            }
        }
        ptr = a.Next;
    }
    (has_ethernet, has_wifi)
}

fn query_wlan_signal() -> Option<u32> {
    let mut negotiated = 0u32;
    let mut client = HANDLE::default();
    // SAFETY: Mở handle ngắn hạn trên luồng worker để truy vấn vạch sóng WLAN hiện tại.
    if !wlan_ok("WlanOpenHandle", unsafe { WlanOpenHandle(2, None, &mut negotiated, &mut client) }) {
        return None;
    }
    let mut best: Option<u32> = None;
    let mut list_ptr: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
    // SAFETY: Liệt kê các card WLAN và giải phóng bộ nhớ bằng WlanFreeMemory.
    unsafe {
        if wlan_ok("WlanEnumInterfaces", WlanEnumInterfaces(client, None, &mut list_ptr)) && !list_ptr.is_null()
        {
            let count = (*list_ptr).dwNumberOfItems as usize;
            let items = std::slice::from_raw_parts((*list_ptr).InterfaceInfo.as_ptr(), count);
            for info in items {
                if info.isState != wlan_interface_state_connected {
                    continue;
                }
                let mut data_size = 0u32;
                let mut data_ptr: *mut c_void = std::ptr::null_mut();
                let rc = WlanQueryInterface(
                    client,
                    &info.InterfaceGuid,
                    wlan_intf_opcode_current_connection,
                    None,
                    &mut data_size,
                    &mut data_ptr,
                    None,
                );
                if rc == 5 && let Some(bars) = wifi_profile(&info.InterfaceGuid)
                    .and_then(|p| p.GetSignalBars().ok()?.Value().ok())
                {
                    let q = u32::from(bars.saturating_sub(1).min(3)) * 25;
                    best = Some(best.map_or(q, |b| b.max(q)));
                }
                if wlan_ok("WlanQueryInterface(current)", rc) && !data_ptr.is_null() {
                    if (data_size as usize) >= size_of::<WLAN_CONNECTION_ATTRIBUTES>() {
                        let attrs = &*(data_ptr as *const WLAN_CONNECTION_ATTRIBUTES);
                        let q = attrs.wlanAssociationAttributes.wlanSignalQuality;
                        best = Some(best.map_or(q, |b| b.max(q)));
                    }
                    WlanFreeMemory(data_ptr);
                }
            }
            WlanFreeMemory(list_ptr.cast());
        }
        wlan_ok("WlanCloseHandle", WlanCloseHandle(client, None));
    }
    best
}

fn read_airplane_mode() -> bool {
    read_reg_u32(
        HKEY_LOCAL_MACHINE,
        r"SYSTEM\CurrentControlSet\Control\RadioManagement",
        "SystemRadioState",
    ) == Some(1)
}

// ================================================================================================
// Theo dõi registry bằng RegNotifyChangeKeyValue + RegisterWaitForSingleObject (không tạo luồng)
// ================================================================================================

struct RegWatchCtx {
    hkey: RawHkey,
    event: RawHandle,
    subtree: bool,
    dead: Arc<AtomicBool>,
    on_change: Box<dyn Fn() + Send + Sync>,
}

pub(crate) struct RegWatch {
    ctx: Arc<RegWatchCtx>,
    wait_handle: RawHandle,
}

impl RegWatch {
    pub(crate) fn start(
        root: HKEY,
        subkey: &str,
        subtree: bool,
        dead: Arc<AtomicBool>,
        on_change: impl Fn() + Send + Sync + 'static,
    ) -> Option<Self> {
        let sub_w = wide(subkey);
        let mut hkey = HKEY::default();
        // SAFETY: Mở khoá registry chỉ đọc với quyền nhận thông báo thay đổi.
        if unsafe {
            RegOpenKeyExW(
                root,
                PCWSTR(sub_w.as_ptr()),
                Some(0),
                KEY_READ | KEY_NOTIFY,
                &mut hkey,
            )
        } != ERROR_SUCCESS
        {
            return None;
        }
        // SAFETY: Tạo sự kiện auto-reset vô danh cho RegNotifyChangeKeyValue.
        let Ok(event) = (unsafe { CreateEventW(None, false, false, PCWSTR::null()) }) else {
            // SAFETY: Đóng HKEY vừa mở khi tạo sự kiện thất bại.
            unsafe {
                let _ = RegCloseKey(hkey);
            }
            return None;
        };

        let ctx = Arc::new(RegWatchCtx {
            hkey: RawHkey::from_hkey(hkey),
            event: RawHandle::from_handle(event),
            subtree,
            dead,
            on_change: Box::new(on_change),
        });
        if !arm_reg_notify(&ctx) {
            // SAFETY: Đóng tài nguyên vừa tạo khi RegNotifyChangeKeyValue thất bại.
            unsafe {
                let _ = RegCloseKey(hkey);
                let _ = CloseHandle(event);
            }
            return None;
        }

        let mut wait_h = HANDLE::default();
        // SAFETY: Đăng ký chờ trên thread pool của Windows; Drop gọi UnregisterWaitEx(INVALID_HANDLE_VALUE) trước khi thả ctx.
        if unsafe {
            RegisterWaitForSingleObject(
                &mut wait_h,
                event,
                Some(reg_wait_cb),
                Some(Arc::as_ptr(&ctx) as *const c_void),
                INFINITE,
                WT_EXECUTEDEFAULT,
            )
        }
        .is_err()
        {
            // SAFETY: Đóng HKEY và event khi đăng ký chờ thất bại.
            unsafe {
                let _ = RegCloseKey(hkey);
                let _ = CloseHandle(event);
            }
            return None;
        }
        Some(Self { ctx, wait_handle: RawHandle::from_handle(wait_h) })
    }
}

fn arm_reg_notify(ctx: &RegWatchCtx) -> bool {
    let filter = REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_THREAD_AGNOSTIC;
    // SAFETY: REG_NOTIFY_THREAD_AGNOSTIC giữ đăng ký độc lập với tuổi đời luồng thread-pool gọi nó.
    unsafe {
        RegNotifyChangeKeyValue(
            ctx.hkey.as_hkey(),
            ctx.subtree,
            filter,
            Some(ctx.event.as_handle()),
            true,
        ) == ERROR_SUCCESS
    }
}

unsafe extern "system" fn reg_wait_cb(param: *mut c_void, _timed_out: u8) {
    if param.is_null() {
        return;
    }
    // SAFETY: Con trỏ trỏ tới Arc<RegWatchCtx> sống cho tới sau UnregisterWaitEx trong Drop.
    let ctx = unsafe { &*(param as *const RegWatchCtx) };
    if ctx.dead.load(Ordering::Acquire) {
        return;
    }
    // Gắn lại trước khi đọc để không bỏ lỡ thay đổi xảy ra ngay trong lúc đang đọc.
    let _ = arm_reg_notify(ctx);
    (ctx.on_change)();
}

impl Drop for RegWatch {
    fn drop(&mut self) {
        if self.wait_handle.is_valid() {
            let wh = self.wait_handle.as_handle();
            self.wait_handle = RawHandle::INVALID;
            // SAFETY: Chờ mọi callback đang chạy kết thúc trước khi đóng HKEY và thả ctx.
            unsafe {
                let _ = UnregisterWaitEx(wh, Some(INVALID_HANDLE_VALUE));
            }
        }
        if self.ctx.hkey.is_valid() {
            // SAFETY: Đóng khoá registry (tự huỷ mọi RegNotifyChangeKeyValue còn treo).
            unsafe {
                let _ = RegCloseKey(self.ctx.hkey.as_hkey());
            }
        }
        if self.ctx.event.is_valid() {
            // SAFETY: Đóng handle sự kiện sau khi UnregisterWaitEx đã trả về.
            unsafe {
                let _ = CloseHandle(self.ctx.event.as_handle());
            }
        }
    }
}

// ================================================================================================
// Folder watch: FindFirstChangeNotificationW + RegisterWaitForSingleObject, no thread of its own
// ================================================================================================

struct DirWatchCtx {
    handle: RawHandle,
    /// Thread pool wait, 0 once somebody has taken the job of unregistering it.
    wait: AtomicIsize,
    on_change: Box<dyn Fn() + Send + Sync>,
}

/// Calls back, on a thread pool wait thread, when a file directly inside the folder changes.
struct DirWatch(Arc<DirWatchCtx>);

impl DirWatch {
    fn start(dir: &Path, on_change: impl Fn() + Send + Sync + 'static) -> Option<Self> {
        let filter = FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME;
        // SAFETY: The path is NUL-terminated UTF-16 that outlives the call.
        let handle = unsafe { FindFirstChangeNotificationW(&HSTRING::from(dir.as_os_str()), false, filter) }.ok()?;
        // From here on Drop closes the handle.
        let watch = Self(Arc::new(DirWatchCtx {
            handle: RawHandle::from_handle(handle),
            wait: AtomicIsize::new(0),
            on_change: Box::new(on_change),
        }));
        let mut wait = HANDLE::default();
        let ctx = Arc::as_ptr(&watch.0) as *const c_void;
        // The change handle stays signaled until it is armed again, so the callback runs on the wait thread itself.
        // SAFETY: Drop unregisters the wait and waits for running callbacks before it frees `ctx`.
        unsafe { RegisterWaitForSingleObject(&mut wait, handle, Some(dir_wait_cb), Some(ctx), INFINITE, WT_EXECUTEINWAITTHREAD) }.ok()?;
        watch.0.wait.store(wait.0 as isize, Ordering::Release);
        Some(watch)
    }
}

unsafe extern "system" fn dir_wait_cb(param: *mut c_void, _timed_out: u8) {
    // SAFETY: `param` is the DirWatchCtx, alive until Drop has unregistered this wait.
    let ctx = unsafe { &*(param as *const DirWatchCtx) };
    // SAFETY: The handle stays open until Drop closes it.
    let armed = unsafe { FindNextChangeNotification(ctx.handle.as_handle()) }.is_ok();
    (ctx.on_change)();
    if !armed {
        // The folder is gone and the handle stays signaled: stop, or this would run forever.
        let wait = ctx.wait.swap(0, Ordering::AcqRel);
        if wait != 0 {
            // SAFETY: The swap makes this the only unregister. `None` does not wait for this very callback.
            unsafe { let _ = UnregisterWaitEx(HANDLE(wait as *mut c_void), None); }
        }
    }
}

impl Drop for DirWatch {
    fn drop(&mut self) {
        let wait = self.0.wait.swap(0, Ordering::AcqRel);
        // SAFETY: The swap makes this the only unregister, and it waits for running callbacks before the handle closes.
        unsafe {
            if wait != 0 { let _ = UnregisterWaitEx(HANDLE(wait as *mut c_void), Some(INVALID_HANDLE_VALUE)); }
            let _ = FindCloseChangeNotification(self.0.handle.as_handle());
        }
    }
}

// ================================================================================================
// Theo dõi quyền riêng tư (micro và camera) + lọc tiến trình đã đóng đột ngột
// ================================================================================================

const REG_MIC: &str =
    r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";
const REG_CAM: &str =
    r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam";

struct ProcExitWatch {
    pid: u32,
    proc_handle: RawHandle,
    wait_handle: RawHandle,
}

#[derive(Default)]
struct ProcWatchList {
    closed: bool,
    watches: Vec<ProcExitWatch>,
}

struct PrivacyCtx {
    worker: Worker,
    emit: Emit,
    dead: Arc<AtomicBool>,
    pending: AtomicBool,
    last: Mutex<Option<Privacy>>,
    proc_watches: Mutex<ProcWatchList>,
}

impl PrivacyCtx {
    fn schedule(self: &Arc<Self>) {
        if self.dead.load(Ordering::Acquire) {
            return;
        }
        if self.pending.swap(true, Ordering::AcqRel) {
            return;
        }
        let ctx = self.clone();
        self.worker.run(move || {
            ctx.pending.store(false, Ordering::Release);
            if ctx.dead.load(Ordering::Acquire) {
                return;
            }
            let (privacy, active_pids) = read_privacy();
            ctx.sync_proc_watches(&active_pids);
            let changed = {
                let mut last = ctx.last.lock().unwrap();
                if *last == Some(privacy.clone()) {
                    false
                } else {
                    *last = Some(privacy.clone());
                    true
                }
            };
            if changed && !ctx.dead.load(Ordering::Acquire) {
                (ctx.emit)(Event::Privacy(privacy));
            }
        });
    }

    fn sync_proc_watches(self: &Arc<Self>, active_pids: &HashSet<u32>) {
        if self.dead.load(Ordering::Acquire) {
            return;
        }
        let mut stale = Vec::new();
        let to_add: Vec<u32>;
        {
            let mut guard = self.proc_watches.lock().unwrap();
            if guard.closed {
                return;
            }
            let mut i = 0;
            while i < guard.watches.len() {
                if active_pids.contains(&guard.watches[i].pid) {
                    i += 1;
                } else {
                    stale.push(guard.watches.swap_remove(i));
                }
            }
            let watched: HashSet<u32> = guard.watches.iter().map(|w| w.pid).collect();
            to_add = active_pids
                .iter()
                .copied()
                .filter(|p| !watched.contains(p))
                .collect();
        }
        // Giải phóng khoá trước khi gọi UnregisterWaitEx để không deadlock với callback.
        for w in stale {
            close_proc_watch(w);
        }

        let mut added = Vec::new();
        for pid in to_add {
            if self.dead.load(Ordering::Acquire) {
                break;
            }
            if let Some(w) = create_proc_watch(pid, self) {
                added.push(w);
            }
        }
        if added.is_empty() {
            return;
        }
        let mut drop_now = Vec::new();
        {
            let mut guard = self.proc_watches.lock().unwrap();
            if guard.closed {
                drop_now = added;
            } else {
                guard.watches.extend(added);
            }
        }
        for w in drop_now {
            close_proc_watch(w);
        }
    }
}

fn create_proc_watch(pid: u32, ctx: &Arc<PrivacyCtx>) -> Option<ProcExitWatch> {
    // SAFETY: Mở tiến trình chỉ với quyền SYNCHRONIZE để Windows tự báo khi tiến trình tắt đột ngột.
    let proc_h = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid).ok()? };
    let mut wait_h = HANDLE::default();
    // SAFETY: Chờ một lần khi tiến trình kết thúc; close_proc_watch gọi UnregisterWaitEx trước khi thả ctx.
    if unsafe {
        RegisterWaitForSingleObject(
            &mut wait_h,
            proc_h,
            Some(proc_exit_cb),
            Some(Arc::as_ptr(ctx) as *const c_void),
            INFINITE,
            WT_EXECUTEONLYONCE,
        )
    }
    .is_err()
    {
        // SAFETY: Đóng handle tiến trình khi đăng ký chờ thất bại.
        unsafe {
            let _ = CloseHandle(proc_h);
        }
        return None;
    }
    Some(ProcExitWatch {
        pid,
        proc_handle: RawHandle::from_handle(proc_h),
        wait_handle: RawHandle::from_handle(wait_h),
    })
}

fn close_proc_watch(w: ProcExitWatch) {
    if w.wait_handle.is_valid() {
        // SAFETY: Chờ callback (nếu đang chạy) xong hẳn trước khi đóng handle tiến trình.
        unsafe {
            let _ = UnregisterWaitEx(w.wait_handle.as_handle(), Some(INVALID_HANDLE_VALUE));
        }
    }
    if w.proc_handle.is_valid() {
        // SAFETY: Đóng handle tiến trình đã mở bằng OpenProcess.
        unsafe {
            let _ = CloseHandle(w.proc_handle.as_handle());
        }
    }
}

unsafe extern "system" fn proc_exit_cb(param: *mut c_void, _timed_out: u8) {
    if param.is_null() {
        return;
    }
    // SAFETY: PrivacyCtx sống tới sau khi mọi ProcExitWatch đều UnregisterWaitEx xong trong Drop.
    let ctx = unsafe { &*(param as *const PrivacyCtx) };
    if ctx.dead.load(Ordering::Acquire) {
        return;
    }
    // SAFETY: Tăng refcount tạm thời để gọi schedule an toàn sang luồng worker.
    let arc = unsafe {
        Arc::increment_strong_count(ctx as *const PrivacyCtx);
        Arc::from_raw(ctx as *const PrivacyCtx)
    };
    arc.schedule();
}

struct PrivacyWatcher {
    ctx: Arc<PrivacyCtx>,
    _mic_watch: Option<RegWatch>,
    _cam_watch: Option<RegWatch>,
}

impl PrivacyWatcher {
    fn start(worker: &Worker, emit: &Emit, dead: &Arc<AtomicBool>) -> Self {
        let ctx = Arc::new(PrivacyCtx {
            worker: worker.clone(),
            emit: emit.clone(),
            dead: dead.clone(),
            pending: AtomicBool::new(false),
            last: Mutex::new(None),
            proc_watches: Mutex::new(ProcWatchList::default()),
        });
        let c1 = ctx.clone();
        let mic_watch = RegWatch::start(HKEY_CURRENT_USER, REG_MIC, true, dead.clone(), move || {
            c1.schedule();
        });
        let c2 = ctx.clone();
        let cam_watch = RegWatch::start(HKEY_CURRENT_USER, REG_CAM, true, dead.clone(), move || {
            c2.schedule();
        });
        ctx.schedule();
        Self { ctx, _mic_watch: mic_watch, _cam_watch: cam_watch }
    }
}

impl Drop for PrivacyWatcher {
    fn drop(&mut self) {
        self.ctx.dead.store(true, Ordering::Release);
        self._mic_watch.take();
        self._cam_watch.take();
        let watches = {
            let mut guard = self.ctx.proc_watches.lock().unwrap();
            guard.closed = true;
            std::mem::take(&mut guard.watches)
        };
        for w in watches {
            close_proc_watch(w);
        }
    }
}

enum RawPrivacyEntry {
    Packaged(String),
    NonPackaged(String),
}

struct LiveProc {
    pid: u32,
    exe_lower: String,
    full_path_lower: Option<String>,
    pfn_lower: Option<String>,
    has_window: bool,
}

fn pids_with_visible_windows() -> HashSet<u32> {
    unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` trỏ tới `HashSet<u32>` trên stack suốt lời gọi đồng bộ `EnumWindows`.
        let set = unsafe { &mut *(lparam.0 as *mut HashSet<u32>) };
        // SAFETY: Chỉ đọc trạng thái hiển thị và chủ sở hữu của `hwnd` từ `EnumWindows`.
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() {
                return BOOL(1);
            }
            let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            if (ex & WS_EX_TOOLWINDOW.0) != 0 {
                return BOOL(1);
            }
            if GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.0.is_null()) {
                return BOOL(1);
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid != 0 {
                set.insert(pid);
            }
        }
        BOOL(1)
    }

    let mut set = HashSet::new();
    // SAFETY: `collect` khớp chữ ký `WNDENUMPROC` và `set` sống suốt lời gọi `EnumWindows`.
    let _ = unsafe { EnumWindows(Some(collect), LPARAM((&raw mut set) as isize)) };
    set
}

fn read_privacy() -> (Privacy, HashSet<u32>) {
    let mic_raw = read_consent_store(REG_MIC);
    let cam_raw = read_consent_store(REG_CAM);
    if mic_raw.is_empty() && cam_raw.is_empty() {
        return (Privacy::default(), HashSet::new());
    }
    let visible_pids = pids_with_visible_windows();
    let procs = snapshot_live_processes(&visible_pids);
    let mut active_pids = HashSet::new();
    let mic = resolve_privacy_names(&mic_raw, &procs, &mut active_pids);
    let camera = resolve_privacy_names(&cam_raw, &procs, &mut active_pids);
    (Privacy { mic, camera }, active_pids)
}

fn read_consent_store(base_subkey: &str) -> Vec<RawPrivacyEntry> {
    let mut out = Vec::new();
    let base_w = wide(base_subkey);
    let mut hbase = HKEY::default();
    // SAFETY: Mở khoá ConsentStore của người dùng hiện tại chỉ để đọc.
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(base_w.as_ptr()), Some(0), KEY_READ, &mut hbase) }
        != ERROR_SUCCESS
    {
        return out;
    }

    for name in enum_subkeys(hbase) {
        if name.eq_ignore_ascii_case("NonPackaged") {
            let np_w = wide("NonPackaged");
            let mut hnp = HKEY::default();
            // SAFETY: Mở khoá con NonPackaged chỉ đọc.
            if unsafe { RegOpenKeyExW(hbase, PCWSTR(np_w.as_ptr()), Some(0), KEY_READ, &mut hnp) }
                == ERROR_SUCCESS
            {
                for sub in enum_subkeys(hnp) {
                    if subkey_is_in_use(hnp, &sub) {
                        out.push(RawPrivacyEntry::NonPackaged(decode_nonpackaged_path(&sub)));
                    }
                }
                // SAFETY: Đóng khoá NonPackaged.
                unsafe {
                    let _ = RegCloseKey(hnp);
                }
            }
        } else if subkey_is_in_use(hbase, &name) {
            out.push(RawPrivacyEntry::Packaged(name));
        }
    }

    // SAFETY: Đóng khoá gốc ConsentStore.
    unsafe {
        let _ = RegCloseKey(hbase);
    }
    out
}

fn subkey_is_in_use(parent: HKEY, subkey: &str) -> bool {
    let stop = read_reg_u64(parent, subkey, "LastUsedTimeStop");
    let start = read_reg_u64(parent, subkey, "LastUsedTimeStart");
    privacy_entry_active(stop, start)
}

pub(crate) fn enum_subkeys(hkey: HKEY) -> Vec<String> {
    let mut names = Vec::new();
    let mut buf = [0u16; 512];
    let mut index = 0u32;
    loop {
        let mut len = buf.len() as u32;
        // SAFETY: Duyệt tên khoá con vào bộ đệm cố định 512 ký tự UTF-16.
        let rc = unsafe {
            RegEnumKeyExW(
                hkey,
                index,
                Some(PWSTR(buf.as_mut_ptr())),
                &mut len,
                None,
                None,
                None,
                None,
            )
        };
        if rc != ERROR_SUCCESS {
            break;
        }
        names.push(String::from_utf16_lossy(&buf[..len as usize]));
        index += 1;
    }
    names
}

fn snapshot_live_processes(visible_pids: &HashSet<u32>) -> Vec<LiveProc> {
    let mut out = Vec::new();
    // SAFETY: Chụp danh sách tiến trình đang chạy (chỉ gọi khi registry báo có app đang dùng mic/camera).
    let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return out;
    };
    let mut pe = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut path_buf = [0u16; 512];
    let mut pfn_buf = [0u16; 256];
    // SAFETY: Duyệt PROCESSENTRY32W và mở từng tiến trình với quyền chỉ truy vấn giới hạn.
    unsafe {
        if Process32FirstW(snap, &mut pe).is_ok() {
            loop {
                let pid = pe.th32ProcessID;
                let exe_lower = utf16_z(&pe.szExeFile).to_lowercase();
                let mut full_path_lower = None;
                let mut pfn_lower = None;
                if let Ok(hp) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                    let mut len = path_buf.len() as u32;
                    if QueryFullProcessImageNameW(
                        hp,
                        PROCESS_NAME_WIN32,
                        PWSTR(path_buf.as_mut_ptr()),
                        &mut len,
                    )
                    .is_ok()
                    {
                        full_path_lower = Some(
                            String::from_utf16_lossy(&path_buf[..len as usize]).to_lowercase(),
                        );
                    }
                    let mut pfn_len = pfn_buf.len() as u32;
                    if GetPackageFamilyName(hp, &mut pfn_len, Some(PWSTR(pfn_buf.as_mut_ptr())))
                        == ERROR_SUCCESS
                        && pfn_len > 1
                    {
                        pfn_lower = Some(
                            String::from_utf16_lossy(&pfn_buf[..(pfn_len - 1) as usize])
                                .to_lowercase(),
                        );
                    }
                    let _ = CloseHandle(hp);
                }
                let has_window = visible_pids.contains(&pid);
                out.push(LiveProc { pid, exe_lower, full_path_lower, pfn_lower, has_window });
                if Process32NextW(snap, &mut pe).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    out
}

const WINDOWS_SYSTEM_EXES: &[&str] = &[
    "svchost.exe",
    "systemsettings.exe",
    "systemsettingsbroker.exe",
    "audiodg.exe",
    "runtimebroker.exe",
    "backgroundtaskhost.exe",
    "taskhostw.exe",
    "dllhost.exe",
    "sihost.exe",
    "ctfmon.exe",
    "searchhost.exe",
    "searchapp.exe",
    "shellexperiencehost.exe",
    "startmenuexperiencehost.exe",
    "textinputhost.exe",
    "lockapp.exe",
    "applicationframehost.exe",
    "speechruntime.exe",
    "consent.exe",
    "csrss.exe",
    "dwm.exe",
    "lsass.exe",
    "services.exe",
    "winlogon.exe",
    "conhost.exe",
];

const HARDWARE_VENDORS: &[&str] = &[
    "realtek",
    "nahimic",
    "a-volute",
    "dolby",
    "dts",
    "waves",
    "maxxaudio",
    "conexant",
    "synaptics",
    "creative",
    "fortemedia",
    "intelligo",
    "icepower",
    "cirrus",
    "dirac",
    "thx",
    "senary",
    "c-media",
    "harman",
    "bang & olufsen",
    "sonicstudio",
    "sonicradar",
    "asus",
    "msi",
    "lenovo",
    "dell",
    "hp",
    "hewlett-packard",
    "acer",
    "gigabyte",
    "intel",
    "amd",
    "qualcomm",
    "mediatek",
    "steelseries",
    "elan",
    "via",
];

fn program_files_subpath(path_norm: &str) -> Option<&str> {
    for marker in [r"\program files\", r"\program files (x86)\"] {
        if let Some(pos) = path_norm.find(marker) {
            return Some(&path_norm[pos + marker.len()..]);
        }
    }
    None
}

fn is_hardware_audio_program_files(path_norm: &str, exe_lower: &str) -> bool {
    let Some(rest) = program_files_subpath(path_norm) else {
        return false;
    };
    let top_folder = rest.split('\\').next().unwrap_or("");
    HARDWARE_VENDORS.iter().any(|v| top_folder.contains(v) || exe_lower.contains(v))
}

fn is_ignored_nonpackaged(
    path_lower: &str,
    exe_lower: &str,
    pid: u32,
    own_pid: u32,
    has_window: bool,
) -> bool {
    if pid == own_pid || exe_lower == "pilune.exe" {
        return true;
    }
    if WINDOWS_SYSTEM_EXES.contains(&exe_lower) {
        return true;
    }
    let path_norm = path_lower.replace('/', "\\");
    if path_norm.contains(r"\windows\systemapps\")
        || path_norm.contains(r"\windows\immersivecontrolpanel\")
        || path_norm.contains(r"\windows\servicing\")
    {
        return true;
    }
    if !has_window
        && (path_norm.contains(r"\windows\system32\driverstore\")
            || is_hardware_audio_program_files(&path_norm, exe_lower))
    {
        return true;
    }
    false
}

fn is_ignored_packaged(pfn_lower: &str, has_window: bool) -> bool {
    const SYS_PREFIXES: &[&str] = &[
        "microsoft.windows.",
        "microsoftwindows.client.",
        "windows.immersivecontrolpanel",
        "microsoft.lockapp_",
        "microsoft.creddialoghost_",
        "microsoft.bioenrollment_",
        "microsoft.aad.",
        "microsoft.ecapp_",
        "microsoft.win32webviewhost_",
    ];
    if SYS_PREFIXES.iter().any(|p| pfn_lower.starts_with(p)) {
        return true;
    }
    if !has_window {
        const AUDIO_PFN_PREFIXES: &[&str] = &[
            "realtek",
            "a-volute",
            "nahimic",
            "dolby",
            "wavesaudio",
            "dtsinc",
            "conexant",
            "synaptics",
            "fortemedia",
            "intelligo",
            "icepower",
            "dirac",
        ];
        if AUDIO_PFN_PREFIXES.iter().any(|p| pfn_lower.starts_with(p)) {
            return true;
        }
    }
    false
}

fn clean_display_name(raw: Option<String>) -> Option<String> {
    let name = raw?.trim().to_string();
    if name.is_empty()
        || name.starts_with('@')
        || name.starts_with("ms-resource:")
        || name.eq_ignore_ascii_case("Host Process for Windows Services")
    {
        return None;
    }
    Some(name)
}

fn resolve_privacy_names(
    entries: &[RawPrivacyEntry],
    procs: &[LiveProc],
    active_pids: &mut HashSet<u32>,
) -> Vec<String> {
    resolve_privacy_names_with(
        entries,
        procs,
        std::process::id(),
        active_pids,
        read_file_version_description,
        read_package_display_name,
    )
}

fn resolve_privacy_names_with(
    entries: &[RawPrivacyEntry],
    procs: &[LiveProc],
    own_pid: u32,
    active_pids: &mut HashSet<u32>,
    exe_name: impl Fn(&str) -> Option<String>,
    pkg_name: impl Fn(&str) -> Option<String>,
) -> Vec<String> {
    let mut names = Vec::new();
    for entry in entries {
        match entry {
            RawPrivacyEntry::NonPackaged(path) => {
                let path_lower = path.to_lowercase();
                let exe_lower = path_lower
                    .rsplit(['\\', '/'])
                    .next()
                    .unwrap_or(&path_lower);
                let mut watch_pid: Option<u32> = None;
                let mut has_window = false;
                let mut is_own = false;
                for p in procs {
                    let exact = p.full_path_lower.as_deref() == Some(path_lower.as_str());
                    let fallback_exe = p.full_path_lower.is_none() && p.exe_lower == exe_lower;
                    if exact || fallback_exe {
                        watch_pid = Some(watch_pid.map_or(p.pid, |cur| cur.min(p.pid)));
                        has_window |= p.has_window;
                        is_own |= p.pid == own_pid;
                    }
                }
                let Some(pid) = watch_pid else {
                    continue;
                };
                if is_own || is_ignored_nonpackaged(&path_lower, exe_lower, pid, own_pid, has_window) {
                    continue;
                }
                let Some(name) = clean_display_name(exe_name(path)) else {
                    continue;
                };
                active_pids.insert(pid);
                if !names.contains(&name) {
                    names.push(name);
                }
            }
            RawPrivacyEntry::Packaged(pfn) => {
                let pfn_lower = pfn.to_lowercase();
                let mut watch_pid: Option<u32> = None;
                let mut has_window = false;
                for p in procs {
                    if p.pfn_lower.as_deref() == Some(pfn_lower.as_str()) {
                        watch_pid = Some(watch_pid.map_or(p.pid, |cur| cur.min(p.pid)));
                        has_window |= p.has_window;
                    }
                }
                let Some(pid) = watch_pid else {
                    continue;
                };
                if is_ignored_packaged(&pfn_lower, has_window) {
                    continue;
                }
                let Some(name) = clean_display_name(pkg_name(pfn)) else {
                    continue;
                };
                active_pids.insert(pid);
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
    }
    names.sort();
    names
}

pub(crate) fn resolve_exe_display_name(path: &str) -> String {
    if let Some(desc) = read_file_version_description(path) {
        return desc;
    }
    fallback_name_from_exe(path)
}

fn read_file_version_description(path: &str) -> Option<String> {
    let path_w = wide(path);
    // SAFETY: Đọc kích thước khối thông tin phiên bản của file exe.
    let size = unsafe { GetFileVersionInfoSizeW(PCWSTR(path_w.as_ptr()), None) };
    if size == 0 || size > 4 * 1024 * 1024 {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    // SAFETY: Bộ đệm có kích thước đúng `size` vừa lấy.
    if unsafe { GetFileVersionInfoW(PCWSTR(path_w.as_ptr()), None, size, buf.as_mut_ptr().cast()) }
        .is_err()
    {
        return None;
    }

    let mut translations: Vec<(u16, u16)> = Vec::new();
    let trans_q = wide(r"\VarFileInfo\Translation");
    let mut trans_ptr: *mut c_void = std::ptr::null_mut();
    let mut trans_len = 0u32;
    // SAFETY: Đọc bảng (lang, codepage) từ khối phiên bản hợp lệ trong `buf`.
    unsafe {
        if VerQueryValueW(
            buf.as_ptr().cast(),
            PCWSTR(trans_q.as_ptr()),
            &mut trans_ptr,
            &mut trans_len,
        )
        .as_bool()
            && !trans_ptr.is_null()
            && trans_len >= 4
        {
            let count = (trans_len as usize) / 4;
            let pairs = std::slice::from_raw_parts(trans_ptr.cast::<[u16; 2]>(), count);
            for &[lang, cp] in pairs {
                translations.push((lang, cp));
            }
        }
    }
    for fallback in [(0x0409, 0x04B0), (0x0409, 0x04E4), (0x0000, 0x04B0)] {
        if !translations.contains(&fallback) {
            translations.push(fallback);
        }
    }

    for field in ["FileDescription", "ProductName"] {
        for &(lang, cp) in &translations {
            let sub = wide(&format!(r"\StringFileInfo\{lang:04X}{cp:04X}\{field}"));
            let mut val_ptr: *mut c_void = std::ptr::null_mut();
            let mut val_len = 0u32;
            // SAFETY: VerQueryValueW trả con trỏ UTF-16 trỏ vào bên trong `buf`.
            unsafe {
                if VerQueryValueW(
                    buf.as_ptr().cast(),
                    PCWSTR(sub.as_ptr()),
                    &mut val_ptr,
                    &mut val_len,
                )
                .as_bool()
                    && !val_ptr.is_null()
                    && val_len > 0
                {
                    let slice = std::slice::from_raw_parts(val_ptr.cast::<u16>(), val_len as usize);
                    let text = utf16_z(slice).trim().to_string();
                    if !text.is_empty() {
                        return Some(text);
                    }
                }
            }
        }
    }
    None
}

fn read_package_display_name(pfn: &str) -> Option<String> {
    let fam_path = format!(
        r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Families\{pfn}"
    );
    let fam_w = wide(&fam_path);
    let mut hfam = HKEY::default();
    // SAFETY: Mở khoá AppModel Families chỉ đọc để tra tên gói đầy đủ của PFN.
    if unsafe {
        RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(fam_w.as_ptr()), Some(0), KEY_READ, &mut hfam)
    } == ERROR_SUCCESS
    {
        let pkgs = enum_subkeys(hfam);
        // SAFETY: Đóng khoá Families.
        unsafe {
            let _ = RegCloseKey(hfam);
        }
        for full_name in pkgs {
            let pkg_path = format!(
                r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages\{full_name}"
            );
            if let Some(raw) = read_reg_string(HKEY_CURRENT_USER, &pkg_path, "DisplayName") {
                if raw.starts_with('@') {
                    if let Some(resolved) = resource_string(&raw) {
                        return Some(resolved);
                    }
                } else if !raw.trim().is_empty() {
                    return Some(raw.trim().to_string());
                }
            }
        }
    }
    None
}

pub(crate) fn read_reg_u32(root: HKEY, subkey: &str, value: &str) -> Option<u32> {
    let sub_w = wide(subkey);
    let val_w = wide(value);
    let mut out = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: Đọc một DWORD từ registry vào biến cục bộ.
    let rc = unsafe {
        RegGetValueW(
            root,
            PCWSTR(sub_w.as_ptr()),
            PCWSTR(val_w.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut out).cast()),
            Some(&mut size),
        )
    };
    (rc == ERROR_SUCCESS).then_some(out)
}

fn read_reg_u64(root: HKEY, subkey: &str, value: &str) -> Option<u64> {
    let sub_w = wide(subkey);
    let val_w = wide(value);
    let mut out = 0u64;
    let mut size = size_of::<u64>() as u32;
    // SAFETY: Đọc một QWORD từ registry vào biến cục bộ.
    let rc = unsafe {
        RegGetValueW(
            root,
            PCWSTR(sub_w.as_ptr()),
            PCWSTR(val_w.as_ptr()),
            RRF_RT_REG_QWORD,
            None,
            Some((&raw mut out).cast()),
            Some(&mut size),
        )
    };
    (rc == ERROR_SUCCESS).then_some(out)
}

/// Giải địa chỉ tài nguyên của Windows (`@{…?ms-resource:…}`) ra chữ hoặc đường dẫn file thật.
pub(crate) fn resource_string(raw: &str) -> Option<String> {
    let src = wide(raw);
    let mut out = [0u16; 512];
    // SAFETY: `src` kết thúc bằng NUL, `out` là vùng ghi hợp lệ cùng độ dài đã báo.
    unsafe { SHLoadIndirectString(PCWSTR(src.as_ptr()), &mut out, None) }.ok()?;
    let text = utf16_z(&out).trim().to_string();
    (!text.is_empty()).then_some(text)
}

pub(crate) fn read_reg_string(root: HKEY, subkey: &str, value: &str) -> Option<String> {
    let sub_w = wide(subkey);
    let val_w = wide(value);
    let mut size = 0u32;
    // SAFETY: Lấy kích thước chuỗi REG_SZ trong registry.
    let rc = unsafe {
        RegGetValueW(
            root,
            PCWSTR(sub_w.as_ptr()),
            PCWSTR(val_w.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        )
    };
    if rc != ERROR_SUCCESS && rc != ERROR_INSUFFICIENT_BUFFER {
        return None;
    }
    if size < 2 {
        return None;
    }
    let mut buf = vec![0u16; (size as usize).div_ceil(2)];
    let mut bytes = (buf.len() * 2) as u32;
    // SAFETY: Đọc chuỗi UTF-16 vào bộ đệm vừa cấp phát.
    let rc = unsafe {
        RegGetValueW(
            root,
            PCWSTR(sub_w.as_ptr()),
            PCWSTR(val_w.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    (rc == ERROR_SUCCESS).then(|| utf16_z(&buf))
}

// ================================================================================================
// Đọc giờ, pin, hiệu ứng động, bàn phím từ Windows
// ================================================================================================

fn read_clock() -> (Clock, u8, u16) {
    // SAFETY: Đọc mốc UTC hiện tại một lần rồi đổi sang giờ địa phương để `unix` và `hour:minute` khớp cùng thời điểm.
    let ft: FILETIME = unsafe { GetSystemTimeAsFileTime() };
    let ticks = (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime);
    const EPOCH_DIFF_100NS: u64 = 116_444_736_000_000_000;
    let unix = (ticks.saturating_sub(EPOCH_DIFF_100NS) / 10_000_000) as i64;

    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    // SAFETY: Chuyển đổi cùng FILETIME sang SYSTEMTIME địa phương.
    let ok = unsafe {
        FileTimeToSystemTime(&ft, &mut utc).is_ok()
            && SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_ok()
    };
    let st = if ok {
        local
    } else {
        // SAFETY: Dự phòng GetLocalTime nếu đổi múi giờ thất bại.
        unsafe { windows::Win32::System::SystemInformation::GetLocalTime() }
    };
    let clock = clock_from_parts(
        unix,
        st.wYear,
        st.wMonth,
        st.wDay,
        st.wDayOfWeek,
        st.wHour,
        st.wMinute,
    );
    (clock, st.wSecond as u8, st.wMilliseconds)
}

static HAS_BATTERY: AtomicBool = AtomicBool::new(false);

pub(crate) fn has_battery() -> bool {
    HAS_BATTERY.load(Ordering::Relaxed)
}

fn read_battery() -> Option<Battery> {
    let mut s = SYSTEM_POWER_STATUS::default();
    // SAFETY: Đọc trạng thái pin và nguồn AC từ nhân Windows.
    if unsafe { GetSystemPowerStatus(&mut s) }.is_err() {
        return None;
    }
    HAS_BATTERY.store(s.BatteryFlag & 128 == 0, Ordering::Relaxed);
    battery_from_status(s.ACLineStatus, s.BatteryFlag, s.BatteryLifePercent)
}

fn read_reduced_motion() -> bool {
    let mut enabled = BOOL(1);
    // SAFETY: Hỏi Windows có đang bật hiệu ứng động cửa sổ không.
    if unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut enabled).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .is_err()
    {
        return false;
    }
    !enabled.as_bool()
}

fn keyboard_layout_count() -> i32 {
    // SAFETY: Truyền None để lấy số lượng bố cục bàn phím đang cài trên phiên.
    unsafe { GetKeyboardLayoutList(None) }
}

fn read_keyboard(count: i32) -> Option<String> {
    if count < 2 {
        return None;
    }
    let tid = {
        // SAFETY: Lấy luồng của cửa sổ đang ở trên cùng để biết đúng ngôn ngữ đang gõ.
        unsafe {
            // App UWP gõ chữ ở cửa sổ con thuộc luồng khác với cửa sổ khung.
            let mut gui = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
            let _ = GetGUIThreadInfo(0, &mut gui);
            let fg = if gui.hwndFocus.0.is_null() { GetForegroundWindow() } else { gui.hwndFocus };
            if fg.0.is_null() {
                0
            } else {
                GetWindowThreadProcessId(fg, None)
            }
        }
    };
    // SAFETY: Đọc HKL của cửa sổ đang gõ (dự phòng luồng hiện tại nếu trả 0).
    let mut hkl = unsafe { GetKeyboardLayout(tid) };
    if hkl.0.is_null() && tid != 0 {
        // SAFETY: Dự phòng bố cục mặc định của luồng hiện tại.
        hkl = unsafe { GetKeyboardLayout(0) };
    }
    if hkl.0.is_null() {
        return None;
    }
    thread_local! {
        static BADGES: RefCell<KeyboardBadges> = RefCell::default();
    }
    BADGES.with_borrow_mut(|badges| {
        badges.handles.resize(count as usize, HKL::default());
        // SAFETY: The binding passes the length of this initialized, writable slice.
        let copied = unsafe { GetKeyboardLayoutList(Some(&mut badges.handles)) };
        badges.handles.truncate(copied.max(0) as usize);
        Some(badges.label(hkl))
    })
}

#[derive(Default)]
struct KeyboardBadges {
    handles: Vec<HKL>,
    labels: Vec<(u32, String)>,
}

impl KeyboardBadges {
    fn label(&mut self, active: HKL) -> String {
        // HKLs can be sign-extended on x64. Both words identify a layout.
        let id = |h: &HKL| h.0.addr() as u32;
        // The layout can change between reading the focused thread and enumerating.
        self.handles.push(active);
        self.handles.sort_unstable_by_key(id);
        self.handles.dedup_by_key(|h| id(h));
        // Windows can reorder the list on a switch. Rebuild only when the set
        // changes, including replacements that leave the count unchanged.
        if self.handles.iter().map(id).ne(self.labels.iter().map(|&(key, _)| key)) {
            self.labels.clear();
            let mut counts = std::collections::HashMap::new();
            for key in self.handles.iter().map(id) {
                let mut code = keyboard_label(key).unwrap_or_else(|| "KB".into());
                let n = counts.entry(code.clone()).or_insert(0);
                *n += 1;
                if *n > 1 {
                    code.push_str(&n.to_string());
                }
                self.labels.push((key, code));
            }
        }
        let index = self.handles.partition_point(|h| id(h) < id(&active));
        self.labels[index].1.clone()
    }
}

fn keyboard_label(layout: u32) -> Option<String> {
    // Windows layout 00050429 (Persian Standard) has Layout Id 003a.
    // Its runtime device word is F03A, whereas Persian uses 0429.
    if layout == 0xF03A_0429 {
        return Some("FAS".into());
    }
    let lang_id = layout & 0xFFFF;
    if lang_id == 0 {
        return None;
    }
    let mut buf = [0u16; 85];
    // SAFETY: Đổi LANGID sang mã BCP-47 (ví dụ "en-US", "vi-VN").
    let written = unsafe { LCIDToLocaleName(lang_id, Some(&mut buf), 0) };
    if written <= 1 {
        return None;
    }
    lang_code_from_locale(&utf16_z(&buf[..written as usize]))
}

// ================================================================================================
// Giao diện công khai: Status, set_volume, peak, open_start, chime
// ================================================================================================

/// Nguồn trạng thái máy cho cụm góc phải. Bỏ đi (`Drop`) thì ngừng mọi bộ nghe.
pub struct Status {
    token: u64,
    ui_tid: u32,
    hwnd: isize,
    dead: Arc<AtomicBool>,
    _net: NetWatcher,
    _privacy: PrivacyWatcher,
}

impl Status {
    /// Bắt đầu nghe mọi nguồn trạng thái trên luồng giao diện và luồng `worker`.
    pub fn start(worker: &Worker, emit: Emit) -> Self {
        let dead = Arc::new(AtomicBool::new(false));
        let token = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
        // SAFETY: Đọc mã luồng giao diện hiện tại.
        let ui_tid = unsafe { GetCurrentThreadId() };
        let hwnd = ensure_host_hwnd();

        let (clock, sec, ms) = read_clock();
        let battery = read_battery();
        let reduced = read_reduced_motion();
        let count = keyboard_layout_count();
        let keyboard = read_keyboard(count);

        let mut initial_vol = None;
        if let Some(h) = hwnd {
            let com = ComGuard::init();
            // SAFETY: Đăng ký nhận sự kiện khoá/mở khoá màn hình cho phiên hiện tại.
            let wts_registered = unsafe {
                WTSRegisterSessionNotification(h, NOTIFY_FOR_THIS_SESSION).is_ok()
            };

            let mut power_handles = Vec::with_capacity(3);
            register_power(h, GUID_CONSOLE_DISPLAY_STATE, &mut power_handles);
            register_power(h, GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS, &mut power_handles);
            let mut battery_handles = Vec::new();
            if has_battery() {
                register_battery(h, &mut battery_handles);
            }

            // SAFETY: Đăng ký nhận sự kiện thức dậy (kể cả Modern Standby) gửi về cửa sổ ẩn.
            let suspend_handle = unsafe {
                RegisterSuspendResumeNotification(HANDLE(h.0), DEVICE_NOTIFY_WINDOW_HANDLE).ok()
            };

            let audio = setup_audio(h, token, &emit, &dead).map(|(binding, vol)| {
                initial_vol = Some(vol);
                binding
            });

            let ui = Rc::new(RefCell::new(StatusUi {
                token,
                hwnd: h,
                emit: emit.clone(),
                dead: dead.clone(),
                _com: com,
                wts_registered,
                power_handles,
                battery_handles,
                suspend_handle,
                last_clock: Some(clock),
                last_battery: Some(battery),
                session_locked: false,
                display_off: false,
                last_away: Some(false),
                brightness_seen: false,
                last_reduced: Some(reduced),
                last_keyboard: Some(keyboard.clone()),
                audio,
            }));
            ui.borrow().arm_clock_timer(sec, ms);
            HOST.with(|cell| {
                if let Some(inner) = cell.borrow_mut().as_mut() {
                    inner.status_slots.push(ui);
                }
            });
            sync_fg_hook_on_ui_thread(count >= 2);
        }

        // Gửi giá trị ban đầu ngay khi khởi động.
        emit(Event::Clock(clock));
        emit(Event::Battery(battery));
        emit(Event::Away(false));
        emit(Event::ReducedMotion(reduced));
        emit(Event::Keyboard(keyboard));
        if let Some(vol) = initial_vol {
            emit(Event::Volume(vol));
        }

        let net = NetWatcher::start(worker, &emit, &dead);
        let privacy = PrivacyWatcher::start(worker, &emit, &dead);

        Self {
            token,
            ui_tid,
            hwnd: hwnd.map_or(0, |h| h.0 as isize),
            dead,
            _net: net,
            _privacy: privacy,
        }
    }
}

impl Drop for Status {
    fn drop(&mut self) {
        self.dead.store(true, Ordering::Release);
        // SAFETY: Nếu đang ở luồng giao diện thì dọn trực tiếp, không thì nhờ luồng giao diện dọn.
        if unsafe { GetCurrentThreadId() } == self.ui_tid {
            remove_status_slot(self.token);
        } else if self.hwnd != 0 {
            // SAFETY: PostMessageW tới cửa sổ ẩn để gỡ slot an toàn trên đúng luồng COM/UI.
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(self.hwnd as *mut c_void)),
                    WM_APP_DROP_STATUS,
                    WPARAM(self.token as usize),
                    LPARAM(0),
                );
            }
        }
    }
}

/// Mức mới nhất đang chờ đặt. Kéo thanh thì mức tới dồn dập mà mở loa mất vài mili giây, nên một luồng riêng
/// giữ loa mở suốt lúc kéo và bỏ qua các mức đã cũ. Hết kéo thì luồng tự hết.
struct Latest {
    /// Mức âm lượng, trạng thái tắt tiếng đang chờ, và luồng còn chạy hay không.
    state: Mutex<(Option<u8>, Option<bool>, bool)>,
    wake: Condvar,
}

impl Latest {
    const fn new() -> Self {
        Self { state: Mutex::new((None, None, false)), wake: Condvar::new() }
    }

    /// Trả về `true` nếu chưa có luồng nào chạy [`Latest::run`], bên gọi phải mở một luồng.
    fn put(&self, level: u8) -> bool {
        let mut st = self.state.lock().unwrap();
        st.0 = Some(level);
        self.wake.notify_one();
        !std::mem::replace(&mut st.2, true)
    }

    fn put_mute(&self, muted: bool) -> bool {
        let mut st = self.state.lock().unwrap();
        st.1 = Some(muted);
        self.wake.notify_one();
        !std::mem::replace(&mut st.2, true)
    }

    fn run_both(&self, idle: Duration, mut apply: impl FnMut(Option<u8>, Option<bool>)) {
        loop {
            let st = self.state.lock().unwrap();
            let (mut st, _) =
                self.wake.wait_timeout_while(st, idle, |st| st.0.is_none() && st.1.is_none()).unwrap();
            let (level, muted) = (st.0.take(), st.1.take());
            if level.is_none() && muted.is_none() {
                st.2 = false;
                return;
            }
            drop(st);
            apply(level, muted);
        }
    }

    #[cfg(test)]
    fn run(&self, idle: Duration, mut apply: impl FnMut(u8)) {
        self.run_both(idle, |level, _| {
            if let Some(v) = level {
                apply(v);
            }
        });
    }
}

static VOLUME_QUEUE: Latest = Latest::new();

fn start_volume_worker() {
    crate::worker::aside(|| {
        let speaker = default_speaker();
        VOLUME_QUEUE.run_both(Duration::from_secs(1), |level, muted| {
            if let Some(ep) = &speaker {
                if let Some(v) = level {
                    apply_volume(ep, v);
                }
                if let Some(m) = muted {
                    // SAFETY: `ep` còn sống trên luồng này, PILUNE_VOLUME_CTX là hằng.
                    unsafe {
                        let _ = ep.SetMute(m, &PILUNE_VOLUME_CTX);
                    }
                }
            }
        });
    });
}

/// Đặt âm lượng loa mặc định (0 tới 100) với ngữ cảnh riêng để không dội `Event::Volume`. Trả về ngay.
pub fn set_volume(level: u8) {
    if VOLUME_QUEUE.put(level.min(100)) {
        start_volume_worker();
    }
}

/// Bật hoặc tắt tiếng loa mặc định với ngữ cảnh riêng để không dội `Event::Volume`. Trả về ngay.
pub fn set_mute(muted: bool) {
    if VOLUME_QUEUE.put_mute(muted) {
        start_volume_worker();
    }
}

fn default_speaker() -> Option<IAudioEndpointVolume> {
    // SAFETY: Mở thiết bị loa mặc định qua Core Audio, luồng gọi đã khởi tạo COM.
    unsafe {
        let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?.Activate(CLSCTX_ALL, None).ok()
    }
}

fn apply_volume(ep: &IAudioEndpointVolume, target: u8) {
    // SAFETY: `ep` còn sống trên luồng này, PILUNE_VOLUME_CTX là hằng.
    unsafe {
        let current = ep
            .GetMasterVolumeLevelScalar()
            .map(|s| volume_from_scalar(s, false).level)
            .unwrap_or(0);
        let muted = ep.GetMute().is_ok_and(|b| b.as_bool());
        let _ = ep.SetMasterVolumeLevelScalar(f32::from(target) / 100.0, &PILUNE_VOLUME_CTX);
        if should_unmute_on_set(target, current, muted) {
            let _ = ep.SetMute(false, &PILUNE_VOLUME_CTX);
        }
    }
}

fn open_default_meter() -> Option<IAudioMeterInformation> {
    // SAFETY: Lấy thiết bị loa mặc định và kích hoạt IAudioMeterInformation.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let dev = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        dev.Activate(CLSCTX_ALL, None).ok()
    }
}

fn read_meter_peak(meter: &IAudioMeterInformation) -> Option<f32> {
    // SAFETY: Đọc mẫu đỉnh tức thời từ IAudioMeterInformation hợp lệ.
    match unsafe { meter.GetPeakValue() } {
        Ok(v) if v.is_finite() => Some(v.clamp(0.0, 1.0)),
        Ok(_) => Some(0.0),
        Err(_) => None,
    }
}

/// Mức tiếng đang phát (0 tới 1) cho sóng nhạc.
///
/// Luồng giao diện giữ bộ đo đến khi dừng sóng (gọi [`release_peak`]) hoặc đổi thiết bị.
/// Luồng không có host trả bộ đo ngay.
pub fn peak() -> f32 {
    if HOST.with_borrow(Option::is_some) {
        let cached = HOST.with(|c| {
            let mut borrow = c.borrow_mut();
            let inner = borrow.as_mut()?;
            let entry = inner.peak.as_mut()?;
            match read_meter_peak(&entry.meter) {
                Some(v) => Some(v),
                None => {
                    // Thiết bị cũ có thể vừa bị rút; bỏ bộ đệm để mở lại.
                    inner.peak = None;
                    None
                }
            }
        });
        if let Some(v) = cached {
            return v;
        }
        let com = ComGuard::init();
        let Some(meter) = open_default_meter() else {
            return 0.0;
        };
        let val = read_meter_peak(&meter).unwrap_or(0.0);
        HOST.with(|c| {
            if let Some(inner) = c.borrow_mut().as_mut() {
                inner.peak = Some(PeakCache { _com: com, meter });
            }
        });
        return val;
    }

    let _com = ComGuard::init();
    open_default_meter()
        .and_then(|m| read_meter_peak(&m))
        .unwrap_or(0.0)
}

fn key_input(vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, dwFlags: flags, ..Default::default() },
        },
    }
}

/// Windows báo vừa đổi ngôn ngữ trước khi app đang gõ đổi xong, nên đọc lại thêm vài lần sau đó.
pub(crate) fn keyboard_changed() {
    refresh_keyboard(keyboard_layout_count());
}

fn refresh_keyboard(count: i32) {
    if let Some(hwnd) = sync_fg_hook_on_ui_thread(count >= 2) {
        // SAFETY: Reset the timer on this thread's hidden window.
        let id = unsafe { SetTimer(Some(hwnd), TIMER_KEYBOARD, KEYBOARD_REREAD_MS, None) };
        KEYBOARD_READS.set(if id == 0 { 0 } else { KEYBOARD_REREADS });
    }
    reread_keyboard(count);
}

/// The focused app may be the only window to receive WM_INPUTLANGCHANGE.
/// Schedule the same bounded retries without querying layouts on the hook thread.
pub(crate) fn layout_shortcut() {
    let host = LAYOUT_HOST.load(Ordering::Acquire);
    if host != 0 {
        // SAFETY: No pointers in the message. A closed status host can ignore it.
        unsafe { let _ = PostMessageW(Some(HWND(host as _)), WM_APP_LAYOUT, WPARAM(0), LPARAM(0)); }
    }
}

/// Sample once without extending the burst of retries used by native notifications.
pub fn check_keyboard() {
    reread_keyboard(keyboard_layout_count());
}

fn reread_keyboard(count: i32) {
    let slots = HOST.with(|c| {
        c.borrow()
            .as_ref()
            .map(|h| h.status_slots.clone())
            .unwrap_or_default()
    });
    if slots.is_empty() {
        return;
    }
    let keyboard = read_keyboard(count);
    for slot in slots {
        let ev = slot.borrow_mut().poll_keyboard(&keyboard);
        if let Some((emit, kb)) = ev {
            emit(Event::Keyboard(kb));
        }
    }
}

/// Đổi sang bàn phím kế tiếp bằng `Win+Space`, để Windows tự đổi cho mọi app kể cả bộ gõ tiếng Nhật.
pub fn next_keyboard() {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_MENU, VK_RWIN, VK_SHIFT};
    // Do not combine the Windows shortcut with a held key, or release a user's Win key.
    if keyboard_layout_count() < 2 || [VK_LWIN, VK_RWIN, VK_CONTROL, VK_MENU, VK_SHIFT, VK_SPACE]
        .into_iter().any(|key| {
            // SAFETY: only query physical key state.
            unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
        }) {
        return;
    }
    let batch = [
        key_input(VK_LWIN, KEYEVENTF_EXTENDEDKEY),
        key_input(VK_SPACE, KEYBD_EVENT_FLAGS(0)),
        key_input(VK_SPACE, KEYEVENTF_KEYUP),
        key_input(VK_LWIN, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP),
    ];
    // SAFETY: all slices contain only initialized INPUT values. If the batch is
    // interrupted, release just the keys whose down events Windows accepted.
    unsafe {
        let size = size_of::<INPUT>() as i32;
        match SendInput(&batch, size) {
            1 | 3 => { let _ = SendInput(&batch[3..], size); }
            2 => { let _ = SendInput(&batch[2..], size); }
            _ => {}
        }
    }
    keyboard_changed();
}

/// Mở Start gốc của Windows bằng phím `Win` (chạy được cả khi taskbar bị ẩn).
pub fn open_start() {
    let batch = [
        key_input(VK_LWIN, KEYEVENTF_EXTENDEDKEY),
        key_input(VK_LWIN, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP),
    ];
    // SAFETY: Mảng 2 phần tử INPUT hợp lệ suốt lời gọi đồng bộ SendInput.
    unsafe {
        let _ = SendInput(&batch, size_of::<INPUT>() as i32);
    }
}

/// Kêu một tiếng chuông hệ thống bất đồng bộ lúc hết giờ hẹn.
pub fn chime() {
    // SAFETY: Phát âm báo hệ thống bất đồng bộ, không chặn luồng giao diện.
    unsafe {
        let _ = PlaySoundW(w!("SystemNotification"), None, SND_ALIAS | SND_ASYNC);
    }
}

// ================================================================================================
// Hàm thuần (có test đơn vị)
// ================================================================================================

pub(crate) fn wifi_bars(quality: u32) -> u8 {
    match quality {
        0..25 => 1,
        25..50 => 2,
        50..75 => 3,
        _ => 4,
    }
}

pub(crate) fn ms_until_next_minute(second: u8, millis: u16) -> u32 {
    let sec = u32::from(second.min(59));
    let ms = u32::from(millis.min(999));
    60_000 - (sec * 1_000 + ms)
}

pub(crate) fn clock_from_parts(
    unix: i64,
    year: u16,
    month: u16,
    day: u16,
    win_dow: u16,
    hour: u16,
    minute: u16,
) -> Clock {
    Clock {
        unix,
        year: i32::from(year),
        month: month as u8,
        day: day as u8,
        // Windows: 0 = Chủ nhật .. 6 = Thứ bảy -> Pilune: 0 = Thứ hai .. 6 = Chủ nhật.
        weekday: ((win_dow + 6) % 7) as u8,
        hour: hour as u8,
        minute: minute as u8,
    }
}

pub(crate) fn battery_from_status(ac_line: u8, battery_flag: u8, percent: u8) -> Option<Battery> {
    // 128 (0x80) = không có pin; 255 = không xác định.
    if (battery_flag & 128) != 0 || battery_flag == 255 || percent == 255 {
        return None;
    }
    Some(Battery {
        percent: percent.min(100),
        charging: ac_line == 1 || (battery_flag & 8) != 0,
    })
}

pub(crate) fn volume_from_scalar(scalar: f32, muted: bool) -> Volume {
    let level = if scalar.is_finite() {
        (scalar * 100.0).round().clamp(0.0, 100.0) as u8
    } else {
        0
    };
    Volume { level, muted }
}

pub(crate) fn should_unmute_on_set(target: u8, current: u8, muted: bool) -> bool {
    muted && (target > current || (target == 100 && current == 100))
}

pub(crate) fn volume_callback_should_emit(
    event_ctx: GUID,
    own_ctx: GUID,
    next: Volume,
    last: &mut Option<Volume>,
) -> bool {
    if event_ctx == own_ctx {
        *last = Some(next);
        return false;
    }
    if *last == Some(next) {
        return false;
    }
    *last = Some(next);
    true
}

pub(crate) fn privacy_entry_active(
    last_used_stop: Option<u64>,
    last_used_start: Option<u64>,
) -> bool {
    last_used_stop == Some(0) && last_used_start != Some(0)
}

pub(crate) fn decode_nonpackaged_path(subkey: &str) -> String {
    subkey.replace('#', "\\")
}

pub(crate) fn fallback_name_from_exe(path: &str) -> String {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    let stem = file
        .strip_suffix(".exe")
        .or_else(|| file.strip_suffix(".EXE"))
        .or_else(|| {
            file.rsplit_once('.')
                .filter(|(_, ext)| ext.eq_ignore_ascii_case("exe"))
                .map(|(s, _)| s)
        })
        .unwrap_or(file);
    stem.trim().to_string()
}

pub(crate) fn lang_code_from_locale(locale: &str) -> Option<String> {
    let tag = locale.split(['-', '_']).next().unwrap_or("").trim();
    if tag.is_empty() {
        None
    } else {
        Some(tag.to_ascii_uppercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows sends the current value right after a registration that works, also on a PC without a battery.
    #[test]
    fn windows_reports_power_settings_to_the_window() {
        std::thread::spawn(|| {
            use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
            let name = windows::core::HSTRING::from(format!("PilunewindowsTest{}", std::process::id()));
            // SAFETY: Attach a fresh thread before creating windows. Never switch the input desktop.
            unsafe {
                let desk = CreateDesktopW(&name, None, None, Default::default(), 0x1ff, None).unwrap();
                SetThreadDesktop(desk).unwrap();
            }
            windows_reports_power_settings_to_the_window_private();
        }).join().unwrap();
    }

    fn windows_reports_power_settings_to_the_window_private() {
        use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW};
        thread_local! {
            static SEEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        }
        unsafe extern "system" fn on_message(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            if msg == WM_POWERBROADCAST && wp.0 as u32 == PBT_POWERSETTINGCHANGE && lp.0 != 0 {
                // SAFETY: Windows truyền con trỏ POWERBROADCAST_SETTING hợp lệ suốt WM_POWERBROADCAST.
                let setting = unsafe { (*(lp.0 as *const POWERBROADCAST_SETTING)).PowerSetting };
                if setting == GUID_ACDC_POWER_SOURCE {
                    SEEN.set(true);
                }
            }
            // SAFETY: Tin khác giao lại cho Windows.
            unsafe { DefWindowProcW(h, msg, wp, lp) }
        }
        let class = w!("Pilune.PowerTest");
        // SAFETY: Cửa sổ ẩn, đăng ký và vòng tin đều thuộc luồng kiểm thử này và được gỡ ở cuối.
        unsafe {
            let hinst = HINSTANCE(GetModuleHandleW(None).unwrap().0);
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(on_message),
                hInstance: hinst,
                lpszClassName: class,
                ..Default::default()
            });
            let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class, None, WS_POPUP, 0, 0, 0, 0, None, None, Some(hinst), None).unwrap();
            let mut handles = Vec::new();
            register_power(h, GUID_ACDC_POWER_SOURCE, &mut handles);
            let registered = handles.len();
            let end = std::time::Instant::now() + Duration::from_secs(5);
            while !SEEN.get() && std::time::Instant::now() < end {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            for handle in handles {
                let _ = UnregisterPowerSettingNotification(handle);
            }
            let _ = DestroyWindow(h);
            assert_eq!(registered, 1, "Windows từ chối đăng ký");
        }
        assert!(SEEN.get(), "Windows không gửi trạng thái nguồn");
    }

    #[test]
    fn wifi_log_contains_only_api_and_code_once() {
        let (tx, rx) = std::sync::mpsc::channel();
        set_wlan_logger(move |api, code| {
            if api == "WlanFake" { tx.send((api.to_owned(), code.to_owned())).unwrap(); }
        });
        for code in [0, 10001, 10001, 10002] {
            assert_eq!(wlan_ok("WlanFake", code), code == 0);
        }
        *WLAN_LOG.lock().unwrap() = None;
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [
            ("WlanFake".into(), "10001".into()), ("WlanFake".into(), "10002".into()),
        ]);
    }

    #[test]
    fn dragging_sets_only_the_newest_level() {
        let wanted = Latest::new();
        assert!(wanted.put(1), "chưa có luồng thì phải mở");
        assert!(!wanted.put(2), "đã có luồng thì chỉ thay mức");
        let mut set = vec![];
        wanted.run(Duration::from_millis(1), |level| {
            if set.is_empty() {
                // Tay kéo tiếp trong lúc loa còn đang đặt mức trước.
                (5..=7).for_each(|v| assert!(!wanted.put(v)));
            }
            set.push(level);
        });
        assert_eq!(set, [2, 7]);
        assert!(wanted.put(9), "luồng đã hết thì lần kéo sau phải mở lại");
    }

    #[test]
    fn wifi_bars_maps_quality_0_to_100_into_1_to_4() {
        assert_eq!(wifi_bars(0), 1);
        assert_eq!(wifi_bars(10), 1);
        assert_eq!(wifi_bars(24), 1);
        assert_eq!(wifi_bars(25), 2);
        assert_eq!(wifi_bars(49), 2);
        assert_eq!(wifi_bars(50), 3);
        assert_eq!(wifi_bars(74), 3);
        assert_eq!(wifi_bars(75), 4);
        assert_eq!(wifi_bars(100), 4);
        assert_eq!(wifi_bars(150), 4);
    }

    #[test]
    fn clock_delay_hits_next_minute_boundary() {
        assert_eq!(ms_until_next_minute(0, 0), 60_000);
        assert_eq!(ms_until_next_minute(0, 500), 59_500);
        assert_eq!(ms_until_next_minute(30, 250), 29_750);
        assert_eq!(ms_until_next_minute(59, 0), 1_000);
        assert_eq!(ms_until_next_minute(59, 999), 1);
        assert_eq!(ms_until_next_minute(60, 0), 1_000);
    }

    #[test]
    fn clock_weekday_converts_sunday_zero_to_monday_zero() {
        // Windows: 0 = Chủ nhật -> Pilune: 6
        let sun = clock_from_parts(1_700_000_000, 2026, 12, 27, 0, 9, 5);
        assert_eq!(sun.weekday, 6);
        assert_eq!((sun.year, sun.month, sun.day, sun.hour, sun.minute), (2026, 12, 27, 9, 5));

        // Windows: 1 = Thứ hai -> Pilune: 0
        let mon = clock_from_parts(1_700_000_000, 2026, 12, 28, 1, 10, 0);
        assert_eq!(mon.weekday, 0);

        // Windows: 6 = Thứ bảy -> Pilune: 5
        let sat = clock_from_parts(1_700_000_000, 2026, 12, 26, 6, 23, 59);
        assert_eq!(sat.weekday, 5);
    }

    #[test]
    fn battery_status_handles_no_battery_and_charging() {
        assert_eq!(battery_from_status(1, 128, 255), None);
        assert_eq!(battery_from_status(1, 255, 50), None);
        assert_eq!(battery_from_status(1, 1, 255), None);
        assert_eq!(
            battery_from_status(0, 1, 72),
            Some(Battery { percent: 72, charging: false })
        );
        assert_eq!(
            battery_from_status(1, 9, 85),
            Some(Battery { percent: 85, charging: true })
        );
        assert_eq!(
            battery_from_status(1, 1, 100),
            Some(Battery { percent: 100, charging: true })
        );
    }

    #[test]
    fn volume_scalar_and_echo_suppression() {
        assert_eq!(volume_from_scalar(0.0, false), Volume { level: 0, muted: false });
        assert_eq!(volume_from_scalar(0.496, false), Volume { level: 50, muted: false });
        assert_eq!(volume_from_scalar(1.2, true), Volume { level: 100, muted: true });
        assert_eq!(volume_from_scalar(f32::NAN, false), Volume { level: 0, muted: false });

        assert!(should_unmute_on_set(52, 50, true));
        assert!(should_unmute_on_set(100, 100, true));
        assert!(!should_unmute_on_set(48, 50, true));
        assert!(!should_unmute_on_set(0, 0, true));
        assert!(!should_unmute_on_set(52, 50, false));

        let own = GUID::from_u128(0x1111_2222_3333_4444_5555_6666_7777_8888);
        let other = GUID::from_u128(0xaaaa_bbbb_cccc_dddd_eeee_ffff_0000_1111);
        let mut last = Some(Volume { level: 50, muted: false });

        // Chính Pilune đổi âm lượng -> không dội lại nhưng vẫn cập nhật mốc gần nhất.
        assert!(!volume_callback_should_emit(own, own, Volume { level: 52, muted: false }, &mut last));
        assert_eq!(last, Some(Volume { level: 52, muted: false }));

        // App khác kéo lại về 50 -> vẫn phải báo vì khác 52.
        assert!(volume_callback_should_emit(other, own, Volume { level: 50, muted: false }, &mut last));
        assert_eq!(last, Some(Volume { level: 50, muted: false }));

        // Tin lặp cùng giá trị -> bỏ qua.
        assert!(!volume_callback_should_emit(other, own, Volume { level: 50, muted: false }, &mut last));
    }

    #[test]
    fn privacy_enumeration_stops_on_invalid_handle() {
        assert!(enum_subkeys(HKEY::default()).is_empty());
    }

    #[test]
    fn privacy_active_and_app_name_parsing() {
        assert!(privacy_entry_active(Some(0), Some(133_800_000_000_000_000)));
        assert!(privacy_entry_active(Some(0), None));
        assert!(!privacy_entry_active(Some(0), Some(0)));
        assert!(!privacy_entry_active(Some(133_800_000_000_000_001), Some(133_800_000_000_000_000)));
        assert!(!privacy_entry_active(None, Some(133_800_000_000_000_000)));
        assert!(!privacy_entry_active(None, None));

        assert_eq!(
            decode_nonpackaged_path("C:#Program Files#Google#Chrome#Application#chrome.exe"),
            r"C:\Program Files\Google\Chrome\Application\chrome.exe"
        );
        assert_eq!(fallback_name_from_exe(r"C:\Program Files\Discord\Discord.exe"), "Discord");
        assert_eq!(fallback_name_from_exe(r"C:\Tools\obs64.EXE"), "obs64");
    }

    #[test]
    fn privacy_filters_system_audio_services_pilune_and_unnamed_apps() {
        let mk_proc = |pid, exe: &str, full: Option<&str>, pfn: Option<&str>, has_window| LiveProc {
            pid,
            exe_lower: exe.to_lowercase(),
            full_path_lower: full.map(|s| s.to_lowercase()),
            pfn_lower: pfn.map(|s| s.to_lowercase()),
            has_window,
        };

        let procs = vec![
            mk_proc(100, "svchost.exe", Some(r"C:\Windows\System32\svchost.exe"), None, false),
            mk_proc(101, "SearchHost.exe", Some(r"C:\Windows\SystemApps\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\SearchHost.exe"), Some("MicrosoftWindows.Client.CBS_cw5n1h2txyewy"), false),
            mk_proc(102, "SystemSettings.exe", Some(r"C:\Windows\ImmersiveControlPanel\SystemSettings.exe"), Some("windows.immersivecontrolpanel_cw5n1h2txyewy"), true),
            mk_proc(103, "RtkAudUService64.exe", Some(r"C:\Program Files\Realtek\Audio\HDA\RtkAudUService64.exe"), None, false),
            mk_proc(104, "NahimicSvc64.exe", Some(r"C:\Program Files\A-Volute\Nahimic\NahimicSvc64.exe"), None, false),
            mk_proc(105, "DAX3API.exe", Some(r"C:\Program Files\Dolby\Dolby DAX3\DAX3API.exe"), None, false),
            mk_proc(106, "pilune.exe", Some(r"C:\Apps\Pilune\pilune.exe"), None, true),
            mk_proc(107, "mystery.exe", Some(r"C:\Tools\mystery.exe"), None, false),
            mk_proc(108, "Discord.exe", Some(r"C:\Users\u\AppData\Local\Discord\Discord.exe"), None, false),
            mk_proc(109, "Discord.exe", Some(r"C:\Users\u\AppData\Local\Discord\Discord.exe"), None, true),
            mk_proc(110, "SoundRec.exe", Some(r"C:\Program Files\WindowsApps\Microsoft.WindowsSoundRecorder_8wekyb3d8bbwe\SoundRec.exe"), Some("Microsoft.WindowsSoundRecorder_8wekyb3d8bbwe"), true),
            mk_proc(111, "RtkAudioConsole.exe", Some(r"C:\Program Files\Realtek\Audio\HDA\RtkAudioConsole.exe"), None, true),
        ];

        let entries = vec![
            RawPrivacyEntry::NonPackaged(r"C:\Windows\System32\svchost.exe".into()),
            RawPrivacyEntry::Packaged("Microsoft.Windows.Search_cw5n1h2txyewy".into()),
            RawPrivacyEntry::Packaged("MicrosoftWindows.Client.CBS_cw5n1h2txyewy".into()),
            RawPrivacyEntry::Packaged("windows.immersivecontrolpanel_cw5n1h2txyewy".into()),
            RawPrivacyEntry::NonPackaged(r"C:\Windows\ImmersiveControlPanel\SystemSettings.exe".into()),
            RawPrivacyEntry::NonPackaged(r"C:\Program Files\Realtek\Audio\HDA\RtkAudUService64.exe".into()),
            RawPrivacyEntry::NonPackaged(r"C:\Program Files\A-Volute\Nahimic\NahimicSvc64.exe".into()),
            RawPrivacyEntry::NonPackaged(r"C:\Program Files\Dolby\Dolby DAX3\DAX3API.exe".into()),
            RawPrivacyEntry::NonPackaged(r"C:\Apps\Pilune\pilune.exe".into()),
            RawPrivacyEntry::NonPackaged(r"C:\Tools\mystery.exe".into()),
            RawPrivacyEntry::NonPackaged(r"C:\Users\u\AppData\Local\Discord\Discord.exe".into()),
            RawPrivacyEntry::Packaged("Microsoft.WindowsSoundRecorder_8wekyb3d8bbwe".into()),
            RawPrivacyEntry::NonPackaged(r"C:\Program Files\Realtek\Audio\HDA\RtkAudioConsole.exe".into()),
        ];

        let exe_name = |path: &str| match path {
            p if p.contains("Discord.exe") => Some("Discord".into()),
            p if p.contains("RtkAudUService64.exe") => Some("Realtek Audio Universal Service".into()),
            p if p.contains("NahimicSvc64.exe") => Some("Nahimic Service".into()),
            p if p.contains("DAX3API.exe") => Some("Dolby DAX API".into()),
            p if p.contains("pilune.exe") => Some("Pilune".into()),
            p if p.contains("RtkAudioConsole.exe") => Some("Realtek Audio Console".into()),
            _ => None,
        };
        let pkg_name = |pfn: &str| match pfn {
            "Microsoft.WindowsSoundRecorder_8wekyb3d8bbwe" => Some("Sound Recorder".into()),
            "windows.immersivecontrolpanel_cw5n1h2txyewy" => Some("Settings".into()),
            "MicrosoftWindows.Client.CBS_cw5n1h2txyewy" => Some("Windows Feature Experience Pack".into()),
            _ => None,
        };

        let mut pids = HashSet::new();
        let names = resolve_privacy_names_with(&entries, &procs, 999, &mut pids, exe_name, pkg_name);
        assert_eq!(names, ["Discord", "Realtek Audio Console", "Sound Recorder"]);

        // Chỉ có dịch vụ nền / Windows -> danh sách rỗng (không hiện dấu micro).
        let bg_only = vec![
            RawPrivacyEntry::NonPackaged(r"C:\Windows\System32\svchost.exe".into()),
            RawPrivacyEntry::NonPackaged(r"C:\Program Files\Realtek\Audio\HDA\RtkAudUService64.exe".into()),
            RawPrivacyEntry::NonPackaged(r"C:\Program Files\A-Volute\Nahimic\NahimicSvc64.exe".into()),
            RawPrivacyEntry::Packaged("MicrosoftWindows.Client.CBS_cw5n1h2txyewy".into()),
            RawPrivacyEntry::NonPackaged(r"C:\Apps\Pilune\pilune.exe".into()),
        ];
        let mut bg_pids = HashSet::new();
        let empty = resolve_privacy_names_with(&bg_only, &procs, 999, &mut bg_pids, exe_name, pkg_name);
        assert!(empty.is_empty());
        assert!(bg_pids.is_empty());
    }

    #[test]
    fn keyboard_native_notifications_only_retry_for_multiple_layouts() {
        use windows::Win32::UI::WindowsAndMessaging::SendMessageW;
        let worker = Worker::start();
        let status = Status::start(&worker, Arc::new(|_| {}));
        assert_ne!(status.hwnd, 0);
        let hwnd = HWND(status.hwnd as *mut c_void);
        let tick = || {
            // SAFETY: Only dispatch to the test's own hidden host.
            unsafe {
                let _ = SendMessageW(hwnd, WM_TIMER, Some(WPARAM(TIMER_KEYBOARD)), None);
            }
        };
        let count = keyboard_layout_count();
        keyboard_changed();
        eprintln!("Windows layouts={count}, retries={}", KEYBOARD_READS.get());
        assert_eq!(KEYBOARD_READS.get(), if count >= 2 { KEYBOARD_REREADS } else { 0 });
        // Simulate layout availability without installing layouts or injecting keys.
        refresh_keyboard(2);
        assert_eq!(KEYBOARD_READS.get(), KEYBOARD_REREADS);
        for left in (0..KEYBOARD_REREADS).rev() {
            tick();
            assert_eq!(KEYBOARD_READS.get(), left);
        }
        refresh_keyboard(2);
        refresh_keyboard(1);
        assert_eq!(KEYBOARD_READS.get(), 0);
        HOST.with(|c| {
            let host = c.borrow();
            let host = host.as_ref().unwrap();
            assert!(host.layout_hooks.iter().all(Option::is_none));
            let mut slot = host.status_slots[0].borrow_mut();
            assert_eq!(slot.last_keyboard, Some(None));
            slot.last_keyboard = None; // A queued tick must not repopulate this cache.
        });
        tick();
        HOST.with(|c| {
            assert!(c.borrow().as_ref().unwrap().status_slots[0].borrow().last_keyboard.is_none());
        });
        refresh_keyboard(2);
        drop(status);
        assert_eq!(KEYBOARD_READS.get(), 0);
    }

    #[test]
    fn keyboard_check_recovers_a_stale_badge_without_starting_retries() {
        let worker = Worker::start();
        let _status = Status::start(&worker, Arc::new(|_| {}));
        let slot = HOST.with(|c| c.borrow().as_ref().unwrap().status_slots[0].clone());
        // Simulate a missed notification without changing the user's keyboard.
        slot.borrow_mut().last_keyboard = Some(Some("stale".into()));
        check_keyboard();
        let current = slot.borrow().last_keyboard.clone().unwrap();
        assert_ne!(current.as_deref(), Some("stale"));
        assert!(slot.borrow_mut().poll_keyboard(&current).is_none());
        assert_eq!(KEYBOARD_READS.get(), 0);
    }

    #[test]
    fn keyboard_variants_are_unique_per_language_and_stable_across_switches() {
        let layouts = [
            (0x0409_0409u32, "EN"), (0x0809_0809, "EN2"), (0xf001_0409, "EN3"),
            (0x0407_0407, "DE"), (0xf012_0407, "DE2"),
            (0x0401_0401, "AR"), (0xf028_0401, "AR2"),
            (0x040c_040c, "FR"), (0x0c0c_0c0c, "FR2"),
            (0x0419_0419, "RU"), (0xf008_0419, "RU2"),
            (0x0429_0429, "FA"), (0xf03a_0429, "FAS"),
            (0x0411_0411, "JA"), (0x0404_0404, "ZH"), (0x0804_0804, "ZH2"),
        ];
        let mut badges = KeyboardBadges::default();
        for (index, (id, expected)) in layouts.iter().copied().enumerate() {
            badges.handles = layouts.iter().map(|&(key, _)| HKL(key as usize as _)).collect();
            badges.handles.rotate_left(index);
            assert_eq!(badges.label(HKL(id as i32 as isize as _)), expected);
        }
    }

    #[test]
    fn keyboard_rebuilds_on_same_size_replacement_and_handles_missing_entries() {
        let us = HKL(0x0409_0409usize as _);
        let uk = HKL(0x0809_0809usize as _);
        let de = HKL(0x0407_0407usize as _);
        let mut badges = KeyboardBadges { handles: vec![us, uk], ..Default::default() };
        assert_eq!(badges.label(uk), "EN2");
        badges.handles = vec![de, uk];
        assert_eq!(badges.label(uk), "EN");
        badges.handles = vec![us, us];
        assert_eq!(badges.label(uk), "EN2");
        badges.handles.clear();
        assert_eq!(badges.label(de), "DE");
    }

    #[test]
    fn keyboard_distinguishes_persian_layouts_with_the_same_language() {
        assert_eq!(keyboard_label(0x0429_0429).as_deref(), Some("FA"));
        assert_eq!(keyboard_label(0xF03A_0429).as_deref(), Some("FAS"));
        assert_eq!(keyboard_label(0x0409_0409).as_deref(), Some("EN"));
        assert_eq!(keyboard_label(0), None);
    }

    #[test]
    fn keyboard_locale_to_short_code() {
        assert_eq!(lang_code_from_locale("en-US").as_deref(), Some("EN"));
        assert_eq!(lang_code_from_locale("vi-VN").as_deref(), Some("VI"));
        assert_eq!(lang_code_from_locale("zh-Hans-CN").as_deref(), Some("ZH"));
        assert_eq!(lang_code_from_locale(""), None);
    }

    #[test]
    fn peak_releases_with_wave() {
        // Không có Status/HOST -> không giữ cache.
        let p = peak();
        assert!((0.0..=1.0).contains(&p));
        assert!(HOST.with(|c| c.borrow().is_none()));

        // Có Status/HOST -> giữ tạm trong lúc đang gọi rồi thả ngay khi ngừng sóng.
        ensure_host_hwnd().unwrap();
        let p1 = peak();
        let p2 = peak();
        assert!((0.0..=1.0).contains(&p1));
        assert!((0.0..=1.0).contains(&p2));

        release_peak();
        assert!(HOST.with_borrow(|h| h.as_ref().is_none_or(|h| h.peak.is_none())));
        maybe_destroy_host();
    }

    #[test]
    fn hidden_host_shares_window_coalesces_wallpaper_300ms_and_cleans_up() {
        use std::sync::atomic::AtomicUsize;
        use std::time::{Duration, Instant};
        use windows::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, IsWindow, MSG, PM_REMOVE, PeekMessageW, SendMessageW,
        };

        let worker = Worker::start();
        let events = Arc::new(AtomicUsize::new(0));
        let ev_clone = events.clone();
        let status = Status::start(
            &worker,
            Arc::new(move |_| {
                ev_clone.fetch_add(1, Ordering::SeqCst);
            }),
        );
        let hits = Arc::new(AtomicUsize::new(0));
        let h_clone = hits.clone();
        let hook = register_wallpaper_hook(move || {
            h_clone.fetch_add(1, Ordering::SeqCst);
        })
        .expect("phải gắn được bộ nghe hình nền lên cửa sổ ẩn");

        // Cả Status và WallpaperHook phải dùng chung đúng một cửa sổ ẩn.
        assert_ne!(status.hwnd, 0);
        assert_eq!(status.hwnd, hook.hwnd);
        let hwnd = HWND(status.hwnd as *mut c_void);

        // Gửi 4 tin đổi hình nền liên tiếp vào cửa sổ ẩn của riêng mình -> gộp 300 ms thành 1 lần gọi.
        for _ in 0..4 {
            // SAFETY: Chỉ gửi trực tiếp vào cửa sổ ẩn của bài test, không quảng bá ra hệ thống.
            unsafe {
                let _ = SendMessageW(
                    hwnd,
                    WM_SETTINGCHANGE,
                    Some(WPARAM(SPI_SETDESKWALLPAPER.0 as usize)),
                    Some(LPARAM(0)),
                );
            }
        }
        assert_eq!(hits.load(Ordering::SeqCst), 0);
        // Tin của bộ theo dõi registry đi chung bộ hẹn với tin của Windows.
        // SAFETY: Tin riêng, gửi vào cửa sổ ẩn của bài test.
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_WALLPAPER);
            let _ = SendMessageW(hwnd, WM_APP_WALLPAPER, None, None);
        }

        let deadline = Instant::now() + Duration::from_millis(550);
        let mut msg = MSG::default();
        while Instant::now() < deadline {
            // SAFETY: Rút tin từ hàng đợi của chính luồng test này.
            unsafe {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
            }
            if hits.load(Ordering::SeqCst) > 0 && Instant::now() + Duration::from_millis(120) < deadline {
                // Chờ thêm một chút để chắc chắn không bắn lần 2.
                std::thread::sleep(Duration::from_millis(80));
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        assert!(events.load(Ordering::SeqCst) >= 5);

        drop(hook);
        // SAFETY: Status vẫn còn sống nên cửa sổ ẩn chưa bị huỷ.
        assert!(unsafe { IsWindow(Some(hwnd)).as_bool() });
        drop(status);
        // SAFETY: Cả hai đã bỏ đi nên cửa sổ ẩn phải bị huỷ sạch.
        assert!(!unsafe { IsWindow(Some(hwnd)).as_bool() });
    }

    #[test]
    fn dir_watch_fires_on_write_and_stops_after_drop() {
        use std::sync::atomic::AtomicUsize;
        use std::time::{Duration, Instant};

        let dir = std::env::temp_dir().join(format!("pilune-we-dir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let h = hits.clone();
        let watch = DirWatch::start(&dir, move || {
            h.fetch_add(1, Ordering::SeqCst);
        })
        .expect("dir watch");
        std::fs::write(dir.join("touch.txt"), b"a").unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while hits.load(Ordering::SeqCst) == 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(hits.load(Ordering::SeqCst) > 0);
        drop(watch);
        std::thread::sleep(Duration::from_millis(300));
        let before = hits.load(Ordering::SeqCst);
        std::fs::write(dir.join("touch2.txt"), b"b").unwrap();
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(hits.load(Ordering::SeqCst), before);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
