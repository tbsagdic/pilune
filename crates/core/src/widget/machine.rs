//! Tiện ích về máy: mạng, độ trễ, ổ đĩa, thùng rác, pin, pin thiết bị, máy chạy được, thời gian dùng máy, nút nhanh.

use std::collections::{HashMap, HashSet, VecDeque};

use serde::{Deserialize, Serialize};

use super::time::{date_of, day_number, weekday_of};
use super::{Bit, Block, Button, Chart, Face, Glyph, Hero, Line, Mark, Tile, Tone, Track};
use crate::app::{App, Open};
use crate::data::{Clock, DeviceKind, Ms, Pic, Unix};
use crate::fmt;
use crate::msg::{Action, Card, Effect, Place, Sys};
use crate::pill::FEEDBACK_MS;
use crate::settings;

/// Số mẫu tốc độ mạng giữ lại cho biểu đồ 60 giây (mỗi nhịp 2 giây).
pub const NET_HISTORY: usize = 30;
/// Số mẫu đường nhỏ của mạng trên thanh.
const NET_CHIP_SAMPLES: usize = 12;
/// Số lần ping giữ lại.
pub const PING_HISTORY: usize = 20;
const CONFIRM_MS: Ms = 3_000;
/// Lâu hơn mức này không có tin thì máy vừa ngủ dậy, không cộng vào thời gian dùng máy.
const SLEPT_MS: Ms = 90_000;
const USAGE_DAYS: usize = 8;

const KB: f64 = 1_024.0;
const MB: f64 = 1_048_576.0;
const GB: f64 = 1_073_741_824.0;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetSample {
    /// Tốc độ tải xuống và tải lên (byte/giây).
    pub down: u64,
    pub up: u64,
    /// Tổng dung lượng đã nhận và đã gửi từ lúc bật máy (byte).
    pub rx_total: u64,
    pub tx_total: u64,
    /// Tên bộ nối mạng đang có kết nối. Trống khi ngoại tuyến.
    pub adapter: String,
    pub ip: Option<String>,
    pub gateway: Option<String>,
    pub dns: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublicIp {
    pub ip: String,
    pub isp: String,
    pub city: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PublicIpState {
    #[default]
    Idle,
    Loading,
    Ready(PublicIp),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drive {
    /// Ví dụ `"C:"`.
    pub letter: String,
    /// Nhãn ổ đĩa, có thể trống.
    pub label: String,
    pub free: u64,
    pub total: u64,
    /// Ổ cài Windows.
    pub system: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DiskActivity {
    pub read_bps: u64,
    pub write_bps: u64,
    /// Phần trăm bận, 0 tới 100.
    pub busy: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BinInfo {
    pub snapshot: std::sync::Arc<Vec<Vec<u8>>>,
    pub items: u64,
    pub bytes: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BatteryDetail {
    pub present: bool,
    pub percent: u8,
    pub charging: bool,
    pub plugged: bool,
    /// Số phút còn lại theo Windows ước tính.
    pub remaining_mins: Option<u32>,
    /// Công suất (mW): dương là đang vào, âm là đang ra.
    pub rate_mw: Option<i32>,
    /// Năng lượng đang có (mWh).
    pub capacity_mwh: Option<u32>,
    /// Dung lượng khi đầy hiện tại (mWh).
    pub full_mwh: Option<u32>,
    /// Dung lượng thiết kế (mWh).
    pub design_mwh: Option<u32>,
    /// Số lần sạc.
    pub cycles: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum BatteryLevel {
    Empty,
    Low,
    Medium,
    High,
    Full,
}

impl BatteryLevel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Empty => crate::t!("Cạn", "Empty"),
            Self::Low => crate::t!("Thấp", "Low"),
            Self::Medium => crate::t!("Vừa", "Medium"),
            Self::High => crate::t!("Cao", "High"),
            Self::Full => crate::t!("Đầy", "Full"),
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::Medium => crate::t!("Vừa", "Mid"),
            _ => self.label(),
        }
    }

    pub fn fill(self) -> f32 {
        match self {
            Self::Empty => 0.08,
            Self::Low => 0.25,
            Self::Medium => 0.5,
            Self::High => 0.75,
            Self::Full => 1.0,
        }
    }

    pub fn is_low(self) -> bool {
        matches!(self, Self::Empty | Self::Low)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceBattery {
    pub id: String,
    pub name: String,
    pub kind: DeviceKind,
    /// `None` là thiết bị không báo pin, hoặc đang ngủ nên chưa hỏi được.
    pub percent: Option<u8>,
    pub level: Option<BatteryLevel>,
    pub charging: bool,
}

impl DeviceBattery {
    pub fn has_reading(&self) -> bool {
        self.percent.is_some() || self.level.is_some()
    }

    pub fn is_low(&self) -> bool {
        match (self.percent, self.level) {
            (Some(p), _) => p < 20,
            (None, Some(l)) => l.is_low(),
            (None, None) => false,
        }
    }

    fn sort_rank(&self) -> u8 {
        if let Some(p) = self.percent {
            return p;
        }
        match self.level {
            Some(BatteryLevel::Empty) => 5,
            Some(BatteryLevel::Low) => 20,
            Some(BatteryLevel::Medium) => 50,
            Some(BatteryLevel::High) => 75,
            Some(BatteryLevel::Full) => 100,
            None => u8::MAX,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AboutInfo {
    pub uptime_secs: u64,
    pub windows_name: String,
    pub windows_build: String,
}

#[derive(Default)]
pub struct State {
    editing_limit: Option<String>,
    limit_prompt: Option<(String, String, i64)>,
    charge_told: bool,
    pub speed: speed::State,
    pub net: Option<NetSample>,
    pub down_history: VecDeque<u64>,
    pub up_history: VecDeque<u64>,
    pub public_ip: PublicIpState,

    pub ping_history: VecDeque<Option<u32>>,

    pub drives: Vec<Drive>,
    pub disk_activity: Option<DiskActivity>,
    /// Busiest fixed disk on the bar (`Part::Disk`), 0..=100.
    pub disk_busy: Option<u8>,

    pub bin: Option<BinInfo>,
    pub bin_confirm_until: Option<Ms>,
    pub bin_emptying: bool,

    pub battery: Option<BatteryDetail>,
    pub bt_batteries: Option<Vec<DeviceBattery>>,
    /// Chuột và bàn phím nối qua đầu thu USB.
    pub receiver_batteries: Option<Vec<DeviceBattery>>,
    pub about: Option<AboutInfo>,

    /// App đang ở trước và mốc đã cộng tới cho `thoi_gian_may`.
    pub(crate) tracked: Option<(String, Ms)>,
    /// Ngày đang chọn trong thẻ `thoi_gian_may` (`None` là hôm nay).
    pub(crate) usage_picked: Option<i64>,
    /// Icon nạp thêm từ danh sách app đã cài khi thẻ `thoi_gian_may` đang mở.
    pub(crate) usage_icons: HashMap<String, Pic>,
    usage_asked: HashSet<String>,
}

/// Thời gian dùng máy trong một ngày. Chỉ lưu tên app, số giây và 24 giờ, không lưu tiêu đề cửa sổ.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UsageDay {
    /// Số ngày từ 1/1/1970 theo giờ địa phương.
    pub day: i64,
    /// Nhiều nhất đứng trước.
    pub apps: Vec<(String, u32)>,
    /// Số giây dùng máy trong từng giờ (0..24).
    pub hours: [u32; 24],
}

/// Phần lưu qua các lần chạy.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub limits: std::collections::BTreeMap<String, limits::Limit>,
    /// Remind to unplug at this battery level. 0 is off.
    pub charge_at: u8,
    /// Newest first.
    pub speeds: Vec<speed::Reading>,
    /// Tám ngày gần nhất, cũ nhất trước.
    pub usage: Vec<UsageDay>,
}

/// Số liệu từ `platform`.
#[derive(Clone, Debug)]
pub enum Data {
    Net(NetSample),
    PublicIp(Result<PublicIp, String>),
    Speed(speed::News),
    Ping(Option<u32>),
    Drives(Vec<Drive>),
    DiskActivity(Option<DiskActivity>),
    DiskBusy(u8),
    Bin(BinInfo),
    Battery(BatteryDetail),
    BtBatteries(Vec<DeviceBattery>),
    ReceiverBatteries(Vec<DeviceBattery>),
    DeviceInfo(String),
    About(AboutInfo),
}

/// Việc người dùng làm trong thẻ.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Do {
    CopyDeviceInfo,
    LookupPublicIp,
    OpenBin,
    EmptyBin,
    ShowDesktop,
    TouchKeyboard,
    OpenDownloads,
    /// Chạy lệnh riêng thứ mấy trong `config.nut_nhanh`.
    Run(usize),
    /// Trỏ hoặc bấm vào cột của một ngày (theo `day_number`) trong thẻ `thoi_gian_may`.
    PickUsageDay(i64),
    EditLimit(String),
    SetLimit(String, u32),
    Extend(String, i64, bool),
    ChargeAt(u8),
    /// Start the speed test, or stop it.
    Speed,
}

/// Việc `platform` phải làm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    DeviceInfo,
    PublicIp,
    Speed(bool),
    OpenBin,
    EmptyBin(std::sync::Arc<Vec<Vec<u8>>>),
    ShowDesktop,
    TouchKeyboard,
    OpenDownloads,
    Run(String),
}

/// `None` là tiện ích này không thuộc file này.
pub fn face(app: &App, id: &str) -> Option<Face> {
    match id {
        "network" => Some(traffic_face(app)),
        "ping" => Some(ping_face(app)),
        "cleanup" => {
            let chip = app.widgets.machine.drives.iter().find(|d| d.system).map_or_else(
                || Bit::Text("…".into(), Tone::Muted),
                |d| Bit::Text(
                    crate::tf!("{} còn {}", "{}: {} left", d.letter.trim_end_matches(':'), fmt::bytes(d.free)),
                    if d.free < d.total / 10 { Tone::Warn } else { Tone::Plain },
                ),
            );
            Some(Face { chip: vec![chip], card: vec![] })
        }
        "disks" => Some(disks_face(app)),
        "recycle_bin" => Some(bin_face(app)),
        "battery" => Some(battery_face(app)),
        "device_batteries" => Some(device_batteries_face(app)),
        "uptime" => Some(uptime_face(app)),
        "screen_time" => Some(screen_time_face(app)),
        "quick_commands" => Some(quick_actions_face(app)),
        "touch_keyboard" => Some(Face { chip: vec![], card: vec![Block::Buttons(vec![
            Button::new(crate::t!("Bàn phím ảo", "On-screen keyboard"), Action::Widget(super::Do::Machine(Do::TouchKeyboard))),
        ])] }),
        _ => None,
    }
}

pub(crate) fn event(app: &mut App, _now: Ms, data: Data, fx: &mut Vec<Effect>) {
    let st = &mut app.widgets.machine;
    match data {
        Data::DeviceInfo(text) => {
            if !text.is_empty() { fx.push(Effect::Copy(text)); }
        }
        Data::Net(sample) => {
            push_capped(&mut st.down_history, sample.down, NET_HISTORY);
            push_capped(&mut st.up_history, sample.up, NET_HISTORY);
            st.net = Some(sample);
        }
        Data::PublicIp(res) => {
            st.public_ip = match res {
                Ok(ip) => PublicIpState::Ready(ip),
                Err(why) => PublicIpState::Failed(why),
            };
        }
        Data::Speed(news) => speed::news(app, news),
        Data::Ping(ms) => {
            push_capped(&mut st.ping_history, ms, PING_HISTORY);
        }
        Data::Drives(drives) => {
            st.drives = drives;
        }
        Data::DiskActivity(act) => {
            if is_open(app, "disks") {
                app.widgets.machine.disk_activity = act;
            }
        }
        Data::DiskBusy(v) => {
            st.disk_busy = Some(v);
        }
        Data::Bin(info) => {
            if st.bin.as_ref() != Some(&info) {
                st.bin_confirm_until = None;
            }
            st.bin = Some(info);
            st.bin_emptying = false;
        }
        Data::Battery(detail) => {
            st.battery = Some(detail);
        }
        Data::BtBatteries(list) => {
            st.bt_batteries = Some(list);
        }
        Data::ReceiverBatteries(list) => {
            st.receiver_batteries = Some(list);
        }
        Data::About(info) => {
            st.about = Some(info);
        }
    }
}

pub(crate) fn act(app: &mut App, now: Ms, what: Do, fx: &mut Vec<Effect>) {
    match what {
        Do::CopyDeviceInfo => fx.push(Effect::Widget(super::Ask::Machine(Ask::DeviceInfo))),
        Do::LookupPublicIp => {
            if app.widgets.machine.public_ip == PublicIpState::Loading {
                return;
            }
            app.widgets.machine.public_ip = PublicIpState::Loading;
            fx.push(Effect::Widget(super::Ask::Machine(Ask::PublicIp)));
        }
        Do::OpenBin => {
            app.set_open(None, fx);
            fx.push(Effect::Widget(super::Ask::Machine(Ask::OpenBin)));
        }
        Do::EmptyBin => {
            let st = &mut app.widgets.machine;
            if st.bin_emptying || st.bin.as_ref().is_none_or(|b| b.items == 0) {
                return;
            }
            if st.bin_confirm_until.is_some_and(|until| now < until) {
                st.bin_confirm_until = None;
                st.bin_emptying = true;
                fx.push(Effect::Widget(super::Ask::Machine(Ask::EmptyBin(st.bin.as_ref().unwrap().snapshot.clone()))));
            } else {
                st.bin_confirm_until = Some(now.saturating_add(CONFIRM_MS));
            }
        }
        Do::Run(i) => {
            let Some((_, line)) = app.config.quick_commands.commands().nth(i) else { return };
            let path = app.coding.project.as_ref().map(|p| p.repo.path.as_str());
            if line.contains("{project}") && path.is_none() {
                app.state.pill.show_said(now, crate::t!("Chưa có dự án nào đang mở", "No open projects").into(), FEEDBACK_MS);
                return;
            }
            // Người dùng tự bọc `"{project}"` hay không thì đường dẫn cũng chỉ có một cặp nháy.
            let quoted = format!("\"{}\"", path.unwrap_or_default());
            let line = line.replace("\"{project}\"", "{project}").replace("{project}", &quoted);
            app.set_open(None, fx);
            fx.push(Effect::Widget(super::Ask::Machine(Ask::Run(line))));
        }
        Do::ShowDesktop => {
            app.set_open(None, fx);
            fx.push(Effect::Widget(super::Ask::Machine(Ask::ShowDesktop)));
        }
        Do::TouchKeyboard => {
            app.set_open(None, fx);
            fx.push(Effect::Widget(super::Ask::Machine(Ask::TouchKeyboard)));
        }
        Do::OpenDownloads => {
            app.set_open(None, fx);
            fx.push(Effect::Widget(super::Ask::Machine(Ask::OpenDownloads)));
        }
        Do::EditLimit(name) => app.widgets.machine.editing_limit = Some(name),
        Do::SetLimit(name, minutes) => limits::set(app, name, minutes),
        Do::Extend(name, day, skip) => limits::extend(app, name, day, skip),
        Do::ChargeAt(level) => {
            app.saved.widgets.machine.charge_at = level.min(100);
            fx.push(Effect::Save(Box::new(app.saved.clone())));
        }
        Do::Speed => speed::toggle(app, fx),
        Do::PickUsageDay(day) => {
            app.widgets.machine.editing_limit = None;
            let today = usage_today_num(app);
            app.widgets.machine.usage_picked = (day != today && day >= today - 6 && day <= today).then_some(day);
        }
    }
}

/// Cộng thời gian dùng app từ lần trước. Gọi trước khi xử lý mỗi tin, như `App::code_count`. Có gì mới thì đặt
/// `app.unsaved`, phần ghi ra file dùng chung với thời gian code.
pub(crate) fn count(app: &mut App, now: Ms) {
    if app.widgets.machine.bin_confirm_until.is_some_and(|until| now >= until) {
        app.widgets.machine.bin_confirm_until = None;
    }
    let Some((name, since)) = &mut app.widgets.machine.tracked else {
        return;
    };
    let spent = now.saturating_sub(*since);
    if spent < 1_000 {
        return;
    }
    *since += spent / 1_000 * 1_000;
    if spent > SLEPT_MS || app.clock.year == 0 {
        return;
    }
    let name = name.clone();
    let secs = (spent / 1_000) as u32;
    let day = day_number(app.clock.year, app.clock.month, app.clock.day);
    let hour = usize::from(app.clock.hour.min(23));
    let days = &mut app.saved.widgets.machine.usage;
    if days.last().is_none_or(|d| d.day < day) {
        days.push(UsageDay { day, apps: Vec::new(), hours: [0; 24] });
        let extra = days.len().saturating_sub(USAGE_DAYS);
        days.drain(..extra);
    }
    let Some(today) = days.iter_mut().find(|d| d.day == day) else {
        return;
    };
    let used = match today.apps.iter_mut().find(|a| a.0 == name) {
        Some(a) => {
            a.1 = a.1.saturating_add(secs);
            a.1
        }
        None => {
            today.apps.push((name.clone(), secs));
            secs
        }
    };
    today.apps.sort_by_key(|a| std::cmp::Reverse(a.1));
    today.hours[hour] = today.hours[hour].saturating_add(secs);
    app.unsaved = true;
    limits::check(app, &name, day, used, now);
}

pub mod charge;
pub mod limits;
pub mod speed;

/// Nhận icon đã nạp từ `catalog` cho các app đang hiện trong thẻ `thoi_gian_may`.
pub(crate) fn on_icons(app: &mut App, list: &[(String, Pic)]) {
    if !is_open(app, "screen_time") {
        return;
    }
    let st = &mut app.widgets.machine;
    for (id, pic) in list {
        if st.usage_asked.contains(id) {
            st.usage_icons.insert(id.clone(), pic.clone());
        }
    }
}

/// Cập nhật app đang theo dõi và dọn trạng thái tạm khi thẻ đóng. Gọi trong `widgets_after`.
pub(crate) fn after(app: &mut App, fx: &mut Vec<Effect>) {
    let active = active_app(app);
    if app.widgets.machine.tracked.as_ref().map(|t| &t.0) != active.as_ref() {
        app.widgets.machine.tracked = active.map(|name| (name, app.now));
    }
    if !is_open(app, "recycle_bin") {
        app.widgets.machine.bin_confirm_until = None;
    }
    if !is_open(app, "disks") {
        app.widgets.machine.disk_activity = None;
    }
    let disk_on_bar = app.side_of("machine").is_some()
        && app.bar_parts("machine").iter().any(|(p, on)| *on && *p == settings::Part::Disk);
    if !disk_on_bar {
        app.widgets.machine.disk_busy = None;
    }
    if !is_open(app, "screen_time") {
        app.widgets.machine.editing_limit = None;
        app.widgets.machine.usage_picked = None;
        app.widgets.machine.usage_icons.clear();
        app.widgets.machine.usage_asked.clear();
    } else {
        request_usage_icons(app, fx);
    }
}

fn request_usage_icons(app: &mut App, fx: &mut Vec<Effect>) {
    let picked = usage_picked_num(app);
    let Some(day) = app.saved.widgets.machine.usage.iter().find(|d| d.day == picked) else {
        return;
    };
    let mut missing = Vec::new();
    for (name, _) in day.apps.iter().take(5) {
        if find_bar_app_icon(app, name).is_some() {
            continue;
        }
        let Some(id) = find_installed_id(app, name) else {
            continue;
        };
        if app.start.icons.contains_key(id) || app.widgets.machine.usage_icons.contains_key(id) {
            continue;
        }
        let id = id.to_string();
        if app.widgets.machine.usage_asked.insert(id.clone()) {
            missing.push(id);
        }
    }
    if !missing.is_empty() {
        fx.push(Effect::LoadIcons(missing));
    }
}

/// Mốc tiếp theo cần dựng lại, ví dụ hết 3 giây chờ bấm lần hai.
pub(crate) fn wake(app: &App, now: Ms) -> Option<Ms> {
    app.widgets.machine.bin_confirm_until.filter(|&until| until > now)
}

fn is_open(app: &App, id: &str) -> bool {
    matches!(app.open, Some(Open { place: Place::Card(Card::Widget(open)), .. }) if open == id)
}

fn active_app(app: &App) -> Option<String> {
    if app.away || app.idle || app.clock.year == 0 || !app.config.screen_time.enabled {
        return None;
    }
    let entry = app.apps.iter().find(|a| a.windows.iter().any(|w| w.active))?;
    (!entry.name.is_empty()).then(|| entry.name.clone())
}

fn push_capped<T>(buf: &mut VecDeque<T>, item: T, cap: usize) {
    if buf.len() == cap {
        buf.pop_front();
    }
    buf.push_back(item);
}

// ---- Mạng ----

fn traffic_face(app: &App) -> Face {
    let st = &app.widgets.machine;
    let Some(net) = &st.net else {
        return Face {
            chip: vec![Bit::Text("↓ 0 B/s".into(), Tone::Muted)],
            card: vec![Block::Note(crate::t!("Đang đọc thông tin mạng…", "Reading network info…").into())],
        };
    };

    let mut chip = vec![Bit::Text(format!("↓ {}", fmt_rate(net.down)), Tone::Plain)];
    if !st.down_history.is_empty() {
        chip.push(Bit::Line(normalize_tail(&st.down_history, NET_CHIP_SAMPLES), Tone::Plain));
    }

    let mut card = Vec::new();
    if st.down_history.len() >= 2 {
        card.push(Block::Lines(vec![Line::new(crate::t!("↓ Tải xuống", "↓ Download"), fmt_rate(net.down))]));
        card.push(Block::Chart(Chart {
            points: normalize_all(&st.down_history),
            bars: false,
            labels: Vec::new(),
            picked: None,
            actions: None,
        }));
        card.push(Block::Lines(vec![Line::new(crate::t!("↑ Tải lên", "↑ Upload"), fmt_rate(net.up))]));
        card.push(Block::Chart(Chart {
            points: normalize_all(&st.up_history),
            bars: false,
            labels: Vec::new(),
            picked: None,
            actions: None,
        }));
    } else {
        card.push(Block::Tiles(vec![
            Tile::new(format!("↓ {}", fmt_rate(net.down)), crate::t!("Tải xuống", "Download")),
            Tile::new(format!("↑ {}", fmt_rate(net.up)), crate::t!("Tải lên", "Upload")),
        ]));
    }

    card.push(Block::Tiles(vec![
        Tile::new(fmt::bytes(net.rx_total), crate::t!("Đã nhận từ lúc bật", "Received since boot")),
        Tile::new(fmt::bytes(net.tx_total), crate::t!("Đã gửi từ lúc bật", "Sent since boot")),
    ]));

    let mut lines = Vec::new();
    if !net.adapter.is_empty() {
        lines.push(Line::new(crate::t!("Bộ nối mạng", "Adapter"), net.adapter.clone()));
    }
    if let Some(ip) = &net.ip {
        lines.push(Line::new(crate::t!("IP trong mạng", "Local IP"), ip.clone()));
    }
    if let Some(gw) = &net.gateway {
        lines.push(Line::new("Router", gw.clone()));
    }
    if !net.dns.is_empty() {
        lines.push(Line::new("DNS", net.dns.join(", ")));
    }
    if !lines.is_empty() {
        card.push(Block::Lines(lines));
    } else {
        card.push(Block::Note(crate::t!("Máy chưa nối mạng.", "Offline").into()));
    }

    match &st.public_ip {
        PublicIpState::Idle => {}
        PublicIpState::Loading => card.push(Block::Note(crate::t!("Đang xem địa chỉ ngoài…", "Checking public IP…").into())),
        PublicIpState::Ready(pub_ip) => {
            card.push(Block::Section(crate::t!("Địa chỉ ngoài", "Public address").into()));
            let mut pub_lines = vec![Line::new(crate::t!("IP ngoài", "Public IP"), pub_ip.ip.clone()).action(Action::Copy(pub_ip.ip.clone()))];
            if !pub_ip.isp.is_empty() {
                pub_lines.push(Line::new(crate::t!("Nhà mạng", "ISP"), pub_ip.isp.clone()));
            }
            if !pub_ip.city.is_empty() {
                pub_lines.push(Line::new(crate::t!("Thành phố", "City"), pub_ip.city.clone()));
            }
            card.push(Block::Lines(pub_lines));
        }
        PublicIpState::Failed(why) => card.push(Block::Note(why.clone())),
    }

    let mut btns = Vec::new();
    if let Some(ip) = &net.ip {
        btns.push(Button::new(crate::t!("Chép IP", "Copy IP"), Action::Copy(ip.clone())));
    }
    let lookup_label = match st.public_ip {
        PublicIpState::Loading => crate::t!("Đang xem…", "Checking…"),
        PublicIpState::Ready(_) => crate::t!("Làm mới IP ngoài", "Refresh public IP"),
        _ => crate::t!("Xem địa chỉ ngoài", "Check public IP"),
    };
    btns.push(Button::new(lookup_label, Action::Widget(super::Do::Machine(Do::LookupPublicIp))));
    card.push(Block::Buttons(btns));
    speed::section(app, &mut card);

    Face { chip, card }
}

// ---- Độ trễ (Ping) ----

fn ping_tone(ms: Option<u32>) -> Tone {
    match ms {
        None => Tone::Bad,
        Some(v) if v <= 40 => Tone::Good,
        Some(v) if v <= 90 => Tone::Plain,
        Some(v) if v <= 150 => Tone::Warn,
        Some(_) => Tone::Bad,
    }
}

fn ping_bars(ms: Option<u32>) -> u8 {
    match ms {
        None => 0,
        Some(v) if v <= 40 => 4,
        Some(v) if v <= 90 => 3,
        Some(v) if v <= 150 => 2,
        Some(_) => 1,
    }
}

fn ping_face(app: &App) -> Face {
    let hist = &app.widgets.machine.ping_history;
    let Some(&latest) = hist.back() else {
        return Face {
            chip: vec![Bit::Text("…".into(), Tone::Muted)],
            card: vec![Block::Note(crate::t!("Đang đo độ trễ tới 1.1.1.1…", "Pinging 1.1.1.1…").into())],
        };
    };

    let chip = match latest {
        Some(ms) => vec![Bit::Text(format!("{ms} ms"), ping_tone(Some(ms)))],
        None => vec![Bit::Text(crate::t!("mất mạng", "offline").into(), Tone::Bad)],
    };

    let hero = match latest {
        Some(ms) => Hero::new(ms.to_string(), crate::t!("phản hồi từ 1.1.1.1", "reply from 1.1.1.1")).unit("ms").mark(Mark::Bars(ping_bars(Some(ms)))),
        None => Hero::new(crate::t!("Không trả lời", "No reply"), crate::t!("1.1.1.1 không phản hồi", "No reply from 1.1.1.1")).mark(Mark::Bars(0)),
    };
    let mut card = vec![Block::Hero(hero)];

    let valid: Vec<u32> = hist.iter().copied().flatten().collect();
    if hist.len() >= 2 {
        let peak = valid.iter().copied().max().unwrap_or(1).max(1) as f32;
        let points = hist.iter().map(|s| s.map_or(0.0, |v| (v as f32 / peak).clamp(0.05, 1.0))).collect();
        card.push(Block::Chart(Chart { points, bars: false, labels: Vec::new(), picked: None, actions: None }));
    }

    if !valid.is_empty() {
        let mut sorted = valid.clone();
        sorted.sort_unstable();
        let min = sorted[0];
        let max = sorted[sorted.len() - 1];
        let median = if sorted.len() % 2 == 1 {
            sorted[sorted.len() / 2]
        } else {
            (sorted[sorted.len() / 2 - 1] + sorted[sorted.len() / 2]) / 2
        };
        let jitter = if valid.len() >= 2 {
            let sum: u64 = valid.windows(2).map(|w| u64::from(w[0].abs_diff(w[1]))).sum();
            (sum as f64 / (valid.len() - 1) as f64).round() as u32
        } else {
            0
        };
        card.push(Block::Tiles(vec![
            Tile::new(format!("{min} ms"), crate::t!("Nhanh nhất", "Fastest")),
            Tile::new(format!("{median} ms"), crate::t!("Thường gặp", "Typical")),
            Tile::new(format!("{max} ms"), crate::t!("Chậm nhất", "Slowest")),
            Tile::new(format!("{jitter} ms"), crate::t!("Dao động", "Jitter")),
        ]));
    }

    let lost = hist.len() - valid.len();
    let note = if lost > 0 {
        crate::tf!("{} lần đo gần nhất (mất {lost}), mỗi 20 giây", "Last {} samples ({lost} lost), every 20s" | "Last {} sample ({lost} lost), every 20s" if hist.len() == 1, hist.len())
    } else {
        crate::tf!("{} lần đo gần nhất, mỗi 20 giây", "Last {} samples, every 20s" | "Last {} sample, every 20s" if hist.len() == 1, hist.len())
    };
    card.push(Block::Note(note));

    Face { chip, card }
}

// ---- Ổ đĩa ----

fn disks_face(app: &App) -> Face {
    let st = &app.widgets.machine;
    if st.drives.is_empty() {
        return Face {
            chip: vec![Bit::Text("…".into(), Tone::Muted)],
            card: vec![Block::Note(crate::t!("Đang đọc danh sách ổ đĩa…", "Reading drives…").into())],
        };
    }

    let main = st.drives.iter().find(|d| d.system).unwrap_or(&st.drives[0]);
    let main_used = used_ratio(main.free, main.total);
    let chip = vec![
        Bit::Text(fmt::bytes(main.free), Tone::Plain),
        Bit::Text(crate::t!("trống", "free").into(), Tone::Muted),
        Bit::Meter(main_used),
    ];

    let lines = st
        .drives
        .iter()
        .map(|d| {
            let used = d.total.saturating_sub(d.free);
            let ratio = used_ratio(d.free, d.total);
            let pct = (ratio * 100.0).round() as u32;
            let title = if d.label.is_empty() { d.letter.clone() } else { format!("{} {}", d.letter, d.label) };
            let sub = crate::tf!("Đã dùng {} / {} ({pct}%)", "Used {} / {} ({pct}%)", fmt::bytes(used), fmt::bytes(d.total));
            Line::new(title, crate::tf!("còn {}", "{} free", fmt::bytes(d.free)))
                .under(sub)
                .track(Track::Under(ratio))
                .action(Action::FileOpen(format!("{}\\", d.letter)))
        })
        .collect();
    let mut card = vec![Block::Lines(lines)];

    if let Some(a) = st.disk_activity {
        card.push(Block::Tiles(vec![
            Tile::new(fmt_rate(a.read_bps), crate::t!("Đang đọc", "Reading", "disk")),
            Tile::new(fmt_rate(a.write_bps), crate::t!("Đang ghi", "Writing", "disk")),
            Tile::new(format!("{}%", fmt_decimal1(f64::from(a.busy.clamp(0.0, 100.0)))), crate::t!("Đang bận", "Busy")),
        ]));
    }

    card.push(Block::Buttons(vec![Button::new(crate::t!("Dọn máy", "Clean up PC"),crate::sweep::open())]));
    Face { chip, card }
}

fn used_ratio(free: u64, total: u64) -> f32 {
    if total == 0 {
        0.0
    } else {
        (total.saturating_sub(free) as f64 / total as f64).clamp(0.0, 1.0) as f32
    }
}

// ---- Thùng rác ----

fn bin_face(app: &App) -> Face {
    let st = &app.widgets.machine;
    let Some(info) = &st.bin else {
        return Face {
            chip: vec![Bit::Text("…".into(), Tone::Muted)],
            card: vec![Block::Note(crate::t!("Đang kiểm tra thùng rác…", "Checking recycle bin…").into())],
        };
    };

    let chip = vec![Bit::Number(info.items.to_string())];
    let hero = if info.items == 0 {
        Hero::new(crate::t!("Trống", "Empty"), crate::t!("Không có gì trong thùng rác", "Recycle bin is empty"))
    } else {
        Hero::new(info.items.to_string(), crate::tf!("mục · {}", "items · {}", fmt::bytes(info.bytes)))
    };

    let mut btns = vec![Button::new(crate::t!("Mở", "Open"), Action::Widget(super::Do::Machine(Do::OpenBin)))];
    if info.items > 0 {
        let confirming = st.bin_confirm_until.is_some_and(|until| app.now < until);
        let label = if st.bin_emptying {
            crate::t!("Đang dọn…", "Emptying…")
        } else if confirming {
            crate::t!("Bấm lại để dọn", "Press again to empty")
        } else {
            crate::t!("Dọn", "Empty", "action")
        };
        let mut btn = Button::new(label, Action::Widget(super::Do::Machine(Do::EmptyBin)));
        if confirming {
            btn = btn.main();
        }
        btns.push(btn);
    }

    Face { chip, card: vec![Block::Hero(hero), Block::Buttons(btns)] }
}

// ---- Pin ----

fn battery_face(app: &App) -> Face {
    let Some(b) = app.widgets.machine.battery else {
        if let Some(simple) = app.battery {
            let mut chip = vec![Bit::Number(format!("{}%", simple.percent))];
            if simple.charging {
                chip.push(Bit::Text(crate::t!("đang sạc", "charging").into(), Tone::Muted));
            }
            return Face { chip, card: vec![Block::Note(crate::t!("Đang đọc thông tin pin…", "Reading battery…").into())] };
        }
        return Face {
            chip: vec![Bit::Text("…".into(), Tone::Muted)],
            card: vec![Block::Note(crate::t!("Đang đọc thông tin pin…", "Reading battery…").into())],
        };
    };

    if !b.present {
        return Face {
            chip: vec![Bit::Text(crate::t!("không có", "none").into(), Tone::Muted)],
            card: vec![Block::Note(crate::t!("Máy này không có pin", "No battery").into())],
        };
    }

    let mut chip = vec![Bit::Number(format!("{}%", b.percent))];
    if let Some(mins) = b.remaining_mins.filter(|&m| m > 0) {
        chip.push(Bit::Text(fmt_hm_mins(mins), Tone::Muted));
    } else if b.charging {
        chip.push(Bit::Text(crate::t!("đang sạc", "charging").into(), Tone::Muted));
    } else if b.plugged && b.percent >= 99 {
        chip.push(Bit::Text(crate::t!("đã đầy", "full").into(), Tone::Muted));
    } else if b.plugged {
        chip.push(Bit::Text(crate::t!("đang cắm sạc", "plugged in").into(), Tone::Muted));
    }

    let note = match (b.charging, b.plugged, b.remaining_mins.filter(|&m| m > 0)) {
        (true, _, Some(m)) => crate::tf!("đang sạc · còn {} đầy", "charging · full in {}", fmt_hm_mins(m)),
        (true, _, None) => crate::t!("đang sạc", "charging").into(),
        (false, false, Some(m)) => crate::tf!("còn {}", "{} left", fmt_hm_mins(m)),
        (false, false, None) => crate::t!("đang dùng pin", "on battery").into(),
        (false, true, _) if b.percent >= 99 => crate::t!("đã đầy · đang cắm điện", "full · plugged in").into(),
        (false, true, _) => crate::t!("đang cắm điện", "plugged in").into(),
    };
    let ratio = (f32::from(b.percent) / 100.0).clamp(0.0, 1.0);
    let mut card = vec![Block::Hero(
        Hero::new(b.percent.to_string(), note).unit("%").mark(Mark::Ring(ratio, String::new())),
    )];

    let mut tiles = Vec::new();
    if let Some(mw) = b.rate_mw {
        let label = if mw > 0 {
            crate::t!("Đang vào", "Input", "watts")
        } else if mw < 0 {
            crate::t!("Đang ra", "Output")
        } else {
            crate::t!("Công suất", "Power", "watts")
        };
        tiles.push(Tile::new(format!("{} W", fmt_decimal1(f64::from(mw.unsigned_abs()) / 1_000.0)), label));
    }
    if let Some(mwh) = b.capacity_mwh {
        tiles.push(Tile::new(fmt_wh(mwh), crate::t!("Đang có", "Current")));
    }
    if let Some(mwh) = b.full_mwh {
        tiles.push(Tile::new(fmt_wh(mwh), crate::t!("Khi đầy", "Full")));
    }
    if !tiles.is_empty() {
        card.push(Block::Tiles(tiles));
    }

    let mut lines = Vec::new();
    if let (Some(full), Some(design)) = (b.full_mwh, b.design_mwh)
        && design > 0
    {
        let health = (f64::from(full) / f64::from(design)).clamp(0.0, 1.0) as f32;
        let pct = (f64::from(full) * 100.0 / f64::from(design)).round() as u32;
        lines.push(
            Line::new(crate::t!("Độ chai", "Wear"), crate::tf!("còn {pct}%", "{pct}% left"))
                .under(crate::tf!("{} / {} thiết kế", "{} / {} design", fmt_wh(full), fmt_wh(design)))
                .track(Track::Under(health)),
        );
    }
    if let Some(cycles) = b.cycles.filter(|&c| c > 0) {
        lines.push(Line::new(crate::t!("Số lần sạc", "Cycles"), crate::tf!("{cycles} lần", "{cycles} cycles" | "{cycles} cycle" if cycles == 1)));
    }
    if !lines.is_empty() {
        card.push(Block::Lines(lines));
    }
    card.extend(charge::choices(app));

    Face { chip, card }
}

// ---- Pin thiết bị ----

/// Only shared device identities can combine readings across sources, so two devices with one name stay apart.
pub fn device_batteries(app: &App) -> Vec<DeviceBattery> {
    let st = &app.widgets.machine;
    let mut list: Vec<DeviceBattery> = Vec::new();
    for d in st.bt_batteries.iter().flatten().chain(st.receiver_batteries.iter().flatten()) {
        let duplicate = list.iter_mut().find(|old| !d.id.is_empty() && d.id == old.id);
        if let Some(old) = duplicate {
            old.percent = old.percent.or(d.percent);
            old.level = if old.percent.is_some() { None } else { old.level.or(d.level) };
            old.charging |= d.charging;
            if old.kind == DeviceKind::Other { old.kind = d.kind; }
        } else {
            let mut copy = d.clone();
            if copy.percent.is_some() { copy.level = None; }
            list.push(copy);
        }
    }
    list.sort_by(|a, b| a.id.cmp(&b.id));
    list
}

fn device_batteries_face(app: &App) -> Face {
    let (bluetooth, receivers) = (&app.widgets.machine.bt_batteries, &app.widgets.machine.receiver_batteries);
    let devices = device_batteries(app);
    // Only a USB receiver stays silent because its device sleeps.
    let on_receiver = |d: &DeviceBattery| receivers.iter().flatten().any(|r| r.id == d.id)
        && !bluetooth.iter().flatten().any(|b| b.id == d.id);
    let mut list: Vec<_> = devices.iter().map(|d| {
        let unknown = if on_receiver(d) {
            crate::t!("đang ngủ", "asleep")
        } else {
            crate::t!("không báo pin", "no reading")
        };
        (d, unknown)
    }).collect();
    // Pin yếu nhất đứng trước, thiết bị chưa biết mức pin đứng cuối.
    list.sort_by_key(|(d, _)| (d.sort_rank(), d.name.to_lowercase()));

    let settings = Block::Buttons(vec![Button::new(crate::t!("Cài đặt Bluetooth", "Bluetooth settings"), Action::Sys(Sys::SettingsBluetooth))]);
    let copy = Block::Buttons(vec![Button::new(
        crate::t!("Chép thông tin thiết bị", "Copy device information"),
        Action::Widget(super::Do::Machine(Do::CopyDeviceInfo)),
    )]);
    let Some((first, unknown)) = list.first() else {
        let reading = bluetooth.is_none() || receivers.is_none();
        let (chip, note) = match reading {
            true => ("…", crate::t!("Đang đọc pin thiết bị…", "Reading batteries…")),
            false => (crate::t!("không có", "none"), crate::t!("Chưa có thiết bị nào báo pin.", "No devices reporting battery levels.")),
        };
        return Face { chip: vec![Bit::Text(chip.into(), Tone::Muted)], card: vec![Block::Note(note.into()), settings, copy] };
    };

    let level_tone = |lvl: BatteryLevel, charging: bool| match lvl {
        _ if charging => Tone::Good,
        BatteryLevel::Empty => Tone::Bad,
        BatteryLevel::Low => Tone::Warn,
        BatteryLevel::Medium | BatteryLevel::High | BatteryLevel::Full => Tone::Plain,
    };

    // Trên thanh chỉ có hai thiết bị yếu pin nhất, tên để trong thẻ: cụm rộng quá chỗ trống thì thanh ẩn cả cụm.
    let mut chip: Vec<Bit> = list
        .iter()
        .filter(|(d, _)| d.has_reading())
        .take(2)
        .flat_map(|(d, _)| {
            let value = match (d.percent, d.level) {
                (Some(p), _) => Bit::Number(format!("{p}%")),
                (None, Some(lvl)) => Bit::Text(lvl.label().into(), level_tone(lvl, d.charging)),
                (None, None) => unreachable!(),
            };
            [Bit::Glyph(Glyph::Icon(device_icon(d.kind))), value]
                .into_iter()
                .chain(d.charging.then_some(Bit::Glyph(CHARGING)))
        })
        .collect();
    if chip.is_empty() {
        chip = vec![Bit::Glyph(Glyph::Icon(device_icon(first.kind))), Bit::Text((*unknown).into(), Tone::Muted)];
    }

    let lines = list
        .iter()
        .map(|(d, unknown)| {
            let mark = Glyph::Icon(device_icon(d.kind));
            if let Some(percent) = d.percent {
                let tone = match percent {
                    _ if d.charging => Tone::Good,
                    0..=19 => Tone::Bad,
                    20..=30 => Tone::Warn,
                    _ => Tone::Plain,
                };
                return Line::new(&d.name, format!("{percent}%"))
                    .mark(mark)
                    .badge(d.charging.then_some(CHARGING))
                    .tone(tone)
                    .track(Track::Under((f32::from(percent) / 100.0).clamp(0.0, 1.0)));
            }
            if let Some(lvl) = d.level {
                return Line::new(&d.name, lvl.label())
                    .mark(mark)
                    .badge(d.charging.then_some(CHARGING))
                    .tone(level_tone(lvl, d.charging))
                    .track(Track::Under(lvl.fill()));
            }
            Line::new(&d.name, *unknown).mark(mark).tone(Tone::Muted)
        })
        .collect();

    let mut card = vec![Block::Lines(lines)];
    if devices.iter().any(|d| !d.has_reading() && on_receiver(d)) {
        card.push(Block::Note(crate::t!("Thiết bị đang ngủ chưa báo pin. Di chuột hoặc gõ vài phím là có số.", "Sleeping devices may need a mouse move or key press to report charge.").into()));
    } else if devices.iter().any(|d| !d.has_reading()) {
        card.push(Block::Note(crate::t!("Một số thiết bị không báo pin cho Windows.", "Some devices do not report battery levels to Windows.").into()));
    }
    card.push(settings);
    card.push(copy);
    Face { chip, card }
}

/// Thiết bị đang sạc.
const CHARGING: Glyph = Glyph::Icon("f-flash");

pub fn device_icon(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Speaker => "f-speaker-2",
        DeviceKind::Headphones => "f-headphones",
        DeviceKind::Laptop => "f-laptop",
        DeviceKind::Monitor => "f-desktop",
        DeviceKind::Mouse => "f-mouse",
        DeviceKind::Keyboard => "f-keyboard",
        DeviceKind::Phone => "f-phone",
        DeviceKind::Gamepad => "f-gamepad",
        DeviceKind::Other => "f-bluetooth",
    }
}

// ---- Máy chạy được ----

fn uptime_face(app: &App) -> Face {
    let Some(info) = &app.widgets.machine.about else {
        return Face {
            chip: vec![Bit::Text("…".into(), Tone::Muted)],
            card: vec![Block::Note(crate::t!("Đang đọc thời gian hoạt động…", "Reading uptime…").into())],
        };
    };

    let up = fmt_uptime(info.uptime_secs);
    let mut lines = Vec::new();
    if app.clock.year > 0 {
        let boot = app.unix().saturating_sub(info.uptime_secs as Unix);
        lines.push(Line::new(crate::t!("Bật lúc", "Started at"), fmt_started_at(&app.clock, boot, &app.config.clock)));
    }
    if !info.windows_name.is_empty() || !info.windows_build.is_empty() {
        let win = match (info.windows_name.is_empty(), info.windows_build.is_empty()) {
            (false, false) => crate::tf!("{}, bản {}", "{}, build {}", info.windows_name, info.windows_build),
            (false, true) => info.windows_name.clone(),
            (true, false) => crate::tf!("Windows, bản {}", "Windows, build {}", info.windows_build),
            (true, true) => String::new(),
        };
        if !win.is_empty() {
            lines.push(Line::new("Windows", win));
        }
    }

    Face {
        chip: vec![Bit::Text(up.clone(), Tone::Plain)],
        card: vec![Block::Hero(Hero::new(up, crate::t!("từ lúc bật máy", "since startup"))), Block::Lines(lines)],
    }
}

// ---- Thời gian dùng máy ----

fn usage_today_num(app: &App) -> i64 {
    if app.clock.year > 0 {
        day_number(app.clock.year, app.clock.month, app.clock.day)
    } else {
        app.saved.widgets.machine.usage.last().map_or(0, |d| d.day)
    }
}

fn usage_picked_num(app: &App) -> i64 {
    let today = usage_today_num(app);
    app.widgets
        .machine
        .usage_picked
        .filter(|&d| d >= today - 6 && d <= today)
        .unwrap_or(today)
}

fn usage_day_title(day: i64) -> String {
    let (_, m, d) = date_of(day);
    let w = match weekday_of(day) {
        0 => crate::t!("Thứ Hai", "Mon"),
        1 => crate::t!("Thứ Ba", "Tue"),
        2 => crate::t!("Thứ Tư", "Wed"),
        3 => crate::t!("Thứ Năm", "Thu"),
        4 => crate::t!("Thứ Sáu", "Fri"),
        5 => crate::t!("Thứ Bảy", "Sat"),
        _ => crate::t!("Chủ nhật", "Sun"),
    };
    crate::t!(format!("{w}, {d} tháng {m}"), crate::fmt::with_weekday(w, &crate::fmt::month_day(m, d)))
}

fn find_bar_app_icon(app: &App, name: &str) -> Option<Pic> {
    app.apps
        .iter()
        .find(|a| a.name == name)
        .or_else(|| app.apps.iter().find(|a| a.name.eq_ignore_ascii_case(name)))
        .and_then(|a| a.icon.clone())
}

fn find_installed_id<'a>(app: &'a App, name: &str) -> Option<&'a str> {
    app.start
        .apps
        .iter()
        .find(|a| a.name == name)
        .or_else(|| app.start.apps.iter().find(|a| a.name.eq_ignore_ascii_case(name)))
        .map(|a| a.id.as_str())
}

fn usage_app_icon(app: &App, name: &str) -> Option<Pic> {
    if let Some(icon) = find_bar_app_icon(app, name) {
        return Some(icon);
    }
    let id = find_installed_id(app, name)?;
    app.start.icons.get(id).or_else(|| app.widgets.machine.usage_icons.get(id)).cloned()
}

fn screen_time_face(app: &App) -> Face {
    let days = crate::config::WeekStart::Monday.names();
    let usage = &app.saved.widgets.machine.usage;
    let today_num = usage_today_num(app);
    let today = usage.iter().find(|d| d.day == today_num);
    let today_secs: u32 = today.map_or(0, |d| d.apps.iter().map(|a| a.1).sum());
    let chip_text = fmt_hm_secs(today_secs);

    let picked_day = usage_picked_num(app);
    let is_today = picked_day == today_num;
    let picked_idx = (picked_day - (today_num - 6)).clamp(0, 6) as usize;
    let selected = usage.iter().find(|d| d.day == picked_day);
    let selected_secs: u32 = selected.map_or(0, |d| d.apps.iter().map(|a| a.1).sum());
    let hero_note = if is_today { crate::t!("hôm nay", "today").into() } else { usage_day_title(picked_day) };

    let mut card = vec![Block::Hero(Hero::new(fmt_hm_secs(selected_secs), hero_note))];

    let week_days: Vec<(i64, u8, u32)> = (0..7)
        .map(|i| {
            let back = 6 - i as i64;
            let day = today_num - back;
            let secs = usage.iter().find(|d| d.day == day).map_or(0, |d| d.apps.iter().map(|a| a.1).sum());
            let wd = if app.clock.year > 0 {
                (i64::from(app.clock.weekday) - back).rem_euclid(7) as u8
            } else {
                weekday_of(day)
            };
            (day, wd, secs)
        })
        .collect();
    let week_max = week_days.iter().map(|(_, _, s)| *s).max().unwrap_or(0).max(1) as f32;
    let week_actions = week_days
        .iter()
        .map(|&(day, _, _)| Action::Widget(super::Do::Machine(Do::PickUsageDay(day))))
        .collect();
    card.push(Block::Section(crate::t!("Bảy ngày gần nhất", "Last seven days").into()));
    card.push(Block::Chart(Chart {
        points: week_days.iter().map(|(_, _, s)| (*s as f32 / week_max).clamp(0.0, 1.0)).collect(),
        bars: true,
        labels: week_days.iter().map(|(_, wd, _)| days[usize::from(*wd % 7)].into()).collect(),
        picked: Some(picked_idx),
        actions: Some(week_actions),
    }));

    card.push(Block::Section(if is_today { crate::t!("Nhiều nhất hôm nay", "Most used today").into() } else { crate::t!("Nhiều nhất", "Most used").into() }));
    // Ngày nào cũng chừa đủ chỗ cho ngày nhiều app nhất, để thẻ không cao thấp khi lướt qua các cột.
    let rows = usage.iter().filter(|d| d.day > today_num - 7).map(|d| d.apps.len().min(5)).max().unwrap_or(0).max(1);
    let apps = selected.map_or(&[][..], |d| &d.apps);
    let top_max = apps.first().map_or(1, |a| a.1.max(1)) as f32;
    let mut lines: Vec<Line> = apps
        .iter()
        .take(5)
        .map(|(name, secs)| {
            let mut line = Line::new(name, fmt_hm_secs(*secs)).track(Track::Side((*secs as f32 / top_max).clamp(0.0, 1.0)));
            if app.config.screen_time.enabled {
                line = line.action(limits::action(Do::EditLimit(name.clone())));
                if let Some(limit) = app.saved.widgets.machine.limits.get(name) {
                    let mins = limit.minutes_on(picked_day);
                    if mins > 0 {
                        line.value = format!("{} / {}", line.value, fmt_hm_mins(mins));
                        line.track = Track::Under((*secs as f32 / (mins * 60) as f32).min(1.));
                    } else {
                        line.sub = limits::skip_label().into();
                    }
                }
            }
            if let Some(icon) = usage_app_icon(app, name) {
                line = line.mark(Glyph::Pic(icon));
            }
            line
        })
        .collect();
    if lines.is_empty() {
        let why = match (app.config.screen_time.enabled, is_today) {
            (false, _) => crate::t!("Đang tắt đếm, bật lại ở Cài đặt, Ứng dụng", "Enable tracking in Settings, Apps"),
            (true, true) => crate::t!("Chưa ghi nhận gì hôm nay", "No activity yet today"),
            (true, false) => crate::t!("Không có dữ liệu ngày này", "No data for this day"),
        };
        lines.push(Line::new(why, "").tone(Tone::Muted));
    }
    lines.resize_with(rows, || Line::new("", ""));
    card.push(Block::Lines(lines));

    if !apps.is_empty() && app.config.screen_time.enabled {
        limits::editor(app, &mut card);
    }
    let hours = selected.map_or([0; 24], |d| d.hours);
    let hour_max = hours.iter().copied().max().unwrap_or(0).max(60) as f32;
    card.push(Block::Section(crate::t!("Theo từng giờ", "By hour").into()));
    card.push(Block::Chart(Chart {
        points: hours.iter().map(|&s| (s as f32 / hour_max).clamp(0.0, 1.0)).collect(),
        bars: true,
        labels: ["0h", "6h", "12h", "18h", "24h"].map(String::from).into(),
        picked: None,
        actions: None,
    }));

    Face { chip: vec![Bit::Text(chip_text, Tone::Plain)], card }
}

// ---- Nút nhanh ----

fn quick_actions_face(app: &App) -> Face {
    let run = |i| Action::Widget(super::Do::Machine(Do::Run(i)));
    let own: Vec<_> = app.config.quick_commands.commands().enumerate().map(|(i, (name, _))| Button::new(name, run(i))).collect();
    let mut face = Face {
        chip: Vec::new(),
        card: vec![Block::Buttons(vec![
            Button::new(crate::t!("Chụp màn hình", "Screenshot"), Action::Sys(Sys::Screenshot)),
            Button::new(crate::t!("Nhắc lời", "Teleprompter"), Action::Prompt),
            Button::new(crate::t!("Hiện desktop", "Show desktop"), Action::Widget(super::Do::Machine(Do::ShowDesktop))),
            Button::new(crate::t!("Bàn phím ảo", "On-screen keyboard"), Action::Widget(super::Do::Machine(Do::TouchKeyboard))),
            Button::new(crate::t!("Khoá máy", "Lock PC"), Action::Sys(Sys::Lock)),
            Button::new(crate::t!("Trình quản lý tác vụ", "Task manager"), Action::Sys(Sys::TaskManager)),
            Button::new(crate::t!("Tải về", "Downloads"), Action::Widget(super::Do::Machine(Do::OpenDownloads))),
            Button::new(crate::t!("Cài đặt Windows", "Windows settings"), Action::Sys(Sys::Settings)),
            Button::new(crate::t!("Cài đặt Pilune", "Pilune settings"), Action::Settings(settings::Do::Open(settings::Tab::Hello))),
        ])],
    };
    if !own.is_empty() {
        face.card.extend([Block::Section(crate::t!("Lệnh riêng", "Custom commands").into()), Block::Buttons(own)]);
    }
    face
}

// ---- Định dạng ----

fn fmt_decimal1(v: f64) -> String {
    format!("{v:.1}").replace('.', crate::lang::decimal())
}

fn fmt_rate(bps: u64) -> String {
    let b = bps as f64;
    if b >= GB {
        format!("{} GB/s", fmt_decimal1(b / GB))
    } else if b >= MB {
        format!("{} MB/s", fmt_decimal1(b / MB))
    } else if b >= KB {
        format!("{} KB/s", fmt_decimal1(b / KB))
    } else {
        format!("{bps} B/s")
    }
}

fn fmt_wh(mwh: u32) -> String {
    format!("{} Wh", fmt_decimal1(f64::from(mwh) / 1_000.0))
}

pub(crate) fn fmt_hm_mins(mins: u32) -> String {
    let h = mins / 60;
    let m = mins % 60;
    match (h, m) {
        (0, m) => crate::tf!("{m} phút", "{m} min"),
        (h, 0) => crate::tf!("{h} giờ", "{h} hr"),
        (h, m) => crate::tf!("{h} giờ {m} phút", "{h} hr {m} min"),
    }
}

fn fmt_hm_secs(secs: u32) -> String {
    if secs == 0 {
        return crate::t!("0 phút", "0 min").into();
    }
    let mins = (secs / 60).max(1);
    fmt_hm_mins(mins)
}

fn fmt_uptime(secs: u64) -> String {
    let mins = secs / 60;
    let days = mins / 1_440;
    let hours = (mins % 1_440) / 60;
    let rem_mins = mins % 60;
    if days > 0 {
        if hours > 0 { crate::tf!("{days} ngày {hours} giờ", "{days}d {hours}h") } else { crate::tf!("{days} ngày", "{days}d") }
    } else if hours > 0 {
        if rem_mins > 0 { crate::tf!("{hours} giờ {rem_mins} phút", "{hours}h {rem_mins}m") } else { crate::tf!("{hours} giờ", "{hours}h") }
    } else {
        crate::tf!("{rem_mins} phút", "{rem_mins} min")
    }
}

fn fmt_started_at(now: &Clock, boot: Unix, cfg: &crate::config::ClockConfig) -> String {
    const MINUTE: i64 = 60;
    const HOUR: i64 = 3_600;
    const DAY: i64 = 86_400;
    let now_sec_in_day = i64::from(now.hour) * HOUR + i64::from(now.minute) * MINUTE + now.unix.rem_euclid(MINUTE);
    let midnight = now.unix.saturating_sub(now_sec_in_day);
    let rel = boot.saturating_sub(midnight);
    let day_diff = rel.div_euclid(DAY);
    let sec = rel.rem_euclid(DAY);
    let time = cfg.hm((sec / HOUR) as u8, (sec % HOUR / MINUTE) as u8);
    if day_diff == 0 {
        crate::tf!("{time} hôm nay", "{time} today")
    } else if day_diff == -1 {
        crate::tf!("{time} hôm qua", "{time} yesterday")
    } else {
        let day = day_number(now.year, now.month, now.day) + day_diff;
        let (_, m, d) = date_of(day);
        let weekday = fmt::weekday(weekday_of(day));
        crate::t!(format!("{time} {weekday}, {d}/{m}"), format!("{time} {}", fmt::with_weekday(weekday, &fmt::month_day(m, d))))
    }
}

fn normalize_all(buf: &VecDeque<u64>) -> Vec<f32> {
    let max = buf.iter().copied().max().unwrap_or(0).max(1) as f64;
    buf.iter().map(|&v| (v as f64 / max).clamp(0.0, 1.0) as f32).collect()
}

fn normalize_tail(buf: &VecDeque<u64>, n: usize) -> Vec<f32> {
    let skip = buf.len().saturating_sub(n);
    let max = buf.iter().skip(skip).copied().max().unwrap_or(0).max(1) as f64;
    let mut out: Vec<f32> = buf.iter().skip(skip).map(|&v| (v as f64 / max).clamp(0.0, 1.0) as f32).collect();
    if out.len() == 1 {
        out.push(out[0]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::data::{AppEntry, AppWindow, Clock, Saved};
    use crate::msg::{Action, Card, Event, Msg, Place, Sys};
    use crate::settings;
    use crate::widget::{self, Bit, Block, Mark, Tone, Track};

    const GB_U: u64 = 1 << 30;
    const MB_U: u64 = 1 << 20;

    fn clock(day: u8, hour: u8, minute: u8) -> Clock {
        let unix = 1_797_800_000 + i64::from(day) * 86_400 + i64::from(hour) * 3_600 + i64::from(minute) * 60;
        Clock { unix, year: 2026, month: 12, day, weekday: (day + 6) % 7, hour, minute }
    }

    fn app_with_bar(ids: &[&str]) -> App {
        let mut cfg = Config::default();
        cfg.bar.right = ids.iter().map(|s| (*s).into()).collect();
        let mut app = App::new(cfg, Saved::default());
        app.on(0, Msg::Event(Event::Clock(clock(24, 10, 1))));
        app
    }

    fn using(id: &str, name: &str, title: &str) -> Event {
        let window = AppWindow {
            id: 1,
            title: title.into(),
            monitor: 0,
            minimized: false,
            active: true,
            attention: false,
            used: 1,
        };
        Event::Apps(vec![AppEntry { id: id.into(), name: name.into(), icon: None, windows: vec![window] }])
    }

    #[test]
    fn all_nine_machine_widgets_return_faces() {
        let app = app_with_bar(&[]);
        for id in ["network", "ping", "disks", "recycle_bin", "battery", "device_batteries", "uptime", "screen_time", "quick_commands"] {
            assert!(face(&app, id).is_some(), "thiếu mặt của {id}");
        }
        assert!(face(&app, "progress").is_none());
    }

    #[test]
    fn traffic_chip_history_copy_ip_and_public_ip_lookup() {
        let mut app = app_with_bar(&["network"]);
        for i in 1..=35u64 {
            app.on(
                i * 2_000,
                Msg::Event(Event::Widget(widget::Data::Machine(Data::Net(NetSample {
                    down: i * 100_000,
                    up: i * 20_000,
                    rx_total: 38 * GB_U / 10,
                    tx_total: 640 * MB_U,
                    adapter: "Wi-Fi 6E".into(),
                    ip: Some("192.168.1.24".into()),
                    gateway: Some("192.168.1.1".into()),
                    dns: vec!["1.1.1.1".into(), "8.8.8.8".into()],
                })))),
            );
        }
        assert_eq!(app.widgets.machine.down_history.len(), NET_HISTORY);
        let f = face(&app, "network").unwrap();
        assert!(f.chip.iter().any(|b| matches!(b, Bit::Text(s, _) if s.starts_with('↓') && s.contains(','))));
        assert!(f.chip.iter().any(|b| matches!(b, Bit::Line(pts, _) if pts.len() == 12)));
        assert!(f.card.iter().any(|b| matches!(b, Block::Chart(c) if !c.bars && c.points.len() == NET_HISTORY)));
        let has_copy_ip = f.card.iter().any(|b| {
            matches!(b, Block::Buttons(btns) if btns.iter().any(|btn| btn.action == Action::Copy("192.168.1.24".into())))
        });
        assert!(has_copy_ip, "thiếu nút chép IP trong thẻ mạng");

        let fx = app.on(80_000, Msg::Do(0, Action::Widget(widget::Do::Machine(Do::LookupPublicIp))));
        assert!(fx.contains(&Effect::Widget(widget::Ask::Machine(Ask::PublicIp))));
        assert_eq!(app.widgets.machine.public_ip, PublicIpState::Loading);

        app.on(
            81_000,
            Msg::Event(Event::Widget(widget::Data::Machine(Data::PublicIp(Ok(PublicIp {
                ip: "203.0.113.7".into(),
                isp: "VNPT".into(),
                city: "Hà Nội".into(),
            }))))),
        );
        let f = face(&app, "network").unwrap();
        let text_dump = format!("{:?}", f.card);
        assert!(text_dump.contains("203.0.113.7"));
        assert!(text_dump.contains("VNPT"));
        assert!(text_dump.contains("Hà Nội"));
    }

    #[test]
    fn ping_tone_bars_and_statistics() {
        let mut app = app_with_bar(&["ping"]);
        for (i, sample) in [Some(22), Some(25), Some(40), None, Some(24)].into_iter().enumerate() {
            app.on((i as Ms + 1) * 20_000, Msg::Event(Event::Widget(widget::Data::Machine(Data::Ping(sample)))));
        }
        let f = face(&app, "ping").unwrap();
        assert!(f.chip.iter().any(|b| matches!(b, Bit::Text(s, Tone::Good) if s == "24 ms")));
        assert!(f.card.iter().any(|b| matches!(b, Block::Hero(h) if h.value == "24" && h.unit == "ms" && matches!(h.mark, Mark::Bars(4)))));
        let tiles = f.card.iter().find_map(|b| match b {
            Block::Tiles(t) => Some(t),
            _ => None,
        });
        let vals: Vec<&str> = tiles.unwrap().iter().map(|t| t.value.as_str()).collect();
        assert_eq!(vals[0], "22 ms");
        assert_eq!(vals[2], "40 ms");
        assert!(vals[1] == "24 ms" || vals[1] == "25 ms", "trung vị bất thường: {:?}", vals);

        app.on(120_000, Msg::Event(Event::Widget(widget::Data::Machine(Data::Ping(Some(180))))));
        let f = face(&app, "ping").unwrap();
        assert!(f.chip.iter().any(|b| matches!(b, Bit::Text(s, Tone::Bad) if s == "180 ms")));
        assert!(f.card.iter().any(|b| matches!(b, Block::Hero(h) if matches!(h.mark, Mark::Bars(1)))));

        app.on(140_000, Msg::Event(Event::Widget(widget::Data::Machine(Data::Ping(None)))));
        let f = face(&app, "ping").unwrap();
        assert!(f.chip.iter().any(|b| matches!(b, Bit::Text(_, Tone::Bad))));
        assert!(f.card.iter().any(|b| matches!(b, Block::Hero(h) if matches!(h.mark, Mark::Bars(0)))));
    }

    #[test]
    fn disks_chip_system_drive_and_activity_only_when_open() {
        let mut app = app_with_bar(&["disks"]);
        app.on(
            1_000,
            Msg::Event(Event::Widget(widget::Data::Machine(Data::Drives(vec![
                Drive { letter: "D:".into(), label: "Dữ liệu".into(), free: 500 * GB_U, total: 1000 * GB_U, system: false },
                Drive { letter: "C:".into(), label: "Windows".into(), free: 212 * GB_U, total: 476 * GB_U, system: true },
            ])))),
        );
        let f = face(&app, "disks").unwrap();
        assert!(f.chip.iter().any(|b| matches!(b, Bit::Text(s, _) if s.contains("212,0 GB"))));
        assert!(f.chip.iter().any(|b| matches!(b, Bit::Meter(v) if (*v - (476.0 - 212.0) / 476.0).abs() < 0.02)));
        assert!(!f.card.iter().any(|b| matches!(b, Block::Tiles(_))), "chưa có số đo đọc/ghi thì không hiện");

        let lines = f.card.iter().find_map(|b| match b {
            Block::Lines(l) => Some(l),
            _ => None,
        });
        let lines = lines.unwrap();
        assert_eq!(lines.len(), 2);
        assert!(lines.iter().all(|l| matches!(l.track, Track::Under(_))));
        assert!(lines.iter().any(|l| l.action == Some(Action::FileOpen("C:\\".into()))));

        app.on(2_000, Msg::Do(0, Action::Open(Place::Card(Card::Widget("disks")))));
        app.on(
            3_000,
            Msg::Event(Event::Widget(widget::Data::Machine(Data::DiskActivity(Some(DiskActivity {
                read_bps: 34 * MB_U / 10,
                write_bps: 12 * MB_U / 10,
                busy: 6.5,
            }))))),
        );
        let f = face(&app, "disks").unwrap();
        let tiles = f.card.iter().find_map(|b| match b {
            Block::Tiles(t) => Some(t),
            _ => None,
        });
        assert_eq!(tiles.unwrap().len(), 3);
        assert_eq!(tiles.unwrap()[2].value, "6,5%");

        app.on(4_000, Msg::Do(0, Action::Dismiss));
        assert!(app.widgets.machine.disk_activity.is_none(), "đóng thẻ phải bỏ số đọc/ghi cũ");
    }

    #[test]
    fn bin_requires_two_presses_within_3_seconds() {
        let mut app = app_with_bar(&["recycle_bin"]);
        app.on(0, Msg::Do(0, Action::Open(Place::Card(Card::Widget("recycle_bin")))));
        app.on(100, Msg::Event(Event::Widget(widget::Data::Machine(Data::Bin(BinInfo { snapshot: std::sync::Arc::new(vec![vec![1]]), items: 23, bytes: 418 * MB_U })))));

        let f = face(&app, "recycle_bin").unwrap();
        assert!(f.chip.iter().any(|b| matches!(b, Bit::Number(s) if s == "23")));

        // Lần 1: chưa dọn, chỉ bật chờ xác nhận và hẹn wake 3 giây.
        let fx = app.on(1_000, Msg::Do(0, Action::Widget(widget::Do::Machine(Do::EmptyBin))));
        assert!(!fx.contains(&Effect::Widget(widget::Ask::Machine(Ask::EmptyBin(Default::default())))));
        assert_eq!(app.widgets.machine.bin_confirm_until, Some(4_000));
        assert!(fx.contains(&Effect::Wake(Some(4_000))));

        // Quá 3 giây: huỷ xác nhận.
        app.on(4_000, Msg::Event(Event::Wake));
        assert_eq!(app.widgets.machine.bin_confirm_until, None);

        // Lần 1 rồi đóng thẻ: cũng huỷ xác nhận.
        app.on(5_000, Msg::Do(0, Action::Widget(widget::Do::Machine(Do::EmptyBin))));
        assert!(app.widgets.machine.bin_confirm_until.is_some());
        app.on(5_500, Msg::Do(0, Action::Dismiss));
        assert_eq!(app.widgets.machine.bin_confirm_until, None);

        // Bấm 2 lần trong 3 giây: gửi Ask::EmptyBin.
        app.on(6_000, Msg::Do(0, Action::Open(Place::Card(Card::Widget("recycle_bin")))));
        app.on(6_100, Msg::Do(0, Action::Widget(widget::Do::Machine(Do::EmptyBin))));
        let fx = app.on(7_500, Msg::Do(0, Action::Widget(widget::Do::Machine(Do::EmptyBin))));
        assert!(fx.contains(&Effect::Widget(widget::Ask::Machine(Ask::EmptyBin(std::sync::Arc::new(vec![vec![1]]))))));
        assert_eq!(app.widgets.machine.bin_confirm_until, None);

        // Thùng trống: không gửi Ask::EmptyBin.
        app.on(8_000, Msg::Event(Event::Widget(widget::Data::Machine(Data::Bin(BinInfo { snapshot: Default::default(), items: 0, bytes: 0 })))));
        let fx = app.on(8_100, Msg::Do(0, Action::Widget(widget::Do::Machine(Do::EmptyBin))));
        assert!(!fx.contains(&Effect::Widget(widget::Ask::Machine(Ask::EmptyBin(Default::default())))));
    }

    #[test]
    fn system_battery_source_follows_hotplug() {
        let mut app = app_with_bar(&["battery"]);
        for present in [false, true, false] {
            let battery = present.then_some(crate::data::Battery { percent: 50, charging: false });
            app.on(1, Msg::Event(Event::Battery(battery)));
            assert_eq!(app.widgets.wanted.0.contains(&"battery"), present);
        }
    }

    #[test]
    fn battery_present_and_absent() {
        let mut app = app_with_bar(&["battery"]);
        app.on(
            1_000,
            Msg::Event(Event::Widget(widget::Data::Machine(Data::Battery(BatteryDetail {
                present: false,
                ..Default::default()
            })))),
        );
        let f = face(&app, "battery").unwrap();
        assert!(f.card.iter().any(|b| matches!(b, Block::Note(s) if s == "Máy này không có pin")));

        app.on(
            2_000,
            Msg::Event(Event::Widget(widget::Data::Machine(Data::Battery(BatteryDetail {
                present: true,
                percent: 84,
                charging: false,
                plugged: false,
                remaining_mins: Some(320),
                rate_mw: Some(-6_400),
                capacity_mwh: Some(46_200),
                full_mwh: Some(55_000),
                design_mwh: Some(61_000),
                cycles: Some(142),
            })))),
        );
        let f = face(&app, "battery").unwrap();
        assert!(f.chip.iter().any(|b| matches!(b, Bit::Number(s) if s == "84%")));
        assert!(f.chip.iter().any(|b| matches!(b, Bit::Text(s, _) if s.contains("5 giờ 20 phút"))));
        assert!(f.card.iter().any(|b| matches!(b, Block::Hero(h) if matches!(h.mark, Mark::Ring(_, _)))));
        let dump = format!("{:?}", f.card);
        assert!(dump.contains("6,4 W"));
        assert!(dump.contains("46,2 Wh"));
        assert!(dump.contains("55,0 Wh"));
        assert!(dump.contains("61,0 Wh"));
        assert!(dump.contains("90%"));
        assert!(dump.contains("142"));
    }

    fn device(name: &str, kind: DeviceKind, percent: Option<u8>) -> DeviceBattery {
        DeviceBattery { id: name.into(), name: name.into(), kind, percent, level: None, charging: false }
    }

    fn machine(app: &mut App, data: Data) {
        app.on(1_000, Msg::Event(Event::Widget(widget::Data::Machine(data))));
    }

    #[test]
    fn merge_batteries_keeps_distinct_ids_and_combines_missing_levels() {
        let mut app = app_with_bar(&["device_batteries"]);
        let a = device("A", DeviceKind::Mouse, None);
        machine(&mut app, Data::BtBatteries(vec![a.clone(), DeviceBattery { id: "B".into(), ..a.clone() }]));
        machine(&mut app, Data::ReceiverBatteries(vec![DeviceBattery {
            id: "A".into(), percent: Some(0), charging: true, ..a
        }]));
        let list = device_batteries(&app);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].percent, Some(0));
        assert!(list[0].charging);
        assert_eq!(list[1].percent, None);
    }

    #[test]
    fn device_info_is_available_even_without_battery_readings() {
        let mut app = app_with_bar(&["device_batteries"]);
        let action = Action::Widget(widget::Do::Machine(Do::CopyDeviceInfo));
        assert!(face(&app, "device_batteries").unwrap().card.iter().any(|block|
            matches!(block, Block::Buttons(buttons) if buttons.iter().any(|b| b.action == action))));
        assert!(app.on(1, Msg::Do(0, action)).contains(&Effect::Widget(widget::Ask::Machine(Ask::DeviceInfo))));
        let mut fx = vec![];
        event(&mut app, 2, Data::DeviceInfo(String::new()), &mut fx);
        assert!(fx.is_empty());
        event(&mut app, 3, Data::DeviceInfo("VID=046D".into()), &mut fx);
        assert_eq!(fx, [Effect::Copy("VID=046D".into())]);
    }

    #[test]
    fn device_batteries_put_the_two_lowest_on_the_bar_and_list_all() {
        let mut app = app_with_bar(&["device_batteries"]);
        machine(
            &mut app,
            Data::BtBatteries(vec![
                device("Loa", DeviceKind::Speaker, None),
                device("Tai nghe", DeviceKind::Headphones, Some(100)),
            ]),
        );
        machine(
            &mut app,
            Data::ReceiverBatteries(vec![
                device("Chuột", DeviceKind::Mouse, Some(55)),
                device("Bàn phím", DeviceKind::Keyboard, Some(27)),
            ]),
        );
        let f = face(&app, "device_batteries").unwrap();
        assert_eq!(
            f.chip,
            [
                Bit::Glyph(Glyph::Icon("f-keyboard")),
                Bit::Number("27%".into()),
                Bit::Glyph(Glyph::Icon("f-mouse")),
                Bit::Number("55%".into())
            ]
        );
        let lines = f.card.iter().find_map(|b| match b {
            Block::Lines(l) => Some(l),
            _ => None,
        });
        let titles: Vec<_> = lines.unwrap().iter().map(|l| l.title.as_str()).collect();
        assert_eq!(titles, ["Bàn phím", "Chuột", "Tai nghe", "Loa"]);
    }

    #[test]
    fn device_batteries_tell_reading_none_asleep_and_charging_apart() {
        let mut app = app_with_bar(&["device_batteries"]);
        machine(&mut app, Data::BtBatteries(vec![]));
        assert_eq!(face(&app, "device_batteries").unwrap().chip, [Bit::Text("…".into(), Tone::Muted)]);
        machine(&mut app, Data::ReceiverBatteries(vec![]));
        assert_eq!(face(&app, "device_batteries").unwrap().chip, [Bit::Text("không có".into(), Tone::Muted)]);

        machine(&mut app, Data::ReceiverBatteries(vec![DeviceBattery { id: "hid:1".into(), ..device("Chuột", DeviceKind::Mouse, None) }]));
        let f = face(&app, "device_batteries").unwrap();
        assert_eq!(f.chip, [Bit::Glyph(Glyph::Icon("f-mouse")), Bit::Text("đang ngủ".into(), Tone::Muted)]);
        assert!(format!("{:?}", f.card).contains("Di chuột hoặc gõ vài phím"));

        let charging = DeviceBattery { charging: true, ..device("Chuột", DeviceKind::Mouse, Some(9)) };
        machine(&mut app, Data::ReceiverBatteries(vec![charging]));
        let f = face(&app, "device_batteries").unwrap();
        assert_eq!(f.chip, [Bit::Glyph(Glyph::Icon("f-mouse")), Bit::Number("9%".into()), Bit::Glyph(CHARGING)]);
        assert!(matches!(&f.card[0], Block::Lines(l) if l[0].badge == Some(CHARGING) && l[0].tone == Tone::Good));
    }

    #[test]
    fn device_batteries_render_discrete_levels_without_fake_percent() {
        let mut app = app_with_bar(&["device_batteries"]);
        let xbox = DeviceBattery {
            id: "bt:xbox".into(),
            name: "Xbox Wireless Controller".into(),
            kind: DeviceKind::Gamepad,
            percent: None,
            level: Some(BatteryLevel::Low),
            charging: false,
        };
        let pro = DeviceBattery {
            id: "bt:pro".into(),
            name: "Pro Controller".into(),
            kind: DeviceKind::Gamepad,
            percent: None,
            level: Some(BatteryLevel::Medium),
            charging: true,
        };
        machine(&mut app, Data::BtBatteries(vec![pro, xbox.clone()]));
        machine(&mut app, Data::ReceiverBatteries(vec![]));

        let f = face(&app, "device_batteries").unwrap();
        assert_eq!(
            f.chip,
            [
                Bit::Glyph(Glyph::Icon("f-gamepad")),
                Bit::Text("Thấp".into(), Tone::Warn),
                Bit::Glyph(Glyph::Icon("f-gamepad")),
                Bit::Text("Vừa".into(), Tone::Good),
                Bit::Glyph(CHARGING),
            ]
        );
        let Block::Lines(lines) = &f.card[0] else { panic!("expected lines") };
        assert_eq!(lines[0].title, "Xbox Wireless Controller");
        assert_eq!(lines[0].value, "Thấp");
        assert_eq!(lines[0].tone, Tone::Warn);
        assert_eq!(lines[1].title, "Pro Controller");
        assert_eq!(lines[1].value, "Vừa");
        assert_eq!(lines[1].badge, Some(CHARGING));
        assert!(!format!("{:?}", f.card).contains("không báo pin"));

        // An exact percentage overrides a discrete level when two sources share the same container ID.
        machine(&mut app, Data::BtBatteries(vec![
            DeviceBattery { percent: Some(80), ..xbox.clone() },
            xbox.clone(),
        ]));
        let merged = device_batteries(&app);
        assert_eq!(merged.len(), 1);
        assert_eq!((merged[0].percent, merged[0].level), (Some(80), None));

        // Two distinct gamepads with the same display name stay separate rows.
        machine(&mut app, Data::BtBatteries(vec![
            DeviceBattery { id: "11111111-0000-0000-0000-000000000001".into(), name: "DualSense".into(), kind: DeviceKind::Gamepad, percent: Some(85), level: None, charging: false },
            DeviceBattery { id: "pad:usb-2".into(), name: "DualSense".into(), kind: DeviceKind::Gamepad, percent: Some(45), level: None, charging: true },
        ]));
        let two = device_batteries(&app);
        assert_eq!(two.len(), 2);
    }

    #[test]
    fn uptime_formats_vietnamese_and_hides_machine_name() {
        let mut app = app_with_bar(&["uptime"]);
        app.on(
            1_000,
            Msg::Event(Event::Widget(widget::Data::Machine(Data::About(AboutInfo {
                uptime_secs: 3 * 86_400 + 4 * 3_600 + 12 * 60,
                windows_name: "Windows 11 Pro".into(),
                windows_build: "26100".into(),
            })))),
        );
        let f = face(&app, "uptime").unwrap();
        assert!(f.chip.iter().any(|b| matches!(b, Bit::Text(s, _) if s == "3 ngày 4 giờ")));
        let dump = format!("{:?}", f.card);
        assert!(dump.contains("Windows 11 Pro"));
        assert!(dump.contains("26100"));
    }

    #[test]
    fn the_charge_reminder_comes_once_per_charge_and_only_when_chosen() {
        use crate::app::Pill;
        use crate::data::Battery;
        let mut app = app_with_bar(&[]);
        let mut now = 0;
        let mut told = |app: &mut App, percent, charging| {
            now += 20_000;
            app.on(now, Msg::Event(Event::Battery(Some(Battery { percent, charging }))));
            matches!(&app.pill, Pill::Said(s) if s.contains("rút sạc"))
        };
        told(&mut app, 78, true);
        assert!(!told(&mut app, 81, true), "off at first");
        let fx = app.on(1, Msg::Do(0, charge::action(80)));
        assert!(fx.iter().any(|e| matches!(e, Effect::Save(_))));
        assert!(!told(&mut app, 82, true), "already above the level");
        assert!(!told(&mut app, 75, false));
        assert!(!told(&mut app, 79, true));
        assert!(told(&mut app, 80, true));
        assert!(!told(&mut app, 79, true));
        assert!(!told(&mut app, 80, true), "once per charge");
        told(&mut app, 70, false);
        told(&mut app, 70, true);
        assert!(told(&mut app, 85, true));
    }

    #[test]
    fn the_speed_test_runs_only_on_request_and_keeps_its_last_results() {
        use speed::{News, Stage, State as Speed};
        let mut app = app_with_bar(&["network"]);
        let press = |app: &mut App| {
            let fx = app.on(0, Msg::Do(0, Action::Widget(crate::widget::Do::Machine(Do::Speed))));
            fx.iter().find_map(|e| if let Effect::Widget(crate::widget::Ask::Machine(Ask::Speed(on))) = e { Some(*on) } else { None })
        };
        let hear = |app: &mut App, news| { app.on(0, Msg::Event(Event::Widget(crate::widget::Data::Machine(Data::Speed(news))))); };
        let done = |down| News::Done { ping: 9, down, up: 40_000 };
        hear(&mut app, done(1));
        assert!(app.saved.widgets.machine.speeds.is_empty(), "nobody asked");
        assert_eq!(press(&mut app), Some(true));
        hear(&mut app, News::Live(Stage::Down, 93_000));
        assert_eq!(app.widgets.machine.speed, Speed::Running { stage: Some(Stage::Down), down: 93_000, up: 0 });
        assert_eq!(press(&mut app), Some(false));
        hear(&mut app, done(2));
        assert!(app.saved.widgets.machine.speeds.is_empty(), "stopped");
        for down in 1..=7 {
            press(&mut app);
            hear(&mut app, done(down * 1_000));
        }
        assert_eq!(app.saved.widgets.machine.speeds.iter().map(|r| r.down).collect::<Vec<_>>(), [7_000, 6_000, 5_000, 4_000, 3_000]);
        press(&mut app);
        hear(&mut app, News::Failed("no".into()));
        assert_eq!(app.widgets.machine.speed, Speed::Failed("no".into()));
        assert_eq!(press(&mut app), Some(true));
    }

    #[test]
    fn daily_limits_warn_extend_skip_and_reset() {
        use crate::app::Pill;
        let mut app = app_with_bar(&[]);
        let day = usage_today_num(&app);
        let name = "Editor".to_owned();
        app.on(0, Msg::Do(0, limits::action(Do::SetLimit(name.clone(), 10))));
        app.on(0, Msg::Event(using("editor.exe", &name, "")));
        for minute in 1..=25 {
            app.on(minute * 60_000, Msg::Event(Event::Clock(clock(24, 10, minute as u8))));
            match minute {
                5 | 20 => assert!(matches!(&app.pill, Pill::Said(s) if s.contains("Editor") && s.contains('5'))),
                10 | 25 => {
                    let Pill::Said(msg) = &app.pill else { panic!("missing prompt") };
                    assert_eq!(limits::prompt(&app, msg), Some(("Editor", day)));
                    app.on(minute * 60_000, Msg::Do(0, limits::action(Do::Extend(name.clone(), day, minute == 25))));
                    assert_eq!(app.saved.widgets.machine.limits[&name].minutes_on(day), if minute == 10 { 25 } else { 0 });
                }
                _ => assert!(!matches!(&app.pill, Pill::Said(s) if s.contains("Editor"))),
            }
        }
        assert_eq!(app.saved.widgets.machine.limits[&name].minutes_on(day + 1), 10);
        app.on(1_501_000, Msg::Do(0, limits::action(Do::SetLimit(name, 0))));
        assert!(app.saved.widgets.machine.limits.is_empty());
    }

    #[test]
    fn screen_time_counts_without_the_widget_skips_idle_away_sleep_and_keeps_8_days() {
        // Tắt trong Cài đặt thì không đếm.
        let mut off = app_with_bar(&["screen_time"]);
        off.config.screen_time.enabled = false;
        off.on(1_000, Msg::Event(using("c:\\x\\edge.exe", "Edge", "Bí mật riêng tư")));
        off.on(31_000, Msg::Event(using("c:\\x\\code.exe", "VS Code", "main.rs")));
        assert!(off.saved.widgets.machine.usage.is_empty());

        // Đếm cả khi tiện ích không nằm trên thanh, theo app đang ở trước, bỏ idle, away, ngủ; không lưu tiêu đề cửa sổ.
        let mut app = app_with_bar(&[]);
        app.on(1_000, Msg::Event(using("c:\\x\\edge.exe", "Microsoft Edge", "Tiêu đề bí mật")));
        app.on(31_000, Msg::Event(using("c:\\x\\code.exe", "VS Code", "code.rs")));
        app.on(61_000, Msg::Event(Event::Idle(true)));
        app.on(121_000, Msg::Event(Event::Idle(false)));
        app.on(131_000, Msg::Event(Event::Away(true)));
        app.on(191_000, Msg::Event(Event::Away(false)));
        // Ngủ 1 tiếng (> 90 giây): không cộng.
        app.on(3_791_000, Msg::Event(Event::Clock(clock(24, 11, 5))));
        app.on(3_811_000, Msg::Event(using("c:\\x\\term.exe", "Terminal", "shell")));

        let usage = &app.saved.widgets.machine.usage;
        assert_eq!(usage.len(), 1);
        assert_eq!(usage[0].apps, [("VS Code".to_string(), 60), ("Microsoft Edge".to_string(), 30)]);
        assert_eq!(usage[0].hours[10], 70);
        assert_eq!(usage[0].hours[11], 20);
        assert!(!format!("{:?}", usage).contains("Tiêu đề bí mật"));

        // Ghi ra file dùng chung `code_save` ở phút chia hết 5.
        let fx = app.on(3_820_000, Msg::Event(Event::Clock(clock(24, 11, 10))));
        assert!(fx.iter().any(|e| matches!(e, Effect::Save(_))));

        // Qua 8 ngày: chỉ giữ 8 ngày gần nhất.
        app.saved.widgets.machine.usage = (1..=10)
            .map(|d| UsageDay { day: d, apps: vec![("App".into(), 60)], hours: [0; 24] })
            .collect();
        app.on(5_000_000, Msg::Event(Event::Clock(clock(24, 14, 0))));
        app.on(5_001_000, Msg::Event(using("c:\\x\\term.exe", "Terminal", "")));
        app.on(5_011_000, Msg::Event(Event::Wake));
        assert_eq!(app.saved.widgets.machine.usage.len(), 8);

        let f = face(&app, "screen_time").unwrap();
        let bar_charts: Vec<usize> = f
            .card
            .iter()
            .filter_map(|b| match b {
                Block::Chart(c) if c.bars => Some(c.points.len()),
                _ => None,
            })
            .collect();
        assert_eq!(bar_charts, [7, 24], "cần biểu đồ 7 ngày và dải 24 giờ");
    }

    #[test]
    fn screen_time_picks_day_resets_on_reopen_and_resolves_app_icons() {
        use crate::data::{Bitmap, Installed, Pic};
        use std::sync::Arc;

        let pic = |v: u8| Pic(Arc::new(Bitmap { w: 2, h: 2, px: vec![v; 16] }));
        let bar_icon = pic(10);
        let installed_icon = pic(20);

        let mut app = app_with_bar(&["screen_time"]);
        let today = day_number(2026, 12, 24); // Thứ Năm, 24 tháng 12
        let yesterday = today - 1; // Thứ Tư, 23 tháng 12

        let mut today_hours = [0u32; 24];
        today_hours[9] = 1_800;
        let mut yest_hours = [0u32; 24];
        yest_hours[15] = 3_600;
        yest_hours[16] = 1_800;

        app.saved.widgets.machine.usage = vec![
            UsageDay {
                day: yesterday,
                apps: vec![
                    ("VS Code".into(), 3_600),
                    ("Blender".into(), 1_200),
                    ("UnknownTool".into(), 600),
                ],
                hours: yest_hours,
            },
            UsageDay {
                day: today,
                apps: vec![("VS Code".into(), 1_800)],
                hours: today_hours,
            },
        ];

        app.apps = vec![AppEntry {
            id: "vscode".into(),
            name: "VS Code".into(),
            icon: Some(bar_icon.clone()),
            windows: vec![],
        }];
        app.start.apps = vec![Installed {
            id: "blender.exe".into(),
            name: "Blender".into(),
            exe: "blender".into(),
            since: None,
            loose: false,
        }];

        // Mở thẻ: mặc định là hôm nay (cột 6).
        app.on(1_000, Msg::Do(0, Action::Open(Place::Card(Card::Widget("screen_time")))));
        let f_today = face(&app, "screen_time").unwrap();
        assert!(f_today.card.iter().any(|b| matches!(b, Block::Hero(h) if h.value == "30 phút" && h.note == "hôm nay")));
        let week_chart = f_today
            .card
            .iter()
            .find_map(|b| match b {
                Block::Chart(c) if c.bars && c.points.len() == 7 => Some(c),
                _ => None,
            })
            .expect("cần biểu đồ 7 ngày");
        assert_eq!(week_chart.picked, Some(6));
        let actions = week_chart.actions.as_ref().expect("7 cột phải bấm được");
        assert_eq!(actions.len(), 7);

        // Bấm vào cột hôm qua (chỉ số 5): số lớn, tiêu đề, danh sách app và biểu đồ giờ đều đổi theo ngày đó; chip giữ hôm nay.
        let fx = app.on(2_000, Msg::Do(0, actions[5].clone()));
        assert!(
            fx.contains(&Effect::LoadIcons(vec!["blender.exe".into()])),
            "app chưa có trên thanh nhưng có trong danh sách đã cài phải hỏi nạp icon"
        );
        app.on(2_100, Msg::Event(Event::Icons(vec![("blender.exe".into(), installed_icon.clone())])));

        let f_yest = face(&app, "screen_time").unwrap();
        assert_eq!(f_yest.chip, [Bit::Text("30 phút".into(), Tone::Plain)], "trên thanh vẫn giữ tổng hôm nay");
        assert!(f_yest.card.iter().any(|b| matches!(b, Block::Hero(h) if h.value == "1 giờ 30 phút" && h.note == "Thứ Tư, 23 tháng 12")));

        let week_chart_y = f_yest
            .card
            .iter()
            .find_map(|b| match b {
                Block::Chart(c) if c.bars && c.points.len() == 7 => Some(c),
                _ => None,
            })
            .unwrap();
        assert_eq!(week_chart_y.picked, Some(5));

        let lines = f_yest
            .card
            .iter()
            .find_map(|b| match b {
                Block::Lines(l) => Some(l),
                _ => None,
            })
            .unwrap();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].title, "VS Code");
        assert_eq!(lines[0].mark, Some(Glyph::Pic(bar_icon)), "ưu tiên icon từ hàng app");
        assert_eq!(lines[1].title, "Blender");
        assert_eq!(lines[1].mark, Some(Glyph::Pic(installed_icon)), "lấy tiếp từ danh sách app đã cài");
        assert_eq!(lines[2].title, "UnknownTool");
        assert_eq!(lines[2].mark, None, "không có icon thì để trống");

        let hour_chart = f_yest
            .card
            .iter()
            .find_map(|b| match b {
                Block::Chart(c) if c.bars && c.points.len() == 24 => Some(c),
                _ => None,
            })
            .unwrap();
        assert!(hour_chart.points[15] > 0.9 && hour_chart.points[9] == 0.0, "biểu đồ giờ phải theo ngày đã chọn");

        // Đóng thẻ rồi mở lại -> về hôm nay.
        app.on(3_000, Msg::Do(0, Action::Dismiss));
        app.on(4_000, Msg::Do(0, Action::Open(Place::Card(Card::Widget("screen_time")))));
        let f_reopen = face(&app, "screen_time").unwrap();
        assert!(f_reopen.card.iter().any(|b| matches!(b, Block::Hero(h) if h.value == "30 phút" && h.note == "hôm nay")));
        let week_reopen = f_reopen
            .card
            .iter()
            .find_map(|b| match b {
                Block::Chart(c) if c.bars && c.points.len() == 7 => Some(c),
                _ => None,
            })
            .unwrap();
        assert_eq!(week_reopen.picked, Some(6));
    }

    #[test]
    fn own_commands_get_the_project_folder() {
        let mut app = app_with_bar(&["quick_commands"]);
        app.config.quick_commands.commands = vec!["Dev = wt -d {project} npm run dev".into(), "thiếu dấu bằng".into(), "Ghi chú = notepad".into()];
        let run = |app: &mut App, i| app.on(1_000, Msg::Do(0, Action::Widget(widget::Do::Machine(Do::Run(i)))));
        let ask = |fx: Vec<Effect>| {
            fx.into_iter().find_map(|e| if let Effect::Widget(widget::Ask::Machine(Ask::Run(l))) = e { Some(l) } else { None })
        };
        assert_eq!(ask(run(&mut app, 0)), None, "chưa mở dự án nào thì không chạy");
        assert_eq!(ask(run(&mut app, 1)).as_deref(), Some("notepad"), "dòng sai bị bỏ qua");
        let repo = crate::data::Repo { path: r"E:\Dự án\web".into(), name: "web".into(), branch: "main".into(), dirty: 0, ahead: 0, used: 0 };
        app.coding.project = Some(crate::data::Project { repo, changes: vec![] });
        assert_eq!(ask(run(&mut app, 0)).as_deref(), Some(r#"wt -d "E:\Dự án\web" npm run dev"#));
        app.config.quick_commands.commands = vec![r#"Dev = wt -d "{project}""#.into()];
        assert_eq!(ask(run(&mut app, 0)).as_deref(), Some(r#"wt -d "E:\Dự án\web""#), "đã có sẵn dấu nháy");
    }

    #[test]
    fn quick_actions_chip_empty_and_buttons_wired() {
        let mut app = app_with_bar(&["quick_commands"]);
        let f = face(&app, "quick_commands").unwrap();
        assert!(f.chip.is_empty(), "quick_commands chỉ có icon trên thanh");
        let btns = f
            .card
            .iter()
            .find_map(|b| match b {
                Block::Buttons(v) => Some(v),
                _ => None,
            })
            .unwrap();
        assert_eq!(btns.len(), 9);
        assert!(btns.iter().any(|b| b.action == Action::Prompt));
        assert!(btns.iter().any(|b| b.action == Action::Sys(Sys::Screenshot)));
        assert!(btns.iter().any(|b| b.action == Action::Sys(Sys::Lock)));
        assert!(btns.iter().any(|b| b.action == Action::Sys(Sys::TaskManager)));
        assert!(btns.iter().any(|b| b.action == Action::Sys(Sys::Settings)));
        assert!(btns.iter().any(|b| b.action == Action::Settings(settings::Do::Open(settings::Tab::Hello))));

        for (action, expected) in [
            (Do::ShowDesktop, Ask::ShowDesktop),
            (Do::TouchKeyboard, Ask::TouchKeyboard),
            (Do::OpenDownloads, Ask::OpenDownloads),
        ] {
            let fx = app.on(1_000, Msg::Do(0, Action::Widget(widget::Do::Machine(action))));
            assert!(fx.contains(&Effect::Widget(widget::Ask::Machine(expected))));
        }
    }
}
