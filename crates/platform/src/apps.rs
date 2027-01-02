//! Theo dõi ứng dụng đang mở, cửa sổ, toàn màn hình theo từng màn hình và thao tác cửa sổ.

pub mod jump;
mod profiles;

use pilune_core::t;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::io;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, Once};
use std::time::{Duration, Instant};

use pilune_core::data::{AppEntry, AppWindow, MonitorId, Pic, Rect, WindowId};
use pilune_core::msg::{Emit, Event};
use windows::Win32::Foundation::{
    CloseHandle, E_ACCESSDENIED, ERROR_ACCESS_DENIED, ERROR_CANCELLED, ERROR_SUCCESS, FILETIME, HANDLE, HWND,
    LPARAM, LRESULT, MAX_PATH, POINT, RECT, WIN32_ERROR, WPARAM,
};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITORINFO, MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows::Win32::Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_Link_Arguments, PKEY_Link_TargetParsingPath};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, WIN32_FIND_DATAW,
};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::StructuredStorage::{
    PROPVARIANT, PropVariantClear, PropVariantToStringAlloc,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER, CoCreateInstance, CoTaskMemFree, IPersistFile,
    STGM_READ,
};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};
use windows::Win32::System::SystemInformation::GetWindowsDirectoryW;
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_NAME_FORMAT, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{
    AO_NONE, ApplicationActivationManager, FOLDERID_RoamingAppData, IApplicationActivationManager,
    ILFree, IShellFolder, IShellItem, IShellItem2, IShellLinkW, KF_FLAG_DEFAULT,
    SHCreateItemFromIDList, SHCreateItemFromParsingName, SHCreateItemWithParent,
    SHGetKnownFolderPath, SHParseDisplayName, SEE_MASK_FLAG_NO_UI, SEE_MASK_IDLIST,
    SHELLEXECUTEINFOW, SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_FILESYSPATH, SIGDN_NORMALDISPLAY,
    SLGP_RAWPATH, ShellExecuteExW, ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, CURSOR_SHOWING, CURSORINFO,
    CreateWindowExW, DefWindowProcW, DeregisterShellHookWindow, DestroyWindow,
    EVENT_OBJECT_CLOAKED, EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, EVENT_OBJECT_LOCATIONCHANGE,
    EVENT_OBJECT_REORDER, EVENT_OBJECT_SHOW, EVENT_OBJECT_UNCLOAKED, EVENT_SYSTEM_DESKTOPSWITCH, EVENT_SYSTEM_FOREGROUND,
    EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART, EnumChildWindows, EnumWindows, FLASHW_STOP,
    FLASHWINFO, FindWindowExW, FlashWindowEx, GA_ROOT, GA_ROOTOWNER,
    GW_HWNDPREV, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetAncestor, GetClassNameW, GetClipCursor, GetCursorInfo,
    GetCursorPos, GetDesktopWindow, GetForegroundWindow, GetLastActivePopup, GetShellWindow,
    GetWindow, GetWindowLongW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, HSHELL_HIGHBIT, HSHELL_LANGUAGE, HSHELL_REDRAW,
    HSHELL_WINDOWACTIVATED, IsHungAppWindow, IsIconic, IsWindow, IsWindowVisible,
    KillTimer, OBJID_CURSOR, OBJID_WINDOW, PostMessageW, RegisterClassExW, RegisterShellHookWindow,
    RegisterWindowMessageW, SW_SHOWNORMAL, SetTimer,
    WINDOW_EX_STYLE, WINEVENT_OUTOFCONTEXT,
    WM_APP, WM_CLOSE, WM_TIMER, WNDCLASSEXW, WS_CAPTION, WS_DLGFRAME, WS_EX_APPWINDOW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    WS_THICKFRAME,
};
use windows::core::{BOOL, Interface, PCWSTR, PWSTR, w};

use crate::icons::{self, ComGuard, encode_wide_nul, ensure_worker_com, looks_like_path};
use crate::screens::{self, Screen};
use crate::worker::Worker;

/// Đủ nét khi icon trên thanh phóng to theo chuột.
const ICON_PX: u32 = 48;
/// Alt+Tab and high-DPI displays draw icons larger than [`ICON_PX`].
const LARGE_ICON_PX: u32 = 96;
const TIMER_REFRESH: usize = 1;
const TIMER_FRAME: usize = 2;
const TIMER_ORDER: usize = 4;
/// Explorer changes the window order in several steps. This is long enough for the last one.
const ORDER_SETTLE_MS: u32 = 150;
const TIMER_FULLSCREEN: usize = 3;
// Chromium may change its style and DWM bounds in separate compositor frames.
const FULLSCREEN_SETTLE_MS: [u32; 2] = [150, 450];
/// Nhịp xem khung cửa sổ đang dùng trong lúc chuột di chuyển.
const FRAME_MS: u32 = 150;
/// Con trỏ đứng yên chừng này nhịp thì nghe sự kiện trở lại.
const STILL_TICKS: u8 = 7;
const FAST_DELAY_MS: u32 = 16;
// 80 ms bảo đảm ngay cả khi Windows đánh thức sớm 1 nhịp 15,6 ms, chuỗi đổi tiêu đề 100 ms vẫn tối đa 2 lần gửi.
const SLOW_DELAY_MS: u32 = 80;
const WM_META_READY: u32 = WM_APP + 1;
const WM_RESCAN_NOW: u32 = WM_APP + 2;
const WM_PAUSE_LOCATION: u32 = WM_APP + 3;
const HSHELL_FLASH: usize = (HSHELL_REDRAW | HSHELL_HIGHBIT) as usize;
const HSHELL_RUDEAPPACTIVATED: usize = (HSHELL_WINDOWACTIVATED | HSHELL_HIGHBIT) as usize;
const APPS_HOST_CLASS: PCWSTR = w!("Pilune.Apps.Host");
const APPS_FOLDER_GUID_PREFIX: &str = "::{4234d49b-0245-4df3-b780-389394415653}\\";

/// Các trình gọi app (launcher) chỉ bật hộp tìm ngắn hạn, không có cửa sổ làm việc thật,
/// nên không bao giờ đưa lên hàng ứng dụng trên thanh.
const IGNORED_LAUNCHERS: &[&str] = &[
    "raycast.exe",
    "powertoys.powerlauncher.exe",
    "microsoft.cmdpal.ui.exe",
    "flow.launcher.exe",
    "wox.exe",
    "keypirinha-x64.exe",
    "keypirinha-x86.exe",
    "ueli.exe",
    "launchy.exe",
    "listary.exe",
];

static REGISTER_HOST_CLASS: Once = Once::new();

type SharedInner = Rc<RefCell<Inner>>;
type WeakInner = Weak<RefCell<Inner>>;

thread_local! {
    static HOST_BY_HWND: RefCell<Vec<(isize, WeakInner)>> = const { RefCell::new(Vec::new()) };
    static HOST_BY_HOOK: RefCell<Vec<(isize, WeakInner)>> = const { RefCell::new(Vec::new()) };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RefreshKind {
    Title(WindowId),
    Fast,
    Slow,
}

#[derive(Clone, Debug)]
struct WindowIdentity {
    profile: Option<profiles::Profile>,
    id: String,
    exe: Option<String>,
}

#[derive(Clone, Debug)]
struct MetaEntry {
    name: String,
    icon: Option<Pic>,
    large_icon: Option<Pic>,
    tried_window_icon: bool,
    /// File chạy mà mục trong menu Start trỏ tới, chỉ có khi app được nhận dạng bằng AppUserModelID.
    target: Option<String>,
    /// Arguments of the shortcut, to tell a plain browser pin from one of a profile or web app.
    args: String,
}

#[derive(Clone, Debug)]
enum MetaState {
    Pending,
    Ready(MetaEntry),
}

struct Inner {
    profiles: Arc<Mutex<profiles::Cache>>,
    profile_options: Option<(Vec<String>, bool)>,
    profiles_dirty: bool,
    worker: Worker,
    emit: Emit,
    helper_hwnd: HWND,
    shell_hook_msg: u32,
    alive: Arc<AtomicBool>,
    meta_inbox: Arc<Mutex<Vec<(String, MetaEntry)>>>,
    screens: Vec<Screen>,
    own_hwnds: Vec<WindowId>,
    pinned: Vec<String>,
    open_order: Vec<String>,
    tracked_windows: HashSet<WindowId>,
    attention: HashSet<WindowId>,
    /// Notification windows an app draws itself, until they hide or are activated.
    popups: HashSet<WindowId>,
    last_used: HashMap<WindowId, u64>,
    use_seq: u64,
    steam_parents: HashMap<u32, Option<String>>,
    pid_cache: HashMap<u32, (Option<String>, Option<String>)>,
    hwnd_cache: HashMap<WindowId, (u32, WindowIdentity)>,
    meta: HashMap<String, MetaState>,
    /// File chạy -> AppUserModelID của app đã ghim. App tự đặt mã lúc chạy thì từ ngoài chỉ thấy file chạy,
    /// nên phải đối chiếu mới biết cửa sổ thuộc về app ghim nào.
    alias: HashMap<String, String>,
    /// The profile whose windows sit on a plain browser pin.
    browser_claims: HashMap<String, String>,
    /// Apps hidden from the bar. A hidden profile never moves onto a visible pin.
    hidden: Vec<String>,
    last_apps: Option<Vec<AppEntry>>,
    front_icons: Vec<Option<Pic>>,
    large_icons: HashMap<String, Pic>,
    watch_bounds: bool,
    desktop_widgets: bool,
    widget_hwnds: Vec<WindowId>,
    /// Tells when Explorer moves the desktop in the window order, and its process.
    order_hook: Option<(HWINEVENTHOOK, u32)>,
    last_bounds: Vec<(MonitorId, bool, Rect)>,
    last_fullscreen: Vec<bool>,
    exclusive_probe: Option<(WindowId, Frame, bool)>,
    fullscreen_checks: usize,
    fg_hwnd: WindowId,
    last_maximized: Option<WindowId>,
    fg_hook: Option<HWINEVENTHOOK>,
    fg_hook_target: (u32, u32),
    frame_watch: Option<FrameWatch>,
    locations: LocationBurst,
    away: bool,
    desktop_hook: bool,
    static_hooks: Vec<HWINEVENTHOOK>,
    pending_refresh: Option<RefreshKind>,
    /// Every docked window while Pilune runs, visible or hidden, still watched for destroy.
    drawer_docked: HashSet<WindowId>,
    drawer_docked_fs: HashSet<WindowId>,
}

/// Khung và kiểu của cửa sổ đang dùng. Vào hay ra toàn màn hình, phóng to, kéo đi đều làm nó đổi.
type Frame = (i32, i32, i32, i32, i32);

/// Thay cho hook vị trí trong lúc chuột di chuyển.
struct FrameWatch {
    frame: Frame,
    cursor: (i32, i32),
    still: u8,
}

// Windows can scope LOCATIONCHANGE to a thread, but not to OBJID_WINDOW.
// A playing video or animated accessibility tree can notify hundreds of times per second.
#[derive(Default)]
struct LocationBurst {
    start: u32,
    count: u8,
}

impl LocationBurst {
    fn noisy(&mut self, time: u32) -> bool {
        if self.count == 0 || time.wrapping_sub(self.start) > 200 {
            self.start = time;
            self.count = 0;
        }
        self.count = self.count.saturating_add(1);
        self.active()
    }

    fn active(&self) -> bool {
        self.count >= 8
    }
}

#[test]
fn sparse_locations_never_arm_a_timer() {
    let mut burst = LocationBurst::default();
    assert_eq!((0..100).filter(|i| burst.noisy(i * 50)).count(), 0);
    assert_eq!((0..8).filter(|i| burst.noisy((u32::MAX - 4).wrapping_add(*i))).count(), 1);
    assert!(!burst.noisy(500));
}

fn newly_maximized(previous: &mut Option<WindowId>, current: Option<WindowId>) -> bool {
    let old = std::mem::replace(previous, current);
    current.is_some() && current != old
}

#[test]
fn maximizing_the_active_window_requests_one_fit_until_restored() {
    let mut previous = None;
    for (window, request) in [(None, false), (Some(7), true), (Some(7), false), (None, false),
        (Some(7), true), (Some(8), true), (Some(8), false)] {
        assert_eq!(newly_maximized(&mut previous, window), request);
    }
}

fn frame_of(id: WindowId) -> Frame {
    let hwnd = HWND(id as _);
    let mut r = RECT::default();
    // SAFETY: Chỉ đọc khung và kiểu, cửa sổ đã đóng thì cho giá trị rỗng.
    let style = unsafe {
        let _ = GetWindowRect(hwnd, &mut r);
        GetWindowLongW(hwnd, GWL_STYLE)
    };
    (r.left, r.top, r.right, r.bottom, style)
}

fn cursor_at() -> (i32, i32) {
    let mut p = Default::default();
    // SAFETY: p là vùng ghi hợp lệ.
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// Chạy trên luồng giao diện, nghe WinEvent và ShellHook để phát `Event::Apps` và `Event::Fullscreen`.
pub struct Apps {
    inner: Rc<RefCell<Inner>>,
    _com: ComGuard,
    _links: crate::worker::PollHandle,
}

impl Apps {
    pub fn start(worker: &Worker, emit: Emit) -> Self {
        let com = ComGuard::init();
        let initial_screens = screens::screens().unwrap_or_default();
        let initial_fs = vec![false; initial_screens.len()];
        let helper_hwnd = create_helper_window();
        // SAFETY: RegisterWindowMessageW nhận chuỗi tĩnh kết thúc bằng NUL.
        let shell_hook_msg = unsafe { RegisterWindowMessageW(w!("SHELLHOOK")) };
        if !helper_hwnd.0.is_null() {
            // SAFETY: helper_hwnd là cửa sổ cấp cao ẩn do luồng này tạo ra.
            unsafe {
                let _ = RegisterShellHookWindow(helper_hwnd);
            }
        }

        let inner = Rc::new(RefCell::new(Inner {
            profiles: Default::default(),
            profile_options: None,
            profiles_dirty: false,
            worker: worker.clone(),
            emit,
            helper_hwnd,
            shell_hook_msg,
            alive: Arc::new(AtomicBool::new(true)),
            meta_inbox: Arc::new(Mutex::new(Vec::new())),
            screens: initial_screens,
            own_hwnds: Vec::new(),
            pinned: Vec::new(),
            open_order: Vec::new(),
            tracked_windows: HashSet::new(),
            attention: HashSet::new(),
            popups: HashSet::new(),
            last_used: HashMap::new(),
            use_seq: 0,
            steam_parents: HashMap::new(),
            pid_cache: HashMap::new(),
            hwnd_cache: HashMap::new(),
            meta: HashMap::new(),
            alias: HashMap::new(),
            browser_claims: HashMap::new(),
            hidden: vec![],
            last_apps: None,
            front_icons: Vec::new(),
            large_icons: HashMap::new(),
            watch_bounds: false,
            desktop_widgets: false,
            widget_hwnds: Vec::new(),
            order_hook: None,
            last_bounds: vec![],
            last_fullscreen: initial_fs,
            exclusive_probe: None,
            fullscreen_checks: 0,
            fg_hwnd: 0,
            last_maximized: None,
            fg_hook: None,
            fg_hook_target: (0, 0),
            frame_watch: None,
            locations: LocationBurst::default(),
            away: false,
            desktop_hook: false,
            static_hooks: Vec::new(),
            pending_refresh: None,
            drawer_docked: HashSet::new(),
            drawer_docked_fs: HashSet::new(),
        }));

        if !helper_hwnd.0.is_null() {
            let weak = Rc::downgrade(&inner);
            HOST_BY_HWND.with(|slot| {
                slot.borrow_mut().push((helper_hwnd.0 as isize, weak));
            });
        }

        {
            let weak = Rc::downgrade(&inner);
            let mut st = inner.borrow_mut();
            st.install_static_hooks(&weak);
            // SAFETY: GetForegroundWindow luôn an toàn trên luồng UI.
            let fg = unsafe { GetForegroundWindow() };
            st.sync_fg_location_hook(fg, &weak);
            if !fg.0.is_null() {
                st.mark_used(fg.0 as isize);
            }
            st.scan_and_emit();
        }

        let host = helper_hwnd.0 as isize;
        let alive = inner.borrow().alive.clone();
        let mut previous = None;
        let mut changes = LinkChanges::default();
        let links = worker.every(5, move || {
            ensure_worker_com();
            if let Some(dir) = taskbar_pinned_dir().and_then(|d| d.parent().map(Path::to_owned))
                && !changes.due(&dir)
            {
                return;
            }
            let files = link_files();
            let changed = previous.as_ref().is_some_and(|old| old != &files);
            previous = Some(files);
            if changed && host != 0 && alive.load(Ordering::Acquire) {
                // SAFETY: Gửi tín hiệu không chứa con trỏ cho cửa sổ phụ của Pilune.
                unsafe { let _ = PostMessageW(Some(HWND(host as *mut c_void)), WM_RESCAN_NOW, WPARAM(1), LPARAM(0)); }
            }
        });
        Self { inner, _com: com, _links: links }
    }

    /// Keep foreground and shell notifications, but stop tracking geometry while locked or asleep.
    pub fn pause_locations(&self, away: bool) {
        let mut st = self.inner.borrow_mut();
        if st.away == away { return; }
        st.away = away;
        // SAFETY: Read the current foreground again after unlock, even if activation was missed.
        let fg = if away { HWND::default() } else { unsafe { GetForegroundWindow() } };
        st.sync_fg_location_hook(fg, &Rc::downgrade(&self.inner));
        if away { st.arm_fullscreen_check(0); } else { st.schedule_refresh(RefreshKind::Fast); }
    }

    pub fn desktop_widgets(&self, enabled: bool) {
        let mut st = self.inner.borrow_mut();
        if st.desktop_widgets != enabled {
            st.desktop_widgets = enabled;
            st.sync_order_hook(&Rc::downgrade(&self.inner));
            // SAFETY: Query only. Also initialize when the first widget is added on the desktop.
            let hwnd = unsafe { GetForegroundWindow() };
            (st.emit)(Event::DesktopFront(enabled && is_desktop(hwnd)));
            st.scan_and_emit();
        }
    }

    pub fn watch_bounds(&self, on: bool) {
        let mut st = self.inner.borrow_mut();
        if st.watch_bounds != on {
            st.watch_bounds = on;
            st.scan_and_emit();
        }
    }

    pub fn screens(&self, s: &[Screen]) {
        let mut st = self.inner.borrow_mut();
        st.screens = s.to_vec();
        st.last_fullscreen.resize(s.len(), false);
        st.exclusive_probe = None;
        st.scan_and_emit();
    }

    /// The windows that have to stay right above the desktop.
    pub fn widget_windows(&self, hwnds: Vec<isize>) {
        self.inner.borrow_mut().widget_hwnds = hwnds;
    }

    pub fn own(&self, hwnds: &[isize]) {
        let mut st = self.inner.borrow_mut();
        st.own_hwnds = hwnds.to_vec();
        st.scan_and_emit();
    }

    pub fn configure(&self, config: &pilune_core::config::Config) {
        let ids = config.apps.meta_ids();
        let mut pins = ids.clone();
        pins.extend(config.start.pinned.iter().flatten().cloned());
        {
            let mut st = self.inner.borrow_mut();
            st.watch_desktop(&Rc::downgrade(&self.inner), config.dock.workspaces);
            if st.profile_options.as_ref().is_some_and(|(old, enabled)| *old != pins || *enabled != config.dock.browser_profiles) {
                st.hwnd_cache.retain(|_, (_, w)| !w.exe.as_deref().is_some_and(profiles::browser));
            }
            st.profile_options = Some((pins, config.dock.browser_profiles));
            st.profiles_dirty = true;
            st.hidden.clone_from(&config.apps.hidden);
        }
        self.pinned(&ids);
    }

    pub fn launcher(&self, id: &str) -> impl FnOnce() -> io::Result<()> + Send + 'static {
        let st = self.inner.borrow();
        let profile = st.hwnd_cache.values().find(|(_, w)| w.id == id).and_then(|(_, w)| w.profile.clone());
        let cache = st.profiles.clone();
        let id = id.to_owned();
        move || profiles::launch(&cache, &id, profile).unwrap_or_else(|| launch(&id))
    }

    pub fn drawer_set_docked(&self, docked: &[WindowId]) {
        let mut st = self.inner.borrow_mut();
        let next: HashSet<WindowId> = docked.iter().copied().collect();
        let changed = st.drawer_docked != next;
        st.drawer_docked = next;
        if changed {
            st.schedule_refresh(RefreshKind::Fast);
        }
        st.sync_docked_fullscreen();
    }

    /// Notify core whether the foreground window belongs to a docked app page.
    pub fn drawer_sync_foreground(&self) {
        self.inner.borrow().emit_drawer_foreground();
    }

    /// Báo danh sách app ghim để đọc tên và icon ngay cả khi app chưa mở.
    pub fn pinned(&self, ids: &[String]) {
        let mut st = self.inner.borrow_mut();
        let mut unique = Vec::with_capacity(ids.len());
        for id in ids {
            if !id.is_empty() && !unique.iter().any(|x| x == id) {
                unique.push(id.clone());
            }
        }
        st.pinned = unique;
        st.rebuild_alias();
        let to_load: Vec<(String, Option<String>, Option<HWND>)> =
            st.pinned.iter().cloned().map(|id| (id, None, None)).collect();
        st.ensure_meta_batch(to_load);
        st.scan_and_emit();
    }
}

impl Drop for Apps {
    fn drop(&mut self) {
        let mut st = self.inner.borrow_mut();
        st.alive.store(false, Ordering::Release);

        if let Some(h) = st.fg_hook.take() {
            unregister_hook(h);
            // SAFETY: h là hook hợp lệ do luồng này cài đặt.
            unsafe {
                let _ = UnhookWinEvent(h);
            }
        }
        let order = st.order_hook.take().map(|(h, _)| h);
        for h in st.static_hooks.drain(..).chain(order) {
            unregister_hook(h);
            // SAFETY: h là hook hợp lệ do luồng này cài đặt.
            unsafe {
                let _ = UnhookWinEvent(h);
            }
        }

        let hwnd = st.helper_hwnd;
        st.helper_hwnd = HWND::default();
        if !hwnd.0.is_null() {
            let key = hwnd.0 as isize;
            HOST_BY_HWND.with(|slot| slot.borrow_mut().retain(|(k, _)| *k != key));
            // SAFETY: helper_hwnd do luồng này tạo và sở hữu.
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_REFRESH);
                let _ = KillTimer(Some(hwnd), TIMER_FRAME);
                let _ = KillTimer(Some(hwnd), TIMER_FULLSCREEN);
                let _ = DeregisterShellHookWindow(hwnd);
                if IsWindow(Some(hwnd)).as_bool() {
                    let _ = DestroyWindow(hwnd);
                }
            }
        }
    }
}

impl Inner {
    fn install_static_hooks(&mut self, weak: &Weak<RefCell<Inner>>) {
        let ranges = [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ];
        self.install_ranges(weak, &ranges);
        self.watch_desktop(weak, false);
    }

    fn watch_desktop(&mut self, weak: &Weak<RefCell<Inner>>, enabled: bool) {
        if !self.desktop_hook && (enabled || crate::recovery::watching()) {
            let n = self.static_hooks.len();
            self.install_ranges(weak, &[(EVENT_SYSTEM_DESKTOPSWITCH, EVENT_SYSTEM_DESKTOPSWITCH)]);
            self.desktop_hook = self.static_hooks.len() > n;
        } else if self.desktop_hook && !enabled && !crate::recovery::watching()
            && let Some(hook) = self.static_hooks.pop()
        {
            self.desktop_hook = false;
            unregister_hook(hook);
            // SAFETY: The desktop hook is installed last and owned by this thread.
            unsafe { let _ = UnhookWinEvent(hook); }
        }
    }

    fn install_ranges(&mut self, weak: &Weak<RefCell<Inner>>, ranges: &[(u32, u32)]) {
        for &(min_ev, max_ev) in ranges {
            // SAFETY: WINEVENT_OUTOFCONTEXT chạy đồng bộ trong vòng thông điệp của luồng này, không chèn DLL.
            let h = unsafe {
                SetWinEventHook(
                    min_ev,
                    max_ev,
                    None,
                    Some(win_event_proc),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                )
            };
            if !h.is_invalid() {
                register_hook(h, weak.clone());
                self.static_hooks.push(h);
            }
        }
    }

    fn sync_fg_location_hook(&mut self, fg: HWND, weak: &Weak<RefCell<Inner>>) {
        let fg = if self.away { HWND::default() } else { fg };
        self.fg_hwnd = fg.0 as isize;
        let mut pid = 0u32;
        let tid = if fg.0.is_null() {
            0
        } else {
            // SAFETY: Đọc TID và PID của cửa sổ đang ở trước.
            unsafe { GetWindowThreadProcessId(fg, Some(&mut pid)) }
        };
        if (pid, tid) == self.fg_hook_target {
            return;
        }
        self.unhook_location();
        self.stop_frame_watch();
        self.fg_hook_target = (0, 0);
        self.locations = LocationBurst::default();
        if pid == 0 || tid == 0 {
            return;
        }
        self.hook_location(pid, tid, weak);
    }

    fn unhook_location(&mut self) {
        if let Some(old) = self.fg_hook.take() {
            unregister_hook(old);
            // SAFETY: Gỡ hook đổi vị trí của cửa sổ trước đó.
            unsafe {
                let _ = UnhookWinEvent(old);
            }
        }
    }

    fn stop_frame_watch(&mut self) {
        if self.frame_watch.take().is_some() {
            // SAFETY: Hẹn giờ do chính luồng này đặt.
            let _ = unsafe { KillTimer(Some(self.helper_hwnd), TIMER_FRAME) };
        }
    }

    /// Windows gửi mỗi bước đi của con trỏ qua cùng mã với đổi vị trí cửa sổ, hơn 200 lần mỗi giây, và không cho lọc.
    /// Vì vậy lúc chuột đi thì gỡ hook, tự xem khung cửa sổ theo nhịp thưa. Chuột đứng yên thì nghe lại, không còn nhịp nào.
    fn watch_frame(&mut self, interval: u32) {
        if self.frame_watch.is_some() || self.helper_hwnd.0.is_null() {
            return;
        }
        // SAFETY: helper_hwnd thuộc luồng này. Hook được gỡ ở nhịp đầu, không gỡ ngay trong lời gọi của chính nó.
        if unsafe { SetTimer(Some(self.helper_hwnd), TIMER_FRAME, interval, None) } != 0 {
            self.frame_watch = Some(FrameWatch { frame: frame_of(self.fg_hwnd), cursor: cursor_at(), still: 0 });
            // The first sample may already include a resize whose hook was missed.
            self.arm_fullscreen_check(0);
        }
    }

    fn on_frame_tick(&mut self, weak: &Weak<RefCell<Inner>>, cursor: (i32, i32)) {
        // KillTimer does not remove an already queued WM_TIMER.
        let Some(watch) = &mut self.frame_watch else { return };
        watch.still = if cursor == watch.cursor { watch.still + 1 } else { 0 };
        watch.cursor = cursor;
        // Probe again after about one second of stillness at either sampling rate.
        let done = watch.still >= if self.locations.active() { 16 } else { STILL_TICKS };
        self.unhook_location();
        if done {
            // Nghe lại trước rồi mới đọc khung, để không lọt thay đổi nào ở giữa.
            let (pid, tid) = self.fg_hook_target;
            self.hook_location(pid, tid, weak);
        }
        let frame = frame_of(self.fg_hwnd);
        if self.frame_watch.as_mut().is_some_and(|w| std::mem::replace(&mut w.frame, frame) != frame) {
            self.schedule_refresh(if self.locations.active() { RefreshKind::Fast } else { RefreshKind::Slow });
        }
        if done {
            self.locations = LocationBurst::default();
            self.stop_frame_watch();
        }
    }

    /// Explorer lifts the desktop for "Show desktop" a moment after it becomes the foreground window,
    /// and lowers it a moment after an app does. Only the change of order tells when.
    fn sync_order_hook(&mut self, weak: &Weak<RefCell<Inner>>) {
        let mut pid = 0;
        if self.desktop_widgets {
            // SAFETY: Only reads which process owns the desktop.
            unsafe { GetWindowThreadProcessId(GetShellWindow(), Some(&mut pid)) };
        }
        if self.order_hook.map_or(0, |(_, p)| p) == pid { return; }
        if let Some((old, _)) = self.order_hook.take() {
            unregister_hook(old);
            // SAFETY: This thread owns the hook.
            unsafe { let _ = UnhookWinEvent(old); }
        }
        if pid == 0 { return; }
        // SAFETY: An out-of-context hook on one process. It is removed above or in Drop.
        let h = unsafe {
            SetWinEventHook(EVENT_OBJECT_REORDER, EVENT_OBJECT_REORDER, None, Some(win_event_proc), pid, 0, WINEVENT_OUTOFCONTEXT)
        };
        if !h.is_invalid() {
            register_hook(h, weak.clone());
            self.order_hook = Some((h, pid));
        }
    }

    /// Asks for new places unless every widget stands right above the desktop. Explorer may lift the desktop
    /// between two widgets, so the one next to it says nothing about the others.
    fn on_reorder(&self) {
        // SAFETY: Only reads the window order.
        let above = |h: WindowId| unsafe { GetWindow(HWND(h as *mut c_void), GW_HWNDPREV) }.ok().map(|p| p.0 as WindowId);
        let seated = seated(desktop_window().0 as WindowId, &self.widget_hwnds, above);
        // SAFETY: Only reads the state of our own windows.
        let shown = self.widget_hwnds.iter().filter(|h| unsafe { IsWindowVisible(HWND(**h as *mut c_void)) }.as_bool()).count();
        if seated < shown.max(1) {
            // SAFETY: Only reads which window is in front.
            (self.emit)(Event::DesktopFront(is_desktop(unsafe { GetForegroundWindow() })));
        }
    }

    fn hook_location(&mut self, pid: u32, tid: u32, weak: &Weak<RefCell<Inner>>) {
        // Chỉ nghe EVENT_OBJECT_LOCATIONCHANGE của đúng luồng cửa sổ đang ở trước, không nghe toàn máy.
        // SAFETY: WINEVENT_OUTOFCONTEXT gắn vào đúng pid/tid, tự gỡ khi đổi cửa sổ trước hoặc khi Drop.
        let h = unsafe {
            SetWinEventHook(
                EVENT_OBJECT_LOCATIONCHANGE,
                EVENT_OBJECT_LOCATIONCHANGE,
                None,
                Some(win_event_proc),
                pid,
                tid,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if !h.is_invalid() {
            register_hook(h, weak.clone());
            self.fg_hook = Some(h);
            self.fg_hook_target = (pid, tid);
        }
    }

    fn mark_used(&mut self, wid: WindowId) {
        if wid == 0 {
            return;
        }
        self.use_seq = self.use_seq.saturating_add(1);
        self.last_used.insert(wid, self.use_seq);
    }

    fn any_fullscreen(&self) -> bool {
        self.last_fullscreen.iter().any(|&on| on)
    }

    fn is_own(&self, wid: WindowId) -> bool {
        wid == self.helper_hwnd.0 as isize || self.own_hwnds.contains(&wid)
    }

    fn emit_drawer_foreground(&self) {
        if self.drawer_docked.is_empty() {
            return;
        }
        // SAFETY: Reads the foreground window on the UI thread.
        let fg = unsafe { GetForegroundWindow() };
        let wid = fg.0 as isize;
        if wid == 0 || self.is_own(wid) {
            return;
        }
        // Dialogs of the docked window count as inside. Other windows of the same browser do not.
        // SAFETY: Reads the owner chain of a window, a closed one gives a null handle.
        let owner = unsafe { GetAncestor(fg, GA_ROOTOWNER) }.0 as isize;
        let inside = self.drawer_docked.contains(&wid) || self.drawer_docked.contains(&owner);
        (self.emit)(Event::DrawerForeground { inside });
    }

    fn schedule_refresh(&mut self, kind: RefreshKind) {
        if self.helper_hwnd.0.is_null() {
            return;
        }
        // Giữ nguyên hạn của timer chậm. Khi có thay đổi khác hoặc nhiều
        // cửa sổ cùng đổi tên, quét đầy đủ một lần ở hạn cũ.
        match (self.pending_refresh, kind) {
            (Some(RefreshKind::Title(a)), RefreshKind::Title(b)) if a == b => {}
            (Some(RefreshKind::Title(_)), RefreshKind::Title(_) | RefreshKind::Slow) => {
                self.pending_refresh = Some(RefreshKind::Slow);
            }
            // Đã có nhịp nhanh thì giữ nguyên; sự kiện đổi tiêu đề không ghi đè nhịp đang chờ.
            (Some(RefreshKind::Fast), _) | (Some(RefreshKind::Slow), RefreshKind::Slow | RefreshKind::Title(_)) => {}
            (None, RefreshKind::Slow | RefreshKind::Title(_)) => {
                self.pending_refresh = Some(kind);
                // SAFETY: helper_hwnd thuộc luồng hiện tại; SetTimer một lần được huỷ trong WM_TIMER.
                unsafe {
                    let _ = SetTimer(Some(self.helper_hwnd), TIMER_REFRESH, SLOW_DELAY_MS, None);
                }
            }
            (_, RefreshKind::Fast) => {
                self.pending_refresh = Some(RefreshKind::Fast);
                // SAFETY: helper_hwnd thuộc luồng hiện tại; nâng lên nhịp nhanh 16 ms.
                unsafe {
                    let _ = SetTimer(Some(self.helper_hwnd), TIMER_REFRESH, FAST_DELAY_MS, None);
                }
            }
        }
    }

    fn on_timer(&mut self) {
        let pending = self.pending_refresh.take();
        if !self.helper_hwnd.0.is_null() {
            // SAFETY: Huỷ bộ hẹn giờ một lần sau khi đã nổ để không lặp khi rảnh.
            unsafe {
                let _ = KillTimer(Some(self.helper_hwnd), TIMER_REFRESH);
            }
        }
        if let Some(RefreshKind::Title(id)) = pending && self.refresh_title(id) {
            return;
        }
        self.scan_and_emit();
    }

    fn refresh_profiles(&mut self) {
        // Ignore bounds-only scans during window drags.
        if !std::mem::take(&mut self.profiles_dirty) { return }
        let Some((pins, enabled)) = self.profile_options.clone() else { return };
        let live = self.hwnd_cache.values().filter_map(|(_, w)| Some((w.id.clone(), w.profile.clone()?))).collect();
        let cache = self.profiles.clone();
        let emit = self.emit.clone();
        self.worker.run(move || {
            ensure_worker_com();
            cache.lock().unwrap().refresh(live, &pins, enabled, &emit);
        });
    }

    fn refresh_title(&mut self, id: WindowId) -> bool {
        self.refresh_profiles();
        let hwnd = HWND(id as _);
        let mut pid = 0;
        // SAFETY: HWND có thể đã biến mất trong lúc chờ timer. Khi đó quét lại.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        // A window that belongs to no app has no title to show. A waiting UAC prompt flashes every second.
        if pid != 0 && !self.hwnd_cache.contains_key(&id) && self.identify_window(hwnd).is_none() {
            return true;
        }
        if pid == 0 || self.hwnd_cache.get(&id).is_none_or(|(old, _)| *old != pid) {
            return false;
        }
        let Some(apps) = &mut self.last_apps else { return false };
        let Some(win) = apps.iter_mut().flat_map(|a| &mut a.windows).find(|w| w.id == id)
            else { return false };
        let title = read_window_title(hwnd);
        if win.title != title {
            win.title = title;
            (self.emit)(Event::Apps(apps.clone()));
        }
        true
    }

    fn drain_meta_inbox(&mut self) {
        let ready = {
            let mut guard = self.meta_inbox.lock().unwrap();
            std::mem::take(&mut *guard)
        };
        if ready.is_empty() {
            return;
        }
        for (id, entry) in ready {
            self.meta.insert(id, MetaState::Ready(entry));
        }
        self.rebuild_alias();
        self.scan_and_emit();
    }

    /// Cửa sổ của một exe nhận về đúng app đang ghim trỏ tới exe đó, trừ khi chính exe cũng được ghim.
    fn rebuild_alias(&mut self) {
        self.alias = pinned_aliases(&self.pinned, &self.meta);
    }

    fn ensure_meta_batch(&mut self, items: Vec<(String, Option<String>, Option<HWND>)>) {
        let mut batch: Vec<(String, Option<String>, Option<isize>)> = Vec::new();
        for (id, exe, hwnd) in items {
            let need = match self.meta.get(&id) {
                Some(MetaState::Pending) => false,
                Some(MetaState::Ready(entry)) => {
                    // Nếu app ghim ban đầu chưa mở nên chưa có icon, thử lấy lại từ WM_GETICON một lần khi có cửa sổ.
                    entry.icon.is_none() && !entry.tried_window_icon && hwnd.is_some()
                }
                None => true,
            };
            if need {
                self.meta.insert(id.clone(), MetaState::Pending);
                batch.push((id, exe, hwnd.map(|h| h.0 as isize)));
            }
        }
        if batch.is_empty() {
            return;
        }

        let inbox = self.meta_inbox.clone();
        let alive = self.alive.clone();
        let target_hwnd = self.helper_hwnd.0 as isize;

        self.worker.run(move || {
            ensure_worker_com();
            let links = shortcuts();
            let mut resolved = Vec::with_capacity(batch.len());
            for (id, exe, hwnd_raw) in batch {
                let h = hwnd_raw.map(|v| HWND(v as *mut c_void));
                let link = shortcut_for(&links, &id);
                let name = link.and_then(|l| shell_item_display_name(&l.path))
                    .unwrap_or_else(|| resolve_app_name(&id, exe.as_deref()));
                let icon_at = |px| link.and_then(|l| icons::plain_icon(&l.path, px))
                    .or_else(|| icons::icon_for_app(&id, exe.as_deref(), h, px));
                let icon = icon_at(ICON_PX);
                let side = |p: &Pic| p.0.w.max(p.0.h);
                let large_icon = icon.as_ref().filter(|p| side(p) < LARGE_ICON_PX)
                    .and_then(|small| icon_at(LARGE_ICON_PX).filter(|p| side(p) > side(small)));
                let own = (link.is_none() && is_shortcut(Path::new(&id))).then(|| read_shortcut(Path::new(&id))).flatten();
                let (target, args) = link.or(own.as_ref())
                    .and_then(|l| Some((l.target.clone()?, l.args.clone())))
                    .or_else(|| link_target(&id).map(|target| (target, link_args(&id))))
                    .map_or_else(Default::default, |(target, args)| (Some(target), args));
                resolved.push((
                    id,
                    MetaEntry {
                        name,
                        icon,
                        large_icon,
                        tried_window_icon: hwnd_raw.is_some(),
                        target,
                        args,
                    },
                ));
            }
            inbox.lock().unwrap().extend(resolved);
            if alive.load(Ordering::Acquire) && target_hwnd != 0 {
                // SAFETY: alive xác nhận helper_hwnd chưa bị Drop huỷ; PostMessageW an toàn xuyên luồng.
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(target_hwnd as *mut c_void)),
                        WM_META_READY,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }
        });
    }

    fn scan_and_emit(&mut self) {
        let start = app_cycles();
        self.scan_windows();
        add_cost(0, app_cycles().saturating_sub(start));
    }

    fn scan_windows(&mut self) {
        let mut all_own = self.own_hwnds.clone();
        if !self.helper_hwnd.0.is_null() {
            all_own.push(self.helper_hwnd.0 as isize);
        }

        // SAFETY: GetForegroundWindow luôn an toàn trên luồng giao diện.
        let fg = unsafe { GetForegroundWindow() };
        let fg_wid = fg.0 as isize;
        // The foreground location hook also schedules a scan when an already active window maximizes.
        let maximized = (fg_wid != 0 && !self.is_own(fg_wid) && crate::arrange::zoomed(fg)).then_some(fg_wid);
        if newly_maximized(&mut self.last_maximized, maximized) {
            (self.emit)(Event::ForegroundMaximized);
        }
        if fg_wid != 0 {
            self.attention.remove(&fg_wid);
        }

        self.popups.remove(&fg_wid);
        let mut hwnds = app_window_states(&all_own);
        hwnds.retain(|(h, _)| !self.popups.contains(&(h.0 as isize)));
        let live_set: HashSet<WindowId> = hwnds.iter().map(|(h, _)| h.0 as isize).collect();
        self.attention.retain(|wid| live_set.contains(wid));
        self.last_used.retain(|wid, _| live_set.contains(wid));
        self.hwnd_cache.retain(|wid, (_, w)| {
            let keep = live_set.contains(wid);
            self.profiles_dirty |= !keep && w.profile.is_some();
            keep
        });
        self.tracked_windows = live_set;

        let mut live_pids = HashSet::new();
        let mut bounds = Vec::new();
        let mut raw_windows = Vec::with_capacity(hwnds.len());
        let mut meta_requests: Vec<(String, Option<String>, Option<HWND>)> = Vec::new();

        for (z_order, (hwnd, minimized)) in hwnds.into_iter().enumerate() {
            let wid = hwnd.0 as isize;
            if self.drawer_docked.contains(&wid) {
                continue;
            }
            let Some((pid, mut ident)) = self.identify_window(hwnd) else {
                continue;
            };
            if let Some(exe) = ident.exe.as_deref()
                && (exe == ident.id || (version_root(exe).is_some() && ident.profile.is_none()
                    && !profiles::browser(exe) && !self.pinned.contains(&ident.id)))
            {
                let parent = if ident.id.ends_with(r"\steamwebhelper.exe")
                    && self.alias.keys().any(|p| p.ends_with(r"\steam.exe"))
                {
                    self.steam_parents.entry(pid).or_insert_with(|| steam_parent(pid, &ident.id)).as_ref()
                } else { None };
                if let Some(id) = self.alias.get(&install_key(parent.map_or(exe, String::as_str))) {
                    ident.id.clone_from(id);
                }
            }
            live_pids.insert(pid);
            let title = read_window_title(hwnd);
            let active = !minimized && wid == fg_wid;
            let attention = !active && self.attention.contains(&wid);
            let monitor = monitor_index_for(hwnd, &self.screens);
            if (self.watch_bounds || self.desktop_widgets) && !minimized && let Some(rect) = visible_bounds(hwnd) {
                // SAFETY: IsZoomed chỉ đọc trạng thái HWND vừa liệt kê.
                let max = unsafe { windows::Win32::UI::WindowsAndMessaging::IsZoomed(hwnd).as_bool() };
                bounds.push((monitor, max, rect));
            }
            let last_used = self.last_used.get(&wid).copied().unwrap_or(0);

            meta_requests.push((ident.id.clone(), ident.exe, Some(hwnd)));
            raw_windows.push(RawWindow {
                id: wid,
                app_id: ident.id,
                title,
                monitor,
                minimized,
                active,
                attention,
                z_order,
                last_used,
            });
        }
        // A browser may publish the profile folder before its window AUMID.
        // Use a pinned peer from that same folder regardless of enumeration order.
        if self.profiles_dirty {
            let peers: HashMap<_, _> = self.hwnd_cache.values().filter_map(|(_, w)| {
                let profile = w.profile.as_ref()?;
                self.pinned.contains(&w.id).then(|| (profile.fallback_id(), w.id.clone()))
            }).collect();
            if !peers.is_empty() {
                for (w, meta) in raw_windows.iter_mut().zip(&mut meta_requests) {
                    if let Some(id) = peers.get(&w.app_id)
                        && let Some((_, cached)) = self.hwnd_cache.get_mut(&w.id)
                    {
                        cached.id.clone_from(id);
                        w.app_id.clone_from(id);
                        meta.0.clone_from(id);
                    }
                }
            }
        }
        self.adopt_browser_windows(&mut raw_windows, &mut meta_requests);
        self.steam_parents.retain(|pid, _| live_pids.contains(pid));
        self.pid_cache.retain(|pid, _| live_pids.contains(pid));
        self.ensure_meta_batch(meta_requests);
        self.refresh_profiles();

        // Mã cửa sổ đã giải bí danh, mục ghim giữ cả đích của lối tắt.
        let active = raw_windows.iter().map(|w| w.app_id.as_str())
            .chain(self.pinned.iter().map(String::as_str))
            .collect();
        trim_meta(&mut self.meta, &active);
        let meta_snapshot: HashMap<String, AppMeta> = self
            .meta
            .iter()
            .filter_map(|(k, v)| match v {
                MetaState::Ready(e) => Some((
                    k.clone(),
                    AppMeta {
                        name: e.name.clone(),
                        icon: e.icon.clone(),
                    },
                )),
                MetaState::Pending => None,
            })
            .collect();

        if self.last_bounds != bounds {
            self.last_bounds.clone_from(&bounds);
            (self.emit)(Event::BarWindows(bounds));
        }
        // EnumWindows đã xếp từ trước ra sau. Bỏ qua cửa sổ của chính Pilune.
        if fg_wid == 0 || !self.is_own(fg_wid) {
            let desktop = !raw_windows.iter().any(|w| w.active);
            let mut changed = self.front_icons.len() != self.screens.len();
            self.front_icons.resize(self.screens.len(), None);
            for (mon, slot) in self.front_icons.iter_mut().enumerate() {
                let icon = raw_windows.iter()
                    .find(|w| !desktop && w.monitor == mon && !w.minimized && !crate::recovery::wanted(w.id))
                    .and_then(|w| meta_snapshot.get(&w.app_id))
                    .and_then(|m| m.icon.as_ref());
                if slot.as_ref() != icon {
                    *slot = icon.cloned();
                    changed = true;
                }
            }
            if changed {
                (self.emit)(Event::FrontIcons(self.front_icons.clone()));
            }
        }
        let large_icons: HashMap<String, Pic> = self.meta.iter()
            .filter_map(|(id, state)| match state {
                MetaState::Ready(e) => Some((id.clone(), e.large_icon.clone()?)),
                MetaState::Pending => None,
            })
            .collect();
        if self.large_icons != large_icons {
            self.large_icons.clone_from(&large_icons);
            (self.emit)(Event::LargeIcons(large_icons));
        }
        let next_apps = build_apps(&raw_windows, &mut self.open_order, &self.pinned, &meta_snapshot);
        if self.last_apps.as_ref() != Some(&next_apps) {
            self.last_apps = Some(next_apps.clone());
            (self.emit)(Event::Apps(next_apps));
        }

        self.update_fullscreen(&all_own);
        self.sync_docked_fullscreen();
        self.arm_fullscreen_check(0);
    }

    /// Put the windows of a browser profile without its own pin on the pin of that browser, as the Windows taskbar does.
    fn adopt_browser_windows(&mut self, windows: &mut [RawWindow], metas: &mut [(String, Option<String>, Option<HWND>)]) {
        let loose: Vec<_> = windows.iter().filter_map(|w| {
            let profile = self.hwnd_cache.get(&w.id)?.1.profile.as_ref()?;
            (profile.fallback_id() == w.app_id && !self.pinned.contains(&w.app_id) && !self.hidden.contains(&w.app_id))
                .then(|| (w.app_id.clone(), profile.exe().to_owned(), profile.folder()))
        }).collect();
        if loose.is_empty() {
            self.browser_claims.clear();
            return;
        }
        let pins: Vec<_> = self.pinned.iter().filter_map(|id| {
            let (target, args) = match self.meta.get(id) {
                Some(MetaState::Ready(m)) => (m.target.as_deref(), m.args.as_str()),
                _ => (None, ""),
            };
            let exe = target.or_else(|| looks_like_path(id).then_some(id.as_str()))?;
            Some(profiles::Pin { id, exe, args, used: windows.iter().any(|w| &w.app_id == id) })
        }).collect();
        let homes = profiles::adopt(&pins, &loose, &mut self.browser_claims);
        for (w, meta) in windows.iter_mut().zip(metas) {
            if let Some(id) = homes.get(&w.app_id) {
                w.app_id.clone_from(id);
                meta.0.clone_from(id);
            }
        }
    }

    fn sync_docked_fullscreen(&mut self) {
        if self.drawer_docked.is_empty() {
            self.drawer_docked_fs.clear();
            return;
        }
        let rects: Vec<Rect> = self.screens.iter().map(|s| s.info.rect).collect();
        // SAFETY: Desktop and shell handles are always valid on this thread.
        let desktop = unsafe { GetDesktopWindow() };
        // SAFETY: Shell window handle is always valid on this thread.
        let shell = unsafe { GetShellWindow() };
        let docked: Vec<WindowId> = self.drawer_docked.iter().copied().collect();
        for wid in docked {
            let hwnd = HWND(wid as *mut std::ffi::c_void);
            let on = probe_window(hwnd, &[], desktop, shell, false)
                .is_some_and(|p| rects.iter().any(|mon| is_fullscreen_candidate(&p, *mon)));
            let was = self.drawer_docked_fs.contains(&wid);
            if on == was {
                continue;
            }
            if on {
                self.drawer_docked_fs.insert(wid);
            } else {
                self.drawer_docked_fs.remove(&wid);
            }
            (self.emit)(Event::DrawerDockedFullscreen { window: wid, on });
        }
        self.drawer_docked_fs.retain(|w| self.drawer_docked.contains(w));
    }

    // A new transition replaces the previous deadline. No periodic idle polling.
    fn arm_fullscreen_check(&mut self, step: usize) {
        let hwnd = self.helper_hwnd;
        if hwnd.is_invalid() { return; }
        self.fullscreen_checks = 0;
        // SAFETY: This thread owns the helper window and the timer has no callback.
        unsafe {
            if !self.away && let Some(&delay) = FULLSCREEN_SETTLE_MS.get(step) {
                if SetTimer(Some(hwnd), TIMER_FULLSCREEN, delay, None) != 0 {
                    self.fullscreen_checks = step + 1;
                }
            } else {
                let _ = KillTimer(Some(hwnd), TIMER_FULLSCREEN);
            }
        }
    }

    fn recheck_fullscreen(&mut self) {
        if self.fullscreen_checks == 0 { return; }
        self.arm_fullscreen_check(self.fullscreen_checks);
        if self.away { return; }
        let mut own = self.own_hwnds.clone();
        own.push(self.helper_hwnd.0 as isize);
        self.update_fullscreen(&own);
        self.sync_docked_fullscreen();
    }

    fn update_fullscreen(&mut self, all_own: &[WindowId]) {
        if self.last_fullscreen.len() != self.screens.len() {
            self.last_fullscreen.resize(self.screens.len(), false);
        }
        let rects: Vec<Rect> = self.screens.iter().map(|s| s.info.rect).collect();
        let next = detect_monitors_fullscreen(&rects, all_own, &self.drawer_docked, &mut self.exclusive_probe);
        let mut changes = Vec::new();
        for (idx, fs) in next.into_iter().enumerate() {
            if self.last_fullscreen[idx] != fs {
                self.last_fullscreen[idx] = fs;
                changes.push((idx, fs));
            }
        }
        for (idx, fs) in changes {
            (self.emit)(Event::Fullscreen(idx, fs));
        }
    }

    fn identify_window(&mut self, hwnd: HWND) -> Option<(u32, WindowIdentity)> {
        let wid = hwnd.0 as isize;
        let mut pid = 0u32;
        // SAFETY: Lấy PID của cửa sổ hợp lệ.
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        if pid == 0 {
            return None;
        }
        if let Some((cached_pid, ident)) = self.hwnd_cache.get(&wid)
            && *cached_pid == pid
        {
            return Some((pid, ident.clone()));
        }

        let win_aumid = window_aumid(hwnd);
        let mut effective_pid = pid;
        let mut child_aumid = None;

        // Ứng dụng UWP nằm trong ApplicationFrameHost.exe: tìm cửa sổ con có PID thật của app.
        if is_class(hwnd, "ApplicationFrameWindow")
            && let Some((child_hwnd, child_pid)) = find_uwp_child(hwnd, pid)
        {
            effective_pid = child_pid;
            if win_aumid.is_none() {
                child_aumid = window_aumid(child_hwnd);
            }
        }

        let (proc_aumid, exe) = self
            .pid_cache
            .entry(effective_pid)
            .or_insert_with(|| query_process_identity(effective_pid))
            .clone();

        let profile = exe.as_deref().and_then(|path| profiles::Profile::window(hwnd, path));
        let profile_id = profile.as_ref().map(|p| {
            let fallback = p.fallback_id();
            let Some((pins, enabled)) = &self.profile_options else { return fallback };
            if pins.contains(&fallback) { return fallback; }
            if let Some(id) = win_aumid.as_ref().filter(|id| pins.contains(id)) {
                return id.clone();
            }
            if !enabled && let Some(path) = &exe { return path.clone(); }
            fallback
        });
        let id = profile_id.or(win_aumid)
            .or(child_aumid)
            .or(proc_aumid)
            .or_else(|| exe.clone())?;
        if exe.as_deref().is_some_and(is_ignored_launcher) || is_ignored_launcher(&id) {
            return None;
        }
        self.profiles_dirty |= profile.is_some();
        let profile = profile.filter(|_| exe.as_ref() != Some(&id));
        let ident = WindowIdentity { id, exe, profile };
        self.hwnd_cache.insert(wid, (pid, ident.clone()));
        Some((effective_pid, ident))
    }

    fn on_shell_hook(&mut self, code: usize, wid: WindowId, weak: &Weak<RefCell<Inner>>) {
        if code == HSHELL_LANGUAGE as usize {
            return crate::status::keyboard_changed();
        }
        if wid == 0 || self.is_own(wid) {
            return;
        }
        // Đổi tiêu đề. Không nghe `EVENT_OBJECT_NAMECHANGE`: Windows bắn nó cho mọi nút, tab và mỗi lần con trỏ chuột đổi hình.
        if code == HSHELL_REDRAW as usize {
            if self.tracked_windows.contains(&wid) {
                if let Some((_, w)) = self.hwnd_cache.get(&wid)
                    && w.exe.as_deref().is_some_and(profiles::browser)
                {
                    // Chromium can set the properties after showing the window.
                    self.profiles_dirty = true;
                    if w.profile.is_none() {
                        self.hwnd_cache.remove(&wid);
                    }
                }
                self.schedule_refresh(RefreshKind::Title(wid));
            }
        } else if code == HSHELL_FLASH {
            // SAFETY: Kiểm tra cửa sổ đang ở trước để không bật cờ đòi chú ý cho cửa sổ đã active.
            let fg = unsafe { GetForegroundWindow().0 as isize };
            if asked(wid) {
                stop_flash(HWND(wid as *mut c_void));
            } else if wid != fg && self.attention.insert(wid) {
                self.schedule_refresh(RefreshKind::Fast);
            }
        } else if code == HSHELL_WINDOWACTIVATED as usize || code == HSHELL_RUDEAPPACTIVATED {
            let hwnd = HWND(wid as *mut c_void);
            self.sync_fg_location_hook(hwnd, weak);
            self.mark_used(wid);
            self.attention.remove(&wid);
            // A fullscreen activation can be the only notification after a rapid F11 toggle.
            self.schedule_refresh(RefreshKind::Fast);
        }
    }

    fn on_win_event(&mut self, event: u32, hwnd: HWND, weak: &Weak<RefCell<Inner>>) {
        let wid = hwnd.0 as isize;
        if self.is_own(wid) {
            return;
        }
        match event {
            EVENT_OBJECT_LOCATIONCHANGE => {
                // Kéo cửa sổ gửi sự kiện liên tục: 12 lần quét mỗi giây là đủ cho đổi màn hình và toàn màn hình.
                if wid == self.fg_hwnd {
                    self.schedule_refresh(RefreshKind::Slow);
                }
            }
            EVENT_SYSTEM_FOREGROUND => {
                if self.desktop_widgets {
                    self.sync_order_hook(weak);
                    (self.emit)(Event::DesktopFront(is_desktop(hwnd)));
                }
                self.profiles_dirty |= self.hwnd_cache.get(&wid).is_some_and(|(_, w)| w.profile.is_some());
                self.sync_fg_location_hook(hwnd, weak);
                self.mark_used(wid);
                self.attention.remove(&wid);
                self.popups.remove(&wid);
                self.emit_drawer_foreground();
                self.schedule_refresh(RefreshKind::Fast);
            }
            EVENT_OBJECT_DESTROY => {
                if self.drawer_docked.remove(&wid) {
                    (self.emit)(Event::DrawerClosed(wid));
                }
                let was_tracked = self.tracked_windows.contains(&wid)
                    || wid == self.fg_hwnd
                    || self.any_fullscreen();
                self.attention.remove(&wid);
                self.popups.remove(&wid);
                self.last_used.remove(&wid);
                self.profiles_dirty |= self.hwnd_cache.remove(&wid).is_some_and(|(_, w)| w.profile.is_some());
                if was_tracked {
                    self.schedule_refresh(RefreshKind::Fast);
                }
            }
            EVENT_OBJECT_HIDE => {
                self.popups.remove(&wid);
                if self.tracked_windows.contains(&wid)
                    || wid == self.fg_hwnd
                    || self.any_fullscreen()
                {
                    self.schedule_refresh(RefreshKind::Fast);
                }
            }
            EVENT_OBJECT_SHOW => {
                // Bỏ qua cửa sổ con, tooltip (WS_EX_TOOLWINDOW) và popup NOACTIVATE nhỏ không phủ màn hình.
                // SAFETY: Chỉ đọc quan hệ gốc, style và vùng chữ nhật của HWND từ WinEvent.
                let relevant = unsafe {
                    let root = GetAncestor(hwnd, GA_ROOT);
                    let is_root = root.0.is_null() || root == hwnd;
                    let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                    if !is_root || ex & (WS_EX_TOOLWINDOW.0 | WS_EX_APPWINDOW.0) == WS_EX_TOOLWINDOW.0 {
                        false
                    } else if (ex & WS_EX_NOACTIVATE.0) != 0 && (ex & WS_EX_APPWINDOW.0) == 0 {
                        let mut rc = RECT::default();
                        GetWindowRect(hwnd, &mut rc).is_ok() && {
                            let r = Rect {
                                x: rc.left,
                                y: rc.top,
                                w: rc.right - rc.left,
                                h: rc.bottom - rc.top,
                            };
                            self.screens.iter().any(|s| rect_covers(r, s.info.rect))
                        }
                    } else {
                        true
                    }
                };
                if relevant {
                    self.hwnd_cache.remove(&wid);
                    if notification_popup(hwnd)
                        && self.popups.insert(wid)
                        && let Some((_, ident)) = self.identify_window(hwnd)
                    {
                        let id = self.alias.get(&ident.id).cloned().unwrap_or(ident.id);
                        (self.emit)(Event::AppPopup(id));
                    }
                    self.schedule_refresh(RefreshKind::Fast);
                }
            }
            EVENT_OBJECT_CLOAKED
            | EVENT_OBJECT_UNCLOAKED
            | EVENT_SYSTEM_MINIMIZESTART
            | EVENT_SYSTEM_MINIMIZEEND => {
                // SAFETY: Chỉ xử lý cửa sổ cấp cao.
                let is_root = unsafe {
                    let root = GetAncestor(hwnd, GA_ROOT);
                    root.0.is_null() || root == hwnd
                };
                if is_root {
                    self.schedule_refresh(RefreshKind::Fast);
                }
            }
            _ => {}
        }
    }
}

fn register_hook(h: HWINEVENTHOOK, weak: Weak<RefCell<Inner>>) {
    HOST_BY_HOOK.with(|slot| slot.borrow_mut().push((h.0 as isize, weak)));
}

fn unregister_hook(h: HWINEVENTHOOK) {
    let key = h.0 as isize;
    HOST_BY_HOOK.with(|slot| slot.borrow_mut().retain(|(k, _)| *k != key));
}

fn lookup_by_hwnd(hwnd: HWND) -> Option<SharedInner> {
    let key = hwnd.0 as isize;
    HOST_BY_HWND.with(|slot| {
        slot.borrow()
            .iter()
            .find(|(k, _)| *k == key)
            .and_then(|(_, w)| w.upgrade())
    })
}

fn helper_of(host: &WeakInner) -> Option<HWND> {
    HOST_BY_HWND.with(|slot| slot.borrow().iter().find(|(_, w)| w.ptr_eq(host)).map(|(k, _)| HWND(*k as *mut c_void)))
}

fn lookup_by_hook(hook: HWINEVENTHOOK) -> Option<(SharedInner, WeakInner)> {
    let key = hook.0 as isize;
    HOST_BY_HOOK.with(|slot| {
        slot.borrow()
            .iter()
            .find(|(k, _)| *k == key)
            .and_then(|(_, w)| w.upgrade().map(|rc| (rc, w.clone())))
    })
}

fn create_helper_window() -> HWND {
    // SAFETY: Đăng ký lớp cửa sổ ẩn cấp cao để nhận SHELLHOOK và WM_TIMER trên luồng UI.
    unsafe {
        let Ok(inst) = GetModuleHandleW(None) else {
            return HWND::default();
        };
        REGISTER_HOST_CLASS.call_once(|| {
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(helper_wnd_proc),
                hInstance: inst.into(),
                lpszClassName: APPS_HOST_CLASS,
                ..Default::default()
            };
            RegisterClassExW(&wc);
        });
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            APPS_HOST_CLASS,
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(inst.into()),
            None,
        )
        .unwrap_or_default()
    }
}

unsafe extern "system" fn helper_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if let Some(rc) = lookup_by_hwnd(hwnd) {
        let weak = Rc::downgrade(&rc);
        if let Ok(mut st) = rc.try_borrow_mut() {
            if msg == WM_TIMER && wparam.0 == TIMER_REFRESH {
                st.on_timer();
                return LRESULT(0);
            }
            if msg == WM_TIMER && wparam.0 == TIMER_FULLSCREEN {
                st.recheck_fullscreen();
                return LRESULT(0);
            }
            if msg == WM_TIMER && wparam.0 == TIMER_FRAME {
                st.on_frame_tick(&weak, cursor_at());
                return LRESULT(0);
            }
            if msg == WM_TIMER && wparam.0 == TIMER_ORDER {
                // SAFETY: The helper belongs to this thread.
                unsafe { let _ = KillTimer(Some(hwnd), TIMER_ORDER); }
                st.on_reorder();
                return LRESULT(0);
            }
            if msg == WM_PAUSE_LOCATION {
                if st.frame_watch.is_some() && st.locations.active() {
                    st.unhook_location();
                }
                return LRESULT(0);
            }
            if msg == WM_META_READY {
                st.drain_meta_inbox();
                return LRESULT(0);
            }
            if msg == WM_RESCAN_NOW {
                if wparam.0 == 1 {
                    let ids = st.pinned.clone();
                    for id in &ids { st.meta.remove(id); }
                    st.rebuild_alias();
                    st.ensure_meta_batch(ids.into_iter().map(|id| (id,None,None)).collect());
                }
                st.scan_and_emit();
                return LRESULT(0);
            }
            if st.shell_hook_msg != 0 && msg == st.shell_hook_msg {
                st.on_shell_hook(wparam.0, lparam.0, &weak);
                return LRESULT(0);
            }
        } else if msg == WM_TIMER || msg == WM_META_READY {
            // Đang trong lần mượn trước: đẩy lại một lượt quét ngay sau khi thoát khung hiện tại.
            // SAFETY: helper_hwnd thuộc luồng hiện tại.
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_RESCAN_NOW, WPARAM(0), LPARAM(0));
            }
            return LRESULT(0);
        }
    }
    // SAFETY: Chuyển tiếp mọi thông điệp khác cho DefWindowProcW.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

// Chỉ đếm các nhánh bị lọc, không gọi Windows thêm trên đường nóng này.
thread_local! {
    static EVENT_COUNTS: std::cell::Cell<[u64; 4]> = const { std::cell::Cell::new([0; 4]) };
    static APP_COSTS: std::cell::Cell<[(u64, u64); 2]> = const { std::cell::Cell::new([(0, 0); 2]) };
}

fn app_cycles() -> u64 {
    use windows::Win32::System::{Threading::GetCurrentThread, WindowsProgramming::QueryThreadCycleTime};
    let mut n = 0;
    // SAFETY: Đọc chu kỳ trên luồng đăng ký.
    let _ = unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut n) };
    n
}

fn add_cost(index: usize, cycles: u64) {
    let mut costs = APP_COSTS.get();
    costs[index].0 += 1;
    costs[index].1 += cycles;
    APP_COSTS.set(costs);
}

/// Số sự kiện theo nhánh lọc và chi phí quét, xử lý sự kiện hợp lệ từ lần đọc trước.
pub fn take_app_costs() -> ([u64; 4], [(u64, u64); 2]) {
    (EVENT_COUNTS.take(), APP_COSTS.take())
}

unsafe extern "system" fn win_event_proc(
    hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _event_thread: u32,
    event_time: u32,
) {
    if event == EVENT_OBJECT_REORDER {
        // SAFETY: A constant handle.
        if hwnd == unsafe { GetDesktopWindow() }
            && let Some((rc, weak)) = lookup_by_hook(hook)
        {
            // Busy while a scan waits for another program. The timer looks again, and stays until it can.
            if let Ok(st) = rc.try_borrow() { st.on_reorder(); }
            if let Some(helper) = helper_of(&weak) {
                // SAFETY: The helper belongs to this thread.
                unsafe { SetTimer(Some(helper), TIMER_ORDER, ORDER_SETTLE_MS, None) };
            }
        }
        return;
    }
    if matches!(event, EVENT_SYSTEM_DESKTOPSWITCH | EVENT_SYSTEM_FOREGROUND | EVENT_OBJECT_CLOAKED | EVENT_OBJECT_UNCLOAKED)
        && let Some((rc, _)) = lookup_by_hook(hook)
        && let Ok(st) = rc.try_borrow()
    {
        crate::recovery::event(&st.worker);
    }
    let bucket = if hwnd.0.is_null() { 0 } else if id_object != OBJID_WINDOW.0 { 1 }
        else if id_child != CHILDID_SELF as i32 { 2 } else { 3 };
    let mut counts = EVENT_COUNTS.get();
    counts[bucket] += 1;
    EVENT_COUNTS.set(counts);
    if bucket != 3 {
        if event == EVENT_OBJECT_LOCATIONCHANGE
            && let Some((rc, _)) = lookup_by_hook(hook)
            && let Ok(mut st) = rc.try_borrow_mut()
        {
            if id_object == OBJID_CURSOR.0 {
                st.watch_frame(FRAME_MS);
            } else if st.frame_watch.is_none() && st.locations.noisy(event_time) {
                // Keep frame detection plus refresh within the normal slow refresh interval.
                st.watch_frame(SLOW_DELAY_MS - FAST_DELAY_MS);
                // Leave the callback before unhooking. The first timer is also a fallback.
                // SAFETY: The helper belongs to this thread. No pointers cross the queue.
                unsafe { let _ = PostMessageW(Some(st.helper_hwnd), WM_PAUSE_LOCATION, WPARAM(0), LPARAM(0)); }
            }
        }
        return;
    }
    // Mỗi 32 callback lấy một mẫu để chi phí đo không lấn át xử lý.
    let start = (counts[3] % 32 == 1).then(app_cycles);
    let Some((rc, weak)) = lookup_by_hook(hook) else {
        return;
    };
    if let Ok(mut st) = rc.try_borrow_mut() {
        st.on_win_event(event, hwnd, &weak);
    }
    if let Some(start) = start {
        add_cost(1, app_cycles().saturating_sub(start));
    }
}

// ---- Thao tác cửa sổ và mở app ----

/// Cửa sổ nháy trong chừng này sau cú bấm của người dùng là vì Windows từ chối nó lên trước, không phải đòi chú ý.
const FLASH_OURS: Duration = Duration::from_millis(1_500);
/// Lúc gần nhất người dùng bấm vào từng cửa sổ qua Pilune.
static ASKED: LazyLock<Mutex<HashMap<WindowId, Instant>>> = LazyLock::new(Default::default);

fn asked(w: WindowId) -> bool {
    let all = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    all.get(&w).is_some_and(|at| at.elapsed() < FLASH_OURS)
}

fn ask(w: WindowId, show: bool) {
    let mut all = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    all.retain(|_, at| at.elapsed() < FLASH_OURS);
    all.insert(w, Instant::now());
    drop(all);
    crate::raise::ask(w, show);
}

/// Bị từ chối lên trước thì Windows nháy cửa sổ bảy lần rồi để nguyên dấu.
pub(crate) fn stop_flash(hwnd: HWND) {
    let info = FLASHWINFO { cbSize: size_of::<FLASHWINFO>() as u32, hwnd, dwFlags: FLASHW_STOP, ..Default::default() };
    // SAFETY: Cấu trúc đủ cỡ, sống suốt lời gọi. Cửa sổ đã đóng thì Windows bỏ qua.
    unsafe {
        let _ = FlashWindowEx(&info);
    }
}

/// Mở lại cửa sổ đang thu nhỏ và đưa lên trước, xem [`crate::raise`].
pub fn activate(w: WindowId) {
    ask(w, true);
}

pub fn minimize(w: WindowId) {
    ask(w, false);
}

/// Cửa sổ còn hiện và vẫn của tiến trình đó.
pub(crate) fn is_open(w: WindowId, pid: u32) -> bool {
    let hwnd = HWND(w as *mut c_void);
    let mut owner = 0u32;
    // SAFETY: Chỉ đọc trạng thái; cửa sổ đã mất thì các hàm trả về 0.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut owner));
        owner == pid && IsWindowVisible(hwnd).as_bool()
    }
}

/// Gửi `WM_CLOSE` tới cửa sổ. Nếu bị từ chối quyền (app đang chạy bằng quyền quản trị) thì trả về PID
/// để tầng gọi nhờ `pilune-clean` đóng thay.
pub fn close(w: WindowId) -> Option<u32> {
    let hwnd = HWND(w as *mut c_void);
    // SAFETY: Gửi WM_CLOSE bất đồng bộ để cửa sổ tự đóng sạch (giữ hộp thoại hỏi lưu nếu có).
    unsafe {
        if hwnd.0.is_null() || !IsWindow(Some(hwnd)).as_bool() {
            return None;
        }
        if let Err(e) = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0))
            && (e.code() == ERROR_ACCESS_DENIED.to_hresult() || e.code() == E_ACCESSDENIED)
        {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid > 4 && pid != std::process::id() {
                return Some(pid);
            }
        }
    }
    None
}

fn is_ignored_launcher(path_or_name: &str) -> bool {
    let name = path_or_name.rsplit(['\\', '/']).next().unwrap_or(path_or_name);
    IGNORED_LAUNCHERS
        .iter()
        .any(|x| name.eq_ignore_ascii_case(x))
}

fn windows_directory() -> String {
    let mut buf = [0u16; 32768];
    // SAFETY: GetWindowsDirectoryW đọc thư mục cài Windows trực tiếp từ hệ điều hành.
    let n = unsafe { GetWindowsDirectoryW(Some(&mut buf)) } as usize;
    if n == 0 || n >= buf.len() {
        return r"C:\Windows".into();
    }
    String::from_utf16_lossy(&buf[..n])
}

fn is_protected_exe_path(exe: &str, windows_dir: &str) -> bool {
    let norm = |s: &str| {
        let s = s.strip_prefix(r"\\?\").unwrap_or(s);
        s.replace('/', "\\").trim_end_matches('\\').to_ascii_lowercase()
    };
    let path = norm(exe);
    if path.is_empty() {
        return true;
    }
    let name = path.rsplit('\\').next().unwrap_or(&path);
    if matches!(name, "explorer.exe" | "pilune.exe" | "pilune-clean.exe") {
        return true;
    }
    let win = norm(windows_dir);
    if win.is_empty() {
        return true;
    }
    path == win
        || path
            .strip_prefix(&win)
            .is_some_and(|rest| rest.starts_with('\\'))
}

fn effective_window_pid(hwnd: HWND) -> Option<u32> {
    let mut pid = 0u32;
    // SAFETY: Đọc PID của HWND đang sống và truy cửa sổ con UWP nếu nằm trong ApplicationFrameWindow.
    unsafe {
        if hwnd.0.is_null() || !IsWindow(Some(hwnd)).as_bool() {
            return None;
        }
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid == 0 {
        return None;
    }
    if is_class(hwnd, "ApplicationFrameWindow")
        && let Some((_, child_pid)) = find_uwp_child(hwnd, pid)
    {
        return Some(child_pid);
    }
    Some(pid)
}

fn handle_start_time(h: HANDLE) -> Option<u64> {
    let (mut c, mut e, mut k, mut u) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    // SAFETY: Handle còn sống có quyền PROCESS_QUERY_LIMITED_INFORMATION.
    unsafe { GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u).ok()? };
    Some((u64::from(c.dwHighDateTime) << 32) | u64::from(c.dwLowDateTime))
}

pub(crate) fn query_exe_and_start(pid: u32) -> Option<(String, u64)> {
    // SAFETY: Mở tiến trình chỉ để đọc đường dẫn ảnh và giờ khởi động, đóng handle trước khi trả về.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = vec![0u16; 32768];
        let mut len = buf.len() as u32;
        let exe = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
            .ok()
            .map(|_| String::from_utf16_lossy(&buf[..len as usize]));
        let start = handle_start_time(h);
        let _ = CloseHandle(h);
        Some((exe?, start?))
    }
}

fn is_on_top(h: HWND) -> bool {
    // SAFETY: Only reads the style. A closed window gives 0.
    unsafe { GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 }
}

/// Keep a window above the others. `false` when Windows refuses, such as for an app that runs as administrator.
pub fn keep_on_top(w: WindowId, on: bool) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        HWND_NOTOPMOST, HWND_TOPMOST, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos,
    };
    let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
    // SAFETY: Changes only the order, without waiting for the app. A closed window gives an error.
    unsafe { SetWindowPos(HWND(w as *mut c_void), Some(after), 0, 0, 0, 0, flags) }.is_ok()
}

/// Kiểm tra cửa sổ nào đang treo (`IsHungAppWindow`) và app có được phép hiện mục "Buộc tắt" hay không.
pub fn inspect_menu(windows: &[WindowId]) -> (Vec<WindowId>, Vec<WindowId>, bool) {
    let win_dir = windows_directory();
    let self_pid = std::process::id();
    let mut hung = Vec::new();
    let mut top = Vec::new();
    let mut any_pid = false;
    let mut any_protected = false;

    for &wid in windows {
        let hwnd = HWND(wid as *mut c_void);
        if hwnd.0.is_null() {
            continue;
        }
        // SAFETY: Kiểm tra cửa sổ tồn tại và trạng thái treo, không chặn ngay cả khi app đích đang đứng hình.
        let (alive, is_hung) = unsafe {
            let alive = IsWindow(Some(hwnd)).as_bool();
            let is_hung = alive && IsHungAppWindow(hwnd).as_bool();
            (alive, is_hung)
        };
        if !alive {
            continue;
        }
        if is_hung {
            hung.push(wid);
        }
        if is_on_top(hwnd) {
            top.push(wid);
        }
        if let Some(pid) = effective_window_pid(hwnd) {
            any_pid = true;
            if pid <= 4
                || pid == self_pid
                || query_exe_and_start(pid)
                    .is_none_or(|(exe, _)| is_protected_exe_path(&exe, &win_dir))
            {
                any_protected = true;
            }
        }
    }
    (hung, top, any_pid && !any_protected)
}

fn terminate_pid_if_matches(pid: u32, expected_start: u64) -> io::Result<bool> {
    if pid <= 4 || pid == std::process::id() || expected_start == 0 {
        return Ok(false);
    }
    // SAFETY: Mở tiến trình, kiểm tra lại giờ khởi động ngay trước TerminateProcess rồi đóng handle.
    unsafe {
        let h = match OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE,
            false,
            pid,
        ) {
            Ok(h) => h,
            Err(e) => return Err(io::Error::from_raw_os_error(e.code().0)),
        };
        let killed = if handle_start_time(h) == Some(expected_start) {
            let ok = TerminateProcess(h, 1).is_ok();
            if ok {
                WaitForSingleObject(h, 1_500);
            }
            ok
        } else {
            false
        };
        let _ = CloseHandle(h);
        Ok(killed)
    }
}

/// Buộc tắt các tiến trình đang giữ `windows`, kiểm tra lại PID, giờ khởi động và danh sách bảo vệ
/// (`explorer.exe`, thư mục Windows) ngay trước khi tắt. Bị từ chối quyền thì nhờ `pilune-clean`.
/// Trả về `false` khi còn cửa sổ chưa tắt được, trừ khi người dùng không cấp quyền.
pub fn force_kill(windows: &[WindowId]) -> bool {
    let win_dir = windows_directory();
    let self_pid = std::process::id();
    let mut targets: Vec<(u32, u64)> = Vec::new();
    for &wid in windows {
        let hwnd = HWND(wid as *mut c_void);
        let Some(pid) = effective_window_pid(hwnd) else {
            continue;
        };
        if pid <= 4 || pid == self_pid || targets.iter().any(|(p, _)| *p == pid) {
            continue;
        }
        let Some((exe, start)) = query_exe_and_start(pid) else {
            continue;
        };
        if is_protected_exe_path(&exe, &win_dir) {
            continue;
        }
        targets.push((pid, start));
    }

    for &(pid, start) in &targets {
        // Kiểm tra lại trước lúc tắt rằng tiến trình vẫn thuộc vùng cho phép và vẫn giữ một trong các cửa sổ.
        let still_owns = windows
            .iter()
            .any(|&wid| effective_window_pid(HWND(wid as *mut c_void)) == Some(pid));
        if !still_owns
            || query_exe_and_start(pid)
                .is_none_or(|(exe, s)| s != start || is_protected_exe_path(&exe, &win_dir))
        {
            continue;
        }
        match terminate_pid_if_matches(pid, start) {
            Ok(_) => {}
            Err(e) if e.raw_os_error() == Some(ERROR_ACCESS_DENIED.0 as i32)
                || e.raw_os_error() == Some(E_ACCESSDENIED.0) =>
            {
                if crate::clean::force_kill(pid, start).is_err_and(|e| e.code() == ERROR_CANCELLED.to_hresult()) {
                    return true;
                }
            }
            Err(_) => {}
        }
    }
    !windows.iter().any(|&w| targets.iter().any(|&(pid, _)| is_open(w, pid)))
}

struct OwnedPidl(*mut ITEMIDLIST);

impl Drop for OwnedPidl {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: PIDL do SHParseDisplayName hoặc GetIDList cấp phát.
            unsafe { ILFree(Some(self.0)) };
        }
    }
}

pub const SHORTCUT_ARG: &str = "--open-shortcut";

pub(crate) fn is_shortcut(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
}

/// Khi mở .lnk, phần mở rộng của Shell có thể giữ cả menu của đích đến
/// sau khi STA đã thoát. Chỉ tiến trình ngắn hạn mới nạp các menu đó.
pub(crate) fn launch_shortcut(path: &Path) -> io::Result<()> {
    use std::process::Command;
    let status = Command::new(std::env::current_exe()?)
        .arg(SHORTCUT_ARG).arg(std::path::absolute(path)?).status()?;
    if status.success() { Ok(()) } else {
        Err(io::Error::other(t!("Không mở được lối tắt", "Could not open shortcut")))
    }
}

/// Điểm vào riêng, không phân giải lại ID và không gọi lại launch.
pub fn open_shortcut(path: &Path) -> io::Result<()> {
    if !path.is_absolute() || !is_shortcut(path) || !path.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let _com = ComGuard::init();
    open_path(path, true)
}

fn open_path(path: &Path, synchronous: bool) -> io::Result<()> {
    use windows::{core::HSTRING, Win32::UI::Shell::SEE_MASK_NOASYNC};
    let file = HSTRING::from(path);
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).map(HSTRING::from);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI | if synchronous { SEE_MASK_NOASYNC } else { 0 },
        lpVerb: w!("open"),
        lpFile: PCWSTR(file.as_ptr()),
        lpDirectory: dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
        nShow: if cfg!(test) { 0 } else { SW_SHOWNORMAL.0 },
        ..Default::default()
    };
    // SAFETY: Cả hai chuỗi còn sống tới khi Shell nhận lệnh. Không lấy handle con.
    unsafe { ShellExecuteExW(&mut info) }.map_err(|e| io::Error::from_raw_os_error(e.code().0))
}

#[test]
fn shortcut_entry_rejects_other_targets() {
    assert!(is_shortcut(Path::new("hồ sơ.LNK")));
    assert!(open_shortcut(Path::new("relative.lnk")).is_err());
    assert!(open_shortcut(&std::env::current_exe().unwrap()).is_err());
}

/// Mở app theo AppUserModelID qua `shell:AppsFolder`, hoặc đường dẫn exe.
pub fn launch(id: &str) -> io::Result<()> {
    let id = id.trim();
    if id.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, t!("id rỗng", "Empty ID")));
    }
    let _com = ComGuard::init();

    let links = if looks_like_path(id) { vec![] } else { shortcuts() };
    let link = shortcut_for(&links, id);
    if link.is_none() && links.iter().any(|l| l.aumid.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(id))) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, t!("không xác định được hồ sơ", "Profile unknown")));
    }
    let id = link.map_or(id, |l| l.path.as_str());
    if looks_like_path(id) {
        let path = Path::new(id);
        if !path.exists() && let Some(updated) = updated_executable(id) {
            return open_path(&updated, false);
        }
        if !path.exists() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                t!("không tìm thấy file chạy", "Executable missing"),
            ));
        }
        return if is_shortcut(path) { launch_shortcut(path) } else { open_path(path, false) };
    }

    // AppUserModelID: ưu tiên mở mục trong shell:AppsFolder bằng PIDL, dự phòng ApplicationActivationManager.
    let apps_path = encode_wide_nul(&format!("shell:AppsFolder\\{id}"));
    let mut raw_pidl: *mut ITEMIDLIST = std::ptr::null_mut();
    // SAFETY: COM đã khởi tạo; apps_path kết thúc bằng NUL; PIDL được giải phóng bởi OwnedPidl.
    let parsed = unsafe { SHParseDisplayName(PCWSTR(apps_path.as_ptr()), None, &mut raw_pidl, 0, None) };
    if parsed.is_ok() && !raw_pidl.is_null() {
        let pidl = OwnedPidl(raw_pidl);
        let mut sei = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_IDLIST | SEE_MASK_FLAG_NO_UI,
            lpVerb: w!("open"),
            lpIDList: pidl.0.cast(),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        // SAFETY: pidl hợp lệ và sống suốt lời gọi ShellExecuteExW.
        if unsafe { ShellExecuteExW(&mut sei) }.is_ok() {
            return Ok(());
        }
    }

    let aumid_w = encode_wide_nul(id);
    // SAFETY: COM đã khởi tạo; tạo IApplicationActivationManager để kích hoạt AppUserModelID.
    let mgr: IApplicationActivationManager = unsafe {
        CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER)
    }
    .map_err(|e| io::Error::from_raw_os_error(e.code().0))?;
    // SAFETY: aumid_w kết thúc bằng NUL.
    unsafe { mgr.ActivateApplication(PCWSTR(aumid_w.as_ptr()), PCWSTR::null(), AO_NONE) }
        .map(|_| ())
        .map_err(|e| io::Error::from_raw_os_error(e.code().0))
}

// ---- Đọc danh sách app ghim trên taskbar (chỉ đọc) ----

/// Đọc danh sách app đang ghim trên taskbar Windows, đúng thứ tự trong registry. Chỉ đọc.
pub fn taskbar_pins() -> Vec<String> {
    let _com = ComGuard::init();
    let links = shortcuts();
    let taskbar_dir = taskbar_pinned_dir();
    let taskbar_folder = taskbar_dir
        .as_deref()
        .and_then(shell_folder_for_dir);

    let mut out = Vec::new();
    if let Some(blob) = read_taskband_favorites() {
        for pidl in parse_favorites_blob(&blob) {
            if let Some(id) = resolve_pidl_to_app_id(pidl, taskbar_folder.as_ref()) {
                let key = shortcut_for(&links, &id).map_or(id, |l| shortcut_key(&links, l));
                push_unique(&mut out, key);
            }
        }
    }

    // Implicit chứa cả hồ sơ chưa ghim, chỉ dùng để giải Favorites.
    if out.is_empty() {
        for link in &links {
            if Path::new(&link.path).parent() == taskbar_dir.as_deref() {
                push_unique(&mut out, shortcut_key(&links, link));
            }
        }
    }
    out
}

fn push_unique(list: &mut Vec<String>, item: String) {
    if !item.is_empty() && !list.iter().any(|x| x == &item) {
        list.push(item);
    }
}

fn read_taskband_favorites() -> Option<Vec<u8>> {
    let subkey = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Taskband");
    let value = w!("Favorites");
    let mut size = 0u32;
    // SAFETY: Chỉ đọc kích thước giá trị REG_BINARY trong HKCU, không ghi registry.
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey,
            value,
            RRF_RT_REG_BINARY,
            None,
            None,
            Some(&mut size),
        )
    };
    if rc != ERROR_SUCCESS || size == 0 {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    // SAFETY: buf có đúng size byte vừa đọc từ RegGetValueW.
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey,
            value,
            RRF_RT_REG_BINARY,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if rc != ERROR_SUCCESS {
        return None;
    }
    buf.truncate(size as usize);
    Some(buf)
}

fn taskbar_pinned_dir() -> Option<PathBuf> {
    // SAFETY: SHGetKnownFolderPath cấp phát chuỗi qua CoTaskMem, giải phóng ngay sau khi chuyển sang PathBuf.
    let raw = unsafe { SHGetKnownFolderPath(&FOLDERID_RoamingAppData, KF_FLAG_DEFAULT, None) }.ok()?;
    let roaming = take_cotask_pwstr(raw)?;
    Some(
        PathBuf::from(roaming)
            .join("Microsoft")
            .join("Internet Explorer")
            .join("Quick Launch")
            .join("User Pinned")
            .join("TaskBar"),
    )
}

fn shell_folder_for_dir(dir: &Path) -> Option<IShellFolder> {
    let s = dir.to_str()?;
    let wide = encode_wide_nul(s);
    // SAFETY: COM đã khởi tạo; wide kết thúc bằng NUL.
    let item: IShellItem =
        unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) }.ok()?;
    let bhid_sf = windows::Win32::UI::Shell::BHID_SFObject;
    // SAFETY: BindToHandler với BHID_SFObject lấy IShellFolder của thư mục.
    unsafe { item.BindToHandler(None, &bhid_sf) }.ok()
}

fn is_valid_pidl(slice: &[u8]) -> bool {
    let mut offset = 0usize;
    while offset + 2 <= slice.len() {
        let cb = u16::from_le_bytes([slice[offset], slice[offset + 1]]) as usize;
        if cb == 0 {
            return true;
        }
        if cb < 2 || offset + cb > slice.len() {
            return false;
        }
        offset += cb;
    }
    false
}

/// Tách các mảng `ITEMIDLIST` hợp lệ theo đúng thứ tự từ giá trị `Taskband\Favorites`.
pub(crate) fn parse_favorites_blob(data: &[u8]) -> Vec<&[u8]> {
    let mut items = Vec::new();
    let mut pos = 0usize;
    while pos < data.len() {
        let tag = data[pos];
        if tag == 0xFF {
            break;
        }
        if pos + 5 > data.len() {
            break;
        }
        let len = u32::from_le_bytes([
            data[pos + 1],
            data[pos + 2],
            data[pos + 3],
            data[pos + 4],
        ]) as usize;
        pos += 5;
        if len > data.len() - pos {
            break;
        }
        let slice = &data[pos..pos + len];
        pos += len;
        if tag == 0x00 && is_valid_pidl(slice) {
            items.push(slice);
        }
    }
    items
}

fn resolve_pidl_to_app_id(pidl: &[u8], taskbar_folder: Option<&IShellFolder>) -> Option<String> {
    // SAFETY: pidl đã được is_valid_pidl xác nhận kết thúc bằng SHITEMID cb == 0 trong phạm vi slice.
    let item: IShellItem2 = unsafe {
        SHCreateItemFromIDList(pidl.as_ptr().cast())
            .or_else(|_| match taskbar_folder {
                Some(folder) => SHCreateItemWithParent(None, folder, pidl.as_ptr().cast()),
                None => Err(windows::core::Error::empty()),
            })
    }
    .ok()?;
    resolve_shell_item_to_app_id(&item)
}

fn resolve_shell_item_to_app_id(item: &IShellItem2) -> Option<String> {
    // SAFETY: IShellItem2 hợp lệ trên luồng đã khởi tạo COM; các PWSTR được giải phóng qua take_cotask_pwstr.
    unsafe {
        if let Ok(raw) = item.GetDisplayName(SIGDN_FILESYSPATH)
            && let Some(path_str) = take_cotask_pwstr(raw)
        {
            let lower = path_str.to_lowercase();
            if lower.ends_with(".lnk") {
                return Some(path_str);
            } else if lower.ends_with(".exe") {
                return Some(lower);
            }
        }
        if let Ok(raw) = item.GetString(&PKEY_AppUserModel_ID)
            && let Some(aumid) = take_cotask_pwstr(raw)
        {
            return Some(aumid);
        }
        if let Ok(raw) = item.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING)
            && let Some(parsed) = take_cotask_pwstr(raw)
        {
            if let Some(rest) = strip_apps_folder_prefix(&parsed) {
                return Some(rest.to_string());
            }
            if parsed.to_lowercase().ends_with(".exe") {
                return Some(parsed.to_lowercase());
            }
        }
    }
    None
}

pub(crate) fn strip_apps_folder_prefix(s: &str) -> Option<&str> {
    if let Some(idx) = s.to_ascii_lowercase().find(APPS_FOLDER_GUID_PREFIX) {
        let rest = &s[idx + APPS_FOLDER_GUID_PREFIX.len()..];
        return (!rest.is_empty()).then_some(rest);
    }
    let prefix = "shell:appsfolder\\";
    let (head, rest) = s.split_at_checked(prefix.len())?;
    (head.eq_ignore_ascii_case(prefix) && !rest.is_empty()).then_some(rest)
}

fn valid_steam_parent(path: &str, parent: u64, child: u64, session: u32, child_session: u32) -> bool {
    Path::new(path).file_name().is_some_and(|n| n.eq_ignore_ascii_case("steam.exe"))
        && parent < child && session == child_session
}

fn steam_parent(pid: u32, path: &str) -> Option<String> {
    use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    if !Path::new(path).file_name()?.eq_ignore_ascii_case("steamwebhelper.exe") { return None; }
    let rows = crate::procs::query_system_processes(&mut Vec::new()).ok()?;
    let child = rows.iter().find(|r| r.pid == pid)?;
    let mut ppid = child.ppid;
    let mut newest = child.start;
    let (current, started) = query_exe_and_start(pid)?;
    if started != newest || !current.eq_ignore_ascii_case(path) { return None; }
    let session = |pid| {
        let mut id = 0;
        // SAFETY: Tham số đầu ra trỏ đến biến u32 còn sống.
        unsafe { ProcessIdToSessionId(pid, &mut id).ok()? };
        Some(id)
    };
    let child_session = session(pid)?;
    for _ in 0..5 {
        let row = rows.iter().find(|r| r.pid == ppid)?;
        let (exe, created) = query_exe_and_start(ppid)?;
        let parent_session = session(ppid)?;
        if created != row.start || created >= newest || parent_session != child_session { return None; }
        if valid_steam_parent(&exe,created,newest,parent_session,child_session) {
            return Some(exe.to_lowercase());
        }
        if !Path::new(&exe).file_name()?.eq_ignore_ascii_case("steamwebhelper.exe") { break; }
        newest = created;
        ppid = row.ppid;
    }
    None
}

// Only collapse one known updater directory. A filename alone is never an identity.
fn version_root(exe: &str) -> Option<&Path> {
    let path = Path::new(exe);
    let stem = path.file_stem()?.to_str()?;
    let folder = path.parent()?;
    let (prefix, version) = folder.file_name()?.to_str()?.rsplit_once('-')?;
    if !path.extension()?.eq_ignore_ascii_case("exe")
        || !(prefix.eq_ignore_ascii_case("app") || prefix.eq_ignore_ascii_case(stem))
        || !version.contains('.')
        || !version.split('.').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
    { return None; }
    folder.parent()
}

fn updated_executable(exe: &str) -> Option<PathBuf> {
    let root = version_root(exe)?;
    let path = Path::new(exe);
    let name = path.file_name()?;
    let launcher = root.join(name);
    if launcher.is_file() { return Some(launcher); }
    let (prefix, _) = path.parent()?.file_name()?.to_str()?.rsplit_once('-')?;
    let mut matches = std::fs::read_dir(root).ok()?.flatten().filter_map(|entry| {
        if !entry.file_type().ok()?.is_dir() { return None; }
        let candidate = entry.path().join(name);
        let folder = entry.file_name();
        let (other, _) = folder.to_str()?.rsplit_once('-')?;
        (prefix.eq_ignore_ascii_case(other) && version_root(candidate.to_str()?) == Some(root)
            && candidate.is_file()).then_some(candidate)
    });
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}

fn install_key(exe: &str) -> String {
    if let Some(root) = version_root(exe) && let Some(name) = Path::new(exe).file_name() {
        return root.join(name).to_string_lossy().to_lowercase();
    }
    exe.to_lowercase()
}

fn pinned_aliases(pins: &[String], meta: &HashMap<String, MetaState>) -> HashMap<String, String> {
    // The shell pin can have no shortcut target. Match only the actual Windows binary,
    // and let an explicit executable pin take precedence over its AppUserModelID.
    let explorer = pins.iter().any(|id| id.eq_ignore_ascii_case("Microsoft.Windows.Explorer"))
        .then(|| format!(r"{}\explorer.exe", windows_directory().trim_end_matches('\\')));
    unique_aliases(pins.iter().filter_map(|id| {
        if id.to_ascii_lowercase().ends_with(".exe") && looks_like_path(id) {
            return Some((id.as_str(), id.as_str()));
        }
        if id.eq_ignore_ascii_case("Microsoft.Windows.Explorer") {
            let path = explorer.as_deref()?;
            return (!pins.iter().any(|pin| pin.eq_ignore_ascii_case(path))).then_some((path, id.as_str()));
        }
        let MetaState::Ready(entry) = meta.get(id)? else { return None };
        let target = entry.target.as_ref()?;
        (!pins.contains(target)).then_some((target.as_str(), id.as_str()))
    }))
}

fn unique_aliases<'a>(pairs: impl IntoIterator<Item = (&'a str, &'a str)>) -> HashMap<String,String> {
    let mut aliases = HashMap::new();
    let mut ambiguous = HashSet::new();
    for (exe,id) in pairs {
        let key = install_key(exe);
        if aliases.insert(key.clone(), id.to_owned()).is_some() {
            ambiguous.insert(key);
        }
    }
    aliases.retain(|exe,_| !ambiguous.contains(exe.as_str()));
    aliases
}

#[derive(Clone)]
struct Shortcut {
    path: String,
    aumid: Option<String>,
    target: Option<String>,
    args: String,
}

fn shortcut_for<'a>(links: &'a [Shortcut], id: &str) -> Option<&'a Shortcut> {
    if let Some(link) = links.iter().find(|l| l.path.eq_ignore_ascii_case(id)) {
        return Some(link);
    }
    let mut found = links.iter().filter(|l| l.aumid.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(id)));
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

fn shortcut_key(links: &[Shortcut], link: &Shortcut) -> String {
    link.aumid.as_ref().filter(|id| shortcut_for(links,id).is_some()).unwrap_or(&link.path).clone()
}

#[derive(Default)]
struct LinkChanges(Option<usize>);

impl Drop for LinkChanges {
    fn drop(&mut self) {
        if let Some(raw) = self.0 {
            // SAFETY: Chỉ đóng handle thông báo do due tạo, đúng một lần.
            unsafe { let _ = windows::Win32::Storage::FileSystem::FindCloseChangeNotification(HANDLE(raw as _)); }
        }
    }
}

impl LinkChanges {
    fn due(&mut self, dir: &Path) -> bool {
        use windows::Win32::{Foundation::WAIT_TIMEOUT, Storage::FileSystem::*};
        if let Some(raw) = self.0 {
            let h = HANDLE(raw as _);
            // SAFETY: Handle còn sống, không chờ trên luồng nền. Đăng ký lại trước khi quét.
            unsafe {
                if WaitForSingleObject(h, 0) == WAIT_TIMEOUT {
                    return false;
                }
                if FindNextChangeNotification(h).is_ok() {
                    return true;
                }
            }
            *self = Self::default();
        }
        let path = windows::core::HSTRING::from(dir.as_os_str());
        let filter = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME
            | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE;
        // SAFETY: Đường dẫn UTF-16 sống suốt lời gọi, Drop giữ trách nhiệm đóng handle.
        self.0 = unsafe { FindFirstChangeNotificationW(&path, true, filter) }.ok().map(|h| h.0 as usize);
        true
    }
}

#[test]
fn perf_poll_links() {
    let dir = std::env::temp_dir().join(format!("pilune-links-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let mut watch = LinkChanges::default();
    let first = watch.due(&dir);
    let same = watch.due(&dir);
    let path = dir.join("test.lnk");
    std::fs::write(&path, []).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(30));
    let changed = watch.due(&dir);
    drop(watch);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
    assert!(first && !same && changed);
}

fn link_files() -> Vec<(PathBuf, Option<std::time::SystemTime>)> {
    use std::os::windows::fs::MetadataExt;
    use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
    let mut files = Vec::new();
    let Some(dir) = taskbar_pinned_dir() else { return files };
    let mut pending = vec![(dir.with_file_name("ImplicitAppShortcuts"), true), (dir,false)];
    while let Some((folder, descend)) = pending.pop() {
        let safe = |m: &std::fs::Metadata| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0;
        if !folder.symlink_metadata().is_ok_and(|m| safe(&m)) { continue; }
        let Ok(entries) = std::fs::read_dir(folder) else { continue };
        for e in entries.flatten() {
            let Ok(m) = e.metadata() else { continue };
            if !safe(&m) { continue; }
            if m.is_dir() && descend {
                pending.push((e.path(), false));
            } else if m.is_file() && e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
                files.push((e.path(),m.modified().ok()));
            }
        }
    }
    files.sort();
    files
}

fn shortcuts() -> Vec<Shortcut> {
    // Chỉ giữ dữ liệu thuần, không chuyển đối tượng COM qua luồng.
    type Cache = HashMap<PathBuf, (Option<std::time::SystemTime>, Shortcut)>;
    static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Default::default);
    let mut links = Vec::new();
    let files = link_files();
    CACHE.lock().unwrap().retain(|path,_| files.binary_search_by(|(p,_)| p.cmp(path)).is_ok());
    for (path,stamp) in files {
        let cached = CACHE.lock().unwrap().get(&path).filter(|(t,_)| stamp.is_some() && *t == stamp)
            .map(|(_,l)| l.clone());
        if let Some(link) = cached {
            links.push(link);
        } else if let Some(link) = read_shortcut(&path) {
            CACHE.lock().unwrap().insert(path,(stamp,link.clone()));
            links.push(link);
        }
    }
    links
}

pub(crate) fn resolve_lnk_to_app_id(path: &Path) -> Option<String> {
    let link = read_shortcut(path)?;
    link.aumid.or(link.target)
}

fn read_shortcut(path: &Path) -> Option<Shortcut> {
    let path_str = path.to_str()?;
    let wide = encode_wide_nul(path_str);
    // SAFETY: COM đã khởi tạo; mở file .lnk chỉ đọc bằng IPersistFile::Load(STGM_READ).
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let pf: IPersistFile = link.cast().ok()?;
        pf.Load(PCWSTR(wide.as_ptr()), STGM_READ).ok()?;

        let aumid = link.cast::<IPropertyStore>().ok().and_then(|store| prop_store_aumid(&store));
        // Shell mở trực tiếp .lnk và đọc icon từ chính file đó, không ghép lại dòng lệnh.
        let mut buf = [0u16; MAX_PATH as usize * 4];
        // Cut off when too long. Only used to recognize browser shortcuts, never to start anything.
        let args = link.GetArguments(&mut buf).map(|()| utf16_nul_to_string(&buf)).unwrap_or_default();
        let mut shortcut = Shortcut { path: path_str.to_owned(), aumid, target: None, args };
        let mut find_data = WIN32_FIND_DATAW::default();
        for flags in [SLGP_RAWPATH.0 as u32, 0] {
            buf[0] = 0;
            if link.GetPath(&mut buf, &mut find_data, flags).is_ok() {
                let raw = utf16_nul_to_string(&buf);
                if !raw.is_empty() {
                    let expanded = expand_env_vars(&raw);
                    if !expanded.is_empty() {
                        shortcut.target = Some(expanded.to_lowercase());
                        return Some(shortcut);
                    }
                }
            }
        }

        if let Ok(raw_pidl) = link.GetIDList()
            && !raw_pidl.is_null()
        {
            let pidl = OwnedPidl(raw_pidl);
            if let Ok(item) = SHCreateItemFromIDList::<IShellItem2>(pidl.0) {
                shortcut.target = resolve_shell_item_to_app_id(&item);
            }
        }
        Some(shortcut)
    }
}

pub(crate) fn expand_env_vars(raw: &str) -> String {
    if !raw.contains('%') {
        return raw.to_string();
    }
    let wide = encode_wide_nul(raw);
    let mut dst = vec![0u16; 1024];
    // SAFETY: wide kết thúc bằng NUL; dst có sức chứa hợp lệ.
    let needed = unsafe { ExpandEnvironmentStringsW(PCWSTR(wide.as_ptr()), Some(&mut dst)) };
    if needed == 0 {
        return raw.to_string();
    }
    if needed as usize > dst.len() {
        dst.resize(needed as usize, 0);
        // SAFETY: Cấp phát đủ kích thước needed trả về từ lần gọi trước.
        let got = unsafe { ExpandEnvironmentStringsW(PCWSTR(wide.as_ptr()), Some(&mut dst)) };
        if got == 0 {
            return raw.to_string();
        }
    }
    utf16_nul_to_string(&dst)
}

// ---- Lọc cửa sổ (chép từ Đợt 0 thumbs/src/windows_list.rs) ----

#[derive(Default, Copy, Clone, Debug, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub hidden: bool,
    pub tool: bool,
    pub no_activate: bool,
    pub shell: bool,
    pub own: bool,
    pub cloaked: u32,
    pub minimized: bool,
    pub app: bool,
    pub representative: bool,
}

impl Candidate {
    pub(crate) fn switchable(self) -> bool {
        !self.hidden
            && (!self.tool || self.app)
            && !self.shell
            && !self.own
            && self.cloaked == 0
            && (self.app || (!self.no_activate && self.representative))
    }
}

pub(crate) fn choose_popup<T>(root: T, chain: impl IntoIterator<Item = (T, Candidate)>) -> T {
    for (h, c) in chain {
        // APPWINDOW có thẻ riêng, không thay thế chủ sở hữu.
        if c.app {
            break;
        }
        if (Candidate {
            representative: true,
            ..c
        })
        .switchable()
        {
            return h;
        }
    }
    root
}

fn utf16_eq_ascii(wide: &[u16], ascii: &str) -> bool {
    wide.len() == ascii.len()
        && wide
            .iter()
            .zip(ascii.bytes())
            .all(|(&w, b)| w == u16::from(b))
}

fn is_shell_class_name(hwnd: HWND) -> bool {
    let mut buf = [0u16; 64];
    // SAFETY: GetClassNameW ghi tối đa buf.len() ký tự UTF-16 vào bộ đệm trên stack.
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return false;
    }
    let slice = &buf[..len as usize];
    utf16_eq_ascii(slice, "Shell_TrayWnd")
        || utf16_eq_ascii(slice, "Shell_SecondaryTrayWnd")
        || utf16_eq_ascii(slice, "Progman")
        || utf16_eq_ascii(slice, "WorkerW")
}

use windows::Win32::Graphics::Dwm::DWM_CLOAKED_SHELL;
use windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};
use windows::Win32::UI::WindowsAndMessaging::{WS_EX_LAYERED, WS_MAXIMIZE};
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use std::sync::atomic::{AtomicIsize, Ordering as MemoryOrder};

fn store_frame(h: HWND) -> bool {
    is_class(h, "ApplicationFrameWindow") || is_class(h, "Windows.UI.Core.CoreWindow")
}

// A suspended frame can lose its child without becoming iconic. Never surface
// an empty host just because another Store app is still running.
fn suspended_frame(h: HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::FindWindowExW;
    use windows::core::w;

    if !is_class(h, "ApplicationFrameWindow") {
        return false;
    }
    let class = w!("Windows.UI.Core.CoreWindow");
    // SAFETY: Query only. The class string is static and Windows validates the HWND.
    if unsafe { FindWindowExW(Some(h), None, class, None) }.is_ok() {
        return true;
    }
    let Some(id) = window_aumid(h).filter(|id| id.contains('!')) else { return false };
    let mut prev = None;
    for _ in 0..128 {
        // SAFETY: Enumerate top-level CoreWindows without sending messages to them.
        let Ok(core) = (unsafe { FindWindowExW(None, prev, class, None) }) else { break };
        prev = Some(core);
        let mut pid = 0;
        // SAFETY: pid is writable for this call.
        unsafe { GetWindowThreadProcessId(core, Some(&mut pid)) };
        if pid != 0 && query_process_identity(pid).0.is_some_and(|other| other.eq_ignore_ascii_case(&id)) {
            return true;
        }
    }
    false
}

fn keep_store_window(cloak: u32, iconic: bool, current: bool, titled: bool, live: bool) -> bool {
    cloak == DWM_CLOAKED_SHELL && current && titled && (iconic || live)
}

#[test]
fn suspended_store_frame_needs_a_live_app_on_this_desktop() {
    let shell = DWM_CLOAKED_SHELL;
    for (cloak, iconic, current, titled, live, expected) in [
        (shell, false, true, true, true, true),
        (shell, true, true, true, false, true),
        (shell, false, true, true, false, false),
        (shell, false, false, true, true, false),
        (shell, true, false, true, true, false),
        (shell, false, true, false, true, false),
        (shell, true, true, false, false, false),
        (1, false, true, true, true, false),
        (3, false, true, true, true, false),
    ] {
        assert_eq!(keep_store_window(cloak, iconic, current, titled, live), expected);
    }
}

pub(crate) fn current_desktop(h: HWND) -> bool {
    // SAFETY: COM đã khởi tạo trên luồng gọi, chỉ giữ giao diện trong lần hỏi này.
    unsafe {
        let manager: windows::core::Result<IVirtualDesktopManager> =
            CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_INPROC_SERVER);
        manager.and_then(|m| m.IsWindowOnCurrentVirtualDesktop(h)).is_ok_and(|v| v.as_bool())
    }
}

/// A frameless always-on-top window shown without focus, such as the message popup of Zalo. Electron keeps
/// it off the Windows taskbar with `ITaskbarList::DeleteTab`, which leaves nothing to read on the window.
pub(crate) fn notification_popup(h: HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::GWL_STYLE;
    let mut r = RECT::default();
    // SAFETY: Only reads attributes of a window from a WinEvent.
    let (style, ex) = unsafe {
        if h == GetForegroundWindow() || !IsWindowVisible(h).as_bool() || GetWindowRect(h, &mut r).is_err() {
            return false;
        }
        (GetWindowLongW(h, GWL_STYLE) as u32, GetWindowLongW(h, GWL_EXSTYLE) as u32)
    };
    popup_style(style, ex, || store_frame(h))
        && !monitor_bounds(h).is_some_and(|m| rect_covers(Rect {
            x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top,
        }, m))
}

fn popup_style(style: u32, ex: u32, store: impl FnOnce() -> bool) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{WS_CAPTION, WS_THICKFRAME};
    ex & (WS_EX_TOPMOST.0 | WS_EX_APPWINDOW.0) == WS_EX_TOPMOST.0
        && style & WS_CAPTION.0 != WS_CAPTION.0
        && style & WS_THICKFRAME.0 == 0
        && !store()
}

#[test]
fn immersive_frames_are_not_notification_popups() {
    for style in [0x940b_0000, 0xb40b_0000] {
        assert!(!popup_style(style, 0x0020_0008, || true));
    }
    assert!(popup_style(0x8000_0000, WS_EX_TOPMOST.0, || false));
}

fn monitor_bounds(h: HWND) -> Option<Rect> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: info có đúng cỡ MONITORINFO.
    unsafe { GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info) }.ok().ok()?;
    let r = info.rcMonitor;
    Some(Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top })
}

// Giữ cả HWND bị che trên desktop ảo khác. PID hạn chế nhận nhầm khi HWND được tái dùng.
static REAL_SIZE: LazyLock<Mutex<HashSet<(WindowId, u32)>>> = LazyLock::new(Default::default);

fn real_size(seen: &mut HashSet<(WindowId, u32)>, id: (WindowId, u32), r: RECT) -> bool {
    if r.right - r.left > 8 && r.bottom - r.top > 8 {
        seen.insert(id);
        true
    } else {
        seen.contains(&id)
    }
}

fn helper(h: HWND, style: WINDOW_EX_STYLE) -> bool {
    let mut r = RECT::default();
    let mut pid = 0;
    // SAFETY: Các vùng ghi trên stack đúng kiểu, chỉ đọc thông tin cửa sổ.
    unsafe {
        if GetWindowRect(h, &mut r).is_err() {
            return false;
        }
        GetWindowThreadProcessId(h, Some(&mut pid));
    }
    if style.contains(WS_EX_TRANSPARENT | WS_EX_LAYERED)
        && monitor_bounds(h).is_some_and(|m| rect_covers(Rect {
            x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top,
        }, m))
    {
        return true;
    }
    !real_size(&mut REAL_SIZE.lock().unwrap(), (h.0 as isize, pid), r)
}

fn inspect_candidate(h: HWND, st: &EnumAppsState<'_>) -> Candidate {
    // Kiểm tra các điều kiện rẻ nhất trước để tránh gọi IPC sang DWM cho hàng trăm cửa sổ ẩn.
    // SAFETY: Chỉ truy vấn thuộc tính chỉ đọc trên HWND hợp lệ từ EnumWindows.
    unsafe {
        if !IsWindowVisible(h).as_bool() {
            return Candidate {
                hidden: true,
                ..Default::default()
            };
        }
        let is_own = st.own.contains(&(h.0 as isize));
        if is_own {
            return Candidate {
                own: true,
                ..Default::default()
            };
        }
        let style = WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32);
        let tool = style.contains(WS_EX_TOOLWINDOW);
        let no_activate = style.contains(WS_EX_NOACTIVATE);
        let app = style.contains(WS_EX_APPWINDOW);
        if tool && !app {
            return Candidate {
                tool: true,
                no_activate,
                app,
                ..Default::default()
            };
        }
        let is_shell = h == st.desktop || h == st.shell || is_shell_class_name(h);
        if is_shell {
            return Candidate {
                shell: true,
                no_activate,
                app,
                ..Default::default()
            };
        }
        let mut cloak = 0u32;
        let unknown = DwmGetWindowAttribute(
            h,
            DWMWA_CLOAKED,
            (&raw mut cloak).cast(),
            size_of::<u32>() as u32,
        )
        .is_err();
        let small = IsIconic(h).as_bool();
        // On another of Pilune's workspaces. It is still a window the user can pick.
        if cloak == DWM_CLOAKED_SHELL && (crate::recovery::wanted(h.0 as isize) || crate::cloak::is_coming(h.0 as isize)) {
            cloak = 0;
        }
        let retained = if cloak == DWM_CLOAKED_SHELL && store_frame(h) {
            let current = current_desktop(h);
            let titled = current && !read_window_title(h).trim().is_empty();
            // Windows keeps a closed Store app such as Settings asleep, with its frame and title still there.
            let live = titled && !small && suspended_frame(h) && st.switchers.in_switchers(h.0 as isize) != Some(false);
            keep_store_window(cloak, small, current, titled, live)
        } else {
            false
        };
        Candidate {
            hidden: unknown || (!small && helper(h, style)),
            shell: false,
            own: false,
            tool: false,
            no_activate,
            app,
            cloaked: if retained { 0 } else { cloak },
            // A retained frame is switchable but must not cover the bar or supply a foreground icon.
            minimized: small || retained,
            representative: false,
        }
    }
}

fn representative_window(h: HWND, app: bool, st: &EnumAppsState<'_>) -> HWND {
    // SAFETY: Đọc chuỗi chủ sở hữu và popup gần nhất, giới hạn 64 bước để không lặp vô hạn.
    unsafe {
        let mut root = h;
        for _ in 0..64 {
            // collect_app_window vừa kiểm tra HWND đầu tiên, kể cả trạng thái DWM.
            let is_app = if root == h { app } else { inspect_candidate(root, st).app };
            if is_app { break; }
            let Ok(owner) = GetWindow(root, GW_OWNER) else {
                break;
            };
            if owner.0.is_null() {
                break;
            }
            root = owner;
        }
        let mut popup = root;
        let chain = std::iter::from_fn(|| {
            let next = GetLastActivePopup(popup);
            if next == popup || next.is_invalid() {
                return None;
            }
            popup = next;
            Some((next, inspect_candidate(next, st)))
        });
        choose_popup(root, chain.take(64))
    }
}

struct EnumAppsState<'a> {
    own: &'a [WindowId],
    desktop: HWND,
    shell: HWND,
    list: Vec<(HWND, bool)>,
    switchers: crate::cloak::Switchers,
}

unsafe extern "system" fn collect_app_window(h: HWND, data: LPARAM) -> BOOL {
    // SAFETY: data trỏ tới EnumAppsState trên stack của enumerate_app_windows suốt lời gọi đồng bộ.
    let st = unsafe { &mut *(data.0 as *mut EnumAppsState<'_>) };
    collect_candidate(st, h);
    BOOL(1)
}

fn collect_candidate(st: &mut EnumAppsState<'_>, h: HWND) {
    let mut c = inspect_candidate(h, st);
    if !c.hidden && !c.tool && !c.shell && !c.own && c.cloaked == 0 {
        c.representative = representative_window(h, c.app, st) == h;
        if c.switchable() {
            st.list.push((h, c.minimized));
        }
    }
}

pub(crate) fn enumerate_app_windows(own: &[WindowId]) -> impl Iterator<Item = HWND> {
    app_window_states(own).into_iter().map(|(h, _)| h)
}

fn collect_missing_frames(
    st: &mut EnumAppsState<'_>,
    frames: impl Iterator<Item = HWND>,
    mut collect: impl FnMut(&mut EnumAppsState<'_>, HWND),
) {
    for h in frames {
        if !st.list.iter().any(|&(seen, _)| seen == h) {
            collect(st, h);
        }
    }
}

#[test]
fn store_frames_outside_desktop_band_are_collected_once() {
    let [first, second, third] = [1usize, 2, 3].map(|id| HWND(id as _));
    let mut st = EnumAppsState {
        own: &[], desktop: HWND::default(), shell: HWND::default(), list: vec![(first, false)], switchers: Default::default(),
    };
    collect_missing_frames(&mut st, [first, second, third].into_iter(), |st, h| st.list.push((h, true)));
    assert_eq!(st.list, [(first, false), (second, true), (third, true)]);
}

fn app_window_states(own: &[WindowId]) -> Vec<(HWND, bool)> {
    // SAFETY: GetDesktopWindow và GetShellWindow luôn an toàn.
    let (desktop, shell) = unsafe { (GetDesktopWindow(), GetShellWindow()) };
    // SAFETY: IsWindow chỉ kiểm tra HWND còn tồn tại, kể cả bên desktop ảo khác.
    REAL_SIZE.lock().unwrap().retain(|&(id, _)| unsafe { IsWindow(Some(HWND(id as _))).as_bool() });
    let mut st = EnumAppsState {
        own,
        desktop,
        shell,
        list: Vec::new(),
        switchers: Default::default(),
    };
    // SAFETY: st sống suốt lời gọi đồng bộ EnumWindows.
    unsafe {
        let _ = EnumWindows(Some(collect_app_window), LPARAM((&raw mut st) as isize));
    }
    // EnumWindows skips inactive immersive bands. Append their hosts after desktop
    // windows, preserving the latter's Z order. Bound the walk in case it changes.
    let mut prev = None;
    let frames = std::iter::from_fn(|| {
        use windows::Win32::UI::WindowsAndMessaging::FindWindowExW;
        // SAFETY: Static class name and a previous top-level handle, no messages sent.
        prev = unsafe { FindWindowExW(None, prev, windows::core::w!("ApplicationFrameWindow"), None) }.ok();
        prev
    });
    collect_missing_frames(&mut st, frames.take(128), collect_candidate);
    st.list
}

// ---- Nhận biết toàn màn hình (chép từ Đợt 0 bar/src/main.rs) ----

#[derive(Clone, Copy, Debug)]
pub(crate) struct WindowProbe {
    pub rect: Rect,
    pub style: u32,
    pub ex_style: u32,
    pub store: bool,
    pub exclusive: bool,
    pub iconic: bool,
    pub cloaked: bool,
    pub is_shell: bool,
    pub is_own: bool,
}

fn rect_covers(outer: Rect, inner: Rect) -> bool {
    outer.x <= inner.x
        && outer.y <= inner.y
        && outer.x + outer.w >= inner.x + inner.w
        && outer.y + outer.h >= inner.y + inner.h
}

fn rects_intersect(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y
}

pub(crate) fn is_fullscreen_candidate(p: &WindowProbe, monitor: Rect) -> bool {
    if p.is_own || p.is_shell || p.iconic || p.cloaked {
        return false;
    }
    if (p.ex_style & (WS_EX_TOOLWINDOW.0 | WS_EX_TRANSPARENT.0)) != 0 {
        return false;
    }
    if !rect_covers(p.rect, monitor) {
        return false;
    }
    let framed = p.style & (WS_THICKFRAME.0 | WS_DLGFRAME.0 | WS_CAPTION.0) != 0;
    if !framed {
        return true; // Chromium bỏ khung khi F11 nhưng có thể giữ WS_MAXIMIZE.
    }
    if p.style & WS_MAXIMIZE.0 != 0 {
        return false;
    }
    p.store || p.exclusive || (p.style & WS_POPUP.0 != 0 && p.style & WS_THICKFRAME.0 == 0)
}

pub(crate) fn blocks_monitor_z_order(p: &WindowProbe, monitor: Rect) -> bool {
    if p.is_own || p.is_shell || p.iconic || p.cloaked {
        return false;
    }
    let ignore_ex = WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0 | WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0;
    if (p.ex_style & ignore_ex) != 0 {
        return false;
    }
    rects_intersect(p.rect, monitor)
}

fn probe_window(hwnd: HWND, own: &[WindowId], desktop: HWND, shell: HWND, foreground: bool) -> Option<WindowProbe> {
    // SAFETY: Truy vấn thuộc tính chỉ đọc trên HWND hợp lệ từ EnumWindows.
    let visible = unsafe { IsWindowVisible(hwnd).as_bool() };
    if !visible {
        return None;
    }

    let is_own = own.contains(&(hwnd.0 as isize));
    if is_own || hwnd == desktop || hwnd == shell {
        return None;
    }

    // SAFETY: Đọc style và trạng thái thu nhỏ trước khi gọi DWM để loại sớm cửa sổ công cụ/thu nhỏ.
    let (style, ex_style, iconic) = unsafe {
        (
            GetWindowLongW(hwnd, GWL_STYLE) as u32,
            GetWindowLongW(hwnd, GWL_EXSTYLE) as u32,
            IsIconic(hwnd).as_bool(),
        )
    };
    if iconic || (ex_style & (WS_EX_TOOLWINDOW.0 | WS_EX_TRANSPARENT.0)) != 0 {
        return None;
    }
    if is_shell_class_name(hwnd) {
        return None;
    }

    // Hook chỉ xét cửa sổ đang nhận phím, không cần hỏi DWM xem nó có bị ẩn.
    if !foreground {
        let mut cloaked = 0u32;
        // SAFETY: Đọc DWMWA_CLOAKED vào biến u32 đủ kích thước.
        let cloaked_ok = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                (&raw mut cloaked).cast(),
                size_of::<u32>() as u32,
            )
        };
        if cloaked_ok.is_ok() && cloaked != 0 {
            return None;
        }
    }

    Some(WindowProbe {
        rect: visible_bounds(hwnd)?,
        style,
        ex_style,
        store: style & (WS_THICKFRAME.0 | WS_CAPTION.0) != 0 && store_frame(hwnd),
        exclusive: false,
        iconic: false,
        cloaked: false,
        is_shell: false,
        is_own: false,
    })
}

pub(crate) fn visible_bounds(hwnd: HWND) -> Option<Rect> {
    let mut rc = RECT::default();
    // SAFETY: Đọc DWMWA_EXTENDED_FRAME_BOUNDS, dự phòng GetWindowRect.
    let dwm_rect_ok = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut rc).cast(),
            size_of::<RECT>() as u32,
        )
    };
    if dwm_rect_ok.is_err() {
        // SAFETY: rc là con trỏ ghi hợp lệ cho GetWindowRect.
        if unsafe { GetWindowRect(hwnd, &mut rc) }.is_err() {
            return None;
        }
    }
    if rc.right <= rc.left || rc.bottom <= rc.top {
        return None;
    }

    Some(Rect { x: rc.left, y: rc.top, w: rc.right - rc.left, h: rc.bottom - rc.top })
}

// Không gọi Shell trên luồng hook. Chỉ dùng kết quả D3D của chính HWND đang ở trước.
static EXCLUSIVE: AtomicIsize = AtomicIsize::new(0);

pub fn known_exclusive() -> bool {
    let cached = EXCLUSIVE.load(MemoryOrder::Relaxed);
    // SAFETY: Read only. Never query the display driver from the keyboard hook.
    cached != 0 && unsafe { GetForegroundWindow() }.0 as isize == cached
}

/// Hỏi đúng đầu ra của cửa sổ trước khi hiện bảng. Không gọi từ hook bàn phím.
pub fn exclusive_foreground() -> Option<HWND> {
    use windows::Wdk::Graphics::Direct3D::*;
    use windows::Win32::Foundation::{STATUS_GRAPHICS_VIDPN_SOURCE_IN_USE, STATUS_SUCCESS};
    use windows::Win32::Graphics::Gdi::MONITORINFOEXW;

    // SAFETY: Chỉ đọc cửa sổ đang ở trước và tên thiết bị của màn hình chứa nó.
    let h = unsafe { GetForegroundWindow() };
    if h.is_invalid() || !foreground_is_fullscreen() { return None; }
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: MONITORINFOEXW bắt đầu bằng MONITORINFO. Đóng đúng adapter vừa mở, không đổi chế độ.
    let owned = unsafe {
        let mon = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
        let mut adapter = D3DKMT_OPENADAPTERFROMGDIDISPLAYNAME::default();
        if GetMonitorInfoW(mon, (&raw mut info).cast()).as_bool() {
            adapter.DeviceName = info.szDevice;
            if D3DKMTOpenAdapterFromGdiDisplayName(&mut adapter).is_ok() {
                let status = D3DKMTCheckVidPnExclusiveOwnership(&D3DKMT_CHECKVIDPNEXCLUSIVEOWNERSHIP {
                    hAdapter: adapter.hAdapter,
                    VidPnSourceId: adapter.VidPnSourceId,
                });
                let _ = D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: adapter.hAdapter });
                Some(status)
            } else { None }
        } else { None }
    };
    // Khi trình điều khiển không trả lời, dùng tín hiệu D3D của Shell.
    // SAFETY: Chỉ truy vấn, kiểm tra lại vì người dùng có thể vừa chuyển sang app khác.
    unsafe {
        let exclusive = match owned {
            Some(STATUS_GRAPHICS_VIDPN_SOURCE_IN_USE) => true,
            Some(STATUS_SUCCESS) => false,
            _ => SHQueryUserNotificationState().is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN),
        };
        (exclusive && GetForegroundWindow() == h).then_some(h)
    }
}

/// App đang dùng có chiếm trọn màn hình của nó không. Gọi được từ hook bàn phím.
pub fn foreground_is_fullscreen() -> bool {
    // SAFETY: Chỉ đọc cửa sổ ở trước và màn hình của nó.
    let (h, desktop, shell) = unsafe { (GetForegroundWindow(), GetDesktopWindow(), GetShellWindow()) };
    let Some(mut p) = probe_window(h, &[], desktop, shell, true) else { return false };
    p.exclusive = EXCLUSIVE.load(MemoryOrder::Relaxed) == h.0 as isize;
    monitor_bounds(h).is_some_and(|m| is_fullscreen_candidate(&p, m))
}

/// Kiểm tra con trỏ chuột có đang bị giấu hoặc bị nhốt trong vùng nhỏ hơn màn hình (thường là game).
pub fn cursor_is_captured(cursor_showing: bool, clip: Option<Rect>, monitor: Rect) -> bool {
    if !cursor_showing {
        return true;
    }
    if let Some(c) = clip
        && c.w > 0
        && c.h > 0
        && (c.w < monitor.w || c.h < monitor.h)
    {
        return true;
    }
    false
}

/// Đọc toạ độ con trỏ cho chế độ `cham_mep`. Trả `None` nếu con trỏ đang bị giấu hoặc bị nhốt trong game.
pub fn fullscreen_cursor_pos(monitor: Rect) -> Option<(i32, i32)> {
    let mut ci = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
    // SAFETY: `ci.cbSize` khớp kích thước `CURSORINFO`.
    let showing = unsafe { GetCursorInfo(&mut ci).is_ok() } && (ci.flags.0 & CURSOR_SHOWING.0) != 0;
    let mut cr = RECT::default();
    // SAFETY: `cr` là vùng ghi hợp lệ.
    let clip = unsafe { GetClipCursor(&mut cr).ok() }.map(|()| Rect {
        x: cr.left,
        y: cr.top,
        w: cr.right - cr.left,
        h: cr.bottom - cr.top,
    });
    if cursor_is_captured(showing, clip, monitor) {
        return None;
    }
    let mut pt = POINT::default();
    // SAFETY: `pt` là vùng ghi hợp lệ.
    unsafe { GetCursorPos(&mut pt).ok()? };
    Some((pt.x, pt.y))
}

struct MultiFsSearch<'a> {
    monitors: &'a [Rect],
    own: &'a [WindowId],
    skip: &'a HashSet<WindowId>,
    desktop: HWND,
    shell: HWND,
    done: Vec<bool>,
    found: Vec<bool>,
    remaining: usize,
    exclusive: HWND,
}

unsafe extern "system" fn enum_fs_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: lparam trỏ tới MultiFsSearch trên stack của detect_monitors_fullscreen suốt lời gọi đồng bộ.
    let search = unsafe { &mut *(lparam.0 as *mut MultiFsSearch<'_>) };
    let wid = hwnd.0 as isize;
    if search.skip.contains(&wid) {
        return BOOL(1);
    }
    let Some(mut probe) = probe_window(hwnd, search.own, search.desktop, search.shell, false) else {
        return BOOL(1);
    };
    probe.exclusive = hwnd == search.exclusive;
    for (idx, &mon) in search.monitors.iter().enumerate() {
        if search.done[idx] {
            continue;
        }
        if is_fullscreen_candidate(&probe, mon) {
            search.found[idx] = true;
            search.done[idx] = true;
            search.remaining -= 1;
        } else if blocks_monitor_z_order(&probe, mon) {
            search.done[idx] = true;
            search.remaining -= 1;
        }
    }
    BOOL(if search.remaining == 0 { 0 } else { 1 })
}

fn detect_monitors_fullscreen(
    monitors: &[Rect], own: &[WindowId], skip: &HashSet<WindowId>,
    cache: &mut Option<(WindowId, Frame, bool)>,
) -> Vec<bool> {
    let mut done = Vec::with_capacity(monitors.len());
    let mut remaining = 0usize;
    for r in monitors {
        let invalid = r.w <= 0 || r.h <= 0;
        done.push(invalid);
        if !invalid {
            remaining += 1;
        }
    }
    let found = vec![false; monitors.len()];
    if remaining == 0 {
        return found;
    }
    // SAFETY: GetDesktopWindow và GetShellWindow luôn an toàn.
    let (desktop, shell) = unsafe { (GetDesktopWindow(), GetShellWindow()) };
    // SAFETY: QUNS là tín hiệu toàn hệ thống, chỉ xét trên cửa sổ trước phủ kín màn hình.
    let h = unsafe { GetForegroundWindow() };
    let id = h.0 as isize;
    // SAFETY: This shell query reads notification state without changing the display.
    let exclusive = if h.is_invalid() || own.contains(&id) {
        *cache = None;
        HWND::default()
    } else if unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN) {
        *cache = None;
        h
    } else {
        // Shell events can rescan unrelated windows. Only a changed foreground or frame
        // warrants opening the adapter again. Display changes invalidate the cache too.
        let frame = frame_of(id);
        let owned = match *cache {
            Some((old, rect, owned)) if (old, rect) == (id, frame) => owned,
            _ => exclusive_foreground() == Some(h),
        };
        *cache = Some((id, frame, owned));
        if owned { h } else { HWND::default() }
    };
    EXCLUSIVE.store(exclusive.0 as isize, MemoryOrder::Relaxed);
    let mut search = MultiFsSearch {
        exclusive,
        monitors,
        own,
        skip,
        desktop,
        shell,
        done,
        found,
        remaining,
    };
    // SAFETY: search sống suốt lời gọi đồng bộ EnumWindows.
    unsafe {
        let _ = EnumWindows(Some(enum_fs_proc), LPARAM((&raw mut search) as isize));
    }
    search.found
}

// ---- Nhận diện app, tên hiển thị và gộp danh sách ----

#[derive(Clone, Debug)]
pub(crate) struct RawWindow {
    pub id: WindowId,
    pub app_id: String,
    pub title: String,
    pub monitor: MonitorId,
    pub minimized: bool,
    pub active: bool,
    pub attention: bool,
    pub z_order: usize,
    pub last_used: u64,
}

#[derive(Clone, Debug)]
pub(crate) struct AppMeta {
    pub name: String,
    pub icon: Option<Pic>,
}

/// Gộp cửa sổ cùng `id` thành một `AppEntry` (dùng gần nhất đứng trước), giữ thứ tự mở ổn định
/// và kèm các app đã ghim nhưng chưa mở với `windows` trống.
pub(crate) fn build_apps(
    windows: &[RawWindow],
    open_order: &mut Vec<String>,
    pinned: &[String],
    meta: &HashMap<String, AppMeta>,
) -> Vec<AppEntry> {
    let mut grouped: HashMap<&str, Vec<&RawWindow>> = HashMap::new();
    let mut seen_order: Vec<&str> = Vec::new();
    for w in windows {
        grouped.entry(w.app_id.as_str()).or_insert_with(|| {
            seen_order.push(w.app_id.as_str());
            Vec::new()
        }).push(w);
    }

    open_order.retain(|id| grouped.contains_key(id.as_str()));
    for id in seen_order {
        if !open_order.iter().any(|x| x == id) {
            open_order.push(id.to_string());
        }
    }

    let mut out = Vec::with_capacity(open_order.len() + pinned.len());
    let mut emitted: HashSet<&str> = HashSet::new();

    for id in open_order.iter() {
        let Some(mut list) = grouped.remove(id.as_str()) else {
            continue;
        };
        list.sort_by(|a, b| {
            b.active
                .cmp(&a.active)
                .then_with(|| b.last_used.cmp(&a.last_used))
                .then_with(|| a.minimized.cmp(&b.minimized))
                .then_with(|| a.z_order.cmp(&b.z_order))
        });
        let (name, icon) = meta
            .get(id)
            .map(|m| (m.name.clone(), m.icon.clone()))
            .unwrap_or_else(|| (fallback_name(id), None));
        emitted.insert(id.as_str());
        out.push(AppEntry {
            id: id.clone(),
            name,
            icon,
            windows: list
                .into_iter()
                .map(|w| AppWindow {
                    id: w.id,
                    title: w.title.clone(),
                    monitor: w.monitor,
                    minimized: w.minimized,
                    active: w.active,
                    attention: w.attention,
                    used: w.last_used,
                })
                .collect(),
        });
    }

    for pin in pinned {
        if pin.is_empty() || emitted.contains(pin.as_str()) {
            continue;
        }
        emitted.insert(pin.as_str());
        let (name, icon) = meta
            .get(pin)
            .map(|m| (m.name.clone(), m.icon.clone()))
            .unwrap_or_else(|| (fallback_name(pin), None));
        out.push(AppEntry {
            id: pin.clone(),
            name,
            icon,
            windows: Vec::new(),
        });
    }

    out
}

fn fallback_name(id: &str) -> String {
    let leaf = id.rsplit(['\\', '/']).next().unwrap_or(id);
    let trimmed = match leaf.len().checked_sub(4).and_then(|i| leaf.split_at_checked(i)) {
        Some((stem, ext)) if ext.eq_ignore_ascii_case(".exe") => stem,
        _ => leaf,
    };
    if trimmed.is_empty() {
        id.to_string()
    } else {
        trimmed.to_string()
    }
}

pub(crate) fn resolve_app_name(id: &str, exe: Option<&str>) -> String {
    if !looks_like_path(id)
        && let Some(name) = shell_item_display_name(&format!("shell:AppsFolder\\{id}"))
    {
        return name;
    }
    let exe_candidate = if looks_like_path(id) { Some(id) } else { exe };
    if let Some(path) = exe_candidate
        && let Some(desc) = read_exe_version_name(path)
    {
        return desc;
    }
    fallback_name(exe_candidate.unwrap_or(id))
}

/// File chạy của một mục trong menu Start, viết thường như [`WindowIdentity::exe`].
pub(crate) fn link_target(id: &str) -> Option<String> {
    if looks_like_path(id) {
        return None;
    }
    let wide = encode_wide_nul(&format!("shell:AppsFolder\\{id}"));
    // SAFETY: Chuỗi kết thúc bằng NUL sống hết lời gọi, chuỗi trả về được giải phóng trong `take_cotask_pwstr`.
    unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
        let raw = item.GetString(&PKEY_Link_TargetParsingPath).ok()?;
        let path = take_cotask_pwstr(raw)?.to_lowercase();
        path.ends_with(".exe").then_some(path)
    }
}

fn link_args(id: &str) -> String {
    let wide = encode_wide_nul(&format!("shell:AppsFolder\\{id}"));
    // SAFETY: The string ends with NUL and outlives the call. `take_cotask_pwstr` frees the answer.
    unsafe {
        SHCreateItemFromParsingName::<_, _, IShellItem2>(PCWSTR(wide.as_ptr()), None).ok()
            .and_then(|item| item.GetString(&PKEY_Link_Arguments).ok())
            .and_then(take_cotask_pwstr)
            .unwrap_or_default()
    }
}

pub(crate) fn shell_item_display_name(parsing_name: &str) -> Option<String> {
    let wide = encode_wide_nul(parsing_name);
    // SAFETY: COM đã khởi tạo; wide kết thúc bằng NUL; chuỗi trả về được giải phóng bằng CoTaskMemFree.
    unsafe {
        let item: IShellItem =
            SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
        let raw = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        take_cotask_pwstr(raw)
    }
}

fn read_exe_version_name(path: &str) -> Option<String> {
    let wide = encode_wide_nul(path);
    // SAFETY: Đọc tài nguyên phiên bản chỉ đọc của file exe.
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(wide.as_ptr()), None);
        if size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        if GetFileVersionInfoW(PCWSTR(wide.as_ptr()), None, size, buf.as_mut_ptr().cast()).is_err()
        {
            return None;
        }

        let mut langs: Vec<(u16, u16)> = Vec::new();
        let mut trans_ptr: *mut c_void = std::ptr::null_mut();
        let mut trans_len = 0u32;
        if VerQueryValueW(
            buf.as_ptr().cast(),
            w!(r"\VarFileInfo\Translation"),
            &mut trans_ptr,
            &mut trans_len,
        )
        .as_bool()
            && !trans_ptr.is_null()
            && trans_len >= 4
        {
            let pairs = (trans_len as usize) / 4;
            let words = std::slice::from_raw_parts(trans_ptr as *const u16, pairs * 2);
            for pair in words.as_chunks::<2>().0 {
                langs.push((pair[0], pair[1]));
            }
        }
        // Luôn thử thêm tiếng Anh Unicode nếu bảng dịch thiếu hoặc trống.
        langs.push((0x0409, 0x04B0));
        langs.push((0x0409, 0x04E4));

        for field in ["FileDescription", "ProductName"] {
            for &(lang, cp) in &langs {
                let query = encode_wide_nul(&format!(r"\StringFileInfo\{lang:04x}{cp:04x}\{field}"));
                let mut val_ptr: *mut c_void = std::ptr::null_mut();
                let mut val_len = 0u32;
                if VerQueryValueW(
                    buf.as_ptr().cast(),
                    PCWSTR(query.as_ptr()),
                    &mut val_ptr,
                    &mut val_len,
                )
                .as_bool()
                    && !val_ptr.is_null()
                    && val_len > 0
                {
                    let slice = std::slice::from_raw_parts(val_ptr as *const u16, val_len as usize);
                    let text = utf16_nul_to_string(slice).trim().to_string();
                    if !text.is_empty() {
                        return Some(text);
                    }
                }
            }
        }
    }
    None
}

fn monitor_index_for(hwnd: HWND, screens: &[Screen]) -> MonitorId {
    if screens.is_empty() {
        return 0;
    }
    // SAFETY: MonitorFromWindow luôn trả về HMONITOR hợp lệ với MONITOR_DEFAULTTONEAREST.
    let hmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) }.0 as isize;
    if hmon != 0
        && let Some(pos) = screens.iter().position(|s| s.handle == hmon)
    {
        return pos;
    }
    let mut rc = RECT::default();
    // SAFETY: Đọc vị trí cửa sổ để đối chiếu toạ độ khi danh sách màn hình là dữ liệu giả lập.
    if unsafe { GetWindowRect(hwnd, &mut rc) }.is_ok() {
        let cx = (rc.left + rc.right) / 2;
        let cy = (rc.top + rc.bottom) / 2;
        if let Some(pos) = screens.iter().position(|s| {
            let r = s.info.rect;
            cx >= r.x && cx < r.x + r.w && cy >= r.y && cy < r.y + r.h
        }) {
            return pos;
        }
    }
    0
}

pub(crate) fn read_window_title(hwnd: HWND) -> String {
    // GetWindowTextW đọc trực tiếp từ bộ nhớ nhân với cửa sổ tiến trình khác nên không bao giờ bị treo.
    // SAFETY: hwnd là cửa sổ hợp lệ; cấp phát bộ đệm đủ len + 1 ký tự UTF-16.
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        let got = GetWindowTextW(hwnd, &mut buf);
        if got <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..got as usize])
    }
}

pub(crate) fn is_class(hwnd: HWND, expected: &str) -> bool {
    let mut buf = [0u16; 64];
    // SAFETY: Đọc tên lớp cửa sổ vào bộ đệm stack.
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    len > 0 && String::from_utf16_lossy(&buf[..len as usize]) == expected
}

/// How many widgets stand on the desktop without a window of someone else between them.
fn seated(desktop: WindowId, widgets: &[WindowId], above: impl Fn(WindowId) -> Option<WindowId>) -> usize {
    let next = |h: WindowId| above(h).filter(|p| widgets.contains(p));
    std::iter::successors(next(desktop), |h| next(*h)).take(widgets.len()).count()
}

#[test]
fn a_desktop_lifted_between_two_widgets_leaves_some_behind() {
    let (bar, app, desktop, widgets) = (1, 2, 3, [10, 11, 12]);
    let count = |order: &[WindowId]| {
        seated(desktop, &widgets, |h| order.iter().position(|o| *o == h).and_then(|i| i.checked_sub(1)).map(|i| order[i]))
    };
    assert_eq!(count(&[bar, 11, 10, 12, desktop, app]), 3);
    assert_eq!(count(&[bar, 12, desktop, app, 10, 11]), 1);
    assert_eq!(count(&[bar, 10, app, 11, 12, desktop]), 2);
    assert_eq!(count(&[bar, desktop, app, 10, 11, 12]), 0);
    assert_eq!(count(&[desktop, app]), 0);
}

#[test]
fn desktop_window_holds_the_icons() {
    let h = desktop_window();
    // No desktop at all on a build machine without Explorer.
    assert!(h.is_invalid() || is_desktop(h));
}

fn is_desktop(hwnd: HWND) -> bool {
    is_class(hwnd, "Progman") || is_class(hwnd, "WorkerW")
}

/// The top-level window that holds the desktop icons. "Show desktop" lifts this one.
pub fn desktop_window() -> HWND {
    // SAFETY: Only looks windows up.
    unsafe {
        let shell = GetShellWindow();
        let holds = |h: HWND| FindWindowExW(Some(h), None, w!("SHELLDLL_DefView"), None).is_ok();
        if holds(shell) { return shell; }
        let mut last = None;
        while let Ok(h) = FindWindowExW(None, last, w!("WorkerW"), None) {
            if holds(h) { return h; }
            last = Some(h);
        }
        shell
    }
}

struct ChildSearch {
    host_pid: u32,
    found: Option<(HWND, u32)>,
}

unsafe extern "system" fn find_uwp_child_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: lparam trỏ tới ChildSearch trên stack của find_uwp_child suốt lời gọi đồng bộ.
    let search = unsafe { &mut *(lparam.0 as *mut ChildSearch) };
    let mut pid = 0u32;
    // SAFETY: Đọc PID của cửa sổ con.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid != 0 && pid != search.host_pid {
        search.found = Some((hwnd, pid));
        return BOOL(0);
    }
    BOOL(1)
}

pub(crate) fn find_uwp_child(frame: HWND, host_pid: u32) -> Option<(HWND, u32)> {
    let mut search = ChildSearch {
        host_pid,
        found: None,
    };
    // SAFETY: search sống suốt lời gọi đồng bộ EnumChildWindows.
    unsafe {
        let _ = EnumChildWindows(
            Some(frame),
            Some(find_uwp_child_proc),
            LPARAM((&raw mut search) as isize),
        );
    }
    search.found
}

pub(crate) fn window_aumid(hwnd: HWND) -> Option<String> {
    // SAFETY: COM đã khởi tạo trên luồng gọi; truy vấn IPropertyStore chỉ đọc của cửa sổ.
    let store: IPropertyStore = unsafe { SHGetPropertyStoreForWindow(hwnd) }.ok()?;
    prop_store_aumid(&store)
}

fn prop_store_aumid(store: &IPropertyStore) -> Option<String> {
    property(store, &PKEY_AppUserModel_ID)
}

fn property(store: &IPropertyStore, key: &windows::Win32::Foundation::PROPERTYKEY) -> Option<String> {
    // SAFETY: release the value after converting the property to a string.
    unsafe {
        let mut pv: PROPVARIANT = store.GetValue(key).ok()?;
        let res = PropVariantToStringAlloc(&pv).ok().and_then(take_cotask_pwstr);
        let _ = PropVariantClear(&mut pv);
        res
    }
}

/// Tên hiển thị và icon thật của một tiến trình, dùng cho bảng app ngốn máy nhất. Gọi trên luồng nền.
pub(crate) fn describe_process(pid: u32) -> Option<(String, Option<Pic>)> {
    ensure_worker_com();
    let (aumid, exe) = query_process_identity(pid);
    let id = aumid.or_else(|| exe.clone())?;
    Some((
        resolve_app_name(&id, exe.as_deref()),
        icons::icon_for_app(&id, exe.as_deref(), None, ICON_PX),
    ))
}

pub(crate) fn query_process_identity(pid: u32) -> (Option<String>, Option<String>) {
    // SAFETY: Mở tiến trình với quyền truy vấn tối thiểu rồi đóng handle ngay khi đọc xong.
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return (None, None);
        };

        let mut aumid_len = 0u32;
        let aumid = match GetApplicationUserModelId(handle, &mut aumid_len, None) {
            WIN32_ERROR(122) if aumid_len > 1 => {
                // ERROR_INSUFFICIENT_BUFFER (122): cấp phát đúng chiều dài và đọc chuỗi AUMID.
                let mut buf = vec![0u16; aumid_len as usize];
                let rc = GetApplicationUserModelId(
                    handle,
                    &mut aumid_len,
                    Some(PWSTR(buf.as_mut_ptr())),
                );
                if rc == ERROR_SUCCESS {
                    let s = utf16_nul_to_string(&buf);
                    (!s.is_empty()).then_some(s)
                } else {
                    None
                }
            }
            _ => None,
        };

        let mut exe_buf = [0u16; 1024];
        let mut exe_len = exe_buf.len() as u32;
        let exe = if QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            PWSTR(exe_buf.as_mut_ptr()),
            &mut exe_len,
        )
        .is_ok()
            && exe_len > 0
        {
            Some(String::from_utf16_lossy(&exe_buf[..exe_len as usize]).to_lowercase())
        } else {
            None
        };

        let _ = CloseHandle(handle);
        (aumid, exe)
    }
}

fn utf16_nul_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

pub(crate) fn take_cotask_pwstr(pwstr: PWSTR) -> Option<String> {
    if pwstr.0.is_null() {
        return None;
    }
    // SAFETY: pwstr là chuỗi kết thúc bằng NUL cấp phát bởi CoTaskMemAlloc, giải phóng ngay sau khi sao chép.
    let s = unsafe {
        let out = pwstr.to_string().ok();
        CoTaskMemFree(Some(pwstr.0.cast()));
        out
    }?;
    (!s.is_empty()).then_some(s)
}

fn trim_meta(meta: &mut HashMap<String, MetaState>, active: &HashSet<&str>) {
    meta.retain(|id, entry| matches!(entry, MetaState::Pending) || active.contains(id.as_str()));
}

#[test]
fn perf_meta() {
    let mut meta = HashMap::new();
    for i in 0..500 {
        meta.insert(i.to_string(), MetaState::Ready(MetaEntry {
            name: String::new(), icon: None, large_icon: None, tried_window_icon: false, target: None, args: String::new(),
        }));
    }
    meta.insert("pending".into(), MetaState::Pending);
    trim_meta(&mut meta, &HashSet::from(["7", "9"]));
    assert_eq!(meta.len(), 3);
    assert!(meta.contains_key("pending") && meta.contains_key("7") && meta.contains_key("9"));
}

#[test]
#[ignore]
fn perf_poll_apps() {
    crate::worker::measure_poll("links", 6, 300, link_files);
    let mut changes = LinkChanges::default();
    crate::worker::measure_poll("watch", 6, 10000, || {
        let dir = taskbar_pinned_dir().unwrap();
        changes.due(dir.parent().unwrap()).then(link_files)
    });
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    use pilune_core::data::MonitorInfo;
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, SW_SHOWNOACTIVATE, SetWindowTextW,
        TranslateMessage, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
    };

    fn mon_rect() -> Rect {
        Rect {
            x: 0,
            y: 0,
            w: 1920,
            h: 1080,
        }
    }

    fn base_probe() -> WindowProbe {
        WindowProbe {
            rect: mon_rect(),
            style: WS_POPUP.0,
            store: false,
            exclusive: false,
            ex_style: 0,
            iconic: false,
            cloaked: false,
            is_shell: false,
            is_own: false,
        }
    }

    // ---- Test toàn màn hình chép từ Đợt 0 ----

    #[test]
    fn names_with_accents_do_not_panic() {
        assert_eq!(fallback_name("Tìmab"), "Tìmab");
        assert_eq!(fallback_name(r"c:\ứng dụng\máy tính.EXE"), "máy tính");
        assert_eq!(strip_apps_folder_prefix("shell:appsfolderứng"), None);
        assert_eq!(strip_apps_folder_prefix(r"shell:AppsFolder\A!B"), Some("A!B"));
    }

    #[test]
    fn fullscreen_game_store_and_overlay() {
        let mut p = WindowProbe { style: WS_POPUP.0 | WS_CAPTION.0, ..base_probe() };
        assert!(is_fullscreen_candidate(&p, mon_rect()));
        p.style |= WS_THICKFRAME.0;
        assert!(!is_fullscreen_candidate(&p, mon_rect()));
        p.store = true;
        assert!(is_fullscreen_candidate(&p, mon_rect()));
        p.store = false;
        p.exclusive = true;
        assert!(is_fullscreen_candidate(&p, mon_rect()));
        p.style |= WS_MAXIMIZE.0;
        assert!(!is_fullscreen_candidate(&p, mon_rect()));
        p.style = WS_POPUP.0;
        p.ex_style = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0;
        assert!(!is_fullscreen_candidate(&p, mon_rect()));
    }

    #[test]
    fn fullscreen_accepts_borderless_popup() {
        let p = base_probe();
        assert!(is_fullscreen_candidate(&p, mon_rect()));
    }

    /// Kiểu cửa sổ đọc từ Chromium thật: đang phóng to mà xem video toàn màn hình thì nó chỉ bỏ khung, vẫn mang cờ phóng to.
    #[test]
    fn fullscreen_accepts_a_video_opened_from_a_maximized_browser() {
        let maximized = WindowProbe { style: 0x17cf_0000, ..base_probe() };
        assert!(!is_fullscreen_candidate(&maximized, mon_rect()), "phóng to trên màn không có thanh vẫn là cửa sổ thường");
        let video = WindowProbe { style: 0x170b_0000, ..base_probe() };
        assert!(is_fullscreen_candidate(&video, mon_rect()));
    }

    #[test]
    fn fullscreen_rejects_custom_frame_apps() {
        let thick = WindowProbe {
            style: WS_THICKFRAME.0,
            ..base_probe()
        };
        assert!(!is_fullscreen_candidate(&thick, mon_rect()));

        let caption = WindowProbe {
            style: WS_CAPTION.0,
            ..base_probe()
        };
        assert!(!is_fullscreen_candidate(&caption, mon_rect()));
    }

    #[test]
    fn a_window_is_kept_on_top_and_let_go() {
        // Visible like a real app window: Windows can ignore the request for a hidden one.
        let win = TestWindow::create(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, WS_POPUP | WS_VISIBLE, "top", Rect { x: -32000, y: -32000, w: 200, h: 100 }, None);
        let id = win.0.0 as WindowId;
        assert!(keep_on_top(id, true) && is_on_top(win.0));
        assert_eq!(inspect_menu(&[id]).1, [id]);
        assert!(keep_on_top(id, false) && !is_on_top(win.0));
        assert!(!keep_on_top(0x7fff_fff0, true), "a window that is gone");
    }

    #[test]
    fn fullscreen_rejects_shell_cloaked_tool_and_partial() {
        assert!(!is_fullscreen_candidate(
            &WindowProbe {
                is_shell: true,
                ..base_probe()
            },
            mon_rect()
        ));
        assert!(!is_fullscreen_candidate(
            &WindowProbe {
                cloaked: true,
                ..base_probe()
            },
            mon_rect()
        ));
        assert!(!is_fullscreen_candidate(
            &WindowProbe {
                ex_style: WS_EX_TOOLWINDOW.0,
                ..base_probe()
            },
            mon_rect()
        ));
        let partial = WindowProbe {
            rect: Rect {
                x: 0,
                y: 48,
                w: 1920,
                h: 1032,
            },
            ..base_probe()
        };
        assert!(!is_fullscreen_candidate(&partial, mon_rect()));
    }

    #[test]
    fn z_order_blocking_is_per_monitor() {
        let m0 = mon_rect();
        let m1 = Rect {
            x: 1920,
            y: 0,
            w: 1920,
            h: 1080,
        };
        let normal_on_m1 = WindowProbe {
            rect: Rect {
                x: 2000,
                y: 100,
                w: 800,
                h: 600,
            },
            style: WS_CAPTION.0 | WS_THICKFRAME.0,
            ..base_probe()
        };
        assert!(!blocks_monitor_z_order(&normal_on_m1, m0));
        assert!(blocks_monitor_z_order(&normal_on_m1, m1));

        let topmost_widget_on_m0 = WindowProbe {
            rect: Rect {
                x: 100,
                y: 100,
                w: 200,
                h: 200,
            },
            ex_style: WS_EX_TOPMOST.0,
            ..base_probe()
        };
        assert!(!blocks_monitor_z_order(&topmost_widget_on_m0, m0));
    }

    // ---- Test lọc cửa sổ ----

    #[test]
    fn tiny_windows_keep_only_known_sizes() {
        let mut seen = HashSet::new();
        let mut r = RECT { right: 8, bottom: 100, ..Default::default() };
        assert!(!real_size(&mut seen, (1, 2), r));
        r.right = 9;
        assert!(real_size(&mut seen, (1, 2), r));
        assert!(real_size(&mut seen, (1, 2), RECT::default()));
        assert!(!real_size(&mut seen, (1, 3), RECT::default()));
    }

    #[test]
    fn filters_tool_cloaked_and_owned_windows() {
        let normal = Candidate {
            representative: true,
            ..Default::default()
        };
        assert!(normal.switchable());

        assert!(!Candidate { tool: true, ..normal }.switchable());
        assert!(Candidate { tool: true, app: true, ..normal }.switchable());
        // Cửa sổ bị che (cloaked) không tính.
        assert!(!Candidate {
            cloaked: 2,
            app: true,
            ..normal
        }
        .switchable());
        // Cửa sổ có chủ (không phải đại diện và không có WS_EX_APPWINDOW) không tính.
        assert!(!Candidate {
            representative: false,
            ..Default::default()
        }
        .switchable());
        // Cửa sổ của chính Pilune không tính.
        assert!(!Candidate {
            own: true,
            app: true,
            ..normal
        }
        .switchable());
        // Cửa sổ ẩn, shell, no_activate không có APPWINDOW không tính.
        assert!(!Candidate {
            hidden: true,
            ..normal
        }
        .switchable());
        assert!(!Candidate {
            shell: true,
            ..normal
        }
        .switchable());
        assert!(!Candidate {
            no_activate: true,
            ..normal
        }
        .switchable());
        assert!(Candidate {
            app: true,
            no_activate: true,
            ..Default::default()
        }
        .switchable());

        // Chuỗi popup: bỏ qua popup ẩn/cloaked, dừng tại APPWINDOW.
        let visible = Candidate::default();
        let hidden = Candidate {
            hidden: true,
            ..visible
        };
        let app = Candidate {
            app: true,
            ..visible
        };
        assert_eq!(choose_popup(1, [(2, hidden), (3, visible)]), 3);
        assert_eq!(choose_popup(1, [(2, app), (3, visible)]), 1);
    }

    // ---- Test gộp cửa sổ cùng id và app ghim chưa mở ----

    #[test]
    fn merges_same_id_windows_mru_first_and_keeps_unopened_pinned() {
        let mut open_order = Vec::new();
        let mut meta = HashMap::new();
        meta.insert(
            "com.example.editor".into(),
            AppMeta {
                name: "Trình soạn".into(),
                icon: None,
            },
        );
        meta.insert(
            "com.example.pinned".into(),
            AppMeta {
                name: "App đã ghim".into(),
                icon: None,
            },
        );
        meta.insert(
            "MSEdge._crx_abc".into(),
            AppMeta {
                name: "Web App".into(),
                icon: None,
            },
        );

        let raw = vec![
            RawWindow {
                id: 101,
                app_id: "com.example.editor".into(),
                title: "Cũ hơn".into(),
                monitor: 0,
                minimized: false,
                active: false,
                attention: false,
                z_order: 2,
                last_used: 10,
            },
            RawWindow {
                id: 102,
                app_id: "com.example.editor".into(),
                title: "Mới dùng".into(),
                monitor: 0,
                minimized: false,
                active: true,
                attention: false,
                z_order: 0,
                last_used: 20,
            },
            RawWindow {
                id: 201,
                app_id: "MSEdge._crx_abc".into(),
                title: "PWA".into(),
                monitor: 1,
                minimized: false,
                active: false,
                attention: true,
                z_order: 1,
                last_used: 15,
            },
        ];

        let pinned = vec!["com.example.pinned".to_string()];
        let apps = build_apps(&raw, &mut open_order, &pinned, &meta);

        let editor = apps
            .iter()
            .find(|a| a.id == "com.example.editor")
            .expect("phải có editor");
        assert_eq!(editor.name, "Trình soạn");
        assert_eq!(editor.windows.len(), 2);
        assert_eq!(editor.windows[0].id, 102);
        assert_eq!(editor.windows[1].id, 101);

        let pwa = apps
            .iter()
            .find(|a| a.id == "MSEdge._crx_abc")
            .expect("app web phải là app riêng");
        assert_eq!(pwa.windows.len(), 1);
        assert!(pwa.windows[0].attention);

        let pin = apps
            .iter()
            .find(|a| a.id == "com.example.pinned")
            .expect("phải có app ghim chưa mở");
        assert_eq!(pin.name, "App đã ghim");
        assert!(pin.windows.is_empty());
    }

    // ---- Test đọc chuỗi PIDL trong Taskband\Favorites ----

    #[test]
    fn parses_favorites_blob_and_rejects_malformed() {
        let pidl1: [u8; 6] = [4, 0, 0xAA, 0xBB, 0, 0];
        let pidl2: [u8; 6] = [4, 0, 0xCC, 0xDD, 0, 0];
        let mut blob = Vec::new();
        blob.push(0x00);
        blob.extend_from_slice(&(pidl1.len() as u32).to_le_bytes());
        blob.extend_from_slice(&pidl1);
        blob.push(0x00);
        blob.extend_from_slice(&(pidl2.len() as u32).to_le_bytes());
        blob.extend_from_slice(&pidl2);
        blob.push(0xFF);

        let parsed = parse_favorites_blob(&blob);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0], &pidl1);
        assert_eq!(parsed[1], &pidl2);

        let bad_pidl: [u8; 4] = [4, 0, 1, 2];
        let mut bad_blob = vec![0x00];
        bad_blob.extend_from_slice(&(bad_pidl.len() as u32).to_le_bytes());
        bad_blob.extend_from_slice(&bad_pidl);
        bad_blob.push(0xFF);
        assert!(parse_favorites_blob(&bad_blob).is_empty());
    }

    #[test]
    fn taskbar_pins_reads_unique_nonempty_ids() {
        let pins = taskbar_pins();
        let mut seen = HashSet::new();
        for id in &pins {
            assert!(!id.is_empty());
            assert!(seen.insert(id.as_str()));
        }
    }

    #[test]
    fn launch_rejects_empty_and_missing_id() {
        assert!(launch("").is_err());
        assert!(launch(r"c:\khong-ton-tai-pilune\khong-co.exe").is_err());
        assert!(launch("Pilune.DoesNotExist.AppId!App").is_err());
    }

    // ---- Hỗ trợ tạo cửa sổ thử của chính bài test (không đụng app khác, không cướp tiêu điểm) ----

    static TEST_WIN_CLASS_ONCE: Once = Once::new();
    const TEST_WIN_CLASS: PCWSTR = w!("Pilune.Apps.UnitTestWin");

    unsafe extern "system" fn test_wnd_proc(
        h: HWND,
        msg: u32,
        w: WPARAM,
        l: LPARAM,
    ) -> LRESULT {
        // SAFETY: Chuyển tiếp thông điệp cửa sổ thử nghiệm cho DefWindowProcW.
        unsafe { DefWindowProcW(h, msg, w, l) }
    }

    struct TestWindow(HWND);

    impl TestWindow {
        fn create(
            ex: WINDOW_EX_STYLE,
            style: windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE,
            title: &str,
            rect: Rect,
            owner: Option<HWND>,
        ) -> Self {
            // SAFETY: Đăng ký và tạo cửa sổ thử của chính luồng test, hiện không cướp tiêu điểm.
            let hwnd = unsafe {
                let inst = GetModuleHandleW(None).unwrap();
                TEST_WIN_CLASS_ONCE.call_once(|| {
                    let wc = WNDCLASSEXW {
                        cbSize: size_of::<WNDCLASSEXW>() as u32,
                        lpfnWndProc: Some(test_wnd_proc),
                        hInstance: inst.into(),
                        lpszClassName: TEST_WIN_CLASS,
                        ..Default::default()
                    };
                    RegisterClassExW(&wc);
                });
                let title_w = encode_wide_nul(title);
                let h = CreateWindowExW(
                    ex,
                    TEST_WIN_CLASS,
                    PCWSTR(title_w.as_ptr()),
                    style,
                    rect.x,
                    rect.y,
                    rect.w,
                    rect.h,
                    owner,
                    None,
                    Some(inst.into()),
                    None,
                )
                .expect("tạo cửa sổ thử thất bại");
                let _ = windows::Win32::UI::WindowsAndMessaging::ShowWindow(h, SW_SHOWNOACTIVATE);
                h
            };
            Self(hwnd)
        }
    }

    impl Drop for TestWindow {
        fn drop(&mut self) {
            // SAFETY: Huỷ cửa sổ thử do chính bài test tạo ra.
            unsafe {
                if IsWindow(Some(self.0)).as_bool() {
                    let _ = DestroyWindow(self.0);
                }
            }
        }
    }

    fn pump_now() {
        let mut msg = MSG::default();
        // SAFETY: Bơm thông điệp đang chờ trên chính luồng test này.
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    fn pump_for(dur: Duration) {
        let end = Instant::now() + dur;
        while Instant::now() < end {
            pump_now();
            std::thread::sleep(Duration::from_millis(5));
        }
        pump_now();
    }

    // Tuần tự hoá các bài test tạo HWND thật để sự kiện SHOW/DESTROY giữa hai test chạy song song không nhiễu nhau.
    pub(crate) static LIVE_HWND_LOCK: Mutex<()> = Mutex::new(());

    fn cursor_event(win: HWND) {
        // SAFETY: Chỉ phát sự kiện giả, không di chuyển con trỏ. Sự kiện thật không kèm cửa sổ, nhưng Windows không cho giả vậy.
        unsafe {
            windows::Win32::UI::Accessibility::NotifyWinEvent(
                EVENT_OBJECT_LOCATIONCHANGE, win, OBJID_CURSOR.0, 0,
            )
        };
    }

    #[test]
    fn fullscreen_rechecks_settled_bounds_after_rapid_browser_transitions() {
        std::thread::spawn(|| {
            use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
            use windows::Win32::UI::WindowsAndMessaging::{SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos};
            let name = windows::core::HSTRING::from(format!("PiluneFsTest{}", std::process::id()));
            // SAFETY: Only the test thread uses this desktop, which never receives input.
            unsafe {
                let desk = CreateDesktopW(&name, None, None, Default::default(), 0x1ff, None).unwrap();
                SetThreadDesktop(desk).unwrap();
            }
            let rect = Rect { x: 0, y: 0, w: 640, h: 400 };
            let win = TestWindow::create(WS_EX_TOPMOST, WS_POPUP, "video", Rect { h: 350, ..rect }, None);
            let worker = Worker::start();
            let apps = Apps::start(&worker, Arc::new(|_| {}));
            apps.screens(&[Screen {
                info: MonitorInfo { rect, scale: 1., hz: 60 },
                work: rect, handle: 0, adapter: (0, 0), device: "TEST".into(), key: String::new(),
            }]);
            let mut st = apps.inner.borrow_mut();
            assert_eq!(st.last_fullscreen, [false]);
            // Withhold location callbacks: only the follow-up probes see the final bounds.
            for full in [true, false, true, false] {
                st.scan_and_emit();
                st.recheck_fullscreen();
                assert_eq!(st.last_fullscreen, [!full]);
                // SAFETY: Only resize the private window owned by this test.
                unsafe {
                    SetWindowPos(win.0, None, 0, 0, 640, if full { 400 } else { 350 }, SWP_NOACTIVATE | SWP_NOZORDER).unwrap();
                }
                st.recheck_fullscreen();
                assert_eq!(st.last_fullscreen, [full]);
                assert_eq!(st.fullscreen_checks, 0);
            }
            st.on_shell_hook(HSHELL_RUDEAPPACTIVATED, win.0.0 as isize, &Rc::downgrade(&apps.inner));
            assert_eq!(st.pending_refresh, Some(RefreshKind::Fast));
            st.on_timer();
            st.away = true;
            st.arm_fullscreen_check(0);
            assert_eq!(st.fullscreen_checks, 0);
        }).join().unwrap();
    }

    #[test]
    fn moving_cursor_stops_waking_us_and_frame_changes_still_arrive() {
        std::thread::spawn(|| {
            use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
            let name = windows::core::HSTRING::from(format!("PilunemovingTest{}", std::process::id()));
            // SAFETY: Attach a fresh thread before creating windows. Never switch the input desktop.
            unsafe {
                let desk = CreateDesktopW(&name, None, None, Default::default(), 0x1ff, None).unwrap();
                SetThreadDesktop(desk).unwrap();
            }
            moving_cursor_stops_waking_us_and_frame_changes_still_arrive_private();
        }).join().unwrap();
    }

    fn moving_cursor_stops_waking_us_and_frame_changes_still_arrive_private() {
        use windows::Win32::UI::WindowsAndMessaging::{SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos};
        let _live = LIVE_HWND_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let win = TestWindow::create(WS_EX_TOOLWINDOW, WS_POPUP, "sample", Rect { x: -32000, y: -32000, w: 200, h: 120 }, None);
        let move_to = |w: i32| {
            // SAFETY: Cửa sổ thử ngoài màn hình, thuộc luồng này.
            unsafe { SetWindowPos(win.0, None, -32000, -32000, w, 120, SWP_NOACTIVATE | SWP_NOZORDER).unwrap() };
        };
        let worker = Worker::start();
        let apps = Apps::start(&worker, Arc::new(|_| {}));
        let weak = Rc::downgrade(&apps.inner);
        let inner = || apps.inner.borrow_mut();
        // Only the location hook under test may change our synthetic foreground.
        inner().shell_hook_msg = 0;
        for hook in inner().static_hooks.drain(..) {
            unregister_hook(hook);
            // SAFETY: These hooks were installed by this test thread.
            unsafe { let _ = UnhookWinEvent(hook); }
        }
        inner().sync_fg_location_hook(win.0, &weak);
        let wait_event = |at: u32, ready: &dyn Fn() -> bool| {
            let deadline = Instant::now() + Duration::from_secs(2);
            while !ready() {
                // Deliver out-of-context WinEvents without dispatching the helper timers.
                // A posted message left at the head of the queue would keep them back, so drop it.
                // SAFETY: Only reads the queue of this thread.
                unsafe {
                    let _ = PeekMessageW(&mut MSG::default(), None, 0, 0, PM_REMOVE);
                }
                if Instant::now() >= deadline {
                    let st = inner();
                    panic!("WinEvent was not delivered {at} {:?} hook {} watch {} pending {:?}",
                        EVENT_COUNTS.get(), st.fg_hook.is_some(), st.frame_watch.is_some(), st.pending_refresh);
                }
                std::thread::yield_now();
            }
        };
        assert!(inner().fg_hook.is_some());

        // Chuột đi: sự kiện đầu tới qua hook thật, nhịp kế gỡ hook.
        cursor_event(win.0);
        wait_event(1, &|| inner().frame_watch.is_some());
        inner().on_frame_tick(&weak, (0, 0));
        assert!(inner().fg_hook.is_none());
        let before = EVENT_COUNTS.get()[1];
        for _ in 0..200 {
            cursor_event(win.0);
        }

        // Khung đổi trong lúc chuột đi, rồi đổi đúng lúc sắp nghe lại.
        let tick = |x| {
            let mut st = inner();
            st.pending_refresh = None;
            st.on_frame_tick(&weak, (x, 0));
            st.pending_refresh
        };
        assert_eq!(tick(1), None);
        move_to(300);
        assert_eq!(tick(2), Some(RefreshKind::Slow));
        assert_eq!(tick(3), None);
        inner().frame_watch.as_mut().unwrap().still = STILL_TICKS - 1;
        move_to(400);
        assert_eq!(tick(3), Some(RefreshKind::Slow));
        assert!(inner().fg_hook.is_some() && inner().frame_watch.is_none());

        // Đứng yên thì lại nghe được cửa sổ thật.
        // A queued timer from the stopped watch must leave the new hook intact.
        inner().on_frame_tick(&weak, (0, 0));
        assert!(inner().fg_hook.is_some());
        inner().pending_refresh = None;
        move_to(500);
        wait_event(2, &|| inner().pending_refresh.is_some());
        assert!(EVENT_COUNTS.get()[1] - before < 50);
        assert_eq!(inner().pending_refresh, Some(RefreshKind::Slow));

        // Đổi cửa sổ giữa lúc chuột đi thì dọn hẹn giờ.
        cursor_event(win.0);
        wait_event(3, &|| inner().frame_watch.is_some());
        inner().on_frame_tick(&weak, (0, 0));
        inner().sync_fg_location_hook(HWND::default(), &weak);
        assert!(inner().fg_hook.is_none() && inner().frame_watch.is_none());
        inner().sync_fg_location_hook(win.0, &weak);
        inner().watch_frame(FRAME_MS);
        apps.pause_locations(true);
        inner().sync_fg_location_hook(win.0, &weak);
        assert!(inner().fg_hook.is_none() && inner().frame_watch.is_none());
        apps.pause_locations(false);
        inner().sync_fg_location_hook(win.0, &weak);
        assert!(inner().fg_hook.is_some());
    }

    #[test]
    #[ignore = "five second private desktop WinEvent replay"]
    fn animated_player_locations() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop, HDESK};
        use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, OBJID_CLIENT};
        let name = windows::core::HSTRING::from(format!("PilunePlayer{}", std::process::id()));
        // SAFETY: This fresh test thread and the sender share a non-input desktop.
        let desk = unsafe {
            let d = CreateDesktopW(&name, None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(d).unwrap();
            d.0 as isize
        };
        let worker = Worker::start();
        worker.pause(true);
        let apps = Apps::start(&worker, Arc::new(|_| {}));
        let weak = Rc::downgrade(&apps.inner);
        let host = apps.inner.borrow().helper_hwnd.0 as isize;
        let (tx, rx) = std::sync::mpsc::channel();
        let (go, start) = std::sync::mpsc::channel();
        let sender = std::thread::spawn(move || {
            // SAFETY: The parent keeps the desktop alive until join.
            unsafe { SetThreadDesktop(HDESK(desk as _)).unwrap() };
            let win = TestWindow::create(WS_EX_TOOLWINDOW, WS_POPUP, "player",
                Rect { x: 40, y: 40, w: 200, h: 120 }, None);
            tx.send(win.0.0 as isize).unwrap();
            start.recv().unwrap();
            let t = Instant::now();
            for i in 1..=2000 {
                // SAFETY: Synthetic accessibility notifications for our own test window only.
                unsafe { windows::Win32::UI::Accessibility::NotifyWinEvent(
                    EVENT_OBJECT_LOCATIONCHANGE, win.0, OBJID_CLIENT.0, 1,
                ) };
                std::thread::sleep(Duration::from_micros(i * 2500).saturating_sub(t.elapsed()));
            }
            // SAFETY: The helper outlives the sender.
            unsafe { PostMessageW(Some(HWND(host as _)), WM_APP + 9, WPARAM(0), LPARAM(0)).unwrap() };
            start.recv().unwrap();
        });
        let hwnd = HWND(rx.recv().unwrap() as _);
        apps.inner.borrow_mut().sync_fg_location_hook(hwnd, &weak);
        assert!(apps.inner.borrow().fg_hook.is_some());
        take_app_costs();
        let before = app_cycles();
        let mut timers = 0;
        let mut pauses = 0;
        let mut dispatch = Duration::ZERO;
        go.send(()).unwrap();
        let mut msg = MSG::default();
        // SAFETY: Only dispatch messages for this test thread.
        unsafe {
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                if msg.message == WM_APP + 9 { break; }
                if msg.message == WM_TIMER && msg.wParam.0 == TIMER_FRAME { timers += 1; }
                if msg.message == WM_PAUSE_LOCATION { pauses += 1; }
                let t = Instant::now();
                DispatchMessageW(&msg);
                dispatch += t.elapsed();
            }
        }
        let cycles = app_cycles() - before;
        let events = take_app_costs().0[1];
        go.send(()).unwrap();
        sender.join().unwrap();
        eprintln!("5s player: callbacks={events} frame_timers={timers} pauses={pauses} dispatch={dispatch:?} cycles={cycles}");
        assert!(timers > 0 && pauses > 0 && (1..500).contains(&events));
    }

    #[test]
    #[ignore = "đo 1.000 sự kiện con trỏ trong 5 giây, 5 lượt"]
    fn cpu_cursor() {
        let _live = LIVE_HWND_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let worker = Worker::start();
        let apps = Apps::start(&worker, Arc::new(|_| {}));
        let weak = Rc::downgrade(&apps.inner);
        let host = apps.inner.borrow().helper_hwnd.0 as isize;
        let (tx, rx) = std::sync::mpsc::channel();
        let (go, start) = std::sync::mpsc::channel();
        let sender = std::thread::spawn(move || {
            let win = TestWindow::create(WS_EX_TOOLWINDOW, WS_POPUP, "sample", Rect { x: -32000, y: -32000, w: 200, h: 120 }, None);
            tx.send(win.0.0 as isize).unwrap();
            while start.recv().is_ok() {
                let t = Instant::now();
                for i in 1..=1000 {
                    cursor_event(win.0);
                    std::thread::sleep(Duration::from_millis(i * 5).saturating_sub(t.elapsed()));
                }
                // SAFETY: Cửa sổ trợ giúp còn sống suốt phép đo.
                unsafe { PostMessageW(Some(HWND(host as _)), WM_APP + 9, WPARAM(0), LPARAM(0)).unwrap() };
            }
        });
        let hwnd = HWND(rx.recv().unwrap() as _);
        for watch in [false, true, false, true, false, true, false, true, false, true] {
            apps.inner.borrow_mut().sync_fg_location_hook(HWND::default(), &weak);
            apps.inner.borrow_mut().sync_fg_location_hook(hwnd, &weak);
            if !watch {
                // Đường cũ: coi như đã có người xem khung nên hook không bao giờ bị gỡ.
                apps.inner.borrow_mut().frame_watch = Some(FrameWatch { frame: (0, 0, 0, 0, 0), cursor: (0, 0), still: 0 });
            }
            let (events, cycles) = (EVENT_COUNTS.get()[1], app_cycles());
            go.send(()).unwrap();
            let mut msg = windows::Win32::UI::WindowsAndMessaging::MSG::default();
            // SAFETY: Chỉ bơm tin của luồng đo.
            unsafe {
                while windows::Win32::UI::WindowsAndMessaging::GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    if msg.message == WM_APP + 9 { break; }
                    windows::Win32::UI::WindowsAndMessaging::DispatchMessageW(&msg);
                }
            }
            eprintln!("moi={watch} chu ky={} su kien={}", app_cycles() - cycles, EVENT_COUNTS.get()[1] - events);
        }
        drop(go);
        sender.join().unwrap();
    }

    #[test]
    #[ignore = "đo chu kỳ trên desktop thử riêng"]
    fn cpu_titles() {
        use windows::Win32::System::{
            StationsAndDesktops::{CreateDesktopW, SetThreadDesktop},
            Threading::GetCurrentThread,
            WindowsProgramming::QueryThreadCycleTime,
        };
        fn cycles() -> u64 {
            let mut n = 0;
            // SAFETY: Đọc bộ đếm của luồng thử.
            unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut n).unwrap() };
            n
        }
        let name = windows::core::HSTRING::from(format!("PiluneTitles{}", std::process::id()));
        // SAFETY: Chưa tạo HWND, không chuyển desktop nhập liệu.
        unsafe {
            let desk = CreateDesktopW(&name, None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(desk).unwrap();
        }
        let wins: Vec<_> = (0..20).map(|_| TestWindow::create(
            WS_EX_APPWINDOW, WS_POPUP, "sample",
            Rect { x: -3200, y: -3200, w: 200, h: 120 }, None,
        )).collect();
        let worker = Worker::start();
        let apps = Apps::start(&worker, Arc::new(|_| {}));
        pump_for(Duration::from_millis(500));
        let hwnd = wins[0].0;
        let weak = Rc::downgrade(&apps.inner);
        assert_eq!(apps.inner.borrow().tracked_windows.len(), wins.len());
        // SAFETY: HWND và hook đều thuộc luồng thử, chỉ phát lại tham số giả.
        unsafe {
            let start = cycles();
            for _ in 0..125 { apps.inner.borrow_mut().scan_and_emit(); }
            eprintln!("scan {}", cycles() - start);
            take_app_costs();
            let start = cycles();
            for i in 0..125 {
                let title = encode_wide_nul(&format!("sample-{i}"));
                SetWindowTextW(hwnd, PCWSTR(title.as_ptr())).unwrap();
                for _ in 0..80 {
                    apps.inner.borrow_mut().on_shell_hook(HSHELL_REDRAW as usize, hwnd.0 as isize, &weak);
                }
                apps.inner.borrow_mut().on_timer();
            }
            eprintln!("titles {}", cycles() - start);
            let (_, [(scans, _), _]) = take_app_costs();
            assert_eq!(scans, 0);
        }
        assert!(apps.inner.borrow().last_apps.iter().flatten()
            .flat_map(|a| &a.windows).any(|w| w.title == "sample-124"));

        let mut st = apps.inner.borrow_mut();
        let id = hwnd.0 as isize;
        st.schedule_refresh(RefreshKind::Title(id));
        st.schedule_refresh(RefreshKind::Title(id));
        assert_eq!(st.pending_refresh, Some(RefreshKind::Title(id)));
        st.schedule_refresh(RefreshKind::Slow);
        st.schedule_refresh(RefreshKind::Title(id));
        assert_eq!(st.pending_refresh, Some(RefreshKind::Slow));
        st.schedule_refresh(RefreshKind::Fast);
        st.schedule_refresh(RefreshKind::Title(id));
        assert_eq!(st.pending_refresh, Some(RefreshKind::Fast));
    }

    #[test]
    fn flashing_window_without_an_app_does_not_rescan() {
        let _serial = LIVE_HWND_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let win = TestWindow::create(WS_EX_APPWINDOW, WS_POPUP, "prompt", Rect { x: -3000, y: -3000, w: 220, h: 120 }, None);
        let id = win.0.0 as isize;
        let worker = Worker::start();
        let apps = Apps::start(&worker, Arc::new(|_| {}));
        let mut st = apps.inner.borrow_mut();
        assert!(st.tracked_windows.contains(&id));
        let pid = std::process::id();
        st.hwnd_cache.remove(&id);
        st.pid_cache.insert(pid, (None, None));
        assert!(st.refresh_title(id), "nothing to rescan");
        st.pid_cache.remove(&pid);
        assert!(st.identify_window(win.0).is_some());
        assert!(st.refresh_title(id));
    }

    #[test]
    fn title_burst_100_in_100ms_emits_at_most_twice() {
        let _serial = LIVE_HWND_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let off = Rect {
            x: -3000,
            y: -3000,
            w: 220,
            h: 120,
        };
        let win = TestWindow::create(
            WS_EX_APPWINDOW,
            WS_POPUP,
            "pilune-burst-init",
            off,
            None,
        );

        let worker = Worker::start();
        let events: Arc<Mutex<Vec<Vec<AppEntry>>>> = Arc::new(Mutex::new(Vec::new()));
        let sink = events.clone();
        let apps = Apps::start(
            &worker,
            Arc::new(move |ev| {
                if let Event::Apps(list) = ev {
                    sink.lock().unwrap().push(list);
                }
            }),
        );
        let until = Instant::now() + Duration::from_secs(15);
        loop {
            pump_now();
            let st = apps.inner.borrow();
            if st.tracked_windows.contains(&(win.0.0 as isize))
                && st.pending_refresh.is_none()
                && st.meta.values().all(|m| matches!(m, MetaState::Ready(_)))
            {
                break;
            }
            assert!(Instant::now() < until, "chưa quét xong cửa sổ thử");
            std::thread::sleep(Duration::from_millis(1));
        }
        events.lock().unwrap().clear();

        // Mỗi ms ảo một thông báo qua bộ xử lý SHELLHOOK. Không bơm WM_TIMER
        // giữa chừng để tốc độ máy không quyết định số lần quét. Cho timer nổ sớm 16 ms.
        let weak = Rc::downgrade(&apps.inner);
        let mut due = None;
        for i in 1..=100u32 {
            let wide = encode_wide_nul(&format!("pilune-burst-{i}"));
            // SAFETY: win.0 thuộc luồng này, wide kết thúc bằng NUL.
            unsafe { SetWindowTextW(win.0, PCWSTR(wide.as_ptr())).unwrap(); }
            let mut st = apps.inner.borrow_mut();
            if due == Some(i) {
                st.on_timer();
                due = None;
            }
            st.on_shell_hook(HSHELL_REDRAW as usize, win.0.0 as isize, &weak);
            assert_eq!(st.pending_refresh, Some(RefreshKind::Title(win.0.0 as isize)));
            due.get_or_insert(i + SLOW_DELAY_MS.saturating_sub(16).max(1));
        }
        // Lượt cuối phải đi qua timer và hàng đợi Windows thật.
        let end = Instant::now() + Duration::from_secs(10);
        while apps.inner.borrow().pending_refresh.is_some() {
            assert!(Instant::now() < end, "thiếu lần quét cuối");
            pump_for(Duration::from_millis(5));
        }

        let captured = events.lock().unwrap();
        let count = captured.len();
        assert!(
            (1..=2).contains(&count),
            "đổi tiêu đề 100 lần trong 100 ms phải gửi 1..=2 lần Event::Apps, thực tế={count}"
        );
        let wid = win.0.0 as isize;
        let last_title = captured
            .last()
            .and_then(|list| list.iter().flat_map(|a| &a.windows).find(|w| w.id == wid))
            .map(|w| w.title.as_str());
        assert_eq!(last_title, Some("pilune-burst-100"));

        drop(apps);
    }

    #[test]
    fn live_windows_filter_tool_owned_and_detect_fullscreen_and_flash() {
        let _serial = LIVE_HWND_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let off = Rect {
            x: -3400,
            y: -3400,
            w: 240,
            h: 140,
        };
        let main_win = TestWindow::create(
            WINDOW_EX_STYLE(0),
            WS_OVERLAPPEDWINDOW,
            "pilune-main",
            off,
            None,
        );
        let tool_win = TestWindow::create(
            WS_EX_TOOLWINDOW,
            WS_OVERLAPPEDWINDOW,
            "pilune-tool",
            off,
            None,
        );
        let owned_win = TestWindow::create(
            WINDOW_EX_STYLE(0),
            WS_POPUP,
            "pilune-owned",
            Rect {
                x: -3350,
                y: -3350,
                w: 100,
                h: 60,
            },
            Some(main_win.0),
        );

        let worker = Worker::start();
        let last_apps: Arc<Mutex<Vec<AppEntry>>> = Arc::new(Mutex::new(Vec::new()));
        let fs_events: Arc<Mutex<Vec<(MonitorId, bool)>>> = Arc::new(Mutex::new(Vec::new()));
        let apps_sink = last_apps.clone();
        let fs_sink = fs_events.clone();

        let apps = Apps::start(
            &worker,
            Arc::new(move |ev| match ev {
                Event::Apps(list) => *apps_sink.lock().unwrap() = list,
                Event::Fullscreen(mon, on) => fs_sink.lock().unwrap().push((mon, on)),
                _ => {}
            }),
        );
        apps.pinned(&["Pilune.FakePinned.App".to_string()]);
        pump_for(Duration::from_millis(250));

        let snap = last_apps.lock().unwrap().clone();
        let all_ids: Vec<WindowId> = snap
            .iter()
            .flat_map(|a| a.windows.iter().map(|w| w.id))
            .collect();
        assert!(all_ids.contains(&(main_win.0.0 as isize)), "phải thấy cửa sổ chính tự tạo");
        assert!(!all_ids.contains(&(tool_win.0.0 as isize)), "cửa sổ công cụ không được xuất hiện");
        assert!(!all_ids.contains(&(owned_win.0.0 as isize)), "cửa sổ có chủ không được xuất hiện");

        let pinned_entry = snap
            .iter()
            .find(|a| a.id == "Pilune.FakePinned.App")
            .expect("phải có app ghim chưa mở");
        assert!(!pinned_entry.name.is_empty());
        assert!(pinned_entry.windows.is_empty());

        // Đổi tiêu đề thật: Windows tự báo qua SHELLHOOK, không gọi thẳng bộ xử lý.
        let wide = encode_wide_nul("pilune-renamed");
        // SAFETY: cửa sổ thuộc luồng này, chuỗi kết thúc bằng NUL.
        unsafe { SetWindowTextW(main_win.0, PCWSTR(wide.as_ptr())).unwrap(); }
        let until = Instant::now() + Duration::from_secs(5);
        let renamed = |list: &Option<Vec<AppEntry>>| list.iter().flatten().flat_map(|a| &a.windows).any(|w| w.title == "pilune-renamed");
        while !renamed(&apps.inner.borrow().last_apps) {
            assert!(Instant::now() < until, "tiêu đề mới phải tới qua SHELLHOOK");
            pump_for(Duration::from_millis(10));
        }

        // The popup Zalo draws: frameless, on top, shown without focus. It is news, not a second window.
        {
            let ids = |st: &Inner| -> Vec<WindowId> { st.last_apps.iter().flatten().flat_map(|a| &a.windows).map(|w| w.id).collect() };
            let popup = TestWindow::create(WS_EX_TOPMOST, WS_POPUP, "popup", Rect { x: -32000, y: -32000, w: 352, h: 82 }, None);
            let wid = popup.0.0 as isize;
            let weak = Rc::downgrade(&apps.inner);
            pump_for(Duration::from_millis(80));
            let mut st = apps.inner.borrow_mut();
            assert!(st.popups.contains(&wid), "popup must be noticed through its WinEvent");
            st.scan_and_emit();
            assert!(!ids(&st).contains(&wid));
            st.on_win_event(EVENT_SYSTEM_FOREGROUND, popup.0, &weak);
            st.scan_and_emit();
            assert!(ids(&st).contains(&wid), "a window the user went to is a window");
        }

        // Kiểm tra cờ đòi chú ý HSHELL_FLASH bật lên rồi tắt khi cửa sổ đó được đưa lên trước.
        {
            let weak = Rc::downgrade(&apps.inner);
            let mut st = apps.inner.borrow_mut();
            st.on_shell_hook(HSHELL_FLASH, main_win.0.0 as isize, &weak);
        }
        pump_for(Duration::from_millis(80));
        let attention_on = last_apps
            .lock()
            .unwrap()
            .iter()
            .flat_map(|a| &a.windows)
            .find(|w| w.id == main_win.0.0 as isize)
            .map(|w| w.attention);
        assert_eq!(attention_on, Some(true), "cờ đòi chú ý phải bật sau HSHELL_FLASH");

        {
            let weak = Rc::downgrade(&apps.inner);
            let mut st = apps.inner.borrow_mut();
            st.on_shell_hook(HSHELL_WINDOWACTIVATED as usize, main_win.0.0 as isize, &weak);
        }
        pump_for(Duration::from_millis(80));
        let attention_off = last_apps
            .lock()
            .unwrap()
            .iter()
            .flat_map(|a| &a.windows)
            .find(|w| w.id == main_win.0.0 as isize)
            .map(|w| w.attention);
        assert_eq!(attention_off, Some(false), "cờ đòi chú ý phải tắt khi cửa sổ lên trước");

        // Vừa được Pilune thu nhỏ hay đưa lên trước mà nháy thì là do bấm nhanh, không phải app đòi chú ý.
        minimize(main_win.0.0 as isize);
        {
            let weak = Rc::downgrade(&apps.inner);
            apps.inner.borrow_mut().on_shell_hook(HSHELL_FLASH, main_win.0.0 as isize, &weak);
        }
        assert!(!apps.inner.borrow().attention.contains(&(main_win.0.0 as isize)));

        // Kiểm tra toàn màn hình sống trên vùng màn hình giả nằm ngoài màn hình thật (không nháy lên màn người dùng).
        let fs_rect = Rect {
            x: -4200,
            y: -4200,
            w: 320,
            h: 200,
        };
        let fake_screen = Screen {
            info: MonitorInfo {
                rect: fs_rect,
                scale: 1.0,
                hz: 60,
            },
            work: fs_rect,
            handle: 0,
            adapter: (0, 0),
            device: "FAKE".into(), key: String::new(),
        };
        apps.screens(&[fake_screen]);
        fs_events.lock().unwrap().clear();

        {
            let _fs_win = TestWindow::create(WS_EX_TOPMOST, WS_POPUP, "", fs_rect, None);
            pump_for(Duration::from_millis(120));
            assert!(
                fs_events.lock().unwrap().contains(&(0, true)),
                "phải phát Event::Fullscreen(0, true) khi có cửa sổ không viền phủ kín"
            );
        }
        pump_for(Duration::from_millis(120));
        assert_eq!(
            fs_events.lock().unwrap().last().copied(),
            Some((0, false)),
            "phải phát Event::Fullscreen(0, false) sau khi đóng cửa sổ toàn màn hình"
        );

        // Kiểm tra minimize và close trên chính cửa sổ tự tạo (không chạm app khác, không đổi foreground).
        let wid = main_win.0.0 as isize;
        minimize(wid);
        pump_for(Duration::from_millis(80));
        // SAFETY: Kiểm tra trạng thái thu nhỏ của chính cửa sổ thử.
        assert!(unsafe { IsIconic(main_win.0).as_bool() }, "cửa sổ thử phải thu nhỏ");

        close(wid);
        pump_for(Duration::from_millis(80));
        // SAFETY: Kiểm tra cửa sổ thử đã đóng sau WM_CLOSE.
        assert!(!unsafe { IsWindow(Some(main_win.0)).as_bool() }, "cửa sổ thử phải đã đóng");

        drop(apps);
    }

    #[test]
    fn ignored_launchers_and_protected_kill_paths() {
        for launcher in [
            "raycast.exe",
            r"C:\Program Files\Raycast\Raycast.exe",
            r"C:\Program Files\PowerToys\PowerToys.PowerLauncher.exe",
            r"C:\Program Files\PowerToys\Microsoft.CmdPal.UI.exe",
            r"D:\Tools\Flow.Launcher.exe",
        ] {
            assert!(is_ignored_launcher(launcher), "phải bỏ qua {launcher}");
        }
        assert!(!is_ignored_launcher(r"C:\Program Files\VSCode\Code.exe"));
        assert!(!is_ignored_launcher(r"C:\Windows\explorer.exe"));

        for bad in [
            r"C:\Windows\explorer.exe",
            r"C:\Windows\System32\notepad.exe",
            r"c:\windows\syswow64\cmd.exe",
            r"D:\fake\explorer.exe",
            r"C:\Program Files\Pilune\pilune.exe",
            r"C:\Program Files\Pilune\pilune-clean.exe",
        ] {
            assert!(is_protected_exe_path(bad, r"C:\Windows"), "phải bảo vệ {bad}");
        }
        assert!(!is_protected_exe_path(r"C:\WindowsOld\app.exe", r"C:\Windows"));
        assert!(!is_protected_exe_path(r"C:\Program Files\VSCode\Code.exe", r"C:\Windows"));
    }

    #[test]
    fn terminate_pid_if_matches_verifies_start_time_before_killing_own_child() {
        use std::os::windows::process::CommandExt;
        use windows::Win32::Foundation::FILETIME;
        use windows::Win32::System::Threading::{CREATE_NO_WINDOW, GetProcessTimes};

        let mut child = std::process::Command::new("cmd.exe")
            .args(["/c", "ping", "-n", "20", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn()
            .expect("tạo tiến trình thử");
        let pid = child.id();
        // SAFETY: Mở tiến trình con vừa tự tạo để lấy giờ khởi động.
        let start = unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).unwrap();
            let (mut c, mut e, mut k, mut u) = (
                FILETIME::default(),
                FILETIME::default(),
                FILETIME::default(),
                FILETIME::default(),
            );
            GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u).unwrap();
            let _ = CloseHandle(h);
            (u64::from(c.dwHighDateTime) << 32) | u64::from(c.dwLowDateTime)
        };

        // Sai giờ khởi động -> không được tắt.
        assert!(!terminate_pid_if_matches(pid, start.saturating_add(1)).unwrap());
        assert!(child.try_wait().unwrap().is_none());

        // Đúng giờ khởi động -> tắt gọn tiến trình thử.
        let killed = terminate_pid_if_matches(pid, start).unwrap();
        if !killed {
            let _ = child.kill();
        }
        let _ = child.wait();
        assert!(killed, "phải tắt được tiến trình khi khớp PID và giờ khởi động");
    }

    #[test]
    fn cursor_capture_guard_blocks_clipped_and_hidden_cursor() {
        let mon = Rect { x: 0, y: 0, w: 1920, h: 1080 };
        assert!(cursor_is_captured(false, None, mon), "con trỏ đang bị giấu không được hiện thanh");
        assert!(
            cursor_is_captured(true, Some(Rect { x: 900, y: 500, w: 100, h: 100 }), mon),
            "con trỏ bị nhốt nhỏ hơn màn hình không được hiện thanh"
        );
        assert!(!cursor_is_captured(true, Some(mon), mon), "clip bằng đúng màn hình là chuột tự do");
        assert!(
            !cursor_is_captured(true, Some(Rect { x: 0, y: 0, w: 3840, h: 1080 }), mon),
            "clip bằng vùng hai màn hình là chuột tự do"
        );
        assert!(!cursor_is_captured(true, None, mon));
    }
}

#[cfg(test)]
mod profile_tests {
    use super::*;

    #[test]
    fn profiles_keep_their_links() {
        let link = |path: &str, id: &str| Shortcut {
            path: path.into(), aumid: Some(id.into()), target: Some("browser.exe".into()), args: String::new()
        };
        let links = vec![link("a.lnk", "profile.a"), link("b.lnk", "profile.b")];
        assert_eq!(shortcut_for(&links,"profile.b").unwrap().path, "b.lnk");
        assert!(shortcut_for(&links, "browser.exe").is_none());
        let same = vec![link("a.lnk","browser"),link("b.lnk","browser")];
        assert_eq!(shortcut_key(&same, &same[1]), "b.lnk");
        assert!(shortcut_for(&same,"browser").is_none());
        assert_eq!(shortcut_key(&links, &links[1]), "profile.b");
    }

    #[test]
    fn versioned_pins_keep_the_install_root_and_executable() {
        let aliases = unique_aliases([
            (r"c:\zalo\zalo.exe", "zalo"),
            (r"d:\chat\app-1.2.3\chat.exe", "old"),
        ]);
        assert_eq!(aliases[&install_key(r"c:\zalo\zalo-24.3.1\zalo.exe")], "zalo");
        assert_eq!(aliases[&install_key(r"d:\chat\app-2.0\chat.exe")], "old");
        for unrelated in [r"d:\zalo\zalo.exe", r"c:\zalo\other-1.2\zalo.exe",
            r"c:\zalo\zalo-test\zalo.exe", r"d:\chat\app-1.2\other.exe"] {
            assert!(!aliases.contains_key(&install_key(unrelated)));
        }
        assert!(unique_aliases([(r"d:\chat\app-1.0\chat.exe", "one"),
            (r"d:\chat\chat.exe", "two")]).is_empty());
    }

    #[test]
    fn explorer_pin_matches_the_system_path_without_shortcut_metadata() {
        let pin = "Microsoft.Windows.Explorer".to_string();
        let path = format!(r"{}\explorer.exe", windows_directory()).to_lowercase();
        let meta = HashMap::new();
        let aliases = pinned_aliases(std::slice::from_ref(&pin), &meta);
        assert_eq!(aliases.get(&path), Some(&pin));
        assert!(!aliases.contains_key(r"d:\other\explorer.exe"));
        assert!(pinned_aliases(&[], &meta).is_empty());
        let explicit = pinned_aliases(&[pin, path.clone()], &meta);
        assert_eq!(explicit.get(&path), Some(&path));
    }

    #[test]
    fn no_ambiguous_alias_or_reused_parent() {
        let aliases = unique_aliases([("browser","a"),("browser","b"),("steam","client")]);
        assert!(!aliases.contains_key("browser"));
        assert_eq!(aliases["steam"], "client");
        assert!(valid_steam_parent("steam.exe", 1, 2, 3, 3));
        assert!(!valid_steam_parent("steam.exe", 3, 2, 3, 3));
        assert!(!valid_steam_parent("steam.exe", 1, 2, 3, 4));
    }
}

#[test]
#[ignore = "requires an open Store app identified by PILUNE_TEST_APPID"]
fn local_store_frame() {
    use windows::Win32::UI::WindowsAndMessaging::FindWindowExW;
    use windows::core::w;
    let id = std::env::var("PILUNE_TEST_APPID").unwrap();
    let _com = ComGuard::init();
    let mut prev = None;
    // SAFETY: Only reading window attributes for the selected application.
    let h = unsafe {
        loop {
            let frame = FindWindowExW(None, prev, w!("ApplicationFrameWindow"), None).expect("no matching frame");
            prev = Some(frame);
            if window_aumid(frame).as_deref() == Some(&id) && !read_window_title(frame).is_empty() && current_desktop(frame) {
                break frame;
            }
        }
    };
    let mut cloak = 0u32;
    // SAFETY: DWM writes one DWORD and IsIconic only queries window state.
    unsafe {
        DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloak).cast(), 4).unwrap();
        eprintln!("cloak={cloak} iconic={} live={}", IsIconic(h).as_bool(), suspended_frame(h));
    }
    let states = app_window_states(&[]);
    let (_, minimized) = states.iter().find(|(hwnd, _)| *hwnd == h).expect("missing Store window");
    if cloak == DWM_CLOAKED_SHELL {
        assert!(*minimized);
    }
    if std::env::var("PILUNE_TEST_RESTORE").as_deref() == Ok("1") {
        activate(h.0 as isize);
        for _ in 0..100 {
            // SAFETY: Only query the foreground window.
            if unsafe { GetForegroundWindow() == h && !IsIconic(h).as_bool() }
                && app_window_states(&[]).contains(&(h, false))
            {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("window did not return to foreground");
    }
}
