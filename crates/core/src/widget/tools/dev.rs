//! Đồ nghề viết code: JSON, Base64, URL, Băm, UUID, Giờ Unix, Hệ cơ số, Chữ, JWT.

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;

use super::{Do, hash};
use crate::app::App;
use crate::data::Clock;
use crate::msg::Action;
use crate::widget::time;
use crate::widget::{Block, Button, Choice, Do as WidgetDo, Face, Field, Line, Tile, Tone};

pub const TAB_COUNT: usize = 9;


pub struct State {
    pub inputs: [String; TAB_COUNT],
    pub uuid_salt: u64,
    pub uuid_seq: u64,
    pub uuid_gen: Option<(String, String)>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inputs: std::array::from_fn(|_| String::new()),
            uuid_salt: RandomState::new().hash_one(0u64),
            uuid_seq: 0,
            uuid_gen: None,
        }
    }
}

impl State {
    pub fn clear(&mut self, now: u64) {
        for s in &mut self.inputs {
            s.clear();
        }
        self.uuid_gen = None;
        self.uuid_salt = RandomState::new().hash_one(now.wrapping_add(self.uuid_seq));
    }
}

fn dev_input(s: String) -> Action {
    Action::Widget(WidgetDo::Tools(Do::DevInput(s)))
}

fn copy(s: String) -> Action {
    Action::Copy(s)
}

pub fn face(app: &App) -> Face {
    let tab = app.tab("dev_tools").min(TAB_COUNT - 1);
    let tabs: [&str; TAB_COUNT] = ["JSON", "Base64", "URL", crate::t!("Băm", "Hash"), "UUID", crate::t!("Giờ Unix", "Unix time"), crate::t!("Hệ cơ số", "Bases"), crate::t!("Chữ", "Text"), "JWT"];
    let choices: Vec<Choice> = tabs
        .iter()
        .enumerate()
        .map(|(i, label)| Choice {
            label: (*label).into(),
            on: i == tab,
            action: Action::Widget(WidgetDo::Tab("dev_tools", i)),
        })
        .collect();
    let input = app.widgets.tools.dev.inputs[tab].as_str();
    let mut card = vec![Block::Choices(choices)];
    match tab {
        0 => json_blocks(input, &mut card),
        1 => base64_blocks(input, &mut card),
        2 => url_blocks(input, &mut card),
        3 => hash_blocks(input, &mut card),
        4 => uuid_blocks(app, &mut card),
        5 => unix_blocks(app, input, &mut card),
        6 => radix_blocks(input, &mut card),
        7 => text_blocks(input, &mut card),
        _ => jwt_blocks(app, input, &mut card),
    }
    Face { chip: vec![], card }
}

// ---- 1. JSON ----

/// Kiểm tra bằng `serde_json`, rồi thụt dòng và làm gọn theo ký tự để giữ nguyên thứ tự khoá và số viết nguyên văn.
pub fn json_format(input: &str) -> Result<(String, String), (usize, usize, String)> {
    serde_json::from_str::<serde::de::IgnoredAny>(input).map_err(|e| {
        let kind = match e.classify() {
            serde_json::error::Category::Eof => crate::t!("Thiếu dấu đóng ở cuối JSON", "Missing closing delimiter"),
            serde_json::error::Category::Syntax => crate::t!("Sai cú pháp JSON", "JSON syntax error"),
            _ => crate::t!("JSON không hợp lệ", "Invalid JSON"),
        };
        (e.line(), e.column(), kind.into())
    })?;
    Ok((format_json_tokens(input, true), format_json_tokens(input, false)))
}

fn format_json_tokens(input: &str, pretty: bool) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len() + if pretty { input.len() / 2 } else { 0 });
    let mut i = 0;
    let mut indent: usize = 0;
    let mut in_str = false;
    let mut escaped = false;

    let next_non_ws = |mut j: usize| -> Option<u8> {
        while j < bytes.len() {
            let b = bytes[j];
            if !matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                return Some(b);
            }
            j += 1;
        }
        None
    };

    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            let ch = input[i..].chars().next().unwrap();
            out.push(ch);
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
            i += ch.len_utf8();
            continue;
        }
        if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
            i += 1;
            continue;
        }
        match b {
            b'"' => {
                in_str = true;
                out.push('"');
                i += 1;
            }
            b'{' | b'[' => {
                out.push(b as char);
                let close = if b == b'{' { b'}' } else { b']' };
                if pretty && next_non_ws(i + 1) != Some(close) {
                    indent += 1;
                    out.push('\n');
                    for _ in 0..indent * 2 {
                        out.push(' ');
                    }
                }
                i += 1;
            }
            b'}' | b']' => {
                if pretty {
                    let empty = out.ends_with('{') && b == b'}' || out.ends_with('[') && b == b']';
                    if !empty {
                        indent = indent.saturating_sub(1);
                        out.push('\n');
                        for _ in 0..indent * 2 {
                            out.push(' ');
                        }
                    }
                }
                out.push(b as char);
                i += 1;
            }
            b',' => {
                out.push(',');
                if pretty {
                    out.push('\n');
                    for _ in 0..indent * 2 {
                        out.push(' ');
                    }
                }
                i += 1;
            }
            b':' => {
                out.push(':');
                if pretty {
                    out.push(' ');
                }
                i += 1;
            }
            _ => {
                let ch = input[i..].chars().next().unwrap();
                out.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    out
}

fn json_blocks(input: &str, card: &mut Vec<Block>) {
    card.push(Block::Field(Field { hint: crate::t!("Dán JSON rồi nhấn Enter", "Paste JSON, press Enter").into(), make: dev_input }));
    if input.trim().is_empty() {
        card.push(Block::Note(crate::t!("Làm gọn hoặc thụt dòng, giữ nguyên thứ tự khoá và số.", "Minify or indent, keeping key order and numbers.").into()));
        return;
    }
    match json_format(input) {
        Ok((pretty, compact)) => {
            let line_count = pretty.lines().count();
            card.push(Block::Lines(vec![
                Line::new(crate::t!("Thụt dòng", "Indent"), crate::tf!("{line_count} dòng", "{line_count} lines" | "{line_count} line" if line_count == 1)).action(copy(pretty.clone())),
                Line::new(crate::t!("Làm gọn", "Minify"), "").under(compact.clone()).action(copy(compact)),
            ]));
            card.push(Block::Note(preview_lines(&pretty, 6)));
        }
        Err((line, col, msg)) => {
            card.push(Block::Lines(vec![
                Line::new(msg, crate::tf!("Dòng {line}, cột {col}", "Line {line}, column {col}")).tone(Tone::Bad),
            ]));
        }
    }
}

fn preview_lines(s: &str, max_lines: usize) -> String {
    let lines: Vec<&str> = s.lines().collect();
    if lines.len() <= max_lines {
        return s.into();
    }
    let mut out = lines[..max_lines - 1].join("\n");
    out.push_str(&crate::tf!("\n… (còn {} dòng nữa)", "\n… ({} more lines)", lines.len() - (max_lines - 1)));
    out
}

// ---- 2. Base64 ----

fn base64_blocks(input: &str, card: &mut Vec<Block>) {
    card.push(Block::Field(Field { hint: crate::t!("Gõ chữ hoặc dán Base64, nhấn Enter", "Enter text or Base64, press Enter").into(), make: dev_input }));
    if input.is_empty() {
        card.push(Block::Note(crate::t!("Mã hoá và giải mã Base64 theo chuẩn RFC 4648.", "Encode and decode Base64 per RFC 4648.").into()));
        return;
    }
    let encoded = hash::base64_encode(input.as_bytes());
    let mut lines = vec![Line::new(crate::t!("Mã hoá", "Encode"), "").under(encoded.clone()).action(copy(encoded))];

    let decoded = hash::base64_decode(input).or_else(|_| hash::base64url_decode(input));
    match decoded {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) => lines.push(Line::new(crate::t!("Giải mã", "Decode"), "").under(text.clone()).action(copy(text))),
            Err(e) => {
                let hex = hash::hex_lower(e.as_bytes());
                lines.push(Line::new(crate::t!("Giải mã (hex)", "Decode (hex)"), "").under(hex.clone()).action(copy(hex)));
            }
        },
        Err(_) => lines.push(Line::new(crate::t!("Giải mã", "Decode"), crate::t!("Không phải Base64 hợp lệ", "Invalid Base64")).tone(Tone::Muted)),
    }
    card.push(Block::Lines(lines));
}

// ---- 3. URL ----

fn url_blocks(input: &str, card: &mut Vec<Block>) {
    card.push(Block::Field(Field { hint: crate::t!("Gõ hoặc dán chữ / URL, nhấn Enter", "Enter text or URL, press Enter").into(), make: dev_input }));
    if input.is_empty() {
        card.push(Block::Note(crate::t!("Mã hoá và giải mã ký tự phần trăm theo RFC 3986.", "Percent encoding and decoding per RFC 3986.").into()));
        return;
    }
    let encoded = hash::url_encode(input);
    let mut lines = vec![Line::new(crate::t!("Mã hoá", "Encode"), "").under(encoded.clone()).action(copy(encoded))];
    match hash::url_decode(input) {
        Ok(decoded) => lines.push(Line::new(crate::t!("Giải mã", "Decode"), "").under(decoded.clone()).action(copy(decoded))),
        Err(why) => lines.push(Line::new(crate::t!("Giải mã", "Decode"), why).tone(Tone::Muted)),
    }
    card.push(Block::Lines(lines));
}

// ---- 4. Băm ----

fn hash_blocks(input: &str, card: &mut Vec<Block>) {
    card.push(Block::Field(Field { hint: crate::t!("Gõ chuỗi cần băm, nhấn Enter", "Enter text to hash, press Enter").into(), make: dev_input }));
    if input.is_empty() {
        card.push(Block::Note(crate::t!("Tính nhanh MD5, SHA-1 và SHA-256. Bấm dòng để chép.", "MD5, SHA-1 and SHA-256. Click a row to copy.").into()));
        return;
    }
    let bytes = input.as_bytes();
    let m = hash::md5(bytes);
    let s1 = hash::sha1(bytes);
    let s256 = hash::sha256(bytes);
    card.push(Block::Lines(vec![
        Line::new("MD5", "").under(m.clone()).action(copy(m)),
        Line::new("SHA-1", "").under(s1.clone()).action(copy(s1)),
        Line::new("SHA-256", "").under(s256.clone()).action(copy(s256)),
    ]));
}

// ---- 5. UUID ----

/// Sinh số giả ngẫu nhiên từ `RandomState` trộn với `app.now`.
/// Không đạt chuẩn mật mã, chỉ dùng làm mã định danh — tuyệt đối không dùng làm khoá bí mật.
fn pseudo_random_bytes(seed_a: u64, seed_b: u64) -> [u8; 16] {
    let rs = RandomState::new();
    let x = rs.hash_one((seed_a, seed_b, 0x9e37_79b9_7f4a_7c15_u64));
    let y = rs.hash_one((x, seed_b.wrapping_add(1), 0xbf58_476d_1ce4_e5b9_u64));
    let mut out = [0u8; 16];
    out[..8].copy_from_slice(&x.to_le_bytes());
    out[8..].copy_from_slice(&y.to_le_bytes());
    out
}

fn format_uuid(b: [u8; 16]) -> String {
    let h = hash::hex_lower(&b);
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

fn make_uuid_pair(unix_ms: u64, seed_a: u64, seed_b: u64) -> (String, String) {
    let mut v4 = pseudo_random_bytes(seed_a, seed_b);
    v4[6] = (v4[6] & 0x0f) | 0x40;
    v4[8] = (v4[8] & 0x3f) | 0x80;

    let mut v7 = pseudo_random_bytes(seed_a.wrapping_add(1), seed_b ^ 0xa5a5_5a5a);
    let ts = unix_ms.to_be_bytes();
    v7[0..6].copy_from_slice(&ts[2..8]);
    v7[6] = (v7[6] & 0x0f) | 0x70;
    v7[8] = (v7[8] & 0x3f) | 0x80;

    (format_uuid(v4), format_uuid(v7))
}

fn app_unix_ms(app: &App) -> u64 {
    if app.clock.unix > 0 {
        (app.clock.unix as u64)
            .saturating_mul(1_000)
            .saturating_add(app.now.saturating_sub(app.clock_at))
    } else {
        app.now
    }
}

pub fn generate_uuids(app: &mut App) {
    let unix_ms = app_unix_ms(app);
    let now = app.now;
    let dev = &mut app.widgets.tools.dev;
    dev.uuid_seq = dev.uuid_seq.wrapping_add(1);
    let seed_a = dev.uuid_salt.wrapping_add(dev.uuid_seq);
    let seed_b = now ^ unix_ms;
    dev.uuid_gen = Some(make_uuid_pair(unix_ms, seed_a, seed_b));
}

/// Tạo cặp UUID cố định từ hạt giống để hiển thị ổn định trước khi bấm "Tạo mới".
fn preview_uuid_pair(app: &App) -> (String, String) {
    if let Some(pair) = &app.widgets.tools.dev.uuid_gen {
        return pair.clone();
    }
    let s = app.widgets.tools.dev.uuid_salt;
    let unix_ms = app_unix_ms(app);
    // Không gọi `RandomState::new()` trong `face` để ảnh dựng ra ổn định giữa các khung hình.
    let mix = |x: u64| {
        let mut z = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    };
    let fill = |a: u64, b: u64| {
        let mut out = [0u8; 16];
        out[..8].copy_from_slice(&mix(a).to_le_bytes());
        out[8..].copy_from_slice(&mix(b).to_le_bytes());
        out
    };
    let mut v4 = fill(s, s ^ 0x1234_5678);
    v4[6] = (v4[6] & 0x0f) | 0x40;
    v4[8] = (v4[8] & 0x3f) | 0x80;

    let mut v7 = fill(s ^ 0x8765_4321, unix_ms);
    let ts = unix_ms.to_be_bytes();
    v7[0..6].copy_from_slice(&ts[2..8]);
    v7[6] = (v7[6] & 0x0f) | 0x70;
    v7[8] = (v7[8] & 0x3f) | 0x80;
    (format_uuid(v4), format_uuid(v7))
}

fn uuid_blocks(app: &App, card: &mut Vec<Block>) {
    let (v4, v7) = preview_uuid_pair(app);
    card.push(Block::Buttons(vec![
        Button::new(crate::t!("Tạo mới", "New"), Action::Widget(WidgetDo::Tools(Do::NewUuid))).main(),
    ]));
    card.push(Block::Lines(vec![
        Line::new("UUID v4", "").under(v4.clone()).action(copy(v4)),
        Line::new("UUID v7", "").under(v7.clone()).action(copy(v7)),
    ]));
    card.push(Block::Note(crate::t!("Bấm dòng để chép. Chỉ dùng làm mã định danh, không dùng làm khoá bí mật.", "Click a row to copy. For IDs only. Never use as secrets.").into()));
}

// ---- 6. Giờ Unix ----

fn local_offset_secs(c: &Clock) -> i64 {
    if c.year == 0 {
        return 0;
    }
    let local_secs = time::day_number(c.year, c.month, c.day) * 86_400
        + i64::from(c.hour) * 3_600
        + i64::from(c.minute) * 60
        + c.unix.rem_euclid(60);
    let diff = local_secs - c.unix;
    ((diff + if diff >= 0 { 450 } else { -450 }) / 900) * 900
}

fn format_offset(offset_secs: i64) -> String {
    let sign = if offset_secs >= 0 { '+' } else { '-' };
    let abs = offset_secs.abs();
    format!("{sign}{:02}:{:02}", abs / 3_600, (abs % 3_600) / 60)
}

fn split_timestamp(ms: i64, offset_secs: i64) -> (i32, u8, u8, u8, u8, u8, u16) {
    let shifted = ms.saturating_add(offset_secs.saturating_mul(1_000));
    let secs = shifted.div_euclid(1_000);
    let sub_ms = shifted.rem_euclid(1_000) as u16;
    let day = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    let (y, m, d) = time::date_of(day);
    ((y), m, d, (sod / 3_600) as u8, ((sod % 3_600) / 60) as u8, (sod % 60) as u8, sub_ms)
}

fn format_local_dt(app: &App, ms: i64, offset_secs: i64) -> String {
    let (y, m, d, hh, mm, ss, sub) = split_timestamp(ms, offset_secs);
    let mut time = app.config.clock.time(hh, mm, Some(ss));
    if sub != 0 {
        time.insert_str(8, &format!(".{sub:03}"));
    }
    crate::tf!("{d:02}/{m:02}/{y:04} {time}", "{y:04}-{m:02}-{d:02} {time}")
}

fn format_utc_iso(ms: i64) -> String {
    let (y, m, d, hh, mm, ss, sub) = split_timestamp(ms, 0);
    if sub == 0 {
        format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
    } else {
        format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}.{sub:03}Z")
    }
}

/// Đọc số giây/mili giây Unix hoặc chuỗi ngày giờ, trả về `(giây, mili giây)`.
pub fn parse_unix_or_date(raw: &str, clock: &Clock) -> Option<(i64, i64)> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    // 1. Thử đọc số nguyên Unix (có thể kèm hậu tố `s` hoặc `ms`).
    let (num_part, forced_ms) = if let Some(p) = s.strip_suffix("ms") {
        (p.trim(), Some(true))
    } else if let Some(p) = s.strip_suffix('s') {
        (p.trim(), Some(false))
    } else {
        (s, None)
    };
    if let Ok(n) = num_part.parse::<i64>() {
        let is_ms = forced_ms.unwrap_or(n.unsigned_abs() >= 100_000_000_000);
        return if is_ms {
            Some((n.div_euclid(1_000), n))
        } else {
            Some((n, n.checked_mul(1_000)?))
        };
    }
    // 2. Thử đọc chuỗi ngày ISO (`YYYY-MM-DD[...]`) hoặc kiểu Việt Nam (`DD/MM/YYYY[...]`).
    parse_datetime(s, local_offset_secs(clock)).map(|ms| (ms.div_euclid(1_000), ms))
}

fn parse_datetime(s: &str, default_offset: i64) -> Option<i64> {
    let (date_part, time_part) = match s.find(['T', 't', ' ']) {
        Some(pos) => (&s[..pos], s[pos + 1..].trim()),
        None => (s, ""),
    };
    let (year, month, day) = if date_part.contains('-') {
        let mut p = date_part.split('-');
        let y: i32 = p.next()?.parse().ok()?;
        let m: u8 = p.next()?.parse().ok()?;
        let d: u8 = p.next()?.parse().ok()?;
        if p.next().is_some() {
            return None;
        }
        (y, m, d)
    } else if date_part.contains('/') {
        let mut p = date_part.split('/');
        let d: u8 = p.next()?.parse().ok()?;
        let m: u8 = p.next()?.parse().ok()?;
        let y: i32 = p.next()?.parse().ok()?;
        if p.next().is_some() {
            return None;
        }
        (y, m, d)
    } else {
        return None;
    };
    if !(1..=12).contains(&month) || day < 1 || day > time::days_in(year, month) {
        return None;
    }

    let (hh, mm, ss, ms, offset) = if time_part.is_empty() {
        (0u8, 0u8, 0u8, 0u16, default_offset)
    } else {
        parse_time_and_tz(time_part, default_offset)?
    };
    let days = time::day_number(year, month, day);
    let secs = days.checked_mul(86_400)?
        + i64::from(hh) * 3_600
        + i64::from(mm) * 60
        + i64::from(ss)
        - offset;
    secs.checked_mul(1_000)?.checked_add(i64::from(ms))
}

fn parse_time_and_tz(s: &str, default_offset: i64) -> Option<(u8, u8, u8, u16, i64)> {
    let (clock_part, offset) = if let Some(p) = s.strip_suffix(['Z', 'z']) {
        (p, 0)
    } else if let Some(pos) = s.rfind(['+', '-']) {
        let off = parse_tz_offset(&s[pos..])?;
        (&s[..pos], off)
    } else {
        (s, default_offset)
    };
    let (hms, frac) = match clock_part.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (clock_part, None),
    };
    let mut p = hms.split(':');
    let hh: u8 = p.next()?.parse().ok()?;
    let mm: u8 = p.next()?.parse().ok()?;
    let ss: u8 = match p.next() {
        Some(v) => v.parse().ok()?,
        None => 0,
    };
    if p.next().is_some() || hh > 23 || mm > 59 || ss > 59 {
        return None;
    }
    let ms = match frac {
        None => 0u16,
        Some(f) if !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()) => {
            let mut v = 0u16;
            for i in 0..3 {
                let d = f.as_bytes().get(i).map_or(0, |b| u16::from(b - b'0'));
                v = v * 10 + d;
            }
            v
        }
        _ => return None,
    };
    Some((hh, mm, ss, ms, offset))
}

fn parse_tz_offset(s: &str) -> Option<i64> {
    let sign = match s.as_bytes().first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let rest = &s[1..];
    let (h, m) = if let Some((a, b)) = rest.split_once(':') {
        (a.parse::<i64>().ok()?, b.parse::<i64>().ok()?)
    } else if rest.len() == 4 && rest.is_ascii() {
        (rest[..2].parse::<i64>().ok()?, rest[2..].parse::<i64>().ok()?)
    } else if rest.len() == 2 {
        (rest.parse::<i64>().ok()?, 0)
    } else {
        return None;
    };
    if !(0..=23).contains(&h) || !(0..=59).contains(&m) {
        return None;
    }
    Some(sign * (h * 3_600 + m * 60))
}

fn unix_blocks(app: &App, input: &str, card: &mut Vec<Block>) {
    card.push(Block::Field(Field { hint: crate::t!("Số Unix hoặc 2026-12-24 14:05", "Unix time or 2026-12-24 14:05").into(), make: dev_input }));
    let offset = local_offset_secs(&app.clock);
    let (secs, ms, is_now) = if input.trim().is_empty() {
        let ms = app_unix_ms(app) as i64;
        (ms.div_euclid(1_000), ms, true)
    } else if let Some((s, m)) = parse_unix_or_date(input, &app.clock) {
        (s, m, false)
    } else {
        card.push(Block::Lines(vec![
            Line::new(crate::t!("Không đọc được mốc giờ", "Invalid timestamp"), crate::t!("Thử 1798095900 hoặc 24/12/2026 14:05", "Try 1798095900 or 2026-12-24 14:05")).tone(Tone::Bad),
        ]));
        return;
    };

    let s_txt = secs.to_string();
    let ms_txt = ms.to_string();
    let local_txt = format_local_dt(app, ms, offset);
    let utc_txt = format_utc_iso(ms);
    let local_label = crate::tf!("Giờ máy ({})", "Local ({})", format_offset(offset));

    card.push(Block::Lines(vec![
        Line::new(crate::t!("Giây", "Seconds"), s_txt.clone()).action(copy(s_txt)),
        Line::new(crate::t!("Mili giây", "Milliseconds"), ms_txt.clone()).action(copy(ms_txt)),
        Line::new(local_label, local_txt.clone()).action(copy(local_txt)),
        Line::new("UTC", utc_txt.clone()).action(copy(utc_txt)),
    ]));
    if is_now {
        card.push(Block::Note(crate::t!("Đang hiện giờ hiện tại. Gõ số Unix hoặc ngày giờ rồi nhấn Enter.", "Showing current time. Enter Unix time or a date and time.").into()));
    }
}

// ---- 7. Hệ cơ số ----

pub fn parse_radix(raw: &str) -> Option<i128> {
    let cleaned: String = raw.trim().chars().filter(|&c| c != '_' && c != ' ').collect();
    if cleaned.is_empty() {
        return None;
    }
    let (neg, body) = match cleaned.chars().next()? {
        '-' | '−' => (true, &cleaned[cleaned.chars().next()?.len_utf8()..]),
        '+' => (false, &cleaned[1..]),
        _ => (false, cleaned.as_str()),
    };
    if body.is_empty() {
        return None;
    }
    let (radix, digits) = if let Some(d) = body.strip_prefix("0b").or_else(|| body.strip_prefix("0B")) {
        (2, d)
    } else if let Some(d) = body.strip_prefix("0o").or_else(|| body.strip_prefix("0O")) {
        (8, d)
    } else if let Some(d) = body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")).or_else(|| body.strip_prefix('#')) {
        (16, d)
    } else if body.bytes().all(|b| b.is_ascii_digit()) {
        (10, body)
    } else if body.bytes().all(|b| b.is_ascii_hexdigit()) {
        (16, body)
    } else {
        return None;
    };
    let mag = u128::from_str_radix(digits, radix).ok()?;
    if neg {
        if mag == (i128::MAX as u128) + 1 {
            Some(i128::MIN)
        } else {
            i128::try_from(mag).ok().map(|v| -v)
        }
    } else {
        i128::try_from(mag).ok()
    }
}

fn format_radix(n: i128, radix: u32) -> String {
    let sign = if n < 0 { "-" } else { "" };
    let mag = n.unsigned_abs();
    match radix {
        2 => format!("{sign}{mag:b}"),
        8 => format!("{sign}{mag:o}"),
        10 => format!("{sign}{mag}"),
        _ => format!("{sign}{mag:X}"),
    }
}

fn radix_line(title: &str, value: String) -> Line {
    if value.len() > 22 {
        Line::new(title, "").under(value.clone()).action(copy(value))
    } else {
        Line::new(title, value.clone()).action(copy(value))
    }
}

fn radix_blocks(input: &str, card: &mut Vec<Block>) {
    card.push(Block::Field(Field { hint: crate::t!("Ví dụ 255, 0xff, 0b1010, 0o377", "Try 255, 0xff, 0b1010, 0o377").into(), make: dev_input }));
    if input.trim().is_empty() {
        card.push(Block::Note(crate::t!("Đổi giữa cơ số 2, 8, 10 và 16. Nhận tiền tố 0b, 0o, 0x.", "Convert bases 2, 8, 10 and 16. Supports 0b, 0o, 0x.").into()));
        return;
    }
    let Some(n) = parse_radix(input) else {
        card.push(Block::Lines(vec![
            Line::new(crate::t!("Không phải số nguyên hợp lệ", "Invalid integer"), crate::t!("Dùng 0b, 0o, 0x hoặc hệ 10", "Use 0b, 0o, 0x or decimal")).tone(Tone::Bad),
        ]));
        return;
    };
    card.push(Block::Lines(vec![
        radix_line(crate::t!("Nhị phân (2)", "Binary (2)"), format_radix(n, 2)),
        radix_line(crate::t!("Bát phân (8)", "Octal (8)"), format_radix(n, 8)),
        radix_line(crate::t!("Thập phân (10)", "Decimal (10)"), format_radix(n, 10)),
        radix_line(crate::t!("Thập lục phân (16)", "Hex (16)"), format_radix(n, 16)),
    ]));
}

// ---- 8. Chữ ----

const VI_MAP: [(&str, char); 14] = [
    ("àáạảãâầấậẩẫăằắặẳẵ", 'a'),
    ("ÀÁẠẢÃÂẦẤẬẨẪĂẰẮẶẲẴ", 'A'),
    ("èéẹẻẽêềếệểễ", 'e'),
    ("ÈÉẸẺẼÊỀẾỆỂỄ", 'E'),
    ("ìíịỉĩ", 'i'),
    ("ÌÍỊỈĨ", 'I'),
    ("òóọỏõôồốộổỗơờớợởỡ", 'o'),
    ("ÒÓỌỎÕÔỒỐỘỔỖƠỜỚỢỞỠ", 'O'),
    ("ùúụủũưừứựửữ", 'u'),
    ("ÙÚỤỦŨƯỪỨỰỬỮ", 'U'),
    ("ỳýỵỷỹ", 'y'),
    ("ỲÝỴỶỸ", 'Y'),
    ("đ", 'd'),
    ("Đ", 'D'),
];

/// Bỏ dấu tiếng Việt và giữ nguyên chữ hoa / chữ thường.
pub fn strip_vietnamese(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if ('\u{300}'..='\u{36f}').contains(&c) {
            continue;
        }
        if c.is_ascii() {
            out.push(c);
            continue;
        }
        let mapped = VI_MAP.iter().find_map(|(chars, base)| chars.contains(c).then_some(*base));
        out.push(mapped.unwrap_or(c));
    }
    out
}

/// Tách từ thông minh cho camelCase, PascalCase, snake_case, kebab-case và tiếng Việt.
fn split_words(s: &str) -> Vec<String> {
    let plain = strip_vietnamese(s);
    let chars: Vec<char> = plain.chars().collect();
    let mut words = Vec::new();
    let mut cur = String::new();

    for (i, &c) in chars.iter().enumerate() {
        if !c.is_alphanumeric() {
            if !cur.is_empty() {
                words.push(std::mem::take(&mut cur));
            }
            continue;
        }
        let prev = i.checked_sub(1).map(|p| chars[p]);
        let next = chars.get(i + 1).copied();
        let boundary = !cur.is_empty()
            && c.is_uppercase()
            && (prev.is_some_and(|p| p.is_lowercase() || p.is_ascii_digit())
                || (prev.is_some_and(char::is_uppercase) && next.is_some_and(char::is_lowercase)));
        if boundary {
            words.push(std::mem::take(&mut cur));
        }
        for lc in c.to_lowercase() {
            cur.push(lc);
        }
    }
    if !cur.is_empty() {
        words.push(cur);
    }
    words
}

pub fn case_variants(s: &str) -> (String, String, String) {
    let words = split_words(s);
    let mut camel = String::new();
    for (i, w) in words.iter().enumerate() {
        if i == 0 {
            camel.push_str(w);
        } else {
            let mut ch = w.chars();
            if let Some(first) = ch.next() {
                for uc in first.to_uppercase() {
                    camel.push(uc);
                }
                camel.push_str(ch.as_str());
            }
        }
    }
    let snake = words.join("_");
    let kebab = words.join("-");
    (camel, snake, kebab)
}

fn text_blocks(input: &str, card: &mut Vec<Block>) {
    card.push(Block::Field(Field { hint: crate::t!("Gõ hoặc dán chữ, nhấn Enter", "Enter text, press Enter").into(), make: dev_input }));
    if input.is_empty() {
        card.push(Block::Note(crate::t!("Đếm ký tự, đếm từ, bỏ dấu tiếng Việt và đổi kiểu chữ.", "Count characters and words, strip accents and change case.").into()));
        return;
    }
    let chars = input.chars().count();
    let words = input.split_whitespace().count();
    let bytes = input.len();
    card.push(Block::Tiles(vec![
        Tile::new(chars.to_string(), crate::t!("Ký tự", "Chars")),
        Tile::new(words.to_string(), crate::t!("Từ", "Words")),
        Tile::new(bytes.to_string(), "Byte"),
    ]));
    let stripped = strip_vietnamese(input);
    let (camel, snake, kebab) = case_variants(input);
    card.push(Block::Lines(vec![
        Line::new(crate::t!("Bỏ dấu", "Strip accents"), "").under(stripped.clone()).action(copy(stripped)),
        Line::new("camelCase", "").under(camel.clone()).action(copy(camel)),
        Line::new("snake_case", "").under(snake.clone()).action(copy(snake)),
        Line::new("kebab-case", "").under(kebab.clone()).action(copy(kebab)),
    ]));
}

// ---- 9. JWT ----

/// Đọc phần đầu và phần thân của JWT. Không kiểm tra chữ ký.
pub fn decode_jwt(token: &str) -> Result<(String, String, Option<i64>), &'static str> {
    let raw = token.trim();
    let raw = raw.strip_prefix("Bearer ").or_else(|| raw.strip_prefix("bearer ")).unwrap_or(raw).trim();
    let mut parts = raw.split('.');
    let h_b64 = parts.next().filter(|s| !s.is_empty()).ok_or(crate::t!("JWT phải có ba phần cách nhau bằng dấu chấm", "JWT needs three dot-separated parts"))?;
    let p_b64 = parts.next().filter(|s| !s.is_empty()).ok_or(crate::t!("JWT thiếu phần thân", "Missing JWT payload"))?;
    let _sig = parts.next().ok_or(crate::t!("JWT thiếu phần chữ ký", "Missing JWT signature"))?;
    if parts.next().is_some() {
        return Err(crate::t!("JWT không được có hơn ba phần", "Too many JWT parts"));
    }
    let decode_json = |part: &str, what: &'static str| -> Result<String, &'static str> {
        let bytes = hash::base64url_decode(part).map_err(|_| what)?;
        let text = String::from_utf8(bytes).map_err(|_| what)?;
        json_format(&text).map(|(pretty, _)| pretty).map_err(|_| what)
    };
    let header = decode_json(h_b64, crate::t!("Phần đầu JWT không phải JSON hợp lệ", "Invalid JWT header JSON"))?;
    let payload = decode_json(p_b64, crate::t!("Phần thân JWT không phải JSON hợp lệ", "Invalid JWT payload JSON"))?;
    let exp = serde_json::from_str::<serde_json::Value>(&payload)
        .ok()
        .and_then(|v| v.get("exp")?.as_i64());
    Ok((header, payload, exp))
}

fn jwt_blocks(app: &App, input: &str, card: &mut Vec<Block>) {
    card.push(Block::Field(Field { hint: crate::t!("Dán chuỗi JWT, nhấn Enter", "Paste JWT, press Enter").into(), make: dev_input }));
    card.push(Block::Note(crate::t!("Chỉ đọc nội dung, không kiểm tra chữ ký.", "Read only. Signature not verified.").into()));
    if input.trim().is_empty() {
        return;
    }
    match decode_jwt(input) {
        Ok((header, payload, exp)) => {
            let exp_note = exp.map(|ts| {
                let dt = format_local_dt(app, ts.saturating_mul(1_000), local_offset_secs(&app.clock));
                if app.clock.unix > 0 && ts < app.unix() {
                    crate::tf!("Đã hết hạn · {dt}", "Expired · {dt}")
                } else {
                    crate::tf!("Hạn {dt}", "Expires {dt}")
                }
            });
            card.push(Block::Lines(vec![
                Line::new(crate::t!("Phần đầu", "Header"), crate::t!("Chép", "Copy")).tone(Tone::Accent).action(copy(header.clone())),
            ]));
            card.push(Block::Note(preview_lines(&header, 6)));

            let mut payload_line = Line::new(crate::t!("Phần thân", "Payload"), crate::t!("Chép", "Copy"))
                .tone(Tone::Accent)
                .action(copy(payload.clone()));
            if let Some(sub) = exp_note {
                payload_line = payload_line.under(sub);
            }
            card.push(Block::Lines(vec![payload_line]));
            card.push(Block::Note(preview_lines(&payload, 6)));
        }
        Err(why) => {
            card.push(Block::Lines(vec![Line::new(crate::t!("JWT không hợp lệ", "Invalid JWT"), why).tone(Tone::Bad)]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_typed_dates_with_odd_letters_are_just_wrong() {
        for bad in ["2026-12-25 12:00+😀", "2026-12-25 12:00+aầ", "2026-12-ầ", "+😀"] {
            assert_eq!(parse_tz_offset(bad), None);
            parse_unix_or_date(bad, &Clock::default());
        }
        assert_eq!(parse_tz_offset("+0730"), Some(27_000));
    }

    #[test]
    fn json_keeps_key_order_and_numbers_verbatim_and_reports_error_line() {
        let raw = r#"{"z": 1.00, "a": 9007199254740993, "arr": [1e+20, {}]}"#;
        let (pretty, compact) = json_format(raw).unwrap();
        assert_eq!(compact, r#"{"z":1.00,"a":9007199254740993,"arr":[1e+20,{}]}"#);
        let z_pos = pretty.find("\"z\"").unwrap();
        let a_pos = pretty.find("\"a\"").unwrap();
        assert!(z_pos < a_pos, "phải giữ thứ tự khoá: {pretty}");
        assert!(pretty.contains("1.00"));
        assert!(pretty.contains("9007199254740993"));
        assert!(pretty.contains("1e+20"));

        let bad = "{\n  \"a\": 1,\n  \"b\": \n}";
        let (line, _col, _msg) = json_format(bad).unwrap_err();
        assert_eq!(line, 4);
    }

    #[test]
    fn text_cases_and_vietnamese_diacritics() {
        assert_eq!(strip_vietnamese("Tiếng Việt Đẹp — ĐỒ ĂN"), "Tieng Viet Dep — DO AN");
        assert_eq!(
            case_variants("Xin chào thế giới"),
            ("xinChaoTheGioi".into(), "xin_chao_the_gioi".into(), "xin-chao-the-gioi".into())
        );
        assert_eq!(
            case_variants("XMLHttpRequest"),
            ("xmlHttpRequest".into(), "xml_http_request".into(), "xml-http-request".into())
        );
        assert_eq!(
            case_variants("user_first-name"),
            ("userFirstName".into(), "user_first_name".into(), "user-first-name".into())
        );
    }

    #[test]
    fn radix_parses_all_four_bases() {
        assert_eq!(parse_radix("255"), Some(255));
        assert_eq!(parse_radix("0xff"), Some(255));
        assert_eq!(parse_radix("0b1111_1111"), Some(255));
        assert_eq!(parse_radix("0o377"), Some(255));
        assert_eq!(parse_radix("deadbeef"), Some(0xdeadbeef));
        assert_eq!(parse_radix("-0x10"), Some(-16));
        assert_eq!(parse_radix("xyz"), None);
    }

    #[test]
    fn unix_time_two_way() {
        // 14:05:00 +07:00 ngày 24/12/2026 = 1798095900
        let clock = Clock { unix: 1_798_095_900, year: 2026, month: 12, day: 24, weekday: 3, hour: 14, minute: 5 };
        assert_eq!(parse_unix_or_date("1798095900", &clock), Some((1_798_095_900, 1_798_095_900_000)));
        assert_eq!(parse_unix_or_date("1798095900123", &clock), Some((1_798_095_900, 1_798_095_900_123)));
        assert_eq!(parse_unix_or_date("2026-12-24T07:05:00Z", &clock), Some((1_798_095_900, 1_798_095_900_000)));
        assert_eq!(parse_unix_or_date("24/12/2026 14:05:00", &clock), Some((1_798_095_900, 1_798_095_900_000)));
        assert_eq!(parse_unix_or_date("2026-02-30", &clock), None);
        assert_eq!(parse_unix_or_date(&i64::MIN.to_string(), &clock), Some((i64::MIN.div_euclid(1000), i64::MIN)));
    }

    #[test]
    fn jwt_decodes_header_and_payload() {
        let token = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIiwibmFtZSI6IkFuIiwiZXhwIjoxNzk4MDk1OTAwfQ.sig";
        let (header, payload, exp) = decode_jwt(token).unwrap();
        assert!(header.contains("\"alg\": \"HS256\""));
        assert!(payload.contains("\"name\": \"An\""));
        assert_eq!(exp, Some(1_798_095_900));
        assert!(decode_jwt("khong-phai-jwt").is_err());
    }
}
