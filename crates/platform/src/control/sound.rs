//! Âm thanh theo sự kiện. Chỉ giữ luồng COM MTA khi trang cần nó.
use crate::{
    status::volume_from_scalar,
    worker::{self, Worker},
};
use pilune_core::{
    data::{AppSound, DeviceKind, Mic, Output, Pic, Sound},
    msg::{ControlPage, Emit, Event, Set, Sys},
};
use std::{
    collections::HashMap,
    ffi::c_void,
    hash::{DefaultHasher, Hash, Hasher},
    ptr::null,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::{self, Receiver, Sender},
    },
};
use windows::{
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Foundation::{CloseHandle, E_NOINTERFACE, E_POINTER, FILETIME, PROPERTYKEY, S_OK},
        Media::Audio::{Endpoints::*, *},
        System::{
            Com::{StructuredStorage::*, *},
            Threading::{
                GetProcessTimes, OpenProcess, PROCESS_NAME_FORMAT,
                PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
            },
        },
    },
    core::{BOOL, GUID, HRESULT, HSTRING, IUnknown, IUnknown_Vtbl, Interface, PCWSTR, PWSTR, Result},
};

enum Job {
    Refresh,
    Rebuild,
    Set(Set),
    Stop,
}

#[derive(Debug, Default, PartialEq)]
struct Batch {
    sets: Vec<Set>,
    rebuild: bool,
    refresh: bool,
    stop: bool,
}

fn coalesce(first: Job, rest: impl IntoIterator<Item = Job>) -> Batch {
    let mut batch = Batch::default();
    for job in std::iter::once(first).chain(rest) {
        match job {
            Job::Refresh => batch.refresh = true,
            Job::Rebuild => batch.rebuild = true,
            Job::Set(set) => batch.sets.push(set),
            Job::Stop => batch.stop = true,
        }
    }
    batch
}

fn watched_property(key: PROPERTYKEY) -> bool {
    key == PKEY_Device_FriendlyName || key == PKEY_AudioEndpoint_FormFactor
}

fn emit_if_changed<T: PartialEq + Clone>(
    last: &mut Option<T>,
    value: T,
    emit: impl FnOnce(T),
) -> bool {
    if last.as_ref() == Some(&value) {
        return false;
    }
    *last = Some(value.clone());
    emit(value);
    true
}

type ProcDesc = (String, Option<Pic>);

#[derive(Default)]
struct ProcCache {
    /// Lưu `(thời điểm tạo tiến trình, tên, biểu tượng)` theo `pid` để `pid` dùng lại không lấy nhầm tên cũ.
    entries: HashMap<u32, (u64, ProcDesc)>,
}

impl ProcCache {
    fn get(&self, pid: u32, started: u64) -> Option<ProcDesc> {
        let (s, desc) = self.entries.get(&pid)?;
        (*s == started).then(|| desc.clone())
    }

    fn put(&mut self, pid: u32, started: u64, info: Option<ProcDesc>) {
        let Some(desc) = info else {
            self.entries.remove(&pid);
            return;
        };
        if self.entries.len() >= 128 && !self.entries.contains_key(&pid) {
            self.entries.clear();
        }
        self.entries.insert(pid, (started, desc));
    }

    #[cfg(test)]
    fn get_or_load(
        &mut self,
        pid: u32,
        started: u64,
        load: impl FnOnce(u32) -> Option<ProcDesc>,
    ) -> Option<ProcDesc> {
        if let Some(hit) = self.get(pid, started) {
            return Some(hit);
        }
        let loaded = load(pid);
        self.put(pid, started, loaded.clone());
        loaded
    }
}

struct Watch {
    tx: Sender<Job>,
    closed: Arc<AtomicBool>,
}
impl Drop for Watch {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
        let _ = self.tx.send(Job::Stop);
    }
}
pub struct Mixer {
    emit: Emit,
    watch: Mutex<Option<Watch>>,
    cache: Arc<Mutex<ProcCache>>,
    last: Arc<Mutex<Option<Option<Sound>>>>,
}
impl Mixer {
    pub fn start(_worker: &Worker, emit: Emit) -> Self {
        Self {
            emit,
            watch: Mutex::new(None),
            cache: Arc::default(),
            last: Arc::default(),
        }
    }
    pub fn watch(&self, page: Option<ControlPage>) {
        let mut slot = self.watch.lock().unwrap();
        if !matches!(page, Some(ControlPage::Main | ControlPage::Sound)) {
            *slot = None;
            return;
        }
        if slot.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let watch = Watch { tx: tx.clone(), closed: Arc::default() };
        let closed = watch.closed.clone();
        let emit = self.emit.clone();
        let cache = self.cache.clone();
        let last = self.last.clone();
        if std::thread::Builder::new()
            .name("sound".into())
            .spawn(move || {
                // SAFETY: Luồng mới tự quản COM, mọi đối tượng được thả trước CoUninitialize.
                unsafe {
                    if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                        emit_sound(&emit, &last, &closed, None);
                        return;
                    }
                    if listen(tx, rx, &closed, &emit, &cache, &last).is_err()
                        && !closed.load(Ordering::Acquire)
                    {
                        emit_sound(&emit, &last, &closed, None);
                    }
                    CoUninitialize();
                }
            })
            .is_ok()
        {
            *slot = Some(watch)
        }
    }
    pub fn preset(&self, p: pilune_core::presets::Preset) {
        let emit = self.emit.clone();
        worker::aside(move || {
            if apply_preset(&p).is_err() {
                emit(Event::Say(pilune_core::tf!("Không dùng được thiết bị âm thanh cho {}", "Audio device unavailable for {}", p.name)));
            }
        });
    }

    pub fn set(&self, set: Set) {
        if let Some(w) = self.watch.lock().unwrap().as_ref() {
            let _ = w.tx.send(Job::Set(set));
        }
    }
}

fn emit_sound(
    emit: &Emit,
    last: &Mutex<Option<Option<Sound>>>,
    closed: &AtomicBool,
    sound: Option<Sound>,
) {
    let payload = {
        let mut slot = last.lock().unwrap();
        if closed.load(Ordering::Acquire) {
            None
        } else {
            let mut out = None;
            emit_if_changed(&mut slot, sound, |v| out = Some(v));
            out
        }
    };
    if let Some(v) = payload {
        emit(Event::Sound(v));
    }
}

fn listen(
    tx: Sender<Job>,
    rx: Receiver<Job>,
    closed: &Arc<AtomicBool>,
    emit: &Emit,
    cache: &Arc<Mutex<ProcCache>>,
    last: &Arc<Mutex<Option<Option<Sound>>>>,
) -> Result<()> {
    // SAFETY: Luồng MTA giữ cả bộ liệt kê và callback tới khi huỷ đăng ký.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let notify = callback::<IMMNotificationClient>(&DEVICES, &tx);
        devices.RegisterEndpointNotificationCallback(&notify)?;
        let mut state: Option<SessionList> = None;
        let mut first = Job::Rebuild;
        loop {
            let batch = coalesce(first, std::iter::from_fn(|| rx.try_recv().ok()));
            let need_state = !batch.sets.is_empty() || !batch.stop;
            if need_state && (batch.rebuild || state.is_none()) {
                state = Some(SessionList::new(&devices, &tx, cache, closed));
            }
            if !batch.sets.is_empty() {
                // Lõi đã cập nhật lạc quan khi bấm; xoá bản ghi gần nhất để phát lại trạng thái thật.
                *last.lock().unwrap() = None;
                let mut switched = false;
                for set in batch.sets {
                    if switched {
                        state = Some(SessionList::new(&devices, &tx, cache, closed));
                        switched = false;
                    }
                    let is_output = matches!(set, Set::Output(_));
                    if let Some(list) = &state {
                        list.apply(set);
                    }
                    if is_output {
                        switched = true;
                    }
                }
                if switched && !batch.stop {
                    state = Some(SessionList::new(&devices, &tx, cache, closed));
                }
            }
            if batch.stop {
                break;
            }
            if let Some(list) = &state
                && !closed.load(Ordering::Acquire)
            {
                let sound = list.snapshot();
                emit_sound(emit, last, closed, sound);
            }
            let Ok(next) = rx.recv() else { break };
            first = next;
        }
        drop(state);
        let _ = devices.UnregisterEndpointNotificationCallback(&notify);
    }
    Ok(())
}

fn kind(value: EndpointFormFactor) -> DeviceKind {
    if value == Speakers {
        DeviceKind::Speaker
    } else if value == Headphones || value == Headset {
        DeviceKind::Headphones
    } else if value == DigitalAudioDisplayDevice {
        DeviceKind::Monitor
    } else if value == Handset {
        DeviceKind::Phone
    } else {
        DeviceKind::Other
    }
}
fn take(s: PWSTR) -> Option<String> {
    if s.is_null() {
        return None;
    }
    // SAFETY: GetId và PropVariantToStringAlloc cấp chuỗi NUL bằng CoTaskMemAlloc.
    unsafe {
        let value = s.to_string().ok();
        CoTaskMemFree(Some(s.0.cast()));
        value
    }
}
fn describe(dev: &IMMDevice) -> Option<(String, DeviceKind)> {
    // SAFETY: Kho thuộc tính chỉ đọc. Dọn từng PROPVARIANT sau khi sao chép.
    unsafe {
        let store = dev.OpenPropertyStore(STGM_READ).ok()?;
        let mut v = store.GetValue(&PKEY_Device_FriendlyName).ok()?;
        let name = PropVariantToStringAlloc(&v).ok().and_then(take);
        let _ = PropVariantClear(&mut v);
        let mut form = UnknownFormFactor;
        if let Ok(mut v) = store.GetValue(&PKEY_AudioEndpoint_FormFactor) {
            if let Ok(n) = PropVariantToUInt32(&v) {
                form = EndpointFormFactor(n as i32);
            }
            let _ = PropVariantClear(&mut v);
        }
        Some((name?, kind(form)))
    }
}
fn process_info(pid: u32) -> Option<(u64, u64)> {
    // SAFETY: Chỉ truy vấn đường dẫn và thời điểm tạo tiến trình, đóng handle ngay khi xong.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut created = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        let times_ok = GetProcessTimes(h, &mut created, &mut exit, &mut kernel, &mut user).is_ok();
        let mut buf = vec![0u16; 32768];
        let mut n = buf.len() as u32;
        let name_ok =
            QueryFullProcessImageNameW(h, PROCESS_NAME_FORMAT(0), PWSTR(buf.as_mut_ptr()), &mut n)
                .is_ok();
        let _ = CloseHandle(h);
        if !times_ok || !name_ok {
            return None;
        }
        let mut hash = DefaultHasher::new();
        String::from_utf16(&buf[..n as usize]).ok()?.to_lowercase().hash(&mut hash);
        let started = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
        Some((hash.finish(), started))
    }
}

/// Đọc tên và biểu tượng ứng dụng qua Shell trên luồng STA riêng thay vì chạy trực tiếp trên luồng MTA.
fn describe_on_sta(pids: Vec<u32>, closed: &Arc<AtomicBool>) -> Vec<(u32, Option<ProcDesc>)> {
    let (tx, rx) = mpsc::sync_channel(1);
    let closed = closed.clone();
    worker::aside(move || {
        let mut out = Vec::with_capacity(pids.len());
        for pid in pids {
            if closed.load(Ordering::Acquire) {
                break;
            }
            out.push((pid, crate::apps::describe_process(pid)));
        }
        let _ = tx.send(out);
    });
    rx.recv().unwrap_or_default()
}

fn merge(apps: &mut Vec<AppSound>, app: AppSound) {
    if let Some(prev) = apps.iter_mut().find(|a| a.id == app.id) {
        prev.level = prev.level.max(app.level);
        prev.muted &= app.muted;
    } else {
        apps.push(app)
    }
}
struct Session {
    control: IAudioSessionControl,
    volume: ISimpleAudioVolume,
    app: AppSound,
}
struct RawSession {
    control: IAudioSessionControl,
    volume: ISimpleAudioVolume,
    pid: u32,
    id: u64,
    started: u64,
}
fn raw_sessions(m: &IAudioSessionManager2) -> Vec<RawSession> {
    let mut raw = Vec::new();
    // SAFETY: Đọc các phiên trong cùng luồng COM với bộ quản lý.
    unsafe {
        if let Ok(all) = m.GetSessionEnumerator() {
            for i in 0..all.GetCount().unwrap_or_default() {
                if let Ok(control) = all.GetSession(i)
                    && let Ok(c) = control.cast::<IAudioSessionControl2>()
                    && c.IsSystemSoundsSession() != S_OK
                    && c.GetState().ok() != Some(AudioSessionStateExpired)
                    && let Ok(pid) = c.GetProcessId()
                    && let Some((id, started)) = process_info(pid)
                    && let Ok(volume) = control.cast::<ISimpleAudioVolume>()
                {
                    raw.push(RawSession { control, volume, pid, id, started });
                }
            }
        }
    }
    raw
}

fn default_sessions() -> Result<Vec<RawSession>> {
    // SAFETY: The caller initialized COM. All interfaces stay on this thread.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        Ok(raw_sessions(&manager))
    }
}

/// Chỉ tra phiên khi lăn, không giữ bộ trộn mở. Trình duyệt có thể phát từ tiến trình con cùng tệp exe.
pub fn wheel(windows: &[isize], delta: i32) -> Result<Option<u8>> {
    use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::GetWindowThreadProcessId};
    let _com = crate::status::ComGuard::init();
    // SAFETY: Chỉ lấy PID từ HWND, Windows kiểm tra handle. Các giao diện COM được thả trước guard.
    unsafe {
        let ids: Vec<_> = windows.iter().filter_map(|&w| {
            let mut pid = 0;
            GetWindowThreadProcessId(HWND(w as _), Some(&mut pid));
            process_info(pid).map(|(id, _)| id)
        }).collect();
        let sessions = default_sessions()?;
        let Some(active) = sessions.iter().find(|s| {
            ids.contains(&s.id) && s.control.GetState().ok() == Some(AudioSessionStateActive)
        }) else { return Ok(None) };
        let level = volume_from_scalar(active.volume.GetMasterVolume()?, false).level;
        let next = i32::from(level).saturating_add(delta).clamp(0, 100) as u8;
        for s in sessions.iter().filter(|s| s.id == active.id) {
            s.volume.SetMasterVolume(f32::from(next) / 100., null())?;
            if next > 0 { s.volume.SetMute(false, null())?; }
        }
        Ok(Some(next))
    }
}

/// Called on the media MTA only for unconfirmed browser playback. Include audio subprocesses.
pub(crate) fn audible(pid: u32) -> Result<bool> {
    let Some((id, _)) = process_info(pid) else { return Ok(false) };
    // SAFETY: All session and endpoint interfaces stay on the calling COM thread.
    unsafe {
        Ok(default_sessions()?.iter().any(|s| {
            s.id == id && s.control.GetState().ok() == Some(AudioSessionStateActive)
                && s.volume.GetMute().is_ok_and(|m| !m.as_bool())
                && s.control.cast::<IAudioMeterInformation>().and_then(|meter| meter.GetPeakValue()).is_ok_and(|v| v > 0.0001)
        }))
    }
}

struct SessionList {
    outputs: Vec<Output>,
    speaker: Option<IAudioEndpointVolume>,
    mic: Option<(String, IAudioEndpointVolume)>,
    manager: Option<IAudioSessionManager2>,
    sessions: Vec<Session>,
    created: IAudioSessionNotification,
    events: IAudioSessionEvents,
    level: IAudioEndpointVolumeCallback,
}
impl SessionList {
    fn new(
        devices: &IMMDeviceEnumerator,
        tx: &Sender<Job>,
        cache: &Arc<Mutex<ProcCache>>,
        closed: &Arc<AtomicBool>,
    ) -> Self {
        // SAFETY: Các giao diện COM đều được dùng trên cùng luồng MTA.
        unsafe {
            let render = devices.GetDefaultAudioEndpoint(eRender, eConsole).ok();
            let active = render.as_ref().and_then(|d| d.GetId().ok()).and_then(take);
            let mut outputs = vec![];
            if let Ok(all) = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) {
                for i in 0..all.GetCount().unwrap_or_default() {
                    if let Ok(d) = all.Item(i)
                        && let Some(id) = d.GetId().ok().and_then(take)
                        && let Some((name, kind)) = describe(&d)
                    {
                        outputs.push(Output { active: Some(&id) == active.as_ref(), id, name, kind });
                    }
                }
            }
            let level = callback::<IAudioEndpointVolumeCallback>(&LEVEL, tx);
            let mic = devices.GetDefaultAudioEndpoint(eCapture, eConsole).ok().and_then(|d| {
                let ep: IAudioEndpointVolume = d.Activate(CLSCTX_ALL, None).ok()?;
                let name = describe(&d)?.0;
                let _ = ep.RegisterControlChangeNotify(&level);
                Some((name, ep))
            });
            let speaker = render.as_ref().and_then(|d| d.Activate(CLSCTX_ALL, None).ok());
            let manager = render.and_then(|d| d.Activate(CLSCTX_ALL, None).ok());
            let mut list = Self {
                outputs,
                speaker,
                mic,
                manager,
                sessions: vec![],
                created: callback::<IAudioSessionNotification>(&CREATED, tx),
                events: callback::<IAudioSessionEvents>(&EVENTS, tx),
                level,
            };
            let mut raw = Vec::new();
            if let Some(m) = &list.manager {
                let _ = m.RegisterSessionNotification(&list.created);
                raw = raw_sessions(m);
            }
            list.populate(raw, cache, closed);
            list
        }
    }

    fn populate(
        &mut self,
        raw: Vec<RawSession>,
        cache: &Arc<Mutex<ProcCache>>,
        closed: &Arc<AtomicBool>,
    ) {
        let closing = closed.load(Ordering::Acquire);
        let mut by_id: HashMap<u64, ProcDesc> = HashMap::new();
        let mut missing: Vec<(u32, u64, u64)> = Vec::new();

        if !closing {
            let guard = cache.lock().unwrap();
            for r in &raw {
                if by_id.contains_key(&r.id) {
                    continue;
                }
                if let Some(hit) = guard.get(r.pid, r.started) {
                    by_id.insert(r.id, hit);
                } else if !missing.iter().any(|&(_, id, _)| id == r.id) {
                    missing.push((r.pid, r.id, r.started));
                }
            }
            drop(guard);
            missing.retain(|&(_, id, _)| !by_id.contains_key(&id));

            if !missing.is_empty() {
                let pids: Vec<u32> = missing.iter().map(|&(pid, _, _)| pid).collect();
                let loaded = describe_on_sta(pids, closed);
                let mut guard = cache.lock().unwrap();
                for ((_, id, started), (pid, info)) in missing.into_iter().zip(loaded) {
                    guard.put(pid, started, info.clone());
                    if let Some(val) = info {
                        by_id.insert(id, val);
                    }
                }
                for r in &raw {
                    if let Some(val) = by_id.get(&r.id)
                        && guard.get(r.pid, r.started).is_none()
                    {
                        guard.put(r.pid, r.started, Some(val.clone()));
                    }
                }
            }
        }

        for r in raw {
            let Some((name, icon)) = (if closing {
                Some((String::new(), None))
            } else {
                by_id.get(&r.id).cloned()
            }) else {
                continue;
            };
            // SAFETY: Giao diện thuộc danh sách đang dựng trên luồng MTA và sẽ gỡ trong `Drop`.
            unsafe {
                let _ = r.control.RegisterAudioSessionNotification(&self.events);
            }
            self.sessions.push(Session {
                control: r.control,
                volume: r.volume,
                app: AppSound { id: r.id, name, icon, level: 0, muted: false },
            });
        }
    }

    fn snapshot(&self) -> Option<Sound> {
        // SAFETY: Các giao diện thuộc danh sách còn sống, bỏ qua phiên vừa biến mất.
        unsafe {
            let mut apps = vec![];
            for s in &self.sessions {
                if let (Ok(v), Ok(m)) = (s.volume.GetMasterVolume(), s.volume.GetMute()) {
                    let value = volume_from_scalar(v, m.as_bool());
                    merge(&mut apps, AppSound { level: value.level, muted: value.muted, ..s.app.clone() });
                }
            }
            let mic = self.mic.as_ref().and_then(|(name, ep)| {
                let value = volume_from_scalar(ep.GetMasterVolumeLevelScalar().ok()?, ep.GetMute().ok()?.as_bool());
                Some(Mic { name: name.clone(), level: value.level, muted: value.muted })
            });
            if self.outputs.is_empty() && apps.is_empty() && mic.is_none() {
                return None;
            }
            Some(Sound { outputs: self.outputs.clone(), apps, mic })
        }
    }
    fn apply(&self, set: Set) {
        let scalar = |v: u8| f32::from(v.min(100)) / 100.;
        // SAFETY: Các endpoint còn tham chiếu, GUID ngữ cảnh là tuỳ chọn.
        unsafe {
            match set {
                Set::Output(id) => {
                    if self.outputs.iter().any(|o| o.id == id) && change_output(&id).is_err() {
                        worker::aside(|| {
                            let _ = crate::system::run(Sys::SettingsSound);
                        });
                    }
                }
                Set::Mute(on) => {
                    if let Some(ep) = &self.speaker {
                        let _ = ep.SetMute(on, null());
                    }
                }
                Set::MicMute(on) => {
                    if let Some((_, ep)) = &self.mic {
                        let _ = ep.SetMute(on, null());
                    }
                }
                Set::MicVolume(v) => {
                    if let Some((_, ep)) = &self.mic {
                        let _ = ep.SetMasterVolumeLevelScalar(scalar(v), null());
                    }
                }
                Set::AppVolume(id, v) => {
                    for s in self.sessions.iter().filter(|s| s.app.id == id) {
                        let _ = s.volume.SetMasterVolume(scalar(v), null());
                        if v > 0 {
                            let _ = s.volume.SetMute(false, null());
                        }
                    }
                }
                _ => {}
            }
        }
    }
}
impl Drop for SessionList {
    fn drop(&mut self) {
        // SAFETY: Gỡ đúng callback đã đăng ký trước khi thả giao diện.
        unsafe {
            if let Some(m) = &self.manager {
                let _ = m.UnregisterSessionNotification(&self.created);
            }
            for s in &self.sessions {
                let _ = s.control.UnregisterAudioSessionNotification(&self.events);
            }
            if let Some((_, ep)) = &self.mic {
                let _ = ep.UnregisterControlChangeNotify(&self.level);
            }
        }
    }
}

pub(super) fn mode_sound() -> Option<pilune_core::presets::Preset> {
    // SAFETY: The worker initializes COM and each interface stays on this thread.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let read = |device: &IMMDevice| {
            let ep: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
            Some(((ep.GetMasterVolumeLevelScalar().ok()? * 100.).round() as u8, ep.GetMute().ok()?.as_bool()))
        };
        let device = devices.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        let (level, muted) = read(&device)?;
        Some(pilune_core::presets::Preset {
            name: String::new(), device: String::new(), output: take(device.GetId().ok()?)?,
            level, muted, mic: devices.GetDefaultAudioEndpoint(eCapture, eConsole).ok().and_then(|d| read(&d)),
        })
    }
}

fn apply_preset(p: &pilune_core::presets::Preset) -> Result<()> {
    let scalar = |v: u8| f32::from(v.min(100)) / 100.;
    // SAFETY: COM is initialized on this worker. Keep both endpoints alive for the entire operation.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let all = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for i in 0..all.GetCount()? {
            let d = all.Item(i)?;
            if !p.matches_output(d.GetId().ok().and_then(take).as_deref()) { continue; }
            let speaker: IAudioEndpointVolume = d.Activate(CLSCTX_ALL, None)?;
            let mic: Option<IAudioEndpointVolume> = if p.mic.is_some() {
                Some(devices.GetDefaultAudioEndpoint(eCapture, eConsole)?.Activate(CLSCTX_ALL, None)?)
            } else { None };
            change_output(&p.output)?;
            speaker.SetMasterVolumeLevelScalar(scalar(p.level), null())?;
            speaker.SetMute(p.muted, null())?;
            if let (Some(ep), Some((level, muted))) = (mic, p.mic) {
                ep.SetMasterVolumeLevelScalar(scalar(level), null())?;
                ep.SetMute(muted, null())?;
            }
            return Ok(());
        }
        Err(windows::Win32::Foundation::ERROR_NOT_FOUND.to_hresult().into())
    }
}

fn change_output(id: &str) -> Result<()> {
    const CLASS: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
    const IID: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
    #[repr(C)]
    struct Policy {
        base: IUnknown_Vtbl,
        unused: [usize; 10],
        set: unsafe extern "system" fn(*mut c_void, PCWSTR, ERole) -> HRESULT,
    }
    // SAFETY: Chỉ dùng ABI IPolicyConfig khi QueryInterface xác nhận IID. SetDefaultEndpoint ở ô 13.
    unsafe {
        let obj: IUnknown = CoCreateInstance(&CLASS, None, CLSCTX_ALL)?;
        let mut raw = std::ptr::null_mut();
        (obj.vtable().QueryInterface)(obj.as_raw(), &IID, &mut raw).ok()?;
        let policy = IUnknown::from_raw(raw);
        let table = &**(policy.as_raw() as *const *const Policy);
        let id = HSTRING::from(id);
        for role in [eConsole, eMultimedia, eCommunications] {
            (table.set)(policy.as_raw(), PCWSTR(id.as_ptr()), role).ok()?;
        }
        Ok(())
    }
}

// Một đối tượng cho mỗi giao diện. Callback chỉ gửi tin, không gọi ngược Core Audio.
type Raw = *mut c_void;
#[repr(C)]
struct Callback {
    table: *const c_void,
    iid: GUID,
    refs: AtomicU32,
    tx: Sender<Job>,
}
fn callback<I: Interface>(table: &'static I::Vtable, tx: &Sender<Job>) -> I {
    let obj = Box::new(Callback {
        table: std::ptr::from_ref(table).cast(),
        iid: I::IID,
        refs: AtomicU32::new(1),
        tx: tx.clone(),
    });
    // SAFETY: Bảng hàm tĩnh đúng kiểu I, trường đầu là con trỏ bảng hàm, một tham chiếu ban đầu.
    unsafe { I::from_raw(Box::into_raw(obj).cast()) }
}
unsafe extern "system" fn query(this: Raw, iid: *const GUID, out: *mut Raw) -> HRESULT {
    if out.is_null() || iid.is_null() {
        return E_POINTER;
    }
    // SAFETY: COM cung cấp bộ đệm đầu ra và giữ this trong suốt cuộc gọi.
    unsafe {
        *out = std::ptr::null_mut();
        if *iid != IUnknown::IID && *iid != (*this.cast::<Callback>()).iid {
            return E_NOINTERFACE;
        }
        add_ref(this);
        *out = this;
    }
    S_OK
}
unsafe extern "system" fn add_ref(this: Raw) -> u32 {
    // SAFETY: COM đang giữ ít nhất một tham chiếu.
    unsafe { (*this.cast::<Callback>()).refs.fetch_add(1, Ordering::Relaxed) + 1 }
}
unsafe extern "system" fn release(this: Raw) -> u32 {
    // SAFETY: Chỉ lời gọi trả tham chiếu cuối cùng mới thu hồi Box.
    unsafe {
        let p = this.cast::<Callback>();
        let left = (*p).refs.fetch_sub(1, Ordering::AcqRel) - 1;
        if left == 0 {
            drop(Box::from_raw(p));
        }
        left
    }
}
const BASE: IUnknown_Vtbl = IUnknown_Vtbl { QueryInterface: query, AddRef: add_ref, Release: release };
macro_rules! notify {
    ($name:ident, $job:ident, $($arg:ty),+) => {
        unsafe extern "system" fn $name(this: Raw, $(_: $arg),+) -> HRESULT {
            // SAFETY: COM giữ Callback còn sống trong suốt lời gọi.
            let cb = unsafe { &*this.cast::<Callback>() };
            let _ = cb.tx.send(Job::$job);
            S_OK
        }
    };
}
notify!(device, Rebuild, PCWSTR);
notify!(device_state, Rebuild, PCWSTR, DEVICE_STATE);
notify!(default_device, Rebuild, EDataFlow, ERole, PCWSTR);
unsafe extern "system" fn property(this: Raw, _: PCWSTR, key: PROPERTYKEY) -> HRESULT {
    if watched_property(key) {
        // SAFETY: COM giữ Callback còn sống trong suốt lời gọi.
        let cb = unsafe { &*this.cast::<Callback>() };
        let _ = cb.tx.send(Job::Rebuild);
    }
    S_OK
}
notify!(created, Rebuild, Raw);
notify!(label, Rebuild, PCWSTR, *const GUID);
notify!(volume, Refresh, f32, BOOL, *const GUID);
notify!(channels, Refresh, u32, *const f32, u32, *const GUID);
notify!(group, Rebuild, *const GUID, *const GUID);
notify!(state, Rebuild, AudioSessionState);
notify!(disconnected, Rebuild, AudioSessionDisconnectReason);
notify!(level, Refresh, *mut AUDIO_VOLUME_NOTIFICATION_DATA);
static DEVICES: IMMNotificationClient_Vtbl = IMMNotificationClient_Vtbl {
    base__: BASE,
    OnDeviceStateChanged: device_state,
    OnDeviceAdded: device,
    OnDeviceRemoved: device,
    OnDefaultDeviceChanged: default_device,
    OnPropertyValueChanged: property,
};
static CREATED: IAudioSessionNotification_Vtbl =
    IAudioSessionNotification_Vtbl { base__: BASE, OnSessionCreated: created };
static EVENTS: IAudioSessionEvents_Vtbl = IAudioSessionEvents_Vtbl {
    base__: BASE,
    OnDisplayNameChanged: label,
    OnIconPathChanged: label,
    OnSimpleVolumeChanged: volume,
    OnChannelVolumeChanged: channels,
    OnGroupingParamChanged: group,
    OnStateChanged: state,
    OnSessionDisconnected: disconnected,
};
static LEVEL: IAudioEndpointVolumeCallback_Vtbl = IAudioEndpointVolumeCallback_Vtbl { base__: BASE, OnNotify: level };

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sessions_of_one_app_are_merged() {
        let mut apps = vec![];
        for (id, level, muted) in [(1, 70, true), (2, 10, true), (1, 40, false)] {
            merge(&mut apps, AppSound { id, level, muted, name: String::new(), icon: None });
        }
        assert_eq!(apps.len(), 2);
        assert_eq!((apps[0].level, apps[0].muted), (70, false));
    }
    #[test]
    fn form_factor_to_kind() {
        assert_eq!(kind(Speakers), DeviceKind::Speaker);
        assert_eq!(kind(Headset), DeviceKind::Headphones);
        assert_eq!(kind(DigitalAudioDisplayDevice), DeviceKind::Monitor);
        assert_eq!(kind(UnknownFormFactor), DeviceKind::Other);
    }
    #[test]
    fn coalesces_rebuilds_and_keeps_sets_before_stop() {
        let b = coalesce(
            Job::Rebuild,
            [Job::Rebuild, Job::Refresh, Job::Rebuild, Job::Set(Set::Mute(true)), Job::Stop],
        );
        assert!(b.rebuild);
        assert!(b.refresh);
        assert!(b.stop);
        assert_eq!(b.sets, [Set::Mute(true)]);

        let b2 = coalesce(Job::Refresh, [Job::Refresh]);
        assert!(!b2.rebuild);
        assert!(b2.refresh);
        assert!(!b2.stop);
        assert!(b2.sets.is_empty());
    }
    #[test]
    fn filters_endpoint_properties() {
        assert!(watched_property(PKEY_Device_FriendlyName));
        assert!(watched_property(PKEY_AudioEndpoint_FormFactor));
        let other = PROPERTYKEY { fmtid: GUID::from_u128(1), pid: 99 };
        assert!(!watched_property(other));
    }
    #[test]
    fn reused_pid_does_not_return_stale_name() {
        let mut cache = ProcCache::default();
        let mut calls = 0;
        let first = cache.get_or_load(42, 1000, |_| {
            calls += 1;
            Some(("Chrome".into(), None))
        });
        assert_eq!(first.map(|(n, _)| n), Some("Chrome".into()));
        assert_eq!(calls, 1);

        // Cùng pid và cùng thời điểm bắt đầu -> lấy từ bộ nhớ đệm.
        let cached = cache.get_or_load(42, 1000, |_| {
            calls += 1;
            Some(("Sai".into(), None))
        });
        assert_eq!(cached.map(|(n, _)| n), Some("Chrome".into()));
        assert_eq!(calls, 1);

        // Cùng pid nhưng thời điểm bắt đầu khác (pid bị dùng lại) -> không lấy tên cũ.
        let reused = cache.get_or_load(42, 2000, |_| {
            calls += 1;
            Some(("Spotify".into(), None))
        });
        assert_eq!(reused.map(|(n, _)| n), Some("Spotify".into()));
        assert_eq!(calls, 2);

        // Pid bị dùng lại cho tiến trình không đọc được tên -> xoá tên cũ và trả None.
        let unknown = cache.get_or_load(42, 3000, |_| {
            calls += 1;
            None
        });
        assert!(unknown.is_none());
        assert_eq!(calls, 3);
    }
    #[test]
    fn emit_skips_unchanged_sound() {
        let mut last = None;
        let mut sent = 0;
        let s1 = Some(Sound::default());
        assert!(emit_if_changed(&mut last, s1.clone(), |_| sent += 1));
        assert!(!emit_if_changed(&mut last, s1, |_| sent += 1));
        assert!(emit_if_changed(&mut last, None, |_| sent += 1));
        assert_eq!(sent, 2);
    }
    #[test]
    fn reads_sound_and_power_without_changes() {
        let worker = Worker::start();
        let (tx, rx) = std::sync::mpsc::channel();
        let emit: Emit = std::sync::Arc::new(move |e| {
            let _ = tx.send(e);
        });
        let mixer = Mixer::start(&worker, emit.clone());
        let power = crate::control::power::PowerPlan::start(&worker, emit);
        mixer.watch(Some(ControlPage::Main));
        power.watch(Some(ControlPage::Main));
        let mut seen = 0;
        // Khởi tạo COM và trình điều khiển thật có thể phải đợi khi máy bận.
        // Một hạn chung để sự kiện nguồn phát lặp không che mất lỗi thiếu âm thanh.
        let end = std::time::Instant::now() + std::time::Duration::from_secs(45);
        while seen != 3 {
            let left = end.checked_duration_since(std::time::Instant::now()).expect("thiếu nguồn hoặc âm thanh");
            match rx.recv_timeout(left).ok() {
                Some(Event::Power(p)) => {
                    assert!(p.left != Some(u32::MAX));
                    println!(
                        "Số thiết đặt nguồn đọc được: {}",
                        [p.mode.is_some(), p.quiet.is_some(), p.night.is_some()].into_iter().filter(|x| *x).count()
                    );
                    seen |= 1;
                }
                Some(Event::Sound(s)) => {
                    if let Some(s) = s {
                        println!(
                            "Số đầu ra, app, micro: {}, {}, {}",
                            s.outputs.len(),
                            s.apps.len(),
                            usize::from(s.mic.is_some())
                        );
                        assert!(s.apps.iter().all(|a| a.level <= 100));
                    }
                    seen |= 2;
                }
                _ => panic!("thiếu sự kiện"),
            }
        }
        let closed = mixer.watch.lock().unwrap().as_ref().unwrap().closed.clone();
        mixer.watch(None);
        power.watch(None);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while Arc::strong_count(&closed) > 1 && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(closed.load(Ordering::Acquire));
        assert_eq!(Arc::strong_count(&closed), 1);
        assert!(mixer.watch.lock().unwrap().is_none());
    }
}
