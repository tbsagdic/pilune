//! So ảnh Control Center với mockup, và các máy thiếu phần cứng.

use pilune::view::{self, Cx};
use pilune_core::app::App;
use pilune_core::control::Awake;
use pilune_core::data::{AppSound, Net, Radios, Secret};
use pilune_core::msg::{Action, ControlPage, Set, Sys};
use pilune_core::sample;
use pilune_core::wifi::{Joining, KeyView};
use pilune_ui::node::{Kind, Node};
use pilune_ui::{Diff, Ink, Laid, RectF, compare_with, layout, paint, sample_pic, save_png};

const PAGES: [ControlPage; 8] = [
    ControlPage::Main,
    ControlPage::Wifi,
    ControlPage::Bluetooth,
    ControlPage::Sound,
    ControlPage::Display,
    ControlPage::Batteries,
    ControlPage::Power,
    ControlPage::Awake,
];

fn app(ink: &Ink, page: ControlPage) -> App {
    let mut app = sample::control(&|name| sample_pic(ink, name), page);
    app.volume.level = 50;
    app
}

fn view(ink: &Ink, app: &App, page: ControlPage) -> (Node<Action>, Laid) {
    let node = view::control(&Cx::new(app, 0, ink), page);
    let laid = layout(ink, &node, 440.0, f32::INFINITY);
    (node, laid)
}

fn walk<'a>(n: &'a Node<Action>, l: &Laid, out: &mut Vec<(&'a Node<Action>, RectF)>) {
    out.push((n, l.rect));
    if let Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) = &n.kind {
        for (n, l) in k.iter().zip(&l.kids) {
            walk(n, l, out);
        }
    }
}

fn all<'a>(n: &'a Node<Action>, l: &Laid) -> Vec<(&'a Node<Action>, RectF)> {
    let mut out = vec![];
    walk(n, l, &mut out);
    out
}

fn words(n: &Node<Action>, l: &Laid) -> String {
    let text = |(n, _): &(&Node<Action>, RectF)| if let Kind::Text(s, _) = &n.kind { Some(s.clone()) } else { None };
    all(n, l).iter().filter_map(text).collect::<Vec<_>>().join("|")
}

#[test]
fn removable_drives_open_and_eject_only_on_request() {
    use pilune_core::{data::Stick, msg::{Effect, Event, Msg}};
    let ink = Ink::new().unwrap();
    let mut app = app(&ink, ControlPage::Main);
    let drive = |letter: &str, name: &str| Stick { letter: letter.into(), name: name.into(), total: 64 << 30 };
    app.on(1, Msg::Event(Event::Sticks(vec![drive("E:", "Field notes"), drive("F:", "")])));
    let (node, laid) = view(&ink, &app, ControlPage::Main);
    let nodes = all(&node, &laid);
    for expected in [Action::FileOpen("E:\\".into()), Action::Eject("F:".into())] {
        assert!(nodes.iter().any(|(n, r)| r.w >= 28. && n.on.iter().any(|(_, a)| a == &expected)));
    }
    if let Some(out) = std::env::var_os("PILUNE_OUT") {
        save_png(&paint(&ink, &node, &laid, 1.), &std::path::PathBuf::from(out).join("usb.png")).unwrap();
    }
    let eject = |letter: &str| Msg::Do(0, Action::Eject(letter.into()));
    assert!(!app.on(2, eject("Z:")).contains(&Effect::Eject("Z:".into())));
    assert!(app.on(3, eject("E:")).contains(&Effect::Eject("E:".into())));
    assert!(!app.on(4, eject("F:")).contains(&Effect::Eject("F:".into())));
    app.on(5, Msg::Event(Event::Ejected("E:".into(), Err("Editor".into()))));
    assert_eq!(app.control.sticks.len(), 2);
    app.on(6, eject("E:"));
    app.on(7, Msg::Event(Event::Ejected("E:".into(), Ok(()))));
    assert_eq!(app.control.sticks, [drive("F:", "")]);
    app.on(8, eject("F:"));
    app.on(9, Msg::Event(Event::Sticks(vec![])));
    assert!(app.control.ejecting.is_none());
}

#[test]
fn long_network_name_wraps_and_keeps_the_detail_action() {
    use pilune_core::msg::{Card, Place};
    use pilune_ui::node::Gesture;

    let ink = Ink::new().unwrap();
    let mut app = app(&ink, ControlPage::Main);
    let name = "Workshop Network Pro";
    app.control.radios.wifi = Some(true);
    let wifi = app.control.wifi.as_mut().unwrap();
    wifi.connected = true;
    wifi.name = Some(name.into());
    let (node, laid) = view(&ink, &app, ControlPage::Main);
    if let Some(dir) = std::env::var_os("PILUNE_HOVER_OUT") {
        std::fs::create_dir_all(&dir).unwrap();
        save_png(&paint(&ink, &node, &laid, 1.5), &std::path::Path::new(&dir).join("network.png")).unwrap();
    }
    let nodes = all(&node, &laid);
    let (_, text) = nodes.iter().find(|(n, _)| {
        matches!(&n.kind, Kind::Text(s, style) if s == name && style.lines == 2)
    }).expect("two-line network name");
    let (button, bounds) = nodes.iter().find(|(n, _)| {
        n.tip && n.label.as_deref().is_some_and(|s| s.contains(name))
    }).expect("full name on hover");
    assert!(text.h > 20.0 && text.y + text.h <= bounds.y + bounds.h + 0.5);
    assert!(button.on.iter().any(|e| matches!(e,
        (Gesture::Click, Action::Open(Place::Card(Card::Control(ControlPage::Wifi))))
    )));
}

#[test]
fn hotspot_and_cellular_follow_permissions() {
    use pilune_core::control::Hotspot;
    let ink = Ink::new().unwrap();
    let mut app = app(&ink, ControlPage::Main);
    let actions = |app: &App| {
        let (n, l) = view(&ink, app, ControlPage::Main);
        all(&n, &l).into_iter().flat_map(|(node, _)| node.on.iter().map(|(_, a)| a.clone())).collect::<Vec<_>>()
    };
    app.control.sharing.hotspot = Hotspot::Hardware;
    assert!(!actions(&app).contains(&Action::Sys(Sys::SettingsHotspot)), "a PC that cannot share shows no tile");
    app.control.sharing.hotspot = Hotspot::Blocked;
    assert!(actions(&app).contains(&Action::Sys(Sys::SettingsHotspot)));
    assert!(!actions(&app).contains(&Action::Sys(Sys::SettingsCellular)));
    app.control.radios.mobile = Some(false);
    assert!(actions(&app).contains(&Action::Sys(Sys::SettingsCellular)));
    assert!(!actions(&app).contains(&Action::Set(Set::Mobile(true))));
    app.control.sharing.mobile_allowed = true;
    app.control.sharing.hotspot = Hotspot::On(Some(2));
    assert!(actions(&app).contains(&Action::Set(Set::Mobile(true))));
    assert!(actions(&app).contains(&Action::Set(Set::Hotspot(false))));
}

#[test]
fn full_volume_fits_the_pill_and_mixer() {
    use pilune_core::{app::Pill, config::{FontWeight::*, Shape, UiSize::*}, data::Volume};
    use pilune_ui::text::{set_weight_shift, shape};
    let out = std::env::var_os("PILUNE_OUT");
    if out.is_some() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
        // SAFETY: Only the rendering test thread uses this desktop.
        unsafe {
            let desk = CreateDesktopW(windows::core::w!("PiluneVolume"), None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(desk).unwrap();
        }
    }
    let ink = Ink::new().unwrap();
    let mut a = app(&ink, ControlPage::Sound);
    a.volume = Volume { level: 100, muted: false };
    a.pill = Pill::Volume(a.volume);
    a.monitors[0].rect.w = 1920;
    a.monitors[0].rect.h = 1200;
    let sound = a.control.sound.as_mut().unwrap();
    for item in &mut sound.apps { item.level = 100; item.muted = false; }
    if let Some(mic) = &mut sound.mic { mic.level = 100; }
    let check = |node: &Node<Action>, laid: &Laid| {
        let mut found = false;
        for (n, r) in all(node, laid) {
            if let Kind::Text(s, style) = &n.kind && s == "100" {
                found = true;
                assert!(!shape(s, *style, r.w).unwrap().trimmed, "100 clipped at {r:?}");
            }
        }
        assert!(found);
    };
    for weight in [Regular, Light, Bold] {
        set_weight_shift(weight.delta());
        a.config.appearance.font_weight = weight;
        let (node, laid) = view(&ink, &a, ControlPage::Sound);
        check(&node, &laid);
        for size in [Medium, Small, Large, ExtraLarge] {
            a.config.appearance.size = size;
            for kind in [Shape::Notch, Shape::Floating] {
                a.config.pill.shape = kind;
                for dpi in [1., 1.25, 1.5, 1.75, 2.] {
                    let scale = dpi * size.factor();
                    a.monitors[0].scale = scale;
                    let node = view::pill(&Cx::new(&a, 0, &ink));
                    let laid = layout(&ink, &node, 1920. / scale, 1200. / scale);
                    check(&node, &laid);
                    if let Some(dir) = &out {
                        let path = std::path::Path::new(dir).join(format!("{kind:?}-{weight:?}-{size:?}-{dpi}.png"));
                        save_png(&paint(&ink, &node, &laid, scale), &path).unwrap();
                    }
                }
            }
        }
    }
    set_weight_shift(0);
}

#[test]
fn pages_match_the_mockup() {
    let ink = Ink::new().unwrap();
    let mut bad = vec![];
    for (name, page) in [
        ("cc-main", ControlPage::Main),
        ("cc-wifi", ControlPage::Wifi),
        // Trang Bluetooth mới có quét và ghép đôi, kiểm hai ngôn ngữ ở anh_pin_bluetooth.rs.
        ("cc-sound", ControlPage::Sound),
        ("cc-display", ControlPage::Display),
    ] {
        let app = app(&ink, page);
        let (node, laid) = view(&ink, &app, page);
        // Wi-Fi ghi "có mật khẩu" thay cho "mạng riêng". Ô pin có thêm dấu % và mũi tên mở danh sách.
        // Sound presets and the shared brightness switch came later, below all that the mockup shows.
        let edge = match name {
            "cc-wifi" | "cc-main" => 1.5,
            "cc-sound" => 73.5,
            "cc-display" => 32.5,
            _ => 1.0,
        };
        let result = compare_with(name, &paint(&ink, &node, &laid, 1.0), Diff { mean: 7.5, edge });
        println!("{name}: {:.2}x{:.2} {result:?}", laid.rect.w, laid.rect.h);
        if let Err(e) = result {
            bad.push(format!("{name}: {e}"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn every_target_is_at_least_28_px_and_named() {
    let ink = Ink::new().unwrap();
    for page in PAGES {
        let app = app(&ink, page);
        let (node, laid) = view(&ink, &app, page);
        let mut keys = std::collections::HashSet::new();
        for (n, r) in all(&node, &laid) {
            if n.on.is_empty() && n.drag.is_none() {
                continue;
            }
            assert!(n.hover.is_some(), "{page:?}: {:?}", n.label);
            if n.drag.is_none() {
                assert!(n.press < 1.0 && keys.insert(n.key.unwrap()), "{page:?}: {:?}", n.label);
            }
            let name = n.label.clone().unwrap_or_default();
            assert!(!name.is_empty(), "{page:?}: có nút không tên");
            assert!(r.w >= 28.0 && r.h >= 27.99, "{page:?}: '{name}' chỉ {}x{}", r.w, r.h);
        }
    }
}

#[test]
fn connected_wifi_opens_from_icon_and_label_without_radio_state() {
    use pilune_core::msg::{Card, Place};
    use pilune_ui::node::Gesture;

    let ink = Ink::new().unwrap();
    let mut app = app(&ink, ControlPage::Main);
    app.net = Net::Wifi(4);
    app.control.wifi = None;
    app.control.radios = Radios::default();
    for bluetooth in [None, Some(false), Some(true)] {
        app.control.radios.bluetooth = bluetooth;
        let (node, laid) = view(&ink, &app, ControlPage::Main);
        let text = words(&node, &laid);
        assert!(text.contains("Wi-Fi|Đã kết nối"), "{text}");
        for label in ["Wi-Fi", "Mở Wi-Fi"] {
            assert!(all(&node, &laid).iter().any(|(n, r)| {
                n.label.as_deref() == Some(label) && r.w >= 28.0 && r.h >= 28.0
                    && n.on.iter().any(|event| matches!(event,
                        (Gesture::Click, Action::Open(Place::Card(Card::Control(ControlPage::Wifi))))
                    ))
            }), "{label} {bluetooth:?}");
        }
    }
}

#[test]
fn desktop_without_radios_and_battery() {
    let ink = Ink::new().unwrap();
    let mut app = app(&ink, ControlPage::Main);
    app.net = Net::Ethernet;
    app.battery = None;
    app.widgets.machine.bt_batteries = None;
    let c = &mut app.control;
    c.radios = Radios::default();
    (c.wifi, c.sound) = (None, None);
    c.devices.clear();
    c.power.quiet = None;
    let d = c.displays.as_mut().unwrap();
    d.list.truncate(1);
    (d.layout, d.laptop) = (None, false);
    let (node, laid) = view(&ink, &app, ControlPage::Main);
    let text = words(&node, &laid);
    assert!(text.contains("Mạng dây|Đã kết nối"), "{text}");
    for gone in ["Bluetooth", "Máy bay", "Pin", "Màn chính", "Màn phụ"] {
        assert!(!text.split('|').any(|w| w == gone), "'{gone}' phải ẩn: {text}");
    }
    app.control.displays = None;
    app.control.power.mode = None;
    let (node, laid) = view(&ink, &app, ControlPage::Main);
    let text = words(&node, &laid);
    assert!(!text.contains("Màn hình") && !text.contains("Nguồn điện"), "{text}");
    for page in PAGES {
        let (node, laid) = view(&ink, &app, page);
        paint(&ink, &node, &laid, 1.0);
    }
}

#[test]
fn long_device_names_are_cut() {
    let ink = Ink::new().unwrap();
    let long = "Tai nghe của một người đặt tên rất dài 🎧 ".repeat(5);
    for page in PAGES {
        let mut app = app(&ink, page);
        let c = &mut app.control;
        c.devices.iter_mut().for_each(|d| d.name.clone_from(&long));
        let w = c.wifi.as_mut().unwrap();
        w.name = Some(long.clone());
        w.others.iter_mut().for_each(|n| n.name.clone_from(&long));
        let s = c.sound.as_mut().unwrap();
        s.outputs.iter_mut().for_each(|o| o.name.clone_from(&long));
        s.apps.iter_mut().for_each(|a| a.name.clone_from(&long));
        s.mic.as_mut().unwrap().name.clone_from(&long);
        c.plans.iter_mut().for_each(|p| p.name.clone_from(&long));
        let (node, laid) = view(&ink, &app, page);
        assert_eq!(laid.rect.w, 380.0, "{page:?}");
        for (n, r) in all(&node, &laid) {
            assert!(r.x >= -0.5 && r.x + r.w <= 380.5, "{page:?}: {:?} tràn tới {}", n.label, r.x + r.w);
        }
    }
}

#[test]
fn many_apps_and_screens_scroll_on_a_small_screen() {
    let ink = Ink::new().unwrap();
    for page in PAGES {
        let mut app = app(&ink, page);
        (app.monitors[0].rect.w, app.monitors[0].rect.h) = (1366, 706);
        let s = app.control.sound.as_mut().unwrap();
        let one = s.apps[0].clone();
        s.apps = (0..20).map(|id| AppSound { id, ..one.clone() }).collect();
        let d = app.control.displays.as_mut().unwrap();
        let one = d.list[0].clone();
        d.list = (0..4).map(|monitor| pilune_core::data::Display { monitor, ..one.clone() }).collect();
        let (node, laid) = view(&ink, &app, page);
        assert!(laid.rect.h <= 706.0 - 52.0 - 14.0 + 0.5, "{page:?} cao {}", laid.rect.h);
        let scrolls = all(&node, &laid).iter().any(|(n, _)| n.scroll);
        assert_eq!(
            scrolls,
            !matches!(page, ControlPage::Wifi | ControlPage::Bluetooth | ControlPage::Batteries | ControlPage::Power | ControlPage::Awake),
            "{page:?}"
        );
    }
}

#[test]
fn slider_drag_maps_ends_to_0_and_100() {
    let ink = Ink::new().unwrap();
    for page in [ControlPage::Main, ControlPage::Sound, ControlPage::Display] {
        let app = app(&ink, page);
        let (node, laid) = view(&ink, &app, page);
        let sliders: Vec<_> = all(&node, &laid).into_iter().filter(|(n, _)| n.drag.is_some()).collect();
        assert!(sliders.len() >= 2, "{page:?}");
        for (n, r) in sliders {
            let d = n.drag.as_ref().unwrap();
            let value = |a: Action| match a {
                Action::Set(Set::Brightness(_, v) | Set::Volume(v) | Set::AppVolume(_, v) | Set::MicVolume(v)) => v,
                other => panic!("{other:?}"),
            };
            assert_eq!([0.0, d.inset, r.w - d.inset, r.w].map(|x| value(d.at(x, r.w))), [0, 0, 100, 100]);
        }
    }
}

#[test]
fn awake_choices_and_power_confirm() {
    let ink = Ink::new().unwrap();
    let mut app = app(&ink, ControlPage::Awake);
    let text = |app: &App, page| {
        let (node, laid) = view(&ink, app, page);
        words(&node, &laid)
    };
    assert!(text(&app, ControlPage::Awake).contains("Tới khi agent xong"));
    app.agents = None;
    app.control.awake = Awake::Until(sample::NOW + 3_600);
    let shown = text(&app, ControlPage::Awake);
    assert!(!shown.contains("agent") && shown.contains("Tới 15:05"), "{shown}");
    assert!(!text(&app, ControlPage::Main).contains("Tắt máy?"));
    app.control.confirm = Some(Sys::ShutDown);
    assert!(text(&app, ControlPage::Main).contains("Tắt máy?"));
}

#[test]
fn power_page_shows_plans_only_when_multiple_and_saves_preview() {
    let ink = Ink::new().unwrap();
    let mut app = app(&ink, ControlPage::Power);
    let (node, laid) = view(&ink, &app, ControlPage::Power);
    let text = words(&node, &laid);
    for must in ["Nguồn điện", "Chế độ", "Tiết kiệm", "Cân bằng", "Hiệu suất", "Kế hoạch nguồn", "Hiệu suất cao", "Thêm cài đặt nguồn"] {
        assert!(text.contains(must), "thiếu `{must}`: {text}");
    }
    if let Ok(dir) = std::env::var("PILUNE_OUT") {
        let dir = std::path::Path::new(&dir);
        std::fs::create_dir_all(dir).unwrap();
        save_png(&paint(&ink, &node, &laid, 1.0), &dir.join("cc-power.png")).unwrap();
        let (main_node, main_laid) = view(&ink, &app, ControlPage::Main);
        save_png(&paint(&ink, &main_node, &main_laid, 1.0), &dir.join("cc-all-adjusted.png")).unwrap();
    }

    // Máy chỉ có một kế hoạch -> ẩn phần "Kế hoạch nguồn".
    app.control.plans.truncate(1);
    let (node1, laid1) = view(&ink, &app, ControlPage::Power);
    let text1 = words(&node1, &laid1);
    assert!(!text1.contains("Kế hoạch nguồn"), "một kế hoạch thì phải ẩn phần thứ hai: {text1}");
    assert!(text1.contains("Thêm cài đặt nguồn"));
    if let Ok(dir) = std::env::var("PILUNE_OUT") {
        save_png(&paint(&ink, &node1, &laid1, 1.0), &std::path::Path::new(&dir).join("cc-power-1.png")).unwrap();
    }
}

/// Các trạng thái của trang Wi-Fi mockup không có: mở chi tiết, gõ mật khẩu, đang nối, mạng mở không vào được.
#[test]
fn wifi_details_and_password() {
    let ink = Ink::new().unwrap();
    let run = |name: &str, change: &dyn Fn(&mut App)| {
        let mut app = app(&ink, ControlPage::Wifi);
        change(&mut app);
        let (node, laid) = view(&ink, &app, ControlPage::Wifi);
        assert_eq!(laid.rect.w, 380.0);
        if let Ok(dir) = std::env::var("PILUNE_OUT") {
            save_png(&paint(&ink, &node, &laid, 1.5), &std::path::Path::new(&dir).join(format!("{name}.png"))).unwrap();
        }
        words(&node, &laid)
    };
    let more = run("wifi-detail", &|a| {
        a.control.wifi_ui.more = true;
        a.control.wifi_ui.key = KeyView::Shown(Secret("home-minh-2024".into()));
    });
    for want in ["home-minh-2024", "WPA2", "Wi-Fi 6", "5 GHz, kênh 44", "86%, -52 dBm", "255.255.255.0", "1.1.1.1, 8.8.8.8"] {
        assert!(more.contains(want), "thiếu '{want}': {more}");
    }
    let join = |busy, error| Joining {
        name: "Nhà 2.4G".into(),
        ask: true,
        key: Secret("matkhau123".into()),
        busy,
        error,
        ..Joining::default()
    };
    run("wifi-go", &|a| a.control.wifi_ui.joining = Some(Joining { key: Secret::default(), ..join(false, None) }));
    run("wifi-connecting", &|a| a.control.wifi_ui.joining = Some(join(true, None)));
    let wrong = run("wifi-sai", &|a| a.control.wifi_ui.joining = Some(join(false, Some("Sai mật khẩu, gõ lại"))));
    assert!(wrong.contains("Sai mật khẩu") && !wrong.contains("matkhau123"));
    // Windows không cho biết gì thì ẩn dòng, không để ô trống.
    let bare = run("wifi-missing", &|a| {
        a.control.wifi_ui.more = true;
        a.control.wifi.as_mut().unwrap().about = Some(Default::default());
    });
    assert!(!bare.contains("Mật khẩu") && !bare.contains("Băng tần") && !bare.contains("IPv6"), "{bare}");
}

/// The scrollbar covers the last 6 px of a scrolling area (`paint.rs`), so nothing may be drawn there.
#[test]
fn a_short_screen_scrolls_without_the_bar_running_over_the_content() {
    let ink = Ink::new().unwrap();
    let mut app = app(&ink, ControlPage::Main);
    app.monitors[0].rect.h = (300.0 * app.monitors[0].scale) as i32;
    let (node, laid) = view(&ink, &app, ControlPage::Main);
    assert_eq!(laid.rect.w, 380.0);
    let nodes = all(&node, &laid);
    let (body, area) = nodes.iter().find(|(n, _)| n.scroll).expect("the page must scroll");
    let (Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids)) = &body.kind else { panic!() };
    let grip = area.x + area.w - 6.0;
    for kid in kids {
        let (_, r) = nodes.iter().find(|(n, _)| std::ptr::eq(*n, kid)).unwrap();
        assert!(r.x + r.w <= grip, "{r:?} runs under the scrollbar, grip at {grip}");
    }
}
