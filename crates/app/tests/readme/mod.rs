//! Ảnh cho README: mọi bảng và mọi tiện ích, vẽ bằng bộ vẽ thật của Pilune.
//!
//! Tiện ích hỏi dịch vụ công khai (thời tiết, tỷ giá, tin, npm, crates.io, PyPI, tiền số, tình trạng
//! dịch vụ) lấy số thật qua mạng. Phần có thể là chuyện riêng của người dùng thì dùng dữ liệu mẫu.
//!
//! `PILUNE_SCENES=<thư mục> cargo test -p pilune --test scenes -- --ignored readme`, rồi `node tools/readme-stills.mjs <thư mục>`.
use super::*;

mod film;
mod promo;
mod promo_more;
use pilune::view;
use pilune_ui::node::Key;
use pilune_core::color::Color;
use pilune_core::data::*;
use pilune_core::focus::{Record, day};
use pilune_core::msg::Page;
use pilune_core::taskmgr::{self as tm, CoreKind, CpuCore, CpuPerf, DiskPerf, GpuPerf, NetPerf, PerfSnapshot, PortProto, ProcPort, ProcPriority, RamPerf, SummaryTick, TaskProc};
use pilune_core::widget::{
    self, billing::Plan, downloads as dl, intern, machine, mail, services::SERVICES,
    ics::CalendarEvent,
    time::{self, day_number},
    tools::Do as Tool_,
};
use pilune_platform::{plugins::Plugins, widgets::{Ctx, Widgets}, worker::Worker};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MB: u64 = 1 << 20;
const GB: u64 = 1 << 30;
const LIVE: [&str; 5] = ["weather", "air_quality", "sun", "currency", "news"];
const LIVE_PLUGINS: [&str; 5] = ["npm", "crates-io", "pypi", "coin", "service-status"];

fn on(app: &mut App, now: u64, e: Event) {
    app.on(now, Msg::Event(e));
}
fn act(app: &mut App, now: u64, a: Action) {
    app.on(now, Msg::Do(0, a));
}
fn machine_data(d: machine::Data) -> Event {
    Event::Widget(widget::Data::Machine(d))
}

impl Scene<'_> {
    /// Một thẻ hay một cụm đứng riêng, có nền và góc bo như khi mở thật.
    fn node(&self, name: &str, n: Node<Action>, max: f32) {
        let r = layout(self.ink, &n, max, f32::INFINITY).rect;
        self.save(name, vec![frames::loupe(r, n)]);
    }
    fn widget(&self, app: &App, id: &'static str) {
        let cx = Cx::new(app, 0, self.ink);
        self.node(&format!("w-{id}"), view::card(&cx, &Card::Widget(id)), 440.0);
    }
    /// Bảng chính đứng riêng, bỏ thanh.
    fn panel(&self, app: &App, name: &str) {
        let mut a = frames_of(self.ink, app, None);
        a.retain(|f| f.rect.w > 300.0 && f.rect.h > 80.0);
        self.save(name, a);
    }
}

/// Số thật từ mạng: đồng hồ là giờ thật để "đọc 2 phút trước" và "giờ tới" vẫn đúng.
fn online(s: &Scene, pic: &dyn Fn(&str) -> Pic) {
    let unix = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
    let (y, m, d) = pilune_core::widget::time::date_of(unix.div_euclid(86_400));
    let secs = unix.rem_euclid(86_400);
    let mut app = sample::app(pic);
    app.now = 0;
    app.clock = Clock { unix, year: y as _, month: m, day: d, weekday: ((unix.div_euclid(86_400) + 3) % 7) as _, hour: (secs / 3_600) as _, minute: (secs / 60 % 60) as _ };
    app.config.weather.place = "London".into();
    app.config.weather.latitude = 51.5085;
    app.config.weather.longitude = -0.1257;
    app.config.currency.from = "USD".into();
    app.config.currency.to = "EUR".into();
    app.config.news.sources = vec!["https://blog.rust-lang.org/feed.xml".into()];
    app.config.plugin.insert("coin".into(), [("currency".to_string(), "USD".to_string())].into());
    let dir = std::env::temp_dir().join(format!("pilune-readme-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let got: Arc<Mutex<Vec<Event>>> = Default::default();
    let emit: pilune_core::msg::Emit = {
        let got = got.clone();
        Arc::new(move |e| got.lock().unwrap().push(e))
    };
    let worker = Worker::start();
    let mut widgets = Widgets::new(Ctx { worker: worker.clone(), emit: emit.clone(), local: dir.clone(), config: app.config.clone() });
    let mut plugins = Plugins::start(&worker, dir.join("plugin"), &app.config, emit, Box::new(|_, why| eprintln!("plugin: {why}")));
    widgets.want(&LIVE, None);
    plugins.want(&LIVE_PLUGINS, None);
    // Đủ số thì dừng ngay, quá 40 giây thì bài báo mục còn thiếu ở dưới.
    for tick in 0..160 {
        std::thread::sleep(Duration::from_millis(250));
        for e in got.lock().unwrap().drain(..) {
            app.on(tick, Msg::Event(e));
        }
        let w = &app.widgets;
        let ready = |id: &str| w.plugins.iter().any(|p| p.id == id && matches!(p.state, PluginState::Ok(_)));
        if w.online.weather.is_some() && w.online.money.as_ref().is_some_and(|m| m.history.len() > 5) && w.online.news.is_some() && LIVE_PLUGINS.iter().all(|id| ready(id)) {
            break;
        }
    }
    drop((widgets, plugins));
    assert!(app.widgets.online.weather.is_some() && app.widgets.online.money.is_some() && app.widgets.online.news.is_some());
    let _ = std::fs::remove_dir_all(&dir);
    for id in LIVE {
        s.widget(&app, id);
    }
    for id in LIVE_PLUGINS {
        let p = app.widgets.plugins.iter().find(|p| p.id == id).unwrap();
        assert!(matches!(p.state, PluginState::Ok(_)), "{id}: {:?}", p.state);
        let cx = Cx::new(&app, 0, s.ink);
        s.node(&format!("p-{id}"), view::card(&cx, &Card::Widget(intern(id))), 440.0);
    }
}

fn rich(pic: &dyn Fn(&str) -> Pic) -> App {
    let mut app = sample::coding(pic);
    app.open = None;
    app.monitors = vec![MonitorInfo { rect: Rect { x: 0, y: 0, w: 1440, h: 900 }, scale: 1.0, hz: 60 }];
    let today = day_number(app.clock.year, app.clock.month, app.clock.day);

    for i in 0..30u64 {
        let w = |k: f64, p: f64| (i as f64 * k + p).sin() * 0.4 + 0.5;
        on(&mut app, i * 2_000, machine_data(machine::Data::Net(machine::NetSample {
            down: (w(0.45, 0.0) * 18.4 * MB as f64) as u64,
            up: (w(0.65, 2.8) * 2.6 * MB as f64) as u64,
            rx_total: 38 * GB / 10,
            tx_total: 640 * MB,
            adapter: "Wi-Fi 6E".into(),
            ip: Some("192.168.1.24".into()),
            gateway: Some("192.168.1.1".into()),
            dns: vec!["1.1.1.1".into(), "8.8.8.8".into()],
        })));
    }
    let drive = |l: &str, n: &str, free, total, system| machine::Drive { letter: l.into(), label: n.into(), free: free * GB, total: total * GB, system };
    on(&mut app, 60_000, machine_data(machine::Data::Drives(vec![drive("C:", "Windows", 212, 476, true), drive("D:", "Data", 624, 931, false)])));
    on(&mut app, 60_001, machine_data(machine::Data::Bin(machine::BinInfo { snapshot: Default::default(), items: 23, bytes: 418 * MB })));
    on(&mut app, 60_002, machine_data(machine::Data::Battery(machine::BatteryDetail {
        present: true, percent: 84, charging: false, plugged: false, remaining_mins: Some(320), rate_mw: Some(-6_400),
        capacity_mwh: Some(46_200), full_mwh: Some(55_000), design_mwh: Some(61_000), cycles: Some(142),
    })));
    let dev = |id: &str, name: &str, kind, p, charging| machine::DeviceBattery { id: id.into(), name: name.into(), kind, percent: Some(p), level: None, charging };
    on(&mut app, 60_003, machine_data(machine::Data::BtBatteries(vec![dev("bt:1", "Headphones", DeviceKind::Headphones, 70, false)])));
    on(&mut app, 60_004, machine_data(machine::Data::ReceiverBatteries(vec![dev("hid:2", "Mouse", DeviceKind::Mouse, 55, true), dev("hid:3", "Keyboard", DeviceKind::Keyboard, 25, false)])));
    on(&mut app, 60_005, machine_data(machine::Data::About(machine::AboutInfo { uptime_secs: 274_680, windows_name: "Windows 11 Pro".into(), windows_build: "26100".into() })));
    let mut hours = [0u32; 24];
    for (h, m) in [(8, 22), (9, 54), (10, 48), (11, 35), (12, 10), (13, 45), (14, 39)] {
        hours[h] = m * 60;
    }
    app.saved.widgets.machine.usage = [(6, 280u32), (5, 310), (4, 195), (3, 360), (2, 240), (1, 290)]
        .map(|(b, m)| machine::UsageDay { day: today - b, apps: vec![("Visual Studio Code".into(), m * 60)], hours: [0; 24] })
        .into();
    app.saved.widgets.machine.usage.push(machine::UsageDay {
        day: today,
        apps: [("Visual Studio Code", 89), ("Microsoft Edge", 64), ("Terminal", 48), ("T3 Code", 32), ("ytm-rs", 20)].map(|(n, m)| (n.into(), m * 60)).into(),
        hours,
    });

    // Lịch, giờ thế giới, hẹn, gói đăng ký.
    app.config.calendar.sources = vec!["Work".into()];
    app.config.world_clock.places = ["San Francisco", "London", "Tokyo", "New York"].map(String::from).into();
    let event = |title: &str, place: &str, from: i64, mins: i64| {
        let hm = |u: i64| (((u + 7 * 3_600).rem_euclid(86_400) / 3_600) as u8, (u.rem_euclid(3_600) / 60) as u8);
        let start = sample::NOW + from * 60;
        CalendarEvent {
            description: Default::default(),
            title: title.into(), source: "Work".into(), meeting: (place == "Google Meet").then(|| "https://meet.google.com/demo".into()), location: place.into(), all_day: false,
            start_day: today, end_day: today, start_unix: start, end_unix: start + mins * 60, start_hm: hm(start), end_hm: hm(start + mins * 60),
        }
    };
    on(&mut app, 60_006, Event::Widget(widget::Data::Time(time::Data::Calendar { events: vec![event("Standup", "Zoom", -275, 15), event("Design review", "Google Meet", 55, 60), event("Release planning", "Room 3A", 145, 45)], failed: false })));
    on(&mut app, 60_007, Event::Widget(widget::Data::Time(time::Data::ZoneOffsets { local: 420, cities: [("San Francisco", -480), ("London", 0), ("Tokyo", 540), ("New York", -300)].map(|(n, o)| (n.into(), o)).into() })));
    let when = |d| Action::Widget(widget::Do::Time(d));
    act(&mut app, 60_010, when(time::Do::BreakEvery(50)));
    act(&mut app, 60_011, when(time::Do::StopwatchStart));
    for t in [311_600, 558_100, 672_400] {
        act(&mut app, t, when(time::Do::StopwatchLap));
    }
    for s in ["Launch day 15/1", "Exam 20/2", "Holiday 30/4"] {
        act(&mut app, 700_000, when(time::Do::CountdownAdd(s.into())));
    }
    for (i, (name, cents, day)) in [("Netflix", 1549, 26), ("Spotify", 1199, 28), ("Claude", 2000, 24), ("GitHub", 400, 30), ("iCloud", 299, 27)].into_iter().enumerate() {
        assert!(SERVICES.iter().any(|x| x.0 == name) || name == "iCloud" || name == "GitHub", "{name}");
        app.saved.widgets.time.plans.push(Plan {
            id: i as u32 + 1, name: name.into(), unit: "USD".into(), amount: Some(cents), months: 1, anchor: day_number(2026, 12, day) as i32,
            trial: None, paused: false, note: String::new(), lead: 3, warned: None, notified: None,
        });
    }

    app.config.bar.right.push("subscriptions".into());
    let clock = app.clock;
    on(&mut app, 700_000, Event::Clock(clock));
    for (i, ms) in [22, 26, 24, 31, 25, 40, 29, 23, 25, 24].into_iter().enumerate() {
        on(&mut app, 700_000 + i as u64, machine_data(machine::Data::Ping(Some(ms))));
    }

    // Đồ nghề.
    let tool = |d| Action::Widget(widget::Do::Tools(d));
    act(&mut app, 700_001, tool(Tool_::UnitInput("72 F".into())));
    for n in ["Ideas\nReading corner by the window", "The museum closes at 6 pm on Sunday", "Train leaves at 08:40, platform 4"] {
        act(&mut app, 700_002, tool(Tool_::NoteAdd(n.into())));
    }
    for c in [0x1a1a2e, 0xe94560, 0xf5a623, 0x3fd07c, 0x9b59b6, 0xff6259, 0xdd9f7e, 0x4aa8ff] {
        on(&mut app, 700_003, Event::Widget(widget::Data::Color(Some(Color::rgb(c)))));
    }
    act(&mut app, 700_004, Action::Widget(widget::Do::Tab("dev_tools", 0)));
    act(&mut app, 700_005, tool(Tool_::DevInput(r#"{"name": "Pilune", "language": "Rust", "webview": false}"#.into())));

    // Tải xuống, kệ file, ảnh chụp.
    app.widgets.downloads.hyper_running = true;
    let item = |id: &str, origin, name: &str, status, done: u64, total: u64, speed, eta| dl::Item {
        id: id.into(), origin, name: name.into(), status, done: done * MB, total: Some(total * MB), speed, eta_secs: eta, path: None, dir: r"C:\Users\demo\Downloads".into(), seeding: false,
    };
    app.widgets.downloads.items = vec![
        item("p-1", dl::Origin::Pilune, "ubuntu-24.04.1-desktop-amd64.iso", dl::ItemStatus::Running, 3_620, 5_900, 48_800_000, Some(49)),
        item("hd:8000000000000002", dl::Origin::HyperDownload, "fedora-workstation-live-41.iso", dl::ItemStatus::Paused, 850, 2_300, 0, None),
        item("p-2", dl::Origin::Pilune, "rustup-init.exe", dl::ItemStatus::Done, 12, 12, 0, None),
    ];
    let shelf = |name: &str, folder: &str, size, icon: &str| ShelfItem { path: format!(r"C:\Users\demo\{folder}\{name}"), name: name.into(), folder: folder.into(), size, exists: true, icon: Some(pic(icon)) };
    app.shelf = vec![shelf("wireframe.png", "Pictures", Some(2_480_000), "k-image"), shelf("Project report.pdf", "Documents", Some(842_000), "k-document-text"), shelf("assets", "Projects", None, "f-folder")];
    app.snap_history = ["bierstadt-small", "gogh-small", "pourville-small"].iter().enumerate().map(|(i, p)| pilune_core::snap::HistoryItem {
        path: format!(r"C:\tmp\{i}.png"), name: ["Mount Starr King.png", "The Large Plane Trees.png", "Low Tide at Pourville.png"][i].into(), w: 1920, h: 1080, at: sample::NOW - 45 - 600 * i as i64, thumb: Some(pic(p)),
    }).collect();

    // Thư và tin nhắn.
    let note = |uid, from: &str, subject: &str, mins: i64| mail::MailItem { uid, box_email: "alex@example.com".into(), from: from.into(), subject: subject.into(), date: sample::NOW - mins * 60 };
    app.config.mail.accounts = vec!["alex@example.com".into()];
    on(&mut app, 700_010, Event::Widget(widget::Data::Mail(mail::Data::Report(Some(mail::MailReport { boxes: vec![mail::BoxReport {
        key: mail::entry_key("alex@example.com"), email: "alex@example.com".into(), provider: "Gmail".into(), webmail: Some("https://mail.google.com/".into()), unread: 4, total: 1_284,
        messages: vec![note(4, "Mina Park", "Notes from the design review", 15), note(3, "GitHub", "[pilune] Review requested on #18", 52), note(2, "Campus library", "Your book is due on Saturday", 130), note(1, "Sam Rivera", "Weekend hike, who is in?", 300)],
        status: mail::BoxStatus::Ok, read_at: sample::NOW,
    }] })))));
    app.pill = Pill::Media(app.media.clone().unwrap());
    app
}

/// Kế hoạch sắp xếp thật cho một thư mục mẫu, dựng bằng đúng bộ luật "Theo loại".
fn sort_files(app: &mut App) {
    use pilune_core::sort::*;
    let now = app.unix();
    let s = &mut app.sort;
    s.home_dir = r"C:\Users\demo".into();
    s.config.folders = ["Downloads", "Desktop"].map(|n| Folder { path: format!(r"C:\Users\demo\{n}"), watch: n == "Downloads", rules: preset_by_kind() }).to_vec();
    s.sync_rule_ids();
    s.icons = pilune_platform::sort::load_base_icons();
    s.entries = ["Invoice.pdf", "Project report.pdf", "Meeting notes.docx", "Lighthouse.jpg", "Harbour.jpg", "Screen recording.mp4", "assets.zip", "Setup.exe"].iter().enumerate()
        .map(|(i, n)| Entry { name: n.to_string(), size: 4_096, created: now, modified: now, date: (2026, 12, 24), is_dir: false, from: vec![], file_id: FileId { volume: 1, index: i as _ } })
        .collect();
    s.plan = Some(plan(&PlanInput { folder: &s.config.folders[0], entries: &s.entries, existing: &s.existing, existing_dirs: &s.existing_dirs, home_dir: &s.home_dir, now_unix: now }));
    s.set_folder_count(r"C:\Users\demo\Desktop", 3);
}

#[allow(clippy::too_many_arguments)]
fn proc(pic: &dyn Fn(&str) -> Pic, pid: u32, ppid: u32, name: &str, exe: &str, icon: &str, cpu: f32, ram: u64, disk: u64, gpu: f32, window: bool) -> TaskProc {
    TaskProc {
        pid, ppid, start: pid as u64 * 10, started_unix: sample::NOW - 7_200, name: name.into(), exe: exe.into(), path: format!(r"C:\Program Files\{name}\{exe}"),
        disk_read_total: 120 * MB, disk_write_total: 42 * MB,
        icon: if icon.is_empty() { pilune_platform::procs::program_icon() } else { Some(pic(icon)) },
        cpu, ram: ram * MB, disk_read_bps: disk * 1024, disk_write_bps: disk * 300, net_bps: 0, gpu, threads: 24, handles: 640, has_window: window, hung: false, in_windows: false,
        critical: false, eco: cpu < 0.2, elevated: false, priority: Some(ProcPriority::Normal),
        ports: if pid == 4300 { vec![ProcPort { proto: PortProto::Tcp, port: 5173 }] } else { vec![] },
    }
}

fn task_manager(s: &Scene, pic: &dyn Fn(&str) -> Pic) -> App {
    let mut app = sample::app(pic);
    app.home_dir = r"C:\Users\demo".into();
    act(&mut app, 1_000, Action::TaskMgr(tm::Do::Open { select: None }));
    let list = vec![
        proc(pic, 4120, 1000, "Visual Studio Code", "Code.exe", "i-app-vscode", 6.4, 680, 2_100, 3.4, true),
        proc(pic, 4204, 4120, "rust-analyzer", "rust-analyzer.exe", "", 11.6, 1_120, 9_400, 0.0, false),
        proc(pic, 4300, 4120, "Node.js", "node.exe", "i-node", 1.8, 212, 120, 0.0, false),
        proc(pic, 5100, 1000, "Microsoft Edge", "msedge.exe", "i-app-edge", 4.2, 1_460, 640, 7.1, true),
        proc(pic, 5300, 1000, "T3 Code", "T3Code.exe", "i-app-t3", 2.6, 520, 80, 1.2, true),
        proc(pic, 5500, 1000, "Terminal", "WindowsTerminal.exe", "i-app-terminal", 0.6, 96, 0, 0.4, true),
        proc(pic, 6200, 1000, "Docker Desktop", "com.docker.backend.exe", "t-docker", 1.9, 740, 310, 0.0, false),
        proc(pic, 6300, 1000, "Discord", "Discord.exe", "i-app-discord", 0.9, 388, 20, 0.8, true),
        proc(pic, 6400, 1000, "Spotify", "Spotify.exe", "i-app-spotify", 0.7, 264, 40, 0.2, true),
        proc(pic, 6500, 1000, "Pilune", "pilune.exe", "", 0.1, 33, 0, 0.1, false),
        proc(pic, 6600, 1000, "Ollama", "ollama.exe", "t-ollama", 0.0, 118, 0, 0.0, false),
    ];
    let perf = PerfSnapshot {
        cpu: CpuPerf {
            name: "16-core processor".into(), usage: 31, mhz: 3_840, max_mhz: 4_800, processes: 214, threads: 3_120, handles: 98_420, uptime_secs: 192_240, temp: Some(54), has_hybrid: true,
            cores: [64, 48, 52, 36, 41, 29, 33, 22, 19, 24, 15, 18, 11, 14, 9, 12].iter().enumerate().map(|(i, &usage)| CpuCore { id: i as _, kind: if i < 8 { CoreKind::Performance } else { CoreKind::Efficiency }, usage }).collect(),
        },
        ram: RamPerf { total: 32 * GB, used: 18 * GB, standby: 7 * GB, free: 7 * GB, commit_used: 24 * GB, commit_limit: 38 * GB, speed_mts: 5_600, slots_used: 2, slots_total: 2, mem_type: "DDR5".into() },
        disks: vec![DiskPerf { id: 0, name: "Disk 0 (C:)".into(), letters: vec!["C:".into()], busy: 24.5, read_bps: 148 * MB, write_bps: 42 * MB, latency_ms: 1.4, free: 212 * GB, total: 476 * GB }],
        nets: vec![NetPerf {
            luid: 101, name: "Wi-Fi".into(), desc: "Wi-Fi 6E".into(), recv_bps: 12 * MB, sent_bps: MB, rx_total: 4 * GB, tx_total: 820 * MB, link_bps: 1_200_000_000, ipv4: "192.168.1.24".into(), gateway: "192.168.1.1".into(), dns: vec!["1.1.1.1".into()],
        }],
        gpus: vec![GpuPerf { name: "Graphics card".into(), usage: 22, mem_used: 2 * GB, mem_total: 8 * GB, temp: Some(58) }],
    };
    for step in 0..60u64 {
        let wave = ((step as f32 * 0.24).sin() * 11.0 + (step as f32 * 0.9).cos() * 5.0).round();
        let mut p = perf.clone();
        p.cpu.usage = (34.0 + wave) as u8;
        p.gpus[0].usage = (24.0 + wave / 2.0) as u8;
        let summary = SummaryTick { cpu: p.cpu.usage, ram_pct: 56, ram_used: p.ram.used, ram_total: p.ram.total, disk_bps: 190 * MB, disk_busy: 24, net_bps: 13 * MB, gpu: Some(p.gpus[0].usage) };
        on(&mut app, 10_000 + step * 1_000, Event::TaskMgr(tm::Data::Snapshot { self_pid: 99_999, list: list.clone(), summary, net_supported: false, perf: Some(Box::new(p)) }));
    }
    let vh = view::taskmgr::list_viewport_height(view::taskmgr::SIZE.1, false);
    act(&mut app, 100_000, Action::TaskMgr(tm::Do::SetViewport(vh)));
    act(&mut app, 100_001, Action::TaskMgr(tm::Do::ToggleExpand(pilune_core::procs::ProcKey { pid: 4120, start: 41_200 })));
    let shot = |app: &App, name: &str| s.save(name, vec![frames::taskmgr(&Cx::new(app, 0, s.ink), app.taskmgr.as_ref().unwrap())]);
    shot(&app, "tm-procs");
    act(&mut app, 100_002, Action::TaskMgr(tm::Do::Page(tm::Page::Performance)));
    shot(&app, "tm-perf");
    for i in 0..10u64 {
        let mut p = perf.clone();
        p.cpu.usage = [31, 42, 38, 52, 47, 35, 29, 44, 58, 36][i as usize];
        p.gpus[0].usage = p.cpu.usage / 2 + 8;
        for (k, c) in p.cpu.cores.iter_mut().enumerate() {
            c.usage = (c.usage + ((i + 1) * 17 + k as u64 * 11) as u8 % 30).min(99);
        }
        let summary = SummaryTick {
            cpu: p.cpu.usage,
            ram_pct: 56,
            ram_used: p.ram.used,
            ram_total: p.ram.total,
            disk_bps: 190 * MB,
            disk_busy: 24,
            net_bps: 13 * MB,
            gpu: Some(p.gpus[0].usage),
        };
        on(
            &mut app,
            110_000 + i * 1_000,
            Event::TaskMgr(tm::Data::Snapshot {
                self_pid: 99_999,
                list: list.clone(),
                summary,
                net_supported: false,
                perf: Some(Box::new(p)),
            }),
        );
        shot(&app, &format!("tm-perf-{i}"));
    }
    app
}

fn terminal(s: &Scene) {
    use pilune_core::term::{State, Tabs};
    use pilune_platform::term::{Screen, Size};
    let mut tabs = Tabs::default();
    let id = tabs.add(String::new());
    let (b, c) = (tabs.add(String::new()), tabs.add(String::new()));
    tabs.show(id, 0);
    tabs.get(id).unwrap().title = "pilune".into();
    tabs.get(b).unwrap().title = "Claude Code".into();
    tabs.get(c).unwrap().title = "cmd".into();
    tabs.get(c).unwrap().admin = true;
    tabs.signal(b, State::Wait, 0);
    let mut screen = Screen::new(Size(112, 15));
    screen.feed("\x1b[34mPS C:\\code\\pilune>\x1b[0m \x1b[33mgit\x1b[0m log --oneline -4\r\n\x1b[33m0e4d780\x1b[0m Moving the mouse no longer wakes the main thread\r\n\x1b[33mfbb9bd4\x1b[0m Reuse one memory DC on the tray thread\r\n\x1b[33m85c1da3\x1b[0m Keep the cover until the next one arrives\r\n\x1b[33ma73125e\x1b[0m Settings in 11 sections, with undo\r\n\r\n\x1b[34mPS C:\\code\\pilune>\x1b[0m \x1b[33mcargo\x1b[0m test -p pilune-core\r\n\x1b[1;32m   Compiling\x1b[0m pilune-core v0.1.0\r\n\x1b[1;32m    Finished\x1b[0m `test` profile in 21.4s\r\n\x1b[1;32m     Running\x1b[0m unittests src\\lib.rs\r\n\r\n".as_bytes());
    screen.feed(b"\x1b[34mPS C:\\code\\pilune>\x1b[0m ");
    let mut rows = Vec::new();
    view::term::update(&mut rows, &mut screen, "Cascadia Mono", 14.0, true);
    let r = RectF { x: 0.0, y: 0.0, w: 980.0, h: 360.0 };
    let f = view::term::frame(&tabs, &rows, &sample::app(&|n| sample_pic(s.ink, n)).themes[0], r, 20.0, 200);
    let n = f.content.fill(f.fill).radius(16.0);
    let l = layout(s.ink, &n, r.w, r.h);
    if let Some(dir) = &s.dir {
        save_png(&paint(s.ink, &n, &l, 2.5), &dir.join("term-0.png")).unwrap();
        std::fs::write(dir.join("term.json"), "[{\"file\":\"term-0.png\",\"rect\":[230,40,980,360],\"radius\":16}]").unwrap();
    }
}

/// Bài hát thật, bìa lấy từ Apple ngay lúc chạy nên kho mã không chứa file bìa.
fn real_song(app: &App, id: u32) -> (Media, Pic) {
    let get = |url: &str| pilune_platform::http::get(url, 8 << 20, Duration::from_secs(20)).unwrap().body;
    let found: serde_json::Value = serde_json::from_slice(&get(&format!("https://itunes.apple.com/lookup?id={id}&country=us"))).unwrap();
    let song = &found["results"][0];
    let text = |k: &str| song[k].as_str().unwrap().to_string();
    let cover = pilune_ui::load_cover(&get(&text("artworkUrl100").replace("100x100", "1200x1200")), 768).unwrap();
    let length = song["trackTimeMillis"].as_u64().unwrap();
    let media = Media { title: text("trackName"), artist: text("artistName"), album: text("collectionName"), cover: Some(cover.clone()), position: 72_000, length, ..app.media.clone().unwrap() };
    (media, cover)
}

/// Câu được để rõ trong ảnh.
const LINE: usize = 8;

/// Lời thật từ LRCLIB, chỉ nằm trong thư mục khung.
fn real_lyrics() -> pilune_core::lyrics::Lyrics {
    let reply = pilune_platform::http::get("https://lrclib.net/api/get?artist_name=The%20Weeknd&track_name=Blinding%20Lights&album_name=After%20Hours&duration=200", 1 << 20, Duration::from_secs(20)).unwrap();
    let found: serde_json::Value = serde_json::from_slice(&reply.body).unwrap();
    parse_lrc(found["syncedLyrics"].as_str().unwrap())
}

fn find_key(n: &mut Node<Action>, key: Key) -> Option<&mut Node<Action>> {
    if n.key == Some(key) {
        return Some(n);
    }
    match &mut n.kind {
        Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) => k.iter_mut().find_map(|n| find_key(n, key)),
        _ => None,
    }
}

/// Trang lời đang chạy với bìa động. Lượt đầu chỉ tải `cover.mp4`, script tách khung vào `cover/` rồi chạy lại.
fn moving(s: &Scene, pic: &dyn Fn(&str) -> Pic) {
    let dir = s.dir.clone().unwrap();
    let mut app = rich(pic);
    let (song, _) = real_song(&app, 1499378607);
    let video = dir.join("cover.mp4");
    if !video.exists() {
        let (tx, rx) = std::sync::mpsc::channel();
        let cache = dir.join("cover-cache");
        let source = pilune_platform::artwork::ArtworkSource::start(cache, Arc::new(move |e| drop(tx.send(e))));
        source.fetch(pilune_core::artwork::art_key(&song, pilune_core::config::CoverQuality::Sharp));
        let Event::Artwork(_, Some(path)) = rx.recv_timeout(Duration::from_secs(60)).unwrap() else { panic!("Apple không có bìa động cho bài này") };
        std::fs::copy(path, &video).unwrap();
    }
    let mut covers: Vec<_> = std::fs::read_dir(dir.join("cover")).into_iter().flatten().map(|f| f.unwrap().path()).collect();
    covers.sort();
    if covers.is_empty() {
        return eprintln!("Chạy node tools/readme-stills.mjs <thư mục> --cover rồi chạy lại bài này");
    }
    let lyrics = real_lyrics();
    let (from, change, to) = (lyrics.lines[LINE].at, lyrics.lines[LINE + 1].at, lyrics.lines[LINE + 2].at);
    let start = Media { position: from, ..song };
    let key = track_key(&start).unwrap();
    play(&mut app, &start);
    let zero = app.now;
    on(&mut app, zero, Event::Lyrics(key, Some(lyrics)));
    app.open = Some(Open { monitor: 0, place: Place::Panel(Page::Lyrics), held: true });
    let frames = (to - from) * FPS / 1_000;
    for i in 0..frames {
        let cover = pilune_ui::load_cover(&std::fs::read(&covers[(SKIP + i as usize) % covers.len()]).unwrap(), 768).unwrap();
        *s.art.borrow_mut() = Some(Surface::cover(20 + i, None).with_preview(Some(cover)));
        app.now = zero + i * 1_000 / FPS;
        let mut all = frames_of(s.ink, &app, s.art.borrow().as_ref());
        all.retain(|f| f.rect.h > 200.0);
        // App trượt dòng bằng hiệu ứng của Windows. Ở đây vẽ từng khung nên tự tính chỗ đứng.
        let since = (from + app.now - zero) as f32 + 180.0 - change as f32;
        if (0.0..450.0).contains(&since) {
            let left = (1.0 - since / 450.0).powi(3);
            for f in &mut all {
                if let Some(n) = find_key(&mut f.content, Key::of("lyrics-viewport")) {
                    n.pad[1] += 48.0 * left;
                }
            }
        }
        s.save(&format!("m-{i:03}"), all);
    }
}
const FPS: u64 = 15;
/// Bìa động này đứng một màu đỏ 11 giây đầu rồi mới đổi màu.
const SKIP: usize = 11 * FPS as usize;

fn play(app: &mut App, song: &Media) {
    let song = Media { at: app.now, ..song.clone() };
    on(app, song.at, Event::Media(Some(song.clone())));
    if let Some(w) = app.apps.iter_mut().find(|a| a.id == "ytm").and_then(|a| a.windows.first_mut()) {
        w.title = song.title.clone();
    }
    app.pill = Pill::Media(song);
}

/// Cả màn hình: thanh, pill và bảng đang mở, đúng vị trí như khi chạy.
fn desktop(s: &Scene, pic: &dyn Fn(&str) -> Pic) {
    let open = |place| Some(Open { monitor: 0, place, held: true });
    let page = |name: &str, p: Page, app: &mut App| {
        app.open = open(Place::Panel(p));
        s.shot(name, app);
    };
    let mut app = rich(pic);
    let (song, song_cover) = real_song(&app, 1499378607); // Blinding Lights, The Weeknd
    let (next, _) = real_song(&app, 1657869393); // Kill Bill, SZA
    play(&mut app, &song);
    app.config.bar.left = ["project", "github", "machine", "quota"].map(String::from).into();
    s.shot("d-rest", &app);

    *s.art.borrow_mut() = Some(Surface::cover(8, None).with_preview(Some(song_cover)));
    page("d-home", Page::Home, &mut app);

    // Script ghép ảnh làm mờ mọi câu trừ câu đang hát.
    let lyrics = real_lyrics();
    let (at, next_at) = (lyrics.lines[LINE].at, lyrics.lines[LINE + 1].at);
    let singing = Media { position: at + (next_at - at) / 2 - 700, ..song };
    let key = track_key(&singing).unwrap();
    play(&mut app, &singing);
    let now = app.now;
    on(&mut app, now, Event::Lyrics(key, Some(lyrics)));
    app.now += 700;
    page("d-lyrics", Page::Lyrics, &mut app);
    *s.art.borrow_mut() = None;
    play(&mut app, &next);

    let today = day(&app.clock);
    let f = app.saved.focus.get_or_insert_default();
    f.breaks = true;
    for (i, m) in [50, 25, 65, 0, 30, 90, 45].into_iter().enumerate() {
        f.history.push(Record { start: 0, day: today - 6 + i as i64, seconds: m * 60, task: None, completed: true });
    }
    for (name, p) in [("d-agents", Page::Agents), ("d-quota", Page::Quota), ("d-project", Page::Project), ("d-ports", Page::Ports), ("d-sites", Page::Sites), ("d-clips", Page::Clips), ("d-focus", Page::Focus), ("d-timer", Page::Timer), ("d-todos", Page::Todos), ("d-code", Page::Code), ("d-shelf", Page::Shelf), ("d-layouts", Page::Layouts)] {
        page(name, p, &mut app);
    }

    // Trả lời tin nhắn ngay trên pill.
    let button = |label: &str, style: &str, input: Option<&str>| ToastButton { label: label.into(), style: style.into(), input: input.map(Into::into), target: Activation::Callback { clsid: 0, args: String::new(), background: false } };
    let mut n = app.notices[0].clone();
    n.id = 900;
    n.title = "Mina Park".into();
    n.body = "The train gets in at six. Dinner after?".into();
    n.toast = Toast { inputs: vec![ToastInput { id: "msg".into(), hint: "Reply…".into(), ..Default::default() }], buttons: vec![button("Send", "Success", Some("msg")), button("Mark as read", "", None)], ..Default::default() }.into();
    app.notices.insert(0, n);
    page("d-notices", Page::Notices, &mut app);
    act(&mut app, 800, Action::Open(Place::Panel(Page::Reply(900))));
    act(&mut app, 801, Action::NoticeEdit(0, "Yes! I will book the table by the window.".into(), false));
    s.shot("d-reply", &app);

    // Dọn máy.
    for (group, name, mb, default) in [(0, "Your temp files", 2_530u64, true), (0, "Thumbnails", 226, true), (0, "Recycle bin", 520, false), (2, "Cargo", 3_800, false), (2, "VS Code", 860, true), (3, "Edge", 1_500, true), (4, "old-prototype", 462, false)] {
        app.sweep.rows.push(pilune_core::sweep::Row {
            id: name.into(), group, name: name.into(), bytes: mb << 20, default,
            note: if name == "Recycle bin" { "Permanent · All drives" } else if default { "Safe · App rebuilds" } else { "Download again · Tool cache" }.into(),
            drives: [("C:".into(), mb << 20)].into(), ..Default::default()
        });
    }
    page("d-sweep", Page::Sweep, &mut app);

    sort_files(&mut app);
    page("d-sort", Page::Sort, &mut app);

    let mut start = sample::start(pic);
    start.monitors = app.monitors.clone();
    play(&mut start, &next);
    start.start.icons.insert(pilune_core::windows_pages::SETTINGS_ICON_KEY.into(), pic("k-settings"));
    s.shot("d-start", &start);
    act(&mut start, 20, Action::StartType("spot".into()));
    s.shot("d-search", &start);
    act(&mut start, 30, Action::StartType("15% of 240".into()));
    s.shot("d-calc", &start);

    let mut control = rich(pic);
    play(&mut control, &next);
    control.control = sample::control(pic, ControlPage::Main).control;
    for (name, p) in [("d-control", ControlPage::Main), ("d-sound", ControlPage::Sound), ("d-wifi", ControlPage::Wifi), ("d-bluetooth", ControlPage::Bluetooth), ("d-display", ControlPage::Display)] {
        control.open = open(Place::Card(Card::Control(p)));
        s.shot(name, &control);
    }
    control.open = None;
    control.switch = sample::switch(pic).switch;
    s.shot("d-switch", &control);

    let mut chat = rich(pic);
    play(&mut chat, &next);
    chat.config.chat.enabled = true;
    let fx = &mut Vec::new();
    chat.chat.draft = "How far does light travel in one nanosecond?".into();
    chat.chat.act(pilune_core::ask::Do::Send, fx);
    let Some(pilune_core::msg::Effect::Chat(Some(req))) = fx.pop() else { panic!("chưa gửi câu hỏi") };
    chat.chat.update(pilune_core::ask::Update {
        id: req.id,
        text: "About **30 cm**, roughly the length of a ruler.\n\n$$d = c \\cdot t = 2.998 \\times 10^{8} \\cdot 10^{-9} \\approx 0.30$$\n\n- In glass it is closer to 20 cm\n- At 5 GHz a CPU cycle lasts 0.2 ns, so light covers 6 cm\n\n```rust\nlet metres = 299_792_458.0 * 1e-9;\n```\n".into(),
        done: true,
        error: None,
    });
    chat.open = open(Place::Chat);
    s.shot("d-chat", &chat);

    app.open = None;
    app.widgets.plugins = pilune_platform::plugins::BUNDLED.iter().filter(|(id, _)| !LIVE_PLUGINS[..4].contains(id)).map(|(id, _)| plugin(id)).collect();
    for tab in Tab::ALL.into_iter().chain([Tab::Hello]) {
        s.save(&format!("s-{tab:?}"), vec![frames::settings(&Cx::new(&app, 0, s.ink), &Settings { tab, ..Settings::default() })]);
    }
}

fn gallery(s: &Scene, pic: &dyn Fn(&str) -> Pic) {
    let app = rich(pic);
    for w in widget::ALL.iter().filter(|w| !LIVE.contains(&w.id)) {
        if let Some(page) = &w.page {
            let mut a = rich(pic);
            a.open = Some(Open { monitor: 0, place: Place::Panel(*page), held: true });
            s.panel(&a, &format!("w-{}", w.id));
        } else if let Some(card) = match w.id {
            "machine" => Some(Card::Machine(pilune_core::msg::Tab::Cpu)),
            "quota" => Some(Card::Quota),
            "project" => Some(Card::Project),
            "github" => Some(Card::GitHub),
            "wallpaper" => Some(Card::Walls(pilune_core::data::WallTab::Art)),
            "apps" | "music" => None,
            id => Some(Card::Widget(id)),
        } {
            let cx = Cx::new(&app, 0, s.ink);
            s.node(&format!("w-{}", w.id), view::card(&cx, &card), 460.0);
        }
    }
    for (id, page) in [("agent", Page::Agents), ("layouts", Page::Layouts)] {
        let mut a = rich(pic);
        a.open = Some(Open { monitor: 0, place: Place::Panel(page), held: true });
        s.panel(&a, &format!("w-{id}"));
    }
    for (id, _) in pilune_platform::plugins::BUNDLED {
        if !LIVE_PLUGINS.contains(id) {
            let mut a = rich(pic);
            a.widgets.plugins = vec![plugin(id)];
            let cx = Cx::new(&a, 0, s.ink);
            s.node(&format!("p-{id}"), view::card(&cx, &Card::Widget(intern(id))), 440.0);
        }
    }
}

fn windows(s: &Scene, pic: &dyn Fn(&str) -> Pic) {
    let _ = task_manager(s, pic);
    terminal(s);
}

use film::{film, film_tools};
use promo_more::{promo_bar, promo_plans, promo_rest, promo_snap, promo_tools};
use promo::{promo_cards, promo_day, promo_looks, promo_song};

type Draw = fn(&Scene, &dyn Fn(&str) -> Pic);

fn draw(f: Draw) {
    let ink = Ink::new().unwrap();
    lang::set_english(true);
    let dir = PathBuf::from(std::env::var_os("PILUNE_SCENES").expect("đặt CANH là thư mục ra"));
    std::fs::create_dir_all(&dir).unwrap();
    f(&Scene { ink: &ink, art: Default::default(), dir: Some(dir) }, &|s| sample_pic(&ink, s));
}

macro_rules! pictures {
    ($($name:ident: $f:ident),*) => { mod pictures { $(
        #[test]
        #[ignore = "Chỉ chạy khi làm ảnh cho README, bài online cần mạng"]
        fn $name() {
            super::draw(super::$f);
        }
    )* } };
}
pictures!(live: online, cards: gallery, big_windows: windows, screens: desktop, motion: moving, film: film, tools: film_tools, promo_looks: promo_looks, promo_cards: promo_cards, promo_day: promo_day, promo_song: promo_song, promo_bar: promo_bar, promo_snap: promo_snap, promo_plans: promo_plans, promo_tools: promo_tools, promo_rest: promo_rest);

fn jalali_preview(s: &Scene, pic: &dyn Fn(&str) -> Pic) {
    let mut app = sample::app(pic);
    app.clock.year = 2026; app.clock.month = 12; app.clock.day = 30; app.clock.weekday = 2;
    app.config.bar.left = vec!["calendar".into()];
    app.config.bar.right = vec!["date".into(), "time".into()];
    app.config.clock.weekday = true;
    app.config.clock.date = pilune_core::config::DateStyle::Text;
    app.config.pill.tiles = vec!["calendar".into()];
    app.config.music.album_background = pilune_core::config::AlbumBackground::Off;
    app.themes[0].top = Color::rgb(0x232428);
    app.themes[0].deep = Color::rgb(0x1b1c1f);
    app.themes[0].accent = Color::rgb(0xf0a64a);
    app.themes[0].accent_light = Color::rgb(0xf0a64a);
    app.themes[0].backdrop = None;
    app.themes[0].surface.panel_backdrop = false;
    app.config.calendar.week_start = pilune_core::config::WeekStart::Saturday;
    for (name, mode) in [("gregorian", pilune_core::config::CalendarMode::Gregorian), ("jalali", pilune_core::config::CalendarMode::Jalali), ("both", pilune_core::config::CalendarMode::Both)] {
        app.config.calendar.mode = mode;
        let cx = Cx::new(&app,0,s.ink);
        s.node(&format!("calendar-{name}"), view::card(&cx, &Card::Widget("calendar")), 376.0);
        s.save(&format!("bar-{name}"), frames::bar(&cx, W).0);
        app.pill = Pill::Date;
        app.waiting = false;
        let cx = Cx::new(&app,0,s.ink);
        s.node(&format!("date-pill-{name}"), view::pill(&cx), 440.0);
        app.open = Some(Open { monitor: 0, place: Place::Panel(Page::Home), held: true });
        s.panel(&app, &format!("tiles-{name}"));
        if name == "both" { s.save("calendar-settings", vec![frames::settings(&Cx::new(&app,0,s.ink), &Settings { tab: Tab::Calendar, ..Settings::default() })]); }
    }
}
#[test]
#[ignore = "Render calendar previews with PILUNE_SCENES set"]
fn render_jalali_preview() { draw(jalali_preview); }
