//! Steps of the promo film for everything beyond the first tour: bar, voice, captures, files, plans and tools.
use super::film::*;
use super::promo::*;
use super::*;
use pilune::view::snap::{
    Bar, Scan, alpha_blit, compose_editing, compose_frame, compose_selection, render_export, stamp_text,
};
use pilune_core::config::Edge;
use pilune_core::data::{AgentState, Bitmap, Privacy};
use pilune_core::discord::{Link, Person, Room, Update, Voice};
use pilune_core::msg::Effect;
use pilune_core::snap::{
    Annotation, Editor, MonitorShot, OcrLayout, OcrLineBox, OcrWordBox, PALETTE, SelectionState,
    TextSelection, ToolKind, crop_virtual,
};
use pilune_core::{ask, sweep};

/// A bar at the bottom, in the colors of a painting.
fn desk(pic: &dyn Fn(&str) -> Pic, art: &str, light: bool) -> App {
    let mut a = screen(pic);
    silent(&mut a);
    a.config.bar.position = Edge::Bottom;
    let base = a.themes.clone();
    paint_look(&mut a, &base, art, WALLPAPER_ID, light);
    a
}

pub(super) fn promo_bar(s: &Scene, pic: &dyn Fn(&str) -> Pic) {
    let mut a = desk(pic, "pourville", false);
    s.shot("v-bar-rest", &a);
    for (name, place) in [
        ("preview", Place::Card(Card::Windows("edge".into()))),
        ("menu", Place::Menu(Menu::App("edge".into()))),
        ("tray", Place::Card(Card::Tray)),
        ("quick", Place::Menu(Menu::Windows)),
    ] {
        open(&mut a, place);
        s.shot(&format!("v-bar-{name}"), &a);
    }
    a.open = None;
    a.privacy = Privacy { mic: vec!["Discord".into()], camera: vec!["Discord".into()] };
    s.shot("v-bar-mic", &a);
    voice(s, desk(pic, "agapanthus", false), pic);
}

fn voice(s: &Scene, mut a: App, pic: &dyn Fn(&str) -> Pic) {
    a.config.discord.enabled = true;
    a.config.bar.left = vec!["discord".into(), "apps".into()];
    let person = |(id, name, art): (&str, &str, &str)| Person {
        id: id.into(),
        name: name.into(),
        pic: Some(pic(art)),
        speaking: false,
        muted: name == "Noor",
        deafened: false,
        volume: 100,
        muted_by_me: false,
    };
    let people = [("1", "Mina", "gogh-small"), ("2", "Sam", "cole-small"), ("3", "Noor", "pissarro-small"), ("4", "Leo", "bierstadt-small")].map(person);
    a.discord.link = Link::Ready { id: "1".into(), account: "Mina".into() };
    a.discord.apply(true, Update::Room(Some(Room { id: "9".into(), channel: "Game night".into(), people: people.into() })));
    a.discord.apply(true, Update::Voice(Voice { input: 85, output: 100, ..Voice::default() }));
    let talk = |a: &mut App, who: &str| {
        for id in ["1", "2", "4"] {
            a.discord.apply(true, Update::Speaking(id.into(), id == who));
        }
    };
    open(&mut a, Place::Card(Card::Widget("discord")));
    for (i, who) in ["1", "2", "4", "1"].into_iter().enumerate() {
        talk(&mut a, who);
        s.shot(&format!("v-voice-{i}"), &a);
    }
    a.open = None;
    a.config.discord.floating = Some([20, 300]);
    for (i, who) in ["2", "4", "1", "2"].into_iter().enumerate() {
        talk(&mut a, who);
        let mut all = frames_of(s.ink, &a, None);
        let mut f = frames::voice_float(&Cx::new(&a, 0, s.ink));
        (f.rect.x, f.rect.y) = (24., 330.);
        all.push(f);
        s.save(&format!("v-voice-float-{i}"), all);
    }
}

/// Words of a poster, drawn one by one so the text reader knows where each of them is.
fn promo_poster(ink: &Ink, base: &mut Bitmap, k: i32, x: i32, y: i32) -> OcrLayout {
    const LINES: [(&str, f32, u32, i32); 4] = [
        ("Harbour Night Market", 46., 0x1d3540, 0),
        ("Saturday, 6 pm to midnight", 27., 0xb4532f, 74),
        ("Pier 4, next to the lighthouse", 27., 0x1d3540, 116),
        ("Live music, street food, free entry", 21., 0x55707a, 166),
    ];
    let mut lines = Vec::new();
    for (text, size, color, dy) in LINES {
        let (mut at, top) = (x * k, (y + dy) * k);
        let mut words: Vec<OcrWordBox> = Vec::new();
        for word in text.split(' ') {
            let bmp = stamp_text(ink, word, size * k as f32, Color::rgb(color)).unwrap();
            alpha_blit(base, &bmp, at, top);
            words.push(OcrWordBox { text: word.into(), rect: Rect { x: at, y: top, w: bmp.w as i32, h: bmp.h as i32 } });
            at += bmp.w as i32 + (size * k as f32 * 0.27) as i32;
        }
        let last = words.last().unwrap().rect;
        lines.push(OcrLineBox { rect: Rect { x: x * k, y: top, w: last.x + last.w - x * k, h: last.h }, words });
    }
    OcrLayout { lines }
}

fn cover_fit(art: &Bitmap, w: i32, h: i32) -> Bitmap {
    let z = (f64::from(art.w) / f64::from(w)).min(f64::from(art.h) / f64::from(h));
    let (ox, oy) = ((f64::from(art.w) - f64::from(w) * z) / 2., (f64::from(art.h) - f64::from(h) * z) / 2.);
    let mut out = Bitmap { w: w as u32, h: h as u32, px: vec![255; (w * h * 4) as usize] };
    for y in 0..h {
        for x in 0..w {
            let from = ((oy + f64::from(y) * z) as usize * art.w as usize + (ox + f64::from(x) * z) as usize) * 4;
            let to = ((y * w + x) * 4) as usize;
            out.px[to..to + 3].copy_from_slice(&art.px[from..from + 3]);
        }
    }
    out
}

pub(super) fn promo_snap(s: &Scene, pic: &dyn Fn(&str) -> Pic) {
    const K: i32 = 2;
    let a = desk(pic, "pourville", false);
    let full = Rect { x: 0, y: 0, w: 1440 * K, h: 810 * K };
    let mut base = cover_fit(&wallpaper("pourville", (0, 0)).0, full.w, full.h);
    for f in frames_of(s.ink, &a, None) {
        let (n, r) = (solid(f.content, f.fill, f.radius), f.rect);
        alpha_blit(&mut base, &paint(s.ink, &n, &layout(s.ink, &n, r.w, r.h), K as f32), r.x as i32 * K, r.y as i32 * K);
    }
    // The poster: a painting above, the words below.
    let sheet: Node<Action> = Node::new(Kind::Space).size(560., 560.).radius(22.).bg(Color::rgb(0xfaf3e4));
    alpha_blit(&mut base, &paint(s.ink, &sheet, &layout(s.ink, &sheet, 560., 560.), K as f32), 440 * K, 60 * K);
    alpha_blit(&mut base, &cover_fit(&wallpaper("gogh", (0, 0)).0, 512 * K, 270 * K), 464 * K, 84 * K);
    let found = promo_poster(s.ink, &mut base, K, 474, 384);

    let mon = MonitorInfo { rect: full, scale: K as f32, hz: 60 };
    let shots = vec![MonitorShot { info: mon.clone(), bitmap: base }];
    let accent = a.themes[0].accent;
    let save = |name: &str, bmp: &Bitmap| picture(s, name, "snap", bmp, RectF { x: 0., y: 0., w: 1440., h: 810. }, 0.);
    save("v-snap-base", &shots[0].bitmap);
    let (from, to) = ((424 * K, 44 * K), (1016 * K, 636 * K));
    let mut sel = SelectionState::new(vec![mon], vec![]);
    sel.pointer_down(from.0, from.1);
    for i in 1..=14 {
        let k = 1. - (1. - f64::from(i) / 14.).powi(3);
        let at = |a: i32, b: i32| a + (f64::from(b - a) * k) as i32;
        sel.pointer_move(at(from.0, to.0), at(from.1, to.1));
        save(&format!("v-snap-drag-{i:02}"), &compose_selection(&shots, &sel, s.ink, accent, full, K as f32, false));
    }
    assert!(sel.pointer_up(to.0, to.1));
    let region = sel.region.unwrap();
    let cropped = crop_virtual(&shots, region);
    let z = K as f32;
    let at = |x: f32, y: f32| ((x - 424.) * z, (y - 44.) * z);
    let mut editor = Editor { tool: ToolKind::Rect, ..Editor::default() };
    let (rect, tail, tip, note) = (at(466., 454.), at(900., 560.), at(824., 490.), at(776., 566.));
    let marks = [
        None,
        Some((ToolKind::Rect, Annotation::Rect { x: rect.0, y: rect.1, w: 352. * z, h: 42. * z, color: PALETTE[0], width: 4. * z })),
        Some((ToolKind::Arrow, Annotation::Arrow { from: tail, to: tip, color: PALETTE[0], width: 5. * z })),
        Some((ToolKind::Text, Annotation::Text { x: note.0, y: note.1, content: "Who's coming?".into(), color: PALETTE[0], size: 30. * z })),
    ];
    for (i, mark) in marks.into_iter().enumerate() {
        if let Some((tool, mark)) = mark {
            editor.tool = tool;
            editor.items.push(mark);
        }
        let done = render_export(&cropped, &editor, s.ink);
        save(&format!("v-snap-mark-{i}"), &compose_editing(&shots, region, &done, &editor, None, s.ink, accent, full, z, true).0);
    }
    // Reading the words of the picture.
    let mut text = found;
    for line in &mut text.lines {
        for r in line.words.iter_mut().map(|w| &mut w.rect).chain([&mut line.rect]) {
            (r.x, r.y) = (r.x - region.x, r.y - region.y);
        }
    }
    let plain = Editor::default();
    let order: Vec<_> = text.words().map(|(i, _)| i).collect();
    let full_text = order.iter().map(|i| text.lines[i.0].words[i.1].text.as_str()).collect::<Vec<_>>().join(" ");
    let lines = text.lines;
    let (first, count) = ((1, 0), lines[1].words.len() + lines[2].words.len());
    let start = lines[0].words.len();
    for i in 0..=count {
        let scan = Scan::Text {
            layout: OcrLayout { lines: lines.clone() },
            selection: (i > 0).then(|| TextSelection { anchor: first, active: order[start + i - 1] }),
            full: full_text.clone(),
        };
        save(&format!("v-snap-read-{i:02}"), &compose_frame(&shots, region, &cropped, &plain, None, s.ink, accent, full, z, true, Bar::Scan(&scan, None)).0);
    }
}

pub(super) fn promo_plans(s: &Scene, pic: &dyn Fn(&str) -> Pic) {
    files(s, desk(pic, "bierstadt", false));
    let mut a = desk(pic, "pissarro", true);
    let (now, saved) = (a.now, a.saved.clone());
    on(&mut a, now, Event::Saved(Box::new(saved))); // Counts the plans again.
    for (name, place) in [
        ("calendar", Place::Card(Card::Widget("calendar"))),
        ("mail", Place::Card(Card::Widget("mail"))),
        ("bills", Place::Card(Card::Widget("subscriptions"))),
        ("todos", Place::Panel(Page::Todos)),
        ("timer", Place::Panel(Page::Timer)),
        ("focus", Place::Panel(Page::Focus)),
        ("layouts", Place::Panel(Page::Layouts)),
    ] {
        open(&mut a, place);
        s.shot(&format!("v-time-{name}"), &a);
    }
    gallery_of_art(s, desk(pic, "cole", false));
    chat(s, desk(pic, "agapanthus", true));
}

fn files(s: &Scene, mut a: App) {
    sort_files(&mut a);
    open(&mut a, Place::Panel(Page::Sort));
    s.shot("v-sort", &a);
    a.open = None;
    a.config.bar.right.push("downloads".into());
    a.widgets.downloads.hyper_running = true;
    a.widgets.downloads.items = vec![dl::Item {
        id: "p-1".into(),
        origin: dl::Origin::Pilune,
        name: "holiday-photos.zip".into(),
        status: dl::ItemStatus::Running,
        done: 0,
        total: Some(2_400 * MB),
        speed: 0,
        eta_secs: None,
        path: None,
        dir: r"C:\Users\demo\Downloads".into(),
        seeding: false,
    }];
    open(&mut a, Place::Card(Card::Widget("downloads")));
    for i in 0..=12u64 {
        let it = &mut a.widgets.downloads.items[0];
        (it.done, it.speed, it.eta_secs) = (200 * i * MB, 48_800_000 + (i * 7 % 5) * 900_000, Some(48 - i * 4));
        if i == 12 {
            (it.speed, it.eta_secs, it.status) = (0, None, dl::ItemStatus::Done);
        }
        s.shot(&format!("v-dl-{i:02}"), &a);
    }

    // Every number here is made up: no drive is read.
    a.open = None;
    act(&mut a, 900_010, sweep::open());
    act(&mut a, 900_011, Action::Sweep(sweep::Do::Scan));
    let rows: Vec<_> = [
        (0, "Your temp files", 2_530u64, true),
        (0, "Thumbnails", 226, true),
        (0, "Recycle bin", 1_520, false),
        (2, "Discord", 740, true),
        (2, "Spotify", 1_860, true),
        (3, "Edge", 1_500, true),
    ]
    .into_iter()
    .map(|(group, name, mb, default)| sweep::Row {
        id: name.into(),
        group,
        name: name.into(),
        bytes: mb << 20,
        default,
        note: if default { "Safe · App rebuilds" } else { "Permanent · All drives" }.into(),
        drives: [("C:".into(), mb << 20)].into(),
        ..Default::default()
    })
    .collect();
    let generation = a.sweep.generation;
    for (i, r) in rows.iter().enumerate() {
        let done = i + 1 == rows.len();
        let batch = sweep::Batch {
            generation,
            rows: vec![r.clone()],
            done,
            progress: if done { String::new() } else { format!(r"C:\Users\demo\{}", r.name) },
            fraction: ((i + 1) * 100 / rows.len()) as u8,
            ..Default::default()
        };
        on(&mut a, 900_012, Event::Sweep(batch));
        s.shot(&format!("v-sweep-{i}"), &a);
    }
    act(&mut a, 900_021, Action::Sweep(sweep::Do::Clean));
    s.shot("v-sweep-sure", &a);
    act(&mut a, 900_022, Action::Sweep(sweep::Do::Clean));
    let generation = a.sweep.generation;
    let freed = rows.iter().filter(|r| r.default).map(|r| r.bytes).sum();
    on(&mut a, 900_023, Event::Sweep(sweep::Batch { generation, done: true, fraction: 100, freed, ..Default::default() }));
    s.shot("v-sweep-done", &a);
}

fn gallery_of_art(s: &Scene, mut a: App) {
    let base = a.themes.clone();
    for art in ["cole", "gogh", "agapanthus", "bierstadt"] {
        paint_look(&mut a, &base, art, WALLPAPER_ID, false);
        a.coding.walls.as_mut().unwrap().current = vec![Some(art.into())];
        open(&mut a, Place::Card(Card::Walls(WallTab::Art)));
        s.shot(&format!("v-gallery-{art}"), &a);
    }
    for (i, t) in typed("hide bar").enumerate() {
        let st = Settings { tab: Tab::Look, find: t.into(), ..Settings::default() };
        s.save(&format!("v-find-{i}"), vec![frames::settings(&Cx::new(&a, 0, s.ink), &st)]);
    }
    s.save("v-find", vec![frames::settings(&Cx::new(&a, 0, s.ink), &Settings { tab: Tab::Look, ..Settings::default() })]);
}

fn chat(s: &Scene, mut a: App) {
    a.config.chat.enabled = true;
    open(&mut a, Place::Chat);
    s.shot("v-chat", &a);
    let fx = &mut Vec::new();
    for (i, t) in typed("A rainy Sunday in Lisbon?").enumerate() {
        a.chat.act(ask::Do::Draft(t.into()), fx);
        s.shot(&format!("v-chat-ask-{i:02}"), &a);
    }
    a.chat.act(ask::Do::Send, fx);
    let Some(Effect::Chat(Some(req))) = fx.pop() else { panic!("the question was not sent") };
    s.shot("v-chat-sent", &a);
    let parts = [
        "Stay **dry and happy**:\n\n",
        "1. **Morning:** the tile museum, ",
        "quiet before eleven\n",
        "2. **Lunch:** grilled fish at ",
        "the riverside market\n",
        "3. **Afternoon:** tram 28, ",
        "a window seat if you can\n",
        "4. **Evening:** a small fado bar ",
        "in Alfama\n\n",
        "Bring a light jacket, ",
        "it is 14 °C after dark.",
    ];
    for (i, text) in parts.iter().enumerate() {
        a.chat.update(ask::Update { id: req.id, text: (*text).into(), done: i + 1 == parts.len(), error: None });
        s.shot(&format!("v-chat-say-{i:02}"), &a);
    }
}

pub(super) fn promo_tools(s: &Scene, pic: &dyn Fn(&str) -> Pic) {
    let mut a = task_manager(s, pic);
    let list = [
        (5100, "Microsoft Edge", "msedge.exe", "i-app-edge", 6.2, 1_460, 640, 7.1, true),
        (6300, "Discord", "Discord.exe", "i-app-discord", 3.9, 388, 20, 0.8, true),
        (6400, "Spotify", "Spotify.exe", "i-app-spotify", 1.7, 264, 40, 0.2, true),
        (6700, "Steam", "steam.exe", "t-steam", 1.1, 512, 2_100, 1.4, true),
        (4120, "Visual Studio Code", "Code.exe", "i-app-vscode", 0.9, 680, 90, 0.4, true),
        (6500, "Pilune", "pilune.exe", "", 0.1, 33, 0, 0.1, false),
    ]
    .map(|(pid, name, exe, icon, cpu, ram, disk, gpu, window)| proc(pic, pid, 1000, name, exe, icon, cpu, ram, disk, gpu, window))
    .to_vec();
    let summary = SummaryTick { cpu: 31, ram_pct: 56, ram_used: 18 * GB, ram_total: 32 * GB, disk_bps: 190 * MB, disk_busy: 24, net_bps: 13 * MB, gpu: Some(22) };
    on(&mut a, 130_000, Event::TaskMgr(tm::Data::Snapshot { self_pid: 99_999, list, summary, net_supported: false, perf: None }));
    act(&mut a, 130_001, Action::TaskMgr(tm::Do::Page(tm::Page::Processes)));
    s.save("v-tm-procs", vec![frames::taskmgr(&Cx::new(&a, 0, s.ink), a.taskmgr.as_ref().unwrap())]);

    let mut a = stage(pic, &song(pic, 0));
    a.monitors[0].rect.h = 810;
    a.config.bar.position = Edge::Bottom;
    silent(&mut a);
    let base = a.themes.clone();
    paint_look(&mut a, &base, "bierstadt", WALLPAPER_ID, false);
    s.shot("v-code-rest", &a);
    for (name, place) in [
        ("agents", Place::Panel(Page::Agents)),
        ("quota", Place::Panel(Page::Quota)),
        ("ports", Place::Panel(Page::Ports)),
        ("tools", Place::Panel(Page::Code)),
        ("github", Place::Card(Card::GitHub)),
        ("project", Place::Card(Card::Project)),
    ] {
        open(&mut a, place);
        s.shot(&format!("v-code-{name}"), &a);
    }
    a.open = None;
    let agent = a.agents.as_ref().unwrap()[0].clone();
    a.pill = Pill::AgentWaiting(pilune_core::data::Agent { state: AgentState::WaitingCommand, ..agent });
    s.shot("v-code-waiting", &a);
}

pub(super) fn promo_rest(s: &Scene, pic: &dyn Fn(&str) -> Pic) {
    use pilune_core::config::{AlbumBackground, AppGroup, CalendarMode};
    use pilune_core::look::Material;
    use pilune_core::start::{Folder, View};

    // The same bar in three materials.
    for (name, material) in [("solid", Material::Solid), ("frosted", Material::FrostedGlass), ("liquid", Material::LiquidGlass)] {
        let mut a = screen(pic);
        silent(&mut a);
        a.config.bar.position = Edge::Bottom;
        a.config.appearance.material = material;
        let base = a.themes.clone();
        paint_look(&mut a, &base, "gogh", "deep-tide", false);
        open(&mut a, Place::Card(Card::Control(ControlPage::Main)));
        s.shot(&format!("v-mat-{name}"), &a);
    }

    let mut a = desk(pic, "agapanthus", false);
    for (i, minutes, title, body) in [(0, 2, "Mina Park", "Dinner at seven?"), (1, 9, "New release", "Lune just shared Moonrise"), (2, 24, "Library", "Your book is ready to pick up")] {
        let mut n = a.notices[i].clone();
        (n.title, n.body, n.at) = (title.into(), body.into(), a.unix() - minutes * 60);
        a.notices[i] = n;
    }
    open(&mut a, Place::Panel(Page::Notices));
    s.shot("v-notices-all", &a);
    a.open = None;
    a.pill = Pill::Said("Caps Lock: On".into());
    s.shot("v-pill-caps", &a);
    for (name, tab) in [("tiles", Tab::Tiles), ("widgets", Tab::Widgets)] {
        s.save(&format!("v-arrange-{name}"), vec![frames::settings(&Cx::new(&a, 0, s.ink), &Settings { tab, arrange: true, ..Settings::default() })]);
    }

    // Start: a folder, every app, and a sentence that becomes an event.
    let mut a = desk(pic, "cole", false);
    let now = a.now;
    let pinned = a.start.pinned.clone();
    a.config.start.folders = vec![AppGroup { name: "Play".into(), apps: pinned[3..7].to_vec() }];
    a.start.folders = a.config.start.folders.clone();
    open(&mut a, Place::Start);
    s.shot("v-begin", &a);
    act(&mut a, now, Action::StartFolder(Folder::Open(0)));
    s.shot("v-begin-folder", &a);
    let mut a = desk(pic, "cole", false);
    open(&mut a, Place::Start);
    act(&mut a, now, Action::StartGo(View::All));
    s.shot("v-begin-all", &a);
    act(&mut a, now, Action::StartGo(View::Home));
    for (i, t) in typed("dentist at 15:00").enumerate() {
        act(&mut a, now, Action::StartType(t.into()));
        s.shot(&format!("v-begin-event-{i:02}"), &a);
    }

    // Colors from the cover, then lyrics in another script.
    for i in 0..3 {
        let mut a = screen(pic);
        a.config.bar.position = Edge::Bottom;
        a.config.music.album_background = AlbumBackground::WholePanel;
        let track = song(pic, i);
        *s.art.borrow_mut() = Some(Surface::cover(60 + i as u64, None).with_preview(track.cover.clone()));
        play(&mut a, &track);
        open(&mut a, Place::Panel(Page::Home));
        s.shot(&format!("v-album-{i}"), &a);
    }
    let mut a = screen(pic);
    a.config.bar.position = Edge::Bottom;
    let track = Media { position: 11_000, at: a.now, ..song(pic, 1) };
    *s.art.borrow_mut() = Some(Surface::cover(70, None).with_preview(track.cover.clone()));
    play(&mut a, &track);
    let mut lyrics = parse_lrc("[00:07.00] 水面に夜が降りて\n[00:10.00] 花はまだ眠らない\n[00:13.00] 静かに風を待つ\n[00:16.00] 朝が来るまで");
    for (line, roman) in lyrics.lines.iter_mut().zip(["Minamo ni yoru ga orite", "Hana wa mada nemuranai", "Shizuka ni kaze o matsu", "Asa ga kuru made"]) {
        line.romanization = Some(roman.into());
    }
    let (key, now) = (track_key(&track).unwrap(), a.now);
    on(&mut a, now, Event::Lyrics(key, Some(lyrics)));
    open(&mut a, Place::Panel(Page::Lyrics));
    s.shot("v-roman", &a);
    *s.art.borrow_mut() = None;

    // Batteries of everything that is connected.
    let mut a = desk(pic, "pourville", true);
    let dev = |id: &str, name: &str, kind, p, charging| machine::DeviceBattery { id: id.into(), name: name.into(), kind, percent: Some(p), level: None, charging };
    let now = a.now;
    on(&mut a, now, machine_data(machine::Data::ReceiverBatteries(vec![dev("hid:2", "Mouse", DeviceKind::Mouse, 55, true), dev("hid:3", "Keyboard", DeviceKind::Keyboard, 92, false), dev("hid:4", "Controller", DeviceKind::Gamepad, 68, false)])));
    open(&mut a, Place::Card(Card::Widget("device_batteries")));
    s.shot("v-batteries", &a);

    // Text from the clipboard, tidied before it is pasted.
    let mut a = desk(pic, "gogh", true);
    open(&mut a, Place::Panel(Page::Clips));
    for (i, t) in typed("table").enumerate() {
        act(&mut a, now, Action::Clip(pilune_core::coding::ClipDo::Query(t.into())));
        s.shot(&format!("v-fix-find-{i}"), &a);
    }
    act(&mut a, now, Action::Clip(pilune_core::coding::ClipDo::ClearQuery));
    let id = a.coding.clips.iter().find(|c| c.thumb.is_none()).unwrap().id;
    act(&mut a, now, Action::Clip(pilune_core::coding::ClipDo::Preview(id)));
    let text = "olives\nbread\ntomatoes\nbread\ncheese\nolives".to_string();
    on(&mut a, now, Event::ClipBody(id, Some(pilune_core::data::ClipBody::Text { text, cut: false })));
    s.shot("v-fix-look", &a);
    for (i, label) in ["Sort lines", "Remove duplicates"].into_iter().enumerate() {
        s.click(&mut a, now, label);
        s.shot(&format!("v-fix-{i}"), &a);
    }

    // The same day in other calendars.
    let mut a = desk(pic, "pissarro", true);
    open(&mut a, Place::Card(Card::Widget("calendar")));
    for (name, mode, lunar) in [("lunar", CalendarMode::Gregorian, true), ("jalali", CalendarMode::Jalali, false), ("hijri", CalendarMode::Hijri, false), ("both", CalendarMode::HijriBoth, false)] {
        (a.config.calendar.mode, a.config.calendar.lunar) = (mode, lunar);
        s.shot(&format!("v-cal-{name}"), &a);
    }

    // Memory.
    let mut a = desk(pic, "bierstadt", false);
    a.detail = Some(pilune_core::sample::detail_ram(pic));
    open(&mut a, Place::Card(Card::Machine(pilune_core::msg::Tab::Ram)));
    s.shot("v-ram", &a);
    a.detail = Some(pilune_core::sample::detail_clean());
    open(&mut a, Place::Card(Card::Machine(pilune_core::msg::Tab::Clean)));
    s.shot("v-ram-clean", &a);

    // Small tools.
    let mut a = desk(pic, "bierstadt", false);
    for (name, place) in [
        ("color", Place::Card(Card::Widget("color_picker"))),
        ("dev", Place::Card(Card::Widget("dev_tools"))),
        ("sites", Place::Panel(Page::Sites)),
        ("time", Place::Panel(Page::Code)),
    ] {
        open(&mut a, place);
        s.shot(&format!("v-tool-{name}"), &a);
    }
    println!("{}", pilune_core::look::encode_share(&pilune_core::look::ShareLook {
        top: Some(Color::rgb(0xffb27a)),
        deep: Some(Color::rgb(0x2a1710)),
        accent: Some(Color::rgb(0x9fd8c0)),
        material: Material::Solid,
        glass: Default::default(),
        corners: Default::default(),
        thin_border: false,
    }));
}
