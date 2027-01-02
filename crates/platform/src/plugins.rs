//! Plugin: đọc thư mục `%APPDATA%\Pilune\plugin` và các plugin kèm sẵn, chạy những cái đang nằm trên thanh.

use pilune_core::{t, tf};
use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::{
    ffi::OsStringExt,
    fs::OpenOptionsExt,
    io::{AsRawHandle, FromRawHandle, OwnedHandle},
    process::CommandExt,
};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use pilune_core::config::Config;
use pilune_core::data::{Bitmap, Pic, Unix};
use pilune_core::msg::{Emit, Event};
use pilune_core::plugin::{self, History, IconRef, MAX_PAGES, Now, PreparedRequest, Spec};
use pilune_core::settings::{Account, Ask, PluginCheck};
use pilune_core::widget::LoginState;
use std::sync::atomic::{AtomicBool, Ordering};
use pilune_core::widget::{self, Face, Glyph, Plugin, PluginState, WidgetId, intern, time};
use serde_json::{Map, Value};
use windows::Win32::Foundation::{HANDLE, SYSTEMTIME, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnLoad,
};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::{
    BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW, CREATE_SUSPENDED, CreateEventW, INFINITE,
    SetEvent, WaitForMultipleObjects,
};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::Win32::UI::Shell::{
    FOLDERID_LocalAppData, KF_FLAG_DEFAULT, SHCreateMemStream, SHGetKnownFolderPath,
};

use crate::http::{self, Redirects};
use crate::icons::ComGuard;
use crate::worker::Worker;
use crate::{desktop, google, secrets};

/// Ghi một dòng vào nhật ký của Pilune: tên nguồn, rồi tới lý do ngắn không có khoá hay địa chỉ đầy đủ.
pub type Log = Box<dyn Fn(&str, &str) + Send>;

macro_rules! bundled {
    ($($id:literal),* $(,)?) => { &[$(($id, include_str!(concat!("../plugin/", $id, "/plugin.toml")))),*] };
}

/// Plugin kèm sẵn. Phần lớn cần khoá của người dùng, chưa điền thì không gửi gì ra mạng.
pub const BUNDLED: &[(&str, &str)] = bundled![
    "tv-shows",
    "on-this-day",
    "earthquakes",
    "game-deals",
    "mastodon",
    "wakatime",
    "adguard-home",
    "codeforces",
    "bluesky",
    "lastfm",
    "holidays",
    "hacker-news",
    "todoist",
    "toggl",
    "chess",
    "anilist",
    "formula-one",
    "football",
    "home-assistant",
    "stocks",
    "coin",
    "crates-io",
    "datafast",
    "deepseek",
    "dodo",
    "dub",
    "google-analytics",
    "gumroad",
    "instagram",
    "leetcode",
    "lemon-squeezy",
    "linear",
    "npm",
    "openrouter",
    "paddle",
    "plausible",
    "polar",
    "pypi",
    "resend",
    "search-console",
    "sentry",
    "shopify",
    "stripe",
    "supabase",
    "service-status",
    "vercel",
    "x",
    "youtube",
];

pub const LOCAL: &[(&str, &str)] = bundled!["caldav", "steam", "epic", "cs2", "league", "rustcord"];

// Installing stock manifests must not start a directory watcher on a fresh profile.
fn watch_custom_plugins(folder: &Path) -> bool {
    if !folder.join(".pilune-local-v1").exists() { return folder.is_dir(); }
    fs::read_dir(folder).into_iter().flatten().flatten().any(|e| {
        e.path().is_dir() && !LOCAL.iter().any(|(id, _)| e.file_name() == *id)
    })
}

/// Writes the stock manifests once. Later versions replace the ones that nobody edited since.
fn install_local(folder: &Path) -> io::Result<()> {
    let marker = folder.join(".pilune-local-v1");
    if let Ok(installed) = fs::metadata(&marker).and_then(|m| m.modified()) {
        for &(id, source) in LOCAL {
            let path = folder.join(id).join("plugin.toml");
            let untouched = fs::metadata(&path).and_then(|m| m.modified()).is_ok_and(|at| at <= installed);
            if untouched && fs::read(&path).is_ok_and(|old| old != source.as_bytes()) {
                fs::write(&path, source)?;
                fs::File::options().write(true).open(&path)?.set_modified(installed)?;
            }
        }
        return Ok(());
    }
    fs::create_dir_all(folder)?;
    for &(id, source) in LOCAL {
        let dir = folder.join(id);
        if dir.exists() { continue; }
        fs::create_dir(&dir)?;
        fs::write(dir.join("plugin.toml"), source)?;
    }
    fs::write(marker, [])
}

const HTTP_LIMIT: usize = 4 * 1024 * 1024;
const HTTP_TIMEOUT: Duration = Duration::from_secs(15);
const CMD_LIMIT: u64 = 1024 * 1024;
const CMD_TIMEOUT: Duration = Duration::from_secs(20);
const ICON_LIMIT: usize = 1024 * 1024;
const ICON_SIDE: u32 = 64;
const OPEN_STALE: Duration = Duration::from_secs(30);

const SAMPLE_PLUGIN: &str = "\
# Plugin mẫu của Pilune. Sửa file này hoặc tạo thư mục mới cạnh thư mục `vi-du`.
# Để hiện lên thanh, thêm tên thư mục (vd \"vi-du\") vào [bar] left hoặc right trong config.toml,
# hoặc bật trong cửa sổ Cài đặt -> Plugin.

name = \"Ví dụ\"
description = \"Plugin mẫu đọc lượt tải gói npm\"
group = \"Viết code\"
icon = \"k-puzzle-piece\"   # Tên icon có sẵn hoặc file .png trong cùng thư mục
interval = 3600               # Giây giữa hai lần đọc, tối thiểu 30

[[field]]
key = \"package\"
label = \"Tên gói\"
placeholder = \"typescript\"
default = \"typescript\"
# secret = true           # Cất trong Credential Manager, chỉ dùng trong headers, body và url
# is_host = true      # Cho phép đưa ô này vào phần tên miền của url

[[request]]
name = \"week\"
url = \"https://api.npmjs.org/downloads/range/last-week/{field.package}\"
# method = \"POST\"
# headers = { Authorization = \"Bearer {field.key}\" }
# body = '{\"query\":\"...\"}'

# Hoặc thay [[request]] bằng lệnh chạy trong thư mục plugin (in JSON ra stdout, tối đa 20 giây và 1 MB):
# command = [\"python\", \"main.py\"]

[bar]
pieces = [
  { number = \"{week.downloads.downloads|sum|short}\" },
  { dim = \"{field.package}\" },
]

[[card]]
kind = \"big_number\"
value = \"{week.downloads.downloads|sum|short}\"
unit = \"lượt/tuần\"
note = \"Gói {field.package}\"

[[card]]
kind = \"buttons\"
items = [
  { name = \"Mở trên npm\", url = \"https://www.npmjs.com/package/{field.package}\", primary = true },
  { name = \"Chép lệnh cài\", copy = \"npm i {field.package}\" },
]
";

type SecretReader = Arc<dyn Fn(&str, &str) -> Option<String> + Send + Sync>;
type SecretWriter = Arc<dyn Fn(&str, &str, &str) -> Result<(), String> + Send + Sync>;

struct Entry {
    local_tool: Option<&'static str>,
    busy: Option<LoginState>,
    id: WidgetId,
    spec: Spec,
    dir: Option<PathBuf>,
    bundled: bool,
    owner: String,
    icon: Option<Glyph>,
    face: Face,
    state: PluginState,
    last_ok: Option<(Instant, Unix)>,
    last_attempt: Option<Instant>,
    next_run: Option<Instant>,
    errors: u32,
    input_sig: u64,
    history: History,
    google_token: Option<google::CachedToken>,
    secret_error: Option<String>,
}

impl Entry {
    fn interval(&self) -> Duration {
        let live = self.id == "football" && !self.face.chip.is_empty();
        Duration::from_secs(if live { 60 } else { self.spec.interval })
    }

    fn due(&self, now: Instant, is_open: bool) -> bool {
        let due_open = is_open && !matches!(self.id, "chess" | "holidays" | "tv-shows" | "on-this-day" | "game-deals")
            && self.errors == 0
            && self.last_ok.is_none_or(|(at, _)| now.saturating_duration_since(at) >= OPEN_STALE)
            && self.last_attempt.is_none_or(|at| now.saturating_duration_since(at) >= OPEN_STALE);
        let due_sched = self.next_run.is_none_or(|t| now >= t);

        due_open || due_sched
    }
}

/// Khoá của plugin tự cài gắn với nơi nó gửi tới và lệnh nó chạy, nên bản khác trùng tên không đọc được khoá cũ.
fn secret_owner(spec: &Spec, bundled: bool, cfg: &BTreeMap<String, String>) -> String {
    if spec.native() == Some("caldav") {
        return caldav::owner(cfg).unwrap_or_default();
    }
    if bundled && !spec.fields.iter().any(|f| f.is_domain && cfg.get(&f.key).is_some_and(|s| !s.is_empty() && *s != f.default)) {
        return spec.id.clone();
    }
    // Có cả ô ký, để không đổi ô ký thành ô bí mật thường rồi đọc lại JSON riêng được.
    let scope = serde_json::json!([spec.hosts(cfg), spec.command, spec.google.as_ref().map(|g| &g.key_field)]);
    // Không băm được thì dùng số 0: khoá đã cất vẫn an toàn, chỉ là không tìm thấy.
    let hash = crate::google::sha256(scope.to_string().as_bytes()).unwrap_or_default();
    let short: String = hash[..8].iter().map(|b| format!("{b:02x}")).collect();
    format!("{}~{short}", spec.id)
}

struct Shared {
    folder: PathBuf,
    history_dir: PathBuf,
    config: Config,
    on: Vec<WidgetId>,
    open: Option<WidgetId>,
    reload: bool,
    config_dirty: bool,
    account_jobs: Vec<(WidgetId, Account)>,
    active: HashMap<WidgetId, Arc<AtomicBool>>,
    finished: Vec<(WidgetId, Option<&'static str>)>,
    post: Option<(WidgetId, String)>,
    checks: std::collections::VecDeque<PluginCheck>,
    pending_secrets: Vec<(String, String, String)>,
    activity: games::Activity,
    paused: bool,
    stopped: bool,
}

struct DirWatcher {
    stop: Arc<OwnedHandle>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for DirWatcher {
    fn drop(&mut self) {
        // SAFETY: Tín hiệu còn sống tới khi luồng theo dõi thư mục kết thúc.
        unsafe {
            let _ = SetEvent(HANDLE(self.stop.as_raw_handle()));
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

pub struct Plugins {
    shared: Arc<(Mutex<Shared>, Condvar)>,
    watcher: Option<DirWatcher>,
    thread: Option<JoinHandle<()>>,
}

impl Plugins {
    /// `folder` là nơi người dùng đặt plugin của mình, chưa có thì chưa cần tạo.
    pub fn start(_worker: &Worker, folder: PathBuf, config: &Config, emit: Emit, log: Log) -> Self {
        if let Err(err) = install_local(&folder) {
            log("plugin", &format!("Local plugins: {:?}", err.kind()));
        }
        let reader: SecretReader = Arc::new(secrets::get);
        let writer: SecretWriter = Arc::new(|owner, key, value| {
            secrets::set(owner, key, value).map_err(|_| t!("không lưu được khoá vào Credential Manager", "Could not save key in Credential Manager").to_string())
        });
        Self::start_with_store(folder, default_history_dir(), config, emit, log, reader, writer, true)
    }

    #[cfg(test)]
    fn start_with(
        folder: PathBuf,
        config: &Config,
        emit: Emit,
        log: Log,
        read_secret: fn(&str, &str) -> Option<String>,
        include_bundled: bool,
    ) -> Self {
        let history_dir = folder.join("_plugin-history");
        Self::start_with_history(folder, history_dir, config, emit, log, read_secret, include_bundled)
    }

    #[cfg(test)]
    fn start_with_history(
        folder: PathBuf,
        history_dir: PathBuf,
        config: &Config,
        emit: Emit,
        log: Log,
        read_secret: fn(&str, &str) -> Option<String>,
        include_bundled: bool,
    ) -> Self {
        Self::start_with_store(
            folder,
            history_dir,
            config,
            emit,
            log,
            Arc::new(read_secret),
            Arc::new(|_, _, _| Ok(())),
            include_bundled,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn start_with_store(
        folder: PathBuf,
        history_dir: PathBuf,
        config: &Config,
        emit: Emit,
        log: Log,
        read_secret: SecretReader,
        write_secret: SecretWriter,
        include_bundled: bool,
    ) -> Self {
        let shared = Arc::new((
            Mutex::new(Shared {
                folder: folder.clone(),
                history_dir,
                config: config.clone(),
                on: Vec::new(),
                open: None,
                reload: false,
                config_dirty: false,
                account_jobs: Vec::new(),
                active: HashMap::new(),
                finished: Vec::new(),
                post: None,
                checks: Default::default(),
                pending_secrets: Vec::new(),
                activity: games::Activity::default(),
                paused: false,
                stopped: false,
            }),
            Condvar::new(),
        ));
        let watcher = if watch_custom_plugins(&folder) { start_watcher(&folder, shared.clone()) } else { None };
        let s = shared.clone();
        let thread = thread::Builder::new()
            .name("plugin".into())
            .spawn(move || run_loop(s, emit, log, read_secret, write_secret, include_bundled))
            .expect("không tạo được luồng plugin");
        Self { shared, watcher, thread: Some(thread) }
    }

    pub fn pause(&self, on: bool) {
        self.shared.0.lock().unwrap().paused = on;
        self.shared.1.notify_one();
    }

    pub fn want(&mut self, on: &[WidgetId], open: Option<WidgetId>) {
        let mut st = self.shared.0.lock().unwrap();
        if st.on.as_slice() != on || st.open != open {
            st.on = on.to_vec();
            st.open = open;
            self.shared.1.notify_one();
        }
    }

    pub fn activity(&self, apps: &[pilune_core::data::AppEntry], pill: &pilune_core::config::PillConfig) {
        let activity = games::Activity::from_apps(apps, pill);
        let mut st = self.shared.0.lock().unwrap();
        if st.activity != activity {
            st.activity = activity;
            self.shared.1.notify_one();
        }
    }

    pub fn config(&mut self, config: &Config) {
        let mut st = self.shared.0.lock().unwrap();
        if st.config.plugin != config.plugin || st.config.pill != config.pill {
            st.config = config.clone();
            st.config_dirty = true;
            self.shared.1.notify_one();
        } else {
            st.config = config.clone();
        }
    }

    pub fn ask(&mut self, what: &Ask) {
        match what {
            Ask::PluginPost(id, key) => {
                let mut st = self.shared.0.lock().unwrap();
                if !st.paused && st.post.is_none() && (st.open == Some(*id) || st.on.contains(id)) {
                    st.post = Some((*id, key.clone()));
                    self.shared.1.notify_one();
                }
            }
            Ask::CheckPlugin(check) => {
                let mut st = self.shared.0.lock().unwrap();
                st.checks.push_back((**check).clone());
                self.shared.1.notify_one();
            }
            Ask::Reload => {
                let folder = {
                    let mut st = self.shared.0.lock().unwrap();
                    st.reload = true;
                    self.shared.1.notify_one();
                    st.folder.clone()
                };
                if self.watcher.is_none() && folder.is_dir() {
                    self.watcher = start_watcher(&folder, self.shared.clone());
                }
            }
            Ask::Folder => {
                let folder = self.shared.0.lock().unwrap().folder.clone();
                let _ = prepare_folder(&folder);
                if self.watcher.is_none() && folder.is_dir() {
                    self.watcher = start_watcher(&folder, self.shared.clone());
                }
                {
                    let mut st = self.shared.0.lock().unwrap();
                    st.reload = true;
                    self.shared.1.notify_one();
                }
                desktop::open_file(&folder);
            }
            Ask::Secret(owner, key, value) => {
                let mut st = self.shared.0.lock().unwrap();
                st.pending_secrets.push((owner.clone(), key.clone(), value.clone()));
                self.shared.1.notify_one();
            }
            Ask::Account(id, action) => {
                let mut st = self.shared.0.lock().unwrap();
                if *action == Account::Cancel {
                    st.account_jobs.retain(|(key, _)| key != id);
                    if let Some(cancel) = st.active.get(id) {
                        cancel.store(true, Ordering::Release);
                    }
                } else {
                    st.account_jobs.push((id, *action));
                }
                self.shared.1.notify_one();
            }
            Ask::Mcp(..) | Ask::Mail(..) | Ask::CancelMail(_)
            | Ask::DiscordSignIn(..) | Ask::CancelDiscordSignIn(_) | Ask::DiscordForget(_)
            | Ask::Minimize
            | Ask::Maximize
            | Ask::KeyPage
            | Ask::UseKey
            | Ask::ExportConfig
            | Ask::CopyDiagnostics
            | Ask::ImportConfig
            | Ask::ClearArtworkCache
            | Ask::Youtube(_)
            | Ask::SaveThemes(_)
            | Ask::PickColor(_)
            | Ask::Reset(_)
            | Ask::PasteThemeCode
            | Ask::ListCliModels(_)
            | Ask::PreviewGlaze
            | Ask::PickFolder(..)
            | Ask::OpenFolder(..)
            | Ask::CliSetup(..) => {}
        }
    }
}

impl Drop for Plugins {
    fn drop(&mut self) {
        self.watcher.take();
        {
            let mut st = self.shared.0.lock().unwrap();
            st.stopped = true;
            for cancel in st.active.values() {
                cancel.store(true, Ordering::Release);
            }
            self.shared.1.notify_all();
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Tạo thư mục plugin nếu chưa có, kèm một plugin mẫu có ghi chú tiếng Việt.
fn prepare_folder(folder: &Path) -> io::Result<()> {
    let existed = folder.exists();
    fs::create_dir_all(folder)?;
    let empty = !existed || fs::read_dir(folder).map(|mut d| d.next().is_none()).unwrap_or(false);
    if empty {
        let sample_dir = folder.join("example");
        fs::create_dir_all(&sample_dir)?;
        let sample_file = sample_dir.join("plugin.toml");
        if !sample_file.exists() {
            fs::write(sample_file, SAMPLE_PLUGIN)?;
        }
    }
    Ok(())
}

// ---- Vòng chạy nền duy nhất cho mọi plugin ----

fn run_loop(
    shared: Arc<(Mutex<Shared>, Condvar)>,
    emit: Emit,
    log: Log,
    read_secret: SecretReader,
    write_secret: SecretWriter,
    include_bundled: bool,
) {
    let (folder, history_dir, initial_config) = {
        let st = shared.0.lock().unwrap();
        (st.folder.clone(), st.history_dir.clone(), st.config.clone())
    };
    // Loading can read files and credentials or call the log sink. Keep UI requests available.
    let load = |config: &Config, old| {
        load_all(&folder, &history_dir, config, &read_secret, include_bundled, old, &*log)
    };
    let mut entries = load(&initial_config, Vec::new());
    let mut sources = games::Sources::default();
    let mut active = None;
    emit_all(&emit, &entries, &initial_config, &read_secret);
    drop(initial_config);

    loop {
        let job = {
            let mut st = shared.0.lock().unwrap();
            loop {
                if st.stopped && st.pending_secrets.is_empty() {
                    return;
                }
                let mut changed = false;

                for (id, error) in std::mem::take(&mut st.finished) {
                    st.active.remove(id);
                    if let Some(e) = entries.iter_mut().find(|e| e.id == id) {
                        e.busy = None;
                        e.secret_error = error.map(str::to_owned);
                        e.next_run = None;
                        st.config_dirty = true;
                        changed = true;
                    }
                }
                for (id, action) in std::mem::take(&mut st.account_jobs) {
                    let Some(e) = entries.iter_mut().find(|e| e.id == id) else { continue };
                    if st.active.contains_key(id) || account(&e.spec, &e.owner).is_none() {
                        continue;
                    }
                    let cancel = Arc::new(AtomicBool::new(false));
                    st.active.insert(id, cancel.clone());
                    e.busy = Some(if action == Account::Login { LoginState::Waiting } else { LoginState::SigningOut });
                    e.secret_error = None;
                    changed = true;
                    let spec = e.spec.clone();
                    let owner = e.owner.clone();
                    let shared = shared.clone();
                    crate::worker::aside(move || {
                        let Some((_, flow)) = account(&spec, &owner) else { return };
                        let result = if action == Account::Login {
                            flow.login(&cancel, |url| crate::system::open_url(url).map_err(|_| t!("Không mở được trình duyệt", "Could not open browser")))
                        } else {
                            flow.logout()
                        };
                        let error = result.err().filter(|_| !cancel.load(Ordering::Acquire));
                        let mut st = shared.0.lock().unwrap();
                        st.finished.push((id, error));
                        shared.1.notify_one();
                    });
                }
                // Xử lý theo đúng thứ tự và chủ khoá trước khi nạp lại plugin.
                if !st.pending_secrets.is_empty() {
                    let batch = std::mem::take(&mut st.pending_secrets);
                    drop(st);
                    for (id, key, value) in batch {
                        let Some(e) = entries.iter_mut().find(|e| e.id == id) else { continue };
                        if e.owner.is_empty() || !e.spec.fields.iter().any(|f| f.secret && f.key == key) {
                            continue;
                        }
                        let prepared = if !value.is_empty() && e.spec.google.as_ref().is_some_and(|g| g.key_field == key) {
                            google::prepare_secret(&value)
                        } else {
                            Ok(value)
                        };
                        match prepared.and_then(|v| write_secret(&e.owner, &key, &v)) {
                            Ok(()) => {
                                e.secret_error = None;
                                e.google_token = None;
                                e.state = PluginState::Off;
                            }
                            Err(why) => {
                                let short = plugin::sanitize_error(&why, &[]);
                                log("plugin", &format!("{id}: {short}"));
                                e.secret_error = Some(short);
                            }
                        }
                        changed = true;
                    }
                    st = shared.0.lock().unwrap();
                    st.config_dirty = true;
                    if !st.pending_secrets.is_empty() || st.stopped {
                        continue;
                    }
                }
                if st.reload {
                    st.reload = false;
                    let config = st.config.clone();
                    drop(st);
                    entries = load(&config, entries);
                    st = shared.0.lock().unwrap();
                    if st.stopped || st.reload || !st.pending_secrets.is_empty() {
                        st.config_dirty = true;
                        continue;
                    }
                    changed = true;
                }
                let activity = if st.paused { games::Activity::default() } else { st.activity };
                if changed || st.config_dirty || active != Some(activity) {
                    active = Some(activity);
                    let pill = st.config.pill.clone();
                    drop(st);
                    sources.sync(&entries, &pill, activity, &emit);
                    st = shared.0.lock().unwrap();
                    if st.stopped || st.reload || (if st.paused { games::Activity::default() } else { st.activity }) != activity || st.config.pill != pill {
                        active = None;
                        continue;
                    }
                }
                if st.config_dirty {
                    st.config_dirty = false;
                    if refresh_inputs(&mut entries, &st.history_dir, &st.config, &read_secret) {
                        changed = true;
                    }
                }
                if let Some(mut check) = st.checks.pop_front() {
                    let cfg = cfg_for(&st.config, check.id).clone();
                    drop(st);
                    // Không giữ mutex trong khi hỏi mạng hoặc cất khoá.
                    let mut calendars = None;
                    let result = match entries.iter_mut().find(|e| e.id == check.id) {
                        Some(e) => check_plugin(e, cfg, &mut check, &read_secret, &write_secret, &mut calendars),
                        None => Err(t!("Plugin đã bị gỡ", "Plugin removed").into()),
                    };
                    st = shared.0.lock().unwrap();
                    let result = result.map(|(summary, face)| {
                        st.config.plugin.entry(check.id.into()).or_default().extend(check.public.clone());
                        refresh_inputs(&mut entries, &st.history_dir, &st.config, &read_secret);
                        // Dùng lại lần đọc vừa kiểm tra, tránh tính phí hai lần khi plugin đang bật.
                        if let Some(e) = entries.iter_mut().find(|e| e.id == check.id) {
                            let now = Instant::now();
                            e.face = face;
                            e.last_ok = Some((now, unix_now()));
                            e.last_attempt = Some(now);
                            e.errors = 0;
                            e.state = PluginState::Off;
                            e.next_run = Some(now + e.interval());
                        }
                        changed = true;
                        summary
                    });
                    let saved = result.is_ok();
                    emit(Event::PluginChecked(check.id, check.turn, check.public, result));
                    if changed {
                        emit_all(&emit, &entries, &st.config, &read_secret);
                    }
                    if saved && let Some(data) = calendars {
                        emit(Event::Widget(widget::Data::Time(data)));
                    }
                    continue;
                }
                let now = Instant::now();
                let post = st.post.take().filter(|(id, key)| {
                    !st.paused && (st.open == Some(*id) || st.on.contains(id))
                        && entries.iter().any(|e| e.bundled && e.id == *id && e.spec.has_action(&e.face, key))
                });
                let mut pick: Option<usize> = None;
                let mut earliest: Option<Instant> = None;

                for (idx, e) in entries.iter_mut().enumerate() {
                    if st.paused || e.busy.is_some() || e.spec.command.first().is_some_and(|c| plugin::event_source(c)) {
                        continue;
                    }
                    let is_open = st.open == Some(e.id);
                    let wanted = is_open || st.on.contains(&e.id);
                    if !wanted {
                        if e.state != PluginState::Off {
                            e.state = PluginState::Off;
                            changed = true;
                        }
                        continue;
                    }
                    let cfg = cfg_for(&st.config, e.id);
                    let secs = secrets_for(&e.spec, &e.owner, &read_secret);
                    let (_, needs_setup) = e.spec.effective_fields(cfg, &secs);
                    if needs_setup {
                        if e.state != PluginState::NeedsSetup && !matches!(&e.state, PluginState::Failed(msg) if crate::oauth::needs_login(msg)) {
                            e.state = PluginState::NeedsSetup;
                            changed = true;
                        }
                        continue;
                    }

                    // Mở lại plugin sau khi từng bị tắt (hoặc mới mở khoá máy): giữ trạng thái Ok nếu số còn tươi.
                    if e.state == PluginState::Off
                        && let Some((_, ts)) = e.last_ok
                    {
                        e.state = PluginState::Ok(ts);
                        changed = true;
                    }

                    if post.as_ref().is_some_and(|(id, _)| *id == e.id) {
                        pick = Some(idx);
                    } else if e.due(now, is_open) {
                        if pick.is_none() {
                            pick = Some(idx);
                        }
                    } else if let Some(t) = e.next_run {
                        earliest = Some(earliest.map_or(t, |cur| cur.min(t)));
                    }
                }

                if let Some(idx) = pick {
                    if matches!(entries[idx].state, PluginState::Off | PluginState::NeedsSetup) {
                        entries[idx].state = PluginState::Loading;
                        changed = true;
                    }
                    if changed {
                        emit_all(&emit, &entries, &st.config, &read_secret);
                    }
                    let e = &entries[idx];
                    let id = e.id;
                    let spec = e.spec.clone();
                    let dir = e.dir.clone();
                    let cfg = cfg_for(&st.config, id).clone();
                    let secs = secrets_for(&spec, &e.owner, &read_secret);
                    let sig = e.input_sig;
                    let hist = e.history.clone();
                    let history_dir = st.history_dir.clone();
                    let google_token = e.google_token.clone();
                    break Some((id, spec, dir, cfg, secs, sig, hist, history_dir, google_token, e.owner.clone(),
                        post.filter(|(target, _)| *target == id).map(|(_, key)| key)));
                }

                if changed {
                    emit_all(&emit, &entries, &st.config, &read_secret);
                }

                st = match earliest {
                    Some(until) => {
                        let wait = until.saturating_duration_since(Instant::now());
                        if wait.is_zero() {
                            st
                        } else {
                            shared.1.wait_timeout(st, wait).unwrap().0
                        }
                    }
                    None => shared.1.wait(st).unwrap(),
                };
            }
        };

        let Some((id, spec, dir, cfg, mut secs, sig, hist, history_dir, google_token, owner, post)) = job else { continue };
        let oauth = account(&spec, &owner).filter(|(k, _)| secs.get(*k).is_some_and(|v| v.starts_with("\0oauth:")));
        let mut calendars = None;
        let (result, updated_token) = match oauth.map(|(key, flow)| flow.access().map(|token| (key, token))).transpose() {
            Err(why) => (Err(why.into()), None),
            Ok(session) => {
                let signed_in = session.is_some();
                if let Some((key, token)) = session {
                    secs.insert(key.into(), token);
                }
                if let Some(key) = post
                    && let Err(error) = spec.prepare_post(&key, &cfg, &secs, local_now()).and_then(|req| fetch_json(&req))
                {
                    (Err(error), google_token)
                } else {
                    execute_plugin_with(&spec, dir.as_deref(), &cfg, &secs, sig, hist, &history_dir, google_token, signed_in, &*log, &mut calendars)
                }
            }
        };
        let finished = Instant::now();
        let finished_unix = unix_now();

        let mut st = shared.0.lock().unwrap();
        if st.stopped {
            continue;
        }
        if let Some(e) = entries.iter_mut().find(|e| e.id == id) {
            if e.input_sig != sig || (calendars.is_some() && (cfg_for(&st.config, id) != &cfg || !st.pending_secrets.is_empty())) {
                continue;
            }
            e.google_token = updated_token;
            let wanted = st.open == Some(id) || st.on.contains(&id);
            e.last_attempt = Some(finished);
            match result {
                Ok((face, history)) => {
                    if let Some(data) = calendars {
                        emit(Event::Widget(widget::Data::Time(data)));
                    }
                    e.face = face;
                    e.history = history;
                    e.last_ok = Some((finished, finished_unix));
                    e.errors = 0;
                    e.next_run = Some(finished + e.interval());
                    e.state = if wanted { PluginState::Ok(finished_unix) } else { PluginState::Off };
                }
                Err(raw_reason) => {
                    let mut secret_refs: Vec<&str> = secs.values().map(String::as_str).collect();
                    if let Some(tok) = e.google_token.as_ref().map(google::CachedToken::token) {
                        secret_refs.push(tok);
                    }
                    let short = plugin::sanitize_error(&raw_reason, &secret_refs);
                    let short = if short.is_empty() { t!("không đọc được dữ liệu", "Could not read data").into() } else { short };
                    e.errors = e.errors.saturating_add(1);
                    let wait = plugin::next_delay(e.spec.interval, e.errors);
                    e.next_run = Some(finished + Duration::from_secs(wait));
                    // Giữ mặt cũ khi lỗi để thanh và thẻ không bị trắng.
                    e.state = if wanted { PluginState::Failed(short.clone()) } else { PluginState::Off };
                    drop(st);
                    log("plugin", &format!("{id}: {short}"));
                    st = shared.0.lock().unwrap();
                }
            }
            if !st.stopped && !st.config_dirty && !st.reload && st.pending_secrets.is_empty() {
                let config = st.config.clone();
                drop(st);
                emit_all(&emit, &entries, &config, &read_secret);
            }
        }
    }
}

fn cfg_for<'a>(config: &'a Config, id: &str) -> &'a BTreeMap<String, String> {
    static EMPTY: BTreeMap<String, String> = BTreeMap::new();
    config.plugin.get(id).unwrap_or(&EMPTY)
}

const GOOGLE_DESKTOP_ID: Option<&str> = None;

fn account<'a>(spec: &'a Spec, owner: &str) -> Option<(&'a str, crate::oauth::Flow<'a>)> {
    let (key, issuer, scopes, resource, desktop) = if let Some(l) = &spec.login {
        // Chỉ bản đi kèm được đổi mã lấy khoá chi tiêu hoặc dùng cầu nối Linear.
        match l.server.as_str() {
            "https://openrouter.ai" if owner != "openrouter" => return None,
            "https://mcp.linear.app" if owner != "linear" => return None,
            _ => {}
        }
        (l.field.as_str(), l.server.as_str(), &l.scopes, l.resource.as_str(), None)
    } else {
        let g = spec.google.as_ref()?;
        (g.key_field.as_str(), "https://accounts.google.com", &g.scopes, "", Some(GOOGLE_DESKTOP_ID?))
    };
    Some((key, crate::oauth::Flow::new(&spec.id, issuer, scopes, resource, owner, desktop, &crate::oauth::request)))
}

fn secrets_for(spec: &Spec, owner: &str, read_secret: &SecretReader) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if owner.is_empty() { return out; }
    for f in &spec.fields {
        if f.secret
            && let Some(v) = read_secret(owner, &f.key)
            && !v.is_empty()
        {
            out.insert(f.key.clone(), v);
        }
    }
    // Chỉ đánh dấu đã có phiên. Đọc token thật sau khi thả khoá luồng plugin.
    if let Some((key, flow)) = account(spec, owner)
        && let Some(session) = flow.session()
    {
        out.insert(key.into(), format!("\0oauth:{session}"));
    }
    out
}

fn input_signature(spec: &Spec, cfg: &BTreeMap<String, String>, secs: &BTreeMap<String, String>) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut mix = |bytes: &[u8]| {
        for &b in bytes {
            h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
        h = (h ^ 0xff).wrapping_mul(0x0100_0000_01b3);
    };
    if spec.native() == Some("caldav") {
        mix(cfg.get("excluded").map_or("", String::as_str).as_bytes());
    }
    if spec.id == "on-this-day" {
        mix(pilune_core::lang::code().as_bytes());
    }
    for f in &spec.fields {
        mix(f.key.as_bytes());
        let val = if f.secret {
            secs.get(&f.key).map(String::as_str).unwrap_or("")
        } else {
            cfg.get(&f.key).map(String::as_str).unwrap_or(f.default.as_str())
        };
        mix(val.as_bytes());
    }
    h
}

fn refresh_inputs(
    entries: &mut [Entry],
    history_dir: &Path,
    config: &Config,
    read_secret: &SecretReader,
) -> bool {
    let mut changed = false;
    for e in entries {
        let cfg = cfg_for(config, e.id);
        e.owner = secret_owner(&e.spec, e.bundled, cfg);
        let secs = secrets_for(&e.spec, &e.owner, read_secret);
        let sig = input_signature(&e.spec, cfg, &secs);
        if sig != e.input_sig {
            e.input_sig = sig;
            e.face = Face::default();
            e.last_ok = None;
            e.state = PluginState::Off;
            e.errors = 0;
            e.next_run = None;
            e.last_attempt = None;
            e.google_token = None;
            if !e.spec.keeps.is_empty() {
                e.history = History { sig, day: BTreeMap::new() };
                remove_history(history_dir, e.id);
            }
            changed = true;
        }
    }
    changed
}

fn emit_all(emit: &Emit, entries: &[Entry], config: &Config, read_secret: &SecretReader) {
    let list: Vec<Plugin> = entries
        .iter()
        .map(|e| {
            let cfg = cfg_for(config, e.id);
            let secs = secrets_for(&e.spec, &e.owner, read_secret);
            let (fields, missing) = e.spec.effective_fields(cfg, &secs);
            Plugin {
                id: e.id,
                name: e.spec.name.clone(),
                about: e.spec.about.clone(),
                group: e.spec.group.clone(),
                icon: e.icon.clone(),
                bundled: e.bundled,
                hosts: e.spec.hosts(cfg),
                command: e.spec.command_display(),
                fields,
                login: account(&e.spec, &e.owner).map(|(key, flow)| {
                    let state = e.busy.unwrap_or_else(|| if flow.connected() { LoginState::Connected } else { LoginState::Ready });
                    (key.into(), state)
                }).or_else(|| {
                    let key = e.spec.fields.iter().find(|f| f.secret)?;
                    let connected = secs.get(&key.key).is_some_and(|v| v == LOCAL_SESSION);
                    let tool = e.local_tool.or_else(|| session_tool(e.id).filter(|_| e.bundled && connected))?;
                    Some((key.key.clone(), LoginState::Local { tool, connected }))
                }),
                help: e.spec.help.clone(),
                key_page: e.spec.key_page.clone(),
                steps: e.spec.steps.clone(),
                state: e.secret_error.clone().map_or_else(|| if missing && e.state == PluginState::Off { PluginState::NeedsSetup } else { e.state.clone() }, PluginState::Failed),
                face: e.face.clone(),
            }
        })
        .collect();
    emit(Event::Plugins(list));
}

fn load_all(
    folder: &Path,
    history_dir: &Path,
    config: &Config,
    read_secret: &SecretReader,
    include_bundled: bool,
    old: Vec<Entry>,
    log: &(dyn Fn(&str, &str) + Send),
) -> Vec<Entry> {
    let mut old_map: HashMap<WidgetId, Entry> = old.into_iter().map(|e| (e.id, e)).collect();
    let mut out: Vec<Entry> = Vec::new();

    if include_bundled {
        for &(name, src) in BUNDLED {
            if widget::find(name).is_some() {
                log("plugin", &format!("{name}: trùng tên tiện ích có sẵn"));
                continue;
            }
            match Spec::parse(name, src) {
                Ok(mut spec) => {
                    if name == "holidays"
                        && let Some(field) = spec.fields.iter_mut().find(|f| f.key == "country")
                        && let Ok(region) = windows::Globalization::GeographicRegion::new().and_then(|v| v.CodeTwoLetter())
                        && region.len() == 2
                    {
                        field.default = region.to_string_lossy().to_ascii_uppercase();
                    }
                    if name == "polar"
                        && let Some(field) = spec.fields.iter_mut().find(|f| f.key == "timezone")
                        && let Ok(zone) = windows::Globalization::Calendar::new().and_then(|c| c.GetTimeZone())
                        && !zone.is_empty()
                    {
                        field.default = zone.to_string_lossy();
                    }
                    let id = intern(name);
                    let icon = resolve_icon(&spec, None);
                    out.push(merge_entry(id, spec, None, true, icon, history_dir, config, read_secret, old_map.remove(id)));
                }
                Err(why) => log("plugin", &format!("{name}: {}", plugin::sanitize_error(&why, &[]))),
            }
        }
    }

    if let Ok(rd) = fs::read_dir(folder) {
        let mut dirs: Vec<(String, PathBuf)> = rd
            .flatten()
            .filter_map(|e| {
                let path = e.path();
                if !path.is_dir() {
                    return None;
                }
                let name = e.file_name().to_str()?.trim().to_string();
                (!name.is_empty() && path.join("plugin.toml").is_file()).then_some((name, path))
            })
            .collect();
        dirs.sort_by(|a, b| a.0.cmp(&b.0));

        for (name, dir) in dirs {
            if BUNDLED.iter().any(|(id, _)| name.eq_ignore_ascii_case(id)) {
                log("plugin", &format!("{name}: trùng tên với plugin có sẵn"));
                continue;
            }
            if widget::find(&name).is_some() {
                log("plugin", &format!("{name}: trùng tên tiện ích có sẵn"));
                continue;
            }
            let toml_path = dir.join("plugin.toml");
            let src = match fs::read_to_string(&toml_path) {
                Ok(s) => s,
                Err(_) => {
                    log("plugin", &format!("{name}: không đọc được plugin.toml"));
                    continue;
                }
            };
            match Spec::parse(&name, &src) {
                Ok(spec) => {
                    let id = intern(&name);
                    let icon = resolve_icon(&spec, Some(&dir));
                    let prev = old_map.remove(id);
                    let entry = merge_entry(id, spec, Some(dir), false, icon, history_dir, config, read_secret, prev);
                    // Nếu trùng mã với plugin kèm sẵn thì bản của người dùng thay thế bản kèm sẵn.
                    out.push(entry);
                }
                Err(why) => log("plugin", &format!("{name}: {}", plugin::sanitize_error(&why, &[]))),
            }
        }
    }

    out
}

#[allow(clippy::too_many_arguments)]
fn merge_entry(
    id: WidgetId,
    spec: Spec,
    dir: Option<PathBuf>,
    bundled: bool,
    icon: Option<Glyph>,
    history_dir: &Path,
    config: &Config,
    read_secret: &SecretReader,
    prev: Option<Entry>,
) -> Entry {
    let cfg = cfg_for(config, id);
    let owner = secret_owner(&spec, bundled, cfg);
    let secs = secrets_for(&spec, &owner, read_secret);
    let sig = input_signature(&spec, cfg, &secs);
    let local_tool = if bundled { session_tool(id).filter(|_| session_program(id).is_some()) } else { None };
    if let Some(old) = prev
        && old.owner == owner
        && old.spec == spec
        && old.dir == dir
        && old.input_sig == sig
    {
        return Entry { icon, bundled, local_tool, ..old };
    }
    let history = if spec.keeps.is_empty() {
        History::default()
    } else {
        load_history(history_dir, id, sig)
    };
    Entry {
        local_tool,
        busy: None,
        id,
        spec,
        dir,
        bundled,
        owner,
        icon,
        face: Face::default(),
        state: PluginState::Off,
        last_ok: None,
        last_attempt: None,
        next_run: None,
        errors: 0,
        input_sig: sig,
        history,
        google_token: None,
        secret_error: None,
    }
}

fn default_history_dir() -> PathBuf {
    // SAFETY: Shell cấp chuỗi UTF-16 kết thúc NUL, sao chép ra trước khi giải phóng bằng CoTaskMemFree.
    let local = unsafe {
        SHGetKnownFolderPath(&FOLDERID_LocalAppData, KF_FLAG_DEFAULT, None)
            .ok()
            .map(|ptr| {
                let path = PathBuf::from(OsString::from_wide(ptr.as_wide()));
                CoTaskMemFree(Some(ptr.0.cast()));
                path
            })
    }
    .or_else(|| std::env::var_os("LOCALAPPDATA").map(PathBuf::from))
    .unwrap_or_else(std::env::temp_dir);
    local.join("Pilune").join("plugin-history")
}

fn history_file(dir: &Path, id: &str) -> Option<PathBuf> {
    if id.is_empty() || id == "." || id == ".." || id.contains(['/', '\\', ':', '\0']) {
        return None;
    }
    Some(dir.join(format!("{id}.json")))
}

fn load_history(dir: &Path, id: &str, expected_sig: u64) -> History {
    let Some(path) = history_file(dir, id) else {
        return History { sig: expected_sig, day: BTreeMap::new() };
    };
    let Ok(bytes) = fs::read(&path) else {
        return History { sig: expected_sig, day: BTreeMap::new() };
    };
    match serde_json::from_slice::<History>(&bytes) {
        Ok(hist) if hist.sig == expected_sig => hist,
        _ => History { sig: expected_sig, day: BTreeMap::new() },
    }
}

fn save_history(dir: &Path, id: &str, hist: &History) -> io::Result<()> {
    let Some(path) = history_file(dir, id) else {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, t!("tên plugin không hợp lệ", "Invalid plugin name")));
    };
    fs::create_dir_all(dir)?;
    let bytes = serde_json::to_vec(hist).map_err(io::Error::other)?;
    let tmp = path.with_added_extension(format!("{}.tmp", std::process::id()));
    let res = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, &path)
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

fn remove_history(dir: &Path, id: &str) {
    if let Some(path) = history_file(dir, id) {
        let _ = fs::remove_file(path);
    }
}

fn resolve_icon(spec: &Spec, dir: Option<&Path>) -> Option<Glyph> {
    match spec.icon_ref() {
        IconRef::None => None,
        IconRef::Builtin(name) => Some(Glyph::Icon(intern(name))),
        IconRef::File(rel) => {
            let dir = dir?;
            if !plugin::is_safe_icon_path(rel) {
                return None;
            }
            let path = dir.join(rel);
            let meta = fs::metadata(&path).ok()?;
            if meta.len() == 0 || meta.len() > ICON_LIMIT as u64 {
                return None;
            }
            let bytes = fs::read(&path).ok()?;
            decode_png(&bytes).map(Glyph::Pic)
        }
    }
}

fn decode_png(bytes: &[u8]) -> Option<Pic> {
    if bytes.is_empty() {
        return None;
    }
    let _com = ComGuard::init();
    // SAFETY: COM đã khởi tạo qua `ComGuard`; WIC giải mã PNG trong bộ nhớ sang 32bppPBGRA.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = SHCreateMemStream(Some(bytes))?;
        let decoder = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let conv = factory.CreateFormatConverter().ok()?;
        conv.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )
        .ok()?;
        let (mut w, mut h) = (0u32, 0u32);
        conv.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 || w > 1024 || h > 1024 {
            return None;
        }
        let stride = w * 4;
        let mut px = vec![0u8; (stride * h) as usize];
        conv.CopyPixels(std::ptr::null(), stride, &mut px).ok()?;
        Some(Bitmap { w, h, px }.shrunk(ICON_SIDE))
    }
}

// ---- Thực thi plugin: HTTP hoặc lệnh ngoài ----

fn mcp_error() -> &'static str { t!("Không đọc được dữ liệu, hãy thử lại", "Cannot read data. Please try again") }

fn rpc_result(body: &[u8], id: u32) -> Result<Value, String> {
    let response = |mut v: Value| {
        if v["jsonrpc"] != "2.0" || v["id"] != id || v.get("error").is_some() || !v["result"].is_object() {
            return Err(mcp_error().into());
        }
        Ok(v["result"].take())
    };
    if let Ok(v) = serde_json::from_slice(body) {
        return response(v);
    }
    let text = std::str::from_utf8(body).map_err(|_| mcp_error())?.replace("\r\n", "\n");
    // Chỉ nhận sự kiện đã kết thúc bằng một dòng trống.
    for event in text.split_inclusive("\n\n").filter(|s| s.ends_with("\n\n")) {
        let data = event.lines().filter_map(|l| l.strip_prefix("data:")).collect::<Vec<_>>().join("\n");
        if data.is_empty() {
            continue;
        }
        let v: Value = serde_json::from_str(&data).map_err(|_| mcp_error())?;
        if v["id"] == id {
            return response(v);
        }
    }
    Err(mcp_error().into())
}

fn mcp_value(result: &Value) -> Result<Value, String> {
    if result["isError"] == true {
        return Err(t!("Hãy kiểm tra tên và quyền đọc của tài khoản", "Check the name and account permissions").into());
    }
    if let Some(v) = result.get("structuredContent").filter(|v| !v.is_null()) {
        return Ok(v.clone());
    }
    serde_json::from_str(result["content"][0]["text"].as_str().ok_or(mcp_error())?).map_err(|_| mcp_error().into())
}

// Giữ nguyên dữ liệu GraphQL cho khoá cá nhân. Phiên MCP chỉ dùng để đọc việc của chính mình.
fn linear_issues(mut result: Value) -> Result<Value, String> {
    let mut issues = result.get_mut("issues").map(Value::take).unwrap_or(result);
    let rows = issues.as_array_mut().ok_or(mcp_error())?;
    rows.retain(|v| !matches!(v["statusType"].as_str(), Some("completed" | "canceled" | "duplicate"))
        && !matches!(v["status"].as_str(), Some("Done" | "Canceled" | "Duplicate")));
    for row in rows {
        if !row.is_object() { return Err(mcp_error().into()); }
        let kind = row["statusType"].as_str().unwrap_or_else(|| if row["status"] == "In Progress" { "started" } else { "unstarted" });
        row["state"] = serde_json::json!({"type":kind, "name":row["status"]});
        if row["priority"].is_object() {
            row["priorityLabel"] = row["priority"]["name"].take();
            row["priority"] = row["priority"]["value"].take();
        }
    }
    Ok(serde_json::json!({"data":{"viewer":{"assignedIssues":{"nodes":issues}}}}))
}

fn fetch_mcp(req: &PreparedRequest, call: &plugin::McpCall) -> Result<Value, String> {
    use serde_json::json;
    let mut headers = vec![("Content-Type", "application/json"), ("Accept", "application/json, text/event-stream")];
    if let Some((_, auth)) = req.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("Authorization")) {
        headers.push(("Authorization", auth));
    }
    let send = |headers: &[(&str, &str)], body: Value| {
        let r = http::send("POST", &call.url, headers, Some(body.to_string().as_bytes()), HTTP_LIMIT, HTTP_TIMEOUT, Redirects::Never)
            .map_err(connection_error)?;
        if r.status == 401 {
            return Err(t!("Phiên đã hết hạn, hãy đăng nhập lại", "Session expired. Sign in again").into());
        }
        if !(200..300).contains(&r.status) {
            return Err(service_error(r.status, &serde_json::from_slice(&r.body).unwrap_or_default()));
        }
        Ok(r)
    };
    let init = send(&headers, json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
        "protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"Pilune","version":env!("CARGO_PKG_VERSION")}
    }}))?;
    let info = rpc_result(&init.body, 1)?;
    let version = info["protocolVersion"].as_str().ok_or(mcp_error())?;
    if !matches!(version, "2025-11-25" | "2025-06-18" | "2025-03-26") {
        return Err(mcp_error().into());
    }
    headers.push(("MCP-Protocol-Version", version));
    if let Some(session) = init.mcp_session.as_deref() {
        headers.push(("Mcp-Session-Id", session));
    }
    send(&headers, json!({"jsonrpc":"2.0","method":"notifications/initialized"}))?;
    let reply = send(&headers, json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":call.tool,"arguments":call.args}}))?;
    mcp_value(&rpc_result(&reply.body, 2)?)
}

/// Dùng cùng mẫu yêu cầu và cách dựng mặt với lần đọc định kỳ, không ghi lịch sử thử.
fn check_plugin(
    e: &mut Entry,
    mut cfg: BTreeMap<String, String>,
    check: &mut PluginCheck,
    read: &SecretReader,
    write: &SecretWriter,
    calendars: &mut Option<time::Data>,
) -> Result<(String, Face), String> {
    let spec = &e.spec;
    if check.public.keys().any(|k| !spec.fields.iter().any(|f| f.key == *k && !f.secret))
        || check.secrets.keys().any(|k| !spec.fields.iter().any(|f| f.key == *k && f.secret))
    {
        return Err(t!("Plugin đã đổi, hãy mở lại trang này", "Plugin changed. Reopen this page").into());
    }
    cfg.extend(check.public.clone());
    if e.bundled && spec.id == "shopify" && !cfg.get("shop").is_some_and(|s| {
        s.strip_suffix(".myshopify.com").is_some_and(|shop| !shop.is_empty() && shop.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
    }) {
        return Err(t!("Hãy nhập đúng tên miền đuôi .myshopify.com", "Enter the store domain ending in .myshopify.com").into());
    }
    let owner = secret_owner(spec, e.bundled, &cfg);
    let mut secrets = secrets_for(spec, &owner, read);
    let mut signed_in = false;
    if let Some((k, flow)) = account(spec, &owner)
        && secrets.get(k).is_some_and(|v| v.starts_with("\0oauth:"))
    {
        if check.secrets.contains_key(k) {
            return Err(t!("Hãy đăng xuất trước khi đổi khoá", "Sign out before changing the key").into());
        }
        secrets.insert(k.into(), flow.access()?);
        signed_in = true;
    }
    if check.use_session {
        let key = spec.fields.iter().find(|f| f.secret).ok_or_else(session_error)?;
        if !e.bundled || e.local_tool.is_none() { return Err(session_error().into()); }
        if secrets.get(&key.key).is_some_and(|v| v != LOCAL_SESSION) {
            return Err(t!("Hãy xoá khoá đã lưu trước khi dùng phiên trên máy", "Remove the saved key before switching to a local session").into());
        }
        check.secrets.insert(key.key.clone(), LOCAL_SESSION.into());
    } else if let Some(g) = &spec.google && let Some(raw) = check.secrets.get_mut(&g.key_field) {
        *raw = google::prepare_secret(raw)?;
    }
    secrets.extend(check.secrets.clone());
    for f in &spec.fields {
        let value = if f.secret { secrets.get(&f.key) } else { cfg.get(&f.key) };
        if !f.optional && value.is_none_or(String::is_empty) && (f.secret || f.default.is_empty()) {
            return Err(tf!("Hãy điền ô “{}”", "Fill in “{}”", f.name));
        }
    }
    let local = e.bundled && local_session(spec, &secrets);
    let google = if let Some(g) = &spec.google {
        let raw = secrets.get(&g.key_field).ok_or(t!("Hãy chọn tệp khoá Google", "Choose your Google key file"))?;
        Some(if local { google_session(&spec.id)? } else if signed_in { raw.clone() } else { google::access_token(raw, &g.scopes, 0, None)?.0 })
    } else { None };
    let data = collect_data(spec, e.dir.as_deref(), &cfg, &secrets, google.as_deref(), signed_in, calendars)?;
    if data.is_empty() {
        return Err(t!("Chưa nhận được dữ liệu, hãy thử lại", "No data received. Try again").into());
    }
    let face = spec.render(&data, &cfg, local_now());
    let summary = face.chip.iter().filter_map(|b| match b {
        widget::Bit::Number(v) | widget::Bit::Text(v, _) if !v.is_empty() => Some(v.as_str()),
        _ => None,
    }).collect::<Vec<_>>().join(" ");
    let hidden: Vec<_> = secrets.values().chain(google.iter()).map(String::as_str).collect();
    let preview = plugin::sanitize_error(&summary, &hidden);
    for (k, v) in &check.secrets {
        write(&owner, k, v).map_err(|_| t!("Windows chưa lưu được khoá, hãy thử lại", "Windows could not save the key. Try again"))?;
    }
    e.secret_error = None;
    Ok((preview, face))
}

fn connection_error(e: io::Error) -> String {
    match e.kind() {
        io::ErrorKind::TimedOut => t!("Chờ quá lâu, hãy kiểm tra mạng và thử lại", "Timed out. Check your connection and retry").to_string(),
        io::ErrorKind::PermissionDenied => t!("chuyển hướng sang tên miền khác", "Cross-domain redirect").to_string(),
        io::ErrorKind::InvalidData => t!("phản hồi vượt quá 4 MB", "Response over 4 MB").to_string(),
        _ => t!("Không kết nối được, hãy kiểm tra mạng", "Cannot connect. Check your internet connection").to_string(),
    }
}

fn service_error(status: u16, v: &Value) -> String {
    let code = v["error"]["code"].as_str().unwrap_or_default();
    let message = v["error"]["message"].as_str().unwrap_or_default().to_ascii_lowercase();
    if matches!(code, "token_expired" | "expired_token") || message.contains("expired") || v["error"]["error_subcode"] == 463 {
        return t!("Khoá đã hết hạn, hãy tạo khoá mới hoặc đăng nhập lại", "Key expired. Create a new key or sign in again").into();
    }
    if v["error"]["type"] == "OAuthException" || v["error"]["details"][0]["reason"] == "API_KEY_INVALID" {
        return t!("Khoá không hợp lệ, hãy chép lại toàn bộ khoá", "Invalid key. Copy the entire key again").into();
    }
    match status {
        401 if v["name"] != "restricted_api_key" => t!("Khoá không đúng, hãy chép lại toàn bộ khoá", "Invalid key. Copy the entire key again"),
        401 | 403 => t!("Thiếu quyền đọc, hãy kiểm tra quyền đã chọn", "Read access denied. Check the permissions"),
        400 | 404 | 422 => t!("Không tìm thấy dữ liệu, hãy xem lại tên hoặc mã", "Not found. Check the name or ID"),
        402 => t!("Hãy kiểm tra gói dịch vụ và số dư", "Check your plan and balance"),
        429 => t!("Đã hỏi quá nhiều lần, hãy thử lại sau", "Too many requests. Try again later"),
        _ => return tf!("Dịch vụ đang bận, hãy thử lại sau ({status})", "Service busy. Try again later ({status})"),
    }.into()
}

fn fetch_json(req: &PreparedRequest) -> Result<Value, String> {
    fetch_with_timeout(req, HTTP_TIMEOUT)
}

fn fetch_with_timeout(req: &PreparedRequest, timeout: Duration) -> Result<Value, String> {
    let hdrs: Vec<(&str, &str)> = req.headers.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
    // Codeforces allows a single call every two seconds, including setup checks.
    if req.url.starts_with("https://codeforces.com/api/") {
        static LAST: Mutex<Option<Instant>> = Mutex::new(None);
        let mut last = LAST.lock().unwrap();
        if let Some(at) = *last {
            thread::sleep(Duration::from_millis(2100).saturating_sub(at.elapsed()));
        }
        *last = Some(Instant::now());
    }
    let redirects = if req.no_redirect { Redirects::Never } else if req.uses_secret { Redirects::SameHost } else { Redirects::Follow };
    let reply = http::send(
        &req.method,
        &req.url,
        &hdrs,
        req.body.as_deref().map(str::as_bytes),
        HTTP_LIMIT,
        timeout,
        redirects,
    )
    .map_err(connection_error)?;
    if reply.status == 204 && req.no_redirect && req.method == "POST" {
        return Ok(Value::Null);
    }
    let parsed = if req.url.starts_with("https://lichess.org/api/games/user/") && reply.status == 200 {
        serde_json::Deserializer::from_slice(&reply.body).into_iter::<Value>().collect::<Result<Vec<_>, _>>().map(Value::Array)
    } else {
        serde_json::from_slice::<Value>(&reply.body)
    };
    if !(200..300).contains(&reply.status) {
        return Err(service_error(reply.status, &parsed.unwrap_or_default()));
    }
    let v = parsed.map_err(|_| t!("Dịch vụ trả dữ liệu không đọc được, hãy thử lại", "Unreadable response. Try again"))?;
    // Một số dịch vụ trả lỗi trong nội dung dù HTTP báo thành công.
    if v["status"] == "error" && req.url.starts_with("https://api.twelvedata.com/") {
        return Err(service_error(v["code"].as_u64().unwrap_or(400) as u16, &v));
    }
    if req.url.starts_with("https://leetcode.com/") && v["data"]["matchedUser"].is_null()
        || req.url.starts_with("https://www.googleapis.com/youtube/v3/channels?") && v["items"][0].is_null()
        || req.url.starts_with("https://api.x.com/") && v["data"].is_null()
        || req.url.starts_with("https://api.coingecko.com/") && v[0].is_null()
    {
        return Err(service_error(404, &v));
    }
    if req.url.starts_with("https://codeforces.com/api/") && v["status"] == "FAILED" {
        return Err(service_error(if v["comment"].as_str().is_some_and(|s| s.contains("limit")) { 429 } else { 404 }, &v));
    }
    if req.url.starts_with("https://ws.audioscrobbler.com/") && let Some(code) = v["error"].as_u64() {
        return Err(service_error(match code { 6 => 404, 10 | 26 => 401, 29 => 429, _ => 503 }, &v));
    }
    if req.url == "https://graphql.anilist.co" && v["data"]["MediaListCollection"].is_null() {
        return Err(service_error(404, &v));
    }
    if req.url.starts_with("https://api.linear.app/") && v["data"]["viewer"].is_null() {
        return Err(service_error(403, &v));
    }
    Ok(v)
}

#[cfg(test)]
fn execute_plugin(
    spec: &Spec,
    dir: Option<&Path>,
    cfg: &BTreeMap<String, String>,
    secrets: &BTreeMap<String, String>,
) -> Result<Face, String> {
    execute_plugin_with_google_token(spec, dir, cfg, secrets, None)
}

#[cfg(test)]
fn execute_plugin_with_google_token(
    spec: &Spec,
    dir: Option<&Path>,
    cfg: &BTreeMap<String, String>,
    secrets: &BTreeMap<String, String>,
    google_token: Option<&str>,
) -> Result<Face, String> {
    let data = collect_data(spec, dir, cfg, secrets, google_token, false, &mut None)?;
    Ok(spec.render(&data, cfg, local_now()))
}

#[allow(clippy::too_many_arguments)]
fn execute_plugin_with(
    spec: &Spec,
    dir: Option<&Path>,
    cfg: &BTreeMap<String, String>,
    secrets: &BTreeMap<String, String>,
    sig: u64,
    mut history: History,
    history_dir: &Path,
    mut google_cache: Option<google::CachedToken>,
    signed_in: bool,
    log: &(dyn Fn(&str, &str) + Send),
    calendars: &mut Option<time::Data>,
) -> (Result<(Face, History), String>, Option<google::CachedToken>) {
    let token_str = if let Some(g) = &spec.google {
        let Some(raw) = secrets.get(&g.key_field).filter(|s| !s.is_empty()) else {
            return (Err(t!("thiếu khoá JSON của Google", "Google JSON key missing").into()), None);
        };
        if dir.is_none() && local_session(spec, secrets) {
            match google_session(&spec.id) {
                Ok(token) => Some(token),
                Err(why) => return (Err(why), None),
            }
        } else if signed_in {
            Some(raw.clone())
        } else {
            match google::access_token(raw, &g.scopes, sig, google_cache.as_ref()) {
                Ok((tok, fresh)) => {
                    if let Some(c) = fresh {
                        google_cache = Some(c);
                    }
                    Some(tok)
                }
                Err(e) => return (Err(e), None),
            }
        }
    } else {
        None
    };

    let mut data = match collect_data(spec, dir, cfg, secrets, token_str.as_deref(), signed_in, calendars) {
        Ok(d) => d,
        Err(e) => {
            // Token bị từ chối thì bỏ cache trong RAM để lần sau xin token mới.
            if token_str.is_some() {
                google_cache = None;
            }
            let cleaned = match token_str.as_deref() {
                Some(tok) => plugin::sanitize_error(&e, &[tok]),
                None => e,
            };
            return (Err(cleaned), google_cache);
        }
    };
    let now = local_now();
    if !spec.keeps.is_empty() {
        if history.record(spec, &data, cfg, sig, now)
            && save_history(history_dir, &spec.id, &history).is_err()
        {
            log("plugin", &format!("{}: không ghi được lịch sử ngày", spec.id));
        }
        data.insert("remember".into(), history.to_value());
    }
    (Ok((spec.render(&data, cfg, now), history)), google_cache)
}

mod caldav;
mod games;

fn collect_data(
    spec: &Spec,
    dir: Option<&Path>,
    cfg: &BTreeMap<String, String>,
    secrets: &BTreeMap<String, String>,
    google_token: Option<&str>,
    signed_in: bool,
    calendars: &mut Option<time::Data>,
) -> Result<Map<String, Value>, String> {
    let now = local_now();
    if spec.native() == Some("caldav") {
        return caldav::read(cfg, secrets, now.unix, calendars);
    }
    if spec.native().is_some() {
        return Ok(Map::new());
    }
    if dir.is_none() && local_session(spec, secrets) && spec.google.is_none() {
        return local_data(&spec.id, cfg, |args| session_output(&spec.id, args));
    }
    if !spec.command.is_empty() {
        let cwd = dir.ok_or_else(|| t!("plugin lệnh phải nằm trong thư mục riêng", "Command plugin needs its own folder").to_string())?;
        let env = spec.env_vars(cfg, secrets);
        let value = run_command_with_timeout(cwd, &spec.command, &env, CMD_TIMEOUT)?;
        let mut data = Map::new();
        data.insert("command".into(), value);
        return Ok(data);
    }

    let mut data = Map::new();
    for i in 0..spec.requests.len() {
        let allow_error = spec.requests[i].allow_error;
        let mut req = match spec.prepare_request_with_google(i, &data, cfg, secrets, google_token, now) {
            Ok(Some(req)) => req,
            Ok(None) => continue,
            Err(_) if allow_error => continue,
            Err(e) => return Err(e),
        };
        let name = req.name.clone();
        let linear = signed_in && spec.id == "linear"
            && spec.login.as_ref().is_some_and(|l| l.server == "https://mcp.linear.app");
        if linear {
            req.mcp = Some(plugin::McpCall {
                url: "https://mcp.linear.app/mcp".into(), tool: "list_issues".into(), rest_fallback: false,
                args: [("assignee".into(), "me".into()), ("limit".into(), 50.into())].into_iter().collect(),
            });
            req.headers = vec![("Authorization".into(), format!("Bearer {}", secrets.get("key").ok_or(mcp_error())?))];
        }
        let result = match &req.mcp {
            Some(call) if linear => fetch_mcp(&req, call).and_then(linear_issues),
            Some(call) if signed_in || !call.rest_fallback => fetch_mcp(&req, call),
            _ => fetch_json(&req),
        };
        let mut merged = match result {
            Ok(v) => v,
            Err(_) if allow_error => continue,
            Err(e) => return Err(e),
        };
        if let Some(array_path) = spec.page_array(i) {
            let mut cur_page = merged.clone();
            for page_num in 2..=MAX_PAGES {
                let next_req = match spec.next_page_request_with_google(
                    i,
                    page_num,
                    &cur_page,
                    &data,
                    cfg,
                    secrets,
                    google_token,
                    now,
                ) {
                    Ok(Some(r)) => r,
                    Ok(None) => break,
                    Err(_) if allow_error => break,
                    Err(e) => return Err(e),
                };
                let next_page = match fetch_json(&next_req) {
                    Ok(v) => v,
                    Err(_) if allow_error => break,
                    Err(e) => return Err(e),
                };
                let added = plugin::merge_page(&mut merged, &next_page, array_path);
                if added == 0 {
                    break;
                }
                cur_page = next_page;
            }
        }
        data.insert(name, merged);
    }
    if matches!(spec.id.as_str(), "chess" | "tv-shows") && data.is_empty() { return Err(service_error(404, &Value::Null)); }
    if spec.id == "home-assistant" && !cfg.get("entities").is_some_and(|ids|
        ids.split(',').map(str::trim).any(|id| data["states"].as_array().is_some_and(|rows| rows.iter().any(|v| v["entity_id"] == id))))
    {
        return Err(service_error(404, &Value::Null));
    }
    Ok(data)
}

// Chỉ cất dấu chọn trong Credential Manager. Không sao chép tệp đăng nhập của công cụ.
const LOCAL_SESSION: &str = "\0pilune-local-session";

fn session_tool(id: &str) -> Option<&'static str> {
    match id {
        "google-analytics" | "search-console" => Some("gcloud"),
        "sentry" => Some("sentry"),
        "vercel" => Some("vercel"),
        _ => None,
    }
}

fn session_program(id: &str) -> Option<PathBuf> {
    crate::repos::find_in_path(session_tool(id)?, &["exe", "cmd"])
}

fn local_session(spec: &Spec, secrets: &BTreeMap<String, String>) -> bool {
    session_tool(&spec.id).is_some() && secrets.values().any(|v| v == LOCAL_SESSION)
}

fn session_error() -> &'static str {
    t!("Không đọc được phiên trên máy. Kiểm tra đăng nhập và quyền đọc hoặc dùng khoá API.",
       "Cannot use the local session. Check sign-in and read access or use an API key.")
}

fn session_output(id: &str, args: &[&str]) -> Result<Vec<u8>, String> {
    let path = session_program(id).ok_or_else(session_error)?;
    let dir = path.parent().ok_or_else(session_error)?;
    let mut cmd = vec![path.to_str().ok_or_else(session_error)?.to_owned()];
    cmd.extend(args.iter().map(|s| s.to_string()));
    run_bytes(dir, &cmd, &[("CI".into(), "1".into())], CMD_TIMEOUT).map_err(|_| session_error().into())
}

fn google_session(id: &str) -> Result<String, String> {
    let bytes = session_output(id, &["auth", "application-default", "print-access-token"])?;
    let token = std::str::from_utf8(&bytes).map_err(|_| session_error())?.trim();
    if token.is_empty() || !token.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(session_error().into());
    }
    Ok(token.into())
}

fn local_data(
    id: &str,
    cfg: &BTreeMap<String, String>,
    run: impl FnOnce(&[&str]) -> Result<Vec<u8>, String>,
) -> Result<Map<String, Value>, String> {
    let slug = |key: &str| {
        let s = cfg.get(key).map_or("", String::as_str);
        if s.len() > 128 || !s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')) {
            return Err(service_error(400, &Value::Null));
        }
        Ok(s)
    };
    let (key, bytes) = match id {
        "vercel" => {
            let team = slug("team")?;
            let mut args = vec!["api", "/v7/deployments", "--method", "GET", "-f", "limit=12", "--raw"];
            let item = format!("teamId={team}");
            if !team.is_empty() { args.extend(["-f", &item]); }
            ("d", run(&args)?)
        }
        "sentry" => {
            let org = slug("org")?;
            if org.is_empty() || cfg.get("host").is_some_and(|s| !s.is_empty() && s != "sentry.io") {
                return Err(t!("Phiên Sentry cần tên tổ chức trên sentry.io", "Enter an organization on sentry.io").into());
            }
            let endpoint = format!("organizations/{org}/issues/");
            ("issues", run(&["api", &endpoint, "--method", "GET", "-f", "query=is:unresolved",
                "-f", "statsPeriod=24h", "-f", "sort=freq", "-f", "limit=25", "--json"])?)
        }
        _ => return Err(session_error().into()),
    };
    let mut v: Value = serde_json::from_slice(&bytes).map_err(|_| session_error())?;
    if id == "sentry" && v["data"].is_array() { v = v["data"].take(); }
    if (id == "sentry" && !v.is_array()) || (id == "vercel" && !v["deployments"].is_array()) {
        return Err(session_error().into());
    }
    Ok([(key.into(), v)].into_iter().collect())
}

fn resolve_program(dir: &Path, program: &str) -> PathBuf {
    if !program.contains(['\\', '/', ':']) {
        let local = dir.join(program);
        if local.is_file() {
            return local;
        }
    }
    PathBuf::from(program)
}

fn run_command_with_timeout(
    dir: &Path,
    cmd: &[String],
    env: &[(String, String)],
    timeout: Duration,
) -> Result<Value, String> {
    let bytes = run_bytes(dir, cmd, env, timeout)?;
    serde_json::from_slice(&bytes).map_err(|_| t!("kết quả lệnh không phải JSON", "Output is not JSON").to_string())
}

fn run_bytes(dir: &Path, cmd: &[String], env: &[(String, String)], timeout: Duration) -> Result<Vec<u8>, String> {
    run_bytes_timed(dir, cmd, env, timeout, Instant::elapsed)
}

fn run_bytes_timed(
    dir: &Path,
    cmd: &[String],
    env: &[(String, String)],
    timeout: Duration,
    mut elapsed: impl FnMut(&Instant) -> Duration,
) -> Result<Vec<u8>, String> {
    let (program, args) = cmd.split_first().ok_or_else(|| t!("lệnh trống", "Empty command").to_string())?;
    let job = crate::quota::job().ok_or_else(|| t!("không tạo được nhóm tiến trình", "Could not create process group").to_string())?;
    let mut command = Command::new(resolve_program(dir, program));
    command
        .args(args)
        .current_dir(dir)
        .creation_flags((CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS | CREATE_SUSPENDED).0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for (k, v) in env {
        command.env(k, v);
    }
    let mut child = command.spawn().map_err(|_| t!("không chạy được lệnh", "Command failed").to_string())?;
    let start = Instant::now();
    if crate::quota::attach(&job, &child).is_none() {
        let _ = child.kill();
        let _ = child.wait();
        return Err(t!("không gắn được giới hạn cho lệnh", "Could not limit command").into());
    }
    let stdout = child.stdout.take().ok_or_else(|| t!("không đọc được đầu ra lệnh", "Cannot read command output").to_string())?;
    let (tx, rx) = mpsc::sync_channel(1);
    let reader = thread::Builder::new().name("plugin-read".into()).spawn(move || {
        let mut buf = Vec::new();
        let res = stdout.take(CMD_LIMIT + 1).read_to_end(&mut buf).map(|_| buf);
        let _ = tx.send(res);
    }).expect("Không tạo được luồng plugin-doc");

    let read_res = rx.recv_timeout(timeout.saturating_sub(elapsed(&start)));
    let bytes = match read_res {
        Ok(Ok(buf)) if buf.len() as u64 <= CMD_LIMIT => buf,
        Ok(Ok(_)) => {
            drop(job);
            let _ = child.wait();
            let _ = reader.join();
            return Err(t!("kết quả lệnh vượt quá 1 MB", "Output over 1 MB").into());
        }
        Ok(Err(_)) => {
            drop(job);
            let _ = child.wait();
            let _ = reader.join();
            return Err(t!("không đọc được đầu ra lệnh", "Cannot read command output").into());
        }
        Err(_) => {
            drop(job);
            let _ = child.wait();
            let _ = reader.join();
            return Err(t!("lệnh chạy quá giờ", "Command timed out").into());
        }
    };

    // Đợi tiến trình chính thoát trong phần thời gian còn lại.
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if elapsed(&start) < timeout => thread::sleep(Duration::from_millis(15)),
            _ => break None,
        }
    };
    drop(job);
    let _ = child.wait();
    let _ = reader.join();
    let Some(status) = status else {
        return Err(t!("lệnh chạy quá giờ", "Command timed out").into());
    };
    if !status.success() {
        return Err(t!("lệnh trả mã lỗi", "Command failed").into());
    }
    Ok(bytes)
}

// ---- Theo dõi thư mục plugin đổi ----

fn signal() -> io::Result<OwnedHandle> {
    // SAFETY: Sự kiện không tên, chuyển quyền đóng duy nhất cho OwnedHandle.
    unsafe { Ok(OwnedHandle::from_raw_handle(CreateEventW(None, true, false, None)?.0)) }
}

fn start_watcher(folder: &Path, shared: Arc<(Mutex<Shared>, Condvar)>) -> Option<DirWatcher> {
    let stop = Arc::new(signal().ok()?);
    let dir = folder.to_path_buf();
    let end = stop.clone();
    let thread = thread::Builder::new()
        .name("plugin-dir".into())
        .spawn(move || {
            let _ = watch_dir(&dir, &end, &shared);
        })
        .ok()?;
    Some(DirWatcher { stop, thread: Some(thread) })
}

fn watch_dir(dir: &Path, stop: &OwnedHandle, shared: &Arc<(Mutex<Shared>, Condvar)>) -> io::Result<()> {
    let file = OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY.0)
        .custom_flags((FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED).0)
        .open(dir)?;
    let mut changes = crate::changes::Changes::new(file, 1024)?;
    let events = [HANDLE(stop.as_raw_handle()), changes.event()];
    let mut timeout = INFINITE;
    loop {
        changes.arm(true)?;
        // SAFETY: Both events remain open for the lifetime of the watch.
        let r = unsafe { WaitForMultipleObjects(&events, false, timeout) };
        if r == WAIT_OBJECT_0 {
            return Ok(());
        }
        if r == WAIT_TIMEOUT {
            let mut st = shared.0.lock().unwrap();
            st.reload = true;
            shared.1.notify_one();
            timeout = INFINITE;
        } else if r.0 == WAIT_OBJECT_0.0 + 1 {
            changes.finish()?;
            timeout = 300;
        } else {
            return Err(io::Error::last_os_error());
        }
    }
}

fn unix_now() -> Unix {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as Unix
}

fn system_time_secs(st: &SYSTEMTIME) -> i64 {
    time::day_number(i32::from(st.wYear), st.wMonth as u8, st.wDay as u8) * 86_400
        + i64::from(st.wHour) * 3_600
        + i64::from(st.wMinute) * 60
        + i64::from(st.wSecond)
}

fn local_now() -> Now {
    let unix = unix_now();
    // SAFETY: Đọc giờ hệ thống UTC và đổi sang giờ địa phương vào hai struct cục bộ.
    let tz = unsafe {
        let ft = GetSystemTimeAsFileTime();
        let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
        if FileTimeToSystemTime(&ft, &mut utc).is_ok()
            && SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_ok()
        {
            system_time_secs(&local) - system_time_secs(&utc)
        } else {
            0
        }
    };
    Now { unix, tz }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pilune_core::widget::{Bit, Block};
    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            static SEQ: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "pilune-plug-{}-{}-{}",
                std::process::id(),
                SEQ.fetch_add(1, Ordering::Relaxed),
                SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
            ));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn no_secrets(_owner: &str, _key: &str) -> Option<String> {
        None
    }

    #[test]
    fn local_plugins_install_once_and_load_from_disk() {
        let dir = Temp::new();
        install_local(&dir.0).unwrap();
        assert!(!watch_custom_plugins(&dir.0));
        let load = || load_all(&dir.0, &dir.0, &Config::default(), &(Arc::new(no_secrets) as SecretReader),
            false, vec![], &|_, reason| panic!("{reason}"));
        let entries = load();
        assert_eq!(entries.len(), LOCAL.len());
        for entry in &entries {
            assert_eq!(entry.spec.native(), Some(entry.id));
            assert_eq!(entry.dir, Some(dir.0.join(entry.id)));
            assert!(!entry.bundled);
        }
        let dav = &entries.iter().find(|e| e.id == "caldav").unwrap().spec;
        let mut cfg = BTreeMap::from([("server".into(), "https://calendar.example/".into()), ("user".into(), "a".into())]);
        let sig = input_signature(dav, &cfg, &BTreeMap::new());
        assert_eq!(secret_owner(dav, false, &cfg), caldav::owner(&cfg).unwrap());
        cfg.insert("excluded".into(), "test".into());
        assert_ne!(input_signature(dav, &cfg, &BTreeMap::new()), sig);
        fs::remove_file(dir.0.join("caldav/plugin.toml")).unwrap();
        install_local(&dir.0).unwrap();
        assert!(!load().iter().any(|e| e.id == "caldav"));
        fs::remove_file(dir.0.join("league/plugin.toml")).unwrap();
        let steam = dir.0.join("steam/plugin.toml");
        let put = |path: &Path, text: &str, edited: bool| {
            fs::write(path, text).unwrap();
            let at = fs::metadata(dir.0.join(".pilune-local-v1")).unwrap().modified().unwrap();
            let at = if edited { at + Duration::from_secs(1) } else { at - Duration::from_secs(1) };
            fs::File::options().write(true).open(path).unwrap().set_modified(at).unwrap();
        };
        put(&steam, &fs::read_to_string(&steam).unwrap().replace("Steam", "Steam A"), true);
        // An old stock manifest that nobody edited follows the new version, each time it changes.
        let epic = dir.0.join("epic/plugin.toml");
        let new = fs::read_to_string(&epic).unwrap();
        for _ in 0..2 {
            put(&epic, &new.replace("m-plugin-epicgames", "f-games"), false);
            install_local(&dir.0).unwrap();
            assert_eq!(fs::read_to_string(&epic).unwrap(), new);
        }
        let entries = load();
        assert!(!entries.iter().any(|e| e.id == "league"));
        assert!(entries.iter().any(|e| e.spec.name == "Steam A"));
    }

    #[test]
    fn mcp_handshake_keeps_session_and_streams_result() {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            for (method, body) in [
                ("initialize", r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18"}}"#),
                ("notifications/initialized", ""),
                ("tools/call", "data: {\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{\"structuredContent\":{\"n\":7}}}\n\n")
            ] {
                let (mut s, _) = listener.accept().unwrap();
                let raw = google::tests::read_http_request(&mut s);
                let (head, data) = raw.split_once("\r\n\r\n").unwrap();
                let value: Value = serde_json::from_str(data).unwrap();
                assert!(value["method"] == method);
                if method != "initialize" {
                    assert!(head.to_ascii_lowercase().contains("mcp-session-id: example"));
                }
                let status = if body.is_empty() { "202 Accepted" } else { "200 OK" };
                write!(s, "HTTP/1.1 {status}\r\nMcp-Session-Id: example\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        let spec = Spec::parse("datafast", include_str!("../plugin/datafast/plugin.toml")).unwrap();
        let req = spec.prepare_request(0, &Map::new(), &BTreeMap::new(), &BTreeMap::new(), local_now()).unwrap().unwrap();
        let mut call = req.mcp.clone().unwrap();
        assert!(!call.args["startAt"].as_str().unwrap().contains('{'));
        call.url = url;
        assert_eq!(fetch_mcp(&req, &call).unwrap()["n"], 7);
        server.join().unwrap();
    }

    #[test]
    fn mcp_replies_and_tool_policy() {
        let ok = r#"{"jsonrpc":"2.0","id":2,"result":{"structuredContent":{"n":1}}}"#;
        assert_eq!(mcp_value(&rpc_result(ok.as_bytes(), 2).unwrap()).unwrap()["n"], 1);
        let event = format!("event: message\r\ndata: {ok}\r\n\r\n");
        assert!(rpc_result(event.trim_end().as_bytes(), 2).is_err());
        assert!(rpc_result(event.as_bytes(), 2).is_ok());
        assert!(rpc_result(ok.as_bytes(), 1).is_err());
        assert!(mcp_value(&serde_json::json!({"isError":true,"structuredContent":{}})).is_err());
        assert_eq!(mcp_value(&serde_json::json!({"content":[{"type":"text","text":"[1]"}]})).unwrap()[0], 1);
        let src = r#"
name = "MCP"
[[request]]
name = "stats"
mcp = "https://datafa.st/api/mcp"
tool = "datafast_analytics_overview"
arguments = { startAt = "{now|iso:date}" }
"#;
        assert!(Spec::parse("demo", src).is_ok());
        for bad in ["delete_user", "{field.name}", "list_and_delete"] {
            assert!(Spec::parse("demo", &src.replace("datafast_analytics_overview", bad)).is_err());
        }
    }

    #[test]
    fn bundled_plugins_have_no_vietnamese_left_in_english() {
        let vietnamese = |s: &str| s.chars().any(|c| matches!(c, 'À'..='ỹ' if c != '×' && c != '÷'));
        for &(id, src) in BUNDLED {
            let english = plugin::to_english(src).unwrap();
            assert!(Spec::parse(id, &english).is_ok(), "{id}");
            for line in english.lines().filter(|l| !l.trim_start().starts_with('#')) {
                let line = line.split(" # ").next().unwrap();
                assert!(!vietnamese(line), "{id}: chưa dịch {line}");
            }
        }
    }

    #[test]
    fn home_control_rejects_even_same_origin_redirects() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let spec = Spec::parse("home-assistant", include_str!("../plugin/home-assistant/plugin.toml")).unwrap();
        let cfg = BTreeMap::from([("host".into(), url), ("entities".into(), "light.desk".into())]);
        let other = BTreeMap::from([("host".into(), "https://example.org".into())]);
        assert_ne!(secret_owner(&spec, true, &cfg), secret_owner(&spec, true, &other));
        let secrets = BTreeMap::from([("key".into(), "demo-key".into())]);
        let post = spec.prepare_post("light.desk", &cfg, &secrets, local_now()).unwrap();
        let server = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let request = google::tests::read_http_request(&mut s);
            assert!(request.starts_with("POST /api/services/light/toggle "));
            assert!(request.contains("Bearer demo-key"));
            s.write_all(b"HTTP/1.1 307 Redirect\r\nLocation: /other\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
        });
        let error = fetch_with_timeout(&post, Duration::from_secs(4)).unwrap_err();
        server.join().unwrap();
        assert!(error.contains("307") && !error.contains("demo-key"));
    }

    #[test]
    fn adguard_home_scopes_credentials_and_rejects_redirects() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let spec = Spec::parse("adguard-home", include_str!("../plugin/adguard-home/plugin.toml")).unwrap();
        let cfg = BTreeMap::from([("host".into(), url), ("user".into(), "admin".into())]);
        let other = BTreeMap::from([("host".into(), "https://example.org".into()), ("user".into(), "admin".into())]);
        assert_ne!(secret_owner(&spec, true, &cfg), secret_owner(&spec, true, &other));
        let secrets = BTreeMap::from([("password".into(), "demo-pass".into())]);
        let get = spec.prepare_request(0, &Map::new(), &cfg, &secrets, local_now()).unwrap().unwrap();
        let server = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let request = google::tests::read_http_request(&mut s);
            assert!(request.starts_with("GET /control/status "));
            assert!(request.contains("Basic YWRtaW46ZGVtby1wYXNz"));
            s.write_all(b"HTTP/1.1 307 Redirect\r\nLocation: /other\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
        });
        let error = fetch_with_timeout(&get, Duration::from_secs(4)).unwrap_err();
        server.join().unwrap();
        assert!(error.contains("307") && !error.contains("demo-pass"));
    }

    #[test]
    fn check_with_local_server_only_saves_successful_drafts() {
        let dir = Temp::new();
        let reader: SecretReader = Arc::new(no_secrets);
        let writes = Arc::new(AtomicUsize::new(0));
        let saved = writes.clone();
        let writer: SecretWriter = Arc::new(move |_, key, val| {
            assert_eq!((key, val), ("key", "demo-key"));
            saved.fetch_add(1, Ordering::Relaxed);
            Ok(())
        });
        for (code, body, expected) in [
            (401, "{}", "Khoá không đúng"),
            (401, r#"{"error":{"code":"expired_token"}}"#, "hết hạn"),
            (403, "{}", "Thiếu quyền"),
            (404, "{}", "tên hoặc mã"),
            (429, "{}", "quá nhiều"),
            (503, "{}", "đang bận"),
            (200, "<html>demo-key</html>", "không đọc được"),
            (200, r#"{"value":42}"#, "42"),
        ] {
            let listener = TcpListener::bind("localhost:0").unwrap();
            let src = format!(r#"
name = "Demo"
[[field]]
key = "key"
secret = true
[[request]]
name = "r"
url = "http://localhost:{}/demo"
headers = {{ Authorization = "Bearer {{field.key}}" }}
[bar]
pieces = [{{number = "{{r.value}}"}}]
"#, listener.local_addr().unwrap().port());
            let spec = Spec::parse("demo", &src).unwrap();
            let server = thread::spawn(move || {
                let (mut s, _) = listener.accept().unwrap();
                assert!(google::tests::read_http_request(&mut s).contains("Bearer demo-key"));
                write!(s, "HTTP/1.1 {code} Test\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            });
            let mut e = merge_entry("demo", spec, None, false, None, &dir.0, &Config::default(), &reader, None);
            let mut draft = PluginCheck {
                use_session: false, id: "demo", turn: 1, public: BTreeMap::new(),
                secrets: BTreeMap::from([("key".into(), "demo-key".into())]),
            };
            let result = check_plugin(&mut e, BTreeMap::new(), &mut draft, &reader, &writer, &mut None);
            server.join().unwrap();
            assert_eq!(result.is_ok(), expected == "42", "{result:?}");
            let msg = result.map(|(summary, _)| summary).unwrap_or_else(|e| e);
            assert!(msg.contains(expected) && !msg.contains("demo-key"), "{code} {msg}");
            assert_eq!(writes.load(Ordering::Relaxed), usize::from(expected == "42"));
        }
    }

    #[test]
    fn check_timeout_is_distinct_from_no_network() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/demo", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let (_s, _) = listener.accept().unwrap();
            thread::sleep(Duration::from_millis(600));
        });
        let req = PreparedRequest { mcp: None, name: "demo".into(), method: "GET".into(), url,
            headers: vec![], body: None, no_redirect: false, uses_secret: false };
        let err = fetch_with_timeout(&req, Duration::from_millis(200)).unwrap_err();
        assert!(err.contains("Chờ quá lâu"), "{err}");
        server.join().unwrap();
        assert!(fetch_with_timeout(&req, Duration::from_secs(4)).unwrap_err().contains("kết nối"));
    }

    #[test]
    fn local_sessions_request_only_expected_data() {
        let mut cfg = BTreeMap::from([("team".into(), "team_123".into()), ("org".into(), "sample".into())]);
        let data = local_data("vercel", &cfg, |args| {
            assert_eq!(args, ["api", "/v7/deployments", "--method", "GET", "-f", "limit=12", "--raw", "-f", "teamId=team_123"]);
            Ok(br#"{"deployments":[]}"#.to_vec())
        }).unwrap();
        assert!(data["d"]["deployments"].is_array());
        let data = local_data("sentry", &cfg, |args| {
            assert_eq!(args[..4], ["api", "organizations/sample/issues/", "--method", "GET"]);
            Ok(br#"{"data":[{"id":42}]}"#.to_vec())
        }).unwrap();
        assert_eq!(data["issues"][0]["id"], 42);
        assert!(local_data("vercel", &cfg, |_| Ok(b"{}".to_vec())).is_err());
        cfg.insert("org".into(), "../other".into());
        assert!(local_data("sentry", &cfg, |_| unreachable!()).is_err());
        cfg.insert("team".into(), "team & echo".into());
        assert!(local_data("vercel", &cfg, |_| unreachable!()).is_err());
    }

    #[test]
    fn setup_guides_cover_all_fields_and_translate() {
        for &(id, src) in BUNDLED {
            let spec = Spec::parse(id, src).unwrap();
            if spec.fields.is_empty() { continue; }
            let en = Spec::parse(id, &plugin::to_english(src).unwrap()).unwrap();
            assert!(!spec.steps.is_empty(), "{id}");
            assert_eq!(spec.steps.len(), en.steps.len());
            assert!(spec.steps.iter().any(|s| s.link.is_some()), "{id}");
            for (a, b) in spec.steps.iter().zip(en.steps) {
                assert_ne!(a.text, b.text, "{id}");
                assert_eq!(a.link, b.link);
                assert!(a.link.as_ref().is_none_or(|u| u.starts_with("https://")));
            }
            for (a, b) in spec.fields.iter().zip(en.fields) {
                assert!(!a.detail.is_empty() && !a.hint.is_empty(), "{id}");
                assert_ne!(a.detail, b.detail, "{id}");
            }
        }
    }

    #[test]
    fn linear_mcp_maps_to_the_existing_card() {
        let data = linear_issues(serde_json::json!({"issues":[
            {"status":"Done"}, {"title":"Demo","status":"In Progress","priority":{"name":"Urgent","value":1}}
        ]})).unwrap();
        let nodes = &data["data"]["viewer"]["assignedIssues"]["nodes"];
        assert_eq!(nodes.as_array().unwrap().len(), 1);
        assert_eq!(nodes[0]["state"]["type"], "started");
        assert_eq!(nodes[0]["priority"], 1);
        assert!(linear_issues(Value::Null).is_err());
    }

    #[test]
    fn bundled_plugins_parse_cleanly() {
        assert!(BUNDLED.len() >= 3);
        for required in ["npm", "crates-io", "coin"] {
            assert!(BUNDLED.iter().any(|(id, _)| *id == required), "thiếu plugin mẫu {required}");
        }
        for &(id, src) in BUNDLED {
            assert!(widget::find(id).is_none(), "plugin kèm sẵn không được trùng tiện ích: {id}");
            let spec = Spec::parse(id, src).unwrap_or_else(|e| panic!("{id}: {e}"));
            assert!(!spec.name.is_empty());
            assert!(!spec.hosts(&BTreeMap::new()).is_empty());
            assert!(matches!(spec.icon_ref(), IconRef::Builtin(_)));
        }
    }

    #[test]
    fn real_command_runs_with_env_and_kills_process_tree_on_timeout() {
        let dir = Temp::new();
        // Lệnh thật đọc biến môi trường PILUNE_PACKAGE và in JSON.
        let script = dir.0.join("emit.cmd");
        fs::write(&script, "@echo {\"package\":\"%PILUNE_PACKAGE%\",\"stats\":7}\r\n").unwrap();
        let ok_cmd = vec!["emit.cmd".to_string()];
        let val = run_command_with_timeout(
            &dir.0,
            &ok_cmd,
            &[("PILUNE_PACKAGE".into(), "pilune".into())],
            Duration::from_secs(30),
        )
        .unwrap();
        assert_eq!(val["package"], "pilune");
        assert_eq!(val["stats"], 7);

        // Quá giờ: cả tiến trình cha (`cmd.exe`) lẫn tiến trình con (`ping.exe` giữ file `alive`) đều bị dừng.
        let hang_script = dir.0.join("hang.cmd");
        fs::write(&hang_script, "@cmd.exe /d /c \"ping -n 30 127.0.0.1 > alive\"\r\n").unwrap();
        let hang_cmd = vec!["hang.cmd".to_string()];
        let alive = dir.0.join("alive");
        let mut ready = None;
        let timeout = Duration::from_millis(800);
        let clock = crate::quota::child_clock(&alive, &mut ready);
        let err = run_bytes_timed(&dir.0, &hang_cmd, &[], timeout, clock)
            .expect_err("lệnh treo phải bị dừng quá giờ");
        let elapsed = ready.unwrap().elapsed();
        assert_eq!(err, "lệnh chạy quá giờ");
        assert!((timeout..Duration::from_secs(4)).contains(&elapsed));
        // Nếu tiến trình con vẫn sống, Windows sẽ chặn xoá file `alive`.
        assert!(crate::quota::released(&alive), "tiến trình con phải đã bị dừng");

        // Quá 1 MB stdout bị chặn.
        let fake = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake.cmd");
        let flood_cmd = vec![fake.to_string_lossy().into_owned(), "flood".into()];
        let err = run_command_with_timeout(&dir.0, &flood_cmd, &[], Duration::from_secs(30))
            .expect_err("đầu ra quá 1 MB phải bị chặn");
        assert_eq!(err, "kết quả lệnh vượt quá 1 MB");
    }

    #[test]
    fn broken_plugin_logging_does_not_block_ui_at_start_or_reload() {
        let dir = Temp::new();
        fs::create_dir(dir.0.join("broken")).unwrap();
        fs::write(dir.0.join("broken/plugin.toml"), "[").unwrap();
        let (entered, wait) = mpsc::channel();
        let (resume, paused) = mpsc::channel();
        let log = Box::new(move |_: &str, _: &str| {
            entered.send(()).unwrap();
            let _ = paused.recv_timeout(Duration::from_secs(5));
        });
        let plugins = Plugins::start_with(
            dir.0.clone(), &Config::default(), Arc::new(|_| {}), log, no_secrets, false,
        );
        for reload in [false, true] {
            if reload {
                plugins.shared.0.lock().unwrap().reload = true;
                plugins.shared.1.notify_one();
            }
            wait.recv_timeout(Duration::from_secs(5)).unwrap();
            let available = plugins.shared.0.try_lock().is_ok();
            resume.send(()).unwrap();
            assert!(available, "UI blocked during plugin load (reload={reload})");
        }
    }

    #[test]
    fn folder_collision_skipped_and_logged_and_prepare_folder_creates_sample() {
        let dir = Temp::new();
        let target = dir.0.join("plugin");
        prepare_folder(&target).unwrap();
        assert!(target.join("example/plugin.toml").is_file());
        let sample_src = fs::read_to_string(target.join("example/plugin.toml")).unwrap();
        assert!(Spec::parse("example", &sample_src).is_ok());

        // Thư mục trùng tên tiện ích có sẵn `network` phải bị bỏ qua và ghi log.
        fs::create_dir_all(target.join("network")).unwrap();
        fs::write(
            target.join("network/plugin.toml"),
            "name = \"Trùng\"\n[[request]]\nname = \"a\"\nurl = \"https://example.com\"\n",
        )
        .unwrap();

        fs::create_dir_all(target.join("x")).unwrap();
        fs::write(target.join("x/plugin.toml"), SAMPLE_PLUGIN).unwrap();
        let logs = Arc::new(Mutex::new(Vec::<String>::new()));
        let logs_c = logs.clone();
        let no_sec: SecretReader = Arc::new(no_secrets);
        let entries = load_all(
            &target,
            &dir.0.join("plugin-history"),
            &Config::default(),
            &no_sec,
            false,
            vec![],
            &move |src, msg| logs_c.lock().unwrap().push(format!("{src}: {msg}")),
        );
        assert!(!entries.iter().any(|e| e.id == "x"));
        assert!(logs.lock().unwrap().iter().any(|l| l.contains("trùng tên với plugin có sẵn")));
        assert!(entries.iter().any(|e| e.id == "example"));
        assert!(!entries.iter().any(|e| e.id == "network"));
        assert!(logs.lock().unwrap().iter().any(|l| l.contains("network") && l.contains("trùng")));
    }

    #[test]
    fn runs_only_when_wanted_clears_face_on_change_and_decodes_png_icon() {
        let dir = Temp::new();
        let plug_dir = dir.0.join("local-demo");
        fs::create_dir_all(&plug_dir).unwrap();

        // PNG 1x1 đỏ hợp lệ.
        const PNG_1X1: &[u8] = &[
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48,
            0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00,
            0x00, 0x1F, 0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78,
            0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0, 0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99,
            0x3D, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        fs::write(plug_dir.join("icon.png"), PNG_1X1).unwrap();

        let listener = TcpListener::bind("localhost:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_c = hits.clone();
        thread::spawn(move || {
            for i in 0..2 {
                let Ok((mut s, _)) = listener.accept() else { break };
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf);
                hits_c.fetch_add(1, Ordering::SeqCst);
                if i == 0 {
                    let body = r#"{"n":1234}"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = s.write_all(resp.as_bytes());
                } else {
                    let _ = s.write_all(b"HTTP/1.1 500 Err\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                }
            }
        });

        fs::write(
            plug_dir.join("plugin.toml"),
            format!(
                r#"
name = "Local Demo"
icon = "icon.png"
interval = 3600

[[field]]
key = "v"
label = "Bản"
default = "1"

[[request]]
name = "d"
url = "http://localhost:{port}/data?v={{field.v}}"

[bar]
pieces = [{{ number = "{{d.n|number}}" }}]

[[card]]
kind = "big_number"
value = "{{d.n|number}}"
"#
            ),
        )
        .unwrap();

        let (tx, rx) = mpsc::channel();
        let emit: Emit = Arc::new(move |ev| {
            if let Event::Plugins(list) = ev {
                let _ = tx.send(list);
            }
        });
        let logs = Arc::new(Mutex::new(Vec::<String>::new()));
        let logs_c = logs.clone();
        let (entered, wait) = mpsc::channel();
        let (resume, paused) = mpsc::channel();
        let mut plugins = Plugins::start_with(
            dir.0.clone(),
            &Config::default(),
            emit,
            Box::new(move |s, m| {
                logs_c.lock().unwrap().push(format!("{s}: {m}"));
                if m.contains("500") {
                    entered.send(()).unwrap();
                    let _ = paused.recv_timeout(Duration::from_secs(5));
                }
            }),
            no_secrets,
            false,
        );

        // Chưa nằm trong want -> trạng thái Off và không gọi mạng.
        let initial = rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(initial.len(), 1);
        assert_eq!(initial[0].state, PluginState::Off);
        assert!(matches!(initial[0].icon, Some(Glyph::Pic(_))));
        thread::sleep(Duration::from_millis(150));
        assert_eq!(hits.load(Ordering::SeqCst), 0);

        // Đưa vào want -> chạy ngay và trả về mặt có dữ liệu.
        let id = intern("local-demo");
        plugins.pause(true);
        plugins.want(&[id], None);
        thread::sleep(Duration::from_millis(150));
        assert_eq!(hits.load(Ordering::SeqCst), 0);
        plugins.pause(false);
        let ok_plug = loop {
            let list = rx.recv_timeout(Duration::from_secs(10)).unwrap();
            if matches!(list[0].state, PluginState::Ok(_)) {
                break list.into_iter().next().unwrap();
            }
        };
        assert_eq!(ok_plug.face.chip, vec![Bit::Number("1.234".into())]);
        assert!(matches!(ok_plug.face.card.first(), Some(Block::Hero(h)) if h.value == "1.234"));

        // Đổi cấu hình để gọi lại lần 2 (nhận HTTP 500) -> bỏ mặt cũ, báo lỗi ngắn, không lộ URL.
        let mut cfg2 = Config::default();
        cfg2.plugin.insert("local-demo".into(), BTreeMap::from([("v".into(), "2".into())]));
        plugins.config(&cfg2);
        wait.recv_timeout(Duration::from_secs(10)).unwrap();
        let available = plugins.shared.0.try_lock().is_ok();
        resume.send(()).unwrap();
        assert!(available, "UI blocked while logging HTTP failure");
        let failed_plug = loop {
            let list = rx.recv_timeout(Duration::from_secs(10)).unwrap();
            if matches!(list[0].state, PluginState::Failed(_)) {
                break list.into_iter().next().unwrap();
            }
        };
        assert_eq!(failed_plug.face, Face::default());
        let PluginState::Failed(why) = &failed_plug.state else { unreachable!() };
        assert!(why.contains("500") && !why.contains("http://"), "lỗi không gọn: {why}");
        assert!(logs.lock().unwrap().iter().any(|l| l.contains("local-demo") && l.contains("500") && !l.contains("http://")));

        // Gỡ khỏi want -> dừng và về trạng thái Off.
        plugins.want(&[], None);
        let off = loop {
            let list = rx.recv_timeout(Duration::from_secs(3)).unwrap();
            if list[0].state == PluginState::Off {
                break list.into_iter().next().unwrap();
            }
        };
        assert_eq!(off.state, PluginState::Off);
    }

    #[test]
    fn http_pagination_fetches_multiple_pages_and_merges() {
        let listener = TcpListener::bind("localhost:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            for i in 0..3 {
                let Ok((mut s, _)) = listener.accept() else { break };
                let mut buf = [0u8; 2048];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let body = match i {
                    0 => r#"{"has_more":true,"data":[{"id":"a","v":10},{"id":"b","v":20}]}"#,
                    1 => {
                        assert!(req.contains("starting_after=b&page=2"), "{req}");
                        r#"{"has_more":true,"data":[{"id":"c","v":30}]}"#
                    }
                    _ => {
                        assert!(req.contains("starting_after=c&page=3"), "{req}");
                        r#"{"has_more":false,"data":[{"id":"d","v":40}]}"#
                    }
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(resp.as_bytes());
            }
        });

        let toml = format!(
            r#"
name = "Trang"
[[request]]
name = "list"
url = "http://localhost:{port}/items?limit=2"
items = "data"
has_more = "{{page.has_more}}"
next = "&starting_after={{page.data[-1].id}}&page={{page_number}}"
[bar]
pieces = [{{ number = "{{list.data.v|sum}}" }}, {{ dim = "{{list.data|count}}" }}]
"#
        );
        let spec = Spec::parse("site", &toml).unwrap();
        let face = execute_plugin(&spec, None, &BTreeMap::new(), &BTreeMap::new()).unwrap();
        assert_eq!(face.chip, vec![Bit::Number("100".into()), Bit::Text("4".into(), pilune_core::widget::Tone::Muted)]);
    }

    #[test]
    fn request_when_skips_and_allow_error_continues() {
        let listener = TcpListener::bind("localhost:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            for i in 0..2 {
                let Ok((mut s, _)) = listener.accept() else { break };
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf);
                if i == 0 {
                    let _ = s.write_all(b"HTTP/1.1 503 Err\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                } else {
                    let body = r#"{"ok":"sống"}"#;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = s.write_all(resp.as_bytes());
                }
            }
        });
        let toml = format!(
            r#"
name = "Chịu lỗi"
[[field]]
key = "phu"
label = "Phụ"
optional = true
[[request]]
name = "skip"
url = "http://localhost:{port}/skip"
when = "{{field.phu}}"
[[request]]
name = "hong"
url = "http://localhost:{port}/fail"
allow_error = true
[[request]]
name = "chinh"
url = "http://localhost:{port}/ok"
[bar]
pieces = [{{ text = "{{chinh.ok}}" }}]
"#
        );
        let spec = Spec::parse("tolerant", &toml).unwrap();
        let face = execute_plugin(&spec, None, &BTreeMap::new(), &BTreeMap::new()).unwrap();
        assert_eq!(face.chip, vec![Bit::Text("sống".into(), pilune_core::widget::Tone::Plain)]);
    }

    #[test]
    fn daily_history_persists_to_disk_and_resets_on_account_change() {
        let dir = Temp::new();
        let plug_dir = dir.0.join("social-demo");
        let hist_dir = dir.0.join("plugin-history");
        fs::create_dir_all(&plug_dir).unwrap();

        let listener = TcpListener::bind("localhost:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            for count in [150_u32, 175, 20] {
                let Ok((mut s, _)) = listener.accept() else { break };
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf);
                let body = format!(r#"{{"followers":{count}}}"#);
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(resp.as_bytes());
            }
        });

        let toml = format!(
            r#"
name = "Social Demo"
interval = 3600

[[field]]
key = "username"
label = "Tài khoản"
default = "alice"

[[request]]
name = "u"
url = "http://localhost:{port}/u/{{field.username}}"

[[remember]]
name = "followers"
value = "{{u.followers}}"

[bar]
pieces = [
  {{ number = "{{u.followers|number}}" }},
  {{ text = "{{remember.followers[-1].value|subtract:=remember.followers[0].value|number:+}}", when = "{{remember.followers[1].date}}" }},
]
"#
        );
        fs::write(plug_dir.join("plugin.toml"), &toml).unwrap();

        // Ghi sẵn 1 điểm của hôm qua cho tài khoản `alice` để kiểm tra gộp qua ngày.
        let spec = Spec::parse("social-demo", &toml).unwrap();
        let sig_alice = input_signature(&spec, &BTreeMap::new(), &BTreeMap::new());
        let yesterday = {
            let now = local_now();
            let (y, m, d) = time::date_of((now.unix + now.tz).div_euclid(86_400) - 1);
            format!("{y:04}-{m:02}-{d:02}")
        };
        let mut seed = plugin::History { sig: sig_alice, day: BTreeMap::new() };
        seed.day.insert("followers".into(), vec![plugin::HistoryPoint { date: yesterday, value: 100.0 }]);
        save_history(&hist_dir, "social-demo", &seed).unwrap();

        let (tx, rx) = mpsc::channel();
        let emit: Emit = Arc::new(move |ev| {
            if let Event::Plugins(list) = ev {
                let _ = tx.send(list);
            }
        });
        let mut plugins = Plugins::start_with_history(
            dir.0.clone(),
            hist_dir.clone(),
            &Config::default(),
            emit,
            Box::new(|_, _| {}),
            no_secrets,
            false,
        );
        let id = intern("social-demo");
        plugins.want(&[id], None);

        // Lần 1: 150 -> chênh lệch +50 so với 100 hôm qua, đã ghi ra đĩa.
        let p1 = loop {
            let list = rx.recv_timeout(Duration::from_secs(10)).unwrap();
            if matches!(list[0].state, PluginState::Ok(_)) {
                break list.into_iter().next().unwrap();
            }
        };
        assert_eq!(
            p1.face.chip,
            vec![Bit::Number("150".into()), Bit::Text("+50".into(), pilune_core::widget::Tone::Plain)]
        );
        let saved1 = load_history(&hist_dir, "social-demo", sig_alice);
        assert_eq!(saved1.day["followers"].len(), 2);
        assert_eq!(saved1.day["followers"][1].value, 150.0);

        // Đổi nhịp trong plugin.toml (không đổi tài khoản) rồi Reload -> đọc lại lần 2 (175) ghi đè hôm nay, vẫn 2 điểm.
        fs::write(plug_dir.join("plugin.toml"), toml.replace("interval = 3600", "interval = 3500")).unwrap();
        plugins.ask(&Ask::Reload);
        let p2 = loop {
            let list = rx.recv_timeout(Duration::from_secs(10)).unwrap();
            if list[0].face.chip.first() == Some(&Bit::Number("175".into())) {
                break list.into_iter().next().unwrap();
            }
        };
        assert_eq!(
            p2.face.chip,
            vec![Bit::Number("175".into()), Bit::Text("+75".into(), pilune_core::widget::Tone::Plain)]
        );
        let saved2 = load_history(&hist_dir, "social-demo", sig_alice);
        assert_eq!(saved2.day["followers"].len(), 2);
        assert_eq!(saved2.day["followers"][1].value, 175.0);

        // Đổi sang tài khoản `bob` -> lịch sử cũ phải bị bỏ, chỉ còn 1 điểm của hôm nay (20).
        let mut cfg_bob = Config::default();
        cfg_bob.plugin.insert("social-demo".into(), BTreeMap::from([("username".into(), "bob".into())]));
        plugins.config(&cfg_bob);
        let p3 = loop {
            let list = rx.recv_timeout(Duration::from_secs(10)).unwrap();
            if list[0].face.chip.first() == Some(&Bit::Number("20".into())) {
                break list.into_iter().next().unwrap();
            }
        };
        assert_eq!(p3.face.chip, vec![Bit::Number("20".into())]);
        let sig_bob = input_signature(&spec, cfg_for(&cfg_bob, "social-demo"), &BTreeMap::new());
        let saved3 = load_history(&hist_dir, "social-demo", sig_bob);
        assert_eq!(saved3.day["followers"].len(), 1);
        assert_eq!(saved3.day["followers"][0].value, 20.0);
    }

    #[test]
    fn account_change_clears_face_and_timestamp() {
        let dir = Temp::new();
        let reader: SecretReader = Arc::new(no_secrets);
        let mut cfg = Config::default();
        let spec = Spec::parse("demo", SAMPLE_PLUGIN).unwrap();
        let mut e = merge_entry("demo", spec, None, false, None, &dir.0, &cfg, &reader, None);
        e.face.chip.push(widget::Bit::Text("A".into(), widget::Tone::Plain));
        e.last_ok = Some((Instant::now(), 123));
        cfg.plugin.entry("demo".into()).or_default().insert("package".into(), "B".into());
        assert!(refresh_inputs(std::slice::from_mut(&mut e), &dir.0, &cfg, &reader));
        assert!(e.face.chip.is_empty() && e.last_ok.is_none());
    }

    #[test]
    fn reopen_respects_backoff() {
        let dir = Temp::new();
        let reader: SecretReader = Arc::new(no_secrets);
        let spec = Spec::parse("demo", SAMPLE_PLUGIN).unwrap();
        let mut e = merge_entry("demo", spec, None, false, None, &dir.0, &Config::default(), &reader, None);
        let now = Instant::now();
        e.errors = 1;
        e.last_attempt = Some(now - OPEN_STALE);
        e.next_run = Some(now + OPEN_STALE);
        assert!(!e.due(now, true));
        assert!(e.due(now + OPEN_STALE, true));
    }

    #[test]
    fn credential_scope_follows_destination() {
        let cfg = BTreeMap::new();
        for &(id, src) in BUNDLED.iter().filter(|(id, _)| matches!(*id, "openrouter" | "linear")) {
            let spec = Spec::parse(id, src).unwrap();
            assert!(account(&spec, id).is_some());
            assert!(account(&spec, &secret_owner(&spec, false, &cfg)).is_none());
        }
        let mut spec = Spec::parse("demo", SAMPLE_PLUGIN).unwrap();
        let owner = secret_owner(&spec, false, &cfg);
        assert_eq!(owner.len(), "demo~".len() + 16);
        assert_eq!(secret_owner(&spec, true, &cfg), "demo");
        let other = Spec::parse("demo", &SAMPLE_PLUGIN.replace("api.npmjs.org", "example.org")).unwrap();
        assert_ne!(owner, secret_owner(&other, false, &cfg));
        spec.command = vec!["tool".into(), "a b".into()];
        let first = secret_owner(&spec, false, &cfg);
        spec.command = vec!["tool".into(), "a".into(), "b".into()];
        assert_ne!(first, secret_owner(&spec, false, &cfg));
    }

    #[test]
    fn google_secret_compacts_preserves_valid_key_and_forgets_in_order() {
        let dir = Temp::new();
        let plug_dir = dir.0.join("g-demo");
        fs::create_dir_all(&plug_dir).unwrap();
        fs::write(
            plug_dir.join("plugin.toml"),
            r#"
name = "Google Demo"
[[field]]
key = "key_json"
label = "Khoá JSON"
secret = true
[[field]]
key = "api"
secret = true
[google]
key = "key_json"
scopes = ["https://www.googleapis.com/auth/webmasters.readonly"]
[[request]]
name = "t"
url = "https://searchconsole.googleapis.com/webmasters/v3/sites/a/searchAnalytics/query"
headers = { Authorization = "Bearer {google.token}" }
[bar]
pieces = [{ number = "{t.clicks}" }]
"#,
        )
        .unwrap();

        let store = Arc::new(Mutex::new(HashMap::<(String, String), String>::new()));
        let s_r = store.clone();
        let s_w = store.clone();
        let reader: SecretReader = Arc::new(move |o, k| s_r.lock().unwrap().get(&(o.into(), k.into())).cloned());
        let writer: SecretWriter = Arc::new(move |o, k, v| {
            if v == "write-failure" {
                return Err("không ghi được".into());
            }
            let mut m = s_w.lock().unwrap();
            if v.is_empty() {
                m.remove(&(o.into(), k.into()));
            } else {
                m.insert((o.into(), k.into()), v.into());
            }
            Ok(())
        });

        let (tx, rx) = mpsc::channel();
        let emit: Emit = Arc::new(move |ev| {
            if let Event::Plugins(list) = ev {
                let _ = tx.send(list);
            }
        });
        let mut plugins = Plugins::start_with_store(
            dir.0.clone(),
            dir.0.join("history"),
            &Config::default(),
            emit,
            Box::new(|_, _| {}),
            reader,
            writer,
            false,
        );
        let _ = rx.recv_timeout(Duration::from_secs(3)).unwrap();

        // 1. Dán đường dẫn tới file JSON đầy đủ -> tự đọc file một lần và cất bản rút gọn chỉ còn client_email + private_key.
        let (pem_2048, _) = google::test_generate_rsa_pem(2048);
        let sa_path = dir.0.join("sa.json");
        let full = serde_json::json!({
            "type": "service_account",
            "project_id": "demo",
            "token_uri": "https://evil.example/token",
            "client_email": "bot@demo.iam.gserviceaccount.com",
            "private_key": pem_2048
        })
        .to_string();
        fs::write(&sa_path, &full).unwrap();
        plugins.ask(&Ask::Secret("g-demo".into(), "key_json".into(), sa_path.to_string_lossy().into_owned()));

        let ok_p = loop {
            let list = rx.recv_timeout(Duration::from_secs(5)).unwrap();
            if !list[0].fields[0].value.is_empty() {
                break list.into_iter().next().unwrap();
            }
        };
        // Ô api thứ hai vẫn thiếu kể cả khi plugin chưa nằm trên thanh.
        assert_eq!(ok_p.state, PluginState::NeedsSetup);
        let saved = {
            let map = store.lock().unwrap();
            let ((owner, key), value) = map.iter().next().unwrap();
            assert!(owner.starts_with("g-demo~") && key == "key_json");
            value.clone()
        };
        assert!(saved.len() <= google::CRED_MAX_BYTES && !saved.contains("evil.example"));

        // 2. Dán khoá quá dài (> 2.560 byte) -> báo lỗi rõ ràng, không giữ giá trị lỗi.
        let (pem_4096, _) = google::test_generate_rsa_pem(4096);
        let big = serde_json::json!({
            "client_email": "bot@demo.iam.gserviceaccount.com",
            "private_key": pem_4096
        })
        .to_string();
        plugins.ask(&Ask::Secret("g-demo".into(), "key_json".into(), big));
        let bad_p = loop {
            let list = rx.recv_timeout(Duration::from_secs(5)).unwrap();
            if matches!(list[0].state, PluginState::Failed(_)) {
                break list.into_iter().next().unwrap();
            }
        };
        let PluginState::Failed(why) = &bad_p.state else { unreachable!() };
        assert!(why.contains("2.560") && !why.contains("BEGIN PRIVATE KEY"), "{why}");
        assert!(store.lock().unwrap().values().any(|v| *v == saved));
        plugins.ask(&Ask::Secret("g-demo".into(), "key_json".into(), "missing-file.json".into()));
        let failed = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(matches!(failed[0].state, PluginState::Failed(_)));
        assert!(store.lock().unwrap().values().any(|v| *v == saved));
        plugins.ask(&Ask::Secret("g-demo".into(), "key_json".into(), full));
        plugins.ask(&Ask::Secret("g-demo".into(), "key_json".into(), String::new()));
        loop {
            let list = rx.recv_timeout(Duration::from_secs(5)).unwrap();
            if list[0].fields[0].value.is_empty() { break; }
        }
        assert!(store.lock().unwrap().is_empty());

        // Khoá thường cũng chỉ ghi và xoá trên luồng plugin.
        let set = |plugins: &mut Plugins, value: &str| {
            plugins.ask(&Ask::Secret("g-demo".into(), "api".into(), value.into()));
            rx.recv_timeout(Duration::from_secs(5)).unwrap()
        };
        assert!(!set(&mut plugins, "demo-key")[0].fields[1].value.is_empty());
        assert!(matches!(set(&mut plugins, "write-failure")[0].state, PluginState::Failed(_)));
        assert!(store.lock().unwrap().values().any(|v| v == "demo-key"));
        assert!(set(&mut plugins, "")[0].fields[1].value.is_empty());
        assert!(store.lock().unwrap().is_empty());
    }

    /// Hỏi các dịch vụ thật không cần khoá. Chạy bằng tay: `cargo test -p pilune-platform live_plugins -- --ignored --nocapture`.
    #[test]
    #[ignore = "gọi ra mạng"]
    fn live_plugins_without_keys_answer() {
        for (id, field) in [("npm", None), ("crates-io", None), ("coin", None), ("pypi", None), ("service-status", None), ("leetcode", Some(("username", "lee215")))] {
            let spec = Spec::parse(id, BUNDLED.iter().find(|b| b.0 == id).unwrap().1).unwrap();
            let cfg: BTreeMap<String, String> = field.map(|(k, v): (&str, &str)| (k.into(), v.into())).into_iter().collect();
            let face = execute_plugin(&spec, None, &cfg, &BTreeMap::new()).unwrap_or_else(|e| panic!("{id}: {e}"));
            println!("{id}: {:?}\n    {:?}", face.chip, face.card.first());
            assert!(face.chip.len() > 1 && face.card.len() > 1, "{id}: {face:?}");
        }
    }

    /// Khoá giả phải bị từ chối vì là khoá sai: địa chỉ, cách gọi và tiêu đề xác thực đều đúng thì mới tới được bước đó.
    #[test]
    #[ignore = "gọi ra mạng"]
    fn live_plugins_reach_the_key_check() {
        let extra = [
            ("shop", "pilune-does-not-exist.myshopify.com"),
            ("project", "abcdefghijklmnopqrst"),
            ("org", "pilune"),
            ("site", "example.com"),
            ("channel", "@youtube"),
            ("symbol", "123456789"),
            ("username", "x"),
        ];
        let cfg: BTreeMap<String, String> = extra.iter().map(|&(k, v)| (k.into(), v.into())).collect();
        let secrets = BTreeMap::from([("key".to_string(), "pilune_test_000000000000000000000000".to_string())]);
        for (id, src) in BUNDLED {
            let spec = Spec::parse(id, src).unwrap();
            if spec.google.is_some() {
                println!(
                    "{id}: {:?}",
                    execute_plugin_with_google_token(&spec, None, &cfg, &secrets, Some("ya29.pilune_fake"))
                        .map(|f| f.chip)
                );
            } else if spec.fields.iter().any(|f| f.secret) {
                println!("{id}: {:?}", execute_plugin(&spec, None, &cfg, &secrets).map(|f| f.chip));
            }
        }
    }

    /// Bốn dịch vụ mới (Search Console, Google Analytics, X, Instagram) phải trả đúng lỗi thiếu quyền với khoá bịa.
    #[test]
    #[ignore = "gọi ra mạng"]
    fn live_dot_5_plugins_reject_fake_credentials() {
        // 1. OAuth2 token endpoint thật từ chối tài khoản dịch vụ giả đã ký JWT RS256 hợp lệ.
        let (pem, _) = google::test_generate_rsa_pem(2048);
        let fake_sa = serde_json::json!({
            "client_email": "pilune-test@pilune-khong-co-that.iam.gserviceaccount.com",
            "private_key": pem
        })
        .to_string();
        let oauth_err = google::access_token(
            &fake_sa,
            &["https://www.googleapis.com/auth/webmasters.readonly".into()],
            1,
            None,
        )
        .expect_err("oauth2.googleapis.com phải từ chối tài khoản dịch vụ bịa");
        println!("google-oauth2: {oauth_err}");
        assert!(oauth_err.contains("từ chối") || oauth_err.contains("không hợp lệ"), "{oauth_err}");

        // 2. Bốn địa chỉ API thật phải trả lỗi thiếu quyền khi gửi khoá bịa.
        type Case<'a> = (&'a str, &'a [(&'a str, &'a str)], Option<&'a str>);
        let cases: &[Case<'_>] = &[
            ("search-console", &[("site", "https://example.com/")], Some("ya29.pilune_fake_token")),
            ("google-analytics", &[("property", "123456789")], Some("ya29.pilune_fake_token")),
            ("x", &[("username", "x")], None),
            ("instagram", &[], None),
        ];
        let fake_sec = BTreeMap::from([("key".to_string(), "pilune_fake_token_000000000000".to_string())]);
        for &(id, fields, g_tok) in cases {
            let src = BUNDLED.iter().find(|b| b.0 == id).expect("phải có plugin").1;
            let spec = Spec::parse(id, src).unwrap();
            let cfg: BTreeMap<String, String> = fields.iter().map(|&(k, v)| (k.into(), v.into())).collect();
            let err = execute_plugin_with_google_token(&spec, None, &cfg, &fake_sec, g_tok)
                .expect_err(&format!("{id}: khoá bịa không được thành công"));
            println!("{id}: {err}");
            assert!(
                err.starts_with("Khoá ") || err.contains("Thiếu quyền"),
                "{id}: phải trả đúng lỗi thiếu quyền, nhưng nhận: {err}"
            );
        }
    }
}
