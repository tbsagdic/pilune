//! Mọi app cài trên máy: danh sách, icon, app ghim của Start gốc, và các việc trong menu bấm phải.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::fs::{self, File};
use std::io::{self, Write};
use std::mem::size_of;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Once, Weak};
use std::time::{SystemTime, UNIX_EPOCH};

use pilune_core::data::{Bitmap, Installed, Pic, Unix};
use pilune_core::msg::{Emit, Event, Verb};
use windows::Win32::Foundation::{
    ERROR_CANCELLED, E_INVALIDARG, HANDLE, HWND, LPARAM, LRESULT, PROPERTYKEY, SIZE, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::Graphics::Gdi::{DeleteObject, HBITMAP, HGDIOBJ};
use windows::Win32::Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_Link_TargetParsingPath};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CREATE_NO_WINDOW, WaitForSingleObject};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    BHID_EnumItems, ExtractIconExW, FOLDERID_AppsFolder, FOLDERID_LocalAppData, IEnumShellItems,
    ILFree, IShellItem, IShellItem2, IShellItemImageFactory, KF_FLAG_DEFAULT, SEE_MASK_FLAG_NO_UI,
    SEE_MASK_IDLIST, SHCNE_CREATE, SHCNE_DELETE, SHCNE_MKDIR, SHCNE_RENAMEFOLDER, SHCNE_RENAMEITEM,
    SHCNE_RMDIR, SHCNE_UPDATEDIR, SHCNE_UPDATEITEM, SHCNRF_InterruptLevel, SHCNRF_NewDelivery,
    SHCNRF_ShellLevel, SHChangeNotification_Lock, SHChangeNotification_Unlock,
    SHChangeNotifyDeregister, SHChangeNotifyEntry, SHChangeNotifyRegister,
    SHCreateItemFromParsingName, SHGetKnownFolderIDList, SHGetKnownFolderItem,
    SHGetKnownFolderPath, SHOpenFolderAndSelectItems, SHParseDisplayName, SHELLEXECUTEINFOW,
    SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY, SIIGBF_ICONONLY, SIIGBF_RESIZETOFIT,
    SIIGBF_SCALEUP, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, IsWindow, KillTimer, RegisterClassExW,
    SW_SHOWNORMAL, SetTimer, WM_APP, WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_POPUP,
};
use windows::core::{BOOL, GUID, Interface, PCWSTR, Result, w};

use crate::apps;
use crate::icons::{self, ComGuard, encode_wide_nul, ensure_worker_com, looks_like_path};
use crate::worker::Worker;

/// `System.AppUserModel.PackageFullName` (`PSGetPropertyKeyFromName`), chứa số phiên bản của app Store/MSIX.
const PKEY_APPUSERMODEL_PACKAGEFULLNAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
    pid: 21,
};

const ICON_MAGIC: &[u8; 8] = b"PILICO01";
const ICON_HEADER_LEN: usize = 24;
const MAX_ICON_SIDE: u32 = 4096;
const MAX_ID_BYTES: usize = 4096;
const USER_FOLDERS: [&str; 3] = ["LOCALAPPDATA", "APPDATA", "USERPROFILE"];

const CATALOG_HOST_CLASS: PCWSTR = w!("Pilune.Catalog.Watch");
const WM_APPS_CHANGED: u32 = WM_APP + 10;
const TIMER_RESCAN: usize = 1;
const RESCAN_DEBOUNCE_MS: u32 = 2_000;
const START_LAYOUT_TIMEOUT_MS: u32 = 10_000;

static REGISTER_WATCH_CLASS: Once = Once::new();
static TMP_SEQ: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static WATCH_BY_HWND: RefCell<Vec<(isize, Weak<Shared>)>> = const { RefCell::new(Vec::new()) };
}

struct OwnedPidl(*mut ITEMIDLIST);

impl Drop for OwnedPidl {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: PIDL do Shell cấp phát và thuộc sở hữu duy nhất của OwnedPidl.
            unsafe { ILFree(Some(self.0)) };
        }
    }
}

struct OwnedBitmap(HBITMAP);

impl Drop for OwnedBitmap {
    fn drop(&mut self) {
        if !self.0.0.is_null() {
            // SAFETY: HBITMAP do IShellItemImageFactory::GetImage cấp phát riêng cho người gọi.
            unsafe {
                let _ = DeleteObject(HGDIOBJ(self.0.0));
            }
        }
    }
}

struct TempFileGuard(PathBuf);

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Dữ liệu nhỏ của một app đã quét (không giữ ảnh trong bộ nhớ).
struct ScannedApp {
    installed: Installed,
    raw_aumid: String,
    target_path: Option<String>,
    stamp: u64,
}

#[derive(Default)]
struct CatalogMeta {
    apps: Option<Vec<Installed>>,
    /// `id -> (raw_aumid khi khác id, stamp phiên bản)`. Không giữ bất kỳ bitmap nào.
    info: HashMap<String, (Option<String>, u64)>,
}

struct Shared {
    worker: Worker,
    dir: PathBuf,
    emit: Emit,
    alive: AtomicBool,
    scan_in_flight: AtomicBool,
    rescan_again: AtomicBool,
    io_lock: Mutex<()>,
    meta: Mutex<CatalogMeta>,
}

impl Shared {
    fn schedule_scan(self: &Arc<Self>, from_change: bool) {
        if !self.alive.load(Ordering::Acquire) {
            return;
        }
        if self.scan_in_flight.swap(true, Ordering::AcqRel) {
            self.rescan_again.store(true, Ordering::Release);
            return;
        }
        let shared = Arc::clone(self);
        self.worker.slow(move || {
            let mut change_notify = from_change;
            loop {
                shared.rescan_again.store(false, Ordering::Release);
                run_scan(&shared, change_notify);
                if !shared.alive.load(Ordering::Acquire)
                    || !shared.rescan_again.swap(false, Ordering::AcqRel)
                {
                    shared.scan_in_flight.store(false, Ordering::Release);
                    // Kiểm tra lại một lần sau khi hạ cờ để không lọt yêu cầu xen vào giữa chừng.
                    if shared.alive.load(Ordering::Acquire)
                        && shared.rescan_again.swap(false, Ordering::AcqRel)
                        && !shared.scan_in_flight.swap(true, Ordering::AcqRel)
                    {
                        change_notify = true;
                        continue;
                    }
                    break;
                }
                change_notify = true;
            }
        });
    }
}

pub struct Catalog {
    shared: Arc<Shared>,
    watch_hwnd: HWND,
    notify_ids: Vec<u32>,
    /// Báo khi Windows ghi tên một app chạy thẳng vừa mở lần đầu.
    _loose: Option<crate::status::RegWatch>,
}

impl Catalog {
    /// Đọc trước ở luồng nền trong lúc giao diện khởi tạo.
    pub fn cached(dir: &Path) -> Option<Vec<Installed>> {
        load_apps(&dir.join("apps.json")).filter(|list| !list.is_empty())
    }

    /// Gửi ngay danh sách đã nhớ trong `dir\apps.json`, rồi đọc lại ở luồng nền. Sau đó chỉ đọc lại khi Windows báo
    /// có app cài thêm hoặc gỡ đi.
    pub fn start(worker: &Worker, dir: PathBuf, cached: Option<Vec<Installed>>, emit: Emit) -> Self {
        if let Some(list) = cached.clone() {
            emit(Event::Installed(list));
        }

        let shared = Arc::new(Shared {
            worker: worker.clone(),
            dir,
            emit,
            alive: AtomicBool::new(true),
            scan_in_flight: AtomicBool::new(false),
            rescan_again: AtomicBool::new(false),
            io_lock: Mutex::new(()),
            meta: Mutex::new(CatalogMeta {
                apps: cached,
                info: HashMap::new(),
            }),
        });

        let (watch_hwnd, notify_ids) = register_apps_watcher(&shared);
        shared.schedule_scan(false);
        let again = Arc::clone(&shared);
        let loose = crate::status::RegWatch::start(
            windows::Win32::System::Registry::HKEY_CURRENT_USER,
            MUI_CACHE,
            false,
            Arc::default(),
            move || again.schedule_scan(false),
        );

        Self {
            _loose: loose,
            shared,
            watch_hwnd,
            notify_ids,
        }
    }

    /// Nạp icon vuông cạnh `px` của các app này, trả về bằng `Event::Icons`.
    pub fn icons(&self, ids: Vec<String>, px: u32) {
        if ids.is_empty() || px == 0 || px > MAX_ICON_SIDE {
            return;
        }
        let shared = Arc::clone(&self.shared);
        self.shared.worker.run(move || {
            load_or_extract_icons(&shared, ids, px);
        });
    }
}

impl Drop for Catalog {
    fn drop(&mut self) {
        self.shared.alive.store(false, Ordering::Release);
        for notify_id in self.notify_ids.drain(..) {
            if notify_id != 0 {
                // SAFETY: `notify_id` là mã đăng ký hợp lệ từ `SHChangeNotifyRegister`.
                unsafe {
                    let _ = SHChangeNotifyDeregister(notify_id);
                }
            }
        }
        let hwnd = self.watch_hwnd;
        self.watch_hwnd = HWND::default();
        if !hwnd.0.is_null() {
            let key = hwnd.0 as isize;
            WATCH_BY_HWND.with(|slot| slot.borrow_mut().retain(|(k, _)| *k != key));
            // SAFETY: watch_hwnd do luồng tạo Catalog tạo và sở hữu.
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_RESCAN);
                if IsWindow(Some(hwnd)).as_bool() {
                    let _ = DestroyWindow(hwnd);
                }
            }
        }
    }
}

/// App ghim trong Start của Windows, chỉ dùng ở lần chạy đầu.
pub fn start_pins() -> Vec<String> {
    let Some(json) = export_start_layout_json() else {
        return vec![];
    };
    let detailed = scan_apps_detailed();
    if detailed.is_empty() {
        return vec![];
    }
    let catalog: Vec<Installed> = detailed.iter().map(|s| s.installed.clone()).collect();
    let target_to_id: HashMap<String, String> = detailed
        .iter()
        .filter_map(|s| Some((s.target_path.as_ref()?.to_lowercase(), s.installed.id.clone())))
        .collect();
    let _com = ComGuard::init();
    parse_start_layout_with(&json, &catalog, &target_to_id, |raw| {
        let expanded = apps::expand_env_vars(raw);
        let path = Path::new(&expanded);
        path.is_file()
            .then(|| apps::resolve_lnk_to_app_id(path))
            .flatten()
    })
}

mod uninstall;

pub fn verb(id: &str, verb: Verb, name: &str) -> Result<()> {
    let id = id.trim();
    if id.is_empty() {
        return Err(E_INVALIDARG.into());
    }
    let _com = ComGuard::init();
    if let Some(appid) = crate::steam::app_id(id) {
        return match verb {
            Verb::Admin => crate::steam::launch(appid).map_err(|_| E_INVALIDARG.into()),
            Verb::Location => match location_target(id) {
                Some(path) => open_and_select(&path),
                None => shell_exec_file(w!("open"), "explorer.exe", None, Some("shell:AppsFolder")),
            },
            Verb::Uninstall => shell_exec_file(w!("open"), &format!("steam://uninstall/{appid}"), None, None),
        };
    }
    match verb {
        Verb::Admin => run_as_admin(id),
        Verb::Location => match location_target(id) {
            Some(path) => open_and_select(&path),
            None => shell_exec_file(w!("open"), "explorer.exe", None, Some("shell:AppsFolder")),
        },
        Verb::Uninstall => uninstall::open(id, name),
    }
}

/// Mở trang cài đặt hoặc công cụ Windows từ bảng hằng [`pilune_core::windows_pages::PAGES`].
pub fn open_windows_page(idx: usize) -> Result<()> {
    let page = pilune_core::windows_pages::get(idx).ok_or(E_INVALIDARG)?;
    if !page.available_on(crate::widgets::windows_build()) {
        return Err(E_INVALIDARG.into());
    }
    let _com = ComGuard::init();
    shell_exec_file(w!("open"), page.target, None, page.args)
}

// ---- Theo dõi thay đổi trên shell:AppsFolder và thư mục steamapps ----

fn register_apps_watcher(shared: &Arc<Shared>) -> (HWND, Vec<u32>) {
    let _com = ComGuard::init();
    let hwnd = create_watch_window();
    if hwnd.0.is_null() {
        return (HWND::default(), Vec::new());
    }

    // SAFETY: Lấy PIDL của FOLDERID_AppsFolder, OwnedPidl giải phóng sau khi SHChangeNotifyRegister sao chép xong.
    let pidl = match unsafe {
        SHGetKnownFolderIDList(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT.0 as u32, None)
    } {
        Ok(raw) if !raw.is_null() => OwnedPidl(raw),
        _ => {
            let mut raw: *mut ITEMIDLIST = std::ptr::null_mut();
            let wide = encode_wide_nul("shell:AppsFolder");
            // SAFETY: wide kết thúc bằng NUL; PIDL được OwnedPidl giải phóng.
            match unsafe { SHParseDisplayName(PCWSTR(wide.as_ptr()), None, &mut raw, 0, None) } {
                Ok(()) if !raw.is_null() => OwnedPidl(raw),
                _ => {
                    // SAFETY: Hủy cửa sổ vừa tạo vì không lấy được PIDL để đăng ký.
                    unsafe {
                        let _ = DestroyWindow(hwnd);
                    }
                    return (HWND::default(), Vec::new());
                }
            }
        }
    };

    let entry = SHChangeNotifyEntry {
        pidl: pidl.0,
        fRecursive: BOOL(1),
    };
    let events = (SHCNE_CREATE
        | SHCNE_DELETE
        | SHCNE_RENAMEITEM
        | SHCNE_UPDATEITEM
        | SHCNE_UPDATEDIR
        | SHCNE_MKDIR
        | SHCNE_RMDIR
        | SHCNE_RENAMEFOLDER)
        .0 as i32;
    let sources = SHCNRF_InterruptLevel | SHCNRF_ShellLevel | SHCNRF_NewDelivery;

    // SAFETY: hwnd thuộc luồng hiện tại; entry và pidl sống suốt lời gọi SHChangeNotifyRegister.
    let reg = unsafe { SHChangeNotifyRegister(hwnd, sources, events, WM_APPS_CHANGED, 1, &entry) };
    if reg == 0 {
        // SAFETY: Đăng ký thất bại thì hủy cửa sổ ẩn để không rò tài nguyên.
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
        return (HWND::default(), Vec::new());
    }

    let mut regs = vec![reg];
    // Theo dõi thêm các thư mục `steamapps` nếu máy có cài Steam; không có Steam thì không đăng ký gì.
    if let Some(steam_root) = crate::steam::steam_path() {
        for dir in crate::steam::library_steamapps_dirs(&steam_root) {
            let wide = encode_wide_nul(&dir.to_string_lossy());
            let mut raw: *mut ITEMIDLIST = std::ptr::null_mut();
            // SAFETY: `wide` kết thúc bằng NUL; PIDL do `OwnedPidl` giải phóng sau khi `SHChangeNotifyRegister` sao chép.
            if unsafe { SHParseDisplayName(PCWSTR(wide.as_ptr()), None, &mut raw, 0, None) }.is_ok()
                && !raw.is_null()
            {
                let dir_pidl = OwnedPidl(raw);
                let dir_entry = SHChangeNotifyEntry {
                    pidl: dir_pidl.0,
                    fRecursive: BOOL(0),
                };
                // SAFETY: `hwnd` thuộc luồng hiện tại; `dir_entry` và `dir_pidl` sống suốt lời gọi.
                let dir_reg = unsafe {
                    SHChangeNotifyRegister(hwnd, sources, events, WM_APPS_CHANGED, 1, &dir_entry)
                };
                if dir_reg != 0 {
                    regs.push(dir_reg);
                }
            }
        }
    }

    WATCH_BY_HWND.with(|slot| {
        slot.borrow_mut()
            .push((hwnd.0 as isize, Arc::downgrade(shared)));
    });
    (hwnd, regs)
}

fn create_watch_window() -> HWND {
    // SAFETY: Đăng ký lớp cửa sổ ẩn chỉ dùng để nhận SHChangeNotify và WM_TIMER gộp 2 giây.
    unsafe {
        let Ok(inst) = GetModuleHandleW(None) else {
            return HWND::default();
        };
        REGISTER_WATCH_CLASS.call_once(|| {
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(watch_wnd_proc),
                hInstance: inst.into(),
                lpszClassName: CATALOG_HOST_CLASS,
                ..Default::default()
            };
            RegisterClassExW(&wc);
        });
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            CATALOG_HOST_CLASS,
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

unsafe extern "system" fn watch_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_APPS_CHANGED {
        // SAFETY: Giải phóng bộ nhớ thông báo SHCNRF_NewDelivery do Shell gửi tới.
        unsafe {
            let lock = SHChangeNotification_Lock(
                HANDLE(wparam.0 as *mut c_void),
                lparam.0 as u32,
                None,
                None,
            );
            if !lock.0.is_null() {
                let _ = SHChangeNotification_Unlock(lock);
            }
            // Đặt lại bộ hẹn giờ 2 giây để gộp mọi thông báo dồn dập khi cài hoặc cập nhật app.
            let _ = SetTimer(Some(hwnd), TIMER_RESCAN, RESCAN_DEBOUNCE_MS, None);
        }
        return LRESULT(0);
    }
    if msg == WM_TIMER && wparam.0 == TIMER_RESCAN {
        // SAFETY: Hủy bộ hẹn giờ một lần để không đánh thức khi rảnh.
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_RESCAN);
        }
        let shared = WATCH_BY_HWND.with(|slot| {
            let key = hwnd.0 as isize;
            slot.borrow()
                .iter()
                .find(|(k, _)| *k == key)
                .and_then(|(_, w)| w.upgrade())
        });
        if let Some(shared) = shared {
            shared.schedule_scan(true);
        }
        return LRESULT(0);
    }
    // SAFETY: Chuyển tiếp mọi thông điệp khác cho DefWindowProcW.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

// ---- Quét shell:AppsFolder và đối chiếu danh sách ----

fn run_scan(shared: &Shared, from_change: bool) {
    if !shared.alive.load(Ordering::Acquire) {
        return;
    }
    let scanned = scan_apps_detailed();
    if scanned.is_empty() || !shared.alive.load(Ordering::Acquire) {
        return;
    }
    let now = unix_now();
    let apps_path = shared.dir.join("apps.json");

    let new_info: HashMap<String, (Option<String>, u64)> = scanned
        .iter()
        .map(|s| {
            let raw = (s.raw_aumid != s.installed.id).then(|| s.raw_aumid.clone());
            (s.installed.id.clone(), (raw, s.stamp))
        })
        .collect();
    let scanned_installed: Vec<Installed> = scanned.into_iter().map(|s| s.installed).collect();

    let (merged, list_changed, icons_refreshed) = {
        let _io = shared.io_lock.lock().unwrap();
        let previous = {
            let meta = shared.meta.lock().unwrap();
            meta.apps.clone()
        }
        .or_else(|| load_apps(&apps_path));

        let merged = merge_installed(previous.as_deref(), scanned_installed, now);
        let list_changed = previous.as_deref() != Some(merged.as_slice());

        if list_changed || !apps_path.exists() {
            let _ = save_apps(&apps_path, &merged);
        }

        let icons_refreshed = refresh_icon_caches(&shared.dir, &new_info, from_change);

        let mut meta = shared.meta.lock().unwrap();
        meta.apps = Some(merged.clone());
        meta.info = new_info;
        (merged, list_changed, icons_refreshed)
    };

    if shared.alive.load(Ordering::Acquire) && (list_changed || icons_refreshed || from_change) {
        (shared.emit)(Event::Installed(merged));
    }
}

#[cfg(test)]
fn scan_apps() -> Vec<Installed> {
    scan_apps_detailed()
        .into_iter()
        .map(|s| s.installed)
        .collect()
}

/// Mã trong Start của app có đúng tên này. Quét lại mọi app nên chỉ gọi khi không còn cách khác.
pub(crate) fn id_by_name(name: &str) -> Option<String> {
    let app = scan_apps_detailed().into_iter().find(|a| a.installed.name.eq_ignore_ascii_case(name))?;
    Some(app.installed.id)
}

fn scan_apps_detailed() -> Vec<ScannedApp> {
    let _com = ComGuard::init();
    let aliases = windows_apps_exe_aliases();

    // SAFETY: COM đã khởi tạo; mở FOLDERID_AppsFolder chỉ đọc và lấy bộ liệt kê con.
    let enumerator: IEnumShellItems = unsafe {
        let folder: IShellItem =
            match SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) {
                Ok(item) => item,
                Err(_) => {
                    let Ok(item) = SHCreateItemFromParsingName(w!("shell:AppsFolder"), None) else {
                        return Vec::new();
                    };
                    item
                }
            };
        let Ok(e) = folder.BindToHandler(None, &BHID_EnumItems) else {
            return Vec::new();
        };
        e
    };

    let mut out: Vec<ScannedApp> = Vec::new();
    let mut index_by_id: HashMap<String, usize> = HashMap::new();
    let mut batch: [Option<IShellItem>; 32] = std::array::from_fn(|_| None);

    loop {
        let mut fetched = 0u32;
        // SAFETY: enumerator hợp lệ trên luồng COM hiện tại; batch được làm sạch sau mỗi vòng.
        let res = unsafe { enumerator.Next(&mut batch, Some(&mut fetched)) };
        if res.is_err() || fetched == 0 {
            break;
        }
        for slot in batch.iter_mut().take(fetched as usize) {
            let Some(item) = slot.take() else {
                continue;
            };
            let Ok(item2) = item.cast::<IShellItem2>() else {
                continue;
            };
            let Some(scanned) = inspect_apps_folder_item(&item2, &aliases) else {
                continue;
            };
            if let Some(&idx) = index_by_id.get(&scanned.installed.id) {
                if out[idx].installed.exe.is_empty() && !scanned.installed.exe.is_empty() {
                    out[idx].installed.exe = scanned.installed.exe;
                }
                continue;
            }
            index_by_id.insert(scanned.installed.id.clone(), out.len());
            out.push(scanned);
        }
    }

    if let Some(steam_root) = crate::steam::steam_path() {
        let existing: Vec<(String, Option<String>)> = out
            .iter()
            .map(|s| {
                let target = s
                    .target_path
                    .clone()
                    .or_else(|| looks_like_fs_path(&s.installed.id).then(|| s.installed.id.clone()));
                (s.installed.name.clone(), target)
            })
            .collect();
        for game in crate::steam::scan_games(&steam_root) {
            if crate::steam::is_duplicate_of_start_app(&game, &existing) {
                continue;
            }
            let id = format!("{}{}", crate::steam::PREFIX, game.appid);
            if index_by_id.contains_key(&id) {
                continue;
            }
            let stamp = crate::steam::icon_stamp(&steam_root, &game);
            let target_path = game.install_dir.map(|p| p.to_string_lossy().into_owned());
            index_by_id.insert(id.clone(), out.len());
            out.push(ScannedApp {
                installed: Installed {
                    id: id.clone(),
                    name: game.name,
                    exe: String::new(),
                    since: None,
                    loose: false,
                },
                raw_aumid: id,
                target_path,
                stamp,
            });
        }
    }

    add_loose_apps(&mut out);

    out.sort_by(|a, b| {
        a.installed
            .name
            .to_lowercase()
            .cmp(&b.installed.name.to_lowercase())
            .then_with(|| a.installed.id.cmp(&b.installed.id))
    });
    out
}

/// Nơi Windows ghi tên mọi file chạy từng mở. App không cài đặt như UniKey chỉ có ở đây.
const MUI_CACHE: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\MuiCache";

/// Thêm các app chạy thẳng đã từng mở mà Start của Windows không có.
fn add_loose_apps(out: &mut Vec<ScannedApp>) {
    // Thư mục của app đã có: file chạy phụ nằm trong đó không phải app riêng.
    let known: Vec<String> = out
        .iter()
        .filter_map(|s| {
            let path = s.target_path.as_deref().or_else(|| looks_like_fs_path(&s.installed.id).then_some(&s.installed.id))?;
            let path = Path::new(path);
            let dir = if path.extension().is_some() { path.parent()? } else { path };
            // Bỏ gốc ổ đĩa, không thì cả ổ bị coi là của một app.
            dir.parent()?;
            Some(format!("{}\\", dir.to_string_lossy().trim_end_matches('\\').to_lowercase()))
        })
        .collect();
    let mut newest: HashMap<String, (std::time::SystemTime, ScannedApp)> = HashMap::new();
    for (value, name) in crate::taskmgr::startup::user_strings(MUI_CACHE) {
        let Some(path) = value.strip_suffix(".FriendlyAppName") else { continue };
        let id = path.to_lowercase();
        let name = name.trim();
        if !is_loose_app(&id, name) || known.iter().any(|dir| id.starts_with(dir.as_str())) {
            continue;
        }
        let Some(time) = fs::metadata(path).ok().filter(fs::Metadata::is_file).and_then(|m| m.modified().ok()) else { continue };
        let exe = Path::new(path).file_stem().unwrap_or_default().to_string_lossy().into_owned();
        // File không ghi mô tả thì Windows trả về chính tên file.
        let name = name.strip_suffix(".exe").unwrap_or(name).to_string();
        let app = ScannedApp {
            stamp: compute_app_stamp(&name, path, None, Some(path)),
            raw_aumid: path.into(),
            target_path: Some(path.into()),
            installed: Installed { id, name: name.clone(), exe, since: None, loose: true },
        };
        // Tải nhiều bản của cùng một app thì chỉ giữ bản mới nhất.
        match newest.entry(name.to_lowercase()) {
            std::collections::hash_map::Entry::Occupied(mut e) if e.get().0 < time => {
                e.insert((time, app));
            }
            std::collections::hash_map::Entry::Occupied(_) => {}
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert((time, app));
            }
        }
    }
    out.extend(newest.into_values().map(|(_, app)| app));
}

/// `path` viết thường. Loại file của Windows, app đã cài, bản dựng khi lập trình và file cài đặt.
fn is_loose_app(path: &str, name: &str) -> bool {
    const PLACES: [&str; 9] = [
        ":\\windows\\", ":\\program files\\", ":\\program files (x86)\\", ":\\programdata\\", "\\appdata\\",
        "\\target\\", "\\node_modules\\", "\\$recycle.bin\\", "\\temp\\",
    ];
    const WORDS: [&str; 7] = ["setup", "install", "unins", "update", "redist", "crash", "helper"];
    let file = path.rsplit('\\').next().unwrap_or(path);
    let name = name.to_lowercase();
    !name.is_empty()
        && path.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && path.as_bytes().get(1..3) == Some(b":\\")
        && !path[3..].contains([':', '/'])
        && !path[3..].split('\\').any(|s| matches!(s, "" | "." | ".."))
        && file.len() > 4 && file.ends_with(".exe")
        && !PLACES.iter().any(|p| path.contains(p))
        && !WORDS.iter().any(|w| file.contains(w) || name.contains(w))
}

fn inspect_apps_folder_item(
    item: &IShellItem2,
    aliases: &HashMap<String, String>,
) -> Option<ScannedApp> {
    // SAFETY: item là IShellItem2 hợp lệ trên luồng COM hiện tại; mọi PWSTR được giải phóng qua take_cotask_pwstr.
    let (name, raw_aumid, target, pkg_full_name) = unsafe {
        let name = item
            .GetDisplayName(SIGDN_NORMALDISPLAY)
            .ok()
            .and_then(apps::take_cotask_pwstr)?;
        let name = name.trim().to_string();
        if name.is_empty() {
            return None;
        }
        let raw_aumid = item
            .GetString(&PKEY_AppUserModel_ID)
            .ok()
            .and_then(apps::take_cotask_pwstr)
            .or_else(|| {
                let parsed = item
                    .GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING)
                    .ok()
                    .and_then(apps::take_cotask_pwstr)?;
                apps::strip_apps_folder_prefix(&parsed).map(str::to_string)
            })?;
        let target = item
            .GetString(&PKEY_Link_TargetParsingPath)
            .ok()
            .and_then(apps::take_cotask_pwstr);
        let pkg_full_name = item
            .GetString(&PKEY_APPUSERMODEL_PACKAGEFULLNAME)
            .ok()
            .and_then(apps::take_cotask_pwstr);
        (name, raw_aumid, target, pkg_full_name)
    };

    if !is_runnable_app(&raw_aumid, target.as_deref()) {
        return None;
    }

    let id = normalize_app_id(&raw_aumid, target.as_deref())?;
    let exe = extract_exe_hint(&id, target.as_deref(), aliases);
    let target_path = target.as_deref().filter(|t| looks_like_fs_path(t)).map(str::to_string);
    let stamp = compute_app_stamp(
        &name,
        &raw_aumid,
        pkg_full_name.as_deref(),
        target_path.as_deref().or_else(|| looks_like_fs_path(&id).then_some(id.as_str())),
    );

    Some(ScannedApp {
        installed: Installed {
            id,
            name,
            exe,
            since: None,
            loose: false,
        },
        raw_aumid,
        target_path,
        stamp,
    })
}

fn is_url_scheme(s: &str) -> bool {
    if s.contains("://") {
        return true;
    }
    let lower = s.to_ascii_lowercase();
    lower.starts_with("http:")
        || lower.starts_with("https:")
        || lower.starts_with("mailto:")
        || lower.starts_with("ftp:")
}

fn looks_like_fs_path(s: &str) -> bool {
    let b = s.as_bytes();
    (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/'))
        || s.starts_with(r"\\")
}

fn is_known_folder_aumid(s: &str) -> bool {
    s.starts_with('{') && s.contains(r"}\")
}

fn is_runnable_ext(path: &str) -> bool {
    let Some(ext) = Path::new(path).extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "exe"
            | "msc"
            | "bat"
            | "cmd"
            | "com"
            | "cpl"
            | "appref-ms"
            | "ps1"
            | "vbs"
            | "wsf"
            | "jar"
    )
}

fn is_runnable_app(raw_aumid: &str, target: Option<&str>) -> bool {
    if raw_aumid.is_empty() || is_url_scheme(raw_aumid) {
        return false;
    }
    if let Some(t) = target {
        if is_url_scheme(t) {
            return false;
        }
        // Shell CLSID (File Explorer, Control Panel, Run) hoặc mục gói UWP đích.
        if t.starts_with("::{") || (t.contains('!') && !looks_like_fs_path(t)) {
            return true;
        }
        // Không gọi `exists()` vì thư mục WindowsApps có thể chặn duyệt; chỉ loại thư mục thật và đuôi không chạy được.
        if fs::metadata(t).is_ok_and(|m| m.is_dir()) {
            return false;
        }
        return is_runnable_ext(t);
    }
    if is_known_folder_aumid(raw_aumid) || looks_like_fs_path(raw_aumid) {
        return is_runnable_ext(raw_aumid);
    }
    true
}

/// Đưa mã từ `shell:AppsFolder` về đúng quy ước của `AppEntry::id`: giữ nguyên AppUserModelID thật,
/// còn mã tự sinh `{GUID}\...` hoặc đường dẫn file thì đổi sang đường dẫn viết thường.
fn normalize_app_id(raw_aumid: &str, target: Option<&str>) -> Option<String> {
    if is_known_folder_aumid(raw_aumid) {
        let resolved = target
            .filter(|t| looks_like_fs_path(t))
            .map(str::to_string)
            .or_else(|| expand_known_folder_aumid(raw_aumid))?;
        return Some(resolved.to_lowercase());
    }
    if looks_like_fs_path(raw_aumid) {
        let resolved = target.filter(|t| looks_like_fs_path(t)).unwrap_or(raw_aumid);
        return Some(resolved.to_lowercase());
    }
    Some(raw_aumid.to_string())
}

fn expand_known_folder_aumid(raw: &str) -> Option<String> {
    let rest = raw.strip_prefix('{')?;
    let (guid_str, rel) = rest.split_once(r"}\")?;
    let guid = parse_guid(guid_str)?;
    // SAFETY: SHGetKnownFolderPath cấp chuỗi bằng CoTaskMem, giải phóng trong take_cotask_pwstr.
    let folder = unsafe { SHGetKnownFolderPath(&guid, KF_FLAG_DEFAULT, None) }
        .ok()
        .and_then(apps::take_cotask_pwstr)?;
    Some(format!("{}\\{}", folder.trim_end_matches('\\'), rel))
}

fn parse_guid(s: &str) -> Option<GUID> {
    let parts: Vec<&str> = s.split('-').collect();
    if parts.len() != 5 {
        return None;
    }
    let d1 = u32::from_str_radix(parts[0], 16).ok()?;
    let d2 = u16::from_str_radix(parts[1], 16).ok()?;
    let d3 = u16::from_str_radix(parts[2], 16).ok()?;
    if parts[3].len() != 4 || parts[4].len() != 12 {
        return None;
    }
    let mut d4 = [0u8; 8];
    d4[0] = u8::from_str_radix(&parts[3][0..2], 16).ok()?;
    d4[1] = u8::from_str_radix(&parts[3][2..4], 16).ok()?;
    for i in 0..6 {
        d4[2 + i] = u8::from_str_radix(&parts[4][i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(GUID::from_values(d1, d2, d3, d4))
}

/// Đọc các tên lệnh ngắn trong `%LOCALAPPDATA%\Microsoft\WindowsApps\<PackageFamilyName>\*.exe` (ví dụ `wt`, `notepad`).
fn windows_apps_exe_aliases() -> HashMap<String, String> {
    let mut map = HashMap::new();
    // SAFETY: Đọc thư mục LocalAppData chuẩn của Windows, giải phóng chuỗi bằng take_cotask_pwstr.
    let Some(local) = unsafe { SHGetKnownFolderPath(&FOLDERID_LocalAppData, KF_FLAG_DEFAULT, None) }
        .ok()
        .and_then(apps::take_cotask_pwstr)
    else {
        return map;
    };
    let root = PathBuf::from(local).join("Microsoft").join("WindowsApps");
    let Ok(entries) = fs::read_dir(root) else {
        return map;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(pfn) = entry.file_name().to_str().map(str::to_lowercase) else {
            continue;
        };
        let Ok(children) = fs::read_dir(&path) else {
            continue;
        };
        let mut stems: Vec<String> = children
            .flatten()
            .filter_map(|f| {
                let p = f.path();
                let ext = p.extension()?.to_str()?;
                if !ext.eq_ignore_ascii_case("exe") {
                    return None;
                }
                p.file_stem()?.to_str().map(str::to_lowercase)
            })
            .collect();
        stems.sort();
        stems.dedup();
        if !stems.is_empty() {
            map.insert(pfn, stems.join(" "));
        }
    }
    map
}

fn extract_exe_hint(id: &str, target: Option<&str>, aliases: &HashMap<String, String>) -> String {
    let stem_of_exe = |p: &str| {
        let path = Path::new(p);
        let ext = path.extension()?.to_str()?;
        if !ext.eq_ignore_ascii_case("exe") {
            return None;
        }
        path.file_stem()?.to_str().map(str::to_lowercase)
    };
    if let Some(stem) = target.and_then(stem_of_exe) {
        return stem;
    }
    if let Some(stem) = stem_of_exe(id) {
        return stem;
    }
    if let Some((pfn, _)) = id.split_once('!')
        && let Some(alias) = aliases.get(&pfn.to_lowercase())
    {
        return alias.clone();
    }
    String::new()
}

fn compute_app_stamp(
    name: &str,
    raw_aumid: &str,
    pkg_full_name: Option<&str>,
    file_path: Option<&str>,
) -> u64 {
    let mut buf = Vec::with_capacity(128);
    buf.extend_from_slice(name.as_bytes());
    buf.push(0);
    buf.extend_from_slice(raw_aumid.as_bytes());
    buf.push(0);
    if let Some(pfn) = pkg_full_name {
        buf.extend_from_slice(pfn.as_bytes());
    } else if let Some(path) = file_path
        && let Ok(meta) = fs::metadata(path)
    {
        buf.extend_from_slice(&meta.len().to_le_bytes());
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos() as u64);
        buf.extend_from_slice(&mtime.to_le_bytes());
    }
    hash_bytes(&buf)
}

/// So danh sách mới đọc với danh sách trước: lần đọc đầu (`previous` chưa có hoặc rỗng) để `since = None`,
/// các lần sau giữ nguyên `since` của app cũ và đặt `Some(now)` cho app mới xuất hiện.
fn merge_installed(
    previous: Option<&[Installed]>,
    mut scanned: Vec<Installed>,
    now: Unix,
) -> Vec<Installed> {
    let Some(prev) = previous.filter(|list| !list.is_empty()) else {
        for app in &mut scanned {
            app.since = None;
        }
        return scanned;
    };
    let old_since: HashMap<&str, Option<Unix>> =
        prev.iter().map(|a| (a.id.as_str(), a.since)).collect();
    for app in &mut scanned {
        app.since = match old_since.get(app.id.as_str()) {
            Some(&since) => since,
            None if app.loose => None,
            None => Some(now),
        };
    }
    scanned
}

// ---- Lưu và đọc `dir\apps.json` (ẩn đường dẫn thư mục người dùng) ----

fn portable_id(id: &str) -> String {
    USER_FOLDERS
        .iter()
        .find_map(|name| {
            let folder = std::env::var(name).ok()?.to_lowercase();
            let rest = id.strip_prefix(&folder)?;
            rest.starts_with('\\').then(|| format!("%{name}%{rest}"))
        })
        .unwrap_or_else(|| id.into())
}

fn local_id(id: &str) -> String {
    USER_FOLDERS
        .iter()
        .find_map(|name| {
            let rest = id.strip_prefix(&format!("%{name}%"))?;
            Some(std::env::var(name).ok()?.to_lowercase() + rest)
        })
        .unwrap_or_else(|| id.into())
}

fn save_apps(path: &Path, apps: &[Installed]) -> io::Result<()> {
    let portable: Vec<Installed> = apps
        .iter()
        .map(|a| Installed {
            id: portable_id(&a.id),
            name: a.name.clone(),
            exe: a.exe.clone(),
            since: a.since,
loose: a.loose,
        })
        .collect();
    let bytes = serde_json::to_vec(&portable).map_err(io::Error::other)?;
    write_atomic(path, &bytes)
}

fn load_apps(path: &Path) -> Option<Vec<Installed>> {
    let bytes = fs::read(path).ok()?;
    let mut apps: Vec<Installed> = serde_json::from_slice(&bytes).ok()?;
    for app in &mut apps {
        app.id = local_id(&app.id);
    }
    Some(apps)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_added_extension(format!("{}.{seq}.tmp", std::process::id()));
    let mut file = File::create_new(&tmp)?;
    let res = (|| {
        file.write_all(bytes)?;
        file.flush()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

// ---- Icon: `IShellItemImageFactory` và file `dir\icons-<px>.bin` ----

#[derive(Clone, Debug)]
struct CachedIcon {
    id: String,
    stamp: u64,
    pic: Pic,
}

fn icon_cache_path(dir: &Path, px: u32) -> PathBuf {
    dir.join(format!("icons-{px}.bin"))
}

fn hash_bytes(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let (chunks, rest) = bytes.as_chunks::<8>();
    for chunk in chunks {
        h ^= u64::from_le_bytes(*chunk);
        h = h.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        h ^= h >> 33;
    }
    for &b in rest {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn save_icon_cache(path: &Path, px: u32, entries: &[CachedIcon]) -> io::Result<()> {
    if px == 0 || px > MAX_ICON_SIDE {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "kích thước icon không hợp lệ"));
    }
    let expected_px_len = (px as usize)
        .checked_mul(px as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "tràn kích thước ảnh"))?;

    let mut valid_count = 0u32;
    let mut payload = Vec::with_capacity(entries.len() * (expected_px_len + 64));
    let mut seen = HashSet::with_capacity(entries.len());

    for entry in entries {
        if entry.pic.0.w != px
            || entry.pic.0.h != px
            || entry.pic.0.px.len() != expected_px_len
            || !seen.insert(entry.id.as_str())
        {
            continue;
        }
        let pid = portable_id(&entry.id);
        let id_bytes = pid.as_bytes();
        if id_bytes.is_empty() || id_bytes.len() > MAX_ID_BYTES {
            continue;
        }
        payload.extend_from_slice(&(id_bytes.len() as u32).to_le_bytes());
        payload.extend_from_slice(id_bytes);
        payload.extend_from_slice(&entry.stamp.to_le_bytes());
        payload.extend_from_slice(&entry.pic.0.w.to_le_bytes());
        payload.extend_from_slice(&entry.pic.0.h.to_le_bytes());
        payload.extend_from_slice(&entry.pic.0.px);
        valid_count += 1;
    }

    let checksum = hash_bytes(&payload);
    let mut out = Vec::with_capacity(ICON_HEADER_LEN + payload.len());
    out.extend_from_slice(ICON_MAGIC);
    out.extend_from_slice(&px.to_le_bytes());
    out.extend_from_slice(&valid_count.to_le_bytes());
    out.extend_from_slice(&checksum.to_le_bytes());
    out.extend_from_slice(&payload);
    write_atomic(path, &out)
}

fn load_icon_cache(
    path: &Path,
    px: u32,
    wanted: Option<&HashSet<&str>>,
) -> Option<Vec<CachedIcon>> {
    if px == 0 || px > MAX_ICON_SIDE {
        return None;
    }
    let data = fs::read(path).ok()?;
    if data.len() < ICON_HEADER_LEN || &data[0..8] != ICON_MAGIC {
        return None;
    }
    let file_px = u32::from_le_bytes(data[8..12].try_into().ok()?);
    let count = u32::from_le_bytes(data[12..16].try_into().ok()?) as usize;
    let stored_hash = u64::from_le_bytes(data[16..24].try_into().ok()?);
    if file_px != px {
        return None;
    }
    let payload = &data[ICON_HEADER_LEN..];
    if hash_bytes(payload) != stored_hash {
        return None;
    }

    let expected_px_len = (px as usize).checked_mul(px as usize)?.checked_mul(4)?;
    let mut out = Vec::with_capacity(wanted.map_or(count, |w| w.len().min(count)));
    let mut seen = HashSet::with_capacity(count);
    let mut pos = 0usize;

    for _ in 0..count {
        let id_len = read_u32(payload, &mut pos)? as usize;
        if id_len == 0 || id_len > MAX_ID_BYTES || pos + id_len > payload.len() {
            return None;
        }
        let raw_id = std::str::from_utf8(&payload[pos..pos + id_len]).ok()?;
        pos += id_len;

        let stamp = read_u64(payload, &mut pos)?;
        let w = read_u32(payload, &mut pos)?;
        let h = read_u32(payload, &mut pos)?;
        if w != px || h != px || pos + expected_px_len > payload.len() {
            return None;
        }
        let pixels = &payload[pos..pos + expected_px_len];
        pos += expected_px_len;

        let id = local_id(raw_id);
        if !seen.insert(id.clone()) {
            return None;
        }
        if wanted.is_none_or(|set| set.contains(id.as_str())) {
            out.push(CachedIcon {
                id,
                stamp,
                pic: Pic(Arc::new(Bitmap {
                    w,
                    h,
                    px: pixels.to_vec(),
                })),
            });
        }
    }

    if pos != payload.len() {
        return None;
    }
    Some(out)
}

fn read_u32(buf: &[u8], pos: &mut usize) -> Option<u32> {
    let end = pos.checked_add(4)?;
    let bytes: [u8; 4] = buf.get(*pos..end)?.try_into().ok()?;
    *pos = end;
    Some(u32::from_le_bytes(bytes))
}

fn read_u64(buf: &[u8], pos: &mut usize) -> Option<u64> {
    let end = pos.checked_add(8)?;
    let bytes: [u8; 8] = buf.get(*pos..end)?.try_into().ok()?;
    *pos = end;
    Some(u64::from_le_bytes(bytes))
}

fn load_or_extract_icons(shared: &Arc<Shared>, ids: Vec<String>, px: u32) {
    if !shared.alive.load(Ordering::Acquire) {
        return;
    }
    let mut unique = Vec::with_capacity(ids.len());
    let mut dedup = HashSet::with_capacity(ids.len());
    for id in ids {
        if !id.is_empty() && dedup.insert(id.clone()) {
            unique.push(id);
        }
    }
    if unique.is_empty() {
        return;
    }

    let cache_path = icon_cache_path(&shared.dir, px);
    let wanted: HashSet<&str> = unique.iter().map(String::as_str).collect();

    let (hits, missing) = {
        let _io = shared.io_lock.lock().unwrap();
        let meta = shared.meta.lock().unwrap();
        let mut hit_map: HashMap<String, Pic> = HashMap::new();
        if let Some(cached) = load_icon_cache(&cache_path, px, Some(&wanted)) {
            for entry in cached {
                let fresh = match meta.info.get(&entry.id) {
                    Some(&(_, cur_stamp)) => entry.stamp == cur_stamp,
                    None => true,
                };
                if fresh {
                    hit_map.insert(entry.id, entry.pic);
                }
            }
        }
        let mut hits = Vec::with_capacity(hit_map.len());
        let mut missing = Vec::new();
        for id in unique {
            if let Some(pic) = hit_map.remove(&id) {
                hits.push((id, pic));
            } else {
                let (raw_aumid, stamp) = meta
                    .info
                    .get(&id)
                    .cloned()
                    .unwrap_or((None, 0));
                missing.push((id, raw_aumid, stamp));
            }
        }
        (hits, missing)
    };

    if !hits.is_empty() && shared.alive.load(Ordering::Acquire) {
        (shared.emit)(Event::Icons(hits));
    }
    if missing.is_empty() || !shared.alive.load(Ordering::Acquire) {
        return;
    }

    let s = Arc::clone(shared);
    shared.worker.slow(move || {
        extract_and_cache_missing(&s, missing, px);
    });
}

fn extract_and_cache_missing(
    shared: &Shared,
    missing: Vec<(String, Option<String>, u64)>,
    px: u32,
) {
    ensure_worker_com();
    let cache_path = icon_cache_path(&shared.dir, px);
    let mut extracted = Vec::with_capacity(missing.len());
    let mut pending_emit: Vec<(String, Pic)> = Vec::new();
    let total = missing.len();

    for (idx, (id, raw_aumid, stamp)) in missing.into_iter().enumerate() {
        if !shared.alive.load(Ordering::Acquire) {
            return;
        }
        if let Some(pic) = extract_app_icon(&id, raw_aumid.as_deref(), px) {
            pending_emit.push((id.clone(), pic.clone()));
            extracted.push(CachedIcon { id, stamp, pic });
            // Khi nạp hàng trăm icon lần đầu, gửi theo từng đợt nhỏ để giao diện hiện dần;
            // đợt cuối gửi sau khi lưu file `icons-<px>.bin` xong.
            if pending_emit.len() >= 24 && idx + 1 < total && shared.alive.load(Ordering::Acquire) {
                (shared.emit)(Event::Icons(std::mem::take(&mut pending_emit)));
            }
        }
    }
    if extracted.is_empty() {
        return;
    }

    {
        let _io = shared.io_lock.lock().unwrap();
        let mut all = load_icon_cache(&cache_path, px, None).unwrap_or_default();
        let by_id: HashMap<String, usize> = all
            .iter()
            .enumerate()
            .map(|(i, e)| (e.id.clone(), i))
            .collect();
        for entry in extracted {
            if let Some(&idx) = by_id.get(&entry.id) {
                all[idx] = entry;
            } else {
                all.push(entry);
            }
        }
        let _ = save_icon_cache(&cache_path, px, &all);
    }

    if !pending_emit.is_empty() && shared.alive.load(Ordering::Acquire) {
        (shared.emit)(Event::Icons(pending_emit));
    }
}

/// Kiểm tra mọi file `dir\icons-<px>.bin`: bỏ app đã gỡ và nạp lại icon cho app vừa đổi bản.
fn refresh_icon_caches(
    dir: &Path,
    info: &HashMap<String, (Option<String>, u64)>,
    from_change: bool,
) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    let mut any_refreshed = false;
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        let Some(px) = parse_icon_cache_filename(&name) else {
            continue;
        };
        let Some(cached) = load_icon_cache(&path, px, None) else {
            let _ = fs::remove_file(&path);
            any_refreshed = true;
            continue;
        };

        let mut needs_write = false;
        let mut updated = Vec::with_capacity(cached.len());
        let mut com_ready = false;

        for item in cached {
            if item.id.starts_with("win:") {
                updated.push(item);
                continue;
            }
            let Some((raw_aumid, cur_stamp)) = info.get(&item.id) else {
                // App đã gỡ khỏi máy: bỏ khỏi file icon.
                needs_write = true;
                continue;
            };
            let stale = item.stamp != *cur_stamp || (from_change && *cur_stamp == 0);
            if !stale {
                updated.push(item);
                continue;
            }
            needs_write = true;
            if !com_ready {
                ensure_worker_com();
                com_ready = true;
            }
            if let Some(pic) = extract_app_icon(&item.id, raw_aumid.as_deref(), px) {
                updated.push(CachedIcon {
                    id: item.id,
                    stamp: *cur_stamp,
                    pic,
                });
            }
        }

        if needs_write {
            any_refreshed = true;
            if updated.is_empty() {
                let _ = fs::remove_file(&path);
            } else {
                let _ = save_icon_cache(&path, px, &updated);
            }
        }
    }
    any_refreshed
}

fn parse_icon_cache_filename(name: &str) -> Option<u32> {
    let inner = name.strip_prefix("icons-")?.strip_suffix(".bin")?;
    let px: u32 = inner.parse().ok()?;
    (px > 0 && px <= MAX_ICON_SIDE).then_some(px)
}

fn extract_app_icon(id: &str, raw_aumid: Option<&str>, px: u32) -> Option<Pic> {
    if id.is_empty() || px == 0 || px > MAX_ICON_SIDE {
        return None;
    }
    if id == pilune_core::windows_pages::SETTINGS_ICON_KEY {
        return extract_windows_settings_icon(px);
    }
    if let Some(page) = pilune_core::windows_pages::by_id(id) {
        let src = page.icon_source?;
        let path = resolve_system_tool_path(src)?;
        return shell_item_icon_exact(&path, px);
    }
    if let Some(appid) = crate::steam::app_id(id) {
        return crate::steam::steam_path().and_then(|root| crate::steam::load_icon(&root, appid, px));
    }
    if let Some(raw) = raw_aumid
        && let Some(pic) = shell_item_icon_exact(&format!("shell:AppsFolder\\{raw}"), px)
    {
        return Some(pic);
    }
    if looks_like_path(id) {
        if Path::new(id)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        {
            let wide = encode_wide_nul(id);
            // Không lấy hình mặc định chung của Windows khi file exe không nhúng icon nào.
            // SAFETY: wide kết thúc bằng NUL; chỉ đếm số icon nhúng.
            let embedded = unsafe { ExtractIconExW(PCWSTR(wide.as_ptr()), -1, None, None, 0) };
            if embedded == 0 {
                return None;
            }
        }
        shell_item_icon_exact(id, px)
    } else {
        shell_item_icon_exact(&format!("shell:AppsFolder\\{id}"), px)
    }
}

fn extract_windows_settings_icon(px: u32) -> Option<Pic> {
    const SETTINGS_AUMID: &str =
        "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel";
    shell_item_icon_exact(&format!("shell:AppsFolder\\{SETTINGS_AUMID}"), px)
}

fn resolve_system_tool_path(file: &str) -> Option<String> {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    for candidate in [Path::new(&root).join("System32").join(file), Path::new(&root).join(file)] {
        if candidate.is_file() {
            return Some(candidate.to_string_lossy().into_owned());
        }
    }
    None
}

fn shell_item_icon_exact(parsing_name: &str, px: u32) -> Option<Pic> {
    let wide = encode_wide_nul(parsing_name);
    // SAFETY: COM đã khởi tạo; wide kết thúc bằng NUL.
    let factory: IShellItemImageFactory =
        unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None) }.ok()?;
    let size = SIZE {
        cx: px as i32,
        cy: px as i32,
    };
    // Không dùng SIIGBF_ICONBACKGROUND để icon ứng dụng Store giữ nền trong suốt.
    // SAFETY: factory hợp lệ trên luồng COM hiện tại; HBITMAP trả về được OwnedBitmap giải phóng.
    let hbm = unsafe {
        factory
            .GetImage(size, SIIGBF_ICONONLY | SIIGBF_SCALEUP)
            .or_else(|_| factory.GetImage(size, SIIGBF_ICONONLY))
            .or_else(|_| factory.GetImage(size, SIIGBF_RESIZETOFIT | SIIGBF_SCALEUP))
            .or_else(|_| factory.GetImage(size, SIIGBF_RESIZETOFIT))
    }
    .ok()?;
    let owned = OwnedBitmap(hbm);
    let pic = icons::from_hbitmap(owned.0)?;
    if pic.0.w == px && pic.0.h == px {
        Some(pic)
    } else {
        Some(fit_square(&pic, px))
    }
}

/// Co hoặc đặt giữa ảnh BGRA nhân sẵn alpha vào khung vuông `px × px` nền trong suốt.
fn fit_square(src: &Pic, px: u32) -> Pic {
    let sw = src.0.w;
    let sh = src.0.h;
    let scale = (f64::from(px) / f64::from(sw)).min(f64::from(px) / f64::from(sh));
    let dw = ((f64::from(sw) * scale).round() as u32).clamp(1, px);
    let dh = ((f64::from(sh) * scale).round() as u32).clamp(1, px);
    let ox = (px - dw) / 2;
    let oy = (px - dh) / 2;

    let mut dst = vec![0u8; (px * px * 4) as usize];
    let src_px = &src.0.px;
    let sample = |x: u32, y: u32| -> [f64; 4] {
        let i = ((y * sw + x) * 4) as usize;
        [
            f64::from(src_px[i]),
            f64::from(src_px[i + 1]),
            f64::from(src_px[i + 2]),
            f64::from(src_px[i + 3]),
        ]
    };

    for y in 0..dh {
        let sy = ((f64::from(y) + 0.5) * f64::from(sh) / f64::from(dh) - 0.5)
            .clamp(0.0, f64::from(sh - 1));
        let y0 = sy.floor() as u32;
        let y1 = (y0 + 1).min(sh - 1);
        let fy = sy - f64::from(y0);

        for x in 0..dw {
            let sx = ((f64::from(x) + 0.5) * f64::from(sw) / f64::from(dw) - 0.5)
                .clamp(0.0, f64::from(sw - 1));
            let x0 = sx.floor() as u32;
            let x1 = (x0 + 1).min(sw - 1);
            let fx = sx - f64::from(x0);

            let c00 = sample(x0, y0);
            let c10 = sample(x1, y0);
            let c01 = sample(x0, y1);
            let c11 = sample(x1, y1);
            let di = (((oy + y) * px + (ox + x)) * 4) as usize;
            for k in 0..4 {
                let top = c00[k] * (1.0 - fx) + c10[k] * fx;
                let bot = c01[k] * (1.0 - fx) + c11[k] * fx;
                dst[di + k] = (top * (1.0 - fy) + bot * fy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    Pic(Arc::new(Bitmap {
        w: px,
        h: px,
        px: dst,
    }))
}

// ---- App ghim của Start gốc (`Export-StartLayout`) ----

fn export_start_layout_json() -> Option<String> {
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = std::env::temp_dir().join(format!(
        "pilune-start-layout-{}-{seq}.json",
        std::process::id()
    ));
    let _guard = TempFileGuard(tmp.clone());

    let mut child = Command::new("powershell.exe")
        .creation_flags(CREATE_NO_WINDOW.0)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            "Export-StartLayout -Path $env:PILUNE_START_LAYOUT -ErrorAction Stop",
        ])
        .env("PILUNE_START_LAYOUT", &tmp)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;

    // SAFETY: Handle của tiến trình con sống trong suốt thời gian chờ WaitForSingleObject.
    let wait = unsafe {
        WaitForSingleObject(
            HANDLE(child.as_raw_handle()),
            START_LAYOUT_TIMEOUT_MS,
        )
    };
    if wait != WAIT_OBJECT_0 {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    }
    let status = child.wait().ok()?;
    if !status.success() {
        return None;
    }
    fs::read_to_string(&tmp).ok()
}

#[cfg(test)]
fn parse_start_layout_json(text: &str, catalog: &[Installed]) -> Vec<String> {
    parse_start_layout_with(text, catalog, &HashMap::new(), |_| None)
}

fn parse_start_layout_with(
    text: &str,
    catalog: &[Installed],
    target_to_id: &HashMap<String, String>,
    resolve_link: impl Fn(&str) -> Option<String>,
) -> Vec<String> {
    let clean = text.strip_prefix('\u{feff}').unwrap_or(text);
    let Ok(val) = serde_json::from_str::<serde_json::Value>(clean) else {
        return Vec::new();
    };
    let Some(list) = val.get("pinnedList").and_then(|v| v.as_array()) else {
        return Vec::new();
    };

    let exact: HashSet<&str> = catalog.iter().map(|a| a.id.as_str()).collect();
    let lower: HashMap<String, &str> = catalog
        .iter()
        .map(|a| (a.id.to_lowercase(), a.id.as_str()))
        .collect();

    let match_catalog = |candidate: &str| -> Option<String> {
        if exact.contains(candidate) {
            return Some(candidate.to_string());
        }
        let low = candidate.to_lowercase();
        if let Some(&canonical) = lower.get(&low) {
            return Some(canonical.to_string());
        }
        if let Some(canonical) = target_to_id.get(&low)
            && exact.contains(canonical.as_str())
        {
            return Some(canonical.clone());
        }
        None
    };

    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for entry in list {
        let candidate = entry
            .get("packagedAppId")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .or_else(|| {
                let raw = entry.get("desktopAppId").and_then(|v| v.as_str())?;
                normalize_app_id(raw, None)
            })
            .or_else(|| {
                let lnk = entry.get("desktopAppLink").and_then(|v| v.as_str())?;
                resolve_link(lnk)
            });

        if let Some(cand) = candidate
            && let Some(id) = match_catalog(&cand)
            && seen.insert(id.clone())
        {
            out.push(id);
        }
    }
    out
}

// ---- Menu bấm phải (`verb`) ----

fn try_admin_link(first: &Result<()>) -> bool {
    first.as_ref().is_err_and(|e| e.code() != ERROR_CANCELLED.to_hresult())
}

fn run_as_admin(id: &str) -> Result<()> {
    if looks_like_path(id) {
        let dir = Path::new(id)
            .parent()
            .and_then(|p| p.to_str())
            .filter(|s| !s.is_empty());
        return shell_exec_file(w!("runas"), id, dir, None);
    }

    let first = shell_exec_apps_folder_pidl(w!("runas"), id);
    if !try_admin_link(&first) {
        return first;
    }
    if let Some(target) = apps::link_target(id)
        && Path::new(&target).exists()
    {
        let dir = Path::new(&target)
            .parent()
            .and_then(|p| p.to_str())
            .filter(|s| !s.is_empty());
        return shell_exec_file(w!("runas"), &target, dir, None);
    }
    first
}

fn location_target(id: &str) -> Option<PathBuf> {
    let id = id.trim();
    if id.is_empty() {
        return None;
    }
    if let Some(appid) = crate::steam::app_id(id) {
        return crate::steam::steam_path().and_then(|root| crate::steam::install_dir_for(&root, appid));
    }
    if looks_like_path(id) {
        let p = PathBuf::from(id);
        return p.exists().then_some(p);
    }
    let wide = encode_wide_nul(&format!("shell:AppsFolder\\{id}"));
    // SAFETY: COM đã khởi tạo; wide kết thúc bằng NUL; chuỗi trả về giải phóng trong take_cotask_pwstr.
    let target = unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()?;
        item.GetString(&PKEY_Link_TargetParsingPath)
            .ok()
            .and_then(apps::take_cotask_pwstr)?
    };
    if !looks_like_fs_path(&target) {
        return None;
    }
    let p = PathBuf::from(target);
    p.exists().then_some(p)
}

fn open_and_select(path: &Path) -> Result<()> {
    let s = path.to_str().ok_or(E_INVALIDARG)?;
    let wide = encode_wide_nul(s);
    let mut raw: *mut ITEMIDLIST = std::ptr::null_mut();
    // SAFETY: COM đã khởi tạo; wide kết thúc bằng NUL; PIDL được OwnedPidl giải phóng.
    unsafe { SHParseDisplayName(PCWSTR(wide.as_ptr()), None, &mut raw, 0, None)? };
    let pidl = OwnedPidl(raw);
    // Truyền `apidl = None` (cidl = 0) để mở thư mục cha và chọn sẵn mục trỏ bởi `pidl`.
    // SAFETY: pidl là PIDL đầy đủ hợp lệ, sống suốt lời gọi SHOpenFolderAndSelectItems.
    unsafe { SHOpenFolderAndSelectItems(pidl.0, None, 0) }
}

fn shell_exec_file(
    verb_w: PCWSTR,
    file: &str,
    dir: Option<&str>,
    params: Option<&str>,
) -> Result<()> {
    let file_w = encode_wide_nul(file);
    let dir_w = dir.map(encode_wide_nul);
    let params_w = params.map(encode_wide_nul);
    let mut sei = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI,
        lpVerb: verb_w,
        lpFile: PCWSTR(file_w.as_ptr()),
        lpParameters: params_w
            .as_ref()
            .map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())),
        lpDirectory: dir_w
            .as_ref()
            .map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: Mọi chuỗi UTF-16 sống suốt lời gọi ShellExecuteExW và cbSize đúng kích thước cấu trúc.
    unsafe { ShellExecuteExW(&mut sei) }
}

fn shell_exec_apps_folder_pidl(verb_w: PCWSTR, id: &str) -> Result<()> {
    let apps_path = encode_wide_nul(&format!("shell:AppsFolder\\{id}"));
    let mut raw: *mut ITEMIDLIST = std::ptr::null_mut();
    // SAFETY: COM đã khởi tạo; apps_path kết thúc bằng NUL; PIDL do OwnedPidl giải phóng.
    unsafe { SHParseDisplayName(PCWSTR(apps_path.as_ptr()), None, &mut raw, 0, None)? };
    let pidl = OwnedPidl(raw);
    let mut sei = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_IDLIST | SEE_MASK_FLAG_NO_UI,
        lpVerb: verb_w,
        lpIDList: pidl.0.cast(),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: pidl hợp lệ và sống suốt lời gọi ShellExecuteExW.
    unsafe { ShellExecuteExW(&mut sei) }
}

fn unix_now() -> Unix {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as Unix
}

#[cfg(test)]
pub(crate) mod measure_shell;

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, mpsc};
    use std::time::{Duration, Instant};

    use pilune_core::data::{Bitmap, Pic};
    use pilune_core::msg::Event;
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

    use crate::apps;
    use crate::icons::ComGuard;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            static SEQ: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "pilune-catalog-{tag}-{}-{}-{}",
                std::process::id(),
                SEQ.fetch_add(1, Ordering::Relaxed),
                std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
            ));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn make_pic(px: u32, color: [u8; 4]) -> Pic {
        let mut buf = Vec::with_capacity((px * px * 4) as usize);
        for _ in 0..(px * px) {
            buf.extend_from_slice(&color);
        }
        Pic(Arc::new(Bitmap {
            w: px,
            h: px,
            px: buf,
        }))
    }

    fn open_window_ids() -> Vec<String> {
        let _com = ComGuard::init();
        let mut out = Vec::new();
        for hwnd in apps::enumerate_app_windows(&[]) {
            let mut pid = 0u32;
            // SAFETY: Đọc PID của HWND đang mở từ EnumWindows.
            unsafe {
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
            }
            if pid == 0 {
                continue;
            }
            let win_aumid = apps::window_aumid(hwnd);
            let mut eff_pid = pid;
            let mut child_aumid = None;
            if apps::is_class(hwnd, "ApplicationFrameWindow")
                && let Some((child_hwnd, child_pid)) = apps::find_uwp_child(hwnd, pid)
            {
                eff_pid = child_pid;
                if win_aumid.is_none() {
                    child_aumid = apps::window_aumid(child_hwnd);
                }
            }
            let (proc_aumid, exe) = apps::query_process_identity(eff_pid);
            if let Some(id) = win_aumid.or(child_aumid).or(proc_aumid).or(exe)
                && !out.contains(&id)
            {
                out.push(id);
            }
        }
        out
    }

    #[test]
    fn list_has_settings_and_ids_match_open_windows() {
        let t0 = Instant::now();
        let list = scan_apps();
        let elapsed = t0.elapsed();
        println!("scan_apps: {} app trong {:?}", list.len(), elapsed);

        assert!(!list.is_empty(), "danh sách app không được rỗng");
        assert!(
            list.iter()
                .any(|a| a.id.starts_with("windows.immersivecontrolpanel_")),
            "phải có ứng dụng Cài đặt (windows.immersivecontrolpanel_…)"
        );

        let mut seen = HashSet::with_capacity(list.len());
        for app in &list {
            assert!(!app.id.is_empty(), "id không được rỗng");
            assert!(!app.name.trim().is_empty(), "tên không được rỗng");
            assert!(seen.insert(app.id.as_str()), "không được trùng id");
            assert!(
                !app.id.starts_with('{'),
                "không được để nguyên GUID thư mục hệ thống làm id"
            );
            let lower = app.id.to_ascii_lowercase();
            assert!(
                !lower.starts_with("http://")
                    && !lower.starts_with("https://")
                    && !lower.ends_with(".url")
                    && !lower.ends_with(".htm")
                    && !lower.ends_with(".html")
                    && !lower.ends_with(".chm")
                    && !lower.ends_with(".hlp")
                    && !lower.ends_with(".pdf")
                    && !lower.ends_with(".txt"),
                "phải bỏ trang web và file trợ giúp"
            );
        }

        // Nếu máy có Windows Terminal thì `exe` phải chứa `wt` để gõ `wt` tìm thấy ngay.
        if let Some(wt) = list
            .iter()
            .find(|a| a.id.eq_ignore_ascii_case("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"))
        {
            assert!(
                wt.exe.split(' ').any(|w| w == "wt"),
                "Windows Terminal phải có exe chứa `wt`"
            );
        }

        // Mọi cửa sổ đang mở có mặt trong danh sách (so không phân biệt hoa thường) phải khớp chính xác chuỗi `id`.
        let lower_map: HashMap<String, &str> = list
            .iter()
            .map(|a| (a.id.to_lowercase(), a.id.as_str()))
            .collect();
        let target_map: HashMap<String, String> = scan_apps_detailed()
            .into_iter()
            .filter_map(|s| Some((s.target_path?.to_lowercase(), s.installed.id)))
            .collect();
        let open_ids = open_window_ids();
        let mut matched_direct = 0usize;
        let mut matched_target = 0usize;
        for wid in &open_ids {
            let low = wid.to_lowercase();
            if let Some(&cat_id) = lower_map.get(&low) {
                assert_eq!(
                    cat_id,
                    wid.as_str(),
                    "id trong danh sách phải trùng khớp chính xác với AppEntry::id"
                );
                matched_direct += 1;
            } else if target_map.contains_key(&low) {
                matched_target += 1;
            }
        }
        println!(
            "open_windows: {} cửa sổ phân biệt, {} khớp trực tiếp, {} khớp qua target exe (alias)",
            open_ids.len(),
            matched_direct,
            matched_target
        );
    }

    #[test]
    fn saved_list_round_trips() {
        let dir = TempDir::new("save");
        let path = dir.0.join("apps.json");
        assert!(load_apps(&path).is_none());

        let local_root = std::env::var("LOCALAPPDATA")
            .unwrap_or_else(|_| r"C:\Users\Demo\AppData\Local".into())
            .to_lowercase();
        let apps = vec![
            Installed {
                id: "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel".into(),
                name: "Cài đặt".into(),
                exe: String::new(),
                since: None,
                loose: false,
            },
            Installed {
                id: r"c:\windows\system32\cmd.exe".into(),
                name: "Command Prompt".into(),
                exe: "cmd".into(),
                since: Some(1_700_000_000),
                loose: false,
            },
            Installed {
                id: format!(r"{local_root}\programs\pilune-test\demo.exe"),
                name: "Đồng hồ thử".into(),
                exe: "demo".into(),
                since: Some(1_700_000_123),
                loose: false,
            },
        ];

        save_apps(&path, &apps).unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        assert!(
            !raw.to_lowercase().contains(&local_root),
            "apps.json không được ghi đường dẫn thư mục người dùng"
        );
        let loaded = load_apps(&path).expect("phải đọc lại được apps.json");
        assert_eq!(loaded, apps);

        // File hỏng không được làm panic.
        fs::write(&path, b"{broken").unwrap();
        assert!(load_apps(&path).is_none());
    }

    #[test]
    fn only_later_apps_are_new() {
        let app = |id: &str| Installed {
            id: id.into(),
            name: id.into(),
            exe: String::new(),
            since: None,
            loose: false,
        };

        // Lần đọc đầu tiên: mọi app có sẵn đều để `since = None`.
        let first = merge_installed(None, vec![app("a"), app("b")], 1_000);
        assert_eq!(first.len(), 2);
        assert_eq!(first[0].since, None);
        assert_eq!(first[1].since, None);

        // Lần đọc thứ hai: chỉ app mới (`c`) có `since = Some(2_000)`.
        let second = merge_installed(Some(&first), vec![app("a"), app("b"), app("c")], 2_000);
        assert_eq!(second[0].since, None);
        assert_eq!(second[1].since, None);
        assert_eq!(second[2].since, Some(2_000));

        // Lần đọc thứ ba: app cũ giữ mốc cũ, app mới có mốc mới, app đã gỡ biến mất.
        let third = merge_installed(Some(&second), vec![app("a"), app("c"), app("d")], 3_000);
        assert_eq!(third[0].since, None);
        assert_eq!(third[1].since, Some(2_000));
        assert_eq!(third[2].since, Some(3_000));

        // Gỡ rồi cài lại thì được tính là mới ở lần cài lại.
        let fourth = merge_installed(Some(&third), vec![app("a"), app("b"), app("c"), app("d")], 4_000);
        assert_eq!(fourth[1].since, Some(4_000));

        // Danh sách trước rỗng cũng coi như lần đầu, không đánh dấu tất cả là mới.
        let reset = merge_installed(Some(&[]), vec![app("x")], 5_000);
        assert_eq!(reset[0].since, None);
    }

    #[test]
    fn icon_file_round_trips_and_rejects_a_broken_file() {
        let dir = TempDir::new("icons-bin");
        let path = dir.0.join("icons-34.bin");

        let local_root = std::env::var("LOCALAPPDATA")
            .unwrap_or_else(|_| r"C:\Users\Demo\AppData\Local".into())
            .to_lowercase();
        let entries = vec![
            CachedIcon {
                id: "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel".into(),
                stamp: 0x1122_3344_5566_7788,
                pic: make_pic(34, [10, 20, 30, 255]),
            },
            CachedIcon {
                id: format!(r"{local_root}\programs\pilune-test\app.exe"),
                stamp: 99,
                pic: make_pic(34, [0, 128, 64, 128]),
            },
        ];

        save_icon_cache(&path, 34, &entries).unwrap();
        let raw = fs::read(&path).unwrap();
        assert!(
            !String::from_utf8_lossy(&raw).to_lowercase().contains(&local_root),
            "icons-<px>.bin không được ghi đường dẫn thư mục người dùng"
        );

        let loaded = load_icon_cache(&path, 34, None).expect("phải đọc lại được file icon");
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].id, entries[0].id);
        assert_eq!(loaded[0].stamp, entries[0].stamp);
        assert_eq!((loaded[0].pic.0.w, loaded[0].pic.0.h), (34, 34));
        assert_eq!(loaded[0].pic.0.px, entries[0].pic.0.px);
        assert_eq!(loaded[1].id, entries[1].id);
        assert_eq!(loaded[1].pic.0.px, entries[1].pic.0.px);

        // Hỏi sai cạnh `px` phải từ chối.
        assert!(load_icon_cache(&path, 48, None).is_none());

        // Cắt cụt file phải từ chối.
        fs::write(&path, &raw[..raw.len() - 1]).unwrap();
        assert!(load_icon_cache(&path, 34, None).is_none());

        // Lật 1 bit trong dữ liệu ảnh phải bị checksum bắt.
        let mut flipped = raw.clone();
        let mid = flipped.len() / 2;
        flipped[mid] ^= 0x01;
        fs::write(&path, &flipped).unwrap();
        assert!(load_icon_cache(&path, 34, None).is_none());

        // Sai chữ ký đầu file phải từ chối.
        let mut bad_magic = raw.clone();
        bad_magic[0] ^= 0xFF;
        fs::write(&path, &bad_magic).unwrap();
        assert!(load_icon_cache(&path, 34, None).is_none());

        // Thêm byte thừa ở cuối phải từ chối.
        let mut trailing = raw;
        trailing.push(0);
        fs::write(&path, &trailing).unwrap();
        assert!(load_icon_cache(&path, 34, None).is_none());

        // File rỗng phải từ chối.
        fs::write(&path, b"").unwrap();
        assert!(load_icon_cache(&path, 34, None).is_none());
    }

    #[test]
    fn icons_come_back_at_the_asked_size() {
        let dir = TempDir::new("icons-size");
        let worker = Worker::start();
        let (tx, rx) = mpsc::channel();
        let catalog = Catalog::start(
            &worker,
            dir.0.clone(),
            Catalog::cached(&dir.0),
            Arc::new(move |ev| {
                let _ = tx.send(ev);
            }),
        );

        let installed = loop {
            match rx.recv_timeout(Duration::from_secs(15)).expect("chờ Event::Installed") {
                Event::Installed(list) => break list,
                _ => continue,
            }
        };
        assert!(!installed.is_empty());

        let settings = installed
            .iter()
            .find(|a| a.id.starts_with("windows.immersivecontrolpanel_"))
            .expect("phải có Settings");
        let mut wanted = vec![settings.id.clone()];
        for app in installed.iter().filter(|a| a.id != settings.id).take(7) {
            wanted.push(app.id.clone());
        }

        for px in [34u32, 51u32] {
            catalog.icons(wanted.clone(), px);
            let mut got = Vec::new();
            let deadline = Instant::now() + Duration::from_secs(15);
            while got.len() < wanted.len() {
                let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                    break;
                };
                match rx.recv_timeout(left.min(Duration::from_millis(500))) {
                    Ok(Event::Icons(batch)) => got.extend(batch),
                    Ok(_) => continue,
                    Err(_) if !got.is_empty() => break,
                    Err(_) => continue,
                }
            }
            assert!(!got.is_empty(), "phải trả về ít nhất một icon ở cỡ {px}");
            let settings_pic = got
                .iter()
                .find(|(id, _)| id == &settings.id)
                .map(|(_, pic)| pic)
                .unwrap_or_else(|| panic!("phải lấy được icon của Settings ở cỡ {px}"));
            assert!(
                settings_pic.0.px.as_chunks::<4>().0.iter().any(|c| c[3] == 0),
                "icon Settings phải có nền trong suốt ở cỡ {px}"
            );
            for (_, pic) in &got {
                assert_eq!((pic.0.w, pic.0.h), (px, px), "icon phải đúng cạnh {px}");
                assert_eq!(pic.0.px.len(), (px * px * 4) as usize);
                assert!(
                    pic.0.px.as_chunks::<4>().0.iter().any(|c| c[3] != 0),
                    "icon phải có điểm ảnh nhìn thấy được"
                );
            }
            assert!(
                dir.0.join(format!("icons-{px}.bin")).is_file(),
                "phải lưu file icons-{px}.bin"
            );
        }

        drop(catalog);
    }

    #[test]
    fn start_layout_json_parses_and_filters_to_catalog() {
        let catalog = vec![
            Installed {
                id: "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel".into(),
                name: "Settings".into(),
                exe: String::new(),
                since: None,
                loose: false,
            },
            Installed {
                id: "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App".into(),
                name: "Terminal".into(),
                exe: "wt".into(),
                since: None,
                loose: false,
            },
            Installed {
                id: r"c:\windows\system32\cmd.exe".into(),
                name: "Command Prompt".into(),
                exe: "cmd".into(),
                since: None,
                loose: false,
            },
        ];

        let json = "\u{feff}{\
            \"pinnedList\": [\
                {\"packagedAppId\": \"windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel\"},\
                {\"packagedAppId\": \"KhongTonTai_123!App\"},\
                {\"desktopAppId\": \"C:\\\\WINDOWS\\\\system32\\\\cmd.exe\"},\
                {\"packagedAppId\": \"Microsoft.WindowsTerminal_8wekyb3d8bbwe!App\"},\
                {\"packagedAppId\": \"Microsoft.WindowsTerminal_8wekyb3d8bbwe!App\"}\
            ]\
        }";

        let pins = parse_start_layout_json(json, &catalog);
        assert_eq!(
            pins,
            vec![
                "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel",
                r"c:\windows\system32\cmd.exe",
                "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App",
            ]
        );
        assert!(parse_start_layout_json("{broken", &catalog).is_empty());
    }

    #[test]
    fn bar_ctrl_shift_cancel_does_not_retry() {
        assert!(!try_admin_link(&Ok(())));
        assert!(!try_admin_link(&Err(ERROR_CANCELLED.to_hresult().into())));
        assert!(try_admin_link(&Err(E_INVALIDARG.into())));
    }

    #[test]
    fn verb_rejects_empty_id() {
        assert!(verb("", Verb::Admin, "").is_err());
        assert!(verb("   ", Verb::Location, "").is_err());
        assert!(open_windows_page(usize::MAX).is_err());
    }

    #[test]
    fn extracts_real_icons_for_windows_settings_and_tools() {
        let _com = ComGuard::init();
        let px = 56u32;
        let settings_pic = extract_app_icon(pilune_core::windows_pages::SETTINGS_ICON_KEY, None, px)
            .expect("phải lấy được icon thật của app Cài đặt Windows");
        assert_eq!((settings_pic.0.w, settings_pic.0.h), (px, px));
        assert!(settings_pic.0.px.as_chunks::<4>().0.iter().any(|c| c[3] != 0));

        // Kiểm tra icon thật cho đủ ba dạng công cụ: .exe, .msc và .cpl.
        for id in ["win:control-panel", "win:regedit", "win:services", "win:disk-management", "win:net-connections"] {
            let pic = extract_app_icon(id, None, px)
                .unwrap_or_else(|| panic!("phải lấy được icon thật cho {id}"));
            assert_eq!((pic.0.w, pic.0.h), (px, px), "{id}");
            assert!(pic.0.px.as_chunks::<4>().0.iter().any(|c| c[3] != 0), "{id} không được rỗng");
        }
    }

    #[test]
    fn cached_start_emits_immediately_and_refresh_updates_changed_icons() {
        let dir = TempDir::new("refresh");
        let settings_id =
            "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel";
        let cached_list = vec![Installed {
            id: settings_id.into(),
            name: "Settings".into(),
            exe: String::new(),
            since: None,
            loose: false,
        }];
        save_apps(&dir.0.join("apps.json"), &cached_list).unwrap();

        let worker = Worker::start();
        let (tx, rx) = mpsc::channel();
        let catalog = Catalog::start(
            &worker,
            dir.0.clone(),
            Catalog::cached(&dir.0),
            Arc::new(move |ev| {
                let _ = tx.send(ev);
            }),
        );
        // Bản nhớ trong `apps.json` phải được gửi ngay lập tức trong `Catalog::start`.
        let first = rx
            .recv_timeout(Duration::from_millis(50))
            .expect("phải gửi ngay bản nhớ từ apps.json");
        assert!(matches!(first, Event::Installed(ref l) if l == &cached_list));
        drop(catalog);

        // Khi stamp đổi (app đổi bản), file icon phải được làm mới và app đã gỡ phải bị xóa.
        let icon_path = dir.0.join("icons-34.bin");
        let fake_red = make_pic(34, [0, 0, 255, 255]);
        save_icon_cache(
            &icon_path,
            34,
            &[
                CachedIcon {
                    id: settings_id.into(),
                    stamp: 1,
                    pic: fake_red.clone(),
                },
                CachedIcon {
                    id: "App.DaGo!App".into(),
                    stamp: 2,
                    pic: fake_red.clone(),
                },
            ],
        )
        .unwrap();

        let mut new_info = HashMap::new();
        new_info.insert(settings_id.to_string(), (None, 999));
        assert!(refresh_icon_caches(&dir.0, &new_info, false));

        let reloaded = load_icon_cache(&icon_path, 34, None).expect("đọc lại file icon sau khi làm mới");
        assert_eq!(reloaded.len(), 1);
        assert_eq!(reloaded[0].id, settings_id);
        assert_eq!(reloaded[0].stamp, 999);
        assert_ne!(reloaded[0].pic.0.px, fake_red.0.px, "icon phải được nạp lại khi đổi bản");
    }

    #[test]
    fn verb_resolves_location_for_win32_and_store_without_opening_windows() {
        let _com = ComGuard::init();
        let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
        let cmd = PathBuf::from(&windir)
            .join("system32")
            .join("cmd.exe")
            .to_string_lossy()
            .to_lowercase();
        assert_eq!(location_target(&cmd), Some(PathBuf::from(&cmd)));
        assert_eq!(
            location_target(
                "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel"
            ),
            None
        );
    }

    #[test]
    fn start_pins_returns_only_known_unique_ids() {
        let catalog: HashSet<String> = scan_apps().into_iter().map(|a| a.id).collect();
        let pins = start_pins();
        println!("start_pins: {} app", pins.len());
        let mut seen = HashSet::with_capacity(pins.len());
        for id in &pins {
            assert!(!id.is_empty());
            assert!(seen.insert(id.as_str()), "start_pins không được trùng id");
            assert!(
                catalog.contains(id),
                "start_pins chỉ được trả các id có trong danh sách"
            );
        }
    }

    #[test]
    fn loose_apps_require_a_drive_letter_and_a_regular_exe_path() {
        assert!(is_loose_app(r"d:\tải xuống\tiện ích.exe", "Tiện ích"));
        for path in [
            r"1:\sai\app.exe",
            r"d:\sai\file.txt:app.exe",
            r"d:\cong-cu\..\windows\cmd.exe",
            r"d:\windows/system32/cmd.exe",
            r"d:\cong-cu\.exe",
        ] {
            assert!(!is_loose_app(path, "App"), "{path}");
        }
    }

    #[test]
    fn loose_apps_skip_installed_build_and_setup_files() {
        assert!(is_loose_app(r"d:\download\unikey46\unikeynt.exe", "UniKey Program"));
        for (path, name) in [
            (r"c:\windows\system32\cmd.exe", "Command"),
            (r"c:\program files\app\app.exe", "App"),
            (r"c:\users\a\appdata\local\x\x.exe", "X"),
            (r"e:\du-an\target\debug\thu.exe", "thu"),
            (r"d:\download\app-setup.exe", "App"),
            (r"d:\download\app.exe", "App Installer"),
            (r"d:\download\app.msi", "App"),
            (r"\\may\chung\app.exe", "App"),
        ] {
            assert!(!is_loose_app(path, name), "{path}");
        }
    }

    #[test]
    fn benchmark_scan_and_300_icons() {
        let dir = TempDir::new("bench");
        let t_scan = Instant::now();
        let scanned = scan_apps_detailed();
        let scan_ms = t_scan.elapsed();

        let _com = ComGuard::init();
        let px = 34u32;
        let t_first = Instant::now();
        let mut icons = Vec::with_capacity(300);
        for app in &scanned {
            let raw = (app.raw_aumid != app.installed.id).then_some(app.raw_aumid.as_str());
            if let Some(pic) = extract_app_icon(&app.installed.id, raw, px) {
                icons.push(CachedIcon {
                    id: app.installed.id.clone(),
                    stamp: app.stamp,
                    pic,
                });
            }
        }
        let real_count = icons.len();
        let first_ms = t_first.elapsed();
        assert!(real_count > 0);

        // Nếu máy có ít hơn 300 app, nhân bản thêm cho đủ đúng 300 mục để đo đúng mốc đọc 300 icon từ file.
        let mut idx = 0usize;
        while icons.len() < 300 {
            let src = &icons[idx % real_count];
            icons.push(CachedIcon {
                id: format!("bench.pad.{idx}!App"),
                stamp: src.stamp,
                pic: src.pic.clone(),
            });
            idx += 1;
        }
        icons.truncate(300);

        let cache_path = icon_cache_path(&dir.0, px);
        save_icon_cache(&cache_path, px, &icons).unwrap();

        let t_load = Instant::now();
        let loaded = load_icon_cache(&cache_path, px, None).expect("phải đọc được 300 icon");
        let load_ms = t_load.elapsed();
        assert_eq!(loaded.len(), 300);

        let first_300_est_ms = first_ms.as_secs_f64() * 1000.0 * (300.0 / real_count as f64);
        println!(
            "BENCH: scan={} app trong {:.1} ms | nap lan dau={} icon trong {:.1} ms (~{:.1} ms/300) | doc 300 icon tu file trong {:.2} ms",
            scanned.len(),
            scan_ms.as_secs_f64() * 1000.0,
            real_count,
            first_ms.as_secs_f64() * 1000.0,
            first_300_est_ms,
            load_ms.as_secs_f64() * 1000.0
        );

        let limit_ms = if cfg!(debug_assertions) { 150 } else { 30 };
        assert!(
            load_ms.as_millis() < limit_ms,
            "đọc 300 icon từ file mất {:?}, vượt ngưỡng {} ms",
            load_ms,
            limit_ms
        );
    }
}

#[test]
#[ignore = "Đo riêng, chỉ đọc danh mục đã lưu"]
fn perf_startup_catalog() {
    let path = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("Pilune/apps.json");
    let read = || {
        let apps = load_apps(&path).expect("Cần danh mục đã lưu");
        std::hint::black_box(apps.clone());
        apps
    };
    let start = std::time::Instant::now();
    let n = read().len();
    eprintln!("Danh mục {n} mục, lần đầu {:?}", start.elapsed());
    crate::worker::measure_poll("Danh mục", 1, 100, read);
}
