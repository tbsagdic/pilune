//! Dựng ảnh 9 tiện ích về máy bằng dữ liệu mẫu để soi bằng mắt và kiểm tra khung vẽ.
//!
//! Đặt biến môi trường `PILUNE_OUT` là một thư mục thì ảnh PNG được ghi vào đó.

use pilune::view::{self, Cluster, Cx};
use pilune_core::app::App;
use pilune_core::data::DeviceKind;
use pilune_core::msg::{Action, Card, Event, Msg, Place};
use pilune_core::sample;
use pilune_core::widget::machine::{
    AboutInfo, BatteryDetail, BinInfo, DeviceBattery, Data, DiskActivity, Do, Drive, NetSample, PublicIp, UsageDay,
};
use pilune_core::widget::{self, time::day_number};
use pilune_ui::node::{Kind, Node};
use pilune_ui::{Ink, Laid, layout, paint, sample_pic, save_png};

const GB: u64 = 1 << 30;
const MB: u64 = 1 << 20;
const KB: u64 = 1 << 10;

fn sample_app(ink: &Ink) -> App {
    let mut app = sample::app(&|name| sample_pic(ink, name));

    // 1. Mạng: 30 mẫu 60 giây với đường sóng thực tế.
    for i in 0..30u64 {
        let wave = ((i as f64 * 0.45).sin() * 0.4 + 0.5).clamp(0.05, 1.0);
        let up_wave = ((i as f64 * 0.65 + 1.2).cos() * 0.35 + 0.45).clamp(0.05, 1.0);
        app.on(
            (i + 1) * 2_000,
            Msg::Event(Event::Widget(widget::Data::Machine(Data::Net(NetSample {
                down: (wave * 18.4 * MB as f64) as u64,
                up: (up_wave * 2.6 * MB as f64) as u64,
                rx_total: 38 * GB / 10,
                tx_total: 640 * MB,
                adapter: "Wi-Fi 6E".into(),
                ip: Some("192.168.1.24".into()),
                gateway: Some("192.168.1.1".into()),
                dns: vec!["1.1.1.1".into(), "8.8.8.8".into()],
            })))),
        );
    }

    // 2. Độ trễ: 10 lần gần nhất tới 1.1.1.1.
    for (i, ms) in [22, 26, 24, 31, 25, 40, 29, 23, 25, 24].into_iter().enumerate() {
        app.on(
            (i as u64 + 1) * 20_000,
            Msg::Event(Event::Widget(widget::Data::Machine(Data::Ping(Some(ms))))),
        );
    }

    // 3. Ổ đĩa + hoạt động khi thẻ mở.
    app.on(
        210_000,
        Msg::Event(Event::Widget(widget::Data::Machine(Data::Drives(vec![
            Drive { letter: "C:".into(), label: "Windows".into(), free: 212 * GB, total: 476 * GB, system: true },
            Drive { letter: "D:".into(), label: "Dữ liệu".into(), free: 624 * GB, total: 931 * GB, system: false },
        ])))),
    );
    app.on(211_000, Msg::Do(0, Action::Open(Place::Card(Card::Widget("disks")))));
    app.on(
        212_000,
        Msg::Event(Event::Widget(widget::Data::Machine(Data::DiskActivity(Some(DiskActivity {
            read_bps: 34 * MB / 10,
            write_bps: 12 * MB / 10 + 100 * KB,
            busy: 6.5,
        }))))),
    );

    // 4. Thùng rác.
    app.on(
        213_000,
        Msg::Event(Event::Widget(widget::Data::Machine(Data::Bin(BinInfo { snapshot: Default::default(), items: 23, bytes: 418 * MB })))),
    );

    // 5. Pin máy.
    app.on(
        214_000,
        Msg::Event(Event::Widget(widget::Data::Machine(Data::Battery(BatteryDetail {
            present: true,
            percent: 84,
            charging: false,
            plugged: false,
            remaining_mins: Some(320),
            rate_mw: Some(-6_400),
            capacity_mwh: Some(46_200),
            full_mwh: Some(55_000),
            design_mwh: Some(61_000),
            cycles: Some(142),
        })))),
    );

    // 6. Pin thiết bị: Bluetooth và đầu thu USB.
    app.on(
        215_000,
        Msg::Event(Event::Widget(widget::Data::Machine(Data::BtBatteries(vec![
            DeviceBattery { id: "bt:1".into(), name: "Tai nghe Sony".into(), kind: DeviceKind::Headphones, percent: Some(70), level: None, charging: false },
        ])))),
    );
    app.on(
        215_000,
        Msg::Event(Event::Widget(widget::Data::Machine(Data::ReceiverBatteries(vec![
            DeviceBattery { id: "hid:2".into(), name: "Chuột MX Master".into(), kind: DeviceKind::Mouse, percent: Some(55), level: None, charging: true },
            DeviceBattery { id: "hid:3".into(), name: "Bàn phím cơ".into(), kind: DeviceKind::Keyboard, percent: Some(25), level: None, charging: false },
        ])))),
    );

    // 7. Máy chạy được.
    app.on(
        216_000,
        Msg::Event(Event::Widget(widget::Data::Machine(Data::About(AboutInfo {
            uptime_secs: 3 * 86_400 + 4 * 3_600 + 18 * 60,
            windows_name: "Windows 11 Pro".into(),
            windows_build: "26100".into(),
        })))),
    );

    // 8. Thời gian dùng máy: 7 ngày + 5 app + 24 giờ.
    let today = day_number(app.clock.year, app.clock.month, app.clock.day);
    let mut hours = [0u32; 24];
    for (h, mins) in [(8, 22), (9, 54), (10, 48), (11, 35), (12, 10), (13, 45), (14, 39)] {
        hours[h] = mins * 60;
    }
    let mut usage = Vec::new();
    for (back, total_mins) in [(6, 280), (5, 310), (4, 195), (3, 360), (2, 240), (1, 290)] {
        usage.push(UsageDay {
            day: today - back,
            apps: vec![("Visual Studio Code".into(), total_mins * 60)],
            hours: [0; 24],
        });
    }
    usage.push(UsageDay {
        day: today,
        apps: vec![
            ("Visual Studio Code".into(), 89 * 60),
            ("Microsoft Edge".into(), 64 * 60),
            ("Terminal".into(), 48 * 60),
            ("T3 Code".into(), 32 * 60),
            ("ytm-rs".into(), 20 * 60),
        ],
        hours,
    });
    app.saved.widgets.machine.usage = usage;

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
        if !n.on.is_empty() && n.label.is_some() {
            assert!(l.rect.w >= 28.0 && l.rect.h >= 28.0, "{name}: vùng bấm {:?} nhỏ {:?}", n.label, l.rect);
        }
    });
    laid
}

#[test]
fn render_all_nine_machine_widgets_cleanly() {
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    let ids = ["network", "ping", "disks", "recycle_bin", "battery", "device_batteries", "uptime", "screen_time", "quick_commands"];

    {
        let cx = Cx::new(&app, 0, &ink);
        for id in ids {
            let card = view::card(&cx, &Card::Widget(id));
            let laid = look(&format!("machine-{id}"), &ink, &card);
            assert_eq!(laid.rect.w, 380.0, "{id}");
            let chip = view::cluster(&cx, Cluster::Widget(id));
            let chip_laid = look(&format!("machine-chip-{id}"), &ink, &chip);
            assert!(chip_laid.rect.w > 36.0, "cụm {id} quá hẹp: {}", chip_laid.rect.w);
        }
    }

    // Biến thể: mạng đã bấm "Xem địa chỉ ngoài".
    app.on(
        220_000,
        Msg::Event(Event::Widget(widget::Data::Machine(Data::PublicIp(Ok(PublicIp {
            ip: "203.0.113.7".into(),
            isp: "VNPT".into(),
            city: "Hà Nội, Việt Nam".into(),
        }))))),
    );
    {
        let cx = Cx::new(&app, 0, &ink);
        let laid = look("machine-network-outside", &ink, &view::card(&cx, &Card::Widget("network")));
        assert_eq!(laid.rect.w, 380.0);
    }

    // Biến thể: thùng rác đang chờ xác nhận lần 2.
    app.on(221_000, Msg::Do(0, Action::Open(Place::Card(Card::Widget("recycle_bin")))));
    app.on(221_100, Msg::Do(0, Action::Widget(widget::Do::Machine(Do::EmptyBin))));
    {
        let cx = Cx::new(&app, 0, &ink);
        let laid = look("machine-recycle-bin-confirm", &ink, &view::card(&cx, &Card::Widget("recycle_bin")));
        assert_eq!(laid.rect.w, 380.0);
    }

    // Biến thể: máy không có pin.
    app.on(
        222_000,
        Msg::Event(Event::Widget(widget::Data::Machine(Data::Battery(BatteryDetail {
            present: false,
            ..Default::default()
        })))),
    );
    {
        let cx = Cx::new(&app, 0, &ink);
        let laid = look("machine-battery-missing", &ink, &view::card(&cx, &Card::Widget("battery")));
        assert_eq!(laid.rect.w, 380.0);
    }
}

/// The card in the light and in the dark theme, as the window around it would draw it.
fn both(app: &mut App, ink: &Ink, name: &str, card: &'static str) {
    use pilune_core::look::Brightness;
    let kept = (app.themes[0].clone(), app.config.appearance.brightness);
    for (tag, brightness) in [("light", Brightness::Light), ("dark", Brightness::Dark)] {
        app.config.appearance.brightness = brightness;
        app.themes[0] = kept.0.clone().with(&app.look());
        let mut page = view::card(&Cx::new(app, 0, ink), &Card::Widget(card));
        if tag == "light" { pilune::frames::light_content(&mut page); }
        look(&format!("{name}-{tag}"), ink, &page);
    }
    (app.themes[0], app.config.appearance.brightness) = kept;
}

#[test]
fn speed_test_and_charge_reminder_cards() {
    use pilune_core::widget::machine::speed::{News, Stage};
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    let machine = |what| Msg::Event(Event::Widget(widget::Data::Machine(what)));
    let press = || Msg::Do(0, Action::Widget(widget::Do::Machine(Do::Speed)));
    both(&mut app, &ink, "speed-idle", "network");
    app.on(220_000, press());
    app.on(221_000, machine(Data::Speed(News::Live(Stage::Down, 268_400))));
    both(&mut app, &ink, "speed-running", "network");
    for (at, down) in [(222_000, 212_000), (900_000, 287_300)] {
        app.on(at, machine(Data::Speed(News::Done { ping: 9, down, up: 94_600 })));
        app.on(at, press());
    }
    app.on(900_000, press());
    both(&mut app, &ink, "speed-done", "network");
    app.on(901_000, Msg::Do(0, pilune_core::widget::machine::charge::action(80)));
    both(&mut app, &ink, "charge-reminder", "battery");
}

#[test]
fn daily_limits_card() {
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    let name = "Visual Studio Code".to_string();
    app.on(220_000, Msg::Do(0, Action::Open(Place::Card(Card::Widget("screen_time")))));
    for op in [Do::SetLimit(name.clone(), 120), Do::EditLimit(name)] {
        app.on(220_000, Msg::Do(0, Action::Widget(widget::Do::Machine(op))));
    }
    both(&mut app, &ink, "daily", "screen_time");
}
