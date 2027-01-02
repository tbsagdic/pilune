//! Background sounds: six tiles, one volume, and when it stops.
use super::{Cx, control::{Slider, percent}, ellipsis, widget};
use pilune_core::{
    color::{BLACK, Color, MUTED, WHITE},
    desktop::Size,
    msg::Action,
    t, tf,
    widget::sounds::{Do, Sound, Stop, action, minutes_left},
};
use pilune_ui::node::{Align, Gesture, Key, Kind, Len, Motion, Node, col, icon, row, text};

type N = Node<Action>;

const GAP: f32 = 8.0;

/// Noise has the color it is named after. The others have a picture.
fn mark(sound: Sound, size: f32, color: Color) -> N {
    let disc = |rgb| row([Node::new(Kind::Space).size(size * 0.72, size * 0.72).radius(size * 0.36).bg(Color::rgb(rgb))]).size(size, size).center();
    match sound {
        Sound::Rain => icon("f-weather-rain", size).color(color),
        Sound::Waves => icon("f-waves", size).color(color),
        Sound::Wind => icon("f-wind", size).color(color),
        Sound::Brown => disc(0xA9_74_4F),
        Sound::Pink => disc(0xF2_A7_C0),
        Sound::White => disc(0xF1_F1_F4),
    }
}

fn grid(cx: &Cx, w: f32, h: f32) -> N {
    let side = (w - 2. * GAP) / 3.;
    let accent = cx.theme().accent_light;
    let tile = |sound: Sound| {
        let on = cx.app.background_sound() == Some(sound);
        let face = col([mark(sound, 24., if on { accent } else { WHITE }), ellipsis(sound.name(), 12.5, 600).color(if on { WHITE } else { MUTED })])
            .gap(6.)
            .size(side, h)
            .align(Align::Center)
            .justify(Align::Center)
            .radius(14.)
            .bg(if on { accent.alpha(0.24) } else { WHITE.alpha(0.07) })
            .hover(WHITE.alpha(0.09))
            .key(Key::at("sound", sound.name()), Motion::Slide);
        let name = if on { tf!("Dừng {}", "Stop {}", sound.name()) } else { sound.name().into() };
        face.button(name, action(Do::Pick(sound)))
    };
    let rows = Sound::ALL.chunks(3).map(|line| row(line.iter().map(|s| tile(*s)).collect::<Vec<_>>()).gap(GAP));
    col(rows.collect::<Vec<_>>()).gap(GAP)
}

fn volume(cx: &Cx, w: f32) -> N {
    Slider {
        name: t!("Âm lượng của âm thanh nền", "Background sound volume").into(),
        value: cx.app.saved.widgets.sounds.volume,
        w,
        slot: 0x50,
        make: |_, v| action(Do::Volume(percent(v))),
    }
    .thick(cx, icon("f-speaker-2", 18.))
    .on(Gesture::DragEnd, action(Do::Keep))
}

/// When it stops by itself, and how long that still takes.
fn stops(cx: &Cx, w: f32) -> N {
    let now = cx.app.saved.widgets.sounds.stop;
    let chips = Stop::ALL.map(|s| {
        let on = s == now;
        row([text(s.name(), 12.5, 600).color(if on { BLACK } else { WHITE })]).h(Len::Px(28.)).pad(10., 0., 10., 0.).center().radius(14.)
            .bg(if on { cx.theme().accent } else { WHITE.alpha(0.08) })
            .hover(WHITE.alpha(0.10))
            .button(s.name(), action(Do::Stop(s)))
    });
    let left = minutes_left(cx.app).map_or_else(String::new, |n| tf!("còn {n} phút", "{n} min left"));
    let head = row([text(t!("Tự tắt sau (phút)", "Stop after (min)"), 12.5, 600).color(MUTED).grow(), text(left, 12.5, 600).color(MUTED)]).w(Len::Px(w));
    col([head, row(chips).gap(5.)]).gap(8.)
}

pub(super) fn card(cx: &Cx) -> N {
    col([grid(cx, widget::W, 78.), volume(cx, widget::W), stops(cx, widget::W)]).gap(14.)
}

/// A round button that plays or stops the sound chosen last.
fn play(cx: &Cx, side: f32) -> N {
    let sound = cx.app.saved.widgets.sounds.sound;
    let on = cx.app.background_sound().is_some();
    let accent = cx.theme().accent_light;
    row([mark(sound, side * 0.44, if on { accent } else { WHITE })])
        .size(side, side)
        .center()
        .radius(side * 0.5)
        .bg(if on { accent.alpha(0.26) } else { WHITE.alpha(0.10) })
        .hover(WHITE.alpha(0.10))
        .button(if on { t!("Dừng", "Stop") } else { t!("Phát", "Play") }, action(Do::Toggle))
}

pub(super) fn desktop(cx: &Cx, header: N, size: Size) -> N {
    let [w, h] = size.dimensions().map(|v| v as f32);
    let inner = w - 36.;
    let sound = cx.app.saved.widgets.sounds.sound;
    let state = match (cx.app.background_sound(), minutes_left(cx.app)) {
        (None, _) => t!("Bấm để phát", "Click to play").into(),
        (_, Some(n)) => tf!("còn {n} phút", "{n} min left"),
        _ => t!("Đang phát", "Playing").into(),
    };
    let words = |align| col([ellipsis(sound.name(), 15., 600).color(WHITE), ellipsis(state.clone(), 12.5, 500).color(MUTED)]).gap(1.).align(align);
    let body = match size {
        Size::Small => col([play(cx, 72.), words(Align::Center)]).gap(10.).align(Align::Center).justify(Align::Center).grow(),
        Size::Medium => {
            let small = Sound::ALL.map(|s| {
                let on = cx.app.background_sound() == Some(s);
                let accent = cx.theme().accent_light;
                row([mark(s, 18., if on { accent } else { WHITE })]).size(34., 34.).center().radius(17.)
                    .bg(if on { accent.alpha(0.26) } else { WHITE.alpha(0.08) }).hover(WHITE.alpha(0.10))
                    .button(s.name(), action(Do::Pick(s))).tip(s.name())
            });
            let side = inner - 66. - 16.;
            let top = row([play(cx, 66.), col([words(Align::Start), row(small).gap((side - 6. * 34.) / 5.)]).gap(8.).w(Len::Px(side))]).gap(16.).align(Align::Center);
            col([top, volume(cx, inner)]).gap(14.).justify(Align::Center).grow()
        }
        Size::Large => col([header, grid(cx, inner, 74.), volume(cx, inner), stops(cx, inner)]).gap(14.),
    };
    col([body]).size(w, h).pad(18., 16., 18., 16.)
}
