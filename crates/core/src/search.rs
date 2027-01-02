//! Tìm trong Start: bỏ dấu, trả chữ về các phím đã gõ khi UniKey đang bật, và đọc lệnh.

use crate::app::App;
use crate::msg::{Set, Sys};
use crate::{t, tf};
use crate::data::{Clock, FileHit, Installed, Repo, Unix, Use};
use crate::when::{self, When};
use crate::widget::{self, Plugin, PluginState, WidgetId};
use crate::windows_pages;

/// Một dòng kết quả.
#[derive(Clone, Debug, PartialEq)]
pub enum Found {
    Mode { id: u32, title: String, current: String },
    /// Sự kiện lịch đọc từ câu gõ, luôn nằm dòng đầu.
    Event(When),
    /// Việc cần làm gõ bằng `việc …`, `nhớ …`, `todo …`.
    Todo(String),
    /// `Installed::id`.
    App(String),
    /// `Repo::path`.
    Repo(String),
    File(FileHit),
    Setting(Setting),
    /// Chỉ mục vào bảng hằng [`crate::windows_pages::PAGES`].
    WindowsPage(usize),
    /// Tiện ích có sẵn hoặc plugin đã điền đủ. Mở được dù không nằm trên thanh.
    Widget(WidgetId),
    /// Kết quả đã viết kiểu Việt Nam, và phép tính đã gõ.
    Calc { value: String, input: String },
    /// Số phút.
    Timer(u32),
    /// Stop the music after this many minutes.
    MusicTimer(u32),
    Focus(u32),
    Control { set: Set, title: String, current: String },
    Power(PowerPlan),
    CancelPower(PowerPlan),
    /// Mở `http://localhost:<cổng>`.
    Port(u16),
    /// Luôn là dòng cuối.
    Web(String),
    Chat(String),
}

/// Trang mở được ngay trong Pilune.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Wifi,
    Bluetooth,
    Display,
    Sound,
    CleanRam,
    Layouts,
    /// Mở công cụ chụp màn hình.
    Screenshot,
    Record,
    /// Mở cửa sổ Trình quản lý tác vụ của Pilune.
    TaskManager,
    /// Mở file cấu hình.
    Pilune,
}

/// Nơi tìm. Mọi thứ đã nằm sẵn trong bộ nhớ.
pub struct Source<'a> {
    pub apps: &'a [Installed],
    pub repos: &'a [Repo],
    pub pinned: &'a [String],
    pub hidden: &'a [String],
    pub uses: &'a [Use],
    pub plugins: &'a [Plugin],
    pub now: Unix,
    pub clock: Clock,
}

/// Số dòng kết quả, không tính dòng tìm trên web.
pub(crate) const ROWS: usize = 6;
/// Nhiều nhất bốn trang cài đặt hoặc công cụ Windows trong một lần tìm.
const MAX_WIN_PAGES: usize = 4;
const DAY: Unix = 86_400;
const KEPT_USES: usize = 200;

/// Trang cài đặt, tên hiện ra và các từ khác cũng tìm được.
pub static SETTINGS: crate::lang::Table<(Setting, &'static str, &'static str)> = crate::lang::table!(label, [
    (Setting::Wifi, "Wi-Fi", "wifi mang internet"),
    (Setting::Bluetooth, "Bluetooth", "tai nghe"),
    (Setting::Display, label("Màn hình", "Display"), "do sang display hz"),
    (Setting::Sound, label("Âm thanh", "Sound"), "loa sound volume am luong"),
    (Setting::CleanRam, label("Dọn RAM", "Free up RAM"), "bo nho memory"),
    (Setting::Layouts, label("Bố cục cửa sổ", "Window layouts"), "xep cua so layout chia man hinh"),
    (Setting::Screenshot, label("Chụp màn hình", "Screenshot"), "chup man hinh screenshot snip chup anh"),
    (Setting::Record, label("Quay màn hình", "Record screen"), "quay man hinh video screen recorder recording capture"),
    (Setting::TaskManager, label("Trình quản lý tác vụ", "Task manager"), "task manager tien trinh tac vu quan ly tac vu taskmgr"),
    (Setting::Pilune, label("Cài đặt Pilune", "Pilune settings"), "cau hinh config"),
]);

/// Mỗi hàng là một nguyên âm với sáu thanh: ngang, sắc, huyền, hỏi, ngã, nặng. Kèm chữ gốc và phím thêm dấu mũ, dấu móc.
const VOWELS: [(&str, char, &str); 12] = [
    ("aáàảãạ", 'a', ""),
    ("ăắằẳẵặ", 'a', "w"),
    ("âấầẩẫậ", 'a', "a"),
    ("eéèẻẽẹ", 'e', ""),
    ("êếềểễệ", 'e', "e"),
    ("iíìỉĩị", 'i', ""),
    ("oóòỏõọ", 'o', ""),
    ("ôốồổỗộ", 'o', "o"),
    ("ơớờởỡợ", 'o', "w"),
    ("uúùủũụ", 'u', ""),
    ("ưứừửữự", 'u', "w"),
    ("yýỳỷỹỵ", 'y', ""),
];
/// Phím của năm thanh có dấu, kiểu Telex rồi kiểu VNI.
const TONES: [[char; 5]; 2] = [['s', 'f', 'r', 'x', 'j'], ['1', '2', '3', '4', '5']];

/// Chữ gốc, phím Telex thêm dấu của chữ, thanh thứ mấy.
fn split(c: char) -> Option<(char, &'static str, Option<usize>)> {
    VOWELS.iter().find_map(|(row, base, shape)| {
        let i = row.chars().position(|v| v == c)?;
        Some((*base, *shape, i.checked_sub(1)))
    })
}

fn is_mark(c: char) -> bool {
    ('\u{300}'..='\u{36f}').contains(&c)
}

/// Chữ thường, bỏ dấu, đ thành d.
pub fn bare(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii() {
            out.push(c.to_ascii_lowercase());
            continue;
        }
        for c in c.to_lowercase().filter(|&c| !is_mark(c)) {
            out.push(if c == 'đ' { 'd' } else { split(c).map_or(c, |v| v.0) });
        }
    }
    out
}

/// Trả chữ có dấu về các phím đã gõ, để "dícord" lại thành "discord". Có nhiều cách, vì phím thanh gõ ngay sau nguyên âm
/// hay ở cuối từ đều ra cùng một chữ, phím `w` một mình cũng ra "ư", và người gõ VNI thì dấu là các chữ số.
pub fn typed(s: &str) -> Vec<String> {
    if s.is_ascii() {
        return vec![];
    }
    let lower = s.to_lowercase();
    let mut out: Vec<String> = Vec::with_capacity(6);
    for (late_tone, lone_w, vni) in [
        (false, false, false),
        (true, false, false),
        (false, true, false),
        (true, true, false),
        (false, false, true),
        (true, false, true),
    ] {
        let mut way = String::with_capacity(lower.len() + 4);
        for (i, word) in lower.split(' ').enumerate() {
            if i > 0 {
                way.push(' ');
            }
            let mut late = None;
            for c in word.chars() {
                if c == 'đ' {
                    way.push_str(if vni { "d9" } else { "dd" });
                    continue;
                }
                let Some((base, shape, tone)) = split(c) else {
                    way.push(c);
                    continue;
                };
                let tone = tone.map(|t| TONES[usize::from(vni)][t]);
                match (base, shape, lone_w) {
                    _ if vni => {
                        way.push(base);
                        way.push_str(match (base, shape) {
                            (_, "") => "",
                            ('a', "w") => "8",
                            (_, "w") => "7",
                            _ => "6",
                        });
                    }
                    ('u', "w", true) => way.push('w'),
                    ('o', "w", true) => way.push('o'),
                    _ => {
                        way.push(base);
                        way.push_str(shape);
                    }
                }
                if late_tone {
                    late = tone.or(late);
                } else {
                    way.extend(tone);
                }
            }
            way.extend(late);
        }
        if !out.contains(&way) {
            out.push(way);
        }
    }
    out
}

/// Mọi cách hiểu chữ vừa gõ: bỏ dấu, và trả về phím đã gõ khi UniKey đang bật.
pub(crate) fn ways(query: &str) -> Vec<String> {
    let mut ways = vec![bare(query)];
    ways.extend(typed(query).into_iter().filter(|w| *w != ways[0]).collect::<Vec<_>>());
    ways
}

/// Tên khớp tới đâu với một cách gõ. `name` và `words` đã bỏ dấu.
pub(crate) fn matches(name: &str, words: &str, q: &str) -> f32 {
    let parts = || name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    let long = |n: usize| q.chars().nth(n - 1).is_some();
    if name.starts_with(q) {
        return 100.0;
    }
    if parts().any(|w| w.starts_with(q)) {
        return 84.0;
    }
    if long(2) {
        let mut initials = parts().filter_map(|w| w.chars().next());
        if q.chars().all(|c| initials.next() == Some(c)) {
            return 76.0;
        }
    }
    if words.split(' ').any(|w| w.starts_with(q)) || (long(3) && words.contains(q)) {
        return 60.0;
    }
    if long(2) && name.contains(q) {
        return 50.0;
    }
    // Gõ thiếu vài chữ: "dckr" vẫn ra Docker, nhưng chỉ trong phần đầu của một từ.
    let loose = |w: &str| {
        let mut rest = w.chars();
        let mut used = 0;
        let mut wanted = q.chars();
        w.chars().next() == q.chars().next()
            && wanted.all(|c| rest.by_ref().inspect(|_| used += 1).any(|x| x == c))
            && used <= q.chars().count() + 2
    };
    if long(3) && parts().any(loose) { 22.0 } else { 0.0 }
}

/// Dùng càng nhiều, càng gần đây thì càng cao, tối đa 20.
/// Tên của một app hay dự án trong lịch sử mở, không lộ đường dẫn.
pub fn trace(id: &str) -> String {
    let hash = id.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
    format!("{hash:016x}")
}

fn habit(uses: &[Use], id: &str, now: Unix) -> f32 {
    if uses.is_empty() {
        return 0.0;
    }
    let id = trace(id);
    uses.iter().find(|u| u.id == id).map_or(0.0, |u| weight(u, now).min(20.0))
}

fn weight(u: &Use, now: Unix) -> f32 {
    let weeks = (now - u.last).max(0) as f32 / (7 * DAY) as f32;
    10.0 * (1.0 + u.count as f32).log2() * 0.5_f32.powf(weeks)
}

/// Tối đa sáu dòng, cộng dòng tìm trên web ở cuối. Chuỗi trống trả danh sách trống.
pub fn find(query: &str, src: &Source) -> Vec<Found> {
    find_for_build(query, src, if crate::lang::decimal() == "," { ',' } else { '.' }, None)
}

pub(crate) fn find_for_build(query: &str, src: &Source, decimal: char, build: Option<u32>) -> Vec<Found> {
    let query = query.trim();
    if query.is_empty() {
        return vec![];
    }
    let ways = ways(query);

    let mut hits: Vec<(f32, &str, Found)> = Vec::new();
    let translated = crate::lang::active() > 1;
    let mut add = |name: &str, alt: &str, shown, words: &str, extra: f32, found: &dyn Fn() -> Found| {
        let name = bare(name);
        let local = (translated && !alt.is_empty()).then(|| bare(shown));
        let alt = (!alt.is_empty()).then(|| bare(alt));
        let best = ways.iter().flat_map(|q| {
            std::iter::once(&name).chain(alt.as_ref()).chain(local.as_ref()).map(move |n| matches(n, words, q))
        }).fold(0.0, f32::max);
        if best > 0.0 {
            hits.push((best + extra - name.chars().count() as f32 / 50.0, shown, found()));
        }
    };
    for a in src.apps {
        if src.hidden.iter().any(|h| h == &a.id) {
            continue;
        }
        let pinned = if src.pinned.contains(&a.id) { 20.0 } else { 0.0 };
        let extra = 6.0 + pinned + habit(src.uses, &a.id, src.now);
        add(&a.name, "", &a.name, &bare(&a.exe), extra, &|| Found::App(a.id.clone()));
    }
    for r in src.repos {
        add(&r.name, "", &r.name, "", 4.0 + habit(src.uses, &r.path, src.now), &|| Found::Repo(r.path.clone()));
    }
    for (index, (setting, name, words)) in SETTINGS.iter().enumerate() {
        add(SETTINGS.vi[index].1, SETTINGS.en[index].1, name, words, 3.0, &|| Found::Setting(*setting));
    }
    for (index, i) in widget::ALL.iter().enumerate().filter(|(_, i)| !matches!(i.id, "apps" | "workspaces")) {
        let aliases = match i.id {
            "cleanup" => "don o dia file rac",
            "file_sort" => "sap xep file don downloads don tai xuong don man hinh nen don desktop",
            _ => "",
        };
        add(widget::ALL.vi[index].name, widget::ALL.en[index].name, i.name, aliases, 2.0, &|| Found::Widget(i.id));
    }
    for p in src.plugins.iter().filter(|p| p.state != PluginState::NeedsSetup) {
        add(&p.name, "", &p.name, "", 1.0, &|| Found::Widget(p.id));
    }
    for (idx, page) in windows_pages::PAGES.iter().enumerate() {
        if !page.available_on(build) {
            continue;
        }
        let vi = bare(page.vi);
        let en = bare(page.en);
        let best_vi = ways.iter().map(|q| matches(&vi, page.keywords, q)).fold(0.0, f32::max);
        let best_en = ways.iter().map(|q| matches(&en, page.keywords, q)).fold(0.0, f32::max);
        let local = translated.then(|| bare(page.name()));
        let best_local = local.as_ref().map_or(0.0, |name| {
            ways.iter().map(|q| matches(name, page.keywords, q)).fold(0.0, f32::max)
        });
        let (best, len) = if best_local > best_vi.max(best_en) {
            (best_local, page.name().chars().count())
        } else if best_vi >= best_en {
            (best_vi, vi.chars().count())
        } else {
            (best_en, en.chars().count())
        };
        // Windows đặt sẵn vài công cụ trong Start (Services, Registry Editor…): app đó đã khớp thì không hiện hai lần.
        let twin = |h: &(f32, &str, Found)| matches!(h.2, Found::App(_)) && bare(h.1) == en;
        if best > 0.0 && !hits.iter().any(twin) {
            hits.push((best + 1.5 - len as f32 / 50.0, page.name(), Found::WindowsPage(idx)));
        }
    }
    hits.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(b.1)));

    let mut out = commands(query, &ways, &src.clock, src.now, decimal);
    let mut win_pages = 0usize;
    for (_, _, item) in hits {
        if out.len() >= ROWS {
            break;
        }
        if matches!(item, Found::WindowsPage(_)) {
            if win_pages >= MAX_WIN_PAGES {
                continue;
            }
            win_pages += 1;
        }
        out.push(item);
    }
    out.push(Found::Web(query.into()));
    out
}

#[derive(Clone, Debug)]
pub(crate) enum Command {
    Volume(u8),
    Brightness(u8),
    Mute(bool),
    Switch {
        name: &'static str,
        target: Option<bool>,
        read: fn(&App) -> Option<bool>,
        set: fn(bool) -> Set,
    },
}

impl Command {
    pub(crate) fn watches_control(&self) -> bool {
        matches!(self, Self::Brightness(_) | Self::Switch { .. })
    }

    pub(crate) fn insert(&self, app: &App, found: &mut Vec<Found>) -> Option<()> {
        let level = |name: &str, n: u8, old: u8, set| {
            let title = tf!("Đặt {name} ở mức {n}%", "Set {name} to {n}%");
            let current = tf!("Hiện tại {old}%", "Currently {old}%");
            Found::Control { set, title, current }
        };
        let state = |on| if on { t!("Đang bật", "On") } else { t!("Đang tắt", "Off") };
        let row = match *self {
            Self::Volume(n) if app.state.has_volume => level(t!("Âm lượng", "Volume", "audio"), n, app.volume.level, Set::Volume(n)),
            Self::Mute(on) if app.state.has_volume => {
                let title = if on { t!("Tắt tiếng", "Mute") } else { t!("Bật tiếng", "Unmute", "audio") };
                let current = format!("{} · {}", t!("Âm thanh", "Sound"), state(!app.volume.muted));
                Found::Control { set: Set::Mute(on), title: title.into(), current }
            }
            Self::Volume(_) | Self::Mute(_) => return None,
            Self::Brightness(n) => {
                let mon = app.open.as_ref()?.monitor;
                let old = app.control.displays.as_ref()?.list.iter().find(|d| d.monitor == mon)?.brightness?;
                level(t!("Độ sáng", "Brightness"), n, old, Set::Brightness(mon, n))
            }
            Self::Switch { name, target, read, set } => {
                let old = read(app)?;
                let on = target.unwrap_or(!old);
                let title = if on { tf!("Bật {name}", "Turn on {name}") } else { tf!("Tắt {name}", "Turn off {name}") };
                Found::Control { set: set(on), title, current: state(old).into() }
            }
        };
        // Reserve one slot before the web result, keeping plain searches first.
        let at = if matches!(self, Self::Switch { target: None, .. }) { (found.len() - 1).min(ROWS - 1) } else { 0 };
        found.insert(at, row);
        if found.len() > ROWS + 1 { found.remove(ROWS); }
        Some(())
    }
}

pub(crate) fn control_command(query: &str) -> Option<Command> {
    let radios = |a: &App| {
        let r = a.control.radios;
        if r.wifi.is_none() && matches!(a.net, crate::data::Net::Wifi(_)) {
            return r.bluetooth.map(|_| false);
        }
        let known = [r.wifi, r.bluetooth, r.mobile];
        known.iter().any(Option::is_some).then(|| !known.contains(&Some(true)))
    };
    let dark = t!("Chế độ tối", "Dark mode");
    let light = t!("Chế độ sáng", "Light mode");
    type Switch = (&'static str, &'static str, &'static str, fn(&App) -> Option<bool>, fn(bool) -> Set);
    let switches: [Switch; 7] = [
        ("wifi|wi-fi|wi‑fi", t!("Wi-Fi", "Wi-Fi"), "", |a| a.control.radios.wifi, Set::Wifi),
        ("bluetooth", "Bluetooth", "", |a| a.control.radios.bluetooth, Set::Bluetooth),
        ("dark mode|che do toi", dark, t!("Nền tối cho ứng dụng", "Dark mode for apps"), |a| Some(a.control.displays.as_ref()?.dark), Set::Dark),
        ("light mode|che do sang", light, "", |a| Some(!a.control.displays.as_ref()?.dark), |on| Set::Dark(!on)),
        ("night light|anh dem", t!("Ánh đêm", "Night light"), t!("Ánh đêm", "Night light", "button"), |a| a.control.power.night, Set::Night),
        ("quiet mode|quiet|yen lang|che do yen lang|im lang|che do im lang", t!("Chế độ yên lặng", "Quiet mode"), t!("Yên lặng", "Quiet"), |a| a.control.power.quiet, Set::Quiet),
        ("airplane mode|airplane|may bay|che do may bay", t!("Chế độ máy bay", "Airplane mode"), t!("Máy bay", "Airplane"), radios, Set::Airplane),
    ];
    let on = bare(t!("Bật", "On"));
    let off = bare(t!("Tắt", "Off"));
    for q in ways(query.trim()) {
        if q == "mute" || q == "tat tieng" || q == bare(t!("Tắt tiếng", "Mute")) {
            return Some(Command::Mute(true));
        }
        if q == "unmute" || q == "bat tieng" || q == bare(t!("Bật tiếng", "Unmute", "audio")) {
            return Some(Command::Mute(false));
        }
        if let Some((name, digits)) = q.rsplit_once(' ')
            && digits.bytes().all(|b| b.is_ascii_digit())
            && let Ok(n @ 0..=100) = digits.parse()
        {
            let name = name.trim_end();
            if matches!(name, "vol" | "volume" | "am luong") || name == bare(t!("Âm lượng", "Volume", "audio"))
                || name == bare(t!("Âm lượng", "Volume"))
            {
                return Some(Command::Volume(n));
            }
            if matches!(name, "brightness" | "do sang") || name == bare(t!("Độ sáng", "Brightness")) {
                return Some(Command::Brightness(n));
            }
        }
        for (aliases, label, extra, read, set) in switches {
            let local = bare(label);
            let alternate = bare(extra);
            for name in aliases.split('|').chain([local.as_str(), alternate.as_str()]).filter(|s| !s.is_empty()) {
                let target = if q == name {
                    None
                } else {
                    let word = q.strip_prefix(name).and_then(|s| s.strip_prefix(' '))
                        .or_else(|| q.strip_suffix(name).and_then(|s| s.strip_suffix(' ')));
                    match word.map(str::trim) {
                        Some(w) if matches!(w, "on" | "bat") || w == on => Some(true),
                        Some(w) if matches!(w, "off" | "tat") || w == off => Some(false),
                        _ => continue,
                    }
                };
                return Some(Command::Switch { name: label, target, read, set });
            }
        }
    }
    None
}

fn todo_command(query: &str) -> Option<String> {
    let (head, rest) = query.split_once(char::is_whitespace)?;
    if !matches!(bare(head).as_str(), "viec" | "nho" | "todo" | "to-do") {
        return None;
    }
    let text = rest.trim();
    (!text.is_empty()).then(|| text.to_string())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PowerPlan {
    pub what: Sys,
    pub at: Unix,
}

impl PowerPlan {
    pub fn label(self) -> &'static str {
        match self.what {
            Sys::Sleep => t!("Ngủ", "Sleep"),
            Sys::Restart => t!("Khởi động lại", "Restart"),
            Sys::ShutDown => t!("Tắt máy", "Shut down"),
            _ => unreachable!(),
        }
    }

    pub fn time(self, clock: &Clock, now: Unix, cfg: &crate::config::ClockConfig) -> String {
        let offset = when::clock_offset_secs(clock);
        let local = self.at + offset;
        let day = if local.div_euclid(86400) > (now + offset).div_euclid(86400) {
            t!("Ngày mai", "Tomorrow")
        } else {
            t!("Hôm nay", "Today")
        };
        format!("{day} · {}", cfg.time((local / 3600 % 24) as u8, (local / 60 % 60) as u8, Some((local % 60) as u8)))
    }
}

fn power_command(q: &str, clock: &Clock, now: Unix) -> Option<PowerPlan> {
    if clock.unix == 0 { return None; }
    let (what, rest) = [
        ("tat may ", Sys::ShutDown), ("shutdown ", Sys::ShutDown), ("shut down ", Sys::ShutDown),
        ("khoi dong lai ", Sys::Restart), ("restart ", Sys::Restart),
        ("ngu ", Sys::Sleep), ("sleep ", Sys::Sleep),
    ].into_iter().find_map(|(prefix, what)| q.strip_prefix(prefix).map(|s| (what, s)))?;
    let delay = when::power_delay(rest.trim(), now + when::clock_offset_secs(clock))?;
    Some(PowerPlan { what, at: now + delay })
}

fn commands(query: &str, ways: &[String], clock: &Clock, now: Unix, decimal: char) -> Vec<Found> {
    let mut out = Vec::new();
    if let Some(plan) = power_command(&ways[0], clock, now) {
        return vec![Found::Power(plan)];
    }
    if let Some(text) = todo_command(query) {
        out.push(Found::Todo(text));
        return out;
    }
    if let Some((number, unit)) = widget::tools::units::search(&ways[0]) {
        let value = format!("{} {unit}", formatted(number, decimal));
        out.push(Found::Calc { value, input: query.into() });
    } else if let Some(value) = calc(query, decimal) {
        out.push(Found::Calc { value, input: query.into() });
    }
    // Số phút theo sau tên lệnh. `Some(None)` là chỉ có tên lệnh.
    let minutes = |names: &[&str]| {
        ways.iter().find_map(|w| {
            let rest = names.iter().find_map(|n| w.strip_prefix(n))?;
            if rest.is_empty() {
                return Some(None);
            }
            let rest = rest.strip_prefix(' ')?.trim();
            let number = rest.trim_end_matches(|c: char| c.is_ascii_alphabetic()).trim_end();
            let unit = rest[number.len()..].trim();
            let n: u32 = number.parse().ok()?;
            (["", "phut", "p", "m", "min", "minutes"].contains(&unit) && (1..=999).contains(&n)).then_some(Some(n))
        })
    };
    if let Some(Some(n)) = minutes(&["tat nhac sau", "dung nhac sau", "stop music in", "pause music in", "sleep timer"]) {
        out.push(Found::MusicTimer(n));
    }
    if let Some(Some(n)) = minutes(&["hen gio", "timer"]) {
        out.push(Found::Timer(n));
    }
    if let Some(n) = minutes(&["tap trung", "focus"]) {
        out.push(Found::Focus(n.unwrap_or(25)));
    }
    let port = ways[0].strip_prefix("localhost").unwrap_or(&ways[0]);
    let port = port.strip_prefix(':').unwrap_or(port);
    if (4..=5).contains(&port.len())
        && port.bytes().all(|b| b.is_ascii_digit())
        && let Ok(n @ 1024..) = port.parse()
    {
        out.push(Found::Port(n));
    }
    if out.is_empty()
        && let Some(ev) = when::parse(query, clock)
    {
        out.push(Found::Event(ev));
    }
    out
}

/// Thêm file vào trước dòng tìm trên web. Các dòng đã có giữ nguyên chỗ.
pub fn add_files(found: &mut Vec<Found>, files: Vec<FileHit>) {
    let web = found.iter().position(|f| matches!(f, Found::Web(_))).unwrap_or(found.len());
    let room = ROWS.saturating_sub(web);
    found.splice(web..web, files.into_iter().take(room).map(Found::File));
}

/// Ghi nhớ một lần mở.
pub fn remember(uses: &mut Vec<Use>, id: &str, now: Unix) {
    let id = trace(id);
    match uses.iter_mut().find(|u| u.id == id) {
        Some(u) => {
            u.count = u.count.saturating_add(1);
            u.last = now;
        }
        None => {
            if uses.len() >= KEPT_USES
                && let Some((i, _)) =
                    uses.iter().enumerate().min_by(|a, b| weight(a.1, now).total_cmp(&weight(b.1, now)))
            {
                uses.swap_remove(i);
            }
            uses.push(Use { id, count: 1, last: now });
        }
    }
}

/// Thay `{}` trong mẫu bằng từ khoá đã mã hoá phần trăm.
pub fn web_url(template: &str, query: &str) -> String {
    let mut escaped = String::with_capacity(query.len() * 3);
    for b in query.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            escaped.push(b as char);
        } else {
            escaped.push_str(&format!("%{b:02X}"));
        }
    }
    template.replace("{}", &escaped)
}

// ---- Phép tính ----

/// "18% của 240", hoặc cộng trừ nhân chia có ngoặc. Chỉ một con số thì không phải phép tính.
fn calc(q: &str, decimal: char) -> Option<String> {
    let q = q.trim().to_lowercase();
    let value = match q.split_once('%') {
        Some((part, rest)) => {
            let rest = rest.trim_start();
            let whole = ["của ", "cua ", "of "].iter().find_map(|w| rest.strip_prefix(w))?;
            number(part.trim(), decimal)? * number(whole.trim(), decimal)? / 100.0
        }
        None => {
            let mut sum = Sum { decimal, rest: &q, steps: 0, depth: 0 };
            let v = sum.add()?;
            if !sum.rest.trim().is_empty() || sum.steps == 0 {
                return None;
            }
            v
        }
    };
    (value.is_finite() && value.abs() < 1e15).then(|| formatted(value, decimal))
}

struct Sum<'a> {
    decimal: char,
    rest: &'a str,
    /// Số phép tính đã gặp.
    steps: u32,
    depth: u32,
}

impl Sum<'_> {
    fn take(&mut self, signs: &[char]) -> Option<char> {
        let rest = self.rest.trim_start();
        let c = rest.chars().next().filter(|c| signs.contains(c))?;
        self.rest = &rest[c.len_utf8()..];
        Some(c)
    }

    fn add(&mut self) -> Option<f64> {
        let mut v = self.times()?;
        while let Some(c) = self.take(&['+', '-', '−']) {
            self.steps += 1;
            let r = self.times()?;
            v += if c == '+' { r } else { -r };
        }
        Some(v)
    }

    fn times(&mut self) -> Option<f64> {
        let mut v = self.one()?;
        while let Some(c) = self.take(&['*', 'x', '×', '/', ':', '÷']) {
            self.steps += 1;
            let r = self.one()?;
            if matches!(c, '*' | 'x' | '×') { v *= r } else { v /= r }
        }
        Some(v)
    }

    fn one(&mut self) -> Option<f64> {
        if self.depth > 50 {
            return None;
        }
        self.depth += 1;
        let v = if self.take(&['-', '−']).is_some() {
            -self.one()?
        } else if self.take(&['(']).is_some() {
            let v = self.add()?;
            self.take(&[')'])?;
            v
        } else {
            let rest = self.rest.trim_start();
            let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',').unwrap_or(rest.len());
            let v = number(&rest[..end], self.decimal)?;
            self.rest = &rest[end..];
            v
        };
        self.depth -= 1;
        Some(v)
    }
}

/// Chấp nhận dấu còn lại làm phần lẻ nếu không thể là nhóm nghìn.
fn number(s: &str, decimal: char) -> Option<f64> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let (whole, part) = match s.split_once(decimal) {
        Some((w, p)) => (w, digits(p).then_some(p)?),
        None => (s, ""),
    };
    let mut groups = whole.split(if decimal == '.' { ',' } else { '.' });
    let first = groups.next().filter(|g| digits(g))?;
    let rest: Vec<&str> = groups.collect();
    if !rest.iter().all(|g| digits(g)) {
        return None;
    }
    let thousands = first.len() <= 3 && first != "0" && rest.iter().all(|g| g.len() == 3);
    let text = match rest.as_slice() {
        [] => format!("{first}.{part}0"),
        _ if thousands => format!("{first}{}.{part}0", rest.concat()),
        [one] if part.is_empty() => format!("{first}.{one}"),
        _ => return None,
    };
    text.parse().ok()
}

fn formatted(v: f64, decimal: char) -> String {
    let text = format!("{:.4}", v.abs());
    let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
    let part = part.trim_end_matches('0');
    let mut out = String::new();
    if v < 0.0 && (whole != "0" || !part.is_empty()) {
        out.push('-');
    }
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(if decimal == '.' { ',' } else { '.' });
        }
        out.push(c);
    }
    if !part.is_empty() {
        out.push(decimal);
        out.push_str(part);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::FileKind;

    const NOW: Unix = 1_798_095_900;

    fn app(name: &str) -> Installed {
        Installed { id: bare(name).replace(' ', "-"), name: name.into(), exe: String::new(), since: None, loose: false }
    }

    fn apps() -> Vec<Installed> {
        ["Báo cáo thuế", "Cài đặt", "Discord", "Docker Desktop", "Terminal", "Visual Studio Code", "Windows Terminal Preview", "Word"]
            .map(app)
            .into()
    }

    fn test_clock() -> Clock {
        Clock { unix: NOW, year: 2026, month: 12, day: 24, weekday: 3, hour: 14, minute: 5 }
    }

    #[test]
    fn start_units_require_a_quantity_and_compatible_units() {
        for (q, expected) in [
            ("5 km in miles", "3.1069 mi"), ("5 mile sang km", "8.0467 km"),
            ("70kg to lb", "154.3236 lb"), ("70 kg", "154.3236 lb"),
            ("180 cm in ft", "5.9055 ft"), ("100 f to c", "37.7778 °C"),
            ("100 độ f sang độ c", "37.7778 °C"), ("-40 do c to f", "-40 °F"),
            ("2 cups to ml", "473.1765 mL"), ("1.5 gb in mb", "1,500 MB"),
            ("1,5 GiB to MiB", "1,536 MiB"), ("90 km/h to mph", "55.9234 mph"),
            ("3 acres in m2", "12,140.5693 m²"), ("2 in in cm", "5.08 cm"),
        ] {
            let rows = commands(q, &ways(q), &test_clock(), NOW, '.');
            assert!(matches!(rows.first(), Some(Found::Calc { value, .. }) if value == expected), "{q}: {rows:?}");
        }
        for q in ["m", "5", "c", "gb", "in", "5 kg in m", "3 km to", "5 km.exe", "1 usd to eur", "1.2.3 kg"] {
            assert_eq!(widget::tools::units::search(q), None, "{q}");
        }
    }

    #[test]
    fn power_commands_are_explicit_and_local() {
        for (q, what, minutes) in [
            ("tắt máy sau 30 phút", Sys::ShutDown, 30), ("shutdown in 30 min", Sys::ShutDown, 30),
            ("restart in 1 hour", Sys::Restart, 60), ("sleep in 45 minutes", Sys::Sleep, 45),
            ("ngủ sau 1 giờ", Sys::Sleep, 60), ("tắt máy lúc 23:30", Sys::ShutDown, 565),
            ("shut down at 11:30 pm", Sys::ShutDown, 565), ("restart at 12:05 am", Sys::Restart, 600),
        ] {
            let plan = PowerPlan { what, at: NOW + minutes * 60 };
            assert_eq!(search(q, &[], NOW).first(), Some(&Found::Power(plan)), "{q}");
        }
        for q in ["shutdown", "sleep", "restart 1 hour", "shutdown in 0 min", "shutdown in -1 min",
            "sleep at 25:00", "shutdown at 11:60", "sleep in 5 min.exe", "restart in 2 hours please", "lock in 1 min"] {
            assert_eq!(power_command(q, &test_clock(), NOW), None, "{q}");
        }
    }

    fn search(q: &str, uses: &[Use], now: Unix) -> Vec<Found> {
        find(q, &Source { apps: &apps(), repos: &[], pinned: &[], hidden: &[], uses, plugins: &[], now, clock: test_clock() })
    }

    fn first(q: &str) -> String {
        match search(q, &[], NOW).remove(0) {
            Found::App(id) => apps().into_iter().find(|a| a.id == id).unwrap().name,
            other => format!("{other:?}"),
        }
    }

    fn find1(q: &str) -> Found {
        search(q, &[], NOW).remove(0)
    }

    #[test]
    fn vietnamese_without_marks_and_with_unikey_on() {
        for (q, name) in [
            ("cai dat", "Cài đặt"),
            ("CÀI ĐẶT", "Cài đặt"),
            ("bao cao", "Báo cáo thuế"),
            ("dícord", "Discord"),
            ("tẻminal", "Terminal"),
            ("đocker", "Docker Desktop"),
            ("ưord", "Word"),
            ("vsc", "Visual Studio Code"),
            ("dckr", "Docker Desktop"),
            ("studio", "Visual Studio Code"),
        ] {
            assert_eq!(first(q), name, "{q}");
        }
        assert_eq!(bare("Đồ Ắn cafe\u{301}"), "do an cafe");
        assert!(typed("fócu").contains(&"focus".to_string()));
        // Người gõ VNI: số đứng sau nguyên âm biến thành dấu.
        assert!(typed("notepàd").contains(&"notepad2".to_string()));
        assert!(typed("đơn vị").contains(&"d9o7n vi5".to_string()));
        assert!(typed("discord").is_empty());
    }

    #[test]
    fn commands_are_read_with_and_without_marks() {
        for q in ["hẹn giờ 10", "hen gio 10 phut", "timer 10", "tỉme 10"] {
            assert_eq!(find1(q), Found::Timer(10), "{q}");
        }
        for q in ["tắt nhạc sau 30 phút", "dừng nhạc sau 30", "stop music in 30 minutes", "sleep timer 30"] {
            assert_eq!(find1(q), Found::MusicTimer(30), "{q}");
        }
        assert_eq!(find1("tập trung"), Found::Focus(25));
        assert_eq!(find1("fócu 40"), Found::Focus(40));
        assert_eq!(find1("5173"), Found::Port(5173));
        assert_eq!(find1("localhost:3000"), Found::Port(3000));
        assert!(!matches!(find1("99999"), Found::Port(_)));
        for q in ["hẹn giờ 0", "hẹn giờ 1000", "hẹn giờ", "timer mười"] {
            assert!(!matches!(find1(q), Found::Timer(_)), "{q}");
        }
    }

    #[test]
    fn decimal_point() {
        for (q, expected) in [("5,000 * 2", "10,000"), ("5.000 * 2", "10"),
                              ("1,5 * 2", "3"), ("10% of 1,234.50", "123.45")] {
            assert_eq!(calc(q, '.').as_deref(), Some(expected), "{q}");
        }
        assert_eq!(calc("1,23,456 + 1", '.'), None);
    }

    #[test]
    fn sums() {
        for (q, v) in [
            ("18% của 240", "43,2"),
            ("1.500 * 2", "3.000"),
            ("(2+3)x4", "20"),
            ("10/3", "3,3333"),
            ("0.1+0.2", "0,3"),
            ("0.125*8", "1"),
            ("7:2", "3,5"),
            ("-5+2", "-3"),
            ("1.234.567,5 + 0", "1.234.567,5"),
            ("2 - 2", "0"),
        ] {
            assert_eq!(calc(q, ',').as_deref(), Some(v), "{q}");
        }
        for q in ["5/0", "0/0", "2+", "42", "-42", "((1+2)", "1..2+1", "1,2,3+1", "18%", "", "24/12/2026a"] {
            assert_eq!(calc(q, ','), None, "{q}");
        }
        assert_eq!(calc(&format!("{}1", "(".repeat(5_000)), ','), None);
    }

    fn file(name: &str) -> FileHit {
        FileHit { path: name.into(), name: name.into(), folder: String::new(), kind: FileKind::Other, used: None }
    }

    #[test]
    fn files_never_move_existing_rows_and_web_stays_last() {
        let mut found: Vec<Found> = (0..5).map(|i| Found::App(i.to_string())).collect();
        found.push(Found::Web("a".into()));
        let before = found.clone();
        add_files(&mut found, (0..4).map(|i| file(&i.to_string())).collect());
        assert_eq!(found[..5], before[..5]);
        assert_eq!(found[5], Found::File(file("0")));
        assert_eq!(found[6], Found::Web("a".into()));
        assert_eq!(found.len(), 7);
    }

    #[test]
    fn often_used_wins_a_tie_and_fades() {
        let used = |days: Unix| vec![Use { id: trace("windows-terminal-preview"), count: 9, last: NOW - days * DAY }];
        let id = |uses: &[Use]| match search("terminal", uses, NOW).remove(0) {
            Found::App(id) => id,
            other => panic!("{other:?}"),
        };
        assert_eq!(id(&used(0)), "windows-terminal-preview");
        assert_eq!(id(&used(60)), "terminal");
    }

    #[test]
    fn remembers_the_most_useful_two_hundred() {
        let mut uses = Vec::new();
        for i in 0..250 {
            remember(&mut uses, "hay-dung", NOW + i);
            remember(&mut uses, &format!("app-{i}"), NOW + i);
        }
        assert_eq!(uses.len(), 200);
        assert_eq!(uses.iter().find(|u| u.id == trace("hay-dung")).unwrap().count, 250);
        assert!(uses.iter().any(|u| u.id == trace("app-249")));
    }

    #[test]
    fn empty_has_nothing_and_unknown_still_offers_the_web() {
        assert!(search("  ", &[], NOW).is_empty());
        assert_eq!(search("zzzz", &[], NOW), vec![Found::Web("zzzz".into())]);
        assert_eq!(find1("âm lượng"), Found::Setting(Setting::Sound));
        assert_eq!(find1("wifi"), Found::Setting(Setting::Wifi));
        for q in ["dọn máy","don may","dọn ổ đĩa","don o dia","file rác","file rac"] {
            assert_eq!(find1(q),Found::Widget("cleanup"));
        }
        for q in ["sắp xếp", "sap xep", "dọn downloads", "don downloads", "dọn màn hình nền", "don man hinh nen"] {
            assert_eq!(find1(q), Found::Widget("file_sort"), "{q}");
        }
        assert_eq!(find1("doi don vi"), Found::Widget("unit_converter"));
        assert_eq!(find1("lịch"), Found::Widget("calendar"));
    }

    #[test]
    fn three_hundred_apps_under_5_ms() {
        let apps: Vec<_> = (0..300).map(|i| app(&format!("Ứng dụng số {i} của máy"))).collect();
        let repos: Vec<_> = (0..40)
            .map(|i| Repo { path: i.to_string(), name: format!("du-an-{i}"), branch: String::new(), dirty: 0, ahead: 0, used: 0 })
            .collect();
        let start = std::time::Instant::now();
        for _ in 0..50 {
            find("ứng dụng số 7", &Source { apps: &apps, repos: &repos, pinned: &[], hidden: &[], uses: &[], plugins: &[], now: NOW, clock: test_clock() });
        }
        // Bản debug chậm hơn bản chạy thật khoảng 20 lần.
        let limit = if cfg!(debug_assertions) { 5_000 } else { 250 };
        println!("{:?} cho 50 lần", start.elapsed());
        assert!(start.elapsed().as_millis() < limit, "{:?} cho 50 lần", start.elapsed());
    }

    #[test]
    fn engine_prefix_uses_custom_or_builtin_and_keeps_default() {
        let mut c = crate::config::StartConfig::default();
        c.search_engines.push("vd Ví dụ https://example.org/?q={}".into());
        assert_eq!(c.web_target("!vd bánh mì"), ("https://example.org/?q={}", "bánh mì"));
        assert_eq!(c.web_target("!k a").0, "https://kagi.com/search?q={}");
        assert_eq!(c.web_target("bánh mì"), (c.web_search.as_str(), "bánh mì"));
        assert_eq!(c.web_target("!xxx a").1, "!xxx a");
        assert!(crate::config::engine("x X file:///{}").is_none());
    }

    #[test]
    fn web_address_is_escaped() {
        assert_eq!(web_url("https://x.test/?q={}", "a b&c đ"), "https://x.test/?q=a%20b%26c%20%C4%91");
    }

    #[test]
    fn events_and_todos_appear_first_without_shadowing_apps_or_commands() {
        match find1("họp nhóm t6 14h") {
            Found::Event(w) => {
                assert_eq!(w.title, "họp nhóm");
                assert!(!w.all_day);
            }
            other => panic!("phải ra Event ở dòng đầu: {other:?}"),
        }
        assert_eq!(find1("việc mua sữa"), Found::Todo("mua sữa".into()));
        assert_eq!(find1("viec gửi báo cáo"), Found::Todo("gửi báo cáo".into()));
        assert_eq!(find1("nhớ gọi mẹ"), Found::Todo("gọi mẹ".into()));
        assert_eq!(find1("todo review PR"), Found::Todo("review PR".into()));
        assert!(!matches!(find1("word 2016"), Found::Event(_)));
        assert!(!matches!(find1("hẹn giờ 10"), Found::Event(_)));
        assert!(!matches!(find1("localhost:3000"), Found::Event(_)));
    }

    #[test]
    fn windows_10_search_keeps_original_page_indices() {
        let src = Source { apps: &[], repos: &[], pinned: &[], hidden: &[], uses: &[], plugins: &[], now: NOW, clock: test_clock() };
        let includes = |query, build, id: &str| {
            find_for_build(query, &src, '.', Some(build)).iter().any(|hit|
                matches!(hit, Found::WindowsPage(i) if windows_pages::get(*i).is_some_and(|p| p.id == id)))
        };
        assert!(!includes("energy recommendations", 19045, "win:energy"));
        assert!(includes("energy recommendations", 26100, "win:energy"));
        assert!(!includes("cameras", 19045, "win:camera"));
        assert!(includes("camera privacy", 19045, "win:privacy-cam"));
        assert!(includes("services", 19045, "win:services"));
    }

    #[test]
    fn windows_pages_and_tools_match_vi_en_telex_and_cap_at_four() {
        let page_ids = |q: &str| -> Vec<&'static str> {
            search(q, &[], NOW)
                .into_iter()
                .filter_map(|f| match f {
                    Found::WindowsPage(i) => windows_pages::get(i).map(|p| p.id),
                    _ => None,
                })
                .collect()
        };
        for q in ["màn hình", "man hinh", "display"] {
            assert!(page_ids(q).contains(&"win:display"), "{q}: {:?}", page_ids(q));
        }
        assert_eq!(page_ids("display").first().copied(), Some("win:display"));
        for q in ["dịch vụ", "dich vu", "services", "sẻvices"] {
            assert_eq!(page_ids(q).first().copied(), Some("win:services"), "{q}: {:?}", page_ids(q));
        }
        // Công cụ đã có trong Start thì chỉ hiện app đó; tìm bằng tên tiếng Việt vẫn ra.
        let with_services = |q: &str| {
            let apps = [apps(), vec![app("Services")]].concat();
            find(q, &Source { apps: &apps, repos: &[], pinned: &[], hidden: &[], uses: &[], plugins: &[], now: NOW, clock: test_clock() })
        };
        let is_tool = |f: &Found| matches!(f, Found::WindowsPage(i) if windows_pages::get(*i).is_some_and(|p| p.id == "win:services"));
        assert_eq!(with_services("services")[0], Found::App("services".into()));
        assert!(!with_services("services").iter().any(is_tool));
        assert!(with_services("dịch vụ").iter().any(is_tool));

        // Tối đa bốn dòng trang cài đặt/công cụ Windows.
        assert!(page_ids("windows").len() <= 4);

        // App và dự án đứng trên trang cài đặt Windows khi điểm ngang nhau.
        let mut apps = apps();
        apps.push(app("Display"));
        let repos = vec![Repo {
            path: r"e:\services".into(),
            name: "Services".into(),
            branch: "main".into(),
            dirty: 0,
            ahead: 0,
            used: 0,
        }];
        let src = Source { apps: &apps, repos: &repos, pinned: &[], hidden: &[], uses: &[], plugins: &[], now: NOW, clock: test_clock() };
        assert_eq!(find("display", &src)[0], Found::App("display".into()));
        assert_eq!(find("services", &src)[0], Found::Repo(r"e:\services".into()));
    }

    #[test]
    fn hidden_apps_are_excluded_from_search() {
        let hidden = vec!["discord".to_string()];
        let src = Source { apps: &apps(), repos: &[], pinned: &[], hidden: &hidden, uses: &[], plugins: &[], now: NOW, clock: test_clock() };
        let res = find("discord", &src);
        assert!(!res.contains(&Found::App("discord".into())), "app ẩn không được xuất hiện khi tìm: {res:?}");
    }
}
