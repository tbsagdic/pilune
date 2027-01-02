//! Thư viện hình nền: tranh của Cleveland Museum of Art, ảnh từ Wallhaven, và thư mục của người dùng.

use pilune_core::t;
use std::collections::{HashMap, HashSet, VecDeque};
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering}};
use std::time::{Duration, Instant, UNIX_EPOCH};
use std::{ffi::OsString, fs, io, thread};

use pilune_core::data::{Bitmap, MonitorId, Pic, Rect, Wall, WallAsk, WallTab, Walls, WallsState};
use pilune_core::msg::{Emit, Event};
use serde_json::{Map, Value};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::{DesktopWallpaper, FOLDERID_Pictures, IDesktopWallpaper, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::core::{PCWSTR, PWSTR, w};

use crate::{http, screens::{Screen, ensure_dpi_aware}, status::ComGuard, worker::{self, Worker}};

const CACHE_LIMIT: u64 = 500 * 1024 * 1024;
const THUMB: (u32, u32) = (340, 192);
const SHOW_COUNT: usize = 6;
const SHOW_BIG: usize = 12;
const FETCH_AT_ONCE: usize = 6;
const WH_LIMIT_PER_MIN: usize = 45;

/// 24 tranh CC0 chọn sẵn của Cleveland Museum: mã, số hiệu (thư mục ảnh trên máy chủ), tên tiếng Việt, tác giả và năm.
/// Biết trước hết nên mở thẻ là có tên ngay, chỉ phải tải ảnh nhỏ. 6 bức đầu là ảnh mẫu trong THIRD-PARTY-NOTICES.md.
const CURATED_ART: [(u32, &str, (&str, &str), &str); 24] = [
    (93014, "1917.1335", label("Núi Schroon sau cơn bão", "Schroon Mountain after a storm"), "Thomas Cole, 1838"),
    (125234, "1947.196", label("Thủy triều xuống ở Pourville", "Low tide at Pourville"), "Claude Monet, 1882"),
    (125249, "1947.209", label("Hàng tiêu huyền lớn", "The great plane trees"), "Vincent van Gogh, 1889"),
    (136510, "1960.81", label("Hoa súng (Agapanthus)", "Water lilies (Agapanthus)"), "Claude Monet, 1915–26"),
    (128392, "1951.356", label("Bìa rừng gần L'Hermitage", "Woodland near L'Hermitage"), "Camille Pissarro, 1879"),
    (172815, "1922.684", label("Núi Starr King, Yosemite", "Mount Starr King, Yosemite"), "Albert Bierstadt, 1866"),
    (141639, "1965.233", label("Chạng vạng nơi hoang dã", "Wilderness twilight"), "Frederic Edwin Church, 1860"),
    (122351, "1942.647", label("Vụ cháy Tòa nhà Quốc hội", "The burning of Parliament"), "Joseph Mallord William Turner, 1835"),
    (106088, "1924.195", label("Sáng sớm sau cơn bão biển", "Morning after a sea storm"), "Winslow Homer, 1900–1903"),
    (95272, "1916.1044", label("Nhà người làm vườn ở Antibes", "Gardener's house at Antibes"), "Claude Monet, 1888"),
    (144968, "1970.162", label("Ngôi nhà giữa rừng hoang", "Home in the wilderness"), "Sanford Robinson Gifford, 1866"),
    (140338, "1964.289", label("Hoàng hôn trên sông Oise", "Sunset on the Oise"), "Charles François Daubigny, 1866"),
    (143477, "1967.5", label("Ngày tháng Mười trên dãy White", "October in the White Mountains"), "John Frederick Kensett, 1854"),
    (136911, "1961.39", label("Toàn cảnh Florence", "View of Florence"), "Thomas Cole, 1837"),
    (171296, "2014.12", label("Thung lũng Kashmir", "Vale of Kashmir"), "Robert S. Duncanson, 1867"),
    (148215, "1975.20", label("Phong cảnh với xe cỏ khô", "Landscape with hay wagon"), "Worthington Whittredge, 1861"),
    (134072, "1956.578", label("Ngày thu nắng ấm", "Sunny autumn day"), "George Inness, 1892"),
    (147464, "1973.2", label("Lâu đài bên sông", "Riverside castle"), "Salomon van Ruysdael, 1644"),
    (143234, "1967.19", label("Phong cảnh cối xay gió", "Windmill landscape"), "Jacob van Ruisdael, 1646"),
    (140078, "1963.91", label("La Cervara, vùng đồng quê La Mã", "La Cervara, Roman countryside"), "Jean Baptiste Camille Corot, 1830–31"),
    (150054, "1980.265", label("Phong cảnh Saint-André gần Marseille", "Saint-André near Marseille"), "Paul Guigou, 1865"),
    (109240, "1927.389", label("Phong cảnh Arkville", "Arkville landscape"), "Alexander H. Wyant, 1890"),
    (125093, "1946.73", label("Phong cảnh nước Ý", "Italian landscape"), "Claude Lorrain, 1630"),
    (699644, "2025.199", label("Con suối trên núi", "Mountain stream"), "Julie H. Beers, 1870"),
];

type WallIoFn = Arc<dyn Fn(&Screen, Option<&Path>) -> Option<PathBuf> + Send + Sync>;
type FetchFn = Arc<dyn Fn(&str, usize, Duration) -> io::Result<Vec<u8>> + Send + Sync>;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Source { Local(PathBuf), Remote { thumb: String, full: String } }

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry { id: String, title: String, by: String, src: Source }

#[derive(Default)]
struct Inner {
    screens: Vec<Screen>, open: Option<(WallAsk, WallsState)>, seq: u64,
    shown: Vec<(Entry, Option<Pic>)>, current: Vec<Option<String>>, busy: Option<String>,
    undo: HashMap<String, PathBuf>, known: HashMap<String, Entry>, art_cursor: usize,
    pools: [Vec<Entry>; 4], wh_hits: VecDeque<Instant>, last_emitted: Option<Walls>,
    /// Số lần đổi ảnh của từng màn. Ảnh tải chậm mà người dùng đã chọn ảnh khác thì bỏ.
    turns: HashMap<MonitorId, u64>,
}

struct Shared {
    local: PathBuf, folder: String, decode: fn(&Path, (u32, u32)) -> Option<Pic>, emit: Emit,
    /// `None` là đọc hình nền hiện tại, `Some(path)` là đặt hình nền mới.
    wall_io: WallIoFn, fetch: FetchFn, dead: AtomicBool, st: Mutex<Inner>,
}

pub struct WallLibrary { shared: Arc<Shared> }
impl Drop for WallLibrary { fn drop(&mut self) { self.shared.dead.store(true, Ordering::Release); } }

impl WallLibrary {
    /// `local` là thư mục dữ liệu của Pilune, `folder` là thư mục ảnh của người dùng (trống là thư mục Ảnh của Windows).
    pub fn start(_worker: &Worker, local: &Path, folder: String, screens: &[Screen], decode: fn(&Path, (u32, u32)) -> Option<Pic>, emit: Emit) -> Self {
        Self::build(local, folder, screens, decode, emit, Arc::new(os_wall_io), Arc::new(fetch_ok))
    }

    #[allow(clippy::too_many_arguments)]
    fn build(local: &Path, folder: String, screens: &[Screen], decode: fn(&Path, (u32, u32)) -> Option<Pic>, emit: Emit, wall_io: WallIoFn, fetch: FetchFn) -> Self {
        let inner = Inner { screens: screens.to_vec(), current: vec![None; screens.len()], undo: load_undo(&local.join("previous-wallpapers.json")), ..Inner::default() };
        Self { shared: Arc::new(Shared { local: local.to_path_buf(), folder, decode, emit, wall_io, fetch, dead: AtomicBool::new(false), st: Mutex::new(inner) }) }
    }

    /// Mở hộp thoại chọn ảnh. `None` là đặt cho mọi màn hình.
    pub fn pick(&self, monitor: Option<MonitorId>) {
        let s = self.shared.clone();
        worker::aside(move || {
            let Some(path) = pick_file(t!(w!("Chọn hình nền"), w!("Choose wallpaper"))) else { return };
            let entry = Entry { id: path.to_string_lossy().into_owned(), title: file_stem(&path), by: String::new(), src: Source::Local(path) };
            apply_all(&s, next_turns(&s, monitor), &entry);
        });
    }

    pub fn screens(&self, screens: &[Screen]) {
        let mut st = self.shared.st.lock().unwrap();
        st.screens = screens.to_vec();
        st.current.resize(screens.len(), None);
    }

    /// Nhóm đang mở trong thẻ, `None` là thẻ đã đóng.
    pub fn look(&self, ask: Option<WallAsk>) {
        let mut st = self.shared.st.lock().unwrap();
        st.seq = st.seq.wrapping_add(1);
        let seq = st.seq;
        st.open = ask.map(|a| (a, WallsState::Loading));
        st.shown.clear();
        st.last_emitted = None;
        if let Some(ask) = ask {
            emit_now(&self.shared, &mut st);
            drop(st);
            let s = self.shared.clone();
            worker::aside(move || load_tab(&s, ask, seq));
        }
    }

    /// `None` là mọi màn hình.
    pub fn set(&self, monitor: Option<MonitorId>, id: String) {
        let (s, turns) = (self.shared.clone(), next_turns(&self.shared, monitor));
        worker::aside(move || {
            let entry = s.st.lock().unwrap().known.get(&id).cloned().or_else(|| {
                let p = PathBuf::from(&id);
                p.is_file().then(|| Entry { id: id.clone(), title: file_stem(&p), by: String::new(), src: Source::Local(p) })
            });
            match entry {
                Some(e) => apply_all(&s, turns, &e),
                // Không còn biết ảnh này (cấu hình vừa đổi): gửi lại trạng thái thật để ô ảnh thôi báo đang tải.
                None => { let mut st = s.st.lock().unwrap(); st.last_emitted = None; emit_now(&s, &mut st); }
            }
        });
    }

    /// Resolve a full-size gallery picture or read one display without writing to the desktop.
    pub fn start_background(&self, source: pilune_core::msg::StartWall) {
        use pilune_core::msg::StartWall;
        let s = self.shared.clone();
        worker::aside(move || {
            let path = match &source {
                StartWall::Gallery(id) => {
                    let entry = s.st.lock().unwrap().known.get(id).cloned();
                    entry.and_then(|e| resolve_file(&s, &e, true))
                }
                StartWall::Display(index) => {
                    let screen = s.st.lock().unwrap().screens.get(*index).cloned();
                    screen.and_then(|screen| (s.wall_io)(&screen, None))
                }
            };
            let name = path.and_then(|p| crate::icons::save_start_background(&s.local.join("start-background"), &p).ok());
            (s.emit)(Event::StartWallReady(source, name));
        });
    }

    pub fn random(&self, monitor: Option<MonitorId>, tab: WallTab) {
        let (s, turns) = (self.shared.clone(), next_turns(&self.shared, monitor));
        worker::aside(move || {
            let (exclude, cur) = {
                let st = s.st.lock().unwrap();
                (st.shown.iter().map(|(e, _)| e.id.clone()).collect::<HashSet<_>>(), st.current.get(monitor.unwrap_or(0)).cloned().flatten())
            };
            if let Some(e) = fetch_tab(&s, tab, 1, &exclude, true, cur.as_deref()).into_iter().next() { apply_all(&s, turns, &e); }
        });
    }

    pub fn undo(&self, monitor: Option<MonitorId>) {
        let s = self.shared.clone();
        let turns = next_turns(&s, monitor);
        worker::aside(move || for (monitor, _) in turns { undo_one(&s, monitor); });
    }
}

fn undo_one(s: &Shared, monitor: MonitorId) {
    let (screen, orig) = {
        let st = s.st.lock().unwrap();
        let Some(sc) = st.screens.get(monitor).cloned() else { return };
        (sc.clone(), st.undo.get(&sc.device).cloned())
    };
    let Some(orig) = orig else { return };
    let ok = orig.is_file() && (s.wall_io)(&screen, Some(&orig)).is_some();
    let mut st = s.st.lock().unwrap();
    if ok || !orig.is_file() { st.undo.remove(&screen.device); save_undo(&s.local.join("previous-wallpapers.json"), &st.undo); }
    if ok {
        let id = match_path_id(&orig, &s.local.join("wallpapers"), &st.known);
        if let Some(slot) = st.current.get_mut(monitor) { *slot = id; }
    }
    emit_now(s, &mut st);
}

/// Bắt đầu một lượt đổi ảnh mới, mọi lượt đang dở trên các màn hình đó thôi.
fn next_turns(s: &Shared, monitor: Option<MonitorId>) -> Vec<(MonitorId, u64)> {
    let mut st = s.st.lock().unwrap();
    let all = st.screens.len();
    monitor.map_or(0..all, |m| m..m + 1).map(|m| {
        let turn = st.turns.entry(m).or_default();
        *turn += 1;
        (m, *turn)
    }).collect()
}

fn apply_all(s: &Shared, turns: Vec<(MonitorId, u64)>, entry: &Entry) {
    for (monitor, turn) in turns { apply_entry(s, monitor, turn, entry); }
}

fn stale(s: &Shared, seq: u64) -> bool {
    s.dead.load(Ordering::Acquire) || s.st.lock().unwrap().seq != seq
}

fn emit_now(s: &Shared, st: &mut Inner) {
    let Some((ask, state)) = st.open else { return };
    let undo = st.screens.iter().any(|sc| st.undo.get(&sc.device).is_some_and(|p| p.is_file()));
    let next = Walls {
        ask, state, current: st.current.clone(), busy: st.busy.clone(), undo,
        list: st.shown.iter().map(|(e, t)| Wall { id: e.id.clone(), title: e.title.clone(), by: e.by.clone(), thumb: t.clone() }).collect(),
    };
    if st.last_emitted.as_ref() != Some(&next) { st.last_emitted = Some(next.clone()); (s.emit)(Event::Walls(next)); }
}

fn load_tab(s: &Shared, ask: WallAsk, seq: u64) {
    let tab = ask.tab;
    let screens = s.st.lock().unwrap().screens.clone();
    let os_paths: Vec<Option<PathBuf>> = screens.iter().map(|sc| (s.wall_io)(sc, None)).collect();
    if stale(s, seq) { return; }
    let cache = s.local.join("wallpapers");
    let count = if ask.big { SHOW_BIG } else { SHOW_COUNT };
    let entries = fetch_tab(s, tab, count, &HashSet::new(), false, None);
    if !show(s, tab, seq, &entries, &os_paths) && tab != WallTab::Mine {
        // Mất mạng: không ảnh nhỏ nào tới thì hiện những ảnh đã tải trước đây.
        show(s, tab, seq, &cached_disk_entries(&cache, tab, &HashSet::new(), count), &os_paths);
    }
    if tab != WallTab::Mine && !s.dead.load(Ordering::Acquire) { prune(s); }
}

/// Dọn ảnh đã tải. Hỏi lại ảnh đang dùng ngay lúc dọn, vì người dùng có thể vừa đổi trong lúc ảnh nhỏ đang tải.
fn prune(s: &Shared) {
    let (screens, mut keep) = { let st = s.st.lock().unwrap(); (st.screens.clone(), st.undo.values().cloned().collect::<HashSet<_>>()) };
    keep.extend(screens.iter().filter_map(|sc| (s.wall_io)(sc, None)));
    prune_cache(&s.local.join("wallpapers"), CACHE_LIMIT, &keep);
}

fn fetch_ok(url: &str, limit: usize, timeout: Duration) -> io::Result<Vec<u8>> {
    let r = http::get(url, limit, timeout)?;
    // Trang báo lỗi của máy chủ không phải là ảnh, không được lưu lại.
    if (200..300).contains(&r.status) { Ok(r.body) } else { Err(io::Error::other(r.status.to_string())) }
}

/// Hiện tên trước rồi ảnh nhỏ tới đâu hiện tới đó. Trả về có ảnh nhỏ nào tới không.
fn show(s: &Shared, tab: WallTab, seq: u64, entries: &[Entry], os_paths: &[Option<PathBuf>]) -> bool {
    {
        let mut st = s.st.lock().unwrap();
        if s.dead.load(Ordering::Acquire) || st.seq != seq { return false; }
        for e in entries { st.known.insert(e.id.clone(), e.clone()); }
        st.current = os_paths.iter().map(|p| match_path_id(p.as_ref()?, &s.local.join("wallpapers"), &st.known)).collect();
        let state = if !entries.is_empty() { WallsState::Ok } else if tab == WallTab::Mine { WallsState::Empty } else { WallsState::Offline };
        if let Some(open) = &mut st.open { open.1 = state; }
        st.shown = entries.iter().cloned().map(|e| (e, None)).collect();
        emit_now(s, &mut st);
    }
    let (any, next) = (AtomicBool::new(false), AtomicUsize::new(0));
    let run = || {
        loop {
            let idx = next.fetch_add(1, Ordering::Relaxed);
            let Some(entry) = entries.get(idx) else { return };
            // Hỏng một ảnh thì sang ảnh kế tiếp.
            let _ = (|| {
                if stale(s, seq) { return None; }
                let path = resolve_file(s, entry, false)?;
                let Some(pic) = (s.decode)(&path, (680, 680)).map(|p| crop_thumb(&p)) else {
                    if matches!(entry.src, Source::Remote { .. }) { let _ = fs::remove_file(&path); }
                    return None;
                };
                any.store(true, Ordering::Relaxed);
                let mut st = s.st.lock().unwrap();
                if st.seq == seq && let Some(slot) = st.shown.get_mut(idx) {
                    slot.1 = Some(pic);
                    emit_now(s, &mut st);
                }
                Some(())
            })();
        }
    };
    thread::scope(|scope| for _ in 0..entries.len().min(FETCH_AT_ONCE) { scope.spawn(run); });
    any.into_inner()
}

fn resolve_file(s: &Shared, entry: &Entry, full: bool) -> Option<PathBuf> {
    let cache = s.local.join("wallpapers");
    let (url, stem, limit, secs) = match &entry.src {
        Source::Local(p) => return Some(p.clone()),
        Source::Remote { full: f, .. } if full => (f.as_str(), entry.id.clone(), 50 * 1024 * 1024, 30),
        Source::Remote { thumb, full: f } => {
            let (fp, tp) = (cached_file(&cache, &entry.id, f), cached_file(&cache, &format!("thumb-{}", entry.id), thumb));
            if tp.is_file() { return Some(tp); }
            if fp.is_file() { return Some(fp); }
            (thumb.as_str(), format!("thumb-{}", entry.id), 12 * 1024 * 1024, 15)
        }
    };
    let dest = cached_file(&cache, &stem, url);
    if dest.is_file() { return Some(dest); }
    let bytes = (s.fetch)(url, limit, Duration::from_secs(secs)).ok()?;
    write_atomic(&dest, &bytes).ok().map(|()| dest)
}

fn apply_entry(s: &Shared, monitor: MonitorId, turn: u64, entry: &Entry) {
    { let mut st = s.st.lock().unwrap(); st.busy = Some(entry.id.clone()); emit_now(s, &mut st); }
    if let Some(path) = resolve_file(s, entry, true) {
        // Kiểm tra giải mã được rồi mới đặt.
        if (s.decode)(&path, (64, 64)).is_none() {
            if matches!(entry.src, Source::Remote { .. }) { let _ = fs::remove_file(&path); }
        } else if let Some((screen, need_undo)) = {
            let st = s.st.lock().unwrap();
            let sc = st.screens.get(monitor).filter(|_| st.turns.get(&monitor) == Some(&turn));
            sc.map(|sc| (sc.clone(), !st.undo.contains_key(&sc.device)))
        } {
            if need_undo && let Some(old) = (s.wall_io)(&screen, None) && old.is_file() && !paths_eq(&old, &path) {
                let mut st = s.st.lock().unwrap();
                st.undo.entry(screen.device.clone()).or_insert(old);
                save_undo(&s.local.join("previous-wallpapers.json"), &st.undo);
            }
            if (s.wall_io)(&screen, Some(&path)).is_some() {
                if let Some(slot) = s.st.lock().unwrap().current.get_mut(monitor) { *slot = Some(entry.id.clone()); }
                prune(s);
            }
        }
    }
    let mut st = s.st.lock().unwrap();
    if st.busy.as_deref() == Some(entry.id.as_str()) { st.busy = None; }
    emit_now(s, &mut st);
}

fn fetch_tab(s: &Shared, tab: WallTab, count: usize, exclude: &HashSet<String>, random_pick: bool, cur: Option<&str>) -> Vec<Entry> {
    if tab == WallTab::Mine {
        let cached = s.st.lock().unwrap().pools[tab as usize].clone();
        let all = if random_pick && !cached.is_empty() { cached } else {
            let scanned = resolve_mine_dir(&s.folder).as_deref().map(scan_mine).unwrap_or_default();
            let mut st = s.st.lock().unwrap();
            for e in &scanned { st.known.insert(e.id.clone(), e.clone()); }
            st.pools[tab as usize] = scanned.clone();
            scanned
        };
        if !random_pick { return all.into_iter().take(count).collect(); }
        let out: Vec<_> = all.iter().filter(|e| !exclude.contains(&e.id)).cloned().collect();
        let pick = if !out.is_empty() { out } else { all.into_iter().filter(|e| Some(e.id.as_str()) != cur).collect() };
        return (!pick.is_empty()).then(|| pick[(seed() as usize) % pick.len()].clone()).into_iter().collect();
    }
    let mut out = Vec::new();
    if tab == WallTab::Art {
        let (ids, next_cursor) = {
            let st = s.st.lock().unwrap();
            if random_pick {
                let cands: Vec<u32> = CURATED_ART.iter().map(|a| a.0).filter(|id| !exclude.contains(&format!("art-{id}"))).collect();
                ((!cands.is_empty()).then(|| cands[(seed() as usize) % cands.len()]).into_iter().collect(), st.art_cursor)
            } else {
                let (mut picked, mut c) = (Vec::new(), st.art_cursor);
                while c < CURATED_ART.len() && picked.len() < count {
                    let id = CURATED_ART[c].0; c += 1;
                    if !exclude.contains(&format!("art-{id}")) { picked.push(id); }
                }
                (picked, c)
            }
        };
        if !random_pick { s.st.lock().unwrap().art_cursor = next_cursor; }
        out.extend(ids.into_iter().filter_map(curated));
    }
    if out.len() < count {
        let (mut pool, url) = {
            let mut st = s.st.lock().unwrap();
            let pool = std::mem::take(&mut st.pools[tab as usize]);
            let need = pool.iter().filter(|e| !exclude.contains(&e.id)).count() < count - out.len();
            let url = if !need { None } else if tab == WallTab::Art {
                Some(format!("https://openaccess-api.clevelandart.org/api/artworks/?cc0=1&has_image=1&type=Painting&limit=40&skip={}&fields=id,title,creation_date,creators,images", seed() % 3000))
            } else {
                let now = Instant::now();
                while st.wh_hits.front().is_some_and(|t| now.saturating_duration_since(*t) >= Duration::from_secs(60)) { st.wh_hits.pop_front(); }
                (st.wh_hits.len() < WH_LIMIT_PER_MIN).then(|| {
                    st.wh_hits.push_back(now);
                    let (w, h) = st.screens.iter().filter(|sc| sc.info.rect.w > 0 && sc.info.rect.h > 0)
                        .max_by_key(|sc| sc.info.rect.w as u64 * sc.info.rect.h as u64).map_or((1920, 1080), |sc| (sc.info.rect.w as u32, sc.info.rect.h as u32));
                    let q = if tab == WallTab::Minimal { "minimalism" } else { "landscape" };
                    format!("https://wallhaven.cc/api/v1/search?q={q}&categories=100&purity=100&sorting=random&atleast={w}x{h}&ratios=landscape")
                })
            };
            (pool, url)
        };
        if let Some(url) = url && let Ok(bytes) = (s.fetch)(&url, 4 * 1024 * 1024, Duration::from_secs(15)) {
            pool.extend(if tab == WallTab::Art { parse_cleveland(&bytes) } else { parse_wallhaven(&bytes) });
        }
        pool.retain(|e| if out.len() < count && !exclude.contains(&e.id) && !out.iter().any(|x| x.id == e.id) { out.push(e.clone()); false } else { true });
        s.st.lock().unwrap().pools[tab as usize] = pool;
    }
    if out.is_empty() { cached_disk_entries(&s.local.join("wallpapers"), tab, exclude, count) } else { out }
}

fn cached_disk_entries(dir: &Path, tab: WallTab, exclude: &HashSet<String>, count: usize) -> Vec<Entry> {
    let prefix = if tab == WallTab::Art { "art-" } else { "wh-" };
    let Ok(rd) = fs::read_dir(dir) else { return Vec::new() };
    rd.flatten().filter_map(|e| {
        let (p, stem) = (e.path(), file_stem(&e.path()));
        (e.metadata().is_ok_and(|m| m.is_file()) && !p.extension().is_some_and(|x| x == "tmp") && stem.starts_with(prefix) && !exclude.contains(&stem)).then(|| {
            let known = stem.strip_prefix("art-").and_then(|n| n.parse().ok()).and_then(curated);
            let (title, by) = known.map_or_else(|| (stem.clone(), String::new()), |e| (e.title, e.by));
            Entry { id: stem, title, by, src: Source::Local(p) }
        })
    }).take(count).collect()
}

fn parse_cleveland(bytes: &[u8]) -> Vec<Entry> {
    let Ok(root) = serde_json::from_slice::<Value>(bytes) else { return Vec::new() };
    root.get("data").and_then(Value::as_array).into_iter().flatten().filter_map(|v| {
        let (id, print) = (json_u32(v.get("id")?)?, v.get("images")?.get("print")?);
        if let Some(e) = curated(id) { return Some(e); }
        let (full, w, h) = (http_str(print.get("url")?)?, json_u32(print.get("width")?)?, json_u32(print.get("height")?)?);
        let ratio = if h > 0 { f64::from(w) / f64::from(h) } else { 0.0 };
        if w < 2400 || !(1.3..=2.4).contains(&ratio) { return None; }
        let title = v.get("title").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let artist = v.get("creators").and_then(Value::as_array).and_then(|a| a.first()).and_then(|c| c.get("description")).and_then(Value::as_str).map(|s| s.split('(').next().unwrap_or(s).trim()).filter(|s| !s.is_empty());
        let date = v.get("creation_date").and_then(Value::as_str).map(|s| s.trim().trim_start_matches("c. ").trim()).filter(|s| !s.is_empty());
        let thumb = v.get("images").and_then(|i| i.get("web")).and_then(|w| w.get("url")).and_then(http_str).unwrap_or(full);
        Some(Entry { id: format!("art-{id}"), title, by: [artist, date].into_iter().flatten().collect::<Vec<_>>().join(", "), src: Source::Remote { thumb: thumb.into(), full: full.into() } })
    }).collect()
}

fn parse_wallhaven(bytes: &[u8]) -> Vec<Entry> {
    let Ok(root) = serde_json::from_slice::<Value>(bytes) else { return Vec::new() };
    root.get("data").and_then(Value::as_array).into_iter().flatten().filter_map(|v| {
        let (id, path, w, h) = (v.get("id")?.as_str()?.trim(), http_str(v.get("path")?)?, json_u32(v.get("dimension_x")?)?, json_u32(v.get("dimension_y")?)?);
        // Mã ảnh thành tên file, nên chỉ nhận chữ và số.
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric()) || w <= h || h == 0 { return None; }
        let thumb = v.get("thumbs").and_then(|t| t.get("large").or_else(|| t.get("small")).or_else(|| t.get("original"))).and_then(http_str).unwrap_or(path);
        let title = path.rsplit('/').next().and_then(|f| f.split('.').next()).unwrap_or(id).to_string();
        Some(Entry { id: format!("wh-{id}"), title, by: format!("{w} × {h}"), src: Source::Remote { thumb: thumb.into(), full: path.into() } })
    }).collect()
}

/// Cắt giữa đúng tỉ lệ 16:9 và đưa về đúng 340×192.
fn crop_thumb(src: &Pic) -> Pic {
    let (b, (tw, th)) = (&src.0, THUMB);
    let out_len = (tw * th * 4) as usize;
    if b.w == tw && b.h == th && b.px.len() == out_len { return src.clone(); }
    if b.w == 0 || b.h == 0 || b.px.len() < (b.w * b.h * 4) as usize { return Pic(Arc::new(Bitmap { w: tw, h: th, px: vec![0; out_len] })); }
    let (sw, sh, t) = (f64::from(b.w), f64::from(b.h), f64::from(tw) / f64::from(th));
    let (x0, y0, cw, ch) = if sw / sh > t { ((sw - sh * t) * 0.5, 0.0, sh * t, sh) } else { (0.0, (sh - sw / t) * 0.5, sw, sw / t) };
    let mut px = vec![0u8; out_len];
    for dy in 0..th {
        let iy0 = ((y0 + f64::from(dy) * ch / f64::from(th)).floor() as u32).min(b.h - 1);
        let iy1 = ((y0 + f64::from(dy + 1) * ch / f64::from(th)).ceil() as u32).clamp(iy0 + 1, b.h);
        for dx in 0..tw {
            let ix0 = ((x0 + f64::from(dx) * cw / f64::from(tw)).floor() as u32).min(b.w - 1);
            let ix1 = ((x0 + f64::from(dx + 1) * cw / f64::from(tw)).ceil() as u32).clamp(ix0 + 1, b.w);
            let (mut sum, mut n) = ([0u32; 4], 0u32);
            for sy in iy0..iy1 { for sx in ix0..ix1 { let i = ((sy * b.w + sx) * 4) as usize; for (c, value) in sum.iter_mut().enumerate() { *value += u32::from(b.px[i + c]); } n += 1; } }
            let di = ((dy * tw + dx) * 4) as usize;
            for c in 0..4 { px[di + c] = ((sum[c] + n / 2) / n.max(1)) as u8; }
        }
    }
    Pic(Arc::new(Bitmap { w: tw, h: th, px }))
}

fn scan_mine(dir: &Path) -> Vec<Entry> {
    let Ok(rd) = fs::read_dir(dir) else { return Vec::new() };
    let mut found: Vec<_> = rd.flatten().filter_map(|e| {
        let (m, p) = (e.metadata().ok()?, e.path());
        let ext = p.extension()?.to_str()?.to_ascii_lowercase();
        (m.is_file() && matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp" | "bmp")).then(|| (m.modified().unwrap_or(UNIX_EPOCH), p))
    }).collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    found.into_iter().map(|(_, p)| Entry { id: p.to_string_lossy().into_owned(), title: file_stem(&p), by: String::new(), src: Source::Local(p) }).collect()
}

/// Hộp chọn file của Windows. Gọi ở luồng nền.
pub(crate) fn pick_file(title: PCWSTR) -> Option<PathBuf> {
    use windows::Win32::UI::Shell::{Common::COMDLG_FILTERSPEC, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH};
    let _com = ComGuard::init();
    // SAFETY: COM đã khởi tạo trên luồng này, các chuỗi là hằng, PWSTR được trả lại bằng CoTaskMemFree.
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
        let _ = dialog.SetTitle(title);
        if let Ok(o) = dialog.GetOptions() { let _ = dialog.SetOptions(o | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM); }
        let _ = dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: t!(w!("Ảnh"), w!("Pictures")), pszSpec: w!("*.jpg;*.jpeg;*.png;*.bmp;*.webp") }]);
        crate::files::with_dialog_owner(|owner| dialog.Show(owner)).ok()?;
        let raw = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = raw.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(raw.0.cast()));
        path
    }
}

fn prune_cache(dir: &Path, max_bytes: u64, keep: &HashSet<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let keep_low: HashSet<String> = keep.iter().map(|p| p.to_string_lossy().to_lowercase()).collect();
    let (mut files, mut total) = (Vec::new(), 0u64);
    for e in rd.flatten() {
        let (Ok(m), p) = (e.metadata(), e.path()) else { continue };
        if !m.is_file() || p.extension().is_some_and(|x| x == "tmp") { continue; }
        total = total.saturating_add(m.len());
        files.push((m.modified().unwrap_or(UNIX_EPOCH), m.len(), p));
    }
    if total <= max_bytes { return; }
    files.sort_by_key(|(t, _, _)| *t);
    for (_, len, p) in files {
        if total <= max_bytes { break; }
        if !keep_low.contains(&p.to_string_lossy().to_lowercase()) && fs::remove_file(&p).is_ok() { total = total.saturating_sub(len); }
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    if let Some(parent) = path.parent() { fs::create_dir_all(parent)?; }
    let tmp = path.with_added_extension(format!("{}.{}.tmp", std::process::id(), SEQ.fetch_add(1, Ordering::Relaxed)));
    let res = fs::write(&tmp, bytes).and_then(|()| fs::rename(&tmp, path));
    if res.is_err() { let _ = fs::remove_file(&tmp); }
    res
}

fn match_path_id(path: &Path, cache_dir: &Path, known: &HashMap<String, Entry>) -> Option<String> {
    if let Some((id, _)) = known.iter().find(|(_, e)| matches!(&e.src, Source::Local(p) if paths_eq(p, path))) { return Some(id.clone()); }
    let stem = file_stem(path);
    (path.parent().is_some_and(|p| paths_eq(p, cache_dir)) && (stem.starts_with("art-") || stem.starts_with("wh-"))).then_some(stem)
}

pub(crate) fn resolve_mine_dir(folder: &str) -> Option<PathBuf> {
    if !folder.trim().is_empty() { return Some(PathBuf::from(folder.trim())); }
    // SAFETY: `SHGetKnownFolderPath` cấp phát chuỗi UTF-16 qua CoTaskMem, giải phóng ngay sau khi sao chép.
    unsafe {
        let ptr = SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None).ok()?;
        let path = OsString::from_wide(ptr.as_wide());
        CoTaskMemFree(Some(ptr.0.cast()));
        Some(PathBuf::from(path))
    }
}

fn cached_file(dir: &Path, stem: &str, url: &str) -> PathBuf {
    let ext = url.split('?').next().and_then(|u| u.rsplit('.').next()).filter(|e| matches!(e.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png" | "webp" | "bmp")).unwrap_or("jpg");
    dir.join(format!("{stem}.{ext}"))
}
fn seed() -> u64 { static N: AtomicU64 = AtomicU64::new(1); UNIX_EPOCH.elapsed().map_or(0, |d| d.as_nanos() as u64).wrapping_add(N.fetch_add(1, Ordering::Relaxed).wrapping_mul(0x9e37_79b9_7f4a_7c15)) }
fn http_str(v: &Value) -> Option<&str> { let s = v.as_str()?.trim(); (s.starts_with("http://") || s.starts_with("https://")).then_some(s) }
fn json_u32(v: &Value) -> Option<u32> { v.as_u64().and_then(|n| u32::try_from(n).ok()).or_else(|| v.as_str()?.trim().parse().ok()) }
const fn label(vi: &'static str, en: &'static str) -> (&'static str, &'static str) { (vi, en) }

fn curated(id: u32) -> Option<Entry> {
    let (_, no, title, by) = CURATED_ART.iter().find(|a| a.0 == id)?;
    let url = |size| format!("https://openaccess-cdn.clevelandart.org/{no}/{no}_{size}.jpg");
    Some(Entry { id: format!("art-{id}"), title: pilune_core::lang::label(title.0, title.1).into(), by: (*by).into(), src: Source::Remote { thumb: url("web"), full: url("print") } })
}
fn file_stem(p: &Path) -> String { p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default() }
fn paths_eq(a: &Path, b: &Path) -> bool { a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy()) }
fn load_undo(path: &Path) -> HashMap<String, PathBuf> {
    let Ok(Value::Object(map)) = fs::read(path).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).ok_or(()) else { return HashMap::new() };
    map.into_iter().filter_map(|(k, v)| Some((k, PathBuf::from(v.as_str()?)))).collect()
}
fn save_undo(path: &Path, map: &HashMap<String, PathBuf>) {
    let obj: Map<String, Value> = map.iter().map(|(k, v)| (k.clone(), Value::String(v.to_string_lossy().into_owned()))).collect();
    if let Ok(bytes) = serde_json::to_vec(&Value::Object(obj)) { let _ = write_atomic(path, &bytes); }
}

fn os_wall_io(screen: &Screen, set: Option<&Path>) -> Option<PathBuf> {
    ensure_dpi_aware();
    let _com = ComGuard::init();
    // SAFETY: Tạo IDesktopWallpaper trên luồng đã khởi tạo COM; mọi PWSTR đều giải phóng bằng CoTaskMemFree.
    unsafe {
        let wp: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL).ok()?;
        let mut mon: Option<Vec<u16>> = None;
        let count = wp.GetMonitorDevicePathCount().unwrap_or(0);
        for i in 0..count {
            let Ok(pw) = wp.GetMonitorDevicePathAt(i) else { continue };
            if !pw.0.is_null() {
                if wp.GetMonitorRECT(PCWSTR(pw.0)).is_ok_and(|r| Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top } == screen.info.rect) {
                    mon = Some(pw.as_wide().iter().copied().chain([0]).collect());
                }
                CoTaskMemFree(Some(pw.0.cast()));
                if mon.is_some() { break; }
            }
        }
        // Không nhận ra màn nào thì thôi: để trống mã màn là đổi hình nền của mọi màn cùng lúc.
        if mon.is_none() && count > 1 { return None; }
        let id = mon.as_deref().map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr()));
        match set {
            Some(path) => {
                let wall: Vec<u16> = path.as_os_str().to_string_lossy().encode_utf16().chain([0]).collect();
                wp.SetWallpaper(id, PCWSTR(wall.as_ptr())).ok().map(|()| path.to_path_buf())
            }
            None => {
                let pw: PWSTR = wp.GetWallpaper(id).or_else(|_| wp.GetWallpaper(PCWSTR::null())).ok()?;
                let s = if pw.0.is_null() { String::new() } else { let t = pw.to_string().unwrap_or_default(); CoTaskMemFree(Some(pw.0.cast())); t };
                (!s.is_empty()).then(|| PathBuf::from(s))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pilune_core::data::MonitorInfo;
    use std::sync::mpsc;

    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            static ID: AtomicUsize = AtomicUsize::new(0);
            let p = std::env::temp_dir().join(format!("pilune-w-{}-{}-{}", std::process::id(), ID.fetch_add(1, Ordering::Relaxed), UNIX_EPOCH.elapsed().unwrap().as_nanos()));
            fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for Temp { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }
    fn touch(p: &Path, data: &[u8], secs: u64) { fs::write(p, data).unwrap(); fs::OpenOptions::new().write(true).open(p).unwrap().set_modified(UNIX_EPOCH + Duration::from_secs(secs)).unwrap(); }
    fn screen() -> Screen { let r = Rect { x: 0, y: 0, w: 1920, h: 1080 }; Screen { info: MonitorInfo { rect: r, scale: 1.0, hz: 60 }, work: r, handle: 1, adapter: (0, 0), key: String::new(), device: r"\\.\DISPLAY1".into() } }
    fn decode(path: &Path, _: (u32, u32)) -> Option<Pic> { (!fs::read(path).ok()?.starts_with(b"BAD")).then(|| Pic(Arc::new(Bitmap { w: 400, h: 300, px: vec![120; 400 * 300 * 4] }))) }
    fn drain(rx: &mpsc::Receiver<Event>) -> Option<Walls> { let mut last = None; while let Ok(Event::Walls(ws)) = rx.recv_timeout(Duration::from_millis(350)) { last = Some(ws); } last }

    #[test]
    fn parse_sources_and_crop_thumb() {
        assert_eq!(CURATED_ART.len(), 24);
        for id in [93014, 125234, 125249, 136510, 128392, 172815] { assert!(curated(id).is_some()); }
        let cma = parse_cleveland(br#"{"data":[{"id":93014,"title":"View of Schroon Mountain\r\n","creation_date":"1838","creators":[{"description":"Thomas Cole (American, 1801-1848)"}],"images":{"print":{"url":"https://cdn.test/c.jpg","width":"3400","height":"2086"},"web":{"url":"https://cdn.test/w.jpg"}}},{"id":1,"title":"Portrait","images":{"print":{"url":"https://cdn.test/p.jpg","width":"2400","height":"3400"}}},{"id":2,"title":"Small","images":{"print":{"url":"https://cdn.test/s.jpg","width":2000,"height":1200}}},{"id":3,"title":"Wide","images":{"print":{"url":"https://cdn.test/x.jpg","width":"3400","height":"1000"}}},{"id":4,"title":"Original Title  ","creation_date":"c. 1870","creators":[{"description":"Someone (American)"}],"images":{"print":{"url":"https://cdn.test/o.jpg","width":2800,"height":1600}}},{"id":5}]}"#);
        assert_eq!((cma.len(), cma[0].id.as_str(), cma[0].title.as_str(), cma[0].by.as_str(), cma[1].title.as_str(), cma[1].by.as_str()), (2, "art-93014", "Núi Schroon sau cơn bão", "Thomas Cole, 1838", "Original Title", "Someone, 1870"));
        let wh = parse_wallhaven(br#"{"data":[{"id":"j3781p","path":"https://w.wallhaven.cc/full/j3/wallhaven-j3781p.jpg","dimension_x":2560,"dimension_y":1440,"thumbs":{"large":"https://th.wallhaven.cc/lg/j3/j3781p.jpg"}},{"id":"p1","path":"https://w.wallhaven.cc/full/p1/wallhaven-p1.jpg","dimension_x":1080,"dimension_y":1920},{"id":"no","path":"https://w.wallhaven.cc/full/no/wallhaven-no.png","dimension_x":1920,"dimension_y":1080},{"id":"bad"},{"id":"..\\\\x","path":"https://w.wallhaven.cc/full/no/x.png","dimension_x":1920,"dimension_y":1080}]}"#);
        assert_eq!((wh.len(), wh[0].id.as_str(), wh[0].by.as_str()), (2, "wh-j3781p", "2560 × 1440"));
        assert_eq!(wh[1].src, Source::Remote { thumb: "https://w.wallhaven.cc/full/no/wallhaven-no.png".into(), full: "https://w.wallhaven.cc/full/no/wallhaven-no.png".into() });
        for (w, h) in [(600, 200), (400, 500), (340, 192)] {
            let c = crop_thumb(&Pic(Arc::new(Bitmap { w, h, px: vec![200; (w * h * 4) as usize] })));
            assert_eq!((c.0.w, c.0.h), THUMB);
        }
    }

    #[test]
    fn prune_cache_and_scan_mine() {
        let dir = Temp::new();
        let names = ["active.jpg", "old.jpg", "mid.jpg", "new.jpg"].map(|n| dir.0.join(n));
        for (i, p) in names.iter().enumerate() { touch(p, &vec![1u8; 300], 1_000 + i as u64 * 10); }
        assert_eq!(CACHE_LIMIT, 500 * 1024 * 1024);
        prune_cache(&dir.0, 650, &HashSet::from([names[0].clone()]));
        assert!(names[0].exists() && !names[1].exists() && !names[2].exists() && names[3].exists());
        let m = Temp::new();
        assert!(scan_mine(&m.0).is_empty());
        fs::create_dir(m.0.join("sub")).unwrap();
        fs::write(m.0.join("sub/nested.jpg"), b"ok").unwrap();
        fs::write(m.0.join("note.txt"), b"ok").unwrap();
        touch(&m.0.join("a.png"), b"ok", 2_000);
        touch(&m.0.join("b.webp"), b"ok", 2_060);
        assert_eq!(scan_mine(&m.0).iter().map(|e| e.title.as_str()).collect::<Vec<_>>(), ["b", "a"]);
    }

    #[test]
    fn start_wallpaper_copies_full_resolution_without_setting_a_display() {
        use pilune_core::msg::StartWall;
        let tmp = Temp::new();
        let (tx, rx) = mpsc::channel();
        let bmp = Bitmap { w: 32, h: 16, px: vec![255; 32 * 16 * 4] };
        let png = crate::icons::encode_png_wic(&bmp).unwrap();
        let desktop = tmp.0.join("desktop.png");
        fs::write(&desktop, &png).unwrap();
        let lib = WallLibrary::build(&tmp.0, String::new(), &[screen()], decode,
            Arc::new(move |ev| { let _ = tx.send(ev); }),
            Arc::new(move |_, write| { assert!(write.is_none()); Some(desktop.clone()) }),
            Arc::new(move |url, _, _| { assert_eq!(url, "full.png"); Ok(png.clone()) }));
        lib.shared.st.lock().unwrap().known.insert("test".into(), Entry {
            id: "test".into(), title: String::new(), by: String::new(),
            src: Source::Remote { thumb: "thumb.png".into(), full: "full.png".into() },
        });
        for source in [StartWall::Display(0), StartWall::Gallery("test".into())] {
            lib.start_background(source.clone());
            let Event::StartWallReady(done, Some(name)) = rx.recv_timeout(Duration::from_secs(5)).unwrap()
                else { panic!("Missing Start background") };
            assert_eq!(done, source);
            let pic = crate::icons::load_start_background(&tmp.0.join("start-background"), &name).unwrap();
            assert_eq!((pic.0.w, pic.0.h), (32, 16));
        }
    }

    #[test]
    fn undo_restart_bad_image_and_random_outside_shown() {
        let tmp = Temp::new();
        let (local, pics, orig, bad) = (tmp.0.join("local"), tmp.0.join("pics"), tmp.0.join("orig.jpg"), tmp.0.join("pics/bad.jpg"));
        fs::create_dir_all(&pics).unwrap();
        fs::write(&orig, b"orig").unwrap();
        fs::write(&bad, b"BAD").unwrap();
        let files: Vec<_> = (0..7u64).map(|i| { let p = pics.join(format!("w{i}.jpg")); touch(&p, b"img", 5_000 + i * 10); p }).collect();
        let cur = Arc::new(Mutex::new(orig.clone()));
        let open = |cur: &Arc<Mutex<PathBuf>>| {
            let ((tx, rx), c) = (mpsc::channel(), cur.clone());
            let lib = WallLibrary::build(&local, pics.to_string_lossy().into_owned(), &[screen()], decode, Arc::new(move |ev| { let _ = tx.send(ev); }),
                Arc::new(move |_, set| { let mut g = c.lock().unwrap(); if let Some(p) = set { *g = p.to_path_buf(); } Some(g.clone()) }), Arc::new(|_, _, _| Err(io::ErrorKind::NotFound.into())));
            (lib, rx)
        };
        let (lib, rx) = open(&cur);
        lib.look(Some(WallTab::Mine.into()));
        let ws = drain(&rx).unwrap();
        assert_eq!((ws.state, ws.undo, ws.list.len()), (WallsState::Ok, false, 6));
        let shown: HashSet<_> = ws.list.iter().map(|x| x.id.clone()).collect();
        lib.set(Some(0), bad.to_string_lossy().into_owned());
        let _ = drain(&rx);
        assert_eq!(*cur.lock().unwrap(), orig);
        lib.random(Some(0), WallTab::Mine);
        assert!(drain(&rx).unwrap().undo && !shown.contains(&cur.lock().unwrap().to_string_lossy().into_owned()));
        lib.set(Some(0), files[6].to_string_lossy().into_owned());
        let _ = drain(&rx);
        drop(lib);

        let (lib2, rx2) = open(&cur);
        lib2.look(Some(WallTab::Mine.into()));
        assert!(drain(&rx2).unwrap().undo);
        lib2.undo(Some(0));
        assert!(!drain(&rx2).unwrap().undo && *cur.lock().unwrap() == orig);
        lib2.set(Some(0), files[6].to_string_lossy().into_owned());
        let _ = drain(&rx2);
        fs::remove_file(&orig).unwrap();
        lib2.look(None);
        lib2.look(Some(WallTab::Mine.into()));
        assert!(!drain(&rx2).unwrap().undo);
    }

    #[test]
    fn art_names_come_first_and_saved_pictures_stand_in_when_offline() {
        let tmp = Temp::new();
        let online = Arc::new(AtomicBool::new(true));
        let (tx, rx) = mpsc::channel();
        let net = online.clone();
        let lib = WallLibrary::build(&tmp.0, String::new(), &[screen()], decode, Arc::new(move |ev| { let _ = tx.send(ev); }), Arc::new(|_, _| None),
            Arc::new(move |url, _, _| if net.load(Ordering::SeqCst) && url.ends_with("_web.jpg") { Ok(b"img".to_vec()) } else { Err(io::ErrorKind::NotFound.into()) }));
        let next = || { let Ok(Event::Walls(w)) = rx.recv_timeout(Duration::from_secs(2)) else { panic!("không có tin") }; w };
        lib.look(Some(WallTab::Art.into()));
        assert_eq!(next().state, WallsState::Loading);
        let names = next();
        assert_eq!((names.state, names.list[0].title.as_str(), names.list[0].by.as_str()), (WallsState::Ok, "Núi Schroon sau cơn bão", "Thomas Cole, 1838"));
        assert!(names.list.iter().all(|w| w.thumb.is_none()));
        assert!(drain(&rx).unwrap().list.iter().all(|w| w.thumb.is_some()));

        // Mất mạng, chưa lưu bức nào cỡ lớn.
        online.store(false, Ordering::SeqCst);
        lib.look(Some(WallTab::Art.into()));
        assert_eq!(drain(&rx).unwrap().state, WallsState::Offline);
        // Mất mạng, đã từng đặt một bức.
        fs::write(tmp.0.join("wallpapers/art-93014.jpg"), b"img").unwrap();
        lib.look(Some(WallTab::Art.into()));
        let saved = drain(&rx).unwrap();
        assert_eq!((saved.state, saved.list.len(), saved.list[0].title.as_str()), (WallsState::Ok, 1, "Núi Schroon sau cơn bão"));
        assert!(saved.list[0].thumb.is_some());
    }

    #[test]
    fn a_slow_download_never_replaces_a_later_choice() {
        let tmp = Temp::new();
        let (tx, rx) = mpsc::channel();
        let (gate_tx, gate_rx) = mpsc::channel::<()>();
        let gate_rx = Mutex::new(gate_rx);
        let set = Arc::new(Mutex::new(Vec::<String>::new()));
        let log = set.clone();
        let lib = WallLibrary::build(&tmp.0, String::new(), &[screen()], decode, Arc::new(move |ev| { let _ = tx.send(ev); }),
            Arc::new(move |_, to| { let p = to?; log.lock().unwrap().push(file_stem(p)); Some(p.to_path_buf()) }),
            Arc::new(move |url, _, _| { if url.contains("1917.1335_print") { let _ = gate_rx.lock().unwrap().recv_timeout(Duration::from_secs(3)); } Ok(b"img".to_vec()) }));
        lib.look(Some(WallTab::Art.into()));
        let _ = drain(&rx);
        lib.set(Some(0), "art-93014".into());
        std::thread::sleep(Duration::from_millis(60));
        lib.set(Some(0), "art-125234".into());
        assert_eq!(drain(&rx).unwrap().current, [Some("art-125234".to_string())]);
        gate_tx.send(()).unwrap();
        let _ = drain(&rx);
        assert_eq!(*set.lock().unwrap(), ["art-125234"]);

        // Ảnh không còn biết tới: vẫn phải có tin trả lời để ô ảnh thôi báo đang tải.
        lib.set(Some(0), "wh-missing".into());
        assert_eq!(drain(&rx).unwrap().busy, None);
    }

    #[test]
    fn late_response_from_previous_tab_is_dropped() {
        let tmp = Temp::new();
        let (local, pics) = (tmp.0.join("local"), tmp.0.join("pics"));
        fs::create_dir_all(&pics).unwrap();
        let ((tx, rx), (gate_tx, gate_rx)) = (mpsc::channel(), mpsc::channel::<()>());
        let gate_rx = Arc::new(Mutex::new(gate_rx));
        let lib = WallLibrary::build(&local, pics.to_string_lossy().into_owned(), &[screen()], decode,
            Arc::new(move |ev| { let _ = tx.send(ev); }), Arc::new(|_, _| None),
            Arc::new(move |url, _, _| if url.contains("wallhaven") {
                let _ = gate_rx.lock().unwrap().recv_timeout(Duration::from_secs(2));
                Ok(br#"{"data":[{"id":"abc","path":"https://w.wallhaven.cc/full/ab/wallhaven-abc.jpg","dimension_x":1920,"dimension_y":1080}]}"#.to_vec())
            } else { Err(io::ErrorKind::NotFound.into()) }));
        lib.look(Some(WallTab::Nature.into()));
        lib.look(Some(WallTab::Mine.into()));
        let _ = gate_tx.send(());
        let (mut saw_mine, mut nature_after_mine) = (false, false);
        while let Ok(Event::Walls(ws)) = rx.recv_timeout(Duration::from_millis(450)) {
            if ws.ask.tab == WallTab::Mine { saw_mine = true; } else if saw_mine && ws.ask.tab == WallTab::Nature { nature_after_mine = true; }
        }
        assert!(saw_mine && !nature_after_mine);
    }
}
