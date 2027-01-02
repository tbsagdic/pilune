//! Độ sáng, tần số quét, cách ghép màn hình và nền tối.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use pilune_core::data::{Display as Panel, Displays, Layout, MonitorId};
use pilune_core::msg::{ControlPage, Emit, Event, Set};
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, HANDLE, INVALID_HANDLE_VALUE, LPARAM, WPARAM,
};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::{
    Com::*, Registry::*, Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE},
    Threading::{CreateEventW, INFINITE, RegisterWaitForSingleObject, UnregisterWaitEx, WT_EXECUTEDEFAULT},
    Variant::{VARIANT, VT_EMPTY, VT_NULL}, Wmi::*,
};
use windows::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, SendNotifyMessageW, WM_SETTINGCHANGE};
use windows::core::{BSTR, PCWSTR, w};

use crate::screens::Screen;
use crate::worker::Worker;

#[derive(Clone, Copy)]
struct Timing { gap: Duration, readback: Duration, hang: Duration }

const TIMING: Timing = Timing { gap: Duration::from_millis(50), readback: Duration::from_millis(500), hang: Duration::from_secs(2) };

type BrightnessDriver = Arc<dyn Fn(&Screen, bool, Option<u8>, &mut u32) -> Option<u8> + Send + Sync>;

#[derive(Default)]
struct Light { value: Option<u8>, max: u32, misses: u8, hung: bool }

impl Light {
    fn available(&self) -> bool { self.misses < 3 }
    fn shown(&self) -> Option<u8> { (!self.hung).then_some(self.value).flatten() }
    fn record(&mut self, value: Option<u8>) {
        if value.is_some() {
            (self.misses, self.hung, self.value) = (0, false, value);
        } else {
            self.misses += 1;
            if !self.available() { self.value = None; }
        }
    }
}

fn raw(level: u8, max: u32) -> u32 { ((u64::from(level.min(100)) * u64::from(max) + 50) / 100) as u32 }

fn percent(value: u32, max: u32) -> Option<u8> {
    let max = u64::from(max);
    (u64::from(value) * 100 + max / 2).checked_div(max).map(|v| v.min(100) as u8)
}

fn wmi_return_code(code: &VARIANT) -> Option<i64> {
    if matches!(code.vt(), VT_EMPTY | VT_NULL) { return None; }
    i64::try_from(code).ok().or_else(|| u64::try_from(code).ok().map(|v| i64::from(v != 0)))
}

/// `ExecMethod` trả `Ok` không có `output` hoặc không có `ReturnValue` là thành công; khác 0 mới hỏng.
fn wmi_set_result(exec_ok: bool, return_value: Option<i64>, level: u8) -> Option<u8> {
    (exec_ok && matches!(return_value, None | Some(0))).then_some(level)
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Run { #[default] Idle, Active, Busy(Instant) }

/// Mỗi màn hình (WMI riêng với từng màn rời) có hàng chờ và luồng theo nhu cầu riêng.
#[derive(Default)]
struct Slot {
    id: u64, generation: u64, handle: isize, device: String, internal: Option<bool>,
    delta: i32, light: Light, write: Option<u8>, read_at: Option<Instant>, last_done: Option<Instant>, run: Run,
}

pub struct Display { worker: Worker, shared: Arc<Shared>, theme_watch: Mutex<Option<ThemeWatch>> }

struct Shared { emit: Emit, driver: BrightnessDriver, timing: Timing, state: Mutex<State>, wake: Condvar }

#[derive(Default)]
struct State {
    screens: Vec<Screen>, open: bool, pending: usize, read_lights: bool,
    /// Mọi mục ngoài độ sáng; `None` khi đang có thao tác nên luồng độ sáng không thể phát bản cũ.
    base: Option<Displays>, last: Option<Displays>, next_id: u64, slots: Vec<Slot>,
}

impl State {
    fn alloc_slot(&mut self, sc: &Screen) -> Slot {
        self.next_id += 1;
        Slot { id: self.next_id, handle: sc.handle, device: sc.device.clone(), ..Default::default() }
    }

    fn check_hung(&mut self, now: Instant, hang: Duration) {
        for sl in &mut self.slots {
            if let Run::Busy(since) = sl.run && now.saturating_duration_since(since) >= hang {
                (sl.light.hung, sl.write, sl.read_at) = (true, None, None);
            }
        }
    }

    fn take_event(&mut self) -> Option<Displays> {
        if !self.open { return None; }
        let mut d = self.base.clone()?;
        for (panel, slot) in d.list.iter_mut().zip(&self.slots) {
            panel.brightness = slot.light.shown();
        }
        if self.last.as_ref() == Some(&d) { return None; }
        self.last = Some(d.clone());
        Some(d)
    }
}

impl Drop for Display {
    fn drop(&mut self) { self.watch(None); }
}

impl Display {
    pub fn start(worker: &Worker, screens: &[Screen], emit: Emit) -> Self {
        let driver: BrightnessDriver =
            Arc::new(screen_brightness);
        Self::start_with(worker, screens, emit, driver, TIMING)
    }

    fn start_with(worker: &Worker, screens: &[Screen], emit: Emit, driver: BrightnessDriver, timing: Timing) -> Self {
        let mut state = State { screens: screens.to_vec(), ..Default::default() };
        state.slots = screens.iter().map(|sc| state.alloc_slot(sc)).collect();
        Self {
            worker: worker.clone(),
            shared: Arc::new(Shared { emit, driver, timing, state: Mutex::new(state), wake: Condvar::new() }),
            theme_watch: Mutex::new(None),
        }
    }

    pub fn screens(&self, screens: &[Screen]) {
        let open = {
            let mut s = self.shared.state.lock().unwrap();
            let mut old = std::mem::take(&mut s.slots);
            let next = screens
                .iter()
                .map(|sc| {
                    if let Some(i) = old.iter().position(|sl| sl.handle == sc.handle && sl.device == sc.device) {
                        let mut sl = old.swap_remove(i);
                        (sl.internal, sl.write, sl.read_at, sl.delta) = (None, None, None, 0);
                        sl.generation = sl.generation.wrapping_add(1);
                        sl.light = Light { hung: sl.light.hung, ..Default::default() };
                        sl
                    } else {
                        s.alloc_slot(sc)
                    }
                })
                .collect();
            (s.slots, s.screens, s.base, s.last) = (next, screens.to_vec(), None, None);
            if s.open {
                s.pending += 1;
                s.read_lights = true;
            }
            self.shared.wake.notify_all();
            s.open
        };
        if open { refresh(&self.worker, &self.shared, None, true); }
    }

    pub fn watch(&self, page: Option<ControlPage>) {
        let open = matches!(page, Some(ControlPage::Main | ControlPage::Display));
        {
            let mut s = self.shared.state.lock().unwrap();
            if s.open == open { return; }
            s.open = open;
            if open {
                s.read_lights = true;
                // Màn im lặng ở lần mở trước có thể chỉ đang tắt: mỗi lần mở được thử lại từ đầu.
                for sl in &mut s.slots { sl.light.misses = 0; }
                s.check_hung(Instant::now(), self.shared.timing.hang);
            } else {
                s.read_lights = false;
                for sl in &mut s.slots { sl.read_at = None; }
                self.shared.wake.notify_all();
            }
        }
        *self.theme_watch.lock().unwrap() =
            open.then(|| ThemeWatch::start(self.worker.clone(), self.shared.clone())).flatten();
        if open { refresh(&self.worker, &self.shared, None, false); }
    }

    pub fn wheel(&self, id: MonitorId, delta: i32) {
        let shared = self.shared.clone();
        let Some(sc) = shared.state.lock().unwrap().screens.get(id).cloned() else { return };
        self.worker.run(move || {
            let known = shared.state.lock().unwrap().slots.get(id).and_then(|sl| sl.internal);
            let internal = known.unwrap_or_else(|| is_internal(&sc, &paths()));
            let slot = {
                let mut s = shared.state.lock().unwrap();
                let Some(sl) = s.slots.get_mut(id) else { return };
                if sl.handle != sc.handle || sl.device != sc.device || sl.light.hung { return; }
                sl.internal = Some(internal);
                sl.light.misses = 0;
                sl.delta = sl.delta.saturating_add(delta);
                shared.wake.notify_all();
                if sl.run != Run::Idle { return; }
                sl.run = Run::Active;
                sl.id
            };
            shared.spawn_slot(slot, internal, id);
        });
    }

    pub fn set(&self, set: Set) {
        let Set::Brightness(id, level) = set else {
            let counts = matches!(set, Set::Rate(..) | Set::Dark(_) | Set::Layout(_));
            if !counts && !matches!(set, Set::KeepRate(_)) { return; }
            let sc = {
                let mut s = self.shared.state.lock().unwrap();
                if counts {
                    (s.base, s.last) = (None, None);
                    s.pending += 1;
                }
                match set { Set::Rate(i, _) | Set::KeepRate(i) => s.screens.get(i).cloned(), _ => None }
            };
            refresh(&self.worker, &self.shared, Some((set, sc)), counts);
            return;
        };
        self.shared.queue_write(id, level);
    }
}

fn refresh(worker: &Worker, shared: &Arc<Shared>, action: Option<(Set, Option<Screen>)>, counts_pending: bool) {
    let shared = shared.clone();
    worker.run(move || {
        // Đóng thẻ ngay sau khi bấm thì lệnh vẫn phải chạy xong, chỉ khỏi báo lại.
        if let Some((set, screen)) = action {
            match set {
                Set::Rate(id, hz) => if let Some(sc) = screen && shared.same_screen(id, &sc) { change_rate(&sc, hz); }
                Set::KeepRate(id) => {
                    if let Some(sc) = screen && shared.same_screen(id, &sc) { keep_rate(&sc); }
                    return;
                }
                Set::Dark(on) => set_dark(on),
                Set::Layout(mode) => set_layout(mode),
                _ => {}
            }
        }
        let screens = {
            let mut s = shared.state.lock().unwrap();
            if counts_pending { s.pending -= 1; }
            if !s.open || s.pending > 0 { return; }
            s.screens.clone()
        };
        let all_paths = paths();
        let topo = current_topology();
        let internal: Vec<bool> = screens.iter().map(|sc| is_internal(sc, &all_paths)).collect();
        let base = Displays {
            list: screens.iter().enumerate().map(|(id, sc)| panel(id, sc)).collect(),
            layout: layout(&all_paths, topo),
            laptop: all_paths.iter().any(embedded),
            internal: internal.iter().position(|&v| v),
            dark: dark(),
        };
        let (ev, read_lights) = {
            let mut s = shared.state.lock().unwrap();
            if !s.open || s.pending > 0 { return; }
            s.check_hung(Instant::now(), shared.timing.hang);
            for (slot, is_int) in s.slots.iter_mut().zip(internal) { slot.internal = Some(is_int); }
            s.base = Some(base);
            (s.take_event(), std::mem::take(&mut s.read_lights))
        };
        if let Some(d) = ev { (shared.emit)(Event::Displays(Some(d))); }
        if read_lights { shared.queue_reads(); }
    });
}

impl Shared {
    fn same_screen(&self, id: MonitorId, sc: &Screen) -> bool {
        self.state.lock().unwrap().screens.get(id).is_some_and(|c| c.handle == sc.handle && c.device == sc.device)
    }

    fn queue_write(self: &Arc<Self>, id: MonitorId, level: u8) {
        let (spawn, ev) = {
            let mut s = self.state.lock().unwrap();
            s.check_hung(Instant::now(), self.timing.hang);
            let ev = s.take_event();
            let spawn = s.slots.get_mut(id).and_then(|sl| {
                if sl.internal.is_none() || !sl.light.available() || sl.light.hung { return None; }
                (sl.write, sl.read_at) = (Some(level.min(100)), None);
                self.wake.notify_all();
                (sl.run == Run::Idle).then(|| {
                    sl.run = Run::Active;
                    (sl.id, sl.internal == Some(true), id)
                })
            });
            (spawn, ev)
        };
        if let Some(d) = ev { (self.emit)(Event::Displays(Some(d))); }
        if let Some((slot_id, internal, idx)) = spawn { self.spawn_slot(slot_id, internal, idx); }
    }

    fn queue_reads(self: &Arc<Self>) {
        let to_spawn: Vec<_> = {
            let mut s = self.state.lock().unwrap();
            if !s.open { return; }
            let now = Instant::now();
            s.slots
                .iter_mut()
                .enumerate()
                .filter_map(|(idx, sl)| {
                    let internal = sl.internal?;
                    if !sl.light.available() { return None; }
                    match sl.run {
                        Run::Idle => {
                            (sl.read_at, sl.run) = (Some(now), Run::Active);
                            Some((sl.id, internal, idx))
                        }
                        Run::Active if !sl.light.hung => {
                            sl.read_at = Some(now);
                            self.wake.notify_all();
                            None
                        }
                        // Luồng cũ chưa trả về (đang chạy hoặc treo): không sinh luồng thứ hai.
                        Run::Active | Run::Busy(_) => None,
                    }
                })
                .collect()
        };
        for (slot_id, internal, idx) in to_spawn { self.spawn_slot(slot_id, internal, idx); }
    }

    fn spawn_slot(self: &Arc<Self>, slot_id: u64, internal: bool, idx: usize) {
        let name = if internal { "wmi".into() } else { format!("ddc-{idx}") };
        let shared = self.clone();
        if std::thread::Builder::new().name(name).spawn(move || shared.slot_loop(slot_id)).is_err() {
            let mut s = self.state.lock().unwrap();
            if let Some(sl) = s.slots.iter_mut().find(|sl| sl.id == slot_id) { sl.run = Run::Idle; }
        }
    }

    // Luồng chỉ sống khi màn đó còn việc; hết việc hoặc đóng thẻ thì thoát.
    fn slot_loop(self: &Arc<Self>, slot_id: u64) {
        loop {
            let (screen, internal, mut write, mut max, delta, generation) = {
                let mut s = self.state.lock().unwrap();
                loop {
                    let open = s.open;
                    let Some(idx) = s.slots.iter().position(|sl| sl.id == slot_id) else { return };
                    let sl = &mut s.slots[idx];
                    if !open { sl.read_at = None; }
                    if !sl.light.available() { (sl.write, sl.read_at) = (None, None); }
                    let now = Instant::now();
                    let gap = sl.last_done.map_or(Duration::ZERO, |at| {
                        self.timing.gap.saturating_sub(now.saturating_duration_since(at))
                    });
                    let wait = if sl.write.is_some() || sl.delta != 0 {
                        gap
                    } else if let Some(at) = sl.read_at {
                        at.saturating_duration_since(now).max(gap)
                    } else {
                        sl.run = Run::Idle;
                        return;
                    };
                    if !wait.is_zero() {
                        s = self.wake.wait_timeout(s, wait).unwrap().0;
                        continue;
                    }
                    let Some(internal) = sl.internal else {
                        (sl.write, sl.read_at, sl.run) = (None, None, Run::Idle);
                        return;
                    };
                    let (write, max) = (sl.write.take(), sl.light.max);
                    (sl.read_at, sl.run) = (None, Run::Busy(now));
                    let (delta, generation) = (std::mem::take(&mut sl.delta), sl.generation);
                    break (s.screens[idx].clone(), internal, write, max, delta, generation);
                }
            };

            let result = if delta == 0 {
                (self.driver)(&screen, internal, write, &mut max)
            } else {
                let base = write.or_else(|| (self.driver)(&screen, internal, None, &mut max));
                write = base.map(|v| i32::from(v).saturating_add(delta).clamp(0, 100) as u8);
                write.and_then(|v| (self.driver)(&screen, internal, Some(v), &mut max))
            };
            if delta != 0 && let Some(v) = result {
                (self.emit)(Event::BrightnessWheel(v));
            }

            let ev = {
                let mut s = self.state.lock().unwrap();
                let now = Instant::now();
                let Some(idx) = s.slots.iter().position(|sl| sl.id == slot_id) else { return };
                let open = s.open;
                let (failed_write, pending_write) = {
                    let sl = &mut s.slots[idx];
                    if sl.generation != generation {
                        sl.run = Run::Active;
                        sl.light.hung = false;
                        if open && sl.internal.is_some() { sl.read_at = Some(now); }
                        continue;
                    }
                    (sl.run, sl.last_done, sl.light.max) = (Run::Active, Some(now), max);
                    sl.light.record(result);
                    // Đọc lại sau khi ghi, và thử lại khi màn chưa trả lời (vừa bật, còn đang ngủ).
                    let again = write.is_some() || result.is_none();
                    if again && open && sl.write.is_none() && sl.light.available() && !sl.light.hung {
                        sl.read_at = Some(now + self.timing.readback);
                    }
                    (write.is_some() && result.is_none() && !sl.light.hung, sl.write.is_some())
                };
                s.check_hung(now, self.timing.hang);
                if (!open && write.is_some()) || failed_write { s.last = None; }
                if pending_write { None } else { s.take_event() }
            };
            if let Some(d) = ev { (self.emit)(Event::Displays(Some(d))); }
        }
    }
}

struct ThemeWatchCtx { hkey: isize, event: isize, dead: AtomicBool, worker: Worker, shared: Arc<Shared> }

/// Theo dõi `AppsUseLightTheme` bằng `RegNotifyChangeKeyValue` + thread-pool wait, không sinh luồng.
struct ThemeWatch { ctx: Arc<ThemeWatchCtx>, wait_handle: isize }

impl ThemeWatch {
    fn start(worker: Worker, shared: Arc<Shared>) -> Option<Self> {
        let (mut hkey, mut wait_h) = (HKEY::default(), HANDLE::default());
        // SAFETY: Mở khoá registry chỉ đọc với quyền nhận thông báo thay đổi.
        if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PERSONALIZE, Some(0), KEY_READ | KEY_NOTIFY, &mut hkey) } != ERROR_SUCCESS {
            return None;
        }
        // SAFETY: Tạo sự kiện auto-reset vô danh cho RegNotifyChangeKeyValue.
        let Ok(event) = (unsafe { CreateEventW(None, false, false, PCWSTR::null()) }) else {
            // SAFETY: Đóng khoá vừa mở khi tạo sự kiện thất bại.
            unsafe { let _ = RegCloseKey(hkey); }
            return None;
        };
        let ctx = Arc::new(ThemeWatchCtx { hkey: hkey.0 as isize, event: event.0 as isize, dead: AtomicBool::new(false), worker, shared });
        let mut watch = Self { ctx, wait_handle: 0 };
        // SAFETY: Chờ trên thread pool Windows; Drop gọi UnregisterWaitEx(INVALID_HANDLE_VALUE) trước khi đóng handle và thả ctx.
        let armed = arm_theme_notify(&watch.ctx)
            && unsafe {
                RegisterWaitForSingleObject(&mut wait_h, event, Some(theme_wait_cb), Some(Arc::as_ptr(&watch.ctx) as *const c_void), INFINITE, WT_EXECUTEDEFAULT)
            }
            .is_ok();
        armed.then(|| { watch.wait_handle = wait_h.0 as isize; watch })
    }
}

fn arm_theme_notify(ctx: &ThemeWatchCtx) -> bool {
    let filter = REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_THREAD_AGNOSTIC;
    // SAFETY: REG_NOTIFY_THREAD_AGNOSTIC giữ đăng ký độc lập với tuổi đời luồng thread-pool gọi nó.
    unsafe {
        RegNotifyChangeKeyValue(HKEY(ctx.hkey as *mut c_void), false, filter, Some(HANDLE(ctx.event as *mut c_void)), true) == ERROR_SUCCESS
    }
}

unsafe extern "system" fn theme_wait_cb(param: *mut c_void, _timed_out: u8) {
    if param.is_null() { return; }
    // SAFETY: Con trỏ trỏ tới Arc<ThemeWatchCtx> sống cho tới sau UnregisterWaitEx trong Drop.
    let ctx = unsafe { &*(param as *const ThemeWatchCtx) };
    if ctx.dead.load(Ordering::Acquire) { return; }
    let _ = arm_theme_notify(ctx);
    refresh(&ctx.worker, &ctx.shared, None, false);
}

impl Drop for ThemeWatch {
    fn drop(&mut self) {
        self.ctx.dead.store(true, Ordering::Release);
        if self.wait_handle != 0 {
            let wh = HANDLE(std::mem::take(&mut self.wait_handle) as *mut c_void);
            // SAFETY: Chờ mọi callback đang chạy kết thúc trước khi đóng HKEY và thả ctx.
            unsafe { let _ = UnregisterWaitEx(wh, Some(INVALID_HANDLE_VALUE)); }
        }
        // SAFETY: Đóng khoá registry (huỷ RegNotifyChangeKeyValue) và handle sự kiện sau UnregisterWaitEx.
        unsafe {
            if self.ctx.hkey != 0 { let _ = RegCloseKey(HKEY(self.ctx.hkey as *mut c_void)); }
            if self.ctx.event != 0 { let _ = CloseHandle(HANDLE(self.ctx.event as *mut c_void)); }
        }
    }
}

fn ddc(screen: &Screen, write: Option<u8>, max: &mut u32) -> Option<u8> {
    const BRIGHTNESS: u8 = 0x10;
    let monitor = HMONITOR(screen.handle as _);
    let mut count = 0;
    // SAFETY: Windows kiểm tra HMONITOR, mảng đúng số phần tử và được giải phóng sau lần dùng cuối.
    unsafe {
        GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, &mut count).ok()?;
        // Không đổi nhầm màn khi một nguồn điều khiển nhiều đích.
        if count != 1 { return None; }
        let mut physical = [PHYSICAL_MONITOR::default()];
        GetPhysicalMonitorsFromHMONITOR(monitor, &mut physical).ok()?;
        let handle = physical[0].hPhysicalMonitor;
        let mut value = 0;
        let result = if let Some(level) = write {
            (*max > 0 && SetVCPFeature(handle, BRIGHTNESS, raw(level, *max)) != 0).then_some(level)
        } else if GetVCPFeatureAndVCPFeatureReply(handle, BRIGHTNESS, None, &mut value, Some(max)) != 0 {
            percent(value, *max)
        } else {
            None
        };
        let _ = DestroyPhysicalMonitors(&physical);
        result
    }
}

fn wmi(write: Option<u8>) -> Option<u8> {
    // SAFETY: Luồng riêng, thả mọi đối tượng COM trước khi gọi CoUninitialize.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().ok()?;
        let result = wmi_light(write);
        CoUninitialize();
        result
    }
}

fn wmi_light(write: Option<u8>) -> Option<u8> {
    let empty = BSTR::new();
    // SAFETY: COM đã khởi tạo trên luồng này. Chuỗi và vùng nhận kết quả sống suốt từng lời gọi.
    unsafe {
        let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
        let svc = locator.ConnectServer(&BSTR::from(r"ROOT\WMI"), &empty, &empty, &empty, 0, &empty, None).ok()?;
        CoSetProxyBlanket(
            &svc, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, None, RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE,
        )
        .ok()?;
        let class = if write.is_some() { "WmiMonitorBrightnessMethods" } else { "WmiMonitorBrightness" };
        let query = BSTR::from(format!("SELECT * FROM {class} WHERE Active = TRUE"));
        let rows = svc
            .ExecQuery(&BSTR::from("WQL"), &query, WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)
            .ok()?;
        let (mut objects, mut count) = ([None, None], 0);
        if rows.Next(1000, &mut objects, &mut count) != windows::Win32::Foundation::S_FALSE || count != 1 {
            return None;
        }
        let obj = objects[0].as_ref()?;
        let mut v = VARIANT::default();
        let Some(level) = write else {
            obj.Get(w!("CurrentBrightness"), 0, &mut v, None, None).ok()?;
            return u32::try_from(&v).ok().filter(|n| *n <= 100).map(|n| n as u8);
        };
        obj.Get(w!("__PATH"), 0, &mut v, None, None).ok()?;
        let path = BSTR::try_from(&v).ok()?;
        let mut definition = None;
        svc.GetObject(&BSTR::from(class), Default::default(), None, Some(&mut definition), None).ok()?;
        let mut input = None;
        definition?.GetMethod(w!("WmiSetBrightness"), 0, &mut input, std::ptr::null_mut()).ok()?;
        let args = input?.SpawnInstance(0).ok()?;
        args.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0).ok()?;
        args.Put(w!("Brightness"), 0, &VARIANT::from(level), 0).ok()?;
        let mut output = None;
        let exec_ok = svc
            .ExecMethod(&path, &BSTR::from("WmiSetBrightness"), Default::default(), None, &args, Some(&mut output), None)
            .is_ok();
        let return_value = output.and_then(|out| {
            let mut code = VARIANT::default();
            out.Get(w!("ReturnValue"), 0, &mut code, None, None).ok()?;
            wmi_return_code(&code)
        });
        wmi_set_result(exec_ok, return_value, level)
    }
}

fn query_config(
    flags: QUERY_DISPLAY_CONFIG_FLAGS,
    mut topology: Option<&mut DISPLAYCONFIG_TOPOLOGY_ID>,
) -> Option<Vec<DISPLAYCONFIG_PATH_INFO>> {
    for _ in 0..3 {
        let (mut n, mut m) = (0, 0);
        // SAFETY: Cấp phát đủ mảng theo kích thước Windows trả về; topology chỉ khác null khi QDC_DATABASE_CURRENT.
        unsafe {
            if GetDisplayConfigBufferSizes(flags, &mut n, &mut m) != ERROR_SUCCESS { break; }
            let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); n as usize];
            let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); m as usize];
            let topo = topology.as_deref_mut().map(|t| t as *mut _);
            match QueryDisplayConfig(flags, &mut n, paths.as_mut_ptr(), &mut m, modes.as_mut_ptr(), topo) {
                ERROR_SUCCESS => { paths.truncate(n as usize); return Some(paths); }
                ERROR_INSUFFICIENT_BUFFER => continue,
                _ => break,
            }
        }
    }
    None
}

fn paths() -> Vec<DISPLAYCONFIG_PATH_INFO> { query_config(QDC_ALL_PATHS, None).unwrap_or_default() }

fn current_topology() -> Option<DISPLAYCONFIG_TOPOLOGY_ID> {
    let mut topo = DISPLAYCONFIG_TOPOLOGY_ID::default();
    query_config(QDC_DATABASE_CURRENT, Some(&mut topo)).map(|_| topo)
}

fn embedded(p: &DISPLAYCONFIG_PATH_INFO) -> bool {
    matches!(
        p.targetInfo.outputTechnology,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL
            | DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS
            | DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED
            | DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED
    )
}

fn active(p: &DISPLAYCONFIG_PATH_INFO) -> bool { p.flags & DISPLAYCONFIG_PATH_ACTIVE != 0 }

fn layout(paths: &[DISPLAYCONFIG_PATH_INFO], topology: Option<DISPLAYCONFIG_TOPOLOGY_ID>) -> Option<Layout> {
    let first = paths.iter().find(|p| active(p))?;
    let mut mode = None;
    for p in paths {
        if active(p) && (p.sourceInfo.id != first.sourceInfo.id || p.sourceInfo.adapterId != first.sourceInfo.adapterId) {
            return Some(Layout::Extend);
        }
        if p.targetInfo.id == first.targetInfo.id && p.targetInfo.adapterId == first.targetInfo.adapterId {
            continue;
        }
        if active(p) {
            mode = Some(Layout::Clone);
        } else if mode.is_none() && p.targetInfo.targetAvailable.as_bool() {
            mode = match topology {
                Some(DISPLAYCONFIG_TOPOLOGY_INTERNAL) => Some(Layout::Internal),
                Some(DISPLAYCONFIG_TOPOLOGY_EXTERNAL) => Some(Layout::External),
                _ => None,
            };
        }
    }
    mode
}

fn matches_source(screen: &Screen, p: &DISPLAYCONFIG_PATH_INFO) -> bool {
    let mut name = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
            size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
            adapterId: p.sourceInfo.adapterId,
            id: p.sourceInfo.id,
        },
        ..Default::default()
    };
    // SAFETY: Header đứng đầu cấu trúc đúng loại và kích thước.
    unsafe {
        DisplayConfigGetDeviceInfo(&mut name.header) == 0
            && name.viewGdiDeviceName.iter().copied().take_while(|c| *c != 0).eq(screen.device.encode_utf16())
    }
}

fn is_internal(screen: &Screen, paths: &[DISPLAYCONFIG_PATH_INFO]) -> bool {
    paths.iter().any(|p| active(p) && embedded(p) && matches_source(screen, p))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Target { low: u32, high: i32, id: u32 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ColorMode { Sdr, Hdr, Unknown }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Route { Wmi, Ddc, SdrWhite(Target), Unavailable }

fn choose_route(internal: bool, wmi_available: bool, mode: ColorMode, target: Option<Target>) -> Route {
    let Some(target) = target else { return Route::Unavailable };
    match mode {
        _ if internal && wmi_available => Route::Wmi,
        ColorMode::Hdr => Route::SdrWhite(target),
        ColorMode::Sdr if !internal => Route::Ddc,
        _ => Route::Unavailable,
    }
}

fn decode_color_mode(mode: u32) -> ColorMode {
    match mode {
        0 => ColorMode::Sdr,
        2 => ColorMode::Hdr,
        _ => ColorMode::Unknown,
    }
}

fn active_mode(target: Target) -> ColorMode {
    // SDK 26100, wingdi.h: DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO_2 chưa có trong windows 0.101.
    #[repr(C)]
    #[derive(Default)]
    struct Info2 {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
        flags: u32,
        encoding: u32,
        bits_per_channel: u32,
        active_mode: u32,
    }
    let mut info = Info2 {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_TYPE(15),
            size: size_of::<Info2>() as u32,
            adapterId: windows::Win32::Foundation::LUID { LowPart: target.low, HighPart: target.high },
            id: target.id,
        },
        ..Default::default()
    };
    // SAFETY: header là trường đầu của gói repr(C) đúng kích thước, sống đến khi hàm trả về.
    if unsafe { DisplayConfigGetDeviceInfo(&mut info.header) } == 0 {
        decode_color_mode(info.active_mode)
    } else {
        ColorMode::Unknown
    }
}

/// Windows reports SDR white in thousandths of one linear scRGB unit (80 nits).
pub(crate) fn sdr_white_level(screen: &Screen) -> Option<f32> {
    let paths = query_config(QDC_ONLY_ACTIVE_PATHS, None)?;
    let mut matches = paths.iter().filter(|p| active(p) && matches_source(screen, p));
    let target = &matches.next()?.targetInfo;
    // A cloned source has no unique physical white level.
    if matches.next().is_some() { return None; }
    let mut white = DISPLAYCONFIG_SDR_WHITE_LEVEL {
        header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
            size: size_of::<DISPLAYCONFIG_SDR_WHITE_LEVEL>() as u32,
            adapterId: target.adapterId,
            id: target.id,
        },
        SDRWhiteLevel: 0,
    };
    // SAFETY: The header is the first field of the correctly sized output packet.
    let status = unsafe { DisplayConfigGetDeviceInfo(&mut white.header) };
    (status == 0 && white.SDRWhiteLevel > 0).then_some(white.SDRWhiteLevel as f32 / 1000.0)
}

fn screen_brightness(screen: &Screen, internal: bool, write: Option<u8>, max: &mut u32) -> Option<u8> {
    // Tra lại cả khi ghi: HDR có thể vừa đổi, một nguồn GDI có thể đang chiếu ra hai màn.
    let paths = query_config(QDC_ONLY_ACTIVE_PATHS, None)?;
    let mut matches = paths.iter().filter(|p| active(p) && matches_source(screen, p));
    let path = matches.next()?;
    if matches.next().is_some() || embedded(path) != internal { return None; }
    let t = &path.targetInfo;
    let target = Target { low: t.adapterId.LowPart, high: t.adapterId.HighPart, id: t.id };
    let mode = active_mode(target);
    // Chỉ dùng WMI cho màn trong, không thử ghi sang đường khác nếu WMI lỗi.
    let panel = if internal { wmi(write) } else { None };
    match choose_route(internal, panel.is_some(), mode, Some(target)) {
        Route::Wmi => panel,
        Route::Ddc => ddc(screen, write, max),
        // Chưa có API ghi SDR white. Không giả lập bằng DDC hay trả về mức vừa yêu cầu.
        Route::SdrWhite(_) | Route::Unavailable => None,
    }
}

fn set_layout(mode: Layout) {
    let flag = match mode {
        Layout::Internal => SDC_TOPOLOGY_INTERNAL,
        Layout::External => SDC_TOPOLOGY_EXTERNAL,
        Layout::Clone => SDC_TOPOLOGY_CLONE,
        Layout::Extend => SDC_TOPOLOGY_EXTEND,
    };
    // SAFETY: Windows chọn cấu hình đã lưu, không truyền mảng đường dẫn. Lỗi thì đọc lại trạng thái cũ.
    unsafe {
        if SetDisplayConfig(None, None, SDC_VALIDATE | flag) == 0 {
            let _ = SetDisplayConfig(None, None, SDC_APPLY | flag);
        }
    }
}

fn rounded(hz: u32) -> u32 { if hz == 59 { 60 } else { hz } }

fn rates(hz: impl IntoIterator<Item = u32>) -> Vec<u32> {
    let mut result: Vec<_> = hz.into_iter().filter(|v| *v >= 30).map(rounded).collect();
    result.sort_unstable();
    result.dedup();
    result
}

fn mode(device: PCWSTR, index: ENUM_DISPLAY_SETTINGS_MODE) -> Option<DEVMODEW> {
    let mut m = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    // SAFETY: Tên thiết bị có NUL, dmSize khớp vùng ghi và không yêu cầu dữ liệu riêng.
    unsafe { EnumDisplaySettingsExW(device, index, &mut m, Default::default()).as_bool().then_some(m) }
}

fn mode_matches(candidate: &DEVMODEW, current: &DEVMODEW) -> bool {
    // SAFETY: Cả hai DEVMODEW là chế độ màn hình, dùng nhánh hiển thị của union.
    let (c_orient, cur_orient, c_flags, cur_flags) = unsafe {
        (
            candidate.Anonymous1.Anonymous2.dmDisplayOrientation,
            current.Anonymous1.Anonymous2.dmDisplayOrientation,
            candidate.Anonymous2.dmDisplayFlags,
            current.Anonymous2.dmDisplayFlags,
        )
    };
    candidate.dmPelsWidth == current.dmPelsWidth
        && candidate.dmPelsHeight == current.dmPelsHeight
        && candidate.dmBitsPerPel == current.dmBitsPerPel
        && c_orient == cur_orient
        && c_flags == cur_flags
        && (c_flags & DM_INTERLACED.0) == 0
}

fn frequencies_from(modes: impl IntoIterator<Item = DEVMODEW>, current: &DEVMODEW) -> Vec<u32> {
    let mut result: Vec<u32> = modes.into_iter().filter(|m| mode_matches(m, current)).map(|m| m.dmDisplayFrequency).collect();
    result.sort_unstable();
    result.dedup();
    result
}

fn frequencies(device: PCWSTR, current: &DEVMODEW) -> Vec<u32> {
    frequencies_from((0..).map_while(|i| mode(device, ENUM_DISPLAY_SETTINGS_MODE(i))), current)
}

fn panel(monitor: usize, screen: &Screen) -> Panel {
    let name = BSTR::from(&screen.device);
    let device = PCWSTR(name.as_ptr());
    let current = mode(device, ENUM_CURRENT_SETTINGS);
    let info = &screen.info;
    Panel {
        monitor,
        w: current.map_or(info.rect.w.max(0) as u32, |m| m.dmPelsWidth),
        h: current.map_or(info.rect.h.max(0) as u32, |m| m.dmPelsHeight),
        hz: rounded(current.map_or(info.hz, |m| m.dmDisplayFrequency)),
        rates: current.map_or_else(Vec::new, |m| rates(frequencies(device, &m))),
        brightness: None,
    }
}

fn apply_rate(device: PCWSTR, current: &mut DEVMODEW, flags: CDS_TYPE) {
    current.dmFields = DM_DISPLAYFREQUENCY;
    // SAFETY: Đổi hoặc lưu tần số của thiết bị vừa liệt kê sau khi Windows chấp nhận chế độ thử.
    unsafe {
        if ChangeDisplaySettingsExW(device, Some(current), None, CDS_TEST, None) == DISP_CHANGE_SUCCESSFUL {
            let _ = ChangeDisplaySettingsExW(device, Some(current), None, flags, None);
        }
    }
}

fn change_rate(screen: &Screen, hz: u32) {
    let name = BSTR::from(&screen.device);
    let device = PCWSTR(name.as_ptr());
    let Some(mut current) = mode(device, ENUM_CURRENT_SETTINGS) else { return };
    let Some(actual) = frequencies(device, &current).into_iter().filter(|v| *v >= 30 && rounded(*v) == hz).max() else { return };
    current.dmDisplayFrequency = actual;
    apply_rate(device, &mut current, CDS_TYPE(0));
}

fn keep_rate(screen: &Screen) {
    let name = BSTR::from(&screen.device);
    let device = PCWSTR(name.as_ptr());
    let Some(mut current) = mode(device, ENUM_CURRENT_SETTINGS) else { return };
    apply_rate(device, &mut current, CDS_UPDATEREGISTRY);
}

const PERSONALIZE: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
const THEME: PCWSTR = w!("AppsUseLightTheme");

pub(super) fn dark() -> bool {
    let mut value = 1u32;
    // SAFETY: Chỉ nhận DWORD, vùng đích có đúng bốn byte.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER, PERSONALIZE, THEME, RRF_RT_REG_DWORD, None,
            Some((&raw mut value).cast()), Some(&mut 4),
        ) == ERROR_SUCCESS
            && value == 0
    }
}

fn set_dark(on: bool) {
    if dark() == on {
        return;
    }
    let value = u32::from(!on);
    // SAFETY: DWORD còn sống khi ghi, chuỗi thông báo tĩnh kết thúc bằng NUL.
    unsafe {
        if RegSetKeyValueW(HKEY_CURRENT_USER, PERSONALIZE, THEME, REG_DWORD.0, Some((&raw const value).cast()), 4) == ERROR_SUCCESS {
            let _ = SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w!("ImmersiveColorSet").as_ptr() as isize));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU8, AtomicUsize};
    use std::sync::mpsc;

    fn fake_screen(handle: isize, device: &str) -> Screen {
        let rect = pilune_core::data::Rect { x: 0, y: 0, w: 1920, h: 1080 };
        Screen {
            info: pilune_core::data::MonitorInfo { rect, scale: 1.0, hz: 60 },
            work: rect,
            handle,
            adapter: (1, 0),
            device: device.into(),
            key: String::new(),
        }
    }

    fn make_mode(w: u32, h: u32, bpp: u32, orient: u32, flags: u32, hz: u32) -> DEVMODEW {
        let mut m = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            dmPelsWidth: w,
            dmPelsHeight: h,
            dmBitsPerPel: bpp,
            dmDisplayFrequency: hz,
            ..Default::default()
        };
        m.Anonymous1.Anonymous2.dmDisplayOrientation = DEVMODE_DISPLAY_ORIENTATION(orient);
        m.Anonymous2.dmDisplayFlags = flags;
        m
    }

    fn seed_open(display: &Display, internals: &[bool], initial_brightness: &[Option<u8>], dark: bool) {
        let mut s = display.shared.state.lock().unwrap();
        let count = s.screens.len();
        s.open = true;
        for (i, sl) in s.slots.iter_mut().enumerate() {
            sl.internal = Some(internals[i]);
            sl.light.value = initial_brightness[i];
            sl.light.max = 100;
        }
        s.base = Some(Displays {
            list: (0..count)
                .map(|monitor| Panel { monitor, w: 1920, h: 1080, hz: 60, rates: vec![60, 144], brightness: None })
                .collect(),
            layout: (count > 1).then_some(Layout::Extend),
            laptop: internals.iter().any(|b| *b),
            internal: internals.iter().position(|&v| v),
            dark,
        });
        s.last = s.take_event();
    }

    fn wait_until(timeout: Duration, mut pred: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if pred() { return true; }
            std::thread::sleep(Duration::from_millis(5));
        }
        pred()
    }

    #[test]
    fn hdr_never_uses_ddc_and_follows_the_current_target() {
        use ColorMode::*;
        use Route::*;
        let a = Target { low: 1, high: 0, id: 7 };
        let b = Target { low: 2, high: 0, id: 7 };
        assert_eq!(choose_route(true, true, Hdr, Some(a)), Wmi);
        assert_eq!(choose_route(true, false, Hdr, Some(a)), SdrWhite(a));
        assert_eq!(choose_route(false, false, Sdr, Some(a)), Ddc);
        assert_eq!(choose_route(false, false, Hdr, Some(b)), SdrWhite(b));
        assert_eq!(choose_route(false, false, Sdr, Some(b)), Ddc);
        assert_eq!(choose_route(false, false, Unknown, Some(a)), Unavailable);
        assert_eq!(choose_route(false, false, Hdr, None), Unavailable);
        assert_eq!(choose_route(true, true, Hdr, None), Unavailable);
        assert_eq!(decode_color_mode(0), Sdr);
        assert_eq!(decode_color_mode(1), Unknown);
        assert_eq!(decode_color_mode(2), Hdr);
    }

    #[test]
    fn rates_are_unique_sorted_and_rounded() {
        assert_eq!(rates([144, 59, 60, 24, 30, 120, 144]), [30, 60, 120, 144]);
        assert_eq!(rates([59]), [60]);
    }

    #[test]
    fn percent_maps_to_the_monitor_range() {
        assert_eq!([0, 25, 100].map(|p| raw(p, 80)), [0, 20, 80]);
        assert_eq!(percent(60, 80), Some(75));
        assert_eq!(percent(1, 0), None);
    }

    #[test]
    fn wheel_works_with_card_closed() {
        let (tx, rx) = mpsc::channel();
        let driver = Arc::new(|_: &Screen, _: bool, write: Option<u8>, _: &mut u32| write.or(Some(49)));
        let display = Display::start_with(&Worker::start(), &[fake_screen(1, "A")],
            Arc::new(move |ev| { let _ = tx.send(ev); }), driver, TIMING);
        display.shared.state.lock().unwrap().slots[0].internal = Some(true);
        display.wheel(0, 2);
        assert!(matches!(rx.recv_timeout(Duration::from_secs(3)), Ok(Event::BrightnessWheel(51))));
    }

    #[test]
    fn newer_level_replaces_the_waiting_one() {
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let seen = Arc::new(Mutex::new(Vec::<u8>::new()));
        let (gate_d, seen_d) = (gate.clone(), seen.clone());
        let driver: BrightnessDriver = Arc::new(move |_screen, _internal, write, max| {
            *max = 100;
            if let Some(v) = write {
                seen_d.lock().unwrap().push(v);
                if v == 10 {
                    let (lock, cv) = &*gate_d;
                    let mut open = lock.lock().unwrap();
                    while !*open { open = cv.wait(open).unwrap(); }
                }
                Some(v)
            } else {
                Some(70)
            }
        });
        struct Release(Arc<(Mutex<bool>, Condvar)>);
        impl Drop for Release {
            fn drop(&mut self) { *self.0.0.lock().unwrap() = true; self.0.1.notify_all(); }
        }
        let guard = Release(gate);
        let timing = Timing { gap: Duration::from_millis(5), readback: Duration::from_millis(60), hang: Duration::from_secs(1) };
        let display = Display::start_with(&Worker::start(), &[fake_screen(1, "M0")], Arc::new(|_| {}), driver, timing);
        seed_open(&display, &[false], &[Some(50)], false);

        display.set(Set::Brightness(0, 10));
        assert!(wait_until(Duration::from_millis(200), || seen.lock().unwrap().as_slice() == [10]));
        display.set(Set::Brightness(0, 20));
        display.set(Set::Brightness(0, 70));
        drop(guard);

        assert!(wait_until(Duration::from_millis(300), || seen.lock().unwrap().as_slice() == [10, 70]));
    }

    #[test]
    fn a_silent_monitor_is_given_up_after_three_tries() {
        let mut light = Light::default();
        light.record(Some(40));
        for _ in 0..2 {
            light.record(None);
            assert_eq!(light.value, Some(40));
            assert!(light.available());
        }
        light.record(None);
        assert!(!light.available());
        assert_eq!(light.value, None);
    }

    #[test]
    fn a_monitor_that_does_not_answer_is_asked_again_and_gets_a_new_chance_every_open() {
        let (reads, awake) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)));
        let (reads_d, awake_d) = (reads.clone(), awake.clone());
        let driver: BrightnessDriver = Arc::new(move |_screen, _internal, _write, max| {
            *max = 100;
            reads_d.fetch_add(1, Ordering::SeqCst);
            awake_d.load(Ordering::SeqCst).then_some(70)
        });
        let timing = Timing { gap: Duration::from_millis(1), readback: Duration::from_millis(10), hang: Duration::from_secs(1) };
        let display = Display::start_with(&Worker::start(), &[fake_screen(1, "M0")], Arc::new(|_| {}), driver, timing);
        let idle = || display.shared.state.lock().unwrap().slots[0].run == Run::Idle;
        let shown = || display.shared.state.lock().unwrap().slots[0].light.shown();

        display.watch(Some(ControlPage::Main));
        assert!(wait_until(Duration::from_secs(1), || reads.load(Ordering::SeqCst) == 3 && idle()));
        std::thread::sleep(Duration::from_millis(40));
        assert_eq!((reads.load(Ordering::SeqCst), shown()), (3, None), "im ba lần thì thôi, không hỏi mãi");

        display.watch(None);
        awake.store(true, Ordering::SeqCst);
        display.watch(Some(ControlPage::Main));
        assert!(wait_until(Duration::from_secs(1), || shown() == Some(70) && idle()));
        assert_eq!(reads.load(Ordering::SeqCst), 4);
    }

    #[test]
    fn wmi_accepts_missing_output_or_return_value() {
        assert_eq!(wmi_set_result(true, None, 65), Some(65));
        assert_eq!(wmi_set_result(true, Some(0), 65), Some(65));
        assert_eq!(wmi_set_result(true, Some(1), 65), None);
        assert_eq!(wmi_set_result(true, Some(-1), 65), None);
        assert_eq!(wmi_set_result(false, None, 65), None);
        assert_eq!(wmi_return_code(&VARIANT::default()), None);
        assert_eq!(wmi_return_code(&VARIANT::from(0u32)), Some(0));
        assert_eq!(wmi_return_code(&VARIANT::from(5u32)), Some(5));
        assert_eq!(wmi_return_code(&VARIANT::from(-1i32)), Some(-1));
    }

    #[test]
    fn frequencies_filter_bits_orientation_and_interlaced() {
        let current = make_mode(1920, 1080, 32, 0, 0, 60);
        let modes = [
            make_mode(1920, 1080, 32, 0, 0, 144),
            make_mode(1920, 1080, 32, 0, 0, 60),
            make_mode(1920, 1080, 32, 0, 0, 144),              // trùng
            make_mode(1920, 1080, 16, 0, 0, 75),               // khác số bit màu
            make_mode(1920, 1080, 32, 1, 0, 90),               // khác chiều xoay
            make_mode(1920, 1080, 32, 0, DM_INTERLACED.0, 50), // quét xen kẽ
            make_mode(2560, 1440, 32, 0, 0, 120),              // khác kích thước
            make_mode(1920, 1080, 32, 0, 0, 120),
        ];
        assert_eq!(frequencies_from(modes, &current), [60, 120, 144]);
    }

    #[test]
    fn layout_from_paths() {
        let mut a = DISPLAYCONFIG_PATH_INFO { flags: DISPLAYCONFIG_PATH_ACTIVE, ..Default::default() };
        a.targetInfo.outputTechnology = DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL;
        let mut b = a;
        b.targetInfo.id = 1;
        b.targetInfo.outputTechnology = DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HDMI;
        assert_eq!(layout(&[a], Some(DISPLAYCONFIG_TOPOLOGY_INTERNAL)), None);
        assert_eq!(layout(&[a, b], Some(DISPLAYCONFIG_TOPOLOGY_CLONE)), Some(Layout::Clone));
        b.sourceInfo.id = 1;
        assert_eq!(layout(&[a, b], Some(DISPLAYCONFIG_TOPOLOGY_EXTEND)), Some(Layout::Extend));
        b.flags = 0;
        b.targetInfo.targetAvailable = true.into();
        assert_eq!(layout(&[a, b], Some(DISPLAYCONFIG_TOPOLOGY_INTERNAL)), Some(Layout::Internal));
        a.flags = 0;
        a.targetInfo.targetAvailable = true.into();
        b.flags = DISPLAYCONFIG_PATH_ACTIVE;
        assert_eq!(layout(&[a, b], Some(DISPLAYCONFIG_TOPOLOGY_EXTERNAL)), Some(Layout::External));
    }

    #[test]
    fn layout_for_desktop_without_embedded_screen_uses_topology() {
        let mut a = DISPLAYCONFIG_PATH_INFO { flags: DISPLAYCONFIG_PATH_ACTIVE, ..Default::default() };
        a.targetInfo.outputTechnology = DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EXTERNAL;
        let mut b = a;
        b.targetInfo.id = 1;
        b.targetInfo.outputTechnology = DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HDMI;

        assert_eq!(layout(&[a], Some(DISPLAYCONFIG_TOPOLOGY_INTERNAL)), None);
        assert_eq!(layout(&[a, b], Some(DISPLAYCONFIG_TOPOLOGY_CLONE)), Some(Layout::Clone));
        b.sourceInfo.id = 1;
        assert_eq!(layout(&[a, b], Some(DISPLAYCONFIG_TOPOLOGY_EXTEND)), Some(Layout::Extend));
        // Máy bàn không có màn liền: chỉ bật 1 màn thì dựa vào QDC_DATABASE_CURRENT.
        b.flags = 0;
        b.targetInfo.targetAvailable = true.into();
        assert_eq!(layout(&[a, b], Some(DISPLAYCONFIG_TOPOLOGY_INTERNAL)), Some(Layout::Internal));
        assert_eq!(layout(&[a, b], Some(DISPLAYCONFIG_TOPOLOGY_EXTERNAL)), Some(Layout::External));
        assert_eq!(layout(&[a, b], None), None);
    }

    #[test]
    fn hung_monitor_hides_only_itself_never_spawns_second_thread_and_recovers() {
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let m0_calls = Arc::new(AtomicUsize::new(0));
        let m1_internal = Arc::new(AtomicBool::new(false));
        let m1_level = Arc::new(AtomicU8::new(50));

        let (gate_d, m0_d, m1_int, m1_lv) = (gate.clone(), m0_calls.clone(), m1_internal.clone(), m1_level.clone());
        let driver: BrightnessDriver = Arc::new(move |screen, internal, write, max| {
            *max = 100;
            if screen.device == "M0" {
                m0_d.fetch_add(1, Ordering::SeqCst);
                let (lock, cv) = &*gate_d;
                let mut open = lock.lock().unwrap();
                while !*open { open = cv.wait(open).unwrap(); }
                return Some(write.unwrap_or(45));
            }
            m1_int.store(internal, Ordering::SeqCst);
            if let Some(v) = write { m1_lv.store(v, Ordering::SeqCst); Some(v) } else { Some(m1_lv.load(Ordering::SeqCst)) }
        });

        struct Release(Arc<(Mutex<bool>, Condvar)>);
        impl Drop for Release {
            fn drop(&mut self) { *self.0.0.lock().unwrap() = true; self.0.1.notify_all(); }
        }
        let guard = Release(gate);

        let (tx, rx) = mpsc::channel();
        let timing = Timing { gap: Duration::from_millis(5), readback: Duration::from_millis(60), hang: Duration::from_millis(80) };
        let screens = [fake_screen(1, "M0"), fake_screen(2, "M1")];
        let display = Display::start_with(
            &Worker::start(),
            &screens,
            Arc::new(move |e| if let Event::Displays(Some(d)) = e { let _ = tx.send(d); }),
            driver,
            timing,
        );
        // M0 là màn rời (DDC/CI), M1 là màn liền (WMI) — tách luồng hoàn toàn.
        seed_open(&display, &[false, true], &[Some(60), Some(50)], false);

        display.set(Set::Brightness(0, 30));
        assert!(wait_until(Duration::from_millis(200), || m0_calls.load(Ordering::SeqCst) == 1));
        // Màn 1 (WMI) vẫn nhận lệnh ngay dù màn 0 (DDC/CI) đang treo.
        display.set(Set::Brightness(1, 75));
        let ev1 = rx.recv_timeout(Duration::from_millis(250)).unwrap();
        assert_eq!(ev1.list[1].brightness, Some(75));
        assert!(m1_internal.load(Ordering::SeqCst));

        // Quá hạn treo: kéo tiếp trên màn 0 (hoặc màn 1 xong việc) phải ẩn riêng màn 0 và không sinh luồng thứ hai.
        std::thread::sleep(Duration::from_millis(90));
        display.set(Set::Brightness(0, 40));
        display.shared.queue_reads();
        let mut saw_m0_hidden = false;
        let deadline = Instant::now() + Duration::from_millis(250);
        while Instant::now() < deadline {
            match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(d) if d.list[0].brightness.is_none() && d.list[1].brightness == Some(75) => {
                    saw_m0_hidden = true;
                    break;
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
        assert!(saw_m0_hidden, "quá hạn treo phải ẩn thanh độ sáng của riêng màn 0");
        assert_eq!(m0_calls.load(Ordering::SeqCst), 1);

        // Màn 0 trả lời lại -> thanh độ sáng của màn 0 hiện lại.
        drop(guard);
        let mut saw_m0_back = false;
        let deadline = Instant::now() + Duration::from_millis(250);
        while Instant::now() < deadline {
            match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(d) if d.list[0].brightness == Some(30) => { saw_m0_back = true; break; }
                Ok(_) => {}
                Err(_) => break,
            }
        }
        assert!(saw_m0_back, "màn 0 trả lời lại phải hiện lại thanh độ sáng");

        // Đóng thẻ: không còn luồng nào chờ.
        display.watch(None);
        assert!(
            wait_until(Duration::from_millis(250), || {
                display.shared.state.lock().unwrap().slots.iter().all(|sl| sl.run == Run::Idle)
            }),
            "đóng thẻ vẫn còn luồng chờ"
        );
    }

    #[test]
    fn dragging_reads_back_once_on_written_monitor_only() {
        let reads = Arc::new([AtomicUsize::new(0), AtomicUsize::new(0)]);
        let reads_d = reads.clone();
        let (tx, rx) = mpsc::channel();
        let (resume, gate) = mpsc::channel();
        let gate = Mutex::new(gate);
        let driver: BrightnessDriver = Arc::new(move |screen, _internal, write, max| {
            *max = 100;
            let idx = usize::from(screen.device == "M1");
            if let Some(v) = write {
                tx.send((idx, v)).unwrap();
                if v == 20 { gate.lock().unwrap().recv().unwrap(); }
                Some(v)
            } else {
                reads_d[idx].fetch_add(1, Ordering::SeqCst);
                Some(50)
            }
        });

        let timing = Timing { gap: Duration::from_millis(5), readback: Duration::from_millis(100), hang: Duration::from_secs(30) };
        let screens = [fake_screen(1, "M0"), fake_screen(2, "M1")];
        let display = Display::start_with(&Worker::start(), &screens, Arc::new(|_| {}), driver, timing);
        seed_open(&display, &[false, false], &[Some(10), Some(80)], false);

        // Lệnh đầu còn trong trình điều khiển suốt lúc kéo. Ba lệnh sau phải gộp thành 50.
        let limit = Duration::from_secs(10);
        display.set(Set::Brightness(0, 20));
        assert_eq!(rx.recv_timeout(limit).unwrap(), (0, 20));
        for level in [30, 40, 50] {
            display.set(Set::Brightness(0, level));
        }
        resume.send(()).unwrap();
        assert_eq!(rx.recv_timeout(limit).unwrap(), (0, 50));
        assert!(
            wait_until(limit, || {
                reads[0].load(Ordering::SeqCst) == 1 && display.shared.state.lock().unwrap().slots[0].run == Run::Idle
            }),
            "phải đọc lại 1 lần rồi thoát luồng"
        );
        assert!(rx.try_recv().is_err());
        assert_eq!(reads[0].load(Ordering::SeqCst), 1, "màn 0 phải đọc lại đúng 1 lần");
        assert_eq!(reads[1].load(Ordering::SeqCst), 0, "màn 1 không được bị đọc lại");
    }

    #[test]
    fn unchanged_event_is_skipped_and_brightness_never_overwrites_pending_change() {
        let driver: BrightnessDriver = Arc::new(|_screen, _internal, write, max| { *max = 100; Some(write.unwrap_or(60)) });
        let (tx, rx) = mpsc::channel();
        let timing = Timing { gap: Duration::from_millis(5), readback: Duration::from_millis(40), hang: Duration::from_secs(1) };
        let display = Display::start_with(
            &Worker::start(),
            &[fake_screen(1, "M0")],
            Arc::new(move |e| if let Event::Displays(Some(d)) = e { let _ = tx.send(d); }),
            driver,
            timing,
        );
        seed_open(&display, &[false], &[Some(40)], false);

        // Có thao tác đổi thiết đặt đang chạy (`base = None`, `last = None`): luồng độ sáng không được phát bản cũ.
        {
            let mut s = display.shared.state.lock().unwrap();
            (s.base, s.last) = (None, None);
        }
        display.set(Set::Brightness(0, 60));
        assert!(wait_until(Duration::from_secs(10), || {
            display.shared.state.lock().unwrap().slots[0].run == Run::Idle
        }));
        assert!(rx.try_recv().is_err(), "đang đổi thiết đặt không được phát bản cũ");

        // Khi `refresh` dựng xong `base` mới (nền tối = true, 144 Hz), bản phát gộp sẵn độ sáng mới (60).
        let ev = {
            let mut s = display.shared.state.lock().unwrap();
            s.base = Some(Displays {
                list: vec![Panel { monitor: 0, w: 1920, h: 1080, hz: 144, rates: vec![60, 144], brightness: None }],
                layout: None,
                laptop: false,
                internal: None,
                dark: true,
            });
            s.take_event()
        }
        .unwrap();
        assert!(ev.dark);
        assert_eq!(ev.list[0].hz, 144);
        assert_eq!(ev.list[0].brightness, Some(60));

        // Nội dung không đổi thì không phát thêm sự kiện.
        assert!(display.shared.state.lock().unwrap().take_event().is_none());
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn write_sent_right_before_closing_card_still_runs_and_thread_exits() {
        let written = Arc::new(Mutex::new(Vec::<u8>::new()));
        let reads = Arc::new(AtomicUsize::new(0));
        let (written_d, reads_d) = (written.clone(), reads.clone());
        let driver: BrightnessDriver = Arc::new(move |_screen, _internal, write, max| {
            *max = 100;
            if let Some(v) = write {
                std::thread::sleep(Duration::from_millis(25));
                written_d.lock().unwrap().push(v);
                Some(v)
            } else {
                reads_d.fetch_add(1, Ordering::SeqCst);
                Some(42)
            }
        });
        let (tx, rx) = mpsc::channel();
        let timing = Timing { gap: Duration::from_millis(5), readback: Duration::from_millis(400), hang: Duration::from_secs(1) };
        let display = Display::start_with(
            &Worker::start(),
            &[fake_screen(1, "M0")],
            Arc::new(move |e| if let Event::Displays(Some(d)) = e { let _ = tx.send(d); }),
            driver,
            timing,
        );
        seed_open(&display, &[false], &[Some(20)], false);

        display.set(Set::Brightness(0, 42));
        display.watch(None);

        assert!(
            wait_until(Duration::from_millis(250), || {
                written.lock().unwrap().as_slice() == [42] && display.shared.state.lock().unwrap().slots[0].run == Run::Idle
            }),
            "lệnh ghi trước lúc đóng thẻ phải chạy xong và luồng phải thoát ngay"
        );
        assert_eq!(reads.load(Ordering::SeqCst), 0, "thẻ đã đóng không được chờ đọc lại");
        assert!(rx.recv_timeout(Duration::from_millis(40)).is_err());
    }

    #[test]
    fn reads_every_screen_once() {
        let screens = crate::screens::screens().unwrap();
        let (tx, rx) = mpsc::channel();
        let display = Display::start(
            &Worker::start(),
            &screens,
            Arc::new(move |e| if let Event::Displays(Some(d)) = e { let _ = tx.send(d); }),
        );
        display.watch(Some(ControlPage::Wifi));
        assert!(rx.recv_timeout(Duration::from_millis(60)).is_err());
        assert!(display.theme_watch.lock().unwrap().is_none());

        let start = Instant::now();
        display.watch(Some(ControlPage::Main));
        assert!(display.theme_watch.lock().unwrap().is_some());

        let first = rx.recv_timeout(Duration::from_millis(900)).unwrap();
        assert_eq!(first.list.len(), screens.len());
        let mut prev = first;
        let mut updates = 0usize;
        while let Ok(next) = rx.recv_timeout(Duration::from_millis(250)) {
            assert_eq!(next.list.len(), screens.len());
            assert_ne!(next, prev, "không được phát hai bản Event::Displays giống nhau liên tiếp");
            prev = next;
            updates += 1;
            assert!(updates <= screens.len());
        }
        eprintln!(
            "screens={} updates={} topology={:?} layout={:?} elapsed_ms={}",
            screens.len(),
            updates,
            current_topology(),
            prev.layout,
            start.elapsed().as_millis()
        );
        assert!(start.elapsed() < Duration::from_secs(1));
        display.watch(None);
        assert!(display.theme_watch.lock().unwrap().is_none());
        assert!(rx.recv_timeout(Duration::from_millis(60)).is_err());
    }
}
