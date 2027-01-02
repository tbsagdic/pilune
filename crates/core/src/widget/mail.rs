//! Tiện ích Thư: đọc số thư chưa đọc và tiêu đề mới nhất qua IMAP (chỉ đọc bằng `EXAMINE`).
//!
//! Chứa bộ đọc phản hồi IMAP, giải mã tiêu đề RFC 2047 (B/Q với UTF-8, ISO-8859-1, Windows-1252,
//! Windows-1258), đoán máy chủ theo tên miền, hội thoại IMAP tách khỏi tầng mạng và phần dựng [`Face`].

use std::io::{Read, Write};

use super::online::news::is_web_url;
use super::time::day_number;
use super::{Bit, Block, Button, Face, Glyph, Hero, Line, Mark, Tone};
use crate::app::App;
use crate::data::{Ms, Unix};
use crate::fmt;
use crate::msg::{Action, Effect};
use crate::settings;

pub const MICROSOFT_UNSUPPORTED: &str = "Microsoft không còn cho đọc bằng mật khẩu ứng dụng";
pub const READ_ONLY_NOTE: &str = "Pilune đếm thư chưa đọc và lấy người gửi, tiêu đề và ngày của tối đa 8 thư chưa đọc mỗi hòm, không đánh dấu đã đọc.";
pub fn read_only_note() -> &'static str {
    crate::t!(READ_ONLY_NOTE, "Pilune counts unread mail and fetches the sender, subject and date of up to 8 unread messages per account without marking them read.")
}
// Dấu @ không thể là tên máy chủ IMAP, kể cả trong cấu hình cũ.
pub const GOOGLE: &str = "@google";
pub const MICROSOFT: &str = "@microsoft";
pub const MAX_PREVIEW: usize = 8;
pub const MAX_SESSION_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_STARTTLS_BYTES: usize = 16 * 1024;
// `SEARCH UNSEEN` lists every unread message on one line, so a full mailbox needs far more than a header does.
pub const MAX_LINE_BYTES: usize = 1024 * 1024;
const MAX_STARTTLS_LINE_BYTES: usize = 4 * 1024;
const MAX_LITERAL_BYTES: usize = 64 * 1024;
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
const MAX_RESPONSE_LITERALS: usize = 16;
const MAX_TOKENS: usize = 65_536;
const MAX_NESTING: usize = 16;

/// Kiểu mã hoá kết nối IMAP (mặc định TLS cổng 993).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Security {
    #[default]
    Tls,
    StartTls,
    Plain,
}

impl Security {
    pub fn default_port(self) -> u16 {
        match self {
            Self::Tls => 993,
            Self::StartTls | Self::Plain => 143,
        }
    }
}

/// Thông tin một hòm thư đã phân tích từ cấu hình `[mail].accounts`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoxSpec {
    pub email: String,
    pub host: String,
    pub provider: String,
    pub webmail: Option<String>,
    pub security: Security,
    pub login: Option<String>,
}

impl BoxSpec {
    pub fn login_name(&self) -> &str {
        self.login.as_deref().unwrap_or(&self.email)
    }

    /// Tên máy chủ và cổng: ghi rõ trong `host` hoặc cổng mặc định của [`Security`].
    pub fn endpoint(&self) -> Option<(&str, u16)> {
        let (name, explicit) = match self.host.split_once(':') {
            Some((name, port)) => (name, Some(port.parse().ok()?)),
            None => (self.host.as_str(), None),
        };
        if !is_valid_imap_host(name) {
            return None;
        }
        let port = explicit.unwrap_or_else(|| self.security.default_port());
        (port != 0).then_some((name, port))
    }
}

/// Kết quả phân tích một dòng trong `[mail].accounts`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseBox {
    Ok(BoxSpec),
    Unsupported { email: String, reason: &'static str },
    NeedsHost { email: String },
    Invalid(&'static str),
}

/// Một thư chưa đọc lấy từ tiêu đề IMAP (chỉ giữ trong RAM).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailItem {
    pub uid: u32,
    pub box_email: String,
    pub from: String,
    pub subject: String,
    pub date: Unix,
}

/// Trạng thái đọc của từng hòm thư.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoxStatus {
    Ok,
    Stale,
    AuthFailed,
    MissingPassword,
    Unsupported(String),
    Error(String),
}

/// Số liệu đã đọc của một hòm thư.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoxReport {
    pub key: String,
    pub email: String,
    pub provider: String,
    pub webmail: Option<String>,
    pub unread: u32,
    pub total: u32,
    pub messages: Vec<MailItem>,
    pub status: BoxStatus,
    pub read_at: Unix,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MailReport {
    pub boxes: Vec<BoxReport>,
}

#[derive(Default)]
pub struct State {
    pub report: Option<MailReport>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Data {
    Report(Option<MailReport>),
}

/// Lỗi từ phiên IMAP. Không bao giờ chứa mật khẩu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MailError {
    AuthFailed,
    AppPassword,
    Disabled,
    Busy,
    Protocol(String),
    TooLarge,
    Io(String),
}

/// Kết quả đọc một hòm thư từ phiên IMAP.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MailboxSnapshot {
    pub unread: u32,
    pub total: u32,
    pub messages: Vec<MailItem>,
}

/// Một thành phần đã tách từ phản hồi IMAP.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImapToken {
    Atom(String),
    Quoted(String),
    Literal(Vec<u8>),
    List(Vec<ImapToken>),
}

/// Một phản hồi hoàn chỉnh của máy chủ IMAP (có thể gồm nhiều literal `{n}`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImapResponse {
    Untagged(Vec<ImapToken>),
    Tagged { tag: String, status: TagStatus, text: String },
    Continuation(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TagStatus {
    Ok,
    No,
    Bad,
}

// ---- Phân tích cấu hình và đoán máy chủ ----

/// Tách địa chỉ thư từ một dòng cấu hình (`"ten@congty.vn imap.congty.vn"` -> `"ten@congty.vn"`).
pub fn email_of_entry(entry: &str) -> String {
    entry.split_whitespace().next().unwrap_or("").to_string()
}

pub fn entry_key(entry: &str) -> String {
    match parse_box(entry) {
        ParseBox::Ok(spec) => {
            let mut key = format!("{} {}", spec.email.to_lowercase(), spec.host);
            if spec.security != Security::Tls {
                key.push_str(match spec.security {
                    Security::StartTls => " starttls",
                    Security::Plain => " plain",
                    Security::Tls => "",
                });
            }
            if let Some(login) = &spec.login {
                key.push_str(" user=");
                key.push_str(login);
            }
            key
        }
        _ => entry.trim().to_lowercase(),
    }
}

/// Phần sau địa chỉ thư trong dòng cấu hình (dạng chuẩn để lưu).
pub fn server_tail(host: &str, port: Option<u16>, security: Security, login: Option<&str>) -> String {
    let host = host.trim().to_ascii_lowercase();
    let mut out = host.clone();
    if let Some(p) = port.filter(|p| *p != security.default_port()) {
        out.push(':');
        out.push_str(&p.to_string());
    }
    if security != Security::Tls {
        out.push(' ');
        out.push_str(match security {
            Security::StartTls => "starttls",
            Security::Plain => "plain",
            Security::Tls => "tls",
        });
    }
    if let Some(name) = login.filter(|n| !n.is_empty()) {
        out.push_str(" user=");
        out.push_str(name);
    }
    out
}

fn bad_entry() -> &'static str {
    crate::t!("Chỉ ghi địa chỉ thư, tên máy chủ IMAP, cổng và tuỳ chọn starttls, plain hoặc user=tên đăng nhập", "Enter only the email, IMAP host, optional port, security (STARTTLS or None) and sign-in name (user=name)")
}

fn security_word(word: &str) -> Option<Security> {
    [("tls", Security::Tls), ("starttls", Security::StartTls), ("plain", Security::Plain)]
        .into_iter()
        .find_map(|(name, kind)| word.eq_ignore_ascii_case(name).then_some(kind))
}

fn parse_entry_options<'a>(
    words: impl Iterator<Item = &'a str>,
) -> Result<(Security, Option<String>), &'static str> {
    let mut security = None;
    let mut login = None;
    for word in words {
        if let Some(kind) = security_word(word) {
            if security.replace(kind).is_some() {
                return Err(bad_entry());
            }
        } else if let Some(rest) = word.get(5..).filter(|_| word.len() > 5 && word[..5].eq_ignore_ascii_case("user=")) {
            if rest.is_empty()
                || rest.len() > 254
                || rest.chars().any(|c| c.is_whitespace() || c.is_control())
                || login.is_some()
            {
                return Err(bad_entry());
            }
            login = Some(rest.to_string());
        } else {
            return Err(bad_entry());
        }
    }
    Ok((security.unwrap_or_default(), login))
}

fn manual_host_field(host_token: &str, security: Security) -> Option<String> {
    let (name, port) = match host_token.split_once(':') {
        Some((name, port)) => (name, port.parse().ok()?),
        None => (host_token, security.default_port()),
    };
    // Thiếu tên máy chủ thì từ khoá không được hiểu nhầm thành tên máy.
    if !is_valid_imap_host(name) || security_word(name).is_some() || port == 0 {
        return None;
    }
    // Keep the port as written: the saved password is found by this text.
    Some(host_token.to_ascii_lowercase())
}

/// Phân tích một dòng trong `[mail].accounts`: `"ten@gmail.com"` hoặc `"ten@congty.vn imap.congty.vn"`.
pub fn parse_box(entry: &str) -> ParseBox {
    let mut parts = entry.split_whitespace();
    let Some(email) = parts.next() else {
        return ParseBox::Invalid(crate::t!("Cần nhập địa chỉ thư", "Enter an email address"));
    };
    if !is_valid_email(email) {
        return ParseBox::Invalid(crate::t!("Địa chỉ thư không hợp lệ", "Invalid email address"));
    }
    let domain = email.split_once('@').map_or("", |x| x.1).to_ascii_lowercase();
    let explicit_host = parts.next();
    let rest: Vec<_> = parts.collect();
    if let Some(host) = explicit_host {
        if matches!(host, GOOGLE | MICROSOFT) {
            if !rest.is_empty() {
                return ParseBox::Invalid(bad_entry());
            }
            let (provider, web) = if host == GOOGLE {
                ("Gmail", "https://mail.google.com/")
            } else if is_microsoft_domain(&domain) {
                ("Outlook", "https://outlook.live.com/mail/")
            } else {
                ("Microsoft 365", "https://outlook.office.com/mail/")
            };
            return ParseBox::Ok(BoxSpec {
                email: email.into(),
                host: host.into(),
                provider: provider.into(),
                webmail: Some(web.into()),
                security: Security::Tls,
                login: None,
            });
        }
        let (security, login) = match parse_entry_options(rest.into_iter()) {
            Ok(v) => v,
            Err(msg) => return ParseBox::Invalid(msg),
        };
        let Some(host_field) = manual_host_field(host, security) else {
            return ParseBox::Invalid(crate::t!("Tên máy chủ IMAP không hợp lệ", "Invalid IMAP host"));
        };
        let (provider, webmail) = match host_field.split_once(':').map_or(host_field.as_str(), |(h, _)| h) {
            "imap.gmail.com" => infer_provider("gmail.com"),
            "imap.mail.me.com" => infer_provider("icloud.com"),
            "imap.mail.yahoo.com" => infer_provider("yahoo.com"),
            _ => infer_provider(&domain),
        }
        .map(|(_, p, w)| (p.to_string(), Some(w.to_string())))
        .unwrap_or_else(|| (domain.clone(), Some(format!("https://{domain}"))));
        return ParseBox::Ok(BoxSpec {
            email: email.into(),
            host: host_field,
            provider,
            webmail,
            security,
            login,
        });
    }
    if !rest.is_empty() {
        return ParseBox::Invalid(bad_entry());
    }
    if is_microsoft_domain(&domain) {
        return ParseBox::Unsupported { email: email.into(), reason: crate::t!(MICROSOFT_UNSUPPORTED, "Microsoft no longer accepts app passwords") };
    }
    if let Some((host, provider, webmail)) = infer_provider(&domain) {
        ParseBox::Ok(BoxSpec {
            email: email.into(),
            host: host.into(),
            provider: provider.into(),
            webmail: Some(webmail.into()),
            security: Security::Tls,
            login: None,
        })
    } else {
        ParseBox::NeedsHost { email: email.into() }
    }
}

pub fn imap_endpoint(host: &str) -> Option<(&str, u16)> {
    let (name, port) = match host.split_once(':') {
        Some((name, port)) => (name, port.parse().ok()?),
        None => (host, 993),
    };
    (is_valid_imap_host(name) && port != 0).then_some((name, port))
}

/// Hòm thư tự nhập (không phải Gmail/iCloud/Yahoo mặc định hay @google/@microsoft).
pub fn is_manual_server(spec: &BoxSpec) -> bool {
    if matches!(spec.host.as_str(), GOOGLE | MICROSOFT) {
        return false;
    }
    if spec.security != Security::Tls || spec.login.is_some() {
        return true;
    }
    let Some((_, port)) = spec.endpoint() else {
        return true;
    };
    if port != Security::Tls.default_port() {
        return true;
    }
    !matches!(spec.host.as_str(), "imap.gmail.com" | "imap.mail.me.com" | "imap.mail.yahoo.com")
}

pub fn is_valid_email(s: &str) -> bool {
    if s.len() > 254 || s.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    let Some((local, domain)) = s.split_once('@') else {
        return false;
    };
    !local.is_empty() && !domain.contains('@') && is_valid_host(domain)
}

fn is_valid_dns_label(label: &str) -> bool {
    (1..=63).contains(&label.len())
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn is_valid_host(host: &str) -> bool {
    is_valid_imap_host(host) && host.contains('.')
}

fn is_valid_imap_host(host: &str) -> bool {
    if host.is_empty() || host.len() > 253 {
        return false;
    }
    if host.rsplit('.').next().unwrap_or("").bytes().all(|b| b.is_ascii_digit()) {
        return host
            .parse::<std::net::Ipv4Addr>()
            .is_ok_and(|ip| !ip.is_unspecified() && !ip.is_broadcast() && !ip.is_multicast());
    }
    host.split('.').all(is_valid_dns_label)
}

pub fn is_private_imap_host(raw: &str) -> bool {
    let name = raw.trim();
    let name = name.split_once(':').map_or(name, |(h, _)| h).trim().trim_end_matches('.');
    if !is_valid_imap_host(name) {
        return false;
    }
    if let Ok(ip) = name.parse::<std::net::Ipv4Addr>() {
        let [a, b, ..] = ip.octets();
        return ip.is_loopback() || ip.is_private() || ip.is_link_local() || (a == 100 && (b & 0xc0) == 64);
    }
    let low = name.to_ascii_lowercase();
    !low.contains('.')
        || low == "localhost"
        || [".localhost", ".local", ".internal", ".home.arpa", ".lan", ".localdomain", ".intranet", ".home", ".corp"]
            .iter()
            .any(|s| low.ends_with(s))
}

fn is_microsoft_domain(domain: &str) -> bool {
    matches!(domain, "msn.com" | "outlook.com" | "outlook.com.vn" | "outlook.co.uk" | "outlook.fr"
        | "outlook.de" | "hotmail.com" | "hotmail.co.uk" | "hotmail.fr" | "hotmail.de" | "hotmail.it"
        | "live.com" | "live.co.uk" | "live.fr" | "live.de")
}

fn infer_provider(domain: &str) -> Option<(&'static str, &'static str, &'static str)> {
    match domain {
        "gmail.com" | "googlemail.com" => Some(("imap.gmail.com", "Gmail", "https://mail.google.com/")),
        "icloud.com" | "me.com" | "mac.com" => Some(("imap.mail.me.com", "iCloud", "https://www.icloud.com/mail")),
        "ymail.com" | "rocketmail.com" | "yahoo.com" | "yahoo.com.vn" | "yahoo.co.uk" | "yahoo.fr"
        | "yahoo.de" | "yahoo.it" | "yahoo.es" | "yahoo.ca" | "yahoo.com.au" | "yahoo.com.br"
        | "yahoo.com.sg" | "yahoo.com.tw" | "yahoo.com.hk" | "yahoo.co.in" | "yahoo.co.id"
        | "yahoo.com.ph" | "yahoo.in" => Some(("imap.mail.yahoo.com", "Yahoo", "https://mail.yahoo.com/")),
        "aol.com" => Some(("imap.aol.com", "AOL", "https://mail.aol.com/")),
        "zoho.com" | "zohomail.com" => Some(("imap.zoho.com", "Zoho", "https://mail.zoho.com/")),
        "zoho.eu" | "zohomail.eu" => Some(("imap.zoho.eu", "Zoho", "https://mail.zoho.eu/")),
        "zoho.in" => Some(("imap.zoho.in", "Zoho", "https://mail.zoho.in/")),
        "zoho.com.au" => Some(("imap.zoho.com.au", "Zoho", "https://mail.zoho.com.au/")),
        "fastmail.com" | "fastmail.fm" | "fastmail.org" | "fastmail.net" | "fastmail.us" | "fastmail.co.uk" => {
            Some(("imap.fastmail.com", "Fastmail", "https://app.fastmail.com/"))
        }
        "gmx.com" | "gmx.us" => Some(("imap.gmx.com", "GMX", "https://www.gmx.com/")),
        "gmx.net" | "gmx.de" | "gmx.at" | "gmx.ch" => Some(("imap.gmx.net", "GMX", "https://www.gmx.net/")),
        "yandex.com" | "yandex.ru" | "ya.ru" | "yandex.by" | "yandex.kz" | "yandex.ua" => {
            Some(("imap.yandex.com", "Yandex", "https://mail.yandex.com/"))
        }
        _ => None,
    }
}

// ---- Giải mã RFC 2047 ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Charset {
    Utf8,
    Iso8859_1,
    Win1252,
    Win1258,
}

fn parse_charset(raw: &str) -> Charset {
    // Bỏ phần ngôn ngữ RFC 2231 nếu có (`utf-8*vi`).
    let name = raw.split('*').next().unwrap_or(raw).trim();
    if name.eq_ignore_ascii_case("iso-8859-1")
        || name.eq_ignore_ascii_case("iso_8859-1")
        || name.eq_ignore_ascii_case("latin1")
        || name.eq_ignore_ascii_case("latin-1")
        || name.eq_ignore_ascii_case("l1")
    {
        Charset::Iso8859_1
    } else if name.eq_ignore_ascii_case("windows-1252")
        || name.eq_ignore_ascii_case("cp1252")
        || name.eq_ignore_ascii_case("win-1252")
    {
        Charset::Win1252
    } else if name.eq_ignore_ascii_case("windows-1258")
        || name.eq_ignore_ascii_case("cp1258")
        || name.eq_ignore_ascii_case("win-1258")
    {
        Charset::Win1258
    } else {
        Charset::Utf8
    }
}

/// Giải mã chuỗi tiêu đề theo RFC 2047 (`=?charset?B|Q?...?=`), nối các đoạn mã hoá liền nhau.
pub fn decode_rfc2047(input: &str) -> String {
    let input = &input[..input.floor_char_boundary(1000)];
    let b = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    let mut pending: Option<(Charset, Vec<u8>)> = None;

    let flush = |pending: &mut Option<(Charset, Vec<u8>)>, out: &mut String| {
        if let Some((cs, raw)) = pending.take() {
            out.push_str(&decode_charset(cs, &raw));
        }
    };

    while i < b.len() {
        if i + 1 < b.len()
            && b[i] == b'='
            && b[i + 1] == b'?'
            && let Some((cs, decoded, end)) = parse_encoded_word(b, i)
        {
            if let Some((prev_cs, ref mut buf)) = pending {
                if prev_cs == cs {
                    buf.extend_from_slice(&decoded);
                } else {
                    flush(&mut pending, &mut out);
                    pending = Some((cs, decoded));
                }
            } else {
                pending = Some((cs, decoded));
            }
            i = end;
            continue;
        }
        // Khoảng trắng giữa hai đoạn mã hoá liền nhau bị bỏ theo RFC 2047 mục 6.2.
        if pending.is_some() && is_rfc2047_ws(b[i]) {
            let mut j = i;
            while j < b.len() && is_rfc2047_ws(b[j]) {
                j += 1;
            }
            if j + 1 < b.len() && b[j] == b'=' && b[j + 1] == b'?' && parse_encoded_word(b, j).is_some() {
                i = j;
                continue;
            }
        }
        flush(&mut pending, &mut out);
        // Copy nguyên một ký tự UTF-8 hợp lệ (không cắt giữa ký tự có dấu).
        let ch = input.get(i..).and_then(|s| s.chars().next()).unwrap_or('\u{FFFD}');
        out.push(ch);
        i += ch.len_utf8();
    }
    flush(&mut pending, &mut out);
    out
}

fn is_rfc2047_ws(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\r' | b'\n')
}

fn parse_encoded_word(b: &[u8], start: usize) -> Option<(Charset, Vec<u8>, usize)> {
    // Dạng `=?charset?enc?text?=`
    let b = &b[..b.len().min(start + 200)];
    let rest = b.get(start + 2..)?;
    let q1 = rest.iter().position(|&c| c == b'?')?;
    let cs_bytes = &rest[..q1];
    if cs_bytes.is_empty() || cs_bytes.iter().any(|c| c.is_ascii_whitespace() || *c < 0x21) {
        return None;
    }
    let after_q1 = rest.get(q1 + 1..)?;
    let enc = *after_q1.first()?;
    if *after_q1.get(1)? != b'?' {
        return None;
    }
    let payload_start = start + 2 + q1 + 3;
    let payload_rest = b.get(payload_start..)?;
    let end_rel = payload_rest.windows(2).position(|w| w == b"?=")?;
    let payload = &payload_rest[..end_rel];
    if payload.iter().any(|c| c.is_ascii_whitespace()) {
        return None;
    }
    let decoded = match enc {
        b'B' | b'b' => decode_base64(payload)?,
        b'Q' | b'q' => decode_q(payload),
        _ => return None,
    };
    let cs = parse_charset(&String::from_utf8_lossy(cs_bytes));
    Some((cs, decoded, payload_start + end_rel + 2))
}

fn decode_base64(input: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for &c in input {
        if c == b'=' {
            break;
        }
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        buf = (buf << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }
    Some(out)
}

fn decode_q(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        match input[i] {
            b'_' => {
                out.push(b' ');
                i += 1;
            }
            b'=' if i + 2 < input.len() => {
                if let (Some(hi), Some(lo)) = (hex_val(input[i + 1]), hex_val(input[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                } else {
                    out.push(b'=');
                    i += 1;
                }
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'A'..=b'F' => Some(b - b'A' + 10),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    }
}

#[rustfmt::skip]
const CP1252: [u16; 128] = [
    0x20AC, 0xFFFD, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021,
    0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0xFFFD, 0x017D, 0xFFFD,
    0xFFFD, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0xFFFD, 0x017E, 0x0178,
    0x00A0, 0x00A1, 0x00A2, 0x00A3, 0x00A4, 0x00A5, 0x00A6, 0x00A7,
    0x00A8, 0x00A9, 0x00AA, 0x00AB, 0x00AC, 0x00AD, 0x00AE, 0x00AF,
    0x00B0, 0x00B1, 0x00B2, 0x00B3, 0x00B4, 0x00B5, 0x00B6, 0x00B7,
    0x00B8, 0x00B9, 0x00BA, 0x00BB, 0x00BC, 0x00BD, 0x00BE, 0x00BF,
    0x00C0, 0x00C1, 0x00C2, 0x00C3, 0x00C4, 0x00C5, 0x00C6, 0x00C7,
    0x00C8, 0x00C9, 0x00CA, 0x00CB, 0x00CC, 0x00CD, 0x00CE, 0x00CF,
    0x00D0, 0x00D1, 0x00D2, 0x00D3, 0x00D4, 0x00D5, 0x00D6, 0x00D7,
    0x00D8, 0x00D9, 0x00DA, 0x00DB, 0x00DC, 0x00DD, 0x00DE, 0x00DF,
    0x00E0, 0x00E1, 0x00E2, 0x00E3, 0x00E4, 0x00E5, 0x00E6, 0x00E7,
    0x00E8, 0x00E9, 0x00EA, 0x00EB, 0x00EC, 0x00ED, 0x00EE, 0x00EF,
    0x00F0, 0x00F1, 0x00F2, 0x00F3, 0x00F4, 0x00F5, 0x00F6, 0x00F7,
    0x00F8, 0x00F9, 0x00FA, 0x00FB, 0x00FC, 0x00FD, 0x00FE, 0x00FF,
];

#[rustfmt::skip]
const CP1258: [u16; 128] = [
    0x20AC, 0xFFFD, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021,
    0x02C6, 0x2030, 0xFFFD, 0x2039, 0x0152, 0xFFFD, 0xFFFD, 0xFFFD,
    0xFFFD, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014,
    0x02DC, 0x2122, 0xFFFD, 0x203A, 0x0153, 0xFFFD, 0xFFFD, 0x0178,
    0x00A0, 0x00A1, 0x00A2, 0x00A3, 0x00A4, 0x00A5, 0x00A6, 0x00A7,
    0x00A8, 0x00A9, 0x00AA, 0x00AB, 0x00AC, 0x00AD, 0x00AE, 0x00AF,
    0x00B0, 0x00B1, 0x00B2, 0x00B3, 0x00B4, 0x00B5, 0x00B6, 0x00B7,
    0x00B8, 0x00B9, 0x00BA, 0x00BB, 0x00BC, 0x00BD, 0x00BE, 0x00BF,
    0x00C0, 0x00C1, 0x00C2, 0x0102, 0x00C4, 0x00C5, 0x00C6, 0x00C7,
    0x00C8, 0x00C9, 0x00CA, 0x00CB, 0x0300, 0x00CD, 0x00CE, 0x00CF,
    0x0110, 0x00D1, 0x0309, 0x00D3, 0x00D4, 0x01A0, 0x00D6, 0x00D7,
    0x00D8, 0x00D9, 0x00DA, 0x00DB, 0x00DC, 0x01AF, 0x0303, 0x00DF,
    0x00E0, 0x00E1, 0x00E2, 0x0103, 0x00E4, 0x00E5, 0x00E6, 0x00E7,
    0x00E8, 0x00E9, 0x00EA, 0x00EB, 0x0301, 0x00ED, 0x00EE, 0x00EF,
    0x0111, 0x00F1, 0x0323, 0x00F3, 0x00F4, 0x01A1, 0x00F6, 0x00F7,
    0x00F8, 0x00F9, 0x00FA, 0x00FB, 0x00FC, 0x01B0, 0x20AB, 0x00FF,
];

fn decode_charset(cs: Charset, raw: &[u8]) -> String {
    match cs {
        Charset::Utf8 => String::from_utf8_lossy(raw).into_owned(),
        Charset::Iso8859_1 => raw.iter().map(|&b| char::from(b)).collect(),
        Charset::Win1252 => raw
            .iter()
            .map(|&b| if b < 0x80 { char::from(b) } else { char::from_u32(u32::from(CP1252[(b - 0x80) as usize])).unwrap_or('\u{FFFD}') })
            .collect(),
        Charset::Win1258 => {
            let mut out = String::with_capacity(raw.len() * 2);
            for &b in raw {
                let ch = if b < 0x80 {
                    char::from(b)
                } else {
                    char::from_u32(u32::from(CP1258[(b - 0x80) as usize])).unwrap_or('\u{FFFD}')
                };
                if let Some(tone) = tone_index(ch)
                    && let Some(prev) = out.chars().next_back()
                    && let Some(composed) = compose_vi(prev, tone)
                {
                    out.pop();
                    out.push(composed);
                    continue;
                }
                out.push(ch);
            }
            out
        }
    }
}

fn tone_index(c: char) -> Option<usize> {
    match c {
        '\u{0300}' => Some(0), // huyền
        '\u{0301}' => Some(1), // sắc
        '\u{0303}' => Some(2), // ngã
        '\u{0309}' => Some(3), // hỏi
        '\u{0323}' => Some(4), // nặng
        _ => None,
    }
}

fn compose_vi(base: char, tone: usize) -> Option<char> {
    const TABLE: &[(char, [char; 5])] = &[
        ('a', ['à', 'á', 'ã', 'ả', 'ạ']),
        ('ă', ['ằ', 'ắ', 'ẵ', 'ẳ', 'ặ']),
        ('â', ['ầ', 'ấ', 'ẫ', 'ẩ', 'ậ']),
        ('e', ['è', 'é', 'ẽ', 'ẻ', 'ẹ']),
        ('ê', ['ề', 'ế', 'ễ', 'ể', 'ệ']),
        ('i', ['ì', 'í', 'ĩ', 'ỉ', 'ị']),
        ('o', ['ò', 'ó', 'õ', 'ỏ', 'ọ']),
        ('ô', ['ồ', 'ố', 'ỗ', 'ổ', 'ộ']),
        ('ơ', ['ờ', 'ớ', 'ỡ', 'ở', 'ợ']),
        ('u', ['ù', 'ú', 'ũ', 'ủ', 'ụ']),
        ('ư', ['ừ', 'ứ', 'ữ', 'ử', 'ự']),
        ('y', ['ỳ', 'ý', 'ỹ', 'ỷ', 'ỵ']),
        ('A', ['À', 'Á', 'Ã', 'Ả', 'Ạ']),
        ('Ă', ['Ằ', 'Ắ', 'Ẵ', 'Ẳ', 'Ặ']),
        ('Â', ['Ầ', 'Ấ', 'Ẫ', 'Ẩ', 'Ậ']),
        ('E', ['È', 'É', 'Ẽ', 'Ẻ', 'Ẹ']),
        ('Ê', ['Ề', 'Ế', 'Ễ', 'Ể', 'Ệ']),
        ('I', ['Ì', 'Í', 'Ĩ', 'Ỉ', 'Ị']),
        ('O', ['Ò', 'Ó', 'Õ', 'Ỏ', 'Ọ']),
        ('Ô', ['Ồ', 'Ố', 'Ỗ', 'Ổ', 'Ộ']),
        ('Ơ', ['Ờ', 'Ớ', 'Ỡ', 'Ở', 'Ợ']),
        ('U', ['Ù', 'Ú', 'Ũ', 'Ủ', 'Ụ']),
        ('Ư', ['Ừ', 'Ứ', 'Ữ', 'Ử', 'Ự']),
        ('Y', ['Ỳ', 'Ý', 'Ỹ', 'Ỷ', 'Ỵ']),
    ];
    TABLE.iter().find(|(b, _)| *b == base).map(|(_, arr)| arr[tone])
}

// ---- Tiêu đề From / Subject / Date ----

/// Lấy tên người gửi (hoặc địa chỉ nếu không có tên) từ trường `From:`.
pub fn parse_from_header(raw: &str) -> String {
    let decoded = decode_rfc2047(raw.trim());
    let s = decoded.trim();
    if s.is_empty() {
        return String::new();
    }
    if let Some((before, inside)) = s.split_once('<') {
        let name = unquote_header(before.trim());
        if !name.is_empty() {
            return clean_one_line(&name);
        }
        let addr = inside.split('>').next().unwrap_or(inside).trim();
        return clean_one_line(addr);
    }
    if let Some((_, comment)) = s.split_once('(')
        && let Some(name) = comment.strip_suffix(')')
    {
        let name = name.trim();
        if !name.is_empty() {
            return clean_one_line(name);
        }
    }
    clean_one_line(&unquote_header(s))
}

fn unquote_header(s: &str) -> String {
    let inner = s.strip_prefix('"').and_then(|x| x.strip_suffix('"')).unwrap_or(s);
    let mut out = String::with_capacity(inner.len());
    let mut escaped = false;
    for ch in inner.chars() {
        if escaped {
            out.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else {
            out.push(ch);
        }
    }
    out.trim().to_string()
}

fn clean_one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn parse_headers(bytes: &[u8]) -> (String, String, Unix) {
    let text = String::from_utf8_lossy(bytes);
    let mut unfolded: Vec<String> = Vec::new();
    for raw_line in text.split('\n') {
        let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
        if line.is_empty() {
            break;
        }
        if (line.starts_with(' ') || line.starts_with('\t')) && !unfolded.is_empty() {
            if let Some(last) = unfolded.last_mut() {
                last.push(' ');
                last.push_str(line.trim());
            }
        } else {
            unfolded.push(line.to_string());
        }
    }
    let mut from = String::new();
    let mut subject = String::new();
    let mut date = 0;
    for line in unfolded {
        let Some((name, val)) = line.split_once(':') else { continue };
        let name = name.trim();
        let val = val.trim();
        if name.eq_ignore_ascii_case("from") && from.is_empty() {
            from = parse_from_header(val);
        } else if name.eq_ignore_ascii_case("subject") && subject.is_empty() {
            subject = clean_one_line(&decode_rfc2047(val));
        } else if name.eq_ignore_ascii_case("date") && date == 0 {
            date = parse_date_header(val).unwrap_or(0);
        }
    }
    (from, subject, date)
}

fn parse_month(m: &str) -> Option<u8> {
    if m.len() < 3 || !m.is_ascii() {
        return None;
    }
    match m[..3].to_ascii_lowercase().as_str() {
        "jan" => Some(1),
        "feb" => Some(2),
        "mar" => Some(3),
        "apr" => Some(4),
        "may" => Some(5),
        "jun" => Some(6),
        "jul" => Some(7),
        "aug" => Some(8),
        "sep" => Some(9),
        "oct" => Some(10),
        "nov" => Some(11),
        "dec" => Some(12),
        _ => None,
    }
}

fn parse_tz_offset(tok: &str) -> Option<i64> {
    let tok = tok.trim();
    if tok.len() == 5 && tok.is_ascii() && (tok.starts_with('+') || tok.starts_with('-')) {
        let sign = if tok.starts_with('-') { -1 } else { 1 };
        let h: i64 = tok[1..3].parse().ok()?;
        let m: i64 = tok[3..5].parse().ok()?;
        if h > 23 || m > 59 {
            return None;
        }
        return Some(sign * (h * 3_600 + m * 60));
    }
    match tok.to_ascii_uppercase().as_str() {
        "UTC" | "GMT" | "UT" | "Z" => Some(0),
        "EDT" => Some(-4 * 3_600),
        "EST" | "CDT" => Some(-5 * 3_600),
        "CST" | "MDT" => Some(-6 * 3_600),
        "MST" | "PDT" => Some(-7 * 3_600),
        "PST" => Some(-8 * 3_600),
        _ => None,
    }
}

fn parse_hms(tok: &str) -> Option<(u8, u8, u8)> {
    let mut parts = tok.split(':');
    let h: u8 = parts.next()?.parse().ok()?;
    let m: u8 = parts.next()?.parse().ok()?;
    let s: u8 = parts.next().map_or(Some(0), |v| v.parse().ok())?;
    if h > 23 || m > 59 || s > 60 {
        return None;
    }
    Some((h, m, s.min(59)))
}

/// Đọc IMAP `INTERNALDATE` (`"25-Dec-2026 07:05:12 +0000"`) thành giây Unix.
fn parse_internaldate(s: &str) -> Option<Unix> {
    let mut parts = s.split_whitespace();
    let dmy = parts.next()?;
    let hms = parts.next()?;
    let tz = parts.next().unwrap_or("+0000");
    let mut dmy_it = dmy.split('-');
    let day: u8 = dmy_it.next()?.parse().ok()?;
    let month = parse_month(dmy_it.next()?)?;
    let year: i32 = dmy_it.next()?.parse().ok()?;
    if !(1970..=2200).contains(&year) || !(1..=31).contains(&day) {
        return None;
    }
    let (h, m, sec) = parse_hms(hms)?;
    let offset = parse_tz_offset(tz).unwrap_or(0);
    Some(day_number(year, month, day) * 86_400 + i64::from(h) * 3_600 + i64::from(m) * 60 + i64::from(sec) - offset)
}

/// Đọc trường `Date:` chuẩn RFC 2822 (`"Fri, 25 Dec 2026 14:05:12 +0700"`) thành giây Unix.
fn parse_date_header(s: &str) -> Option<Unix> {
    let rest = s.split_once(',').map_or(s, |x| x.1);
    let toks: Vec<&str> = rest.split_whitespace().collect();
    if toks.len() < 4 {
        return None;
    }
    let day: u8 = toks[0].parse().ok()?;
    let month = parse_month(toks[1])?;
    let year: i32 = toks[2].parse().ok()?;
    let year = if year < 100 { 2000 + year } else { year };
    if !(1970..=2200).contains(&year) || !(1..=31).contains(&day) {
        return None;
    }
    let (h, m, sec) = parse_hms(toks[3])?;
    let offset = toks.get(4).and_then(|t| parse_tz_offset(t)).unwrap_or(0);
    Some(day_number(year, month, day) * 86_400 + i64::from(h) * 3_600 + i64::from(m) * 60 + i64::from(sec) - offset)
}

// ---- Bộ đọc phản hồi IMAP ----

#[derive(Clone, Debug)]
enum WirePiece {
    Text(Vec<u8>),
    Literal(Vec<u8>),
}

/// Đọc một dòng/phản hồi IMAP hoàn chỉnh từ lát byte (dùng cho test và bộ đọc thuần).
pub fn parse_imap_line(raw: &[u8]) -> Option<ImapResponse> {
    if raw.len() > MAX_RESPONSE_BYTES {
        return None;
    }
    let mut cur = raw;
    let mut pieces = Vec::new();
    let mut is_untagged = None;
    let mut literals = 0usize;
    while !cur.is_empty() {
        let line_end = cur.iter().position(|&b| b == b'\n').map_or(cur.len(), |p| p + 1);
        let line_with_nl = &cur[..line_end];
        if line_with_nl.len() > MAX_LINE_BYTES {
            return None;
        }
        cur = &cur[line_end..];
        let line = strip_crlf(line_with_nl);
        if is_untagged.is_none() {
            if line.is_empty() {
                return None;
            }
            is_untagged = Some(line.starts_with(b"* ") && status_atom(line).is_none());
        }
        if is_untagged == Some(true)
            && let Some((prefix, lit_len)) = trailing_literal_len(line)
            && cur.len() >= lit_len
        {
            if lit_len > MAX_LITERAL_BYTES {
                return None;
            }
            literals += 1;
            if literals > MAX_RESPONSE_LITERALS {
                return None;
            }
            pieces.push(WirePiece::Text(prefix.to_vec()));
            pieces.push(WirePiece::Literal(cur[..lit_len].to_vec()));
            cur = &cur[lit_len..];
            continue;
        }
        pieces.push(WirePiece::Text(line.to_vec()));
        break;
    }
    parse_wire_pieces(&pieces)
}

fn strip_crlf(s: &[u8]) -> &[u8] {
    let s = s.strip_suffix(b"\n").unwrap_or(s);
    s.strip_suffix(b"\r").unwrap_or(s)
}

/// Kiểm tra cuối dòng có literal `{n}` (hoặc `{n+}`) hay không.
fn trailing_literal_len(line: &[u8]) -> Option<(&[u8], usize)> {
    let body = line.strip_suffix(b"}")?;
    let body = body.strip_suffix(b"+").unwrap_or(body);
    let open = body.iter().rposition(|&b| b == b'{')?;
    let digits = &body[open + 1..];
    if digits.is_empty() || digits.len() > 10 || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let len = std::str::from_utf8(digits).ok()?.parse::<usize>().ok()?;
    let prefix = line[..open].strip_suffix(b"~").unwrap_or(&line[..open]);
    Some((prefix, len))
}

// Phần sau mã trạng thái là lời nhắn tự do, kể cả khi kết thúc bằng {n}.
fn status_atom(line: &[u8]) -> Option<&str> {
    let code = line.strip_prefix(b"* ")?.split(u8::is_ascii_whitespace).next()?;
    ["OK", "NO", "BAD", "BYE", "PREAUTH"].into_iter().find(|s| code.eq_ignore_ascii_case(s.as_bytes()))
}

fn parse_wire_pieces(pieces: &[WirePiece]) -> Option<ImapResponse> {
    let WirePiece::Text(first) = pieces.first()? else { return None };
    if first.is_empty() {
        return None;
    }
    if first.starts_with(b"+") && (first.len() == 1 || first[1] == b' ') {
        let rest = first.get(2..).unwrap_or(&[]);
        return Some(ImapResponse::Continuation(String::from_utf8_lossy(rest).trim().into()));
    }
    if first.starts_with(b"* ") || first == b"*" {
        if let Some(code) = status_atom(first) {
            return Some(ImapResponse::Untagged(vec![ImapToken::Atom(code.into())]));
        }
        let mut cursor = PieceCursor { pieces, piece: 0, pos: first.len().min(2), remaining: MAX_TOKENS };
        let toks = parse_token_list(&mut cursor, 0)?;
        return Some(ImapResponse::Untagged(toks));
    }
    // Phản hồi có nhãn: `<tag> OK|NO|BAD [text]`
    let line = String::from_utf8_lossy(first);
    let mut parts = line.splitn(3, ' ');
    let tag = parts.next()?.trim();
    let code = parts.next()?.trim();
    let text = parts.next().unwrap_or("").trim();
    if tag.is_empty() {
        return None;
    }
    let status = if code.eq_ignore_ascii_case("OK") {
        TagStatus::Ok
    } else if code.eq_ignore_ascii_case("NO") {
        TagStatus::No
    } else if code.eq_ignore_ascii_case("BAD") {
        TagStatus::Bad
    } else {
        return None;
    };
    Some(ImapResponse::Tagged { tag: tag.into(), status, text: text.into() })
}

struct PieceCursor<'a> {
    pieces: &'a [WirePiece],
    piece: usize,
    pos: usize,
    remaining: usize,
}

impl<'a> PieceCursor<'a> {
    fn peek_byte(&self) -> Option<u8> {
        let WirePiece::Text(t) = self.pieces.get(self.piece)? else { return None };
        t.get(self.pos).copied()
    }

    fn advance_text(&mut self) {
        while let Some(WirePiece::Text(t)) = self.pieces.get(self.piece) {
            if self.pos < t.len() {
                break;
            }
            self.piece += 1;
            self.pos = 0;
        }
    }

    fn take_literal(&mut self) -> Option<Vec<u8>> {
        self.advance_text();
        if let Some(WirePiece::Literal(bytes)) = self.pieces.get(self.piece) {
            self.piece += 1;
            self.pos = 0;
            return Some(bytes.clone());
        }
        None
    }

    fn skip_ws(&mut self) {
        loop {
            self.advance_text();
            match self.peek_byte() {
                Some(b' ' | b'\t' | b'\r' | b'\n') => self.pos += 1,
                _ => break,
            }
        }
    }

    fn next_byte(&mut self) -> Option<u8> {
        self.advance_text();
        let WirePiece::Text(t) = self.pieces.get(self.piece)? else { return None };
        let b = t.get(self.pos).copied()?;
        self.pos += 1;
        Some(b)
    }
}

fn parse_token_list(c: &mut PieceCursor<'_>, depth: usize) -> Option<Vec<ImapToken>> {
    let mut out = Vec::new();
    loop {
        c.skip_ws();
        if c.piece == c.pieces.len() {
            return (depth == 0).then_some(out);
        }
        if c.peek_byte() == Some(b')') {
            c.next_byte()?;
            return (depth > 0).then_some(out);
        }
        c.remaining = c.remaining.checked_sub(1)?;
        let token = match c.peek_byte() {
            None => ImapToken::Literal(c.take_literal()?),
            Some(b'(') => {
                if depth >= MAX_NESTING {
                    return None;
                }
                c.next_byte()?;
                ImapToken::List(parse_token_list(c, depth + 1)?)
            }
            Some(b'"') => ImapToken::Quoted(read_quoted(c)),
            Some(_) => {
                let atom = read_atom(c);
                if atom.is_empty() {
                    return None;
                }
                ImapToken::Atom(atom)
            }
        };
        out.push(token);
    }
}

fn read_quoted(c: &mut PieceCursor<'_>) -> String {
    let _ = c.next_byte(); // bỏ dấu `"` mở
    let mut raw = Vec::new();
    let mut escaped = false;
    while let Some(b) = c.next_byte() {
        if escaped {
            raw.push(b);
            escaped = false;
        } else if b == b'\\' {
            escaped = true;
        } else if b == b'"' {
            break;
        } else {
            raw.push(b);
        }
    }
    String::from_utf8_lossy(&raw).into_owned()
}

fn read_atom(c: &mut PieceCursor<'_>) -> String {
    let mut raw = Vec::new();
    let mut brackets = 0usize;
    while let Some(b) = c.peek_byte() {
        if brackets == 0 && matches!(b, b' ' | b'\t' | b'\r' | b'\n' | b'(' | b')' | b'"') {
            break;
        }
        let _ = c.next_byte();
        if b == b'[' {
            brackets = brackets.saturating_add(1);
        } else if b == b']' && brackets > 0 {
            brackets -= 1;
        }
        raw.push(b);
    }
    String::from_utf8_lossy(&raw).into_owned()
}

// ---- Đóng gói tham số lệnh IMAP (không lộ mật khẩu) ----

/// Trả `Ok(chuỗi ngoặc kép đã thoát)` nếu toàn ASCII in được, hoặc `Err(bytes)` để gửi dạng literal `{n}`.
pub fn format_imap_arg(value: &str) -> Result<String, Vec<u8>> {
    let bytes = value.as_bytes();
    if bytes.iter().all(|&b| (0x20..=0x7E).contains(&b)) {
        let mut out = String::with_capacity(value.len() + 2);
        out.push('"');
        for ch in value.chars() {
            if ch == '\\' || ch == '"' {
                out.push('\\');
            }
            out.push(ch);
        }
        out.push('"');
        Ok(out)
    } else {
        Err(bytes.to_vec())
    }
}

// ---- Hội thoại IMAP tách khỏi tầng kết nối ----

struct ImapConn<'a, S> {
    stream: &'a mut S,
    buf: Vec<u8>,
    pos: usize,
    total_read: usize,
    max_bytes: usize,
    max_line: usize,
    allow_literals: bool,
}

impl<'a, S: Read + Write> ImapConn<'a, S> {
    fn new(stream: &'a mut S, max_bytes: usize) -> Self {
        Self {
            stream,
            buf: Vec::new(),
            pos: 0,
            total_read: 0,
            max_bytes,
            max_line: MAX_LINE_BYTES.min(max_bytes),
            allow_literals: true,
        }
    }

    fn pre_tls(stream: &'a mut S, max_bytes: usize) -> Self {
        let cap = max_bytes.min(MAX_STARTTLS_BYTES);
        Self {
            stream,
            buf: Vec::new(),
            pos: 0,
            total_read: 0,
            max_bytes: cap,
            max_line: MAX_STARTTLS_LINE_BYTES.min(cap),
            allow_literals: false,
        }
    }

    fn fill(&mut self) -> Result<usize, MailError> {
        self.buf.clear();
        self.pos = 0;
        let mut tmp = [0u8; 4096];
        let n = self.stream.read(&mut tmp).map_err(|_| MailError::Io(crate::t!("mất kết nối tới máy chủ thư", "lost connection to mail server").into()))?;
        if n == 0 {
            return Ok(0);
        }
        self.total_read = self.total_read.saturating_add(n);
        if self.total_read > self.max_bytes {
            return Err(MailError::TooLarge);
        }
        self.buf.extend_from_slice(&tmp[..n]);
        Ok(n)
    }

    fn read_line_bytes(&mut self) -> Result<Vec<u8>, MailError> {
        let mut line = Vec::new();
        loop {
            if self.pos >= self.buf.len() && self.fill()? == 0 {
                if line.is_empty() {
                    return Err(MailError::Io(crate::t!("máy chủ ngắt kết nối", "server disconnected").into()));
                }
                return Ok(line);
            }
            let avail = &self.buf[self.pos..];
            if let Some(nl) = avail.iter().position(|&b| b == b'\n') {
                line.extend_from_slice(&avail[..=nl]);
                self.pos += nl + 1;
                if line.len() > self.max_line {
                    return Err(MailError::TooLarge);
                }
                return Ok(line);
            }
            line.extend_from_slice(avail);
            self.pos = self.buf.len();
            if line.len() > self.max_line {
                return Err(MailError::TooLarge);
            }
        }
    }

    fn read_exact_bytes(&mut self, len: usize) -> Result<Vec<u8>, MailError> {
        if !self.allow_literals || len > MAX_LITERAL_BYTES.min(self.max_bytes) {
            return Err(MailError::TooLarge);
        }
        // Kiểm tra trước để không cấp phát bộ nhớ lớn khi máy chủ gửi `{n}` giả.
        let buffered = self.buf.len().saturating_sub(self.pos);
        let need_from_net = len.saturating_sub(buffered);
        if self.total_read.saturating_add(need_from_net) > self.max_bytes {
            return Err(MailError::TooLarge);
        }
        let mut out = Vec::with_capacity(len.min(4096));
        while out.len() < len {
            if self.pos >= self.buf.len() && self.fill()? == 0 {
                return Err(MailError::Io(crate::t!("máy chủ ngắt kết nối giữa dữ liệu", "server disconnected during transfer").into()));
            }
            let take = (len - out.len()).min(self.buf.len() - self.pos);
            out.extend_from_slice(&self.buf[self.pos..self.pos + take]);
            self.pos += take;
        }
        Ok(out)
    }

    fn read_response(&mut self) -> Result<ImapResponse, MailError> {
        let mut pieces = Vec::new();
        let mut is_untagged = None;
        let mut resp_bytes = 0usize;
        let mut literals = 0usize;
        let max_resp = MAX_RESPONSE_BYTES.min(self.max_bytes);
        loop {
            let raw_line = self.read_line_bytes()?;
            resp_bytes = resp_bytes.saturating_add(raw_line.len());
            if resp_bytes > max_resp {
                return Err(MailError::TooLarge);
            }
            let line = strip_crlf(&raw_line);
            if is_untagged.is_none() {
                if line.is_empty() {
                    continue;
                }
                is_untagged = Some(line.starts_with(b"* ") && status_atom(line).is_none());
            }
            if is_untagged == Some(true)
                && let Some((prefix, lit_len)) = trailing_literal_len(line)
            {
                if !self.allow_literals {
                    return Err(MailError::Protocol(
                        crate::t!("phản hồi IMAP không hợp lệ", "invalid IMAP response").into(),
                    ));
                }
                literals += 1;
                resp_bytes = resp_bytes.saturating_add(lit_len);
                if literals > MAX_RESPONSE_LITERALS || resp_bytes > max_resp {
                    return Err(MailError::TooLarge);
                }
                pieces.push(WirePiece::Text(prefix.to_vec()));
                let data = self.read_exact_bytes(lit_len)?;
                pieces.push(WirePiece::Literal(data));
                continue;
            }
            pieces.push(WirePiece::Text(line.to_vec()));
            break;
        }
        parse_wire_pieces(&pieces).ok_or_else(|| MailError::Protocol(crate::t!("phản hồi IMAP không hợp lệ", "invalid IMAP response").into()))
    }

    fn write_all(&mut self, data: &[u8]) -> Result<(), MailError> {
        self.stream.write_all(data).map_err(|_| MailError::Io(crate::t!("không gửi được lệnh tới máy chủ thư", "could not send mail command").into()))?;
        self.stream.flush().map_err(|_| MailError::Io(crate::t!("không gửi được lệnh tới máy chủ thư", "could not send mail command").into()))
    }

    fn send_arg(&mut self, arg: &str) -> Result<(), MailError> {
        match format_imap_arg(arg) {
            Ok(quoted) => self.write_all(quoted.as_bytes()),
            Err(bytes) => {
                let header = format!("{{{}}}\r\n", bytes.len());
                self.write_all(header.as_bytes())?;
                match self.read_response()? {
                    ImapResponse::Continuation(_) => self.write_all(&bytes),
                    ImapResponse::Tagged { status: TagStatus::No, .. } => Err(MailError::AuthFailed),
                    _ => Err(MailError::Protocol(crate::t!("máy chủ không nhận dữ liệu đăng nhập", "server rejected login data").into())),
                }
            }
        }
    }

    fn read_until_tag(&mut self, tag: &str) -> Result<(TagStatus, String, Vec<Vec<ImapToken>>), MailError> {
        let mut untagged = Vec::new();
        for _ in 0..4096 {
            match self.read_response()? {
                ImapResponse::Untagged(toks) => untagged.push(toks),
                ImapResponse::Tagged { tag: t, status, text } if t == tag => return Ok((status, text, untagged)),
                ImapResponse::Tagged { .. } | ImapResponse::Continuation(_) => {}
            }
        }
        Err(MailError::TooLarge)
    }

    fn has_buffered(&self) -> bool {
        self.pos < self.buf.len()
    }
}

/// Nâng cấp kết nối IMAP sang TLS bằng lệnh STARTTLS (đọc lời chào rồi gửi `STARTTLS`).
pub fn start_tls<S: Read + Write>(stream: &mut S, max_bytes: usize) -> Result<(), MailError> {
    let mut conn = ImapConn::pre_tls(stream, max_bytes);
    let greeting = conn.read_response()?;
    let ImapResponse::Untagged(toks) = greeting else {
        return Err(MailError::Protocol(crate::t!("máy chủ thư không gửi lời chào hợp lệ", "invalid server greeting").into()));
    };
    match toks.first() {
        Some(ImapToken::Atom(a)) if a.eq_ignore_ascii_case("OK") => {}
        Some(ImapToken::Atom(a)) if a.eq_ignore_ascii_case("BYE") => {
            return Err(MailError::Protocol(crate::t!("máy chủ thư từ chối kết nối", "mail server refused connection").into()));
        }
        Some(ImapToken::Atom(a)) if a.eq_ignore_ascii_case("PREAUTH") => {
            return Err(MailError::Protocol(
                crate::t!("máy chủ đã đăng nhập sẵn, không dùng được STARTTLS", "server is already authenticated, STARTTLS is not available").into(),
            ));
        }
        _ => {
            return Err(MailError::Protocol(crate::t!("máy chủ thư không gửi lời chào hợp lệ", "invalid server greeting").into()));
        }
    }
    if conn.has_buffered() {
        return Err(MailError::Protocol(
            crate::t!("dữ liệu thừa trước khi mã hoá TLS", "unexpected data before TLS encryption").into(),
        ));
    }
    conn.write_all(b"S001 STARTTLS\r\n")?;
    for _ in 0..16 {
        match conn.read_response()? {
            ImapResponse::Untagged(toks) => {
                if matches!(toks.first(), Some(ImapToken::Atom(a))
                    if a.eq_ignore_ascii_case("BYE")
                        || a.eq_ignore_ascii_case("PREAUTH")
                        || a.eq_ignore_ascii_case("BAD")
                        || a.eq_ignore_ascii_case("NO"))
                {
                    return Err(MailError::Protocol(
                        crate::t!("phản hồi IMAP không hợp lệ", "invalid IMAP response").into(),
                    ));
                }
            }
            ImapResponse::Tagged { tag, status, .. } if tag == "S001" => {
                return match status {
                    TagStatus::Ok => {
                        if conn.has_buffered() {
                            Err(MailError::Protocol(
                                crate::t!("dữ liệu thừa trước khi mã hoá TLS", "unexpected data before TLS encryption").into(),
                            ))
                        } else {
                            Ok(())
                        }
                    }
                    TagStatus::No | TagStatus::Bad => Err(MailError::Io(
                        crate::t!("máy chủ không hỗ trợ STARTTLS", "the server does not support STARTTLS").into(),
                    )),
                };
            }
            ImapResponse::Tagged { .. } | ImapResponse::Continuation(_) => {
                return Err(MailError::Protocol(
                    crate::t!("phản hồi IMAP không hợp lệ", "invalid IMAP response").into(),
                ));
            }
        }
    }
    Err(MailError::TooLarge)
}

/// Thực hiện một lượt đọc IMAP chỉ đọc (`LOGIN`, `EXAMINE INBOX`, `UID SEARCH UNSEEN`, `UID FETCH`, `LOGOUT`).
pub fn fetch_mailbox<S: Read + Write>(
    stream: &mut S,
    box_email: &str,
    login: &str,
    password: &str,
    max_bytes: usize,
    greeted: bool,
) -> Result<MailboxSnapshot, MailError> {
    let mut conn = ImapConn::new(stream, max_bytes);

    if !greeted {
        // 1. Đọc lời chào từ máy chủ.
        let greeting = conn.read_response()?;
        let ImapResponse::Untagged(toks) = greeting else {
            return Err(MailError::Protocol(crate::t!("máy chủ thư không gửi lời chào hợp lệ", "invalid server greeting").into()));
        };
        match toks.first() {
            Some(ImapToken::Atom(a)) if a.eq_ignore_ascii_case("OK") => {}
            Some(ImapToken::Atom(a)) if a.eq_ignore_ascii_case("BYE") => {
                return Err(MailError::Protocol(crate::t!("máy chủ thư từ chối kết nối", "mail server refused connection").into()));
            }
            _ => {
                return Err(MailError::Protocol(crate::t!("máy chủ thư không gửi lời chào hợp lệ", "invalid server greeting").into()));
            }
        }
    }

    // 2. Đăng nhập bằng LOGIN (mật khẩu có ký tự đặc biệt gửi bằng chuỗi thoát hoặc literal).
    conn.write_all(b"A001 LOGIN ")?;
    conn.send_arg(login)?;
    conn.write_all(b" ")?;
    conn.send_arg(password)?;
    conn.write_all(b"\r\n")?;
    let (status, text, _) = conn.read_until_tag("A001")?;
    match status {
        TagStatus::Ok => {}
        TagStatus::No => {
            let reason = text.to_ascii_lowercase();
            if ["app password", "application-specific password", "app-specific password"].iter().any(|s| reason.contains(s)) {
                return Err(MailError::AppPassword);
            }
            if ["imap is disabled", "imap disabled", "imap access is disabled", "enable imap", "imap is not enabled"].iter().any(|s| reason.contains(s)) {
                return Err(MailError::Disabled);
            }
            if reason.contains("[unavailable]") {
                return Err(MailError::Protocol(crate::t!("máy chủ thư tạm bận", "mail server busy").into()));
            }
            return Err(MailError::AuthFailed);
        }
        TagStatus::Bad => return Err(MailError::Protocol(crate::t!("máy chủ không chấp nhận đăng nhập", "login rejected").into())),
    }

    // 3. Mở INBOX ở chế độ chỉ đọc (EXAMINE, tuyệt đối không dùng SELECT).
    conn.write_all(b"A002 EXAMINE INBOX\r\n")?;
    let (status, _, examine_lines) = conn.read_until_tag("A002")?;
    if status != TagStatus::Ok {
        return Err(MailError::Disabled);
    }
    let total = examine_lines
        .iter()
        .find_map(|toks| match toks.as_slice() {
            [ImapToken::Atom(n), ImapToken::Atom(kw), ..] if kw.eq_ignore_ascii_case("EXISTS") => n.parse::<u32>().ok(),
            _ => None,
        })
        .unwrap_or(0);

    // 4. Đếm toàn bộ thư chưa đọc bằng UID SEARCH UNSEEN.
    conn.write_all(b"A003 UID SEARCH UNSEEN\r\n")?;
    let (status, _, search_lines) = conn.read_until_tag("A003")?;
    if status != TagStatus::Ok {
        return Err(MailError::Protocol(crate::t!("không đếm được thư chưa đọc", "could not count unread mail").into()));
    }
    let mut uids: Vec<u32> = Vec::new();
    for toks in &search_lines {
        if matches!(toks.first(), Some(ImapToken::Atom(a)) if a.eq_ignore_ascii_case("SEARCH")) {
            for t in &toks[1..] {
                if let ImapToken::Atom(s) = t
                    && let Ok(uid) = s.parse::<u32>()
                {
                    uids.push(uid);
                }
            }
        }
    }
    uids.sort_unstable();
    uids.dedup();
    let unread = uids.len() as u32;

    // 5. Lấy tiêu đề tối đa 8 thư chưa đọc mới nhất bằng BODY.PEEK (không đánh dấu đã đọc).
    let mut messages = Vec::new();
    if !uids.is_empty() {
        let start = uids.len().saturating_sub(MAX_PREVIEW);
        let latest = &uids[start..];
        let set = latest.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
        let cmd = format!("A004 UID FETCH {set} (INTERNALDATE BODY.PEEK[HEADER.FIELDS (FROM SUBJECT DATE)])\r\n");
        conn.write_all(cmd.as_bytes())?;
        let (status, _, fetch_lines) = conn.read_until_tag("A004")?;
        if status != TagStatus::Ok {
            return Err(MailError::Protocol(crate::t!("không đọc được tiêu đề thư", "could not read mail headers").into()));
        }
        for toks in &fetch_lines {
            if let Some(item) = parse_fetch_item(toks, box_email) {
                messages.push(item);
            }
        }
        messages.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| b.uid.cmp(&a.uid)));
        messages.truncate(MAX_PREVIEW);
    }

    // 6. Đăng xuất gọn gàng (bỏ qua lỗi nếu máy chủ tự đóng ngay sau LOGOUT).
    let _ = conn.write_all(b"A005 LOGOUT\r\n");
    let _ = conn.read_until_tag("A005");

    Ok(MailboxSnapshot { unread, total, messages })
}

fn parse_fetch_item(toks: &[ImapToken], box_email: &str) -> Option<MailItem> {
    // Dạng `* <seq> FETCH (UID ... INTERNALDATE "..." BODY[...] {n}...)`
    let kw = toks.get(1)?;
    if !matches!(kw, ImapToken::Atom(a) if a.eq_ignore_ascii_case("FETCH")) {
        return None;
    }
    let ImapToken::List(attrs) = toks.get(2)? else { return None };

    let mut uid = 0u32;
    let mut internal_date = 0i64;
    let mut header_bytes: Option<&[u8]> = None;

    let mut i = 0;
    while i + 1 < attrs.len() {
        if let ImapToken::Atom(key) = &attrs[i] {
            if key.eq_ignore_ascii_case("UID") {
                if let ImapToken::Atom(v) = &attrs[i + 1] {
                    uid = v.parse().unwrap_or(0);
                }
            } else if key.eq_ignore_ascii_case("INTERNALDATE") {
                if let ImapToken::Quoted(v) | ImapToken::Atom(v) = &attrs[i + 1] {
                    internal_date = parse_internaldate(v).unwrap_or(0);
                }
            } else if key.as_bytes().get(..5).is_some_and(|p| p.eq_ignore_ascii_case(b"BODY[")) {
                match &attrs[i + 1] {
                    ImapToken::Literal(b) => header_bytes = Some(b.as_slice()),
                    ImapToken::Quoted(s) => header_bytes = Some(s.as_bytes()),
                    _ => {}
                }
            }
        }
        i += 2;
    }

    let (from, subject, header_date) = header_bytes.map(parse_headers).unwrap_or_default();
    let date = if internal_date > 0 { internal_date } else { header_date };
    if from.is_empty() && subject.is_empty() && uid == 0 {
        return None;
    }
    Some(MailItem {
        uid,
        box_email: box_email.into(),
        from: if from.is_empty() { crate::t!("(Không rõ người gửi)", "(Unknown sender)").into() } else { from },
        subject: if subject.is_empty() { crate::t!("(Không tiêu đề)", "(No subject)").into() } else { subject },
        date,
    })
}

// ---- Mặt hiển thị trên thanh và trong thẻ ----

pub fn face(app: &App, id: &str) -> Option<Face> {
    if id != "mail" {
        return None;
    }
    Some(mail_face(app))
}

pub(crate) fn event(app: &mut App, _now: Ms, data: Data, _fx: &mut Vec<Effect>) {
    match data {
        Data::Report(rep) => {
            app.widgets.mail.report = rep;
            filter_report(app);
        }
    }
}

pub(crate) fn filter_report(app: &mut App) {
    if let Some(report) = &mut app.widgets.mail.report {
        let keys: std::collections::HashSet<_> = app.config.mail.accounts.iter().map(|e| entry_key(e)).collect();
        report.boxes.retain(|b| keys.contains(&b.key));
        if report.boxes.is_empty() {
            app.widgets.mail.report = None;
        }
    }
}

fn mail_face(app: &App) -> Face {
    let entries = &app.config.mail.accounts;
    if entries.is_empty() {
        return Face {
            chip: vec![Bit::Text(crate::t!("chưa cài", "not set up").into(), Tone::Muted)],
            card: vec![
                Block::Note(crate::t!("Chưa có hòm thư nào. Thêm hòm thư trong Cài đặt.", "Add a mailbox in Settings.").into()),
                Block::Buttons(vec![
                    Button::new(crate::t!("Thêm hòm thư", "Add account"), Action::Settings(settings::Do::Mail(settings::mail::Do::Add))).main(),
                ]),
                Block::Note(read_only_note().into()),
            ],
        };
    }

    let Some(rep) = &app.widgets.mail.report else {
        let specs: Vec<ParseBox> = entries.iter().map(|e| parse_box(e)).collect();
        let all_unsupported = specs.iter().all(|s| matches!(s, ParseBox::Unsupported { .. }));
        if all_unsupported {
            let lines = specs
                .iter()
                .filter_map(|s| match s {
                    ParseBox::Unsupported { email, reason } => Some(Line::new(email, *reason).tone(Tone::Warn)),
                    _ => None,
                })
                .collect();
            return Face {
                chip: vec![Bit::Text(crate::t!("không hỗ trợ", "unsupported").into(), Tone::Warn)],
                card: vec![
                    Block::Lines(lines),
                    Block::Buttons(vec![
                        Button::new(crate::t!("Mở Cài đặt", "Open settings"), Action::Settings(settings::Do::Mail(settings::mail::Do::Accounts))).main(),
                    ]),
                    Block::Note(read_only_note().into()),
                ],
            };
        }
        return Face {
            chip: vec![Bit::Text(crate::t!("đang đọc", "loading").into(), Tone::Muted)],
            card: vec![
                Block::Note(crate::t!("Đang kiểm tra hòm thư…", "Checking mail…").into()),
                Block::Note(read_only_note().into()),
            ],
        };
    };

    let boxes = &rep.boxes;
    let ok_boxes: Vec<&BoxReport> = boxes
        .iter()
        .filter(|b| matches!(b.status, BoxStatus::Ok | BoxStatus::Stale))
        .collect();
    let total_unread: u64 = ok_boxes.iter().map(|b| u64::from(b.unread)).sum();
    let any_auth = boxes
        .iter()
        .any(|b| matches!(b.status, BoxStatus::AuthFailed | BoxStatus::MissingPassword));
    let all_unsupported = !boxes.is_empty() && boxes.iter().all(|b| matches!(b.status, BoxStatus::Unsupported(_)));

    let chip = if ok_boxes.is_empty() {
        if all_unsupported {
            vec![Bit::Text(crate::t!("không hỗ trợ", "unsupported").into(), Tone::Warn)]
        } else if any_auth {
            vec![Bit::Text(crate::t!("cần đăng nhập", "sign in again").into(), Tone::Warn)]
        } else {
            vec![Bit::Text(crate::t!("lỗi mạng", "network error").into(), Tone::Warn)]
        }
    } else if total_unread == 0 {
        vec![Bit::Text(crate::t!("hết thư mới", "all caught up").into(), Tone::Muted)]
    } else {
        vec![Bit::Number(total_unread.to_string()), Bit::Text(crate::t!("chưa đọc", "unread").into(), Tone::Muted)]
    };

    let mut card = Vec::new();
    if !ok_boxes.is_empty() {
        let stale = ok_boxes.iter().any(|b| b.status == BoxStatus::Stale);
        let hero_note = if boxes.len() == 1 {
            let b = &boxes[0];
            let base = if total_unread == 0 {
                crate::tf!("hết thư mới · {}", "all caught up · {}", b.email)
            } else if b.total > 0 {
                crate::tf!("chưa đọc trên {} thư · {}", "unread of {} · {}", crate::fmt::group_thousands(&b.total.to_string()), b.email)
            } else {
                crate::tf!("chưa đọc · {}", "unread · {}", b.email)
            };
            if stale { crate::tf!("{base} · số cũ", "{base} · stale") } else { base }
        } else {
            let base = if total_unread == 0 {
                crate::tf!("hết thư mới · {} hòm thư", "all caught up · {} accounts", boxes.len())
            } else {
                crate::tf!("chưa đọc · {} hòm thư", "unread · {} accounts", boxes.len())
            };
            if stale { crate::tf!("{base} · số cũ", "{base} · stale") } else { base }
        };
        let hero = Hero::new(total_unread.to_string(), hero_note).mark(Mark::Glyph(Glyph::Icon("k-mail")));
        card.push(Block::Hero(hero));

        if boxes.len() > 1 {
            card.push(Block::Section(crate::t!("Hòm thư", "Accounts").into()));
            let box_lines: Vec<Line> = boxes.iter().map(box_summary_line).collect();
            card.push(Block::Lines(box_lines));
        }

        let mut all_msgs: Vec<_> = ok_boxes.iter()
            .flat_map(|b| b.messages.iter().map(move |m| (*b, m))).collect();
        all_msgs.sort_by(|(_, a), (_, b)| b.date.cmp(&a.date).then_with(|| b.uid.cmp(&a.uid)));
        all_msgs.truncate(MAX_PREVIEW);
        if !all_msgs.is_empty() {
            card.push(Block::Section(crate::t!("Thư mới nhất", "Latest mail").into()));
            let lines: Vec<Line> = all_msgs
                .into_iter()
                .map(|(b, m)| {
                    let time = if m.date > 0 { fmt::reset_time(&app.clock, &app.config.clock, m.date) } else { String::new() };
                    let line = Line::new(&m.from, time).under(&m.subject).tone(Tone::Muted);
                    match b.webmail.as_ref().filter(|url| is_web_url(url)) {
                        Some(url) => line.action(Action::Url(url.clone())),
                        None => line,
                    }
                })
                .collect();
            card.push(Block::Lines(lines));
        }
    } else {
        let lines: Vec<Line> = boxes.iter().map(box_summary_line).collect();
        if !lines.is_empty() {
            card.push(Block::Lines(lines));
        }
    }

    let mut btns = webmail_buttons(boxes, !any_auth);
    if any_auth || ok_boxes.is_empty() {
        btns.push(
            Button::new(crate::t!("Mở Cài đặt", "Open settings"), Action::Settings(settings::Do::Mail(settings::mail::Do::Accounts))).main(),
        );
    }
    if !btns.is_empty() {
        card.push(Block::Buttons(btns));
    }

    card.push(Block::Note(read_only_note().into()));
    Face { chip, card }
}

fn box_summary_line(b: &BoxReport) -> Line {
    match &b.status {
        BoxStatus::Ok if b.unread == 0 => Line::new(&b.email, crate::t!("hết thư", "all read")).tone(Tone::Muted),
        BoxStatus::Ok => Line::new(&b.email, crate::tf!("{} chưa đọc", "{} unread", b.unread)),
        BoxStatus::Stale if b.unread == 0 => Line::new(&b.email, crate::t!("hết thư · cũ", "all read · stale")).tone(Tone::Muted),
        BoxStatus::Stale => Line::new(&b.email, crate::tf!("{} · cũ", "{} · stale", b.unread)).tone(Tone::Muted),
        BoxStatus::AuthFailed => Line::new(&b.email, crate::t!("cần đăng nhập", "sign in again")).tone(Tone::Warn),
        BoxStatus::MissingPassword => Line::new(&b.email, crate::t!("chưa có mật khẩu", "no password")).tone(Tone::Warn),
        BoxStatus::Unsupported(reason) => Line::new(&b.email, "").under(reason).tone(Tone::Warn),
        BoxStatus::Error(err) => Line::new(&b.email, err).tone(Tone::Warn),
    }
}

fn webmail_buttons(boxes: &[BoxReport], first_main: bool) -> Vec<Button> {
    let mut btns = Vec::new();
    let mut seen: Vec<&str> = Vec::new();
    for b in boxes {
        let Some(url) = b.webmail.as_deref().filter(|u| is_web_url(u)) else { continue };
        if seen.contains(&url) {
            continue;
        }
        seen.push(url);
        let label = crate::tf!("Mở {}", "Open {}", b.provider);
        let mut btn = Button::new(label, Action::Url(url.to_string()));
        if btns.is_empty() && first_main {
            btn = btn.main();
        }
        btns.push(btn);
        if btns.len() >= 3 {
            break;
        }
    }
    btns
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::data::{Clock, Saved};
    use crate::msg::{Action, Event, Msg};
    use crate::widget::{Bit, Block, Data as WidgetData, Tone};
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::thread;

    #[test]
    fn resolves_known_domains_custom_host_and_rejects_microsoft() {
        let cases = [
            ("an@gmail.com", "imap.gmail.com", "Gmail"),
            ("an@googlemail.com", "imap.gmail.com", "Gmail"),
            ("an@icloud.com", "imap.mail.me.com", "iCloud"),
            ("an@me.com", "imap.mail.me.com", "iCloud"),
            ("an@yahoo.com", "imap.mail.yahoo.com", "Yahoo"),
            ("an@yahoo.com.vn", "imap.mail.yahoo.com", "Yahoo"),
            ("an@aol.com", "imap.aol.com", "AOL"),
            ("an@zoho.com", "imap.zoho.com", "Zoho"),
            ("an@fastmail.com", "imap.fastmail.com", "Fastmail"),
            ("an@gmx.com", "imap.gmx.com", "GMX"),
            ("an@gmx.de", "imap.gmx.net", "GMX"),
            ("an@yandex.com", "imap.yandex.com", "Yandex"),
            ("an@yandex.ru", "imap.yandex.com", "Yandex"),
        ];
        for (entry, host, provider) in cases {
            let ParseBox::Ok(spec) = parse_box(entry) else {
                panic!("phải đoán được máy chủ cho {entry}");
            };
            assert_eq!(spec.host, host, "{entry}");
            assert_eq!(spec.provider, provider, "{entry}");
            assert!(spec.webmail.is_some(), "{entry}");
        }

        let ParseBox::Ok(custom) = parse_box("ten@congty.vn imap.congty.vn") else {
            panic!("phải nhận máy chủ riêng");
        };
        assert_eq!(custom.email, "ten@congty.vn");
        assert_eq!(custom.host, "imap.congty.vn");

        assert!(matches!(parse_box("ten@congty.vn"), ParseBox::NeedsHost { .. }));

        for ms in ["a@outlook.com", "b@hotmail.com", "c@live.com", "d@outlook.com.vn", "e@hotmail.co.uk"] {
            assert_eq!(
                parse_box(ms),
                ParseBox::Unsupported { email: ms.into(), reason: MICROSOFT_UNSUPPORTED },
                "{ms}"
            );
        }
    }

    #[test]
    fn decodes_rfc2047_b_q_charsets_and_joins_adjacent_words() {
        // UTF-8 Base64 + nối đoạn liền nhau (kể cả ký tự UTF-8 nhiều byte bị cắt ngang).
        let vi = "Báo cáo tuần mới";
        let bytes = vi.as_bytes();
        // Cắt giữa ký tự tiếng Việt 'á' (byte 1..3).
        let p1 = b64(&bytes[..2]);
        let p2 = b64(&bytes[2..]);
        let joined = format!("=?UTF-8?B?{p1}?=   \r\n =?UTF-8?B?{p2}?=");
        assert_eq!(decode_rfc2047(&joined), vi);

        // UTF-8 Q-encoding với dấu gạch dưới làm dấu cách.
        assert_eq!(decode_rfc2047("=?utf-8?Q?Xin_ch=C3=A0o_b=E1=BA=A1n?="), "Xin chào bạn");

        // ISO-8859-1.
        assert_eq!(decode_rfc2047("=?ISO-8859-1?Q?Caf=E9_cr=E8me?="), "Café crème");

        // Windows-1252 (Euro 0x80 và ngoặc kép cong 0x93/0x94).
        assert_eq!(decode_rfc2047("=?windows-1252?Q?Gi=E1_=80100_=93m=F8i=94?="), "Giá €100 “møi”");

        // Windows-1258 (Tiếng Việt tổ hợp: e + sắc 0xEC, o + ơ 0xF5 + hỏi 0xD2, đ 0xF0, ₫ 0xFE).
        // "đơn hàng 50₫": đ(F0) ơ(F5) n ' ' h a huyền(CC) n g ' ' 5 0 ₫(FE)
        assert_eq!(decode_rfc2047("=?windows-1258?Q?=F0=F5n_ha=CCng_50=FE?="), "đơn hàng 50₫");
        // "Tiếng Việt": T i e^(EA) sắc(EC) n g ' ' V i e^(EA) nặng(F2) t
        assert_eq!(decode_rfc2047("=?windows-1258?Q?Ti=EA=ECng_Vi=EA=F2t?="), "Tiếng Việt");

        // Khoảng trắng giữa đoạn mã hoá và chữ thường phải giữ lại.
        assert_eq!(decode_rfc2047("Re: =?UTF-8?Q?H=E1=BB=8Dp?= nhóm"), "Re: Họp nhóm");
    }

    #[test]
    fn parses_imap_lines_quoted_strings_literals_and_never_panics_on_random_bytes() {
        let ok = parse_imap_line(b"A001 OK LOGIN completed\r\n").unwrap();
        assert_eq!(
            ok,
            ImapResponse::Tagged { tag: "A001".into(), status: TagStatus::Ok, text: "LOGIN completed".into() }
        );
        let no = parse_imap_line(b"A001 NO [AUTHENTICATIONFAILED] Bad creds\r\n").unwrap();
        assert_eq!(
            no,
            ImapResponse::Tagged {
                tag: "A001".into(),
                status: TagStatus::No,
                text: "[AUTHENTICATIONFAILED] Bad creds".into(),
            }
        );
        let bad = parse_imap_line(b"A002 BAD syntax error\r\n").unwrap();
        assert_eq!(
            bad,
            ImapResponse::Tagged { tag: "A002".into(), status: TagStatus::Bad, text: "syntax error".into() }
        );

        let quoted = parse_imap_line(b"* FETCH (\"a\\\"b\\\\c\")\r\n").unwrap();
        let ImapResponse::Untagged(toks) = quoted else { panic!("phải là untagged") };
        assert!(toks.iter().any(|t| matches!(t, ImapToken::List(v) if v == &[ImapToken::Quoted("a\"b\\c".into())])));

        // Fuzz bằng byte giả ngẫu nhiên có hạt giống cố định: không được sập ở mọi hàm giải mã/đọc.
        let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for len in 0..160 {
            let buf: Vec<u8> = (0..len).map(|_| (next() & 0xff) as u8).collect();
            let _ = parse_imap_line(&buf);
            let s = String::from_utf8_lossy(&buf);
            let _ = decode_rfc2047(&s);
            let _ = parse_from_header(&s);
            let _ = parse_box(&s);
        }
    }

    #[test]
    fn password_special_chars_are_escaped_or_literal_and_never_in_errors() {
        let escaped = format_imap_arg(r#"p"a\ss !#$"#).unwrap();
        assert_eq!(escaped, r#""p\"a\\ss !#$""#);

        let lit = format_imap_arg("mật khẩu\r\nđặc biệt").unwrap_err();
        assert_eq!(lit, "mật khẩu\r\nđặc biệt".as_bytes());
    }

    #[test]
    fn fake_imap_server_counts_unread_decodes_vietnamese_literal_and_uses_examine() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            s.write_all(b"* OK [CAPABILITY IMAP4rev1] Fake ready\r\n").unwrap();

            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            assert!(line.starts_with("A001 LOGIN "), "{line}");
            assert!(line.contains(r#"\"p\\w\""#), "mật khẩu phải thoát đúng: {line}");
            s.write_all(b"A001 OK Logged in\r\n").unwrap();

            line.clear();
            r.read_line(&mut line).unwrap();
            assert_eq!(line.trim(), "A002 EXAMINE INBOX", "bắt buộc dùng EXAMINE, không phải SELECT");
            s.write_all(b"* 42 EXISTS\r\n* 2 RECENT\r\nA002 OK [READ-ONLY] EXAMINE completed\r\n").unwrap();

            line.clear();
            r.read_line(&mut line).unwrap();
            assert_eq!(line.trim(), "A003 UID SEARCH UNSEEN");
            s.write_all(b"* SEARCH 10 11 12 13 14 15 16 17 18 19\r\nA003 OK SEARCH completed\r\n").unwrap();

            line.clear();
            r.read_line(&mut line).unwrap();
            assert!(line.starts_with("A004 UID FETCH "), "{line}");
            assert!(line.contains("BODY.PEEK[HEADER.FIELDS (FROM SUBJECT DATE)]"), "{line}");
            // Chỉ hỏi tối đa 8 thư mới nhất (12..=19).
            assert!(!line.contains("10,") && !line.contains("11,"), "chỉ fetch 8 thư mới nhất: {line}");

            let hdr19 = concat!(
                "From: =?UTF-8?B?Tmd1eeG7hW4gQW4=?= <an@example.com>\r\n",
                "Subject: =?UTF-8?Q?B=C3=A1o_c=C3=A1o_qu=C3=BD_4?=\r\n",
                "Date: Fri, 25 Dec 2026 14:00:00 +0700\r\n\r\n"
            );
            let hdr18 = "From: GitHub <notifications@github.com>\r\nSubject: PR #42 merged\r\nDate: Fri, 25 Dec 2026 13:10:00 +0700\r\n\r\n";
            let resp = format!(
                "* 42 FETCH (UID 19 INTERNALDATE \"25-Dec-2026 07:00:00 +0000\" BODY[HEADER.FIELDS (FROM SUBJECT DATE)] {{{}}}\r\n{})\r\n\
                 * 41 FETCH (UID 18 INTERNALDATE \"25-Dec-2026 06:10:00 +0000\" BODY[HEADER.FIELDS (FROM SUBJECT DATE)] {{{}}}\r\n{})\r\n\
                 A004 OK FETCH completed\r\n",
                hdr19.len(),
                hdr19,
                hdr18.len(),
                hdr18
            );
            s.write_all(resp.as_bytes()).unwrap();

            line.clear();
            r.read_line(&mut line).unwrap();
            assert_eq!(line.trim(), "A005 LOGOUT");
            s.write_all(b"* BYE Bye\r\nA005 OK LOGOUT completed\r\n").unwrap();
        });

        let mut client = TcpStream::connect(addr).unwrap();
        let snap = fetch_mailbox(&mut client, "me@gmail.com", "me@gmail.com", r#""p\w""#, MAX_SESSION_BYTES, false).unwrap();
        server.join().unwrap();

        assert_eq!(snap.unread, 10);
        assert_eq!(snap.total, 42);
        assert_eq!(snap.messages.len(), 2);
        assert_eq!(snap.messages[0].from, "Nguyễn An");
        assert_eq!(snap.messages[0].subject, "Báo cáo quý 4");
        assert_eq!(snap.messages[1].from, "GitHub");
        assert_eq!(snap.messages[1].subject, "PR #42 merged");
        assert!(snap.messages[0].date > snap.messages[1].date);
    }

    #[test]
    fn fake_imap_server_handles_literal_password_auth_failure_disconnect_and_oversized_reply() {
        // 1. Sai mật khẩu với mật khẩu có ký tự ngoài ASCII gửi bằng literal: báo AuthFailed, không lộ mật khẩu.
        let secret = "mật-khẩu-bí-mật-999";
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            s.write_all(b"* OK Ready\r\n").unwrap();
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            assert!(line.contains('{'), "phải gửi literal khi mật khẩu không phải ASCII: {line}");
            s.write_all(b"+ go ahead\r\n").unwrap();
            let mut pw_buf = vec![0u8; secret.len() + 2];
            r.read_exact(&mut pw_buf).unwrap();
            assert_eq!(&pw_buf[..secret.len()], secret.as_bytes());
            s.write_all(b"A001 NO [AUTHENTICATIONFAILED] Invalid credentials\r\n").unwrap();
        });
        let mut client = TcpStream::connect(addr).unwrap();
        let err = fetch_mailbox(&mut client, "a@gmail.com", "a@gmail.com", secret, MAX_SESSION_BYTES, false).unwrap_err();
        srv.join().unwrap();
        assert_eq!(err, MailError::AuthFailed);
        assert!(!format!("{err:?}").contains(secret));

        // 2. Đứt kết nối giữa chừng.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let _ = s.write_all(b"* OK Ready\r\n");
            // Đóng ngay không trả lời LOGIN.
        });
        let mut client = TcpStream::connect(addr).unwrap();
        let err = fetch_mailbox(&mut client, "a@gmail.com", "a@gmail.com", "pass", MAX_SESSION_BYTES, false).unwrap_err();
        srv.join().unwrap();
        assert!(matches!(err, MailError::Io(_) | MailError::Protocol(_)));

        // 3. Trả lời quá dài vượt giới hạn cỡ dữ liệu.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let huge = format!("* OK {}\r\n", "A".repeat(4096));
            let _ = s.write_all(huge.as_bytes());
        });
        let mut client = TcpStream::connect(addr).unwrap();
        let err = fetch_mailbox(&mut client, "a@gmail.com", "a@gmail.com", "pass", 512, false).unwrap_err();
        srv.join().unwrap();
        assert_eq!(err, MailError::TooLarge);
    }

    #[test]
    fn mail_face_renders_unconfigured_empty_and_unread_states() {
        let mut app = App::new(Config::default(), Saved::default());
        app.clock = Clock { unix: 1_798_182_300, year: 2026, month: 12, day: 25, weekday: 4, hour: 14, minute: 5 };

        // Chưa cài hòm thư nào.
        let f0 = app.face("mail").unwrap();
        assert!(f0.card.iter().any(|b| matches!(b, Block::Note(s) if s == READ_ONLY_NOTE)));
        assert!(f0.card.iter().any(|b| matches!(b, Block::Buttons(_))));

        // Hết thư mới.
        app.config.mail.accounts = vec!["an@gmail.com".into()];
        let rep0 = MailReport {
            boxes: vec![BoxReport {
                key: entry_key("an@gmail.com"),
                email: "an@gmail.com".into(),
                provider: "Gmail".into(),
                webmail: Some("https://mail.google.com/".into()),
                unread: 0,
                total: 120,
                messages: vec![],
                status: BoxStatus::Ok,
                read_at: app.clock.unix,
            }],
        };
        app.on(1, Msg::Event(Event::Widget(WidgetData::Mail(Data::Report(Some(rep0))))));
        let f1 = app.face("mail").unwrap();
        let old = app.widgets.mail.report.clone();
        let mut cfg = app.config.clone();
        cfg.mail.accounts = vec!["an@gmail.com other.example".into()];
        app.on(2, Msg::Event(Event::Config(Box::new(cfg))));
        assert!(app.widgets.mail.report.is_none());
        app.on(3, Msg::Event(Event::Widget(WidgetData::Mail(Data::Report(old)))));
        assert!(app.widgets.mail.report.is_none());
        assert!(f1.chip.iter().any(|b| matches!(b, Bit::Text(s, Tone::Muted) if s == "hết thư mới")));
        assert!(f1.card.iter().any(|b| matches!(b, Block::Buttons(bs) if bs.iter().any(|x| x.action == Action::Url("https://mail.google.com/".into())))));

        // Nhiều hòm thư và có thư chưa đọc.
        app.config.mail.accounts = vec!["an@gmail.com".into(), "an@congty.vn imap.congty.vn".into()];
        let rep2 = MailReport {
            boxes: vec![
                BoxReport {
                    key: entry_key("an@gmail.com"),
                    email: "an@gmail.com".into(),
                    provider: "Gmail".into(),
                    webmail: Some("https://mail.google.com/".into()),
                    unread: 5,
                    total: 200,
                    messages: (0..6)
                        .map(|i| MailItem {
                            uid: 100 + i,
                            box_email: "an@gmail.com".into(),
                            from: format!("Người gửi {i}"),
                            subject: format!("Tiêu đề {i}"),
                            date: app.clock.unix - i64::from(i) * 300,
                        })
                        .collect(),
                    status: BoxStatus::Ok,
                    read_at: app.clock.unix,
                },
                BoxReport {
                    key: entry_key("an@congty.vn imap.congty.vn"),
                    email: "an@congty.vn".into(),
                    provider: "congty.vn".into(),
                    webmail: Some("https://congty.vn".into()),
                    unread: 4,
                    total: 50,
                    messages: (0..4)
                        .map(|i| MailItem {
                            uid: 200 + i,
                            box_email: "an@congty.vn".into(),
                            from: format!("Đồng nghiệp {i}"),
                            subject: format!("Việc {i}"),
                            date: app.clock.unix - i64::from(i) * 200 - 50,
                        })
                        .collect(),
                    status: BoxStatus::Ok,
                    read_at: app.clock.unix,
                },
            ],
        };
        app.on(2, Msg::Event(Event::Widget(WidgetData::Mail(Data::Report(Some(rep2))))));
        let f2 = app.face("mail").unwrap();
        assert!(f2.chip.iter().any(|b| matches!(b, Bit::Number(n) if n == "9")));
        // Có khối dòng liệt kê từng hòm thư và khối thư mới nhất tối đa 8 thư.
        let line_blocks: Vec<&Vec<crate::widget::Line>> = f2
            .card
            .iter()
            .filter_map(|b| match b {
                Block::Lines(l) => Some(l),
                _ => None,
            })
            .collect();
        assert_eq!(line_blocks.len(), 2, "phải có phần từng hòm và phần thư mới nhất");
        assert_eq!(line_blocks[0].len(), 2);
        assert_eq!(line_blocks[1].len(), 8);
        assert_eq!(line_blocks[1][0].action, Some(Action::Url("https://mail.google.com/".into())));
        assert_eq!(line_blocks[1][1].action, Some(Action::Url("https://congty.vn".into())));
        assert!(f2.card.iter().any(|b| matches!(b, Block::Note(s) if s == READ_ONLY_NOTE)));
    }

    fn b64(data: &[u8]) -> String {
        const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in data.chunks(3) {
            let b0 = u32::from(chunk[0]);
            let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
            let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
            let n = (b0 << 16) | (b1 << 8) | b2;
            out.push(T[((n >> 18) & 63) as usize] as char);
            out.push(T[((n >> 12) & 63) as usize] as char);
            out.push(if chunk.len() > 1 { T[((n >> 6) & 63) as usize] as char } else { '=' });
            out.push(if chunk.len() > 2 { T[(n & 63) as usize] as char } else { '=' });
        }
        out
    }

    #[test]
    fn bounded_imap_tokens_and_free_status_text() {
        let start = std::time::Instant::now();
        assert!(parse_imap_line(format!("* SEARCH {}", "1 ".repeat(MAX_TOKENS)).as_bytes()).is_none());
        assert!(parse_imap_line(&vec![b'x'; MAX_SESSION_BYTES + 1]).is_none());
        for code in ["OK", "NO", "BAD"] {
            let text = format!("* {code} ) ( {{9}}\r\n");
            assert!(matches!(parse_imap_line(text.as_bytes()), Some(ImapResponse::Untagged(v)) if v.len() == 1));
        }
        for bad in ["* )", "* FETCH (x))", "* (((((((((((((((((x", "* (x"] {
            assert!(parse_imap_line(bad.as_bytes()).is_none());
        }
        let mut seed = 7u32;
        for _ in 0..2048 {
            let mut buf = b"* ".to_vec();
            for _ in 0..96 {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                buf.push(b"() \"x[]\t"[(seed >> 29) as usize]);
            }
            let _ = parse_imap_line(&buf);
        }
        assert!(start.elapsed().as_secs() < 5);
    }

    #[test]
    fn domains_are_exact() {
        for domain in ["yahoo.example.org", "outlook.example.org", "live.example.org"] {
            assert!(matches!(parse_box(&format!("x@{domain}")), ParseBox::NeedsHost { .. }));
        }
        for domain in ["yahoo.com.vn", "yahoo.co.uk", "ymail.com"] {
            assert!(matches!(parse_box(&format!("x@{domain}")), ParseBox::Ok(s) if s.provider == "Yahoo"));
        }
    }

    #[test]
    fn unique_mailboxes_on_load() {
        let c = crate::config::parse("[mail]\naccounts=['a@gmail.com','A@gmail.com IMAP.GMAIL.COM','a@gmail.com']").unwrap();
        assert_eq!(c.mail.accounts.len(), 1);
    }

    #[test]
    fn bounded_subject_and_encoded_word() {
        let exact = format!("=?UTF-8?Q?{}?=", "a".repeat(188));
        assert_eq!(decode_rfc2047(&exact), "a".repeat(188));
        let long = format!("=?UTF-8?Q?{}?=", "a".repeat(189));
        assert_eq!(decode_rfc2047(&long), long);
        let start = std::time::Instant::now();
        for n in [1000, 10000, 100000] {
            let raw = format!("Subject: {}ế{}", "a".repeat(999), "=?utf-8?Q?x".repeat(n));
            assert_eq!(parse_headers(raw.as_bytes()).1, "a".repeat(999));
            let malformed = "=?utf-8?Q?x".repeat(n);
            assert_eq!(decode_rfc2047(&malformed).len(), 1000);
        }
        assert!(start.elapsed().as_secs() < 3);
    }

    #[test]
    fn login_errors_distinguish_explicit_server_hints_without_echoing_the_reply() {
        for (text, expected) in [
            ("Application-specific password required", MailError::AppPassword),
            ("IMAP access is disabled", MailError::Disabled),
            ("invalid credentials", MailError::AuthFailed),
        ] {
            let mut wire = std::io::Cursor::new(format!("* OK Ready\r\nA001 NO {text}\r\n").into_bytes());
            assert_eq!(fetch_mailbox(&mut wire, "a@example.org", "a@example.org", "pass", MAX_SESSION_BYTES, false), Err(expected));
        }
    }

    #[test]
    fn unread_count_keeps_the_total_for_two_accounts() {
        let mut app = App::new(Config::default(), Saved::default());
        let boxes = ["a@example.org", "b@example.org"].map(|email| BoxReport {
            key: entry_key(&format!("{email} {MICROSOFT}")),
            email: email.into(),
            provider: "Microsoft 365".into(),
            webmail: None,
            unread: 1,
            total: 1,
            messages: vec![],
            status: BoxStatus::Ok,
            read_at: 0,
        });
        app.config.mail.accounts = boxes.iter().map(|b| b.key.clone()).collect();
        let mut report = MailReport { boxes: boxes.into() };
        // Từng số đếm hợp lệ theo kiểu trả về, tổng có thể vượt u32.
        report.boxes[0].unread = u32::MAX;
        report.boxes[0].total = u32::MAX;
        event(&mut app, 0, Data::Report(Some(report)), &mut vec![]);
        assert!(mail_face(&app).chip.contains(&Bit::Number("4294967296".into())));
    }

    #[test]
    fn old_and_web_accounts_have_separate_keys() {
        let cfg = crate::config::parse("[mail]\naccounts=['a@gmail.com','b@org.test imap.org.test','a@gmail.com @google','b@org.test @microsoft']").unwrap();
        assert_eq!(cfg.mail.accounts.len(), 4);
        assert_eq!(entry_key(&cfg.mail.accounts[0]), "a@gmail.com imap.gmail.com");
        assert_eq!(entry_key(&cfg.mail.accounts[1]), "b@org.test imap.org.test");
        assert_eq!(entry_key(&cfg.mail.accounts[2]), "a@gmail.com @google");
        assert_eq!(imap_endpoint("mx.org.test:999"), Some(("mx.org.test", 999)));
        assert!(imap_endpoint("@google").is_none());
    }

    #[test]
    fn privacy_lists_preview_fields() {
        for field in ["người gửi", "tiêu đề", "ngày", "8 thư", "mỗi hòm", "không đánh dấu"] {
            assert!(READ_ONLY_NOTE.contains(field));
        }
    }

    #[test]
    fn entry_parse_key_and_server_tail_round_trip() {
        let old = ["an@gmail.com", "ten@congty.vn imap.congty.vn", "b@org.test imap.org.test"];
        for entry in old {
            let ParseBox::Ok(spec) = parse_box(entry) else { panic!("{entry}") };
            let key = entry_key(entry);
            assert_eq!(key, entry_key(&format!("{} {}", spec.email.to_lowercase(), spec.host)));
        }
        let cases = [
            ("u@x.test localhost plain", Security::Plain, None, "localhost plain"),
            ("u@x.test nas:1143 starttls user=bob", Security::StartTls, Some("bob"), "nas:1143 starttls user=bob"),
            ("u@x.test mail.x.test", Security::Tls, None, "mail.x.test"),
        ];
        for (entry, sec, login, tail) in cases {
            let ParseBox::Ok(spec) = parse_box(entry) else { panic!("{entry}") };
            assert_eq!(spec.security, sec);
            assert_eq!(spec.login.as_deref(), login);
            assert_eq!(entry_key(entry), format!("u@x.test {tail}"));
            let host = tail.split_whitespace().next().unwrap();
            let host_only = host.split(':').next().unwrap();
            let port = host.split_once(':').and_then(|(_, p)| p.parse().ok());
            assert_eq!(server_tail(host_only, port, sec, login), tail);
        }
        assert!(matches!(parse_box("a@gmail.com @google starttls"), ParseBox::Invalid(_)));
        for bad in ["starttls", "h.test plain starttls", "h.test tls tls", "h.test user=", "h.test user=a user=b", "h.test:0 plain", "h.test x"] {
            assert!(matches!(parse_box(&format!("u@x.test {bad}")), ParseBox::Invalid(_)), "{bad}");
        }
    }

    #[test]
    fn imap_endpoint_allows_localhost_and_rejects_invalid() {
        assert_eq!(imap_endpoint("localhost"), Some(("localhost", 993)));
        assert_eq!(imap_endpoint("nas:143"), Some(("nas", 143)));
        assert!(!is_valid_email("u@localhost"));
    }

    #[test]
    fn start_tls_handshake_and_rejects_preauth_injection_and_refusal() {
        fn run(greeting: &'static [u8], after: &'static [u8]) -> Result<(), MailError> {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let srv = thread::spawn(move || {
                let (mut s, _) = listener.accept().unwrap();
                s.write_all(greeting).unwrap();
                if !after.is_empty() {
                    let mut r = BufReader::new(s.try_clone().unwrap());
                    let mut line = String::new();
                    let _ = r.read_line(&mut line);
                    s.write_all(after).unwrap();
                }
            });
            let mut client = TcpStream::connect(addr).unwrap();
            let res = start_tls(&mut client, MAX_SESSION_BYTES);
            srv.join().unwrap();
            res
        }
        assert!(run(b"* OK IMAP ready\r\n", b"S001 OK Begin TLS\r\n").is_ok());
        assert!(matches!(
            run(b"* OK\r\n", b"S001 NO TLS not available\r\n"),
            Err(MailError::Io(s)) if s.contains("STARTTLS")
        ));
        assert!(matches!(
            run(b"* PREAUTH logged in\r\n", b""),
            Err(MailError::Protocol(_))
        ));
        assert!(matches!(
            run(b"* OK\r\n", b"S001 OK go\r\nX"),
            Err(MailError::Protocol(_))
        ));
    }

    #[test]
    fn fetch_mailbox_skips_greeting_when_already_greeted() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut line = String::new();
            r.read_line(&mut line).unwrap();
            assert!(line.starts_with("A001 LOGIN "), "{line}");
            s.write_all(b"A001 OK in\r\n* 0 EXISTS\r\nA002 OK open\r\n* SEARCH\r\nA003 OK done\r\nA005 OK bye\r\n").unwrap();
            // Giữ kết nối tới khi phía đọc đóng, tránh mất dữ liệu đang chờ.
            while r.read_line(&mut line).is_ok_and(|n| n > 0) {}
        });
        let mut client = TcpStream::connect(addr).unwrap();
        let snap = fetch_mailbox(&mut client, "a@x.test", "a@x.test", "pw", MAX_SESSION_BYTES, true).unwrap();
        drop(client);
        server.join().unwrap();
        assert_eq!(snap.unread, 0);
    }

    #[test]
    fn a_port_written_with_zeros_keeps_its_saved_password() {
        let entry = "a@example.com IMAP.example.com:0993";
        assert_eq!(entry_key(entry), "a@example.com imap.example.com:0993");
        let ParseBox::Ok(spec) = parse_box(entry) else { panic!() };
        assert_eq!(spec.endpoint(), Some(("imap.example.com", 993)));
    }

    #[test]
    fn a_mailbox_with_many_unread_messages_is_still_counted() {
        let ids: String = (1..=20_000).map(|n| format!(" {}", 100_000 + n)).collect();
        let head = "From: A <a@x.test>\r\nSubject: Hi\r\n\r\n";
        let mut wire = MemDuplex::new(
            format!(
                "A001 OK in\r\n* 20000 EXISTS\r\nA002 OK open\r\n* SEARCH{ids}\r\nA003 OK done\r\n\
                 * 20000 FETCH (UID 120000 INTERNALDATE \"25-Dec-2026 07:00:00 +0000\" BODY[HEADER.FIELDS (FROM SUBJECT DATE)] {{{}}}\r\n{head})\r\n\
                 A004 OK done\r\nA005 OK bye\r\n",
                head.len()
            )
            .as_bytes(),
        );
        let snap = fetch_mailbox(&mut wire, "a@x.test", "a@x.test", "pw", MAX_SESSION_BYTES, true).unwrap();
        assert_eq!(snap.unread, 20_000);
    }

    struct MemDuplex {
        rx: std::io::Cursor<Vec<u8>>,
        tx: Vec<u8>,
    }

    impl MemDuplex {
        fn new(input: &[u8]) -> Self {
            Self { rx: std::io::Cursor::new(input.to_vec()), tx: Vec::new() }
        }
    }

    impl Read for MemDuplex {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.rx.read(buf)
        }
    }

    impl Write for MemDuplex {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.tx.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn rejects_pipelined_starttls_non_ok_greeting_oversized_lines_and_ambiguous_hosts() {
        // Pipelined S001 OK sent together with greeting before STARTTLS is issued.
        let mut s = MemDuplex::new(b"* OK Ready\r\nS001 OK Fake\r\n");
        assert!(start_tls(&mut s, MAX_SESSION_BYTES).is_err());

        // Untagged BYE or unexpected continuation after STARTTLS must abort.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            sock.write_all(b"* OK Ready\r\n").unwrap();
            let mut r = BufReader::new(sock.try_clone().unwrap());
            let mut line = String::new();
            let _ = r.read_line(&mut line);
            sock.write_all(b"* BYE closing\r\nS001 OK Begin\r\n").unwrap();
        });
        let mut client = TcpStream::connect(addr).unwrap();
        assert!(start_tls(&mut client, MAX_SESSION_BYTES).is_err());
        srv.join().unwrap();

        // Non-OK greeting (e.g. PREAUTH or BAD) must never send password.
        for bad_greeting in [&b"* PREAUTH already\r\n"[..], &b"* BAD nope\r\n"[..], &b"* NO down\r\n"[..]] {
            let mut s = MemDuplex::new(bad_greeting);
            assert!(fetch_mailbox(&mut s, "u@x.test", "u@x.test", "TopSecretPw!", MAX_SESSION_BYTES, false).is_err());
            assert!(s.tx.is_empty(), "must not send LOGIN on non-OK greeting: {:?}", String::from_utf8_lossy(&s.tx));
        }

        // Per-line limit (even when total session cap is 2 MiB) and pre-TLS limit.
        let huge_line = format!("* OK {}\r\n", "A".repeat(MAX_LINE_BYTES));
        assert!(parse_imap_line(huge_line.as_bytes()).is_none());
        let mut s = MemDuplex::new(huge_line.as_bytes());
        assert_eq!(
            fetch_mailbox(&mut s, "u@x.test", "u@x.test", "TopSecretPw!", MAX_SESSION_BYTES, false),
            Err(MailError::TooLarge)
        );
        assert!(s.tx.is_empty());

        // Numeric/octal/unspecified/broadcast hosts rejected; valid private/public IPv4 allowed for manual IMAP only.
        for bad_host in ["0", "12345", "2130706433", "0177.0.0.1", "999.999.999.999", "0.0.0.0", "255.255.255.255", "224.0.0.1", "foo.123"] {
            assert_eq!(imap_endpoint(bad_host), None, "{bad_host}");
            assert!(matches!(parse_box(&format!("u@x.test {bad_host}")), ParseBox::Invalid(_)), "{bad_host}");
        }
        assert_eq!(imap_endpoint("192.168.1.10:143"), Some(("192.168.1.10", 143)));
        assert_eq!(imap_endpoint("127.0.0.1"), Some(("127.0.0.1", 993)));
        assert!(matches!(parse_box("u@x.test 192.168.1.10:143 plain"), ParseBox::Ok(spec) if spec.endpoint() == Some(("192.168.1.10", 143))));
        assert!(matches!(parse_box("u@x.test 127.0.0.1 starttls"), ParseBox::Ok(spec) if spec.endpoint() == Some(("127.0.0.1", 143))));
        assert!(matches!(parse_box("u@192.168.1.10 192.168.1.10 plain"), ParseBox::Ok(_)));

        for local in ["localhost", "nas", "nas:1143", "nas.local", "mail.home.arpa", "mail.internal", "127.0.0.1", "10.0.0.5", "172.16.0.1", "192.168.1.20:143", "100.64.1.2"] {
            assert!(is_private_imap_host(local), "{local}");
        }
        for public in ["imap.gmail.com", "imap.example.com:143", "mail.congty.vn", "203.0.113.10", "8.8.8.8", "172.32.0.1", ""] {
            assert!(!is_private_imap_host(public), "{public}");
        }
    }
}
