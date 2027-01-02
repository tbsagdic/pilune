//! Lấy một địa chỉ web bằng WinHTTP. Dùng cho theo dõi server và tải hình nền.

use pilune_core::t;
use std::ffi::c_void;
use std::io;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
use windows::Win32::Networking::WinHttp::{
    ERROR_WINHTTP_TIMEOUT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ADDREQ_FLAG_ADD,
    WINHTTP_ADDREQ_FLAG_REPLACE, WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH,
    WINHTTP_DECOMPRESSION_FLAG_GZIP, WINHTTP_DISABLE_AUTHENTICATION, WINHTTP_DISABLE_COOKIES, WINHTTP_FLAG_SECURE,
    WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_OPTION_AUTOLOGON_POLICY, WINHTTP_OPTION_DECOMPRESSION,
    WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_OPTION_RECEIVE_RESPONSE_TIMEOUT,
    WINHTTP_OPTION_RECEIVE_TIMEOUT, WINHTTP_OPTION_REDIRECT_POLICY,
    WINHTTP_OPTION_REDIRECT_POLICY_NEVER, WINHTTP_QUERY_ETAG, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_LOCATION,
    WINHTTP_QUERY_STATUS_CODE, WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
    WinHttpSetTimeouts,
};
use windows::core::PCWSTR;

const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64)";
const MAX_REDIRECTS: usize = 5;

pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
    /// Dấu của nội dung, gửi lại bằng `If-None-Match` để hỏi có gì mới không.
    pub etag: Option<String>,
    pub retry_after: Option<String>,
    pub rate_reset: Option<String>,
    pub mcp_session: Option<String>,
}

/// Chính sách đi theo mã chuyển hướng 3xx.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Redirects {
    /// Tự đi theo chuyển hướng (WinHTTP vẫn chặn hạ cấp HTTPS xuống HTTP).
    Follow,
    /// Chỉ đi theo chuyển hướng trong cùng tên miền và cổng; khác tên miền thì báo lỗi.
    SameHost,
    Never,
}

/// Một tiêu đề dạng chữ của câu trả lời, ví dụ [`WINHTTP_QUERY_LOCATION`].
fn query_text(req: *mut c_void, which: u32) -> Option<String> {
    query_named(req, which, PCWSTR::null())
}

fn query_named(req: *mut c_void, which: u32, name: PCWSTR) -> Option<String> {
    let mut bytes = 0u32;
    let mut idx = 0u32;
    // SAFETY: Truy vấn độ dài chuỗi tiêu đề từ handle yêu cầu đã nhận phản hồi.
    let err = unsafe {
        WinHttpQueryHeaders(req, which, name, None, &mut bytes, &mut idx)
    };
    if let Err(e) = err
        && e.code() != ERROR_INSUFFICIENT_BUFFER.to_hresult()
    {
        return None;
    }
    if bytes == 0 || bytes > 16_384 {
        return None;
    }
    let mut buf = vec![0u16; (bytes as usize).div_ceil(2)];
    let mut idx = 0u32;
    // SAFETY: `buf` đủ ít nhất `bytes` byte cho chuỗi UTF-16 của tiêu đề.
    unsafe {
        WinHttpQueryHeaders(
            req,
            which,
            name,
            Some(buf.as_mut_ptr().cast()),
            &mut bytes,
            &mut idx,
        )
    }
    .ok()?;
    let n = (bytes as usize / 2).min(buf.len());
    let s = String::from_utf16_lossy(&buf[..n]);
    let trimmed = s.trim_end_matches('\0').trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

pub(crate) fn resolve_redirect(cur: &ParsedUrl, loc: &str) -> io::Result<ParsedUrl> {
    let scheme = if cur.secure { "https" } else { "http" };
    let base = cur.target.split('?').next().unwrap_or("/");
    let full = if loc.starts_with('?') {
        format!("{scheme}://{}{base}{loc}", cur.host_display())
    } else if loc.starts_with('#') || loc.is_empty() {
        cur.to_url()
    } else if loc.split(['/', '?', '#']).next().is_some_and(|part| part.contains(':')) {
        loc.to_string()
    } else if let Some(rest) = loc.strip_prefix("//") {
        format!("{scheme}://{rest}")
    } else if loc.starts_with('/') {
        format!("{scheme}://{}{loc}", cur.host_display())
    } else {
        let dir = base.rsplit_once('/').map_or("", |(d, _)| d);
        format!("{scheme}://{}{dir}/{loc}", cur.host_display())
    };
    parse_url(&full)
}

/// Gửi yêu cầu HTTP với phương thức, tiêu đề và nội dung tuỳ chọn.
/// Chặn tới khi xong hoặc quá `timeout` cho cả lần gọi; quá `limit` byte là lỗi.
pub fn send(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    limit: usize,
    timeout: Duration,
    redirects: Redirects,
) -> io::Result<Reply> {
    stream(method, url, headers, body, limit, timeout, redirects, |_, _| Ok(()))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn stream(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    limit: usize,
    timeout: Duration,
    redirects: Redirects,
    receive: impl FnMut(u16, &[u8]) -> io::Result<()>,
) -> io::Result<Reply> {
    stream_checked(&mut Session::open()?, method, url, headers, body, limit, timeout, redirects, None, receive)
}

/// GET một địa chỉ và kiểm tra cả URL đầu lẫn mọi đích chuyển hướng 3xx bằng `allow`.
pub fn get_allowed(
    url: &str,
    headers: &[(&str, &str)],
    limit: usize,
    timeout: Duration,
    allow: &dyn Fn(&str) -> bool,
) -> io::Result<Reply> {
    Session::open()?.get_allowed(url, headers, limit, timeout, allow, &|| false)
}

const LEAGUE_URL: &str = "https://127.0.0.1:2999/liveclientdata/allgamedata";

pub(crate) fn league_data() -> io::Result<Reply> {
    stream_checked(&mut Session::new(true)?, "GET", LEAGUE_URL, &[], None, 2 * 1024 * 1024,
        Duration::from_millis(850), Redirects::Never, None, |_, _| Ok(()))
}

/// Một phiên cho một chuỗi yêu cầu đồng bộ. Đóng kết nối trước khi trả phiên.
pub(crate) struct Session {
    league: bool,
    discard: bool,
    connection: Option<(ParsedUrl, HInternet)>,
    session: HInternet,
}

impl Session {
    pub(crate) fn open() -> io::Result<Self> {
        Self::new(false)
    }

    fn new(league: bool) -> io::Result<Self> {
        let ua = wide(USER_AGENT);
        // SAFETY: Chuỗi UTF-16 kết thúc NUL hợp lệ suốt lời gọi WinHttpOpen đồng bộ.
        let session = HInternet(unsafe {
            WinHttpOpen(
                PCWSTR(ua.as_ptr()),
                if league { windows::Win32::Networking::WinHttp::WINHTTP_ACCESS_TYPE_NO_PROXY } else { WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY },
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            )
        });
        if session.0.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { connection: None, session, league, discard: false })
    }

    /// Answers go to `receive` only, without a copy in memory or a limit on their size.
    pub(crate) fn discarding(mut self) -> Self {
        self.discard = true;
        self
    }

    fn connect(&mut self, cur: &ParsedUrl) -> io::Result<&HInternet> {
        if self.connection.as_ref().is_some_and(|(prev, _)| {
            prev.secure == cur.secure && prev.port == cur.port && prev.host.eq_ignore_ascii_case(&cur.host)
        }) {
            return Ok(&self.connection.as_ref().unwrap().1);
        }
        let host = wide(&cur.host);
        // SAFETY: `self.session.0` hợp lệ và `host` kết thúc bằng NUL.
        let connect = HInternet(unsafe { WinHttpConnect(self.session.0, PCWSTR(host.as_ptr()), cur.port, 0) });
        if connect.0.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(&self.connection.insert((cur.clone(), connect)).1)
    }

    pub(crate) fn get_allowed(
        &mut self,
        url: &str,
        headers: &[(&str, &str)],
        limit: usize,
        timeout: Duration,
        allow: &dyn Fn(&str) -> bool,
        cancelled: &dyn Fn() -> bool,
    ) -> io::Result<Reply> {
        if !allow(url) {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, t!("tên miền không được phép", "Domain blocked")));
        }
        stream_checked(self, "GET", url, headers, None, limit, timeout, Redirects::SameHost, Some(allow), |_, _| {
            if cancelled() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            Ok(())
        })
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn stream_checked(
    session: &mut Session,
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    limit: usize,
    timeout: Duration,
    redirects: Redirects,
    allow_redirect: Option<&dyn Fn(&str) -> bool>,
    mut receive: impl FnMut(u16, &[u8]) -> io::Result<()>,
) -> io::Result<Reply> {
    if method.is_empty() || !method.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, t!("phương thức HTTP không hợp lệ", "Invalid HTTP method")));
    }
    for (k, v) in headers {
        if k.is_empty()
            || k.bytes().any(|b| b <= 0x20 || b == b':' || b == 0x7f)
            || v.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0)
        {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, t!("tiêu đề HTTP không hợp lệ", "Invalid HTTP header")));
        }
    }
    let orig = parse_url(url)?;
    if timeout.is_zero() {
        return Err(io::Error::new(io::ErrorKind::TimedOut, t!("hết hạn kết nối", "Connection timed out")));
    }
    let deadline = Instant::now() + timeout;

    let mut cur = orig.clone();
    let mut cur_method = method;
    let mut cur_body = body;

    for hop in 0..=MAX_REDIRECTS {
        let connect = session.connect(&cur)?;

        let verb = wide(cur_method);
        let target = wide(&cur.target);
        let flags = if cur.secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        // SAFETY: `connect.0` hợp lệ, `verb` và `target` kết thúc bằng NUL.
        let req = HInternet(unsafe {
            WinHttpOpenRequest(
                connect.0,
                PCWSTR(verb.as_ptr()),
                PCWSTR(target.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                flags,
            )
        });
        if req.0.is_null() {
            return Err(io::Error::last_os_error());
        }

        // Không lưu hay gửi cookie, không tự đăng nhập bằng tài khoản Windows, và giữ kiểm tra chứng chỉ mặc định.
        set_u32(req.0, WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION)?;
        set_u32(req.0, WINHTTP_OPTION_AUTOLOGON_POLICY, WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH)?;
        // Không bật deflate: WinHTTP hỏng (`E_ABORT`) khi server trả deflate kèm đầu zlib, như Open-Meteo.
        let _ = set_u32(req.0, WINHTTP_OPTION_DECOMPRESSION, WINHTTP_DECOMPRESSION_FLAG_GZIP);
        if redirects != Redirects::Follow {
            set_u32(req.0, WINHTTP_OPTION_REDIRECT_POLICY, WINHTTP_OPTION_REDIRECT_POLICY_NEVER)?;
        }

        // Riot signs the game's local certificate itself and issues it to another name. The address is fixed to this PC,
        // and this proxy-free session never follows redirects.
        if session.league {
            use windows::Win32::Networking::WinHttp::{WINHTTP_OPTION_SECURITY_FLAGS, SECURITY_FLAG_IGNORE_CERT_CN_INVALID, SECURITY_FLAG_IGNORE_UNKNOWN_CA};
            if body.is_some() || url != LEAGUE_URL || redirects != Redirects::Never || !headers.is_empty() || method != "GET" {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            set_u32(req.0, WINHTTP_OPTION_SECURITY_FLAGS, SECURITY_FLAG_IGNORE_UNKNOWN_CA | SECURITY_FLAG_IGNORE_CERT_CN_INVALID)?;
        }

        for (k, v) in headers {
            let line: Vec<u16> = format!("{k}: {v}\r\n").encode_utf16().collect();
            // SAFETY: `req.0` hợp lệ và `line` là lát cắt UTF-16 có độ dài đúng.
            unsafe {
                WinHttpAddRequestHeaders(req.0, &line, WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE)
            }
            .map_err(|e| map_win_err(e, deadline))?;
        }

        let body_slice = cur_body.unwrap_or(&[]);
        let body_len = u32::try_from(body_slice.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, t!("nội dung gửi quá lớn", "Body too large")))?;
        let body_ptr = (!body_slice.is_empty()).then(|| body_slice.as_ptr().cast::<c_void>());

        apply_timeouts(req.0, deadline)?;
        // SAFETY: `req.0` hợp lệ và `body_ptr` sống suốt lời gọi WinHttpSendRequest đồng bộ.
        unsafe { WinHttpSendRequest(req.0, None, body_ptr, body_len, body_len, 0) }
            .map_err(|e| map_win_err(e, deadline))?;
        apply_timeouts(req.0, deadline)?;
        // SAFETY: `req.0` đã gửi yêu cầu thành công.
        unsafe { WinHttpReceiveResponse(req.0, std::ptr::null_mut()) }.map_err(|e| map_win_err(e, deadline))?;
        let _ = remaining_ms(deadline)?;

        let mut status = 0u32;
        let mut len = size_of::<u32>() as u32;
        let mut idx = 0u32;
        // SAFETY: `status` đủ 4 byte khớp `WINHTTP_QUERY_FLAG_NUMBER`, `len` và `idx` hợp lệ.
        unsafe {
            WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some((&raw mut status).cast()),
                &mut len,
                &mut idx,
            )
        }
        .map_err(|e| map_win_err(e, deadline))?;
        let status = status as u16;

        if (redirects == Redirects::SameHost || allow_redirect.is_some()) && matches!(status, 301..=303 | 307 | 308) {
            if hop == MAX_REDIRECTS {
                return Err(io::Error::other(t!("quá nhiều chuyển hướng", "Too many redirects")));
            }
            let Some(loc) = query_text(req.0, WINHTTP_QUERY_LOCATION) else {
                return Err(io::Error::new(io::ErrorKind::InvalidData, t!("chuyển hướng thiếu địa chỉ", "Missing redirect URL")));
            };
            #[cfg(test)]
            if allow_redirect.is_some() {
                eprintln!("  chuyển hướng {status} sau {} ms", timeout.saturating_sub(deadline.saturating_duration_since(Instant::now())).as_millis());
            }
            let next = resolve_redirect(&cur, &loc)?;
            if let Some(allow) = allow_redirect {
                if !allow(&next.to_url()) {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        t!("chuyển hướng sang tên miền không được phép", "Redirect to blocked domain"),
                    ));
                }
            } else if next.secure != orig.secure || next.port != orig.port || !next.host.eq_ignore_ascii_case(&orig.host) {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    t!("chuyển hướng sang tên miền khác", "Cross-domain redirect"),
                ));
            }
            if matches!(status, 301..=303) && !matches!(cur_method, "GET" | "HEAD") {
                cur_method = "GET";
                cur_body = None;
            }
            cur = next;
            continue;
        }

        if limit == 0 {
            return Ok(Reply { status, body: Vec::new(), etag: None, mcp_session: None, retry_after: None, rate_reset: None });
        }

        let mut resp_body = Vec::new();
        let mut buf = [0u8; 16_384];
        loop {
            let rem = remaining_ms(deadline)?;
            set_u32(req.0, WINHTTP_OPTION_RECEIVE_TIMEOUT, rem)?;
            let mut avail = 0u32;
            // SAFETY: `req.0` đã nhận phản hồi; `avail` là con trỏ ghi hợp lệ.
            unsafe { WinHttpQueryDataAvailable(req.0, &mut avail) }.map_err(|e| map_win_err(e, deadline))?;
            if avail == 0 {
                break;
            }
            // Đọc tối đa phần còn lại của `limit` cộng 1 byte để chặn sớm phản hồi quá lớn.
            let need = limit.saturating_sub(resp_body.len()).saturating_add(1);
            let want = (avail as usize).min(buf.len()).min(need) as u32;
            let rem = remaining_ms(deadline)?;
            set_u32(req.0, WINHTTP_OPTION_RECEIVE_TIMEOUT, rem)?;
            let mut got = 0u32;
            // SAFETY: `buf` chứa ít nhất `want` byte và `got` là con trỏ ghi hợp lệ.
            unsafe { WinHttpReadData(req.0, buf.as_mut_ptr().cast(), want, &mut got) }
                .map_err(|e| map_win_err(e, deadline))?;
            if got == 0 {
                break;
            }
            if resp_body.len().saturating_add(got as usize) > limit {
                return Err(io::Error::new(io::ErrorKind::InvalidData, t!("nội dung vượt quá giới hạn", "Content too large")));
            }
            receive(status, &buf[..got as usize])?;
            if !session.discard { resp_body.extend_from_slice(&buf[..got as usize]); }
            if Instant::now() >= deadline {
                return Err(io::Error::new(io::ErrorKind::TimedOut, t!("hết hạn kết nối", "Connection timed out")));
            }
        }
        let mcp_session = if headers.iter().any(|(k, v)| *k == "Accept" && v.contains("text/event-stream")) {
            query_named(req.0, windows::Win32::Networking::WinHttp::WINHTTP_QUERY_CUSTOM, windows::core::w!("Mcp-Session-Id"))
        } else {
            None
        };
        let (retry_after, rate_reset) = if matches!(status, 403 | 429) {
            use windows::Win32::Networking::WinHttp::WINHTTP_QUERY_CUSTOM;
            let header = |name| query_named(req.0, WINHTTP_QUERY_CUSTOM, name);
            (header(windows::core::w!("Retry-After")), header(windows::core::w!("X-RateLimit-Reset")))
        } else {
            (None, None)
        };
        return Ok(Reply { status, body: resp_body, etag: query_text(req.0, WINHTTP_QUERY_ETAG), mcp_session, retry_after, rate_reset });
    }
    Err(io::Error::other(t!("quá nhiều chuyển hướng", "Too many redirects")))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ParsedUrl {
    pub secure: bool,
    pub host: String,
    pub port: u16,
    pub explicit_port: bool,
    pub target: String,
}

impl ParsedUrl {
    pub(crate) fn host_display(&self) -> String {
        if self.explicit_port {
            format!("{}:{}", self.host, self.port)
        } else {
            self.host.clone()
        }
    }

    pub(crate) fn to_url(&self) -> String {
        let scheme = if self.secure { "https" } else { "http" };
        format!("{scheme}://{}{}", self.host_display(), self.target)
    }
}

pub(crate) fn parse_url(url: &str) -> io::Result<ParsedUrl> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidInput, t!("địa chỉ không hợp lệ", "Invalid URL"));
    if url.is_empty() || url.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return Err(invalid());
    }
    let (scheme, rest) = url.split_once("://").ok_or_else(invalid)?;
    let (secure, default_port) = if scheme.eq_ignore_ascii_case("https") {
        (true, 443u16)
    } else if scheme.eq_ignore_ascii_case("http") {
        (false, 80u16)
    } else {
        return Err(invalid());
    };
    let rest = rest.split('#').next().unwrap_or(rest);
    let (authority, target) = match rest.find(['/', '?']) {
        Some(i) if rest.as_bytes()[i] == b'/' => (&rest[..i], rest[i..].to_string()),
        Some(i) => (&rest[..i], format!("/{}", &rest[i..])),
        None => (rest, "/".to_string()),
    };
    if authority.is_empty() || authority.contains('@') || authority.contains('\\') {
        return Err(invalid());
    }
    let (host, port, explicit_port) = if authority.starts_with('[') {
        let end = authority.find(']').ok_or_else(invalid)?;
        if end <= 1 {
            return Err(invalid());
        }
        let h = &authority[..=end];
        let tail = &authority[end + 1..];
        if tail.is_empty() {
            (h, default_port, false)
        } else if let Some(p) = tail.strip_prefix(':') {
            (h, parse_port(p).ok_or_else(invalid)?, true)
        } else {
            return Err(invalid());
        }
    } else if let Some((h, p)) = authority.split_once(':') {
        if h.is_empty() {
            return Err(invalid());
        }
        (h, parse_port(p).ok_or_else(invalid)?, true)
    } else {
        (authority, default_port, false)
    };
    Ok(ParsedUrl { secure, host: host.to_string(), port, explicit_port, target })
}

fn parse_port(s: &str) -> Option<u16> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let p: u16 = s.parse().ok()?;
    (p > 0).then_some(p)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

struct HInternet(*mut c_void);

impl Drop for HInternet {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Handle hợp lệ do WinHTTP cấp và chỉ đóng một lần tại Drop.
            let _ = unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

fn map_win_err(err: windows::core::Error, deadline: Instant) -> io::Error {
    if Instant::now() >= deadline || (err.code().0 as u32 & 0xFFFF) == ERROR_WINHTTP_TIMEOUT {
        io::Error::new(io::ErrorKind::TimedOut, t!("hết hạn kết nối", "Connection timed out"))
    } else {
        io::Error::other(err.to_string())
    }
}

fn remaining_ms(deadline: Instant) -> io::Result<u32> {
    let rem = deadline
        .checked_duration_since(Instant::now())
        .filter(|d| !d.is_zero())
        .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, t!("hết hạn kết nối", "Connection timed out")))?;
    Ok(rem.as_millis().clamp(1, i32::MAX as u128) as u32)
}

fn set_u32(handle: *mut c_void, option: u32, value: u32) -> io::Result<()> {
    let bytes = value.to_ne_bytes();
    // SAFETY: `handle` là HINTERNET hợp lệ và `bytes` dài đúng 4 byte của u32.
    unsafe { WinHttpSetOption(Some(handle), option, Some(&bytes)) }
        .map_err(|e| io::Error::other(e.to_string()))
}

fn apply_timeouts(req: *mut c_void, deadline: Instant) -> io::Result<()> {
    let ms = remaining_ms(deadline)?;
    let ims = ms as i32;
    // SAFETY: `req` là handle yêu cầu WinHTTP hợp lệ; bốn mốc thời gian đều dương.
    unsafe { WinHttpSetTimeouts(req, ims, ims, ims, ims) }.map_err(|e| map_win_err(e, deadline))?;
    let _ = set_u32(req, WINHTTP_OPTION_RECEIVE_RESPONSE_TIMEOUT, ms);
    Ok(())
}

/// Mã hoá phần trăm UTF-8 cho tham số truy vấn URL.
pub fn percent_encode(input: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(input.len());
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0f) as usize] as char);
        }
    }
    out
}

/// GET một địa chỉ `http` hoặc `https`, tự đi theo chuyển hướng. Chặn tới khi xong hoặc quá `timeout` cho cả lần gọi.
/// Nội dung dài hơn `limit` byte là lỗi, còn `limit` bằng 0 thì chỉ đọc mã trả lời.
pub fn get(url: &str, limit: usize, timeout: Duration) -> io::Result<Reply> {
    send("GET", url, &[], None, limit, timeout, Redirects::Follow)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::mpsc;
    use std::thread;

    #[test]
    fn query_redirect_preserves_file_path() {
        let cur = parse_url("https://example.org:8443/a/file?old").unwrap();
        let next = resolve_redirect(&cur, "?page=2").unwrap();
        assert_eq!(next.to_url(), "https://example.org:8443/a/file?page=2");
        assert_eq!(resolve_redirect(&cur, "#top").unwrap(), cur);
        assert_eq!(resolve_redirect(&cur, "?to=https://example.org/").unwrap().target, "/a/file?to=https://example.org/");
        assert!(resolve_redirect(&cur, "ftp://example.org/").is_err());
    }

    fn serve_once(handler: impl FnOnce(std::net::TcpStream) + Send + 'static) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        thread::spawn(move || {
            if let Ok((stream, _)) = listener.accept() {
                handler(stream);
            }
        });
        format!("http://127.0.0.1:{}/test", addr.port())
    }

    #[test]
    fn redirects_with_accents_in_the_path_are_followed() {
        let cur = parse_url("https://a.example/x/y").unwrap();
        assert_eq!(resolve_redirect(&cur, "/tin/tức").unwrap().host, "a.example");
        assert_eq!(resolve_redirect(&cur, "HTTP://b.example/").unwrap().host, "b.example");
    }

    #[test]
    fn parse_url_valid_and_rejects_file() {
        let a = parse_url("https://api.web-app.dev/health?ok=1#frag").unwrap();
        assert!(a.secure);
        assert_eq!(a.host, "api.web-app.dev");
        assert_eq!(a.port, 443);
        assert!(!a.explicit_port);
        assert_eq!(a.target, "/health?ok=1");
        assert_eq!(a.host_display(), "api.web-app.dev");

        let b = parse_url("http://example.com:8080").unwrap();
        assert!(!b.secure);
        assert_eq!(b.host, "example.com");
        assert_eq!(b.port, 8080);
        assert!(b.explicit_port);
        assert_eq!(b.target, "/");
        assert_eq!(b.host_display(), "example.com:8080");

        let c = parse_url("http://[::1]:3000/ping").unwrap();
        assert_eq!(c.host, "[::1]");
        assert_eq!(c.port, 3000);
        assert_eq!(c.host_display(), "[::1]:3000");

        for bad in [
            "file:///C:/Windows/win.ini",
            "FILE://localhost/c$/x",
            "ftp://example.com/a",
            "https://",
            "http:///path",
            "http://host:99999/",
            "http://host:0/",
            "http://user:pass@host/",
            "http://bad\r\nhost/",
            "example.com/no-scheme",
        ] {
            assert!(parse_url(bad).is_err(), "phải từ chối {bad}");
        }
    }

    #[test]
    fn get_follows_redirect_sends_neutral_ua_and_no_cookies() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            for i in 0..2 {
                let Ok((mut s, _)) = listener.accept() else { break };
                let mut buf = [0u8; 2048];
                let n = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                let _ = tx.send(req);
                if i == 0 {
                    let resp = format!(
                        "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{port}/final\r\nSet-Cookie: sid=secret\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    let _ = s.write_all(resp.as_bytes());
                } else {
                    let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\npong");
                }
            }
        });

        let url = format!("http://127.0.0.1:{port}/start");
        let reply = get(&url, 1024, Duration::from_secs(3)).unwrap();
        assert_eq!(reply.status, 200);
        assert_eq!(reply.body, b"pong");

        let req1 = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let req2 = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(req1.contains("User-Agent: Mozilla/5.0 (Windows NT 10.0; Win64; x64)"));
        assert!(!req1.to_lowercase().contains("pilune"));
        assert!(!req2.to_lowercase().contains("cookie:"));
    }

    #[test]
    fn get_times_out_on_byte_by_byte_trickle_server() {
        let url = serve_once(|mut s| {
            let mut buf = [0u8; 1024];
            let _ = s.read(&mut buf);
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 40\r\nConnection: close\r\n\r\n");
            let _ = s.flush();
            for _ in 0..40 {
                thread::sleep(Duration::from_millis(45));
                if s.write_all(b"x").is_err() || s.flush().is_err() {
                    break;
                }
            }
        });
        let start = Instant::now();
        let err = get(&url, 1024, Duration::from_millis(250)).err().expect("phải hết hạn");
        let elapsed = start.elapsed();
        assert_eq!(err.kind(), io::ErrorKind::TimedOut, "lỗi phải là TimedOut: {err:?}");
        assert!(elapsed < Duration::from_millis(1200), "quá chậm: {elapsed:?}");
    }

    #[test]
    fn get_enforces_limit_and_zero_limit_reads_status_only() {
        let url_ok = serve_once(|mut s| {
            let mut buf = [0u8; 1024];
            let _ = s.read(&mut buf);
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello");
        });
        let r = get(&url_ok, 5, Duration::from_secs(3)).unwrap();
        assert_eq!((r.status, r.body.as_slice()), (200, b"hello".as_slice()));

        let url_big = serve_once(|mut s| {
            let mut buf = [0u8; 1024];
            let _ = s.read(&mut buf);
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\nConnection: close\r\n\r\n0123456789");
        });
        let err = get(&url_big, 5, Duration::from_secs(3)).err().expect("phải báo vượt quá giới hạn");
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);

        let url_zero = serve_once(|mut s| {
            let mut buf = [0u8; 1024];
            let _ = s.read(&mut buf);
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000000\r\n\r\n");
            let _ = s.flush();
            thread::sleep(Duration::from_secs(2));
        });
        let start = Instant::now();
        let r0 = get(&url_zero, 0, Duration::from_secs(3)).unwrap();
        assert_eq!(r0.status, 200);
        assert!(r0.body.is_empty());
        assert!(start.elapsed() < Duration::from_secs(1), "limit 0 phải đóng ngay sau mã trả lời");
    }

    #[test]
    fn send_supports_post_headers_and_body() {
        let (tx, rx) = mpsc::channel();
        let url = serve_once(move |mut s| {
            // WinHTTP có thể gửi tiêu đề và phần thân thành hai gói TCP riêng.
            let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
            let mut raw = Vec::new();
            let mut buf = [0u8; 2048];
            let mut expected = None;
            while let Ok(n) = s.read(&mut buf) {
                if n == 0 {
                    break;
                }
                raw.extend_from_slice(&buf[..n]);
                if expected.is_none()
                    && let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n")
                {
                    let head = String::from_utf8_lossy(&raw[..pos]);
                    let cl = head
                        .lines()
                        .find_map(|l| {
                            let (k, v) = l.split_once(':')?;
                            k.trim().eq_ignore_ascii_case("content-length").then(|| v.trim().parse::<usize>().ok())?
                        })
                        .unwrap_or(0);
                    expected = Some(pos + 4 + cl);
                }
                if expected.is_some_and(|need| raw.len() >= need) {
                    break;
                }
            }
            let _ = tx.send(String::from_utf8_lossy(&raw).into_owned());
            let _ = s.write_all(b"HTTP/1.1 201 Created\r\nContent-Length: 7\r\nConnection: close\r\n\r\n{\"a\":1}");
        });
        let reply = send(
            "POST",
            &url,
            &[("Authorization", "Bearer tok123"), ("Content-Type", "application/json")],
            Some(br#"{"q":1}"#),
            1024,
            Duration::from_secs(3),
            Redirects::SameHost,
        )
        .unwrap();
        assert_eq!(reply.status, 201);
        assert_eq!(reply.body, br#"{"a":1}"#);
        let raw = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(raw.starts_with("POST /test HTTP/1.1"));
        assert!(raw.contains("Authorization: Bearer tok123"));
        assert!(raw.contains("Content-Type: application/json"));
        assert!(raw.ends_with(r#"{"q":1}"#));
    }

    #[test]
    fn send_same_host_allows_same_host_and_blocks_cross_host_redirect() {
        // Chuyển hướng sang chính tên miền/cổng đó thì đi theo.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            for i in 0..2 {
                let Ok((mut s, _)) = listener.accept() else { break };
                let mut buf = [0u8; 2048];
                let _ = s.read(&mut buf);
                if i == 0 {
                    let resp = "HTTP/1.1 302 Found\r\nLocation: /next\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
                    let _ = s.write_all(resp.as_bytes());
                } else {
                    let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
                }
            }
        });
        let same = send(
            "GET",
            &format!("http://127.0.0.1:{port}/start"),
            &[("Authorization", "Bearer secret")],
            None,
            1024,
            Duration::from_secs(3),
            Redirects::SameHost,
        )
        .unwrap();
        assert_eq!((same.status, same.body.as_slice()), (200, b"ok".as_slice()));

        // Chuyển hướng sang tên miền khác thì dừng ngay, không gửi khoá sang bên thứ ba.
        let other = TcpListener::bind("127.0.0.1:0").unwrap();
        let other_port = other.local_addr().unwrap().port();
        let url = serve_once(move |mut s| {
            let mut buf = [0u8; 2048];
            let _ = s.read(&mut buf);
            let resp = format!(
                "HTTP/1.1 302 Found\r\nLocation: http://localhost:{other_port}/steal\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = s.write_all(resp.as_bytes());
        });
        let err = send(
            "GET",
            &url,
            &[("Authorization", "Bearer secret")],
            None,
            1024,
            Duration::from_secs(3),
            Redirects::SameHost,
        )
        .err()
        .expect("phải chặn chuyển hướng sang tên miền khác");
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
    }
}
