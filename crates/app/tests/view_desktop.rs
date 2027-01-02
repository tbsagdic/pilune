use pilune::{frames, view::Cx};
use pilune_core::{
    color::Color,
    desktop::{Size, faces},
    lang,
    msg::Action,
    sample,
    widget::{
        online::{DayWeather, Forecast, HourWeather, WeatherReport},
        time::Countdown,
    },
};
use pilune_ui::{
    Ink, layout,
    node::{Kind, Node, col, row, stack},
    paint, sample_pic, save_png,
};

// Language selection is process-wide. Keep each exported sheet in one language.
static LANGUAGE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn save(ink: &Ink, n: Node<Action>, name: &str, w: f32, h: f32) {
    if let Some(dir) = std::env::var_os("PILUNE_OUT") {
        let laid = layout(ink, &n, w, h);
        save_png(&paint(ink, &n, &laid, 1.), &std::path::PathBuf::from(dir).join(format!("{name}.png"))).unwrap();
    }
}

#[test]
fn everyday_faces_are_distinct_at_every_size() {
    let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
    lang::set("vi");
    let ink = Ink::new().unwrap();
    let mut app = sample::control(&|s| sample_pic(&ink, s), pilune_core::msg::ControlPage::Batteries);
    app.open = None;
    app.widgets.machine.battery = Some(pilune_core::widget::machine::BatteryDetail {
        present: true,
        percent: 84,
        remaining_mins: Some(320),
        ..Default::default()
    });
    let c = app.clock;
    for (i, title) in ["Cà phê", "Bơi", "Họp", "Yoga", "Guitar", "Đà Lạt"].iter().enumerate() {
        app.saved.widgets.time.events.push(pilune_core::widget::time::SavedEvent {
            id: i as u32,
            title: title.to_string(),
            day: pilune_core::widget::time::day_number(c.year, c.month, c.day) as i32 + (i as i32).saturating_sub(2).max(0),
            minute: 1020 + (i as u16) * 60,
            minutes: 60,
            all_day: false,
        });
    }
    app.config.weather.place = "Đà Nẵng".into();
    app.config.weather.auto_location = false;
    let now = app.unix();
    let start = now.div_euclid(86400) * 86400;
    app.widgets.online.weather = Some(WeatherReport {
        read_at: now,
        forecast: Some(Forecast {
            temp: 26.,
            humidity: 74,
            code: 2,
            is_day: true,
            hourly: (1..=4)
                .map(|i| HourWeather {
                    time: now + i * 3600,
                    code: [2, 3, 61, 1][i as usize - 1],
                    temp: [27., 29., 28., 25.][i as usize - 1],
                    is_day: true,
                    ..Default::default()
                })
                .collect(),
            daily: (0..7)
                .map(|i| DayWeather {
                    time: start + i * 86400,
                    sunrise: start + i * 86400 + 21600,
                    sunset: start + i * 86400 + 64800,
                    code: i as u8 % 4,
                    temp_min: 20. + i as f32,
                    temp_max: 28. + i as f32,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }),
        ..Default::default()
    });
    for (i, title) in ["Đà Lạt", "Hội An", "Hà Nội"].iter().enumerate() {
        app.saved.widgets.time.countdowns.push(Countdown {
            id: i as u32,
            title: title.to_string(),
            day: 12,
            month: 3 + i as u8,
            year: None,
            lunar: false,
        });
    }
    let media = app.media.as_mut().unwrap();
    media.title = "Paper Clouds".into();
    media.artist = "Pilune".into();
    media.position = 5_000;
    media.at = app.now;
    let key = pilune_core::lyrics::track_key(media).unwrap();
    app.lyrics.insert(key, Some(pilune_core::lyrics::parse_lrc(
        "[00:01]One more step\n[00:03]High above\n[00:05]Clouds drift by\n[00:08]Sun on the roof\n[00:12]Morning light"
    )));
    app.config.clock.twelve_hour = true;
    let today = pilune_core::widget::habits::today(&app);
    app.saved.widgets.habits.items = ["Read ten pages", "Walk outside", "Drink water", "Stretch", "Practice piano"]
        .into_iter()
        .enumerate()
        .map(|(i, name)| pilune_core::widget::habits::Habit {
            id: i as u32 + 1,
            name: name.into(),
            days: if i == 4 { 31 } else { 127 },
            done: (today - 300..=today - i64::from(i % 2 == 0)).filter(|d| d % (5 + i as i64) != 2).collect(),
        })
        .collect();
    for code in ["vi", "en", "de", "ja"] {
        lang::set(code);
        for (id, count) in [
            ("weather", 4),
            ("calendar", 3),
            ("battery", 2),
            ("device_batteries", 2),
            ("timer", 2),
            ("focus", 2),
            ("progress", 2),
            ("countdown", 2),
            ("world_clock", 2),
            ("music", 2),
            ("lyrics", 3),
            ("habits", 3),
            ("clock", 4),
        ] {
            assert_eq!(faces(id).len(), count);
            let light = code == "en" || code == "ja";
            use pilune_core::desktop::Preset;
            app.saved.desktop_look.style = if light { Preset::Paper } else { Preset::Night }.style();
            let mut rows = vec![];
            let mut previous = vec![];
            for face in 0..count {
                let mut cells = vec![];
                for (i, size) in [Size::Small, Size::Medium, Size::Large].into_iter().enumerate() {
                    let widget = app.saved.desktop.entry(id.into()).or_default();
                    widget.face = face as u8;
                    widget.size = size;
                    let f = frames::desktop(&Cx::new(&app, 0, &ink), id, size, [0.; 2]);
                    let (w, h) = (f.rect.w, f.rect.h);
                    if size == Size::Large && id == "calendar" && face == 1 {
                        fn today(n: &Node<Action>) -> bool {
                            match &n.kind {
                                Kind::Row(k) if n.radius == 19. && n.fill.is_some() && !k.is_empty() => n.w == n.h,
                                Kind::Col(k) | Kind::Stack(k) | Kind::Row(k) => k.iter().any(today),
                                _ => false,
                            }
                        }
                        assert!(today(&f.content));
                    }
                    if id == "habits" && face == 2 {
                        fn columns(n: &Node<Action>, expected: usize) -> Option<f32> {
                            match &n.kind {
                                Kind::Row(k) if k.len() == expected => {
                                    let Kind::Col(days) = &k[0].kind else { return None };
                                    let pilune_ui::node::Len::Px(side) = days[0].w else { return None };
                                    Some(side * expected as f32 + n.gap * (expected - 1) as f32)
                                }
                                Kind::Col(k) | Kind::Stack(k) | Kind::Row(k) => k.iter().find_map(|n| columns(n, expected)),
                                _ => None,
                            }
                        }
                        let weeks = [13, 34, 21][i];
                        assert!((columns(&f.content, weeks).unwrap() - (w - 36.)).abs() < 0.01);
                    }
                    let plate = Node::new(Kind::Space).size(w, h).radius(f.radius[0]).fill(f.fill);
                    if id == "weather" && size == Size::Large && face == 1 {
                        fn curve(n: &Node<Action>) -> bool {
                            match &n.kind {
                                Kind::Shape(pilune_ui::node::Shape::Line { points, .. }) => points.len() > 4,
                                Kind::Col(k) | Kind::Stack(k) | Kind::Row(k) => k.iter().any(curve),
                                _ => false,
                            }
                        }
                        assert!(curve(&f.content));
                    }
                    if face > 0 && (id != "music" || size != Size::Small) {
                        assert!(previous[i] != f.content, "{id} {face} {size:?}");
                    }
                    cells.push(stack([plate, f.content]).size(w, h));
                }
                previous = cells
                    .iter()
                    .map(|n| match &n.kind {
                        Kind::Stack(k) => k[1].clone(),
                        _ => unreachable!(),
                    })
                    .collect();
                rows.push(row(cells).gap(16.).h(pilune_ui::node::Len::Px(344.)).align(pilune_ui::node::Align::Center));
            }
            let h = 360. * count as f32 + 16.;
            let sheet = col(rows).gap(16.).pad(16., 16., 16., 16.).size(916., h).bg(Color::rgb(0x263747));
            if id == "lyrics" {
                app.open = Some(pilune_core::app::Open {
                    monitor: 0, place: pilune_core::msg::Place::Panel(pilune_core::msg::Page::Lyrics), held: true,
                });
                let cx = Cx::new(&app, 0, &ink);
                let chip = pilune::view::cluster(&cx, pilune::view::Cluster::Widget(id));
                let card = pilune::view::lyrics(&cx, 410., 620.);
                let side = col([chip, card]).gap(24.).pad(16., 32., 16., 16.);
                let sheet = row([sheet, side]).size(1370., h).bg(Color::rgb(0x182438));
                save(&ink, sheet, &format!("{code}-{id}"), 1370., h);
                app.open = None;
            } else {
                save(&ink, sheet, &format!("{code}-{id}"), 916., h);
            }
        }
    }
}

fn find(n: &Node<Action>, matches: &impl Fn(&Action) -> bool) -> Option<Action> {
    n.on.iter().find(|(_, a)| matches(a)).map(|(_, a)| a.clone()).or_else(|| match &n.kind {
        Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) => k.iter().find_map(|n| find(n, matches)),
        _ => None,
    })
}

#[test]
fn controls_work_without_opening_the_card() {
    use pilune_core::msg::{Menu, Msg, Place};
    let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
    lang::set("vi");
    let ink = Ink::new().unwrap();
    let mut app = sample::app(&|s| sample_pic(&ink, s));
    app.saved.timer = None;
    app.open = None;
    let frame = |a: &pilune_core::app::App, id| frames::desktop(&Cx::new(a, 0, &ink), id, Size::Small, [0.; 2]);
    for id in ["timer", "focus"] {
        let f = frame(&app, id);
        let menu = |a: &Action| matches!(a, Action::Open(Place::Menu(Menu::Desktop(_))));
        let start = find(&f.content, &|a| matches!(a, Action::StartTimer(..))).unwrap();
        app.on(app.now, Msg::Do(0, f.enter.unwrap()));
        assert!(find(&frame(&app, id).content, &menu).is_some());
        app.on(app.now, Msg::Do(0, f.leave.unwrap()));
        assert_eq!(app.desktop_hover, None);
        app.on(app.now, Msg::Do(0, start));
        assert!(app.saved.timer.is_some());
        let stop = find(&frame(&app, id).content, &|a| matches!(a, Action::StopTimer)).unwrap();
        app.on(app.now, Msg::Do(0, stop));
        assert!(app.saved.timer.is_none());
    }
    app.saved.desktop.entry("calendar".into()).or_default().face = 1;
    for by in [1, -1] {
        let month = find(
            &frame(&app, "calendar").content,
            &|a| matches!(a,Action::Widget(pilune_core::widget::Do::Time(pilune_core::widget::time::Do::MonthMove(v))) if *v==by),
        )
        .unwrap();
        let before = frame(&app, "calendar").content;
        app.on(app.now, Msg::Do(0, month));
        assert!(before != frame(&app, "calendar").content);
    }
    fn draggable(n: &Node<Action>) -> bool {
        n.drag.is_some()
            || match &n.kind {
                Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) => k.iter().any(draggable),
                _ => false,
            }
    }
    let m = app.media.as_mut().unwrap();
    m.can_seek = true;
    m.length = 60000;
    for size in [Size::Small, Size::Medium, Size::Large] {
        assert!(draggable(&frames::desktop(&Cx::new(&app, 0, &ink), "music", size, [0.; 2]).content));
    }
}

#[test]
fn preset_sheets_and_gallery() {
    use pilune_core::{
        data::{Bitmap, Pic},
        desktop::{Preset, Widget},
        msg::{Menu, Msg},
        settings::{Do, Tab},
    };
    let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
    lang::set("vi");
    let ink = Ink::new().unwrap();
    let mut app = sample::app(&|s| sample_pic(&ink, s));
    for (id, face) in [("clock", 2), ("calendar", 0), ("battery", 1), ("focus", 1)] {
        let mut w = Widget::default();
        w.face = face;
        w.size = Size::Small;
        app.saved.desktop.insert(id.into(), w);
    }
    let wallpaper = |light| {
        let px = (0..160 * 100)
            .flat_map(|i| {
                let a = if light { 184 } else { 16 };
                let n = a + (i % 160 * 28 / 160 + i / 160 * 18 / 100) as u8;
                [n + 16, n + 10, n, 255]
            })
            .collect();
        Pic(std::sync::Arc::new(Bitmap { w: 160, h: 100, px }))
    };
    for code in ["vi", "de", "ja"] {
        lang::set(code);
        let mut rows = vec![];
        let mut busy = vec![];
        let original = app.monitors[0].rect;
        app.monitors[0].rect.w = 716;
        app.monitors[0].rect.h = 188;
        for preset in Preset::ALL {
            app.saved.desktop_look.style = preset.style();
            let mut halves = vec![];
            for light in [Some(true), Some(false), None] {
                let wall = light.map_or_else(|| sample_pic(&ink, "cole-small"), wallpaper);
                app.themes[0].thumb = Some(wall.clone());
                let cx = Cx::new(&app, 0, &ink);
                let tiles = [(12., "clock"), (188., "calendar"), (364., "battery"), (540., "focus")].map(|(x, id)| {
                    let f = frames::desktop(&cx, id, Size::Small, [x, 12.]);
                    let plate = Node::new(Kind::Space).size(164., 164.).radius(f.radius[0]).fill(f.fill);
                    stack([plate, f.content]).size(164., 164.)
                });
                let half = row(tiles).gap(12.).pad(12., 12., 12., 12.).size(716., 188.).fill(pilune_ui::node::Fill::Pic(wall));
                if light.is_some() {
                    halves.push(half);
                } else {
                    busy.push(half);
                }
            }
            rows.push(row(halves));
        }
        save(&ink, col(busy).size(716., 1128.), &format!("{code}-busy"), 716., 1128.);
        save(&ink, col(rows).size(1432., 1128.), &format!("{code}-looks"), 1432., 1128.);
        app.monitors[0].rect = original;
        app.themes[0].thumb = Some(sample_pic(&ink, "cole-small"));
        app.on(app.now, Msg::Do(0, Action::Settings(Do::Open(Tab::Desktop))));
        let cx = Cx::new(&app, 0, &ink);
        let f = frames::settings(&cx, app.settings.as_ref().unwrap());
        for p in Preset::ALL {
            assert!(find(&f.content,&|a|matches!(a,Action::Settings(Do::Desktop(pilune_core::desktop::Do::Set(pilune_core::desktop::Set::Preset(q)))) if *q==p)).is_some());
        }
        save(&ink, f.content.fill(f.fill), &format!("{code}-desktop"), f.rect.w, f.rect.h);
        let menu = pilune::view::cards::menu(&cx, &Menu::Desktop("clock"));
        for preset in Preset::ALL {
            assert!(find(&menu, &|a| matches!(a, Action::Settings(Do::Desktop(pilune_core::desktop::Do::Quick("clock",pilune_core::desktop::Set::Preset(q)))) if *q==preset)).is_some());
        }
        let rect = layout(&ink, &menu, 450., 800.).rect;
        save(&ink, menu, &format!("{code}-menu"), rect.w, rect.h);
    }
}

#[test]
fn photo_fills_its_frame_and_opens_its_settings() {
    use pilune_core::{msg::Msg, widget};
    assert!(widget::find("photo").is_none() && widget::find_tile("photo").is_some());
    let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
    lang::set("vi");
    let ink = Ink::new().unwrap();
    let mut app = sample::app(&|s| sample_pic(&ink, s));
    let wall = sample_pic(&ink, "cole-small");
    app.saved.desktop.entry("photo".into()).or_default();
    let mut rows = vec![];
    for source in [Some(wall), None] {
        app.saved.photo = source.is_some().then(|| pilune_core::photo::Source { path: "sample".into(), folder: false, minutes: 30 });
        app.photo.image = source;
        let cx = Cx::new(&app, 0, &ink);
        let cells = [Size::Small, Size::Medium, Size::Large].map(|size| {
            let f = frames::desktop(&cx, "photo", size, [0.; 2]);
            assert!(f.radius[0] > 0.);
            // Mirror the window clip even when the border wraps the content in a square stack.
            f.content.radius(f.radius[0]).fill(f.fill)
        });
        rows.push(row(cells).gap(16.).align(pilune_ui::node::Align::Center));
    }
    let n = col(rows).gap(16.).pad(16., 16., 16., 16.).size(916., 736.).bg(Color::rgb(0x263747));
    save(&ink, n.clone(), "vi-photo", 916., 736.);
    let action = find(&n, &|a| {
        matches!(a, Action::Settings(pilune_core::settings::Do::Desktop(pilune_core::desktop::Do::Settings("photo"))))
    })
    .unwrap();
    assert!(find(&n, &|a| {
        matches!(a, Action::Settings(pilune_core::settings::Do::Desktop(pilune_core::desktop::Do::PickPhoto(false))))
    }).is_some());
    app.on(app.now, Msg::Do(0, action));
    assert_eq!(app.desktop_edited(), Some("photo"));
}

fn texts(n: &Node<Action>, out: &mut Vec<String>) {
    match &n.kind {
        Kind::Text(s, _) => out.push(s.to_string()),
        Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) => k.iter().for_each(|n| texts(n, out)),
        _ => {}
    }
}

#[test]
fn device_batteries_say_what_the_bar_says() {
    use pilune_core::{data::DeviceKind, widget::machine::{BatteryLevel, DeviceBattery}};
    let _language = LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
    lang::set("vi");
    let ink = Ink::new().unwrap();
    let mut app = sample::app(&|s| sample_pic(&ink, s));
    app.widgets.machine.bt_batteries = Some(vec![]);
    let mouse = |level| DeviceBattery { id: "m".into(), name: "MX".into(), kind: DeviceKind::Mouse, percent: None, level, charging: false };
    for face in 0..2 {
        app.saved.desktop.entry("device_batteries".into()).or_default().face = face;
        for (size, name) in [(Size::Small, "small"), (Size::Medium, "medium"), (Size::Large, "large")] {
            for (devices, words) in [
                (vec![], "Không có thiết bị"),
                (vec![mouse(None)], "MX: đang ngủ"),
                (vec![mouse(Some(BatteryLevel::Medium))], "Vừa"),
            ] {
                app.widgets.machine.receiver_batteries = Some(devices);
                let f = frames::desktop(&Cx::new(&app, 0, &ink), "device_batteries", size, [0.; 2]);
                let mut seen = vec![];
                texts(&f.content, &mut seen);
                assert!(seen.iter().any(|s| s == words), "{words} {face} {name}: {seen:?}");
                save(&ink, f.content.bg(Color::rgb(0x263747)), &format!("batteries-{}-{face}-{name}", words.len()), f.rect.w, f.rect.h);
            }
        }
    }
}
