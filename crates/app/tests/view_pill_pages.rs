//! Kiểm tra ngoại tuyến với dữ liệu mẫu. Đặt PILUNE_OUT để xuất các trạng thái.
use pilune::{frames, view::{self, Cx}};
use pilune_core::{app::App, config::{Edge, PillPage, Shape}, lang, msg::{Action, Msg, Page, Place}, sample, settings::Do};
use pilune_ui::{Frame, Ink, Laid, Ui, Win, hit, layout, node::{Node, stack}, paint, sample_pic, save_png};

fn example(ink: &Ink) -> App {
    let mut app = sample::coding(&|name| sample_pic(ink, name));
    app.config.pill.tiles = ["music", "timer", "focus", "calendar"].map(String::from).into();
    app.config.pill.shape = Shape::Notch;
    app.config.pill.pages = vec![
        PillPage {
            name: pilune_core::t!("Công việc", "Work").into(),
            tiles: ["todos", "notifications", "machine", "github", "network", "disks"].map(String::from).into(),
            ..Default::default()
        },
        PillPage::default(),
    ];
    app.on(100, Msg::Do(0, Action::Open(Place::Panel(Page::Home))));
    app
}

fn frame(app: &mut App, ink: &Ink, i: usize) -> Frame<Action> {
    app.pill_page = i;
    frames::pill(&Cx::new(app, 0, ink), 1920.).remove(0)
}

fn save(ink: &Ink, name: &str, n: &Node<Action>, l: &Laid) {
    if let Some(path) = std::env::var_os("PILUNE_OUT") {
        let dir = std::path::Path::new(&path);
        std::fs::create_dir_all(dir).unwrap();
        save_png(&paint(ink, n, l, 1.), &dir.join(format!("{name}.png"))).unwrap();
    }
}

fn check(ink: &Ink, name: &str, n: &Node<Action>) {
    let l = layout(ink, n, 1200., 1800.);
    save(ink, name, n, &l);
    let tree = hit::build(n, &l, (0., 0.), &Default::default());
    let mut checked = 0;
    for t in &tree.targets {
        let Some(label) = &t.label else { continue };
        let (x, y) = (t.rect.x + t.rect.w * 0.5, t.rect.y + t.rect.h * 0.5);
        if !t.is_clickable() || t.clip.is_some_and(|r| !hit::rect_contains(r, x, y)) { continue; }
        assert!(hit::rect_contains(l.rect, x, y), "{name} {label} {:?}", t.rect);
        let found = hit::at(&tree, x, y);
        assert_eq!(found.map(|h| h.id), Some(t.id), "{name} {label} trúng {:?}", found.map(|h| &h.label));
        checked += 1;
    }
    assert!(checked > 0);
}

// Dùng hai cây đã bố trí, dịch gốc theo đúng khoảng kéo, cắt trong khung nội suy.
fn halfway(ink: &Ink, name: &str, a: Frame<Action>, b: Frame<Action>) {
    fn shift(l: &mut Laid, dx: f32) {
        l.rect.x += dx;
        for k in &mut l.kids { shift(k, dx); }
    }
    let (w, h) = (a.rect.w, (a.rect.h + b.rect.h) * 0.5);
    let mut left = layout(ink, &a.content, w, a.rect.h);
    let mut right = layout(ink, &b.content, w, b.rect.h);
    shift(&mut left, -w * 0.5);
    shift(&mut right, w * 0.5);
    let n = stack([a.content, b.content]).size(w, h).fill(a.fill).radius(view::PANEL_RAD);
    let mut l = layout(ink, &n, w, h);
    l.kids = vec![left, right];
    save(ink, name, &n, &l);
}

/// Trang lời gắn vào pill phải chạy theo nhạc y như khi mở từ thẻ nhạc.
#[test]
fn a_lyrics_page_follows_the_music() {
    use pilune_core::{lyrics::{parse_lrc, track_key}, msg::Effect};
    let ink = Ink::new().unwrap();
    let mut app = example(&ink);
    app.config.pill.pages[1] = PillPage { id: "lyrics".into(), ..Default::default() };
    let m = app.media.as_mut().unwrap();
    (m.title, m.artist, m.length, m.position, m.at, m.playing) = ("Thành phố giấy".into(), "Vòm Xanh".into(), 57_000, 0, 0, true);
    let key = track_key(m).unwrap();
    app.pill_page = 0;
    app.lyrics.insert(key, Some(parse_lrc("[00:01]Sáng nay phố gấp đôi\n[00:05]Tờ lịch ngồi trên mái\n[00:09]Mây xếp thành con thuyền\n[00:13]Bên kia một dòng sông")));
    let wake = |fx: Vec<Effect>| fx.into_iter().find_map(|e| if let Effect::Wake(Some(at)) = e { Some(at) } else { None });
    let fx = app.on(5_500, Msg::Do(0, Action::Settings(Do::PillPage(2))));
    assert_eq!(wake(fx), Some(9_000), "không hẹn dậy ở câu kế tiếp");
    check(&ink, "page-lyrics", &frame(&mut app, &ink, 2).content);
}

#[test]
fn pages_and_swipe() {
    let ui = Ui::new().unwrap();
    let ink = ui.ink();
    for (en, locale) in [(false, "vi"), (true, "en")] {
        lang::set_english(en);
        for (edge, pos) in [(Edge::Top, "top"), (Edge::Bottom, "bottom")] {
            let mut app = example(ink);
            app.config.bar.position = edge;
            let prefix = format!("{locale}-{pos}");
            let pages = std::mem::take(&mut app.config.pill.pages);
            check(ink, &format!("{prefix}-1"), &frame(&mut app, ink, 0).content);
            app.config.pill.pages = pages;
            let a = frame(&mut app, ink, 0);
            let b = frame(&mut app, ink, 1);
            check(ink, &format!("{prefix}-3"), &a.content);
            check(ink, &format!("{prefix}-work"), &b.content);
            halfway(ink, &format!("{prefix}-drag"), a, b);
            check(ink, &format!("{prefix}-empty"), &frame(&mut app, ink, 2).content);
            app.pill_page = 1;
            for (suffix, action) in [
                ("settings", Do::Tiles(None)), ("rename", Do::Edit(Some(pilune_core::settings::Slot::PageName))),
                ("delete", Do::DeletePage(false)), ("error", Do::AddPage(true)), ("year", Do::AddPage(false)),
                ("sau", Do::AddPage(false)),
            ] {
                app.on(app.now + 10, Msg::Do(0, Action::Settings(action)));
                let n = view::settings::settings(&Cx::new(&app, 0, ink), app.settings.as_ref().unwrap());
                check(ink, &format!("{prefix}-{suffix}"), &n);
            }
        }
    }
    lang::set_english(false);
    let mut app = example(ink);
    app.on(200, Msg::Do(0, Action::Dismiss));
    let collapsed = |app: &mut App| {
        let win = Win::new(&ui, false, |_| {}).unwrap();
        win.set(vec![frame(app, ink, 0)]);
        win.layer_bytes()
    };
    let with_pages = collapsed(&mut app);
    let single = Win::new(&ui, false, |_| {}).unwrap();
    let pages = std::mem::take(&mut app.config.pill.pages);
    let without_pages = collapsed(&mut app);
    assert_eq!(with_pages, without_pages);
    println!("Pill thu gọn, một trang {without_pages}, ba trang {with_pages}");
    app.on(300, Msg::Do(0, Action::Open(Place::Panel(Page::Home))));
    single.set(vec![frame(&mut app, ink, 0)]);
    println!("Một trang BGRA {}", single.layer_bytes());
    app.config.pill.pages = pages;
    drop(single);
    let mut baseline = None;
    for steps in [6, 60, 120] {
        let win = Win::new(&ui, false, |_| {}).unwrap();
        win.set(vec![frame(&mut app, ink, 0)]);
        win.paging(0, 3, |n| Action::Settings(Do::PillPage(n)));
        let before = win.layer_bytes();
        let (trees, paints, peak) = win.measure_swipe(steps, |page| frame(&mut app, ink, page));
        let after = win.layer_bytes();
        win.set(vec![]);
        let closed = win.layer_bytes();
        println!("{steps} bước: dựng {trees}, vẽ {paints}, BGRA trước {before}, kéo {peak}, sau {after}, đóng {closed}");
        assert_eq!(trees, 1);
        assert!(paints > 0);
        assert_eq!(*baseline.get_or_insert(paints), paints);
        assert_eq!(peak, before + after);
        assert_eq!(closed, 0);
    }
}

#[test]
fn paged_panels_share_the_viewport_background() {
    use pilune_ui::node::{Key, Motion};
    let ink = Ink::new().unwrap();
    let mut app = example(&ink);
    app.config.music.album_background = pilune_core::config::AlbumBackground::Off;
    use pilune_core::look::{Brightness, Material};
    let theme = app.themes[0].clone();
    for (i, brightness, material) in [
        (0, Brightness::Dark, Material::Wallpaper),
        (1, Brightness::Light, Material::Wallpaper),
        (2, Brightness::Dark, Material::LiquidGlass),
    ] {
        app.config.appearance.brightness = brightness;
        app.config.appearance.material = material;
        app.themes[0] = theme.with(&app.look());
        let f = frame(&mut app, &ink, i);
        let l = layout(&ink, &f.content, f.rect.w, f.rect.h);
        let tree = pilune_ui::layer::extract(f.id, &f.content, &l);
        let panel = tree.layers.iter().position(|s| s.key == Key::of("panel")).unwrap();
        let body = tree.layers.iter().position(|s| s.key == Key::at("panel-page", "home")).unwrap();
        assert!(panel < body);
        assert_eq!(tree.layers[panel].motion, Motion::PageShell);
        assert_eq!(tree.layers[body].motion, Motion::PageBack);
    }
}

/// The "What's new" pill keeps its words off the rounded ends and its close mark centred.
#[test]
fn release_pill_has_even_margins() {
    let ink = Ink::new().unwrap();
    let mut app = sample::coding(&|name| sample_pic(&ink, name));
    app.release_hint = true;
    app.pill = pilune_core::app::Pill::Date;
    app.config.pill.shape = Shape::Floating;
    let n = view::pill::pill(&Cx::new(&app, 0, &ink));
    let laid = layout(&ink, &n, f32::INFINITY, 200.);
    save(&ink, "release", &n, &laid);
    let tree = hit::build(&n, &laid, (0., 0.), &Default::default());
    let rect = |show| {
        let action = Action::Settings(Do::ReleaseNotes(show));
        tree.targets.iter().filter(|t| t.on.iter().any(|(_, a)| *a == action)).max_by_key(|t| t.depth).unwrap().rect
    };
    let (open, close) = (rect(true), rect(false));
    assert!(open.x - laid.rect.x >= 12., "{open:?} {:?}", laid.rect);
    assert!(laid.rect.x + laid.rect.w - close.x - close.w >= 5.);
    assert!((close.y + close.h / 2. - laid.rect.y - laid.rect.h / 2.).abs() < 0.6);
}

#[test]
fn expanded_pill_keeps_hint_actions_and_forwards_the_wheel() {
    use pilune_core::{app::Pill, data::{MonitorInfo, Rect}, msg::Effect, settings::Tab, update::{Update, ready_notice}};
    use pilune_ui::node::Gesture;
    let ink = Ink::new().unwrap();
    let mut app = example(&ink);
    app.monitors = vec![MonitorInfo { rect: Rect { x: 0, y: 0, w: 1280, h: 430 }, scale: 1., hz: 60 }];
    app.release_hint = true;
    app.update = Update::Ready("1.2.3".into());
    app.pill = Pill::Said(ready_notice("1.2.3"));
    let about = Action::Settings(Do::Open(Tab::About));
    let collapsed = view::pill::pill_body(&Cx::new(&app, 0, &ink));
    assert!(collapsed.on.iter().any(|(_, a)| a == &about));
    let n = frame(&mut app, &ink, 0).content;
    let l = layout(&ink, &n, 1200., 1800.);
    save(&ink, "panel-hints", &n, &l);
    assert!(l.rect.h <= 374.1);
    let tree = hit::build(&n, &l, (0., 0.), &Default::default());
    let notes = |show| Action::Settings(Do::ReleaseNotes(show));
    for action in [notes(true), notes(false), about, Action::InstallUpdate] {
        let r = tree.targets.iter().find(|t| t.gesture(Gesture::Click) == Some(&action)).unwrap().rect;
        let (x, y) = (r.x + r.w / 2., r.y + r.h / 2.);
        assert_eq!(hit::at(&tree, x, y).unwrap().gesture(Gesture::Click), Some(&action));
        assert!(hit::at_wheel(&tree, x, y).is_some_and(|t| t.scroll_max > 0.), "{action:?}");
    }
    assert!(app.on(200, Msg::Do(0, Action::InstallUpdate)).contains(&Effect::InstallUpdate));
    app.on(201, Msg::Do(0, notes(true)));
    assert!(app.settings.as_ref().is_some_and(|s| s.release_notes));
    assert!(!app.release_hint);
}

#[test]
fn active_hint_stays_at_the_collapsed_pill() {
    use pilune_core::{app::Pill, config::OpenBy, settings::Tab, update::{Update, ready_notice}};
    use pilune_ui::node::Gesture;
    let ink = Ink::new().unwrap();
    let mut app = example(&ink);
    app.config.pill.open_by = OpenBy::Hover;
    app.release_hint = true;
    app.update = Update::Ready("1.2.3".into());
    for (edge, shape, height, menu) in [
        (Edge::Bottom, Shape::Floating, 45, true),
        (Edge::Bottom, Shape::Notch, 30, false),
        (Edge::Top, Shape::Floating, 50, true),
    ] {
        app.config.bar.position = edge;
        app.config.bar.height = height;
        app.config.pill.shape = shape;
        app.config.pill.panel_menu = menu;
        for (pill, action) in [
            (Pill::Date, Action::Settings(Do::ReleaseNotes(true))),
            (Pill::Said(ready_notice("1.2.3")), Action::Settings(Do::Open(Tab::About))),
        ] {
            app.pill = pill;
            let open = app.open.take();
            let closed = frame(&mut app, &ink, 0).rect;
            app.open = open;
            let expanded = frame(&mut app, &ink, 0);
            let l = layout(&ink, &expanded.content, 1200., 1800.);
            let tree = hit::build(&expanded.content, &l, (0., 0.), &Default::default());
            let target = tree.targets.iter().find(|t| t.gesture(Gesture::Click) == Some(&action)).unwrap();
            assert!((expanded.rect.y + target.rect.y - closed.y).abs() < 0.1, "{edge:?} {action:?}");
            assert_eq!(target.rect.h, closed.h);
            let x = closed.x + closed.w / 2. - expanded.rect.x;
            let y = closed.y + closed.h / 2. - expanded.rect.y;
            assert_eq!(hit::at(&tree, x, y).unwrap().gesture(Gesture::Click), Some(&action));
        }
    }
}
