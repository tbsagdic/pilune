//! Steps of the promo film. The screen is 16:9 so the bar can sit on any edge of the picture.
use super::film::*;
use super::*;
use pilune_core::config::{AltTabStyle, AppGroup, Config, Edge, Shape};
use pilune_core::control::Hotspot;
use pilune_core::data::{ActiveDownload, TimerKind};
use pilune_core::folders::Entry;
use pilune_core::look::Brightness;
use pilune_core::widget::online::{DayWeather, Forecast, HourWeather, WeatherReport};

const PAINTINGS: [&str; 6] = ["cole", "agapanthus", "bierstadt", "pourville", "gogh", "pissarro"];

pub(super) fn screen(pic: &dyn Fn(&str) -> Pic) -> App {
    let song = song(pic, 0);
    let mut a = stage(pic, &song);
    a.monitors[0].rect.h = 810;
    a.config.bar.left = vec!["weather".into(), "apps".into()];
    a.config.bar.right = vec!["calendar".into()];
    a.config.pill.tiles = Config::default().pill.tiles;
    a.config.start.pinned_only = true;
    a.widgets.downloads.items.clear();
    a.config.calendar.lunar = false;
    a.saved.widgets.time.plans.retain(|p| p.name != "Claude");
    everyday(&mut a, pic);
    a
}

/// What an ordinary PC has open.
fn everyday(a: &mut App, pic: &dyn Fn(&str) -> Pic) {
    let apps = [
        ("explorer", "File Explorer", "t-folder", &["Trips"][..]),
        ("edge", "Microsoft Edge", "i-app-edge", &["A weekend in Lisbon", "Cleveland Museum of Art"]),
        ("discord", "Discord", "i-app-discord", &["Mina Park"]),
        ("spotify", "Spotify", "i-app-spotify", &["Amber Hour"]),
        ("steam", "Steam", "t-steam", &["Library"]),
        ("vscode", "Visual Studio Code", "i-app-vscode", &[]),
    ];
    let mut id = 11;
    a.apps = apps
        .iter()
        .map(|(key, name, icon, titles)| AppEntry {
            id: (*key).into(),
            name: (*name).into(),
            icon: Some(pic(icon)),
            windows: titles
                .iter()
                .map(|title| {
                    id += 10;
                    AppWindow { id: id as _, title: (*title).into(), monitor: 0, minimized: false, active: id == 31, attention: false, used: (100 - id) as _ }
                })
                .collect(),
        })
        .collect();
    a.start.pinned = ["i-app-edge", "t-folder", "i-app-discord", "i-app-spotify", "t-steam", "k-image", "k-mail", "k-calendar", "k-camera", "k-paint-brush", "i-app-vscode", "k-settings"].map(String::from).into();
    for (id, line) in [(6, "Table for four, Friday at 7 pm"), (5, "visitlisboa.com/en/places"), (2, "Thanks, the photos are lovely! See you on Sunday"), (1, "Boarding pass.pdf and 2 other files")] {
        if let Some(c) = a.coding.clips.iter_mut().find(|c| c.id == id) {
            c.line = line.into();
            if id == 6 {
                c.kind = ClipKind::Text;
            }
        }
    }
    for n in &mut a.notices {
        if n.title == "Docker Desktop" || n.app == "Docker Desktop" {
            (n.app, n.icon, n.title, n.body) = ("Spotify".into(), Some(pic("i-app-spotify")), "New release".into(), "Lune just shared Moonrise".into());
        }
    }
    a.config.weather.place = "Lisbon".into();
    (a.config.weather.latitude, a.config.weather.longitude) = (38.72, -9.14);
    if let Some(Detail::Cpu { top, .. }) = &mut a.detail {
        for (row, (name, icon)) in top.iter_mut().zip([("Microsoft Edge", "i-app-edge"), ("Discord", "i-app-discord"), ("Spotify", "i-app-spotify"), ("Steam", "t-steam")]) {
            (row.name, row.icon) = (name.into(), Some(Glyph::Pic(pic(icon))));
        }
    }
    if let Some(sound) = &mut a.control.sound {
        for (row, (name, icon)) in sound.apps.iter_mut().zip([("Spotify", "i-app-spotify"), ("Microsoft Edge", "i-app-edge"), ("Discord", "i-app-discord"), ("Steam", "t-steam")]) {
            (row.name, row.icon) = (name.into(), Some(pic(icon)));
        }
    }
    a.start.repos.clear();
    a.start.recent.clear();
    let (at, midnight) = (sample::NOW - 300, sample::NOW - (14 * 3_600 + 300));
    a.widgets.online.weather = Some(WeatherReport {
        read_at: at,
        utc_offset: 7 * 3_600,
        forecast: Some(Forecast {
            temp: 21.4,
            feels_like: 20.1,
            humidity: 68,
            code: 1,
            is_day: true,
            hourly: (0..24)
                .map(|i| HourWeather { time: at + i * 3_600, temp: 21. - (i as f32 - 2.).abs() * 0.4, code: [1, 1, 2, 2, 3, 61][i as usize % 6], is_day: i < 4, rain_prob: 10 })
                .collect(),
            daily: (0..7)
                .map(|i| DayWeather { time: midnight + i * 86_400, code: [1, 61, 2, 63, 0, 2, 1][i as usize], temp_min: 14., temp_max: 22., rain_prob: 20, sunrise: midnight + i * 86_400 + 23_400, sunset: midnight + i * 86_400 + 62_500, uv_max: 4.8 })
                .collect(),
            ..Default::default()
        }),
        ..Default::default()
    });
}

/// Invented songs, with public-domain paintings as covers.
pub(super) fn song(pic: &dyn Fn(&str) -> Pic, i: usize) -> Media {
    let (title, art) = [("Amber Hour", "gogh"), ("Night Garden", "agapanthus"), ("Slow Tide", "pourville")][i];
    Media {
        title: title.into(),
        artist: "Lune".into(),
        album: "Moonrise".into(),
        cover: Some(wallpaper(art, (768, 768))),
        position: 9_000,
        length: 214_000,
        ..rich(pic).media.unwrap()
    }
}

pub(super) fn paint_look(a: &mut App, base: &[pilune_core::color::Theme], art: &str, theme: &str, light: bool) {
    a.config.appearance.theme = theme.into();
    a.config.appearance.brightness = if light { Brightness::Light } else { Brightness::Dark };
    let look = Look::resolve(&a.config, &[]);
    a.themes = if theme == WALLPAPER_ID {
        let art = wallpaper(art, (480, 300));
        let t = pilune_core::color::theme(&art.0, Some(pilune_ui::backdrop(&art))).with(&look);
        base.iter().map(|_| t.clone()).collect()
    } else {
        base.iter().map(|t| t.with(&look)).collect()
    };
}

pub(super) fn silent(a: &mut App) {
    let now = a.now;
    on(a, now, Event::Media(None));
    a.pill = Pill::Date;
}

pub(super) fn promo_looks(s: &Scene, pic: &dyn Fn(&str) -> Pic) {
    places(s, screen(pic));
    looks(s, screen(pic));
    people(s, pic);
}

pub(super) fn promo_day(s: &Scene, pic: &dyn Fn(&str) -> Pic) {
    faces(s, screen(pic), pic);
    start(s, screen(pic));
    control(s, screen(pic));
    switch(s, screen(pic), pic);
}

pub(super) fn promo_song(s: &Scene, pic: &dyn Fn(&str) -> Pic) {
    lyrics(s, pic);
    files(s, screen(pic));
    evening(s, screen(pic));
}

fn places(s: &Scene, mut a: App) {
    let base = a.config.clone();
    for (name, edge) in [("bottom", Edge::Bottom), ("left", Edge::Left), ("top", Edge::Top), ("right", Edge::Right)] {
        a.config.bar.position = edge;
        s.shot(&format!("v-at-{name}"), &a);
        open(&mut a, Place::Panel(Page::Home));
        s.shot(&format!("v-at-{name}-home"), &a);
        a.open = None;
    }
    a.config = base;
    a.config.bar.position = Edge::Bottom;
    let change = |name: &str, a: &mut App, f: fn(&mut Config)| {
        f(&mut a.config);
        s.shot(&format!("v-shape-{name}"), a);
    };
    change("round", &mut a, |_| {});
    change("square", &mut a, |c| c.bar.radius = 4);
    change("tall", &mut a, |c| (c.bar.radius, c.bar.height, c.bar.icon_size) = (16, 50, 32));
    change("clear", &mut a, |c| c.bar.background_opacity = 45);
    a.config.bar.background_opacity = 100;
    a.config.bar.position = Edge::Top;
    change("notch", &mut a, |c| {
        c.pill.shape = Shape::Notch;
        (c.bar.height, c.bar.icon_size) = (34, 20);
    });
}

fn looks(s: &Scene, mut a: App) {
    silent(&mut a);
    a.config.bar.position = Edge::Bottom;
    let base = a.themes.clone();
    for art in PAINTINGS {
        for light in [false, true] {
            paint_look(&mut a, &base, art, WALLPAPER_ID, light);
            let tone = if light { "light" } else { "dark" };
            a.open = None;
            s.shot(&format!("v-wall-{art}-{tone}"), &a);
            open(&mut a, Place::Panel(Page::Home));
            s.shot(&format!("v-wall-{art}-{tone}-home"), &a);
        }
    }
    for name in ["deep-tide", "vampire", "sage", "espresso", "orbit", "fjord"] {
        for light in [false, true] {
            paint_look(&mut a, &base, "cole", name, light);
            s.shot(&format!("v-theme-{name}-{}", if light { "light" } else { "dark" }), &a);
        }
    }
}

/// Every widget and plugin, each in the colors of some painting.
pub(super) fn promo_cards(s: &Scene, pic: &dyn Fn(&str) -> Pic) {
    let plain = rich(pic);
    let looks: Vec<_> = (0..12)
        .map(|i| {
            let mut a = rich(pic);
            paint_look(&mut a, &plain.themes, PAINTINGS[i * 5 % 6], WALLPAPER_ID, i % 3 != 1);
            (a.config.appearance, a.themes)
        })
        .collect();
    let dressed = |i: usize| {
        let mut a = rich(pic);
        (a.config.appearance, a.themes) = looks[i % looks.len()].clone();
        a
    };
    let card = |name: String, mut a: App, card: Card| {
        let place = Place::Card(card);
        open(&mut a, place.clone());
        let from = RectF { x: W / 2., y: 8., w: 40., h: 34. };
        s.save(&name, frames::pop(&Cx::new(&a, 0, s.ink), &place, W, from).into_iter().collect());
    };
    for (i, w) in widget::ALL.iter().enumerate().filter(|(_, w)| !LIVE.contains(&w.id)) {
        let page = match w.id {
            "agent" => Some(Page::Agents),
            "layouts" => Some(Page::Layouts),
            _ => w.page,
        };
        if let Some(page) = page {
            let mut a = dressed(i);
            open(&mut a, Place::Panel(page));
            s.panel(&a, &format!("w-{}", w.id));
            continue;
        }
        let which = match w.id {
            "apps" | "music" => continue,
            "machine" => Card::Machine(pilune_core::msg::Tab::Cpu),
            "quota" => Card::Quota,
            "project" => Card::Project,
            "github" => Card::GitHub,
            "wallpaper" => Card::Walls(WallTab::Art),
            id => Card::Widget(id),
        };
        card(format!("w-{}", w.id), dressed(i), which);
    }
    for (i, (id, _)) in pilune_platform::plugins::BUNDLED.iter().enumerate() {
        if !LIVE_PLUGINS.contains(id) {
            let mut a = dressed(i);
            a.widgets.plugins = vec![plugin(id)];
            card(format!("p-{id}"), a, Card::Widget(intern(id)));
        }
    }
}

/// The same app, set up by nine different people.
fn people(s: &Scene, pic: &dyn Fn(&str) -> Pic) {
    type Desk<'a> = (&'a str, bool, Edge, Shape, &'a [&'a str], &'a [&'a str], Option<Place>);
    let desks: [Desk; 9] = [
        ("agapanthus", true, Edge::Left, Shape::Floating, &["apps"], &["calendar"], None),
        ("gogh", false, Edge::Top, Shape::Notch, &["apps"], &["weather"], Some(Place::Panel(Page::Home))),
        ("bierstadt", false, Edge::Bottom, Shape::Floating, &["machine", "network"], &["apps"], Some(Place::Card(Card::Machine(pilune_core::msg::Tab::Cpu)))),
        ("pourville", true, Edge::Bottom, Shape::Floating, &["apps"], &["mail"], Some(Place::Start)),
        ("cole", false, Edge::Bottom, Shape::Floating, &["weather", "machine"], &["apps"], None),
        ("pissarro", true, Edge::Top, Shape::Floating, &["apps"], &["mail"], Some(Place::Card(Card::Widget("calendar")))),
        ("cole", true, Edge::Right, Shape::Floating, &["apps"], &["weather"], None),
        ("bierstadt", true, Edge::Top, Shape::Notch, &["apps"], &["todos"], Some(Place::Panel(Page::Focus))),
        ("agapanthus", false, Edge::Left, Shape::Floating, &["apps"], &["machine"], Some(Place::Panel(Page::Home))),
    ];
    for (i, (art, light, edge, shape, left, right, place)) in desks.into_iter().enumerate() {
        let mut a = screen(pic);
        if i % 2 == 0 && i != 8 {
            silent(&mut a);
        }
        let base = a.themes.clone();
        a.config.bar.position = edge;
        a.config.pill.shape = shape;
        a.config.bar.left = left.iter().map(|x| x.to_string()).collect();
        a.config.bar.right = right.iter().map(|x| x.to_string()).collect();
        paint_look(&mut a, &base, art, WALLPAPER_ID, light);
        if let Some(place) = place {
            open(&mut a, place);
        }
        s.shot(&format!("v-desk-{i}"), &a);
    }
}

fn notice(a: &App, pic: &dyn Fn(&str) -> Pic) -> Notice {
    let button = |label: &str, style: &str, input: Option<&str>| ToastButton {
        label: label.into(),
        style: style.into(),
        input: input.map(Into::into),
        target: Activation::Callback { clsid: 0, args: String::new(), background: false },
    };
    Notice {
        id: 900,
        app: "Discord".into(),
        icon: Some(pic("i-app-discord")),
        title: "Mina Park".into(),
        body: "Dinner at seven?".into(),
        toast: Toast {
            inputs: vec![ToastInput { id: "msg".into(), hint: "Reply…".into(), ..Default::default() }],
            buttons: vec![button("Send", "Success", Some("msg")), button("Mark as read", "", None)],
            ..Default::default()
        }
        .into(),
        ..a.notices[0].clone()
    }
}

fn faces(s: &Scene, mut a: App, pic: &dyn Fn(&str) -> Pic) {
    s.shot("v-rest", &a);
    let quiet = a.pill.clone();
    let n = notice(&a, pic);
    for (name, face) in [
        ("notice", Pill::Notice(n.clone())),
        ("volume", Pill::Volume(Volume { level: 64, muted: false })),
        ("headset", Pill::Headset(Headset { name: "Headphones".into(), kind: DeviceKind::Headphones, battery: Some(80) })),
        ("download", Pill::Download(vec![ActiveDownload { name: "holiday-photos.zip".into(), bytes: 620 * MB, speed: 48_800_000 }])),
        ("code", Pill::Code { app: "Messages".into(), code: "482913".into(), ends: a.now + 60_000 }),
        ("snap", Pill::SnapCopied(pilune_core::snap::CopiedShot::History(String::new(), pic("bierstadt-small")))),
        ("drop", Pill::DropFile),
        ("brightness", Pill::Brightness(72)),
        ("date", Pill::Date),
    ] {
        a.pill = face;
        s.shot(&format!("v-pill-{name}"), &a);
    }
    a.pill = quiet.clone();

    let now = a.now;
    a.notices.insert(0, n.clone());
    a.pill = Pill::Notice(n);
    act(&mut a, now, Action::Open(Place::Panel(Page::Reply(900))));
    s.shot("v-reply", &a);
    for (i, t) in typed("Perfect. I'll book a table!").enumerate() {
        act(&mut a, now, Action::NoticeEdit(0, t.into(), false));
        s.shot(&format!("v-reply-{i:02}"), &a);
    }
    a.notices.remove(0);
    a.open = None;
    a.pill = quiet;

    // A focus session, then what a full-screen game kept back.
    act(&mut a, now, Action::StartTimer(TimerKind::Focus, 25));
    for i in 1..5u64 {
        on(&mut a, now + i * 1_000, Event::Wake);
        s.shot(&format!("v-focus-{i}"), &a);
    }
    let mut a = screen(pic);
    a.config.pill.hold_fullscreen = true;
    let now = a.now;
    on(&mut a, now, Event::Fullscreen(0, true));
    for (id, app, icon) in [(901, "Discord", "i-app-discord"), (902, "Discord", "i-app-discord"), (903, "Spotify", "i-app-spotify")] {
        let (at, unix) = (a.now + 1, a.unix());
        let n = Notice { id, app: app.into(), app_id: app.into(), icon: Some(pic(icon)), at: unix, title: "Hi".into(), body: "Hi".into(), toast: Default::default() };
        on(&mut a, at, Event::Notice(n));
    }
    on(&mut a, now + 10, Event::Fullscreen(0, false));
    on(&mut a, now + 2_010, Event::Wake);
    on(&mut a, now + 2_011, Event::DigestQuiet(now + 2_010, false));
    s.shot("v-pill-digest", &a);
}

fn start(s: &Scene, mut a: App) {
    let now = a.now;
    let volume = a.volume;
    on(&mut a, now, Event::Volume(volume));
    a.config.bar.position = Edge::Bottom;
    open(&mut a, Place::Start);
    s.shot("v-start", &a);
    for (name, text) in [("app", "spot"), ("unit", "5 miles in km"), ("volume", "volume 30"), ("power", "shut down in 30 min")] {
        for (i, t) in typed(text).enumerate() {
            act(&mut a, now, Action::StartType(t.into()));
            s.shot(&format!("v-start-{name}-{i:02}"), &a);
        }
    }
}

fn control(s: &Scene, mut a: App) {
    let now = a.now;
    let base = a.themes.clone();
    silent(&mut a);
    a.config.bar.position = Edge::Bottom;
    paint_look(&mut a, &base, "pourville", WALLPAPER_ID, true);
    a.control.sharing.hotspot = Hotspot::Off;
    a.control.sharing.name = Some("Alex's PC".into());
    open(&mut a, Place::Card(Card::Control(ControlPage::Main)));
    s.shot("v-control", &a);
    for v in (50..=80).step_by(2) {
        act(&mut a, now, Action::Set(Set::Volume(v)));
        s.shot(&format!("v-control-v{v}"), &a);
    }
    a.control.sharing.hotspot = Hotspot::On(Some(2));
    s.shot("v-control-hotspot", &a);
    for (name, page) in [("wifi", ControlPage::Wifi), ("bluetooth", ControlPage::Bluetooth), ("sound", ControlPage::Sound), ("display", ControlPage::Display)] {
        open(&mut a, Place::Card(Card::Control(page)));
        s.shot(&format!("v-control-{name}"), &a);
    }
}

fn switch(s: &Scene, mut a: App, pic: &dyn Fn(&str) -> Pic) {
    a.switch = sample::switch(pic).switch;
    a.switch.as_mut().unwrap().windows = vec![31, 21, 51, 61, 41, 71];
    for (name, style) in [("previews", AltTabStyle::Previews), ("icons", AltTabStyle::Icons), ("list", AltTabStyle::List)] {
        a.config.start.alt_tab_style = style;
        for i in 0..a.switch.as_ref().unwrap().windows.len() {
            a.switch.as_mut().unwrap().picked = i;
            s.shot(&format!("v-switch-{name}-{i}"), &a);
        }
    }
}

/// Our own words, timed word by word.
fn lyrics(s: &Scene, pic: &dyn Fn(&str) -> Pic) {
    let mut a = screen(pic);
    let words = "[00:06.00] <00:06.00> Open <00:06.30> up <00:06.60> the <00:06.80> window\n\
        [00:08.00] <00:08.00> Gold <00:08.30> light <00:08.60> falls <00:08.90> across <00:09.30> the <00:09.50> room\n\
        [00:10.00] <00:10.00> Every <00:10.40> color <00:10.80> finds <00:11.10> its <00:11.30> way\n\
        [00:12.00] <00:12.00> Stay <00:12.40> a <00:12.60> little <00:13.00> longer\n\
        [00:14.00] <00:14.00> Let <00:14.30> the <00:14.50> evening <00:15.00> bloom\n\
        [00:16.00] <00:16.00> We <00:16.30> are <00:16.50> only <00:16.90> passing <00:17.40> through\n\
        [00:18.00] <00:18.00> Gold <00:18.30> light <00:18.60> on <00:18.90> the <00:19.00> room";
    let now = a.now + 10;
    let track = Media { position: 8_000, at: now, ..song(pic, 0) };
    *s.art.borrow_mut() = Some(Surface::cover(40, None).with_preview(track.cover.clone()));
    play(&mut a, &track);
    let (key, now) = (track_key(&track).unwrap(), a.now);
    on(&mut a, now, Event::Lyrics(key, Some(parse_lrc(words))));
    s.shot("v-sing-pill", &a);
    open(&mut a, Place::Panel(Page::Lyrics));
    for i in 0..150u64 {
        a.now = now + i * 40;
        s.shot(&format!("v-sing-{i:03}"), &a);
    }
    *s.art.borrow_mut() = None;
}

fn files(s: &Scene, mut a: App) {
    let base = a.themes.clone();
    silent(&mut a);
    a.config.bar.position = Edge::Bottom;
    paint_look(&mut a, &base, "gogh", WALLPAPER_ID, true);
    a.config.apps.folders = vec![r"C:\Trips".into()];
    a.config.apps.groups = vec![AppGroup { name: "Work".into(), apps: vec!["edge".into(), "discord".into(), "vscode".into()] }];
    let icon = |x: &str| pilune_platform::shelf::type_icon(x);
    a.folder.icon = icon(pilune_core::sort::ICON_DIR);
    a.folder.pinned_icons.insert(r"C:\Trips".into(), a.folder.icon.clone().unwrap());
    let (now, apps) = (a.now, a.apps.clone());
    on(&mut a, now, Event::Apps(apps));
    s.shot("v-dock", &a);
    open(&mut a, Place::Card(Card::Group(0)));
    s.shot("v-dock-group", &a);
    a.open = None;
    act(&mut a, now, Action::Toggle(Place::Card(Card::Folder(0))));
    a.folder.entries = Some(
        [("Lisbon", true), ("Kyoto", true), ("Packing list.docx", false), ("Boarding pass.pdf", false), ("Harbour at dusk.jpg", false), ("Budget.xlsx", false), ("Train.mp4", false)]
            .into_iter()
            .enumerate()
            .map(|(i, (name, directory))| Entry {
                path: format!(r"C:\Trips\{name}"),
                directory,
                modified: Some((format!("12/{}/2026", 24 - i), 9, 10 + i as u8 * 7)),
                icon: icon(if directory { pilune_core::sort::ICON_DIR } else { &name[name.rfind('.').unwrap()..] }),
            })
            .collect(),
    );
    s.shot("v-folder", &a);
    for (name, page) in [("clips", Page::Clips), ("shelf", Page::Shelf), ("todos", Page::Todos), ("focus", Page::Focus), ("notices", Page::Notices), ("layouts", Page::Layouts)] {
        open(&mut a, Place::Panel(page));
        s.shot(&format!("v-{name}"), &a);
    }
}

/// Light turns dark, then the PC turns itself off.
fn evening(s: &Scene, mut a: App) {
    use pilune_core::search::PowerPlan;
    silent(&mut a);
    a.config.bar.position = Edge::Bottom;
    let base = a.themes.clone();
    open(&mut a, Place::Card(Card::Control(ControlPage::Main)));
    for light in [true, false] {
        paint_look(&mut a, &base, "pissarro", WALLPAPER_ID, light);
        s.shot(if light { "v-day" } else { "v-night" }, &a);
    }
    a.open = None;
    let now = a.unix();
    for left in (0..=5).rev() {
        a.pill = Pill::PowerTimer { plan: PowerPlan { what: pilune_core::msg::Sys::ShutDown, at: now + left }, total: 1_800, warning: true };
        s.shot(&format!("v-power-{left}"), &a);
    }
    for tab in [Tab::Look, Tab::Bar, Tab::Pill, Tab::Widgets] {
        s.save(&format!("v-set-{tab:?}"), vec![frames::settings(&Cx::new(&a, 0, s.ink), &Settings { tab, ..Settings::default() })]);
    }
}
