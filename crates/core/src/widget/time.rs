//! Tiện ích ngày giờ tính ngay trong máy: tiến độ ngày, tháng, năm, bấm giờ, đếm ngược, nghỉ mắt, giờ thế giới.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::lunar::{self, LunarDate};
use super::{Bit, Block, Button, Choice, End, Face, Field, Hero, Line, Mark, Tone, Track};
use crate::app::{App, Open};
use crate::data::{Clock, Ms, Unix};
use crate::msg::{Action, Card, Effect, Place};

/// Ngưỡng rời máy (5 phút) để tính là người dùng đã nghỉ mắt.
const BREAK_RESET_MS: u64 = 5 * 60 * 1_000;
const BREAK_PILL_MS: Ms = 10_000;
const BREAK_SAY: &str = "Đứng dậy một chút";
/// Sự kiện của Pilune quá 60 ngày thì tự bỏ.
pub(crate) const EVENT_KEEP_DAYS: i64 = 60;

pub mod zones {
    /// Một thành phố lớn kèm mã múi giờ Windows (`TimeZoneKeyName`).
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct City {
        pub name: &'static str,
        /// Nước, hiện dưới tên.
        pub place: &'static str,
        /// Chữ thường không dấu để tìm: tên nước ngoài và những nơi khác cùng múi giờ.
        near: &'static str,
        pub tz: &'static str,
        /// Độ lệch chuẩn theo phút so với UTC, dùng làm dự phòng trước khi Windows gửi số thật.
        pub offset: i16,
    }

    const fn city(
        name: &'static str, place: &'static str, near: &'static str, tz: &'static str, offset: i16,
    ) -> City {
        City { name, place, near, tz, offset }
    }

    /// Gợi ý khi chưa gõ gì.
    const POPULAR: [&str; 6] = ["New York", "San Francisco", "London", "Paris", "Tokyo", "Sydney"];
    const SHOWN: usize = 6;

    /// Các thành phố lớn lớn trên thế giới kèm mã múi giờ Windows chuẩn.
    pub static CITIES: &crate::lang::Table<City> = &crate::lang::table!(label, [
        // Việt Nam và Đông Nam Á
        city("Hà Nội", label("Việt Nam", "Vietnam"), "hanoi hai phong vietnam", "SE Asia Standard Time", 420),
        city("TP. Hồ Chí Minh", label("Việt Nam", "Vietnam"), "ho chi minh city saigon sai gon hcm da nang can tho vietnam", "SE Asia Standard Time", 420),
        city("Bangkok", label("Thái Lan", "Thailand"), "bang coc thailand", "SE Asia Standard Time", 420),
        city("Jakarta", "Indonesia", "", "SE Asia Standard Time", 420),
        city("Singapore", "Singapore", "xinh ga po", "Singapore Standard Time", 480),
        city("Kuala Lumpur", "Malaysia", "ma lai", "Singapore Standard Time", 480),
        city("Manila", "Philippines", "phi lip pin", "Singapore Standard Time", 480),
        city("Yangon", "Myanmar", "mien dien", "Myanmar Standard Time", 390),
        // Đông Á
        city("Tokyo", label("Nhật Bản", "Japan"), "dong kinh japan", "Tokyo Standard Time", 540),
        city("Osaka", label("Nhật Bản", "Japan"), "kyoto japan", "Tokyo Standard Time", 540),
        city("Seoul", label("Hàn Quốc", "South Korea"), "xo un busan korea", "Korea Standard Time", 540),
        city("Bắc Kinh", label("Trung Quốc", "China"), "beijing china", "China Standard Time", 480),
        city("Thượng Hải", label("Trung Quốc", "China"), "shanghai tham quyen quang chau shenzhen guangzhou china", "China Standard Time", 480),
        city("Hồng Kông", label("Trung Quốc", "China"), "hong kong huong cang macau ma cao", "China Standard Time", 480),
        city("Đài Bắc", label("Đài Loan", "Taiwan"), "taipei taiwan cao hung", "Taipei Standard Time", 480),
        // Nam Á và Trung Á
        city("New Delhi", label("Ấn Độ", "India"), "india", "India Standard Time", 330),
        city("Mumbai", label("Ấn Độ", "India"), "india", "India Standard Time", 330),
        city("Bengaluru", label("Ấn Độ", "India"), "bangalore india", "India Standard Time", 330),
        city("Dhaka", "Bangladesh", "", "Bangladesh Standard Time", 360),
        city("Kathmandu", "Nepal", "", "Nepal Standard Time", 345),
        city("Karachi", "Pakistan", "islamabad lahore", "Pakistan Standard Time", 300),
        city("Tashkent", "Uzbekistan", "", "West Asia Standard Time", 300),
        // Trung Đông và Châu Phi
        city("Dubai", label("Các Tiểu vương quốc Ả Rập Thống nhất", "United Arab Emirates"), "uae abu dhabi emirates", "Arabian Standard Time", 240),
        city("Riyadh", label("Ả Rập Xê Út", "Saudi Arabia"), "saudi arabia", "Arab Standard Time", 180),
        city("Tehran", "Iran", "", "Iran Standard Time", 210),
        city("Jerusalem", "Israel", "tel aviv", "Israel Standard Time", 120),
        city("Cairo", label("Ai Cập", "Egypt"), "egypt", "Egypt Standard Time", 120),
        city("Nairobi", "Kenya", "", "E. Africa Standard Time", 180),
        city("Johannesburg", label("Nam Phi", "South Africa"), "south africa cape town", "South Africa Standard Time", 120),
        city("Lagos", "Nigeria", "", "W. Central Africa Standard Time", 60),
        city("Casablanca", label("Ma Rốc", "Morocco"), "morocco", "Morocco Standard Time", 0),
        // Châu Âu
        city("London", label("Anh", "UK"), "luan don england uk vuong quoc anh manchester scotland", "GMT Standard Time", 0),
        city("Dublin", "Ireland", "ai len", "GMT Standard Time", 0),
        city("Lisbon", label("Bồ Đào Nha", "Portugal"), "portugal lisboa", "GMT Standard Time", 0),
        city("Reykjavik", "Iceland", "bang dao", "Greenwich Standard Time", 0),
        city("Paris", label("Pháp", "France"), "pa ri france", "Romance Standard Time", 60),
        city("Madrid", label("Tây Ban Nha", "Spain"), "spain barcelona", "Romance Standard Time", 60),
        city("Brussels", label("Bỉ", "Belgium"), "belgium", "Romance Standard Time", 60),
        city("Amsterdam", label("Hà Lan", "Netherlands"), "netherlands holland", "W. Europe Standard Time", 60),
        city("Berlin", label("Đức", "Germany"), "germany munich frankfurt hamburg", "W. Europe Standard Time", 60),
        city("Rome", label("Ý", "Italy"), "italy italia milan roma", "W. Europe Standard Time", 60),
        city("Zurich", label("Thụy Sĩ", "Switzerland"), "thuy si switzerland geneva", "W. Europe Standard Time", 60),
        city("Vienna", label("Áo", "Austria"), "austria vien", "W. Europe Standard Time", 60),
        city("Stockholm", label("Thụy Điển", "Sweden"), "sweden oslo na uy norway copenhagen dan mach denmark", "W. Europe Standard Time", 60),
        city("Prague", label("Séc", "Czechia"), "czech tiep khac praha budapest hungary", "Central Europe Standard Time", 60),
        city("Warsaw", label("Ba Lan", "Poland"), "poland", "Central European Standard Time", 60),
        city("Athens", label("Hy Lạp", "Greece"), "greece", "GTB Standard Time", 120),
        city("Helsinki", label("Phần Lan", "Finland"), "finland", "FLE Standard Time", 120),
        city("Kyiv", label("Ukraina", "Ukraine"), "ukraine kiev", "FLE Standard Time", 120),
        city("Istanbul", label("Thổ Nhĩ Kỳ", "Turkey"), "turkey ankara", "Turkey Standard Time", 180),
        city("Moscow", label("Nga", "Russia"), "russia mat xco va matxcova", "Russian Standard Time", 180),
        // Châu Mỹ
        city("New York", label("Mỹ", "United States"), "usa hoa ky nyc washington philadelphia", "Eastern Standard Time", -300),
        city("Boston", label("Mỹ", "United States"), "usa hoa ky massachusetts", "Eastern Standard Time", -300),
        city("Toronto", "Canada", "ottawa montreal", "Eastern Standard Time", -300),
        city("Miami", label("Mỹ", "United States"), "usa hoa ky florida atlanta georgia", "Eastern Standard Time", -300),
        city("Chicago", label("Mỹ", "United States"), "usa hoa ky illinois texas houston dallas austin", "Central Standard Time", -360),
        city("Mexico City", "Mexico", "me hi co", "Central Standard Time (Mexico)", -360),
        city("Denver", label("Mỹ", "United States"), "usa hoa ky colorado", "Mountain Standard Time", -420),
        city("Phoenix", label("Mỹ", "United States"), "usa hoa ky arizona", "US Mountain Standard Time", -420),
        city("San Francisco", label("Mỹ", "United States"), "usa hoa ky california silicon valley san jose sf", "Pacific Standard Time", -480),
        city("Los Angeles", label("Mỹ", "United States"), "usa hoa ky california la san diego las vegas", "Pacific Standard Time", -480),
        city("Seattle", label("Mỹ", "United States"), "usa hoa ky washington portland", "Pacific Standard Time", -480),
        city("Vancouver", "Canada", "", "Pacific Standard Time", -480),
        city("Anchorage", label("Mỹ", "United States"), "usa hoa ky alaska", "Alaskan Standard Time", -540),
        city("Honolulu", label("Mỹ", "United States"), "usa hoa ky hawaii", "Hawaiian Standard Time", -600),
        city("São Paulo", "Brazil", "rio de janeiro bra xin", "E. South America Standard Time", -180),
        city("Buenos Aires", "Argentina", "ac hen ti na", "Argentina Standard Time", -180),
        city("Santiago", "Chile", "chi le", "Pacific SA Standard Time", -240),
        city("Bogotá", "Colombia", "", "SA Pacific Standard Time", -300),
        city("Lima", "Peru", "", "SA Pacific Standard Time", -300),
        // Châu Đại Dương
        city("Perth", label("Úc", "Australia"), "uc australia", "W. Australia Standard Time", 480),
        city("Sydney", label("Úc", "Australia"), "uc australia canberra", "AUS Eastern Standard Time", 600),
        city("Melbourne", label("Úc", "Australia"), "uc australia", "AUS Eastern Standard Time", 600),
        city("Auckland", "New Zealand", "wellington niu di lan", "New Zealand Standard Time", 720),
    ]);

    /// Tên lưu trong cấu hình và dùng để tra độ lệch múi giờ luôn giữ nguyên.
    pub fn display_name(name: &str) -> &str {
        if !crate::lang::english() { return name; }
        match name {
            "Hà Nội" => "Hanoi",
            "TP. Hồ Chí Minh" => "Ho Chi Minh City",
            "Bắc Kinh" => "Beijing",
            "Thượng Hải" => "Shanghai",
            "Hồng Kông" => "Hong Kong",
            "Đài Bắc" => "Taipei",
            _ => name,
        }
    }

    pub fn find(name: &str) -> Option<&'static City> {
        let alias = match name.trim().to_ascii_lowercase().as_str() {
            "hanoi" => "Hà Nội",
            "ho chi minh" | "ho chi minh city" | "saigon" => "TP. Hồ Chí Minh",
            "beijing" => "Bắc Kinh",
            "shanghai" => "Thượng Hải",
            "hong kong" => "Hồng Kông",
            "taipei" => "Đài Bắc",
            _ => name.trim(),
        };
        CITIES.iter().find(|c| c.name.eq_ignore_ascii_case(alias))
    }

    /// Thành phố khớp với chữ đang gõ, khớp nhất đứng trước: theo tên, tên nước, hoặc nơi khác cùng múi giờ. Bỏ những
    /// nơi đã có trong `have`. Chưa gõ gì thì gợi ý vài nơi quen thuộc.
    pub fn search(query: &str, have: &[String]) -> Vec<&'static City> {
        use crate::search::{bare, matches, ways};
        let query = query.trim();
        let left = CITIES.iter().enumerate().filter(|(_, c)| {
            !have.iter().any(|h| find(h).is_some_and(|existing| existing.name == c.name))
        });
        if query.is_empty() {
            return left.map(|(_, c)| c).filter(|c| POPULAR.contains(&c.name)).take(SHOWN).collect();
        }
        let ways = ways(query);
        let mut hits: Vec<(f32, &City)> = left
            .filter_map(|(index, c)| {
                let name = bare(c.name);
                let mut words = format!("{} {} {}", bare(CITIES.vi[index].place), bare(CITIES.en[index].place), c.near);
                if crate::lang::active() > 1 {
                    words.push(' ');
                    words.push_str(&bare(c.place));
                }
                let best = ways.iter().map(|q| matches(&name, &words, q)).fold(0.0, f32::max);
                (best > 0.0).then_some((best, c))
            })
            .collect();
        hits.sort_by(|a, b| b.0.total_cmp(&a.0));
        hits.into_iter().take(SHOWN).map(|h| h.1).collect()
    }
}

#[derive(Clone, Debug)]
pub struct DavCalendar {
    pub id: String,
    pub name: String,
    pub events: Vec<super::ics::CalendarEvent>,
    pub error: Option<String>,
}

impl App {
    pub fn excluded_calendars(&self) -> impl Iterator<Item = &str> {
        self.config.plugin.get("caldav").and_then(|cfg| cfg.get("excluded")).into_iter().flat_map(|ids| ids.split_whitespace())
    }

    pub fn selected_calendars(&self) -> impl Iterator<Item = &DavCalendar> {
        self.widgets.time.caldav.iter().filter(|c| !self.excluded_calendars().any(|id| id == c.id))
    }

    pub(crate) fn calendar_events(&self) -> impl Iterator<Item = &super::ics::CalendarEvent> {
        self.widgets.time.events.iter().chain(self.selected_calendars().flat_map(|c| &c.events))
    }
}

#[derive(Default)]
pub struct State {
    pub billing: Option<Box<super::billing::State>>,
    pub(crate) meeting_minute: Option<Unix>,
    /// Tháng đang xem trong thẻ Lịch (`None` là tháng hiện tại).
    pub(crate) cal_view: Option<(i32, u8)>,
    /// The same for a calendar shown instead of the Gregorian one.
    pub(crate) cal_era_view: Option<super::era::EraDate>,
    /// Ngày đang chọn trong thẻ Lịch (`None` là hôm nay).
    pub(crate) cal_picked: Option<(i32, u8, u8)>,
    /// Ngày đang chọn trong thẻ Hôm nay của bảng chính (`None` là hôm nay).
    pub(crate) home_picked: Option<(i32, u8, u8)>,
    /// Mốc `Ms` lúc bấm bắt đầu bấm giờ trong phiên hiện tại, để hiện mượt phần thập phân.
    stopwatch_at: Option<Ms>,
    /// Mốc bắt đầu tính chu kỳ nghỉ mắt hiện tại.
    break_since: Option<Ms>,
    /// Mốc bắt đầu khoá máy / tắt màn hình.
    away_since: Option<Ms>,
    /// Độ lệch phút so với UTC của máy và từng thành phố từ Windows.
    local_offset: Option<i16>,
    city_offsets: HashMap<String, i16>,
    /// Thành phố đang chọn làm mặt đồng hồ kim trong thẻ Giờ thế giới.
    picked_city: usize,
    /// Sự kiện lịch đã trải từ các nguồn ICS. Chỉ giữ trong RAM, không ghi file hay log.
    pub(crate) events: Vec<super::ics::CalendarEvent>,
    pub caldav: Vec<DavCalendar>,
    pub expanded_event: Option<(u64, bool)>,
    /// Có nguồn lịch bị lỗi tải gần nhất.
    pub(crate) cal_failed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StopwatchKept {
    /// Phần đã đo được trước lần chạy hiện tại (ms).
    pub elapsed_ms: u64,
    /// Mốc Unix (giây) khi bắt đầu chạy; `None` là đang dừng.
    pub started_unix: Option<Unix>,
    /// Thời gian tổng tại từng lần bấm vòng (ms), theo thứ tự ghi.
    pub laps: Vec<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Countdown {
    pub id: u32,
    pub title: String,
    pub day: u8,
    pub month: u8,
    pub year: Option<i32>,
    pub lunar: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedEvent {
    pub id: u32,
    pub title: String,
    /// Ngày dân sự theo day_number và số phút từ nửa đêm tại máy.
    pub day: i32,
    pub minute: u16,
    /// Độ dài tính bằng phút (0 khi `all_day`).
    pub minutes: u32,
    #[serde(default)]
    pub all_day: bool,
}

impl SavedEvent {
    pub(super) fn start_unix(&self, offset_secs: i64) -> Unix {
        i64::from(self.day) * 86_400 + i64::from(self.minute) * 60 - offset_secs
    }
}

fn default_break_every() -> u16 {
    50
}

/// Phần lưu qua các lần chạy.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub plans: Vec<super::billing::Plan>,
    pub stopwatch: StopwatchKept,
    pub countdowns: Vec<Countdown>,
    /// Chu kỳ nghỉ mắt (25, 50, 90 phút; 0 là tắt).
    #[serde(default = "default_break_every")]
    pub break_every: u16,
    /// Sự kiện do người dùng tự thêm trong Pilune.
    #[serde(default)]
    pub events: Vec<SavedEvent>,
}

impl Default for Kept {
    fn default() -> Self {
        Self {
            stopwatch: StopwatchKept::default(),
            plans: vec![],
            countdowns: Vec::new(),
            break_every: default_break_every(),
            events: Vec::new(),
        }
    }
}

/// Số liệu từ `platform`.
#[derive(Clone, Debug)]
pub enum Data {
    Quiet(bool),
    /// Độ lệch phút so với UTC của máy và từng thành phố (đã tính giờ mùa hè từ Windows).
    ZoneOffsets { local: i16, cities: Vec<(String, i16)> },
    /// Thời gian người dùng không đụng chuột phím (ms) hoặc vừa hết khoá/ngủ dài.
    BreakIdle(u32),
    /// Sự kiện từ các nguồn ICS đã trải sẵn (chỉ giữ trong RAM).
    Calendar { events: Vec<super::ics::CalendarEvent>, failed: bool },
    CalDav(Vec<DavCalendar>),
}

/// Việc người dùng làm trong thẻ.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Billing(super::billing::Do),
    MonthMove(i8),
    PickDay(i32, u8, u8),
    HomePickDay(i32, u8, u8),
    HomeAdd(String),
    EventRemove(u32),
    StopwatchStart,
    StopwatchStop,
    StopwatchLap,
    StopwatchReset,
    CountdownAdd(String),
    CountdownRemove(u32),
    BreakEvery(u16),
    BreakDone,
    PickCity(usize),
}

/// Việc `platform` phải làm.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Quiet,
    /// Đọc độ lệch giờ hiện tại của mọi thành phố, để hiện giờ ngay trong danh sách chọn.
    Zones,
}

/// `None` là tiện ích này không thuộc file này.
pub fn face(app: &App, id: &str) -> Option<Face> {
    match id {
        "subscriptions" => Some(super::billing::face(app)),
        "progress" => Some(progress(&app.clock)),
        "stopwatch" => Some(stopwatch(app)),
        "countdown" => Some(countdown(app)),
        "breaks" => Some(breaks(app)),
        "world_clock" => Some(world_clocks(app)),
        _ => None,
    }
}

pub(crate) fn event(app: &mut App, now: Ms, data: Data, _fx: &mut Vec<Effect>) {
    match data {
        Data::Quiet(on) => super::billing::checked(app, now, on, _fx),
        Data::ZoneOffsets { local, cities } => {
            app.widgets.time.local_offset = Some(local);
            app.widgets.time.city_offsets = cities.into_iter().collect();
        }
        Data::BreakIdle(idle_ms) => {
            if u64::from(idle_ms) >= BREAK_RESET_MS {
                app.widgets.time.break_since = Some(now);
            }
        }
        Data::CalDav(calendars) => app.widgets.time.caldav = calendars,
        Data::Calendar { events, failed } => {
            app.widgets.time.events = events;
            app.widgets.time.cal_failed = failed;
        }
    }
}

pub(crate) fn act(app: &mut App, now: Ms, what: Do, fx: &mut Vec<Effect>) {
    match what {
        Do::Billing(a) => super::billing::act(app, a, fx),
        Do::MonthMove(delta) => {
            app.widgets.time.expanded_event = None;
            let mode = app.config.calendar.mode;
            if let Some(era) = mode.era().filter(|_| !mode.both())
                && let Some(today) = era.civil(app.clock.year, app.clock.month, app.clock.day)
            {
                let v = app.widgets.time.cal_era_view.filter(|v| v.era == era).unwrap_or(today);
                let total = v.year * 12 + i32::from(v.month) - 1 + i32::from(delta);
                let next = super::era::EraDate { year: total.div_euclid(12), month: (total.rem_euclid(12) + 1) as u8, ..v };
                if era.month_start(next.year, next.month).is_none() { return; }
                app.widgets.time.cal_era_view = Some(next);
                app.back = delta < 0;
                return;
            }
            let (y, m) = app.widgets.time.cal_view.unwrap_or((app.clock.year, app.clock.month));
            if y == 0 || m == 0 {
                return;
            }
            let total = y * 12 + i32::from(m) - 1 + i32::from(delta);
            let next = (total.div_euclid(12), (total.rem_euclid(12) + 1) as u8);
            app.back = delta < 0;
            app.widgets.time.cal_view = Some(next);
        }
        Do::PickDay(y, m, d) => {
            app.widgets.time.expanded_event = None;
            if let Some(date) = app.config.calendar.mode.era().and_then(|e| e.civil(y, m, d)) {
                app.widgets.time.cal_era_view = Some(date);
            }
            let cur = app.widgets.time.cal_view.unwrap_or((app.clock.year, app.clock.month));
            if (y, m) != cur {
                app.back = (y, m) < cur;
                app.widgets.time.cal_view = Some((y, m));
            }
            app.widgets.time.cal_picked = Some((y, m, d));
        }
        Do::HomePickDay(y, m, d) => {
            app.widgets.time.expanded_event = None;
            app.widgets.time.home_picked = Some((y, m, d));
        }
        Do::HomeAdd(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return;
            }
            let (_, picked) = super::days::home_week_picked(app);
            if let Some(w) = crate::when::parse_for_day(trimmed, &app.clock, picked) {
                add_event(app, w, fx);
            } else {
                app.add_todo(trimmed, fx);
            }
        }
        Do::EventRemove(id) => {
            let before = app.saved.widgets.time.events.len();
            app.saved.widgets.time.events.retain(|e| e.id != id);
            if app.saved.widgets.time.events.len() != before {
                fx.push(Effect::Save(Box::new(app.saved.clone())));
            }
        }
        Do::StopwatchStart => {
            if app.saved.widgets.time.stopwatch.started_unix.is_none() {
                app.saved.widgets.time.stopwatch.started_unix = Some(app.unix());
                app.widgets.time.stopwatch_at = Some(now);
                fx.push(Effect::Save(Box::new(app.saved.clone())));
            }
        }
        Do::StopwatchStop => {
            if app.saved.widgets.time.stopwatch.started_unix.is_some() {
                let total = stopwatch_ms(app);
                app.saved.widgets.time.stopwatch.elapsed_ms = total;
                app.saved.widgets.time.stopwatch.started_unix = None;
                app.widgets.time.stopwatch_at = None;
                fx.push(Effect::Save(Box::new(app.saved.clone())));
            }
        }
        Do::StopwatchLap => {
            let total = stopwatch_ms(app);
            if total > 0 || app.saved.widgets.time.stopwatch.started_unix.is_some() {
                app.saved.widgets.time.stopwatch.laps.push(total);
                fx.push(Effect::Save(Box::new(app.saved.clone())));
            }
        }
        Do::StopwatchReset => {
            let sw = &mut app.saved.widgets.time.stopwatch;
            if sw.elapsed_ms > 0 || sw.started_unix.is_some() || !sw.laps.is_empty() {
                *sw = StopwatchKept::default();
                app.widgets.time.stopwatch_at = None;
                fx.push(Effect::Save(Box::new(app.saved.clone())));
            }
        }
        Do::CountdownAdd(raw) => {
            if let Some((title, day, month, year, lunar)) = parse_countdown(&raw) {
                let next_id = app
                    .saved
                    .widgets
                    .time
                    .countdowns
                    .iter()
                    .map(|c| c.id)
                    .max()
                    .unwrap_or(0)
                    .saturating_add(1);
                app.saved.widgets.time.countdowns.push(Countdown { id: next_id, title, day, month, year, lunar });
                fx.push(Effect::Save(Box::new(app.saved.clone())));
            }
        }
        Do::CountdownRemove(id) => {
            let before = app.saved.widgets.time.countdowns.len();
            app.saved.widgets.time.countdowns.retain(|c| c.id != id);
            if app.saved.widgets.time.countdowns.len() != before {
                fx.push(Effect::Save(Box::new(app.saved.clone())));
            }
        }
        Do::BreakEvery(mins) => {
            app.saved.widgets.time.break_every = mins;
            app.widgets.time.break_since = Some(now);
            fx.push(Effect::Save(Box::new(app.saved.clone())));
        }
        Do::BreakDone => {
            app.widgets.time.break_since = Some(now);
        }
        Do::PickCity(idx) => {
            if idx < app.config.world_clock.places.len() {
                app.widgets.time.picked_city = idx;
            }
        }
    }
}

/// Thêm một sự kiện của Pilune, tự dọn sự kiện đã qua 60 ngày và lưu lại.
pub(crate) fn add_event(app: &mut App, w: crate::when::When, fx: &mut Vec<Effect>) -> bool {
    let local = w.start + crate::when::clock_offset_secs(&app.clock);
    let day = local.div_euclid(86_400);
    if day < day_number(app.clock.year, app.clock.month, app.clock.day) - EVENT_KEEP_DAYS {
        return false;
    }
    let next_id = app
        .saved
        .widgets
        .time
        .events
        .iter()
        .map(|e| e.id)
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    app.saved.widgets.time.events.push(SavedEvent {
        id: next_id,
        title: w.title,
        day: day as i32,
        minute: (local.rem_euclid(86_400) / 60) as u16,
        minutes: w.minutes,
        all_day: w.all_day,
    });
    retain_recent_events(app);
    fx.push(Effect::Save(Box::new(app.saved.clone())));
    true
}

/// Dọn sự kiện của Pilune đã kết thúc quá 60 ngày. Chỉ lưu khi có sự kiện bị bỏ.
pub(crate) fn prune_events(app: &mut App, fx: &mut Vec<Effect>) {
    if retain_recent_events(app) {
        fx.push(Effect::Save(Box::new(app.saved.clone())));
    }
}

fn retain_recent_events(app: &mut App) -> bool {
    let c = &app.clock;
    if c.unix <= 0 || c.year == 0 || c.month == 0 || c.day == 0 {
        return false;
    }
    let cutoff = day_number(c.year, c.month, c.day) - EVENT_KEEP_DAYS;
    let events = &mut app.saved.widgets.time.events;
    let before = events.len();
    events.retain(|e| {
        let last_minute = i64::from(e.minute) + i64::from(e.minutes.saturating_sub(1));
        i64::from(e.day) + last_minute / 1440 >= cutoff
    });
    events.len() != before
}

pub(crate) fn tick(app: &mut App, now: Ms, _fx: &mut Vec<Effect>) {
    if app.away {
        app.widgets.time.away_since.get_or_insert(now);
        return;
    }
    if let Some(away_at) = app.widgets.time.away_since.take()
        && now.saturating_sub(away_at) >= BREAK_RESET_MS
    {
        app.widgets.time.break_since = Some(now);
    }

    let every = app.saved.widgets.time.break_every;
    if every == 0 || !is_visible(app, "breaks") {
        return;
    }
    let since = *app.widgets.time.break_since.get_or_insert(now);
    let period = u64::from(every) * 60_000;
    if now.saturating_sub(since) >= period {
        app.widgets.time.break_since = Some(now);
        app.state.pill.show_said(now, crate::t!(BREAK_SAY, "Stand up for a bit").into(), BREAK_PILL_MS);
    }
}

/// Mốc tiếp theo cần dựng lại: mỗi giây khi đang bấm giờ, và tới mốc nghỉ mắt.
pub(crate) fn wake(app: &App, now: Ms) -> Option<Ms> {
    if app.away {
        return None;
    }
    let mut earliest: Option<Ms> = None;
    let mut consider = |t: Ms| {
        earliest = Some(earliest.map_or(t, |e| e.min(t)));
    };

    if app.saved.widgets.time.stopwatch.started_unix.is_some() && is_visible(app, "stopwatch") {
        let base = app.widgets.time.stopwatch_at.unwrap_or(app.clock_at);
        let elapsed = now.saturating_sub(base);
        consider(base.saturating_add((elapsed / 1_000 + 1).saturating_mul(1_000)));
    }

    let every = app.saved.widgets.time.break_every;
    if every > 0 && is_visible(app, "breaks") {
        let since = app.widgets.time.break_since.unwrap_or(now);
        consider(since.saturating_add(u64::from(every) * 60_000));
    }

    // Thức dậy đúng lúc sự kiện sắp bắt đầu vào hoặc rời cửa sổ nhắc 30 phút (cả khi chưa nối lịch và không đặt cụm Lịch).
    if app.clock.unix > 0 {
        let now_u = app.unix();
        let mut consider_ev = |start_unix: Unix, all_day: bool| {
            if all_day || start_unix <= now_u {
                return;
            }
            let target_u = if start_unix - now_u > 30 * 60 { start_unix - 30 * 60 } else { start_unix };
            if target_u > now_u {
                let delta_ms = ((target_u - app.clock.unix) as u64).saturating_mul(1_000);
                consider(app.clock_at.saturating_add(delta_ms));
            }
        };
        for ev in app.calendar_events() {
            consider_ev(ev.start_unix, ev.all_day);
        }
        let offset = i64::from(local_utc_offset(app)) * 60;
        for ev in &app.saved.widgets.time.events {
            consider_ev(ev.start_unix(offset), ev.all_day);
        }
    }

    earliest
}

fn is_visible(app: &App, id: &str) -> bool {
    app.side_of(id).is_some()
        || app.tile_visible(id)
        || matches!(app.open, Some(Open { place: Place::Card(Card::Widget(w)), .. }) if w == id)
}

/// Số ngày từ 1/1/1970 của một ngày dương lịch.
pub fn day_number(year: i32, month: u8, day: u8) -> i64 {
    let (y, m, d) = (i64::from(year) - i64::from(month <= 2), i64::from(month), i64::from(day));
    let (era, shifted) = (y.div_euclid(400), (m + 9) % 12);
    let yoe = y.rem_euclid(400);
    let doy = (153 * shifted + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// Ngược lại với [`day_number`]: năm, tháng, ngày.
pub fn date_of(day: i64) -> (i32, u8, u8) {
    let z = day + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    ((yoe + era * 400 + i64::from(m <= 2)) as i32, m as u8, d as u8)
}

/// 0 là thứ hai.
pub fn weekday_of(day: i64) -> u8 {
    (day + 3).rem_euclid(7) as u8
}

pub fn days_in(year: i32, month: u8) -> u8 {
    let next = if month == 12 { day_number(year + 1, 1, 1) } else { day_number(year, month + 1, 1) };
    (next - day_number(year, month, 1)) as u8
}

// ---- Tiến độ ngày, tháng, năm ----

fn progress(c: &Clock) -> Face {
    if c.year == 0 {
        return Face { chip: vec![Bit::Text("…".into(), Tone::Muted)], card: Vec::new() };
    }
    let (today, first) = (day_number(c.year, c.month, c.day), day_number(c.year, 1, 1));
    let minutes = i64::from(c.hour) * 60 + i64::from(c.minute);
    let day = minutes as f32 / 1_440.0;
    let in_month = f32::from(days_in(c.year, c.month));
    let in_year = (day_number(c.year + 1, 1, 1) - first) as f32;
    let month = (f32::from(c.day.saturating_sub(1)) + day) / in_month;
    let year = ((today - first) as f32 + day) / in_year;
    let percent = |v: f32| format!("{}%", (v * 100.0).floor() as u32);
    let left = |days: f32| crate::tf!("còn {} ngày", "{}d left", days as u32);
    let rest = 1_440 - minutes;
    let remaining = if rest < 60 { crate::tf!("còn {rest} phút", "{rest} min left") } else { crate::tf!("còn {} giờ", "{} hr left", rest / 60) };
    let line = |name: String, v: f32, sub: String| Line::new(name, format!("{} · {sub}", percent(v))).track(Track::Under(v));
    Face {
        chip: vec![Bit::Ring(day), Bit::Number(percent(day)), Bit::Text(remaining, Tone::Muted)],
        card: vec![Block::Lines(vec![
            line(crate::t!("Hôm nay", "Today").into(), day, crate::tf!("còn {} giờ {} phút", "{}h {}m left", rest / 60, rest % 60)),
            line(crate::t!(format!("Tháng {}", c.month), crate::fmt::month(c.month).to_string()), month, left(in_month - f32::from(c.day))),
            line(crate::tf!("Năm {}", "Year {}", c.year), year, left(in_year - (today - first) as f32 - 1.0)),
        ])],
    }
}

// ---- Bấm giờ ----

fn stopwatch_ms(app: &App) -> u64 {
    let sw = &app.saved.widgets.time.stopwatch;
    let Some(started_unix) = sw.started_unix else {
        return sw.elapsed_ms;
    };
    if let Some(at) = app.widgets.time.stopwatch_at {
        return sw.elapsed_ms.saturating_add(app.now.saturating_sub(at));
    }
    if app.clock.unix > 0 {
        let delta_s = app.unix().saturating_sub(started_unix).max(0) as u64;
        return sw.elapsed_ms.saturating_add(delta_s.saturating_mul(1_000));
    }
    sw.elapsed_ms
}

fn fmt_stopwatch_chip(ms: u64) -> String {
    let total_s = ms / 1_000;
    let h = total_s / 3_600;
    let m = (total_s % 3_600) / 60;
    let s = total_s % 60;
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

fn fmt_stopwatch_full(ms: u64) -> String {
    let tenths = (ms % 1_000) / 100;
    crate::tf!("{},{tenths}", "{}.{tenths}", fmt_stopwatch_chip(ms))
}

fn stopwatch(app: &App) -> Face {
    let sw = &app.saved.widgets.time.stopwatch;
    let running = sw.started_unix.is_some();
    let total = stopwatch_ms(app);
    let secs = (total / 1_000) % 60;
    let ring = ((total % 60_000) as f32) / 60_000.0;

    let chip = if running || total > 0 {
        vec![Bit::Number(fmt_stopwatch_chip(total))]
    } else {
        vec![Bit::Text("0:00".into(), Tone::Muted)]
    };

    let note = if running {
        crate::t!("đang chạy", "running")
    } else if total > 0 {
        crate::t!("tạm dừng", "paused")
    } else {
        crate::t!("sẵn sàng", "ready")
    };

    let act = |d: Do| Action::Widget(super::Do::Time(d));
    let mut btns = Vec::new();
    if running {
        btns.push(Button::new(crate::t!("Dừng", "Stop"), act(Do::StopwatchStop)).main());
        btns.push(Button::new(crate::t!("Vòng", "Lap"), act(Do::StopwatchLap)));
        btns.push(Button::new(crate::t!("Xoá", "Clear"), act(Do::StopwatchReset)));
    } else if total > 0 {
        btns.push(Button::new(crate::t!("Tiếp tục", "Resume"), act(Do::StopwatchStart)).main());
        btns.push(Button::new(crate::t!("Vòng", "Lap"), act(Do::StopwatchLap)));
        btns.push(Button::new(crate::t!("Xoá", "Clear"), act(Do::StopwatchReset)));
    } else {
        btns.push(Button::new(crate::t!("Bắt đầu", "Start"), act(Do::StopwatchStart)).main());
    }

    let mut card = vec![
        Block::Hero(Hero::new(fmt_stopwatch_full(total), note).mark(Mark::Ring(ring, format!("{secs:02}")))),
        Block::Buttons(btns),
    ];

    if !sw.laps.is_empty() {
        let lines: Vec<Line> = sw
            .laps
            .iter()
            .enumerate()
            .rev()
            .map(|(i, &lap_ms)| Line::new(crate::tf!("Vòng {}", "Lap {}", i + 1), fmt_stopwatch_full(lap_ms)))
            .collect();
        card.push(Block::Lines(lines));
    }

    Face { chip, card }
}

// ---- Đếm ngược ----

/// Đọc chuỗi dạng `"Bảo vệ đồ án 15/6"`, `"Tết 1/1 âm"`, `"Tết 1/1/2027 âm"`.
pub fn parse_countdown(raw: &str) -> Option<(String, u8, u8, Option<i32>, bool)> {
    let mut s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let lower = s.to_lowercase();
    let (lunar, cut) = if lower.ends_with(" lunar") {
        (true, " lunar".len())
    } else if lower.ends_with(" âm lịch") {
        (true, " âm lịch".len())
    } else if lower.ends_with(" âm") {
        (true, " âm".len())
    } else if lower.ends_with(" al") {
        (true, " al".len())
    } else {
        (false, 0)
    };
    if lunar {
        s = s.get(..s.len().checked_sub(cut)?)?.trim_end();
    }
    let (title, date_tok) = s.rsplit_once(char::is_whitespace)?;
    let title = title.trim();
    if title.is_empty() {
        return None;
    }
    let sep = if date_tok.contains('/') { '/' } else if date_tok.contains('-') { '-' } else { return None };
    let mut parts = date_tok.split(sep);
    let day: u8 = parts.next()?.parse().ok()?;
    let month: u8 = parts.next()?.parse().ok()?;
    let year: Option<i32> = match parts.next() {
        Some(y) if !y.is_empty() => {
            let y: i32 = y.parse().ok()?;
            if !(1900..=2200).contains(&y) {
                return None;
            }
            Some(y)
        }
        Some(_) => return None,
        None => None,
    };
    if parts.next().is_some() || !(1..=12).contains(&month) || day == 0 {
        return None;
    }
    if lunar {
        if day > 30 || year.is_some_and(|year| lunar::to_solar(LunarDate { year, month, day, leap: false }).is_none()) {
            return None;
        }
    } else {
        let max_d = days_in(year.unwrap_or(2024), month);
        if day > max_d {
            return None;
        }
    }
    Some((title.to_string(), day, month, year, lunar))
}

fn resolve_countdown_date(c: &Countdown, clock: &Clock) -> Option<(i32, u8, u8, i64)> {
    let today = day_number(clock.year, clock.month, clock.day);
    if c.lunar {
        let start_y = c.year.unwrap_or_else(|| lunar::from_solar(clock.year, clock.month, clock.day).year);
        let max_tries = if c.year.is_some() { 1 } else { 4 };
        for dy in 0..max_tries {
            let ly = start_y + dy;
            // Tháng âm thiếu có thể không có ngày 30: lùi về 29 nếu tìm mốc lặp hằng năm.
            let solar = lunar::to_solar(LunarDate { year: ly, month: c.month, day: c.day, leap: false }).or_else(|| {
                (c.year.is_none() && c.day == 30)
                    .then(|| lunar::to_solar(LunarDate { year: ly, month: c.month, day: 29, leap: false }))
                    .flatten()
            });
            if let Some((sy, sm, sd)) = solar {
                let diff = day_number(sy, sm, sd) - today;
                if c.year.is_some() || diff >= 0 {
                    return Some((sy, sm, sd, diff));
                }
            }
        }
        None
    } else if let Some(y) = c.year {
        if c.day > days_in(y, c.month) {
            return None;
        }
        Some((y, c.month, c.day, day_number(y, c.month, c.day) - today))
    } else {
        for dy in 0..8 {
            let y = clock.year + dy;
            if c.day <= days_in(y, c.month) {
                let diff = day_number(y, c.month, c.day) - today;
                if diff >= 0 {
                    return Some((y, c.month, c.day, diff));
                }
            }
        }
        None
    }
}

fn countdown(app: &App) -> Face {
    let c = &app.clock;
    let field = Block::Field(Field {
        hint: crate::t!("Bảo vệ đồ án 15/6 hoặc Tết 1/1 âm", "Exam 15/6 or Tet 1/1 lunar").into(),
        make: |s| Action::Widget(super::Do::Time(Do::CountdownAdd(s))),
    });
    if c.year == 0 || c.month == 0 || c.day == 0 {
        return Face { chip: vec![Bit::Text(crate::t!("chưa có", "none").into(), Tone::Muted)], card: vec![field] };
    }

    let mut invalid = Vec::new();
    let mut items: Vec<_> = app
        .saved
        .widgets
        .time
        .countdowns
        .iter()
        .filter_map(|item| match resolve_countdown_date(item, c) {
            Some(date) => Some((item, date)),
            None => {
                invalid.push(item);
                None
            }
        })
        .collect();
    items.sort_by_key(|(_, (_, _, _, diff))| (diff < &0, diff.abs()));

    let nearest = items.iter().find(|(_, (_, _, _, d))| *d >= 0).or_else(|| items.first());
    let chip = match nearest {
        Some((item, (_, _, _, 0))) => vec![Bit::Text(item.title.clone(), Tone::Plain), Bit::Text(crate::t!("hôm nay", "today").into(), Tone::Accent)],
        Some((item, (_, _, _, d))) if *d > 0 => vec![
            Bit::Text(item.title.clone(), Tone::Plain),
            Bit::Number(d.to_string()),
            Bit::Text(crate::t!("ngày", "days").into(), Tone::Muted),
        ],
        Some((item, _)) => vec![Bit::Text(item.title.clone(), Tone::Muted), Bit::Text(crate::t!("đã qua", "past").into(), Tone::Muted)],
        None => vec![Bit::Text(crate::t!("chưa có", "none").into(), Tone::Muted)],
    };

    let mut card = Vec::new();
    if let Some((item, (sy, sm, sd, diff))) = nearest {
        let sub_date = if item.lunar {
            crate::tf!("{sd}/{sm}/{sy} · {}/{} âm", "{sm}/{sd}/{sy} · lunar {1}/{0}", item.day, item.month)
        } else {
            crate::tf!("{sd}/{sm}/{sy}", "{sm}/{sd}/{sy}")
        };
        let hero = if *diff == 0 {
            Hero::new(crate::t!("Hôm nay", "Today"), format!("{} · {sub_date}", item.title))
        } else if *diff > 0 {
            Hero::new(diff.to_string(), format!("{} · {sub_date}", item.title)).unit(crate::t!("ngày", "days"))
        } else {
            Hero::new(crate::tf!("{} ngày trước", "{}d ago", -diff), format!("{} · {sub_date}", item.title))
        };
        card.push(Block::Hero(hero));
    }

    if !items.is_empty() || !invalid.is_empty() {
        let lines = items
            .iter()
            .map(|(item, (sy, sm, sd, diff))| {
                let sub = if item.lunar {
                    crate::tf!("{sd}/{sm}/{sy} · {}/{} âm", "{sm}/{sd}/{sy} · lunar {1}/{0}", item.day, item.month)
                } else {
                    crate::tf!("{sd}/{sm}/{sy}", "{sm}/{sd}/{sy}")
                };
                let (val, tone) = if *diff == 0 {
                    (crate::t!("Hôm nay", "Today").into(), Tone::Accent)
                } else if *diff > 0 {
                    (crate::tf!("{diff} ngày", "{diff} days" | "{diff} day" if *diff == 1), Tone::Plain)
                } else {
                    (crate::t!("Đã qua", "Past").into(), Tone::Muted)
                };
                Line::new(&item.title, val)
                    .under(sub)
                    .tone(tone)
                    .end(End::Remove(Action::Widget(super::Do::Time(Do::CountdownRemove(item.id)))))
            })
            .chain(invalid.into_iter().map(|item| {
                Line::new(&item.title, crate::t!("Ngày không hợp lệ", "Invalid date"))
                    .end(End::Remove(Action::Widget(super::Do::Time(Do::CountdownRemove(item.id)))))
            }))
            .collect();
        card.push(Block::Lines(lines));
    } else {
        card.push(Block::Note(crate::t!("Chưa có mốc nào. Gõ tên và ngày ở dưới, rồi nhấn Enter.", "Enter a name and date below, then press Enter.").into()));
    }

    card.push(field);
    Face { chip, card }
}

// ---- Nghỉ mắt ----

fn breaks(app: &App) -> Face {
    let every = app.saved.widgets.time.break_every;
    let act = |d: Do| Action::Widget(super::Do::Time(d));

    let choices = Block::Choices(
        [(25, crate::t!("25 phút", "25 min")), (50, crate::t!("50 phút", "50 min")), (90, crate::t!("90 phút", "90 min")), (0, crate::t!("Tắt", "Off"))]
            .into_iter()
            .map(|(m, label)| Choice { label: label.into(), on: every == m, action: act(Do::BreakEvery(m)) })
            .collect(),
    );

    if every == 0 {
        return Face {
            chip: vec![Bit::Text(crate::t!("tắt", "off").into(), Tone::Muted)],
            card: vec![Block::Hero(Hero::new(crate::t!("Đang tắt", "Off"), crate::t!("chọn khoảng thời gian bên dưới", "choose an interval below"))), choices],
        };
    }

    let period = u64::from(every) * 60_000;
    let elapsed = app.widgets.time.break_since.map_or(0, |s| app.now.saturating_sub(s)).min(period);
    let left_ms = period.saturating_sub(elapsed);
    let left_min = left_ms.div_ceil(60_000).max(1);
    let ring = (left_ms as f32 / period as f32).clamp(0.0, 1.0);

    Face {
        chip: vec![Bit::Number(left_min.to_string()), Bit::Text(crate::t!("phút", "min").into(), Tone::Muted)],
        card: vec![
            Block::Hero(
                Hero::new(crate::t!("Tới lần nghỉ", "Next break"), crate::tf!("mỗi {every} phút", "every {every} min"))
                    .mark(Mark::Ring(ring, crate::tf!("{left_min}p", "{left_min}m"))),
            ),
            choices,
            Block::Buttons(vec![Button::new(crate::t!("Vừa nghỉ xong", "Just took a break"), act(Do::BreakDone)).main()]),
        ],
    }
}

// ---- Giờ thế giới ----

fn diff_label(diff_min: i32) -> String {
    if diff_min == 0 {
        return crate::t!("cùng giờ", "same time").into();
    }
    let dir = if diff_min > 0 { crate::t!("nhanh hơn", "ahead") } else { crate::t!("chậm hơn", "behind") };
    let abs = diff_min.abs();
    let h = abs / 60;
    let m = abs % 60;
    match (h, m) {
        (0, m) => crate::tf!("{dir} {m} phút", "{m} min {dir}"),
        (h, 0) => crate::tf!("{dir} {h} giờ", "{h} hr {dir}"),
        (h, m) => crate::tf!("{dir} {h} giờ {m} phút", "{h}h {m}m {dir}"),
    }
}

pub(crate) fn local_utc_offset(app: &App) -> i16 {
    if let Some(off) = app.widgets.time.local_offset {
        return off;
    }
    // Suy độ lệch giờ địa phương từ `Clock` khi `platform` chưa gửi bảng múi giờ.
    let c = &app.clock;
    if c.year > 0 && c.unix > 0 {
        let local_secs = day_number(c.year, c.month, c.day) * 86_400 + i64::from(c.hour) * 3_600 + i64::from(c.minute) * 60;
        let utc_minute_secs = c.unix - c.unix.rem_euclid(60);
        let diff_min = (local_secs - utc_minute_secs) / 60;
        if (-720..=840).contains(&diff_min) {
            return diff_min as i16;
        }
    }
    420
}

/// Giờ và phút đang là mấy ở `name`, kèm ngày và chênh lệch với máy này. `None` khi không rõ múi giờ.
pub fn city_now(app: &App, name: &str) -> Option<((u8, u8), String)> {
    let known = app.widgets.time.city_offsets.get(name).copied();
    let off = known.or_else(|| zones::find(name).map(|z| z.offset))?;
    let diff = i32::from(off) - i32::from(local_utc_offset(app));
    let total = i32::from(app.clock.hour) * 60 + i32::from(app.clock.minute) + diff;
    let day = match total.div_euclid(1_440) {
        ..=-1 => crate::t!("Hôm qua", "Yesterday"),
        0 => crate::t!("Hôm nay", "Today"),
        _ => crate::t!("Ngày mai", "Tomorrow"),
    };
    let minutes = total.rem_euclid(1_440);
    Some((((minutes / 60) as u8, (minutes % 60) as u8), format!("{day}, {}", diff_label(diff))))
}

fn world_clocks(app: &App) -> Face {
    let list = &app.config.world_clock.places;
    if list.is_empty() {
        return Face {
            chip: vec![Bit::Text(crate::t!("chưa chọn", "none").into(), Tone::Muted)],
            card: vec![Block::Note(crate::t!("Chưa có thành phố nào. Thêm thành phố trong Cài đặt.", "Add cities in Settings.").into())],
        };
    }

    let picked = app.widgets.time.picked_city.min(list.len().saturating_sub(1));

    let entries: Vec<_> = list
        .iter()
        .map(|name| match city_now(app, name) {
            Some((at, about)) => (zones::display_name(name), Some(at), about),
            None => (name.as_str(), None, crate::t!("Không rõ múi giờ", "Unknown time zone").to_string()),
        })
        .collect();

    let time_text = |t: Option<(u8, u8)>| t.map_or("—".into(), |(h, m)| app.config.clock.hm(h, m));
    let chip = vec![Bit::Text(entries[0].0.into(), Tone::Plain), Bit::Number(time_text(entries[0].1))];
    let sel = entries[picked].1;

    let lines = entries
        .iter()
        .enumerate()
        .map(|(i, (name, at, sub))| {
            let tone = if i == picked { Tone::Accent } else { Tone::Plain };
            Line::new(*name, time_text(*at))
                .under(sub.clone())
                .tone(tone)
                .action(Action::Widget(super::Do::Time(Do::PickCity(i))))
        })
        .collect();

    let clock = sel.map(|(h, m)| Block::Clock(h, m));
    Face { chip, card: clock.into_iter().chain([Block::Lines(lines)]).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_city_nobody_knows_has_no_time() {
        let mut app = base_app();
        app.config.world_clock.places = vec!["Tokio".into(), "Tokyo".into()];
        let f = world_clocks(&app);
        assert_eq!(f.chip[1], Bit::Number("—".into()));
        let Some(Block::Lines(l)) = f.card.last() else { panic!() };
        assert_eq!(l[0].sub, "Không rõ múi giờ");
        assert_ne!(l[1].value, "—");
        assert!(progress(&Clock::default()).card.is_empty(), "chưa có giờ thì chưa có tiến độ");
    }

    #[test]
    fn dates_go_there_and_back() {
        assert_eq!(day_number(1970, 1, 1), 0);
        assert_eq!(weekday_of(0), 3, "1/1/1970 là thứ năm");
        for day in (-200_000..200_000).step_by(37) {
            let (y, m, d) = date_of(day);
            assert_eq!(day_number(y, m, d), day);
        }
        assert_eq!((days_in(2024, 2), days_in(2026, 2), days_in(2026, 12)), (29, 28, 31));
    }

    #[test]
    fn progress_last_hour() {
        for (minute, expected) in [(0, "còn 1 giờ"), (1, "còn 59 phút"), (59, "còn 1 phút")] {
            let clock = Clock { hour: 23, minute, ..base_app().clock };
            assert!(matches!(progress(&clock).chip.last(), Some(Bit::Text(s, _)) if s == expected));
        }
    }

    #[test]
    fn progress_of_the_first_of_december() {
        let c = Clock { unix: 0, year: 2026, month: 12, day: 1, weekday: 1, hour: 12, minute: 18 };
        let Some(Block::Lines(l)) = progress(&c).card.pop() else { panic!() };
        let values: Vec<&str> = l.iter().map(|l| l.value.as_str()).collect();
        assert_eq!(values, ["51% · còn 11 giờ 42 phút", "1% · còn 30 ngày", "91% · còn 30 ngày"]);
    }

    fn base_app() -> App {
        use crate::config::Config;
        use crate::data::Saved;
        use crate::msg::{Event, Msg};
        let mut app = App::new(Config::default(), Saved::default());
        app.on(0, Msg::Event(Event::Clock(Clock {
            unix: 1_798_182_300,
            year: 2026,
            month: 12,
            day: 25,
            weekday: 4,
            hour: 14,
            minute: 5,
        })));
        app
    }

    #[test]
    fn stopwatch_counts_laps_persists_across_restart_and_only_wakes_when_visible() {
        use crate::app::Open;
        use crate::config::Config;
        use crate::msg::{Action, Card, Event, Msg, Place};
        use crate::widget::Do as WDo;

        let mut app = base_app();
        // Bắt đầu bấm giờ lúc t=1_000 ms (unix = 1_798_182_301).
        app.on(1_000, Msg::Do(0, Action::Widget(WDo::Time(Do::StopwatchStart))));
        // Không trên thanh, không mở thẻ -> không hẹn wake.
        assert_eq!(wake(&app, 1_000), None);

        // Mở thẻ bấm giờ -> hẹn wake ở giây kế tiếp.
        app.open = Some(Open { monitor: 0, place: Place::Card(Card::Widget("stopwatch")), held: true });
        assert_eq!(wake(&app, 1_200), Some(2_000));

        // Ghi vòng lúc 65_400 ms sau khi bắt đầu (1:05,4).
        app.on(66_400, Msg::Do(0, Action::Widget(WDo::Time(Do::StopwatchLap))));
        let f = face(&app, "stopwatch").expect("phải có mặt bấm giờ");
        let lines = f.card.iter().find_map(|b| match b { Block::Lines(l) => Some(l), _ => None }).expect("phải có danh sách vòng");
        assert_eq!(lines.len(), 1);
        assert!(lines[0].value.contains("1:05"), "lap: {}", lines[0].value);

        // Khởi động lại app với Saved giữ nguyên, đồng hồ chạy thêm 120 giây.
        let saved = app.saved.clone();
        let mut reopened = App::new(Config::default(), saved);
        reopened.on(5_000, Msg::Event(Event::Clock(Clock {
            unix: 1_798_182_301 + 120,
            year: 2026,
            month: 12,
            day: 25,
            weekday: 4,
            hour: 14,
            minute: 7,
        })));
        let f2 = face(&reopened, "stopwatch").unwrap();
        let hero_val = f2.card.iter().find_map(|b| match b { Block::Hero(h) => Some(h.value.clone()), _ => None }).unwrap();
        assert!(hero_val.starts_with("2:00"), "phải chạy đúng sau mở lại app: {hero_val}");

        // Dừng rồi xoá.
        reopened.on(6_000, Msg::Do(0, Action::Widget(WDo::Time(Do::StopwatchStop))));
        reopened.on(7_000, Msg::Do(0, Action::Widget(WDo::Time(Do::StopwatchReset))));
        let f3 = face(&reopened, "stopwatch").unwrap();
        assert!(!f3.card.iter().any(|b| matches!(b, Block::Lines(_))));
    }

    #[test]
    fn countdown_short_lunar_month() {
        let mut app = base_app();
        app.saved.widgets.time.countdowns.push(Countdown {
            id: 7, title: "Giao thừa".into(), day: 30, month: 12, year: Some(2024), lunar: true,
        });
        let f = countdown(&app);
        let Some(Block::Lines(rows)) = f.card.first() else { panic!("mất mốc cũ") };
        let End::Remove(remove) = rows[0].end.clone() else { panic!() };
        app.on(10, crate::msg::Msg::Do(0, remove));
        assert!(app.saved.widgets.time.countdowns.is_empty());
        assert!(parse_countdown("Giao thừa 30/12/2024 âm").is_none());
        assert!(parse_countdown("Giao thừa 29/12/2024 âm").is_some());
        assert!(parse_countdown("Giao thừa 30/12 âm").is_some());
    }

    #[test]
    fn countdown_parses_solar_and_lunar_and_removes_items() {
        use crate::msg::{Action, Msg};
        use crate::widget::Do as WDo;

        let mut app = base_app();
        app.on(10, Msg::Do(0, Action::Widget(WDo::Time(Do::CountdownAdd("Bảo vệ đồ án 15/6".into())))));
        app.on(20, Msg::Do(0, Action::Widget(WDo::Time(Do::CountdownAdd("Tết 1/1 âm".into())))));

        let f = face(&app, "countdown").expect("phải có đếm ngược");
        // Từ 25/12/2026 tới Tết 2027 (6/2/2027) là 43 ngày — gần nhất nên hiện trên chip.
        let chip: String = f.chip.iter().filter_map(|b| match b { Bit::Text(s, _) | Bit::Number(s) => Some(s.as_str()), _ => None }).collect::<Vec<_>>().join(" ");
        assert_eq!(chip, "Tết 43 ngày");

        let lines = f.card.iter().find_map(|b| match b { Block::Lines(l) => Some(l), _ => None }).unwrap();
        assert_eq!(lines.len(), 2);
        // Xoá mốc đầu.
        let crate::widget::End::Remove(remove_act) = lines[0].end.clone() else { panic!("phải có nút xoá") };
        app.on(30, Msg::Do(0, remove_act));
        let f2 = face(&app, "countdown").unwrap();
        let lines2 = f2.card.iter().find_map(|b| match b { Block::Lines(l) => Some(l), _ => None }).unwrap();
        assert_eq!(lines2.len(), 1);
        assert_eq!(lines2[0].title, "Bảo vệ đồ án");
    }

    #[test]
    fn break_widget_reminds_on_pill_without_chime_and_resets_after_5min_away() {
        use crate::app::Pill;
        use crate::msg::{Action, Effect, Event, Msg};
        use crate::widget::{Data as WData, Do as WDo};

        let mut app = base_app();
        app.config.bar.right.push("breaks".into());
        app.on(1_000, Msg::Do(0, Action::Widget(WDo::Time(Do::BreakEvery(25)))));
        let f = face(&app, "breaks").expect("phải có nghỉ mắt");
        assert!(f.card.iter().any(|b| matches!(b, Block::Choices(c) if c.len() == 4)));

        // Sau 20 phút, rời máy 5 phút (300_000 ms) -> tính là đã nghỉ, không nhắc lúc phút 25.
        app.on(1_000 + 20 * 60_000, Msg::Event(Event::Widget(WData::Time(Data::BreakIdle(300_000)))));
        let fx_no = app.on(1_000 + 26 * 60_000, Msg::Event(Event::Wake));
        assert!(!matches!(app.pill, Pill::Said(ref s) if s == "Đứng dậy một chút"));
        assert!(!fx_no.contains(&Effect::Chime));

        // Đủ 25 phút sau lần nghỉ đó -> pill báo "Đứng dậy một chút" 10 giây, không kêu.
        let due = 1_000 + 20 * 60_000 + 25 * 60_000;
        let fx_due = app.on(due, Msg::Event(Event::Wake));
        assert_eq!(app.pill, Pill::Said("Đứng dậy một chút".into()));
        assert!(!fx_due.contains(&Effect::Chime));
        // Sau 10 giây thì hết hiện.
        app.on(due + 10_000, Msg::Event(Event::Wake));
        assert_ne!(app.pill, Pill::Said("Đứng dậy một chút".into()));
    }

    #[test]
    fn cities_are_found_by_name_country_or_neighbour_with_or_without_telex() {
        let names = |q: &str, have: &[String]| zones::search(q, have).iter().map(|c| c.name).collect::<Vec<_>>();
        assert_eq!(names("lon", &[])[0], "London");
        assert_eq!(names("Nhật Bản", &[]), ["Tokyo", "Osaka"]);
        assert_eq!(names("đức", &[])[0], "Berlin");
        assert_eq!(names("texas", &[])[0], "Chicago");
        assert_eq!(names("sai gon", &[]), ["TP. Hồ Chí Minh"]);
        assert_eq!(names("Mỹ", &[]).len(), 6);
        // UniKey đang bật biến "paris" thành "pải".
        assert_eq!(names("pải", &[])[0], "Paris");
        assert_eq!(names("", &["London".into()]), ["Tokyo", "Paris", "New York", "San Francisco", "Sydney"]);
        assert!(names("tokyo", &["Tokyo".into()]).is_empty());
        assert!(names("qqqq", &[]).is_empty());
        // Bấm một dòng trong danh sách là gửi lại đúng tên nơi đó.
        for c in zones::CITIES {
            assert_eq!(names(c.name, &[])[0], c.name);
        }
    }

    #[test]
    fn world_clocks_lists_cities_shows_clock_and_relative_day_and_diff() {
        use crate::msg::{Event, Msg};
        use crate::widget::Data as WData;

        assert!(zones::CITIES.len() >= 60, "cần khoảng 60 thành phố, hiện có {}", zones::CITIES.len());
        let mut app = base_app();
        // Hà Nội UTC+7 (+420), San Francisco UTC-8 (-480), London UTC+0 (0), Tokyo UTC+9 (+540).
        app.on(
            10,
            Msg::Event(Event::Widget(WData::Time(Data::ZoneOffsets {
                local: 420,
                cities: vec![
                    ("San Francisco".into(), -480),
                    ("London".into(), 0),
                    ("Tokyo".into(), 540),
                ],
            }))),
        );
        let f = face(&app, "world_clock").expect("phải có giờ thế giới");
        // 14:05 ở VN (UTC+7) -> San Francisco (UTC-8, kém 15 giờ) là 23:05 hôm qua.
        let chip: String = f.chip.iter().filter_map(|b| match b { Bit::Text(s, _) | Bit::Number(s) => Some(s.as_str()), _ => None }).collect::<Vec<_>>().join(" ");
        assert_eq!(chip, "San Francisco 23:05");
        assert!(f.card.iter().any(|b| matches!(b, Block::Clock(23, 5))));
        let lines = f.card.iter().find_map(|b| match b { Block::Lines(l) => Some(l), _ => None }).unwrap();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].sub.contains("Hôm qua") && lines[0].sub.contains("chậm hơn 15 giờ"), "sf: {}", lines[0].sub);
        assert!(lines[1].sub.contains("Hôm nay") && lines[1].sub.contains("chậm hơn 7 giờ"), "lon: {}", lines[1].sub);
        assert!(lines[2].sub.contains("Hôm nay") && lines[2].sub.contains("nhanh hơn 2 giờ"), "tok: {}", lines[2].sub);
    }

    #[test]
    fn kept_deserializes_old_json_without_events_and_prunes_past_60_days() {
        use crate::msg::{Action, Event, Msg};
        use crate::widget::Do as WDo;

        // File state cũ chưa có trường `events`.
        let old_json = r#"{"stopwatch":{"elapsed_ms":0,"started_unix":null,"laps":[]},"countdowns":[],"break_every":50}"#;
        let kept: Kept = serde_json::from_str(old_json).expect("file cũ không có events vẫn phải đọc được");
        assert!(kept.events.is_empty());

        let mut app = base_app();
        // Thêm sự kiện đã qua 61 ngày và một sự kiện còn trong 60 ngày.
        app.saved.widgets.time.events.push(SavedEvent {
            id: 1,
            title: "Cũ quá hạn".into(),
            day: day_number(2026, 12, 25) as i32 - 61,
            minute: 14 * 60 + 5,
            minutes: 60,
            all_day: false,
        });
        app.saved.widgets.time.events.push(SavedEvent {
            id: 2,
            title: "Còn giữ".into(),
            day: day_number(2026, 12, 25) as i32 - 10,
            minute: 14 * 60 + 5,
            minutes: 60,
            all_day: false,
        });
        // Khi đồng hồ tới, sự kiện cũ quá 60 ngày bị tự bỏ.
        app.on(1_000, Msg::Event(Event::Clock(app.clock)));
        assert_eq!(app.saved.widgets.time.events.len(), 1);
        assert_eq!(app.saved.widgets.time.events[0].id, 2);

        // Chọn ngày thứ 7 (26/12/2026) trong thẻ Hôm nay rồi gõ có giờ -> thêm sự kiện ngày 26/12; không có giờ -> thêm việc.
        app.on(2_000, Msg::Do(0, Action::Widget(WDo::Time(Do::HomePickDay(2026, 12, 26)))));
        app.on(3_000, Msg::Do(0, Action::Widget(WDo::Time(Do::HomeAdd("khám răng 15h".into())))));
        assert_eq!(app.saved.widgets.time.events.len(), 2);
        let added = &app.saved.widgets.time.events[1];
        assert_eq!(added.title, "khám răng");
        assert_eq!(added.start_unix(7 * 3600), day_number(2026, 12, 26) * 86_400 + 15 * 3_600 - 7 * 3_600);
        let remove_id = added.id;

        app.on(4_000, Msg::Do(0, Action::Widget(WDo::Time(Do::HomeAdd("mua sữa".into())))));
        assert_eq!(app.saved.todos.len(), 1);
        assert_eq!(app.saved.todos[0].text, "mua sữa");

        // Xoá sự kiện vừa thêm.
        app.on(5_000, Msg::Do(0, Action::Widget(WDo::Time(Do::EventRemove(remove_id)))));
        assert_eq!(app.saved.widgets.time.events.len(), 1);

        // Sự kiện của Pilune sắp bắt đầu sau 40 phút vẫn hẹn wake lúc còn 30 phút dù không nối lịch và không đặt cụm Lịch.
        let soon_start = app.clock.unix + 40 * 60;
        app.saved.widgets.time.events.push(SavedEvent {
            id: 9,
            title: "Họp nhanh".into(),
            day: day_number(2026, 12, 25) as i32,
            minute: 14 * 60 + 45,
            minutes: 30,
            all_day: false,
        });
        let w = wake(&app, 5_000).expect("phải hẹn wake cho sự kiện Pilune");
        assert_eq!(w, app.clock_at + ((soon_start - 30 * 60 - app.clock.unix) as u64) * 1_000);
    }

    #[test]
    fn cutoff_keeps_all_of_the_sixtieth_day() {
        let mut app = base_app();
        let mut fx = vec![];
        let mut w = crate::when::parse("họp 26/10/2026 1h", &app.clock).unwrap();
        assert!(add_event(&mut app, w.clone(), &mut fx));
        assert_eq!(app.saved.widgets.time.events.len(), 1);
        fx.clear();
        w.start -= 86_400;
        assert!(!add_event(&mut app, w, &mut fx));
        assert!(fx.is_empty());
    }

    #[test]
    fn dst_wake_uses_current_offset() {
        let mut app = base_app();
        app.clock.unix += 12 * 3600;
        let w = crate::when::parse("họp 9h ngày 14/3/2027", &app.clock).unwrap();
        assert!(add_event(&mut app, w, &mut vec![]));
        let day = day_number(2027, 3, 14);
        app.clock = crate::data::Clock {
            unix: day * 86_400 + 12 * 3600,
            year: 2027, month: 3, day: 14, weekday: 6, hour: 8, minute: 0,
        };
        assert_eq!(wake(&app, 0), Some(30 * 60 * 1000));
        app.clock.minute = 30;
        app.clock.unix += 1800;
        assert_eq!(super::super::days::pill_event(&app).unwrap().starts_at, day * 86_400 + 13 * 3600);
    }
}
