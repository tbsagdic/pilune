//! Đọc câu gõ tự nhiên tiếng Việt và tiếng Anh thành sự kiện lịch: tên, giờ bắt đầu (Unix), độ dài phút, cả ngày.

use crate::data::{Clock, Unix};
use crate::widget::time::{EVENT_KEEP_DAYS, date_of, day_number, days_in, weekday_of};

const DEFAULT_MINUTES: u32 = 60;

/// Kết quả đọc một câu gõ có thời gian hoặc ngày rõ ràng.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct When {
    pub title: String,
    pub start: Unix,
    /// Độ dài sự kiện tính bằng phút (mặc định 60; 0 khi `all_day` là `true`).
    pub minutes: u32,
    pub all_day: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Period {
    Morning,
    Noon,
    Afternoon,
    Evening,
    Night,
}

#[derive(Clone, Copy, Debug)]
enum DateSpec {
    /// Số ngày lệch so với hôm nay (`0` = hôm nay, `1` = mai, `2` = mốt).
    Rel(i64),
    /// Thứ trong tuần (`0` = thứ 2 .. `6` = chủ nhật) và có ghi "tuần sau" không.
    Weekday { wd: u8, next_week: Option<bool> },
    /// Ngày cụ thể `dd/mm` hoặc `dd/mm/yyyy`.
    Dmy { day: u8, month: u8, year: Option<i32> },
    /// Chỉ ghi "ngày dd" (không ghi tháng).
    DayOfMonth(u8),
}

#[derive(Clone, Copy, Debug)]
struct DateMatch {
    spec: DateSpec,
    /// `true` là ngày viết rõ (`28/12`, `thứ 6`, `mai`), dùng được làm sự kiện cả ngày khi không có giờ.
    explicit: bool,
    period_hint: Option<Period>,
}

#[derive(Clone, Copy, Debug)]
struct TimeAtom {
    hour: u8,
    minute: u8,
    /// Đã chốt 24h (như `14h`, `7am`, `7pm`, `00:30`).
    fixed: bool,
}

struct Tok<'a> {
    raw: &'a str,
    clean: &'a str,
    bare: String,
}

/// Đọc câu gõ trong Start. Trả `None` nếu thiếu tên, thiếu giờ/ngày rõ ràng, hoặc là tên app/phép tính.
pub fn parse(text: &str, clock: &Clock) -> Option<When> {
    parse_inner(text, clock, None, false)
}

/// Đọc câu gõ trong thẻ Hôm nay: bắt buộc có giờ; không ghi ngày thì lấy `default_day`.
pub fn parse_for_day(text: &str, clock: &Clock, default_day: (i32, u8, u8)) -> Option<When> {
    parse_inner(text, clock, Some(default_day), true)
}

/// Độ lệch giây của giờ địa phương so với UTC suy từ [`Clock`].
pub(crate) fn clock_offset_secs(c: &Clock) -> i64 {
    if c.year == 0 || c.month == 0 || c.day == 0 || c.unix == 0 {
        return 7 * 3_600;
    }
    let local_secs =
        day_number(c.year, c.month, c.day) * 86_400 + i64::from(c.hour) * 3_600 + i64::from(c.minute) * 60;
    let utc_min = c.unix - c.unix.rem_euclid(60);
    let diff = local_secs - utc_min;
    if (-12 * 3_600..=14 * 3_600).contains(&diff) { diff } else { 7 * 3_600 }
}

/// Chuỗi phụ cho dòng kết quả trong Start, ví dụ `"Thứ 6, 1/1 lúc 14:00–15:00"`.
pub fn summary(when: &When, clock: &Clock, cfg: &crate::config::ClockConfig) -> String {
    let off = clock_offset_secs(clock);
    let local = when.start + off;
    let dn = local.div_euclid(86_400);
    let rem = local.rem_euclid(86_400);
    let (y, m, d) = date_of(dn);
    let wd = cap_weekday(weekday_of(dn));
    let show_year = clock.year > 0 && (dn - day_number(clock.year, clock.month, clock.day)).abs() > 365;
    let date_part = if crate::lang::english() {
        let date = if show_year { crate::fmt::month_day_year(y, m, d) } else { crate::fmt::month_day(m, d) };
        crate::fmt::with_weekday(wd, &date)
    } else if show_year { format!("{wd}, {d}/{m}/{y}") } else { format!("{wd}, {d}/{m}") };
    if when.all_day {
        crate::tf!("{date_part} · Cả ngày", "{date_part} · All day")
    } else {
        let h = rem / 3_600;
        let min = (rem % 3_600) / 60;
        let end = (h * 60 + min + i64::from(when.minutes)) % 1440;
        let start = cfg.hm(h as u8, min as u8);
        let end = cfg.hm((end / 60) as u8, (end % 60) as u8);
        crate::tf!("{date_part} lúc {start}–{end}", "{date_part} at {start}–{end}")
    }
}

fn cap_weekday(w: u8) -> &'static str {
    match w % 7 {
        0 => crate::t!("Thứ 2", "Mon"),
        1 => crate::t!("Thứ 3", "Tue"),
        2 => crate::t!("Thứ 4", "Wed"),
        3 => crate::t!("Thứ 5", "Thu"),
        4 => crate::t!("Thứ 6", "Fri"),
        5 => crate::t!("Thứ 7", "Sat"),
        _ => crate::t!("Chủ nhật", "Sun"),
    }
}

fn tokenize(text: &str) -> Vec<Tok<'_>> {
    let mut out = Vec::new();
    let mut start = None;
    for (idx, ch) in text.char_indices() {
        if ch.is_whitespace() {
            if let Some(s) = start.take() {
                push_tok(&mut out, &text[s..idx]);
            }
        } else if start.is_none() {
            start = Some(idx);
        }
    }
    if let Some(s) = start {
        push_tok(&mut out, &text[s..]);
    }
    out
}

fn push_tok<'a>(out: &mut Vec<Tok<'a>>, raw: &'a str) {
    let clean = raw
        .trim_start_matches([',', ';', '(', '['])
        .trim_end_matches([',', ';', ':', '.', '!', '?', ')', ']']);
    // Chỉ chấp nhận đúng dấu của từ khoá. Giữ riêng các cặp tới/tối, từ/tư, sáu/sau.
    let lower = clean.to_lowercase();
    let mut b = match lower.as_str() {
        "giờ" | "tiếng" | "phút" | "rưỡi" | "lúc" | "vào" | "đến" | "sáng" | "trưa" | "chiều"
        | "đêm" | "ăn" | "bữa" | "cơm" | "phê" | "trà" | "tiệc" | "uống" | "thứ" | "năm"
        | "bảy" | "chủ" | "nhật" | "hôm" | "ngày" | "mốt" | "tháng" | "tuần" | "này"
        | "gọi" | "gặp" | "hẹn" | "nhắn" => crate::search::bare(&lower),
        _ => lower,
    };
    if clean.starts_with(char::is_uppercase)
        && out.last().is_some_and(|t| matches!(t.bare.as_str(), "goi" | "gap" | "hen" | "nhan"))
    {
        b.clear();
    }
    out.push(Tok { raw, clean, bare: b });
}

fn parse_inner(text: &str, clock: &Clock, default_day: Option<(i32, u8, u8)>, require_time: bool) -> Option<When> {
    if clock.year == 0 || clock.month == 0 || clock.day == 0 {
        return None;
    }
    if text.contains('/') && text.contains(['+', '-', '*', '^', '×', '÷'])
        && text.match_indices('(').any(|(at, _)| {
            text[..at].trim_end().ends_with(|c: char| c.is_ascii_alphabetic())
                && text[at + 1..].trim_start().starts_with(|c: char| c.is_ascii_digit())
                && text[at + 1..].contains(')')
        })
    {
        return None;
    }
    let toks = tokenize(text);
    if toks.len() < 2 {
        return None;
    }
    let mut used = vec![false; toks.len()];

    // Đọc giờ hẹn trước để "lúc 8 giờ" không bị lấy làm thời lượng.
    check_explicit_times(&toks)?;
    let date = take_date(&toks, &mut used).ok()?;
    let time = take_time(&toks, &mut used, date.and_then(|d| d.period_hint));

    let dur_mins = take_duration(&toks, &mut used);
    if require_time && time.is_none() {
        return None;
    }

    // Kiểm tra điều kiện tối thiểu: phải có giờ, hoặc có ngày viết rõ.
    let (all_day, hm, minutes) = match (time, date) {
        (Some((h, m, range_mins)), _) => (false, (h, m), range_mins.or(dur_mins).unwrap_or(DEFAULT_MINUTES)),
        (None, Some(d)) if d.explicit => (true, (0, 0), 0),
        _ => return None,
    };

    // Không cho dùng độ dài một mình khi là sự kiện cả ngày.
    if all_day && dur_mins.is_some() {
        return None;
    }

    let title = build_title(&toks, &used);
    if !has_real_title(&title) {
        return None;
    }

    let mut dn = resolve_day(date.map(|d| d.spec), default_day, (!all_day).then_some(hm), clock)?;
    if hm.0 == 0 && !all_day && date.is_some_and(|d| matches!(d.spec, DateSpec::Rel(0)) && d.period_hint == Some(Period::Night)) {
        dn += 1;
    }
    if dn < day_number(clock.year, clock.month, clock.day) - EVENT_KEEP_DAYS {
        return None;
    }
    let off = clock_offset_secs(clock);
    let start = dn * 86_400 + i64::from(hm.0) * 3_600 + i64::from(hm.1) * 60 - off;
    Some(When { title, start, minutes, all_day })
}

fn build_title(toks: &[Tok<'_>], used: &[bool]) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for (t, &u) in toks.iter().zip(used) {
        if !u {
            parts.push(t.raw);
        }
    }
    // Bỏ dấu phẩy/hai chấm/gạch ngang thừa ở đầu và cuối tên sau khi rút cụm ngày giờ.
    while let Some(&first) = parts.first() {
        let stripped = first.trim_start_matches([',', ';', ':', '-', '–']);
        if stripped.is_empty() {
            parts.remove(0);
        } else {
            parts[0] = stripped;
            break;
        }
    }
    while let Some(&last) = parts.last() {
        let stripped = last.trim_end_matches([',', ';', ':', '-', '–']);
        if stripped.is_empty() {
            parts.pop();
        } else {
            *parts.last_mut().unwrap() = stripped;
            break;
        }
    }
    parts.join(" ")
}

fn has_real_title(s: &str) -> bool {
    let s = s.trim();
    if s.is_empty() {
        return false;
    }
    s.chars().any(|c| {
        c.is_alphabetic()
            || (!c.is_ascii()
                && !c.is_whitespace()
                && !matches!(c, '–' | '—' | '−' | '×' | '÷' | '·' | '…' | '“' | '”' | '‘' | '’'))
    })
}

// ---- Độ dài ----

fn parse_decimal(s: &str) -> Option<f32> {
    if s.is_empty() || !s.is_ascii() {
        return None;
    }
    let norm = s.replace(',', ".");
    if !norm.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return None;
    }
    let v: f32 = norm.parse().ok()?;
    (v > 0.0 && v <= 24.0).then_some(v)
}

fn parse_u32_ascii(s: &str) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn is_hour_unit(b: &str) -> bool {
    matches!(b, "tieng" | "gio" | "hour" | "hours" | "hr" | "hrs")
}

fn is_min_unit(b: &str) -> bool {
    matches!(b, "phut" | "min" | "mins" | "minute" | "minutes")
}

/// Power commands must consume the entire time expression.
pub(crate) fn power_delay(text: &str, local: i64) -> Option<i64> {
    let (prefix, time) = text.split_once(' ')?;
    let time = time.trim();
    match prefix {
        "sau" | "in" => {
            let (n, unit) = time.split_at(time.find(|c: char| !c.is_ascii_digit())?);
            let minutes = i64::from(parse_u32_ascii(n)?) * match unit.trim() {
                "h" => 60,
                "m" => 1,
                u if is_hour_unit(u) => 60,
                u if is_min_unit(u) => 1,
                _ => return None,
            };
            (1..=1440).contains(&minutes).then_some(minutes * 60)
        }
        "luc" | "at" => {
            let atom = if let Some((hm, suffix @ ("am" | "pm"))) = time.split_once(' ') {
                parse_time_atom(&format!("{hm}{suffix}"))?
            } else {
                parse_time_atom(time)?
            };
            let at = i64::from(atom.hour) * 3600 + i64::from(atom.minute) * 60;
            let delay = (at - local).rem_euclid(86400);
            (delay > 0).then_some(delay)
        }
        _ => None,
    }
}

fn take_duration(toks: &[Tok<'_>], used: &mut [bool]) -> Option<u32> {
    let n = toks.len();
    for i in 0..n {
        if used[i] {
            continue;
        }
        // Dạng "<số> tiếng [rưỡi | <số> phút]".
        if i + 1 < n
            && !used[i + 1]
            && is_hour_unit(&toks[i + 1].bare)
            && let Some(h) = parse_decimal(toks[i].clean)
        {
            // Không nhầm với "hẹn giờ 10" (số đứng sau "giờ", không phải trước).
            let mut end = i + 2;
            let mut mins = (h * 60.0).round() as u32;
            if end < n && !used[end] && toks[end].bare == "ruoi" {
                mins += 30;
                end += 1;
            } else if end + 1 < n
                && !used[end]
                && !used[end + 1]
                && is_min_unit(&toks[end + 1].bare)
                && let Some(extra) = parse_u32_ascii(toks[end].clean)
                && (1..60).contains(&extra)
            {
                mins += extra;
                end += 2;
            }
            if (1..=1440).contains(&mins) {
                let start = if i > 0 && !used[i - 1] && matches!(toks[i - 1].bare.as_str(), "trong" | "for") {
                    i - 1
                } else {
                    i
                };
                for u in &mut used[start..end] {
                    *u = true;
                }
                return Some(mins);
            }
        }

        // Dạng "<số> phút".
        if i + 1 < n
            && !used[i + 1]
            && is_min_unit(&toks[i + 1].bare)
            && let Some(m) = parse_u32_ascii(toks[i].clean)
            && (1..=1440).contains(&m)
        {
            let start = if i > 0 && !used[i - 1] && matches!(toks[i - 1].bare.as_str(), "trong" | "for") {
                i - 1
            } else {
                i
            };
            for u in &mut used[start..i + 2] {
                *u = true;
            }
            return Some(m);
        }
    }
    None
}

// ---- Ngày ----

fn parse_period_word(b: &str) -> Option<Period> {
    match b {
        "sang" => Some(Period::Morning),
        "trua" => Some(Period::Noon),
        "chieu" => Some(Period::Afternoon),
        "toi" | "tối" => Some(Period::Evening),
        "dem" | "khuya" => Some(Period::Night),
        _ => None,
    }
}

fn is_meal_prefix(b: &str) -> bool {
    matches!(b, "an" | "bua" | "com" | "cafe" | "phe" | "tra" | "tiec" | "uong")
}

fn parse_vn_weekday_tail(b: &str) -> Option<u8> {
    match b {
        "2" | "hai" => Some(0),
        "3" | "ba" => Some(1),
        "4" | "tu" | "tư" => Some(2),
        "5" | "nam" => Some(3),
        "6" | "sau" | "sáu" => Some(4),
        "7" | "bay" => Some(5),
        _ => None,
    }
}

fn parse_en_weekday_full(clean: &str) -> Option<u8> {
    if !clean.is_ascii() {
        return None;
    }
    match clean.to_ascii_lowercase().as_str() {
        "monday" => Some(0),
        "tuesday" => Some(1),
        "wednesday" => Some(2),
        "thursday" => Some(3),
        "friday" => Some(4),
        "saturday" => Some(5),
        "sunday" => Some(6),
        _ => None,
    }
}

fn parse_short_weekday(clean: &str, b: &str, allow_en_thu: bool) -> Option<u8> {
    match b {
        "t2" => return Some(0),
        "t3" => return Some(1),
        "t4" => return Some(2),
        "t5" => return Some(3),
        "t6" => return Some(4),
        "t7" => return Some(5),
        "cn" => return Some(6),
        _ => {}
    }
    if !clean.is_ascii() {
        return None;
    }
    // So bản gốc ASCII để chữ tiếng Việt có dấu như "món", "thư", "sát" không khớp nhầm tên thứ tiếng Anh.
    match clean.to_ascii_lowercase().as_str() {
        "mon" => Some(0),
        "tue" | "tues" => Some(1),
        "wed" => Some(2),
        "thurs" => Some(3),
        // "thu" rất hay là động từ/danh từ tiếng Việt ("Thu tiền nhà"); chỉ nhận thứ năm khi câu dùng giờ am/pm.
        "thu" if allow_en_thu => Some(3),
        "fri" => Some(4),
        "sat" => Some(5),
        "sun" => Some(6),
        _ => None,
    }
}

fn parse_slash_date(clean: &str) -> Option<(u8, u8, Option<i32>)> {
    if !clean.is_ascii() || !clean.contains('/') {
        return None;
    }
    let mut parts = clean.split('/');
    let d: u8 = parts.next()?.parse().ok()?;
    let m: u8 = parts.next()?.parse().ok()?;
    let y: Option<i32> = match parts.next() {
        Some(ys) => {
            if ys.len() != 4 {
                return None;
            }
            let y: i32 = ys.parse().ok()?;
            if !(1970..=2200).contains(&y) {
                return None;
            }
            Some(y)
        }
        None => None,
    };
    if parts.next().is_some() || !(1..=12).contains(&m) || d == 0 {
        return None;
    }
    let max_d = days_in(y.unwrap_or(2024), m);
    if d > max_d {
        return None;
    }
    Some((d, m, y))
}

fn has_ampm(toks: &[Tok<'_>]) -> bool {
    toks.iter().any(|t| {
        t.clean.is_ascii()
            && (t.clean.eq_ignore_ascii_case("am")
                || t.clean.eq_ignore_ascii_case("pm")
                || t.clean.to_ascii_lowercase().ends_with("am")
                || t.clean.to_ascii_lowercase().ends_with("pm"))
    })
}

fn take_date(toks: &[Tok<'_>], used: &mut [bool]) -> Result<Option<DateMatch>, ()> {
    let n = toks.len();
    let allow_en_thu = has_ampm(toks);
    let free = |used: &[bool], a: usize, b: usize| b <= used.len() && used[a..b].iter().all(|&u| !u);

    // Quét từ trái sang phải; ưu tiên mẫu rõ ràng/nhiều từ hơn mẫu viết tắt.
    let mut best: Option<(u8, usize, usize, DateMatch)> = None;
    let mut offer = |prio: u8, start: usize, end: usize, dm: DateMatch| {
        if best.is_none_or(|(p, _, _, _)| prio > p) {
            best = Some((prio, start, end, dm));
        }
    };

    for i in 0..n {
        if used[i] {
            continue;
        }
        let b0 = toks[i].bare.as_str();
        if b0.contains('/') && b0.starts_with(|c: char| c.is_ascii_digit())
            && b0.bytes().all(|b| b.is_ascii_digit() || b == b'/') && parse_slash_date(b0).is_none()
        {
            return Err(());
        }

        // 1. "<buổi> ngày <mai|kia|mốt>" hoặc "<buổi> <nay|mai|mốt>"
        if let Some(period) = parse_period_word(b0) {
            if i + 2 < n && free(used, i, i + 3) && toks[i + 1].bare == "ngay" {
                let rel = match toks[i + 2].bare.as_str() {
                    "mai" => Some(1),
                    "kia" | "mot" => Some(2),
                    _ => None,
                };
                if let Some(r) = rel {
                    offer(9, i, i + 3, DateMatch { spec: DateSpec::Rel(r), explicit: true, period_hint: Some(period) });
                    continue;
                }
            }
            if i + 1 < n && free(used, i, i + 2) {
                let rel = match toks[i + 1].bare.as_str() {
                    "nay" => Some(0),
                    "mai" => Some(1),
                    "mot" => Some(2),
                    _ => None,
                };
                if let Some(r) = rel {
                    offer(9, i, i + 2, DateMatch { spec: DateSpec::Rel(r), explicit: true, period_hint: Some(period) });
                    continue;
                }
            }
        }

        // 2. "thứ <2..7>" / "chủ nhật" (+ "tuần sau" / "tuần tới" / "tuần này")
        if b0 == "thu" && i + 1 < n && free(used, i, i + 2) && let Some(wd) = parse_vn_weekday_tail(&toks[i + 1].bare) {
            let (end, next_week) = week_suffix(toks, used, i + 2);
            offer(8, i, end, DateMatch { spec: DateSpec::Weekday { wd, next_week }, explicit: true, period_hint: None });
            continue;
        }
        if b0 == "chu" && i + 1 < n && free(used, i, i + 2) && toks[i + 1].bare == "nhat" {
            let (end, next_week) = week_suffix(toks, used, i + 2);
            offer(8, i, end, DateMatch { spec: DateSpec::Weekday { wd: 6, next_week }, explicit: true, period_hint: None });
            continue;
        }

        // 3. "hôm nay", "ngày mai", "ngày mốt", "ngày kia"
        if b0 == "hom" && i + 1 < n && free(used, i, i + 2) && toks[i + 1].bare == "nay" {
            offer(8, i, i + 2, DateMatch { spec: DateSpec::Rel(0), explicit: true, period_hint: None });
            continue;
        }
        if b0 == "ngay" && i + 1 < n && free(used, i, i + 2) {
            let rel = match toks[i + 1].bare.as_str() {
                "mai" => Some(1),
                "mot" | "kia" => Some(2),
                _ => None,
            };
            if let Some(r) = rel {
                offer(8, i, i + 2, DateMatch { spec: DateSpec::Rel(r), explicit: true, period_hint: None });
                continue;
            }
            // "ngày 28/12" hoặc "ngày 28 tháng 12" hoặc "ngày 28"
            if let Some((d, m, y)) = parse_slash_date(toks[i + 1].clean) {
                offer(9, i, i + 2, DateMatch { spec: DateSpec::Dmy { day: d, month: m, year: y }, explicit: true, period_hint: None });
                continue;
            }
            if toks[i + 1].clean.bytes().all(|b| b.is_ascii_digit()) {
                let d = toks[i + 1].clean.parse::<u8>().map_err(|_| ())?;
                if !(1..=31).contains(&d) { return Err(()); }
                if toks.get(i + 2).is_some_and(|t| t.bare == "thang") {
                    let m = toks.get(i + 3).ok_or(())?.clean.parse::<u8>().map_err(|_| ())?;
                    let (end, year) = if toks.get(i + 4).is_some_and(|t| t.bare == "nam") {
                        let y = toks.get(i + 5).ok_or(())?.clean.parse::<i32>().map_err(|_| ())?;
                        if !(1970..=2200).contains(&y) { return Err(()); }
                        (i + 6, Some(y))
                    } else {
                        (i + 4, None)
                    };
                    if !(1..=12).contains(&m) || d > days_in(year.unwrap_or(2024), m) { return Err(()); }
                    offer(9, i, end, DateMatch { spec: DateSpec::Dmy { day: d, month: m, year }, explicit: true, period_hint: None });
                    continue;
                }
                offer(7, i, i + 2, DateMatch { spec: DateSpec::DayOfMonth(d), explicit: true, period_hint: None });
                continue;
            }
        }

        // 4. "next <weekday>"
        if b0 == "next"
            && i + 1 < n
            && free(used, i, i + 2)
            && let Some(wd) = parse_en_weekday_full(toks[i + 1].clean)
                .or_else(|| parse_short_weekday(toks[i + 1].clean, &toks[i + 1].bare, true))
        {
            offer(8, i, i + 2, DateMatch { spec: DateSpec::Weekday { wd, next_week: Some(true) }, explicit: true, period_hint: None });
            continue;
        }

        // 5. "28/12" hoặc "28/12/2027"
        if let Some((d, m, y)) = parse_slash_date(toks[i].clean) {
            offer(8, i, i + 1, DateMatch { spec: DateSpec::Dmy { day: d, month: m, year: y }, explicit: true, period_hint: None });
            continue;
        }

        // 6. Một từ rõ ràng: "mai", "mốt", "today", "tomorrow", "monday..sunday"
        if let Some(r) = match b0 {
            "mai" | "tomorrow" => Some(1),
            "mot" => Some(2),
            "today" => Some(0),
            _ => None,
        } {
            offer(6, i, i + 1, DateMatch { spec: DateSpec::Rel(r), explicit: true, period_hint: None });
            continue;
        }
        if let Some(wd) = parse_en_weekday_full(toks[i].clean) {
            let (end, next_week) = week_suffix(toks, used, i + 1);
            offer(7, i, end, DateMatch { spec: DateSpec::Weekday { wd, next_week }, explicit: true, period_hint: None });
            continue;
        }

        // 7. Viết tắt: "t2..t7", "cn", "fri", ... (nếu kèm "tuần sau" thì thành viết rõ).
        if let Some(wd) = parse_short_weekday(toks[i].clean, b0, allow_en_thu) {
            if b0.len() > 2 {
                let prev = i.checked_sub(1).map(|j| toks[j].bare.as_str());
                let only_time = parse_time_with_ampm(toks, used, i + 1).is_some_and(|(_, end)| end == n);
                if prev == Some("the") || (!matches!(prev, Some("on" | "next")) && (i == 0 || !only_time)) {
                    continue;
                }
            }
            let (end, next_week) = week_suffix(toks, used, i + 1);
            let explicit = end > i + 1;
            let prio = if explicit { 7 } else { 4 };
            offer(prio, i, end, DateMatch { spec: DateSpec::Weekday { wd, next_week }, explicit, period_hint: None });
        }
    }

    let Some((_, mut start, end, mut dm)) = best else { return Ok(None) };
    if toks[start].bare == "mai" && start > 0 && matches!(toks[start - 1].bare.as_str(), "bua" | "an" | "com") {
        dm.period_hint = Some(Period::Morning);
        start += 1;
    }
    if matches!(dm.period_hint, Some(Period::Evening | Period::Noon))
        && start > 0 && is_meal_prefix(&toks[start - 1].bare)
    {
        start += 1;
    }
    // Buổi trong tên bữa ăn vẫn là gợi ý cho giờ hẹn.
    if dm.period_hint.is_none()
        && start > 0
        && !used[start - 1]
        && let Some(p) = parse_period_word(&toks[start - 1].bare)
    {
        dm.period_hint = Some(p);
        if !(start >= 2 && is_meal_prefix(&toks[start - 2].bare)) {
            start -= 1;
        }
    }
    // Giới từ đứng ngay trước ngày ("vào thứ 6", "on Friday").
    if start > 0 && !used[start - 1] && matches!(toks[start - 1].bare.as_str(), "vao" | "on") {
        start -= 1;
    }
    for u in &mut used[start..end] {
        *u = true;
    }
    Ok(Some(dm))
}

/// Kiểm tra cụm `"tuần sau"`, `"tuần tới"`, `"tuần này"`, `"next week"` đứng ngay sau thứ.
fn week_suffix(toks: &[Tok<'_>], used: &[bool], at: usize) -> (usize, Option<bool>) {
    if at + 1 < toks.len() && !used[at] && !used[at + 1] {
        let a = toks[at].bare.as_str();
        let b = toks[at + 1].bare.as_str();
        if a == "tuan" && matches!(b, "sau" | "toi" | "tới") {
            return (at + 2, Some(true));
        }
        if a == "tuan" && b == "nay" {
            return (at + 2, Some(false));
        }
        if a == "next" && b == "week" {
            return (at + 2, Some(true));
        }
    }
    (at, None)
}

// ---- Giờ ----

fn parse_time_atom(s: &str) -> Option<TimeAtom> {
    if s.is_empty() || !s.is_ascii() {
        return None;
    }
    let low = s.to_ascii_lowercase();

    // Dạng "7am", "7:30pm", "12am", "7h30pm".
    if let Some(rest) = low.strip_suffix("am").or_else(|| low.strip_suffix("pm")) {
        let pm = low.ends_with("pm");
        let (h, m) = parse_hm_12(rest)?;
        let hour = apply_ampm(h, pm);
        return Some(TimeAtom { hour, minute: m, fixed: true });
    }

    // Dạng "14h", "14h30", "8h05".
    if let Some((hs, ms)) = low.split_once('h') {
        if hs.is_empty() || hs.len() > 2 || !hs.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let h: u8 = hs.parse().ok()?;
        if h > 23 {
            return None;
        }
        let m: u8 = if ms.is_empty() {
            0
        } else if ms.len() == 2 && ms.bytes().all(|b| b.is_ascii_digit()) {
            let m: u8 = ms.parse().ok()?;
            if m > 59 {
                return None;
            }
            m
        } else {
            return None;
        };
        return Some(TimeAtom { hour: h, minute: m, fixed: h == 0 || h >= 13 });
    }

    // Dạng "14:30", "7:30", "08:00".
    if let Some((hs, ms)) = low.split_once(':') {
        if hs.is_empty() || hs.len() > 2 || ms.len() != 2 {
            return None;
        }
        if !hs.bytes().all(|b| b.is_ascii_digit()) || !ms.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let h: u8 = hs.parse().ok()?;
        let m: u8 = ms.parse().ok()?;
        if h > 23 || m > 59 {
            return None;
        }
        return Some(TimeAtom { hour: h, minute: m, fixed: h == 0 || h >= 13 });
    }

    None
}

fn parse_hm_12(s: &str) -> Option<(u8, u8)> {
    if s.is_empty() {
        return None;
    }
    if let Some((hs, ms)) = s.split_once(':').or_else(|| s.split_once('h')) {
        if hs.is_empty() || hs.len() > 2 || !hs.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let h: u8 = hs.parse().ok()?;
        if !(1..=12).contains(&h) {
            return None;
        }
        let m: u8 = if ms.is_empty() {
            0
        } else if ms.len() == 2 && ms.bytes().all(|b| b.is_ascii_digit()) {
            let m: u8 = ms.parse().ok()?;
            if m > 59 {
                return None;
            }
            m
        } else {
            return None;
        };
        Some((h, m))
    } else if s.len() <= 2 && s.bytes().all(|b| b.is_ascii_digit()) {
        let h: u8 = s.parse().ok()?;
        (1..=12).contains(&h).then_some((h, 0))
    } else {
        None
    }
}

fn apply_ampm(h: u8, pm: bool) -> u8 {
    match (h, pm) {
        (12, false) => 0,
        (12, true) => 12,
        (h, true) => h + 12,
        (h, false) => h,
    }
}

fn apply_period(atom: TimeAtom, period: Period) -> (u8, u8) {
    if atom.fixed {
        return (atom.hour, atom.minute);
    }
    let h = match period {
        Period::Morning => if atom.hour == 12 { 0 } else { atom.hour },
        Period::Noon => if (1..=2).contains(&atom.hour) { atom.hour + 12 } else { atom.hour },
        Period::Afternoon | Period::Evening => if (1..=11).contains(&atom.hour) { atom.hour + 12 } else { atom.hour },
        Period::Night => match atom.hour {
            12 => 0,
            7..=11 => atom.hour + 12,
            h => h,
        },
    };
    (h, atom.minute)
}

/// Phân biệt "lúc 8 giờ" với thời lượng "trong 2 giờ".
fn hour_word(toks: &[Tok<'_>], i: usize) -> bool {
    if toks.get(i + 1).is_none_or(|t| t.bare != "gio") {
        return false;
    }
    let before = i.checked_sub(1).map(|j| toks[j].bare.as_str());
    !matches!(before, Some("trong" | "for"))
        && (matches!(before, Some("luc" | "tu" | "từ" | "den" | "tới" | "at"))
            || toks.get(i + 2).is_some_and(|t| t.bare == "ruoi" || parse_period_word(&t.bare).is_some()))
}

fn check_explicit_times(toks: &[Tok<'_>]) -> Option<()> {
    for (i, t) in toks.iter().enumerate() {
        for part in t.bare.split(['-', '–']) {
            let tail = part.trim_start_matches(|c: char| c.is_ascii_digit());
            if tail.len() < part.len() && (tail.starts_with(['h', ':']) || matches!(tail, "am" | "pm")) {
                parse_time_atom(part)?;
            }
        }
        if t.clean.starts_with(|c: char| c.is_ascii_digit()) {
            if hour_word(toks, i) && t.clean.parse::<u8>().ok()? > 23 { return None; }
            if toks.get(i + 1).is_some_and(|t| matches!(t.bare.as_str(), "am" | "pm")) {
                parse_hm_12(t.clean)?;
            }
        }
    }
    Some(())
}

fn parse_time_with_ampm(toks: &[Tok<'_>], used: &[bool], i: usize) -> Option<(TimeAtom, usize)> {
    if i >= toks.len() || used[i] {
        return None;
    }
    if i + 1 < toks.len() && !used[i + 1] && toks[i + 1].clean.is_ascii() {
        let next = toks[i + 1].clean.to_ascii_lowercase();
        if next == "am" || next == "pm" {
            let pm = next == "pm";
            if let Some((h, m)) = parse_hm_12(toks[i].clean) {
                return Some((TimeAtom { hour: apply_ampm(h, pm), minute: m, fixed: true }, i + 2));
            }
        }
    }
    let (mut atom, mut end) = if hour_word(toks, i) {
        let hour = toks[i].clean.parse::<u8>().ok()?;
        (TimeAtom { hour, minute: 0, fixed: hour == 0 || hour >= 13 }, i + 2)
    } else {
        (parse_time_atom(toks[i].clean)?, i + 1)
    };
    if atom.minute == 0 && end < toks.len() && !used[end] && toks[end].bare == "ruoi" {
        atom.minute = 30;
        end += 1;
    }
    Some((atom, end))
}

fn range_duration(start: (u8, u8), end_atom: TimeAtom, period: Option<Period>) -> Option<u32> {
    let end = match period {
        Some(p) => apply_period(end_atom, p),
        None => (end_atom.hour, end_atom.minute),
    };
    let s = u32::from(start.0) * 60 + u32::from(start.1);
    let mut e = u32::from(end.0) * 60 + u32::from(end.1);
    if e <= s && start.0 <= 12 && !end_atom.fixed && end_atom.hour <= 12 && period.is_none() {
        e += 12 * 60;
    }
    if e <= s {
        e += 24 * 60;
    }
    let diff = e - s;
    (1..=1440).contains(&diff).then_some(diff)
}

fn take_time(toks: &[Tok<'_>], used: &mut [bool], date_period: Option<Period>) -> Option<(u8, u8, Option<u32>)> {
    let n = toks.len();
    for i in 0..n {
        if used[i] {
            continue;
        }

        // 1. Khoảng giờ trong một token: "14h-15h30", "14:00-15:30", "2h-4h" (+ "chiều").
        if let Some((a_str, b_str)) = toks[i].clean.split_once('-').or_else(|| toks[i].clean.split_once('–'))
            && !a_str.is_empty()
            && !b_str.is_empty()
            && let Some(a) = parse_time_atom(a_str)
            && let Some(b) = parse_time_atom(b_str)
        {
            let mut end = i + 1;
            let mut period = None;
            if end < n && !used[end] && let Some(p) = parse_period_word(&toks[end].bare) {
                period = Some(p);
                end += 1;
            }
            let eff_period = period.or(date_period);
            let start_hm = eff_period.map_or((a.hour, a.minute), |p| apply_period(a, p));
            let mins = range_duration(start_hm, b, eff_period)?;
            let start = time_prefix_start(toks, used, i);
            for u in &mut used[start..end] {
                *u = true;
            }
            return Some((start_hm.0, start_hm.1, Some(mins)));
        }

        // 2. Giờ đơn hoặc khoảng giờ nhiều token ("14h - 15h30", "14h đến 15h30").
        let Some((a, mut end)) = parse_time_with_ampm(toks, used, i) else {
            continue;
        };

        // Kiểm tra khoảng giờ nhiều token: "<a_time> (- | đến | tới | to) <b_time> [buổi]".
        let mut period = None;
        if end < n && !used[end]
            && !(toks[end].bare == "toi" && parse_time_with_ampm(toks, used, end + 1).is_some())
            && let Some(p) = parse_period_word(&toks[end].bare)
        {
            period = Some(p);
            end += 1;
        }
        if end + 1 < n && !used[end] && !used[end + 1]
            && matches!(toks[end].bare.as_str(), "-" | "–" | "den" | "toi" | "tới" | "to")
            && let Some((b, mut b_end)) = parse_time_with_ampm(toks, used, end + 1)
        {
            let mut last = None;
            if b_end < n && !used[b_end] && let Some(p) = parse_period_word(&toks[b_end].bare) {
                last = Some(p);
                b_end += 1;
            }
            let first = period.or(last).or(date_period);
            let start_hm = first.map_or((a.hour, a.minute), |p| apply_period(a, p));
            let mins = range_duration(start_hm, b, last.or(date_period))?;
            let start = time_prefix_start(toks, used, i);
            used[start..b_end].fill(true);
            return Some((start_hm.0, start_hm.1, Some(mins)));
        }
        let mut start = time_prefix_start(toks, used, i);

        // Nếu chưa có buổi ở sau hoặc ở cụm ngày, kiểm tra buổi đứng ngay trước ("chiều 3h", "ăn tối 7h").
        if period.is_none()
            && !a.fixed
            && start > 0
            && !used[start - 1]
            && let Some(p) = parse_period_word(&toks[start - 1].bare)
        {
            period = Some(p);
            // Giữ lại chữ buổi trong tên nếu nó đi sau từ bữa ăn ("ăn tối 7h" -> tên "ăn tối", giờ 19:00).
            if !(start >= 2 && is_meal_prefix(&toks[start - 2].bare)) {
                start -= 1;
            }
        }

        let eff_period = period.or(date_period);
        let (h, m) = eff_period.map_or((a.hour, a.minute), |p| apply_period(a, p));
        for u in &mut used[start..end] {
            *u = true;
        }
        return Some((h, m, None));
    }
    None
}

fn time_prefix_start(toks: &[Tok<'_>], used: &[bool], i: usize) -> usize {
    if i == 0 || used[i - 1] {
        return i;
    }
    match toks[i - 1].bare.as_str() {
        "luc" => {
            if i >= 2 && !used[i - 2] && toks[i - 2].bare == "vao" {
                i - 2
            } else {
                i - 1
            }
        }
        "vao" | "tu" | "từ" | "at" => i - 1,
        _ => i,
    }
}

// ---- Quy đổi ngày ----

fn resolve_day(
    spec: Option<DateSpec>,
    default_day: Option<(i32, u8, u8)>,
    hm: Option<(u8, u8)>,
    clock: &Clock,
) -> Option<i64> {
    let today_dn = day_number(clock.year, clock.month, clock.day);
    let today_wd = weekday_of(today_dn);
    let now_min = u16::from(clock.hour) * 60 + u16::from(clock.minute);
    let ev_min = hm.map(|(h, m)| u16::from(h) * 60 + u16::from(m));

    match spec {
        None => {
            if let Some((y, m, d)) = default_day {
                return Some(day_number(y, m, d));
            }
            let em = ev_min?;
            Some(if em >= now_min { today_dn } else { today_dn + 1 })
        }
        Some(DateSpec::Rel(off)) => Some(today_dn + off),
        Some(DateSpec::Weekday { wd, next_week }) => {
            if next_week == Some(false) {
                Some(today_dn - i64::from(today_wd) + i64::from(wd))
            } else if next_week == Some(true) {
                let to_next_mon = i64::from(7 - today_wd);
                Some(today_dn + to_next_mon + i64::from(wd))
            } else {
                let mut delta = i64::from((wd + 7 - today_wd) % 7);
                if delta == 0 && ev_min.is_some_and(|em| em < now_min) {
                    delta = 7;
                }
                Some(today_dn + delta)
            }
        }
        Some(DateSpec::Dmy { day, month, year: Some(y) }) => {
            (day <= days_in(y, month)).then(|| day_number(y, month, day))
        }
        Some(DateSpec::Dmy { day, month, year: None }) => {
            for dy in 0..8 {
                let y = clock.year + dy;
                if day > days_in(y, month) {
                    continue;
                }
                let dn = day_number(y, month, day);
                let passed = dn < today_dn || (dn == today_dn && ev_min.is_some_and(|em| em < now_min));
                if !passed {
                    return Some(dn);
                }
            }
            None
        }
        Some(DateSpec::DayOfMonth(day)) => {
            for dm in 0..13 {
                let total = clock.year * 12 + i32::from(clock.month) - 1 + dm;
                let (y, m) = (total.div_euclid(12), (total.rem_euclid(12) + 1) as u8);
                if day > days_in(y, m) {
                    continue;
                }
                let dn = day_number(y, m, day);
                let passed = dn < today_dn || (dn == today_dn && ev_min.is_some_and(|em| em < now_min));
                if !passed {
                    return Some(dn);
                }
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widget::time::day_number;

    /// 14:05, thứ 6, 25/12/2026 (UTC+7).
    const NOW: Unix = 1_798_182_300;
    const OFF: Unix = 7 * 3_600;

    fn clock() -> Clock {
        Clock { unix: NOW, year: 2026, month: 12, day: 25, weekday: 4, hour: 14, minute: 5 }
    }

    fn local_unix(y: i32, m: u8, d: u8, h: u8, min: u8) -> Unix {
        day_number(y, m, d) * 86_400 + i64::from(h) * 3_600 + i64::from(min) * 60 - OFF
    }

    fn check(input: &str, want_title: &str, ymd: (i32, u8, u8), hm: (u8, u8), mins: u32, all_day: bool) {
        let got = parse(input, &clock()).unwrap_or_else(|| panic!("phải đọc được: {input:?}"));
        assert_eq!(got.title, want_title, "tên sai với {input:?}");
        assert_eq!(got.start, local_unix(ymd.0, ymd.1, ymd.2, hm.0, hm.1), "giờ sai với {input:?}");
        assert_eq!(got.minutes, mins, "độ dài sai với {input:?}");
        assert_eq!(got.all_day, all_day, "cả ngày sai với {input:?}");
    }

    #[test]
    fn parses_forty_plus_vietnamese_english_and_emoji_sentences() {
        // 1. Giờ cơ bản, chưa qua -> hôm nay (25/12/2026, 14:05).
        check("khám răng 15h", "khám răng", (2026, 12, 25), (15, 0), 60, false);
        check("họp nhóm 14h30", "họp nhóm", (2026, 12, 25), (14, 30), 60, false);
        check("review PR 16:45", "review PR", (2026, 12, 25), (16, 45), 60, false);
        check("gặp khách lúc 18h", "gặp khách", (2026, 12, 25), (18, 0), 60, false);
        check("uống thuốc 2h chiều", "uống thuốc", (2026, 12, 26), (14, 0), 60, false); // 14:00 đã qua -> mai
        check("chạy bộ 5h chiều", "chạy bộ", (2026, 12, 25), (17, 0), 60, false);
        check("đi học 7h sáng", "đi học", (2026, 12, 26), (7, 0), 60, false); // 7:00 đã qua -> mai
        check("ăn cơm 8h tối", "ăn cơm", (2026, 12, 25), (20, 0), 60, false);
        check("standup 9am", "standup", (2026, 12, 26), (9, 0), 60, false);
        check("demo sản phẩm 7:30 pm", "demo sản phẩm", (2026, 12, 25), (19, 30), 60, false);

        // 2. Khoảng giờ và độ dài.
        check("họp sprint 14h-15h30", "họp sprint", (2026, 12, 26), (14, 0), 90, false);
        check("học tiếng Anh 19h-20h30", "học tiếng Anh", (2026, 12, 25), (19, 0), 90, false);
        check("làm bài 2h-4h chiều", "làm bài", (2026, 12, 26), (14, 0), 120, false);
        check("workshop 15h trong 2 tiếng", "workshop", (2026, 12, 25), (15, 0), 120, false);
        check("gọi điện 16h 45 phút", "gọi điện", (2026, 12, 25), (16, 0), 45, false);
        check("tập thể dục 17h30 trong 1 tiếng 30 phút", "tập thể dục", (2026, 12, 25), (17, 30), 90, false);

        // 3. Ngày tương đối & buổi + ngày.
        check("gửi báo cáo hôm nay 17h", "gửi báo cáo", (2026, 12, 25), (17, 0), 60, false);
        check("khám răng mai 8h30", "khám răng", (2026, 12, 26), (8, 30), 60, false);
        check("đón bạn ngày mai 10h", "đón bạn", (2026, 12, 26), (10, 0), 60, false);
        check("đi chơi mốt 9h", "đi chơi", (2026, 12, 27), (9, 0), 60, false);
        check("về quê ngày kia 6h", "về quê", (2026, 12, 27), (6, 0), 60, false);
        check("họp sáng mai 9h", "họp", (2026, 12, 26), (9, 0), 60, false);
        check("xem phim tối nay 8h", "xem phim", (2026, 12, 25), (20, 0), 60, false);
        check("đá bóng chiều mai 4h", "đá bóng", (2026, 12, 26), (16, 0), 60, false);
        check("deploy today 5pm", "deploy", (2026, 12, 25), (17, 0), 60, false);
        check("Sync tomorrow 10:30 am", "Sync", (2026, 12, 26), (10, 30), 60, false);

        // 4. Thứ trong tuần (25/12/2026 là Thứ 6).
        check("họp nhóm t6 15h", "họp nhóm", (2026, 12, 25), (15, 0), 60, false); // T6 hôm nay, chưa qua
        check("họp nhóm t6 14h", "họp nhóm", (2027, 1, 1), (14, 0), 60, false); // T6 hôm nay, 14:00 đã qua -> 1/1/2027
        check("Gym Fri 7am", "Gym", (2027, 1, 1), (7, 0), 60, false); // Fri 7am đã qua -> 1/1/2027
        check("đi lễ cn 8h", "đi lễ", (2026, 12, 27), (8, 0), 60, false);
        check("ăn trưa chủ nhật 12h", "ăn trưa", (2026, 12, 27), (12, 0), 60, false);
        check("tổng kết thứ 6 tuần sau 15h", "tổng kết", (2027, 1, 1), (15, 0), 60, false);
        check("họp thứ 2 9h", "họp", (2026, 12, 28), (9, 0), 60, false);
        check("Call Friday 6pm", "Call", (2026, 12, 25), (18, 0), 60, false);

        // 5. Ngày/tháng cụ thể, qua thì sang năm sau, có năm riêng, ngày trong tháng.
        check("tiệc tất niên 28/12 19h", "tiệc tất niên", (2026, 12, 28), (19, 0), 60, false);
        check("họp đầu năm 1/1 14h", "họp đầu năm", (2027, 1, 1), (14, 0), 60, false);
        check("kỷ niệm 28/12/2027 10h", "kỷ niệm", (2027, 12, 28), (10, 0), 60, false);
        check("nộp thuế ngày 28 9h", "nộp thuế", (2026, 12, 28), (9, 0), 60, false);
        check("trả tiền nhà ngày 5 8h", "trả tiền nhà", (2027, 1, 5), (8, 0), 60, false);

        // 6. Sự kiện cả ngày (chỉ có ngày viết rõ, không có giờ).
        check("sinh nhật Nam 28/12", "sinh nhật Nam", (2026, 12, 28), (0, 0), 0, true);
        check("nghỉ phép thứ 6", "nghỉ phép", (2026, 12, 25), (0, 0), 0, true);
        check("đi Đà Lạt mai", "đi Đà Lạt", (2026, 12, 26), (0, 0), 0, true);
        check("Tết Dương lịch 1/1", "Tết Dương lịch", (2027, 1, 1), (0, 0), 0, true);

        // 7. Gõ không dấu vẫn hiểu, nhưng giữ nguyên dấu ở tên sự kiện.
        check("Kế hoạch quý 1 thu 6 tuan sau 14h", "Kế hoạch quý 1", (2027, 1, 1), (14, 0), 60, false);
        check("Khám mắt ngay mai 9h30", "Khám mắt", (2026, 12, 26), (9, 30), 60, false);
        check("Đi cà phê sang mai 8h", "Đi cà phê", (2026, 12, 26), (8, 0), 60, false);

        // 8. Emoji và chữ có dấu ở đầu, giữa, cuối câu (không bao giờ cắt sai UTF-8).
        check("🦷 Khám răng 15h30", "🦷 Khám răng", (2026, 12, 25), (15, 30), 60, false);
        check("15h30 🎂 Sinh nhật chị Ánh", "🎂 Sinh nhật chị Ánh", (2026, 12, 25), (15, 30), 60, false);
        check("Đi ăn 🍜 tối nay 7h với Đạt", "Đi ăn 🍜 với Đạt", (2026, 12, 25), (19, 0), 60, false);
        check("Ăn tối 7h", "Ăn tối", (2026, 12, 25), (19, 0), 60, false);
        check("Chúc mừng năm mới 🎉 1/1/2027", "Chúc mừng năm mới 🎉", (2027, 1, 1), (0, 0), 0, true);
        check("Thu tiền nhà 15h", "Thu tiền nhà", (2026, 12, 25), (15, 0), 60, false);
        check("Review the SAT 3pm", "Review the SAT", (2026, 12, 25), (15, 0), 60, false);
        check("Dentist sat 3pm", "Dentist", (2026, 12, 26), (15, 0), 60, false);
        check("Meet Thu 3pm", "Meet", (2026, 12, 31), (15, 0), 60, false);
        check("Họp 14h - 15h30", "Họp", (2026, 12, 26), (14, 0), 90, false);
        check("Đi ăn phở 🍲 ở quận 1 tối mai 7h", "Đi ăn phở 🍲 ở quận 1", (2026, 12, 26), (19, 0), 60, false);
        check("Sinh nhật nhuận 29/2 10h", "Sinh nhật nhuận", (2028, 2, 29), (10, 0), 60, false);
        assert_eq!(parse("khám răng 15h", &Clock::default()), None);
    }

    #[test]
    fn rejects_apps_projects_math_and_incomplete_inputs() {
        for bad in [
            "",
            "   ",
            "word 2016",
            "1/2",
            "t6",
            "7zip",
            "14:30",
            "hẹn giờ 10",
            "hẹn giờ 10 phút",
            "localhost:3000",
            "t3 code",
            "T3 Code",
            "visual studio code",
            "python 3.14",
            "du-an-web",
            "18% của 240",
            "1/2 + 3/4",
            "10/3",
            "2 + 3",
            "14h-15h30",
            "mai",
            "thứ 6",
            "28/12",
            "32/12 họp",
            "15/13 họp",
            "họp 25h",
            "họp 14:99",
            "chạy 45 phút",
        ] {
            assert_eq!(parse(bad, &clock()), None, "không được nhận nhầm: {bad:?}");
        }
    }

    #[test]
    fn parse_for_day_places_timed_event_on_selected_day_and_rejects_untimed() {
        // Đang chọn thứ 7 (26/12/2026), gõ có giờ -> nằm đúng 26/12.
        let w = parse_for_day("khám răng 15h", &clock(), (2026, 12, 26)).expect("có giờ phải thành sự kiện");
        assert_eq!(w.title, "khám răng");
        assert_eq!(w.start, local_unix(2026, 12, 26, 15, 0));
        assert!(!w.all_day);

        // Không có giờ -> None (thẻ Hôm nay sẽ thêm thành việc cần làm).
        assert_eq!(parse_for_day("mua sữa", &clock(), (2026, 12, 26)), None);
        assert_eq!(parse_for_day("sinh nhật Nam 28/12", &clock(), (2026, 12, 26)), None);
    }

    #[test]
    fn summary_formats_start_subtitle_as_expected() {
        let w = When { title: "họp nhóm".into(), start: local_unix(2027, 1, 1, 14, 0), minutes: 60, all_day: false };
        assert_eq!(summary(&w, &clock(), &Default::default()), "Thứ 6, 1/1 lúc 14:00–15:00");
        let cfg = crate::config::ClockConfig { twelve_hour: true, ..Default::default() };
        let late = When { start: local_unix(2027, 1, 1, 23, 30), ..w };
        assert!(summary(&late, &clock(), &cfg).ends_with("11:30 CH–12:30 SA"));
        let all = When { title: "nghỉ lễ".into(), start: local_unix(2027, 1, 1, 0, 0), minutes: 0, all_day: true };
        assert_eq!(summary(&all, &clock(), &Default::default()), "Thứ 6, 1/1 · Cả ngày");
    }

    #[test]
    fn review_b_sentences() {
        // Tên, số ngày từ 31/12/2026, giờ HHMM, độ dài (0 là cả ngày).
        let cases = [
            ("họp nhóm t6 14h", Some(("họp nhóm", 1, 1400, 60))),
            ("khám răng mai 8h30", Some(("khám răng", 1, 830, 60))),
            ("Gym Fri 7am", Some(("Gym", 1, 700, 60))),
            ("mua sữa mai", Some(("mua sữa", 1, 0, 0))),
            ("ngày kia đi Huế", Some(("đi Huế", 2, 0, 0))),
            ("họp thứ hai tuần sau 9h", Some(("họp", 4, 900, 60))),
            ("ăn trưa 12h", Some(("ăn trưa", 1, 1200, 60))),
            ("học 14h-15h30", Some(("học", 1, 1400, 90))),
            ("đi bơi 2h chiều", Some(("đi bơi", 1, 1400, 60))),
            ("gọi mẹ 7:30 pm", Some(("gọi mẹ", 1, 1930, 60))),
            ("họp lúc 8 giờ sáng", Some(("họp", 1, 800, 60))),
            ("họp ngày mai lúc 8 giờ", Some(("họp", 1, 800, 60))),
            ("hẹn bác sĩ 3 giờ chiều mai", Some(("hẹn bác sĩ", 1, 1500, 60))),
            ("đi học 7 giờ rưỡi", Some(("đi học", 1, 730, 60))),
            ("họp 8h trong 2 tiếng", Some(("họp", 1, 800, 120))),
            ("học 8h 30 phút", Some(("học", 1, 800, 30))),
            ("họp 8h rưỡi", Some(("họp", 1, 830, 60))),
            ("đón con 5h chiều mai", Some(("đón con", 1, 1700, 60))),
            ("ăn tối mai 7h", Some(("ăn tối", 1, 1900, 60))),
            ("ăn tối thứ 6 7h", Some(("ăn tối", 1, 1900, 60))),
            ("họp 02:30 chiều mai", Some(("họp", 1, 1430, 60))),
            ("họp 2h-4h chiều mai", Some(("họp", 1, 1400, 120))),
            ("trực 23h-1h", Some(("trực", 1, 2300, 120))),
            ("trực 22h đến 2h", Some(("trực", 1, 2200, 240))),
            ("trực 23:00-01:00", Some(("trực", 1, 2300, 120))),
            ("học từ 8h đến 10h", Some(("học", 1, 800, 120))),
            ("họp từ 9h sáng đến 11h sáng", Some(("họp", 1, 900, 120))),
            ("gọi mẹ lúc 12h đêm nay", Some(("gọi mẹ", 1, 0, 60))),
            ("mai 0h30 đón xe", Some(("đón xe", 1, 30, 60))),
            ("đón xe 0h15", Some(("đón xe", 1, 15, 60))),
            ("đón xe 23h45", Some(("đón xe", 0, 2345, 60))),
            ("họp thứ năm tuần này 8h", Some(("họp", 0, 800, 60))),
            ("sinh nhật 1/1", Some(("sinh nhật", 1, 0, 0))),
            ("giao hàng ngày 31", Some(("giao hàng", 0, 0, 0))),
            ("đóng tiền ngày 30", Some(("đóng tiền", 30, 0, 0))),
            ("đi chơi 29/2", Some(("đi chơi", 425, 0, 0))),
            ("đi chơi 29/2/2027", None),
            ("đi chơi 29/2/2027 8h", None),
            ("họp ngày 29 tháng 2 năm 2027", None),
            ("họp ngày 31 tháng 4", None),
            ("họp 31/4 9h", None),
            ("họp 24h mai", None),
            ("họp mai 8h70", None),
            ("họp ngày 1 tháng 1 năm 2027 9h", Some(("họp", 1, 900, 60))),
            ("Google Chrome", None),
            ("Visual Studio Code", None),
            ("Microsoft 365", None),
            ("Microsoft To Do", None),
            ("Zalo", None),
            ("Facebook Messenger", None),
            ("1/2 + 3/4", None),
            ("10/2 + 8", None),
            ("sqrt(16) + 1/2", None),
            ("1/2 + sin(30)", None),
            ("tìm một file", None),
            ("mua một cái bánh 8h", Some(("mua một cái bánh", 1, 800, 60))),
            ("gọi Mai 23h45", Some(("gọi Mai", 0, 2345, 60))),
            ("gọi cho tôi mai 8h", Some(("gọi cho tôi", 1, 800, 60))),
            ("nhắc tôi 8h uống thuốc", Some(("nhắc tôi uống thuốc", 1, 800, 60))),
            ("thứ 7 gặp bạn 7h tối", Some(("gặp bạn", 2, 1900, 60))),
            ("chiều mai họp 3h", Some(("họp", 1, 1500, 60))),
            ("họp sáng mai", Some(("họp", 1, 0, 0))),
            ("đi chợ mốt 6h", Some(("đi chợ", 2, 600, 60))),
            ("họp 31/12 23h55", Some(("họp", 0, 2355, 60))),
            ("họp ngày 31 tháng 12 năm 2026 23h55", Some(("họp", 0, 2355, 60))),
            ("họp 9h ngày 14/3/2027", Some(("họp", 73, 900, 60))),
            ("gặp Mai 23h50", Some(("gặp Mai", 0, 2350, 60))),
            ("hẹn Mai 7h", Some(("hẹn Mai", 1, 700, 60))),
            ("nhắn Mai mai 6h", Some(("nhắn Mai", 1, 600, 60))),
            ("Mai gặp bạn 23h50", Some(("gặp bạn", 1, 2350, 60))),
            ("gọi mai 23h50", Some(("gọi", 1, 2350, 60))),
            ("gọi tôi 9h", Some(("gọi tôi", 1, 900, 60))),
            ("mua một vé mai", Some(("mua một vé", 1, 0, 0))),
            ("học luc 9 gio ruoi", Some(("học", 1, 930, 60))),
            ("học 9h rưỡi tối", Some(("học", 1, 2130, 60))),
            ("học 9 giờ sáng trong 2 giờ", Some(("học", 1, 900, 120))),
            ("trực 21h-3h", Some(("trực", 1, 2100, 360))),
            ("trực 22h đến 0h", Some(("trực", 1, 2200, 120))),
            ("học 8h sáng đến 2h chiều", Some(("học", 1, 800, 360))),
            ("học 9 giờ sáng tới 11 giờ sáng", Some(("học", 1, 900, 120))),
            ("ăn trưa mai 1h", Some(("ăn trưa", 1, 1300, 60))),
            ("ăn tối t7 06:30", Some(("ăn tối", 2, 1830, 60))),
            ("họp t2 tuần này 9h", Some(("họp", -3, 900, 60))),
            ("họp t2 tuần tới 9h", Some(("họp", 4, 900, 60))),
            ("trực 12h30 đêm nay", Some(("trực", 1, 30, 60))),
            ("họp 1/1/2026", None),
            ("họp 1/11/2026", Some(("họp", -60, 0, 0))),
            ("họp 31/10/2026 23h55", None),
            ("họp 31/6 mai", None),
            ("họp 0/1 8h", None),
            ("họp ngày 32 8h", None),
            ("họp ngày 31 tháng 2 9h", None),
            ("họp ngày 1 tháng 13 9h", None),
            ("họp 9h-25h mai", None),
            ("họp mai 24:00", None),
            ("họp mai lúc 25 giờ", None),
            ("cos(0)+1/2", None),
            ("1/2*log(2)", None),
            ("họp 13pm mai", None),
            ("truc 22h toi 2h", Some(("truc", 1, 2200, 240))),
            ("ăn mai 7h", Some(("ăn mai", 1, 700, 60))),
            ("gặp Sáng 23h45", Some(("gặp Sáng", 0, 2345, 60))),
            ("họp (nhóm A) 1/1 8h-9h", Some(("họp (nhóm A)", 1, 800, 60))),
            ("họp 08:30 tối", Some(("họp", 1, 2030, 60))),
        ];
        let day = day_number(2026, 12, 31);
        let mut wrong = vec![];
        for (i, (input, expected)) in cases.into_iter().enumerate() {
            let offset = if i == 65 { -5 * 3600 } else { OFF };
            let c = Clock { unix: day * 86400 + 23 * 3600 + 1800 - offset, year: 2026, month: 12, day: 31, weekday: 3, hour: 23, minute: 30 };
            let want = expected.map(|(title, delta, hm, minutes)| When {
                title: title.into(), start: (day + delta) * 86400 + (hm / 100 * 60 + hm % 100) * 60 - offset,
                minutes, all_day: minutes == 0,
            });
            let got = parse(input, &c);
            if got != want {
                wrong.push(format!("{} {input}: {got:?} != {want:?}", i + 1));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn preview_duration() {
        let w = parse("học 8h 30 phút", &clock()).unwrap();
        assert!(summary(&w, &clock(), &Default::default()).contains("08:00–08:30"));
    }
}
