//! Dựng ảnh mọi tiện ích nhóm ngày giờ, lịch và pill nhắc lịch để soi bằng mắt và kiểm tra số đo.
//!
//! Đặt biến môi trường `PILUNE_OUT` là một thư mục thì ảnh PNG được ghi vào đó.

use pilune::view::{self, Cluster, Cx};
use pilune_core::app::{App, Pill};
use pilune_core::config::Shape;
use pilune_core::data::Clock;
use pilune_core::msg::{Action, Card, Event, Msg};
use pilune_core::sample;
use pilune_core::widget::ics::CalendarEvent;
use pilune_core::widget::time::{self, day_number};
use pilune_core::widget::{Data, Do, intern};
use pilune_ui::node::{Kind, Node};
use pilune_ui::{Ink, Laid, layout, paint, sample_pic, save_png};

/// 14:05, thứ 6, 25/12/2026 (17/11 âm), giờ Việt Nam.
const NOW: i64 = 1_798_182_300;

fn base_app(ink: &Ink) -> App {
    let mut app = sample::app(&|name| sample_pic(ink, name));
    app.on(
        0,
        Msg::Event(Event::Clock(Clock {
            unix: NOW,
            year: 2026,
            month: 12,
            day: 25,
            weekday: 4,
            hour: 14,
            minute: 5,
        })),
    );
    app
}

fn populated_app(ink: &Ink) -> App {
    let mut app = base_app(ink);
    app.config.calendar.sources = vec!["Công việc".into(), "Cá nhân".into()];
    app.config.world_clock.places = vec!["San Francisco".into(), "London".into(), "Tokyo".into(), "New York".into()];

    let today = day_number(2026, 12, 25);
    let events = vec![
        CalendarEvent {
            description: Default::default(),
            title: "Standup sáng".into(),
            source: "Công việc".into(),
            meeting: None,
            location: "Zoom".into(),
            all_day: false,
            start_day: today,
            end_day: today,
            start_unix: NOW - 4 * 3_600 - 35 * 60, // 09:30
            end_unix: NOW - 4 * 3_600 - 20 * 60,   // 09:45
            start_hm: (9, 30),
            end_hm: (9, 45),
        },
        CalendarEvent {
            description: "Agenda\nPlan for next week".into(),
            title: "Họp nhóm".into(),
            source: "Công việc".into(),
            meeting: Some("https://meet.google.com/demo".into()),
            location: "Phòng 3A".into(),
            all_day: false,
            start_day: today,
            end_day: today,
            start_unix: NOW + 12 * 60, // 14:17
            end_unix: NOW + 72 * 60,   // 15:17
            start_hm: (14, 17),
            end_hm: (15, 17),
        },
        CalendarEvent {
            description: Default::default(),
            title: "Review thiết kế".into(),
            source: "Công việc".into(),
            meeting: None,
            location: "Google Meet".into(),
            all_day: false,
            start_day: today,
            end_day: today,
            start_unix: NOW + 115 * 60, // 16:00
            end_unix: NOW + 175 * 60,   // 17:00
            start_hm: (16, 0),
            end_hm: (17, 0),
        },
        CalendarEvent {
            description: Default::default(),
            title: "Đi khám răng".into(),
            source: "Cá nhân".into(),
            meeting: None,
            location: String::new(),
            all_day: false,
            start_day: today + 2,
            end_day: today + 2,
            start_unix: NOW + 2 * 86_400,
            end_unix: NOW + 2 * 86_400 + 3_600,
            start_hm: (10, 0),
            end_hm: (11, 0),
        },
    ];
    app.on(10, Msg::Event(Event::Widget(Data::Time(time::Data::Calendar { events, failed: false }))));

    // Giờ thế giới: Hà Nội +420, SF -480, London 0, Tokyo +540, New York -300.
    app.on(
        20,
        Msg::Event(Event::Widget(Data::Time(time::Data::ZoneOffsets {
            local: 420,
            cities: vec![
                ("San Francisco".into(), -480),
                ("London".into(), 0),
                ("Tokyo".into(), 540),
                ("New York".into(), -300),
            ],
        }))),
    );
    app.on(25, Msg::Do(0, Action::Widget(Do::Time(time::Do::PickCity(1)))));

    // Nghỉ mắt: chu kỳ 50 phút, bắt đầu lúc t=1_000, tới t=961_000 đã qua 16 phút (còn 34 phút).
    app.config.bar.right.push("breaks".into());
    app.on(1_000, Msg::Do(0, Action::Widget(Do::Time(time::Do::BreakEvery(50)))));

    // Bấm giờ đang chạy 12:37,6 với 3 vòng (bắt đầu lúc t=203_400, hiện tại t=961_000).
    let start_sw = 961_000 - 757_600;
    app.on(start_sw, Msg::Do(0, Action::Widget(Do::Time(time::Do::StopwatchStart))));
    app.on(start_sw + 251_600, Msg::Do(0, Action::Widget(Do::Time(time::Do::StopwatchLap))));
    app.on(start_sw + 498_100, Msg::Do(0, Action::Widget(Do::Time(time::Do::StopwatchLap))));
    app.on(start_sw + 612_400, Msg::Do(0, Action::Widget(Do::Time(time::Do::StopwatchLap))));

    // Đếm ngược: 3 mốc (có cả âm lịch và dương lịch).
    app.on(961_000, Msg::Do(0, Action::Widget(Do::Time(time::Do::CountdownAdd("Tết 1/1 âm".into())))));
    app.on(961_000, Msg::Do(0, Action::Widget(Do::Time(time::Do::CountdownAdd("Bảo vệ đồ án 15/6".into())))));
    app.on(961_000, Msg::Do(0, Action::Widget(Do::Time(time::Do::CountdownAdd("Nghỉ lễ 30/4".into())))));

    // Đặt đồng hồ ở đúng 14:05 tại mốc t=961_000 để lịch và pill khớp 12 phút nữa.
    app.on(
        961_000,
        Msg::Event(Event::Clock(Clock {
            unix: NOW,
            year: 2026,
            month: 12,
            day: 25,
            weekday: 4,
            hour: 14,
            minute: 5,
        })),
    );
    app
}

fn walk(n: &Node<Action>, l: &Laid, f: &mut impl FnMut(&Node<Action>, &Laid)) {
    f(n, l);
    if let Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) = &n.kind {
        k.iter().zip(&l.kids).for_each(|(c, l)| walk(c, l, f));
    }
}

fn look(name: &str, ink: &Ink, n: &Node<Action>) -> Laid {
    let laid = layout(ink, n, 1200.0, 3000.0);
    if let Ok(dir) = std::env::var("PILUNE_OUT") {
        let dir = std::path::Path::new(&dir);
        let _ = std::fs::create_dir_all(dir);
        save_png(&paint(ink, n, &laid, 1.0), &dir.join(format!("{name}.png"))).unwrap();
    }
    walk(n, &laid, &mut |n, l| {
        assert!(l.rect.x + l.rect.w <= laid.rect.w + 0.5, "{name}: {:?} thò ra ngoài {:?}", n.label, l.rect);
        if n.press < 1. { assert!(n.hover.is_some(), "{name}: {:?}", n.label); }
        if !n.on.is_empty() && n.label.is_some() {
            assert!(l.rect.w >= 28.0 && l.rect.h >= 28.0, "{name}: vùng bấm {:?} nhỏ {:?}", n.label, l.rect);
        }
    });
    laid
}

#[test]
fn privacy_and_history(){
    let ink=Ink::new().unwrap();
    let mut app=base_app(&ink);
    app.snap_history.push(pilune_core::snap::HistoryItem{path:"demo.png".into(),name:"Bài thuyết trình.png".into(),w:1920,h:1080,at:NOW-60,thumb:None});
    let cx=Cx::new(&app,0,&ink);
    look("history",&ink,&view::card(&cx,&Card::Widget(intern("screenshot"))));
    use pilune_core::settings::{Do,Tab};
    app.on(1,Msg::Do(0,Action::Settings(Do::Open(Tab::Privacy))));
    app.on(2,Msg::Do(0,Action::Settings(Do::Reset(Some(false)))));
    let cx=Cx::new(&app,0,&ink);
    let mut settings=view::settings::settings(&cx,app.settings.as_ref().unwrap());
    fn show_bottom(node:&mut Node<Action>){
        if let Kind::Col(kids)|Kind::Row(kids)|Kind::Stack(kids)=&mut node.kind{
            if node.scroll && kids.len()>3 {
                let start=kids.len().saturating_sub(4);
                kids.drain(..start);
            }else{for child in kids{show_bottom(child);}}
        }
    }
    show_bottom(&mut settings);
    let laid=layout(&ink,&settings,1200.,1000.);
    if let Ok(dir)=std::env::var("PILUNE_OUT"){
        save_png(&paint(&ink,&settings,&laid,1.),&std::path::Path::new(&dir).join("privacy.png")).unwrap();
    }
}

#[test]
fn time_and_calendar_widgets_draw_cleanly() {
    let ink = Ink::new().unwrap();

    // Lịch chưa nối nguồn nào: hiện nút mở Cài đặt và cụm "25/12 · 17/11 âm".
    let empty = base_app(&ink);
    let cx_empty = Cx::new(&empty, 0, &ink);
    let laid_empty = look("card-calendar-empty", &ink, &view::card(&cx_empty, &Card::Widget(intern("calendar"))));
    assert_eq!(laid_empty.rect.w, 380.0);
    look("chip-calendar-empty", &ink, &view::cluster(&cx_empty, Cluster::Widget(intern("calendar"))));

    // Đủ dữ liệu mẫu cho cả 6 tiện ích + pill nhắc lịch.
    let mut app = populated_app(&ink);
    let cx = Cx::new(&app, 0, &ink);
    look("resize",&ink,&view::panel(&cx,pilune_core::msg::Page::Image));
    for id in ["calendar", "world_clock", "stopwatch", "countdown", "breaks", "moon"] {
        let card = view::card(&cx, &Card::Widget(intern(id)));
        let laid = look(&format!("card-{id}"), &ink, &card);
        assert_eq!(laid.rect.w, 380.0, "{id}");
        let chip = view::cluster(&cx, Cluster::Widget(intern(id)));
        let chip_laid = look(&format!("chip-{id}"), &ink, &chip);
        assert!(chip_laid.rect.w > 40.0, "cụm {id} quá hẹp: {}", chip_laid.rect.w);
    }

    // Pill nhắc lịch (dáng nổi và dáng notch).
    assert!(matches!(app.pill, Pill::Calendar(_)), "pill phải hiện nhắc lịch: {:?}", app.pill);
    let p_float = look("pill-calendar-floating", &ink, &view::pill(&cx));
    assert!(p_float.rect.w <= 440.0, "pill nổi vượt 440 px: {}", p_float.rect.w);

    app.config.pill.shape = Shape::Notch;
    let cx_notch = Cx::new(&app, 0, &ink);
    let p_notch = look("pill-calendar-notch", &ink, &view::pill(&cx_notch));
    assert!(p_notch.rect.w <= 440.0, "pill notch vượt 440 px: {}", p_notch.rect.w);

    // Tên sự kiện rất dài vẫn giữ được phần "12 phút nữa" trong giới hạn 440 px.
    app.config.pill.shape = Shape::Floating;
    app.pill = Pill::Calendar(pilune_core::app::CalendarPill {
        details: None,
        title: "Họp tổng kết dự án quý 4 với toàn bộ nhóm sản phẩm và thiết kế".into(),
        starts_at: NOW + 12 * 60,
    });
    let cx_long = Cx::new(&app, 0, &ink);
    let p_long = look("pill-calendar-long", &ink, &view::pill(&cx_long));
    assert!(p_long.rect.w <= 440.0, "pill dài vượt 440 px: {}", p_long.rect.w);
}

#[test]
fn calendar_and_reminder_toggle_details_without_stealing_join() {
    use pilune_core::msg::{Page, Place};
    use pilune_ui::{hit, node::Gesture};
    let ink = Ink::new().unwrap();
    let mut app = populated_app(&ink);
    app.config.pill.tiles = vec!["calendar".into()];
    let Pill::Calendar(ev) = &app.pill else { panic!() };
    let key = ev.details.unwrap();
    let toggle = |reminder| Action::EventDetails { key, reminder };
    let join = Action::Url("https://meet.google.com/demo".into());
    let check = |node: Node<Action>, action: Action, expanded| {
        let laid = layout(&ink, &node, 1200., 1800.);
        let mut desc = 0;
        walk(&node, &laid, &mut |node, _| {
            if matches!(&node.kind, Kind::Text(s, _) if s.contains("Plan for next week")) {
                desc += 1;
            }
        });
        assert_eq!(desc, usize::from(expanded));
        let tree = hit::build(&node, &laid, (0., 0.), &Default::default());
        for expected in [action, join.clone()] {
            let r = tree.targets.iter().find(|t| t.gesture(Gesture::Click) == Some(&expected)).unwrap().rect;
            let target = hit::at(&tree, r.x + r.w / 2., r.y + r.h / 2.).unwrap();
            assert_eq!(target.gesture(Gesture::Click), Some(&expected));
        }
    };
    let home = |a: &App| view::panel(&Cx::new(a, 0, &ink), Page::Home);
    check(view::pill(&Cx::new(&app, 0, &ink)), Action::PillClick, false);
    app.on(961_001, Msg::Do(0, Action::PillClick));
    assert!(matches!(app.open.as_ref().map(|o| &o.place), Some(Place::Panel(Page::Home))));
    check(home(&app), toggle(true), true);
    app.on(961_002, Msg::Do(0, toggle(true)));
    check(home(&app), toggle(true), false);
    app.on(961_003, Msg::Do(0, toggle(false)));
    check(home(&app), toggle(false), true);
    let card = Card::Widget(intern("calendar"));
    app.on(961_004, Msg::Do(0, Action::Open(Place::Card(card.clone()))));
    check(view::card(&Cx::new(&app, 0, &ink), &card), toggle(false), false);
    app.on(961_005, Msg::Do(0, toggle(false)));
    let expanded = view::card(&Cx::new(&app, 0, &ink), &card);
    look("card-calendar-details", &ink, &expanded);
    check(expanded, toggle(false), true);
    app.on(961_006, Msg::Do(0, Action::Widget(Do::Time(time::Do::PickDay(2026, 12, 27)))));
    let n = view::card(&Cx::new(&app, 0, &ink), &card);
    let laid = layout(&ink, &n, 1200., 1800.);
    walk(&n, &laid, &mut |n, _| assert!(!n.on.iter().any(|(_, a)| matches!(a, Action::EventDetails { .. }))));
}

#[test]
fn long_caldav_reminders_scroll_with_the_title_at_the_bar() {
    use pilune_core::{config::Edge, data::{MonitorInfo, Rect}, msg::Page};
    use pilune_ui::{hit, node::{Gesture, Key}};
    let ink = Ink::new().unwrap();
    let mut app = base_app(&ink);
    app.monitors = vec![MonitorInfo { rect: Rect { x: 0, y: 0, w: 1280, h: 430 }, scale: 1., hz: 60 }];
    let today = day_number(2026, 12, 25);
    let meeting = CalendarEvent {
        title: "Meet".into(), source: "Office".into(), location: String::new(),
        description: "A long agenda\n".repeat(50).into(), meeting: Some("https://meet.google.com/demo".into()),
        start_day: today, end_day: today, all_day: false, start_unix: NOW + 600, end_unix: NOW + 2400,
        start_hm: (14, 15), end_hm: (14, 45),
    };
    let key = meeting.detail_key().unwrap();
    let toggle = Action::EventDetails { key, reminder: true };
    app.on(1, Msg::Event(Event::Widget(Data::Time(time::Data::CalDav(vec![time::DavCalendar {
        id: "work".into(), name: "Office".into(), error: None, events: vec![meeting],
    }])))));
    app.on(2, Msg::Do(0, toggle.clone()));
    for edge in [Edge::Top, Edge::Bottom] {
        app.config.bar.position = edge;
        let n = view::panel(&Cx::new(&app, 0, &ink), Page::Home);
        let l = layout(&ink, &n, 1200., 1800.);
        assert!(l.rect.h <= 374.1);
        let tree = hit::build(&n, &l, (0., 0.), &Default::default());
        let title = tree.targets.iter().find(|t| t.gesture(Gesture::Click) == Some(&toggle)).unwrap().rect;
        let scroll = tree.targets.iter().find(|t| t.scroll_key == Some(Key::at("reminder-details", key))).unwrap();
        let r = scroll.rect;
        assert!(scroll.scroll_max > 400.);
        assert_eq!(hit::at_wheel(&tree, r.x + 45., r.y + 20.).unwrap().scroll_key, scroll.scroll_key);
        let gap = if edge == Edge::Top { title.y } else { l.rect.h - title.y - title.h };
        assert!(gap.abs() < 0.1, "{edge:?} gap {gap}");
    }
}
