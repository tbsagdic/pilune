//! Chỉ tạo luồng khi gửi. Luồng điều phối giữ Job để dừng được cả khi stdout đang chờ.
pub(crate) mod setup;

use pilune_core::t;
use crate::{http, quota, secrets, worker};
use pilune_core::{
    ask::{self, Request, Update},
    config::{Api, ChatConfig, Provider},
    msg::{Emit, Event},
    settings::{self, Data},
};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use windows::Win32::System::Threading::{
    BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW, CREATE_SUSPENDED,
};

type Result<T> = std::result::Result<T, &'static str>;
const LIMIT: usize = 4 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(120);
const TICK: Duration = Duration::from_millis(50);
fn network() -> &'static str { t!("Chưa nhận được phản hồi, hãy kiểm tra mạng rồi thử lại.", "No reply. Check your connection and try again") }
fn login() -> &'static str { t!("Hãy đăng nhập lại hoặc kiểm tra khoá API.", "Sign in again or check your API key") }
fn quota_error() -> &'static str { t!("Đã hết hạn mức, bạn thử lại sau nhé.", "Usage limit reached. Try later") }
fn failed() -> &'static str { t!("Không thể trả lời, hãy kiểm tra đăng nhập và cấu hình AI.", "Check your sign-in and AI settings") }
fn long() -> &'static str { t!("Câu trả lời quá dài nên đã dừng.", "Reply too long. Stopped") }
/// The agent written by `workspace::chat_agent`. It has no tools.
const AGY_AGENT: &str = "pilune-chat";
/// A second lock, for this run only: some people let agy run every tool without asking.
const AGY_DENY: &str = r#"{"permissions":{"deny":["command(*)","read_file(*)","write_file(*)","mcp(*)","read_url(*)","execute_url(*)"]}}"#;
fn agy_setup() -> &'static str {
    t!("Cài Antigravity CLI và đăng nhập bằng agy. Công cụ có thể lưu hội thoại.", "Install Antigravity CLI and sign in with agy. It may save chats.")
}

fn agy_login() -> &'static str {
    t!("Mở Terminal, chạy agy và đăng nhập.", "Run agy in Terminal and sign in.")
}

fn reason(source: Provider, raw: &str) -> &'static str {
    let s = raw.to_ascii_lowercase();
    if ["quota", "rate_limit", "rate limit", "usage limit", "429"]
        .iter()
        .any(|t| s.contains(t))
    {
        quota_error()
    } else if ["auth", "login", "log in", "logged out", "not logged", "not signed in", "signed out", "sign in", "401", "403"]
        .iter()
        .any(|t| s.contains(t))
    {
        if source == Provider::Antigravity { agy_login() }
        else if source == Provider::ApiKey { login() } else {
            t!("Mở công cụ AI đã chọn và đăng nhập lại.", "Open the selected AI tool and sign in again")
        }
    } else if ["network", "connect", "timeout"]
        .iter()
        .any(|t| s.contains(t))
    {
        network()
    } else {
        failed()
    }
}

#[derive(Default)]
struct Decoder {
    line: Vec<u8>,
    seen: bool,
    bytes: usize,
    source: Provider,
    sources: Vec<String>,
}
impl Decoder {
    fn feed(&mut self, buf: &[u8], out: &mut impl FnMut(&str)) -> Result<()> {
        self.bytes += buf.len();
        for part in buf.split_inclusive(|b| *b == b'\n') {
            self.line.extend_from_slice(part);
            if !part.ends_with(b"\n") {
                continue;
            }
            let line_len = self.line.len();
            let line = std::str::from_utf8(&self.line).map_err(|_| failed())?.trim();
            let data = line.strip_prefix("data:").unwrap_or(line).trim();
            if data.starts_with('{') {
                let v: Value = serde_json::from_str(data).map_err(|_| failed())?;
                let kind = v["type"].as_str().unwrap_or("");
                // `init.tools` names everything agy knows, not what this agent may use. What counts is that
                // the agent without tools was loaded, and that no step ever runs a tool.
                if self.source == Provider::Antigravity
                    && (v["event"] == "init" && v["init"]["agent"] != AGY_AGENT || v["step_update"]["step_type"] == "tool")
                {
                    return Err(failed());
                }
                if self.source == Provider::Antigravity && v["event"] == "result" && v["result"]["status"] != "SUCCESS" {
                    return Err(reason(self.source, v["result"]["error"].as_str().unwrap_or_default()));
                }
                if matches!(kind, "error" | "turn.failed")
                    || v["is_error"] == true
                    || !v["error"].is_null()
                {
                    return Err(reason(self.source, data));
                }
                if self.source == Provider::Codex && kind == "item.completed" {
                    let item = &v["item"];
                    for list in [&item["annotations"], &item["sources"], &item["action"]["sources"]] {
                        for entry in list.as_array().into_iter().flatten() {
                            if let Some(url) = entry["url"].as_str().or_else(|| entry["url_citation"]["url"].as_str())
                                && self.sources.len() < 12 && url.len() <= 1024
                                && url.starts_with("https://") && !url.contains(['(', ')', '[', ']', '\\'])
                                && !url.chars().any(|c| c.is_control() || c.is_whitespace())
                                && !self.sources.iter().any(|s| s == url)
                            {
                                self.sources.push(url.to_owned());
                            }
                        }
                    }
                }
                let skip_bytes = self.ignore_limit_bytes(&v, kind);
                if let Some(t) = self.text(&v, kind).filter(|t| !t.is_empty()) {
                    self.seen = true;
                    out(t);
                    for url in self.sources.drain(..) {
                        if !t.contains(&url) {
                            out(&format!("\n[{url}]({url})"));
                        }
                    }
                }
                if skip_bytes {
                    self.bytes = self.bytes.saturating_sub(line_len);
                }
            }
            self.line.clear();
        }
        if self.bytes > LIMIT {
            return Err(long());
        }
        Ok(())
    }

    fn ignore_limit_bytes(&self, v: &Value, kind: &str) -> bool {
        self.source == Provider::CommandCode
            && kind == "event"
            && v["event"]["type"].as_str() == Some("message_update")
    }

    fn text<'a>(&self, v: &'a Value, kind: &str) -> Option<&'a str> {
        match self.source {
            Provider::Antigravity => match v["event"].as_str()? {
                "step_update" if v["step_update"]["step_type"] == "agent_response" => v["step_update"]["text_delta"].as_str(),
                "result" if !self.seen => v["result"]["response"].as_str(),
                _ => None,
            },
            Provider::Cursor => cursor_text(v, kind, self.seen),
            Provider::CommandCode => command_text(v, kind, self.seen),
            _ => default_text(v, kind, self.seen),
        }
    }
}

fn cursor_text<'a>(v: &'a Value, kind: &str, seen: bool) -> Option<&'a str> {
    match kind {
        "assistant" if v.get("timestamp_ms").is_some() && v.get("model_call_id").is_none() => v["message"]["content"]
            .as_array()
            .and_then(|items| {
                items.iter().find_map(|c| {
                    (c["type"].as_str() == Some("text")).then_some(()).and_then(|()| c["text"].as_str())
                })
            }),
        "thinking" | "user" | "assistant" => None,
        "result" if !seen => v["result"].as_str(),
        _ => None,
    }
}

fn command_text<'a>(v: &'a Value, kind: &str, seen: bool) -> Option<&'a str> {
    match kind {
        "event" => match v["event"]["type"].as_str()? {
            "text_delta" => v["event"]["delta"].as_str(),
            "thinking_delta" | "message_update" => None,
            _ => None,
        },
        "result" if !seen => v["finalText"].as_str().or(v["result"].as_str()),
        _ => None,
    }
}

fn default_text<'a>(v: &'a Value, kind: &str, seen: bool) -> Option<&'a str> {
    if kind == "assistant" {
        return None;
    }
    let text = match kind {
        "stream_event" => &v["event"]["delta"]["text"],
        "content_block_delta" => &v["delta"]["text"],
        "item.completed" if v["item"]["type"] == "agent_message" => &v["item"]["text"],
        "result" if !seen => &v["result"],
        _ => &v["choices"][0]["delta"]["content"],
    };
    text.as_str()
}

pub struct Run(Arc<AtomicBool>);
impl Drop for Run {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}
pub fn start(c: ChatConfig, req: Request, emit: Emit) -> Run {
    let stop = Arc::new(AtomicBool::new(false));
    let run = Run(stop.clone());
    if !c.enabled {
        return run;
    }
    worker::aside(move || {
        let mut pending = String::new();
        let mut last = Instant::now();
        let mut total = 0;
        let mut decoder = Decoder { source: c.provider, ..Decoder::default() };
        let send = |text, done, error| {
            emit(Event::Chat(Update {
                id: req.id,
                text,
                done,
                error,
            }))
        };
        let mut feed = |b: &[u8]| {
            if stop.load(Ordering::Acquire) {
                return Err(failed());
            }
            decoder.feed(b, &mut |s| {
                total += s.len();
                if total <= 65536 {
                    pending.push_str(s)
                }
            })?;
            if total > 65536 {
                return Err(long());
            }
            // Codex exec có thể chỉ xuất một item.completed cho toàn bộ tin.
            if c.provider == Provider::Codex && pending.len() > 100 {
                let chunk = (pending.chars().count() / 16).max(64);
                let mut rest = pending.as_str();
                while let Some((at, _)) = rest.char_indices().nth(chunk) {
                    std::thread::sleep(TICK.saturating_sub(last.elapsed()));
                    if stop.load(Ordering::Acquire) {
                        return Err(failed());
                    }
                    send(rest[..at].into(), false, None);
                    last = Instant::now();
                    rest = &rest[at..];
                }
                pending = rest.to_owned();
            }
            if last.elapsed() >= TICK && !pending.is_empty() {
                send(std::mem::take(&mut pending), false, None);
                last = Instant::now();
            }
            Ok(())
        };
        let result = match c.provider {
            Provider::ApiKey => api(&c, &req, &mut feed),
            _ => cli(&c, &req, &stop, &mut feed),
        }
        .and_then(|_| feed(b"\n"));
        std::thread::sleep(TICK.saturating_sub(last.elapsed()));
        if !stop.load(Ordering::Acquire) {
            send(
                pending,
                true,
                result.err().or((!decoder.seen).then_some(failed())),
            )
        }
    });
    run
}

fn messages(req: &Request) -> Vec<Value> {
    req.messages
        .iter()
        .map(|(user, s)| json!({"role":if *user{"user"}else{"assistant"},"content":s}))
        .collect()
}
fn api(c: &ChatConfig, req: &Request, feed: &mut impl FnMut(&[u8]) -> Result<()>) -> Result<()> {
    if !http::parse_url(&c.address).is_ok_and(|u| u.secure) || c.model.trim().is_empty() {
        return Err(t!("Hãy nhập địa chỉ HTTPS đầy đủ và tên model trong Cài đặt.", "Enter a full HTTPS URL and model in Settings"));
    }
    let key = secrets::get("chat", &c.address).ok_or(login())?;
    let token = format!("Bearer {key}");
    let mut headers = vec![
        ("Content-Type", "application/json"),
        ("Accept", "text/event-stream"),
    ];
    match c.api {
        Api::Anthropic => headers.extend([
            ("x-api-key", key.as_str()),
            ("anthropic-version", "2023-06-01"),
        ]),
        Api::Openai => headers.push(("Authorization", token.as_str())),
    }
    let body = json!({"model":c.model,"messages":messages(req),"stream":true,"max_tokens":4096})
        .to_string();
    let mut err = None;
    let reply = http::stream(
        "POST",
        &c.address,
        &headers,
        Some(body.as_bytes()),
        LIMIT,
        TIMEOUT,
        http::Redirects::Never,
        |status, b| {
            if status == 200
                && let Err(e) = feed(b)
            {
                err = Some(e);
                return Err(std::io::Error::other(e));
            }
            Ok(())
        },
    )
    .map_err(|_| err.unwrap_or(network()))?;
    api_status(reply.status)
}

fn api_status(status: u16) -> Result<()> {
    match status {
        200 => Ok(()),
        401 => Err(login()),
        402 => Err(t!("Kiểm tra gói dịch vụ và số dư.", "Check your plan and balance")),
        403 => Err(t!("Bị từ chối truy cập. Kiểm tra quyền của khoá.", "Access denied. Check key permissions")),
        404 => Err(t!("Kiểm tra địa chỉ API và tên mô hình.", "Check the API URL and model name")),
        413 => Err(t!("Nội dung quá dài. Hãy bắt đầu cuộc trò chuyện mới.", "Message too long. Start a new chat")),
        500..=599 => Err(t!("Máy chủ đang bận. Thử lại sau vài phút.", "Server busy. Try again in a few minutes.")),
        429 => Err(quota_error()),
        _ => Err(failed()),
    }
}

mod mcp;
mod workspace;
pub use mcp::run_settings as run_mcp_settings;

fn claude_permissions(c: &ChatConfig, servers: &[String]) -> Vec<String> {
    let mut allow = Vec::new();
    let mut deny = if servers.is_empty() { vec!["mcp__*"] } else { vec![] };
    for (enabled, tools) in [
        (c.read_files, &["Read", "Grep", "Glob"][..]),
        (c.use_web, &["WebFetch", "WebSearch"]),
        (c.edit_files, &["Edit", "Write"]),
        (c.run_commands, &["Bash"]),
    ] {
        let target = if enabled { &mut allow } else { &mut deny };
        target.extend_from_slice(tools);
    }
    let mut args = vec![
        "--permission-mode".into(), "dontAsk".into(),
        "--tools".into(), allow.join(","),
    ];
    if !deny.is_empty() {
        args.extend(["--disallowedTools".into(), deny.join(",")]);
    }
    let mut grants: Vec<String> = allow.into_iter().map(String::from).collect();
    grants.extend(servers.iter().map(|name| format!("mcp__{name}__*")));
    if !grants.is_empty() {
        args.extend(["--allowedTools".into(), grants.join(",")]);
    }
    args
}

#[test]
fn mcp_allow_list_only_grants_selected_servers() {
    let args = claude_permissions(&ChatConfig::default(), &["docs".into()]);
    assert!(args.windows(2).any(|a| a == ["--allowedTools", "mcp__docs__*"]));
    assert!(args.windows(2).any(|a| a == ["--tools", ""]));
}

#[test]
fn ask_ai_all_permission_combinations() {
    for bits in 0..16 {
        let c = ChatConfig {
            read_files: bits & 1 != 0,
            use_web: bits & 2 != 0,
            edit_files: bits & 4 != 0,
            run_commands: bits & 8 != 0,
            ..Default::default()
        };
        let args = claude_permissions(&c, &[]);
        let value = |flag: &str| args.windows(2).find(|a| a[0] == flag).map_or("", |a| a[1].as_str());
        assert_eq!(value("--permission-mode"), "dontAsk");
        assert_eq!(value("--allowedTools"), value("--tools"));
        for (tool, on) in [("Read", c.read_files), ("Grep", c.read_files), ("Glob", c.read_files),
            ("WebFetch", c.use_web), ("WebSearch", c.use_web), ("Edit", c.edit_files),
            ("Write", c.edit_files), ("Bash", c.run_commands), ("mcp__*", false)] {
            assert_eq!(value("--tools").split(',').any(|v| v == tool), on);
            assert_eq!(value("--disallowedTools").split(',').any(|v| v == tool), !on);
        }
    }
}

const LIST_TIMEOUT: Duration = Duration::from_secs(40);

fn cli_tool_not_found(provider: Provider) -> &'static str {
    match provider {
        Provider::Antigravity => agy_setup(),
        Provider::Cursor | Provider::CommandCode => t!(
            "Không tìm thấy công cụ AI đã chọn. Cài trong Cài đặt → Hỏi AI.",
            "Selected AI tool not found. Install it in Settings > Ask AI."
        ),
        _ => t!(
            "Thiếu công cụ AI. Cài Claude Code hoặc Codex rồi đăng nhập.",
            "AI tool missing. Install Claude Code or Codex and sign in"
        ),
    }
}

pub fn cli_setup(provider: Provider, job: settings::CliSetupJob, emit: Emit) {
    worker::aside(move || {
        let setup = setup::run(provider, job);
        emit(Event::Settings(Data::CliSetup(provider, job, setup)));
    });
}

pub fn list_cli_models(source: Provider, emit: Emit) {
    worker::aside(move || {
        let result = match source {
            Provider::ClaudeCode => Ok(ask::CLAUDE_CODE_MODELS.iter().map(|m| (*m).into()).collect()),
            Provider::Antigravity | Provider::Codex | Provider::ApiKey => Err(t!("Không có danh sách model.", "No model list.").into()),
            Provider::Cursor => run_list(Provider::Cursor, &["--list-models"], ask::parse_cursor_agent_models),
            Provider::CommandCode => run_list(Provider::CommandCode, &["--list-models"], ask::parse_commandcode_models),
        };
        emit(Event::Settings(Data::CliModels(source, result)));
    });
}

fn run_list(
    provider: Provider,
    args: &[&str],
    parse: fn(&str) -> Vec<String>,
) -> std::result::Result<Vec<String>, String> {
    let path = setup::find_cli(provider).ok_or_else(|| cli_tool_not_found(provider).to_string())?;
    let search = setup::child_path();
    let out = crate::repos::run_hidden_output(&path, args, None, &[("PATH", &search)], LIST_TIMEOUT, None)
        .filter(|o| o.code == Some(0))
        .ok_or_else(|| t!("Chưa tải được danh sách. Kiểm tra đăng nhập trong công cụ AI.", "No models loaded. Check sign-in in the AI tool.").to_string())?;
    let text = String::from_utf8_lossy(&out.stdout);
    let models: Vec<_> = parse(&text).into_iter().filter(|id| ask::valid_cli_model_name(id).is_ok()).collect();
    if models.is_empty() {
        return Err(t!("Danh sách trống. Hãy cập nhật công cụ AI.", "No models found. Update the AI tool.").into());
    }
    Ok(models)
}

fn cli(
    c: &ChatConfig,
    req: &Request,
    stop: &AtomicBool,
    feed: &mut impl FnMut(&[u8]) -> Result<()>,
) -> Result<()> {
    cli_with(c, req, stop, feed, |source, tool, args| {
        let path = match source {
            Provider::Cursor | Provider::CommandCode => setup::find_cli(source),
            _ => quota::find(tool),
        }.ok_or(cli_tool_not_found(source))?;
        let mut cmd = Command::new(path);
        cmd.args(args);
        Ok(cmd)
    })
}

fn cli_with(
    c: &ChatConfig,
    req: &Request,
    stop: &AtomicBool,
    feed: &mut impl FnMut(&[u8]) -> Result<()>,
    build: impl FnOnce(Provider, &str, &[&str]) -> Result<Command>,
) -> Result<()> {
    let source = c.provider;
    let model = c.cli_model().trim();
    if !model.is_empty() {
        pilune_core::ask::valid_cli_model_name(model)?;
        if source == Provider::ClaudeCode && !pilune_core::ask::CLAUDE_CODE_MODELS.contains(&model) {
            return Err(failed());
        }
    }
    let (tool, args): (&str, &[&str]) = match source {
        Provider::ClaudeCode => (
            "claude",
            &[
                "-p",
                "--verbose",
                "--output-format",
                "stream-json",
                "--include-partial-messages",
                "--no-session-persistence",
                "--strict-mcp-config",
                "--setting-sources",
                "",
                "--disable-slash-commands",
                "--system-prompt",
                "Answer only the last user message.",
            ],
        ),
        Provider::Antigravity => ("agy", &["--input-format", "stream-json", "--output-format", "stream-json", "--agent", AGY_AGENT, "--settings", AGY_DENY]),
        Provider::Codex => (
            "codex",
            &[
                "exec",
                "--json",
                "--ephemeral",
                "--ignore-user-config",
                "--no-read-memories",
                "--no-subagents",
                "--skip-git-repo-check",
                "--sandbox",
                "read-only",
                "--web-search",
                if c.codex_web { "live" } else { "disabled" },
                "--disable",
                "shell_tool",
                "--disable",
                "unified_exec",
                "--disable",
                "view_image",
                "--disable",
                "image_generation",
                "--disable",
                "hooks",
                "--disable",
                "plugins",
                "--disable",
                "multi_agent",
                "--disable",
                "multi_agent_v2",
                "--disable",
                "apps",
            ],
        ),
        Provider::Cursor => (
            "cursor-agent",
            &[
                "-p",
                "--mode",
                "ask",
                "--trust",
                "--output-format",
                "stream-json",
                "--stream-partial-output",
            ],
        ),
        Provider::CommandCode => (
            "commandcode",
            &[
                "-p",
                "--output-format",
                "json",
                "--no-session",
                "--trust",
                "--skip-onboarding",
                "--no-auto-update",
                "--safe-mode",
                "--no-skills",
                "--permission-mode",
                "plan",
                "--max-turns",
                "1",
            ],
        ),
        Provider::ApiKey => return Err(failed()),
    };
    let profile = if source == Provider::ClaudeCode && !c.mcp_profile.trim().is_empty() {
        mcp::prepare(c, &mcp::load()?, &mcp::secret)?
    } else {
        mcp::Mcp::default()
    };
    let permissions;
    let mut args = args.to_vec();
    if source == Provider::ClaudeCode {
        permissions = claude_permissions(c, &profile.names);
        if !profile.names.is_empty() {
            args.extend(["--mcp-config", profile.json.as_str()]);
        }
        args.extend(permissions.iter().map(String::as_str));
    }
    if !model.is_empty() {
        args.extend(["--model", model]);
    }
    if source == Provider::Codex {
        args.push("-");
    }
    let mut command = build(source, tool, &args)?;
    let path = std::path::Path::new(command.get_program());
    let claude = source == Provider::ClaudeCode;
    let tools = claude && (c.read_files || c.edit_files || c.use_web || c.run_commands);
    if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("cmd")) {
        if tools || !profile.names.is_empty() {
            return Err(t!("Hãy dùng bản Claude Code .exe để cấp quyền.", "Use the native Claude Code executable for tools."));
        }
        if path.to_str().is_none_or(|s| s.contains(['%', '!', '^', '&', '|', '<', '>', '"', '\r', '\n'])) {
            return Err(failed());
        }
    }
    let folder = if claude && (c.read_files || c.edit_files || c.run_commands) { c.folder.trim() } else { "" };
    let dir = workspace::Directory::open(folder)?;
    let _agent = if source == Provider::Antigravity { Some(dir.chat_agent()?) } else { None };
    let job = quota::job().ok_or(failed())?;
    if stop.load(Ordering::Acquire) {
        return Err(failed());
    }
    if source == Provider::Antigravity {
        command.env_remove("GEMINI_API_KEY").env_remove("GOOGLE_API_KEY").env_remove("GOOGLE_APPLICATION_CREDENTIALS");
    }
    if matches!(source, Provider::Cursor | Provider::CommandCode) {
        command.env("PATH", setup::child_path());
    }
    if claude {
        command.envs(profile.env.iter().map(|(k, v)| (k, v)))
            .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
            .env("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1")
            .env_remove("CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD")
            .env_remove("ANTHROPIC_AUTH_TOKEN");
    }
    let mut child = command
        .current_dir(&dir.path)
        .env_remove("ANTHROPIC_API_KEY")
        .env_remove("OPENAI_API_KEY")
        .env_remove("CODEX_API_KEY")
        .creation_flags((CREATE_SUSPENDED | CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS).0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| failed())?;
    if quota::attach(&job, &child).is_none() {
        let _ = child.kill();
        let _ = child.wait();
        return Err(failed());
    }
    // Discard raw diagnostics, retaining only a translated error category.
    let stderr = child.stderr.take().ok_or(failed())?;
    let (errors, diagnostic) = mpsc::sync_channel(1);
    worker::aside(move || {
        let mut bytes = Vec::new();
        let _ = stderr.take(16_384).read_to_end(&mut bytes);
        let _ = errors.send(reason(source, &String::from_utf8_lossy(&bytes)));
    });
    let mut stdin = child.stdin.take().ok_or(failed())?;
    let mut stdout = child.stdout.take().ok_or(failed())?;
    let input = format!(
        "Answer the last user message in this JSON conversation.{}\n{}",
        if claude { "" } else if source == Provider::Codex && c.codex_web { " Only web search is permitted. Cite sources as Markdown links." } else { " Do not use tools." },
        Value::Array(messages(req))
    );
    let input = if source == Provider::Antigravity {
        format!("{}\n", json!({"event":"user","message":{"content":input}}))
    } else { input };
    worker::aside(move || {
        let _ = stdin.write_all(input.as_bytes());
    });
    let (tx, rx) = mpsc::sync_channel(8);
    worker::aside(move || {
        let mut b = [0; 8192];
        while let Ok(n) = stdout.read(&mut b) {
            if n == 0 || tx.send(b[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let start = Instant::now();
    loop {
        if stop.load(Ordering::Acquire) || start.elapsed() >= TIMEOUT {
            return Err(network());
        }
        match rx.recv_timeout(TICK) {
            Ok(bytes) => feed(&bytes)?,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                if let Some(status) = child.try_wait().map_err(|_| failed())? {
                    return if status.success() {
                        Ok(())
                    } else {
                        Err(diagnostic.recv_timeout(TICK).unwrap_or_else(|_| failed()))
                    };
                }
                std::thread::sleep(TICK);
            }
        }
    }
}

#[test]
fn ask_ai_job_closes_both_fake_processes() {
    use std::io::{BufRead, BufReader};
    const STAGE: &str = "PILUNE_ASK_FAKE_STAGE";
    let fake = |stage: &str| {
        let mut cmd = Command::new(std::env::current_exe().unwrap());
        cmd.args(["--exact", "ask::ask_ai_job_closes_both_fake_processes", "--nocapture"])
            .env(STAGE, stage);
        cmd
    };
    match std::env::var(STAGE).as_deref() {
        Ok("leaf") => {
            println!("leaf-ready");
            std::io::stdout().flush().unwrap();
            std::thread::sleep(Duration::from_secs(12));
            return;
        }
        Ok("parent") => {
            fake("leaf").creation_flags(CREATE_NO_WINDOW.0).status().unwrap();
            return;
        }
        _ => {}
    }
    let job = quota::job().unwrap();
    let mut child = fake("parent")
        .creation_flags((CREATE_NO_WINDOW | CREATE_SUSPENDED).0)
        .stdout(Stdio::piped()).spawn().unwrap();
    if quota::attach(&job, &child).is_none() {
        let _ = child.kill();
        let _ = child.wait();
        panic!("cannot attach fake process");
    }
    let pipe = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        for line in BufReader::new(pipe).lines().map_while(std::result::Result::ok) {
            if line.contains("leaf-ready") {
                tx.send(true).unwrap();
            }
        }
        // The inherited pipe closes only once the grandchild has exited too.
        tx.send(false).unwrap();
    });
    assert!(rx.recv_timeout(Duration::from_secs(5)).unwrap());
    drop(job);
    assert!(!rx.recv_timeout(Duration::from_secs(3)).unwrap());
    // KILL_ON_JOB_CLOSE can return exit code zero. Both processes must
    // have exited before the leaf's normal twelve-second lifetime.
    let deadline = Instant::now() + Duration::from_secs(2);
    while child.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline, "fake parent is still running");
        std::thread::sleep(TICK);
    }
    let _ = child.wait().unwrap();
    reader.join().unwrap();
}

#[test]
fn ask_ai_errors_are_bounded_and_private() {
    for status in [402, 403, 404, 413, 429, 503] {
        assert_ne!(api_status(status).unwrap_err(), failed());
    }
    assert_eq!(reason(Provider::Codex, "not signed in: fake-secret"), reason(Provider::ClaudeCode, "logged out"));
    assert_ne!(reason(Provider::Codex, "not signed in"), login());
    let mut d = Decoder { source: Provider::ApiKey, ..Decoder::default() };
    let data = b"{\"type\":\"error\",\"message\":\"not logged in: fake-secret\"}\n";
    assert_eq!(d.feed(data, &mut |_| panic!()), Err(login()));
    assert_eq!(Decoder::default().feed(&vec![0; LIMIT + 1], &mut |_| panic!()), Err(long()));
}

#[test]
fn chunks() {
    for (source, line) in [
        (
            Provider::ClaudeCode,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"text":"Việt"}}}"#,
        ),
        (
            Provider::ClaudeCode,
            r#"{"type":"item.completed","item":{"type":"agent_message","text":"Việt"}}"#,
        ),
        (
            Provider::ClaudeCode,
            r#"data: {"type":"content_block_delta","delta":{"text":"Việt"}}"#,
        ),
        (
            Provider::ClaudeCode,
            r#"data: {"choices":[{"delta":{"content":"Việt"}}]}"#,
        ),
        (
            Provider::Cursor,
            r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Việt"}]},"timestamp_ms":1}"#,
        ),
        (
            Provider::CommandCode,
            r#"{"type":"event","event":{"type":"text_delta","delta":"Việt"}}"#,
        ),
    ] {
        let data = format!("{line}\r\n");
        for i in 0..data.len() {
            let mut d = Decoder { source, ..Decoder::default() };
            let mut answer = String::new();
            for b in [&data.as_bytes()[..i], &data.as_bytes()[i..]] {
                d.feed(b, &mut |t| answer.push_str(t)).unwrap();
            }
            assert_eq!(answer, "Việt");
        }
    }
}

#[test]
fn cursor_and_command_code_noise() {
    let cursor_repeat = r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Hi"}]}}"#;
    let cursor_delta = r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"Hi"}]},"timestamp_ms":1}"#;
    let mut d = Decoder { source: Provider::Cursor, ..Decoder::default() };
    let mut answer = String::new();
    d.feed(format!("{cursor_delta}\n{cursor_repeat}\n").as_bytes(), &mut |t| answer.push_str(t))
        .unwrap();
    assert_eq!(answer, "Hi");
    let mut extra = String::new();
    d.feed(
        b"{\"type\":\"thinking\",\"text\":\"x\"}\n{\"type\":\"user\",\"message\":{}}\n",
        &mut |t| extra.push_str(t),
    )
    .unwrap();
    assert!(extra.is_empty());

    let update = format!(
        "{}\n",
        json!({"type":"event","event":{"type":"message_update","text":"long".repeat(100)}})
    );
    let mut d = Decoder {
        source: Provider::CommandCode,
        ..Decoder::default()
    };
    d.feed(update.as_bytes(), &mut |_| {}).unwrap();
    assert!(d.bytes < LIMIT);

    let ok = r#"{"type":"result","subtype":"success","finalText":"Done"}"#;
    let mut d = Decoder {
        source: Provider::CommandCode,
        ..Decoder::default()
    };
    let mut only = String::new();
    d.feed(format!("{ok}\n").as_bytes(), &mut |t| only.push_str(t)).unwrap();
    assert_eq!(only, "Done");

    let mut d = Decoder {
        source: Provider::CommandCode,
        ..Decoder::default()
    };
    let mut with_delta = String::new();
    d.feed(
        format!("{}\n{ok}\n", json!({"type":"event","event":{"type":"text_delta","delta":"Hi"}})).as_bytes(),
        &mut |t| with_delta.push_str(t),
    )
    .unwrap();
    assert_eq!(with_delta, "Hi");
}

#[test]
fn command_code_limit_and_endless_line() {
    let mut d = Decoder {
        source: Provider::CommandCode,
        ..Decoder::default()
    };
    let chunk = json!({"type":"event","event":{"type":"message_update","text":"x".repeat(LIMIT / 4)}});
    let blob = format!("{chunk}\n").repeat(5);
    assert!(blob.len() > LIMIT);
    assert!(d.feed(blob.as_bytes(), &mut |_| {}).is_ok());

    let mut d = Decoder {
        source: Provider::CommandCode,
        ..Decoder::default()
    };
    d.line = vec![b'{'];
    d.bytes = LIMIT;
    assert!(d.feed(b"x", &mut |_| {}).is_err());
}

#[test]
#[ignore = "Gửi một câu ngắn cho mỗi CLI đã đăng nhập"]
fn live_pair() {
    let mut results = vec![];
    for source in [
        Provider::ClaudeCode,
        Provider::Codex,
        Provider::Cursor,
        Provider::CommandCode,
    ] {
        let mut decoder = Decoder { source, ..Decoder::default() };
        let mut text = String::new();
        let c = ChatConfig {
            provider: source,
            claude_model: "haiku".into(),
            cursor_model: "composer-2.5".into(),
            command_code_model: "deepseek/deepseek-v4-flash".into(),
            ..ChatConfig::default()
        };
        let r = cli(
            &c,
            &Request {
                id: 1,
                messages: vec![(true, "Reply only OK.".into())],
            },
            &AtomicBool::new(false),
            &mut |b| decoder.feed(b, &mut |s| text.push_str(s)),
        );
        results.push((source, r, text.trim().trim_end_matches('.') == "OK"));
    }
    assert!(
        results.iter().all(|(_, r, ok)| r.is_ok() && *ok),
        "{results:?}"
    );
}

#[test]
#[ignore = "Hỏi danh sách model của CLI đã cài"]
fn live_models() {
    let cursor = run_list(Provider::Cursor, &["--list-models"], ask::parse_cursor_agent_models);
    let command = run_list(Provider::CommandCode, &["--list-models"], ask::parse_commandcode_models);
    for list in [cursor.unwrap(), command.unwrap()] {
        assert!(list.len() > 20, "{list:?}");
        assert!(list.iter().all(|m| ask::valid_cli_model_name(m).is_ok()), "{list:?}");
    }
}

#[test]
fn codex_web_sources_are_links_and_ignore_untrusted_markup() {
    let mut decoder = Decoder { source: Provider::Codex, ..Default::default() };
    let mut text = String::new();
    for item in [
        json!({"type":"web_search","action":{"sources":[{"url":"https://example.org/a"},{"url":"file:///x"}]}}),
        json!({"type":"agent_message","text":"Answer","annotations":[{"url":"https://example.org/a"},{"url":"https://example.org/]()"}]}),
    ] {
        let event = json!({"type":"item.completed","item":item});
        decoder.feed(format!("{event}\n").as_bytes(), &mut |s| text.push_str(s)).unwrap();
    }
    assert_eq!(text, "Answer\n[https://example.org/a](https://example.org/a)");
}


#[test]
fn ask_ai_antigravity_fake_cli() {
    const FLAG: &str = "PILUNE_TEST_AGY";
    if let Ok(mode) = std::env::var(FLAG) {
        let mut input = String::new();
        std::io::stdin().read_to_string(&mut input).unwrap();
        assert_eq!(input.lines().count(), 1);
        let v: Value = serde_json::from_str(&input).unwrap();
        assert_eq!(v["event"], "user");
        assert!(v["message"]["content"].as_str().unwrap().contains("hello"));
        let agent = std::fs::read_to_string(".agents/agents/pilune-chat.md").unwrap();
        assert!(agent.contains("excludeDefaultComponents: true") && agent.contains("tools: []"));
        assert!(std::env::var_os("GEMINI_API_KEY").is_none());
        println!();
        if mode == "signed-out" {
            eprintln!("authentication required: private");
            std::process::exit(1);
        }
        for event in [
            json!({"event":"init","init":{"agent":AGY_AGENT,"tools":["run_command","write_file"],"permission_mode":"always-proceed"}}),
            json!({"event":"step_update","step_update":{"step_type":"user_input","text_delta":"private"}}),
            json!({"event":"step_update","step_update":{"step_type":"agent_response","text_delta":"Xin "}}),
            json!({"event":"step_update","step_update":{"step_type":"agent_response","text_delta":"chào"}}),
            json!({"event":"result","result":{"status":"SUCCESS","response":"Xin chào"}}),
        ] {
            println!("{event}");
        }
        return;
    }
    let c = ChatConfig { provider: Provider::Antigravity, ..Default::default() };
    for bad in [
        json!({"event":"init","init":{"tools":[]}}),
        json!({"event":"init","init":{"agent":"another","tools":[]}}),
        json!({"event":"step_update","step_update":{"step_type":"tool","state":"ACTIVE","tool_name":"run_command"}}),
    ] {
        let mut d = Decoder { source: c.provider, ..Default::default() };
        assert_eq!(d.feed(format!("{bad}\n").as_bytes(), &mut |_| panic!()), Err(failed()));
    }
    let mut d = Decoder { source: c.provider, ..Default::default() };
    let mut single = String::new();
    d.feed(b"{\"event\":\"result\",\"result\":{\"status\":\"SUCCESS\",\"response\":\"ok\"}}\n", &mut |s| single.push_str(s)).unwrap();
    assert_eq!(single, "ok");
    let req = Request { id: 1, messages: vec![(true, "hello".into())] };
    for mode in ["ok", "signed-out", "missing"] {
        let mut d = Decoder { source: c.provider, ..Default::default() };
        let mut parts = vec![];
        let result = cli_with(&c, &req, &AtomicBool::new(false), &mut |b| d.feed(b, &mut |s| parts.push(s.to_owned())), |source, tool, args| {
            assert_eq!(tool, "agy");
            assert_eq!(args, ["--input-format", "stream-json", "--output-format", "stream-json", "--agent", "pilune-chat", "--settings", AGY_DENY]);
            serde_json::from_str::<Value>(AGY_DENY).unwrap();
            if mode == "missing" { return Err(cli_tool_not_found(source)); }
            let mut cmd = Command::new(std::env::current_exe().unwrap());
            cmd.args(["--exact", "ask::ask_ai_antigravity_fake_cli", "--nocapture"])
                .env(FLAG, mode).env("GEMINI_API_KEY", "private");
            Ok(cmd)
        });
        if mode == "ok" {
            result.unwrap();
            assert_eq!(parts, ["Xin ", "chào"]);
        } else {
            assert_eq!(result, Err(if mode == "missing" { agy_setup() } else { agy_login() }));
            assert!(parts.is_empty());
        }
    }
}
