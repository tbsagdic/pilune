//! Pictures of the small comforts of the bar and its cards. Set `PILUNE_OUT` to a folder to keep them.

use pilune::{
    frames,
    view::{self, Cluster, Cx},
};
use pilune_core::{
    app::{App, Open},
    data::{Bitmap, Pic},
    desktop::Size,
    look::{Brightness, Material},
    msg::{Action, Card, ControlPage, Msg, Page, Place},
    sample,
    settings::{Do, Tab},
    widget::sounds,
};
use pilune_ui::{
    Ink, RectF, layout,
    node::{Kind, Node, col, row, stack},
    paint, sample_pic, save_png,
};
use std::sync::Arc;

const MODES: [Brightness; 2] = [Brightness::Dark, Brightness::Light];

fn look(app: &mut App, mode: Brightness) {
    app.on(1, Msg::Do(0, Action::Settings(Do::SetBrightness(mode))));
    app.on(2, Msg::Do(0, Action::Settings(Do::SetMaterial(Material::Solid))));
}

fn save(ink: &Ink, node: &Node<Action>, name: &str, w: f32, h: f32) {
    let laid = layout(ink, node, w, h);
    if let Some(dir) = std::env::var_os("PILUNE_OUT") {
        std::fs::create_dir_all(&dir).unwrap();
        save_png(&paint(ink, node, &laid, 1.), &std::path::PathBuf::from(dir).join(format!("{name}.png"))).unwrap();
    }
}

fn words(n: &Node<Action>, out: &mut String) {
    match &n.kind {
        Kind::Text(s, _) => { out.push_str(s); out.push('\n'); }
        Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) => k.iter().for_each(|n| words(n, out)),
        _ => {}
    }
}

fn card(app: &App, ink: &Ink, card: Card) -> Node<Action> {
    let at = RectF { x: 1700., y: 10., w: 120., h: 34. };
    let f = frames::pop(&Cx::new(app, 0, ink), &Place::Card(card), 1920., at).unwrap();
    let mut node = f.content;
    node.fill.get_or_insert(f.fill);
    node
}

#[test]
fn do_not_disturb_offers_times_and_crosses_out_the_bell() {
    let ink = Ink::new().unwrap();
    for mode in MODES {
        let mut app = sample::control(&|name| sample_pic(&ink, name), ControlPage::Main);
        look(&mut app, mode);
        app.config.bar.slider_numbers = true;
        app.config.pill.notice_icon = true;
        app.control.power.quiet = Some(false);
        let calm = view::cluster(&Cx::new(&app, 0, &ink), Cluster::Status);
        save(&ink, &card(&app, &ink, Card::Control(ControlPage::Main)), &format!("quiet-off-{mode:?}"), 420., 1080.);
        let until = app.quiet_choices()[0].1;
        app.on(3, Msg::Do(0, Action::Quiet(until)));
        assert_eq!(app.saved.quiet_until, until);
        app.control.power.quiet = Some(true);
        let cx = Cx::new(&app, 0, &ink);
        let quiet = view::cluster(&cx, Cluster::Status);
        assert!(calm != quiet, "the bell tells the difference");
        let bars = col([calm, quiet]).gap(8.).pad(12., 12., 12., 12.).bg(cx.theme().deep);
        save(&ink, &bars, &format!("bell-{mode:?}"), 600., 120.);
        save(&ink, &card(&app, &ink, Card::Control(ControlPage::Main)), &format!("quiet-on-{mode:?}"), 420., 1080.);
    }
}

#[test]
fn background_sounds_fit_the_card_and_every_desktop_size() {
    let ink = Ink::new().unwrap();
    for mode in MODES {
        let mut app = sample::app(&|name| sample_pic(&ink, name));
        look(&mut app, mode);
        app.on(3, Msg::Do(0, sounds::action(sounds::Do::Stop(sounds::Stop::Minutes(30)))));
        app.on(4, Msg::Do(0, sounds::action(sounds::Do::Pick(sounds::Sound::Waves))));
        assert_eq!(app.background_sound(), Some(sounds::Sound::Waves));
        let cx = Cx::new(&app, 0, &ink);
        let chip = view::cluster(&cx, Cluster::Widget("background_sounds"));
        let sizes = [Size::Small, Size::Medium, Size::Large].map(|size| {
            let f = frames::desktop(&cx, "background_sounds", size, [0.; 2]);
            let (w, h) = (f.rect.w, f.rect.h);
            let laid = layout(&ink, &f.content, w, h);
            assert!(laid.rect.w <= w + 0.1 && laid.rect.h <= h + 0.1, "{size:?}");
            stack([Node::new(Kind::Space).size(w, h).radius(f.radius[0]).fill(f.fill), f.content]).size(w, h)
        });
        let open = card(&app, &ink, Card::Widget("background_sounds"));
        let sheet = row([col([chip, open]).gap(16.), row(sizes).gap(16.)]).gap(24.).pad(16., 16., 16., 16.).bg(pilune_core::color::Color::rgb(0x263747));
        save(&ink, &sheet, &format!("sounds-{mode:?}"), 1400., 480.);
    }
}

#[test]
fn picked_clipboard_items_offer_to_delete_them() {
    use pilune_core::{coding::ClipDo, msg::Page};
    let ink = Ink::new().unwrap();
    for mode in MODES {
        let mut app = sample::coding(&|name| sample_pic(&ink, name));
        look(&mut app, mode);
        app.on(3, Msg::Do(0, Action::Open(Place::Panel(Page::Clips))));
        let ids: Vec<u32> = app.coding.shown_clips().iter().map(|c| c.id).collect();
        app.on(4, Msg::Do(0, Action::Clip(ClipDo::Pick { id: ids[1], shift: false })));
        app.on(5, Msg::Do(0, Action::Clip(ClipDo::Pick { id: ids[3], shift: true })));
        let count = app.coding.clip_ui.picked.len();
        assert_eq!(count, 3);
        let cx = Cx::new(&app, 0, &ink);
        let node = view::panel::panel(&cx, Page::Clips).bg(cx.theme().deep);
        let mut text = String::new();
        words(&node, &mut text);
        assert!(text.contains(&pilune_core::tf!("Đã chọn {count}", "{count} selected")), "{text}");
        save(&ink, &node, &format!("picked-{mode:?}"), 438., 900.);
    }
}

#[test]
fn settings_offer_the_new_choices() {
    let ink = Ink::new().unwrap();
    for mode in MODES {
        let mut app = sample::app(&|name| sample_pic(&ink, name));
        look(&mut app, mode);
        app.config.machine.only_high = true;
        app.config.dock.peek = true;
        app.config.music.video_preview = true;
        app.youtube.ready = mode == Brightness::Light;
        let youtube = if app.youtube.ready { pilune_core::t!("Mở thư mục", "Open folder") } else { pilune_core::t!("Thiết lập", "Set up") };
        for (tab, name, wanted) in [
            (Tab::Bar, "bar", vec![pilune_core::t!("Hiện phần trăm trên thanh kéo", "Percentages on sliders")]),
            (Tab::Status, "status", vec![pilune_core::t!("Thứ tự trên thanh", "Order on the bar")]),
            (Tab::Apps, "apps", vec![pilune_core::t!("Xem cả cửa sổ", "Show the whole window")]),
            (Tab::Switch, "switch", vec![pilune_core::t!("Giữ mở khi thả Alt", "Keep open after releasing Alt")]),
            (Tab::Keys, "keys", vec![pilune_core::t!("Tìm kiếm bằng Alt+Space", "Search with Alt+Space")]),
            (Tab::Widgets, "machine", vec![pilune_core::t!("Chỉ hiện khi cao", "Show only when high")]),
            (Tab::Music, "music", vec![pilune_core::t!("Video YouTube trong ô nhạc", "YouTube video in the music tile"), youtube]),
        ] {
            app.on(3, Msg::Do(0, Action::Settings(Do::Open(tab))));
            let s = app.settings.as_mut().unwrap();
            (s.picked, s.advanced, s.window) = ((tab == Tab::Widgets).then_some("machine"), true, Some((1000., 2200.)));
            let f = frames::settings(&Cx::new(&app, 0, &ink), app.settings.as_ref().unwrap());
            let mut text = String::new();
            words(&f.content, &mut text);
            for w in wanted { assert!(text.contains(w), "{tab:?}: {w}"); }
            let mut node = f.content;
            node.fill = Some(f.fill);
            save(&ink, &node, &format!("page-{name}-{mode:?}"), f.rect.w, f.rect.h);
        }
    }
}

#[test]
fn the_music_tile_shows_the_video_the_browser_sends() {
    let ink = Ink::new().unwrap();
    for mode in MODES {
        let mut app = sample::app(&|name| sample_pic(&ink, name));
        look(&mut app, mode);
        app.config.music.video_preview = true;
        app.media.as_mut().unwrap().playing = true;
        app.open = Some(Open { place: Place::Panel(Page::Home), monitor: 0, held: true });
        let px = (0..360u32).flat_map(|y| (0..640u32).flat_map(move |x| [(x / 3) as u8, (y / 2) as u8, 190, 255])).collect();
        let frame = Pic(Arc::new(Bitmap { w: 640, h: 360, px }));
        app.youtube.frame = Some(frame.clone());
        let f = frames::pill(&Cx::new(&app, 0, &ink), 1920.).pop().unwrap();
        let mut seen = false;
        pics(&f.content, &mut |p| seen |= Arc::ptr_eq(&p.0, &frame.0));
        assert!(seen);
        let mut node = f.content;
        node.fill.get_or_insert(f.fill);
        save(&ink, &node, &format!("youtube-{mode:?}"), f.rect.w, f.rect.h);
    }
}

fn pics(n: &Node<Action>, each: &mut impl FnMut(&Pic)) {
    match &n.kind {
        Kind::Pic(p) => each(p),
        Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) => k.iter().for_each(|n| pics(n, each)),
        _ => {}
    }
}
