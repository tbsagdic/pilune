//! Ảnh kiểm tra và kiểm chứng bố cục cho Đợt 6 Việc 5:
//! - thẻ thời gian dùng máy khi chọn ngày khác
//! - pill mã đăng nhập có chữ hoa
//! - pill đang tải (1 file cắt giữa giữ đuôi, và nhiều file)
//! - pill tải xong
//! - thẻ hạn mức AI có dòng nhịp tuần (còn đủ, hết sớm màu hổ phách, và số lớn nhất vừa bề rộng thẻ).
//!
//! Đặt biến môi trường `PILUNE_OUT` là một thư mục thì ảnh PNG được ghi vào đó để soi bằng mắt.

use pilune::view::{self, Cx};
use pilune_core::app::{App, Pill};
use pilune_core::color::WARN;
use pilune_core::data::{ActiveDownload, DownloadDone, Quota, QuotaKind, QuotaSource, QuotaState, QuotaWindow, Tool};
use pilune_core::msg::{Action, Card, Msg, Place};
use pilune_core::sample::{self, NOW};
use pilune_core::widget::machine::{Do as MachineDo, UsageDay};
use pilune_core::widget::time::day_number;
use pilune_core::widget::{Do as WidgetDo, intern};
use pilune_ui::node::{Gesture, Kind, Node};
use pilune_ui::{Ink, Laid, layout, paint, sample_pic, save_png};

fn walk(n: &Node<Action>, l: &Laid, f: &mut impl FnMut(&Node<Action>, &Laid)) {
    f(n, l);
    if let Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) = &n.kind {
        k.iter().zip(&l.kids).for_each(|(c, l)| walk(c, l, f));
    }
}

fn collect_text(n: &Node<Action>) -> String {
    let mut out = String::new();
    fn rec(n: &Node<Action>, out: &mut String) {
        match &n.kind {
            Kind::Text(s, _) => {
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(s);
            }
            Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) => {
                for c in k {
                    rec(c, out);
                }
            }
            _ => {}
        }
    }
    rec(n, &mut out);
    out
}

fn look(name: &str, ink: &Ink, n: &Node<Action>, max_w: f32, max_h: f32) -> Laid {
    let laid = layout(ink, n, max_w, max_h);
    if let Ok(dir) = std::env::var("PILUNE_OUT") {
        let dir = std::path::Path::new(&dir);
        let _ = std::fs::create_dir_all(dir);
        save_png(&paint(ink, n, &laid, 1.0), &dir.join(format!("{name}.png"))).unwrap();
    }
    walk(n, &laid, &mut |node, l| {
        assert!(
            l.rect.x + l.rect.w <= laid.rect.w + 0.5,
            "{name}: {:?} thò ra ngang {:?} / {}",
            node.label,
            l.rect,
            laid.rect.w
        );
        assert!(
            l.rect.y + l.rect.h <= laid.rect.h + 0.5,
            "{name}: {:?} thò ra dọc {:?} / {}",
            node.label,
            l.rect,
            laid.rect.h
        );
        if !node.on.is_empty() && node.label.is_some() {
            assert!(
                l.rect.w >= 28.0 && l.rect.h >= 28.0,
                "{name}: vùng bấm {:?} nhỏ {:?}",
                node.label,
                l.rect
            );
        }
    });
    laid
}

fn base_app(ink: &Ink) -> App {
    let mut app = sample::app(&|name| sample_pic(ink, name));
    app.waiting = false;
    app
}

#[test]
fn screen_time_card_renders_picked_day_with_clickable_bars() {
    let ink = Ink::new().unwrap();
    let mut app = base_app(&ink);
    let today = day_number(2026, 12, 24);
    let wed = today - 1; // Thứ Tư, 23 tháng 12

    let mut wed_hours = [0u32; 24];
    wed_hours[9] = 2_400;
    wed_hours[10] = 3_600;
    wed_hours[14] = 3_000;
    wed_hours[15] = 3_600;
    wed_hours[20] = 1_800;

    let mut today_hours = [0u32; 24];
    today_hours[11] = 2_700;

    app.saved.widgets.machine.usage = vec![
        UsageDay { day: today - 6, apps: vec![("Visual Studio Code".into(), 9_000)], hours: [0; 24] },
        UsageDay { day: today - 5, apps: vec![("Visual Studio Code".into(), 5_400)], hours: [0; 24] },
        UsageDay { day: today - 4, apps: vec![("Visual Studio Code".into(), 7_200)], hours: [0; 24] },
        UsageDay { day: today - 3, apps: vec![("Visual Studio Code".into(), 12_600)], hours: [0; 24] },
        UsageDay { day: today - 2, apps: vec![("Visual Studio Code".into(), 10_800)], hours: [0; 24] },
        UsageDay {
            day: wed,
            apps: vec![
                ("Visual Studio Code".into(), 7_200),
                ("Microsoft Edge".into(), 4_200),
                ("Terminal".into(), 2_400),
                ("T3 Code".into(), 600),
            ],
            hours: wed_hours,
        },
        UsageDay {
            day: today,
            apps: vec![("Visual Studio Code".into(), 2_700)],
            hours: today_hours,
        },
    ];

    let id = intern("screen_time");
    app.on(1_000, Msg::Do(0, Action::Open(Place::Card(Card::Widget(id)))));
    app.on(2_000, Msg::Do(0, Action::Widget(WidgetDo::Machine(MachineDo::PickUsageDay(wed)))));

    let card = view::card(&Cx::new(&app, 0, &ink), &Card::Widget(id));
    let laid = look("card-screen-time-other-day", &ink, &card, 500.0, 1200.0);
    assert_eq!(laid.rect.w, 380.0);
    let txt = collect_text(&card);
    assert!(txt.contains("Thứ Tư, 23 tháng 12"), "{txt}");
    assert!(txt.contains("4 giờ"), "{txt}");
    assert!(txt.contains("Microsoft Edge"), "{txt}");

    // Trỏ vào cột là đổi ngày, và thẻ cao bằng nhau ở mọi ngày để cột không chạy khỏi chuột.
    for day in [today, wed - 1] {
        let pick = Action::Widget(WidgetDo::Machine(MachineDo::PickUsageDay(day)));
        let mut found = false;
        walk(&card, &laid, &mut |n, _| found |= n.on.contains(&(Gesture::Enter, pick.clone())));
        assert!(found, "trỏ vào cột phải chọn ngày đó");
        app.on(3_000, Msg::Do(0, pick));
        let other = view::card(&Cx::new(&app, 0, &ink), &Card::Widget(id));
        let name = if day == today { "card-screen-time-today" } else { "card-screen-time-empty" };
        assert_eq!(look(name, &ink, &other, 500.0, 1200.0).rect.h, laid.rect.h, "{name}");
    }
}

fn install_test_plugins(a: &mut App) {
    use pilune_core::widget::{Plugin, PluginState, Glyph, time::DavCalendar};
    let plugins = pilune_platform::plugins::LOCAL.iter().map(|&(id, src)| {
        let spec = pilune_core::plugin::Spec::parse(id, src).unwrap();
        let (fields, _) = spec.effective_fields(&Default::default(), &Default::default());
        Plugin {
            id, command: spec.command_display(), name: spec.name, about: spec.about, group: spec.group,
            icon: Some(Glyph::Icon(intern(&spec.icon))), bundled: false, hosts: vec![], steps: spec.steps, fields,
            login: None, help: spec.help, key_page: None, state: PluginState::Off, face: Default::default(),
        }
    }).collect();
    let effects = a.on(1, Msg::Event(pilune_core::msg::Event::Plugins(plugins)));
    assert!(effects.iter().any(|e| matches!(e, pilune_core::msg::Effect::Widgets(ids, _) if ids.contains(&"caldav"))));
    a.widgets.time.caldav = ["Praca", "Dom", "Urodziny"].map(|name| DavCalendar { id: name.into(), name: name.into(), events: vec![], error: None }).into();
    a.config.plugin.entry("caldav".into()).or_default().insert("excluded".into(), "Urodziny".into());
}

#[test]
fn local_plugin_previews() {
    use pilune_core::{look::Brightness, settings::{Settings, Tab}, widget::ics::CalendarEvent};
    let ink = Ink::new().unwrap();
    let mut app = base_app(&ink);
    install_test_plugins(&mut app);
    app.widgets.time.caldav[2].name = "Birthdays".into();
    app.config.pill.steam_downloads = true;
    app.config.pill.cs2 = true;

    let day = day_number(app.clock.year, app.clock.month, app.clock.day);
    for (i, name, title, hour) in [(0, "Studio", "Design review", 10), (1, "Home", "Dinner with friends", 18)] {
        let cal = &mut app.widgets.time.caldav[i];
        cal.name = name.into();
        cal.events.push(CalendarEvent {
            description: Default::default(),
            title: title.into(), source: name.into(), location: String::new(), meeting: None,
            all_day: false, start_day: day, end_day: day, start_unix: day * 86400 + i64::from(hour) * 3600,
            end_unix: day * 86400 + i64::from(hour + 1) * 3600, start_hm: (hour, 0), end_hm: (hour + 1, 0),
        });
    }
    for (name, plugin) in [("caldav-settings", Some("caldav")), ("game-settings", None), ("game-settings-light", None)] {
        app.config.appearance.brightness = if name.ends_with("light") { Brightness::Light } else { Brightness::Dark };
        app.themes[0] = app.themes[0].clone().with(&app.look());
        app.settings = Some(Settings { tab: Tab::Plugins, plugin, window: Some((1040., 820.)), ..Settings::default() });
        let frame = pilune::frames::settings(&Cx::new(&app, 0, &ink), app.settings.as_ref().unwrap());
        let node = frame.content.fill(frame.fill);
        assert!(collect_text(&node).contains(if plugin.is_some() { "Studio" } else { "Steam" }));
        look(name, &ink, &node, 1040., 820.);
    }
    app.settings = None;
    app.config.appearance.brightness = Brightness::Dark;
    app.themes[0] = app.themes[0].clone().with(&app.look());
    let node = view::card(&Cx::new(&app, 0, &ink), &Card::Widget("calendar"));
    assert!(collect_text(&node).contains("Design review"));
    look("caldav-calendar", &ink, &node, 380., 1200.);
    app.pill = Pill::Download(vec![ActiveDownload { name: "Steam · Demo · 37%".into(), bytes: 0, speed: 0 }]);
    look("steam-pill", &ink, &view::pill(&Cx::new(&app, 0, &ink)), 440., 100.);
}

#[test]
fn calendar_switches_persist_in_the_same_plugin_account() {
    use pilune_core::{config::{edit, parse, Value}, msg::Effect, settings::{Do, Settings, Tab}};
    let ink = Ink::new().unwrap();
    let mut a = base_app(&ink);
    install_test_plugins(&mut a);
    let mut src = "[plugin.caldav]\nuser='alex'\nexcluded='Urodziny'\n".to_string();
    for (tab, plugin, expected) in [(Tab::Calendar, None, "Urodziny Praca"), (Tab::Plugins, Some("caldav"), "Urodziny")] {
        let s = Settings { tab, plugin, ..Settings::default() };
        let node = pilune::frames::settings(&Cx::new(&a, 0, &ink), &s).content;
        let mut click = None;
        walk(&node, &layout(&ink, &node, 1500., 1300.), &mut |n, _| {
            for (_, action) in &n.on {
                if matches!(action, Action::Settings(Do::Put(section, key, Value::Text(value)))
                    if section == "plugin.caldav" && key == "excluded" && value == expected) {
                    click = Some(action.clone());
                }
            }
        });
        let effects = a.on(10, Msg::Do(0, click.expect("calendar switch")));
        let change = effects.iter().find_map(|e| if let Effect::EditConfig(op) = e { Some(op) } else { None }).unwrap();
        src = edit(&src, change).unwrap();
        a.config = parse(&src).unwrap();
        assert_eq!(a.config.plugin["caldav"]["user"], "alex");
        assert_eq!(a.config.plugin["caldav"]["excluded"], expected);
        assert!(a.selected_calendars().any(|c| c.name == "Dom"));
    }
}

#[test]
fn local_integrations_are_configurable_without_extra_tiles() {
    use pilune_core::settings::{Settings, Tab};
    let ink = Ink::new().unwrap();
    let mut a = base_app(&ink);
    install_test_plugins(&mut a);
    assert_eq!(a.widgets.integrations.len(), 5);
    assert_eq!(a.widgets.plugins[0].id, "caldav");
    let render = |tab, plugin| {
        let s = Settings { tab, plugin, ..Settings::default() };
        collect_text(&pilune::frames::settings(&Cx::new(&a, 0, &ink), &s).content)
    };
    for p in &a.widgets.integrations {
        assert!(render(Tab::Plugins, Some(p.id)).contains(&p.name));
        assert_eq!(p.id == "rustcord", matches!(&p.icon, Some(pilune_core::widget::Glyph::Icon(i)) if i.starts_with("f-")), "{} has its own logo", p.id);
    }
    // RustCord has no bundled logo: the installed app lends its own.
    let logo = sample_pic(&ink, "k-globe");
    let list = |a: &App| {
        let node = pilune::frames::settings(&Cx::new(a, 0, &ink), &Settings { tab: Tab::Plugins, ..Settings::default() }).content;
        let mut found = false;
        walk(&node, &layout(&ink, &node, 1500., 1300.), &mut |n, _| found |= matches!(&n.kind, Kind::Pic(p) if *p == logo));
        found
    };
    assert!(!list(&a));
    a.apps[0].name = "RustCord".into();
    a.apps[0].icon = Some(logo.clone());
    assert!(list(&a));
    a.on(2, Msg::Event(pilune_core::msg::Event::Plugins(vec![])));
    assert!(a.widgets.integrations.is_empty());
}

#[test]
fn game_alerts_use_the_matching_taskbar_icon() {
    use pilune_core::games::{Alert, Game};
    let ink = Ink::new().unwrap();
    let mut app = base_app(&ink);
    let mut entries = app.apps.iter_mut().filter(|e| !e.windows.is_empty());
    let cs = entries.next().unwrap();
    cs.name = "Counter-Strike 2".into();
    let cs_icon = cs.icon.clone().unwrap();
    let league = entries.next().unwrap();
    league.windows[0].title = "League of Legends (TM) Client".into();
    let league_icon = league.icon.clone().unwrap();
    assert_ne!(cs_icon, league_icon);
    for (game, expected) in [(Game::League, league_icon), (Game::Cs2, cs_icon)] {
        app.pill = Pill::Game(game, Alert::Win);
        let node = view::pill(&Cx::new(&app, 0, &ink));
        let mut found = false;
        walk(&node, &layout(&ink, &node, 500., 100.), &mut |n, _| {
            if let Kind::Pic(p) = &n.kind { found |= *p == expected; }
        });
        assert!(found, "{game:?}");
    }
}

#[test]
fn match_alerts_show_in_fullscreen_and_share_the_score_with_the_taskbar() {
    use pilune_core::{games::{Alert, Game}, msg::Event};
    let ink = Ink::new().unwrap();
    let mut a = base_app(&ink);
    a.config.pill.league = true;
    a.config.pill.cs2 = true;
    let app = a.apps.iter_mut().find(|e| !e.windows.is_empty()).unwrap();
    app.name = "Counter-Strike 2".into();
    app.icon = None;
    for (game, alert, line) in [
        (Game::League, Alert::Respawn(3), "3 s · 10–9  2/1/5"),
        (Game::Cs2, Alert::Planted, "•CT 10–9 T · C4"),
        (Game::Cs2, Alert::Win, "•CT 13–9 T"),
        (Game::League, Alert::Loss, "10–11  2/1/5"),
    ] {
        a.on(100, Msg::Event(Event::Game(game, Some(line.into()), Some(alert))));
        assert_eq!(a.pill, Pill::Game(game,alert));
        assert!(a.fullscreen_feedback());
        let n = view::pill(&Cx::new(&a, 0, &ink));
        assert!(collect_text(&n).contains(&alert.text()));
        look(&format!("game-{alert:?}"), &ink, &n, 500., 100.);
        if game == Game::Cs2 {
            let bar = view::cluster(&Cx::new(&a, 0, &ink), view::Cluster::Apps);
            let text = collect_text(&bar);
            assert!(text.contains(if alert == Alert::Win { "13–9" } else { "10–9" }), "{text}");
            look(&format!("bar-{alert:?}"), &ink, &bar, 1920., 120.);
        }
    }
    for n in (0..=3).rev() {
        a.on(200, Msg::Event(Event::Game(Game::League, Some("21–16".into()), Some(Alert::Respawn(n)))));
        if n == 0 { assert!(!matches!(a.pill, Pill::Game(_, Alert::Respawn(_)))); }
        else { assert_eq!(a.pill, Pill::Game(Game::League, Alert::Respawn(n))); }
    }
    a.config.pill.league = false;
    a.on(200, Msg::Event(Event::Game(Game::League,Some("old".into()),Some(Alert::Win))));
    assert!(a.game_scores[Game::League as usize].is_none());
}

#[test]
fn pill_alphanumeric_code_and_downloads_render_cleanly() {
    let ink = Ink::new().unwrap();

    // 1. Pill mã đăng nhập có chữ hoa.
    let mut app_code = base_app(&ink);
    app_code.pill = Pill::Code { app: "GitHub".into(), code: "7KQ2XM".into(), ends: 45_000 };
    let p_code = view::pill(&Cx::new(&app_code, 0, &ink));
    let l_code = look("pill-code-text", &ink, &p_code, 440.0, 100.0);
    assert!(l_code.rect.w <= 440.0 && l_code.rect.h == 34.0);
    let code_txt = collect_text(&p_code);
    assert!(code_txt.contains("7KQ 2XM"), "{code_txt}");

    // 2. Pill đang tải 1 file (tên dài, cắt giữa giữ đuôi).
    let mut expanded = base_app(&ink);
    expanded.config.pill.download_notices = true;
    expanded.on(1, Msg::Event(pilune_core::msg::Event::GameDownloads(vec![
        ActiveDownload { name: "Steam · Demo · 37%".into(), bytes: 0, speed: 0 }
    ])));
    expanded.downloads.push(ActiveDownload { name: "demo.zip".into(), bytes: 8192, speed: 800 });
    let home = |a: &App| collect_text(&view::panel(&Cx::new(a, 0, &ink), pilune_core::msg::Page::Home));
    let shown = home(&expanded);
    assert!(shown.contains("Steam") && shown.contains("37%") && shown.contains("demo.zip"), "{shown}");
    expanded.config.pill.download_notices = false;
    assert!(!home(&expanded).contains("demo.zip"));

    let mut app_dl = base_app(&ink);
    app_dl.pill = Pill::Download(vec![ActiveDownload {
        name: "ubuntu-24.04.1-desktop-amd64-release-final.iso".into(),
        bytes: 420 * 1_048_576,
        speed: 12_500_000,
    }]);
    let p_dl = view::pill(&Cx::new(&app_dl, 0, &ink));
    let l_dl = look("pill-downloading", &ink, &p_dl, 440.0, 100.0);
    assert!(l_dl.rect.w <= 440.0 && l_dl.rect.h == 34.0);
    let dl_txt = collect_text(&p_dl);
    assert!(dl_txt.contains(".iso") && dl_txt.contains("420 MB") && dl_txt.contains("MB/s"), "{dl_txt}");

    // 3. Pill đang tải nhiều file ("3 file" và tổng tốc độ).
    let mut app_multi = base_app(&ink);
    app_multi.pill = Pill::Download(vec![
        ActiveDownload { name: "a.zip".into(), bytes: 10_000_000, speed: 5_000_000 },
        ActiveDownload { name: "b.zip".into(), bytes: 20_000_000, speed: 7_500_000 },
        ActiveDownload { name: "c.zip".into(), bytes: 30_000_000, speed: 6_000_000 },
    ]);
    let p_multi = view::pill(&Cx::new(&app_multi, 0, &ink));
    let l_multi = look("pill-downloading-many", &ink, &p_multi, 440.0, 100.0);
    assert!(l_multi.rect.w <= 440.0 && l_multi.rect.h == 34.0);
    let multi_txt = collect_text(&p_multi);
    assert!(multi_txt.contains("3 file") && multi_txt.contains("MB/s"), "{multi_txt}");

    // 4. Pill tải xong.
    let mut app_done = base_app(&ink);
    app_done.pill = Pill::DownloadDone(DownloadDone {
        name: "ubuntu-24.04.1-desktop-amd64.iso".into(),
        path: r"C:\Users\demo\Downloads\ubuntu-24.04.1-desktop-amd64.iso".into(),
    });
    let p_done = view::pill(&Cx::new(&app_done, 0, &ink));
    let l_done = look("pill-downloaded", &ink, &p_done, 440.0, 100.0);
    assert!(l_done.rect.w <= 440.0 && l_done.rect.h == 34.0);
    let tree = pilune_ui::hit::build(&p_done, &l_done, (0., 0.), &Default::default());
    for action in [Action::RevealDownload, Action::DismissDownload] {
        let target = tree.targets.iter().find(|t| t.on.contains(&(Gesture::Click, action.clone()))).unwrap();
        let r = target.rect;
        assert_eq!(pilune_ui::hit::at(&tree, r.x + r.w * 0.5, r.y + r.h * 0.5).unwrap().id, target.id);
    }
    let done_txt = collect_text(&p_done);
    assert!(done_txt.contains("Đã tải xong") && done_txt.contains(".iso"), "{done_txt}");
}

#[test]
fn a_recording_shows_its_time_and_can_be_paused_stopped_and_dragged() {
    use pilune_core::record::{Do, Extras, Plan, State};

    let ink = Ink::new().unwrap();
    let plan = Plan { monitor: 0, area: pilune_core::data::Rect { x: 0, y: 0, w: 800, h: 600 }, extras: Extras::default() };
    let now = 4_000_000;
    let on = |paused| State::On { since: Some(now - 3_725_000), paused, lost: 0 };
    let all = [
        ("record-countdown", State::Soon { at: now + 2_400, plan }, "3", vec![Do::Stop]),
        ("record-running", State::On { since: Some(now - 65_000), paused: None, lost: 0 }, "1 : 0 5", vec![Do::Pause, Do::Stop]),
        ("record-long", on(None), "1 : 0 2 : 0 5", vec![Do::Pause, Do::Stop]),
        ("record-paused", on(Some(now)), "1 : 0 2 : 0 5", vec![Do::Pause, Do::Stop]),
    ];
    let mut app = base_app(&ink);
    app.now = now;
    app.pill = Pill::Recording;
    for (name, state, time, actions) in all {
        app.record = state;
        let pill = view::pill(&Cx::new(&app, 0, &ink));
        let laid = look(name, &ink, &pill, 440.0, 100.0);
        assert!(collect_text(&pill).contains(time), "{name}: {}", collect_text(&pill));
        let tree = pilune_ui::hit::build(&pill, &laid, (0., 0.), &Default::default());
        for action in actions {
            let target = tree.targets.iter().find(|t| t.on.contains(&(Gesture::Click, Action::Record(action)))).unwrap();
            let r = target.rect;
            assert_eq!(pilune_ui::hit::at(&tree, r.x + r.w * 0.5, r.y + r.h * 0.5).unwrap().id, target.id, "{name}");
        }
    }
    app.pill = Pill::Recorded(DownloadDone { name: "pilune-2027-01-02-183055.mp4".into(), path: r"C:\Videos\Pilune\pilune-2027-01-02-183055.mp4".into() });
    let pill = view::pill(&Cx::new(&app, 0, &ink));
    look("record-saved", &ink, &pill, 440.0, 100.0);
    assert!(collect_text(&pill).contains(".mp4"));
}

#[test]
fn quota_card_shows_weekly_pace_amber_early_runout_and_fits_max_numbers() {
    let ink = Ink::new().unwrap();
    let mut app = base_app(&ink);
    const DAY: i64 = 86_400;
    const HOUR: i64 = 3_600;

    // Claude: còn 76% trong đúng 4 ngày -> còn khoảng 19% mỗi ngày tới lúc đó.
    // Codex: đã dùng 60% trong 1 ngày 18 giờ (42h) -> còn 40% => hết sau 28h = 1 ngày 4 giờ nếu giữ nhịp này (màu hổ phách).
    // Antigravity: thử số lớn nhất: còn 100% trong 1 ngày (-> 100% mỗi ngày) và dự báo 6 ngày 23 giờ.
    app.quotas = vec![
        Quota {
            tool: Tool::Claude,
            account: String::new(),
            plan: Some("Max".into()),
            windows: vec![
                QuotaWindow { kind: QuotaKind::Week, used: 24, resets_at: Some(NOW + 4 * DAY) },
                QuotaWindow { kind: QuotaKind::FiveHours, used: 62, resets_at: Some(NOW + 4_200) },
            ],
            source: QuotaSource::Tool,
            state: QuotaState::Ok,
            read_at: NOW - 180,
        },
        Quota {
            tool: Tool::Codex,
            account: String::new(),
            plan: Some("Plus".into()),
            windows: vec![
                QuotaWindow { kind: QuotaKind::Week, used: 60, resets_at: Some(NOW + 7 * DAY - 42 * HOUR) },
                QuotaWindow { kind: QuotaKind::FiveHours, used: 31, resets_at: Some(NOW + 11_100) },
            ],
            source: QuotaSource::Tool,
            state: QuotaState::Ok,
            read_at: NOW - 180,
        },
        Quota {
            tool: Tool::Antigravity,
            account: String::new(),
            plan: Some("Pro".into()),
            windows: vec![QuotaWindow { kind: QuotaKind::Week, used: 0, resets_at: Some(NOW + DAY) }],
            source: QuotaSource::Tool,
            state: QuotaState::Ok,
            read_at: NOW - 180,
        },
    ];

    let card = view::card(&Cx::new(&app, 0, &ink), &Card::Quota);
    let laid = look("card-quota-pace", &ink, &card, 500.0, 1200.0);
    assert_eq!(laid.rect.w, 380.0);
    let txt = collect_text(&card);
    assert!(txt.contains("còn khoảng 19% mỗi ngày tới lúc đó"), "{txt}");
    assert!(txt.contains("hết sau 1 ngày 4 giờ nếu giữ nhịp này"), "{txt}");
    assert!(txt.contains("còn khoảng 100% mỗi ngày tới lúc đó"), "{txt}");
    // Khoảng 5 giờ giữ nguyên câu hiện có.
    assert!(txt.contains("làm mới sau 3 giờ 5 phút"), "{txt}");

    // Dòng hết sớm phải dùng màu hổ phách (WARN) và không bị tràn bề rộng thẻ (350 px bên trong).
    let mut found_amber = false;
    walk(&card, &laid, &mut |n, l| {
        if let Kind::Text(s, st) = &n.kind
            && s.contains("nếu giữ nhịp này")
        {
            assert_eq!(n.color, Some(WARN), "dòng hết sớm phải màu hổ phách");
            let natural = layout(&ink, &Node::<Action>::new(Kind::Text(s.clone(), *st)), f32::INFINITY, 40.0).rect.w;
            assert!(natural <= 347.0, "dòng '{s}' rộng {natural} vượt bề rộng thẻ");
            assert!(l.rect.w <= 350.0);
            found_amber = true;
        }
    });
    assert!(found_amber, "không tìm thấy dòng dự báo hết sớm màu hổ phách");

    // Thử với số lớn nhất cho trường hợp hết sớm (23 giờ 59 phút / 6 ngày 23 giờ) không tràn bề rộng thẻ.
    app.quotas[1].windows[0] = QuotaWindow {
        kind: QuotaKind::Week,
        used: 71,
        resets_at: Some(NOW + 7 * DAY - 58 * HOUR - 40 * 60),
    };
    let card_max = view::card(&Cx::new(&app, 0, &ink), &Card::Quota);
    let laid_max = look("card-quota-pace-large", &ink, &card_max, 500.0, 1200.0);
    assert_eq!(laid_max.rect.w, 380.0);
    walk(&card_max, &laid_max, &mut |n, _| {
        if let Kind::Text(s, st) = &n.kind
            && (s.contains("nếu giữ nhịp này") || s.contains("mỗi ngày tới lúc đó"))
        {
            let natural = layout(&ink, &Node::<Action>::new(Kind::Text(s.clone(), *st)), f32::INFINITY, 40.0).rect.w;
            assert!(natural <= 347.0, "dòng '{s}' rộng {natural} vượt bề rộng thẻ");
        }
    });
}
