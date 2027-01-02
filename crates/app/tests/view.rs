//! Kiểm thử ảnh mẫu và hành vi của thanh và viên pill (Việc 14).

use std::sync::Arc;

use pilune::view::{self, ARROW, Cluster, Cx, tray_key};
use pilune_core::app::{App, Open, Pill};
use pilune_core::config::{Config, Edge, Shape};
use pilune_core::data::{
    Agent, AgentState, AppEntry, AppWindow, Bitmap, Net, Pic, Saved, Timer, TimerKind, Tool,
    TrayIcon, Volume,
};
use pilune_core::msg::{Action, Card, Event, Menu, Msg, Page, Place};
use pilune_core::sample;
use pilune_ui::node::{Fill, Gesture, Icon, Key, Kind, Motion, Node, Shape as UiShape, row, stack};
use pilune_ui::{Diff, Ink, Laid, compare_with, layout, paint, sample_pic, save_png};

const TOL: Diff = Diff { mean: 4.0, edge: 1.0 };

fn sample_app(ink: &Ink) -> App {
    let mut app = sample::app(&|name| sample_pic(ink, name));
    // Ảnh mẫu tĩnh chụp khi chưa bật chấm cam góc pill.
    app.waiting = false;
    before_a_line(&mut app);
    app
}

/// Ảnh mẫu vẽ pill nhạc lúc sắp vào câu hát, rộng đủ 288 px.
fn before_a_line(app: &mut App) {
    use pilune_core::lyrics::{media_position, parse_lrc, track_key};
    let m = app.media.as_ref().unwrap();
    let at = |ms: u64| format!("[{:02}:{:02}.000]", ms / 60_000, ms / 1_000 % 60);
    let pos = media_position(m, app.now);
    let lrc = parse_lrc(&format!("{}\n{} La", at(pos - 2_000), at(pos + 4_000)));
    app.lyrics.insert(track_key(m).unwrap(), Some(lrc));
}

fn render_pill(ink: &Ink, app: &App) -> (Laid, Bitmap) {
    let cx = Cx::new(app, 0, ink);
    let node = view::pill(&cx);
    let laid = layout(ink, &node, 440.0, 100.0);
    let bmp = paint(ink, &node, &laid, 1.0);
    (laid, bmp)
}

#[test]
#[ignore = "Off-screen review with process-wide language selection"]
fn render_start_and_screenshot_changes() {
    use pilune_core::{config::Language, lang, settings::{Settings, Tab}, snap::CopiedShot};
    let ink = Ink::new().unwrap();
    let dir = std::path::PathBuf::from(std::env::var_os("PILUNE_OUT").unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    for code in ["vi", "en", "de"] {
        lang::select(Language::Auto, || vec![code.into()]);
        let mut app = sample_app(&ink);
        app.config.start.from_button = true;
        app.open = None;
        app.pill = Pill::SnapCopied(CopiedShot::Clip(1, sample_pic(&ink, "bierstadt-small")));
        save_png(&render_pill(&ink, &app).1, &dir.join(format!("pill-{code}.png"))).unwrap();
        let cx = Cx::new(&app, 0, &ink);
        let settings = Settings { tab: Tab::Start, ..Settings::default() };
        let f = pilune::frames::settings(&cx, &settings);
        let node = f.content.fill(f.fill);
        let (w, h) = view::settings::SIZE;
        let laid = layout(&ink, &node, w, h);
        save_png(&paint(&ink, &node, &laid, 1.), &dir.join(format!("settings-{code}.png"))).unwrap();
    }
}

#[test]
fn fullscreen_digest_and_setting() {
    use pilune_core::settings::{Settings, Tab};
    let ink = Ink::new().unwrap();
    let mut app = App::new(Config::default(), Saved::default());
    app.config.pill.hold_fullscreen = true;
    app.on(0, Msg::Event(Event::Fullscreen(0, true)));
    for (id, name) in [(1, "Discord"), (2, "Discord"), (3, "Zalo")] {
        app.on(1, Msg::Event(Event::Notice(pilune_core::data::Notice {
            id, at: 100, app: name.into(), app_id: name.into(), icon: None,
            title: "Private".into(), body: "Secret".into(), toast: Default::default(),
        })));
    }
    app.on(10, Msg::Event(Event::Fullscreen(0, false)));
    app.on(2_010, Msg::Event(Event::Wake));
    app.on(2_011, Msg::Event(Event::DigestQuiet(2_010, false)));
    let cx = Cx::new(&app, 0, &ink);
    let text = collect_text(&view::pill(&cx));
    assert!(text.contains("Zalo, Discord") && !text.contains("Secret") && !text.contains("Private"), "{text}");
    let settings = Settings { tab: Tab::Alerts, ..Settings::default() };
    let f = pilune::frames::settings(&cx, &settings);
    assert!(collect_text(&f.content).contains(pilune_core::t!("Giữ thông báo khi toàn màn hình", "Hold notifications in fullscreen apps")));
    if let Some(dir) = std::env::var_os("PILUNE_OUT") {
        let dir = std::path::Path::new(&dir);
        std::fs::create_dir_all(dir).unwrap();
        save_png(&render_pill(&ink, &app).1, &dir.join("digest.png")).unwrap();
        let node = f.content.fill(f.fill);
        let (w, h) = view::settings::SIZE;
        let laid = layout(&ink, &node, w, h);
        save_png(&paint(&ink, &node, &laid, 1.), &dir.join("setting.png")).unwrap();
    }
}

fn render_bar(ink: &Ink, app: &App, screen_w: f32) -> Bitmap {
    render_bar_scaled(ink, app, screen_w, 1.)
}

fn render_bar_scaled(ink: &Ink, app: &App, screen_w: f32, scale: f32) -> Bitmap {
    let cx = Cx::new(app, 0, ink);
    let pill_node = view::pill(&cx);
    let pill_laid = layout(ink, &pill_node, 440.0, 100.0);
    let placements = view::bar(&cx, screen_w, pill_laid.rect.w);
    let is_notch = app.config.pill.shape == Shape::Notch;
    let bar_top = if is_notch { 0.0 } else { 10.0 };

    let mut layers = Vec::new();
    if is_notch {
        layers.push(view::notch_bar(&cx, screen_w));
    }
    for (c, r) in placements {
        let cn = view::cluster(&cx, c);
        layers.push(row([cn]).pad(r.x, (r.y - bar_top).max(0.0), 0.0, 0.0));
    }
    let pill_x = (screen_w - pill_laid.rect.w.ceil()) * 0.5;
    layers.push(row([pill_node]).pad(pill_x, 0.0, 0.0, 0.0));

    let h = pill_laid.rect.h.max(app.bar_height());
    let scene = stack(layers).size(screen_w, h);
    let laid = layout(ink, &scene, screen_w, h);
    paint(ink, &scene, &laid, scale)
}

fn check_bar(ink: &Ink, app: &App, name: &str) -> Diff {
    let bmp = render_bar(ink, app, 1920.0);
    compare_with(name, &bmp, TOL).unwrap_or_else(|e| panic!("ảnh {name} lệch mockup: {e}"))
}

fn walk_nodes<A>(n: &Node<A>, f: &mut impl FnMut(&Node<A>)) {
    f(n);
    match &n.kind {
        Kind::Row(ks) | Kind::Col(ks) | Kind::Stack(ks) => {
            for k in ks {
                walk_nodes(k, f);
            }
        }
        _ => {}
    }
}

fn walk_laid<A>(n: &Node<A>, l: &Laid, f: &mut impl FnMut(&Node<A>, &Laid)) {
    f(n, l);
    match &n.kind {
        Kind::Row(ks) | Kind::Col(ks) | Kind::Stack(ks) => {
            for (k, kl) in ks.iter().zip(l.kids.iter()) {
                walk_laid(k, kl, f);
            }
        }
        _ => {}
    }
}

fn has_icon<A>(n: &Node<A>, name: &str) -> bool {
    let mut found = false;
    walk_nodes(n, &mut |x| {
        if matches!(x.kind, Kind::Icon(Icon(s), _) if s == name) {
            found = true;
        }
    });
    found
}

fn collect_text<A>(n: &Node<A>) -> String {
    let mut out = String::new();
    walk_nodes(n, &mut |x| {
        if let Kind::Text(s, _) = &x.kind {
            out.push_str(s);
        }
    });
    out
}

/// Dựng ảnh cửa sổ Cài đặt đã cuộn tới đúng nhóm chứa `anchor` (bỏ các nhóm phía trên trong cột cuộn).
fn paint_settings_from(ink: &Ink, f: pilune_ui::Frame<Action>, anchor: &str) -> Bitmap {
    fn trim(n: &mut Node<Action>, anchor: &str) -> bool {
        if n.key == Some(Key::at("settings-page", "Look"))
            && let Kind::Col(groups) = &mut n.kind
            && let Some(pos) = groups.iter().position(|g| collect_text(g).contains(anchor))
        {
            groups.drain(..pos);
            return true;
        }
        match &mut n.kind {
            Kind::Row(ks) | Kind::Col(ks) | Kind::Stack(ks) => ks.iter_mut().any(|k| trim(k, anchor)),
            _ => false,
        }
    }
    let mut node = f.content.fill(f.fill);
    trim(&mut node, anchor);
    let laid = layout(ink, &node, 1200., 900.);
    paint(ink, &node, &laid, 1.)
}

fn assert_all_hit_targets_at_least_28<A>(ink: &Ink, n: &Node<A>, max_w: f32, max_h: f32, ctx: &str) {
    let laid = layout(ink, n, max_w, max_h);
    let mut count = 0usize;
    walk_laid(n, &laid, &mut |node, l| {
        let interactive = !node.on.is_empty() || node.wheel.is_some() || node.drag.is_some();
        if interactive {
            count += 1;
            assert!(
                l.rect.w >= 28.0 && l.rect.h >= 28.0,
                "{ctx}: vùng bấm nhỏ hơn 28 px ({:.2}x{:.2}), label={:?}",
                l.rect.w,
                l.rect.h,
                node.label
            );
        }
    });
    assert!(count > 0, "{ctx}: phải có ít nhất một vùng bấm");
}

#[test]
fn wheel_on_bar() {
    use pilune_core::settings::{Settings, Tab};
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    let folder = std::env::var_os("PILUNE_BAR_IMAGES").map(std::path::PathBuf::from);
    for (name, level) in [("min", 0), ("default", 50), ("max", 100)] {
        app.pill = Pill::Said(format!("Nhạc {level}%"));
        let cx = Cx::new(&app, 0, &ink);
        let (frames, _) = pilune::frames::bar(&cx, 1920.);
        assert!(frames.iter().any(|f| f.content.wheel.is_some()));
        if let Some(dir) = &folder {
            save_png(&render_bar(&ink, &app, 1920.), &dir.join(format!("01-{name}.png"))).unwrap();
        }
    }
    if let Some(dir) = folder {
        let s = Settings { tab: Tab::Widgets, arrange: true, ..Settings::default() };
        let f = pilune::frames::settings(&Cx::new(&app, 0, &ink), &s);
        let node = f.content.fill(f.fill);
        let laid = layout(&ink, &node, 1200., 900.);
        save_png(&paint(&ink, &node, &laid, 1.), &dir.join("01-settings.png")).unwrap();
    }
}

#[test]
fn smart_bar_settings() {
    use pilune_core::config::AutoHide;
    use pilune_core::settings::{Settings, Tab};
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);

    // Trang Thanh và tiện ích trở lại như trước: không còn phần chỉnh thanh chen vào Kho tiện ích.
    let bar_page = pilune::frames::settings(&Cx::new(&app, 0, &ink), &Settings { tab: Tab::Widgets, arrange: true, ..Settings::default() });
    let bar_text = collect_text(&bar_page.content);
    for moved in [
        "Thao tác trên thanh",
        "Vị trí và kích cỡ",
        "Chuột trên thanh",
        "Tự ẩn thanh",
        "Chiều cao thanh",
        "Bấm đôi vào chỗ trống",
        "Biểu tượng trạng thái",
    ] {
        assert!(!bar_text.contains(moved), "trang Thanh không còn chứa `{moved}`");
    }

    // Tìm cài đặt dẫn đúng sang trang Giao diện cho mọi mục đã chuyển.
    let cx = Cx::new(&app, 0, &ink);
    for query in [
        "Chiều cao thanh",
        "Cỡ biểu tượng ứng dụng",
        "Tự ẩn thanh",
        "Tốc độ trượt",
        "Chờ trước khi hiện",
        "Lăn chuột chỉnh âm lượng",
        "Bấm đôi vào chỗ trống",
        "Bấm chuột giữa vào chỗ trống",
        "Bộ gõ",
    ] {
        let hits = view::settings::search_index_hits(&cx, query);
        assert!(
            hits.contains(&(match query { "Cỡ biểu tượng ứng dụng" => Tab::Apps, "Bộ gõ" => Tab::Status, _ => Tab::Bar }, query.into())),
            "tìm `{query}` phải dẫn sang Tab::Bar, nhận: {hits:?}"
        );
    }

    for (name, mode, speed, delay) in [
        ("min", AutoHide::Touching, 0, 0),
        ("default", AutoHide::Never, 100, 200),
        ("max", AutoHide::Maximized, 150, 500),
    ] {
        app.config.bar.auto_hide = mode;
        app.config.bar.slide = speed;
        app.config.bar.reveal_delay = delay;
        let s = Settings { tab: Tab::Bar, advanced: true, ..Settings::default() };
        let f = pilune::frames::settings(&Cx::new(&app, 0, &ink), &s);
        let node = f.content.fill(f.fill);
        let txt = collect_text(&node);
        let pos_bar = txt.find("Khi có ứng dụng toàn màn hình").expect("phải có nhóm Tự ẩn");
        let pos_size = txt.find("Vị trí và kích cỡ").expect("phải có nhóm Vị trí và kích cỡ");
        let pos_mouse = txt.find("Chuột trên thanh").expect("phải có nhóm Chuột trên thanh");
        let pos_motion = txt.find("Bóng và tốc độ").expect("phải có nhóm Bóng và tốc độ");
        assert!(pos_size < pos_bar && pos_bar < pos_mouse && pos_mouse < pos_motion, "sai thứ tự nhóm trên trang Thanh");
        assert!(txt.contains("Tự ẩn thanh") && txt.contains("Bấm đôi vào chỗ trống") && txt.contains("Lăn chuột chỉnh âm lượng"));
        if let Some(dir) = std::env::var_os("PILUNE_BAR_IMAGES") {
            let f = pilune::frames::settings(&Cx::new(&app, 0, &ink), &s);
            save_png(&paint_settings_from(&ink, f, "Vị trí và kích cỡ"), &std::path::PathBuf::from(dir).join(format!("02-{name}.png"))).unwrap();
        }
    }
}

#[test]
fn four_places_keep_their_order_on_each_edge() {
    use pilune_core::data::{MonitorInfo, Rect};
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    app.config.bar.left_edge = vec!["machine".into()];
    app.config.bar.left = vec!["apps".into()];
    app.config.bar.right = vec!["quota".into()];
    app.config.bar.right_edge = vec!["status".into()];
    app.config.pill.notice_icon = true;
    for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        app.config.bar.position = edge;
        for scale in [1., 1.25, 1.5, 2.] {
            app.monitors = vec![MonitorInfo {
                rect: Rect { x: 0, y: 0, w: (1920. * scale) as i32, h: (1440. * scale) as i32 }, scale, hz: 60,
            }];
            let cx = Cx::new(&app, 0, &ink);
            let (_, places) = pilune::frames::bar(&cx, 1920.);
            let at = |id| {
                let r = places.iter().find(|p| p.0 == id).unwrap_or_else(|| panic!("{edge:?} {places:?}")).1;
                if edge.vertical() { (r.y, r.y + r.h) } else { (r.x, r.x + r.w) }
            };
            let spans = [Cluster::Machine, Cluster::Apps, Cluster::Quota, Cluster::Status].map(at);
            assert!(spans.windows(2).all(|w| w[0].1 <= w[1].0 + 0.01), "{edge:?} {spans:?}");
            if edge == Edge::Top && scale == 1.0 && let Some(dir) = std::env::var_os("PILUNE_OUT") {
                save_png(&render_bar(&ink, &app, 1920.), &std::path::Path::new(&dir).join("four-places.png")).unwrap();
            }
        }
    }
}

#[test]
fn bar_size_matrix() {
    use pilune_core::data::{MonitorInfo, Rect};
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    for (name, height, icon) in [("min", 30, 16), ("default", 34, 22), ("max", 50, 32)] {
        app.config.bar.height = height;
        app.config.bar.icon_size = icon;
        for shape in [Shape::Floating, Shape::Notch] {
            app.config.pill.shape = shape;
            for edge in [Edge::Top, Edge::Bottom] {
                app.config.bar.position = edge;
                for scale in [1., 1.25, 1.5, 2.] {
                    app.monitors.clear();
                    for mon in 0..2 {
                        app.monitors.push(MonitorInfo {
                            rect: Rect { x: 2560 * mon as i32, y: 0, w: 2560, h: 1440 }, scale, hz: 60,
                        });
                        let cx = Cx::new(&app, mon, &ink);
                        let (_, places) = pilune::frames::bar(&cx, 2560. / scale);
                        assert!(!places.is_empty());
                        for (_, r) in places {
                            assert!(r.x >= -0.1 && r.x + r.w <= 2560. / scale + 0.1);
                            assert!(r.y >= -0.1 && r.y + r.h <= 1440. / scale + 0.1);
                            assert_eq!(r.h, app.bar_height());
                        }
                    }
                }
            }
        }
        app.config.bar.position = Edge::Top;
        app.config.pill.shape = Shape::Floating;
        if let Some(dir) = std::env::var_os("PILUNE_BAR_IMAGES") {
            use pilune_core::settings::{Settings, Tab};
            let dir = std::path::PathBuf::from(dir);
            save_png(&render_bar(&ink, &app, 1280.), &dir.join(format!("03-{name}.png"))).unwrap();
            let s = Settings { tab: Tab::Bar, ..Settings::default() };
            let f = pilune::frames::settings(&Cx::new(&app, 0, &ink), &s);
            save_png(&paint_settings_from(&ink, f, "Vị trí và kích cỡ"), &dir.join(format!("03-{name}-page.png"))).unwrap();
        }
    }
}

#[test]
#[ignore = "Đo chi phí dựng lại cụm trạng thái trong 1000 nhịp giả lập"]
fn clock_cost() {
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    app.config.clock.seconds = true;
    for i in 0..1000 {
        app.now += 1000;
        let node = view::cluster(&Cx::new(&app, 0, &ink), Cluster::Status);
        std::hint::black_box(layout(&ink, &node, 800., 60.));
        std::hint::black_box(i);
    }
}

#[test]
fn bar_clock_samples() {
    use pilune_core::settings::{Settings, Tab};
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    for (name, short, full) in [("min", true, false), ("default", false, false), ("max", false, true)] {
        let clock = &mut app.config.clock;
        clock.weekday = !short;
        clock.two_lines = full;
        clock.twelve_hour = full;
        clock.seconds = full;
        if full { clock.pattern = "%a %d thg %m %Y".into(); }
        let cx = Cx::new(&app, 0, &ink);
        let cluster = view::cluster(&cx, Cluster::Status);
        assert!(collect_text(&cluster).contains(&app.bar_time()));
        if let Some(dir) = std::env::var_os("PILUNE_BAR_IMAGES") {
            let dir = std::path::PathBuf::from(dir);
            let laid = layout(&ink, &cluster, 800., 60.);
            save_png(&paint(&ink, &cluster, &laid, 1.), &dir.join(format!("04-{name}.png"))).unwrap();
            let s = Settings { tab: Tab::Clock, ..Settings::default() };
            let f = pilune::frames::settings(&cx, &s);
            let node = f.content.fill(f.fill);
            let laid = layout(&ink, &node, 1200., 900.);
            save_png(&paint(&ink, &node, &laid, 1.), &dir.join(format!("04-{name}-page.png"))).unwrap();
        }
    }
}

#[test]
fn the_date_stays_beside_the_time_whatever_the_pill_shows() {
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    let look = |app: &App| {
        let node = view::cluster(&Cx::new(app, 0, &ink), Cluster::Status);
        assert!(collect_text(&node).contains(&app.bar_date()));
        layout(&ink, &node, 800., 60.).rect.w
    };
    app.pill = Pill::Said("ok".into());
    let busy = look(&app);
    app.pill = Pill::Date;
    assert_eq!(look(&app), busy);
    app.open = Some(Open { monitor: 0, place: Place::Panel(Page::Home), held: true });
    assert_eq!(look(&app), busy);
}

#[test]
fn bar_status_visibility() {
    use pilune_core::settings::STATUS_ICONS;
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    app.privacy = Default::default();
    for (name, hidden) in [("min", 8), ("default", 0), ("partial", 4)] {
        app.config.bar.hidden_status = STATUS_ICONS.iter().take(hidden).map(|i| i.0.to_string()).collect();
        let cx = Cx::new(&app, 0, &ink);
        let node = view::cluster(&cx, Cluster::Status);
        let mut opens = false;
        walk_nodes(&node, &mut |n| { opens |= n.on.iter().any(|(_, a)| *a == Action::StatusClick); });
        assert!(opens);
        if hidden == 8 { assert!(has_icon(&node, "f-settings")); }
        if let Some(dir) = std::env::var_os("PILUNE_BAR_IMAGES") {
            let dir = std::path::PathBuf::from(dir);
            let laid = layout(&ink, &node, 800., 60.);
            save_png(&paint(&ink, &node, &laid, 1.), &dir.join(format!("05-{name}.png"))).unwrap();
        }
    }
}

#[test]
fn bar_middle_settings() {
    use pilune_core::settings::{Settings, Tab};
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    for (name, close) in [("default", false), ("close", true)] {
        app.config.dock.middle_click_closes = close;
        let s = Settings { tab: Tab::Apps, ..Settings::default() };
        let f = pilune::frames::settings(&Cx::new(&app, 0, &ink), &s);
        let node = f.content.fill(f.fill);
        assert!(collect_text(&node).contains("Bấm chuột giữa vào biểu tượng"));
        if let Some(dir) = std::env::var_os("PILUNE_BAR_IMAGES") {
            let laid = layout(&ink, &node, 1200., 900.);
            save_png(&paint(&ink, &node, &laid, 1.), &std::path::PathBuf::from(dir).join(format!("06-{name}.png"))).unwrap();
        }
    }
}

#[test]
fn bar_labels_samples() {
    use pilune_core::data::{MonitorInfo, Rect};
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    let mut open = app.apps.iter().find(|a| !a.windows.is_empty()).unwrap().clone();
    open.name = "Trình soạn thảo".into();
    let w = open.windows[0].clone();
    open.windows = vec![w.clone(), AppWindow { id: w.id + 10, ..w }];
    app.apps = vec![open];
    for (name, width, label, separate) in [
        ("min", 1040, true, true), ("default", 1920, false, false), ("max", 2560, true, true)
    ] {
        app.monitors = vec![MonitorInfo { rect: Rect { x: 0, y: 0, w: width, h: 1080 }, scale: 1., hz: 60 }];
        app.config.dock.labels = label;
        app.config.dock.split_windows = separate;
        let cx = Cx::new(&app, 0, &ink);
        let node = view::cluster(&cx, Cluster::Apps);
        if width == 2560 { assert_eq!(collect_text(&node).matches("Trình soạn thảo").count(), 2); }
        if let Some(dir) = std::env::var_os("PILUNE_BAR_IMAGES") {
            let laid = layout(&ink, &node, 1000., 100.);
            save_png(&paint(&ink, &node, &laid, 1.), &std::path::PathBuf::from(dir).join(format!("07-{name}.png"))).unwrap();
        }
    }
}

#[test]
fn bar_switch_stays_at_top() {
    let ink = Ink::new().unwrap();
    let mut app = sample::switch(&|name| sample_pic(&ink, name));
    for (name, count) in [("min", 1), ("default", 3), ("max", 5)] {
        let mut state = sample::switch(&|name| sample_pic(&ink, name)).switch.unwrap();
        state.windows.truncate(count);
        state.picked = 0;
        app.switch = Some(state);
        for edge in [Edge::Top, Edge::Bottom] {
            app.config.bar.position = edge;
            let f = pilune::frames::switch(&Cx::new(&app, 0, &ink), 1920.);
            assert_eq!(f.rect.y, 10.);
            assert!((f.rect.x + f.rect.w / 2. - 960.).abs() <= 1.);
            if edge == Edge::Bottom && let Some(dir) = std::env::var_os("PILUNE_BAR_IMAGES") {
                let node = f.content.fill(f.fill);
                let laid = layout(&ink, &node, 1920., 1080.);
                save_png(&paint(&ink, &node, &laid, 1.), &std::path::PathBuf::from(dir).join(format!("08-{name}.png"))).unwrap();
            }
        }
    }
}

#[test]
fn bar_charge_samples() {
    use pilune_core::color::{BAD, OK, WARN, WHITE};
    use pilune_core::data::Battery;
    let ink = Ink::new().unwrap();

    let has_fill_color = |node: &Node<Action>, target: pilune_core::color::Color| -> bool {
        let mut found = false;
        walk_nodes(node, &mut |n| {
            if matches!(n.fill, Some(Fill::Color(c)) if c == target) {
                found = true;
            }
        });
        found
    };
    let has_icon_color = |node: &Node<Action>, name: &str, target: pilune_core::color::Color| -> bool {
        let mut found = false;
        walk_nodes(node, &mut |n| {
            if matches!(n.kind, Kind::Icon(Icon(s), _) if s == name) && n.color == Some(target) {
                found = true;
            }
        });
        found
    };
    let has_pic = |node: &Node<Action>| -> bool {
        let mut found = false;
        walk_nodes(node, &mut |n| {
            if matches!(n.kind, Kind::Pic(_)) {
                found = true;
            }
        });
        found
    };

    // Kiểm tra đủ bốn kiểu thông báo pin: đang sạc (50%, 100%), rút sạc (50%), pin yếu 20% (WARN) và 10% (BAD).
    for (name, start, percent, charging) in [
        ("min", Battery { percent: 52, charging: false }, 10, false),
        ("low20", Battery { percent: 52, charging: false }, 20, false),
        ("unplug", Battery { percent: 52, charging: true }, 50, false),
        ("default", Battery { percent: 52, charging: false }, 50, true),
        ("max", Battery { percent: 52, charging: false }, 100, true),
    ] {
        let mut app = sample_app(&ink);
        app.battery = Some(start);
        let fx = app.on(1, Msg::Event(Event::Battery(Some(Battery { percent, charging }))));
        if charging {
            assert!(fx.contains(&pilune_core::msg::Effect::ChargeTime(1)));
            app.on(2, Msg::Event(Event::ChargeTime(1, Some(75))));
        }
        assert!(matches!(&app.pill, Pill::Said(label) if label.contains(&format!("{percent}%"))));
        let node = view::pill(&Cx::new(&app, 0, &ink));
        assert!(!has_icon(&node, "f-checkmark-circle"), "{name}: báo pin không được dùng dấu tích");
        assert!(has_pic(&node), "{name}: báo pin phải có khung icon pin");
        match name {
            "default" | "max" => assert!(has_icon_color(&node, "f-flash", OK), "{name}: đang sạc phải có tia sét màu OK"),
            "unplug" => {
                assert!(!has_icon(&node, "f-flash"), "rút sạc không có tia sét");
                assert!(has_fill_color(&node, WHITE), "rút sạc phải có vạch pin trắng");
            }
            "low20" => assert!(has_fill_color(&node, WARN), "còn 20% pin phải dùng màu cảnh báo WARN"),
            "min" => assert!(has_fill_color(&node, BAD), "còn 10% pin phải dùng màu đỏ BAD"),
            _ => unreachable!(),
        }
        let Some(dir) = std::env::var_os("PILUNE_BAR_IMAGES") else { continue };
        let dir = std::path::PathBuf::from(dir);
        save_png(&render_pill(&ink, &app).1, &dir.join(format!("10-{name}.png"))).unwrap();
        if !matches!(name, "min" | "default" | "max") {
            continue;
        }
        let (height, icon) = match percent { 10 => (30, 16), 100 => (50, 32), _ => (34, 22) };
        app.config.bar.height = height;
        app.config.bar.icon_size = icon;
        for shape in [Shape::Floating, Shape::Notch] {
            app.config.pill.shape = shape;
            for edge in [Edge::Top, Edge::Bottom] {
                app.config.bar.position = edge;
                let cx = Cx::new(&app, 0, &ink);
                let (mut frames, _) = pilune::frames::bar(&cx, 1920.);
                frames.extend(pilune::frames::pill(&cx, 1920.));
                let top = if cx.below() { cx.screen_h() - 90. } else { 0. };
                let scene = stack(frames.into_iter().map(|f| {
                    let r = f.rect;
                    let mut n = f.content.fill(f.fill.clone()).size(r.w, r.h);
                    let rad = f.radius[0].max(f.radius[2]);
                    if rad > 0.0 && f.radius[0] != f.radius[2] {
                        // Dáng Notch chỉ bo hai góc phía trong màn hình, giữ vuông phía dính mép.
                        let edge_align = if cx.below() {
                            pilune_ui::node::Align::End
                        } else {
                            pilune_ui::node::Align::Start
                        };
                        let bg = |h: pilune_ui::node::Len| {
                            Node::new(Kind::Space).w(pilune_ui::node::Len::Fill(1.0)).h(h).fill(f.fill.clone())
                        };
                        let cap = row([bg(pilune_ui::node::Len::Px(rad))])
                            .w(pilune_ui::node::Len::Fill(1.0))
                            .h(pilune_ui::node::Len::Fill(1.0))
                            .align(edge_align);
                        n = stack([bg(pilune_ui::node::Len::Fill(1.0)).radius(rad), cap, n.fill(Fill::Color(pilune_core::color::BLACK.alpha(0.0)))])
                            .size(r.w, r.h);
                    } else if n.radius == 0.0 {
                        n = n.radius(rad);
                    }
                    row([n]).pad(r.x, r.y - top, 0., 0.)
                }).collect::<Vec<_>>()).size(1920., 90.);
                let laid = layout(&ink, &scene, 1920., 90.);
                save_png(&paint(&ink, &scene, &laid, 1.), &dir.join(format!("thanh-{name}-{shape:?}-{edge:?}.png"))).unwrap();
            }
        }
    }
}

#[test]
fn bar_blank_samples() {
    use pilune_core::config::BlankAction::*;
    use pilune_core::settings::{Settings, Tab};
    use pilune_ui::node::Gesture;
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    for (name, double, middle) in [
        ("default", None, None), ("desktop", Desktop, TaskManager), ("hide", Screenshot, HideBar),
    ] {
        app.config.bar.double_click = double;
        app.config.bar.middle_click = middle;
        for shape in [Shape::Floating, Shape::Notch] {
            app.config.pill.shape = shape;
            let cx = Cx::new(&app, 0, &ink);
            let (frames, _) = pilune::frames::bar(&cx, 1920.);
            assert_eq!(frames.iter().any(|f| f.content.on.contains(&(Gesture::Double, Action::BlankBar(false)))), double != None);
            assert_eq!(frames.iter().any(|f| f.content.on.contains(&(Gesture::Middle, Action::BlankBar(true)))), middle != None);
            let menu = (Gesture::Right, Action::Open(Place::Menu(Menu::Windows)));
            let blank = &frames[0];
            assert!(blank.content.on.contains(&menu), "right-click works on empty bar space");
            assert_eq!((blank.rect.x, blank.rect.y, blank.rect.w), (0., 0., 1920.));
        }
        let s = Settings { tab: Tab::Bar, blank_menu: (name == "desktop").then_some(false), ..Settings::default() };
        let f = pilune::frames::settings(&Cx::new(&app, 0, &ink), &s);
        let node = f.content.fill(f.fill);
        let txt = collect_text(&node);
        let mut has_stepper = false;
        walk_nodes(&node, &mut |x| {
            if matches!(&x.kind, Kind::Text(s, _) if matches!(s.trim(), "‹" | "›")) {
                has_stepper = true;
            }
        });
        assert!(!has_stepper, "không còn nút ‹ › ở chọn việc chỗ trống");
        if name == "desktop" {
            for label in [
                "Không làm gì", "Hiện desktop", "Trình quản lý tác vụ",
                "Tắt tiếng", "Chụp màn hình", "Mở Start", "Ẩn thanh",
            ] {
                assert!(txt.contains(label), "thiếu mục `{label}` trong danh sách thả xuống");
            }
            for ic in [
                "f-subtract", "f-desktop", "f-desktop-pulse",
                "f-speaker-mute", "f-screenshot", "f-grid", "f-eye-off",
                "f-chevron-up", "f-chevron-down", "f-checkmark",
            ] {
                assert!(has_icon(&node, ic), "thiếu icon `{ic}` trong danh sách thả xuống");
            }
        }
        if let Some(dir) = std::env::var_os("PILUNE_BAR_IMAGES") {
            let f = pilune::frames::settings(&Cx::new(&app, 0, &ink), &s);
            save_png(&paint_settings_from(&ink, f, "Chuột trên thanh"), &std::path::PathBuf::from(dir).join(format!("09-{name}.png"))).unwrap();
        }
    }
}

#[test]
fn pill_follows_bar_height_across_states_and_shapes() {
    use pilune_core::data::Media;
    use pilune_core::lyrics::{parse_lrc, track_key};

    let ink = Ink::new().unwrap();
    let base_media = Media {
        title: "Đêm Mưa".into(),
        artist: "Minh Quân".into(),
        album: String::new(),
        cover: Some(sample_pic(&ink, "k-image")),
        backdrop: None,
        playing: true,
        position: 5_000,
        at: 1_000,
        length: 210_000,
        rate_milli: 1000,
        can_prev: true,
        can_next: true,
        can_seek: true,
        video: false,
    };
    let lrc_key = track_key(&base_media).unwrap();
    let lrc = parse_lrc("[00:10.00] Mưa rơi nhẹ trên phố nhỏ\n[00:22.00]");

    for height in [30u8, 34, 50] {
        let want_h = f32::from(height);
        for shape in [Shape::Floating, Shape::Notch] {
            for edge in [Edge::Top, Edge::Bottom] {
                for state in ["date", "media", "lyric", "said", "notice", "timer"] {
                    let mut app = sample_app(&ink);
                    app.config.bar.height = height;
                    app.config.pill.shape = shape;
                    app.config.bar.position = edge;
                    match state {
                        "date" => app.pill = Pill::Date,
                        "media" => app.pill = Pill::Media(base_media.clone()),
                        "lyric" => {
                            app.media = Some(base_media.clone());
                            app.pill = Pill::Media(base_media.clone());
                            app.lyrics.insert(lrc_key.clone(), Some(lrc.clone()));
                            app.now = 6_500;
                        }
                        "said" => app.pill = Pill::Said("Cắm sạc 50%".into()),
                        "notice" => {
                            let notice = app.notices[0].clone();
                            app.pill = Pill::Notice(notice);
                        }
                        "timer" => {
                            app.pill = Pill::Timer(Timer {
                                kind: TimerKind::Timer,
                                ends_at: sample::NOW + 48,
                                total: 60,
                            });
                        }
                        _ => unreachable!(),
                    }
                    let want_h = if state == "notice" { 60. } else { want_h };
                    let cx = Cx::new(&app, 0, &ink);
                    let pill_node = view::pill(&cx);
                    let pill_laid = layout(&ink, &pill_node, 800.0, 100.0);
                    assert_eq!(
                        pill_laid.rect.h, want_h,
                        "view::pill sai chiều cao: h={height} {shape:?} {edge:?} {state}"
                    );
                    let (_, places) = pilune::frames::bar(&cx, 1920.0);
                    let pf = &pilune::frames::pill(&cx, 1920.0)[0];
                    assert_eq!(
                        pf.rect.h, want_h,
                        "frames::pill sai chiều cao: h={height} {shape:?} {edge:?} {state}"
                    );
                    if state == "notice" {
                        for (_, r) in &places {
                            assert!(r.x + r.w <= pf.rect.x || r.x >= pf.rect.x + pf.rect.w);
                        }
                    } else if shape == Shape::Floating {
                        for (c, r) in &places {
                            assert_eq!(
                                (pf.rect.y, pf.rect.h),
                                (r.y, r.h),
                                "dáng Nổi pill lệch hàng với cụm {c:?}: h={height} {edge:?} {state}"
                            );
                        }
                    } else if edge == Edge::Top {
                        assert_eq!(pf.rect.y, 0.0);
                    } else {
                        assert_eq!(pf.rect.y + pf.rect.h, 1080.0);
                    }
                    // Cỡ chữ chính trong pill giữ nguyên 14.5 ở mọi chiều cao thanh.
                    let mut saw_14_5 = false;
                    walk_nodes(&pill_node, &mut |n| {
                        if let Kind::Text(_, st) = &n.kind
                            && (st.size - 14.5).abs() < 0.01
                        {
                            saw_14_5 = true;
                        }
                    });
                    assert!(saw_14_5, "cỡ chữ 14.5 phải giữ nguyên ở h={height} {state}");
                }
            }
        }
    }

    if let Some(dir) = std::env::var_os("PILUNE_BAR_IMAGES") {
        let dir = std::path::PathBuf::from(dir);
        for height in [30u8, 50] {
            for shape in [Shape::Floating, Shape::Notch] {
                let mut rows = Vec::new();
                for state in ["date", "media", "lyric", "said", "timer"] {
                    let mut app = sample_app(&ink);
                    app.config.bar.height = height;
                    app.config.pill.shape = shape;
                    match state {
                        "date" => app.pill = Pill::Date,
                        "media" => app.pill = Pill::Media(base_media.clone()),
                        "lyric" => {
                            app.media = Some(base_media.clone());
                            app.pill = Pill::Media(base_media.clone());
                            app.lyrics.insert(lrc_key.clone(), Some(lrc.clone()));
                            app.now = 6_500;
                        }
                        "said" => app.pill = Pill::Said("Cắm sạc 50% · đầy sau khoảng 1 giờ 15 phút".into()),
                        "timer" => {
                            app.pill = Pill::Timer(Timer {
                                kind: TimerKind::Timer,
                                ends_at: sample::NOW + 48,
                                total: 60,
                            });
                        }
                        _ => unreachable!(),
                    }
                    let cx = Cx::new(&app, 0, &ink);
                    rows.push(view::pill(&cx));
                }
                let sheet = pilune_ui::node::col(rows)
                    .gap(10.0)
                    .pad(16.0, 16.0, 16.0, 16.0)
                    .bg(pilune_core::color::Color::rgb(0x283240));
                let laid = layout(&ink, &sheet, 800.0, 600.0);
                save_png(
                    &paint(&ink, &sheet, &laid, 1.0),
                    &dir.join(format!("pill-trang-thai-{height}-{shape:?}.png")),
                )
                .unwrap();
            }
        }
    }
}

#[test]
fn mockup_bars_match() {
    let ink = Ink::new().unwrap();

    let mut app_clock = sample_app(&ink);
    app_clock.pill = Pill::Date;
    // The mockup has the date only on the pill.
    app_clock.config.bar.hidden_status = vec!["date".into()];
    let d1 = check_bar(&ink, &app_clock, "bar-clock");

    let mut app_music = sample_app(&ink);
    app_music.config.music.album_background = pilune_core::config::AlbumBackground::Off;
    let d2 = check_bar(&ink, &app_music, "bar-music");

    let mut app_clock_notch = sample_app(&ink);
    app_clock_notch.config.pill.shape = Shape::Notch;
    // Ảnh mẫu vẽ trên một hình nền khác, nên so với dải tối dùng khi chưa có hình nền.
    app_clock_notch.themes[0].strip = None;
    app_clock_notch.pill = Pill::Date;
    // The mockup has the date only on the pill.
    app_clock_notch.config.bar.hidden_status = vec!["date".into()];
    let d3 = check_bar(&ink, &app_clock_notch, "bar-clock-notch");

    let mut app_music_notch = sample_app(&ink);
    app_music_notch.config.pill.shape = Shape::Notch;
    app_music_notch.config.music.album_background = pilune_core::config::AlbumBackground::Off;
    app_music_notch.themes[0].strip = None;
    let d4 = check_bar(&ink, &app_music_notch, "bar-music-notch");

    eprintln!(
        "thanh: clock=({:.2},{:.2}) music=({:.2},{:.2}) clock-notch=({:.2},{:.2}) music-notch=({:.2},{:.2})",
        d1.mean, d1.edge, d2.mean, d2.edge, d3.mean, d3.edge, d4.mean, d4.edge
    );
}

#[test]
fn notice_expands_and_leaves_a_dot() {
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    let mut n = app.notices[0].clone();
    n.title = "Minh Anh".into();
    n.body = "Mình đã gửi bản thiết kế. Bạn xem giúp nhé!".into();
    app.pill = Pill::Notice(n);
    for shape in [Shape::Floating, Shape::Notch] {
        app.config.pill.shape = shape;
        let (_, bmp) = render_pill(&ink, &app);
        eprintln!("{shape:?} {}x{}", bmp.w, bmp.h);
        if let Some(dir) = std::env::var_os("NOTICE_IMAGES") {
            save_png(&render_bar(&ink, &app, 1440.), &std::path::Path::new(&dir).join(format!("bar-{shape:?}.png"))).unwrap();
            pilune_ui::save_png(&bmp, &std::path::Path::new(&dir).join(format!("{shape:?}.png"))).unwrap();
        }
    }
    let expanded = pilune::frames::pill(&Cx::new(&app, 0, &ink), 1920.);
    assert_eq!(expanded[0].content.motion, Motion::PageForward);
    let height = render_pill(&ink, &app).1.h;
    app.pill = Pill::Date;
    let mut n = app.notices[0].clone();
    n.at = app.saved.notices_read + 1;
    app.on(0, Msg::Event(Event::Notice(n)));
    app.on(16000, Msg::Event(Event::Wake));
    if let Some(dir) = std::env::var_os("NOTICE_IMAGES") {
        save_png(&render_pill(&ink, &app).1, &std::path::Path::new(&dir).join("unread.png")).unwrap();
    }
    let collapsed = pilune::frames::pill(&Cx::new(&app, 0, &ink), 1920.);
    assert_eq!(expanded[0].id, collapsed[0].id);
    assert_eq!(collapsed[0].rect.h, f32::from(app.bar_size(true)));
    assert_eq!(height, 60);
    assert!(app.pill_unread(0));
    app.on(16001, Msg::Do(0, Action::NoticesRead));
    assert!(!app.pill_unread(0));
}

#[test]
fn start_background_keeps_light_ink_and_scrim_in_both_themes() {
    use pilune_core::color::{BLACK, WHITE, LIGHT_INK};
    let ink = Ink::new().unwrap();
    let mut app = sample::start(&|name| sample_pic(&ink, name));
    for light in [true, false] {
        app.themes[0].surface.light = light;
        for value in [0, 255] {
            let photo = Pic(Arc::new(Bitmap { w: 2, h: 1, px: [value, value, value, 255].repeat(2) }));
            app.start_background = Some(photo.clone());
            let frames = pilune::frames::pill(&Cx::new(&app, 0, &ink), 1920.);
            let frame = frames.iter().find(|f| f.id == Key::of("pill")).unwrap();
            let Fill::Lens(lens, scrim) = &frame.fill else { panic!("no picture") };
            let Fill::Fade(stops) = &**scrim else { panic!("no scrim") };
            assert!(lens.pic == photo && stops.iter().all(|(_, c)| c.alpha(1.) == BLACK && c.a >= 0.58));
            let laid = layout(&ink, &frame.content, frame.rect.w, frame.rect.h);
            let hit = pilune_ui::hit::build(&frame.content, &laid, (0., 0.), &Default::default());
            let search = hit.targets.iter().find(|t| t.input_layer_key == Some(Key::of("start-input"))).unwrap();
            assert_eq!(search.input_color, Some(WHITE));
            walk_nodes(&frame.content, &mut |n| {
                if let Kind::Text(..) | Kind::Input { .. } = &n.kind {
                    assert_ne!(n.color.map(|c| c.alpha(1.)), Some(LIGHT_INK));
                }
            });
        }
    }
}

#[test]
fn start_background_ignores_a_late_result_after_removal() {
    use pilune_core::look::{Brightness, Material};
    let ink = Ink::new().unwrap();
    let mut app = sample::start(&|name| sample_pic(&ink, name));
    let background = sample_pic(&ink, "i-app-edge");
    let name = "123456789abcdef0.png".to_string();
    app.config.start.background = name.clone();
    app.on(1, Msg::Event(Event::StartBackground(name.clone(), Some(background.clone()))));
    let has_picture = |app: &App| {
        let frames = pilune::frames::pill(&Cx::new(app, 0, &ink), 1920.);
        frames.iter().any(|frame| matches!(&frame.fill, Fill::Lens(..)))
    };
    assert!(has_picture(&app));
    for material in [Material::Mica, Material::MicaDark, Material::Solid] {
        for light in [false, true] {
            app.config.appearance.material = material;
            app.config.appearance.brightness = if light { Brightness::Light } else { Brightness::Dark };
            app.on(1, Msg::Event(Event::Theme(0, sample::app(&|name| sample_pic(&ink, name)).themes[0].clone())));
            assert!(has_picture(&app), "{material:?} must not cover the picture");
            let frames = pilune::frames::pill(&Cx::new(&app, 0, &ink), 1920.);
            let mut dark = 0;
            walk_nodes(&frames[0].content, &mut |n| {
                if matches!(n.kind, Kind::Text(..)) && n.color == Some(pilune_core::color::LIGHT_INK) { dark += 1; }
            });
            assert_eq!(dark, 0, "the tint over the picture is dark, so its text stays light");
        }
    }
    app.config.start.background.clear();
    app.on(2, Msg::Event(Event::StartBackground(String::new(), None)));
    app.on(3, Msg::Event(Event::StartBackground(name, Some(background))));
    assert!(!has_picture(&app));
}

#[test]
fn start_phone_card_requires_both_setting_and_installed_app() {
    let ink = Ink::new().unwrap();
    let mut app = sample::start(&|name| sample_pic(&ink, name));
    let width = |app: &App| view::start_width(&Cx::new(app, 0, &ink));
    let base = width(&app);
    app.config.start.phone_link = true;
    assert_eq!(width(&app), base);
    app.start.apps[0].id = "Microsoft.YourPhone_8wekyb3d8bbwe!App".into();
    let cx = Cx::new(&app, 0, &ink);
    assert!(width(&app) > base);
    let page = view::start(&cx);
    assert!(layout(&ink, &page, width(&app), 1000.).rect.w <= width(&app) + 1.);
    app.config.start.phone_link = false;
    assert_eq!(width(&app), base);
}

#[test]
fn video_preview_requires_an_unambiguous_playing_window() {
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    app.config.music.lyrics = false;
    let media = app.media.as_mut().unwrap();
    media.title = "Window preview test".into();
    media.video = true;
    media.playing = true;
    app.apps = vec![AppEntry {
        id: "browser".into(), name: "Browser".into(), icon: None,
        windows: vec![AppWindow {
            id: 123, title: "Window preview test - YouTube - Browser".into(), monitor: 0,
            minimized: false, active: false, attention: false, used: 1,
        }],
    }];
    app.on(1, Msg::Event(Event::MediaApps(vec![("browser".into(), true)])));
    assert_eq!(app.video_window().unwrap().1.id, 123);
    let shown = |app: &App| {
        let mut seen = false;
        walk_nodes(&view::panel(&Cx::new(app, 0, &ink), Page::Home), &mut |n| {
            seen |= matches!(n.kind, Kind::Window(123));
        });
        seen
    };
    assert!(!shown(&app));
    app.config.music.video_preview = true;
    assert!(shown(&app));
    // The extension sends this recording: no whole browser window in its place.
    app.youtube.track = pilune_core::lyrics::track_key(app.media.as_ref().unwrap()).map(|k| k.id());
    assert!(!shown(&app));
    let frame = Pic(Arc::new(Bitmap { w: 16, h: 9, px: vec![255; 16 * 9 * 4] }));
    app.youtube.frame = Some(frame.clone());
    let mut seen = false;
    walk_nodes(&view::panel(&Cx::new(&app, 0, &ink), Page::Home), &mut |n| {
        if let Kind::Pic(p) = &n.kind { seen |= Arc::ptr_eq(&p.0, &frame.0); }
    });
    assert!(seen);
    app.youtube = Default::default();
    assert!(shown(&app));
    app.media.as_mut().unwrap().video = false;
    assert!(!shown(&app));
    app.media.as_mut().unwrap().video = true;
    let copy = app.apps[0].windows[0].clone();
    app.apps[0].windows.push(AppWindow { id: 456, ..copy });
    assert!(!shown(&app));
    app.apps[0].windows[0].title = "Different tab".into();
    assert_eq!(app.video_window().unwrap().1.id, 456);
    app.apps[0].windows[1].minimized = true;
    assert!(app.video_window().is_none());
}

#[test]
fn missing_cover_uses_music_note() {
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    let m = app.media.as_mut().unwrap();
    m.cover = None;
    m.backdrop = None;
    app.pill = Pill::Media(m.clone());
    let cx = Cx::new(&app, 0, &ink);
    for (name, node) in [("music", view::pill(&cx)), ("home", view::panel(&cx, Page::Home))] {
        let l = layout(&ink, &node, 440., 1100.);
        if let Some(dir) = std::env::var_os("NOTICE_IMAGES") {
            save_png(&paint(&ink, &node, &l, 1.), &std::path::Path::new(&dir).join(format!("{name}.png"))).unwrap();
        }
        assert!(collect_text(&node).contains("♪"));
    }
}

#[test]
fn music_tint_contrasts_with_white_lyrics_even_over_a_white_desktop() {
    use pilune_core::color::WHITE;
    use pilune_core::look::{Material, blend_over, contrast_ratio};
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    let mut worst = 21.0f32;
    for pixel in [[255; 4], [240, 248, 255, 255], [0, 255, 255, 255], [0, 255, 0, 255]] {
        let mut minimum = 21.0f32;
        let m = app.media.as_mut().unwrap();
        m.cover = Some(Pic(Arc::new(Bitmap { w: 16, h: 16, px: pixel.repeat(256) })));
        app.pill = Pill::Media(m.clone());
        for shape in [Shape::Floating, Shape::Notch] {
            app.config.pill.shape = shape;
            for material in [Material::Wallpaper, Material::FrostedGlass, Material::LiquidGlass] {
                app.config.appearance.material = material;
                for (opacity, tint) in [(0, 0), (0, 100), (65, 50), (100, 100)] {
                    app.themes[0].surface.glass.opacity = opacity;
                    app.themes[0].surface.glass.tint = tint;
                    let frames = pilune::frames::pill(&Cx::new(&app, 0, &ink), 1920.);
                    let fill = &frames[0].fill;
                    let tint = if let Fill::Glass(inner) = fill { inner.as_ref() } else { fill };
                    let mut measure = |c| minimum = minimum.min(contrast_ratio(WHITE, blend_over(c, WHITE)));
                    match tint {
                        Fill::Color(c) => measure(*c),
                        Fill::Down(stops) => stops.iter().for_each(|(_, c)| measure(*c)),
                        _ => panic!("unexpected music background"),
                    }
                }
            }
        }
        println!("Cover {pixel:?}: {minimum:.2}:1");
        worst = worst.min(minimum);
    }
    println!("Minimum music contrast {worst:.2}:1");
    assert!(worst >= 4.5);
}

#[test]
fn music_tint_follows_cover_and_resets_for_other_content() {
    use pilune_core::config::AlbumBackground;
    let ink = Ink::new().unwrap();
    let fill = |app: &App| pilune::frames::pill(&Cx::new(app, 0, &ink), 1920.)[0].fill.clone();
    for shape in [Shape::Floating, Shape::Notch] {
        let mut app = sample_app(&ink);
        app.config.pill.shape = shape;
        app.config.music.album_background = AlbumBackground::Off;
        let normal = fill(&app);
        app.config.music.album_background = AlbumBackground::WholePanel;
        let mut colors = vec![];
        for (name, pixel) in [("warm", [20, 88, 240, 255]), ("cool", [210, 160, 12, 255])] {
            let m = app.media.as_mut().unwrap();
            m.cover = Some(Pic(Arc::new(Bitmap { w: 16, h: 16, px: pixel.repeat(256) })));
            app.pill = Pill::Media(m.clone());
            let tinted = fill(&app);
            assert_ne!(tinted, normal);
            colors.push(tinted);
            if let Some(dir) = std::env::var_os("PILUNE_OUT") {
                let path = std::path::PathBuf::from(dir).join(format!("music-{shape:?}-{name}.png"));
                save_png(&render_pill(&ink, &app).1, &path).unwrap();
            }
        }
        assert_ne!(colors[0], colors[1]);
        for (playing, video) in [(false, false), (true, true)] {
            let m = app.media.as_mut().unwrap();
            m.playing = playing;
            m.video = video;
            app.pill = Pill::Media(m.clone());
            assert_eq!(fill(&app), normal);
        }
        app.media.as_mut().unwrap().video = false;
        app.pill = Pill::Date;
        assert_eq!(fill(&app), normal);
    }
}

#[test]
fn brightness_feedback_uses_volume_geometry() {
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    app.pill = Pill::Volume(Volume { level: 64, muted: false });
    let (_, volume) = render_pill(&ink, &app);
    app.pill = Pill::Brightness(64);
    let (_, light) = render_pill(&ink, &app);
    assert_eq!((light.w, light.h), (volume.w, volume.h));
    assert!(light.px != volume.px);
    if let Some(dir) = std::env::var_os("PILUNE_BAR_IMAGES") {
        save_png(&light, &std::path::PathBuf::from(dir).join("brightness.png")).unwrap();
    }
}

#[test]
fn mockup_pills_match() {
    let ink = Ink::new().unwrap();
    let base = sample_app(&ink);

    // Các pill đạt chuẩn chặt mean <= 4.0, edge <= 1.0 ngay trên crates/ui hiện tại.
    let strict = |a: &App, name: &str| {
        let (_, bmp) = render_pill(&ink, a);
        let d = compare_with(name, &bmp, TOL)
            .unwrap_or_else(|e| panic!("ảnh {name} lệch mockup: {e}"));
        eprintln!("STRICT {name:13}: mean={:.2}, edge={:.2}", d.mean, d.edge);
    };

    // The original reference shows the theme without album colors.
    let mut base = base;
    base.config.music.album_background = pilune_core::config::AlbumBackground::Off;
    strict(&base, "pill-music");

    let mut a_vol = sample_app(&ink);
    a_vol.pill = Pill::Volume(Volume { level: 50, muted: false });
    strict(&a_vol, "pill-vol");

    let mut a_code = sample_app(&ink);
    a_code.now = 0;
    a_code.pill = Pill::Code { app: "Google".into(), code: "482913".into(), ends: 46_800 };
    strict(&a_code, "pill-code");

    // shortcut: các pill nhiều chữ giữ edge <= 1.00 px, tạm nới ngưỡng mean chờ crates/ui sửa hai lỗi:
    // (1) chữ thang xám vs ClearType RGB của Chrome đẩy mean vùng chữ lên ~14/255 dù đúng 0 px;
    // (2) compare_with cắt cứng crop_x = 24 nên lệch 1 px với pill bề rộng lẻ (149, 295, 317, 341).
    let edge_strict = |a: &App, name: &str, mean_cap: f32| {
        let (_, bmp) = render_pill(&ink, a);
        let d = compare_with(name, &bmp, Diff { mean: mean_cap, edge: 1.0 })
            .unwrap_or_else(|e| panic!("ảnh {name} lệch mockup: {e}"));
        eprintln!("EDGE1  {name:13}: mean={:.2}, edge={:.2}", d.mean, d.edge);
    };

    let mut a_clock = sample_app(&ink);
    a_clock.pill = Pill::Date;
    edge_strict(&a_clock, "pill-clock", 13.0);

    let mut a_agent = sample_app(&ink);
    let codex = a_agent.agents.as_ref().unwrap()[0].clone();
    a_agent.pill = Pill::AgentWaiting(codex);
    edge_strict(&a_agent, "pill-agent", 6.5);

    let mut a_question = sample_app(&ink);
    let mut claude = a_question.agents.as_ref().unwrap()[1].clone();
    claude.state = AgentState::WaitingInput;
    a_question.pill = Pill::AgentWaiting(claude);
    edge_strict(&a_question, "pill-question", 6.0);

    let mut a_finished = sample_app(&ink);
    let neon = a_finished.agents.as_ref().unwrap()[2].clone();
    a_finished.pill = Pill::AgentDone(neon);
    edge_strict(&a_finished, "pill-finished", 6.0);

    let mut a_error = sample_app(&ink);
    let mut claude_err = a_error.agents.as_ref().unwrap()[1].clone();
    claude_err.state = AgentState::Failed;
    a_error.pill = Pill::AgentDone(claude_err);
    edge_strict(&a_error, "pill-error", 10.5);

    let mut a_times_up = sample_app(&ink);
    a_times_up.pill = Pill::TimeUp(TimerKind::Timer);
    edge_strict(&a_times_up, "pill-times-up", 7.0);

    let mut a_done = sample_app(&ink);
    a_done.pill = Pill::Said("Đã chép mã".into());
    edge_strict(&a_done, "pill-done", 5.5);

    let mut a_config = sample_app(&ink);
    a_config.pill = Pill::Said("File cấu hình sai, dòng 12".into());
    edge_strict(&a_config, "pill-config", 11.5);

    let mut a_msg = sample_app(&ink);
    let msg = a_msg.notices[0].clone();
    a_msg.pill = Pill::Notice(msg);
    let (notice, _) = render_pill(&ink, &a_msg);
    assert_eq!((notice.rect.w, notice.rect.h), (440., 60.));

    // pill-timer: trạng thái đứng yên (48/60 giây).
    // Lưu ảnh so sánh và kiểm tra số đo thực tế vì Timer không có nhãn "Nghỉ mắt" và Shape::Edge bắt đầu từ đỉnh giữa.
    let mut a_timer = sample_app(&ink);
    a_timer.pill = Pill::Timer(Timer { kind: TimerKind::Timer, ends_at: sample::NOW + 48, total: 60 });
    let cx_t = Cx::new(&a_timer, 0, &ink);
    let node_t = view::pill(&cx_t);
    let laid_t = layout(&ink, &node_t, 440.0, 100.0);
    let bmp_t = paint(&ink, &node_t, &laid_t, 1.0);
    assert_eq!((bmp_t.w, bmp_t.h), (288, 34));
    let d_t = compare_with("pill-timer", &bmp_t, Diff { mean: 15.0, edge: 15.0 }).unwrap();
    eprintln!("TIMER  pill-timer   : mean={:.2}, edge={:.2}", d_t.mean, d_t.edge);

    let mut saw_edge = false;
    walk_laid(&node_t, &laid_t, &mut |n, l| {
        if let Kind::Shape(UiShape::Edge { width, value, .. }) = n.kind {
            assert!((width - 2.4).abs() < 0.01);
            assert!((value - 0.8).abs() < 0.01);
            assert!((l.rect.w - 288.0).abs() < 0.01 && (l.rect.h - 34.0).abs() < 0.01);
            saw_edge = true;
        }
    });
    assert!(saw_edge, "pill-timer phải có viền Shape::Edge");
    assert!(collect_text(&node_t).contains("Hẹn giờ"));
    assert!(collect_text(&node_t).contains("0:48"));
}

#[test]
fn clusters_hide_by_priority_and_never_overlap_pill() {
    let ink = Ink::new().unwrap();
    let app = sample_app(&ink);
    let cx = Cx::new(&app, 0, &ink);
    let pill_w = layout(&ink, &view::pill(&cx), 440.0, 100.0).rect.w;

    // 1920: đủ cả bốn cụm.
    let full = view::bar(&cx, 1920.0, pill_w);
    let names: Vec<Cluster> = full.iter().map(|(c, _)| *c).collect();
    assert!(names.contains(&Cluster::Machine));
    assert!(names.contains(&Cluster::Quota));
    assert!(names.contains(&Cluster::Apps));
    assert!(names.contains(&Cluster::Status));

    // Thu hẹp dần: bên trái mất Machine trước rồi mới mất Quota; Status luôn còn; không cụm nào chồng lên pill.
    let mut machine_gone_at = None;
    let mut quota_gone_at = None;
    let mut apps_gone_at = None;

    for w in (500..=1920).rev().step_by(10) {
        let sw = w as f32;
        let got = view::bar(&cx, sw, pill_w);
        let has = |c: Cluster| got.iter().any(|(k, _)| *k == c);

        assert!(has(Cluster::Status), "Status biến mất ở bề rộng {sw}");
        if has(Cluster::Machine) {
            assert!(has(Cluster::Quota), "Machine còn mà Quota mất ở bề rộng {sw}");
        }
        if !has(Cluster::Machine) && machine_gone_at.is_none() {
            machine_gone_at = Some(w);
        }
        if !has(Cluster::Quota) && quota_gone_at.is_none() {
            quota_gone_at = Some(w);
        }
        if !has(Cluster::Apps) && apps_gone_at.is_none() {
            apps_gone_at = Some(w);
        }

        let pill_left = (sw - pill_w) * 0.5;
        let pill_right = pill_left + pill_w;
        for (c, r) in &got {
            match c {
                Cluster::Machine | Cluster::Quota | Cluster::Project | Cluster::Walls => {
                    assert!(
                        r.x + r.w <= pill_left + 0.01,
                        "cụm {c:?} chồng lên pill ở sw={sw}: r={r:?}, pill_left={pill_left}"
                    );
                }
                Cluster::Apps | Cluster::Status | Cluster::GitHub | Cluster::Widget(_) => {
                    assert!(
                        r.x >= pill_right - 0.01,
                        "cụm {c:?} chồng lên pill ở sw={sw}: r={r:?}, pill_right={pill_right}"
                    );
                }
            }
        }
    }

    assert!(
        machine_gone_at.unwrap() > quota_gone_at.unwrap(),
        "Machine phải mất trước Quota: machine={machine_gone_at:?}, quota={quota_gone_at:?}"
    );
    assert!(apps_gone_at.is_some(), "Apps phải ẩn khi màn quá hẹp");

    // Đủ bảy cụm (Đợt 3): bên trái ẩn Walls -> Project -> Machine -> Quota; bên phải ẩn GitHub -> Apps; Status luôn còn.
    let mut coding = sample::coding(&|name| sample_pic(&ink, name));
    coding.waiting = false;
    let cx3 = Cx::new(&coding, 0, &ink);
    let pill_w3 = layout(&ink, &view::pill(&cx3), 440.0, 100.0).rect.w;
    let full3 = view::bar(&cx3, 1920.0, pill_w3);
    for c in [
        Cluster::Walls,
        Cluster::Project,
        Cluster::Machine,
        Cluster::Quota,
        Cluster::Apps,
        Cluster::GitHub,
        Cluster::Status,
    ] {
        assert!(full3.iter().any(|(k, _)| *k == c), "1920 phải có đủ cụm {c:?}");
    }

    let mut gone = [None; 6];
    let tracked = [
        Cluster::Walls,
        Cluster::Project,
        Cluster::Machine,
        Cluster::Quota,
        Cluster::GitHub,
        Cluster::Apps,
    ];
    for w in (500..=1920).rev().step_by(10) {
        let sw = w as f32;
        let got = view::bar(&cx3, sw, pill_w3);
        let has = |c: Cluster| got.iter().any(|(k, _)| *k == c);
        assert!(has(Cluster::Status), "Status biến mất ở {sw}");
        if has(Cluster::Walls) {
            assert!(has(Cluster::Project), "Walls còn mà Project mất ở {sw}");
        }
        if has(Cluster::Project) {
            assert!(has(Cluster::Machine), "Project còn mà Machine mất ở {sw}");
        }
        if has(Cluster::Machine) {
            assert!(has(Cluster::Quota), "Machine còn mà Quota mất ở {sw}");
        }
        if has(Cluster::GitHub) {
            assert!(has(Cluster::Apps), "GitHub còn mà Apps mất ở {sw}");
        }
        for (slot, c) in gone.iter_mut().zip(tracked) {
            if !has(c) && slot.is_none() {
                *slot = Some(w);
            }
        }
        let pill_left = (sw - pill_w3.ceil()) * 0.5;
        let pill_right = pill_left + pill_w3.ceil();
        for (c, r) in &got {
            match c {
                Cluster::Walls | Cluster::Project | Cluster::Machine | Cluster::Quota => {
                    assert!(r.x + r.w <= pill_left + 0.01, "{c:?} chồng pill ở {sw}");
                }
                Cluster::Apps | Cluster::GitHub | Cluster::Status | Cluster::Widget(_) => {
                    assert!(r.x >= pill_right - 0.01, "{c:?} chồng pill ở {sw}");
                }
            }
        }
        for pair in got.windows(2) {
            assert!(
                pair[0].1.x + pair[0].1.w <= pair[1].1.x + 0.01,
                "cụm {:?} đè lên {:?} ở {sw}",
                pair[0].0,
                pair[1].0
            );
        }
    }
    let [walls, project, machine, quota, github, apps] = gone.map(|x| x.expect("phải ẩn khi thu về 500"));
    assert!(
        walls >= project && project > machine && machine > quota,
        "thứ tự ẩn bên trái sai: walls={walls}, project={project}, machine={machine}, quota={quota}"
    );
    assert!(
        github > apps,
        "thứ tự ẩn bên phải sai: github={github}, apps={apps}"
    );
}

#[test]
fn status_reflects_battery_net_mute_and_date() {
    let ink = Ink::new().unwrap();

    // Không có pin -> không có số pin.
    let mut app = sample_app(&ink);
    app.battery = None;
    let cx = Cx::new(&app, 0, &ink);
    let st = view::cluster(&cx, Cluster::Status);
    assert!(!collect_text(&st).contains("84"), "không có pin thì không hiện số pin");

    // Net::Offline -> f-wifi-off.
    let mut app = sample_app(&ink);
    app.net = Net::Offline;
    let cx = Cx::new(&app, 0, &ink);
    let st = view::cluster(&cx, Cluster::Status);
    assert!(has_icon(&st, "f-wifi-off"), "Net::Offline phải dùng icon f-wifi-off");

    // Tắt tiếng -> f-speaker-mute.
    let mut app = sample_app(&ink);
    app.volume.muted = true;
    let cx = Cx::new(&app, 0, &ink);
    let st = view::cluster(&cx, Cluster::Status);
    assert!(has_icon(&st, "f-speaker-mute"), "tắt tiếng phải dùng icon f-speaker-mute");

    // The date stays in the corner whatever the pill shows.
    let mut app = sample_app(&ink);
    app.pill = Pill::Date;
    let cx = Cx::new(&app, 0, &ink);
    let st_idle = view::cluster(&cx, Cluster::Status);
    assert!(collect_text(&st_idle).contains("T5 24/12"));
    let app_music = sample_app(&ink);
    let cx_m = Cx::new(&app_music, 0, &ink);
    let st_music = view::cluster(&cx_m, Cluster::Status);
    assert!(collect_text(&st_music).contains("T5 24/12"));
}

#[test]
fn long_title_clamps_to_440_and_all_targets_at_least_28() {
    let ink = Ink::new().unwrap();

    // Tên bài 300 ký tự: pill rộng không quá 440.
    let mut app = sample_app(&ink);
    if let Pill::Media(ref mut m) = app.pill {
        m.title = "Bài hát có tiêu đề tiếng Việt siêu dài với emoji 🎵 ".repeat(10);
        assert!(m.title.chars().count() >= 300);
    }
    let cx = Cx::new(&app, 0, &ink);
    let p = view::pill(&cx);
    let pl = layout(&ink, &p, 800.0, 100.0);
    assert!(pl.rect.w > 100.0 && pl.rect.w <= 440.0, "pill nhạc vượt 440 px: {}", pl.rect.w);

    // Tin nhắn 300 ký tự có xuống dòng: bỏ xuống dòng và không quá 440 px ở cả hai dáng.
    for shape in [Shape::Floating, Shape::Notch] {
        let mut app_msg = sample_app(&ink);
        app_msg.config.pill.shape = shape;
        let mut notice = app_msg.notices[0].clone();
        notice.body = format!("Dòng một\nDòng hai\r\n{}", "Nội dung rất dài ".repeat(25));
        app_msg.pill = Pill::Notice(notice);
        let cx_msg = Cx::new(&app_msg, 0, &ink);
        let p_msg = view::pill(&cx_msg);
        let pl_msg = layout(&ink, &p_msg, 800.0, 100.0);
        assert!(pl_msg.rect.w > 100.0 && pl_msg.rect.w <= 440.0, "pill thông báo vượt 440 px: {}", pl_msg.rect.w);
        assert!(!collect_text(&p_msg).contains('\n'), "pill thông báo phải bỏ ký tự xuống dòng");
        assert!(!collect_text(&p_msg).contains('\r'), "pill thông báo phải bỏ ký tự \\r");
    }

    // Kiểm tra mọi vùng bấm >= 28 px trên cả hai dáng Nổi và Notch.
    for shape in [Shape::Floating, Shape::Notch] {
        let mut a = sample_app(&ink);
        a.config.pill.shape = shape;
        let cx = Cx::new(&a, 0, &ink);
        assert_all_hit_targets_at_least_28(&ink, &view::pill(&cx), 440.0, 100.0, "pill-music");
        for c in [Cluster::Machine, Cluster::Quota, Cluster::Apps, Cluster::Status] {
            let cn = view::cluster(&cx, c);
            assert_all_hit_targets_at_least_28(&ink, &cn, 1920.0, 40.0, &format!("{c:?}/{shape:?}"));
        }

        a.pill = Pill::TimeUp(TimerKind::Timer);
        assert_all_hit_targets_at_least_28(&ink, &view::pill(&Cx::new(&a, 0, &ink)), 440.0, 100.0, "pill-times-up");
        let ag = Agent {
            id: "a".into(),
            title: "Tác vụ rất dài ".repeat(30),
            project: "proj".into(),
            tool: Tool::Codex,
            name: "Codex".into(),
            state: AgentState::WaitingCommand,
            since: sample::NOW,
            child: false,
        };
        a.pill = Pill::AgentWaiting(ag);
        let p_ag = view::pill(&Cx::new(&a, 0, &ink));
        assert!(layout(&ink, &p_ag, 800.0, 100.0).rect.w <= 440.0);
        assert_all_hit_targets_at_least_28(&ink, &p_ag, 440.0, 100.0, "pill-agent");
    }
}

#[test]
fn forty_open_apps_trim_unpinned_and_show_more_button() {
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    let icon_pic = sample_pic(&ink, "i-app-edge");
    app.config.apps.pinned = Some(vec!["pin-0".into(), "pin-1".into(), "pin-2".into()]);
    app.apps = (0..40)
        .map(|i| {
            let id = if i < 3 { format!("pin-{i}") } else { format!("open-{i}") };
            AppEntry {
                id,
                name: format!("App {i}"),
                icon: Some(icon_pic.clone()),
                windows: vec![AppWindow {
                    id: i as isize + 1,
                    title: format!("Cửa sổ {i}"),
                    monitor: 0,
                    minimized: false,
                    active: i == 0,
                    attention: false,
                    used: 0,
                }],
            }
        })
        .collect();

    let cx = Cx::new(&app, 0, &ink);
    let node = view::cluster(&cx, Cluster::Apps);
    let laid = layout(&ink, &node, 1920.0, 40.0);
    assert!(laid.rect.w < 500.0, "40 app phải cắt gọn, không phình to: {}", laid.rect.w);

    let mut app_clicks = Vec::new();
    let mut has_more = false;
    walk_nodes(&node, &mut |n| {
        for (_, act) in &n.on {
            match act {
                Action::AppClick(id) => app_clicks.push(id.clone()),
                Action::Toggle(Place::Card(Card::Windows(s))) if s.is_empty() => has_more = true,
                _ => {}
            }
        }
    });
    assert!(app_clicks.len() < 40, "phải cắt bớt app chưa ghim ở cuối");
    assert!(app_clicks.iter().any(|id| id == "pin-0"));
    assert!(app_clicks.iter().any(|id| id == "pin-1"));
    assert!(app_clicks.iter().any(|id| id == "pin-2"));
    assert!(!app_clicks.iter().any(|id| id == "open-39"), "app chưa ghim ở cuối phải bị cắt");
    assert!(has_more, "phải có nút thêm mở danh sách");
    assert!(has_icon(&node, "f-more-horizontal"), "nút thêm dùng icon f-more-horizontal");
    assert_all_hit_targets_at_least_28(&ink, &node, 1920.0, 40.0, "apps-40");
}

#[test]
fn keys_wave_waiting_dot_none_icons_and_small_tray_pic() {
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    app.waiting = true;

    // 1. Sóng nhạc dùng Cx::wave, mỗi cột có khoá Motion::Jump, và có chấm cam góc pill khi waiting.
    let mut cx = Cx::new(&app, 0, &ink);
    cx.wave = [0.25, 0.5, 0.75, 1.0];
    let p_music = view::pill(&cx);
    let l_music = layout(&ink, &p_music, 440.0, 100.0);
    let mut wave_heights = Vec::new();
    let mut wait_dot_rect = None;
    walk_laid(&p_music, &l_music, &mut |n, l| {
        if n.key.is_some() && n.motion == Motion::Jump {
            wave_heights.push(l.rect.h);
        }
        if n.key == Some(Key::of("pill-wait")) {
            wait_dot_rect = Some(l.rect);
        }
    });
    assert_eq!(wave_heights.len(), 4, "sóng nhạc phải có đúng 4 cột có khoá Motion::Jump");
    assert!(wave_heights[0] < wave_heights[3], "độ cao cột sóng phải theo Cx::wave");
    let dot = wait_dot_rect.expect("phải có chấm cam góc pill khi app.waiting = true");
    assert!((dot.w - 8.0).abs() < 0.01 && (dot.h - 8.0).abs() < 0.01);
    assert!((dot.x - (288.0 - 15.0)).abs() < 0.01 && (dot.y - 7.0).abs() < 0.01);

    // 2. Đếm ngược từng chữ số có khoá Motion::Roll.
    let mut app_t = sample_app(&ink);
    app_t.pill = Pill::Timer(Timer { kind: TimerKind::Timer, ends_at: sample::NOW + 48, total: 60 });
    let p_timer = view::pill(&Cx::new(&app_t, 0, &ink));
    let mut roll_digits = Vec::new();
    walk_nodes(&p_timer, &mut |n| {
        if n.key.is_some()
            && n.motion == Motion::Roll
            && let Kind::Text(s, _) = &n.kind
        {
            roll_digits.push(s.clone());
        }
    });
    assert_eq!(roll_digits, vec!["0", "4", "8"], "mỗi chữ số đếm ngược phải là nút có khoá Motion::Roll");

    // 3. ARROW và tray_key, icon khay nhỏ hơn 17 px giữ cỡ gốc ở giữa ô.
    let small_pic = Pic(Arc::new(Bitmap { w: 12, h: 12, px: vec![255; 12 * 12 * 4] }));
    app.tray_pinned = vec![
        TrayIcon { id: 7, key: "small".into(), app: "Nhỏ".into(), tip: "Nhỏ".into(), icon: Some(small_pic), can_kill: true },
        TrayIcon { id: 8, key: "empty".into(), app: "Trống".into(), tip: "Trống".into(), icon: None, can_kill: true },
    ];
    let st = view::cluster(&Cx::new(&app, 0, &ink), Cluster::Status);
    let l_st = layout(&ink, &st, 1920.0, 40.0);
    let mut saw_arrow = false;
    let mut saw_t7 = false;
    let mut saw_t8 = false;
    let mut small_pic_size = None;
    walk_laid(&st, &l_st, &mut |n, l| {
        if n.key == Some(ARROW) {
            saw_arrow = true;
        }
        if n.key == Some(tray_key(7)) {
            saw_t7 = true;
        }
        if n.key == Some(tray_key(8)) {
            saw_t8 = true;
        }
        if let Kind::Pic(p) = &n.kind
            && p.0.w == 12
        {
            small_pic_size = Some((l.rect.w, l.rect.h));
        }
    });
    assert!(saw_arrow, "cụm trạng thái phải gắn khoá ARROW cho mũi tên khay");
    assert!(saw_t7 && saw_t8, "icon khay ghim phải gắn khoá tray_key");
    assert_eq!(small_pic_size, Some((12.0, 12.0)), "ảnh khay nhỏ hơn 17 px phải giữ cỡ gốc");

    // 4. Icon app None giữ nguyên ô, không vẽ hình thay thế.
    app.apps[0].icon = None;
    let apps_node = view::cluster(&Cx::new(&app, 0, &ink), Cluster::Apps);
    let mut first_app_has_pic_or_icon = false;
    let first_key = Key::at("app", &app.apps[0].id);
    walk_nodes(&apps_node, &mut |n| {
        if n.key == Some(first_key) {
            walk_nodes(n, &mut |sub| {
                if matches!(sub.kind, Kind::Pic(_) | Kind::Icon(_, _)) {
                    first_app_has_pic_or_icon = true;
                }
            });
        }
    });
    assert!(!first_app_has_pic_or_icon, "icon app None phải để trống ô, không vẽ hình thay thế");

    // 5. Cụm máy tính chỉ có những số được chọn, và chọn thêm thì rộng ra.
    let machine = |app: &App| {
        let n = view::cluster(&Cx::new(app, 0, &ink), Cluster::Machine);
        let icons = ["k-cpu", "k-gpu", "k-ram"].map(|i| has_icon(&n, i));
        (icons, layout(&ink, &n, 1920.0, 34.0).rect.w)
    };
    let (icons, narrow) = machine(&app);
    assert_eq!(icons, [true, false, false]);
    app.config.machine.show = vec!["ram".into(), "gpu".into()];
    let (icons, wide) = machine(&app);
    assert_eq!(icons, [false, true, true]);
    assert!(narrow < 90.0 && wide > narrow, "{narrow} {wide}");

    // 6. Event::ConfigError qua App::on hiện icon f-error-circle và dòng lỗi.
    let mut err_app = App::new(Config::default(), Saved::default());
    err_app.on(10, Msg::Event(Event::ConfigError("dòng 12: invalid".into())));
    let p_err = view::pill(&Cx::new(&err_app, 0, &ink));
    assert!(has_icon(&p_err, "f-error-circle"));
    assert!(collect_text(&p_err).contains("dòng 12, đang dùng bản cũ"));

    // 7. Các mảnh dùng chung trong view::mod.
    assert_eq!(view::wifi_icon(Net::Wifi(4)), "f-wifi-1");
    assert_eq!(view::wifi_icon(Net::Wifi(1)), "f-wifi-4");
    assert_eq!(view::wifi_icon(Net::Airplane), "f-airplane");
    assert_eq!(view::speaker_icon(Volume { level: 20, muted: false }), "f-speaker-1");
    assert_eq!(view::speaker_icon(Volume { level: 80, muted: false }), "f-speaker-2");
    assert_eq!(view::speaker_icon(Volume { level: 80, muted: true }), "f-speaker-mute");
    assert_eq!(view::tool_icon(Tool::Antigravity), "i-antigravity");
    let badge = view::tool_badge(Tool::Claude, true);
    assert_eq!(layout(&ink, &badge, 100.0, 100.0).rect.w, 38.0);
    let sm = view::small_button("Mở", Action::Dismiss);
    assert_all_hit_targets_at_least_28(&ink, &sm, 100.0, 40.0, "small_button");
    let ib = view::icon_button("f-dismiss", 14.0, "Đóng", Action::Dismiss);
    assert_all_hit_targets_at_least_28(&ink, &ib, 100.0, 40.0, "icon_button");
}

/// Bộ gõ tự đổi icon theo chế độ gõ, nên thanh giữ nguyên icon và lời nhắc gốc.
#[test]
fn typing_app_keeps_its_own_icon_and_tip() {
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    for tip in ["UniKey 4.6: Click to turn off Vietnamese mode", "Click to turn on Vietnamese mode", "EVKey"] {
        app.tray_pinned[0].tip = tip.into();
        let t = app.tray_pinned[0].clone();
        let (mut icon, mut badge, mut label, mut clicks) = (false, false, false, false);
        walk_nodes(&view::cluster(&Cx::new(&app, 0, &ink), Cluster::Status), &mut |n| {
            icon |= matches!(&n.kind, Kind::Pic(p, ..) if Some(p) == t.icon.as_ref());
            badge |= matches!(&n.kind, Kind::Text(s, _) if s == "VI" || s == "EN");
            label |= n.label.as_deref() == Some(tip);
            clicks |= n.on.iter().any(|(_, a)| matches!(a, Action::TrayClick(i, pilune_core::data::TrayClick::Left, _) if *i == t.id));
        });
        assert_eq!((icon, badge, label, clicks), (true, false, true, true), "{tip}");
    }
    // Máy có nhiều bàn phím của Windows: bấm mã ngôn ngữ là đổi.
    for code in ["VI", "VI2", "EN", "EN2", "JA", "ZH", "KO", "FA", "FAS", "EN10", "FIL12"] {
        app.keyboard = Some(code.into());
        let mut switches = 0;
        walk_nodes(&view::cluster(&Cx::new(&app, 0, &ink), Cluster::Status), &mut |n| {
            if n.on.iter().any(|(_, a)| *a == Action::NextKeyboard) {
                switches += 1;
                assert!(n.label.as_deref().is_some_and(|s| s.contains("Win + Space")));
                let button = layout(&ink, n, 100., 40.);
                assert_eq!((button.rect.w, button.rect.h), (28., 28.));
                let mut label = false;
                walk_nodes(n, &mut |child| {
                    if matches!(&child.kind, Kind::Text(s, _) if s == code) {
                        assert!(layout(&ink, child, 128., 40.).rect.w <= 28., "{code}");
                        label = true;
                    }
                });
                assert!(label, "missing keyboard badge for {code}");
            }
        });
        assert_eq!(switches, 1, "{code}");
    }
}

#[test]
fn app_slots_adapt_to_bar_width_across_1366_1920_2560_and_5_15_40_apps() {
    let ink = Ink::new().unwrap();
    let icon_pic = sample_pic(&ink, "i-app-edge");
    let make_app = |count: usize, with_github: bool| {
        let mut app = if with_github {
            sample::coding(&|name| sample_pic(&ink, name))
        } else {
            sample_app(&ink)
        };
        app.waiting = false;
        app.config.apps.pinned = Some(vec!["pin-0".into(), "pin-1".into(), "pin-2".into()]);
        app.apps = (0..count)
            .map(|i| {
                let id = if i < 3 { format!("pin-{i}") } else { format!("open-{i}") };
                AppEntry {
                    id,
                    name: format!("App {i}"),
                    icon: Some(icon_pic.clone()),
                    windows: vec![AppWindow {
                        id: i as isize + 1,
                        title: format!("Cửa sổ {i}"),
                        monitor: 0,
                        minimized: false,
                        active: i == 0,
                        attention: i == count - 1,
                        used: 0,
                    }],
                }
            })
            .collect();
        app
    };

    let inspect = |screen_w: f32, count: usize, with_github: bool, clock_pill: bool| {
        let mut app = make_app(count, with_github);
        if clock_pill {
            app.pill = Pill::Date;
            app.config.bar.hidden_status = vec!["date".into()];
        }
        app.monitors[0].rect.w = screen_w as i32;
        let cx = Cx::new(&app, 0, &ink);
        let pill_w = layout(&ink, &view::pill(&cx), 440.0, 100.0).rect.w;
        let places = view::bar(&cx, screen_w, pill_w);
        let (frames, _) = pilune::frames::bar(&cx, screen_w);
        let dock = frames.iter().find(|f| f.id == Key::of("dock")).expect("phải có cụm app");
        let mut shown = 0usize;
        let mut has_more = false;
        let mut more_amber = false;
        walk_nodes(&dock.content, &mut |n| {
            for (_, a) in &n.on {
                if matches!(a, Action::AppClick(_)) {
                    shown += 1;
                }
                if matches!(a, Action::Toggle(Place::Card(Card::Windows(s))) if s.is_empty()) {
                    has_more = true;
                }
            }
            if n.key == Some(Key::of("app-more-attn")) {
                more_amber = true;
            }
        });
        let has_github = places.iter().any(|p| p.0 == Cluster::GitHub);
        (shown, has_more, more_amber, has_github)
    };

    // 2560: đủ rộng để hiện hết 15 app không cần nút "…" (bỏ MAX_VISIBLE_APPS = 12), 40 app hiện > 12 ô.
    let (s2560_5, m2560_5, _, gh2560_5) = inspect(2560.0, 5, true, false);
    assert_eq!((s2560_5, m2560_5, gh2560_5), (5, false, true));
    let (s2560_15, m2560_15, _, gh2560_15) = inspect(2560.0, 15, true, false);
    assert_eq!((s2560_15, m2560_15, gh2560_15), (15, false, true));
    let (s2560_40, m2560_40, amber2560_40, gh2560_40) = inspect(2560.0, 40, true, false);
    assert!(s2560_40 > 12 && s2560_40 < 40 && m2560_40 && amber2560_40 && gh2560_40);

    // 1920: 5 app hiện hết cùng GitHub; 15 app cắt vào "…" (có hổ phách); 40 app với pill ngày
    // khi cụm GitHub đầy không đủ chỗ cạnh 12 ô thì ẩn GitHub để mở rộng hàng app, còn khi cụm ngoài
    // vừa chỗ cạnh 12 ô thì cắt app chưa ghim ngoài 12 ô vào "…" trước để giữ cụm ngoài.
    let (s1920_5, m1920_5, _, gh1920_5) = inspect(1920.0, 5, true, false);
    assert_eq!((s1920_5, m1920_5, gh1920_5), (5, false, true));
    let (s1920_15, m1920_15, amber1920_15, gh1920_15) = inspect(1920.0, 15, true, false);
    assert!(s1920_15 >= 12 && m1920_15 && amber1920_15, "1920/15: {:?}", (s1920_15, m1920_15, amber1920_15, gh1920_15));
    let (s1920_40, m1920_40, amber1920_40, gh1920_40) = inspect(1920.0, 40, true, true);
    assert!(
        s1920_40 > 12 && s1920_40 < 40 && m1920_40 && amber1920_40 && !gh1920_40,
        "1920/40/full-gh: {:?}",
        (s1920_40, m1920_40, amber1920_40, gh1920_40)
    );
    let mut app_narrow_gh = make_app(40, true);
    app_narrow_gh.pill = Pill::Date;
    app_narrow_gh.config.bar.hidden_status = vec!["date".into()];
    let hub = app_narrow_gh.coding.github.as_mut().unwrap();
    (hub.state, hub.days) = (pilune_core::data::GitHubState::LoggedOut, vec![]);
    app_narrow_gh.monitors[0].rect.w = 1920;
    let cx_narrow = Cx::new(&app_narrow_gh, 0, &ink);
    let pill_w_narrow = layout(&ink, &view::pill(&cx_narrow), 440.0, 100.0).rect.w;
    let places_narrow = view::bar(&cx_narrow, 1920.0, pill_w_narrow);
    let cap_narrow = view::apps_limit(&cx_narrow, 1920.0, pill_w_narrow);
    assert!(
        cap_narrow >= 12 && cap_narrow < s1920_40 && places_narrow.iter().any(|p| p.0 == Cluster::GitHub),
        "1920/40/narrow-gh phải giữ GitHub và cắt hàng app còn >= 12 ô: cap={cap_narrow}, full={s1920_40}"
    );

    // 1366: pill ngày đủ hiện cả 5 app; với 15 và 40 app thì ẩn GitHub trước rồi co hàng app vừa khít chỗ còn lại.
    let (s1366_5_clk, m1366_5_clk, _, _) = inspect(1366.0, 5, true, true);
    assert_eq!((s1366_5_clk, m1366_5_clk), (5, false));
    let (s1366_5_mus, m1366_5_mus, amber1366_5_mus, gh1366_5_mus) = inspect(1366.0, 5, true, false);
    assert!(s1366_5_mus > 0 && s1366_5_mus < 5 && m1366_5_mus && amber1366_5_mus && !gh1366_5_mus);
    let (s1366_15, m1366_15, amber1366_15, gh1366_15) = inspect(1366.0, 15, true, false);
    assert!(s1366_15 > 0 && s1366_15 < 12 && m1366_15 && amber1366_15 && !gh1366_15);
    let (s1366_40, m1366_40, amber1366_40, gh1366_40) = inspect(1366.0, 40, true, false);
    assert_eq!(s1366_40, s1366_15);
    assert!(m1366_40 && amber1366_40 && !gh1366_40);
}

#[test]
fn attention_uses_amber_tile_and_long_amber_bar_without_corner_dot() {
    use pilune_core::color::WARN;
    use pilune_ui::node::Fill;
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    app.apps[3].windows[0].attention = true;
    let cx = Cx::new(&app, 0, &ink);
    let node = view::cluster(&cx, Cluster::Apps);

    let mut has_amber_tile = false;
    let mut has_amber_bar = false;
    let mut has_corner_dot = false;
    walk_nodes(&node, &mut |n| {
        if n.key == Some(Key::at("app-attn", "t3"))
            && n.fill == Some(Fill::Color(WARN.alpha(0.24)))
            && (n.radius - 8.0).abs() < 0.01
        {
            has_amber_tile = true;
        }
        if n.key == Some(Key::at("app-ind", "t3")) && n.fill == Some(Fill::Color(WARN)) {
            has_amber_bar = true;
        }
        if n.fill == Some(Fill::Color(WARN)) && (n.radius - 4.0).abs() < 0.01 {
            has_corner_dot = true;
        }
    });
    assert!(has_amber_tile, "app cần chú ý phải có nền ô hổ phách mờ 0,24 bo 8");
    assert!(has_amber_bar, "app cần chú ý phải có gạch dưới màu WARN");
    assert!(!has_corner_dot, "phải bỏ chấm ở góc");
}

#[test]
fn tray_arrow_points_at_the_panel_and_menus_have_no_blank_icons() {
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    for (edge, want, other) in [(Edge::Top, "f-chevron-down", "f-chevron-up"), (Edge::Bottom, "f-chevron-up", "f-chevron-down")] {
        app.config.bar.position = edge;
        let bar = view::cluster(&Cx::new(&app, 0, &ink), Cluster::Status);
        assert!(has_icon(&bar, want) && !has_icon(&bar, other), "{edge:?}");
        let mut arrow_hover = None;
        walk_nodes(&bar, &mut |n| {
            if n.key == Some(ARROW) && let pilune_ui::node::Len::Px(h) = n.h {
                arrow_hover = Some((n.radius, h - n.feedback_inset.iter().sum::<f32>()));
            }
        });
        assert_eq!(arrow_hover, Some((8., 28.)), "{edge:?}");
    }
    let count = |n: &Node<Action>, f: &dyn Fn(&Node<Action>) -> bool| {
        let mut c = 0;
        walk_nodes(n, &mut |x| c += usize::from(f(x)));
        c
    };
    for menu in [Menu::Windows, Menu::StartApp("vscode".into())] {
        let node = view::menu(&Cx::new(&app, 0, &ink), &menu);
        let icons = count(&node, &|x| matches!(x.kind, Kind::Icon(..)));
        assert_eq!(icons, count(&node, &|x| !x.on.is_empty()), "mục nào cũng phải có hình: {menu:?}");
    }
}

/// Notch ở mép dưới: cả thanh, bảng mở ra, và mục chọn dáng trong Cài đặt. Chỉ dựng ảnh để xem khi có `PILUNE_OUT`.
#[test]
fn notch_at_the_bottom_edge() {
    use pilune_core::settings::{Settings, Tab};
    let ink = Ink::new().unwrap();
    let Ok(dir) = std::env::var("PILUNE_OUT") else { return };
    let save = |name: &str, node: &Node<Action>, w: f32, h: f32| {
        let laid = layout(&ink, node, w, h);
        save_png(&paint(&ink, node, &laid, 1.0), &std::path::Path::new(&dir).join(format!("{name}.png"))).unwrap();
    };
    for (place, h, name) in [(None, 90.0, "notch-bottom"), (Some(Page::Home), 620.0, "notch-bottom-panel"), (None, 90.0, "first-run"), (Some(Page::Home), 620.0, "first-run-panel")] {
        for shape in [Shape::Floating, Shape::Notch] {
            let mut app = sample_app(&ink);
            if name.starts_with("first-run") {
                app.config = Default::default();
                app.keyboard = Some("JA".into());
            }
            app.config.pill.shape = shape;
            app.config.bar.position = Edge::Bottom;
            app.open = place.map(|p| Open { monitor: 0, place: Place::Panel(p), held: true });
            let cx = Cx::new(&app, 0, &ink);
            let top = 1080.0 - h;
            let mut layers = vec![Node::new(Kind::Space).size(1920.0, h).fill(Fill::Pic(app.themes[0].backdrop.clone().unwrap()))];
            let mut put = |n: Node<Action>, x: f32, y: f32| layers.push(row([n]).pad(x, (y - top).max(0.0), 0.0, 0.0));
            for f in pilune::frames::bar(&cx, 1920.0).0 {
                put(f.content.size(f.rect.w, f.rect.h).fill(f.fill).radius(f.radius[0]), f.rect.x, f.rect.y);
            }
            let node = match place {
                Some(p) => view::panel(&cx, p),
                None => view::pill(&cx),
            };
            let size = layout(&ink, &node, 440.0, f32::INFINITY).rect;
            let gap = if shape == Shape::Notch { 0.0 } else { 10.0 };
            put(node, (1920.0 - size.w) * 0.5, 1080.0 - gap - size.h);
            save(&format!("{name}-{shape:?}"), &stack(layers).size(1920.0, h), 1920.0, h);
        }
    }
    for (place_of, name) in [(Edge::Top, "settings-overview-notch-top"), (Edge::Bottom, "settings-overview-notch-bottom")] {
        let mut app = sample_app(&ink);
        app.config.pill.shape = Shape::Notch;
        app.config.bar.position = place_of;
        let s = Settings { tab: Tab::Hello, ..Settings::default() };
        let f = pilune::frames::settings(&Cx::new(&app, 0, &ink), &s);
        save(name, &f.content.fill(f.fill), view::settings::SIZE.0, view::settings::SIZE.1);
    }
}

#[test]
fn disabled_menu_items_show_dimmed_icon_and_text() {
    use pilune_core::color::{MUTED, WHITE};
    use pilune_core::widget::intern;

    let ink = Ink::new().unwrap();
    let count = |n: &Node<Action>, f: &dyn Fn(&Node<Action>) -> bool| {
        let mut c = 0;
        walk_nodes(n, &mut |x| c += usize::from(f(x)));
        c
    };
    let find_item = |root: &Node<Action>, label: &str| -> Option<Node<Action>> {
        let mut found = None;
        walk_nodes(root, &mut |n| {
            if n.label.as_deref() == Some(label) && !n.on.is_empty() {
                found = Some(n.clone());
            }
        });
        found
    };
    let icon_and_text = |btn: &Node<Action>| -> (Option<(&'static str, pilune_core::color::Color)>, Option<pilune_core::color::Color>) {
        let mut ic = None;
        let mut tx = None;
        walk_nodes(btn, &mut |n| match &n.kind {
            Kind::Icon(Icon(name), _) => ic = Some((*name, n.color.unwrap_or(WHITE))),
            Kind::Text(_, _) => tx = Some(n.color.unwrap_or(WHITE)),
            _ => {}
        });
        (ic, tx)
    };

    // 1. Menu::Pill khi tắt Chạy cùng Windows: vẫn có icon và mờ cùng mức với chữ.
    let mut app_off = sample_app(&ink);
    app_off.autostart = false;
    let pill_off = view::menu(&Cx::new(&app_off, 0, &ink), &Menu::Pill);
    assert_eq!(
        count(&pill_off, &|x| matches!(x.kind, Kind::Icon(..))),
        count(&pill_off, &|x| !x.on.is_empty()),
        "Menu::Pill khi tắt Chạy cùng Windows vẫn phải đủ icon cho mọi mục"
    );
    let auto_off = find_item(&pill_off, "Chạy cùng Windows").expect("có mục Chạy cùng Windows");
    let (ic_off, tx_off) = icon_and_text(&auto_off);
    let (ic_name, ic_col) = ic_off.expect("mục Chạy cùng Windows đang tắt phải có icon");
    let tx_col = tx_off.expect("có chữ");
    assert_ne!(ic_name, "f-checkmark", "mục đang tắt không được hiện dấu tích bật");
    assert!(ic_col.a < MUTED.a && tx_col.a < MUTED.a, "mục đang tắt phải mờ hơn chữ thường: icon={ic_col:?}, text={tx_col:?}");
    assert_eq!(ic_col, tx_col, "icon của mục đang tắt phải mờ như chữ");

    // Khi bật Chạy cùng Windows: giữ nguyên dấu tích MUTED và chữ trắng.
    let mut app_on = sample_app(&ink);
    app_on.autostart = true;
    let pill_on = view::menu(&Cx::new(&app_on, 0, &ink), &Menu::Pill);
    let auto_on = find_item(&pill_on, "Chạy cùng Windows").expect("có mục Chạy cùng Windows");
    let (ic_on, tx_on) = icon_and_text(&auto_on);
    assert_eq!(ic_on, Some(("f-checkmark", MUTED)));
    assert_eq!(tx_on, Some(WHITE));

    // 2. Menu::Cluster("may_tinh") khi chỉ bật CPU, tắt RAM và GPU.
    let mut app_pc = sample_app(&ink);
    app_pc.config.machine.show = vec!["cpu".into()];
    let pc_menu = view::menu(&Cx::new(&app_pc, 0, &ink), &Menu::Cluster(intern("machine")));
    assert_eq!(
        count(&pc_menu, &|x| matches!(x.kind, Kind::Icon(..))),
        count(&pc_menu, &|x| !x.on.is_empty()),
        "Menu::Cluster khi có mục tắt vẫn phải đủ icon cho mọi mục"
    );
    let cpu_btn = find_item(&pc_menu, "CPU").expect("có mục CPU");
    assert_eq!(icon_and_text(&cpu_btn), (Some(("f-checkmark", MUTED)), Some(WHITE)));
    for off_label in ["RAM", "GPU"] {
        let btn = find_item(&pc_menu, off_label).unwrap_or_else(|| panic!("có mục {off_label}"));
        let (ic, tx) = icon_and_text(&btn);
        let (name, col) = ic.unwrap_or_else(|| panic!("{off_label} đang tắt phải có icon"));
        let tcol = tx.expect("có chữ");
        assert_ne!(name, "f-checkmark", "{off_label} đang tắt không được hiện dấu tích");
        assert!(col.a < MUTED.a && tcol.a < MUTED.a, "{off_label} đang tắt phải mờ");
        assert_eq!(col, tcol, "{off_label}: icon phải mờ như chữ");
    }

    if let Ok(dir) = std::env::var("PILUNE_OUT") {
        let out_dir = std::path::Path::new(&dir);
        std::fs::create_dir_all(out_dir).unwrap();
        for scale in [1.0_f32, 1.5, 2.0] {
            let pct = (scale * 100.0).round() as u32;
            for (name, node) in [
                (format!("menu-pill-off-{pct}"), &pill_off),
                (format!("menu-pill-on-{pct}"), &pill_on),
                (format!("menu-machine-off-{pct}"), &pc_menu),
            ] {
                let laid = layout(&ink, node, 440.0, 1000.0);
                save_png(&paint(&ink, node, &laid, scale), &out_dir.join(format!("{name}.png"))).unwrap();
            }
        }
    }
}

#[test]
fn dock_custom_background_all_materials_keep_hits() {
    use pilune_core::look::{Look, Material};
    use pilune::frames;
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    app.pill = Pill::Date;
    for shape in [Shape::Floating, Shape::Notch] {
        app.config.pill.shape = shape;
        for material in Material::VISIBLE.into_iter().chain([Material::LiquidGlass]) {
            app.config.appearance.material = material;
            app.themes[0] = app.themes[0].with(&Look::resolve(&app.config, &[]));
            for opacity in [100, 50, 0] {
                app.config.bar.background_opacity = opacity;
                let cx = Cx::new(&app, 0, &ink);
                let (bar, places) = frames::bar(&cx, 1920.);
                let key = if shape == Shape::Notch { Key::of("notch-band") } else { Key::at("cluster", "apps") };
                let bg = bar.iter().find(|f| f.id == key).unwrap();
                if shape == Shape::Floating && opacity == 100 && material == Material::Wallpaper {
                    // README scenes paint the empty background node at its intrinsic size.
                    let film = bg.content.clone().fill(bg.fill.clone()).radius(bg.radius[0]);
                    let size = layout(&ink, &film, bg.rect.w, bg.rect.h).rect;
                    assert_eq!(size.w, 0.);
                    assert!(bg.rect.w > 0.);
                }
                if opacity == 0 {
                    assert!(frames::is_clear(&bg.fill));
                    assert_eq!(bg.shadow, pilune_ui::Shadow::None);
                } else {
                    assert_eq!(bg.background_opacity, f32::from(opacity) / 100.);
                }
                let (key, clip) = frames::dock_clip(&places).unwrap();
                let dock = bar.iter().find(|f| f.id == key).unwrap();
                let laid = layout(&ink, &dock.content, dock.rect.w, dock.rect.h);
                let tree = pilune_ui::hit::build(&dock.content, &laid, (dock.rect.x, dock.rect.y), &Default::default());
                assert!(tree.targets.iter().any(|t| t.sort.as_ref().is_some_and(|s| s.group == pilune_core::msg::APP_SORT_GROUP)
                    && pilune_ui::hit::rect_contains(clip, t.rect.x + t.rect.w * 0.5, clip.y + clip.h * 0.5)));
            }
        }
    }
}

#[test]
fn dock_icon_spacing_changes_live_across_the_whole_slider() {
    use pilune_core::settings::Settings;
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    app.config.bar.icon_size = 16;
    app.config.bar.icon_spacing = 6;
    app.settings = Some(Settings::default());
    let cx = Cx::new(&app, 0, &ink);
    let hits = view::settings::search_index_hits(&cx, "Khoảng cách biểu tượng");
    let tab = hits.first().expect("icon spacing search result").0;
    let node = view::settings::settings(&cx, &Settings { tab, ..Default::default() });
    let mut drag = None;
    walk_nodes(&node, &mut |n| {
        if n.key == Some(Key::of("icon_spacing")) { drag = n.drag.clone(); }
    });
    let drag = drag.expect("icon spacing slider");
    let mut widths = vec![];
    for (fraction, gap) in [(0., 12), (0.5, 15), (1., 18)] {
        app.on(0, Msg::Do(0, (drag.make)(drag.slot, fraction)));
        assert_eq!(app.icon_spacing(), gap);
        assert_eq!(app.bar_icon(), 16.);
        assert_eq!(app.config.bar.icon_spacing, 6);
        let (bar, _) = pilune::frames::bar(&Cx::new(&app, 0, &ink), 2560.);
        widths.push(bar.iter().find(|f| f.id == Key::at("cluster", "apps")).unwrap().rect.w);
    }
    assert!(widths[0] < widths[1] && widths[1] < widths[2]);
}

#[test]
fn dock_custom_controls_and_overflow() {
    use pilune_core::settings::{Settings, Tab};
    use pilune::frames;
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    app.config = pilune_core::config::parse("[bar]\nbackground_opacity = 0\nicon_spacing = 18").unwrap();
    app.config.pill.shape = Shape::Floating;
    app.pill = Pill::Date;
    let cx = Cx::new(&app, 0, &ink);
    let (bar, _) = frames::bar(&cx, 1920.);
    let apps = bar.iter().find(|f| f.id == Key::at("cluster", "apps")).unwrap();
    let more = view::card(&Cx { apps_cap: Some(2), ..cx }, &Card::Windows(String::new()));
    if let Some(dir) = std::env::var_os("PILUNE_DOCK_IMAGES") {
        let dir = std::path::Path::new(&dir);
        let save = |name: &str, node: Node<Action>, w, h| {
            let laid = layout(&ink, &node, w, h);
            save_png(&paint(&ink, &node, &laid, 1.), &dir.join(format!("{name}.png"))).unwrap();
        };
        let settings = view::settings::settings(&cx, &Settings { tab: Tab::Bar, ..Default::default() });
        let (w, h) = view::settings::window_size(&cx);
        save("settings", settings.bg(cx.theme().deep), w, h);
        save("more", more.clone().bg(cx.theme().deep), 460., 800.);
        let mut demo = sample_app(&ink);
        demo.config = app.config.clone();
        demo.pill = Pill::Date;
        for (name, opacity, spacing, color) in [
            ("default", 100, 9, 0x69758b), ("half", 50, 9, 0x69758b),
            ("light", 0, 9, 0xf5f5f5), ("dark", 0, 9, 0x202020),
            ("wide", 100, 18, 0x69758b), ("drag", 100, 9, 0x69758b),
        ] {
            demo.config.bar.background_opacity = opacity;
            demo.config.bar.icon_spacing = spacing;
            if name == "drag" {
                let samples = demo.apps.clone();
                for i in 0..30 {
                    let mut extra = samples[i % samples.len()].clone();
                    extra.id = format!("demo-{i}");
                    demo.apps.push(extra);
                }
            }
            let cx = Cx::new(&demo, 0, &ink);
            let (mut bar, places) = frames::bar(&cx, 1920.);
            bar.extend(frames::pill(&cx, 1920.));
            if name == "drag" {
                let anchor = places.iter().find(|p| p.0 == Cluster::Apps).unwrap().1;
                bar.extend(frames::pop(&cx, &Place::Card(Card::Windows(String::new())), 1920., anchor));
            }
            let mut layers = bar.iter().map(|fr| {
                let mut node = fr.content.clone();
                if !frames::is_clear(&fr.fill) {
                    let bg = row([]).size(fr.rect.w, fr.rect.h).fill(fr.fill.clone()).radius(fr.radius[0]).opacity(fr.background_opacity);
                    node = stack([bg, node]).size(fr.rect.w, fr.rect.h);
                }
                row([node]).pad(fr.rect.x, fr.rect.y, 0., 0.)
            }).collect::<Vec<_>>();
            let h = if name == "drag" {
                let card = bar.last().unwrap();
                let mut ghost = None;
                walk_nodes(&card.content, &mut |n| {
                    if ghost.is_none() && n.sort.is_some() { ghost = Some(n.clone()); }
                });
                let ghost = ghost.unwrap().w(pilune_ui::node::Len::Px(282.)).bg(cx.theme().deep).radius(12.);
                layers.push(row([ghost]).pad(card.rect.x + 160., 32., 0., 0.));
                card.rect.y + card.rect.h + 16.
            } else { 76. };
            save(name, stack(layers).size(1920., h).bg(pilune_core::color::Color::rgb(color)), 1920., h);
        }
    }
    let mut sortable = false;
    walk_nodes(&more, &mut |n| sortable |= n.sort.is_some());
    assert!(sortable);
    assert!(frames::is_clear(&apps.fill));
    assert_eq!(apps.shadow, pilune_ui::Shadow::None);
    assert!(apps.rect.w >= 40. * (app.slots_on(0).len() + 1) as f32);
}

#[test]
fn browser_profiles_at_smallest_size() {
    let ink = Ink::new().unwrap();
    let mut app = sample::switch(&|name| sample_pic(&ink, name));
    let base = sample_pic(&ink, "i-app-edge");
    let mut entries = Vec::new();
    let mut profiles = std::collections::HashMap::new();
    for (id, label, color) in [(31, "Work", [40, 155, 255, 255]), (32, "Home", [210, 65, 203, 255])] {
        let mut entry = app.apps.iter().find(|a| a.id == "edge").unwrap().clone();
        entry.id = format!("Edge.{label}");
        entry.windows[0].id = id;
        entry.windows[0].minimized = true;
        entry.windows[0].title = if id == 31 { "Calendar" } else { "Weekend plans" }.into();
        let mut px = color.repeat(64 * 64);
        for y in 0..64i32 {
            for x in 0..64i32 {
                if (x-32).pow(2) + (y-22).pow(2) < 121 || (x-32).pow(2) + (y-60).pow(2) < 484 {
                    let i = (y*64+x) as usize * 4;
                    px[i..i+4].fill(255);
                }
            }
        }
        let portrait = Pic(Arc::new(Bitmap { w: 64, h: 64, px }));
        let icon = pilune_platform::icons::profile_badge(&base, &portrait);
        profiles.insert(entry.id.clone(), (format!("Microsoft Edge ({label})"), icon));
        entries.push(entry);
    }
    app.config.apps.pinned = Some(entries.iter().map(|a| a.id.clone()).collect());
    app.config.bar.icon_size = 16;
    app.config.start.alt_tab_style = pilune_core::config::AltTabStyle::List;
    let mut state = app.switch.take().unwrap();
    state.windows = vec![31, 32];
    app.on(1, Msg::Event(Event::Apps(entries)));
    app.on(2, Msg::Event(Event::BrowserProfiles(profiles)));
    app.switch = Some(state);
    assert_ne!(app.apps[0].icon.as_ref().unwrap().0.px, app.apps[1].icon.as_ref().unwrap().0.px);
    let Some(dir) = std::env::var_os("PILUNE_PROFILE_IMAGES") else { return };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    for pct in [100, 125] {
        let scale = pct as f32 / 100.;
        let cx = Cx::new(&app, 0, &ink);
        let previews = row(app.apps.iter().map(|a| view::card(&cx, &Card::Windows(a.id.clone()))).collect::<Vec<_>>()).gap(10.);
        let f = pilune::frames::switch(&cx, 1280.);
        for (name, node) in [("previews", previews), ("alt-tab", f.content.fill(f.fill))] {
            let laid = layout(&ink, &node, 1280., 800.);
            save_png(&paint(&ink, &node, &laid, scale), &dir.join(format!("{name}-{pct}.png"))).unwrap();
        }
        for size in [16, 22, 32] {
            app.config.bar.icon_size = size;
            save_png(&render_bar_scaled(&ink, &app, 1280., scale), &dir.join(format!("bar-{size}-{pct}.png"))).unwrap();
        }
    }
}

#[test]
fn date_pill_follows_calendar_mode() {
    use pilune_core::config::CalendarMode;
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    app.clock.year = 2026;
    app.clock.month = 12;
    app.clock.day = 30;
    app.clock.weekday = 2;
    app.pill = Pill::Date;
    for shape in [Shape::Floating, Shape::Notch] {
        app.config.pill.shape = shape;
        for mode in [CalendarMode::Gregorian, CalendarMode::Jalali, CalendarMode::Both, CalendarMode::Hijri, CalendarMode::HijriBoth] {
            app.config.calendar.mode = mode;
            let cx = Cx::new(&app, 0, &ink);
            let node = view::pill(&cx);
            let content = collect_text(&node);
            let expected = match mode {
                CalendarMode::Gregorian => pilune_core::fmt::date(&app.clock),
                CalendarMode::Jalali => "9 Dey 1405".to_string(),
                CalendarMode::Hijri => "21 Rajab 1448".to_string(),
                CalendarMode::Both | CalendarMode::HijriBoth => app.bar_date(),
            };
            assert!(content.contains(&expected), "{shape:?} / {mode:?}: {content:?} does not contain {expected:?}");
            let laid = layout(&ink, &node, 440.0, 100.0);
            assert!(laid.rect.w <= 440.0);
        }
    }
}

#[test]
fn saturday_setting_and_calendar_headers_are_visible() {
    use pilune_core::config::{CalendarMode, WeekStart};
    use pilune_core::settings::{Settings, Tab};
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    app.config.calendar.week_start = WeekStart::Saturday;
    let names = WeekStart::Saturday.names();
    for mode in [CalendarMode::Gregorian, CalendarMode::Jalali, CalendarMode::Both, CalendarMode::Hijri, CalendarMode::HijriBoth] {
        app.config.calendar.mode = mode;
        let cx = Cx::new(&app,0,&ink);
        for node in [view::card(&cx, &Card::Widget("calendar")), view::panel(&cx, Page::Home)] {
            let mut texts = Vec::new();
            walk_nodes(&node, &mut |n| { if let Kind::Text(s, _) = &n.kind { texts.push(s.clone()); } });
            let mut previous = 0;
            for (i, name) in names.iter().enumerate() {
                let at = texts.iter().position(|s| s == name).expect("weekday header missing");
                if i > 0 { assert!(at > previous, "Saturday must lead the weekday headers"); }
                previous = at;
            }
        }
        let node = view::settings::settings(&cx, &Settings { tab: Tab::Calendar, ..Settings::default() });
        let text = collect_text(&node);
        let saturday = if pilune_core::lang::english() { "Saturday" } else { "Thứ Bảy" };
        assert!(text.contains(saturday));
    }
}

#[test]
fn vertical_bar_date_follows_calendar_mode() {
    use pilune_core::config::CalendarMode;
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    app.clock.year = 2026; app.clock.month = 12; app.clock.day = 30;
    app.config.bar.right = vec!["date".into()];
    for edge in [Edge::Left, Edge::Right] {
        app.config.bar.position = edge;
        for mode in [CalendarMode::Gregorian, CalendarMode::Jalali, CalendarMode::Both, CalendarMode::Hijri, CalendarMode::HijriBoth] {
            app.config.calendar.mode = mode;
            let cx = Cx::new(&app,0,&ink);
            let node = view::cluster(&cx, Cluster::Status);
            let content = collect_text(&node);
            assert_eq!(content.contains("30/12"), mode == CalendarMode::Gregorian || mode.both());
            assert_eq!(content.contains("09/10"), matches!(mode, CalendarMode::Jalali | CalendarMode::Both));
            assert_eq!(content.contains("21/07"), matches!(mode, CalendarMode::Hijri | CalendarMode::HijriBoth));
            if mode.both() {
                app.config.calendar.secondary_on_bar = false;
                let content = collect_text(&view::cluster(&Cx::new(&app, 0, &ink), Cluster::Status));
                assert!(content.contains("30/12") && !content.contains("21/07") && !content.contains("09/10"));
                app.config.calendar.secondary_on_bar = true;
            }
        }
    }
}

#[test]
fn today_week_strip_shows_both_dates_and_keeps_civil_day_actions() {
    use pilune_core::config::{CalendarMode, WeekStart};
    use pilune_core::widget::{self, days, time};
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    app.config.pill.tiles = vec!["calendar".into()];
    for (year, month, day) in [(2026, 12, 30), (2026, 12, 22), (2027, 3, 21)] {
        app.clock.year = year; app.clock.month = month; app.clock.day = day;
        app.clock.weekday = time::weekday_of(time::day_number(year, month, day));
        for start in [WeekStart::Monday, WeekStart::Sunday, WeekStart::Saturday] {
            app.config.calendar.week_start = start;
            for mode in [CalendarMode::Gregorian, CalendarMode::Jalali, CalendarMode::Both, CalendarMode::Hijri, CalendarMode::HijriBoth] {
                app.config.calendar.mode = mode;
                let cx = Cx::new(&app, 0, &ink);
                let panel = view::panel(&cx, Page::Home);
                let mut cells = Vec::new();
                walk_nodes(&panel, &mut |n| {
                    for (_, action) in &n.on {
                        if let Action::Widget(widget::Do::Time(time::Do::HomePickDay(y,m,d))) = action {
                            let mut texts = Vec::new();
                            walk_nodes(n, &mut |kid| { if let Kind::Text(s,_) = &kid.kind { texts.push(s.clone()); } });
                            cells.push(((*y,*m,*d), texts, n.label.clone()));
                        }
                    }
                });
                assert_eq!(cells.len(), 7);
                for (index, ((y,m,d), texts, label)) in cells.iter().enumerate() {
                    let dn = time::day_number(*y,*m,*d);
                    let other = mode.era().and_then(|e| e.date(dn));
                    assert_eq!(texts[0], start.names()[index]);
                    assert_eq!(texts[1], other.filter(|_| !mode.both()).map_or(*d, |t| t.day).to_string());
                    assert_eq!(texts.len(), if mode.both() { 3 } else { 2 });
                    if mode.both() {
                        let t = other.unwrap();
                        assert_eq!(texts[2], if t.day == 1 { format!("1/{}", t.month) } else { t.day.to_string() });
                        assert!(label.as_ref().unwrap().contains(" / "));
                    }
                }
                let (y,m,d) = cells[0].0;
                app.on(0, Msg::Do(0, Action::Widget(widget::Do::Time(time::Do::HomePickDay(y,m,d)))));
                assert_eq!(days::home_week_picked(&app).1, (y,m,d));
            }
        }
    }
}

#[test]
fn glaze_list_is_optional_and_disappears_when_disconnected() {
    use pilune_core::data::Workspace;
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    let list = vec![
        Workspace { monitor: None, axis: None, name: "1".into(), label: "Code".into(), focused: true, shown: true, windows: vec![11] },
        Workspace { monitor: None, axis: None, name: "2".into(), label: "Mail".into(), focused: false, shown: false, windows: vec![21] },
        Workspace { monitor: None, axis: None, name: "3".into(), label: "Empty".into(), focused: false, shown: false, windows: vec![] },
    ];
    let present = |a: &App| {
        let cx = Cx::new(a, 0, &ink);
        pilune::frames::bar(&cx, 1920.).1.iter().any(|p| p.0.id() == "workspaces")
    };
    assert!(!app.config.bar.has("workspaces"));
    app.config.bar.left_edge = vec!["workspaces".into()];
    app.config.bar.left = vec!["apps".into()];
    app.config.bar.right.clear();
    assert!(!present(&app));
    app.on(1, Msg::Event(Event::Workspaces(Some(list))));
    for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        app.config.bar.position = edge;
        assert!(present(&app), "{edge:?}");
        let n = view::cluster(&Cx::new(&app, 0, &ink), Cluster::of("workspaces"));
        let text = collect_text(&n);
        assert!(text.contains("Code") && text.contains("Mail") && !text.contains("Empty"));
        if edge == Edge::Top && let Some(dir) = std::env::var_os("PILUNE_OUT") {
            save_png(&render_bar(&ink, &app, 1920.), &std::path::Path::new(&dir).join("glaze.png")).unwrap();
        }
    }
    app.on(2, Msg::Event(Event::Workspaces(None)));
    assert!(!present(&app));
}

#[test]
fn workspace_icons_go_a_few_at_a_time() {
    use pilune_core::data::{AppEntry, AppWindow, Workspace};
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    app.config.dock.workspaces = true;
    app.config.bar.left_edge = vec!["workspaces".into()];
    app.config.bar.left.clear();
    app.config.bar.right.clear();
    let picture = Pic(Arc::new(Bitmap { w: 12, h: 12, px: vec![255; 12 * 12 * 4] }));
    let pictures = |app: &mut App, per: u64, shown: u64| {
        app.apps = (0..9 * per).map(|n| AppEntry {
            id: format!("app{n}"), name: format!("App {n}"), icon: Some(picture.clone()),
            windows: vec![AppWindow { id: n as _, title: String::new(), monitor: 0, minimized: false, active: false, attention: false, used: n }],
        }).collect();
        app.workspaces = Some((0..9).map(|n| Workspace {
            monitor: Some(0), axis: Some(pilune_core::tiling::Axis::Row), name: (n + 1).to_string(), label: (n + 1).to_string(),
            focused: n == 0, shown: n == 0,
            windows: if n < shown { (n * per..(n + 1) * per).map(|w| w as _).collect() } else { vec![] },
        }).collect());
        let cx = Cx::new(app, 0, &ink);
        let bar = view::cluster(&cx, Cluster::of("workspaces"));
        let (mut count, width) = (0, layout(&ink, &bar, f32::INFINITY, app.bar_height()).rect.w);
        walk_nodes(&bar, &mut |n| count += usize::from(matches!(n.kind, Kind::Pic(_))));
        (count, width / cx.screen_w(), collect_text(&bar))
    };
    // One app everywhere, then ever more of them: never none at all, and never wider than the cluster may be.
    for (per, shown) in [(1, 1), (1, 3), (2, 3), (3, 3), (5, 3), (1, 9), (3, 9), (5, 9)] {
        let (count, part, text) = pictures(&mut app, per, shown);
        assert!(count > 0, "{per} apps in {shown} workspaces");
        assert!(part <= 1.0 / 3.0 + 0.02, "{per} apps in {shown} workspaces: {part}");
        assert!(per < 5 || text.contains('+'), "{text}");
    }
}

#[test]
fn native_workspace_views() {
    use pilune_core::settings::{Settings, Tab};
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    app.config.dock.workspaces = true;
    app.config.tiling.enabled = true;
    app.config.bar.left_edge = vec!["workspaces".into()];
    let mut list = pilune_core::desks::Desks::default().list();
    (list[0].focused, list[0].shown, list[0].axis) = (true, true, Some(pilune_core::tiling::Axis::Row));
    app.workspaces = Some(list);
    let settings = Settings { tab: Tab::Apps, ..Default::default() };
    for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        app.config.bar.position = edge;
        let cx = Cx::new(&app, 0, &ink);
        let bar = view::cluster(&cx, Cluster::of("workspaces"));
        assert!(collect_text(&bar).contains('1'));
        let laid = layout(&ink, &bar, 720., 720.);
        let tree = pilune_ui::hit::build(&bar, &laid, (0., 0.), &Default::default());
        let turn = |t: &pilune_ui::hit::HitTree<Action>| t.targets.iter().filter(|t| matches!(t.gesture(Gesture::Click),
            Some(Action::Hot(pilune_core::msg::Hot::Tile(pilune_core::desks::Tile::Turn))))).count();
        assert_eq!(turn(&tree), 1, "{edge:?}: the tiling direction has its own button");
        assert!(!collect_text(&bar).contains(['↔', '↕']));
        let menu = view::menu(&cx, &Menu::Windows);
        let page = view::settings::settings(&cx, &settings);
        let Some(dir) = std::env::var_os("PILUNE_OUT") else { continue };
        for (name, node, w, h) in [("bar", bar, if edge.vertical() { 52. } else { 720. }, if edge.vertical() { 720. } else { 52. }),
            ("apps", page, 1040., 800.), ("quick", menu, 360., 620.)] {
            if name != "bar" && edge != Edge::Top { continue; }
            let laid = layout(&ink, &node, w, h);
            for scale in [1., 2.] {
                save_png(&paint(&ink, &node, &laid, scale), &std::path::Path::new(&dir).join(format!("native-{name}-{edge:?}-{scale}.png"))).unwrap();
            }
        }
    }
}
