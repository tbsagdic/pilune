//! Cảnh tiếng Anh cho trang giới thiệu và video: lái app bằng đúng hành động gắn trên từng nút, dữ liệu mẫu.
//!
//! `PILUNE_SCENES=<thư mục>` thì mỗi bước ghi từng khung thành một PNG kèm `<bước>.json` có vị trí khung và mọi nút bấm được.
use pilune::frames;
use pilune::view::Cx;
use pilune_core::app::{App, Open, Pill};
use pilune_core::msg::{Action, Card, ControlPage, Event, Menu, Msg, Page, Place, Set};
use pilune_core::settings::{Settings, Tab};
use pilune_core::data::{DeviceKind, DownloadDone, Headset, Media, MonitorInfo, Rect, Volume};
use pilune_core::lyrics::{parse_lrc, track_key};
use pilune_core::plugin::{Now, Spec};
use pilune_core::widget::{Glyph, Plugin, PluginState, intern};
use pilune_core::look::{Look, WALLPAPER_ID};
use pilune_core::{lang, sample};
use pilune_ui::node::{Fill, Gesture, Kind, Node};
use pilune_ui::{Frame, Ink, Laid, RectF, layout, paint, sample_pic, save_png};
use pilune_ui::surface::Surface;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

mod readme;

const W: f32 = 1440.0;

struct Scene<'a> {
    ink: &'a Ink,
    art: std::cell::RefCell<Option<Surface>>,
    dir: Option<PathBuf>,
}

fn frames_of(ink: &Ink, app: &App, art: Option<&Surface>) -> Vec<Frame<Action>> {
    let mut cx = Cx::new(app, 0, ink);
    cx.art = art;
    let (mut all, spots) = frames::bar(&cx, W);
    all.extend(frames::pill(&cx, W));
    if let Some(Open { place: place @ Place::Card(card), .. }) = &app.open {
        let home = frames::home(app, card);
        let mut from = spots.iter().find(|(c, _)| *c == home).map_or(RectF { x: W / 2.0, y: 8.0, w: 40.0, h: 34.0 }, |(_, r)| *r);
        if let Card::Windows(id) = card {
            // Thẻ xem trước chảy ra từ icon của app, không phải cả cụm.
            let name = app.apps.iter().find(|a| a.id == *id).map(|a| a.name.clone()).unwrap_or_default();
            for f in &all {
                let l = layout(ink, &f.content, f.rect.w, f.rect.h);
                each(&f.content, &l, &mut |n, l| {
                    if n.label.as_deref().is_some_and(|x| x.starts_with(&name)) {
                        from = RectF { x: f.rect.x + l.rect.x, y: f.rect.y + l.rect.y, w: l.rect.w, h: l.rect.h };
                    }
                });
            }
        }
        all.extend(frames::pop(&cx, place, W, from));
    }
    if let Some(Open {
        place: place @ Place::Menu(menu),
        ..
    }) = &app.open
    {
        // Menu bấm phải mở ngay dưới nút của nó.
        let want = match menu {
            Menu::App(id) => app
                .apps
                .iter()
                .find(|a| a.id == *id)
                .map(|a| a.name.clone())
                .unwrap_or_default(),
            Menu::Windows => "Start".into(),
            _ => String::new(),
        };
        let mut from = RectF {
            x: W / 2.0,
            y: 8.0,
            w: 40.0,
            h: 34.0,
        };
        for f in &all {
            each(
                &f.content,
                &layout(ink, &f.content, f.rect.w, f.rect.h),
                &mut |n, l| {
                    if !want.is_empty() && n.label.as_deref().is_some_and(|x| x.starts_with(&want))
                    {
                        from = RectF {
                            x: f.rect.x + l.rect.x,
                            y: f.rect.y + l.rect.y,
                            w: l.rect.w,
                            h: l.rect.h,
                        };
                    }
                },
            );
        }
        all.extend(frames::pop(&cx, place, W, from));
    }
    if app.switch.is_some() {
        all.push(frames::switch(&cx, W));
    }
    all
}

fn each<'n>(n: &'n Node<Action>, l: &Laid, f: &mut dyn FnMut(&'n Node<Action>, &Laid)) {
    f(n, l);
    if let Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) = &n.kind {
        k.iter().zip(&l.kids).for_each(|(n, l)| each(n, l, f));
    }
}

fn words(n: &Node<Action>, out: &mut String) {
    match &n.kind {
        Kind::Text(s, _) => {
            out.push_str(s);
            out.push(' ');
        }
        Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) => k.iter().for_each(|n| words(n, out)),
        _ => {}
    }
}

fn name_of(n: &Node<Action>) -> String {
    n.label.clone().unwrap_or_else(|| {
        let mut s = String::new();
        words(n, &mut s);
        s.trim().to_string()
    })
}

/// Nội dung kèm nền và góc bo của khung. Notch chỉ bo hai góc: để vuông, trang ghép ảnh tự bo theo `radii`.
fn solid(mut node: Node<Action>, fill: Fill, radius: [f32; 4]) -> Node<Action> {
    if node.fill.is_none() && !frames::is_clear(&fill) {
        node.fill = Some(fill);
    }
    if node.radius == 0.0 && radius.iter().all(|r| *r == radius[0]) {
        node.radius = radius[0];
    }
    node
}

impl Scene<'_> {
    fn shot(&self, name: &str, app: &App) {
        self.save(name, frames_of(self.ink, app, self.art.borrow().as_ref()));
    }

    fn save(&self, name: &str, frames: Vec<Frame<Action>>) {
        let Some(dir) = &self.dir else { return };
        let mut json = String::from("[");
        for (i, f) in frames.into_iter().enumerate() {
            let node = solid(f.content, f.fill, f.radius);
            let laid = layout(self.ink, &node, f.rect.w, f.rect.h);
            let file = format!("{name}-{i}.png");
            // The film moves right up to the pill.
            let scale = if name.starts_with("v-p") { 5.0 } else { 2.5 };
            save_png(&paint(self.ink, &node, &laid, scale), &dir.join(&file)).unwrap();
            let mut hits = String::new();
            each(&node, &laid, &mut |n, l| {
                if !n.on.is_empty() || n.drag.is_some() {
                    let r = l.rect;
                    let label: String = name_of(n).chars().map(|c| if c == '"' || c == '\\' || c < ' ' { ' ' } else { c }).collect();
                    let _ = write!(hits, "{}[\"{label}\",{},{},{},{}]", if hits.is_empty() { "" } else { "," }, f.rect.x + r.x, f.rect.y + r.y, r.w, r.h);
                }
            });
            let from = f.from.map_or("null".into(), |r| format!("[{},{},{},{}]", r.x, r.y, r.w, r.h));
            let r = f.rect;
            let _ = write!(
                json,
                "{}{{\"id\":\"{:x}\",\"file\":\"{file}\",\"rect\":[{},{},{},{}],\"radius\":{},\"radii\":{:?},\"from\":{from},\"hits\":[{hits}]}}",
                if i == 0 { "" } else { "," }, f.id.0, r.x, r.y, r.w, r.h, node.radius.max(f.radius[0]).max(f.radius[2]), f.radius
            );
        }
        std::fs::write(dir.join(format!("{name}.json")), json + "]").unwrap();
    }

    /// Bấm đúng nút đang thấy: nút phải có thật và phải làm app đổi trạng thái qua `App::on`.
    fn click(&self, app: &mut App, now: u64, label: &str) {
        let mut action = None;
        for f in &frames_of(self.ink, app, self.art.borrow().as_ref()) {
            each(&f.content, &layout(self.ink, &f.content, f.rect.w, f.rect.h), &mut |n, _| {
                if action.is_none() && name_of(n).starts_with(label) {
                    action = n.on.iter().find(|(g, _)| *g == Gesture::Click).map(|(_, a)| a.clone());
                }
            });
        }
        let action = action.unwrap_or_else(|| panic!("không thấy nút {label}"));
        app.on(now, Msg::Do(0, action));
    }
}

/// Plugin kèm sẵn vẽ từ trả lời mẫu của dịch vụ, nội dung mẫu đổi sang tiếng Anh.
fn plugin(id: &str) -> Plugin {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let toml = std::fs::read_to_string(root.join("../platform/plugin").join(id).join("plugin.toml")).unwrap();
    let spec = Spec::parse(id, &toml).unwrap();
    let mut raw = std::fs::read_to_string(root.join("tests/plugin").join(format!("{id}.json"))).unwrap();
    for (vi, en) in [
        ("Gói năm", "Yearly plan"),
        ("Mẫu giao diện", "UI kit"),
        ("Sửa trang chủ trên điện thoại", "Fix the home page on phones"),
        ("Thêm trang tải về", "Add a download page"),
        ("Nâng Next.js lên bản mới", "Upgrade Next.js"),
        ("Đổi ảnh bìa", "Change the cover image"),
        ("Deploy tay", "Manual deploy"),
        ("Trang tài liệu plugin", "Plugin documentation"),
        ("tailieu", "docs"),
        ("pilune-web", "web-app"),
        ("Hết giờ chờ máy chủ", "Server timeout"),
        ("Ảnh trả về 404", "Image returns 404"),
        ("Kênh mẫu", "Sample channel"),
        ("Viết thanh taskbar bằng Rust, phần 4", "Building a taskbar in Rust, part 4"),
        ("Vì sao cửa sổ bị giật khi vẽ lại", "Why windows flicker on redraw"),
        ("DirectComposition trong 10 phút", "DirectComposition in 10 minutes"),
        ("Bộ icon Pro", "Icon set Pro"),
        ("Xác nhận đăng ký", "Confirm your sign-up"),
        ("Hoá đơn tháng 12", "December invoice"),
        ("Đặt lại mật khẩu", "Reset your password"),
        ("Sách mẫu thiết kế", "Design handbook"),
        ("Gói Team", "Team plan"),
        ("Gói cá nhân", "Personal plan"),
        ("Khoá học Rust", "Rust course"),
        ("Gói Pro", "Pro plan"),
        ("Lê Hoà", "Sam Lee"),
        ("Đọc dự báo một lần cho mọi tiện ích", "Read the forecast once for every widget"),
        ("Giữ bảng mở khi đang cuộn danh sách", "Keep the panel open while scrolling"),
        ("Bộ cài nhỏ hơn", "Smaller installer"),
        ("Báo khi pin sắp hết", "Warn when the battery is low"),
        ("Bo góc các ô số", "Round the number tiles"),
        ("/tai-ve", "/download"),
        ("tentaikhoan", "username"),
        ("cua-hang-mau", "sample-store"),
        ("\"VND\"", "\"USD\""),
        ("\"180000\"", "\"18.00\""),
        ("\"250000\"", "\"25.00\""),
        ("\"390000\"", "\"39.00\""),
        ("\"520000\"", "\"52.00\""),
    ] {
        raw = raw.replace(vi, en);
    }
    let sample: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let mut fields: BTreeMap<String, String> = spec.fields.iter().map(|f| (f.key.clone(), f.default.clone())).collect();
    fields.extend(sample["field"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().into())));
    let now = Now { unix: 1_798_167_600, tz: 7 * 3_600 };
    Plugin {
        id: intern(id),
        name: spec.name.clone(),
        about: spec.about.clone(),
        group: spec.group.clone(),
        icon: Some(Glyph::Icon(intern(&spec.icon))),
        bundled: true,
        hosts: vec![],
        command: String::new(),
        fields: vec![],
        steps: spec.steps.clone(),
        login: None,
        key_page: None,
        help: String::new(),
        state: PluginState::Ok(now.unix),
        face: spec.render(sample["data"].as_object().unwrap(), &fields, now),
    }
}

#[test]
fn desktop_widget_menu_round_trip() {
    use pilune_core::desktop::Size;
    lang::set_english(true);
    let ink = Ink::new().unwrap();
    let mut app = sample::app(&|s| sample_pic(&ink, s));
    let scene = Scene { ink: &ink, art: Default::default(), dir: std::env::var_os("PILUNE_SCENES").map(PathBuf::from) };
    let menu = |app: &mut App, menu| {
        app.on(app.now, Msg::Do(0, Action::Open(Place::Menu(menu))));
    };
    menu(&mut app, Menu::Cluster("machine"));
    scene.click(&mut app, 1, "Put on desktop");
    assert_eq!(app.saved.desktop["machine"].size, Size::Medium);
    menu(&mut app, Menu::Desktop("machine"));
    scene.click(&mut app, 2, "Large");
    let size = app.saved.desktop["machine"].size;
    assert_eq!(size, Size::Large);
    scene.save("desktop-machine", vec![frames::desktop(&Cx::new(&app, 0, &ink), "machine", size, [0.; 2])]);
    menu(&mut app, Menu::Desktop("machine"));
    scene.click(&mut app, 3, "Move to pill");
    assert!(app.saved.desktop.is_empty() && app.tile_page("machine").is_some());
    for target in [Menu::Windows, Menu::Tile("machine"), Menu::Desktop("clock")] {
        menu(&mut app, target);
        scene.click(&mut app, 4, "Add widgets to the desktop");
        assert_eq!(app.settings.as_ref().unwrap().tab, pilune_core::settings::Tab::Desktop);
        app.on(5, Msg::Do(0, Action::Settings(pilune_core::settings::Do::Close)));
    }
}

#[test]
fn every_scene_is_reached_by_real_clicks() {
    let ink = Ink::new().unwrap();
    let pic = |s: &str| sample_pic(&ink, s);
    lang::set_english(true);
    // Presets name folders in English whatever language is shown.
    assert_eq!(pilune_core::sort::preset_by_kind()[0].to, pilune_core::sort::To::Folder("Documents".into()));
    let s = Scene { ink: &ink, art: Default::default(), dir: std::env::var_os("PILUNE_SCENES").map(PathBuf::from) };
    let at = |place| Some(Open { monitor: 0, place, held: true });

    // Một máy duy nhất cho mọi cảnh, để cụm trên thanh không đổi chỗ giữa chừng.
    let mut rich = sample::coding(&pic);
    rich.open = None;
    rich.monitors = vec![MonitorInfo { rect: Rect { x: 0, y: 0, w: 1440, h: 810 }, scale: 1.0, hz: 60 }];
    let mut app = rich;
    s.shot("rest", &app);
    app.on(10, Msg::Do(0, Action::Open(Place::Panel(Page::Home))));
    s.shot("home", &app);
    for (name, page) in [("agents", Page::Agents), ("ports", Page::Ports), ("clips", Page::Clips), ("project", Page::Project), ("quota", Page::Quota)] {
        app.open = at(Place::Panel(page));
        s.shot(name, &app);
    }
    for (name, card) in [("cpu", Card::Machine(pilune_core::msg::Tab::Cpu)), ("github", Card::GitHub), ("windows", Card::Windows("vscode".into()))] {
        app.open = at(Place::Card(card));
        s.shot(name, &app);
    }

    app.open = at(Place::Start);
    app.start = sample::start(&pic).start;
    let mut start = app;
    start.start.icons.insert(pilune_core::windows_pages::SETTINGS_ICON_KEY.into(), pic("k-settings"));
    s.shot("start", &start);
    for typed in ["s", "sp", "spo", "spot"] {
        start.on(20, Msg::Do(0, Action::StartType(typed.into())));
        s.shot(&format!("start-{typed}"), &start);
    }

    let mut control = start;
    control.control = sample::control(&pic, ControlPage::Main).control;
    control.open = at(Place::Card(Card::Control(ControlPage::Main)));
    s.shot("control", &control);
    for v in (50..=82).step_by(2) {
        control.on(30, Msg::Do(0, Action::Set(Set::Volume(v))));
        s.shot(&format!("control-v{v}"), &control);
    }
    s.click(&mut control, 40, "Night light");
    s.shot("control-night", &control);
    control.open = at(Place::Card(Card::Control(ControlPage::Sound)));
    s.shot("control-sound", &control);

    let mut switch = control;
    switch.open = None;
    switch.switch = sample::switch(&pic).switch;
    for i in 0..4 {
        if let Some(x) = &mut switch.switch {
            x.picked = i;
        }
        s.shot(&format!("switch-{i}"), &switch);
    }

    // Nhạc: đổi bài thì bìa, màu bảng và lời trên pill đổi theo.
    let mut music = switch;
    music.switch = None;
    let songs = [
        ("Amber Hour", "gogh", "Gold light falls across the room"),
        ("Night Garden", "agapanthus", "Water holds the evening sky"),
        ("Slow Tide", "pourville", "Let the slow tide carry us home"),
    ];
    for (i, (title, cover, line)) in songs.into_iter().enumerate() {
        // Máy thiếu bộ giải mã WebP (máy CI) thì dùng bản nhỏ.
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../docs/mockup/assets/{cover}.webp"));
        let cover = std::fs::read(file).ok().and_then(|b| pilune_ui::load_cover(&b, 480)).unwrap_or_else(|| pic(&format!("{cover}-small")));
        let media = Media {
            title: title.into(),
            artist: "Lune".into(),
            album: "Moonrise".into(),
            cover: Some(cover.clone()),
            backdrop: None,
            playing: true,
            position: 9_000,
            at: 0,
            length: 214_000,
            rate_milli: 1000,
            can_prev: true,
            can_next: true,
            can_seek: true,
            video: false,
        };
        let key = track_key(&media).unwrap();
        let start = 100_000 * (i as u64 + 1);
        music.on(start, Msg::Event(Event::Media(Some(Media { at: start, ..media }))));
        music.on(start, Msg::Event(Event::Lyrics(key, Some(parse_lrc(&format!("[00:10.00] {line}\n[00:40.00]"))))));
        *s.art.borrow_mut() = Some(Surface::cover(i as u64 + 1, None).with_preview(Some(cover)));
        music.open = None;
        s.shot(&format!("music-{i}"), &music);
        music.on(start + 3_000, Msg::Event(Event::Wake));
        assert!(music.current_lyric().is_some());
        s.shot(&format!("music-{i}-lyric"), &music);
        music.on(start + 3_010, Msg::Do(0, Action::Open(Place::Panel(Page::Home))));
        s.shot(&format!("music-{i}-home"), &music);
    }
    *s.art.borrow_mut() = None;
    music.open = None;

    // Pill đổi mặt theo việc đang diễn ra.
    let agent = music.agents.as_ref().unwrap()[0].clone();
    for (name, pill) in [
        ("code", Pill::Code { app: "Messages".into(), code: "482913".into(), ends: 460_000 }),
        ("agent", Pill::AgentWaiting(agent)),
        ("headset", Pill::Headset(Headset { name: "Headphones".into(), kind: DeviceKind::Headphones, battery: Some(80) })),
        ("volume", Pill::Volume(Volume { level: 64, muted: false })),
        ("download", Pill::DownloadDone(DownloadDone { name: "ubuntu-24.04.iso".into(), path: String::new() })),
    ] {
        music.pill = pill;
        s.shot(&format!("pill-{name}"), &music);
    }
    music.pill = Pill::Date;

    // Plugin: năm cụm trên thanh, bấm vào cụm thì thẻ mở ra.
    let mut plug = music;
    let left = plug.config.bar.left.clone();
    let ids = ["stripe", "vercel", "sentry", "youtube", "plausible", "linear", "service-status"];
    plug.widgets.plugins = ids.map(plugin).into();
    plug.config.bar.left = ids[..3].iter().map(|s| s.to_string()).collect();
    s.shot("plug-rest", &plug);
    for id in &ids[..5] {
        if ["youtube", "plausible"].contains(id) {
            plug.config.bar.left = ["youtube", "plausible"].map(String::from).into();
        }
        plug.on(500_000, Msg::Do(0, Action::Open(Place::Card(Card::Widget(intern(id))))));
        s.shot(&format!("plug-{id}"), &plug);
        plug.open = None;
    }
    for id in ["linear", "service-status"] {
        let card = pilune::view::card(&Cx::new(&plug, 0, &ink), &Card::Widget(intern(id)));
        let size = layout(&ink, &card, 440.0, f32::INFINITY).rect;
        s.save(&format!("plug-{id}"), vec![frames::loupe(size, card)]);
    }
    s.save("plug-all", vec![frames::settings(&Cx::new(&plug, 0, &ink), &Settings { tab: Tab::Plugins, ..Settings::default() })]);
    plug.config.bar.left = left;

    let mut look = plug;
    let base = look.themes.clone();
    for name in [WALLPAPER_ID, "deep-tide", "vampire", "glacier", "sage", "obsidian"] {
        look.config.appearance.theme = name.into();
        look.themes = base.iter().map(|t| t.with(&Look::resolve(&look.config, &[]))).collect();
        s.shot(&format!("theme-{name}"), &look);
        s.save(&format!("look-{name}"), vec![frames::settings(&Cx::new(&look, 0, &ink), &Settings { tab: Tab::Look, ..Settings::default() })]);
    }
    s.save("widgets", vec![frames::settings(&Cx::new(&look, 0, &ink), &Settings { tab: Tab::Widgets, arrange: true, ..Settings::default() })]);
}
