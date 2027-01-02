//! Compact desktop faces and the shared desktop action list.
use super::{Cx, ellipsis, panel};
use pilune_core::color::{MUTED, WHITE};
use pilune_core::data::{MediaKey, TimerKind};
use pilune_core::widget::{self, Bit, Block, Tone, WidgetId, days, machine, online, time};
use pilune_core::{
    color::{BLACK, Color, mix_color},
    desktop::{Backing, Do, Ink, Size, Style},
    look::{blend_over, contrast_ratio, luminance},
    msg::{Action, Menu, Place},
    t,
};
use pilune_ui::node::{
    Align, Fill, Gesture, Lens, Key, Kind, Len, Motion, Node, Shape, TextStyle, col, icon, pic, row, shape, stack, text,
};

mod everyday;
mod habits;

type N = Node<Action>;

pub(super) fn actions(id: WidgetId) -> [(&'static str, Do); 8] {
    [
        (t!("Tuỳ chỉnh giao diện", "Customize look"), Do::Edit(Some(id))),
        (t!("Nhỏ", "Small"), Do::Resize(id, Size::Small)),
        (t!("Vừa", "Medium"), Do::Resize(id, Size::Medium)),
        (t!("Lớn", "Large"), Do::Resize(id, Size::Large)),
        (t!("Chuyển lên thanh", "Move to bar"), Do::Bar(id)),
        (t!("Chuyển vào pill", "Move to pill"), Do::Pill(id)),
        (t!("Bỏ khỏi màn hình nền", "Remove from desktop"), Do::Remove(id)),
        (t!("Cài đặt tiện ích", "Widget settings"), Do::Settings(id)),
    ]
}

// A desktop window never takes keyboard focus. Open its regular editor for text entry.
fn editor_links(n: &mut N, open: &Place) {
    if n.on.iter().any(|(_, a)| *a == Action::Back) {
        *n = super::icon_button("f-arrow-maximize", 14., t!("Mở để xem", "Open to view"), Action::Open(open.clone()));
        return;
    }
    match &mut n.kind {
        Kind::Input { hint, .. } => {
            let label = hint.clone();
            *n = n.clone().inert().button(label, Action::Open(open.clone()));
        }
        Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids) => {
            for child in kids {
                editor_links(child, open);
            }
        }
        _ => {}
    }
}

/// Darkest, usual and lightest shade of the wallpaper in a part of the screen, given in fractions of it.
fn ground(cx: &Cx, at: [f32; 4]) -> Option<[Color; 3]> {
    use std::{cell::RefCell, sync::{Arc, Weak}};
    use pilune_core::data::Bitmap;
    // Gallery cards share the same crop. Keep only its colors, never the wallpaper.
    type Sample = (Weak<Bitmap>, [f32; 4], [Color; 3]);
    thread_local! { static LAST: RefCell<Option<Sample>> = const { RefCell::new(None) }; }
    let pic = &cx.theme().thumb.as_ref()?.0;
    LAST.with_borrow_mut(|last| {
        if let Some((source, crop, colors)) = last
            && source.as_ptr() == Arc::as_ptr(pic) && *crop == at
        {
            return Some(*colors);
        }
        let colors = sample_ground(pic, at)?;
        *last = Some((Arc::downgrade(pic), at, colors));
        Some(colors)
    })
}

// Fill::Mica scales to cover the screen and trims both sides equally.
// Sample the same source rectangle, including on ultrawide and portrait displays.
fn wallpaper_crop(at: [f32; 4], [w, h]: [f32; 2], [pw, ph]: [u32; 2]) -> [f32; 4] {
    if pw == 0 || ph == 0 || w <= 0. || h <= 0. { return at; }
    let (x, y) = (w / pw as f32, h / ph as f32);
    let (sx, sy) = (x / x.max(y), y / x.max(y));
    [(1. - sx) * 0.5 + at[0] * sx, (1. - sy) * 0.5 + at[1] * sy, at[2] * sx, at[3] * sy]
}

#[test]
fn wallpaper_samples_match_centered_cover() {
    let full = [0., 0., 1., 1.];
    assert_eq!(wallpaper_crop(full, [200., 100.], [100, 100]), [0., 0.25, 1., 0.5]);
    assert_eq!(wallpaper_crop([0.5, 0., 0.5, 1.], [100., 200.], [100, 100]), [0.5, 0., 0.25, 1.]);
}

fn sample_ground(pic: &pilune_core::data::Bitmap, [x, y, w, h]: [f32; 4]) -> Option<[Color; 3]> {
    let (pw, ph) = (pic.w as usize, pic.h as usize);
    if pw == 0 || ph == 0 || pic.px.len() < pw * ph * 4 {
        return None;
    }
    let at = |v: f32, n: usize| ((v.clamp(0., 1.) * n as f32) as usize).min(n - 1);
    let mut seen = [(0., BLACK); 48];
    for (i, sample) in seen.iter_mut().enumerate() {
        let (px, py) = (at(x + w * ((i % 8) as f32 + 0.5) / 8., pw), at(y + h * ((i / 8) as f32 + 0.5) / 6., ph));
        let p = &pic.px[(py * pw + px) * 4..];
        let color = Color::rgb(u32::from(p[2]) << 16 | u32::from(p[1]) << 8 | u32::from(p[0]));
        *sample = (luminance(color), color);
    }
    seen.sort_by(|a, b| a.0.total_cmp(&b.0));
    // The blur evens out small spots, so the very ends do not count.
    Some([seen[4].1, seen[24].1, seen[43].1])
}

#[test]
fn wallpaper_samples_keep_the_same_luminance_order() {
    use pilune_core::data::{Bitmap, Pic};
    let mut app = pilune_core::sample::app(&|_| Pic(std::sync::Arc::new(Bitmap { w: 1, h: 1, px: vec![0; 4] })));
    let pic = Pic(std::sync::Arc::new(Bitmap {
        w: 8, h: 6, px: (0..48).flat_map(|i| [i * 3, 255 - i * 5, i * 2, 255]).collect(),
    }));
    let mut colors: Vec<_> = pic.0.px.as_chunks::<4>().0.iter()
        .map(|p| Color::rgb(u32::from_be_bytes([0, p[2], p[1], p[0]]))).collect();
    colors.sort_by(|a, b| luminance(*a).total_cmp(&luminance(*b)));
    app.themes[0].thumb = Some(pic);
    let ink = pilune_ui::paint::Ink::new().unwrap();
    let full = [0., 0., 1., 1.];
    let cx = Cx::new(&app, 0, &ink);
    for _ in 0..2 {
        assert_eq!(ground(&cx, full), Some([colors[4], colors[24], colors[43]]));
    }
    assert_eq!(ground(&cx, [0.; 4]), Some([Color::rgb(0x00ff00); 3]));
    app.themes[0].thumb = Some(Pic(std::sync::Arc::new(Bitmap { w: 1, h: 1, px: vec![0; 4] })));
    assert_eq!(ground(&Cx::new(&app, 0, &ink), [0.; 4]), Some([BLACK; 3]));
}

/// The colors behind a widget that come from what it shows: top and bottom, for white text.
fn scene(cx: &Cx, id: WidgetId) -> Option<(Color, Color)> {
    if id == "music" {
        cx.app.media.as_ref()?;
        return cx.app.current_cover().map(super::pill::cover_colors);
    }
    if id != "weather" {
        return None;
    }
    let now = cx.app.widgets.online.weather.as_ref()?.forecast.as_ref()?;
    let (top, low) = match (now.code, now.is_day) {
        (95.., _) => (0x2a2740, 0x4a4668),
        (51..=67 | 80..=82, true) => (0x35506b, 0x56748f),
        (71..=77 | 85 | 86, true) => (0x4a6785, 0x6b86a1),
        (2.., true) => (0x3b5f86, 0x5f82a5),
        (_, true) => (0x1b5aa6, 0x3f86c9),
        (2.., false) => (0x1a2333, 0x36435a),
        (_, false) => (0x0d1838, 0x2b3a6b),
    };
    Some((Color::rgb(top), Color::rgb(low)))
}

/// Background, whether the text is dark, and whether the text stands right on the wallpaper.
/// `at` is in fractions of the screen and `plate` in the units of the widget.
pub(crate) fn surface(cx: &Cx, id: WidgetId, style: &Style, at: [f32; 4], plate: [f32; 2]) -> (Fill, bool, bool) {
    let t = cx.theme();
    let backing = style.backing;
    let screen = [0, 1].map(|i| plate[i] / at[i + 2].max(0.001));
    let crop = t.thumb.as_ref().map_or(at, |thumb| wallpaper_crop(at, screen, [thumb.0.w, thumb.0.h]));
    let under = ground(cx, crop).unwrap_or([t.deep; 3]);
    let scene = style.scene.then(|| scene(cx, id)).flatten();
    let forced = match style.ink { Ink::Auto => None, Ink::Light => Some(false), Ink::Dark => Some(true) };
    if backing == Backing::Theme && scene.is_none() {
        // Nothing of the wallpaper shows through, so the theme decides.
        return (Fill::Color(t.deep), t.surface.light, false);
    }
    let own = style.color.map(Color::rgb);
    let clear = backing == Backing::Clear;
    let strength = f32::from(style.tint) / 100.;
    let dark = forced.unwrap_or_else(|| match (scene, own) {
        (Some(_), _) if !clear => false,
        (_, Some(c)) if backing == Backing::Solid => luminance(c) > 0.30,
        (_, Some(c)) if !clear => luminance(blend_over(c.alpha(strength), under[1])) > 0.30,
        _ if backing == Backing::Solid => t.surface.light,
        _ => luminance(under[1]) > 0.30,
    });
    if clear {
        // On a mixed wallpaper prefer outlined light text to unprotected dark ink.
        let dark = dark && (forced.is_some() || contrast_ratio(pilune_core::color::LIGHT_INK, under[0]) >= 7.);
        return (Fill::Color(BLACK.alpha(0.)), dark, true);
    }
    let (top, low) = scene.or(own.map(|c| (c, c))).unwrap_or_else(|| {
        if dark { (WHITE, WHITE) } else if backing == Backing::Solid { (t.top, t.deep) } else { (mix_color(t.deep, BLACK, 0.35), mix_color(t.deep, BLACK, 0.35)) }
    });
    let Some(kind) = backing.glass() else {
        return (Fill::Fade(vec![(0., top), (1., if own.is_some() { mix_color(low, BLACK, 0.16) } else { low })]), dark, false);
    };
    // Add tint until the text reads on the hardest part below.
    let ink = if dark { pilune_core::color::LIGHT_INK } else { WHITE };
    let hard = mix_color(under[1], under[if dark { 0 } else { 2 }], 0.7);
    let mut a = if scene.is_some() { strength.max(0.35) } else { strength };
    while a < 0.95 && contrast_ratio(ink, blend_over(low.alpha(a), hard)) < 4. {
        a += 0.03;
    }
    let tint = |under: Option<Color>| {
        let over = |c: Color| under.map_or(c.alpha(a), |u| blend_over(c.alpha(a), u));
        Fill::Fade(vec![(0., over(top)), (1., over(low))])
    };
    let Some(thumb) = &t.thumb else { return (tint(Some(t.deep)), dark, false) };
    let lens = Lens {
        pic: pilune_ui::paint::desktop_glass(thumb, kind, dark, style.blur),
        bounds: [-at[0] * screen[0], -at[1] * screen[1], screen[0], screen[1]],
        rim: kind == pilune_core::look::Material::LiquidGlass,
    };
    (Fill::Lens(lens, Box::new(tint(None))), dark, false)
}

/// Whether the song cover takes the whole widget, with its own shade under white words.
fn full_cover(cx: &Cx, id: WidgetId, size: Size, variant: u8) -> bool {
    let app = cx.app;
    app.media.is_some() && app.current_cover().is_some()
        && ((id == "music" && size != Size::Small && variant == 1) || (id == "lyrics" && variant == 2))
}

fn font(face: pilune_core::desktop::Typeface) -> pilune_ui::node::Font {
    use pilune_core::desktop::Typeface::*;
    use pilune_ui::node::Font;
    match face {
        Pilune => Font::Normal, Segoe => Font::Segoe, Georgia => Font::Georgia,
        Bahnschrift => Font::Bahnschrift, Consolas => Font::Code,
    }
}

fn highlight(style: &Style, dark: bool, fallback: Color) -> Color {
    let mut color = style.accent.map_or(fallback, Color::rgb);
    let (paper, ink) = if dark { (WHITE, BLACK) } else { (BLACK, WHITE) };
    while contrast_ratio(color, paper) < 5. {
        color = mix_color(color, ink, 0.12);
    }
    color
}

fn personalize(n: &mut N, style: &Style, old: [Color; 2], accent: Color) {
    let replace = |c: &mut Color| {
        if style.accent.is_some() && old.contains(c) { *c = accent; }
    };
    if let Some(c) = &mut n.color { replace(c); }
    if let Some(Fill::Color(c)) = &mut n.fill { replace(c); }
    match &mut n.kind {
        Kind::Text(_, t) if t.size >= 18. && t.font == pilune_ui::node::Font::Normal => t.font = font(style.typeface),
        Kind::Shape(Shape::Line {color,area,..}) => {
            replace(color);
            if let Some(fill) = area && old.contains(&fill.alpha(1.)) { *fill = accent.alpha(fill.a); }
        }
        Kind::Shape(Shape::Dots {color,track,..} | Shape::Ring {color,track,..} | Shape::Bar {color,track,..}) => { replace(color); replace(track); }
        Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) => {
            for child in k { personalize(child, style, old, accent); }
        }
        _ => {}
    }
}

pub(super) fn preset_picture(cx: &Cx, preset: pilune_core::desktop::Preset, w: f32, h: f32, selected: bool) -> N {
    let style = preset.style();
    let mut layers = vec![];
    if let Some(thumb) = &cx.theme().thumb {
        layers.push(Node::new(Kind::Space).size(w,h).radius(12.).fill(Fill::Mica(thumb.clone(), [-40., -30., 300., 170.])));
    }
    let pad = (w * 0.10).min(10.);
    let (pw,ph) = (w - pad*2., h - pad*2.);
    let (fill, dark, bare) = surface(cx, "clock", &style, [(40.+pad)/300., (30.+pad)/170., pw/300., ph/170.], [pw,ph]);
    let size = (pw / 3.5).min(ph * 0.46);
    let mut time = Node::new(Kind::Text("14:05".into(), TextStyle { font: font(style.typeface), ..TextStyle::new(size, 600) }))
        .color(if dark { pilune_core::color::LIGHT_INK } else { WHITE });
    time.outline = bare && !dark;
    let color = highlight(&style, dark, cx.theme().accent_light);
    let line = shape(Shape::Bar { value: 0.62, color, track: color.alpha(0.24) }, Len::Px(pw*0.62), Len::Px(3.));
    let plate = col([time, line]).gap(3.).size(pw,ph).center().radius(style.corners as f32 * ph / 164.).fill(fill);
    layers.push(row([plate]).pad(pad,pad,0.,0.));
    if selected {
        layers.push(shape(Shape::Edge { width: 2., value: 1., color: cx.theme().accent }, Len::Px(w), Len::Px(h)).radius(12.));
    }
    let mut picture = stack(layers).size(w,h).radius(12.).bg(cx.theme().deep);
    picture.own_ink = true;
    picture
}

pub(super) fn accents(cx: &Cx, style: Style, apply: impl Fn(Option<u32>) -> Action) -> N {
    let colors = [None,Some(0x67baff),Some(0x52d8af),Some(0xffbb5c),Some(0xff816b),Some(0xf79bc1)];
    row(colors.map(|c| {
        let name = c.map_or(t!("Tự động", "Automatic").into(), |v| format!("#{v:06x}"));
        let color = c.map_or(cx.theme().accent, Color::rgb);
        let dot = if c.is_none() { row([icon("f-color", 16.)]).center() } else { row([]).bg(color) };
        let edge = if style.accent == c { WHITE } else { WHITE.alpha(0.15) };
        stack([row([dot.size(20.,20.).radius(10.)]).pad(4.,4.,0.,0.),
            shape(Shape::Edge { width: 1.5, value: 1., color: edge },Len::Px(28.),Len::Px(28.)).radius(14.)])
            .size(28.,28.).button(&name,apply(c)).tip(name)
    })).gap(6.)
}

/// The face with its text color and rim, for the window on the desktop and for previews.
pub(crate) fn dressed(cx: &Cx, id: WidgetId, size: Size, at: [f32; 4]) -> (N, Fill, Style) {
    let style = cx.app.desktop_style(id);
    let [w, h] = size.dimensions().map(|v| v as f32);
    let (fill, dark, bare) = surface(cx, id, &style, at, [w, h]);
    let (dark, bare) = if full_cover(cx, id, size, cx.app.saved.desktop.get(id).map_or(0, |w| w.face)) { (false, false) } else { (dark, bare) };
    let mut node = face(cx, id, size, f32::from(style.corners));
    let accent = style.accent.map_or(cx.theme().accent, |_| highlight(&style, dark, cx.theme().accent_light));
    if style.accent.is_some() || style.typeface != pilune_core::desktop::Typeface::Pilune {
        personalize(&mut node, &style, [cx.theme().accent, cx.theme().accent_light], accent);
    }
    if style.border && !bare && style.backing != Backing::Liquid {
        let rim = shape(Shape::Edge { width: 1., value: 1., color: WHITE.alpha(if dark { 0.34 } else { 0.16 }) }, Len::Px(w), Len::Px(h));
        node = stack([node, rim.radius(f32::from(style.corners))]).size(w, h);
    }
    if dark {
        crate::frames::dark_ink(&mut node, true, accent);
    }
    if bare && !dark {
        crate::frames::outlined(&mut node);
    }
    (node, fill, style)
}

/// A still picture of a widget on a part of the wallpaper: `at` and `screen` are in the units of the widget.
/// A layer of its own, named after the `place` it is in: a clock that ticks must not repaint the whole page.
pub(super) fn preview(cx: &Cx, place: &str, id: WidgetId, size: Size, at: [f32; 2], screen: [f32; 2]) -> N {
    let [w, h] = size.dimensions().map(|v| v as f32);
    let (node, fill, style) = dressed(cx, id, size, [at[0] / screen[0], at[1] / screen[1], w / screen[0], h / screen[1]]);
    let plate = Node::new(Kind::Space).size(w, h).radius(f32::from(style.corners)).fill(fill);
    let mut picture = stack([plate, node]).size(w, h).inert().key(Key::at(place, id), Motion::Slide);
    picture.own_ink = true;
    picture
}

fn lyric_face(cx: &Cx, size: Size, radius: f32, variant: u8) -> N {
    use pilune_core::lyrics::{track_key, media_position};
    let app = cx.app;
    let [w, h] = size.dimensions().map(|n| n as f32);
    let small = size == Size::Small;
    let large = size == Size::Large;
    let media = app.media.as_ref().filter(|m| !m.video);
    let song = media.and_then(track_key).and_then(|key| app.lyrics.get(&key)).and_then(Option::as_ref)
        .filter(|s| app.config.music.lyrics && !s.lines.is_empty());
    let mut rows = vec![];
    if !app.saved.desktop.contains_key("lyrics") && song.is_none() {
        rows.push(wrapped(t!("Mây qua bên thềm", "Clouds drift by"), 18., 2).color(WHITE));
        rows.push(wrapped(t!("Nắng lên trên mái", "Sun on the roof"), 15., 2).color(MUTED));
    } else if let (Some(m), Some(song)) = (media, song) {
        let active = song.active_rows(media_position(m, app.now));
        let focus = active.start;
        let count = if variant == 1 { if large { 7 } else { 3 } } else { 2 };
        let start = focus.saturating_sub(if variant == 1 { count / 2 } else { 0 });
        for (i, line) in song.lines.iter().enumerate().skip(start).take(count) {
            let words = line.display(app.config.music.lyrics_script).0;
            let lit = active.contains(&i) || (song.plain && i == 0);
            let font = match (large, small, variant) {
                (true, _, 1) => 21.,
                (true, _, _) => 30.,
                (_, true, _) => 17.,
                _ => 21.,
            };
            let node = if words.is_empty() {
                icon("f-mic", 18.).color(MUTED)
            } else if lit {
                wrapped(words, font, if variant == 1 { 1 } else if large { 4 } else { 2 }).color(WHITE)
            } else {
                wrapped(words, font * 0.82, if variant == 1 { 1 } else { 2 }).color(WHITE.alpha(0.68))
            };
            let motion = if app.reduced_motion || app.config.bar.slide == 0 { Motion::Jump } else { Motion::Lyric(0) };
            rows.push(node.key(Key::at("desktop-verse", i), motion));
        }
    } else {
        let status = if !app.config.music.lyrics { t!("Đã tắt lời bài hát", "Lyrics are off") }
            else if media.is_none() { t!("Chưa phát nhạc", "No music playing") }
            else if media.and_then(track_key).is_some_and(|k| app.lyrics.get(&k).is_none() && !app.lyrics.failed(&k)) { t!("Đang tìm lời…", "Looking for lyrics…") }
            else { t!("Không có lời bài hát", "No lyrics found") };
        rows.push(icon("f-mic", 22.).color(MUTED));
        rows.push(wrapped(status, 16., 3).color(MUTED));
    }
    let body = col(rows).size(w, h).pad(18., 16., 18., 16.).gap(if large { 14. } else { 8. })
        .justify(if variant == 2 { Align::End } else { Align::Center });
    if variant == 2 && let Some(cover) = app.current_cover() {
        let art = Node::new(Kind::Space).size(w, h).radius(radius).fill(Fill::Pic(cover.clone()));
        let shade = Node::new(Kind::Space).size(w, h).radius(radius)
            .fill(Fill::Fade(vec![(0., Color::rgb(0).alpha(0.4)), (1., Color::rgb(0).alpha(0.88))]));
        stack([art, shade, body]).size(w, h)
    } else { body }
}

fn wrapped(s: &str, size: f32, lines: u32) -> N {
    Node::new(Kind::Text(s.into(), TextStyle { lines, ..TextStyle::new(size, 600) }))
}

fn meter(cx: &Cx, value: f32) -> N {
    let (color, track) = (cx.theme().accent_light, WHITE.alpha(0.12));
    shape(Shape::Ring { radius: 40., width: 7., value, color, track }, Len::Px(90.), Len::Px(90.))
        .key(Key::of("desktop-meter"), Motion::Value)
}

/// The main fact of a widget, a few words about it, and how full it is. Without a fact yet, only the words.
fn facts(cx: &Cx, id: WidgetId) -> (String, String, Option<f32>) {
    // These keep their numbers in the panel tile: a header with a note at its end, then the value.
    let own = ["project", "quota", "github", "dev_ports", "clipboard", "shelf", "layouts", "coding_time", "server", "agent"];
    if own.contains(&id) && panel::tile_span(cx, id).is_some() {
        let tile = panel::tile_body(cx, id, true);
        if let Kind::Col(rows) = &tile.kind
            && let [Node { kind: Kind::Row(head), .. }, Node { kind: Kind::Row(body), .. }, ..] = rows.as_slice()
        {
            let words = |kids: &[N]| -> Vec<String> {
                kids.iter().filter_map(|n| if let Kind::Text(s, _) = &n.kind { Some(s.clone()) } else { None }).collect()
            };
            let (head, mut body) = (words(head), words(body));
            if !body.is_empty() {
                let value = body.remove(0);
                return (value, head.get(1).or(body.first()).cloned().unwrap_or_default(), None);
            }
        }
    }
    let face = cx.app.face(id).unwrap_or_default();
    let ring = face.chip.iter().find_map(|b| if let Bit::Ring(v) | Bit::Meter(v) = b { Some(v.clamp(0., 1.)) } else { None });
    if let Some(Block::Hero(h)) = face.card.iter().find(|b| matches!(b, Block::Hero(h) if !h.value.is_empty())) {
        return (format!("{} {}", h.value, h.unit).trim_end().into(), h.note.clone(), ring);
    }
    if id == "quote" && let Some(Block::Note(s)) = face.card.first() {
        return (s.clone(), String::new(), None);
    }
    let (mut value, mut label) = (String::new(), vec![]);
    for bit in &face.chip {
        match bit {
            Bit::Number(s) => label.extend(Some(std::mem::replace(&mut value, s.clone())).filter(|s| !s.is_empty())),
            Bit::Text(s, tone) if value.is_empty() && *tone != Tone::Muted => value = s.clone(),
            Bit::Text(s, _) => label.push(s.clone()),
            _ => {}
        }
    }
    if value.is_empty() && label.is_empty() {
        label.push(widget::find_tile(id).map_or(t!("Mở để xem", "Open to view"), |i| i.about).into());
    }
    (value, label.join(" "), ring)
}

pub(super) fn quick(cx: &Cx, id: WidgetId) -> Vec<N> {
    use pilune_core::{desktop::{Preset, Set, faces}, settings};
    let action = |d| Action::Settings(settings::Do::Desktop(d));
    let Some(widget) = cx.app.saved.desktop.get(id) else { return vec![] };
    let style = cx.app.desktop_style(id);
    let selected = |on| if on { WHITE.alpha(0.18) } else { WHITE.alpha(0.045) };
    let sizes = actions(id).into_iter().skip(1).take(3).map(|(name,d)| {
        let on = d == Do::Resize(id, widget.size);
        let (w,h) = match d {
            Do::Resize(_, Size::Small) => (12.,12.),
            Do::Resize(_, Size::Medium) => (22.,12.),
            _ => (20.,20.),
        };
        let rect = Node::new(Kind::Space).size(w,h).radius(4.).bg(if on { cx.theme().accent } else { MUTED });
        row([rect,ellipsis(name,12.,600)]).gap(6.).size(94.,36.).center().radius(9.).bg(selected(on))
            .hover(WHITE.alpha(0.12)).button(name,action(d))
    }).collect::<Vec<_>>();
    let mut rows = vec![row(sizes).gap(6.)];
    let all = faces(id);
    if !all.is_empty() && (id != "music" || widget.size != Size::Small) && (id != "machine" || widget.size != Size::Large) {
        let width = (300. / all.len() as f32 - 6.).floor();
        let buttons = all.into_iter().enumerate().map(|(i,name)| {
            let size = if id == "music" { Size::Medium } else { Size::Small };
            let scale = ((width-8.) / size.dimensions()[0] as f32).min(0.32);
            let picture = variant_face(cx,id,size,16.,i as u8).inert().shrink(scale);
            let on = widget.face == i as u8;
            col([picture,ellipsis(name,11.,600)]).gap(2.).size(width,78.).center().radius(10.).bg(selected(on))
                .hover(WHITE.alpha(0.12)).button(name,action(Do::Quick(id,Set::Face(id,i as u8)))).tip(name)
        }).collect::<Vec<_>>();
        rows.push(row(buttons).gap(6.));
    }
    let looks = Preset::ALL.map(|p| {
        preset_picture(cx,p,46.,46.,style==p.style()).button(p.name(),action(Do::Quick(id,Set::Preset(p)))).tip(p.name())
    });
    rows.push(row(looks).gap(3.5));
    rows.push(row([ellipsis(t!("Màu nhấn", "Accent"),13.,500).grow(),accents(cx,style,|c|action(Do::Quick(id,Set::Accent(c))))]).gap(6.));
    vec![col(rows).gap(7.).pad(6.,6.,6.,8.)]
}

pub(crate) fn face(cx: &Cx, id: WidgetId, size: Size, radius: f32) -> N {
    variant_face(cx,id,size,radius,cx.app.saved.desktop.get(id).map_or(0, |w| w.face))
}

fn variant_face(cx: &Cx, id: WidgetId, size: Size, radius: f32, variant: u8) -> N {
    let app = cx.app;
    let look = app.saved.desktop_look;
    let [w, h] = size.dimensions().map(|v| v as f32);
    let open = widget::place(id);
    let small = size == Size::Small;
    let large = size == Size::Large;
    let name = app.cluster_name(id);
    let accent = cx.theme().accent_light;
    let caption = |s: &str| ellipsis(s, 14., 500).color(MUTED);
    let fact_in = |s: &str, label: &str, width: f32| {
        let font = (width / (s.chars().count().max(1) as f32 * 0.61)).clamp(17., if small { 48. } else { 60. });
        let mut rows = vec![ellipsis(s, font, 600).color(WHITE)];
        if !label.is_empty() { rows.push(caption(label)); }
        col(rows).gap(2.)
    };
    let fact = |s: &str, label: &str| fact_in(s, label, w - 36.);
    let header = || row([super::widget::badge(cx, id, 17.), ellipsis(name, 14., 600).color(MUTED).grow()]).gap(8.);
    let inset = |content: N| col([content]).size(w, h).pad(18., 14., 18., 14.).justify(Align::Center);
    // The header stays at the top, so that it lines up between neighbors.
    let headed = |header: N, content: N| {
        col([header.h(Len::Px(22.)), content]).size(w, h).pad(18., 16., 18., 16.).justify(Align::Between)
    };
    let summary = |content| if look.titles { headed(header(), content) } else { inset(content) };
    let empty = || summary(caption(t!("Mở để xem", "Open to view")));
    let body = match id {
        "photo" => if let Some(pic)=&app.photo.image {
            Node::new(Kind::Space).size(w,h).radius(radius).fill(Fill::Pic(pic.clone()))
        } else if app.photo.loading {
            inset(row([]))
        } else {
            inset(col([icon("f-image",32.).color(accent),caption(t!("Chọn ảnh","Choose picture"))]).align(Align::Center).gap(10.))
        },
        "clock" => {
            let (hour, minute) = (app.clock.hour, app.clock.minute);
            let now = app.bar_time();
            let time = |width: f32, most: f32| {
                let font = (width / (now.chars().count() as f32 * 0.58)).min(most);
                col([super::digits("desktop-time", &now, font, 600, WHITE), caption(&app.bar_date())])
                    .gap(4.)
                    .align(Align::Center)
            };
            let hour_text = now.split(':').next().unwrap_or_default().to_string();
            let minute_text = format!("{minute:02}");
            let beside = |left: N| {
                if small { inset(left).align(Align::Center) }
                else if large { inset(col([left, time(w - 36., 64.)]).gap(20.).align(Align::Center)) }
                else { inset(row([left, row([time(w - 200., 46.)]).grow().center()]).gap(18.)).pad(14., 0., 18., 0.) }
            };
            match variant {
                1 => {
                    let dial = super::widget::clock(cx, hour, minute, true);
                    beside(if large { dial.shrink(1.2) } else { dial.shrink(0.9) })
                }
                2 => {
                    let font = if small && app.config.clock.twelve_hour { 58. } else if large { 150. } else { 74. };
                    let line = |key: &str, s: &str, c| {
                        let mut n = super::digits(key, s, font, 700, c);
                        // Two rows of big digits sit close together.
                        if let Kind::Row(kids) = &mut n.kind {
                            for kid in kids {
                                if let Kind::Text(_, style) = &mut kid.kind { style.line = 0.92; }
                            }
                        }
                        n
                    };
                    let pair = [line("desktop-hour", &hour_text, WHITE), line("desktop-minute", &minute_text, accent)];
                    let pair = if small || large { col(pair).align(Align::Center) } else { row(pair).gap(18.) };
                    let date = if let Some((_, period)) = now.split_once(' ') {
                        if small { period.into() } else { format!("{period} · {}", app.bar_date()) }
                    } else { app.bar_date() };
                    inset(if small && !app.config.clock.twelve_hour { pair } else { col([pair, caption(&date)]).gap(8.).align(Align::Center) })
                }
                3 => {
                    let side = if large { 236. } else { 128. };
                    let ring = shape(
                        Shape::Ring {
                            radius: side / 2. - 5., width: 7., value: f32::from(minute) / 60., color: accent, track: WHITE.alpha(0.14),
                        },
                        Len::Px(side),
                        Len::Px(side),
                    ).key(Key::of("desktop-minutes"), Motion::Value);
                    let inner = if small || large { side * 0.21 } else { side * 0.25 };
                    let inner = col([
                        text(app.config.clock.hm(hour, minute), if app.config.clock.twelve_hour { side * 0.16 } else { inner }, 600).color(WHITE),
                    ]).size(side, side).center();
                    let ring = stack([ring, inner]).size(side, side);
                    if small {
                        inset(ring).align(Align::Center)
                    } else if large {
                        inset(col([ring, caption(&app.bar_date())]).gap(20.).align(Align::Center))
                    } else {
                        // The time is in the ring, so the other half is for the day.
                        let day = col([text(app.clock.day.to_string(), 54., 600).color(WHITE), caption(&app.bar_date())]);
                        inset(row([ring, row([day.align(Align::Center)]).grow().center()]).gap(18.)).pad(14., 0., 18., 0.)
                    }
                }
                _ if large => inset(
                    col([super::widget::clock(cx, hour, minute, style_is_glass(cx, id)), time(w - 36., 64.)])
                        .gap(20.)
                        .align(Align::Center),
                ),
                _ => inset(time(w - 36., if small { 48. } else { 68. })),
            }
        }
        "lyrics" => lyric_face(cx, size, radius, variant),
        "habits" => habits::body(cx, header(), size, variant),
        "background_sounds" => super::sounds::desktop(cx, header(), size),
        "music" => match &app.media {
            None => summary(caption(t!("Chưa phát nhạc", "No music playing"))),
            Some(m) => {
                let side = if small {
                    w
                } else if large {
                    188.
                } else {
                    124.
                };
                let cover = app.current_cover().map_or_else(
                    || row([text("♪", 48., 600).color(accent)]).size(side, side).center(),
                    |p| pic(p, side, side).radius(if small { radius } else { (radius * 0.66).min(20.) }),
                );
                let full = full_cover(cx, id, size, variant);
                let seek = || {
                    let position = pilune_core::lyrics::media_position(m, app.now);
                    panel::seek_bar(cx, m, position as f32 / m.length.max(1) as f32, None)
                };
                if small {
                    if m.length > 0 {
                        let rail = row([seek()]).size(w - 24., 28.).pad(8., 0., 8., 0.).radius(14.).bg(BLACK.alpha(0.60));
                        stack([cover, row([rail]).pad(12., h - 40., 0., 0.)]).size(w,h)
                    } else { cover }
                } else {
                    let controls = row([
                        panel::media_ctl_btn("f-rewind", t!("Bài trước", "Previous"), MediaKey::Prev, m.can_prev),
                        panel::media_ctl_btn(
                            if m.playing { "f-pause" } else { "f-play" },
                            if m.playing { t!("Tạm dừng", "Pause") } else { t!("Phát", "Play") },
                            MediaKey::Toggle,
                            true,
                        ),
                        panel::media_ctl_btn("f-fast-forward", t!("Bài sau", "Next"), MediaKey::Next, m.can_next),
                    ])
                    .gap(8.);
                    let mut lines = vec![ellipsis(&m.title, 17., 600), caption(&m.artist)];
                    if m.length > 0 { lines.push(row([seek()]).w(Len::Fill(1.))); }
                    lines.push(controls);
                    let info = col(lines).gap(2.);
                    if let Some(p) = app.current_cover().filter(|_| full) {
                        // The cover fills the widget. A shade keeps the words readable on any picture.
                        let shade = Node::new(Kind::Space).size(w, h).radius(radius)
                            .fill(Fill::Fade(vec![(0., BLACK.alpha(0.05)), (0.35, BLACK.alpha(0.30)), (1., BLACK.alpha(0.78))]));
                        let art = Node::new(Kind::Space).size(w, h).radius(radius).fill(Fill::Pic(p.clone()));
                        stack([art, shade, inset(info).justify(Align::End)]).size(w, h)
                    } else if large {
                        inset(col([cover, info.align(Align::Center)]).gap(12.).align(Align::Center))
                    } else {
                        inset(row([cover, info.grow()]).gap(16.))
                    }
                }
            }
        },
        "todos" if large => {
            let mut rows = vec![header()];
            rows.extend(app.saved.todos.iter().map(|t| panel::todo_row(cx, t, false)));
            rows.push(super::small_button(t!("Thêm việc", "Add task"), Action::Open(open.clone())));
            col(rows).size(w, h).gap(6.).pad(16., 18., 16., 18.).scroll().key(Key::of("desktop-todos"), Motion::Slide)
        }
        "todos" => {
            let pending = || app.saved.todos.iter().filter(|t| !t.done);
            let circle = || {
                shape(
                    Shape::Ring { radius: 8., width: 2., value: 0., color: accent, track: accent },
                    Len::Px(18.),
                    Len::Px(18.),
                )
            };
            let mut rows = vec![header()];
            if small && let Some(todo) = pending().next() {
                rows.push(text(pending().count().to_string(), 42., 600));
                rows.push(
                    row([
                        circle(),
                        Node::new(Kind::Text(todo.text.clone(), TextStyle { lines: 2, ..TextStyle::new(14., 500) }))
                            .grow(),
                    ])
                    .gap(6.)
                    .h(Len::Px(40.))
                    .button(&todo.text, Action::TodoToggle(todo.id)),
                );
            } else {
                rows.extend(pending().take(3).map(|todo| {
                    row([circle(), ellipsis(&todo.text, 15., 500).grow()])
                        .gap(9.)
                        .h(Len::Px(31.))
                        .button(&todo.text, Action::TodoToggle(todo.id))
                }));
            }
            if rows.len() == 1 {
                rows.push(caption(t!("Thêm việc", "Add task")));
            }
            let list = rows.split_off(1);
            headed(rows.remove(0), col(list).gap(4.))
        }
        "calendar" | "weather" | "world_clock" | "battery" | "device_batteries" | "timer" | "focus" | "progress" | "countdown" => {
            everyday::body(cx, id, size, variant)
        }
        _ if large => {
            let mut card = match &open {
                Place::Card(c) => super::card(cx, c),
                Place::Panel(page) => panel::page_content(cx, *page, h * panel::PANEL_W / w),
                _ => panel::tile_body(cx, id, true),
            };
            editor_links(&mut card, &open);
            card.fill = None;
            // Preserve the card's fixed columns, hit targets and scroll keys at desktop width.
            if let Len::Px(width) = card.w
                && width > w
            {
                card = card.shrink(w / width);
            }
            col([card.w(Len::Px(w))]).size(w, h).scroll().key(Key::at("desktop-card", id), Motion::Slide)
        }
        "machine" => {
            let s = app.sample;
            let meters = [("CPU", Some(s.cpu)), ("RAM", Some(s.ram.percent().min(100))), ("GPU", s.gpu)];
            if variant == 1 {
                let bars = meters.into_iter().filter_map(|(label, v)| {
                    let v = v?;
                    let bar = shape(
                        Shape::Bar { value: f32::from(v) / 100., color: accent, track: WHITE.alpha(0.14) },
                        Len::Px(w - 36.),
                        Len::Px(7.),
                    );
                    Some(col([
                        row([caption(label).grow(), text(format!("{v}%"), 15., 600)]).w(Len::Px(w - 36.)),
                        bar.key(Key::at("desktop-bar", label), Motion::Value),
                    ]).gap(5.))
                });
                return root(inset(col(bars.collect::<Vec<_>>()).gap(13.)), w, h, radius, name, Action::Open(open), id);
            }
            let rings = meters
                .into_iter()
                .filter_map(|(label, v)| {
                    let v = v?;
                    let side = if small { 94. } else { 76. };
                    let ring = shape(
                        Shape::Ring {
                            radius: side / 2. - 4.,
                            width: 6.,
                            value: v as f32 / 100.,
                            color: accent,
                            track: WHITE.alpha(0.12),
                        },
                        Len::Px(side),
                        Len::Px(side),
                    )
                    .key(Key::at("desktop-ring", label), Motion::Value);
                    let value = row([text(format!("{v}%"), 18., 600)]).size(side, side).center();
                    Some(
                        col([stack([ring, value]).size(side, side), caption(label)])
                            .gap(8.)
                            .align(Align::Center)
                            .grow(),
                    )
                })
                .take(if small { 1 } else { 3 })
                .collect::<Vec<_>>();
            inset(row(rings).gap(8.))
        }
        "notifications" if !small && !app.notices.is_empty() => {
            let latest = &app.notices[0];
            summary(
                row([
                    text(app.unread().to_string(), 50., 600).color(accent),
                    col([ellipsis(&latest.title, 16., 600), caption(&latest.body)]).gap(4.).grow(),
                ])
                .gap(18.),
            )
        }
        "notifications" => summary(fact(
            &app.unread().to_string(),
            app.notices.first().map_or(t!("Không có thông báo", "No notifications"), |n| &n.title),
        )),
        "notes" => {
            let notes = &app.saved.widgets.tools.notes;
            if notes.is_empty() {
                empty()
            } else {
                let rows = notes
                    .iter()
                    .enumerate()
                    .take(if small { 1 } else { 3 })
                    .map(|(i, s)| {
                        let style = TextStyle { lines: if small { 4 } else { 1 }, ..TextStyle::new(15., 500) };
                        Node::new(Kind::Text(s.clone(), style))
                            .button(s, Action::Widget(widget::Do::Tools(widget::tools::Do::NoteCopy(i))))
                    })
                    .collect::<Vec<_>>();
                summary(col(rows).gap(8.))
            }
        }
        _ => {
            let (value, label, ring) = facts(cx, id);
            let ring = ring.filter(|_| !small);
            let content = if value.is_empty() {
                col([wrapped(&label, 15., 3).color(MUTED)])
            } else if value.chars().count() > if small { 11 } else { 20 } {
                let text = wrapped(&value, if small { 18. } else { 21. }, if label.is_empty() { 4 } else { 2 });
                col(if label.is_empty() { vec![text] } else { vec![text, caption(&label)] }).gap(4.)
            } else {
                fact_in(&value, &label, w - 36. - ring.map_or(0., |_| 102.))
            };
            match ring {
                Some(v) => summary(row([content.grow(), meter(cx, v)]).gap(12.).align(Align::End)),
                None => summary(content),
            }
        }
    };
    let click = if id == "photo" { Action::Settings(pilune_core::settings::Do::Desktop(app.photo_click())) } else { Action::Open(open) };
    root(body, w, h, radius, name, click, id)
}

/// The dial follows the glass: a white disc suits only a plain background.
fn style_is_glass(cx: &Cx, id: WidgetId) -> bool {
    !matches!(cx.app.desktop_style(id).backing, Backing::Theme | Backing::Solid)
}

fn root(body: N, w: f32, h: f32, radius: f32, name: &str, click: Action, id: WidgetId) -> N {
    col([body])
        .size(w, h)
        .radius(radius)
        .button(name, click)
        .on(Gesture::Right, Action::Open(Place::Menu(Menu::Desktop(id))))
}
