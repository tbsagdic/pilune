//! Trang lời. Chỉ dựng vùng nhìn và vài câu đệm ở hai mép.
use super::panel::{HOME_HEADER_H, home_media};
use super::{Cx, ellipsis, icon_button, small_button};
use pilune_core::color::{MUTED, WHITE};
use pilune_core::lyrics::{LyricDo as Do, Lyrics, Provider, guess_words, track_key};
use pilune_core::msg::Action;
use pilune_core::music_timer::{Do as Timer, Ends};
use pilune_core::{t, tf};
use pilune_ui::layout;
use pilune_ui::node::{
    Align, Gesture, Key, Kind, Len, Motion, Node, Sweep, TextStyle, col, icon, row, space, text,
};

pub(super) fn animating(cx: &Cx) -> bool {
    let app = cx.app;
    app.config.bar.slide != 0
        && !app.reduced_motion
        && !app.away
        && !app.fullscreen.get(cx.monitor).copied().unwrap_or(false)
}

fn header(cx: &Cx, w: f32) -> Node<Action> {
    // Là một trang của pill thì vuốt sang trang khác, không cần nút quay lại.
    let back = cx
        .app
        .lyrics_from_media()
        .then(|| icon_button("f-chevron-left", 16., t!("Quay lại", "Back"), Action::Back).radius(14.));
    let title = if cx.app.lyrics_from_media() { t!("Lời bài hát", "Lyrics").to_owned() }
        else { super::panel::page_title(cx, cx.app.page_index()) };
    let mut heading: Vec<_> = back.into_iter().collect();
    heading.push(ellipsis(title, 20., 650).grow());
    if cx.app.config.music.lyrics
        && let Some(key) = cx.app.media.as_ref().and_then(track_key)
        && let Some(Some(song)) = cx.app.lyrics.get(&key)
    {
        let (label, url) = match song.provider {
            Provider::BetterLyrics => ("Better Lyrics", "https://docs.betterlyrics.org/"),
            Provider::Lrclib => ("LRCLIB", "https://lrclib.net/"),
        };
        let delay = cx.app.lyric_delay(key.id());
        if delay != 0 && !song.plain {
            let label = format!("{:+.2} s ↺", delay as f64 / 1000.);
            heading.push(text(label.clone(), 13., 600).button(label, Action::Lyric(Do::Sync(key.id(), None))));
        }
        heading.push(text(label, 12., 600).color(MUTED).button(label, Action::Url(url.into())));
    }
    if cx.app.media.is_some() || cx.app.music_timer.ends.is_some() { heading.push(timer_button(cx)); }
    let title = row(heading).gap(10.).size(w, HOME_HEADER_H).pad(20., 0., 20., 0.);
    let mut parts = vec![title];
    if cx.app.music_timer.open { parts.push(timer_choices(cx, w)); }
    if let Some(m) = &cx.app.media {
        parts.push(row([home_media(cx, m, true).grow()]).w(Len::Px(w)).pad(18., 0., 18., 0.));
    }
    col(parts)
}

/// A clock while nothing is set, otherwise when the music stops.
fn timer_button(cx: &Cx) -> Node<Action> {
    let name = t!("Hẹn giờ tắt nhạc", "Sleep timer");
    let Some(ends) = cx.app.music_timer.ends else {
        return icon_button("f-timer", 15., name, Action::MusicTimer(Timer::Open)).radius(14.);
    };
    let left = match ends {
        Ends::Song => t!("Hết bài", "End of song").into(),
        Ends::At(_) => { let n = cx.app.music_minutes_left().unwrap_or(0); tf!("{n} phút", "{n} min") },
    };
    let accent = cx.theme().accent_light;
    row([icon("f-timer", 15.).color(accent), text(left, 13., 600).color(accent)]).gap(6.).center()
        .h(Len::Px(28.)).pad(10., 0., 11., 0.).radius(14.).bg(accent.alpha(0.20)).hover(WHITE.alpha(0.10))
        .button(name, Action::MusicTimer(Timer::Open))
}

fn timer_choices(cx: &Cx, w: f32) -> Node<Action> {
    let chip = |label: String, what| small_button(label, Action::MusicTimer(what)).radius(14.);
    let mut chips: Vec<_> = [15, 30, 60].map(|n| chip(tf!("{n} phút", "{n} min"), Timer::Minutes(n))).into();
    if cx.app.song_can_end_music() { chips.push(chip(t!("Hết bài", "End of song").into(), Timer::Song)); }
    if cx.app.music_timer.ends.is_some() { chips.push(chip(t!("Tắt", "Off").into(), Timer::Off)); }
    row(chips).gap(6.).w(Len::Px(w)).pad(20., 0., 20., 10.)
}

fn status(message: &'static str, action: Option<(&'static str, Do)>) -> Node<Action> {
    let mut nodes = vec![text(message, 16., 600).color(WHITE.alpha(0.8))];
    if let Some((label, a)) = action {
        nodes.push(small_button(label, Action::Lyric(a)));
    }
    col(nodes).center().gap(16.).pad(0., 0., 0., 36.)
}

pub fn lyrics(cx: &Cx, w: f32, max_h: f32) -> Node<Action> {
    let app = cx.app;
    let key = app.media.as_ref().and_then(track_key);
    let cached = key.as_ref().and_then(|k| app.lyrics.get(k));
    let ready = app.config.music.lyrics && matches!(cached, Some(Some(l)) if !l.lines.is_empty());
    let h = max_h.min(if ready { 510. } else if app.media.is_some() { 278. } else { 170. });
    let header = header(cx, w);
    let room = (h - layout(cx.ink, &header, w, h).rect.h).max(0.);
    let body = if !app.config.music.lyrics {
        status(t!("Đã tắt lời bài hát", "Lyrics are off"), Some((t!("Bật lời", "Enable lyrics"), Do::Enable)))
    } else if let Some(m) = &app.media
        && let Some(key) = key
    {
        match cached {
            None if !m.playing => status(t!("Nhạc đang tạm dừng", "Music paused"), None),
            None => status(t!("Đang tìm lời…", "Looking for lyrics…"), None),
            Some(Some(lyr)) if !lyr.lines.is_empty() => {
                let footer = footer(cx, lyr.plain);
                let footer_h = if footer.is_some() { 44_f32.min(room * 0.45) } else { 0. };
                let view = verses(cx, lyr, app.lyric_position(m, key.id(), app.now), key.id(), w, room - footer_h);
                if let Some(footer) = footer { col([view, footer.size(w, footer_h)]) } else { view }
            }
            _ => {
                let msg = if app.lyrics.failed(&key) {
                    t!("Không tải được lời bài hát", "Could not load lyrics")
                } else {
                    t!("Không có lời bài hát", "No lyrics found")
                };
                status(msg, Some((t!("Tìm lại", "Try again"), Do::Retry)))
            }
        }
    } else {
        status(t!("Chưa phát nhạc", "No music playing"), None)
    };
    col([header, body.size(w, room)]).size(w, h).color(WHITE)
}

fn footer(cx: &Cx, plain: bool) -> Option<Node<Action>> {
    let state = &cx.app.lyrics;
    let mut kids = Vec::new();
    if let Some(i) = state.menu {
        let copy = |symbol, label: &str, all| {
            row([icon(symbol, 15.), text(label, 13., 600)]).gap(6.).center()
                .h(Len::Px(28.)).pad(10., 0., 10., 0.).radius(9.)
                .bg(WHITE.alpha(0.12)).hover(WHITE.alpha(0.18))
                .button(label, Action::Lyric(Do::Copy(all)))
        };
        if !plain && let Some(key) = cx.app.media.as_ref().and_then(track_key) {
            let label = t!("Khớp lúc này", "Sync now");
            kids.push(text(label, 13., 600).pad(6., 6., 6., 6.).radius(9.)
                .bg(WHITE.alpha(0.16)).button(label, Action::Lyric(Do::Sync(key.id(), Some(i)))));
        }
        kids.push(copy("f-copy", t!("Chép câu", "Copy line"), false));
        kids.push(copy("f-document-multiple", t!("Chép cả bài", "Copy all"), true));
        kids.push(icon_button("f-dismiss", 14., t!("Đóng", "Close"), Action::Lyric(Do::Menu(i))));
    } else if plain {
        kids.push(text(t!("Lời không theo nhạc", "Unsynced lyrics"), 13., 500).color(WHITE.alpha(0.72)));
    } else if state.preview.is_some() {
        kids.push(small_button(t!("Theo nhạc", "Follow"), Action::Lyric(Do::Follow)));
    } else {
        return None;
    }
    Some(row(kids).gap(5.).center().pad(8., 0., 8., 8.))
}

fn verses(cx: &Cx, lyr: &Lyrics, pos: u64, id: u64, w: f32, h: f32) -> Node<Action> {
    let app = cx.app;
    let m = app.media.as_ref().unwrap();
    let animated = app.config.bar.slide != 0 && !app.reduced_motion;
    let moving = m.playing && app.now >= m.at && animating(cx);
    let wall = |ms: u64| ms.saturating_mul(1000) / u64::from(m.rate_milli.max(1));
    let active = lyr.active_rows(pos);
    let focus = app.lyrics.preview.unwrap_or(active.start).min(lyr.lines.len() - 1);
    let intro = !lyr.plain && active.is_empty() && app.lyrics.preview.is_none();
    let style = TextStyle { lines: 12, line: 1.26, ..TextStyle::new(24., 700) };
    let mut items = Vec::new();
    let mut top = if lyr.plain { 0. } else { h * 0.37 };
    // Đo từ mốc giữa ra hai phía, không đo hay tạo lớp cho 500 câu mỗi lần đổi.
    // Không phụ thuộc ký tự chấm của phông. Mỗi chấm tự sáng trong một phần ba đoạn dạo.
    let dots = |key: Key, start: u64, end: u64, current: bool| {
        let span = end.saturating_sub(start);
        row((0..3).map(|i| {
            let a = start + span * i / 3;
            let b = start + span * (i + 1) / 3;
            let progress = if current && b > a {
                (pos.saturating_sub(a) as f32 / (b - a) as f32).min(1.)
            } else { 0. };
            let delay = wall(a.saturating_sub(pos));
            let duration = if current && moving { wall(b.saturating_sub(pos)) - delay } else { 0 };
            let (delay, duration) = (delay as u32, duration as u32);
            space().size(8., 8.).radius(4.).bg(WHITE).color(WHITE).opacity(0.28 + 0.72 * progress)
                .key(Key::at("lyric-dot", key.0.wrapping_add(i)), Motion::Interlude { delay, duration })
        }).collect::<Vec<_>>()).h(Len::Px(46.)).gap(7.).pad(20., 0., 0., 0.)
    };
    let make = |i: usize| {
        let line = &lyr.lines[i];
        let key = Key::at("lyric-line", id.wrapping_add(i as u64));
        let (main, roman) = line.display(app.config.music.lyrics_script);
        let mut n = if main.is_empty() {
            dots(key, line.at, lyr.lines.get(i + 1).map_or(m.length, |l| l.at), active.contains(&i))
        } else {
            let mut primary = Node::new(Kind::Text(main.to_owned(), style)).align(Align::Start).color(WHITE);
            if active.contains(&i) && animated {
                let end = lyr.lines.get(active.end).map_or(m.length, |l| l.at);
                // Provider word offsets refer only to the original text.
                let marks = if line.words.is_empty() || main != line.text {
                    guess_words(main, line.at, end)
                } else {
                    line.words.clone()
                };
                if !marks.is_empty() {
                    let mut marks = marks;
                    if m.rate_milli != 1000 {
                        for (ms, _) in &mut marks { *ms = wall(*ms); }
                    }
                    primary.sweep = Some(Box::new(Sweep { position: wall(pos), playing: moving, marks }));
                }
            }
            if roman.is_none() && line.translation.is_none() {
                primary.pad(20., 9., 20., 9.)
            } else {
                // Keep the sweep on its own text layer while scrolling and seeking the entire verse.
                let mut rows = vec![primary.grow().key(Key::at("lyric-original", key.0), Motion::Jump)];
                for (value, alpha) in [(roman, 0.85), (line.translation.as_deref(), 0.74)] {
                    if let Some(value) = value {
                        let secondary = TextStyle { lines: 6, ..TextStyle::new(16., 500) };
                        rows.push(Node::new(Kind::Text(value.to_owned(), secondary)).grow().align(Align::Start).color(WHITE.alpha(alpha)));
                    }
                }
                col(rows).gap(3.).pad(20., 9., 20., 9.).align(Align::Start)
            }
        }.w(Len::Px(w)).key(key,
            if animated { Motion::Lyric((i.abs_diff(focus).min(5) * 15) as u16) } else { Motion::Jump });
        if !main.is_empty() {
            n = n.on(Gesture::Right, Action::Lyric(Do::Menu(i)));
            if !lyr.plain && m.can_seek && m.length > 0 {
                n = n.button(main, Action::Lyric(Do::Seek(id, i))).hover(WHITE.alpha(0.06)).radius(10.);
            }
        }
        let height = layout(cx.ink, &n, w, f32::INFINITY).rect.h;
        (n.h(Len::Px(height)), height)
    };
    let (center, ch) = make(focus);
    if !lyr.plain {
        top = (top - ch * 0.5).max(0.);
    }
    if intro {
        top += 46.;
    }
    let mut bottom = top + ch;
    items.push((focus, center, top, ch));
    for i in (0..focus).rev() {
        if top < -70. {
            break;
        }
        let (node, height) = make(i);
        top -= height;
        items.push((i, node, top, height));
    }
    items.reverse();
    for i in focus + 1..lyr.lines.len() {
        if bottom > h + 70. {
            break;
        }
        let (node, height) = make(i);
        items.push((i, node, bottom, height));
        bottom += height;
    }
    let mut nodes = Vec::new();
    if intro {
        top -= 46.;
        nodes.push(
            dots(Key::of("lyric-intro"), 0, lyr.lines[0].at, true)
                .key(Key::of("lyric-intro"), if animated { Motion::Slide } else { Motion::Jump }),
        );
    }
    for (i, mut n, y, height) in items {
        let selected = active.contains(&i);
        let mid = y + height * 0.5;
        let edge = if i == focus || selected && app.lyrics.preview.is_none() {
            1.
        } else {
            ((mid.min(h - mid) - height * 0.5 + 10.) / 52.).clamp(0., 1.)
        };
        let alpha = if selected {
            1.
        } else if lyr.plain {
            0.88
        } else {
            (0.77 - i.abs_diff(focus) as f32 * 0.115).max(0.24)
        };
        // Đừng đưa lớp đệm về đúng 0. Khi đó lớp bị coi là rỗng và phải vẽ lại lúc đi vào.
        n = n.opacity((alpha * edge).max(0.001));
        if animated && !lyr.plain {
            n = n.zoom(if selected { 1. } else { 0.95 }, height * 0.5);
        }
        nodes.push(n);
    }
    col(nodes)
        .size(w, h)
        .pad(0., top, 0., 0.)
        .scroll()
        .pan_lines(|n| Action::Lyric(Do::Scroll(n)))
        .key(Key::of("lyrics-viewport"), Motion::Jump)
}
