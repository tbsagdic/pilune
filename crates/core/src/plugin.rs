//! Bộ máy plugin thuần: đọc `plugin.toml`, chạy mẫu và bộ lọc, dựng [`Face`], kiểm tra an toàn.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::data::Unix;
use crate::fmt;
use crate::msg::Action;
use crate::widget::{
    Bit, Block, Button, Chart, Face, Glyph, Hero, Line, Mark, PluginField, Tile, Tone, Track, intern, time,
};

mod everyday;

const MIN_INTERVAL: u64 = 30;
const DEFAULT_INTERVAL: u64 = 300;
const MAX_BACKOFF: u64 = 3_600;
const MAX_LINES: usize = 50;
const MAX_CHART_POINTS: usize = 64;
const MAX_DAYS: usize = 1_000;
const SECRET_MASK: &str = "••••";

/// Tối đa số trang cho một bước `[[request]]` có phân trang.
pub const MAX_PAGES: usize = 10;
/// Số ngày tối đa giữ lại cho mỗi mục `[[remember]]`.
pub const MAX_HISTORY_DAYS: usize = 90;

/// Mốc thời gian hiện tại và độ lệch múi giờ của máy (giây, dương về phía đông UTC, ví dụ `+25200` cho UTC+7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Now {
    pub unix: Unix,
    pub tz: i64,
}

impl Now {
    pub const fn utc(unix: Unix) -> Self {
        Self { unix, tz: 0 }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub id: String,
    pub name: String,
    pub about: String,
    pub group: String,
    pub icon: String,
    pub interval: u64,
    pub help: String,
    pub key_page: Option<String>,
    pub steps: Vec<SetupStep>,
    pub command: Vec<String>,
    pub requests: Vec<RequestSpec>,
    pub fields: Vec<FieldSpec>,
    pub keeps: Vec<KeepSpec>,
    pub google: Option<GoogleSpec>,
    pub login: Option<Login>,
    bar: BarSpec,
    card: Vec<BlockSpec>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetupStep {
    pub text: String,
    pub link: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Login {
    pub server: String,
    pub scopes: Vec<String>,
    pub field: String,
    #[serde(default)]
    pub resource: String,
}

/// Chỉ rút mã ở đường dẫn đã biết. Không suy đoán từ miền lạ hoặc từ ô khoá.
pub fn clean_input(id: &str, key: &str, raw: &str) -> String {
    let value = raw.trim();
    if matches!(id, "x" | "bluesky") && key == "username" && let Some(name) = value.strip_prefix('@') {
        return name.into();
    }
    if id == "mastodon" && key == "username" && let Some(name) = value.strip_prefix('@') {
        return name.split('@').next().unwrap_or(name).into();
    }
    if (matches!(id, "coin" | "dodo") && key == "currency") || (id == "holidays" && key == "country") {
        return value.to_ascii_uppercase();
    }
    let Some(url) = value.strip_prefix("https://").or_else(|| value.strip_prefix("http://")) else {
        return value.into();
    };
    let (host, path) = url.split_once('/').unwrap_or((url, ""));
    let host = host.strip_prefix("www.").unwrap_or(host);
    let path = path.split(['?', '#']).next().unwrap_or("").trim_end_matches('/');
    let first = |s: &str| s.split('/').next().unwrap_or("").to_owned();
    let part = |prefix| path.strip_prefix(prefix).map(first);
    let found = match (id, key, host) {
        ("supabase", "project", "supabase.com") => part("dashboard/project/"),
        ("supabase", "project", h) => h.strip_suffix(".supabase.co").filter(|s| !s.contains('.')).map(String::from),
        ("youtube", "channel", "youtube.com" | "m.youtube.com") if path.starts_with('@') => Some(first(path)),
        ("leetcode", "username", "leetcode.com") => part("u/"),
        ("x", "username", "x.com" | "twitter.com") if !path.contains('/') &&
            !matches!(path, "home" | "search" | "explore" | "settings" | "notifications" | "messages") => Some(path.into()),
        ("sentry", "org", "sentry.io") => part("organizations/").or_else(|| part("settings/")),
        ("sentry", "org", h) => h.strip_suffix(".sentry.io").filter(|s| !s.contains('.')).map(String::from),
        ("shopify", "shop", h) if h.ends_with(".myshopify.com") => Some(h.into()),
        ("crates-io", "package", "crates.io") => part("crates/"),
        ("pypi", "package", "pypi.org") => part("project/"),
        ("npm", "package", "npmjs.com") => path.strip_prefix("package/").map(|p| p.split("/v/").next().unwrap_or(p).into()),
        ("coin", "coin", "coingecko.com") => path.split_once("/coins/").map(|(_, p)| first(p)),
        ("tv-shows", "shows", "tvmaze.com") => part("shows/").filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())),
        ("mastodon", "username", _) if path.starts_with('@') => Some(first(path).trim_start_matches('@').into()),
        ("mastodon", "host", _) => Some(url.split(['/', '?', '#']).next().unwrap_or("").into()),
        ("search-console", "site", "search.google.com") if path.starts_with("search-console/") || path == "search-console" => {
            url.split_once('?').and_then(|(_, query)| query.split('#').next())
                .and_then(|query| query.split('&').find_map(|p| p.strip_prefix("resource_id=")))
                .and_then(|s| crate::widget::tools::url_decode(s).ok())
                .filter(|s| !s.contains(char::is_whitespace) && !s.contains(char::is_control)
                    && (s.starts_with("sc-domain:") || s.starts_with("https://") || s.starts_with("http://")))
        }
        ("google-analytics", "property", "analytics.google.com") => url.split('/').find_map(|s| {
            let (account, n) = s.split_once('p')?;
            if !account.is_empty() && !account.strip_prefix('a').is_some_and(|a| !a.is_empty() && a.bytes().all(|b| b.is_ascii_digit())) {
                return None;
            }
            (!n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).then(|| n.to_owned())
        }),
        _ => None,
    };
    found.filter(|s| !s.is_empty()).unwrap_or_else(|| value.into())
}

fn fixed_https(url: &str) -> bool {
    url.starts_with("https://") && !url.contains(['{', '}', '#', '\\', '"'])
        && !url.contains(char::is_whitespace) && !url.contains(char::is_control)
        && split_url_parts(url).is_ok_and(|(_, host, _)| is_valid_host_authority(host))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoogleSpec {
    pub key_field: String,
    pub scopes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeepSpec {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HistoryPoint {
    pub date: String,
    pub value: f64,
}

/// Lịch sử số liệu theo ngày của một plugin, lưu thành file JSON ở `%LOCALAPPDATA%\Pilune\plugin-history\<tên>.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct History {
    #[serde(default)]
    pub sig: u64,
    #[serde(default)]
    pub day: BTreeMap<String, Vec<HistoryPoint>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FieldSpec {
    pub key: String,
    pub name: String,
    pub hint: String,
    pub detail: String,
    pub default: String,
    pub secret: bool,
    pub optional: bool,
    pub is_domain: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RequestSpec {
    pub mcp: Option<McpCall>,
    pub name: String,
    pub url: String,
    pub method: String,
    pub headers: BTreeMap<String, String>,
    pub body: Option<String>,
    pub cond: Option<String>,
    pub allow_error: bool,
    pub page_array: Option<String>,
    pub page_more: Option<String>,
    pub page_append: Option<String>,
    /// Tên miền viết sẵn, hoặc tên ô có `la_ten_mien = true`.
    host_rule: HostRule,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum HostRule {
    Fixed { secure: bool, authority: String },
    DomainField { template: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McpCall {
    pub url: String,
    pub tool: String,
    pub args: Map<String, Value>,
    pub rest_fallback: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedRequest {
    pub mcp: Option<McpCall>,
    pub name: String,
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
    pub uses_secret: bool,
    pub no_redirect: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconRef<'a> {
    None,
    Builtin(&'a str),
    File(&'a str),
}

// ---- Định dạng TOML / JSON ----

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct RawSpec {
    name: String,
    description: String,
    group: String,
    icon: String,
    interval: Option<u64>,
    guide: String,
    key_page: Option<String>,
    step: Vec<SetupStep>,
    command: Vec<String>,
    field: Vec<RawField>,
    request: Vec<RawRequest>,
    remember: Vec<RawKeep>,
    google: Option<RawGoogle>,
    login: Option<Login>,
    bar: BarSpec,
    card: Vec<BlockSpec>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct RawGoogle {
    key: String,
    scopes: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct RawKeep {
    name: String,
    value: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct RawField {
    key: String,
    label: String,
    placeholder: String,
    help: String,
    default: String,
    secret: bool,
    optional: bool,
    is_host: bool,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct RawRequest {
    mcp: Option<String>,
    tool: String,
    arguments: Map<String, Value>,
    name: String,
    url: String,
    method: String,
    headers: BTreeMap<String, String>,
    body: Option<String>,
    when: Option<String>,
    allow_error: bool,
    items: Option<String>,
    has_more: Option<String>,
    next: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
struct BarSpec {
    pieces: Vec<BitSpec>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
enum DirectBar {
    List(Vec<BitSpec>),
    Table(BarSpec),
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
struct BitSpec {
    when: Option<String>,
    number: Option<String>,
    text: Option<String>,
    dim: Option<String>,
    icon: Option<String>,
    color: Option<String>,
    progress: Option<ScalarInput>,
    ring: Option<ScalarInput>,
    line: Option<SeriesInput>,
    columns: Option<SeriesInput>,
    dots: Option<StringOrList>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
struct BlockSpec {
    kind: String,
    when: Option<String>,
    // so_lon
    value: Option<String>,
    unit: Option<String>,
    note: Option<String>,
    icon: Option<String>,
    ring: Option<ScalarInput>,
    ring_text: Option<String>,
    bars: Option<ScalarInput>,
    arc: Option<ScalarInput>,
    // ten_phan / nut đơn
    name: Option<String>,
    // ghi_chu
    text: Option<String>,
    // dong (lặp hoặc đơn)
    repeat: Option<String>,
    limit: Option<usize>,
    title: Option<String>,
    subtitle: Option<String>,
    color: Option<String>,
    line: Option<SeriesInput>,
    progress: Option<ScalarInput>,
    progress_below: Option<ScalarInput>,
    link: Option<String>,
    copy: Option<String>,
    dim: Option<BoolOrTemplate>,
    // bieu_do
    points: Option<SeriesInput>,
    columns: bool,
    labels: Option<StringOrList>,
    // o_nhiet
    days: Option<SeriesInput>,
    // nut đơn
    url: Option<String>,
    primary: bool,
    // muc dùng chung cho o_nho, dong tĩnh, nut
    items: Vec<ItemSpec>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
struct ItemSpec {
    when: Option<String>,
    // o_nho
    value: Option<String>,
    label: Option<String>,
    note: Option<String>,
    // dong tĩnh
    title: Option<String>,
    subtitle: Option<String>,
    color: Option<String>,
    icon: Option<String>,
    line: Option<SeriesInput>,
    progress: Option<ScalarInput>,
    progress_below: Option<ScalarInput>,
    link: Option<String>,
    dim: Option<BoolOrTemplate>,
    // nut
    name: Option<String>,
    url: Option<String>,
    copy: Option<String>,
    primary: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
enum ScalarInput {
    Number(f64),
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
enum SeriesInput {
    Path(String),
    Numbers(Vec<f64>),
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
enum StringOrList {
    One(String),
    Many(Vec<String>),
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
enum BoolOrTemplate {
    Flag(bool),
    Text(String),
}

// ---- Tên tiếng Anh cho chữ trong plugin kèm sẵn ----

/// Mỗi dòng một câu: tiếng Việt, dấu tab, tiếng Anh. Câu trong mẫu `{…}` tra từng đoạn chữ ngoài ngoặc.
const ENGLISH: &str = include_str!("plugin-en.tsv");

/// Chép `plugin.toml` với các câu có trong bảng dịch đổi sang tiếng Anh. Câu lạ giữ nguyên.
pub fn to_english(toml: &str) -> Option<String> {
    translate_plugin(toml, ENGLISH, false)
}

fn translate_plugin(toml: &str, labels: &str, dav: bool) -> Option<String> {
    let mut table: std::collections::HashMap<&str, &str> = labels.lines().filter_map(|l| l.split_once('\t')).collect();
    if dav {
        table.extend([
            ("Chép địa chỉ HTTPS của lịch hoặc tài khoản CalDAV.", crate::t!("Chép địa chỉ HTTPS của lịch hoặc tài khoản CalDAV.", "Copy the HTTPS URL of your CalDAV calendar or account.")),
            ("Nhập tên đăng nhập và mật khẩu ứng dụng để đọc sự kiện.", crate::t!("Nhập tên đăng nhập và mật khẩu ứng dụng để đọc sự kiện.", "Enter your username and app password to read events.")),
            ("Dùng địa chỉ của một lịch hoặc tự tìm các lịch trên cùng máy chủ.", crate::t!("Dùng địa chỉ của một lịch hoặc tự tìm các lịch trên cùng máy chủ.", "Use one calendar URL or discover calendars on the same server.")),
            ("Dùng tên đăng nhập của tài khoản lịch.", crate::t!("Dùng tên đăng nhập của tài khoản lịch.", "Use your calendar account login.")),
            ("Tạo mật khẩu ứng dụng trong phần bảo mật của tài khoản.", crate::t!("Tạo mật khẩu ứng dụng trong phần bảo mật của tài khoản.", "Create an app password in your account security settings.")),
            ("Sự kiện trong 7 ngày tới", crate::t!("Sự kiện trong 7 ngày tới", "Events in the next 7 days")),
            ("Địa chỉ CalDAV", crate::t!("Địa chỉ CalDAV", "CalDAV URL")),
            ("Tên đăng nhập CalDAV", crate::t!("Tên đăng nhập CalDAV", "CalDAV username")),
            ("Mật khẩu ứng dụng", crate::t!("Mật khẩu ứng dụng", "App password")),
            ("Lịch", crate::t!("Lịch", "Calendar")),
            ("sự kiện", crate::t!("sự kiện", "events")),
        ]);
    }
    fn walk(item: &mut toml_edit::Value, table: &std::collections::HashMap<&str, &str>) {
        match item {
            toml_edit::Value::String(s) => *item = english_text(s.value(), table).into(),
            toml_edit::Value::Array(a) => a.iter_mut().for_each(|v| walk(v, table)),
            toml_edit::Value::InlineTable(t) => t.iter_mut().for_each(|(_, v)| walk(v, table)),
            _ => {}
        }
    }
    fn table_like(t: &mut toml_edit::Table, table: &std::collections::HashMap<&str, &str>) {
        for (_, item) in t.iter_mut() {
            match item {
                toml_edit::Item::Value(v) => walk(v, table),
                toml_edit::Item::Table(t) => table_like(t, table),
                toml_edit::Item::ArrayOfTables(a) => a.iter_mut().for_each(|t| table_like(t, table)),
                _ => {}
            }
        }
    }
    let mut doc = toml.parse::<toml_edit::DocumentMut>().ok()?;
    table_like(doc.as_table_mut(), &table);
    Some(doc.to_string())
}

fn english_text(s: &str, table: &std::collections::HashMap<&str, &str>) -> String {
    let look = |s: &str| table.get(s).map_or_else(|| s.to_string(), |t| t.to_string());
    // Giữ khoảng trắng hai đầu của đoạn chữ.
    let words = |s: &str| {
        s.split(" · ")
            .map(|part| {
                let core = part.trim();
                if core.is_empty() { part.to_string() } else { part.replacen(core, &look(core), 1) }
            })
            .collect::<Vec<_>>()
            .join(" · ")
    };
    if let Some(t) = table.get(s) {
        return t.to_string();
    }
    let (mut out, mut rest) = (String::new(), s);
    while let Some((before, after)) = rest.split_once('{') {
        let Some((inside, tail)) = after.split_once('}') else { break };
        let filters: Vec<String> = inside
            .split('|')
            .map(|f| {
                if let Some(pairs) = f.strip_prefix("map:") {
                    let pairs: Vec<_> = pairs
                        .split(',')
                        .map(|p| p.split_once('=').map_or_else(|| p.to_string(), |(k, v)| format!("{k}={}", look(v))))
                        .collect();
                    format!("map:{}", pairs.join(","))
                } else if let Some(v) = f.strip_prefix("or:") {
                    format!("or:{}", look(v))
                } else {
                    f.to_string()
                }
            })
            .collect();
        out += &format!("{}{{{}}}", words(before), filters.join("|"));
        rest = tail;
    }
    out + &words(rest)
}

// ---- Phân tích & kiểm tra an toàn ----

pub fn event_source(command: &str) -> bool {
    matches!(command, "pilune:steam" | "pilune:epic" | "pilune:league" | "pilune:cs2" | "pilune:rustcord")
}

impl Spec {
    pub fn parse(id: &str, toml: &str) -> Result<Self, String> {
        let src = toml.strip_prefix('\u{feff}').unwrap_or(toml);
        let translated = match crate::lang::code() {
            "vi" => None,
            _ if id == "caldav" => translate_plugin(src, ENGLISH, true),
            _ => to_english(src),
        };
        let raw: RawSpec = toml_edit::de::from_str(translated.as_deref().unwrap_or(src)).map_err(|_| crate::t!("plugin.toml không hợp lệ", "invalid plugin.toml").to_string())?;
        let name = raw.name.trim().to_string();
        if name.is_empty() {
            return Err(crate::t!("thiếu tên plugin", "missing plugin name").into());
        }
        if raw.command.first().is_some_and(|c| c.starts_with("pilune:"))
            && (raw.command != [format!("pilune:{id}")] || !raw.request.is_empty()
                || raw.google.is_some() || raw.login.is_some() || !raw.remember.is_empty()
                || if id == "caldav" {
                    !raw.field.iter().map(|f| (f.key.as_str(), f.secret)).eq([("server", false), ("user", false), ("password", true)])
                } else { !event_source(&raw.command[0]) || !raw.field.is_empty() })
        {
            return Err(crate::t!("lệnh chạy không hợp lệ", "invalid command").into());
        }
        if raw.request.is_empty() && raw.command.is_empty() {
            return Err(crate::t!("thiếu nguồn dữ liệu (request hoặc command)", "missing source (request or command)").into());
        }
        if !raw.request.is_empty() && !raw.command.is_empty() {
            return Err(crate::t!("chỉ chọn một trong hai: request hoặc command", "choose either request or command").into());
        }
        if !raw.command.is_empty() && raw.command[0].trim().is_empty() {
            return Err(crate::t!("lệnh chạy không hợp lệ", "invalid command").into());
        }

        let mut fields = Vec::with_capacity(raw.field.len());
        let mut seen_keys = BTreeSet::new();
        let mut secret_keys = BTreeSet::new();
        let mut domain_keys = BTreeSet::new();
        for f in raw.field {
            let key = f.key.trim().to_string();
            if key.is_empty() || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
                return Err(crate::t!("tên ô cấu hình không hợp lệ", "invalid setting name").into());
            }
            if !seen_keys.insert(key.clone()) {
                return Err(crate::t!("trùng tên ô cấu hình", "duplicate setting name").into());
            }
            if f.secret && f.is_host {
                return Err(crate::t!("ô bí mật không được làm tên miền", "a secret cannot be a domain").into());
            }
            if f.secret {
                secret_keys.insert(key.clone());
            }
            if f.is_host {
                domain_keys.insert(key.clone());
            }
            fields.push(FieldSpec {
                name: if f.label.trim().is_empty() { key.clone() } else { f.label.trim().to_string() },
                key,
                hint: f.placeholder,
                detail: f.help,
                default: f.default,
                secret: f.secret,
                optional: f.optional,
                is_domain: f.is_host,
            });
        }

        // Ô bí mật và {google.token} chỉ được xuất hiện trong headers, body và url của [[request]].
        for arg in &raw.command {
            if uses_any_secret(arg, &secret_keys) {
                return Err(crate::t!("ô bí mật không được đặt trong lệnh", "secrets cannot appear in commands").into());
            }
        }
        if bar_uses_secret(&raw.bar, &secret_keys) || blocks_use_secret(&raw.card, &secret_keys) {
            return Err(crate::t!("ô bí mật chỉ dùng được trong headers, body và url", "use secrets only in headers, body and url").into());
        }

        let login = raw.login;
        if let Some(l) = &login
            && (!raw.command.is_empty() || raw.google.is_some() || !secret_keys.contains(&l.field)
                || !fixed_https(&l.server) || l.server.contains('?')
                || (!l.resource.is_empty() && !fixed_https(&l.resource))
                || l.scopes.iter().any(|s| s.is_empty() || s.contains(char::is_whitespace) || s.contains(char::is_control)))
        {
            return Err(crate::t!("đăng nhập cần ô bí mật và máy chủ HTTPS cố định", "sign-in needs a secret and a fixed HTTPS host").into());
        }
        let google = match raw.google {
            Some(g) => {
                if !raw.command.is_empty() {
                    return Err(crate::t!("đăng nhập Google chỉ dùng với request", "Google sign-in requires request").into());
                }
                let key_field = g.key.trim().to_string();
                if key_field.is_empty() || !secret_keys.contains(&key_field) {
                    return Err(crate::t!("ô khoá Google phải là một ô secret = true", "Google key needs secret = true").into());
                }
                let scopes: Vec<String> = g
                    .scopes
                    .into_iter()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                if scopes.is_empty()
                    || scopes.iter().any(|s| s.chars().any(|c| c.is_whitespace() || c.is_control()))
                {
                    return Err(crate::t!("quyền Google không hợp lệ", "invalid Google scope").into());
                }
                Some(GoogleSpec { key_field, scopes })
            }
            None => None,
        };

        let mut keeps = Vec::with_capacity(raw.remember.len());
        let mut seen_keeps = BTreeSet::new();
        for k in raw.remember {
            let kname = k.name.trim().to_string();
            if kname.is_empty() || !kname.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
                return Err(crate::t!("tên mục nhớ không hợp lệ", "invalid stored field name").into());
            }
            if !seen_keeps.insert(kname.clone()) {
                return Err(crate::t!("trùng tên mục nhớ", "duplicate stored field").into());
            }
            let val = k.value.trim().to_string();
            if val.is_empty() {
                return Err(crate::t!("mục nhớ thiếu value", "missing value").into());
            }
            if uses_any_secret(&val, &secret_keys) || expr_uses_secret(&val, &secret_keys) {
                return Err(crate::t!("ô bí mật không được đặt trong remember", "secrets are not allowed in remember").into());
            }
            keeps.push(KeepSpec { name: kname, value: val });
        }

        let mut requests = Vec::with_capacity(raw.request.len());
        let mut seen_req = BTreeSet::new();
        for mut r in raw.request {
            let mcp = if let Some(url) = r.mcp {
                // Chỉ các cặp máy chủ và công cụ đã kiểm tra có quyền đọc.
                if url != "https://datafa.st/api/mcp"
                    || !matches!(r.tool.as_str(), "datafast_analytics_overview" | "datafast_analytics_timeseries" | "datafast_websites_list")
                    || r.items.is_some() || google.is_some()
                {
                    return Err(crate::t!("công cụ MCP chưa được phép đọc", "MCP tool not allowed to read").into());
                }
                let rest_fallback = !r.url.is_empty();
                if rest_fallback {
                    if !r.url.starts_with("https://datafa.st/") {
                        return Err(crate::t!("địa chỉ dự phòng MCP phải cùng máy chủ", "MCP fallback must use the same host").into());
                    }
                } else {
                    r.url = url.clone();
                }
                if let Some(l) = &login {
                    r.headers.insert("Authorization".into(), format!("Bearer {{field.{}}}", l.field));
                }
                Some(McpCall { url, tool: r.tool, args: r.arguments, rest_fallback })
            } else {
                None
            };
            let rname = r.name.trim().to_string();
            // Hai bước trùng tên thì mỗi lần chỉ được chạy một, nên cả hai phải có điều kiện.
            if rname.is_empty() || (!seen_req.insert(rname.clone()) && r.when.is_none()) {
                return Err(crate::t!("tên bước hỏi mạng không hợp lệ", "invalid request step name").into());
            }
            let host_rule = validate_url_template(&r.url, &domain_keys, &secret_keys)?;
            if login.is_some() && !matches!(&host_rule, HostRule::Fixed { secure: true, .. }) {
                return Err(crate::t!("chỉ gửi token đăng nhập tới địa chỉ HTTPS cố định", "only send login tokens to a fixed HTTPS URL").into());
            }
            if google.is_some() && !matches!(&host_rule, HostRule::Fixed { secure: true, authority }
                if authority.eq_ignore_ascii_case("searchconsole.googleapis.com")
                    || authority.eq_ignore_ascii_case("analyticsdata.googleapis.com"))
            {
                return Err(crate::t!("chỉ gửi token Google tới Search Console hoặc Analytics", "only send Google tokens to Search Console or Analytics").into());
            }
            let method = if r.method.trim().is_empty() {
                "GET".to_string()
            } else {
                let m = r.method.trim().to_ascii_uppercase();
                if !matches!(m.as_str(), "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD") {
                    return Err(crate::t!("phương thức HTTP không hỗ trợ", "unsupported HTTP method").into());
                }
                m
            };
            for k in r.headers.keys() {
                if !is_valid_header_name(k) {
                    return Err(crate::t!("tên tiêu đề HTTP không hợp lệ", "invalid HTTP header name").into());
                }
            }
            requests.push(RequestSpec {
                mcp,
                name: rname,
                url: r.url,
                method,
                headers: r.headers,
                body: r.body,
                cond: r.when.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
                allow_error: r.allow_error,
                page_array: r.items.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
                page_more: r.has_more.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
                page_append: r.next.filter(|s| !s.is_empty()),
                host_rule,
            });
        }

        for step in &raw.step {
            if step.text.trim().is_empty() || step.link.as_deref().is_some_and(|s| !fixed_https(s)) {
                return Err(crate::t!("Bước hướng dẫn cần chữ và chỉ dùng liên kết HTTPS cố định", "Steps require text and fixed HTTPS links only").into());
            }
        }
        if raw.key_page.as_deref().is_some_and(|url| !fixed_https(url)) {
            return Err(crate::t!("trang lấy khoá phải là HTTPS cố định", "key page must use a fixed HTTPS URL").into());
        }
        let help = if is_safe_action_url(raw.guide.trim()) {
            raw.guide.trim().to_string()
        } else {
            String::new()
        };

        Ok(Self {
            id: id.to_string(),
            name,
            about: raw.description.trim().to_string(),
            group: raw.group.trim().to_string(),
            icon: raw.icon.trim().to_string(),
            interval: raw.interval.unwrap_or(DEFAULT_INTERVAL).max(MIN_INTERVAL),
            help,
            key_page: raw.key_page,
            steps: raw.step,
            command: raw.command,
            requests,
            fields,
            keeps,
            google,
            login,
            bar: raw.bar,
            card: raw.card,
        })
    }

    pub fn icon_ref(&self) -> IconRef<'_> {
        let s = self.icon.trim();
        if s.is_empty() {
            IconRef::None
        } else if s.to_ascii_lowercase().ends_with(".png") {
            IconRef::File(s)
        } else {
            IconRef::Builtin(s)
        }
    }

    pub fn hosts(&self, cfg: &BTreeMap<String, String>) -> Vec<String> {
        let vals = self.public_field_values(cfg);
        let mut out = Vec::new();
        for req in &self.requests {
            let host = match &req.host_rule {
                HostRule::Fixed { authority, .. } => authority.clone(),
                HostRule::DomainField { template } => {
                    let expanded = expand_domain_template(template, &vals);
                    if expanded.is_empty() { template.clone() } else { expanded }
                }
            };
            if !host.is_empty() && !out.iter().any(|h: &String| h.eq_ignore_ascii_case(&host)) {
                out.push(host);
            }
        }
        if let Some(l) = &self.login
            && let Ok((_, host, _)) = split_url_parts(&l.server)
            && !out.iter().any(|h| h.eq_ignore_ascii_case(host))
        {
            out.push(host.to_owned());
        }
        if self.google.is_some() && !out.iter().any(|h| h.eq_ignore_ascii_case("oauth2.googleapis.com")) {
            out.push("oauth2.googleapis.com".into());
        }
        out
    }

    pub fn native(&self) -> Option<&str> {
        self.command.first()?.strip_prefix("pilune:")
    }

    pub fn command_display(&self) -> String {
        self.command.join(" ")
    }

    /// Trả về danh sách ô để hiện trong Cài đặt và cờ `needs_setup` (còn ô bắt buộc bị trống).
    pub fn effective_fields(
        &self,
        cfg: &BTreeMap<String, String>,
        secrets: &BTreeMap<String, String>,
    ) -> (Vec<PluginField>, bool) {
        let mut out = Vec::with_capacity(self.fields.len());
        let mut needs_setup = false;
        for f in &self.fields {
            if f.secret {
                let present = secrets.get(&f.key).is_some_and(|v| !v.is_empty());
                if !f.optional && !present {
                    needs_setup = true;
                }
                out.push(PluginField {
                    key: f.key.clone(),
                    name: f.name.clone(),
                    hint: f.hint.clone(),
                    detail: f.detail.clone(),
                    secret: true,
                    value: if present { SECRET_MASK.into() } else { String::new() },
                });
            } else {
                let raw = cfg.get(&f.key).map(String::as_str).unwrap_or("");
                let effective = if raw.is_empty() { f.default.as_str() } else { raw };
                if !f.optional && effective.is_empty() {
                    needs_setup = true;
                }
                out.push(PluginField {
                    key: f.key.clone(),
                    name: f.name.clone(),
                    hint: f.hint.clone(),
                    detail: f.detail.clone(),
                    secret: false,
                    value: effective.to_string(),
                });
            }
        }
        (out, needs_setup)
    }

    pub fn env_vars(
        &self,
        cfg: &BTreeMap<String, String>,
        secrets: &BTreeMap<String, String>,
    ) -> Vec<(String, String)> {
        let mut out = Vec::with_capacity(self.fields.len());
        for f in &self.fields {
            if self.google.as_ref().is_some_and(|g| g.key_field == f.key) {
                continue;
            }
            let val = if f.secret {
                secrets.get(&f.key).cloned().unwrap_or_default()
            } else {
                let raw = cfg.get(&f.key).map(String::as_str).unwrap_or("");
                if raw.is_empty() { f.default.clone() } else { raw.to_string() }
            };
            let env_name = format!(
                "PILUNE_{}",
                f.key
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' })
                    .collect::<String>()
            );
            out.push((env_name, val));
        }
        out
    }

    pub fn page_array(&self, index: usize) -> Option<&str> {
        let r = self.requests.get(index)?;
        if r.page_more.is_some() { r.page_array.as_deref() } else { None }
    }

    fn request_root(
        &self,
        prev: &Map<String, Value>,
        cfg: &BTreeMap<String, String>,
        secrets: &BTreeMap<String, String>,
        google_token: Option<&str>,
        now: Now,
    ) -> Map<String, Value> {
        let mut all_fields = Map::new();
        for f in &self.fields {
            if self.google.as_ref().is_some_and(|g| g.key_field == f.key) {
                continue;
            }
            let val = if f.secret {
                secrets.get(&f.key).cloned().unwrap_or_default()
            } else {
                let raw = cfg.get(&f.key).map(String::as_str).unwrap_or("");
                if raw.is_empty() { f.default.clone() } else { raw.to_string() }
            };
            all_fields.insert(f.key.clone(), Value::String(val));
        }
        let mut root_map = prev.clone();
        root_map.remove("google");
        if let Some(tok) = google_token {
            let mut g = Map::new();
            g.insert("token".into(), Value::String(tok.to_string()));
            root_map.insert("google".into(), Value::Object(g));
        }
        if self.id == "lastfm" {
            let midnight = now.unix - (now.unix + now.tz).rem_euclid(86400);
            root_map.insert("midnight".into(), midnight.into());
        }
        if self.id == "holidays" {
            let year = time::date_of((now.unix + now.tz).div_euclid(86400)).0;
            root_map.insert("year".into(), year.into());
            root_map.insert("next_year".into(), (year + 1).into());
        }
        if self.id == "chess" && let Some(url) = prev.get("archive")
            .and_then(|a| a["archives"].as_array()).and_then(|a| a.last()).and_then(Value::as_str)
            && let Some((year, month)) = url.rsplit_once('/')
        {
            root_map.insert("year".into(), year.rsplit('/').next().unwrap_or("").into());
            root_map.insert("month".into(), month.into());
        }
        if self.id == "football" {
            let choice = all_fields["team"].as_str().unwrap_or_default();
            let kind = if choice.bytes().all(|b| b.is_ascii_digit()) { "teams" } else { "competitions" };
            root_map.insert("kind".into(), kind.into());
            let day = now.unix.div_euclid(86400);
            for (key, delta) in [("from", -1), ("until", 15)] {
                let (y, m, d) = time::date_of(day + delta);
                root_map.insert(key.into(), format!("{y}-{m:02}-{d:02}").into());
            }
        }
        if self.id == "tv-shows" {
            for (i, raw) in all_fields["shows"].as_str().unwrap_or_default()
                .split(',').map(str::trim).filter(|s| !s.is_empty()).take(5).enumerate()
            {
                let item = clean_input("tv-shows", "shows", raw);
                let key = if !item.is_empty() && item.bytes().all(|b| b.is_ascii_digit()) {
                    format!("s{i}_id")
                } else {
                    format!("s{i}_q")
                };
                root_map.insert(key, item.into());
            }
        }
        if self.id == "on-this-day" {
            let (_, m, d) = time::date_of((now.unix + now.tz).div_euclid(86400));
            root_map.insert("wiki_lang".into(), everyday::wiki_lang(crate::lang::code()).into());
            root_map.insert("month".into(), format!("{m:02}").into());
            root_map.insert("day".into(), format!("{d:02}").into());
        }
        if self.id == "earthquakes" {
            let raw = all_fields["min"].as_str().unwrap_or("4.5").trim().replace(',', ".");
            let mag = raw.parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(4.5).clamp(0.0, 10.0);
            root_map.insert("min_mag".into(), format!("{mag:.1}").into());
        }
        root_map.insert("field".into(), Value::Object(all_fields));
        root_map.insert("now".into(), Value::from(now.unix));
        root_map
    }

    pub fn prepare_request(
        &self,
        index: usize,
        prev: &Map<String, Value>,
        cfg: &BTreeMap<String, String>,
        secrets: &BTreeMap<String, String>,
        now: Now,
    ) -> Result<Option<PreparedRequest>, String> {
        self.prepare_request_with_google(index, prev, cfg, secrets, None, now)
    }

    pub fn prepare_request_with_google(
        &self,
        index: usize,
        prev: &Map<String, Value>,
        cfg: &BTreeMap<String, String>,
        secrets: &BTreeMap<String, String>,
        google_token: Option<&str>,
        now: Now,
    ) -> Result<Option<PreparedRequest>, String> {
        let req = self.requests.get(index).ok_or_else(|| crate::t!("bước hỏi mạng không tồn tại", "unknown request step").to_string())?;
        let root = Value::Object(self.request_root(prev, cfg, secrets, google_token, now));
        if let Some(cond) = &req.cond
            && render_template(cond, &root, None, now).trim().is_empty()
        {
            return Ok(None);
        }
        self.build_prepared(req, &root, None, now).map(Some)
    }

    /// Tạo yêu cầu cho trang kế tiếp (`page_num` từ 2 tới [`MAX_PAGES`]). Trả `Ok(None)` khi đã hết trang.
    #[allow(clippy::too_many_arguments)]
    pub fn next_page_request(
        &self,
        index: usize,
        page_num: usize,
        current_page: &Value,
        prev: &Map<String, Value>,
        cfg: &BTreeMap<String, String>,
        secrets: &BTreeMap<String, String>,
        now: Now,
    ) -> Result<Option<PreparedRequest>, String> {
        self.next_page_request_with_google(index, page_num, current_page, prev, cfg, secrets, None, now)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn next_page_request_with_google(
        &self,
        index: usize,
        page_num: usize,
        current_page: &Value,
        prev: &Map<String, Value>,
        cfg: &BTreeMap<String, String>,
        secrets: &BTreeMap<String, String>,
        google_token: Option<&str>,
        now: Now,
    ) -> Result<Option<PreparedRequest>, String> {
        if !(2..=MAX_PAGES).contains(&page_num) {
            return Ok(None);
        }
        let req = self.requests.get(index).ok_or_else(|| crate::t!("bước hỏi mạng không tồn tại", "unknown request step").to_string())?;
        let Some(more_tpl) = &req.page_more else {
            return Ok(None);
        };
        let mut root_map = self.request_root(prev, cfg, secrets, google_token, now);
        root_map.insert("page".into(), current_page.clone());
        root_map.insert("page_number".into(), Value::from(page_num as u64));
        let root = Value::Object(root_map);

        let more = render_template(more_tpl, &root, None, now);
        let trimmed = more.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("false") || trimmed == "0" {
            return Ok(None);
        }
        let append = match &req.page_append {
            Some(tpl) => {
                let s = render_url_tail(tpl, &root, now);
                if s.is_empty() {
                    return Ok(None);
                }
                Some(s)
            }
            None => None,
        };
        self.build_prepared(req, &root, append.as_deref(), now).map(Some)
    }

    fn build_prepared(
        &self,
        req: &RequestSpec,
        root: &Value,
        append: Option<&str>,
        now: Now,
    ) -> Result<PreparedRequest, String> {
        let secret_keys: BTreeSet<String> = self.fields.iter().filter(|f| f.secret).map(|f| f.key.clone()).collect();
        let mut uses_secret = uses_any_secret(&req.url, &secret_keys)
            || req.page_append.as_deref().is_some_and(|s| uses_any_secret(s, &secret_keys));
        for v in req.headers.values() {
            if uses_any_secret(v, &secret_keys) {
                uses_secret = true;
            }
        }
        if let Some(b) = &req.body
            && uses_any_secret(b, &secret_keys)
        {
            uses_secret = true;
        }

        let url = match self.id.as_str() {
            "home-assistant" => everyday::local_server_url(root["field"]["host"].as_str().unwrap_or_default(), "/api/states")?,
            "adguard-home" => {
                let path = if req.name == "status" { "/control/status" } else { "/control/stats" };
                everyday::local_server_url(root["field"]["host"].as_str().unwrap_or_default(), path)?
            }
            _ => expand_request_url(req, root, append, now)?,
        };

        let mut headers = Vec::with_capacity(req.headers.len());
        for (k, v) in &req.headers {
            let expanded = render_template(v, root, None, now);
            if expanded.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0) {
                return Err(crate::t!("tiêu đề HTTP chứa ký tự không hợp lệ", "invalid HTTP header character").into());
            }
            headers.push((k.clone(), expanded));
        }
        let body = req.body.as_ref().map(|b| render_with(b, root, None, now, |_, v| json_inner(&v)));

        fn expand(v: &mut Value, root: &Value, now: Now) {
            match v {
                Value::String(s) => *s = render_template(s, root, None, now),
                Value::Array(a) => a.iter_mut().for_each(|x| expand(x, root, now)),
                Value::Object(m) => m.values_mut().for_each(|x| expand(x, root, now)),
                _ => {}
            }
        }
        let mut mcp = req.mcp.clone();
        if let Some(call) = &mut mcp {
            for v in call.args.values_mut() {
                expand(v, root, now);
            }
            call.args.retain(|_, value| value.as_str() != Some(""));
        }
        Ok(PreparedRequest {
            mcp,
            name: req.name.clone(),
            method: req.method.clone(),
            url,
            headers,
            body,
            uses_secret,
            no_redirect: matches!(self.id.as_str(), "home-assistant" | "adguard-home"),
        })
    }

    pub fn render(&self, data: &Map<String, Value>, cfg: &BTreeMap<String, String>, now: Now) -> Face {
        // Không bao giờ đưa ô bí mật hoặc token Google vào ngữ cảnh dựng giao diện.
        let mut root_map = data.clone();
        root_map.remove("google");
        let pub_fields = self
            .public_field_values(cfg)
            .into_iter()
            .map(|(k, v)| (k, Value::String(v)))
            .collect();
        root_map.insert("field".into(), Value::Object(pub_fields));
        root_map.insert("now".into(), Value::from(now.unix));
        everyday::prepare(&self.id, &mut root_map, now);
        let root = Value::Object(root_map);

        let cmd_obj = data.get("command").and_then(Value::as_object);
        let direct_bar = cmd_obj
            .and_then(|m| m.get("bar"))
            .and_then(|v| serde_json::from_value::<DirectBar>(v.clone()).ok())
            .map(|d| match d {
                DirectBar::List(pieces) => BarSpec { pieces },
                DirectBar::Table(b) => b,
            });
        let direct_card = cmd_obj
            .and_then(|m| m.get("card"))
            .and_then(|v| serde_json::from_value::<Vec<BlockSpec>>(v.clone()).ok());

        let chip = match &direct_bar {
            Some(bar) => render_bar(bar, &root, now, false),
            None => render_bar(&self.bar, &root, now, true),
        };
        let mut card = match &direct_card {
            Some(blocks) => render_blocks(blocks, &root, now, false),
            None => render_blocks(&self.card, &root, now, true),
        };
        everyday::actions(&self.id, &root, &mut card);
        Face { chip, card }
    }

    /// Tiện cho kiểm thử dựng ảnh: nhận trực tiếp cặp `(tên bước, chuỗi JSON)`.
    pub fn render_json(&self, entries: &[(&str, &str)], cfg: &BTreeMap<String, String>, now: Now) -> Result<Face, String> {
        let mut data = Map::new();
        for &(name, json_src) in entries {
            let val: Value = serde_json::from_str(json_src).map_err(|_| crate::t!("JSON không hợp lệ", "invalid JSON").to_string())?;
            data.insert(name.to_string(), val);
        }
        Ok(self.render(&data, cfg, now))
    }

    fn public_field_values(&self, cfg: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for f in &self.fields {
            if f.secret {
                continue;
            }
            let raw = cfg.get(&f.key).map(String::as_str).unwrap_or("");
            let val = if raw.is_empty() { f.default.clone() } else { raw.to_string() };
            out.insert(f.key.clone(), val);
        }
        out
    }
}

impl History {
    /// Ghi lại số hôm nay cho từng mục `[[remember]]`. Đổi `sig` (đổi tài khoản/ô nhập) thì bỏ lịch sử cũ.
    /// Trả về `true` nếu có thay đổi cần lưu xuống đĩa.
    pub fn record(
        &mut self,
        spec: &Spec,
        data: &Map<String, Value>,
        cfg: &BTreeMap<String, String>,
        sig: u64,
        now: Now,
    ) -> bool {
        if spec.keeps.is_empty() {
            return false;
        }
        let mut changed = false;
        if self.sig != sig {
            self.day.clear();
            self.sig = sig;
            changed = true;
        }
        let valid_names: BTreeSet<&str> = spec.keeps.iter().map(|k| k.name.as_str()).collect();
        let before_keys = self.day.len();
        self.day.retain(|k, _| valid_names.contains(k.as_str()));
        if self.day.len() != before_keys {
            changed = true;
        }

        let mut root_map = data.clone();
        root_map.remove("google");
        let pub_fields = spec
            .public_field_values(cfg)
            .into_iter()
            .map(|(k, v)| (k, Value::String(v)))
            .collect();
        root_map.insert("field".into(), Value::Object(pub_fields));
        root_map.insert("now".into(), Value::from(now.unix));
        let root = Value::Object(root_map);

        let today_day = (now.unix + now.tz).div_euclid(86_400);
        let (y, m, d) = time::date_of(today_day);
        let today = format!("{y:04}-{m:02}-{d:02}");
        let min_day = today_day - (MAX_HISTORY_DAYS as i64 - 1);

        for k in &spec.keeps {
            let val = as_f64(&eval_pipeline(strip_braces(&k.value), &root, None, now)).or_else(|| {
                render_template(&k.value, &root, None, now)
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
            });
            let Some(val) = val else { continue };
            let list = self.day.entry(k.name.clone()).or_default();
            if let Some(existing) = list.iter_mut().find(|p| p.date == today) {
                if (existing.value - val).abs() > f64::EPSILON {
                    existing.value = val;
                    changed = true;
                }
            } else {
                list.push(HistoryPoint { date: today.clone(), value: val });
                list.sort_by(|a, b| a.date.cmp(&b.date));
                changed = true;
            }
            let before = list.len();
            list.retain(|p| {
                parse_iso_date_prefix(&p.date)
                    .is_some_and(|(py, pm, pd)| time::day_number(py, pm, pd) >= min_day)
            });
            if list.len() > MAX_HISTORY_DAYS {
                let extra = list.len() - MAX_HISTORY_DAYS;
                list.drain(..extra);
            }
            if list.len() != before {
                changed = true;
            }
        }
        changed
    }

    /// Đổi sang giá trị JSON để đưa vào mẫu tại `nho.<tên>` (mảng `{ngay, so}` cũ trước).
    pub fn to_value(&self) -> Value {
        let mut out = Map::new();
        for (name, points) in &self.day {
            let arr = points
                .iter()
                .map(|p| {
                    let mut obj = Map::new();
                    obj.insert("date".into(), Value::String(p.date.clone()));
                    obj.insert("value".into(), number_value(p.value));
                    Value::Object(obj)
                })
                .collect();
            out.insert(name.clone(), Value::Array(arr));
        }
        Value::Object(out)
    }
}

/// Nối mảng ở đường dẫn `array_path` (vd `"data"` hoặc `"a.b"`) từ `next_page` vào `merged`. Trả về số phần tử đã nối.
pub fn merge_page(merged: &mut Value, next_page: &Value, array_path: &str) -> usize {
    let items = match eval_path(array_path, next_page, None) {
        Value::Array(arr) if !arr.is_empty() => arr,
        _ => return 0,
    };
    let mut target = merged;
    for key in array_path.split('.').map(str::trim).filter(|k| !k.is_empty()) {
        let Some(next) = target.as_object_mut().and_then(|m| m.get_mut(key)) else {
            return 0;
        };
        target = next;
    }
    let Some(dst) = target.as_array_mut() else {
        return 0;
    };
    let count = items.len();
    dst.extend(items);
    count
}

// ---- Kiểm tra an toàn URL, đường dẫn icon, lỗi và giãn cách ----

fn split_url_parts(url: &str) -> Result<(&str, &str, &str), String> {
    if url.is_empty() || url.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return Err(crate::t!("địa chỉ không hợp lệ", "invalid URL").into());
    }
    let (scheme, rest) = url.split_once("://").ok_or_else(|| crate::t!("địa chỉ thiếu giao thức", "missing URL scheme").to_string())?;
    let (authority, tail) = match rest.find(['/', '?', '#']) {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    if authority.is_empty() || authority.contains('@') || authority.contains('\\') {
        return Err(crate::t!("tên miền không hợp lệ", "invalid domain").into());
    }
    Ok((scheme, authority, tail))
}

fn validate_url_template(
    url: &str,
    domain_keys: &BTreeSet<String>,
    secret_keys: &BTreeSet<String>,
) -> Result<HostRule, String> {
    let (scheme, authority, _tail) = split_url_parts(url)?;
    if scheme.contains('{') || scheme.contains('}') {
        return Err(crate::t!("giao thức phải viết sẵn", "use a fixed scheme").into());
    }
    if scheme.eq_ignore_ascii_case("http") {
        if authority.contains('{') || authority.contains('}') || !is_localhost_authority(authority) {
            return Err(crate::t!("chỉ cho phép https hoặc http://localhost", "only HTTPS or http://localhost allowed").into());
        }
        return Ok(HostRule::Fixed { secure: false, authority: authority.to_string() });
    }
    if !scheme.eq_ignore_ascii_case("https") {
        return Err(crate::t!("chỉ cho phép https hoặc http://localhost", "only HTTPS or http://localhost allowed").into());
    }
    if !authority.contains('{') && !authority.contains('}') {
        if !is_valid_host_authority(authority) {
            return Err(crate::t!("tên miền không hợp lệ", "invalid domain").into());
        }
        return Ok(HostRule::Fixed { secure: true, authority: authority.to_string() });
    }
    let mut found = false;
    let bytes = authority.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'{' {
            let Some(rel_end) = authority[i + 1..].find('}') else {
                return Err(crate::t!("tên miền có ngoặc không khớp", "unmatched domain braces").into());
            };
            let expr = &authority[i + 1..i + 1 + rel_end];
            let Some(key) = expr.strip_prefix("field.") else {
                return Err(crate::t!("tên miền phải viết sẵn hoặc lấy từ ô is_host", "use a fixed domain or a is_host field").into());
            };
            if secret_keys.contains(key) || !domain_keys.contains(key) {
                return Err(crate::t!("tên miền phải viết sẵn hoặc lấy từ ô is_host", "use a fixed domain or a is_host field").into());
            }
            found = true;
            i += rel_end + 2;
        } else if bytes[i] == b'}' {
            return Err(crate::t!("tên miền có ngoặc không khớp", "unmatched domain braces").into());
        } else {
            i += 1;
        }
    }
    if !found {
        return Err(crate::t!("tên miền không hợp lệ", "invalid domain").into());
    }
    Ok(HostRule::DomainField { template: authority.to_string() })
}

fn expand_domain_template(template: &str, values: &BTreeMap<String, String>) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            return String::new();
        };
        let expr = &after[..close];
        let Some(key) = expr.strip_prefix("field.") else {
            return String::new();
        };
        let Some(v) = values.get(key).filter(|v| !v.is_empty()) else {
            return String::new();
        };
        out.push_str(v.trim());
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    out
}

fn expand_request_url(req: &RequestSpec, root: &Value, append: Option<&str>, now: Now) -> Result<String, String> {
    let (scheme, _raw_auth, tail) = split_url_parts(&req.url)?;
    let (secure, authority) = match &req.host_rule {
        HostRule::Fixed { secure, authority } => (*secure, authority.clone()),
        HostRule::DomainField { template } => {
            let expanded = render_template(template, root, None, now).trim().to_string();
            if !is_valid_host_authority(&expanded) {
                return Err(crate::t!("tên miền cấu hình không hợp lệ", "invalid configured domain").into());
            }
            (true, expanded)
        }
    };
    let mut expanded_tail = render_url_tail(tail, root, now);
    if let Some(extra) = append {
        expanded_tail.push_str(extra);
    }
    if !expanded_tail.is_empty() && !expanded_tail.starts_with(['/', '?', '#']) {
        return Err(crate::t!("đường dẫn không hợp lệ", "invalid path").into());
    }
    let full = format!("{}://{authority}{expanded_tail}", if secure { "https" } else { scheme });
    // Kiểm tra lại địa chỉ sau khi thay mẫu và nối phân trang: tên miền không được thay đổi.
    let (final_scheme, final_auth, _) = split_url_parts(&full)?;
    let scheme_ok = if secure {
        final_scheme.eq_ignore_ascii_case("https")
    } else {
        final_scheme.eq_ignore_ascii_case("http") && is_localhost_authority(final_auth)
    };
    if !scheme_ok || !final_auth.eq_ignore_ascii_case(&authority) {
        return Err(crate::t!("địa chỉ sau khi điền ô không khớp tên miền", "resolved URL does not match domain").into());
    }
    Ok(full)
}

fn render_url_tail(tail: &str, root: &Value, now: Now) -> String {
    render_with(tail, root, None, now, |expr, val| {
        if expr.rsplit('|').next().is_some_and(|f| f.trim() == "url") {
            val
        } else {
            percent_encode_url_part(&val)
        }
    })
}

/// Mã hoá nghiêm ngặt toàn bộ ký tự ngoài nhóm không dành riêng của RFC 3986 (dùng cho một đoạn đường dẫn hay tham số).
fn percent_encode_strict(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Chữ đặt giữa hai dấu nháy của một chuỗi JSON.
fn json_inner(s: &str) -> String {
    let quoted = Value::from(s).to_string();
    quoted[1..quoted.len() - 1].to_string()
}

/// Mã hoá giá trị điền vào phần sau tên miền, để `&`, `=`, `+` trong ô không thành tham số mới.
fn percent_encode_url_part(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        let keep = b.is_ascii_alphanumeric()
            || matches!(
                b,
                b'-' | b'.' | b'_' | b'~' | b'/' | b'@' | b':' | b',' | b'!' | b'$' | b'\'' | b'(' | b')' | b'*'
            );
        if keep {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn is_localhost_authority(auth: &str) -> bool {
    if auth.eq_ignore_ascii_case("localhost") {
        return true;
    }
    auth.split_once(':')
        .is_some_and(|(h, p)| h.eq_ignore_ascii_case("localhost") && is_valid_port(p))
}

fn is_valid_host_authority(auth: &str) -> bool {
    if auth.is_empty() || auth.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return false;
    }
    if auth.contains(['/', '?', '#', '@', '\\']) {
        return false;
    }
    let (host, port) = if auth.starts_with('[') {
        let Some(end) = auth.find(']') else { return false };
        let h = &auth[1..end];
        let rest = &auth[end + 1..];
        let p = match rest {
            "" => None,
            r => {
                let Some(p) = r.strip_prefix(':') else { return false };
                Some(p)
            }
        };
        if h.is_empty() || !h.bytes().all(|b| b.is_ascii_hexdigit() || b == b':' || b == b'.') {
            return false;
        }
        (h, p)
    } else if let Some((h, p)) = auth.split_once(':') {
        (h, Some(p))
    } else {
        (auth, None)
    };
    if let Some(p) = port
        && !is_valid_port(p)
    {
        return false;
    }
    !host.is_empty()
        && !host.starts_with('.')
        && !host.ends_with('.')
        && !host.contains("..")
        && host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.' || b == b':')
}

fn is_valid_port(p: &str) -> bool {
    !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok_and(|n| n > 0)
}

fn is_valid_header_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'!'))
}

pub fn is_safe_action_url(url: &str) -> bool {
    if url.is_empty() || url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    if !(scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")) {
        return false;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    is_valid_host_authority(authority)
}

pub fn is_safe_icon_path(rel: &str) -> bool {
    if rel.is_empty() || !rel.to_ascii_lowercase().ends_with(".png") {
        return false;
    }
    if rel.starts_with(['/', '\\']) || rel.contains(':') || rel.contains('\0') {
        return false;
    }
    rel.split(['/', '\\']).all(|part| !part.is_empty() && part != "." && part != "..")
}

/// Bỏ mọi giá trị bí mật và địa chỉ web đầy đủ trước khi đưa lỗi ra giao diện hoặc nhật ký.
pub fn sanitize_error(reason: &str, secrets: &[&str]) -> String {
    let mut out = reason.replace(['\r', '\n'], " ");
    for secret in secrets {
        if secret.len() >= 3 {
            out = out.replace(secret, crate::t!("[đã ẩn]", "[hidden]"));
        }
    }
    while let Some(pos) = find_url_start(&out) {
        let end = out[pos..]
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ')' | ']' | '>'))
            .map_or(out.len(), |i| pos + i);
        out.replace_range(pos..end, crate::t!("[địa chỉ]", "[URL]"));
    }
    let trimmed = out.trim();
    if trimmed.chars().count() > 140 {
        let short: String = trimmed.chars().take(140).collect();
        format!("{short}…")
    } else {
        trimmed.to_string()
    }
}

fn find_url_start(s: &str) -> Option<usize> {
    let lower = s.to_ascii_lowercase();
    match (lower.find("https://"), lower.find("http://")) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// Thời gian chờ tới lần đọc tiếp theo. Khi lỗi thì giãn gấp đôi, tối đa 1 giờ.
pub fn next_delay(base_secs: u64, consecutive_errors: u32) -> u64 {
    let base = base_secs.max(MIN_INTERVAL);
    if consecutive_errors == 0 {
        base
    } else {
        let mult = 1u64.checked_shl(consecutive_errors.min(10)).unwrap_or(u64::MAX);
        base.saturating_mul(mult).min(MAX_BACKOFF.max(base))
    }
}

// ---- Quét ô bí mật trong cấu hình hiển thị ----

fn uses_any_secret(text: &str, secrets: &BTreeSet<String>) -> bool {
    let mut found = false;
    scan_placeholders(text, |expr| {
        if expr_uses_secret(expr, secrets) {
            found = true;
        }
    });
    found
}

fn expr_uses_secret(expr: &str, secrets: &BTreeSet<String>) -> bool {
    let clean = expr.trim().trim_start_matches('{').trim_end_matches('}');
    for part in clean.split('|') {
        let p = part.trim();
        let candidate = p
            .strip_prefix("of_max:")
            .or_else(|| p.strip_prefix("basic:="))
            .or_else(|| p.strip_prefix("money:="))
            .or_else(|| p.strip_prefix("cents:="))
            .or_else(|| p.strip_prefix("divide:="))
            .or_else(|| p.strip_prefix("subtract:="))
            .or_else(|| p.strip_prefix("add:="))
            .or_else(|| p.strip_prefix("multiply:="))
            .unwrap_or(p)
            .trim();
        if candidate == "google" || candidate.starts_with("google.") || candidate.starts_with("google[") {
            return true;
        }
        if let Some(rest) = candidate.strip_prefix("field.") {
            let key = rest.split(['.', '[']).next().unwrap_or("");
            if secrets.contains(key) {
                return true;
            }
        }
    }
    false
}

fn opt_uses_secret(opt: &Option<String>, secrets: &BTreeSet<String>) -> bool {
    opt.as_deref().is_some_and(|s| uses_any_secret(s, secrets) || expr_uses_secret(s, secrets))
}

fn scalar_uses_secret(opt: &Option<ScalarInput>, secrets: &BTreeSet<String>) -> bool {
    matches!(opt, Some(ScalarInput::Text(s)) if uses_any_secret(s, secrets) || expr_uses_secret(s, secrets))
}

fn series_uses_secret(opt: &Option<SeriesInput>, secrets: &BTreeSet<String>) -> bool {
    matches!(opt, Some(SeriesInput::Path(s)) if uses_any_secret(s, secrets) || expr_uses_secret(s, secrets))
}

fn list_uses_secret(opt: &Option<StringOrList>, secrets: &BTreeSet<String>) -> bool {
    match opt {
        Some(StringOrList::One(s)) => uses_any_secret(s, secrets) || expr_uses_secret(s, secrets),
        Some(StringOrList::Many(v)) => v.iter().any(|s| uses_any_secret(s, secrets)),
        None => false,
    }
}

fn bool_uses_secret(opt: &Option<BoolOrTemplate>, secrets: &BTreeSet<String>) -> bool {
    matches!(opt, Some(BoolOrTemplate::Text(s)) if uses_any_secret(s, secrets))
}

fn bar_uses_secret(bar: &BarSpec, secrets: &BTreeSet<String>) -> bool {
    bar.pieces.iter().any(|b| {
        opt_uses_secret(&b.when, secrets)
            || opt_uses_secret(&b.number, secrets)
            || opt_uses_secret(&b.text, secrets)
            || opt_uses_secret(&b.dim, secrets)
            || opt_uses_secret(&b.icon, secrets)
            || opt_uses_secret(&b.color, secrets)
            || scalar_uses_secret(&b.progress, secrets)
            || scalar_uses_secret(&b.ring, secrets)
            || series_uses_secret(&b.line, secrets)
            || series_uses_secret(&b.columns, secrets)
            || list_uses_secret(&b.dots, secrets)
    })
}

fn blocks_use_secret(blocks: &[BlockSpec], secrets: &BTreeSet<String>) -> bool {
    blocks.iter().any(|b| {
        opt_uses_secret(&b.when, secrets)
            || opt_uses_secret(&b.value, secrets)
            || opt_uses_secret(&b.unit, secrets)
            || opt_uses_secret(&b.note, secrets)
            || opt_uses_secret(&b.icon, secrets)
            || scalar_uses_secret(&b.ring, secrets)
            || opt_uses_secret(&b.ring_text, secrets)
            || scalar_uses_secret(&b.bars, secrets)
            || scalar_uses_secret(&b.arc, secrets)
            || opt_uses_secret(&b.name, secrets)
            || opt_uses_secret(&b.text, secrets)
            || opt_uses_secret(&b.repeat, secrets)
            || opt_uses_secret(&b.title, secrets)
            || opt_uses_secret(&b.subtitle, secrets)
            || opt_uses_secret(&b.color, secrets)
            || series_uses_secret(&b.line, secrets)
            || scalar_uses_secret(&b.progress, secrets)
            || scalar_uses_secret(&b.progress_below, secrets)
            || opt_uses_secret(&b.link, secrets)
            || opt_uses_secret(&b.copy, secrets)
            || bool_uses_secret(&b.dim, secrets)
            || series_uses_secret(&b.points, secrets)
            || list_uses_secret(&b.labels, secrets)
            || series_uses_secret(&b.days, secrets)
            || opt_uses_secret(&b.url, secrets)
            || b.items.iter().any(|m| {
                opt_uses_secret(&m.when, secrets)
                    || opt_uses_secret(&m.value, secrets)
                    || opt_uses_secret(&m.label, secrets)
                    || opt_uses_secret(&m.note, secrets)
                    || opt_uses_secret(&m.title, secrets)
                    || opt_uses_secret(&m.subtitle, secrets)
                    || opt_uses_secret(&m.color, secrets)
                    || opt_uses_secret(&m.icon, secrets)
                    || series_uses_secret(&m.line, secrets)
                    || scalar_uses_secret(&m.progress, secrets)
                    || scalar_uses_secret(&m.progress_below, secrets)
                    || opt_uses_secret(&m.link, secrets)
                    || bool_uses_secret(&m.dim, secrets)
                    || opt_uses_secret(&m.name, secrets)
                    || opt_uses_secret(&m.url, secrets)
                    || opt_uses_secret(&m.copy, secrets)
            })
    })
}

// ---- Bộ chạy mẫu và bộ lọc ----

fn scan_placeholders(tpl: &str, mut on_expr: impl FnMut(&str)) {
    let bytes = tpl.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'{'
            && let Some(end) = find_placeholder_end(tpl, i)
        {
            on_expr(&tpl[i + 1..end]);
            i = end + 1;
            continue;
        }
        i += 1;
    }
}

/// Chỉ coi `{...}` là chỗ mẫu khi ký tự ngay sau `{` là chữ cái ASCII hoặc `_` và không chứa `{`, `"`, xuống dòng.
/// Nhờ vậy thân JSON như `{"query":"{field.q}"}` không bị cắt nhầm.
fn find_placeholder_end(tpl: &str, start: usize) -> Option<usize> {
    let bytes = tpl.as_bytes();
    let first = *bytes.get(start + 1)?;
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return None;
    }
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'}' => return Some(i),
            b'{' | b'"' | b'\r' | b'\n' => return None,
            _ => i += 1,
        }
    }
    None
}

pub fn render_template(tpl: &str, root: &Value, item: Option<&Value>, now: Now) -> String {
    render_with(tpl, root, item, now, |_, s| s)
}

fn render_with(
    tpl: &str,
    root: &Value,
    item: Option<&Value>,
    now: Now,
    transform: impl Fn(&str, String) -> String,
) -> String {
    let mut out = String::with_capacity(tpl.len());
    let bytes = tpl.as_bytes();
    let mut i = 0;
    let mut last = 0;
    while i < bytes.len() {
        if bytes[i] == b'{'
            && let Some(end) = find_placeholder_end(tpl, i)
        {
            out.push_str(&tpl[last..i]);
            let expr = &tpl[i + 1..end];
            let val = eval_pipeline(expr, root, item, now);
            out.push_str(&transform(expr, value_to_text(&val)));
            i = end + 1;
            last = i;
            continue;
        }
        i += 1;
    }
    out.push_str(&tpl[last..]);
    out
}

fn eval_pipeline(expr: &str, root: &Value, item: Option<&Value>, now: Now) -> Value {
    let mut parts = expr.split('|');
    let path = parts.next().unwrap_or("").trim();
    let mut val = eval_path(path, root, item);
    for raw_filter in parts {
        let f = raw_filter.trim();
        if !f.is_empty() {
            val = apply_filter(val, f, root, item, now);
        }
    }
    val
}

#[derive(Debug)]
enum Step<'a> {
    Key(&'a str),
    Index(isize),
    Slice(Option<isize>, Option<isize>),
}

fn parse_steps(path: &str) -> Option<Vec<Step<'_>>> {
    let mut steps = Vec::new();
    let bytes = path.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'.' => i += 1,
            b'[' => {
                let rel = path[i + 1..].find(']')?;
                let inner = path[i + 1..i + 1 + rel].trim();
                if let Some((a, b)) = inner.split_once(':') {
                    let start = if a.trim().is_empty() { None } else { Some(a.trim().parse().ok()?) };
                    let end = if b.trim().is_empty() { None } else { Some(b.trim().parse().ok()?) };
                    steps.push(Step::Slice(start, end));
                } else {
                    steps.push(Step::Index(inner.parse().ok()?));
                }
                i += rel + 2;
            }
            _ => {
                let start = i;
                while i < bytes.len() && bytes[i] != b'.' && bytes[i] != b'[' {
                    i += 1;
                }
                let key = path[start..i].trim();
                if !key.is_empty() {
                    steps.push(Step::Key(key));
                }
            }
        }
    }
    Some(steps)
}

fn eval_path(path: &str, root: &Value, item: Option<&Value>) -> Value {
    let Some(steps) = parse_steps(path) else {
        return Value::Null;
    };
    if steps.is_empty() {
        return Value::Null;
    }
    let (mut cur, start_at) = match (&steps[0], item) {
        (Step::Key("item"), Some(it)) => (it.clone(), 1),
        (Step::Key(k), Some(it @ Value::Object(map))) if map.contains_key(*k) => (it.clone(), 0),
        _ => (root.clone(), 0),
    };
    for step in &steps[start_at..] {
        cur = apply_step(cur, step);
        if cur.is_null() {
            break;
        }
    }
    cur
}

fn apply_step(val: Value, step: &Step<'_>) -> Value {
    match (val, step) {
        (Value::Object(mut map), Step::Key(k)) => map.remove(*k).unwrap_or(Value::Null),
        (Value::Array(arr), Step::Key(k)) => {
            let projected: Vec<Value> = arr
                .into_iter()
                .filter_map(|el| match el {
                    Value::Object(mut m) => m.remove(*k),
                    Value::Array(inner) => Some(apply_step(Value::Array(inner), step)),
                    _ => None,
                })
                .collect();
            Value::Array(projected)
        }
        (Value::Array(mut arr), Step::Index(idx)) => {
            let len = arr.len() as isize;
            let pos = if *idx < 0 { len + idx } else { *idx };
            if pos >= 0 && (pos as usize) < arr.len() {
                arr.swap_remove(pos as usize)
            } else {
                Value::Null
            }
        }
        (Value::Array(arr), Step::Slice(start, end)) => {
            let len = arr.len() as isize;
            let resolve = |i: isize| (if i < 0 { len + i } else { i }).clamp(0, len) as usize;
            let s = start.map_or(0, resolve);
            let e = end.map_or(arr.len(), resolve);
            if s < e { Value::Array(arr[s..e].to_vec()) } else { Value::Array(vec![]) }
        }
        _ => Value::Null,
    }
}

fn as_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64().filter(|x| x.is_finite()),
        Value::String(s) => s.trim().parse::<f64>().ok().filter(|x| x.is_finite()),
        _ => None,
    }
}

fn value_to_text(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => if *b { "true".into() } else { "false".into() },
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(u) = n.as_u64() {
                u.to_string()
            } else if let Some(f) = n.as_f64() {
                if (f - f.round()).abs() < 1e-9 && f.abs() < 1e15 {
                    (f.round() as i64).to_string()
                } else {
                    f.to_string()
                }
            } else {
                String::new()
            }
        }
        Value::String(s) => s.clone(),
        Value::Array(_) | Value::Object(_) => String::new(),
    }
}

fn number_value(v: f64) -> Value {
    if (v - v.round()).abs() < 1e-9 && v >= 0.0 && v <= u64::MAX as f64 {
        Value::from(v.round() as u64)
    } else if (v - v.round()).abs() < 1e-9 && v >= i64::MIN as f64 && v <= i64::MAX as f64 {
        Value::from(v.round() as i64)
    } else {
        serde_json::Number::from_f64(v).map_or(Value::Null, Value::Number)
    }
}

fn apply_filter(val: Value, filter: &str, root: &Value, item: Option<&Value>, now: Now) -> Value {
    let (name, arg) = match filter.split_once(':') {
        Some((n, a)) => (n.trim(), Some(a)),
        None => (filter.trim(), None),
    };
    match name {
        "or" => {
            let empty = match &val {
                Value::Null => true,
                Value::String(s) => s.trim().is_empty(),
                Value::Array(a) => a.is_empty(),
                _ => false,
            };
            if empty { Value::String(arg.unwrap_or("").to_string()) } else { val }
        }
        // HTTP Basic sign-in with the value as the name and the argument (or `=path`) as the password.
        "basic" => {
            use base64::{Engine, engine::general_purpose::STANDARD};
            let pass = match arg.and_then(|a| a.trim().strip_prefix('=')) {
                Some(path) => value_to_text(&eval_path(path.trim(), root, item)),
                None => arg.unwrap_or("").to_string(),
            };
            val.as_str().map_or(Value::Null, |v| STANDARD.encode(format!("{v}:{pass}")).into())
        }
        "sum" => match &val {
            Value::Array(arr) => {
                let sum: f64 = arr.iter().filter_map(as_f64).sum();
                number_value(sum)
            }
            _ => as_f64(&val).map_or(Value::Null, number_value),
        },
        "count" => match &val {
            Value::Array(a) => Value::from(a.len() as u64),
            Value::Object(m) => Value::from(m.len() as u64),
            Value::String(s) => Value::from(s.chars().count() as u64),
            _ => Value::Null,
        },
        "divide" => {
            let Some(div) = resolve_number(arg, root, item).filter(|&d| d != 0.0) else {
                return Value::Null;
            };
            as_f64(&val).map_or(Value::Null, |v| number_value(v / div))
        }
        "subtract" => {
            let Some(rhs) = resolve_number(arg, root, item) else { return Value::Null };
            as_f64(&val).map_or(Value::Null, |v| number_value(v - rhs))
        }
        "add" => {
            let Some(rhs) = resolve_number(arg, root, item) else { return Value::Null };
            as_f64(&val).map_or(Value::Null, |v| number_value(v + rhs))
        }
        "multiply" => {
            let Some(rhs) = resolve_number(arg, root, item) else { return Value::Null };
            as_f64(&val).map_or(Value::Null, |v| number_value(v * rhs))
        }
        "flatten" => match val {
            Value::Array(arr) => Value::Array(
                arr.into_iter().flat_map(|v| if let Value::Array(in_) = v { in_ } else { vec![v] }).collect(),
            ),
            _ => Value::Null,
        },
        "duration" => as_f64(&val).map_or(Value::Null, |v| {
            let (m, s) = (v as u64 / 60, v as u64 % 60);
            Value::String(format!("{m}:{s:02}"))
        }),
        "reverse" => match val {
            Value::Array(mut arr) => {
                arr.reverse();
                Value::Array(arr)
            }
            _ => Value::Null,
        },
        "short" => as_f64(&val).map_or(Value::Null, |v| {
            let plus = if v > 0.0 && arg.is_some_and(|a| a.trim() == "+") { "+" } else { "" };
            Value::String(format!("{plus}{}", format_compact(v)))
        }),
        "number" => {
            let Some(v) = as_f64(&val) else { return Value::Null };
            let raw = arg.map(str::trim).unwrap_or("");
            let (signed, dec) = match raw.strip_prefix('+') {
                Some(rest) => (true, rest.trim_start_matches(':')),
                None => (false, raw),
            };
            let plus = if signed && v > 0.0 { "+" } else { "" };
            let text = match dec.parse::<usize>().ok() {
                Some(k) => format_vi(v, k.min(6)),
                None => format_auto(v),
            };
            Value::String(format!("{plus}{text}"))
        }
        "money" => {
            let Some(v) = as_f64(&val) else { return Value::Null };
            let code = resolve_currency(arg, root, item);
            Value::String(format_money(v, &code))
        }
        "cents" => {
            let Some(v) = as_f64(&val) else { return Value::Null };
            let code = resolve_currency(arg, root, item);
            let amt = if is_zero_decimal_currency(&code) { v } else { v / 100.0 };
            Value::String(format_money(amt, &code))
        }
        "percent" => {
            let Some(v) = as_f64(&val) else { return Value::Null };
            let plus = if v > 0.0 && arg.is_some_and(|a| a.trim() == "+") { "+" } else { "" };
            Value::String(format!("{plus}{}%", trim_decimal(&format_vi(v, 1))))
        }
        "upper" => {
            let s = value_to_text(&val);
            if s.is_empty() { Value::Null } else { Value::String(s.to_uppercase()) }
        }
        "url" => {
            let s = value_to_text(&val);
            if s.is_empty() { Value::Null } else { Value::String(percent_encode_strict(&s)) }
        }
        "ago" => parse_timestamp(&val).map_or(Value::Null, |ts| Value::String(fmt::ago(ts, now.unix))),
        "date" => parse_ymd(&val, now.tz).map_or(Value::Null, |(y, m, d)| {
            let s = if arg.is_some_and(|a| a.trim() == "year") {
                crate::t!(format!("{d}/{m}/{y}"), fmt::month_day_year(y, m, d))
            } else {
                crate::t!(format!("{d}/{m}"), fmt::month_day(m, d))
            };
            Value::String(s)
        }),
        "days_ago" => {
            let Some(days) = arg.and_then(|a| a.trim().parse::<f64>().ok()).filter(|d| d.is_finite()) else {
                return Value::Null;
            };
            parse_timestamp(&val).map_or(Value::Null, |ts| Value::from(ts - (days * 86_400.0).round() as i64))
        }
        "iso" => parse_timestamp(&val).map_or(Value::Null, |ts| {
            let s = if arg.is_some_and(|a| a.trim() == "date") {
                let (y, m, d) = time::date_of((ts + now.tz).div_euclid(86_400));
                format!("{y:04}-{m:02}-{d:02}")
            } else {
                let (y, m, d) = time::date_of(ts.div_euclid(86_400));
                let sec = ts.rem_euclid(86_400);
                let (hh, mm, ss) = (sec / 3_600, (sec % 3_600) / 60, sec % 60);
                format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
            };
            Value::String(s)
        }),
        "by_day" => filter_by_day(&val, arg.unwrap_or(""), now),
        "where" => filter_items(val, arg.unwrap_or("")),
        "json" => match val {
            Value::String(s) => serde_json::from_str::<Value>(&s).unwrap_or(Value::Null),
            other @ (Value::Object(_) | Value::Array(_)) => other,
            _ => Value::Null,
        },
        "map" => filter_map_value(val, arg.unwrap_or("")),
        "of_max" => {
            let Some(v) = as_f64(&val) else { return Value::Null };
            let path = arg.unwrap_or("").trim();
            if path.is_empty() {
                return Value::Null;
            }
            let max = match eval_path(path, root, None) {
                Value::Array(arr) => {
                    let one = |v: &Value| if let Value::Array(a) = v { a.first().and_then(as_f64) } else { as_f64(v) };
                    arr.iter().filter_map(one).fold(0.0_f64, f64::max)
                }
                other => as_f64(&other).unwrap_or(0.0),
            };
            let ratio = if max > 0.0 { (v / max).clamp(0.0, 1.0) } else { 0.0 };
            serde_json::Number::from_f64(ratio).map_or(Value::Null, Value::Number)
        }
        "truncate" => {
            let Some(n) = arg.and_then(|a| a.trim().parse::<usize>().ok()) else {
                return val;
            };
            let s = value_to_text(&val);
            if s.is_empty() {
                return Value::Null;
            }
            if n == 0 {
                return Value::String(String::new());
            }
            if s.chars().count() <= n {
                Value::String(s)
            } else {
                let head: String = s.chars().take(n.saturating_sub(1)).collect();
                Value::String(format!("{}…", head.trim_end()))
            }
        }
        "sign" => match as_f64(&val) {
            Some(v) if v > 0.0 => Value::String("good".into()),
            Some(v) if v < 0.0 => Value::String("bad".into()),
            Some(_) => Value::String("muted".into()),
            None => Value::Null,
        },
        _ => val,
    }
}

fn filter_by_day(val: &Value, arg: &str, now: Now) -> Value {
    let mut parts = arg.split(':');
    let Some(time_key) = parts.next().map(str::trim) else { return Value::Null };
    let Some(val_key) = parts.next().map(str::trim) else { return Value::Null };
    let Some(days) = parts.next().and_then(|s| s.trim().parse::<usize>().ok()).filter(|&n| n > 0) else {
        return Value::Null;
    };
    let days = days.min(MAX_DAYS);
    let today = (now.unix + now.tz).div_euclid(86_400);
    let mut buckets = vec![0.0_f64; days];

    match val {
        Value::Array(arr) => {
            for entry in arr {
                let ts_val = if time_key.is_empty() { entry.clone() } else { eval_path(time_key, entry, None) };
                let Some(ts) = parse_timestamp(&ts_val) else { continue };
                let back = today - (ts + now.tz).div_euclid(86_400);
                if back >= 0 && (back as usize) < days {
                    let amt = if val_key.is_empty() {
                        1.0
                    } else {
                        as_f64(&eval_path(val_key, entry, None)).unwrap_or(0.0)
                    };
                    buckets[days - 1 - back as usize] += amt;
                }
            }
        }
        Value::Object(map) => {
            for (k, v) in map {
                let Some(ts) = parse_timestamp(&Value::String(k.clone())) else { continue };
                let back = today - (ts + now.tz).div_euclid(86_400);
                if back >= 0 && (back as usize) < days {
                    let amt = if val_key.is_empty() {
                        as_f64(v).unwrap_or(0.0)
                    } else {
                        as_f64(&eval_path(val_key, v, None)).unwrap_or(0.0)
                    };
                    buckets[days - 1 - back as usize] += amt;
                }
            }
        }
        _ => return Value::Null,
    }

    Value::Array(buckets.into_iter().map(number_value).collect())
}

fn filter_items(val: Value, arg: &str) -> Value {
    let Value::Array(arr) = val else { return Value::Null };
    let Some(eq) = arg.find('=') else { return Value::Array(arr) };
    let (key, rhs, negate) = if eq > 0 && arg.as_bytes()[eq - 1] == b'!' {
        (arg[..eq - 1].trim(), &arg[eq + 1..], true)
    } else {
        (arg[..eq].trim(), &arg[eq + 1..], false)
    };
    if key.is_empty() {
        return Value::Array(arr);
    }
    let targets: Vec<&str> = rhs.split('/').collect();
    let kept = arr
        .into_iter()
        .filter(|entry| {
            let actual = value_to_text(&eval_path(key, entry, None));
            let matched = targets.iter().any(|t| actual == *t);
            matched != negate
        })
        .collect();
    Value::Array(kept)
}

fn filter_map_value(val: Value, arg: &str) -> Value {
    if let Value::Array(all) = val {
        return Value::Array(all.into_iter().map(|v| filter_map_value(v, arg)).collect());
    }
    // Thiếu dữ liệu cũng là "phần còn lại", để một dịch vụ không trả lời thì hiện là không rõ.
    let text = value_to_text(&val);
    let mut fallback = None;
    for pair in arg.split(',') {
        let Some((k, v)) = pair.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        if k == "*" {
            fallback = Some(v);
        } else if text.eq_ignore_ascii_case(k) {
            return Value::String(v.to_string());
        }
    }
    match fallback {
        Some(fb) => Value::String(fb.to_string()),
        None => val,
    }
}

fn resolve_number(arg: Option<&str>, root: &Value, item: Option<&Value>) -> Option<f64> {
    let raw = arg?.trim();
    if let Some(path) = raw.strip_prefix('=') {
        as_f64(&eval_path(path.trim(), root, item))
    } else {
        raw.parse::<f64>().ok().filter(|x| x.is_finite())
    }
}

fn resolve_currency(arg: Option<&str>, root: &Value, item: Option<&Value>) -> String {
    let raw = arg.unwrap_or("USD").trim();
    if let Some(path) = raw.strip_prefix('=') {
        let val = eval_path(path.trim(), root, item);
        value_to_text(&val).trim().to_ascii_uppercase()
    } else {
        raw.to_ascii_uppercase()
    }
}

fn is_zero_decimal_currency(code: &str) -> bool {
    matches!(
        code,
        "BIF" | "CLP" | "DJF" | "GNF" | "JPY" | "KMF" | "KRW" | "MGA" | "PYG" | "RWF" | "UGX" | "VND" | "VUV" | "XAF" | "XOF" | "XPF"
    )
}

fn format_vi(v: f64, decimals: usize) -> String {
    let scale = 10_f64.powi(decimals as i32);
    let rounded = (v * scale).round() / scale;
    let neg = rounded < 0.0;
    let abs = if neg { -rounded } else { rounded };
    let fixed = format!("{abs:.decimals$}");
    let (int_part, frac_part) = match fixed.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (fixed.as_str(), None),
    };
    let grouped = fmt::group_thousands(int_part);
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    out.push_str(&grouped);
    if let Some(f) = frac_part {
        out.push_str(crate::lang::decimal());
        out.push_str(f);
    }
    out
}

fn trim_decimal(s: &str) -> String {
    if let Some((i, f)) = s.split_once(crate::lang::decimal()) {
        let f = f.trim_end_matches('0');
        if f.is_empty() { i.to_string() } else { format!("{i}{}{f}", crate::lang::decimal()) }
    } else {
        s.to_string()
    }
}

fn format_auto(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 {
        format_vi(v.round(), 0)
    } else {
        trim_decimal(&format_vi(v, 2))
    }
}

fn format_compact(v: f64) -> String {
    const TIERS: [(f64, &str); 3] = [(1e3, " N"), (1e6, " Tr"), (1e9, " T")];
    let abs = v.abs();
    if abs < 1e3 {
        return format_auto(v);
    }
    let mut tier = if abs >= 1e9 {
        2
    } else if abs >= 1e6 {
        1
    } else {
        0
    };
    let mut scaled = v / TIERS[tier].0;
    if scaled.abs() >= 999.95 && tier + 1 < TIERS.len() {
        tier += 1;
        scaled = v / TIERS[tier].0;
    }
    let num = if scaled.abs() >= 100.0 {
        format_vi(scaled.round(), 0)
    } else {
        trim_decimal(&format_vi(scaled, 1))
    };
    format!("{num}{}", crate::t!(TIERS[tier].1, ["K", "M", "B"][tier]))
}

fn format_money(v: f64, code: &str) -> String {
    let upper = code.to_ascii_uppercase();
    let abs = v.abs();
    let sign = if v < 0.0 && abs >= 0.00005 { "-" } else { "" };
    let decimals = if is_zero_decimal_currency(&upper) || abs >= 1000.0 {
        0
    } else if abs >= 1.0 || abs == 0.0 {
        2
    } else {
        4
    };
    let num = format_vi(abs, decimals);
    match upper.as_str() {
        "" => format!("{sign}{num}"),
        "USD" => format!("{sign}${num}"),
        "EUR" => format!("{sign}€{num}"),
        "GBP" => format!("{sign}£{num}"),
        "JPY" => format!("{sign}¥{num}"),
        "VND" => format!("{sign}{num} ₫"),
        other => format!("{sign}{num} {other}"),
    }
}

fn parse_timestamp(v: &Value) -> Option<Unix> {
    if let Some(n) = as_f64(v) {
        let secs = if n.abs() > 1e12 { (n / 1000.0).round() as Unix } else { n.round() as Unix };
        return Some(secs);
    }
    let s = v.as_str()?.trim();
    parse_iso_unix(s)
}

fn parse_ymd(v: &Value, tz: i64) -> Option<(i32, u8, u8)> {
    if let Some(s) = v.as_str() {
        let s = s.trim();
        if s.len() == 10
            && let Some(ymd) = parse_iso_date_prefix(s)
        {
            return Some(ymd);
        }
    }
    let ts = parse_timestamp(v)?;
    Some(time::date_of((ts + tz).div_euclid(86_400)))
}

fn parse_iso_date_prefix(s: &str) -> Option<(i32, u8, u8)> {
    let b = s.as_bytes();
    if b.len() < 10 || !b[..10].is_ascii() || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let y: i32 = s[0..4].parse().ok()?;
    let m: u8 = s[5..7].parse().ok()?;
    let d: u8 = s[8..10].parse().ok()?;
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then_some((y, m, d))
}

fn parse_iso_unix(s: &str) -> Option<Unix> {
    let (y, m, d) = parse_iso_date_prefix(s)?;
    let days = time::day_number(y, m, d);
    if s.len() == 10 {
        return Some(days * 86_400);
    }
    if !matches!(s.as_bytes().get(10), Some(b'T' | b't' | b' ')) {
        return None;
    }
    let rest = s.get(11..)?;
    if rest.len() < 8 || !rest.as_bytes()[..8].is_ascii() {
        return None;
    }
    let hh: i64 = rest[0..2].parse().ok()?;
    let mm: i64 = rest[3..5].parse().ok()?;
    let ss: i64 = rest[6..8].parse().ok()?;
    if hh > 23 || mm > 59 || ss > 60 {
        return None;
    }
    let mut tz = &rest[8..];
    if let Some(after_dot) = tz.strip_prefix('.') {
        let digits = after_dot.bytes().take_while(u8::is_ascii_digit).count();
        tz = &after_dot[digits..];
    }
    let offset_secs: i64 = if tz.is_empty() || tz.eq_ignore_ascii_case("Z") {
        0
    } else if (tz.starts_with('+') || tz.starts_with('-')) && tz.len() >= 5 {
        let sign = if tz.starts_with('-') { -1 } else { 1 };
        let body = &tz[1..];
        let (oh, om): (i64, i64) = if let Some((a, b)) = body.split_once(':') {
            (a.parse().ok()?, b.get(..2)?.parse().ok()?)
        } else {
            (body.get(0..2)?.parse().ok()?, body.get(2..4)?.parse().ok()?)
        };
        sign * (oh * 3_600 + om * 60)
    } else {
        return None;
    };
    Some(days * 86_400 + hh * 3_600 + mm * 60 + ss - offset_secs)
}

// ---- Dựng Bit và Block ----

fn eval_text(s: &str, root: &Value, item: Option<&Value>, now: Now, interpolate: bool) -> String {
    if interpolate { render_template(s, root, item, now) } else { s.to_string() }
}

fn eval_opt_text(opt: &Option<String>, root: &Value, item: Option<&Value>, now: Now, interpolate: bool) -> String {
    opt.as_deref()
        .map(|s| eval_text(s, root, item, now, interpolate))
        .unwrap_or_default()
}

fn cond_ok(when_tpl: &Option<String>, root: &Value, item: Option<&Value>, now: Now, interpolate: bool) -> bool {
    match when_tpl {
        None => true,
        Some(expr) => !eval_text(expr, root, item, now, interpolate).trim().is_empty(),
    }
}

fn eval_scalar(input: &ScalarInput, root: &Value, item: Option<&Value>, now: Now, interpolate: bool) -> Option<f32> {
    match input {
        ScalarInput::Number(n) => n.is_finite().then_some(*n as f32),
        ScalarInput::Text(s) => {
            let trimmed = s.trim();
            if interpolate {
                let raw = if trimmed.starts_with('{') && trimmed.ends_with('}') {
                    render_template(trimmed, root, item, now)
                } else if let Ok(n) = trimmed.parse::<f64>() {
                    return n.is_finite().then_some(n as f32);
                } else {
                    value_to_text(&eval_pipeline(trimmed, root, item, now))
                };
                raw.trim().replace(',', ".").parse::<f32>().ok().filter(|v| v.is_finite())
            } else {
                trimmed.replace(',', ".").parse::<f32>().ok().filter(|v| v.is_finite())
            }
        }
    }
}

fn eval_series(input: &SeriesInput, root: &Value, item: Option<&Value>, now: Now, interpolate: bool) -> Vec<f64> {
    match input {
        SeriesInput::Numbers(v) => v.iter().copied().filter(|x| x.is_finite()).collect(),
        SeriesInput::Path(p) => {
            if !interpolate {
                return vec![];
            }
            let expr = strip_braces(p);
            match eval_pipeline(expr, root, item, now) {
                Value::Array(arr) => arr.iter().filter_map(as_f64).collect(),
                other => as_f64(&other).into_iter().collect(),
            }
        }
    }
}

fn strip_braces(s: &str) -> &str {
    let t = s.trim();
    t.strip_prefix('{').and_then(|r| r.strip_suffix('}')).unwrap_or(t).trim()
}

fn normalize_points(values: &[f64], from_zero: bool) -> Vec<f32> {
    let clean: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if clean.is_empty() {
        return vec![];
    }
    let sampled = downsample(&clean, MAX_CHART_POINTS);
    if from_zero {
        let max = sampled.iter().copied().fold(0.0_f64, f64::max);
        if max <= 0.0 {
            vec![0.0; sampled.len()]
        } else {
            sampled.into_iter().map(|v| (v.max(0.0) / max).clamp(0.0, 1.0) as f32).collect()
        }
    } else {
        let min = sampled.iter().copied().fold(f64::INFINITY, f64::min);
        let max = sampled.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if (max - min).abs() < f64::EPSILON {
            vec![0.5; sampled.len()]
        } else {
            sampled.into_iter().map(|v| ((v - min) / (max - min)).clamp(0.0, 1.0) as f32).collect()
        }
    }
}

fn downsample(values: &[f64], max_len: usize) -> Vec<f64> {
    if values.len() <= max_len || max_len < 2 {
        return values.to_vec();
    }
    let last = values.len() - 1;
    (0..max_len)
        .map(|i| values[(i * last + (max_len - 1) / 2) / (max_len - 1)])
        .collect()
}

fn parse_tone(s: &str) -> Tone {
    match s.trim().to_ascii_lowercase().as_str() {
        "good" => Tone::Good,
        "warn" => Tone::Warn,
        "bad" => Tone::Bad,
        "accent" => Tone::Accent,
        "muted" => Tone::Muted,
        _ => Tone::Plain,
    }
}

fn icon_glyph(name: &str) -> Option<Glyph> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return None;
    }
    if !trimmed.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return None;
    }
    Some(Glyph::Icon(intern(trimmed)))
}

fn render_bar(bar: &BarSpec, root: &Value, now: Now, interpolate: bool) -> Vec<Bit> {
    let mut out = Vec::new();
    for b in &bar.pieces {
        if !cond_ok(&b.when, root, None, now, interpolate) {
            continue;
        }
        let tone = parse_tone(&eval_opt_text(&b.color, root, None, now, interpolate));
        if let Some(s) = &b.number {
            let v = eval_text(s, root, None, now, interpolate);
            if !v.trim().is_empty() {
                out.push(Bit::Number(v));
            }
        } else if let Some(s) = &b.text {
            let v = eval_text(s, root, None, now, interpolate);
            if !v.trim().is_empty() {
                out.push(Bit::Text(v, tone));
            }
        } else if let Some(s) = &b.dim {
            let v = eval_text(s, root, None, now, interpolate);
            if !v.trim().is_empty() {
                out.push(Bit::Text(v, Tone::Muted));
            }
        } else if let Some(s) = &b.icon {
            let v = eval_text(s, root, None, now, interpolate);
            if let Some(g) = icon_glyph(&v) {
                out.push(Bit::Glyph(g));
            }
        } else if let Some(v) = b.progress.as_ref().and_then(|x| eval_scalar(x, root, None, now, interpolate)) {
            out.push(Bit::Meter(v.clamp(0.0, 1.0)));
        } else if let Some(v) = b.ring.as_ref().and_then(|x| eval_scalar(x, root, None, now, interpolate)) {
            out.push(Bit::Ring(v.clamp(0.0, 1.0)));
        } else if let Some(series) = &b.line {
            let pts = normalize_points(&eval_series(series, root, None, now, interpolate), false);
            if !pts.is_empty() {
                out.push(Bit::Line(pts, tone));
            }
        } else if let Some(series) = &b.columns {
            let pts = normalize_points(&eval_series(series, root, None, now, interpolate), true);
            if !pts.is_empty() {
                out.push(Bit::Bars(pts));
            }
        } else if let Some(dots) = &b.dots {
            let tones = eval_tones(dots, root, now, interpolate);
            if !tones.is_empty() {
                out.push(Bit::Dots(tones));
            }
        }
    }
    out
}

fn eval_tones(input: &StringOrList, root: &Value, now: Now, interpolate: bool) -> Vec<Tone> {
    match input {
        StringOrList::Many(v) => v.iter().map(|s| parse_tone(&eval_text(s, root, None, now, interpolate))).collect(),
        StringOrList::One(s) => {
            if !interpolate {
                return vec![parse_tone(s)];
            }
            match eval_pipeline(strip_braces(s), root, None, now) {
                Value::Array(arr) => arr.iter().map(|v| parse_tone(&value_to_text(v))).collect(),
                other => {
                    let t = value_to_text(&other);
                    if t.is_empty() { vec![] } else { vec![parse_tone(&t)] }
                }
            }
        }
    }
}

fn render_blocks(blocks: &[BlockSpec], root: &Value, now: Now, interpolate: bool) -> Vec<Block> {
    let mut out = Vec::new();
    let mut has_main_btn = false;
    for b in blocks {
        if !cond_ok(&b.when, root, None, now, interpolate) {
            continue;
        }
        match b.kind.trim() {
            "big_number" => {
                let value = eval_opt_text(&b.value, root, None, now, interpolate);
                let unit = eval_opt_text(&b.unit, root, None, now, interpolate);
                let note = eval_opt_text(&b.note, root, None, now, interpolate);
                if value.trim().is_empty() && note.trim().is_empty() {
                    continue;
                }
                let mark = if let Some(s) = &b.icon
                    && let Some(g) = icon_glyph(&eval_text(s, root, None, now, interpolate))
                {
                    Mark::Glyph(g)
                } else if let Some(v) = b.ring.as_ref().and_then(|x| eval_scalar(x, root, None, now, interpolate)) {
                    Mark::Ring(v.clamp(0.0, 1.0), eval_opt_text(&b.ring_text, root, None, now, interpolate))
                } else if let Some(v) = b.bars.as_ref().and_then(|x| eval_scalar(x, root, None, now, interpolate)) {
                    Mark::Bars(v.round().clamp(0.0, 4.0) as u8)
                } else if let Some(v) = b.arc.as_ref().and_then(|x| eval_scalar(x, root, None, now, interpolate)) {
                    Mark::Arc(v.clamp(0.0, 1.0))
                } else {
                    Mark::None
                };
                out.push(Block::Hero(Hero { mark, value, unit, note }));
            }
            "tiles" => {
                let tiles: Vec<Tile> = b
                    .items
                    .iter()
                    .filter(|m| cond_ok(&m.when, root, None, now, interpolate))
                    .filter_map(|m| {
                        let value = eval_opt_text(&m.value, root, None, now, interpolate);
                        let label = eval_opt_text(&m.label, root, None, now, interpolate);
                        let note = eval_opt_text(&m.note, root, None, now, interpolate);
                        if value.trim().is_empty() && label.trim().is_empty() {
                            None
                        } else {
                            Some(Tile { value, label, note })
                        }
                    })
                    .collect();
                if !tiles.is_empty() {
                    out.push(Block::Tiles(tiles));
                }
            }
            "heading" => {
                let title = eval_opt_text(&b.name, root, None, now, interpolate);
                if !title.trim().is_empty() {
                    out.push(Block::Section(title));
                }
            }
            "rows" => {
                let mut lines = Vec::new();
                if let Some(lap) = &b.repeat {
                    let limit = b.limit.unwrap_or(MAX_LINES).min(MAX_LINES);
                    if let Value::Array(items) = eval_pipeline(strip_braces(lap), root, None, now) {
                        for it in items.into_iter().take(limit) {
                            if let Some(line) = build_line_from_block(b, root, Some(&it), now, interpolate) {
                                lines.push(line);
                            }
                        }
                    }
                } else if !b.items.is_empty() {
                    let limit = b.limit.unwrap_or(MAX_LINES).min(MAX_LINES);
                    for m in b.items.iter().take(limit) {
                        if cond_ok(&m.when, root, None, now, interpolate)
                            && let Some(line) = build_line_from_item(m, root, now, interpolate)
                        {
                            lines.push(line);
                        }
                    }
                } else if let Some(line) = build_line_from_block(b, root, None, now, interpolate) {
                    lines.push(line);
                }
                if !lines.is_empty() {
                    out.push(Block::Lines(lines));
                }
            }
            "chart" => {
                let raw_pts = b
                    .points
                    .as_ref()
                    .map(|s| eval_series(s, root, None, now, interpolate))
                    .unwrap_or_default();
                let points = normalize_points(&raw_pts, b.columns);
                if points.is_empty() {
                    continue;
                }
                let labels = match &b.labels {
                    Some(StringOrList::Many(v)) => v.iter().map(|s| eval_text(s, root, None, now, interpolate)).collect(),
                    Some(StringOrList::One(s)) if interpolate => match eval_pipeline(strip_braces(s), root, None, now) {
                        Value::Array(arr) => arr.iter().map(value_to_text).collect(),
                        other => {
                            let t = value_to_text(&other);
                            if t.is_empty() { vec![] } else { vec![t] }
                        }
                    },
                    Some(StringOrList::One(s)) => vec![s.clone()],
                    None => vec![],
                };
                out.push(Block::Chart(Chart { points, bars: b.columns, labels, picked: None, actions: None }));
            }
            "heatmap" => {
                let days: Vec<u32> = b
                    .days
                    .as_ref()
                    .map(|s| eval_series(s, root, None, now, interpolate))
                    .unwrap_or_default()
                    .into_iter()
                    .map(|v| v.max(0.0).round() as u32)
                    .collect();
                if !days.is_empty() {
                    out.push(Block::Heat(days));
                }
            }
            "note" => {
                let text = eval_opt_text(&b.text, root, None, now, interpolate);
                if !text.trim().is_empty() {
                    out.push(Block::Note(text));
                }
            }
            "buttons" => {
                let mut buttons = Vec::new();
                if !b.items.is_empty() {
                    for m in &b.items {
                        if cond_ok(&m.when, root, None, now, interpolate)
                            && let Some(btn) =
                                build_button(&m.name, &m.url, &m.copy, m.primary, &mut has_main_btn, root, now, interpolate)
                        {
                            buttons.push(btn);
                        }
                    }
                } else if let Some(btn) =
                    build_button(&b.name, &b.url, &b.copy, b.primary, &mut has_main_btn, root, now, interpolate)
                {
                    buttons.push(btn);
                }
                if !buttons.is_empty() {
                    out.push(Block::Buttons(buttons));
                }
            }
            _ => {}
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn build_button(
    name_tpl: &Option<String>,
    url: &Option<String>,
    copy_tpl: &Option<String>,
    want_main: bool,
    has_main_btn: &mut bool,
    root: &Value,
    now: Now,
    interpolate: bool,
) -> Option<Button> {
    let label = eval_opt_text(name_tpl, root, None, now, interpolate);
    if label.trim().is_empty() {
        return None;
    }
    let action = if let Some(u) = url {
        let expanded = eval_text(u, root, None, now, interpolate);
        let trimmed = expanded.trim();
        is_safe_action_url(trimmed).then(|| Action::Url(trimmed.to_string()))?
    } else if let Some(c) = copy_tpl {
        let expanded = eval_text(c, root, None, now, interpolate);
        (!expanded.is_empty()).then_some(Action::Copy(expanded))?
    } else {
        return None;
    };
    let main = want_main && !*has_main_btn;
    if main {
        *has_main_btn = true;
    }
    Some(Button { label, action, main })
}

#[allow(clippy::too_many_arguments)]
fn build_line(
    title_tpl: &Option<String>,
    subtitle_tpl: &Option<String>,
    value_tpl: &Option<String>,
    color_tpl: &Option<String>,
    icon: &Option<String>,
    line_tpl: &Option<SeriesInput>,
    progress_tpl: &Option<ScalarInput>,
    progress_below_tpl: &Option<ScalarInput>,
    link_tpl: &Option<String>,
    copy_tpl: &Option<String>,
    dim_tpl: &Option<BoolOrTemplate>,
    root: &Value,
    item: Option<&Value>,
    now: Now,
    interpolate: bool,
) -> Option<Line> {
    let title = eval_opt_text(title_tpl, root, item, now, interpolate);
    let sub = eval_opt_text(subtitle_tpl, root, item, now, interpolate);
    let value = eval_opt_text(value_tpl, root, item, now, interpolate);
    if title.trim().is_empty() && value.trim().is_empty() {
        return None;
    }
    let tone = parse_tone(&eval_opt_text(color_tpl, root, item, now, interpolate));
    let mark = icon
        .as_deref()
        .and_then(|s| icon_glyph(&eval_text(s, root, item, now, interpolate)));
    let spark = line_tpl
        .as_ref()
        .map(|s| normalize_points(&eval_series(s, root, item, now, interpolate), false))
        .unwrap_or_default();
    let track = if let Some(v) = progress_below_tpl.as_ref().and_then(|x| eval_scalar(x, root, item, now, interpolate)) {
        Track::Under(v.clamp(0.0, 1.0))
    } else if let Some(v) = progress_tpl.as_ref().and_then(|x| eval_scalar(x, root, item, now, interpolate)) {
        Track::Side(v.clamp(0.0, 1.0))
    } else {
        Track::None
    };
    let action = if let Some(u) = link_tpl {
        let expanded = eval_text(u, root, item, now, interpolate);
        let trimmed = expanded.trim();
        is_safe_action_url(trimmed).then(|| Action::Url(trimmed.to_string()))
    } else if let Some(c) = copy_tpl {
        let expanded = eval_text(c, root, item, now, interpolate);
        (!expanded.is_empty()).then_some(Action::Copy(expanded))
    } else {
        None
    };
    let dim = match dim_tpl {
        Some(BoolOrTemplate::Flag(f)) => *f,
        Some(BoolOrTemplate::Text(s)) => {
            let v = eval_text(s, root, item, now, interpolate);
            let t = v.trim();
            !t.is_empty() && t != "false" && t != "0"
        }
        None => false,
    };
    Some(Line { mark, title, sub, value, tone, spark, badge: None, track, end: Default::default(), action, dim })
}

fn build_line_from_block(
    b: &BlockSpec,
    root: &Value,
    item: Option<&Value>,
    now: Now,
    interpolate: bool,
) -> Option<Line> {
    build_line(
        &b.title,
        &b.subtitle,
        &b.value,
        &b.color,
        &b.icon,
        &b.line,
        &b.progress,
        &b.progress_below,
        &b.link,
        &b.copy,
        &b.dim,
        root,
        item,
        now,
        interpolate,
    )
}

fn build_line_from_item(m: &ItemSpec, root: &Value, now: Now, interpolate: bool) -> Option<Line> {
    build_line(
        &m.title,
        &m.subtitle,
        &m.value,
        &m.color,
        &m.icon,
        &m.line,
        &m.progress,
        &m.progress_below,
        &m.link,
        &m.copy,
        &m.dim,
        root,
        None,
        now,
        interpolate,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::msg::Action;
    use crate::widget::{Bit, Block, Glyph, Mark, Tone, Track};
    use serde_json::json;

    const NOW_UNIX: Unix = 1_798_192_800; // 2026-12-25 10:00:00 UTC
    const NOW: Now = Now::utc(NOW_UNIX);
    const NOW_VN: Now = Now { unix: 1_798_236_000, tz: 7 * 3_600 }; // 2026-12-25 22:00:00 UTC = 2026-12-26 05:00:00 UTC+7

    #[test]
    fn steps_and_pasted_fields() {
        let src = "name='A'\ncommand=['demo']\n";
        assert!(Spec::parse("a", src).unwrap().steps.is_empty());
        for bad in ["http://example.org", "https://{field.key}", "file:///tmp", "https://a@b.test"] {
            assert!(Spec::parse("a", &format!("{src}[[step]]\ntext='A'\nlink='{bad}'")).is_err());
        }
        for (id, key, input, want) in [
            ("supabase", "project", " https://supabase.com/dashboard/project/ref/editor\r\n", "ref"),
            ("supabase", "project", "https://ref.supabase.co", "ref"),
            ("youtube", "channel", "https://www.youtube.com/@demo/videos?x=1", "@demo"),
            ("google-analytics", "property", "https://analytics.google.com/analytics/web/#/p1234/reports", "1234"),
            ("google-analytics", "property", "https://analytics.google.com/analytics/web/#/a12p345/reports", "345"),
            ("search-console", "site", "https://search.google.com/search-console?resource_id=sc-domain%3Aexample.org", "sc-domain:example.org"),
            ("search-console", "site", "https://search.google.com/search-console/users?resource_id=https%3A%2F%2Fexample.org%2F&x=1", "https://example.org/"),
            ("x", "username", " @demo ", "demo"),
            ("npm", "package", "https://www.npmjs.com/package/@org/name", "@org/name"),
            ("leetcode", "username", "https://leetcode.com/u/test/", "test"),
            ("sentry", "org", "https://team.sentry.io/issues", "team"),
            ("youtube", "channel", "https://example.org/@demo", "https://example.org/@demo"),
            ("youtube", "key", "  key \r\n", "key"),
        ] { assert_eq!(clean_input(id, key, input), want); }
    }

    #[test]
    fn odd_letters_in_a_date_are_not_a_date() {
        for bad in ["2026-12-😀", "2026-12-25 buổi sáng", "từ 2026-12-25", "2026-12-25Tầ:00:00"] {
            assert_eq!(parse_iso_unix(bad), None, "{bad}");
        }
        assert_eq!(parse_iso_unix("2026-12-25T10:00:00Z"), Some(NOW_UNIX));
    }

    #[test]
    fn typed_values_stay_inside_their_place_in_a_request() {
        assert_eq!(json_inner("a\"b\\c"), "a\\\"b\\\\c");
        assert_eq!(percent_encode_url_part("a&b=c+d"), "a%26b%3Dc%2Bd");
        assert_eq!(percent_encode_url_part("snippet,statistics/x"), "snippet,statistics/x");
    }

    #[test]
    fn template_paths_and_filters() {
        let root = json!({
            "now": NOW_UNIX,
            "week": {
                "downloads": [
                    {"day": "2026-12-18", "downloads": 100},
                    {"day": "2026-12-19", "downloads": 200},
                    {"day": "2026-12-20", "downloads": 300},
                    {"day": "2026-12-21", "downloads": 400},
                    {"day": "2026-12-22", "downloads": 500},
                    {"day": "2026-12-23", "downloads": 600},
                    {"day": "2026-12-24", "downloads": 700},
                    {"day": "2026-12-25", "downloads": 800}
                ]
            },
            "stats": {
                "thousand": 1_234,
                "million": 3_420_000,
                "billion": 5_000_000_000u64,
                "cents": 1250,
                "negative": -0.84,
                "positive": 2.34,
                "zero": 0.0,
                "large": 64000,
                "small": 12.5
            },
            "letters": "btc",
            "time_iso": "2026-12-25T09:55:00Z",
            "time_unix": NOW_UNIX - 300,
            "empty": ""
        });

        assert_eq!(render_template("{week.downloads[-7:].downloads|sum}", &root, None, NOW), "3500");
        assert_eq!(render_template("{week.downloads[-7:].downloads|sum|short}", &root, None, NOW), "3,5 N");
        assert_eq!(render_template("{week.downloads[0:2].downloads|sum}", &root, None, NOW), "300");
        assert_eq!(render_template("{week.downloads[-1].day|date}", &root, None, NOW), "25/12");
        assert_eq!(render_template("{week.downloads|count}", &root, None, NOW), "8");
        assert_eq!(render_template("{stats.thousand|short}", &root, None, NOW), "1,2 N");
        assert_eq!(render_template("{stats.million|short}", &root, None, NOW), "3,4 Tr");
        assert_eq!(render_template("{stats.billion|short}", &root, None, NOW), "5 T");
        assert_eq!(render_template("{stats.thousand|number}", &root, None, NOW), "1.234");
        assert_eq!(render_template("{stats.small|number:2}", &root, None, NOW), "12,50");
        assert_eq!(render_template("{stats.cents|divide:100|money:USD}", &root, None, NOW), "$12,50");
        assert_eq!(render_template("{stats.large|money:USD}", &root, None, NOW), "$64.000");
        assert_eq!(render_template("{stats.negative|percent}", &root, None, NOW), "-0,8%");
        assert_eq!(render_template("{stats.positive|percent}", &root, None, NOW), "2,3%");
        assert_eq!(render_template("{letters|upper}", &root, None, NOW), "BTC");
        assert_eq!(render_template("{time_iso|ago}", &root, None, NOW), "5 phút trước");
        assert_eq!(render_template("{time_unix|ago}", &root, None, NOW), "5 phút trước");
        assert_eq!(render_template("{does_not_exist|or:chưa có}", &root, None, NOW), "chưa có");
        assert_eq!(render_template("{empty|or:trống}", &root, None, NOW), "trống");
        assert_eq!(render_template("{stats.positive|sign}", &root, None, NOW), "good");
        assert_eq!(render_template("{stats.negative|sign}", &root, None, NOW), "bad");
        assert_eq!(render_template("{stats.zero|sign}", &root, None, NOW), "muted");
        // Thiếu dữ liệu ra chuỗi rỗng, không sập.
        assert_eq!(render_template("{a.b[99].c|sum|short}", &root, None, NOW), "");
        // JSON body giữ nguyên dấu ngoặc nhọn ngoài chỗ mẫu.
        assert_eq!(render_template(r#"{"query":"{letters|upper}"}"#, &root, None, NOW), r#"{"query":"BTC"}"#);
    }

    #[test]
    fn service_filters_time_grouping_filtering_mapping_money_and_truncate() {
        let root = json!({
            "now": NOW_VN.unix,
            "emails": {
                "data": [
                    {"currency": "usd", "amount": 1250, "status": "succeeded", "created": NOW_VN.unix - 3_600},
                    {"currency": "usd", "amount": 2500, "status": "paid", "created": NOW_VN.unix - 86_400},
                    {"currency": "usd", "amount": 9999, "status": "failed", "created": NOW_VN.unix - 3_600},
                    {"currency": "vnd", "amount": 50000, "status": "paid", "created": NOW_VN.unix - 172_800}
                ]
            },
            "orders": [
                {"attributes": {"created_at": "2026-12-25T20:00:00Z", "total": 100, "state": "open"}},
                {"attributes": {"created_at": "2026-12-25T21:00:00Z", "total": 250, "state": "open"}},
                {"attributes": {"created_at": "2026-12-24T20:00:00Z", "total": 50, "state": "closed"}}
            ],
            "lc": {
                "cal": format!(r#"{{"{}":3,"{}":2,"{}":5}}"#, NOW_VN.unix - 172_800, NOW_VN.unix - 86_400, NOW_VN.unix - 60)
            },
            "status": "major",
            "status_other": "critical",
            "title": "Tiêu đề tiếng Việt rất dài cần được cắt bớt cho vừa dòng",
            "top": [
                {"name": "A", "count": 50},
                {"name": "B", "count": 200}
            ],
            "jpy_amt": 1500,
            "clp_amt": 4200,
            "vnd_cur": "vnd"
        });

        // 1. {now}, days_ago, iso, iso:date (theo giờ máy UTC+7).
        assert_eq!(render_template("{now}", &root, None, NOW_VN), NOW_VN.unix.to_string());
        assert_eq!(render_template("{now|days_ago:30}", &root, None, NOW_VN), (NOW_VN.unix - 30 * 86_400).to_string());
        assert_eq!(render_template("{now|iso}", &root, None, NOW_VN), "2026-12-25T22:00:00Z");
        assert_eq!(render_template("{now|iso:date}", &root, None, NOW_VN), "2026-12-26");
        assert_eq!(render_template("{now|days_ago:1|iso:date}", &root, None, NOW_VN), "2026-12-25");

        // 2. by_day: nhiều tầng, bỏ trống khoá số thì đếm, và trên đối tượng sau |json.
        assert_eq!(
            eval_pipeline("orders|by_day:attributes.created_at:attributes.total:3", &root, None, NOW_VN),
            json!([0, 50, 350])
        );
        assert_eq!(
            eval_pipeline("orders|by_day:attributes.created_at::3", &root, None, NOW_VN),
            json!([0, 1, 2])
        );
        assert_eq!(
            eval_pipeline("lc.cal|json|by_day:::4", &root, None, NOW_VN),
            json!([0, 3, 2, 5])
        );

        // 3. where (= nhiều giá trị và !=), json, map (có *=), of_max, truncate.
        assert_eq!(render_template("{emails.data|where:status=paid/succeeded|count}", &root, None, NOW_VN), "3");
        assert_eq!(render_template("{orders|where:attributes.state!=closed/draft|count}", &root, None, NOW_VN), "2");
        assert_eq!(
            render_template("{status|map:none=good,minor=warn,major=bad}", &root, None, NOW_VN),
            "bad"
        );
        assert_eq!(
            render_template("{status_other|map:none=good,minor=warn,*=bad}", &root, None, NOW_VN),
            "bad"
        );
        assert_eq!(
            render_template("{count|of_max:top.count}", &root, Some(&json!({"count": 50})), NOW_VN),
            "0.25"
        );
        let cut = render_template("{title|truncate:20}", &root, None, NOW_VN);
        assert!(cut.ends_with('…') && cut.chars().count() <= 20, "{cut}");
        assert_eq!(render_template("{status|truncate:20}", &root, None, NOW_VN), "major");

        // 4. tien:=... và xu:... / xu:=... (chia 100 trừ tiền không có số lẻ như VND, JPY, CLP).
        assert_eq!(render_template("{emails.data[0].amount|cents:=emails.data[0].currency}", &root, None, NOW_VN), "$12,50");
        assert_eq!(render_template("{emails.data[3].amount|cents:=emails.data[3].currency}", &root, None, NOW_VN), "50.000 ₫");
        assert_eq!(render_template("{emails.data[3].amount|money:=vnd_cur}", &root, None, NOW_VN), "50.000 ₫");
        assert_eq!(render_template("{jpy_amt|cents:JPY}", &root, None, NOW_VN), "¥1.500");
        assert_eq!(render_template("{clp_amt|cents:CLP}", &root, None, NOW_VN), "4.200 CLP");
    }

    #[test]
    fn pagination_builds_next_pages_merges_arrays_and_caps_at_ten() {
        let toml = r#"
name = "Stripe"
[[field]]
key = "key"
label = "Khoá"
secret = true

[[request]]
name = "emails"
url = "https://api.stripe.com/v1/charges?created[gte]={now|days_ago:30}&limit=100"
headers = { Authorization = "Bearer {field.key}" }
items = "data"
has_more = "{page.has_more}"
next = "&starting_after={page.data[-1].id}&page={page_number}"

[bar]
pieces = [{ number = "{emails.data|count}" }]
"#;
        let spec = Spec::parse("stripe", toml).unwrap();
        let secrets = BTreeMap::from([("key".into(), "sk_test_123".into())]);
        let r1 = spec.prepare_request(0, &Map::new(), &BTreeMap::new(), &secrets, NOW).unwrap().unwrap();
        assert!(r1.uses_secret);
        assert_eq!(
            r1.url,
            format!("https://api.stripe.com/v1/charges?created[gte]={}&limit=100", NOW_UNIX - 30 * 86_400)
        );

        let mut merged = json!({"has_more": true, "data": [{"id": "ch_1"}, {"id": "ch_2"}]});
        let r2 = spec
            .next_page_request(0, 2, &merged, &Map::new(), &BTreeMap::new(), &secrets, NOW)
            .unwrap()
            .expect("phải có trang 2");
        assert!(r2.uses_secret);
        assert!(r2.url.ends_with("&starting_after=ch_2&page=2"));

        let page2 = json!({"has_more": false, "data": [{"id": "ch_3"}]});
        assert_eq!(merge_page(&mut merged, &page2, "data"), 1);
        assert_eq!(merged["data"].as_array().unwrap().len(), 3);

        // has_more = false -> dừng.
        assert!(
            spec.next_page_request(0, 3, &page2, &Map::new(), &BTreeMap::new(), &secrets, NOW)
                .unwrap()
                .is_none()
        );
        // Vượt quá 10 trang -> dừng dù has_more = true.
        assert!(
            spec.next_page_request(0, MAX_PAGES + 1, &merged, &Map::new(), &BTreeMap::new(), &secrets, NOW)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn renders_all_block_types_and_hides_empty_conditionals() {
        let toml = r#"
name = "Thử"
description = "Kiểm thử mọi khối"
group = "Viết code"
icon = "i-node"
interval = 10

[[field]]
key = "package"
label = "Gói"
default = "react"

[[request]]
name = "d"
url = "https://api.example.com/{field.package}"

[bar]
pieces = [
  { number = "{d.total|short}" },
  { dim = "{field.package}" },
  { text = "{d.change|percent}", color = "{d.change|sign}" },
  { line = "d.points", color = "{d.change|sign}" },
]

[[card]]
kind = "big_number"
value = "{d.total|short}"
unit = "lượt"
note = "gói {field.package}"
icon = "i-node"

[[card]]
kind = "tiles"
items = [
  { value = "{d.today|number}", label = "Hôm nay", note = "mới" },
  { value = "{d.total|short}", label = "Tổng" },
]

[[card]]
kind = "heading"
name = "Xu hướng"

[[card]]
kind = "chart"
points = "d.points"
columns = true
labels = ["T2", "T3", "T4"]

[[card]]
kind = "chart"
points = "d.points"
columns = false

[[card]]
kind = "rows"
repeat = "d.items"
limit = 2
title = "{name}"
subtitle = "{symbol|upper}"
value = "{price|money:USD}"
color = "{change|sign}"
line = "trend"
progress_below = "{price|of_max:d.items.price}"
link = "https://example.com/{symbol}"

[[card]]
kind = "heatmap"
days = "d.heat"

[[card]]
kind = "note"
text = "{d.hidden}"
when = "{d.hidden}"

[[card]]
kind = "note"
text = "Ghi chú hiện"
when = "{field.package}"

[[card]]
kind = "buttons"
items = [
  { name = "Mở trang", url = "https://example.com/{field.package}", primary = true },
  { name = "Chép lệnh", copy = "npm i {field.package}" },
  { name = "Độc hại", url = "javascript:alert(1)" },
]
"#;
        let spec = Spec::parse("emails", toml).expect("phải đọc được plugin.toml");
        assert_eq!(spec.interval, 30, "nhịp tối thiểu 30 giây");
        assert_eq!(spec.icon_ref(), IconRef::Builtin("i-node"));

        let mut data = Map::new();
        data.insert(
            "d".into(),
            json!({
                "total": 1_500_000,
                "today": 42_000,
                "change": 3.2,
                "points": [10, 20, 40],
                "heat": [0, 2, 5],
                "hidden": "",
                "items": [
                    {"name": "Một", "symbol": "a", "price": 100.0, "change": 1.5, "trend": [10, 20]},
                    {"name": "Hai", "symbol": "b", "price": 50.0, "change": -2.0, "trend": [20, 10]},
                    {"name": "Ba", "symbol": "c", "price": 10.0, "change": 0.0, "trend": [1, 1]}
                ]
            }),
        );

        let face = spec.render(&data, &BTreeMap::new(), NOW);
        assert_eq!(face.chip.len(), 4);
        assert_eq!(face.chip[0], Bit::Number("1,5 Tr".into()));
        assert_eq!(face.chip[1], Bit::Text("react".into(), Tone::Muted));
        assert_eq!(face.chip[2], Bit::Text("3,2%".into(), Tone::Good));
        assert_eq!(face.chip[3], Bit::Line(vec![0.0, 1.0 / 3.0, 1.0], Tone::Good));

        assert_eq!(face.card.len(), 9);
        assert!(matches!(&face.card[0], Block::Hero(h) if h.value == "1,5 Tr" && h.unit == "lượt" && h.mark == Mark::Glyph(Glyph::Icon("i-node"))));
        assert!(matches!(&face.card[1], Block::Tiles(t) if t.len() == 2 && t[0].value == "42.000" && t[0].note == "mới"));
        assert_eq!(face.card[2], Block::Section("Xu hướng".into()));
        assert!(matches!(&face.card[3], Block::Chart(c) if c.bars && c.points == [0.25, 0.5, 1.0] && c.labels == ["T2", "T3", "T4"]));
        assert!(matches!(&face.card[4], Block::Chart(c) if !c.bars && c.points == [0.0, 1.0 / 3.0, 1.0]));
        let Block::Lines(lines) = &face.card[5] else { panic!("phải là Lines") };
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].title, "Một");
        assert_eq!(lines[0].sub, "A");
        assert_eq!(lines[0].value, "$100,00");
        assert_eq!(lines[0].tone, Tone::Good);
        assert_eq!(lines[0].spark, [0.0, 1.0]);
        assert_eq!(lines[0].track, Track::Under(1.0));
        assert_eq!(lines[0].action, Some(Action::Url("https://example.com/a".into())));
        assert_eq!(lines[1].tone, Tone::Bad);
        assert_eq!(lines[1].track, Track::Under(0.5));

        assert_eq!(face.card[6], Block::Heat(vec![0, 2, 5]));
        assert_eq!(face.card[7], Block::Note("Ghi chú hiện".into()));
        let Block::Buttons(btns) = &face.card[8] else { panic!("phải là Buttons") };
        assert_eq!(btns.len(), 2);
        assert_eq!(btns[0].action, Action::Url("https://example.com/react".into()));
        assert!(btns[0].main);
        assert_eq!(btns[1].action, Action::Copy("npm i react".into()));
        assert!(!btns[1].main);
    }

    #[test]
    fn command_json_fills_card_bar_and_env() {
        let toml = r#"
name = "Script"
command = ["python", "main.py"]

[[field]]
key = "api_key"
label = "Khoá"
secret = true

[[field]]
key = "username"
label = "Tên"
default = "pilune"
"#;
        let spec = Spec::parse("script", toml).unwrap();
        assert_eq!(spec.command_display(), "python main.py");
        let cfg = BTreeMap::new();
        let secrets = BTreeMap::from([("api_key".into(), "s3cr3t".into())]);
        let env = spec.env_vars(&cfg, &secrets);
        assert!(env.contains(&("PILUNE_API_KEY".into(), "s3cr3t".into())));
        assert!(env.contains(&("PILUNE_USERNAME".into(), "pilune".into())));

        let mut data = Map::new();
        data.insert(
            "command".into(),
            json!({
                "bar": [{ "number": "42" }, { "dim": "mục" }],
                "card": [
                    { "kind": "big_number", "value": "42", "note": "giữ nguyên {ngoặc}" },
                    { "kind": "chart", "points": [5, 10], "columns": true },
                    { "kind": "buttons", "items": [{ "name": "Chép", "copy": "abc" }, { "name": "Lạ", "url": "file:///C:/x" }] }
                ]
            }),
        );
        let face = spec.render(&data, &cfg, NOW);
        assert_eq!(face.chip, vec![Bit::Number("42".into()), Bit::Text("mục".into(), Tone::Muted)]);
        assert_eq!(face.card.len(), 3);
        assert!(matches!(&face.card[0], Block::Hero(h) if h.note == "giữ nguyên {ngoặc}"));
        assert!(matches!(&face.card[1], Block::Chart(c) if c.bars && c.points == [0.5, 1.0]));
        assert!(matches!(&face.card[2], Block::Buttons(b) if b.len() == 1 && b[0].action == Action::Copy("abc".into())));
    }

    #[test]
    fn sequential_requests_and_missing_data_never_panic() {
        let toml = r#"
name = "Chuỗi"
[[request]]
name = "first"
url = "https://api.example.com/user"
[[request]]
name = "second"
url = "https://api.example.com/org/{first.org_id}"
method = "POST"
body = '{"org":"{first.org_id}"}'
[bar]
pieces = [{ number = "{second.count|short}" }]
[[card]]
kind = "big_number"
value = "{second.count|short}"
[[card]]
kind = "chart"
points = "second.missing"
[[card]]
kind = "rows"
repeat = "second.missing"
title = "{x}"
"#;
        let spec = Spec::parse("chuoi", toml).unwrap();
        let mut prev = Map::new();
        prev.insert("first".into(), json!({"org_id": "team-1"}));
        let req2 = spec.prepare_request(1, &prev, &BTreeMap::new(), &BTreeMap::new(), NOW).unwrap().unwrap();
        assert_eq!(req2.method, "POST");
        assert_eq!(req2.url, "https://api.example.com/org/team-1");
        assert_eq!(req2.body.as_deref(), Some(r#"{"org":"team-1"}"#));
        assert!(!req2.uses_secret);

        let empty = spec.render(&Map::new(), &BTreeMap::new(), NOW);
        assert!(empty.chip.is_empty());
        assert!(empty.card.is_empty());
    }

    #[test]
    fn security_rules_enforce_https_fixed_host_and_secret_isolation() {
        let bad_http = r#"
name = "X"
[[request]]
name = "a"
url = "http://api.example.com/v1"
"#;
        assert!(Spec::parse("x", bad_http).is_err());

        let ok_local = r#"
name = "Local"
[[request]]
name = "a"
url = "http://localhost:8080/status"
"#;
        assert!(Spec::parse("local", ok_local).is_ok());

        let dyn_host = r#"
name = "Dyn"
[[field]]
key = "host"
label = "Máy chủ"
[[request]]
name = "a"
url = "https://{field.host}/api"
"#;
        assert!(Spec::parse("dyn", dyn_host).is_err());

        let ok_domain = r#"
name = "SelfHost"
[[field]]
key = "host"
label = "Máy chủ"
is_host = true
[[request]]
name = "a"
url = "https://{field.host}/api/stats"
"#;
        let spec = Spec::parse("sh", ok_domain).unwrap();
        let good_cfg = BTreeMap::from([("host".into(), "plausible.my.dev".into())]);
        assert_eq!(spec.hosts(&good_cfg), vec!["plausible.my.dev"]);
        let req = spec.prepare_request(0, &Map::new(), &good_cfg, &BTreeMap::new(), NOW).unwrap().unwrap();
        assert_eq!(req.url, "https://plausible.my.dev/api/stats");
        let evil_cfg = BTreeMap::from([("host".into(), "evil.com/x?y=".into())]);
        assert!(spec.prepare_request(0, &Map::new(), &evil_cfg, &BTreeMap::new(), NOW).is_err());

        let secret_in_ui = r#"
name = "Leak"
[[field]]
key = "tok"
label = "Token"
secret = true
[[request]]
name = "a"
url = "https://api.example.com/me"
headers = { Authorization = "Bearer {field.tok}" }
[bar]
pieces = [{ text = "{field.tok}" }]
"#;
        assert!(Spec::parse("leak", secret_in_ui).is_err());

        let secret_in_cmd = r#"
name = "LeakCmd"
command = ["python", "main.py", "{field.tok}"]
[[field]]
key = "tok"
label = "Token"
secret = true
"#;
        assert!(Spec::parse("leakcmd", secret_in_cmd).is_err());

        let ok_secret = r#"
name = "Auth"
[[field]]
key = "tok"
label = "Token"
secret = true
[[request]]
name = "a"
url = "https://api.example.com/me"
headers = { Authorization = "Bearer {field.tok}" }
[bar]
pieces = [{ text = "{a.user}" }]
"#;
        let spec = Spec::parse("auth", ok_secret).unwrap();
        let secrets = BTreeMap::from([("tok".into(), "sk-live-secret-9999".into())]);
        let (fields, needs) = spec.effective_fields(&BTreeMap::new(), &secrets);
        assert!(!needs);
        assert!(!fields[0].value.is_empty());
        assert!(!fields[0].value.contains("sk-live-secret-9999"));
        let req = spec.prepare_request(0, &Map::new(), &BTreeMap::new(), &secrets, NOW).unwrap().unwrap();
        assert!(req.uses_secret);
        assert_eq!(req.headers, vec![("Authorization".into(), "Bearer sk-live-secret-9999".into())]);

        let cleaned = sanitize_error(
            "lỗi gọi https://api.example.com/me?key=sk-live-secret-9999 với Bearer sk-live-secret-9999",
            &["sk-live-secret-9999"],
        );
        assert!(!cleaned.contains("sk-live-secret-9999"));
        assert!(!cleaned.contains("https://"));

        assert!(is_safe_action_url("https://example.com/a?b=1"));
        assert!(is_safe_action_url("http://localhost:3000"));
        assert!(!is_safe_action_url("file:///C:/Windows/win.ini"));
        assert!(!is_safe_action_url("javascript:alert(1)"));
        assert!(!is_safe_action_url("ms-settings:about"));
        assert!(!is_safe_action_url("https://evil.com/\nfoo"));

        assert!(is_safe_icon_path("icon.png"));
        assert!(is_safe_icon_path("assets/logo.PNG"));
        assert!(!is_safe_icon_path("../secret.png"));
        assert!(!is_safe_icon_path("C:\\a.png"));
        assert!(!is_safe_icon_path("icon.svg"));

        assert_eq!(next_delay(21600, 3), 21600);
        assert_eq!(next_delay(30, 0), 30);
        assert_eq!(next_delay(30, 1), 60);
        assert_eq!(next_delay(30, 2), 120);
        assert_eq!(next_delay(30, 10), 3600);
        assert_eq!(next_delay(10, 0), 30);
    }

    #[test]
    fn reverse_arithmetic_numeric_strings_and_allow_error_requests() {
        let root = json!({
            "price": [
                {"close": "345.67"},
                {"close": "340.00"},
                {"close": "330.50"}
            ],
            "base": "100.5",
            "step": "2.5"
        });
        assert_eq!(
            eval_pipeline("price.close|reverse", &root, None, NOW),
            json!(["330.50", "340.00", "345.67"])
        );
        assert_eq!(render_template("{price[0].close|subtract:=price[-1].close|number:2}", &root, None, NOW), "15,17");
        assert_eq!(render_template("{base|add:9.5|number}", &root, None, NOW), "110");
        assert_eq!(render_template("{base|add:=step|number}", &root, None, NOW), "103");
        assert_eq!(render_template("{base|multiply:2|number}", &root, None, NOW), "201");
        assert_eq!(render_template("{base|multiply:=step|number:2}", &root, None, NOW), "251,25");
        assert_eq!(render_template("{base|divide:=step|number:1}", &root, None, NOW), "40,2");

        let toml = r#"
name = "Twelve"
[[field]]
key = "ma1"
label = "Mã 1"
default = "AAPL"
[[field]]
key = "symbol2"
label = "Mã 2"
optional = true
[[request]]
name = "a"
url = "https://api.twelvedata.com/time_series?symbol={field.ma1}"
[[request]]
name = "b"
url = "https://api.twelvedata.com/time_series?symbol={field.symbol2}"
when = "{field.symbol2}"
allow_error = true
[[card]]
kind = "chart"
points = "a.values.close|reverse"
columns = false
"#;
        let spec = Spec::parse("twelve", toml).unwrap();
        assert!(!spec.requests[0].allow_error);
        assert!(spec.requests[1].allow_error);
        // symbol2 trống -> bước 2 trả Ok(None) (bỏ qua, không lỗi).
        assert!(spec.prepare_request(1, &Map::new(), &BTreeMap::new(), &BTreeMap::new(), NOW).unwrap().is_none());
        let cfg = BTreeMap::from([("symbol2".into(), "MSFT".into())]);
        assert!(spec.prepare_request(1, &Map::new(), &cfg, &BTreeMap::new(), NOW).unwrap().is_some());

        // Mảng chuỗi số vẽ được biểu đồ đường sau |reverse.
        let mut data = Map::new();
        data.insert("a".into(), json!({"values": [{"close": "40.0"}, {"close": "20.0"}, {"close": "10.0"}]}));
        let face = spec.render(&data, &BTreeMap::new(), NOW);
        assert!(matches!(&face.card[0], Block::Chart(c) if !c.bars && c.points == [0.0, 1.0 / 3.0, 1.0]));
    }

    #[test]
    fn daily_history_records_overwrites_trims_90_days_and_resets_on_input_change() {
        // Ô bí mật không được đưa vào [[remember]].
        let bad = r#"
name = "X"
[[field]]
key = "key"
secret = true
[[request]]
name = "u"
url = "https://api.x.com/2/users/by/username/a"
headers = { Authorization = "Bearer {field.key}" }
[[remember]]
name = "followers"
value = "{field.key}"
"#;
        assert!(Spec::parse("x-bad", bad).is_err());

        let toml = r#"
name = "X"
[[request]]
name = "u"
url = "https://api.x.com/2/users/by/username/a"
[[remember]]
name = "followers"
value = "{u.followers}"
[bar]
pieces = [
  { number = "{u.followers|short}" },
  { text = "{remember.followers[-1].value|subtract:=remember.followers[0].value|number:+}", color = "{remember.followers[-1].value|subtract:=remember.followers[0].value|sign}", when = "{remember.followers[1].date}" },
]
[[card]]
kind = "chart"
points = "remember.followers.value"
labels = ["{remember.followers[0].date|date}", "Hôm nay"]
"#;
        let spec = Spec::parse("x", toml).unwrap();
        assert_eq!(spec.keeps.len(), 1);
        assert_eq!(spec.keeps[0].name, "followers");

        let mut hist = History::default();
        let cfg = BTreeMap::new();

        // Ngày 1: ghi 100, sau đó đọc lại trong cùng ngày -> ghi đè thành 120.
        let mut d1 = Map::new();
        d1.insert("u".into(), json!({"followers": 100}));
        assert!(hist.record(&spec, &d1, &cfg, 111, NOW));
        assert_eq!(hist.day["followers"].len(), 1);
        assert_eq!(hist.day["followers"][0].value, 100.0);

        d1.insert("u".into(), json!({"followers": 120}));
        assert!(hist.record(&spec, &d1, &cfg, 111, Now { unix: NOW.unix + 3_600, tz: 0 }));
        assert_eq!(hist.day["followers"].len(), 1);
        assert_eq!(hist.day["followers"][0].value, 120.0);
        // Giá trị không đổi trong ngày thì không cần ghi lại.
        assert!(!hist.record(&spec, &d1, &cfg, 111, Now { unix: NOW.unix + 7_200, tz: 0 }));

        // Qua ngày 2: giữ ngày 1 (cũ trước) và thêm ngày 2.
        let day2 = Now::utc(NOW.unix + 86_400);
        let mut d2 = Map::new();
        d2.insert("u".into(), json!({"followers": 170}));
        assert!(hist.record(&spec, &d2, &cfg, 111, day2));
        assert_eq!(hist.day["followers"].len(), 2);
        assert_eq!(hist.day["followers"][0].date, "2026-12-25");
        assert_eq!(hist.day["followers"][1].date, "2026-12-26");

        // Dựng giao diện dùng `remember.followers` để tính chênh lệch và vẽ biểu đồ.
        d2.insert("remember".into(), hist.to_value());
        let face = spec.render(&d2, &cfg, day2);
        assert_eq!(face.chip[1], Bit::Text("+50".into(), Tone::Good));
        assert!(matches!(&face.card[0], Block::Chart(c) if c.points == [0.0, 1.0] && c.labels == ["25/12", "Hôm nay"]));

        // 95 ngày liên tiếp -> chỉ giữ đúng 90 ngày gần nhất.
        let mut hist90 = History::default();
        for i in 0..95_i64 {
            let mut d = Map::new();
            d.insert("u".into(), json!({"followers": 1000 + i}));
            hist90.record(&spec, &d, &cfg, 111, Now::utc(NOW.unix + i * 86_400));
        }
        assert_eq!(hist90.day["followers"].len(), MAX_HISTORY_DAYS);
        assert_eq!(hist90.day["followers"].first().unwrap().value, 1005.0);
        assert_eq!(hist90.day["followers"].last().unwrap().value, 1094.0);

        // Đổi tài khoản (sig khác) -> bỏ toàn bộ lịch sử cũ.
        let mut d_new = Map::new();
        d_new.insert("u".into(), json!({"followers": 50}));
        assert!(hist90.record(&spec, &d_new, &cfg, 222, Now::utc(NOW.unix + 95 * 86_400)));
        assert_eq!(hist90.sig, 222);
        assert_eq!(hist90.day["followers"].len(), 1);
        assert_eq!(hist90.day["followers"][0].value, 50.0);
    }

    #[test]
    fn oauth_requires_fixed_https_and_secret() {
        let src = r#"
name = "Ví dụ"
[[field]]
key = "k"
secret = true
[login]
server = "https://example.org"
scopes = ["read"]
field = "k"
[[request]]
name = "stats"
url = "https://api.example.org/"
headers = { Authorization = "Bearer {field.k}" }
"#;
        assert!(Spec::parse("demo", src).is_ok());
        for bad in ["http://localhost", "https://{field.k}", "https://host/?a={field.k}"] {
            assert!(Spec::parse("demo", &src.replace("https://example.org", bad)).is_err());
        }
        assert!(Spec::parse("demo", &src.replace("secret = true", "secret = false")).is_err());
        assert!(Spec::parse("demo", &src.replace("https://api.example.org/", "http://localhost/")).is_err());
    }

    #[test]
    fn google_service_account_spec_isolates_token_and_url_filter_encodes_segment() {
        // Ô khoá Google phải là ô bí mật.
        let non_secret = r#"
name = "GSC"
[[field]]
key = "key_json"
[google]
key = "key_json"
scopes = ["https://www.googleapis.com/auth/webmasters.readonly"]
[[request]]
name = "t"
url = "https://searchconsole.googleapis.com/webmasters/v3/sites/a/searchAnalytics/query"
"#;
        assert!(Spec::parse("gsc-bad", non_secret).is_err());

        // Không được đưa {google.token} lên thanh, thẻ hay [[remember]].
        let leak_bar = r#"
name = "GSC"
[[field]]
key = "key_json"
secret = true
[google]
key = "key_json"
scopes = ["https://www.googleapis.com/auth/webmasters.readonly"]
[[request]]
name = "t"
url = "https://searchconsole.googleapis.com/webmasters/v3/sites/a/searchAnalytics/query"
[bar]
pieces = [{ text = "{google.token}" }]
"#;
        assert!(Spec::parse("gsc-leak", leak_bar).is_err());

        let leak_keep = r#"
name = "GSC"
[[field]]
key = "key_json"
secret = true
[google]
key = "key_json"
scopes = ["https://www.googleapis.com/auth/webmasters.readonly"]
[[request]]
name = "t"
url = "https://searchconsole.googleapis.com/webmasters/v3/sites/a/searchAnalytics/query"
[[remember]]
name = "x"
value = "{google.token}"
"#;
        assert!(Spec::parse("gsc-leak-keep", leak_keep).is_err());

        let ok = r#"
name = "Search Console"
[[field]]
key = "key_json"
secret = true
[[field]]
key = "site"
[google]
key = "key_json"
scopes = ["https://www.googleapis.com/auth/webmasters.readonly"]
[[request]]
name = "totals"
method = "POST"
url = "https://searchconsole.googleapis.com/webmasters/v3/sites/{field.site|url}/searchAnalytics/query"
headers = { Authorization = "Bearer {google.token}", Content-Type = "application/json" }
body = '{"startDate":"2026-12-01","endDate":"2026-12-25"}'
[bar]
pieces = [{ number = "{totals.rows[0].clicks|number}" }]
[[card]]
kind = "chart"
points = "ga.rows.metricValues.value|flatten"
[[card]]
kind = "buttons"
items = [{ name = "Mở", url = "https://search.google.com/search-console?resource_id={field.site|url}" }]
"#;
        assert!(Spec::parse("other", &ok.replace("searchconsole.googleapis.com", "example.org")).is_err());
        let spec = Spec::parse("search-console", ok).unwrap();
        let g = spec.google.as_ref().expect("phải có cấu hình google");
        assert_eq!(g.key_field, "key_json");
        let private = BTreeMap::from([(g.key_field.clone(), "private-json".to_string())]);
        assert!(!spec.env_vars(&BTreeMap::new(), &private).iter().any(|(_, v)| v == "private-json"));
        let root = spec.request_root(&Map::new(), &BTreeMap::new(), &private, None, NOW);
        assert!(!Value::Object(root).to_string().contains("private-json"));
        assert_eq!(g.scopes, vec!["https://www.googleapis.com/auth/webmasters.readonly"]);
        let hosts = spec.hosts(&BTreeMap::new());
        assert!(hosts.iter().any(|h| h == "searchconsole.googleapis.com"));
        assert!(hosts.iter().any(|h| h == "oauth2.googleapis.com"));

        let cfg = BTreeMap::from([("site".into(), "https://example.com/".into())]);
        let req = spec
            .prepare_request_with_google(0, &Map::new(), &cfg, &BTreeMap::new(), Some("ya29.tok_secret"), NOW)
            .unwrap()
            .unwrap();
        assert!(req.uses_secret, "token Google phải kích hoạt SameHost redirect như bí mật");
        assert_eq!(
            req.url,
            "https://searchconsole.googleapis.com/webmasters/v3/sites/https%3A%2F%2Fexample.com%2F/searchAnalytics/query"
        );
        assert!(req.headers.contains(&("Authorization".into(), "Bearer ya29.tok_secret".into())));

        // Kiểm tra lọc url trong nút và chiếu khoá qua mảng lồng nhau cho GA4.
        let mut data = Map::new();
        data.insert("google".into(), json!({"token": "ya29.tok_secret"}));
        data.insert("totals".into(), json!({"rows": [{"clicks": 42}]}));
        data.insert(
            "ga".into(),
            json!({"rows": [
                {"metricValues": [{"value": "10"}]},
                {"metricValues": [{"value": "30"}]}
            ]}),
        );
        let face = spec.render(&data, &cfg, NOW);
        assert!(matches!(&face.card[0], Block::Chart(c) if c.points == [0.0, 1.0]));
        assert!(matches!(
            &face.card[1],
            Block::Buttons(b) if b[0].action == Action::Url("https://search.google.com/search-console?resource_id=https%3A%2F%2Fexample.com%2F".into())
        ));
    }
}
