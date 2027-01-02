//! Tách file iCalendar (RFC 5545) thuần Rust: nối dòng gấp, múi giờ, lặp lại và ngoại lệ.
//!
//! Chỉ trải sự kiện trong khoảng từ 1 tháng trước tới 13 tháng sau. Không ghi log hay lưu nội dung sự kiện.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use super::time::{date_of, day_number, days_in, weekday_of, zones};
use crate::data::Unix;

/// Giới hạn số lần lặp đánh giá cho một `VEVENT` để file ICS bất thường không làm treo CPU.
const MAX_RRULE_STEPS: usize = 8_000;
/// Khoảng trải sự kiện: 1 tháng trước (31 ngày) tới 13 tháng sau (396 ngày).
pub const WINDOW_BEFORE_DAYS: i64 = 31;
pub const WINDOW_AFTER_DAYS: i64 = 396;

/// Ngày giờ chưa quy đổi sang Unix (dùng làm đầu vào cho hàm đổi múi giờ).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalDateTime {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// Một lần diễn ra cụ thể của sự kiện lịch đã trải xong.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CalendarEvent {
    pub description: Arc<str>,
    pub title: String,
    pub source: String,
    pub meeting: Option<String>,
    pub location: String,
    pub all_day: bool,
    /// Ngày bắt đầu (`day_number` theo giờ địa phương).
    pub start_day: i64,
    /// Ngày kết thúc (`exclusive` khi `all_day`, `inclusive` khi có giờ).
    pub end_day: i64,
    pub start_unix: Unix,
    pub end_unix: Unix,
    /// Giờ, phút bắt đầu và kết thúc theo giờ địa phương của máy.
    pub start_hm: (u8, u8),
    pub end_hm: (u8, u8),
}

/// Đổi tên múi giờ IANA phổ biến sang tên múi giờ Windows (`TimeZoneKeyName`).
/// Nếu đầu vào đã là tên múi giờ Windows quen thuộc thì trả về chính nó.
pub fn iana_to_windows(tzid: &str) -> Option<&'static str> {
    let clean = tzid.trim().trim_matches('"');
    // Một số ứng dụng thêm tiền tố như `/mozilla.org/20050126_1/Asia/Tokyo`.
    let key = if let Some(rest) = clean.strip_prefix('/') {
        rest.split_once('/').and_then(|(_, r)| r.split_once('/')).map_or(rest, |(_, r)| r)
    } else {
        clean
    };

    let mapped = match key {
        "UTC" | "Etc/UTC" | "Etc/GMT" | "GMT" | "Z" => Some("UTC"),
        // Việt Nam và Đông Nam Á
        "Asia/Ho_Chi_Minh" | "Asia/Saigon" | "Asia/Bangkok" | "Asia/Jakarta" | "Asia/Phnom_Penh"
        | "Asia/Vientiane" => Some("SE Asia Standard Time"),
        "Asia/Singapore" | "Asia/Kuala_Lumpur" | "Asia/Manila" | "Asia/Brunei" => Some("Singapore Standard Time"),
        "Asia/Yangon" | "Asia/Rangoon" => Some("Myanmar Standard Time"),
        // Đông Á
        "Asia/Tokyo" => Some("Tokyo Standard Time"),
        "Asia/Seoul" => Some("Korea Standard Time"),
        "Asia/Shanghai" | "Asia/Hong_Kong" | "Asia/Chongqing" | "Asia/Macau" | "Asia/Beijing" => {
            Some("China Standard Time")
        }
        "Asia/Taipei" => Some("Taipei Standard Time"),
        // Nam Á và Trung Á
        "Asia/Kolkata" | "Asia/Calcutta" | "Asia/Mumbai" | "Asia/New_Delhi" => Some("India Standard Time"),
        "Asia/Dhaka" => Some("Bangladesh Standard Time"),
        "Asia/Kathmandu" | "Asia/Katmandu" => Some("Nepal Standard Time"),
        "Asia/Karachi" => Some("Pakistan Standard Time"),
        "Asia/Tashkent" => Some("West Asia Standard Time"),
        // Trung Đông và Châu Phi
        "Asia/Dubai" | "Asia/Muscat" => Some("Arabian Standard Time"),
        "Asia/Riyadh" | "Asia/Kuwait" => Some("Arab Standard Time"),
        "Asia/Tehran" => Some("Iran Standard Time"),
        "Asia/Jerusalem" => Some("Israel Standard Time"),
        "Africa/Cairo" => Some("Egypt Standard Time"),
        "Africa/Johannesburg" => Some("South Africa Standard Time"),
        "Africa/Nairobi" => Some("E. Africa Standard Time"),
        "Africa/Lagos" => Some("W. Central Africa Standard Time"),
        "Africa/Casablanca" => Some("Morocco Standard Time"),
        // Châu Âu
        "Europe/London" | "Europe/Dublin" | "Europe/Lisbon" | "Europe/Belfast" => Some("GMT Standard Time"),
        "Atlantic/Reykjavik" => Some("Greenwich Standard Time"),
        "Europe/Paris" | "Europe/Madrid" | "Europe/Brussels" | "Europe/Copenhagen" => Some("Romance Standard Time"),
        "Europe/Berlin" | "Europe/Amsterdam" | "Europe/Rome" | "Europe/Zurich" | "Europe/Vienna"
        | "Europe/Stockholm" | "Europe/Oslo" => Some("W. Europe Standard Time"),
        "Europe/Prague" | "Europe/Budapest" | "Europe/Belgrade" => Some("Central Europe Standard Time"),
        "Europe/Warsaw" | "Europe/Zagreb" => Some("Central European Standard Time"),
        "Europe/Athens" | "Europe/Bucharest" => Some("GTB Standard Time"),
        "Europe/Helsinki" | "Europe/Kyiv" | "Europe/Kiev" | "Europe/Sofia" | "Europe/Tallinn" | "Europe/Riga"
        | "Europe/Vilnius" => Some("FLE Standard Time"),
        "Europe/Istanbul" | "Asia/Istanbul" => Some("Turkey Standard Time"),
        "Europe/Moscow" => Some("Russian Standard Time"),
        // Châu Mỹ
        "America/New_York" | "America/Toronto" | "America/Detroit" | "America/Boston" | "America/Miami"
        | "US/Eastern" => Some("Eastern Standard Time"),
        "America/Chicago" | "America/Winnipeg" | "America/Dallas" | "US/Central" => Some("Central Standard Time"),
        "America/Mexico_City" => Some("Central Standard Time (Mexico)"),
        "America/Denver" | "America/Edmonton" | "US/Mountain" => Some("Mountain Standard Time"),
        "America/Phoenix" => Some("US Mountain Standard Time"),
        "America/Los_Angeles" | "America/Vancouver" | "America/Seattle" | "US/Pacific" => Some("Pacific Standard Time"),
        "America/Anchorage" => Some("Alaskan Standard Time"),
        "Pacific/Honolulu" | "US/Hawaii" => Some("Hawaiian Standard Time"),
        "America/Sao_Paulo" => Some("E. South America Standard Time"),
        "America/Argentina/Buenos_Aires" | "America/Buenos_Aires" => Some("Argentina Standard Time"),
        "America/Santiago" => Some("Pacific SA Standard Time"),
        "America/Bogota" | "America/Lima" => Some("SA Pacific Standard Time"),
        // Châu Đại Dương
        "Australia/Sydney" | "Australia/Melbourne" | "Australia/Canberra" => Some("AUS Eastern Standard Time"),
        "Australia/Brisbane" => Some("E. Australia Standard Time"),
        "Australia/Perth" => Some("W. Australia Standard Time"),
        "Australia/Adelaide" => Some("Cen. Australia Standard Time"),
        "Pacific/Auckland" => Some("New Zealand Standard Time"),
        _ => None,
    };
    if mapped.is_some() {
        return mapped;
    }
    // Outlook và Exchange thường đặt thẳng tên múi giờ Windows trong TZID.
    zones::CITIES.iter().find(|c| c.tz.eq_ignore_ascii_case(key)).map(|c| c.tz)
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum DtTz {
    Utc,
    Floating,
    Tzid(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct IcsTime {
    all_day: bool,
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
    tz: DtTz,
}

impl IcsTime {
    fn day_num(&self) -> i64 {
        day_number(self.year, self.month, self.day)
    }

    fn to_unix(&self, tz_to_unix: &dyn Fn(Option<&str>, LocalDateTime) -> Option<Unix>) -> Unix {
        let (h, m, s) = if self.all_day { (0, 0, 0) } else { (self.hour, self.minute, self.second) };
        let dt = LocalDateTime { year: self.year, month: self.month, day: self.day, hour: h, minute: m, second: s };
        match &self.tz {
            DtTz::Utc => {
                self.day_num() * 86_400 + i64::from(h) * 3_600 + i64::from(m) * 60 + i64::from(s)
            }
            DtTz::Floating => tz_to_unix(None, dt)
                .unwrap_or_else(|| self.day_num() * 86_400 + i64::from(h) * 3_600 + i64::from(m) * 60 + i64::from(s)),
            DtTz::Tzid(tz) => {
                tz_to_unix(Some(tz), dt)
                    .or_else(|| tz_to_unix(None, dt))
                    .unwrap_or_else(|| self.day_num() * 86_400 + i64::from(h) * 3_600 + i64::from(m) * 60 + i64::from(s))
            }
        }
    }

    fn on_date(&self, y: i32, m: u8, d: u8) -> Self {
        Self { year: y, month: m, day: d, ..self.clone() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Clone, Debug)]
struct RRule {
    freq: Freq,
    interval: u32,
    count: Option<u32>,
    until: Option<IcsTime>,
    byday: Vec<(Option<i8>, u8)>,
    bymonthday: Vec<i8>,
    bymonth: Vec<u8>,
    bysetpos: Vec<i16>,
    wkst: u8,
}

enum PeriodEnd {
    Time(IcsTime),
    Duration(i64, i64),
}

fn duration_days(raw: &str) -> i64 {
    parse_duration(raw.split_once('T').map_or(raw, |(date, _)| date)).unwrap_or(0).max(0) / 86400
}

#[derive(Default)]
struct RawEvent {
    description: Arc<str>,
    uid: String,
    summary: String,
    meeting: Option<String>,
    location: String,
    cancelled: bool,
    dtstart: Option<IcsTime>,
    dtend: Option<IcsTime>,
    duration_secs: Option<i64>,
    calendar_days: i64,
    rdates: Vec<(IcsTime, Option<PeriodEnd>)>,
    rrule: Option<RRule>,
    exdates: Vec<IcsTime>,
    recurrence_id: Option<IcsTime>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum OccurKey {
    Day(i64),
    Unix(Unix),
}

fn occur_key(
    t: &IcsTime,
    master_all_day: bool,
    tz_to_unix: &dyn Fn(Option<&str>, LocalDateTime) -> Option<Unix>,
) -> OccurKey {
    if master_all_day || t.all_day {
        OccurKey::Day(t.day_num())
    } else {
        OccurKey::Unix(t.to_unix(tz_to_unix))
    }
}

/// Tách nội dung ICS và trải các sự kiện trong khoảng `[today_day - 31, today_day + 396]`.
///
/// - `tz_to_unix(win_tz, dt)` đổi giờ địa phương của múi giờ `win_tz` (`None` là giờ máy) sang `Unix`.
/// - `unix_to_local(unix)` đổi `Unix` sang `(day_number, hour, minute)` theo giờ máy.
pub fn parse_and_expand(
    text: &str,
    source: &str,
    today_day: i64,
    tz_to_unix: &dyn Fn(Option<&str>, LocalDateTime) -> Option<Unix>,
    unix_to_local: &dyn Fn(Unix) -> (i64, u8, u8),
) -> Vec<CalendarEvent> {
    let raw_events = parse_raw_events(text);
    let win_start = today_day - WINDOW_BEFORE_DAYS;
    let win_end = today_day + WINDOW_AFTER_DAYS;

    let zones = zone_transitions(text, win_end + 2);
    let resolve = |name: Option<&str>, dt: LocalDateTime| {
        if let Some(zone) = name.and_then(|id| zones.get(id)) {
            let local = day_number(dt.year, dt.month, dt.day) * 86400
                + i64::from(dt.hour)*3600 + i64::from(dt.minute)*60 + i64::from(dt.second);
            let offset = zone.range(..=local).next_back().map(|(_, &(_, to))| to)
                .or_else(|| zone.first_key_value().map(|(_, &(from, _))| from));
            if let Some(offset) = offset { return Some(local - offset); }
        }
        tz_to_unix(name.and_then(iana_to_windows), dt)
    };
    let tz_to_unix = &resolve;

    // Thu thập các RECURRENCE-ID theo UID để loại phiên bản tương ứng khỏi sự kiện gốc (kể cả khi bản ghi đè bị CANCELLED).
    let mut overrides: HashMap<&str, Vec<IcsTime>> = HashMap::new();
    for ev in &raw_events {
        if !ev.uid.is_empty()
            && let Some(rid) = &ev.recurrence_id
        {
            overrides.entry(ev.uid.as_str()).or_default().push(rid.clone());
        }
    }

    let mut out = Vec::new();
    for ev in &raw_events {
        if ev.cancelled {
            continue;
        }
        let Some(start) = &ev.dtstart else { continue };
        let title = if ev.summary.is_empty() { crate::t!("(Không tiêu đề)", "(Untitled)").to_string() } else { ev.summary.clone() };

        // Độ dài sự kiện: ưu tiên DTEND, sau đó DURATION, cuối cùng mặc định theo RFC 5545.
        let (all_day_span, dur_secs) = if start.all_day {
            let span = if let Some(end) = &ev.dtend {
                (end.day_num() - start.day_num()).max(1)
            } else if let Some(secs) = ev.duration_secs {
                (secs / 86_400).max(1)
            } else {
                1
            };
            (span, span * 86_400)
        } else {
            let secs = if let Some(end) = &ev.dtend {
                (end.to_unix(tz_to_unix) - start.to_unix(tz_to_unix)).max(0)
            } else {
                ev.duration_secs.unwrap_or(0).max(0)
            };
            (0, secs)
        };

        let emit_one = |occ: &IcsTime, period: Option<&PeriodEnd>, out: &mut Vec<CalendarEvent>| {
            if start.all_day {
                let s_day = occ.day_num();
                let e_day = s_day + all_day_span;
                if e_day <= win_start || s_day > win_end {
                    return;
                }
                let s_unix = occ.to_unix(tz_to_unix);
                let (ey, em, ed) = date_of(e_day);
                let e_unix = occ.on_date(ey, em, ed).to_unix(tz_to_unix);
                out.push(CalendarEvent {
                    title: title.clone(),
                    source: source.to_string(),
                    description: ev.description.clone(),
                    location: ev.location.clone(),
                    meeting: ev.meeting.clone(),
                    all_day: true,
                    start_day: s_day,
                    end_day: e_day,
                    start_unix: s_unix,
                    end_unix: e_unix,
                    start_hm: (0, 0),
                    end_hm: (0, 0),
                });
            } else {
                let s_unix = occ.to_unix(tz_to_unix);
                let finish = |days: i64, secs: i64| {
                    if days == 0 { return s_unix.saturating_add(secs); }
                    let (y,m,d) = date_of(occ.day_num() + days);
                    occ.on_date(y,m,d).to_unix(tz_to_unix).saturating_add(secs - days * 86400)
                };
                let e_unix = match period {
                    Some(PeriodEnd::Time(t)) => t.to_unix(tz_to_unix),
                    Some(PeriodEnd::Duration(days, secs)) => finish(*days, *secs),
                    None if ev.dtend.is_none() => finish(ev.calendar_days, dur_secs),
                    None => s_unix.saturating_add(dur_secs),
                };
                if e_unix < s_unix { return; }
                let (s_day, sh, sm) = unix_to_local(s_unix);
                let (e_day, eh, em) = unix_to_local(e_unix);
                if e_day < win_start || s_day > win_end {
                    return;
                }
                out.push(CalendarEvent {
                    title: title.clone(),
                    source: source.to_string(),
                    description: ev.description.clone(),
                    location: ev.location.clone(),
                    meeting: ev.meeting.clone(),
                    all_day: false,
                    start_day: s_day,
                    end_day: e_day,
                    start_unix: s_unix,
                    end_unix: e_unix,
                    start_hm: (sh, sm),
                    end_hm: (eh, em),
                });
            }
        };

        if ev.recurrence_id.is_some() {
            emit_one(start, None, &mut out);
            continue;
        }

        let mut excluded: HashSet<OccurKey> = ev
            .exdates
            .iter()
            .map(|t| occur_key(t, start.all_day, tz_to_unix))
            .collect();
        if let Some(rids) = overrides.get(ev.uid.as_str()) {
            for rid in rids {
                excluded.insert(occur_key(rid, start.all_day, tz_to_unix));
            }
        }

        // Hợp theo thời điểm. RDATE không tiêu hao COUNT và có thể có độ dài riêng.
        for (occ, end) in &ev.rdates {
            if excluded.insert(occur_key(occ, start.all_day, tz_to_unix)) {
                emit_one(occ, end.as_ref(), &mut out);
            }
        }
        if excluded.insert(occur_key(start, start.all_day, tz_to_unix)) {
            emit_one(start, None, &mut out);
        }
        let Some(rrule) = &ev.rrule else { continue };
        let until_unix = rrule.until.as_ref().map(|u| {
            // UNTIL không ghi múi giờ thì tính theo múi giờ của chính sự kiện.
            let mut u = u.clone();
            if u.tz == DtTz::Floating {
                u.tz = start.tz.clone();
            }
            if u.all_day {
                // UNTIL dạng ngày bao gồm hết cả ngày đó.
                let (ny, nm, nd) = date_of(u.day_num() + 1);
                u.on_date(ny, nm, nd).to_unix(tz_to_unix) - 1
            } else {
                u.to_unix(tz_to_unix)
            }
        });
        // Cộng 1 ngày vào `until_day` vì UNTIL UTC có thể lệch ngày so với giờ gốc trước khi so chính xác theo Unix.
        let until_day = rrule.until.as_ref().map(|u| u.day_num() + 1);

        // Chừa biên 2 ngày do chênh múi giờ giữa giờ gốc sự kiện và giờ máy.
        let hard_end_day = win_end + 2;
        let candidates = expand_rrule(start, rrule, win_start - 2, hard_end_day, until_day);
        let mut seen_count = 0u32;
        for (y, m, d) in candidates {
            let occ = start.on_date(y, m, d);
            if let Some(limit) = until_unix
                && occ.to_unix(tz_to_unix) > limit
            {
                break;
            }
            if let Some(max) = rrule.count {
                if seen_count >= max {
                    break;
                }
                seen_count += 1;
            }
            if excluded.contains(&occur_key(&occ, start.all_day, tz_to_unix)) {
                continue;
            }
            emit_one(&occ, None, &mut out);
        }
    }

    out.sort_by(|a, b| {
        a.start_unix
            .cmp(&b.start_unix)
            .then_with(|| b.all_day.cmp(&a.all_day))
            .then_with(|| a.title.cmp(&b.title))
    });
    out
}

/// Phiên bản gọn cho môi trường thuần Rust (không gọi Windows): dùng bảng độ lệch chuẩn và `local_offset_min`.
pub fn parse_and_expand_fixed(text: &str, source: &str, today_day: i64, local_offset_min: i16) -> Vec<CalendarEvent> {
    let tz_to_unix = |win_tz: Option<&str>, dt: LocalDateTime| -> Option<Unix> {
        let off = match win_tz {
            Some("UTC") => 0i64,
            Some(w) => i64::from(zones::CITIES.iter().find(|c| c.tz == w).map_or(local_offset_min, |c| c.offset)),
            None => i64::from(local_offset_min),
        };
        let secs = day_number(dt.year, dt.month, dt.day) * 86_400
            + i64::from(dt.hour) * 3_600
            + i64::from(dt.minute) * 60
            + i64::from(dt.second);
        Some(secs - off * 60)
    };
    let unix_to_local = |u: Unix| -> (i64, u8, u8) {
        let local = u + i64::from(local_offset_min) * 60;
        let day = local.div_euclid(86_400);
        let rem = local.rem_euclid(86_400);
        (day, (rem / 3_600) as u8, ((rem % 3_600) / 60) as u8)
    };
    parse_and_expand(text, source, today_day, &tz_to_unix, &unix_to_local)
}

// ---- Tách dòng và thuộc tính ICS ----

fn unfold(text: &str) -> Vec<String> {
    let src = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines: Vec<String> = Vec::new();
    for raw in src.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(rest) = line.strip_prefix([' ', '\t']) {
            if let Some(prev) = lines.last_mut() {
                prev.push_str(rest);
            }
        } else if !line.is_empty() {
            lines.push(line.to_string());
        }
    }
    lines
}

struct ContentLine<'a> {
    name: String,
    params: Vec<(String, String)>,
    value: &'a str,
}

fn split_content_line(line: &str) -> Option<ContentLine<'_>> {
    let mut in_quote = false;
    let mut colon = None;
    for (i, b) in line.bytes().enumerate() {
        match b {
            b'"' => in_quote = !in_quote,
            b':' if !in_quote => {
                colon = Some(i);
                break;
            }
            _ => {}
        }
    }
    let idx = colon?;
    let head = &line[..idx];
    let val = &line[idx + 1..];

    let mut parts = Vec::new();
    let mut start = 0;
    in_quote = false;
    for (i, b) in head.bytes().enumerate() {
        match b {
            b'"' => in_quote = !in_quote,
            b';' if !in_quote => {
                parts.push(&head[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&head[start..]);

    let name = parts.first()?.trim().to_ascii_uppercase();
    let params = parts[1..]
        .iter()
        .filter_map(|p| {
            let (k, v) = p.split_once('=')?;
            Some((k.trim().to_ascii_uppercase(), v.trim().trim_matches('"').to_string()))
        })
        .collect();
    Some(ContentLine { name, params, value: val })
}

fn unescape_text(raw: &str) -> String {
    unescape(raw, false)
}

fn unescape(raw: &str, multiline: bool) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('n' | 'N') => out.push(if multiline { '\n' } else { ' ' }),
                Some('\\') => out.push('\\'),
                Some(',') => out.push(','),
                Some(';') => out.push(';'),
                Some(other) => out.push(other),
                None => {}
            }
        } else if ch == '\t' {
            out.push(' ');
        } else {
            out.push(ch);
        }
    }
    if multiline {
        out.trim().to_owned()
    } else {
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

fn param<'a>(params: &'a [(String, String)], key: &str) -> Option<&'a str> {
    params.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

fn utc_offset(raw: &str) -> Option<i64> {
    if !raw.is_ascii() || !matches!(raw.len(), 5 | 7) { return None; }
    let sign = match raw.as_bytes()[0] { b'+' => 1, b'-' => -1, _ => return None };
    let h = raw[1..3].parse::<u8>().ok()?;
    let m = raw[3..5].parse::<u8>().ok()?;
    let s = if raw.len() == 7 { raw[5..].parse::<u8>().ok()? } else { 0 };
    if h > 23 || m > 59 || s > 59 { return None; }
    Some(sign * (i64::from(h)*3600 + i64::from(m)*60 + i64::from(s)))
}

type Transitions = std::collections::BTreeMap<i64, (i64, i64)>;

fn zone_transitions(text: &str, end: i64) -> HashMap<String, Transitions> {
    let mut zones = HashMap::new();
    if !text.to_ascii_uppercase().contains("BEGIN:VTIMEZONE") { return zones; }
    let mut zone = None;
    let mut start = None;
    let mut rule: Option<RRule> = None;
    let mut extra = Vec::new();
    let (mut from, mut to) = (None, None);
    let mut remaining = MAX_RRULE_STEPS;
    for line in unfold(text) {
        let Some(ContentLine { name, value, .. }) = split_content_line(&line) else { continue };
        match name.as_str() {
            "BEGIN" if value.eq_ignore_ascii_case("VTIMEZONE") => zone = Some(String::new()),
            "END" if value.eq_ignore_ascii_case("VTIMEZONE") => zone = None,
            _ if zone.is_none() => continue,
            "TZID" => zone = Some(value.trim().to_owned()),
            "BEGIN" => {
                start = None;
                rule = None;
                extra.clear();
                from = None;
                to = None;
            }
            "DTSTART" => start = parse_dt(value, None, false),
            "TZOFFSETFROM" => from = utc_offset(value),
            "TZOFFSETTO" => to = utc_offset(value),
            "RRULE" => rule = parse_rrule(value),
            "RDATE" => extra.extend(value.split(',').filter_map(|v| parse_dt(v, None, false)).take(remaining.saturating_sub(extra.len()))),
            "END" if value.eq_ignore_ascii_case("STANDARD") || value.eq_ignore_ascii_case("DAYLIGHT") => {
                let (Some(id), Some(base), Some(offset)) = (&zone, &start, to) else { continue };
                let before = from.unwrap_or(offset);
                let transitions = zones.entry(id.clone()).or_insert_with(Transitions::new);
                let local = |t: &IcsTime| t.to_unix(&|_, _| None);
                let mut add = |t: &IcsTime| {
                    if remaining > 0 {
                        transitions.insert(local(t), (before, offset));
                        remaining -= 1;
                    }
                };
                add(base);
                for t in &extra { add(t); }
                if let Some(r) = &rule {
                    let until = r.until.as_ref().map(|t| local(t) + if t.tz == DtTz::Utc { before } else { 0 });
                    for (y,m,d) in expand_rrule(base, r, base.day_num(), end, until.map(|u| u.div_euclid(86400))) {
                        let t = base.on_date(y,m,d);
                        if until.is_none_or(|u| local(&t) <= u) { add(&t); }
                    }
                }
                if remaining == 0 { break; }
            }
            _ => {}
        }
    }
    zones
}

fn meeting_url(text:&str)->Option<String>{
    text.split(|c:char|c.is_whitespace()||"<>\"'()".contains(c)).find_map(|word|{
        let url=word.trim_end_matches([',',';','.']);
        let (host,path)=url.strip_prefix("https://")?.split_once('/')?;
        if path.is_empty() || url.len()>2048 || url.contains('\\') || url.chars().any(char::is_control){return None;}
        let host=host.to_ascii_lowercase();
        let valid=host.split('.').all(|part|!part.is_empty() && !part.starts_with('-') && !part.ends_with('-') &&
            part.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'));
        let allowed=matches!(host.as_str(),"meet.google.com"|"zoom.us"|"zoom.com"|"teams.microsoft.com"|"teams.live.com"|"teams.cloud.microsoft"|"webex.com"|"meet.jit.si"|"whereby.com")
            || [".zoom.us",".zoom.com",".webex.com",".whereby.com"].iter().any(|s|host.ends_with(s));
        (valid&&allowed).then(||url.to_owned())
    })
}

#[test]
fn meeting_hosts(){
    for key in ["LOCATION","DESCRIPTION","X-GOOGLE-CONFERENCE","CONFERENCE;VALUE=URI"]{
        let ics=format!("BEGIN:VEVENT\r\n{key}:https://meet.google.com/demo\r\nEND:VEVENT\r\n");
        assert_eq!(parse_raw_events(&ics)[0].meeting.as_deref(),Some("https://meet.google.com/demo"));
    }
    for host in ["meet.google.com","us02.zoom.us","teams.microsoft.com","team.webex.com","meet.jit.si","whereby.com"]{
        assert!(meeting_url(&format!("Join https://{host}/demo")).is_some());
    }
    for url in ["http://meet.google.com/demo","https://meet.google.com.evil.com/a","https://evil@zoom.us/j","https://evilzoom.us/j","https://zoom.us:444/j","https://evil.com\\.zoom.us/a"]{assert!(meeting_url(url).is_none());}
}

fn parse_raw_events(text: &str) -> Vec<RawEvent> {
    let mut out = Vec::new();
    let mut cur: Option<RawEvent> = None;
    let mut sub_depth = 0u32;

    for line in unfold(text) {
        let Some(ContentLine { name, params, value: val }) = split_content_line(&line) else { continue };
        match name.as_str() {
            "BEGIN" => {
                let kind = val.trim().to_ascii_uppercase();
                if kind == "VEVENT" && cur.is_none() {
                    cur = Some(RawEvent::default());
                    sub_depth = 0;
                } else if cur.is_some() {
                    // Bỏ qua VALARM và các khối lồng bên trong VEVENT.
                    sub_depth += 1;
                }
            }
            "END" => {
                let kind = val.trim().to_ascii_uppercase();
                if cur.is_some() {
                    if sub_depth > 0 {
                        sub_depth -= 1;
                    } else if kind == "VEVENT"
                        && let Some(ev) = cur.take()
                    {
                        out.push(ev);
                    }
                }
            }
            _ if sub_depth == 0 => {
                let Some(ev) = cur.as_mut() else { continue };
                let tzid = param(&params, "TZID");
                let force_date = param(&params, "VALUE").is_some_and(|v| v.eq_ignore_ascii_case("DATE"));
                match name.as_str() {
                    "UID" => ev.uid = val.trim().to_string(),
                    "SUMMARY" => ev.summary = unescape_text(val),
                    "LOCATION" => {
                        ev.location=unescape_text(val);
                        if ev.meeting.is_none(){ev.meeting=meeting_url(&ev.location);}
                    }
                    "DESCRIPTION" | "URL" | "CONFERENCE" | "X-GOOGLE-CONFERENCE" | "HANGOUTLINK" => {
                        let value = unescape(val, name == "DESCRIPTION");
                        if let Some(url) = meeting_url(&value) { ev.meeting = Some(url); }
                        if name == "DESCRIPTION" || (name == "URL" && ev.description.is_empty() && ev.meeting.is_none()) {
                            // Share the text across recurring instances, keeping it in memory only.
                            ev.description = value.into();
                        }
                    }
                    "STATUS" => ev.cancelled = val.trim().eq_ignore_ascii_case("CANCELLED"),
                    "DTSTART" => ev.dtstart = parse_dt(val, tzid, force_date),
                    "DTEND" => ev.dtend = parse_dt(val, tzid, force_date),
                    "DURATION" => {
                        ev.duration_secs = parse_duration(val);
                        ev.calendar_days = duration_days(val);
                    }
                    "RDATE" => {
                        for item in val.split(',').take(MAX_RRULE_STEPS.saturating_sub(ev.rdates.len())) {
                            let (date, end) = match item.split_once('/') {
                                Some((date, finish)) => {
                                    let end = parse_dt(finish, tzid, false).map(PeriodEnd::Time)
                                        .or_else(|| parse_duration(finish).map(|secs| PeriodEnd::Duration(duration_days(finish), secs)));
                                    if end.is_none() { continue; }
                                    (date, end)
                                }
                                None => (item, None),
                            };
                            if let Some(t) = parse_dt(date, tzid, force_date) {
                                ev.rdates.push((t, end));
                            }
                        }
                    }
                    "RRULE" => ev.rrule = parse_rrule(val),
                    "RECURRENCE-ID" => ev.recurrence_id = parse_dt(val, tzid, force_date),
                    "EXDATE" => {
                        for item in val.split(',') {
                            if let Some(t) = parse_dt(item, tzid, force_date) {
                                ev.exdates.push(t);
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    out
}

fn parse_dt(raw: &str, tzid: Option<&str>, force_date: bool) -> Option<IcsTime> {
    let s = raw.trim();
    if s.len() < 8 {
        return None;
    }
    let year: i32 = s.get(0..4)?.parse().ok()?;
    let month: u8 = s.get(4..6)?.parse().ok()?;
    let day: u8 = s.get(6..8)?.parse().ok()?;
    if !(1..=12).contains(&month) || day == 0 || day > days_in(year, month) {
        return None;
    }
    if force_date || s.len() == 8 {
        return Some(IcsTime { all_day: true, year, month, day, hour: 0, minute: 0, second: 0, tz: DtTz::Floating });
    }
    if s.as_bytes().get(8) != Some(&b'T') || s.len() < 15 {
        return None;
    }
    let hour: u8 = s.get(9..11)?.parse().ok()?;
    let minute: u8 = s.get(11..13)?.parse().ok()?;
    let second: u8 = s.get(13..15)?.parse().ok()?;
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let tz = if s.ends_with('Z') || s.ends_with('z') {
        DtTz::Utc
    } else if let Some(t) = tzid {
        DtTz::Tzid(t.to_string())
    } else {
        DtTz::Floating
    };
    Some(IcsTime { all_day: false, year, month, day, hour, minute, second: second.min(59), tz })
}

fn parse_duration(raw: &str) -> Option<i64> {
    let mut s = raw.trim();
    let sign = if let Some(rest) = s.strip_prefix('-') {
        s = rest;
        -1i64
    } else if let Some(rest) = s.strip_prefix('+') {
        s = rest;
        1i64
    } else {
        1i64
    };
    let s = s.strip_prefix('P')?;
    let mut total = 0i64;
    let mut num = 0i64;
    let mut has_digit = false;
    let mut in_time = false;
    for ch in s.chars() {
        if ch.is_ascii_digit() {
            num = num.saturating_mul(10).saturating_add(i64::from(ch as u8 - b'0'));
            has_digit = true;
        } else if ch == 'T' {
            in_time = true;
        } else {
            if !has_digit {
                return None;
            }
            let mult = match (in_time, ch) {
                (false, 'W') => 7 * 86_400,
                (false, 'D') => 86_400,
                (true, 'H') => 3_600,
                (true, 'M') => 60,
                (true, 'S') => 1,
                _ => return None,
            };
            total = total.saturating_add(num.saturating_mul(mult));
            num = 0;
            has_digit = false;
        }
    }
    Some(sign * total)
}

fn parse_weekday(s: &str) -> Option<u8> {
    match s {
        "MO" => Some(0),
        "TU" => Some(1),
        "WE" => Some(2),
        "TH" => Some(3),
        "FR" => Some(4),
        "SA" => Some(5),
        "SU" => Some(6),
        _ => None,
    }
}

fn parse_rrule(raw: &str) -> Option<RRule> {
    let mut freq = None;
    let mut interval = 1u32;
    let mut count = None;
    let mut until = None;
    let mut byday = Vec::new();
    let mut bymonthday = Vec::new();
    let mut bymonth = Vec::new();
    let mut bysetpos = Vec::new();
    let mut wkst = 0u8;

    for part in raw.trim().split(';') {
        let Some((k, v)) = part.split_once('=') else { continue };
        let k = k.trim().to_ascii_uppercase();
        let v = v.trim();
        match k.as_str() {
            "FREQ" => {
                freq = match v.to_ascii_uppercase().as_str() {
                    "DAILY" => Some(Freq::Daily),
                    "WEEKLY" => Some(Freq::Weekly),
                    "MONTHLY" => Some(Freq::Monthly),
                    "YEARLY" => Some(Freq::Yearly),
                    _ => return None,
                };
            }
            "INTERVAL" => interval = v.parse::<u32>().ok().unwrap_or(1).max(1),
            "COUNT" => count = v.parse::<u32>().ok(),
            "UNTIL" => until = parse_dt(v, None, false),
            "WKST" => {
                if let Some(w) = parse_weekday(&v.to_ascii_uppercase()) {
                    wkst = w;
                }
            }
            "BYDAY" => {
                for item in v.split(',') {
                    let up = item.trim().to_ascii_uppercase();
                    if up.len() < 2 || !up.is_ascii() {
                        continue;
                    }
                    let (prefix, wd_str) = up.split_at(up.len() - 2);
                    let Some(wd) = parse_weekday(wd_str) else { continue };
                    let nth = if prefix.is_empty() {
                        None
                    } else {
                        match prefix.parse::<i8>() {
                            Ok(n) if n != 0 && (-53..=53).contains(&n) => Some(n),
                            _ => continue,
                        }
                    };
                    byday.push((nth, wd));
                }
            }
            "BYMONTHDAY" => {
                for item in v.split(',') {
                    if let Ok(d) = item.trim().parse::<i8>()
                        && d != 0
                        && (-31..=31).contains(&d)
                    {
                        bymonthday.push(d);
                    }
                }
            }
            "BYSETPOS" => {
                bysetpos = v.split(',').filter_map(|s| s.trim().parse::<i16>().ok())
                    .filter(|p| *p != 0 && (-366..=366).contains(p)).collect();
                bysetpos.sort_unstable();
                bysetpos.dedup();
            }
            "BYMONTH" => {
                for item in v.split(',') {
                    if let Ok(m) = item.trim().parse::<u8>()
                        && (1..=12).contains(&m)
                    {
                        bymonth.push(m);
                    }
                }
            }
            _ => {}
        }
    }

    Some(RRule { freq: freq?, interval, count, until, byday, bymonthday, bymonth, bysetpos, wkst })
}

// ---- Trải RRULE ----

fn expand_rrule(
    start: &IcsTime,
    rule: &RRule,
    win_start: i64,
    win_end: i64,
    until_day: Option<i64>,
) -> Vec<(i32, u8, u8)> {
    let stop_day = until_day.map_or(win_end, |u| u.min(win_end));
    let start_dn = start.day_num();
    if start_dn > stop_day {
        return Vec::new();
    }
    let need_from_start = rule.count.is_some();
    let max_out = rule.count.map_or(MAX_RRULE_STEPS, |c| (c as usize).min(MAX_RRULE_STEPS));
    let mut out = Vec::new();
    let mut steps = 0usize;

    // Đánh số trên cả kỳ, kể cả phần đứng trước DTSTART hoặc sau UNTIL.
    let add_period = |days: Vec<i64>, out: &mut Vec<_>| {
        let len = days.len() as i16;
        for (i, day) in days.into_iter().enumerate() {
            let pos = i as i16;
            if !rule.bysetpos.is_empty() && rule.bysetpos.binary_search(&(pos + 1)).is_err()
                && rule.bysetpos.binary_search(&(pos - len)).is_err() {
                continue;
            }
            if day >= start_dn && day <= stop_day && out.len() < max_out {
                out.push(date_of(day));
            }
        }
    };
    match rule.freq {
        Freq::Daily => {
            let step = i64::from(rule.interval);
            let mut cur = if !need_from_start && start_dn < win_start {
                let jump = (win_start - start_dn) / step;
                start_dn + jump * step
            } else {
                start_dn
            };
            while cur <= stop_day && out.len() < max_out && steps < MAX_RRULE_STEPS {
                steps += 1;
                let (y, m, d) = date_of(cur);
                if matches_filters(y, m, d, rule) {
                    add_period(vec![cur], &mut out);
                }
                cur += step;
            }
        }
        Freq::Weekly => {
            let wdays: Vec<u8> = if rule.byday.is_empty() {
                vec![weekday_of(start_dn)]
            } else {
                rule.byday.iter().map(|(_, wd)| *wd).collect()
            };
            let week_step = i64::from(rule.interval) * 7;
            let start_week = start_dn - i64::from((weekday_of(start_dn) + 7 - rule.wkst) % 7);
            let mut week = if !need_from_start && start_week + 6 < win_start {
                let jump = (win_start - start_week) / week_step;
                start_week + jump * week_step
            } else {
                start_week
            };
            while week <= stop_day && out.len() < max_out && steps < MAX_RRULE_STEPS {
                steps += 1;
                let mut days_in_week = BTreeSet::new();
                for &wd in &wdays {
                    let off = i64::from((wd + 7 - rule.wkst) % 7);
                    let dn = week + off;
                    let (y, m, d) = date_of(dn);
                    if (rule.bymonth.is_empty() || rule.bymonth.contains(&m))
                        && (rule.bymonthday.is_empty() || matches_monthday(y, m, d, &rule.bymonthday))
                    {
                        days_in_week.insert(dn);
                    }
                }
                add_period(days_in_week.into_iter().collect(), &mut out);
                week += week_step;
            }
        }
        Freq::Monthly => {
            let step = i64::from(rule.interval);
            let mut ym = i64::from(start.year) * 12 + i64::from(start.month) - 1;
            if !need_from_start && start_dn < win_start {
                let (wy, wm, _) = date_of(win_start);
                let target_ym = i64::from(wy) * 12 + i64::from(wm) - 1;
                if target_ym > ym {
                    ym += ((target_ym - ym) / step) * step;
                }
            }
            while out.len() < max_out && steps < MAX_RRULE_STEPS {
                steps += 1;
                let y = ym.div_euclid(12) as i32;
                let m = (ym.rem_euclid(12) + 1) as u8;
                if day_number(y, m, 1) > stop_day {
                    break;
                }
                if rule.bymonth.is_empty() || rule.bymonth.contains(&m) {
                    let days = days_matching_in_month(y, m, start.day, &rule.byday, &rule.bymonthday);
                    add_period(days.into_iter().map(|d| day_number(y,m,d)).collect(), &mut out);
                }
                ym += step;
            }
        }
        Freq::Yearly => {
            let step = i32::try_from(rule.interval).unwrap_or(1).max(1);
            let mut y = start.year;
            if !need_from_start && start_dn < win_start {
                let (wy, _, _) = date_of(win_start);
                if wy > y {
                    y += ((wy - y) / step) * step;
                }
            }
            let months: Vec<u8> = if rule.bymonth.is_empty() {
                // A birthday written with only the day of the month still comes once a year.
                if rule.byday.is_empty() { vec![start.month] } else { (1..=12).collect() }
            } else {
                let mut ms = rule.bymonth.clone();
                ms.sort_unstable();
                ms.dedup();
                ms
            };
            while out.len() < max_out && steps < MAX_RRULE_STEPS {
                steps += 1;
                if day_number(y, 1, 1) > stop_day {
                    break;
                }
                let mut days = Vec::new();
                for &m in &months {
                    // Không có BYMONTH thì 1MO, -1FR... đếm từ đầu/cuối năm.
                    if rule.bymonth.is_empty() && rule.byday.iter().any(|(n, _)| n.is_some()) {
                        let first = day_number(y, 1, 1);
                        let last = day_number(y, 12, 31);
                        for d in 1..=days_in(y, m) {
                            let day = day_number(y, m, d);
                            if rule.byday.iter().any(|&(nth, wd)| {
                                wd == weekday_of(day) && match nth {
                                    None => true,
                                    Some(n) if n > 0 => (day - first) / 7 + 1 == i64::from(n),
                                    Some(n) => (last - day) / 7 + 1 == -i64::from(n),
                                }
                            }) && (rule.bymonthday.is_empty() || matches_monthday(y, m, d, &rule.bymonthday)) {
                                days.push(day);
                            }
                        }
                        continue;
                    }
                    let matched = days_matching_in_month(y, m, start.day, &rule.byday, &rule.bymonthday);
                    days.extend(matched.into_iter().map(|d| day_number(y,m,d)));
                }
                add_period(days, &mut out);
                y = y.saturating_add(step);
            }
        }
    }
    out
}

fn matches_filters(y: i32, m: u8, d: u8, rule: &RRule) -> bool {
    if !rule.bymonth.is_empty() && !rule.bymonth.contains(&m) {
        return false;
    }
    if !rule.bymonthday.is_empty() && !matches_monthday(y, m, d, &rule.bymonthday) {
        return false;
    }
    if !rule.byday.is_empty() {
        let wd = weekday_of(day_number(y, m, d));
        if !rule.byday.iter().any(|(_, w)| *w == wd) {
            return false;
        }
    }
    true
}

fn matches_monthday(y: i32, m: u8, d: u8, list: &[i8]) -> bool {
    let total = i16::from(days_in(y, m));
    list.iter().any(|&md| {
        let target = if md > 0 { i16::from(md) } else { total + 1 + i16::from(md) };
        target == i16::from(d)
    })
}

fn days_matching_in_month(
    y: i32,
    m: u8,
    default_day: u8,
    byday: &[(Option<i8>, u8)],
    bymonthday: &[i8],
) -> Vec<u8> {
    let total = days_in(y, m);
    if byday.is_empty() && bymonthday.is_empty() {
        return if default_day <= total { vec![default_day] } else { vec![] };
    }
    let by_md: Option<BTreeSet<u8>> = (!bymonthday.is_empty()).then(|| {
        bymonthday
            .iter()
            .filter_map(|&md| {
                let d = if md > 0 { i16::from(md) } else { i16::from(total) + 1 + i16::from(md) };
                (1..=i16::from(total)).contains(&d).then_some(d as u8)
            })
            .collect()
    });
    let by_wd: Option<BTreeSet<u8>> = (!byday.is_empty()).then(|| {
        let mut set = BTreeSet::new();
        for &(nth, wd) in byday {
            let matching: Vec<u8> = (1..=total).filter(|&d| weekday_of(day_number(y, m, d)) == wd).collect();
            match nth {
                None => set.extend(matching),
                Some(n) if n > 0 => {
                    if let Some(&d) = matching.get((n - 1) as usize) {
                        set.insert(d);
                    }
                }
                Some(n) => {
                    let back = (-n) as usize;
                    if back <= matching.len() {
                        set.insert(matching[matching.len() - back]);
                    }
                }
            }
        }
        set
    });
    match (by_md, by_wd) {
        (Some(a), Some(b)) => a.intersection(&b).copied().collect(),
        (Some(a), None) | (None, Some(a)) => a.into_iter().collect(),
        (None, None) => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yearly_weekday_without_month_counts_across_the_year() {
        let day = day_number(2026, 1, 5);
        let events = parse_and_expand_fixed("BEGIN:VEVENT\nDTSTART:20260105T090000\nRRULE:FREQ=YEARLY;BYDAY=1MO;COUNT=2\nEND:VEVENT", "", day, 0);
        assert_eq!(events.iter().map(|e| e.start_day).collect::<Vec<_>>(), [day, day_number(2027, 1, 4)]);
    }

    #[test]
    fn a_yearly_day_without_a_month_keeps_the_month_it_started_in() {
        let day = day_number(2026, 12, 30);
        let events = parse_and_expand_fixed("BEGIN:VEVENT\nDTSTART;VALUE=DATE:20261230\nRRULE:FREQ=YEARLY;BYMONTHDAY=30;COUNT=2\nEND:VEVENT", "", day, 0);
        assert_eq!(events.iter().map(|e| e.start_day).collect::<Vec<_>>(), [day, day_number(2027, 12, 30)]);
    }

    #[test]
    fn select_by_period_before_cutoff() {
        let events = parse_and_expand_fixed("BEGIN:VEVENT\nDTSTART:20261208T090000\nRRULE:FREQ=MONTHLY;BYDAY=TU;BYSETPOS=2;COUNT=2\nEND:VEVENT", "", day_number(2026,12,8),420);
        assert_eq!(events.iter().map(|e| e.start_day).collect::<Vec<_>>(), [day_number(2026,12,8), day_number(2027,1,12)]);
        let events = parse_and_expand_fixed("BEGIN:VEVENT\nDTSTART:20260224T090000\nRRULE:FREQ=YEARLY;BYMONTH=1,2;BYDAY=TU;BYSETPOS=-1;COUNT=2\nEND:VEVENT", "", day_number(2026,2,24),420);
        assert_eq!(events[1].start_day, day_number(2027,2,23));
    }

    #[test]
    fn extra_dates_without_rule() {
        let day = day_number(2026,12,21);
        let events = parse_and_expand_fixed("BEGIN:VEVENT\nDTSTART:20261221T090000\nRDATE:20261222T090000,20261223T090000\nEXDATE:20261222T090000\nRDATE;VALUE=PERIOD:20261224T090000/PT45M\nEND:VEVENT", "", day,420);
        assert_eq!(events.iter().map(|e| e.start_day).collect::<Vec<_>>(), [day, day+2, day+3]);
        assert_eq!(events[2].end_hm,(9,45));
    }

    #[test]
    fn embedded_zone_and_days_across_dst() {
        let zone = "BEGIN:VTIMEZONE\nTZID:X-Test\nBEGIN:STANDARD\nDTSTART:20201025T030000\nTZOFFSETFROM:+0300\nTZOFFSETTO:+0200\nRRULE:FREQ=YEARLY;BYMONTH=10;BYDAY=-1SU\nEND:STANDARD\nBEGIN:DAYLIGHT\nDTSTART:20200329T020000\nTZOFFSETFROM:+0200\nTZOFFSETTO:+0300\nRRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU\nEND:DAYLIGHT\nEND:VTIMEZONE";
        for (duration, end) in [("P1D", (13,0)), ("PT24H",(14,0))] {
            let text = format!("{zone}\nBEGIN:VEVENT\nDTSTART;TZID=X-Test:20260328T090000\nDURATION:{duration}\nRRULE:FREQ=DAILY;COUNT=2\nRDATE;TZID=X-Test:20261225T090000\nEND:VEVENT");
            let events = parse_and_expand_fixed(&text,"",day_number(2026,3,28),420);
            assert_eq!(events[0].start_hm,(14,0));
            assert_eq!(events[0].end_hm,end);
            assert_eq!(events[1].start_hm,(13,0));
            assert_eq!(events[2].start_hm,(14,0));
        }
    }

    #[test]
    fn repeat_rules_survive_odd_letters_and_end_in_their_own_time_zone() {
        let today = day_number(2026, 12, 1);
        let one = |rule: &str| {
            let ics = format!(
                "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:a\nSUMMARY:A\nDTSTART;TZID=America/New_York:20261201T210000\nRRULE:{rule}\nEND:VEVENT\nEND:VCALENDAR\n"
            );
            parse_and_expand_fixed(&ics, "Lịch", today, 420).len()
        };
        assert!(one("FREQ=WEEKLY;BYDAY=Thứ;COUNT=2") > 0);
        assert_eq!(one("FREQ=DAILY;UNTIL=20261205"), 5, "21 giờ ngày 5 ở New York đã là ngày 6 ở Việt Nam");
    }
    use crate::widget::time::day_number;

    #[test]
    fn unfolds_lines_ignores_valarm_and_handles_date_utc_tzid_and_duration() {
        let today = day_number(2026, 12, 25);
        let ics = concat!(
            "BEGIN:VCALENDAR\r\n",
            "VERSION:2.0\r\n",
            "BEGIN:VEVENT\r\n",
            "UID:1\r\n",
            "SUMMARY:Họp dự \r\n",
            " án lớn\r\n",
            "LOCATION:Phòng 3A\r\n",
            "DESCRIPTION:Plan\\, part 1\\nSecond \r\n",
            " line\r\n",
            "DTSTART:20261225T073000Z\r\n",
            "DURATION:PT1H30M\r\n",
            "BEGIN:VALARM\r\n",
            "ACTION:DISPLAY\r\n",
            "SUMMARY:Báo thức giả\r\n",
            "DESCRIPTION:Not the event description\r\n",
            "DURATION:PT5M\r\n",
            "END:VALARM\r\n",
            "END:VEVENT\r\n",
            "BEGIN:VEVENT\r\n",
            "UID:2\r\n",
            "SUMMARY:Nghỉ phép\r\n",
            "DTSTART;VALUE=DATE:20261226\r\n",
            "DTEND;VALUE=DATE:20261228\r\n",
            "END:VEVENT\r\n",
            "BEGIN:VEVENT\r\n",
            "UID:3\r\n",
            "SUMMARY:Gọi Tokyo\r\n",
            "DTSTART;TZID=Asia/Tokyo:20261225T160000\r\n",
            "DURATION:PT45M\r\n",
            "END:VEVENT\r\n",
            "BEGIN:VEVENT\r\n",
            "UID:4\r\n",
            "SUMMARY:Múi giờ lạ\r\n",
            "DTSTART;TZID=Mars/Olympus:20261225T100000\r\n",
            "DTEND;TZID=Mars/Olympus:20261225T110000\r\n",
            "END:VEVENT\r\n",
            "BEGIN:VEVENT\r\n",
            "UID:5\r\n",
            "SUMMARY:Đã huỷ\r\n",
            "STATUS:CANCELLED\r\n",
            "DTSTART:20261225T090000Z\r\n",
            "END:VEVENT\r\n",
            "END:VCALENDAR\r\n",
        );

        let evs = parse_and_expand_fixed(ics, "Công việc", today, 420);
        assert_eq!(evs.len(), 4, "evs: {evs:?}");

        let e1 = evs.iter().find(|e| e.title == "Họp dự án lớn").expect("nối dòng gấp & bỏ VALARM");
        assert_eq!(e1.start_hm, (14, 30)); // 07:30Z -> 14:30 UTC+7
        assert_eq!(e1.end_hm, (16, 0));
        assert_eq!(e1.location, "Phòng 3A");
        assert_eq!(&*e1.description, "Plan, part 1\nSecond line");

        let e2 = evs.iter().find(|e| e.title == "Nghỉ phép").unwrap();
        assert!(e2.all_day);
        assert_eq!(e2.start_day, day_number(2026, 12, 26));
        assert_eq!(e2.end_day, day_number(2026, 12, 28));

        let e3 = evs.iter().find(|e| e.title == "Gọi Tokyo").unwrap();
        assert_eq!(e3.start_hm, (14, 0)); // 16:00 Tokyo (+9) -> 14:00 VN (+7)
        assert_eq!(e3.end_hm, (14, 45));

        let e4 = evs.iter().find(|e| e.title == "Múi giờ lạ").unwrap();
        assert_eq!(e4.start_hm, (10, 0)); // không biết TZID -> coi là giờ máy
    }

    #[test]
    fn expands_rrule_exdate_recurrence_id_and_window_bounds() {
        let today = day_number(2026, 12, 25);
        let ics = "\
BEGIN:VCALENDAR\n\
BEGIN:VEVENT\n\
UID:standup\n\
SUMMARY:Standup\n\
DTSTART;TZID=Asia/Ho_Chi_Minh:20261221T090000\n\
DURATION:PT15M\n\
RRULE:FREQ=WEEKLY;BYDAY=MO,WE,FR;COUNT=4\n\
EXDATE;TZID=Asia/Ho_Chi_Minh:20261223T090000\n\
END:VEVENT\n\
BEGIN:VEVENT\n\
UID:standup\n\
RECURRENCE-ID;TZID=Asia/Ho_Chi_Minh:20261225T090000\n\
SUMMARY:Standup dời giờ\n\
DTSTART;TZID=Asia/Ho_Chi_Minh:20261225T103000\n\
DURATION:PT30M\n\
END:VEVENT\n\
BEGIN:VEVENT\n\
UID:monthly-last\n\
SUMMARY:Chốt sổ\n\
DTSTART;VALUE=DATE:20261231\n\
RRULE:FREQ=MONTHLY;BYMONTHDAY=-1;COUNT=3\n\
END:VEVENT\n\
BEGIN:VEVENT\n\
UID:monthly-byday\n\
SUMMARY:Họp thứ sáu đầu\n\
DTSTART;VALUE=DATE:20270101\n\
RRULE:FREQ=MONTHLY;BYDAY=1FR;UNTIL=20270310\n\
END:VEVENT\n\
BEGIN:VEVENT\n\
UID:yearly-far\n\
SUMMARY:Sinh nhật\n\
DTSTART;VALUE=DATE:20201225\n\
RRULE:FREQ=YEARLY\n\
END:VEVENT\n\
BEGIN:VEVENT\n\
UID:daily-old\n\
SUMMARY:Quá cũ\n\
DTSTART;VALUE=DATE:20250101\n\
END:VEVENT\n\
END:VCALENDAR\n";

        let evs = parse_and_expand_fixed(ics, "Lịch", today, 420);
        // Standup gốc: 21/12 (T2), 23/12 (T4 - EXDATE bỏ), 25/12 (T6 - RECURRENCE-ID dời sang 10:30), 28/12 (T2).
        let standups: Vec<_> = evs.iter().filter(|e| e.title.starts_with("Standup")).collect();
        assert_eq!(standups.len(), 3, "standups: {standups:?}");
        assert_eq!(standups[0].start_day, day_number(2026, 12, 21));
        assert_eq!(standups[1].title, "Standup dời giờ");
        assert_eq!(standups[1].start_hm, (10, 30));
        assert_eq!(standups[2].start_day, day_number(2026, 12, 28));

        // Chốt sổ cuối tháng: 31/12/2026, 31/1/2027, 28/2/2027.
        let closing: Vec<i64> = evs.iter().filter(|e| e.title == "Chốt sổ").map(|e| e.start_day).collect();
        assert_eq!(closing, [day_number(2026, 12, 31), day_number(2027, 1, 31), day_number(2027, 2, 28)]);

        // Thứ 6 đầu tháng (1FR) từ 1/1/2027 tới 10/3/2027: 1/1, 5/2, 5/3.
        let fridays: Vec<i64> = evs.iter().filter(|e| e.title == "Họp thứ sáu đầu").map(|e| e.start_day).collect();
        assert_eq!(fridays, [day_number(2027, 1, 1), day_number(2027, 2, 5), day_number(2027, 3, 5)]);

        // Sinh nhật YEARLY từ 2020: chỉ trải trong [-1 tháng, +13 tháng] -> 25/12/2026 và 25/12/2027.
        let bdays: Vec<i64> = evs.iter().filter(|e| e.title == "Sinh nhật").map(|e| e.start_day).collect();
        assert_eq!(bdays, [day_number(2026, 12, 25), day_number(2027, 12, 25)]);

        // Sự kiện quá cũ ngoài cửa sổ -1 tháng bị lọc bỏ.
        assert!(!evs.iter().any(|e| e.title == "Quá cũ"));
    }

    #[test]
    fn iana_maps_common_zones_to_windows() {
        assert_eq!(iana_to_windows("Asia/Ho_Chi_Minh"), Some("SE Asia Standard Time"));
        assert_eq!(iana_to_windows("Asia/Saigon"), Some("SE Asia Standard Time"));
        assert_eq!(iana_to_windows("America/Los_Angeles"), Some("Pacific Standard Time"));
        assert_eq!(iana_to_windows("Europe/London"), Some("GMT Standard Time"));
        assert_eq!(iana_to_windows("Asia/Tokyo"), Some("Tokyo Standard Time"));
        assert_eq!(iana_to_windows("UTC"), Some("UTC"));
        assert_eq!(iana_to_windows("Unknown/Zone"), None);
    }
}
