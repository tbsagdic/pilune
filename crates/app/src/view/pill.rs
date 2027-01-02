//! Dựng viên pill ở giữa thanh theo trạng thái hiện tại.

use pilune_core::{t, tf};
use std::sync::{Arc, OnceLock};

use pilune_core::app::{CalendarPill, Pill};
use pilune_core::color::{BAD, BLACK, Color, INFO, MUTED, OK, WARN, WHITE};
use pilune_core::data::{
    ActiveDownload, Agent, AgentState, Bitmap, Ci, DeviceKind, DownloadDone, Headset, Media,
    Notice, Pic, Pull, Site, Timer, TimerKind,
};
use pilune_core::fmt;
use pilune_core::snap::CopiedShot;
use pilune_core::msg::{Action, Menu, Page, Place};
use pilune_ui::node::{
    Align, Fill, Gesture, Key, Kind, Len, Motion, Node, Shape, TextStyle, col, icon, pic, row, shape,
    stack, text,
};

use pilune_ui::layout;

use super::{Cx, digits, ellipsis, single_line, speaker_icon, tool_logo};

/// Chiều cao viên pill ở trạng thái thu gọn: luôn khớp với chiều cao thanh đang đặt (Nổi và Notch).
pub(super) fn pill_h(cx: &Cx) -> f32 {
    let h = f32::from(cx.app.bar_size(true));
    if cx.app.terminal_alert.is_none() && cx.app.pill_visible_on(cx.monitor) && matches!(cx.app.pill, Pill::Notice(_)) {
        h.max(60.)
    } else { h }
}
const MAX_PILL_W: f32 = 440.0;
/// Bề rộng của pill nhạc. Bài có câu hát dài thì rộng thêm, nhiều nhất tới [`LYRIC_MAX_W`], dài nữa thì xuống hai dòng.
pub const LYRIC_W: f32 = 288.0;
pub const LYRIC_MAX_W: f32 = 400.0;
/// Pill đứng một mình ở mép kia thì không phải nhường ai.
pub const LYRIC_ALONE_W: f32 = 480.0;
/// Pill nhạc chỉ có tên bài thì ôm vừa tên, không hẹp hơn mức này.
const TITLE_MIN_W: f32 = 200.0;
pub const SHOULDER_SZ: f32 = 9.0;
pub const NOTCH_RADIUS: f32 = 13.0;
/// Vạch còn lại ở mép màn hình khi pill đã thu vào.
pub const TUCKED: (f32, f32) = (112.0, 4.0);
const CODE_DURATION_MS: f32 = 60_000.0;
const CONFIG_ERR_PREFIX: &str = "File cấu hình sai";

pub(crate) fn album_colors(cx: &Cx) -> Option<(Color, Color)> {
    use pilune_core::config::AlbumBackground;

    let app = cx.app;
    if app.terminal_alert.is_some() || !matches!(app.pill, Pill::Media(_))
        || app.config.music.album_background == AlbumBackground::Off
        || !app.media.as_ref().is_some_and(|m| m.playing && !m.video)
    {
        return None;
    }
    Some(cover_colors(app.current_cover()?))
}

/// Two dark shades of a cover, for white text on top.
pub(crate) fn cover_colors(cover: &pilune_core::data::Pic) -> (Color, Color) {
    use pilune_core::color::{adjust_chroma, mix_color, theme};
    use std::sync::Weak;
    // Sample once per image, including artwork that arrived after playback began.
    type Palette = (Weak<Bitmap>, (Color, Color));
    thread_local! {
        static LAST: std::cell::RefCell<Option<Palette>> = const { std::cell::RefCell::new(None) };
    }
    LAST.with_borrow_mut(|last| {
        if let Some((source, colors)) = last && source.as_ptr() == Arc::as_ptr(&cover.0) {
            return *colors;
        }
        let palette = theme(&cover.0, None);
        let top = if palette.top.r == palette.top.g && palette.top.g == palette.top.b {
            palette.top
        } else {
            adjust_chroma(mix_color(palette.top, palette.accent, 0.16), 1.6)
        };
        let colors = (top, mix_color(top, palette.deep, 0.65));
        *last = Some((Arc::downgrade(&cover.0), colors));
        colors
    })
}

/// Dựng viên pill. Ở dáng Notch, nút trả về gồm cả hai vai cong 9 px hai bên.
pub fn pill(cx: &Cx) -> Node<Action> {
    let body = pill_body(cx);
    if !cx.notch() {
        return body;
    }
    // Nền bo hai góc phía trong màn hình 13 px: lớp dưới bo bốn góc, lớp trên phủ vuông phía dính mép.
    let edge = if cx.below() { Align::End } else { Align::Start };
    let notch_bg = album_colors(cx).map_or(cx.theme().surface.notch, |c| c.0);
    let base = |h: Len| Node::new(Kind::Space).w(Len::Fill(1.0)).h(h).bg(notch_bg);
    let cap = row([base(Len::Px(NOTCH_RADIUS))]).w(Len::Fill(1.0)).h(Len::Fill(1.0)).align(edge);
    let body = stack([base(Len::Fill(1.0)).radius(NOTCH_RADIUS), cap, body]);
    let (left, right) = shoulders(cx);
    let h = if matches!(cx.app.pill, Pill::DropFile) { DROP_PILL_H.max(pill_h(cx)) } else { pill_h(cx) };
    row([left, body, right]).align(edge).h(Len::Px(h))
}

/// Corners of a floating pill `h` high: as round as the clusters beside it, also when it grows for a message.
fn round(cx: &Cx, h: f32) -> f32 {
    h * cx.app.bar_radius() / cx.app.bar_height()
}

/// Phần thân của pill. Khoá đổi theo loại nội dung để hai loại mờ chéo sang nhau.
pub fn pill_body(cx: &Cx) -> Node<Action> {
    let mut body = pill_content(cx);
    super::button_feedback(&mut body, Some("pill-button"));
    body
}

pub(crate) fn admin_update() -> &'static str {
    pilune_core::t!("Bấm để cập nhật trợ thủ quản trị", "Click to update the administrator helper")
}

pub(crate) fn admin_hint() -> &'static str {
    pilune_core::t!("Game này chạy quyền quản trị nên Windows giữ Alt+Tab", "This game runs as administrator, so Windows keeps Alt+Tab")
}

fn hint_action(cx: &Cx) -> Option<Action> {
    use pilune_core::settings::{Do, Tab};
    match &cx.app.pill {
        Pill::Date if cx.app.release_hint_on(cx.monitor) => Some(Action::Settings(Do::ReleaseNotes(true))),
        Pill::Said(s) if s == admin_hint() || s == admin_update() => Some(Action::Settings(Do::Open(Tab::Startup))),
        Pill::Said(_) if cx.app.update_hint() => Some(Action::Settings(Do::Open(Tab::About))),
        _ => None,
    }
}

pub(super) fn panel_hints(cx: &Cx, w: f32, h: f32) -> Vec<Node<Action>> {
    use pilune_core::{settings::{Do, Tab}, update::Update};
    let mut hints = vec![];
    if cx.app.pill_visible_on(cx.monitor) {
        match &cx.app.pill {
            Pill::Notice(n) => hints.push(pill_notice(cx, n, w, h).button(&n.title, Action::NoticeClick(n.id))),
            Pill::Said(s) if s == admin_hint() || s == admin_update() =>
                hints.push(pill_said(s, h).button(s, Action::Settings(Do::Open(Tab::Startup)))),
            _ => {}
        }
    }
    if cx.app.release_hint_on(cx.monitor) {
        let title = t!("Có gì mới", "What's new");
        let close = t!("Đóng", "Dismiss");
        hints.push(row([
            row([icon("f-star", 17.), text(title, 15., 600)]).gap(10.).pad(14.,0.,0.,0.).grow().h(Len::Px(h))
                .button(title, Action::Settings(Do::ReleaseNotes(true))),
            row([icon("f-dismiss", 15.)]).size(40., h).center().button(close, Action::Settings(Do::ReleaseNotes(false))),
        ]));
    }
    if let Update::Ready(_) = cx.app.update {
        let title = cx.app.update.text();
        let install = t!("Cập nhật ngay", "Update now");
        let index = if cx.app.update_hint() { 0 } else { hints.len() };
        hints.insert(index, row([
            row([ellipsis(&title, 14., 600).grow()]).pad(14.,0.,6.,0.).grow().h(Len::Px(h))
                .button(title, Action::Settings(Do::Open(Tab::About))),
            action_chip(cx, install).button(install, Action::InstallUpdate),
        ]).pad(0.,0.,10.,0.));
    }
    hints
}

fn pill_content(cx: &Cx) -> Node<Action> {
    let base_h = pill_h(cx);
    if let Some(id) = cx.app.terminal_alert {
        let mut n = row([text("●", 12., 600).color(WARN), text(t!("Terminal đang chờ", "Terminal waiting"), 13., 550).color(WHITE)])
            .center()
            .gap(8.)
            .size(174., base_h);
        if !cx.notch() {
            n = n.bg(cx.theme().surface.notch).radius(round(cx, base_h));
        }
        return n.button(t!("Mở tab đang chờ", "Open waiting tab"), Action::Term(pilune_core::term::Cmd::Select(id)));
    }
    let notch = cx.notch();
    let drop_file = matches!(cx.app.pill, Pill::DropFile);
    let show_wait = cx.app.waiting && !matches!(cx.app.pill, Pill::AgentWaiting(_) | Pill::DropFile);
    let mut max_w = if notch { MAX_PILL_W - SHOULDER_SZ * 2.0 } else { MAX_PILL_W };
    let h = if drop_file { DROP_PILL_H.max(base_h) } else { base_h };

    let pill = if cx.app.pill_visible_on(cx.monitor) { &cx.app.pill } else { &Pill::Date };
    let (name, content, fixed_w, edge) = match pill {
        Pill::Date if cx.app.release_hint_on(cx.monitor) => {
            let title = t!("Có gì mới", "What's new");
            let action = |show| Action::Settings(pilune_core::settings::Do::ReleaseNotes(show));
            let body = row([
                text(title, 13., 600).button(title, action(true)),
                row([icon("f-dismiss", 12.).color(MUTED)]).size(24., h).center().button(t!("Đóng", "Dismiss"), action(false)),
            ]).gap(6.).center().h(Len::Px(h)).pad(14., 0., if show_wait { 16. } else { 6. }, 0.);
            ("release", body, None, None)
        }
        Pill::Date => ("date", pill_date(cx, h), None, None),
        Pill::Media(media) => {
            let w = lyric_pill_w(cx, media, show_wait, h);
            max_w = w;
            ("media", pill_media(cx, media, show_wait, w, h), Some(w), None)
        }
        Pill::AgentWaiting(agent) => ("waiting", pill_agent_waiting(cx, agent, h), None, None),
        Pill::AgentDone(agent) => ("done", pill_agent_done(agent, h), None, None),
        Pill::TimeUp(kind) => ("time-up", pill_time_up(cx, *kind, h), None, None),
        Pill::Volume(vol) => {
            let level = if vol.muted { 0 } else { vol.level };
            ("volume", pill_meter(speaker_icon(*vol), level, h, show_wait), Some(226.0), None)
        }
        Pill::Brightness(level) => ("brightness", pill_meter("f-weather-sunny", *level, h, show_wait), Some(226.0), None),
        Pill::Said(msg) if let Some((name, day)) = pilune_core::widget::machine::limits::prompt(cx.app, msg) => {
            use pilune_core::widget::machine::{Do, limits};
            let chip = |label, skip| action_chip(cx, label)
                .button(label, limits::action(Do::Extend(name.into(), day, skip)));
            let content = row([
                ellipsis(msg, 13., 600).grow().color(WHITE),
                chip(t!("Thêm 15 phút", "15 more minutes"), false),
                chip(limits::skip_label(), true),
            ]).gap(5.).size(max_w, h).pad(12., 0., if show_wait { 20. } else { 5. }, 0.).align(Align::Center);
            ("daily-limit", content, Some(max_w), None)
        }
        Pill::Said(msg)
            if cx
                .app
                .focus
                .as_ref()
                .and_then(|s| s.blocked.as_ref())
                .is_some_and(|b| b.2 == *msg) =>
        {
            let back = t!("Quay lại việc", "Back to work");
            let allow = t!("Cho dùng 5 phút", "Allow 5 min");
            let content = row([
                ellipsis(msg, 13., 600).grow().color(WHITE),
                action_chip(cx, back).button(back, Action::FocusResume(false)),
                action_chip(cx, allow).button(allow, Action::FocusResume(true)),
            ])
            .gap(5.)
            .size(max_w, h)
            .pad(12., 0., if show_wait { 20. } else { 5. }, 0.)
            .align(Align::Center);
            ("focus-block", content, Some(max_w), None)
        }
        Pill::Game(game, alert) => {
            use pilune_core::games::Alert::*;
            let (glyph, color) = match alert {
                Win | Ace => ("f-star", Color::rgb(0xffd469)),
                Loss => ("f-dismiss", Color::rgb(0xff887e)),
                Exploded => ("f-flash", Color::rgb(0xff887e)),
                Planted | Respawn(_) => ("f-timer", Color::rgb(0xffb55e)),
                Kill(_) | Assist(_) => ("f-flash", Color::rgb(0x93d4ff)),
                _ => ("f-checkmark", Color::rgb(0x65e5b3)),
            };
            use pilune_core::games::Game;
            let size = (h - 8.).clamp(16., 24.);
            let logo = cx.app.apps.iter().filter(|a| Game::identify(a) == Some(*game))
                .find_map(|a| cx.app_pic(a, size))
                .or_else(|| cx.named_pic(match game { Game::League => "League of Legends", Game::Cs2 => "Counter-Strike 2" }, size));
            let mut items = vec![
                logo.unwrap_or_else(|| icon(match game { Game::League => "i-league", Game::Cs2 => "i-cs2" }, size)),
                icon(glyph, 15.).color(color).key(Key::of("match-icon"), Motion::Slide),
                text(alert.text(), 14., 700).color(color),
            ];
            if matches!(alert, Win | Loss | Draw)
                && let Some(score) = &cx.app.game_scores[*game as usize] {
                items.push(ellipsis(score, 12., 600).color(WHITE).max_w(130.));
            }
            ("match", row(items).align(Align::Center).gap(8.).pad(14.,0.,14.,0.), None, None)
        }
        Pill::Said(msg) => ("said", pill_said(msg, h), None, None),
        Pill::Notice(notice) => {
            let w = max_w.min((cx.screen_w() * 0.5).max(180.));
            ("notice", pill_notice(cx, notice, w, h), Some(w), None)
        }
        Pill::Ci(pull) => ("ci", pill_ci(pull, h), None, None),
        Pill::Site(site) => ("site", pill_site(site, h), None, None),
        Pill::Code { code, ends, .. } => ("code", pill_code(cx, code, *ends, h), Some(226.0), None),
        Pill::PowerTimer { plan, total, warning } => {
            let left = (plan.at - cx.app.unix()).max(0) as u32;
            let cancel = t!("Huỷ", "Cancel");
            let (minutes, seconds) = (left / 60, left % 60);
            let clock = if left < 3600 { format!("{minutes}:{seconds:02}") } else { format!("{}:{:02}:{seconds:02}", minutes / 60, minutes % 60) };
            let content = row([
                icon("f-power", 16.).color(if *warning { BAD } else { WARN }),
                ellipsis(plan.label(), 14.5, 600).color(WHITE).grow(),
                digits("power-d", &clock, 14.5, 600, WARN),
                action_chip(cx, cancel).button(cancel, Action::CancelPowerTimer),
            ]).size(288., h).pad(14., 0., 12., 0.).gap(9.);
            let name = if *warning { "power-warning" } else { "power-timer" };
            (name, content, Some(288.), Some(left as f32 / (*total).max(1) as f32))
        }
        Pill::Timer(timer) => {
            let (node, left) = pill_timer(cx, timer, h);
            ("timer", node, Some(288.0), Some(left))
        }
        Pill::Renewal(id, due) => ("renewal", super::billing::pill(cx, *id, *due, h), None, None),
        Pill::Calendar(ev) => ("calendar", pill_calendar(cx, ev, show_wait, h), None, None),
        Pill::Headset(headset) => ("headset", pill_headset(cx, headset, h), None, None),
        Pill::Download(list) => ("download", pill_download(cx, list, show_wait, max_w, h), None, None),
        Pill::DownloadDone(done) => ("download-done", pill_download_done(cx, done, t!("Đã tải xong ", "Downloaded "), show_wait, max_w, h), None, None),
        Pill::Recorded(file) => ("recorded", pill_download_done(cx, file, t!("Đã lưu video ", "Recording saved "), show_wait, max_w, h), None, None),
        Pill::Recording => ("recording", pill_recording(cx, show_wait, h), None, None),
        Pill::Converted(label) => ("converted",row([text(label.clone(),14.,600),icon("f-folder-open",16.),text(t!("Mở thư mục","Open folder"),13.,500)]).gap(8.).h(Len::Px(h)).pad(14.,0.,20.,0.),None,None),
        Pill::SnapCopied(shot) => ("snap-copied", pill_snap_copied(shot.thumb(), show_wait, h), None, None),
        Pill::DropFile => ("drop-file", pill_drop(cx, h), Some(DROP_PILL_W), None),
    };

    let mut layers = vec![content];
    if let Some(value) = edge {
        layers.push(
            shape(Shape::Edge { width: 2.4, value, color: WARN }, Len::Fill(1.0), Len::Fill(1.0))
                .radius(if notch { NOTCH_RADIUS } else { round(cx, h) }),
        );
    }
    if drop_file && !notch {
        layers.push(shape(
            Shape::Edge { width: 2.0, value: 1.0, color: cx.theme().accent },
            Len::Fill(1.0),
            Len::Fill(1.0),
        ));
    }
    if show_wait {
        let dot = Node::new(Kind::Space)
            .size(8.0, 8.0)
            .bg(WARN)
            .radius(4.0)
            .key(Key::of("pill-wait"), Motion::Slide);
        layers.push(
            row([dot])
                .w(Len::Fill(1.0))
                .h(Len::Fill(1.0))
                .justify(Align::End)
                .align(Align::Start)
                .pad(0.0, 7.0, 7.0, 0.0),
        );
    }

    if !pill.is_news() && !drop_file && cx.app.pill_unread(cx.monitor) {
        let dot = Node::new(Kind::Space).size(6., 6.).bg(cx.theme().accent).radius(3.);
        layers.push(row([dot]).w(Len::Fill(1.)).h(Len::Fill(1.))
            .justify(Align::End).align(Align::End).pad(0., 0., 7., 6.));
    }

    let mut body = if layers.len() == 1 { layers.pop().unwrap() } else { stack(layers) };
    let (key, motion) = match pill {
        Pill::Game(game, alert) => {
            use pilune_core::games::Alert::*;
            let motion = match alert {
                Loss | Exploded => Motion::PageBack,
                Respawn(_) | Round => Motion::Roll,
                _ => Motion::PageForward,
            };
            (Key::at("game-alert", format!("{game:?}-{alert:?}")), motion)
        }
        Pill::Notice(n) => (Key::at("pill-notice", n.id), Motion::PageForward),
        _ => (Key::at("pill", name), Motion::Slide),
    };
    body = body.h(Len::Px(h)).max_w(max_w).key(key, motion);
    if let Some(w) = fixed_w {
        body = body.w(Len::Px(w));
    }
    if !notch {
        let theme = cx.theme();
        let (top, bottom, end) = album_colors(cx).map_or((theme.top, theme.surface.bottom, 210.), |(a, b)| (a, b, h));
        body = body.fill(Fill::Down(vec![(0.0, top), (end, bottom)])).radius(round(cx, h));
    }
    let body = body.button("Pill", hint_action(cx).unwrap_or(Action::PillClick)).on(Gesture::Right, Action::Open(Place::Menu(Menu::Pill)));
    match pill {
        Pill::Recorded(file) => body.drag_file(&file.path).tip(t!("Bấm để xem, kéo để đưa vào app khác", "Click to play, drag to another app")),
        Pill::SnapCopied(CopiedShot::History(path, _)) => body.drag_file(path).tip(t!("Bấm để vẽ lại", "Click to redraw")),
        Pill::SnapCopied(CopiedShot::Clip(id, _)) => super::coding::drag_clip(body, *id).tip(t!("Kho tạm", "Clipboard")),
        _ => body,
    }
}

/// Hai vai cong nối pill với mép màn hình ở dáng Notch.
pub fn shoulders(cx: &Cx) -> (Node<Action>, Node<Action>) {
    if let Some((color, _)) = album_colors(cx) {
        type Shoulders = (Color, bool, Pic, Pic);
        thread_local! {
            static LAST: std::cell::RefCell<Option<Shoulders>> = const { std::cell::RefCell::new(None) };
        }
        let below = cx.below();
        return LAST.with_borrow_mut(|last| {
            if last.as_ref().is_none_or(|(c, b, ..)| *c != color || *b != below) {
                *last = Some((color, below, build_shoulder(false, below, color), build_shoulder(true, below, color)));
            }
            let (_, _, left, right) = last.as_ref().unwrap();
            (pic(left, SHOULDER_SZ, SHOULDER_SZ), pic(right, SHOULDER_SZ, SHOULDER_SZ))
        });
    }
    let (left, right) = &notch_shoulders()[usize::from(cx.below())];
    (pic(left, SHOULDER_SZ, SHOULDER_SZ), pic(right, SHOULDER_SZ, SHOULDER_SZ))
}

fn pill_date(cx: &Cx, h: f32) -> Node<Action> {
    row([ellipsis(cx.app.full_date(), 14.5, 600).color(WHITE)])
        .h(Len::Px(h))
        .pad(14.0, 0.0, 14.0, 0.0)
}

/// Bìa, sóng nhạc, lề và khe quanh chữ trong pill nhạc.
fn around_lyric(show_wait: bool) -> f32 {
    6.0 + 23.0 + 9.0 + 9.0 + 17.5 + if show_wait { 24.0 } else { 14.0 }
}

/// Đủ rộng cho phần lớn câu hát của bài, và giữ nguyên lúc đang hát để các cụm hai bên không xê dịch theo từng câu.
fn lyric_pill_w(cx: &Cx, media: &Media, show_wait: bool, h: f32) -> f32 {
    let need = |s: &str| (layout(cx.ink, &ellipsis(s, 14.5, 600), f32::INFINITY, h).rect.w + around_lyric(show_wait)).ceil();
    let Some(line) = cx.app.lyric_for_width() else { return need(&media.title).clamp(TITLE_MIN_W, LYRIC_W) };
    let room = if cx.notch() { cx.lyric_room - SHOULDER_SZ * 2.0 } else { cx.lyric_room };
    need(line).min(room).max(LYRIC_W)
}

/// Câu hát dài hơn chỗ có thì xuống hai dòng chữ nhỏ, để vẫn đọc được trọn câu.
fn lyric(cx: &Cx, line: &str, room: f32, h: f32) -> Node<Action> {
    let one = ellipsis(line, 14.5, 600);
    if layout(cx.ink, &one, f32::INFINITY, h).rect.w <= room {
        return one;
    }
    let small = |size: f32, lines: u32| {
        let style = TextStyle { lines, line: 1.2, ..TextStyle::new(size, 600) };
        Node::new(Kind::Text(single_line(line), style))
    };
    let fits = |size: f32| layout(cx.ink, &small(size, 3).w(Len::Px(room)), room, 100.0).rect.h < size * 1.2 * 2.5;
    small(if fits(12.0) { 12.0 } else { 10.5 }, 2)
}

pub(crate) fn wave_height(level: f32) -> f32 {
    (14.0 * level.clamp(0.0, 1.0)).max(2.0)
}

fn pill_media(cx: &Cx, media: &Media, show_wait: bool, w: f32, h: f32) -> Node<Action> {
    let theme = cx.theme();
    let cover = match cx.app.current_cover().or(media.cover.as_ref()) {
        Some(p) => pic(p, 23.0, 23.0).radius(6.5),
        None => row([text("♪", 17., 600).color(MUTED)]).size(23., 23.).center(),
    };
    let bars: Vec<Node<Action>> = cx
        .wave
        .iter()
        .enumerate()
        .map(|(i, &level)| {
            let bh = wave_height(level);
            Node::new(Kind::Space)
                .size(2.5, bh)
                .bg(theme.accent_light)
                .radius(2.0)
                .key(Key::at("wave", i), Motion::Jump)
        })
        .collect();
    let right_pad = if show_wait { 24.0 } else { 14.0 };
    let eq = row(bars).gap(2.5).h(Len::Px(14.0)).align(Align::Center);
    let label = match cx.app.current_lyric() {
        Some(line) => lyric(cx, line, w - around_lyric(show_wait), h)
            .h(Len::Px(h))
            .align(Align::Center)
            .button(t!("Lời bài hát", "Lyrics"), Action::Open(Place::Panel(Page::Lyrics))),
        None => ellipsis(&media.title, 14.5, 600),
    };
    let label = label
        .color(WHITE)
        .grow()
        .key(Key::of("pill-media-line"), Motion::Roll);

    row([cover, label, eq])
        .size(w, h)
        .pad(6.0, 0.0, right_pad, 0.0)
        .gap(9.0)
}

fn pill_agent_waiting(cx: &Cx, agent: &Agent, h: f32) -> Node<Action> {
    let lead = match agent.state {
        AgentState::WaitingInput => tf!("{} hỏi bạn", "{} needs input", agent.name),
        _ => tf!("{} chờ duyệt", "{} needs approval", agent.name),
    };
    let mut kids = vec![tool_logo(agent.tool, 16.0), ellipsis(lead, 14.5, 600).color(WHITE)];
    if !agent.title.is_empty() {
        kids.push(ellipsis(&agent.title, 14.5, 500).color(MUTED));
    }
    kids.push(action_chip(cx, t!("Mở", "Open")));
    row(kids).h(Len::Px(h)).pad(14.0, 0.0, 5.0, 0.0).gap(9.0)
}

fn pill_agent_done(agent: &Agent, h: f32) -> Node<Action> {
    let failed = agent.state == AgentState::Failed;
    let lead = if failed {
        tf!("{} bị lỗi", "{} failed", agent.name)
    } else {
        tf!("{} đã xong", "{} finished", agent.name)
    };
    let mut kids = vec![tool_logo(agent.tool, 16.0), ellipsis(lead, 14.5, 600).color(WHITE)];
    if !agent.title.is_empty() {
        kids.push(ellipsis(&agent.title, 14.5, 500).color(MUTED));
    }
    if failed {
        kids.push(Node::new(Kind::Space).size(7.0, 7.0).bg(BAD).radius(3.5));
    }
    row(kids).h(Len::Px(h)).pad(14.0, 0.0, 14.0, 0.0).gap(9.0)
}

fn pill_time_up(cx: &Cx, kind: TimerKind, h: f32) -> Node<Action> {
    if kind == TimerKind::Focus
        && let Some(task) = &cx.app.focus_question
    {
        let yes = t!("Xong rồi", "Done");
        let no = t!("Chưa", "Not yet");
        return row([
            ellipsis(tf!("Xong “{}” chưa?", "Finished “{}”?", task.1), 14., 600)
                .color(WHITE)
                .grow(),
            action_chip(cx, no).button(no, Action::FocusAnswer(false)),
            action_chip(cx, yes).button(yes, Action::FocusAnswer(true)),
        ])
        .size(if cx.notch() { MAX_PILL_W - SHOULDER_SZ * 2. } else { MAX_PILL_W }, h)
        .pad(14., 0., if cx.app.waiting { 20. } else { 5. }, 0.)
        .align(Align::Center)
        .gap(6.);
    }
    let (ic, label) = match kind {
        TimerKind::Timer => ("f-timer", t!("Hết giờ hẹn", "Time’s up")),
        TimerKind::Focus => ("f-weather-moon", t!("Hết phiên tập trung", "Focus session over")),
    };
    row([
        icon(ic, 16.0).color(WARN),
        ellipsis(label, 14.5, 600).color(WHITE),
        action_chip(cx, t!("Tắt", "Off")),
    ])
    .h(Len::Px(h))
    .pad(14.0, 0.0, 5.0, 0.0)
    .gap(9.0)
}

fn pill_meter(glyph: &'static str, level: u8, h: f32, show_wait: bool) -> Node<Action> {
    let level = level.min(100);
    let bar = shape(
        Shape::Bar {
            value: f32::from(level) / 100.0,
            color: WHITE,
            track: WHITE.alpha(0.12),
        },
        Len::Fill(1.0),
        Len::Px(6.0),
    )
    .key(Key::of("pill-vol-bar"), Motion::Value);
    let num = text(level.to_string(), 14.5, 600)
        .w(Len::Px(30.0))
        .justify(Align::End)
        .color(WHITE);
    // Borrow six pixels from the gap so the track stays the same length at 99 and 100.
    let meter = row([bar, num]).gap(3.0).grow();
    row([icon(glyph, 16.0).color(WHITE), meter])
        .size(226.0, h)
        .pad(14.0, 0.0, if show_wait { 18.0 } else { 14.0 }, 0.0)
        .gap(9.0)
}

fn pill_said(msg: &str, h: f32) -> Node<Action> {
    let clean = single_line(msg);
    if let Some(rest) = clean.strip_prefix(CONFIG_ERR_PREFIX).or_else(|| clean.strip_prefix("Invalid config")) {
        let detail = rest.trim_start_matches([',', ':', ' ']);
        let sub = if detail.is_empty() {
            t!("đang dùng bản cũ", "using old settings").to_string()
        } else if detail.contains(t!("đang dùng bản cũ", "using old settings")) {
            detail.to_string()
        } else {
            tf!("{detail}, đang dùng bản cũ", "{detail}, using old settings")
        };
        return row([
            icon("f-error-circle", 16.0).color(WHITE),
            ellipsis(t!("File cấu hình sai", "Invalid config file"), 14.5, 600).color(WHITE),
            ellipsis(sub, 14.5, 500).color(MUTED),
        ])
        .h(Len::Px(h))
        .pad(14.0, 0.0, 14.0, 0.0)
        .gap(9.0);
    }

    if let Some(bat) = parse_battery_said(&clean) {
        return row([
            pill_battery_icon(bat),
            ellipsis(clean, 14.5, 600).color(WHITE),
        ])
        .h(Len::Px(h))
        .pad(14.0, 0.0, 14.0, 0.0)
        .gap(9.0);
    }

    row([
        icon("f-checkmark-circle", 16.0).color(WHITE),
        ellipsis(clean, 14.5, 600).color(WHITE),
    ])
    .h(Len::Px(h))
    .pad(14.0, 0.0, 14.0, 0.0)
    .gap(9.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BatterySaid {
    Charging(u8),
    Unplugged(u8),
    Low(u8),
}

fn leading_percent(s: &str) -> Option<u8> {
    let n = s.bytes().take_while(u8::is_ascii_digit).count();
    if n == 0 || !s.get(n..)?.starts_with('%') {
        return None;
    }
    s.get(..n)?.parse::<u8>().ok().map(|v| v.min(100))
}

fn parse_battery_said(clean: &str) -> Option<BatterySaid> {
    if let Some(rest) = clean.strip_prefix("Cắm sạc ").or_else(|| clean.strip_prefix("Charging ")) {
        return leading_percent(rest).map(BatterySaid::Charging);
    }
    if let Some(rest) = clean.strip_prefix("Rút sạc ").or_else(|| clean.strip_prefix("Unplugged ")) {
        return leading_percent(rest).map(BatterySaid::Unplugged);
    }
    if let Some(rest) = clean.strip_prefix("Còn ").and_then(|s| s.strip_suffix("% pin")).or_else(|| clean.strip_suffix("% battery left")) {
        return rest.parse::<u8>().ok().map(|v| BatterySaid::Low(v.min(100)));
    }
    None
}

fn pill_battery_icon(bat: BatterySaid) -> Node<Action> {
    let shells = pill_battery_shells();
    match bat {
        BatterySaid::Charging(_) => {
            let tint = row([Node::new(Kind::Space).size(16.0, 7.0).bg(OK.alpha(0.18)).radius(1.6)])
                .pad(2.5, 3.5, 0.0, 0.0);
            let bolt = row([icon("f-flash", 10.5).color(OK)]).size(21.0, 14.0).center();
            stack([pic(&shells[0], 24.0, 14.0), tint, bolt]).size(24.0, 14.0)
        }
        BatterySaid::Unplugged(pct) => {
            let w = (16.0 * f32::from(pct) / 100.0).clamp(2.5, 16.0);
            let fill = row([Node::new(Kind::Space).size(w, 7.0).bg(WHITE).color(WHITE).radius(1.6)])
                .pad(2.5, 3.5, 0.0, 0.0);
            stack([pic(&shells[1], 24.0, 14.0), fill]).size(24.0, 14.0)
        }
        BatterySaid::Low(pct) => {
            let critical = pct <= 10;
            let (shell, col, min_w) = if critical { (&shells[3], BAD, 2.2) } else { (&shells[2], WARN, 2.5) };
            let w = (16.0 * f32::from(pct) / 100.0).clamp(min_w, 16.0);
            let fill = row([Node::new(Kind::Space).size(w, 7.0).bg(col).radius(1.6)])
                .pad(2.5, 3.5, 0.0, 0.0);
            stack([pic(shell, 24.0, 14.0), fill]).size(24.0, 14.0)
        }
    }
}

/// Khung pin 24×14 lấy mẫu 4× theo bốn màu: đang sạc (`OK`), rút sạc (`WHITE`), cảnh báo 20% (`WARN`), đỏ 10% (`BAD`).
fn pill_battery_shells() -> &'static [Pic; 4] {
    static CACHE: OnceLock<[Pic; 4]> = OnceLock::new();
    CACHE.get_or_init(|| {
        [
            build_pill_battery_shell(OK.alpha(0.95)),
            build_pill_battery_shell(WHITE.alpha(0.75)),
            build_pill_battery_shell(WARN.alpha(0.92)),
            build_pill_battery_shell(BAD.alpha(0.95)),
        ]
    })
}

fn build_pill_battery_shell(color: Color) -> Pic {
    const SCALE: u32 = 4;
    const W: u32 = 24 * SCALE;
    const H: u32 = 14 * SCALE;
    let mut px = vec![0u8; (W * H * 4) as usize];

    let sd_rrect = |x: f32, y: f32, x0: f32, y0: f32, rw: f32, rh: f32, r: f32| -> f32 {
        let cx = x0 + rw * 0.5;
        let cy = y0 + rh * 0.5;
        let qx = (x - cx).abs() - (rw * 0.5 - r);
        let qy = (y - cy).abs() - (rh * 0.5 - r);
        qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
    };

    for y in 0..H {
        let ly = (y as f32 + 0.5) / SCALE as f32;
        for x in 0..W {
            let lx = (x as f32 + 0.5) / SCALE as f32;
            let outer = sd_rrect(lx, ly, 0.0, 1.0, 21.0, 12.0, 3.5);
            let inner = sd_rrect(lx, ly, 1.3, 2.3, 18.4, 9.4, 2.2);
            let border = ((0.5 - outer).clamp(0.0, 1.0) - (0.5 - inner).clamp(0.0, 1.0)).clamp(0.0, 1.0);

            let nub_d = sd_rrect(lx, ly, 20.5, 4.5, 3.2, 5.0, 1.5);
            let nub = if lx >= 22.0 { (0.5 - nub_d).clamp(0.0, 1.0) } else { 0.0 };

            let a = (border.max(nub) * color.a).clamp(0.0, 1.0);
            let i = ((y * W + x) * 4) as usize;
            // BGRA nhân sẵn alpha.
            px[i] = (f32::from(color.b) * a).round() as u8;
            px[i + 1] = (f32::from(color.g) * a).round() as u8;
            px[i + 2] = (f32::from(color.r) * a).round() as u8;
            px[i + 3] = (a * 255.0).round() as u8;
        }
    }
    Pic(Arc::new(Bitmap { w: W, h: H, px }))
}

fn pill_notice(cx: &Cx, notice: &Notice, w: f32, h: f32) -> Node<Action> {
    let mark = cx.notice_pic(notice, 32.).unwrap_or_else(|| icon("f-alert", 24.).color(MUTED));
    let title = if notice.title.trim().is_empty() { &notice.app } else { &notice.title };
    let mut lines = vec![ellipsis(title, 15., 650).color(WHITE)];
    let body = if notice.body.trim().is_empty() { &notice.app } else { &notice.body };
    if !body.is_empty() && body != title {
        lines.push(ellipsis(body, 14.5, 500).color(WHITE.alpha(0.84)));
    }
    row([row([mark]).size(36., 36.).center(), col(lines).gap(2.).grow().align(Align::Start)])
        .size(w, h).pad(14., 0., 22., 0.).gap(10.).align(Align::Center)
}

/// Tin hỏng: icon, việc gì, ở đâu, rồi chấm đỏ.
fn pill_broken(mark: &'static str, lead: String, place: String, h: f32) -> Node<Action> {
    row([
        icon(mark, 16.0).color(WHITE),
        ellipsis(lead, 14.5, 600).color(WHITE),
        ellipsis(place, 14.5, 500).color(MUTED),
        Node::new(Kind::Space).size(7.0, 7.0).bg(BAD).radius(3.5),
    ])
    .h(Len::Px(h))
    .pad(14.0, 0.0, 14.0, 0.0)
    .gap(9.0)
}

fn pill_ci(pull: &Pull, h: f32) -> Node<Action> {
    let count = if let Ci::Failed(n) = pull.ci { n.max(1) } else { 1 };
    pill_broken("m-github", tf!("{count} test lỗi", "{count} tests failed" | "{count} test failed" if count == 1), tf!("{}, nhánh {}", "{}, branch {}", pull.repo, pull.branch), h)
}

fn pill_site(site: &Site, h: f32) -> Node<Action> {
    pill_broken("f-server", tf!("{} không trả lời", "{} not responding", site.name), site.host.clone(), h)
}

fn pill_code(cx: &Cx, code: &str, ends: u64, h: f32) -> Node<Action> {
    let bub = row([icon("f-key", 16.0).color(INFO)])
        .size(24.0, 24.0)
        .bg(INFO.alpha(0.26))
        .radius(12.0)
        .center();
    let formatted = format_otp(code);
    let mut style = TextStyle::new(20.0, 700);
    style.spacing = 1.2;
    let otp = Node::new(Kind::Text(formatted, style))
        .grow()
        .justify(Align::Center)
        .color(WHITE);
    let frac = (ends.saturating_sub(cx.app.now) as f32 / CODE_DURATION_MS).clamp(0.0, 1.0);
    let ring = shape(
        Shape::Ring {
            radius: 7.5,
            width: 2.4,
            value: frac,
            color: INFO,
            track: BLACK.alpha(0.0),
        },
        Len::Px(18.0),
        Len::Px(18.0),
    )
    .key(Key::of("pill-code-ring"), Motion::Value);

    row([bub, otp, ring])
        .size(226.0, h)
        .pad(5.0, 0.0, 11.0, 0.0)
        .gap(0.0)
}

fn pill_timer(cx: &Cx, timer: &Timer, h: f32) -> (Node<Action>, f32) {
    let left = timer.ends_at.saturating_sub(cx.app.unix()).max(0) as u32;
    let frac = if timer.total > 0 {
        (left as f32 / timer.total as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (ic, label) = match timer.kind {
        TimerKind::Timer => ("f-timer", t!("Hẹn giờ", "Timer")),
        TimerKind::Focus => ("f-weather-moon", t!("Tập trung", "Focus")),
    };
    let label = cx
        .app
        .focus
        .as_ref()
        .and_then(|s| s.task.as_ref())
        .map_or(label, |task| task.1.as_str());
    let mmss = format!("{}:{:02}", left / 60, left % 60);
    let content = row([
        icon(ic, 16.0).color(WARN),
        ellipsis(label, 14.5, 600).color(WHITE).grow(),
        digits("timer-d", &mmss, 14.5, 600, WARN),
    ])
    .size(288.0, h)
    .pad(14.0, 0.0, if cx.app.waiting { 22.0 } else { 14.0 }, 0.0)
    .gap(9.0);
    (content, frac)
}

pub(super) fn pill_calendar(cx: &Cx, ev: &CalendarPill, show_wait: bool, h: f32) -> Node<Action> {
    let link=pilune_core::widget::days::join_url(cx.app,ev);
    let diff = ev.starts_at.saturating_sub(cx.app.unix());
    let mins = ((diff + 59) / 60).clamp(1, 30);
    let right_pad = if show_wait { 22.0 } else { 14.0 };
    let label = row([
        ellipsis(format!("{},", ev.title), 14.5, 600).color(WHITE).max_w(if link.is_some() { 137. } else if ev.details.is_some() { 227. } else { 250. }),
        text(tf!("{mins} phút nữa", "in {mins} min"), 14.5, 500).color(MUTED),
    ])
    .gap(4.0);
    let mut kids=vec![icon("f-calendar-ltr", 16.0).color(cx.theme().accent_light), label];
    if let Some(key) = ev.details {
        kids.push(super::widget::event_chevron(cx, key, true));
    }
    if let Some(url)=link{
        let join=t!("Tham gia","Join");
        kids.push(action_chip(cx,join).h(Len::Px(28.)).button(join,Action::Url(url.into())));
    }
    row(kids)
        .h(Len::Px(h))
        .pad(14.0, 0.0, right_pad, 0.0)
        .gap(9.0)
}

fn action_chip(cx: &Cx, label: &str) -> Node<Action> {
    row([text(label, 13.0, 650).color(BLACK)])
        .h(Len::Px(24.0))
        .pad(11.0, 0.0, 11.0, 0.0)
        .bg(cx.theme().accent)
        .radius(12.0)
        .center()
}

fn format_otp(code: &str) -> String {
    let trimmed = code.trim();
    if trimmed.chars().all(|c| c.is_ascii_digit() || c.is_ascii_uppercase()) {
        match trimmed.len() {
            6 => return format!("{} {}", &trimmed[..3], &trimmed[3..]),
            8 if trimmed.chars().all(|c| c.is_ascii_digit()) => {
                return format!("{} {}", &trimmed[..4], &trimmed[4..]);
            }
            _ => {}
        }
    }
    trimmed.to_string()
}

/// Vai trái và phải cho mép trên, rồi cho mép dưới. Ảnh 9×9 (lấy mẫu 4× để sắc nét ở mọi DPI), khớp CSS
/// `radial-gradient(circle at 0 100%, transparent 8.6px, #000 9px)`.
fn notch_shoulders() -> &'static [(Pic, Pic); 2] {
    static CACHE: OnceLock<[(Pic, Pic); 2]> = OnceLock::new();
    CACHE.get_or_init(|| [false, true].map(|below| (build_shoulder(false, below, BLACK), build_shoulder(true, below, BLACK))))
}

fn build_shoulder(right: bool, below: bool, color: Color) -> Pic {
    const SCALE: u32 = 4;
    const SZ: u32 = 9 * SCALE;
    let mut px = vec![0u8; (SZ * SZ * 4) as usize];
    let cx = if right { 9.0_f32 } else { 0.0_f32 };
    let cy = if below { 0.0_f32 } else { 9.0_f32 };
    for y in 0..SZ {
        let ly = (y as f32 + 0.5) / SCALE as f32;
        for x in 0..SZ {
            let lx = (x as f32 + 0.5) / SCALE as f32;
            let d = (lx - cx).hypot(ly - cy);
            let a = ((d - 8.6) / 0.4).clamp(0.0, 1.0);
            let i = ((y * SZ + x) * 4) as usize;
            for (channel, value) in [color.b, color.g, color.r, 255].into_iter().enumerate() {
                px[i + channel] = (a * f32::from(value)).round() as u8;
            }
        }
    }
    Pic(Arc::new(Bitmap { w: SZ, h: SZ, px }))
}

// ---- Việc 6: kéo file vào kệ và tai nghe Bluetooth ----

const DROP_PILL_H: f32 = 44.0;
const DROP_PILL_W: f32 = 232.0;

fn pill_drop(cx: &Cx, h: f32) -> Node<Action> {
    row([
        icon("f-arrow-download", 18.0).color(cx.theme().accent_light),
        text(t!("Thả vào kệ", "Drop on shelf"), 15.0, 600).color(WHITE),
    ])
    .size(DROP_PILL_W, h)
    .center()
    .gap(9.0)
}

fn pill_headset(cx: &Cx, h_dev: &Headset, h: f32) -> Node<Action> {
    let ic = match h_dev.kind {
        DeviceKind::Speaker => "f-speaker-2",
        _ => "f-headphones",
    };
    let mut kids = vec![
        icon(ic, 16.0).color(cx.theme().accent_light),
        ellipsis(&h_dev.name, 14.5, 600).color(WHITE),
    ];
    match h_dev.battery {
        Some(pct) => {
            let pct = pct.min(100);
            let bat_col = if pct <= 20 { BAD } else { OK };
            let bat = row([
                icon("f-battery-8", 15.0).color(bat_col),
                text(format!("{pct}%"), 14.0, 600).color(bat_col),
            ])
            .gap(4.0);
            kids.push(bat);
        }
        None => {
            kids.push(text(t!("Đã kết nối", "Connected"), 14.0, 500).color(MUTED));
        }
    }
    row(kids).h(Len::Px(h)).pad(14.0, 0.0, 14.0, 0.0).gap(9.0)
}

// ---- Tải file ----

const KB: f64 = 1_024.0;
const MB: f64 = 1_048_576.0;
const GB: f64 = 1_073_741_824.0;

fn fmt_speed(bps: u64) -> String {
    let b = bps as f64;
    if b >= GB {
        format!("{:.1} GB/s", b / GB).replace('.', pilune_core::lang::decimal())
    } else if b >= MB {
        format!("{:.1} MB/s", b / MB).replace('.', pilune_core::lang::decimal())
    } else if b >= KB {
        format!("{:.0} KB/s", b / KB)
    } else {
        format!("{bps} B/s")
    }
}

/// Cắt giữa tên file theo ký tự Unicode (không cắt giữa byte UTF-8) và giữ nguyên phần đuôi mở rộng.
pub(crate) fn middle_truncate(name: &str, max_chars: usize) -> String {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= max_chars || max_chars < 4 {
        return name.to_string();
    }
    let dot_idx = chars
        .iter()
        .rposition(|&c| c == '.')
        .filter(|&i| i > 0 && chars.len() - i <= 10);

    let (stem, ext) = match dot_idx {
        Some(i) => (&chars[..i], &chars[i..]),
        None => (&chars[..], &[][..]),
    };

    if ext.len() + 2 >= max_chars {
        let keep = max_chars.saturating_sub(ext.len() + 1);
        let mut out = String::new();
        out.extend(&stem[..keep.min(stem.len())]);
        out.push('…');
        out.extend(ext);
        return out;
    }

    let budget = max_chars - ext.len() - 1;
    let tail = if ext.is_empty() { budget / 2 } else { (budget / 3).clamp(1, 5) };
    let head = budget.saturating_sub(tail).max(1);
    let mut out = String::new();
    out.extend(&stem[..head.min(stem.len())]);
    out.push('…');
    if tail > 0 && stem.len() > head {
        let start = stem.len().saturating_sub(tail).max(head);
        out.extend(&stem[start..]);
    }
    out.extend(ext);
    out
}

fn fit_middle_name(cx: &Cx, name: &str, size: f32, weight: u32, max_w: f32, h: f32) -> String {
    let measure = |s: &str| layout(cx.ink, &text::<Action>(s, size, weight), f32::INFINITY, h).rect.w;
    if measure(name) <= max_w {
        return name.to_string();
    }
    let total = name.chars().count();
    let mut lo = 4usize;
    let mut hi = total;
    let mut best = middle_truncate(name, lo);
    while lo <= hi {
        let mid = (lo + hi) / 2;
        let cand = middle_truncate(name, mid);
        if measure(&cand) <= max_w {
            best = cand;
            lo = mid + 1;
        } else {
            if mid == 0 {
                break;
            }
            hi = mid - 1;
        }
    }
    best
}

pub(super) fn pill_download(cx: &Cx, list: &[ActiveDownload], show_wait: bool, max_w: f32, h: f32) -> Node<Action> {
    let right_pad = if show_wait { 24.0 } else { 14.0 };
    if list.len() >= 2 {
        let total_speed: u64 = list.iter().map(|d| d.speed).sum();
        let total_bytes: u64 = list.iter().map(|d| d.bytes).sum();
        let lead = tf!("{} file", "{} files" | "{} file" if list.len() == 1, list.len());
        let stat = if total_speed > 0 { fmt_speed(total_speed) } else if total_bytes > 0 { fmt::bytes(total_bytes) } else { String::new() };
        return row([
            icon("f-arrow-download", 16.0).color(cx.theme().accent_light),
            text(lead, 14.5, 600).color(WHITE),
            text(stat, 14.0, 500).color(MUTED),
        ])
        .h(Len::Px(h))
        .pad(14.0, 0.0, right_pad, 0.0)
        .gap(9.0);
    }

    let Some(dl) = list.first() else {
        return pill_date(cx, h);
    };
    let stat = if dl.speed > 0 {
        format!("{} · {}", fmt::bytes(dl.bytes), fmt_speed(dl.speed))
    } else if dl.bytes == 0 {
        String::new()
    } else {
        fmt::bytes(dl.bytes)
    };
    let stat_w = layout(cx.ink, &text::<Action>(&stat, 14.0, 500), f32::INFINITY, h).rect.w;
    let name_room = (max_w - 14.0 - right_pad - 16.0 - 9.0 - 9.0 - stat_w).max(60.0);
    let shown = fit_middle_name(cx, &dl.name, 14.5, 600, name_room, h);

    let logo = match dl.name.split_once(" · ") {
        Some(("Steam", _)) => Some(icon("i-steam", 16.)),
        Some(("Epic Games", _)) => Some(icon("m-plugin-epicgames", 16.).color(WHITE)),
        _ => None,
    };
    row([
        logo.unwrap_or_else(|| icon("f-arrow-download", 16.0).color(cx.theme().accent_light)),
        text(shown, 14.5, 600).color(WHITE),
        text(stat, 14.0, 500).color(MUTED),
    ])
    .h(Len::Px(h))
    .pad(14.0, 0.0, right_pad, 0.0)
    .gap(9.0)
}

fn pill_download_done(cx: &Cx, done: &DownloadDone, prefix: &str, show_wait: bool, max_w: f32, h: f32) -> Node<Action> {
    let right_pad = if show_wait { 24.0 } else { 14.0 };
    let prefix_w = layout(cx.ink, &text::<Action>(prefix, 14.5, 600), f32::INFINITY, h).rect.w;
    let name_room = (max_w - 14.0 - right_pad - 16.0 - 18.0 - 56.0 - prefix_w).max(0.0);
    let shown = fit_middle_name(cx, &done.name, 14.5, 600, name_room, h);

    row([
        icon("f-checkmark-circle", 16.0).color(OK),
        ellipsis(format!("{prefix}{shown}"), 14.5, 600).color(WHITE),
        row([
            row([icon("f-folder-open", 16.).color(WHITE)]).size(28., 28.).center().radius(8.).hover(WHITE.alpha(0.14))
                .button(t!("Mở thư mục", "Open folder"), Action::RevealDownload).tip(t!("Mở thư mục", "Open folder")),
            row([icon("f-dismiss", 14.).color(MUTED)]).size(28., 28.).center().radius(8.).hover(WHITE.alpha(0.14))
                .button(t!("Đóng", "Dismiss"), Action::DismissDownload).tip(t!("Đóng", "Dismiss")),
        ]),
    ])
    .h(Len::Px(h))
    .pad(14.0, 0.0, right_pad, 0.0)
    .gap(9.0)
}

fn pill_recording(cx: &Cx, show_wait: bool, h: f32) -> Node<Action> {
    use pilune_core::record::{Do, State};
    let side = h.min(28.);
    let press = |image: &'static str, label: &'static str, what| {
        row([icon(image, 14.).color(WHITE)]).size(side, side).center().radius(8.).hover(WHITE.alpha(0.14))
            .button(label, Action::Record(what)).tip(label)
    };
    let dot = |color| Node::new(Kind::Space).size(9., 9.).bg(color).radius(4.5);
    let mut items = match cx.app.record {
        State::Soon { at, .. } => {
            let left = at.saturating_sub(cx.app.now).div_ceil(1_000).max(1);
            vec![dot(BAD), text(t!("Sắp quay", "Recording in"), 14.5, 600).color(WHITE), digits("record-in", &left.to_string(), 14.5, 650, BAD)]
        }
        state => {
            let paused = matches!(state, State::On { paused: Some(_), .. });
            let seconds = state.elapsed(cx.app.now) / 1_000;
            let clock = if seconds < 3_600 { format!("{}:{:02}", seconds / 60, seconds % 60) }
                else { format!("{}:{:02}:{:02}", seconds / 3_600, seconds / 60 % 60, seconds % 60) };
            vec![
                dot(if paused { MUTED } else { BAD }),
                text(if paused { t!("Tạm dừng quay", "Recording paused") } else { t!("Đang quay", "Recording") }, 14.5, 600).color(WHITE),
                digits("record-d", &clock, 14.5, 600, if paused { MUTED } else { WHITE }),
                if paused { press("f-play", t!("Quay tiếp", "Resume recording"), Do::Pause) } else { press("f-pause", t!("Tạm dừng", "Pause"), Do::Pause) },
            ]
        }
    };
    let counting = matches!(cx.app.record, State::Soon { .. });
    items.push(if counting { press("f-dismiss", t!("Thôi", "Cancel"), Do::Stop) } else { press("f-stop", t!("Dừng và lưu", "Stop and save"), Do::Stop) });
    row(items).gap(8.).h(Len::Px(h)).pad(14., 0., if show_wait { 22. } else { 7. }, 0.).align(Align::Center)
}

fn pill_snap_copied(thumb: &Pic, show_wait: bool, h: f32) -> Node<Action> {
    let right_pad = if show_wait { 24.0 } else { 14.0 };
    let side = (h - 8.).min(34.);
    let w = side * (thumb.0.w as f32 / thumb.0.h.max(1) as f32).clamp(0.8, 2.);
    row([
        row([]).size(w, side).fill(Fill::Pic(thumb.clone())).radius(7.).key(Key::of("shot-thumb"), Motion::Slide),
        text(t!("Đã chép ảnh", "Image copied"), 14.5, 600).color(WHITE),
        text(t!("Kéo ảnh PNG", "Drag PNG"), 13.5, 500).color(MUTED),
    ])
    .h(Len::Px(h))
    .pad(8.0, 0.0, right_pad, 0.0)
    .gap(9.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn middle_truncate_keeps_extension_and_handles_vietnamese_utf8() {
        assert_eq!(middle_truncate("setup.exe", 20), "setup.exe");
        let long = middle_truncate("ubuntu-24.04.1-desktop-amd64.iso", 20);
        assert!(long.ends_with(".iso"), "{long}");
        assert!(long.contains('…'), "{long}");
        assert!(long.chars().count() <= 20, "{long}");

        let vn = middle_truncate("Báo-cáo-tổng-kết-dự-án-quý-4-năm-2026.pdf", 22);
        assert!(vn.ends_with(".pdf"), "{vn}");
        assert!(vn.contains('…'), "{vn}");
        assert!(vn.chars().count() <= 22, "{vn}");
    }

    #[test]
    fn format_otp_keeps_uppercase_for_six_char_alphanumeric() {
        assert_eq!(format_otp("7KQ2XM"), "7KQ 2XM");
        assert_eq!(format_otp("482913"), "482 913");
        assert_eq!(format_otp("12345678"), "1234 5678");
    }
}
