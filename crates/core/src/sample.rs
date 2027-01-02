//! Dữ liệu mẫu giống hệt mockup, để dựng ảnh so với `docs/mockup/reference/`. Không dùng khi chạy thật.

use crate::app::{App, CleanState, Open, Pill};
use crate::coding::Coding;
use crate::color::{Color, Theme};
use crate::config::Config;
use crate::control::{Awake, Control};
use crate::data::*;
use crate::msg::{Card, ControlPage, Place};
use crate::widget::Glyph;
use crate::switch::Switch;
use crate::t;

/// 14:05, thứ 5, 24/12/2026, giờ Việt Nam.
pub const NOW: Unix = 1_798_095_900;
const GB: u64 = 1 << 30;
const MB: u64 = 1 << 20;

/// `pic` trả về ảnh theo tên icon trong mockup (ví dụ `i-app-vscode`), `cover` là bìa nhạc, `backdrop` là nền đã làm mờ.
pub fn app(pic: &dyn Fn(&str) -> Pic) -> App {
    let window = |id, title: &str, active| AppWindow {
        id,
        title: title.into(),
        monitor: 0,
        minimized: false,
        active,
        attention: false,
        used: id as u64,
    };
    let entry = |id: &str, name: &str, windows| AppEntry {
        id: id.into(),
        name: name.into(),
        icon: Some(pic(&format!("i-app-{id}"))),
        windows,
    };
    let tray = |id, key: &str, icon: &str, tip: &str| {
        let app = tip.split(':').next().unwrap_or(tip).trim().to_string();
        TrayIcon { id, key: key.into(), app, tip: tip.into(), icon: Some(pic(icon)), can_kill: true }
    };
    let quota = |tool, plan: &str, week, week_reset, five: Option<(u8, Unix)>| Quota {
        tool,
        account: String::new(),
        plan: Some(plan.into()),
        windows: [Some((QuotaKind::Week, week, week_reset)), five.map(|(u, r)| (QuotaKind::FiveHours, u, r))]
            .into_iter()
            .flatten()
            .map(|(kind, used, r)| QuotaWindow { kind, used, resets_at: Some(NOW + r) })
            .collect(),
        source: QuotaSource::Tool,
        state: QuotaState::Ok,
        read_at: NOW - 180,
    };
    let agent = |id: &str, title: &str, project: &str, tool, name: &str, state, minutes: i64| Agent {
        id: id.into(),
        title: title.into(),
        project: project.into(),
        tool,
        name: name.into(),
        state,
        since: NOW - minutes * 60,
        child: false,
    };
    let media = Media {
        title: "Jeux de vagues".into(),
        artist: "Claude Debussy".into(),
        album: "La Mer".into(),
        cover: Some(pic("cover")),
        backdrop: None,
        playing: true,
        position: 151_000,
        at: 0,
        length: 418_000,
        rate_milli: 1000,
        can_prev: true,
        can_next: true,
        can_seek: true,
        video: false,
    };
    let todo = |id, text: &str, done| Todo { id, text: text.into(), done };
    let notice = |id, app: &str, icon: &str, title: &str, body: &str, minutes: i64| Notice {
        toast: Default::default(),
        id,
        app_id: app.to_lowercase(),
        app: app.into(),
        icon: Some(pic(icon)),
        title: title.into(),
        body: body.into(),
        at: NOW - minutes * 60,
    };

    // Mặc định thật chỉ có app. Ảnh mẫu bày nhiều ô để soi đủ giao diện.
    let list = |ids: &[&str]| ids.iter().map(|s| s.to_string()).collect();
    let mut config = Config::default();
    config.bar.left = list(&["wallpaper", "project", "machine", "quota"]);
    config.bar.right = list(&["apps", "github"]);
    config.pill.tiles = list(&[
        "music", "weather", "agent", "project", "quota", "timer", "focus", "todos", "notifications", "dev_ports",
        "clipboard", "shelf", "layouts", "coding_time", "server", "calendar",
    ]);
    let mut app = App::new(
        config,
        Saved {
            active_mode: None,
            mode_occurrence: None,
            sound_presets: vec![],
            quiet_until: None,
            photo: None,
            lyric_delays: Vec::new(),
            desktop_look: Default::default(),
            desktop: Default::default(),
            disable_widget_drag: false,
            backdrop_black: false,
            seen_version: String::new(),
            start_sizes: Default::default(),
            focus: None,
            recovered: false,
            timer: None,
            todos: vec![
                todo(1, t!("Nộp báo cáo đồ án", "Submit the project report"), false),
                todo(2, t!("Trả sách thư viện", "Return library books"), false),
                todo(3, t!("Gia hạn tên miền", "Renew the domain"), true),
            ],
            quotas: vec![],
            cleaned: Some(Cleaned {
                at: NOW - 45 * 60,
                freed: (12 * GB / 10) as i64,
                freed_after: Some((7 * GB / 10) as i64),
            }),
            uses: vec![],
            code: vec![],
            layouts: vec![],
            emoji: Default::default(),
            widgets: Default::default(),
            notices_read: 0,
            notices_read_ids: vec![],
            dock_seen: vec![],
            taskmgr_pos: None,
            settings_rect: None,
        },
    );
    app.now = 0;
    app.clock = Clock { unix: NOW, year: 2026, month: 12, day: 24, weekday: 3, hour: 14, minute: 5 };
    app.clock_at = 0;
    app.name = t!("Hào", "Alex").into();
    app.monitors = vec![MonitorInfo { rect: Rect { x: 0, y: 0, w: 1920, h: 1080 }, scale: 1.0, hz: 180 }];
    app.themes = vec![Theme {
        accent: Color::rgb(0xdd9f7e),
        accent_light: Color::rgb(0xebc7b4),
        top: Color::rgb(0x2d1c12),
        deep: Color::rgb(0x160d09),
        backdrop: Some(pic("backdrop")),
        strip: crate::color::strip(&pic("backdrop").0),
        thumb: None,
        surface: crate::color::Surface::WALLPAPER_DEFAULT,
    }];
    app.fullscreen = vec![false];
    app.reduced_motion = false;
    app.away = false;
    app.autostart = true;
    app.pill = Pill::Media(media.clone());
    app.waiting = true;
    app.open = None;
    app.apps = vec![
        entry("terminal", "Terminal", vec![window(11, "npm run dev", false)]),
        entry(
            "vscode",
            "Visual Studio Code",
            vec![window(21, t!("login.tsx, du-an-web", "login.tsx, web-app"), true), window(22, "session.ts, api-server", false)],
        ),
        entry("edge", "Microsoft Edge", vec![window(31, "Cleveland Museum of Art", false)]),
        entry("t3", "T3 Code", vec![window(41, t!("Thêm trang đăng nhập", "Add the sign-in page"), false)]),
        entry("ytm", "ytm-rs", vec![window(51, "Jeux de vagues", false)]),
    ];
    app.net = Net::Wifi(4);
    app.volume = Volume { level: 50, muted: false };
    app.battery = Some(Battery { percent: 84, charging: false });
    app.privacy = Privacy { mic: vec!["Discord".into()], camera: vec![] };
    app.keyboard = None;
    app.tray_pinned = vec![tray(1, "unikey", "t-v", t!("UniKey: tiếng Việt", "UniKey: Vietnamese"))];
    app.tray_hidden = vec![
        tray(2, "claude", "t-claude", "Claude"),
        tray(3, "rusty", "t-rusty", "RustyFiles"),
        tray(4, "docker", "t-docker", t!("Docker: 2 container đang chạy", "Docker: 2 containers running")),
        tray(12, "ollama", "t-ollama", "Ollama"),
        tray(5, "nvidia", "t-nvidia", "NVIDIA"),
        tray(6, "temp", "t-temp", "LibreHardwareMonitor"),
        tray(7, "amd", "t-amd", "AMD Software"),
        tray(8, "fx", "t-fx", t!("FxSound: đang bật", "FxSound: on")),
        tray(9, "discord", "i-app-discord", t!("Discord: 2 tin nhắn mới", "Discord: 2 new messages")),
        tray(10, "spotify", "i-app-spotify", "Spotify"),
        tray(13, "ytm", "i-app-ytm", "ytm-rs: Jeux de vagues"),
        tray(11, "steam", "t-steam", "Steam"),
        tray(14, "usb", "t-usb", t!("Tháo thiết bị an toàn", "Safely remove hardware")),
    ];
    app.media = Some(media);
    app.agents = Some(vec![
        agent("a", t!("Thêm trang đăng nhập", "Add the sign-in page"), t!("du-an-web", "web-app"), Tool::Codex, "Codex", AgentState::WaitingCommand, 1),
        agent("b", t!("Sửa lỗi phiên hết hạn", "Fix the expired session"), "api-server", Tool::Claude, "Claude", AgentState::Running, 4),
        agent("c", t!("Viết test cho giỏ hàng", "Write tests for the cart"), t!("du-an-web", "web-app"), Tool::Antigravity, "Neon", AgentState::Done, 12),
    ]);
    app.quotas = vec![
        quota(Tool::Claude, "Max", 23, 327_300, Some((62, 4_200))),
        quota(Tool::Codex, "Plus", 8, 545_700, Some((31, 11_100))),
        quota(Tool::Antigravity, "Pro", 41, 400_000, None),
    ];
    app.notices = vec![
        notice(1, "Discord", "i-app-discord", "Minh", t!("Tối nay 7 giờ nhé, mình đặt bàn rồi", "7 tonight, I booked a table"), 2),
        notice(2, "Microsoft Edge", "i-app-edge", t!("Thư viện trường", "Campus library"), t!("Sách mượn đến hạn vào thứ 7", "Your book is due on Saturday"), 38),
        notice(3, "Docker", "t-docker", "Docker Desktop", t!("Đã cập nhật xong", "Update finished"), 95),
    ];
    app.sample = Sample {
        cpu: 18,
        gpu: Some(7),
        ram: Ram { total: 152 * GB / 10, used: 94 * GB / 10, cached: 39 * GB / 10, free: 19 * GB / 10 },
    };
    app.cpu_history = [14, 17, 13, 20, 24, 19, 15, 12, 16, 22, 27, 21, 18, 14, 11, 15, 19, 23, 20, 17, 13, 16, 21, 38, 46, 41, 29, 22, 19, 18].into();
    app.gpu_history = [5, 6, 4, 5, 7, 6, 5, 4, 5, 6, 5, 7, 6, 5, 4, 5, 6, 5, 4, 5, 6, 7, 5, 6, 5, 4, 5, 6, 8, 7].into();
    app.ram_history = [60, 60, 60, 61, 61, 60, 60, 61, 61, 61, 60, 60, 61, 61, 61, 62, 61, 61, 60, 61, 61, 61, 62, 61, 61, 61, 62, 62, 62, 62].into();
    app.detail = Some(Detail::Cpu {
        cores: vec![34, 12, 28, 9, 22, 6, 18, 41, 15, 8, 26, 11, 7, 19, 5, 13],
        mhz: 2500,
        temp: Some(49),
        top: vec![
            TopApp { name: "cargo build".into(), icon: Some(Glyph::Icon("m-rust")), amount: Amount::Percent(9.2) },
            TopApp { name: "T3 Code".into(), icon: Some(Glyph::Pic(pic("i-app-t3"))), amount: Amount::Percent(3.1) },
            TopApp { name: "Microsoft Edge".into(), icon: Some(Glyph::Pic(pic("i-app-edge"))), amount: Amount::Percent(1.8) },
            TopApp { name: "Visual Studio Code".into(), icon: Some(Glyph::Pic(pic("i-app-vscode"))), amount: Amount::Percent(1.2) },
        ],
    });
    app.cleaning = CleanState::Idle;
    app
}

/// Phần chi tiết của ô GPU, RAM và trang chọn vùng dọn.
pub fn detail_gpu(pic: &dyn Fn(&str) -> Pic) -> Detail {
    let top = |name: &str, icon: &str, p| TopApp { name: name.into(), icon: Some(Glyph::Pic(pic(icon))), amount: Amount::Percent(p) };
    Detail::Gpu {
        gpus: vec![
            Gpu {
                name: "GeForce RTX 3060".into(),
                monitors: vec![0],
                percent: Some(7),
                mem_used: 19 * GB / 10,
                mem_total: 6 * GB,
                temp: Some(47),
            },
            Gpu {
                name: "Radeon 680M".into(),
                monitors: vec![1],
                percent: Some(2),
                mem_used: 46 * GB / 100,
                mem_total: GB / 2,
                temp: Some(46),
            },
        ],
        top: vec![
            top("Microsoft Edge", "i-app-edge", 4.0),
            top("T3 Code", "i-app-t3", 2.0),
            top("Discord", "i-app-discord", 1.0),
        ],
    }
}

pub fn detail_ram(pic: &dyn Fn(&str) -> Pic) -> Detail {
    let top = |name: &str, icon: &str, b| TopApp { name: name.into(), icon: Some(Glyph::Pic(pic(icon))), amount: Amount::Bytes(b) };
    Detail::Ram {
        top: vec![
            top("Microsoft Edge", "i-app-edge", 19 * GB / 10),
            top("Visual Studio Code", "i-app-vscode", 14 * GB / 10),
            top("T3 Code", "i-app-t3", 860 * MB),
            top("Discord", "i-app-discord", 410 * MB),
        ],
    }
}

pub fn detail_clean() -> Detail {
    Detail::Clean {
        sizes: [
            Some(31 * GB / 10),
            Some(640 * MB),
            None,
            Some(110 * MB),
            Some(76 * GB / 10),
            Some(17 * GB / 10),
            None,
            None,
        ],
    }
}

/// Start đang mở trên màn chính, giống `docs/mockup/reference/start-home.png`. Các ảnh khác đổi thêm `view`, `query`, `found`.
pub fn start(pic: &dyn Fn(&str) -> Pic) -> App {
    let mut app = app(pic);
    app.config.t3code.enabled = true;
    app.agents = None;
    app.waiting = false;
    app.open = Some(Open { monitor: 0, place: Place::Start, held: true });
    // Tên, icon, ghim.
    let all: [(&str, &str, bool); 34] = [
        ("Visual Studio Code", "i-app-vscode", true),
        ("T3 Code", "i-app-t3", true),
        ("Terminal", "i-app-terminal", true),
        ("Microsoft Edge", "i-app-edge", true),
        ("File Explorer", "t-folder", true),
        ("RustyFiles", "t-rusty", true),
        ("Docker Desktop", "i-docker", true),
        ("GitHub Desktop", "m-github", true),
        ("ytm-rs", "i-app-ytm", true),
        ("Discord", "i-app-discord", true),
        ("Spotify", "i-app-spotify", true),
        (t!("Cài đặt", "Settings"), "k-settings", true),
        ("AMD Software", "t-amd", false),
        (t!("Ảnh", "Photos"), "k-image", false),
        ("Antigravity", "i-antigravity", false),
        (t!("Bảo mật Windows", "Windows Security"), "k-lock-shield", false),
        ("Camera", "k-camera", false),
        ("ChatGPT", "m-openai", false),
        ("Claude", "i-claude", false),
        ("Codex", "i-codex", false),
        ("Cursor", "m-cursor", false),
        (t!("Đồng hồ", "Clock"), "k-clock-alarm", false),
        ("FxSound", "t-fx", false),
        ("Git Bash", "i-git", false),
        (t!("Lịch", "Calendar"), "k-calendar", false),
        ("Notepad", "k-document-text", false),
        ("NVIDIA App", "t-nvidia", false),
        ("Ollama", "m-ollama", false),
        ("Paint", "k-paint-brush", false),
        ("PowerShell", "i-powershell", false),
        ("Python 3.14", "i-python", false),
        ("Steam", "t-steam", false),
        (t!("Thư", "Mail"), "k-mail", false),
        ("UniKey", "t-v", false),
    ];
    let s = &mut app.start;
    s.icons = all.iter().map(|a| (a.1.to_string(), pic(a.1))).collect();
    s.pinned = all.iter().filter(|a| a.2).map(|a| a.1.to_string()).collect();
    s.apps = all
        .iter()
        .map(|a| Installed { id: a.1.into(), name: a.0.into(), exe: String::new(), since: None, loose: false })
        .collect();
    crate::start::sort(&mut s.apps);
    let repo = |name: &str, branch: &str, dirty, ahead, ago: i64| Repo {
        path: format!("e:\\{name}"),
        name: name.into(),
        branch: branch.into(),
        dirty,
        ahead,
        used: NOW - ago,
    };
    s.repos = vec![
        repo(t!("du-an-web", "web-app"), "main", 3, 0, 300),
        repo("pilune", "main", 0, 0, 3_600),
        repo("api-server", "feat/login", 0, 2, 7_200),
        repo(t!("blog-ca-nhan", "blog"), "main", 0, 0, 86_400),
    ];
    let file = |name: &str, folder: &str, kind, minutes: i64| FileHit {
        path: format!("e:\\{folder}\\{name}"),
        name: name.into(),
        folder: folder.into(),
        kind,
        used: Some(NOW - minutes * 60),
    };
    s.recent = vec![
        file("login.tsx", t!("du-an-web", "web-app"), FileKind::Code, 20),
        file("2026-12-24-pilune-design.md", "pilune", FileKind::Document, 35),
        file(t!("Báo cáo đồ án.docx", "Project report.docx"), t!("Tài liệu", "Documents"), FileKind::Document, 120),
        file("session.ts", t!("du-an-web", "web-app"), FileKind::Code, 180),
    ];
    app
}

/// Control Center đang mở, giống `docs/mockup/reference/cc-*.png`.
pub fn control(pic: &dyn Fn(&str) -> Pic, page: ControlPage) -> App {
    let mut app = app(pic);
    app.open = Some(Open { monitor: 0, place: Place::Card(Card::Control(page)), held: true });
    let device = |id: &str, name: &str, kind, connected, battery| BtDevice {
        id: id.into(),
        name: name.into(),
        kind,
        connected,
        battery,
    };
    let output = |name: &str, kind, active| Output { id: name.into(), name: name.into(), kind, active };
    let sound = |id, name: &str, icon: &str, level| AppSound {
        id,
        name: name.into(),
        icon: Some(pic(icon)),
        level,
        muted: false,
    };
    let net = |name: &str, bars, locked| WifiNet { name: name.into(), bars, locked, known: locked, account: false };
    let display = |monitor, hz, rates: &[u32], brightness| Display {
        monitor,
        w: 1920,
        h: 1080,
        hz,
        rates: rates.into(),
        brightness: Some(brightness),
    };
    app.monitors.push(MonitorInfo { rect: Rect { x: 1920, y: 0, w: 1920, h: 1080 }, scale: 1.0, hz: 60 });
    app.control = Control {
        radios: Radios { wifi: Some(true), bluetooth: Some(true), mobile: None },
        wifi: Some(Wifi {
            issue: None,
            adapter: None,
            name: Some(t!("Nhà 5G", "Home 5G").into()),
            connected: true,
            locked: Some(true),
            ip: Some("192.168.1.23".into()),
            down: 13_002_342,
            up: 838_861,
            others: vec![net(t!("Nhà 2.4G", "Home 2.4G"), 4, true), net(t!("Điện thoại", "Phone"), 3, true), net(t!("Cafe Góc Phố", "Corner Cafe"), 2, false)],
            about: Some(Box::new(WifiAbout {
                security: "WPA2",
                standard: "Wi-Fi 6",
                mhz: Some(5_220),
                rx: 1_201,
                tx: 960,
                quality: 86,
                dbm: Some(-52),
                bssid: "3C:52:A1:08:7E:41".into(),
                mac: "A4:6B:B6:1F:20:C9".into(),
                prefix: Some(24),
                ipv6: Some("2405:4802:1a2b:3c40:91d:7fe2:44c0:18ab".into()),
                gateway: Some("192.168.1.1".into()),
                dns: vec!["1.1.1.1".into(), "8.8.8.8".into()],
                saved: true,
            })),
        }),
        devices: vec![
            device("1", t!("Tai nghe", "Headphones"), DeviceKind::Headphones, true, Some(70)),
            device("2", t!("Chuột", "Mouse"), DeviceKind::Mouse, true, Some(16)),
            device("3", t!("Điện thoại", "Phone"), DeviceKind::Phone, false, None),
        ],
        sound: Some(Sound {
            outputs: vec![
                output(t!("Loa USB", "USB speakers"), DeviceKind::Speaker, true),
                output(t!("Tai nghe", "Headphones"), DeviceKind::Headphones, false),
                output(t!("Loa laptop", "Laptop speakers"), DeviceKind::Laptop, false),
                output(t!("Màn chính", "Main display"), DeviceKind::Monitor, false),
            ],
            apps: vec![
                sound(1, "ytm-rs", "i-app-ytm", 80),
                sound(2, "Microsoft Edge", "i-app-edge", 45),
                sound(3, "Discord", "i-app-discord", 60),
                sound(4, "T3 Code", "i-app-t3", 30),
            ],
            mic: Some(Mic { name: "Micro USB".into(), level: 75, muted: false }),
        }),
        displays: Some(Displays {
            list: vec![display(0, 180, &[60, 120, 180], 72), display(1, 60, &[60], 48)],
            layout: Some(Layout::Extend),
            laptop: true,
            internal: Some(0),
            dark: true,
        }),
        power: Power {
            mode: Some(PowerMode::Balanced),
            left: Some(220),
            quiet: Some(false),
            night: Some(true),
        },
        plans: vec![
            PowerPlan { id: "381b4222-f694-41f0-9685-ff5bb260df2e".into(), name: t!("Cân bằng", "Balanced").into(), active: true },
            PowerPlan { id: "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c".into(), name: t!("Hiệu suất cao", "High performance").into(), active: false },
            PowerPlan { id: "a1841308-3541-4fab-bc81-f71556f20b4a".into(), name: t!("Tiết kiệm điện", "Power saver").into(), active: false },
        ],
        awake: Awake::Agents,
        ..Control::default()
    };
    app.widgets.machine.bt_batteries = Some(app.control.devices.iter().filter(|d| d.connected).map(|d| {
        crate::widget::machine::DeviceBattery {
            id: d.id.clone(), name: d.name.clone(), kind: d.kind, percent: d.battery, level: None, charging: false,
        }
    }).collect());
    app
}

/// Alt+Tab với năm cửa sổ, đang chọn cái thứ hai.
pub fn switch(pic: &dyn Fn(&str) -> Pic) -> App {
    let mut app = app(pic);
    app.pill = Pill::Date;
    if let Some(w) = app.apps.iter_mut().find(|a| a.id == "ytm").and_then(|a| a.windows.first_mut()) {
        w.minimized = true;
    }
    app.switch = Some(Switch { desktop: true, hover: None, show_at: 0, monitor: 0, windows: vec![21, 41, 11, 31, 51], picked: 1, filter: String::new() });
    app
}

/// Đóng góp trên GitHub, giống bảng ô vuông của mockup.
const DAYS: [u32; 179] = [
    3, 2, 3, 6, 4, 0, 2, 5, 0, 6, 0, 0, 3, 0, 2, 0, 0, 4, 6, 2, 2, 0, 4, 3, 0, 6, 0, 3,
    0, 0, 5, 5, 6, 3, 3, 6, 0, 3, 0, 5, 0, 0, 6, 3, 7, 5, 0, 0, 2, 3, 3, 7, 5, 3, 3, 2,
    4, 5, 0, 0, 5, 0, 0, 3, 4, 0, 7, 0, 0, 4, 6, 6, 9, 2, 5, 0, 3, 7, 0, 0, 6, 0, 0, 4,
    8, 5, 4, 5, 3, 0, 4, 3, 6, 0, 10, 8, 0, 0, 9, 3, 0, 5, 9, 0, 0, 5, 0, 12, 3, 7, 3, 5,
    9, 12, 3, 0, 6, 0, 4, 6, 12, 10, 6, 12, 0, 3, 11, 6, 4, 10, 12, 5, 0, 3, 5, 0, 0, 9, 5, 0,
    8, 4, 0, 8, 9, 6, 6, 3, 10, 0, 12, 5, 0, 4, 0, 12, 5, 4, 9, 0, 4, 14, 7, 15, 0, 9, 4, 0,
    9, 12, 9, 0, 14, 0, 0, 13, 12, 0, 13,
];

/// Phần của Đợt 3, giống `docs/mockup/reference/{bang3,the3,pill3,thanh3}-*.png`.
pub fn coding(pic: &dyn Fn(&str) -> Pic) -> App {
    let mut app = app(pic);
    app.themes[0].thumb = Some(pic("cole-small"));
    let repo = |name: &str, branch: &str, dirty, ahead, hours: i64| Repo {
        path: format!("D:\\code\\{name}"),
        name: name.into(),
        branch: branch.into(),
        dirty,
        ahead,
        used: NOW - hours * 3_600,
    };
    let change = |path: &str, added, removed| Change { path: path.into(), added, removed };
    let pull = |repo: &str, number, title: &str, branch: &str, minutes: i64, ci| Pull {
        url: format!("https://github.com/x/{repo}/pull/{number}"),
        repo: repo.into(),
        number,
        title: title.into(),
        branch: branch.into(),
        updated: NOW - minutes * 60,
        ci,
    };
    let port = |port, logo, name: &str, place: &str, web| Port {
        port,
        pid: u32::from(port),
        logo: Some(logo),
        icon: None,
        name: name.into(),
        place: place.into(),
        web,
    };
    let container = |name: &str, image: &str, hours: Option<i64>, ports: &[u16]| Container {
        id: name.into(),
        name: name.into(),
        image: image.into(),
        since: hours.map(|h| NOW - h * 3_600),
        ports: ports.into(),
    };
    // Mỗi pixel của cột trong mockup là 18 ms, 0 là không trả lời.
    let site = |name: &str, host: &str, bars: [u32; 16], last: Option<u32>, down: Option<i64>| {
        let mut history: Vec<_> = bars.iter().map(|&px| (px > 0).then_some(px * 18)).collect();
        history[15] = last;
        Site {
            name: name.into(),
            url: format!("https://{host}"),
            host: host.into(),
            history,
            down: down.map(|m| NOW - m * 60),
        }
    };
    let clip = |id, kind, line: &str, thumb, minutes: i64| Clip { id, kind, line: line.into(), thumb, at: NOW - minutes * 60, pinned: false };
    let wall = |id: &str, title: &str, by: &str| Wall {
        id: id.into(),
        title: title.into(),
        by: by.into(),
        thumb: Some(pic(&format!("{id}-small"))),
    };

    app.start.repos = vec![repo(t!("du-an-web", "web-app"), "main", 3, 2, 0), repo("api-server", "feat/login", 0, 0, 2), repo("pilune", "main", 0, 0, 24)];
    app.saved.code = [(18, 7_560), (19, 3_240), (20, 1_080), (21, 12_780), (22, 9_720), (23, 11_820)]
        .map(|(d, secs)| CodeDay { day: 20_787 + d, apps: vec![("Visual Studio Code".into(), secs)] })
        .into();
    app.saved.code.push(CodeDay {
        day: 20_811,
        apps: vec![("Visual Studio Code".into(), 7_800), ("Terminal".into(), 3_480), ("T3 Code".into(), 2_040)],
    });
    app.coding = Coding {
        project: Some(Project {
            repo: repo(t!("du-an-web", "web-app"), "main", 3, 2, 0),
            changes: vec![
                change("src/pages/login.tsx", 64, 8),
                change("src/api/session.ts", 21, 13),
                change("package.json", 1, 0),
            ],
        }),
        github: Some(GitHub {
            last_day: None,
            state: GitHubState::Ok,
            read_at: NOW - 60,
            reviews: vec![pull(t!("du-an-web", "web-app"), 41, t!("Bo góc các ô trong bảng chính", "Round the cards in the main panel"), "feat/bo-goc", 12, Ci::Passed)],
            mine: vec![
                pull("pilune", 12, t!("Đọc hạn mức khi mở thẻ", "Read usage when the card opens"), "han-muc", 35, Ci::Passed),
                pull("api-server", 88, t!("Đăng nhập bằng mã một lần", "Sign in with a one-time code"), "feat/login", 60, Ci::Failed(2)),
            ],
            days: DAYS.into(),
        }),
        ports: vec![
            port(5173, "i-vite", "Vite", t!("du-an-web", "web-app"), true),
            port(8000, "i-fastapi", "FastAPI", "api-server", true),
            port(5432, "i-postgres", "Postgres", "Docker", false),
            port(6379, "i-redis", "Redis", "Docker", false),
        ],
        containers: Some(vec![
            container("api-server-db", "postgres:17", Some(2), &[5432]),
            container("api-server-cache", "redis:8", Some(2), &[6379]),
            container("mailpit", "axllent/mailpit", None, &[]),
        ]),
        sites: vec![
            site("api-server", "api.du-an.dev", [9, 10, 8, 11, 9, 10, 12, 9, 8, 10, 9, 11, 9, 0, 0, 0], None, Some(3)),
            site(t!("Trang chính", "Home page"), "du-an.dev", [7, 8, 7, 9, 8, 7, 7, 8, 12, 8, 7, 8, 7, 9, 8, 8], Some(142), None),
            site(t!("Tài liệu", "Docs"), "docs.du-an.dev", [5, 5, 6, 5, 5, 7, 5, 5, 6, 5, 5, 5, 8, 5, 5, 5], Some(88), None),
        ],
        clips: vec![
            clip(6, ClipKind::Command, "npm run dev", None, 0),
            clip(5, ClipKind::Link, "github.com/tokio-rs/tokio/pull/7012", None, 4),
            clip(4, ClipKind::Color(Color::rgb(0xdd9f7e)), "#dd9f7e", None, 11),
            clip(3, ClipKind::Image(1920, 1080), t!("Ảnh 1920 × 1080", "Image 1920 × 1080"), Some(pic("bierstadt-small")), 16),
            clip(2, ClipKind::Text, t!("Cảm ơn bạn, mình đã nhận được bản sửa và sẽ xem trong hôm nay", "Thanks, I got the patch and will review it today"), None, 32),
            clip(1, ClipKind::Files(3), t!("login.tsx và 2 file khác", "login.tsx and 2 other files"), None, 60),
        ],
        walls: Some(Walls {
            ask: WallTab::Art.into(),
            state: WallsState::Ok,
            list: vec![
                wall("cole", t!("Núi Schroon sau cơn bão", "View of Schroon Mountain"), "Thomas Cole, 1838"),
                wall("pourville", t!("Thủy triều xuống ở Pourville", "Low Tide at Pourville"), "Claude Monet, 1882"),
                wall("gogh", t!("Hàng tiêu huyền lớn", "The Large Plane Trees"), "Vincent van Gogh, 1889"),
                wall("agapanthus", t!("Hoa súng (Agapanthus)", "Water Lilies (Agapanthus)"), "Claude Monet, 1915–26"),
                wall("pissarro", t!("Bìa rừng gần L'Hermitage", "Edge of the Woods Near L'Hermitage"), "Camille Pissarro, 1879"),
                wall("bierstadt", t!("Núi Starr King, Yosemite", "Mount Starr King, Yosemite"), "Albert Bierstadt, 1866"),
            ],
            current: vec![Some("cole".into())],
            busy: None,
            undo: true,
        }),
        tokens: Some(Tokens { used: 4_200_000, cached: 61_800_000, from: NOW - 14 * 3_600 - 300 }),
        hooks: [(Tool::Claude, true), (Tool::Codex, false), (Tool::Antigravity, false)]
            .map(|(tool, on)| Hooked { tool, on })
            .into(),
        ..Coding::default()
    };
    app
}
