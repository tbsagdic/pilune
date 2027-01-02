//! Ảnh mẫu chỉ dùng lời tự viết. Đặt PILUNE_OUT để xuất PNG.
use pilune::{view, view::Cx};
use pilune_core::{
    lyrics::{LyricDo as Do, parse_lrc, parse_plain, track_key},
    msg::{Action, Msg, Page, Place},
    sample,
};
use pilune_ui::{
    Ink, Laid, Surface,
    layer::{self, LayerOp},
    layout,
    node::{Align, Key, Kind, Motion, Node, row, stack},
    paint, sample_pic, save_png,
};

fn check_buttons(name: &str, n: &Node<Action>, laid: &Laid) {
    use pilune_ui::hit::{at, build, rect_contains};
    let tree = build(n, laid, (0., 0.), &Default::default());
    let mut checked = 0;
    for t in &tree.targets {
        let Some(label) = &t.label else { continue };
        let x = t.rect.x + t.rect.w * 0.5;
        let y = t.rect.y + t.rect.h * 0.5;
        if !t.is_clickable() || !rect_contains(laid.rect, x, y) || t.clip.is_some_and(|clip| !rect_contains(clip, x, y))
        {
            continue;
        }
        let hit = at(&tree, x, y);
        assert_eq!(hit.map(|h| h.id), Some(t.id), "{name}: {label} trúng {:?}", hit.map(|h| (&h.label, &h.on)));
        checked += 1;
    }
    assert!(checked > 0, "{name}: chưa thử nút nào");
}

const SONG: &str = "[00:00]Sáng nay phố gấp đôi
[00:03]Tờ lịch ngồi trên mái
[00:06]Mây xếp thành con thuyền
[00:09]<00:09>Chở <00:10>mùa <00:11>qua <00:12>ô <00:13>cửa<00:14>
[00:14]Một hôm tôi gặp chiếc đồng hồ cất cả chiều mưa trong ngăn áo
[00:19]窓辺で雲がほどける
[00:23]바람이 접은 지도 🌙
[00:27]
[00:37]Đèn nghiêng soi vệt nắng
[00:40]Màu xanh vừa ghé qua
[00:43]Cây bàng còn thức giấc
[00:46]Bên kia một dòng sông";

#[test]
fn lyrics_sync_follows_playback_and_is_specific_to_one_recording() {
    let ink = Ink::new().unwrap();
    let mut app = sample::app(&|name| sample_pic(&ink, name));
    let m = app.media.as_mut().unwrap();
    m.length = 57000;
    m.position = 7100;
    m.playing = false;
    m.can_seek = true;
    let key = track_key(m).unwrap();
    let id = key.id();
    app.config.music.lyrics = true;
    app.lyrics.insert(key, Some(parse_lrc("[00:01]one\n[00:03]two\n[00:06]three")));
    app.on(0, Msg::Do(0, Action::Open(Place::Panel(Page::Lyrics))));
    let sync = |key, row| Msg::Do(0, Action::Lyric(Do::Sync(key, row)));
    app.on(1, sync(id, Some(1)));
    assert_eq!(app.lyric_delay(id), 4100);
    assert_eq!(app.current_lyric(), Some("two"));
    app.on(2, sync(id + 1, Some(0)));
    assert_eq!(app.lyric_delay(id + 1), 0);
    app.on(3, Msg::Do(0, Action::Lyric(Do::Seek(id, 2))));
    assert_eq!(app.media.as_ref().unwrap().position, 10100);
    app.on(4, sync(id, None));
    assert!(app.saved.lyric_delays.is_empty());

    // A shorter intro needs the opposite sign. Replaying the same title with
    // a different duration must not inherit that correction.
    app.media.as_mut().unwrap().position = 2000;
    app.on(5, sync(id, Some(1)));
    assert_eq!(app.lyric_delay(id), -1000);
    assert_eq!(app.current_lyric(), Some("two"));
    app.on(6, Msg::Do(0, Action::Lyric(Do::Seek(id, 2))));
    assert_eq!(app.media.as_ref().unwrap().position, 5000);
    let mut alternate = app.media.clone().unwrap();
    alternate.length += 20_000;
    let alternate_id = track_key(&alternate).unwrap().id();
    assert_eq!(app.lyric_delay(alternate_id), 0);
    assert_eq!(app.lyric_position(&alternate, alternate_id, 6), 5000);
}

#[test]
fn lyrics_gallery_and_clicks() {
    let ink = Ink::new().unwrap();
    let mut app = sample::app(&|name| sample_pic(&ink, name));
    let m = app.media.as_mut().unwrap();
    m.title = "Thành phố giấy".into();
    m.artist = "Vòm Xanh".into();
    m.length = 57000;
    m.position = 0;
    m.at = 0;
    let key = track_key(m).unwrap();
    app.config.pill.pages.clear();
    app.on(0, Msg::Do(0, Action::Open(Place::Panel(Page::Lyrics))));
    for english in [false, true] {
        pilune_core::lang::set_english(english);
        let show = |app: &pilune_core::app::App, name: &str| {
            let n = view::panel(&Cx::new(app, 0, &ink), Page::Lyrics);
            let l = layout(&ink, &n, 438., 600.);
            let expected = match name {
                "stopped" => 170.,
                "search" | "trong" | "network" | "off" => 278.,
                _ => 510.,
            };
            assert_eq!(l.rect.h, expected);
            check_buttons(name, &n, &l);
            let bitmap = paint(&ink, &n, &l, 1.);
            if name == "nua-cau" {
                let peak = |left: usize| {
                    (265..295)
                        .flat_map(|y| (left..left + 56).map(move |x| (y * 438 + x) * 4))
                        .map(|i| bitmap.px[i + 2])
                        .max()
                        .unwrap()
                };
                // Upcoming words must remain legible and visibly dimmer than sung words.
                let (sung, upcoming) = (peak(30), peak(190));
                assert!(sung > 235 && upcoming >= 190 && sung.saturating_sub(upcoming) >= 40, "đầu {}, cuối {}", sung, upcoming);
            }
            if let Some(dir) = std::env::var_os("PILUNE_OUT") {
                let dir = std::path::Path::new(&dir);
                std::fs::create_dir_all(dir).unwrap();
                let lang = if english { "en" } else { "vi" };
                save_png(&bitmap, &dir.join(format!("{lang}-{name}.png"))).unwrap();
            }
        };
        app.lyrics.retry(&key);
        show(&app, "search");
        app.lyrics.insert(key.clone(), None);
        show(&app, "trong");
        app.lyrics.fail(key.clone());
        show(&app, "network");
        app.config.music.lyrics = false;
        show(&app, "off");
        app.config.music.lyrics = true;
        app.lyrics.insert(key.clone(), Some(parse_lrc(SONG)));
        for (time, name) in
            [(6500, "hat"), (11500, "nua-cau"), (15000, "dai"), (19500, "nhat"), (23000, "han"), (28000, "instrumental")]
        {
            app.now = time;
            show(&app, name);
        }
        app.on(28100, Msg::Do(0, Action::Lyric(Do::Scroll(-1))));
        show(&app, "cuon");
        app.on(28200, Msg::Do(0, Action::Lyric(Do::Menu(8))));
        show(&app, "copy");
        app.lyrics.follow();
        app.lyrics.insert(key.clone(), parse_plain("Giấy gấp thành phố\nĐèn gấp thành sao\nCửa sổ đung đưa"));
        show(&app, "normal");
        let old = app.media.take();
        show(&app, "stopped");
        app.media = old;
    }
    pilune_core::lang::set_english(false);
}

#[test]
fn lyrics_180_seconds_on_500_lines() {
    let ink = Ink::new().unwrap();
    let mut app = sample::app(&|name| sample_pic(&ink, name));
    let m = app.media.as_mut().unwrap();
    m.title = "Đường mây".into();
    m.artist = "Bức tường giấy".into();
    (m.at, m.position, m.length) = (0, 0, 1_500_000);
    let key = track_key(m).unwrap();
    let raw: String = (0..500).map(|i| format!("[{:02}:{:02}]Gấp mây thành phố {i}\n", i / 20, i % 20 * 3)).collect();
    let song = parse_lrc(&raw);
    assert_eq!(song.lines.len(), 500);
    app.lyrics.insert(key, Some(song));
    let mut old = layer::LayerTree::default();
    let (mut paints, mut peak, mut count) = (0, 0, 0);
    for ms in (0..180_000).step_by(100) {
        app.now = ms;
        let n = view::lyrics(&Cx::new(&app, 0, &ink), 438., 510.);
        let laid = layout(&ink, &n, 438., 510.);
        let new = layer::extract(Key::of("page"), &n, &laid);
        let mut bytes = 0;
        let mut live = 0;
        for l in &new.layers {
            if matches!(l.motion, Motion::Lyric(_)) {
                live += 1;
                bytes += (l.rect.w.ceil() as usize + 2) * (l.rect.h.ceil() as usize + 2) * 4;
            }
        }
        peak = peak.max(bytes);
        count = count.max(live);
        for op in layer::diff(&old, &new) {
            match op {
                LayerOp::Repaint { motion: Motion::Lyric(_), .. } => panic!("vẽ lại câu {op:?}"),
                LayerOp::FadeIn { motion: Motion::Lyric(_), .. } => paints += 1,
                _ => {}
            }
        }
        old = new;
    }
    println!("180 s / 500 câu, 1800 lần dựng: {paints} lần vẽ câu, tối đa {count} lớp, {peak} byte BGRA ở 100%");
    assert!((60..=70).contains(&paints) && count <= 14);
}

#[test]
fn simultaneous_rows_sweep_together_until_the_next_timestamp() {
    fn sweeps(n: &Node<Action>, out: &mut Vec<(String, u64)>) {
        if let (Kind::Text(text, _), Some(sweep)) = (&n.kind, &n.sweep) {
            assert_eq!(n.opacity, 1.);
            out.push((text.clone(), sweep.marks[0].0));
        }
        if let Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) = &n.kind {
            for kid in k { sweeps(kid, out); }
        }
    }
    let ink = Ink::new().unwrap();
    let mut app = sample::app(&|name| sample_pic(&ink, name));
    let m = app.media.as_mut().unwrap();
    (m.at, m.position, m.playing) = (0, 0, true);
    let song = parse_lrc("[00:01]테스트\n[00:01]<00:01.2>Sample B<00:02>\n[00:05]C");
    app.lyrics.insert(track_key(m).unwrap(), Some(song));
    let mut at = |now| {
        app.now = now;
        let mut out = vec![];
        sweeps(&view::lyrics(&Cx::new(&app, 0, &ink), 438., 510.), &mut out);
        out
    };
    assert_eq!(at(4999), [("테스트".into(), 1000), ("Sample B".into(), 1200)]);
    assert_eq!(at(5000), [("C".into(), 5000)]);
}

#[test]
fn word_sweep_changes_at_the_exact_line_boundary() {
    fn sweep(n: &Node<Action>) -> Option<&pilune_ui::node::Sweep> {
        n.sweep.as_deref().or_else(|| match &n.kind {
            Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) => k.iter().find_map(sweep),
            _ => None,
        })
    }
    let ink = Ink::new().unwrap();
    let mut app = sample::app(&|name| sample_pic(&ink, name));
    let m = app.media.as_mut().unwrap();
    m.at = 0;
    m.position = 0;
    m.playing = true;
    app.lyrics.insert(track_key(m).unwrap(), Some(parse_lrc("[00:01]First line\n[00:05]Second line\n[00:09]Last line")));
    app.on(0, Msg::Do(0, Action::Open(Place::Panel(Page::Lyrics))));
    for (now, onset) in [(999, None), (1000, Some(1000)), (4720, Some(1000)), (4999, Some(1000)), (5000, Some(5000))] {
        app.now = now;
        let panel = view::panel(&Cx::new(&app, 0, &ink), Page::Lyrics);
        assert_eq!(sweep(&panel).map(|s| s.marks[0].0), onset, "at {now} ms");
    }
    let m = app.media.as_mut().unwrap();
    m.playing = false;
    m.position = 4900;
    let panel = view::panel(&Cx::new(&app, 0, &ink), Page::Lyrics);
    let paused = sweep(&panel).unwrap();
    assert_eq!((paused.position, paused.playing, paused.marks[0].0), (4900, false, 1000));
}

#[test]
fn instant_lyrics_do_not_schedule_line_slides_in_either_view() {
    let ink = Ink::new().unwrap();
    let mut app = sample::app(&|name| sample_pic(&ink, name));
    app.config.pill.pages = vec![pilune_core::config::PillPage { id: "lyrics".into(), ..Default::default() }];
    app.pill_page = 1;
    app.config.bar.slide = 0;
    let m = app.media.as_mut().unwrap();
    m.position = 11000;
    m.at = 0;
    app.lyrics.insert(track_key(m).unwrap(), Some(parse_lrc(SONG)));
    for page in [Page::Home, Page::Lyrics] {
        app.on(0, Msg::Do(0, Action::Open(Place::Panel(page))));
        let n = view::panel(&Cx::new(&app, 0, &ink), page);
        let l = layout(&ink, &n, 438., 600.);
        let layers = layer::extract(Key(0), &n, &l);
        assert!(layers.layers.iter().any(|s| s.key == Key::of("lyrics-viewport")));
        assert!(!layers.layers.iter().any(|s| matches!(s.motion, Motion::Lyric(_) | Motion::Progress(1..))));
    }
}

#[test]
fn held_lyric_and_seek_bar_belong_to_the_original_track() {
    use pilune_core::msg::Event;
    use pilune_ui::{hit, node::Gesture};
    let ink = Ink::new().unwrap();
    let mut app = sample::app(&|name| sample_pic(&ink, name));
    app.on(0, Msg::Do(0, Action::Open(Place::Panel(Page::Lyrics))));
    let mut m = app.media.clone().unwrap();
    m.can_seek = true;
    m.length = 57000;
    m.position = 0;
    let mut controls = |title: &str| {
        m.title = title.into();
        app.on(0, Msg::Event(Event::Media(Some(m.clone()))));
        app.lyrics.insert(track_key(&m).unwrap(), Some(parse_lrc(SONG)));
        let n = view::panel(&Cx::new(&app, 0, &ink), Page::Lyrics);
        let l = layout(&ink, &n, 438., 600.);
        let tree = hit::build(&n, &l, (0., 0.), &Default::default());
        let line = tree.targets.iter().find(|t| t.label.as_deref() == Some("Tờ lịch ngồi trên mái")).unwrap();
        let slot = tree.targets.iter().find_map(|t| t.drag.as_ref().map(|d| d.slot)).unwrap();
        (line.gesture(Gesture::Click).unwrap().clone(), slot)
    };
    let (click, old) = controls("Gió");
    let (_, new) = controls("Mây");
    app.on(1, Msg::Do(0, click));
    assert_eq!((app.seeking(), old == new), (false, false));
}

#[test]
fn the_sleep_timer_opens_from_the_lyrics_page_and_shows_what_is_left() {
    use pilune_core::{color::Color, music_timer::Do as Timer};
    use pilune_ui::{hit, node::{Gesture, col}};
    let ink = Ink::new().unwrap();
    let mut app = sample::app(&|name| sample_pic(&ink, name));
    let m = app.media.as_mut().unwrap();
    (m.length, m.position, m.at, m.playing) = (57_000, 7_000, 0, true);
    let key = track_key(m).unwrap();
    app.lyrics.insert(key, Some(parse_lrc(SONG)));
    let page = |app: &pilune_core::app::App, name: &str, light: bool| {
        let mut n = view::lyrics(&Cx::new(app, 0, &ink), 438., 510.);
        if light { pilune::frames::light_content(&mut n); }
        let back = if light { Color::rgb(0xf4f0ee) } else { Color::rgb(0x1c1c20) };
        let n = col([n]).bg(back);
        let l = layout(&ink, &n, 438., 510.);
        check_buttons(name, &n, &l);
        if let Ok(out) = std::env::var("PILUNE_OUT") {
            save_png(&paint(&ink, &n, &l, 1.5), &std::path::Path::new(&out).join(format!("{name}.png"))).unwrap();
        }
        let tree = hit::build(&n, &l, (0., 0.), &Default::default());
        tree.targets.iter().filter_map(|t| match t.gesture(Gesture::Click) {
            Some(Action::MusicTimer(what)) => Some(*what),
            _ => None,
        }).collect::<Vec<_>>()
    };
    assert_eq!(page(&app, "sleep-timer-closed", false), [Timer::Open]);
    app.on(0, Msg::Do(0, Action::MusicTimer(Timer::Open)));
    let choices = [Timer::Open, Timer::Minutes(15), Timer::Minutes(30), Timer::Minutes(60), Timer::Song];
    assert_eq!(page(&app, "sleep-timer-dark", false), choices);
    assert_eq!(page(&app, "sleep-timer-light", true), choices);
    app.on(0, Msg::Do(0, Action::MusicTimer(Timer::Minutes(30))));
    assert_eq!(page(&app, "sleep-timer-set", false), [Timer::Open]);
    app.on(0, Msg::Do(0, Action::MusicTimer(Timer::Open)));
    assert_eq!(page(&app, "sleep-timer-set-open", false).last(), Some(&Timer::Off));
    // A live stream has no end to wait for.
    app.media.as_mut().unwrap().length = 0;
    assert!(!page(&app, "sleep-timer-stream", false).contains(&Timer::Song));
}

#[test]
fn lyrics_entry_points_and_reduced_motion() {
    use pilune_ui::{hit, node::Gesture};
    let ink = Ink::new().unwrap();
    let mut app = sample::app(&|name| sample_pic(&ink, name));
    let m = app.media.as_mut().unwrap();
    m.title = "Phố mây".into();
    m.artist = "Bút chì".into();
    m.position = 11000;
    m.at = 0;
    app.now = 0;
    app.pill = pilune_core::app::Pill::Media(m.clone());
    app.lyrics.insert(track_key(m).unwrap(), Some(parse_lrc(SONG)));
    let cx = Cx::new(&app, 0, &ink);
    for n in [view::pill_body(&cx), view::panel(&cx, Page::Home)] {
        let l = layout(&ink, &n, 900., 1500.);
        let tree = hit::build(&n, &l, (0., 0.), &Default::default());
        let t = tree
            .targets
            .iter()
            .find(|t| matches!(t.gesture(Gesture::Click), Some(Action::Open(Place::Panel(Page::Lyrics)))))
            .unwrap();
        let r = t.rect;
        assert_eq!(hit::at(&tree, r.x + r.w * 0.5, r.y + r.h * 0.5).unwrap().id, t.id);
    }
    app.reduced_motion = true;
    app.media.as_mut().unwrap().can_seek = false;
    let n = view::lyrics(&Cx::new(&app, 0, &ink), 438., 320.);
    let l = layout(&ink, &n, 438., 320.);
    assert!(l.rect.h <= 320.);
    let tree = hit::build(&n, &l, (0., 0.), &Default::default());
    assert!(!tree.targets.iter().any(|t| matches!(t.gesture(Gesture::Click), Some(Action::Lyric(Do::Seek(..))))));
    assert!(!layer::extract(Key(0), &n, &l).layers.iter().any(|l| matches!(l.motion,Motion::Progress(t) if t>0)));
}

#[test]
fn one_minute_of_lyrics_on_each_page() {
    use pilune_core::msg::Event;
    let ink = Ink::new().unwrap();
    for page in [0, 1] {
        let mut app = sample::app(&|name| sample_pic(&ink, name));
        let m = app.media.as_mut().unwrap();
        (m.at, m.position, m.length, m.playing) = (0, 0, 120_000, true);
        let raw: String = (0..40).map(|i| format!("[{:02}:{:02}]Câu mẫu {i}\n", i / 20, i % 20 * 3)).collect();
        app.lyrics.insert(track_key(m).unwrap(), Some(parse_lrc(&raw)));
        app.pill_page = page;
        app.on(0, Msg::Do(0, Action::Open(Place::Panel(Page::Home))));
        let mut old = layer::LayerTree::default();
        let (mut builds, mut paints) = (0, 0);
        let mut now = 0;
        while now < 60_000 {
            let n = view::panel(&Cx::new(&app, 0, &ink), Page::Home);
            let new = layer::extract(Key::of("page"), &n, &layout(&ink, &n, 438., 1000.));
            builds += usize::from(new.layers.iter().any(|l| l.key == Key::of("lyrics-viewport")));
            paints += layer::diff(&old, &new).iter().filter(|op| matches!(op,
                LayerOp::FadeIn { motion: Motion::Lyric(_), .. } | LayerOp::Repaint { motion: Motion::Lyric(_), .. }
            )).count();
            old = new;
            let [lyrics, other] = app.wake_deadlines(now);
            if page == 0 { assert_eq!(lyrics, None); }
            let Some(next) = [lyrics, other].into_iter().flatten().min() else { break };
            now = next.max(now + 1);
            app.on(now, Msg::Event(Event::Wake));
        }
        println!("Trang {} trong 60 s, dựng lời {builds}, vẽ lớp câu {paints}", page + 1);
        if page == 0 { assert_eq!((builds, paints), (0, 0)); }
        else { assert!((20..=25).contains(&builds) && (20..=32).contains(&paints)); }
    }
}

#[test]
fn lyrics_on_light_and_dark_wallpapers() {
    use pilune_core::{color, data::Bitmap};
    let ink = Ink::new().unwrap();
    for (tone, bgra) in [("light", [242, 208, 171, 255]), ("dark", [45, 30, 23, 255])] {
        let mut app = sample::app(&|name| sample_pic(&ink, name));
        app.themes[0] = color::theme(&Bitmap { w: 4, h: 4, px: bgra.repeat(16) }, None);
        app.config.music.album_background = pilune_core::config::AlbumBackground::WholePanel;
        app.config.pill.shape = pilune_core::config::Shape::Floating;
        app.config.pill.tiles = ["music", "timer", "focus", "calendar"].map(String::from).into();
        let m = app.media.as_mut().unwrap();
        m.cover = Some(sample_pic(&ink, if tone == "light" { "bierstadt-small" } else { "cover" }));
        let art = Surface::cover(9, None).with_preview(m.cover.clone());
        m.title = "Thành phố giấy".into();
        m.artist = "Vòm Xanh".into();
        (m.length, m.position, m.at) = (57000, 11500, 0);
        app.lyrics.insert(track_key(m).unwrap(), Some(parse_lrc(SONG)));
        app.on(0, Msg::Do(0, Action::Open(Place::Panel(Page::Lyrics))));
        assert_eq!(app.page_index(), 1);
        assert!(!app.lyrics_from_media());
        for name in ["phat", "dao", "dai", "paused", "normal", "search", "not-started"] {
            let m = app.media.as_mut().unwrap();
            m.playing = name != "paused";
            m.position = match name { "dao" => 31_500, "dai" => 15_000, "phat" => 11_500, _ => 6_500 };
            if name == "normal" {
                app.lyrics.insert(track_key(m).unwrap(), parse_plain("Dòng suối nhỏ\nMùa hè qua bến\nNắng đậu trên tay"));
            }
            if name == "search" {
                let key = track_key(app.media.as_ref().unwrap()).unwrap();
                app.lyrics.retry(&key);
                app.lyrics.request_if_needed(key);
            }
            if name == "not-started" { app.media = None; }
            let mut cx = Cx::new(&app, 0, &ink);
            cx.art = app.media.as_ref().map(|_| &art);
            let n = view::panel(&cx, Page::Home);
            let l = layout(&ink, &n, 438., 900.);
            if name == "phat" {
                app.pill_page = 0;
                let mut cx = Cx::new(&app, 0, &ink);
                cx.art = Some(&art);
                let home = view::panel(&cx, Page::Home);
                compare_pages(&ink, tone, home, n.clone());
                app.pill_page = 1;
            }
            let tree = pilune_ui::hit::build(&n, &l, (0., 0.), &Default::default());
            assert!(!tree.targets.iter().any(|t| t.on.iter().any(|(_, a)| a == &Action::Back)));
            assert!(tree.targets.iter().any(|t| t.on.iter().any(|(_, a)| {
                matches!(a, Action::Settings(pilune_core::settings::Do::PillPage(0)))
            })));
            for scale in [1., 1.5] {
                if let Some(dir) = std::env::var_os("ANH_PILL") {
                    let dir = std::path::Path::new(&dir);
                    std::fs::create_dir_all(dir).unwrap();
                    let file = dir.join(format!("lyrics-{name}-{tone}-{}.png", scale * 100.));
                    save_png(&paint(&ink, &n, &l, scale), &file).unwrap();
                }
            }
        }
    }
}

// Dùng cùng bìa neo trên, trang lời phủ kín chiều cao. Chỉ dịch hai phần nội dung như lúc kéo trong Win.
fn compare_pages(ink: &Ink, tone: &str, a: Node<Action>, b: Node<Action>) {
    fn shift(l: &mut Laid, dx: f32) {
        l.rect.x += dx;
        for kid in &mut l.kids { shift(kid, dx); }
    }
    let w = view::PANEL_W;
    let check = |n: &Node<Action>, tall: f32| {
        let l = layout(ink, n, w, 900.);
        let tree = layer::extract(Key::of("panel"), n, &l);
        // Trên trang chính, toạ độ ô nhạc tính từ đầu vùng cuộn, dưới hàng tiêu đề.
        let rect = |name| {
            let find = |key| tree.layers.iter().find(|s| s.key == key).unwrap();
            let layer = find(Key::at(name, 9));
            let mut rect = layer.rect;
            if let Some(parent) = layer.parent {
                rect.x += find(parent).rect.x;
                rect.y += find(parent).rect.y;
            }
            rect
        };
        let video = rect("home-video");
        assert_eq!((video.x, video.y, video.w, video.h), (0., 0., w, tall));
        (l.rect.h, rect("media-art-cover"))
    };
    let (ha, ra) = check(&a, w);
    let (hb, rb) = check(&b, 548.);
    assert_eq!(ra, rb, "bìa nhỏ không dịch khi đổi trang");
    let Some(dir) = std::env::var_os("ANH_PILL") else { return };
    let dir = std::path::Path::new(&dir);
    std::fs::create_dir_all(dir).unwrap();
    let h = (ha + hb) * 0.5;
    let Kind::Stack(mut layers) = a.kind.clone() else { unreachable!() };
    let Kind::Stack(mut right) = b.kind.clone() else { unreachable!() };
    let left = layers.pop().unwrap();
    let right = right.pop().unwrap();
    assert_eq!(left.motion, Motion::PageBack);
    let mut la = layout(ink, &left, w, ha);
    let mut lb = layout(ink, &right, w, hb);
    shift(&mut la, -w * 0.5);
    shift(&mut lb, w * 0.5);
    layers.extend([left, right]);
    let middle = stack(layers).size(w, h).radius(view::PANEL_RAD);
    let mut lm = layout(ink, &middle, w, h);
    lm.kids.pop();
    lm.kids.pop();
    lm.kids.extend([la, lb]);
    let pair = row([a, b]).align(Align::Start).gap(12.);
    let lp = layout(ink, &pair, w * 2. + 12., 900.);
    for scale in [1., 1.5] {
        for (name, node, l) in [("two-pages", &pair, &lp), ("giua-luot", &middle, &lm)] {
            let file = dir.join(format!("lyrics-{name}-{tone}-{}.png", scale * 100.));
            save_png(&paint(ink, node, l, scale), &file).unwrap();
        }
    }
}

#[test]
fn lyrics_swipe_both_ways_with_scrolling_and_shared_art() {
    use pilune::{frames, view::Cx};
    use pilune_ui::{Ui, Win};
    let ui = Ui::new().unwrap();
    let ink = ui.ink();
    let mut app = sample::app(&|name| sample_pic(ink, name));
    app.monitors[0].rect.h = 460;
    app.config.pill.tiles = ["music", "timer", "focus", "calendar", "notifications", "todos"].map(String::from).into();
    app.config.music.album_background = pilune_core::config::AlbumBackground::WholePanel;
    let m = app.media.as_ref().unwrap();
    // Một nguồn Composition đổi độ sáng thay cho bộ giải mã và luồng nhạc thật.
    let comp = ui.compositor();
    let sprite = comp.CreateSpriteVisual().unwrap();
    let mut size = sprite.Size().unwrap();
    (size.x, size.y) = (64., 64.);
    sprite.SetSize(size).unwrap();
    sprite.SetBrush(&comp.CreateColorBrushWithColor(windows::UI::Color {
        A: 255, R: 88, G: 120, B: 200,
    }).unwrap()).unwrap();
    let fade = comp.CreateScalarKeyFrameAnimation().unwrap();
    fade.InsertKeyFrame(0., 0.4).unwrap();
    fade.InsertKeyFrame(1., 1.).unwrap();
    sprite.StartAnimation(windows::core::h!("Opacity"), &fade).unwrap();
    let video = comp.CreateVisualSurface().unwrap();
    video.SetSourceVisual(&sprite).unwrap();
    video.SetSourceSize(size).unwrap();
    let brush = comp.CreateSurfaceBrushWithSurface(&video).unwrap();
    let art = Surface::cover(9, Some(brush.clone())).with_preview(m.cover.clone());
    app.lyrics.insert(track_key(m).unwrap(), Some(parse_lrc(SONG)));
    app.on(0, Msg::Do(0, Action::Open(Place::Panel(Page::Home))));
    let mut frame = |i| {
        app.pill_page = i;
        let cx = Cx { art: Some(&art), ..Cx::new(&app, 0, ink) };
        frames::pill(&cx, 1920.).remove(0)
    };
    let win = Win::new(&ui, false, |_| {}).unwrap();
    win.set(vec![frame(0)]);
    win.paging(0, 2, |i| Action::Settings(pilune_core::settings::Do::PillPage(i)));
    for dest in [1, 0] {
        let (trees, paints, _) = win.measure_swipe(60, |i| { assert_eq!(i, dest); frame(i) });
        println!("Trang {} qua 60 bước, dựng {trees}, vẽ {paints}", dest + 1);
        assert_eq!(trees, 1);
        assert!(brush.Surface().is_ok());
    }
    win.set(vec![]);
}

#[test]
fn interlude_dots_finish_when_the_next_line_starts() {
    let ink = Ink::new().unwrap();
    let mut app = sample::app(&|name| sample_pic(&ink, name));
    let m = app.media.as_mut().unwrap();
    (m.length, m.position, m.at, m.playing) = (57_000, 31_500, 0, true);
    app.lyrics.insert(track_key(m).unwrap(), Some(parse_lrc(SONG)));
    app.on(0, Msg::Do(0, Action::Open(Place::Panel(Page::Lyrics))));
    for rate in [1000, 500, 2000] {
        app.media.as_mut().unwrap().rate_milli = rate;
        let n = view::panel(&Cx::new(&app, 0, &ink), Page::Home);
        let l = layout(&ink, &n, view::PANEL_W, 900.);
        let tree = layer::extract(Key::of("panel"), &n, &l);
        let end = tree.layers.iter().filter_map(|s| match s.motion {
            Motion::Interlude { delay, duration } => Some(delay + duration),
            _ => None,
        }).max();
        assert_eq!(end, Some(5_500_000 / rate));
    }
}

#[test]
fn lyrics_contrast_and_interlude_on_bright_covers() {
    use pilune_core::{color::WHITE, config::AlbumBackground, data::{Bitmap, Pic}};
    use pilune_ui::surface::wcag_contrast;
    let ink = Ink::new().unwrap();
    let mut worst = f32::MAX;
    for pixel in [[255; 4], [205, 247, 255, 255]] {
        let pic = Pic(std::sync::Arc::new(Bitmap { w: 64, h: 64, px: pixel.repeat(64 * 64) }));
        let art = Surface::cover(9, None).with_preview(Some(pic.clone()));
        let mut app = sample::app(&|name| sample_pic(&ink, name));
        app.config.music.album_background = AlbumBackground::WholePanel;
        let m = app.media.as_mut().unwrap();
        m.cover = Some(pic);
        (m.length, m.position, m.at) = (57_000, 6_500, 0);
        app.lyrics.insert(track_key(m).unwrap(), Some(parse_lrc(SONG)));
        app.on(0, Msg::Do(0, Action::Open(Place::Panel(Page::Lyrics))));
        for surface in [None, Some(&art)] {
            let cx = Cx { art: surface, ..Cx::new(&app, 0, &ink) };
            let mut panel = view::panel(&cx, Page::Home);
            let l = layout(&ink, &panel, view::PANEL_W, 900.);
            let Kind::Stack(layers) = &mut panel.kind else { unreachable!() };
            layers.last_mut().unwrap().opacity = 0.;
            let bitmap = paint(&ink, &panel, &l, 1.);
            for y in 145..510 {
                for x in 20..418 {
                    let i = ((y * bitmap.w + x) * 4) as usize;
                    let px = &bitmap.px[i..];
                    worst = worst.min(wcag_contrast(WHITE, (px[2], px[1], px[0])));
                }
            }
        }
        for playing in [true, false] {
            let m = app.media.as_mut().unwrap();
            m.position = 31_500;
            m.playing = playing;
            let n = view::panel(&Cx::new(&app, 0, &ink), Page::Home);
            let l = layout(&ink, &n, view::PANEL_W, 900.);
            let tree = layer::extract(Key::of("panel"), &n, &l);
            let dots: Vec<_> = tree.layers.iter().filter(|s| matches!(s.motion, Motion::Interlude { .. })).collect();
            assert_eq!(dots.len(), 3);
            assert!(dots[0].opacity > dots[1].opacity && dots[1].opacity > dots[2].opacity);
            assert_eq!(dots.iter().any(|s| matches!(s.motion, Motion::Interlude { duration: 1.., .. })), playing);
        }
    }
    println!("Tương phản chữ trắng trên nền lời sáng nhất {worst:.2}:1");
    assert!(worst >= 4.5);
}
