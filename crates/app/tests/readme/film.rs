//! Các bước của từng đoạn phim ngắn trong README. Mỗi bước là một trạng thái thật của app,
//! `tools/readme-film.mjs` nối chúng lại bằng con trỏ, phím bấm và chuyển động lò xo.
use super::*;
use pilune::view::snap::{
    ToolbarCmd, alpha_blit, compose_editing, compose_selection, render_export,
};
use pilune_core::ask;
use pilune_core::clip_kind::Filter;
use pilune_core::coding::ClipDo;
use pilune_core::config::{AppGroup, Edge, Shape};
use pilune_core::data::{ActiveDownload, Bitmap, TimerKind};
use pilune_core::msg::{Effect, Hot};
use pilune_core::snap::{
    Annotation, Editor, MonitorShot, PALETTE, SelectionState, StrokeSize, ToolKind, crop_virtual,
};
use pilune_core::sweep;
use pilune_core::taskmgr::{
    ConnEntry, ConnProto, ConnState, StartupItem, StartupSource,
    history::{HistoryStore, RawHistorySample, TopApp},
};

pub(super) fn open(app: &mut App, place: Place) {
    app.open = Some(Open {
        monitor: 0,
        place,
        held: true,
    });
}

/// Một máy cho mọi đoạn phim, để thanh không đổi chỗ giữa hai đoạn.
pub(super) fn stage(pic: &dyn Fn(&str) -> Pic, song: &Media) -> App {
    let mut a = rich(pic);
    // Qua khỏi những tin ngắn mà dữ liệu mẫu vừa gửi vào.
    let later = a.now + 10_000;
    on(&mut a, later, Event::Wake);
    play(&mut a, song);
    a.config.bar.left = ["project", "github", "machine", "quota"]
        .map(String::from)
        .into();
    a.config.chat.enabled = true;
    a.start = sample::start(pic).start;
    a.start.icons.insert(
        pilune_core::windows_pages::SETTINGS_ICON_KEY.into(),
        pic("k-settings"),
    );
    a.control = sample::control(pic, ControlPage::Main).control;
    let today = day(&a.clock);
    let f = a.saved.focus.get_or_insert_default();
    f.breaks = true;
    for (i, m) in [50, 25, 65, 0, 30, 90, 45].into_iter().enumerate() {
        f.history.push(Record {
            start: 0,
            day: today - 6 + i as i64,
            seconds: m * 60,
            task: None,
            completed: true,
        });
    }
    a
}

/// Gõ dần từng chữ.
pub(super) fn typed(text: &str) -> impl Iterator<Item = &str> {
    text.char_indices().map(|(i, c)| &text[..i + c.len_utf8()])
}

pub(super) fn wallpaper(name: &str, max: (u32, u32)) -> Pic {
    pilune_ui::load(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../docs/mockup/assets/{name}.webp")),
        max,
    )
    .unwrap()
}

pub(super) fn film(s: &Scene, pic: &dyn Fn(&str) -> Pic) {
    let (song, _) = real_song(&rich(pic), 1657869393); // Kill Bill, SZA
    let new = || stage(pic, &song);
    bar(s, new());
    pill(s, new(), pic);
    start(s, new());
    notice(s, new(), pic);
    control(s, new());
    switch(s, new(), pic);
    clips(s, new());
    agents(s, new());
    chat(s, new());
    focus(s, new());
    files(s, new());
    themes(s, new());
}

pub(super) fn film_tools(s: &Scene, pic: &dyn Fn(&str) -> Pic) {
    let (song, _) = real_song(&rich(pic), 1657869393);
    taskmgr(s, pic);
    term(s, pic);
    snap(s, stage(pic, &song));
}

fn bar(s: &Scene, mut a: App) {
    s.shot("f-rest", &a);
    let base = a.config.clone();
    for (name, place) in [
        ("preview", Place::Card(Card::Windows("vscode".into()))),
        ("appmenu", Place::Menu(Menu::App("vscode".into()))),
        ("quick", Place::Menu(Menu::Windows)),
        ("tray", Place::Card(Card::Tray)),
        (
            "machine",
            Place::Card(Card::Machine(pilune_core::msg::Tab::Cpu)),
        ),
        ("github", Place::Card(Card::GitHub)),
        ("cardquota", Place::Card(Card::Quota)),
        ("cardproject", Place::Card(Card::Project)),
    ] {
        open(&mut a, place);
        s.shot(&format!("f-{name}"), &a);
    }
    a.open = None;
    a.config.pill.shape = Shape::Notch;
    s.shot("f-notch", &a);
    open(&mut a, Place::Panel(Page::Home));
    s.shot("f-notch-home", &a);
    a.open = None;
    a.config = base.clone();
    a.config.bar.position = Edge::Bottom;
    s.shot("f-below", &a);
    open(&mut a, Place::Card(Card::Windows("vscode".into())));
    s.shot("f-below-preview", &a);
    a.open = None;
    a.config = base;
    let now = a.now;
    let apps = a.apps.clone();
    on(&mut a, now, Event::Apps(apps));
    a.config.apps.groups = vec![AppGroup {
        name: "Work".into(),
        apps: vec!["vscode".into(), "terminal".into(), "edge".into()],
    }];
    s.shot("f-group", &a);
    open(&mut a, Place::Card(Card::Group(0)));
    s.shot("f-group-open", &a);
}

fn pill(s: &Scene, mut a: App, pic: &dyn Fn(&str) -> Pic) {
    for (name, page) in [
        ("home", Page::Home),
        ("agents", Page::Agents),
        ("quota", Page::Quota),
        ("project", Page::Project),
        ("ports", Page::Ports),
        ("sites", Page::Sites),
        ("todos", Page::Todos),
        ("code", Page::Code),
        ("timer", Page::Timer),
        ("shelf", Page::Shelf),
        ("layouts", Page::Layouts),
    ] {
        open(&mut a, Place::Panel(page));
        s.shot(&format!("f-{name}"), &a);
    }
    a.open = None;
    for (name, face) in [
        (
            "code",
            Pill::Code {
                app: "Messages".into(),
                code: "482913".into(),
                ends: a.now + 60_000,
            },
        ),
        (
            "headset",
            Pill::Headset(Headset {
                name: "Headphones".into(),
                kind: DeviceKind::Headphones,
                battery: Some(80),
            }),
        ),
        (
            "volume",
            Pill::Volume(Volume {
                level: 64,
                muted: false,
            }),
        ),
        (
            "download",
            Pill::Download(vec![ActiveDownload {
                name: "ubuntu-24.04.1.iso".into(),
                bytes: 3_620 * MB,
                speed: 48_800_000,
            }]),
        ),
        (
            "done",
            Pill::DownloadDone(DownloadDone {
                name: "ubuntu-24.04.1.iso".into(),
                path: String::new(),
            }),
        ),
        ("snap", Pill::SnapCopied(pilune_core::snap::CopiedShot::History(String::new(), pic("bierstadt-small")))),
        ("drop", Pill::DropFile),
        ("date", Pill::Date),
    ] {
        a.pill = face;
        s.shot(&format!("f-p-{name}"), &a);
    }
}

fn start(s: &Scene, mut a: App) {
    let now = a.now;
    open(&mut a, Place::Start);
    s.shot("f-start", &a);
    for (name, text) in [
        ("find", "spot"),
        ("calc", "15% of 240"),
        ("event", "dentist at 15:00"),
    ] {
        for (i, t) in typed(text).enumerate() {
            act(&mut a, now, Action::StartType(t.into()));
            s.shot(&format!("f-{name}-{i:02}"), &a);
        }
    }
    act(&mut a, now, Action::StartType(String::new()));
    act(&mut a, now, Action::StartGo(pilune_core::start::View::All));
    s.shot("f-all", &a);
}

fn notice(s: &Scene, mut a: App, pic: &dyn Fn(&str) -> Pic) {
    let button = |label: &str, style: &str, input: Option<&str>| ToastButton {
        label: label.into(),
        style: style.into(),
        input: input.map(Into::into),
        target: Activation::Callback {
            clsid: 0,
            args: String::new(),
            background: false,
        },
    };
    let mut n = a.notices[0].clone();
    n.id = 900;
    n.app = "Discord".into();
    n.icon = Some(pic("i-app-discord"));
    n.title = "Mina Park".into();
    n.body = "The train gets in at six. Dinner after?".into();
    n.toast = Toast {
        inputs: vec![ToastInput {
            id: "msg".into(),
            hint: "Reply…".into(),
            ..Default::default()
        }],
        buttons: vec![
            button("Send", "Success", Some("msg")),
            button("Mark as read", "", None),
        ],
        ..Default::default()
    }
    .into();
    a.notices.insert(0, n.clone());
    let (now, quiet) = (a.now, a.pill.clone());
    a.pill = Pill::Notice(n);
    s.shot("f-notice", &a);
    act(&mut a, now, Action::Open(Place::Panel(Page::Reply(900))));
    s.shot("f-reply", &a);
    for (i, t) in typed("Yes! I will book the table.").enumerate() {
        act(&mut a, now, Action::NoticeEdit(0, t.into(), false));
        s.shot(&format!("f-reply-{i:02}"), &a);
    }
    a.pill = quiet;
    a.open = None;
    a.notices.remove(0);
    open(&mut a, Place::Panel(Page::Notices));
    s.shot("f-notices", &a);
}

fn control(s: &Scene, mut a: App) {
    let now = a.now;
    open(&mut a, Place::Card(Card::Control(ControlPage::Main)));
    s.shot("f-control", &a);
    for v in (50..=80).step_by(3) {
        act(&mut a, now, Action::Set(Set::Volume(v)));
        s.shot(&format!("f-vol-{v}"), &a);
    }
    s.click(&mut a, now, "Quiet");
    s.shot("f-night", &a);
    for (name, p) in [
        ("wifi", ControlPage::Wifi),
        ("bluetooth", ControlPage::Bluetooth),
        ("sound", ControlPage::Sound),
        ("display", ControlPage::Display),
    ] {
        open(&mut a, Place::Card(Card::Control(p)));
        s.shot(&format!("f-{name}"), &a);
    }
}

fn switch(s: &Scene, mut a: App, pic: &dyn Fn(&str) -> Pic) {
    a.switch = sample::switch(pic).switch;
    let count = a.switch.as_ref().unwrap().windows.len();
    for i in 0..count {
        a.switch.as_mut().unwrap().picked = i;
        s.shot(&format!("f-switch-{i}"), &a);
    }
    for (i, c) in "edge".chars().enumerate() {
        let now = a.now;
        act(&mut a, now, Action::Hot(Hot::Type(c)));
        s.shot(&format!("f-switch-t{i}"), &a);
    }
}

fn clips(s: &Scene, mut a: App) {
    let now = a.now;
    open(&mut a, Place::Panel(Page::Clips));
    s.shot("f-clips", &a);
    for (i, t) in typed("git").enumerate() {
        act(&mut a, now, Action::Clip(ClipDo::Query(t.into())));
        s.shot(&format!("f-clips-q{i}"), &a);
    }
    act(&mut a, now, Action::Clip(ClipDo::ClearQuery));
    for (name, f) in [("code", Filter::Code), ("image", Filter::Image)] {
        act(&mut a, now, Action::Clip(ClipDo::Filter(f)));
        s.shot(&format!("f-clips-{name}"), &a);
    }
    act(&mut a, now, Action::Clip(ClipDo::Filter(Filter::All)));
    let id = a
        .coding
        .clips
        .iter()
        .find(|c| c.thumb.is_none())
        .unwrap()
        .id;
    act(&mut a, now, Action::Clip(ClipDo::Preview(id)));
    let text = r#"{"name":"pilune","version":"0.1.0","language":"Rust","webview":false,"platform":"Windows 11"}"#;
    on(
        &mut a,
        now,
        Event::ClipBody(
            id,
            Some(pilune_core::data::ClipBody::Text {
                text: text.into(),
                cut: false,
            }),
        ),
    );
    s.shot("f-clips-look", &a);
    s.click(&mut a, now, "Format JSON");
    s.shot("f-clips-fix", &a);
}

fn agents(s: &Scene, mut a: App) {
    let list = a.agents.clone().unwrap();
    let of = |state| AgentOf {
        state,
        ..list[0].clone()
    };
    a.pill = Pill::AgentWaiting(of(AgentState::WaitingCommand));
    s.shot("f-p-agent", &a);
    a.pill = Pill::AgentDone(of(AgentState::Done));
    s.shot("f-p-agent-done", &a);
}
use pilune_core::data::{Agent as AgentOf, AgentState};

fn chat(s: &Scene, mut a: App) {
    open(&mut a, Place::Chat);
    s.shot("f-chat", &a);
    let fx = &mut Vec::new();
    for (i, t) in typed("How far does light travel in one nanosecond?")
        .enumerate()
        .filter(|(i, _)| i % 3 == 1 || *i == 43)
    {
        a.chat.act(ask::Do::Draft(t.into()), fx);
        s.shot(&format!("f-ask-{i:02}"), &a);
    }
    a.chat.act(ask::Do::Send, fx);
    let Some(Effect::Chat(Some(req))) = fx.pop() else {
        panic!("chưa gửi câu hỏi")
    };
    s.shot("f-chat-sent", &a);
    let parts = [
        "About **30 cm**, ",
        "roughly the length ",
        "of a ruler.\n\n",
        "$$d = c \\cdot t = 2.998 \\times 10^{8} \\cdot 10^{-9} \\approx 0.30$$\n\n",
        "- In glass it is ",
        "closer to 20 cm\n",
        "- At 5 GHz a CPU cycle ",
        "lasts 0.2 ns, so light ",
        "covers 6 cm\n\n",
        "```rust\nlet metres = 299_792_458.0 * 1e-9;\n```\n",
    ];
    for (i, text) in parts.iter().enumerate() {
        a.chat.update(ask::Update {
            id: req.id,
            text: (*text).into(),
            done: i + 1 == parts.len(),
            error: None,
        });
        s.shot(&format!("f-answer-{i}"), &a);
    }
}

fn focus(s: &Scene, mut a: App) {
    open(&mut a, Place::Panel(Page::Focus));
    s.shot("f-focus", &a);
    let now = a.now;
    act(&mut a, now, Action::StartTimer(TimerKind::Focus, 25));
    open(&mut a, Place::Panel(Page::Focus));
    for i in 0..5u64 {
        a.now = now + i * 1_000;
        s.shot(&format!("f-focus-{i}"), &a);
    }
    a.open = None;
    for i in 5..8u64 {
        on(&mut a, now + i * 1_000, Event::Wake);
        s.shot(&format!("f-focus-pill-{i}"), &a);
    }
}

fn files(s: &Scene, mut a: App) {
    sort_files(&mut a);
    open(&mut a, Place::Panel(Page::Sort));
    s.shot("f-sort", &a);
    let plan = a.sort.plan.take().unwrap();
    a.sort.just_done = Some(pilune_core::sort::HistoryEntry {
        id: "demo".into(),
        folder: r"C:\Users\demo\Downloads".into(),
        at: a.unix(),
        auto: false,
        undo_of: None,
        status: pilune_core::sort::RunStatus::Done,
        moves: plan
            .items
            .iter()
            .map(|i| pilune_core::sort::MoveRecord {
                from: i.from.clone(),
                to: i.to.clone(),
                trash: false,
                trashed: String::new(),
                is_dir: false,
                size: 4_096,
                modified: 0,
                undone: false,
                file_id: Default::default(),
            })
            .collect(),
        created_dirs: vec![],
        skipped: vec![],
    });
    a.sort.history = a.sort.just_done.iter().cloned().collect();
    s.shot("f-sort-done", &a);

    // Dọn máy: quét dần, chọn nhóm, bấm hai lần rồi xong. Mọi con số là mẫu, không đọc ổ đĩa.
    act(&mut a, 900_010, sweep::open());
    act(&mut a, 900_011, Action::Sweep(sweep::Do::Scan));
    let rows: Vec<_> = [
        (0, "Your temp files", 2_530u64, true),
        (0, "Thumbnails", 226, true),
        (0, "Recycle bin", 520, false),
        (2, "Cargo", 3_800, false),
        (2, "VS Code", 860, true),
        (3, "Edge", 1_500, true),
        (4, "old-prototype", 462, false),
    ]
    .into_iter()
    .map(|(group, name, mb, default)| sweep::Row {
        id: name.into(),
        group,
        name: name.into(),
        bytes: mb << 20,
        default,
        note: if name == "Recycle bin" {
            "Permanent · All drives"
        } else if default {
            "Safe · App rebuilds"
        } else {
            "Download again · Tool cache"
        }
        .into(),
        drives: [("C:".into(), mb << 20)].into(),
        ..Default::default()
    })
    .collect();
    let generation = a.sweep.generation;
    for (i, r) in rows.iter().enumerate() {
        let done = i + 1 == rows.len();
        on(
            &mut a,
            900_012,
            Event::Sweep(sweep::Batch {
                generation,
                rows: vec![r.clone()],
                done,
                progress: if done {
                    String::new()
                } else {
                    format!(r"C:\Users\demo\{}", r.name)
                },
                fraction: ((i + 1) * 100 / rows.len()) as u8,
                ..Default::default()
            }),
        );
        s.shot(&format!("f-sweep-{i}"), &a);
    }
    act(
        &mut a,
        900_020,
        Action::Sweep(sweep::Do::Toggle("Cargo".into())),
    );
    s.shot("f-sweep-pick", &a);
    act(&mut a, 900_021, Action::Sweep(sweep::Do::Clean));
    s.shot("f-sweep-sure", &a);
    act(&mut a, 900_022, Action::Sweep(sweep::Do::Clean));
    let generation = a.sweep.generation;
    on(
        &mut a,
        900_023,
        Event::Sweep(sweep::Batch {
            generation,
            done: true,
            fraction: 100,
            freed: 8_916 << 20,
            ..Default::default()
        }),
    );
    s.shot("f-sweep-done", &a);

    // Tải xuống chạy dần trong thẻ.
    let card = Place::Card(Card::Widget("downloads"));
    a.config.bar.right.push("downloads".into());
    open(&mut a, card);
    for i in 0..=8u64 {
        let it = &mut a.widgets.downloads.items[0];
        it.done = (3_620 + i * 280).min(5_900) * MB;
        it.speed = 48_800_000 + (i * 7 % 5) * 900_000;
        it.eta_secs = Some(49 - i * 6);
        if i == 8 {
            (it.done, it.speed, it.eta_secs, it.status) =
                (5_900 * MB, 0, None, dl::ItemStatus::Done);
        }
        s.shot(&format!("f-dl-{i}"), &a);
    }
}

fn themes(s: &Scene, mut a: App) {
    // Không có nhạc thì nền bảng là màu chủ đề, không phải màu của bìa.
    let now = a.now;
    on(&mut a, now, Event::Media(None));
    a.pill = Pill::Date;
    open(&mut a, Place::Panel(Page::Home));
    let base = a.themes.clone();
    for (i, t) in typed("hide bar").enumerate() {
        s.save(
            &format!("s-find-{i}"),
            vec![frames::settings(
                &Cx::new(&a, 0, s.ink),
                &Settings {
                    tab: Tab::Look,
                    find: t.into(),
                    ..Settings::default()
                },
            )],
        );
    }
    // Màu lấy từ chính hình nền, bằng đúng hàm app dùng.
    a.config.appearance.theme = WALLPAPER_ID.into();
    for name in ["cole", "agapanthus", "bierstadt", "pourville"] {
        let art = wallpaper(name, (480, 300));
        a.themes = base
            .iter()
            .map(|_| {
                pilune_core::color::theme(&art.0, Some(pilune_ui::backdrop(&art)))
                    .with(&Look::resolve(&a.config, &[]))
            })
            .collect();
        a.themes[0].thumb = Some(art.0.shrunk(64));
        s.shot(&format!("f-wall-{name}"), &a);
    }
    for name in ["deep-tide", "vampire", "glacier", "sage", "obsidian"] {
        a.config.appearance.theme = name.into();
        a.themes = base
            .iter()
            .map(|t| t.with(&Look::resolve(&a.config, &[])))
            .collect();
        s.shot(&format!("f-look-{name}"), &a);
        s.save(
            &format!("f-set-{name}"),
            vec![frames::settings(
                &Cx::new(&a, 0, s.ink),
                &Settings {
                    tab: Tab::Look,
                    ..Settings::default()
                },
            )],
        );
    }
}

fn history() -> HistoryStore {
    let mut store = HistoryStore::new();
    let start = sample::NOW - 58 * 60;
    let top = |list: &[(&str, u32)]| {
        list.iter()
            .map(|(n, v)| TopApp {
                name: (*n).into(),
                value: *v,
            })
            .collect::<Vec<_>>()
    };
    for m in (0..58i64).filter(|m| !(18..=25).contains(m)) {
        let busy = m == 42 || m == 43;
        let pick = |a, b| if busy { a } else { b };
        store.push_sample(
            RawHistorySample {
                ts: start + m * 60,
                cpu_x10: pick(865, 210 + ((m * 17) % 240) as u16),
                ram_pct_x10: pick(710, 580 + (m % 5) as u16 * 8),
                ram_used_mb: 18_600,
                ram_total_mb: 32_768,
                disk_kbs: pick(28_500, 900 + ((m * 31) % 3_500) as u16) as u32,
                disk_busy_x10: pick(620, 80),
                gpu_x10: Some(pick(420, 110 + ((m * 13) % 180) as u16)),
                top_cpu: top(&[
                    ("rust-analyzer", pick(465, 110).into()),
                    ("Visual Studio Code", pick(182, 64).into()),
                    ("Microsoft Edge", 94),
                    ("Docker Desktop", 48),
                    ("T3 Code", 32),
                ]),
                top_ram: top(&[
                    ("Microsoft Edge", 1_850_000),
                    ("Visual Studio Code", 1_240_000),
                    ("rust-analyzer", 1_120_000),
                    ("Docker Desktop", 680_000),
                    ("T3 Code", 520_000),
                ]),
                top_disk: top(&[
                    ("cargo", pick(19_200, 420).into()),
                    ("Visual Studio Code", 2_600),
                    ("Docker Desktop", 1_400),
                ]),
                top_gpu: top(&[
                    ("Microsoft Edge", 215),
                    ("Visual Studio Code", 98),
                    ("T3 Code", 24),
                ]),
            },
            Some(start - 3_600),
        );
    }
    store.compact_and_prune(sample::NOW);
    store
}

fn taskmgr(s: &Scene, pic: &dyn Fn(&str) -> Pic) {
    let mut app = task_manager(s, pic);
    let shot = |app: &App, name: &str| {
        s.save(
            name,
            vec![frames::taskmgr(
                &Cx::new(app, 0, s.ink),
                app.taskmgr.as_ref().unwrap(),
            )],
        )
    };
    let go = |app: &mut App, at, page| act(app, at, Action::TaskMgr(tm::Do::Page(page)));
    go(&mut app, 200_000, tm::Page::History);
    on(
        &mut app,
        200_001,
        Event::TaskMgr(tm::Data::History(Box::new(history()))),
    );
    shot(&app, "tm-history");
    go(&mut app, 200_002, tm::Page::Connections);
    let conn = |id,
                pid,
                app: &str,
                exe: &str,
                icon: &str,
                proto,
                local: &str,
                lp,
                remote: &str,
                rp,
                state| ConnEntry {
        id,
        pid,
        start: 10_000,
        app: app.into(),
        exe: exe.into(),
        icon: Some(pic(icon)),
        critical: false,
        proto,
        local_addr: local.into(),
        local_port: lp,
        remote_addr: remote.into(),
        remote_port: rp,
        state,
    };
    use ConnProto::*;
    use ConnState::*;
    let list = vec![
        conn(
            101,
            4120,
            "Visual Studio Code",
            "Code.exe",
            "i-app-vscode",
            Tcp4,
            "127.0.0.1",
            5173,
            "",
            0,
            Listen,
        ),
        conn(
            102,
            5100,
            "Microsoft Edge",
            "msedge.exe",
            "i-app-edge",
            Tcp4,
            "192.168.1.24",
            54120,
            "203.0.113.46",
            443,
            Established,
        ),
        conn(
            103,
            5300,
            "T3 Code",
            "T3Code.exe",
            "i-app-t3",
            Tcp6,
            "::1",
            3000,
            "",
            0,
            Listen,
        ),
        conn(
            104,
            6200,
            "Docker Desktop",
            "com.docker.backend.exe",
            "t-docker",
            Tcp4,
            "192.168.1.24",
            59812,
            "198.51.100.11",
            443,
            Established,
        ),
        conn(
            105,
            6400,
            "Spotify",
            "Spotify.exe",
            "i-app-spotify",
            Tcp4,
            "192.168.1.24",
            51044,
            "203.0.113.18",
            4070,
            Established,
        ),
        conn(
            106,
            6300,
            "Discord",
            "Discord.exe",
            "i-app-discord",
            Udp4,
            "0.0.0.0",
            50_021,
            "",
            0,
            Udp,
        ),
    ];
    on(
        &mut app,
        200_003,
        Event::TaskMgr(tm::Data::Connections {
            self_pid: 99_999,
            list,
        }),
    );
    shot(&app, "tm-conn");
    go(&mut app, 200_004, tm::Page::Startup);
    let item = |row_id, name: &str, source, path: &str, icon: &str, enabled, missing| StartupItem {
        id: format!("demo:{name}"),
        row_id,
        name: name.into(),
        source,
        path: path.into(),
        icon: if icon.is_empty() {
            pilune_platform::procs::program_icon()
        } else {
            Some(pic(icon))
        },
        enabled,
        missing,
        deletable: missing,
        needs_admin: false,
        policy_locked: false,
    };
    on(
        &mut app,
        200_005,
        Event::TaskMgr(tm::Data::Startup(vec![
            item(
                1,
                "Discord",
                StartupSource::UserRun,
                r"C:\Users\demo\AppData\Local\Discord\Update.exe",
                "i-app-discord",
                true,
                false,
            ),
            item(
                2,
                "Spotify",
                StartupSource::UserFolder,
                r"C:\Users\demo\AppData\Roaming\Spotify\Spotify.exe",
                "i-app-spotify",
                true,
                false,
            ),
            item(
                3,
                "Docker Desktop",
                StartupSource::MachineRun,
                r"C:\Program Files\Docker\Docker\Docker Desktop.exe",
                "t-docker",
                false,
                false,
            ),
            item(
                4,
                "Windows Terminal",
                StartupSource::StoreApp,
                r"C:\Program Files\WindowsApps\Terminal\wt.exe",
                "i-app-terminal",
                false,
                false,
            ),
            item(
                5,
                "Old updater",
                StartupSource::MachineRun32,
                r"C:\Program Files (x86)\OldVendor\updater.exe",
                "",
                false,
                true,
            ),
        ])),
    );
    shot(&app, "tm-startup");
}

fn term(s: &Scene, pic: &dyn Fn(&str) -> Pic) {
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
    let theme = sample::app(pic).themes[0].clone();
    let mut screen = Screen::new(Size(112, 15));
    let r = RectF {
        x: 230.0,
        y: 52.0,
        w: 980.0,
        h: 360.0,
    };
    let mut n = 0;
    let mut feed = |text: &str| {
        screen.feed(text.as_bytes());
        let mut rows = Vec::new();
        view::term::update(&mut rows, &mut screen, "Cascadia Mono", 14.0, true);
        let f = view::term::frame(&tabs, &rows, &theme, r, 20.0, 200);
        let node = f.content.fill(f.fill).radius(16.0);
        let bmp = paint(s.ink, &node, &layout(s.ink, &node, r.w, r.h), 2.5);
        picture(s, &format!("term-{n:02}"), "term", &bmp, r, 16.0);
        n += 1;
    };
    let prompt = "\x1b[34mPS C:\\code\\pilune>\x1b[0m ";
    let run = |feed: &mut dyn FnMut(&str), first: &str, rest: &str| {
        feed(&format!("\x1b[33m{}\x1b[0m", &first[..1]));
        for i in 1..first.len() {
            feed(&format!("\x1b[33m{}\x1b[0m", &first[i..=i]));
        }
        for i in 0..rest.len() {
            feed(&rest[i..=i]);
        }
    };
    feed(prompt);
    run(&mut feed, "git", " log --oneline -4");
    feed(&format!(
        "\r\n\x1b[33m0e4d780\x1b[0m Moving the mouse no longer wakes the main thread\r\n\x1b[33mfbb9bd4\x1b[0m Reuse one memory DC on the tray thread\r\n\x1b[33m85c1da3\x1b[0m Keep the cover until the next one arrives\r\n\x1b[33ma73125e\x1b[0m Settings in 11 sections, with undo\r\n\r\n{prompt}"
    ));
    run(&mut feed, "cargo", " test");
    feed("\r\n\x1b[1;32m   Compiling\x1b[0m pilune-core v0.1.0\r\n");
    feed("\x1b[1;32m   Compiling\x1b[0m pilune-ui v0.1.0\r\n");
    feed("\x1b[1;32m    Finished\x1b[0m `test` profile in 21.4s\r\n");
    feed(&format!("\r\n{prompt}"));
}

/// Ghi một ảnh có sẵn thành một khung.
pub(super) fn picture(s: &Scene, name: &str, id: &str, bmp: &Bitmap, r: RectF, radius: f32) {
    let Some(dir) = &s.dir else { return };
    save_png(bmp, &dir.join(format!("{name}-0.png"))).unwrap();
    let json = format!(
        "[{{\"id\":\"{id}\",\"file\":\"{name}-0.png\",\"rect\":[{},{},{},{}],\"radius\":{radius},\"from\":null,\"hits\":[]}}]",
        r.x, r.y, r.w, r.h
    );
    std::fs::write(dir.join(format!("{name}.json")), json).unwrap();
}

/// Chụp màn hình: kéo chọn vùng rồi vẽ từng nét, trên một màn hình dựng từ thẻ của chính app.
fn snap(s: &Scene, mut a: App) {
    const K: i32 = 2;
    let full = Rect {
        x: 0,
        y: 0,
        w: 1440 * K,
        h: 900 * K,
    };
    let art = wallpaper("cole", (0, 0));
    let mut base = Bitmap {
        w: full.w as u32,
        h: full.h as u32,
        px: vec![255; (full.w * full.h * 4) as usize],
    };
    // Phủ kín màn hình như hình nền của Windows.
    let z = (f64::from(art.0.w) / f64::from(base.w)).min(f64::from(art.0.h) / f64::from(base.h));
    let (ox, oy) = (
        (f64::from(art.0.w) - f64::from(base.w) * z) / 2.0,
        (f64::from(art.0.h) - f64::from(base.h) * z) / 2.0,
    );
    for y in 0..base.h {
        for x in 0..base.w {
            let from = ((oy + f64::from(y) * z) as usize * art.0.w as usize
                + (ox + f64::from(x) * z) as usize)
                * 4;
            let to = ((y * base.w + x) * 4) as usize;
            base.px[to..to + 3].copy_from_slice(&art.0.px[from..from + 3]);
        }
    }
    let bar = |f: Frame<Action>| {
        let (n, r) = (solid(f.content, f.fill, f.radius), f.rect);
        (
            paint(s.ink, &n, &layout(s.ink, &n, r.w, r.h), K as f32),
            (r.x * K as f32) as i32,
            (r.y * K as f32) as i32,
        )
    };
    for (bmp, x, y) in frames_of(s.ink, &a, None).into_iter().map(bar) {
        alpha_blit(&mut base, &bmp, x, y);
    }
    let ids = ["stripe", "plausible", "youtube"];
    a.widgets.plugins = ids.map(plugin).into();
    let cx = Cx::new(&a, 0, s.ink);
    let mut x = 70;
    for id in ids {
        let n = view::card(&cx, &Card::Widget(intern(id)));
        let l = layout(s.ink, &n, 440.0, f32::INFINITY);
        alpha_blit(
            &mut base,
            &paint(s.ink, &n, &l, K as f32 * 1.12),
            x * K,
            130 * K,
        );
        x += (l.rect.w * 1.12) as i32 + 24;
    }
    let screen = RectF {
        x: 0.0,
        y: 0.0,
        w: 1440.0,
        h: 900.0,
    };
    let mon = MonitorInfo {
        rect: full,
        scale: K as f32,
        hz: 60,
    };
    let shots = vec![MonitorShot {
        info: mon.clone(),
        bitmap: base,
    }];
    let accent = a.themes[0].accent;
    let save = |name: &str, bmp: &Bitmap| picture(s, name, "snap", bmp, screen, 0.0);
    save("snap-base", &shots[0].bitmap);
    let (from, to) = ((56 * K, 116 * K), (980 * K, 560 * K));
    let mut sel = SelectionState::new(vec![mon], vec![]);
    sel.pointer_down(from.0, from.1);
    for i in 1..=10 {
        let k = 1.0 - (1.0 - f64::from(i) / 10.0).powi(3);
        let at = |a: i32, b: i32| a + (f64::from(b - a) * k) as i32;
        sel.pointer_move(at(from.0, to.0), at(from.1, to.1));
        save(
            &format!("snap-drag-{i:02}"),
            &compose_selection(&shots, &sel, s.ink, accent, full, K as f32, false),
        );
    }
    assert!(sel.pointer_up(to.0, to.1));
    let region = sel.region.unwrap();
    let cropped = crop_virtual(&shots, region);
    let z = K as f32;
    let mut editor = Editor {
        tool: ToolKind::Arrow,
        stroke: StrokeSize::Medium,
        ..Editor::default()
    };
    let steps = [
        None,
        Some((
            ToolKind::Rect,
            Annotation::Rect {
                x: 26.0 * z,
                y: 120.0 * z,
                w: 286.0 * z,
                h: 88.0 * z,
                color: PALETTE[0],
                width: 4.0 * z,
            },
        )),
        Some((
            ToolKind::Arrow,
            Annotation::Arrow {
                from: (430.0 * z, 250.0 * z),
                to: (322.0 * z, 182.0 * z),
                color: PALETTE[0],
                width: 4.0 * z,
            },
        )),
        Some((
            ToolKind::Text,
            Annotation::Text {
                x: 436.0 * z,
                y: 240.0 * z,
                content: "Best month so far".into(),
                color: PALETTE[0],
                size: 24.0 * z,
            },
        )),
        Some((
            ToolKind::Number,
            Annotation::Number {
                x: 26.0 * z,
                y: 120.0 * z,
                n: 1,
                color: PALETTE[0],
                radius: 14.0 * z,
            },
        )),
        Some((
            ToolKind::Mosaic,
            Annotation::Mosaic {
                x: 350.0 * z,
                y: 376.0 * z,
                w: 82.0 * z,
                h: 26.0 * z,
                block: 8 * K as u32,
            },
        )),
    ];
    for (i, step) in steps.into_iter().enumerate() {
        if let Some((tool, mark)) = step {
            editor.tool = tool;
            editor.items.push(mark);
        }
        let done = render_export(&cropped, &editor, s.ink);
        let (bmp, _) = compose_editing(
            &shots,
            region,
            &done,
            &editor,
            (i == 5).then_some(ToolbarCmd::Save),
            s.ink,
            accent,
            full,
            z,
            true,
        );
        save(&format!("snap-mark-{i}"), &bmp);
    }
}
