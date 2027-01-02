//! Vẽ mặt chung của mọi tiện ích: cụm trên thanh và thẻ. Cỡ chữ và khoảng cách theo mục 4.6 của bản thiết kế.

use pilune_core::{t, tf};
use pilune_core::color::{BAD, BLACK, Color, MUTED, OK, TILE2, WARN, WHITE};
use pilune_core::widget::chat;
use pilune_core::fmt;
use pilune_core::msg::Action;
use pilune_core::widget::downloads::{
    Do as DlDo, Item as DlItem, ItemStatus as DlStatus, Origin as DlOrigin, format_eta, format_speed,
};
use pilune_core::widget::{
    Bit, Block, Button, Cell, Chart, Choice, Day, Do as WidgetDo, End, Face, Field, Glyph, Hero, Line, Mark, Month,
    PluginState, Tile, Tone, Track, WidgetId, find_tile,
};
use pilune_ui::layout;
use pilune_ui::node::{
    Align, Gesture, Key, Kind, Len, Live, Motion, Node, Shape, TextStyle, col, icon, pic, row, shape, space, stack, text,
};

use super::cards::{blank, heading, meter, note, switch, title};
use super::{Cx, digits, ellipsis};

/// Bề rộng phần trong của thẻ.
pub const W: f32 = 350.0;
const GAP: f32 = 8.0;
const HOVER: Color = WHITE.alpha(0.07);
const CHIP: Color = WHITE.alpha(0.12);
const CHIP_HOVER: Color = WHITE.alpha(0.18);

fn tone(cx: &Cx, t: Tone) -> Color {
    match t {
        Tone::Plain => WHITE,
        Tone::Muted => MUTED,
        Tone::Accent => cx.theme().accent,
        Tone::Good => OK,
        Tone::Warn => WARN,
        Tone::Bad => BAD,
    }
}

pub(super) fn glyph(cx: &Cx, g: &Glyph, size: f32) -> Node<Action> {
    match g {
        // Icon đặc một màu mang màu nhấn, để cụm tiện ích không chìm giữa các icon màu.
        Glyph::Icon(name) if name.starts_with("f-") => icon(name, size).color(cx.theme().accent_light),
        Glyph::Icon(name) if name.starts_with("m-") => icon(name, size).color(WHITE),
        Glyph::Icon(name) => icon(name, size),
        Glyph::Pic(p) => pic(p, size, size).color(WHITE).radius(size * 0.22),
        Glyph::Swatch(c) => row([blank(Len::Px(size - 2.0), size - 2.0).bg(*c).radius(size * 0.5)]).size(size, size).center(),
    }
}

// ---- Trên thanh ----

/// Phần trong của cụm. `None` khi không còn tiện ích này, ví dụ plugin vừa bị xoá.
pub(super) fn cluster(cx: &Cx, id: WidgetId) -> Option<Node<Action>> {
    if id == "discord" {
        return Some(super::voice::cluster(cx));
    }
    let face = cx.app.face(id)?;
    let name = cx.app.cluster_name(id).to_string();
    let plugin = cx.app.widgets.plugins.iter().find(|p| p.id == id);
    let mut kids = Vec::with_capacity(face.chip.len() + 1);
    if id == "subscriptions"
        && let Some(mark) = super::billing::next_logo(cx, 18.0)
    {
        kids.push(mark);
    } else if !matches!(face.chip.first(), Some(Bit::Glyph(_) | Bit::New(..))) {
        match (find_tile(id), plugin.and_then(|p| p.icon.as_ref())) {
            (Some(i), _) => kids.push(glyph(cx, &Glyph::Icon(i.icon), 17.0)),
            (_, Some(g)) => kids.push(glyph(cx, g, 17.0)),
            _ => kids.push(glyph(cx, &Glyph::Icon("k-puzzle-piece"), 17.0)),
        }
    }
    if face.chip.is_empty()
        && let Some(p) = plugin
    {
        let dim = |s: &str| text(s, 14.5, 500).color(MUTED);
        match p.state {
            PluginState::NeedsSetup => kids.push(dim(t!("Bấm để thiết lập", "Click to set up"))),
            PluginState::Failed(_) => kids.push(dim(t!("lỗi", "error"))),
            _ => {}
        }
    }
    kids.extend(face.chip.iter().enumerate().map(|(i, b)| bit(cx, id, i, b)));
    let place = pilune_core::widget::place(id);
    let click = if plugin.is_some_and(|p| p.state == PluginState::NeedsSetup) {
        Action::Settings(pilune_core::settings::Do::Plugin(Some(id)))
    } else if id == "touch_keyboard" {
        Action::Widget(WidgetDo::Machine(pilune_core::widget::machine::Do::TouchKeyboard))
    } else {
        Action::Toggle(place)
    };
    if cx.edge.vertical() {
        let mut parts = vec![badge(cx, id, 18.)];
        if id == "music" && let Some(media) = &cx.app.media {
            if let Some(cover) = cx.app.current_cover().or(media.cover.as_ref()) {
                parts[0] = pic(cover, 28., 28.).radius(7.);
            }
            let (symbol, label) = if media.playing { ("f-pause", t!("Tạm dừng", "Pause")) } else { ("f-play", t!("Phát", "Play")) };
            parts.push(row([icon(symbol, 15.)]).size(28., 24.).center().button(label, Action::Media(pilune_core::data::MediaKey::Toggle)));
        } else if face.chip.iter().any(|b| matches!(b, Bit::New(..))) {
            parts[0] = super::with_count(badge(cx, id, 18.), 18., chat::chat_unread_count(cx.app));
        } else if let Some(value) = face.chip.iter().find_map(|bit| match bit {
            Bit::Number(s) | Bit::Text(s, _) if !s.is_empty() => Some(s),
            _ => None,
        }) {
            parts.push(super::ellipsis(value, 11., 550).max_w(cx.thickness() - 6.).color(WHITE));
        }
        return Some(col(parts).align(Align::Center).gap(2.).button(name, click));
    }
    Some(row(kids).gap(7.0).button(name, click))
}

/// Icon của một tiện ích, một ô của pill hay một plugin.
pub(super) fn badge(cx: &Cx, id: &str, size: f32) -> Node<Action> {
    if id == "subscriptions"
        && let Some(mark) = super::billing::next_logo(cx, size)
    {
        return mark;
    }
    if let Some(i) = find_tile(id) {
        return glyph(cx, &Glyph::Icon(i.icon), size);
    }
    match cx.app.widgets.plugins.iter().find(|p| p.id == id).and_then(|p| p.icon.as_ref()) {
        Some(g) => glyph(cx, g, size),
        None => icon("k-puzzle-piece", size),
    }
}

/// Phần số liệu của cụm, không có icon đầu cụm, cho ô trong bảng chính.
pub(super) fn chip_bits(cx: &Cx, id: WidgetId) -> Node<Action> {
    let chip = cx.app.face(id).map(|f| f.chip).unwrap_or_default();
    let skip = usize::from(matches!(chip.first(), Some(Bit::Glyph(_))));
    let mut kids: Vec<_> = chip.iter().enumerate().skip(skip).map(|(i, b)| bit(cx, id, i, b)).collect();
    if kids.is_empty() {
        let plugin = cx.app.widgets.plugins.iter().find(|p| p.id == id);
        let about = match plugin.map(|p| &p.state) {
            Some(PluginState::NeedsSetup) => t!("Bấm để thiết lập", "Click to set up"),
            Some(PluginState::Failed(_)) => t!("Không đọc được", "Unavailable"),
            Some(_) => t!("Đang đọc…", "Loading…"),
            None => find_tile(id).map_or("", |i| i.about),
        };
        kids.push(ellipsis(about, 14.5, 500).color(MUTED).grow());
    }
    row(kids).gap(7.0)
}

fn bit(cx: &Cx, id: WidgetId, i: usize, b: &Bit) -> Node<Action> {
    let theme = cx.theme();
    let key = |what: &str| Key::at(what, format!("{id}/{i}"));
    match b {
        Bit::Glyph(g) => glyph(cx, g, 17.0),
        Bit::New(g, n) => super::with_count_beside(glyph(cx, g, 17.0), 17.0, *n),
        Bit::Text(s, t) => {
            let weight = if *t == Tone::Muted { 500 } else { 600 };
            ellipsis(s, 14.5, weight).color(tone(cx, *t)).max_w(170.0)
        }
        Bit::Number(s) => digits(&format!("chip-{id}-{i}"), s, 14.5, 600, WHITE),
        Bit::Meter(v) => shape(
            Shape::Bar { value: v.clamp(0.0, 1.0), color: theme.accent_light, track: WHITE.alpha(0.2) },
            Len::Px(32.0),
            Len::Px(6.0),
        )
        .key(key("chip-meter"), Motion::Value),
        Bit::Ring(v) => shape(
            Shape::Ring { radius: 7.6, width: 2.4, value: v.clamp(0.0, 1.0), color: theme.accent_light, track: WHITE.alpha(0.18) },
            Len::Px(18.0),
            Len::Px(18.0),
        )
        .key(key("chip-ring"), Motion::Value),
        Bit::Line(points, t) => {
            let color = if *t == Tone::Plain { theme.accent_light } else { tone(cx, *t) };
            shape(Shape::Line { points: points.clone(), width: 1.8, color, area: None }, Len::Px(34.0), Len::Px(14.0))
        }
        Bit::Bars(v) => row(v.iter().map(|v| bar(theme.accent_light, 4.0, 14.0, *v)).collect::<Vec<_>>()).gap(2.0),
        Bit::Dots(list) => {
            row(list.iter().map(|t| blank(Len::Px(7.0), 7.0).bg(tone(cx, *t)).radius(3.5)).collect::<Vec<_>>()).gap(4.0)
        }
    }
}

/// Một cột cao `v` phần của `h`, đứng trên đáy.
fn bar(color: Color, w: f32, h: f32, v: f32) -> Node<Action> {
    let on = (h * v.clamp(0.0, 1.0)).max(2.0);
    col([blank(Len::Px(w), h - on), blank(Len::Px(w), on).bg(color).radius((w * 0.5).min(3.0))]).size(w, h)
}

// ---- Thẻ ----

pub(super) fn card(cx: &Cx, id: WidgetId) -> Vec<Node<Action>> {
    let name = cx.app.cluster_name(id).to_string();
    if id == "subscriptions" { return vec![super::billing::card(cx)]; }
    if id == "messages" {
        return messages_card(cx);
    }
    if id == "discord" {
        return super::voice::card(cx);
    }
    let mut out = vec![title(&name).pad(0.0, 0.0, 0.0, 12.0)];
    if id == pilune_core::widget::sounds::ID {
        out.push(super::sounds::card(cx));
        return out;
    }
    if id == "downloads" {
        out.extend(downloads_card(cx));
        return out;
    }
    let Some(face) = cx.app.face(id) else {
        out.push(note(t!("Tiện ích này không còn nữa", "Widget unavailable")));
        return out;
    };
    let plugin = cx.app.widgets.plugins.iter().find(|p| p.id == id);
    match plugin.map(|p| &p.state) {
        Some(PluginState::NeedsSetup) => {
            out.push(note(t!("Còn thiếu thông tin để chạy.", "Setup incomplete.")));
            let open = Action::Settings(pilune_core::settings::Do::Plugin(Some(id)));
            out.push(gap(12.0));
            out.push(buttons(cx, &[Button::new(t!("Bấm để thiết lập", "Click to set up"), open).main()]));
            return out;
        }
        Some(PluginState::Loading) if face.card.is_empty() => {
            out.push(note(t!("Đang đọc…", "Loading…")));
            return out;
        }
        _ => {}
    }
    out.extend(blocks(cx, id, &face));
    match plugin.map(|p| &p.state) {
        Some(PluginState::Failed(why)) => {
            out.push(gap(if face.card.is_empty() { 0.0 } else { 12.0 }));
            out.push(wrapped(why).color(WARN));
        }
        Some(PluginState::Ok(at)) => {
            out.push(gap(12.0));
            out.push(note(tf!("Đọc lúc {}", "As of {}", fmt::reset_time(&cx.app.clock, &cx.app.config.clock, *at))));
        }
        _ => {}
    }
    out
}

fn gap(h: f32) -> Node<Action> {
    blank(Len::Px(1.0), h)
}

fn messages_card(cx: &Cx) -> Vec<Node<Action>> {
    let name = cx.app.cluster_name("messages").to_string();
    let Some(face) = cx.app.face("messages") else {
        return vec![
            title(&name).pad(0.0, 0.0, 0.0, 12.0),
            note(t!("Tiện ích này không còn nữa", "Widget unavailable")),
        ];
    };
    let empty = !face.card.iter().any(|b| matches!(b, Block::Lines(ls) if !ls.is_empty()));
    let picking = cx.app.notices_picked.is_some();
    let unread = chat::chat_unread_count(cx.app);
    let mut out = vec![messages_card_header(cx, &name, empty, picking, unread)];
    if !empty && picking {
        out.push(messages_pick_toolbar(cx));
    }
    out.extend(blocks(cx, "messages", &face));
    out
}

fn messages_card_header(cx: &Cx, name: &str, empty: bool, picking: bool, unread: usize) -> Node<Action> {
    if empty {
        return title(name).pad(0.0, 0.0, 0.0, 12.0);
    }
    let title_node = title(name);
    let right = if picking {
        let n = cx.app.notices_picked.as_ref().map(|s| s.len()).unwrap_or(0);
        row([
            text(tf!("Đã chọn {n}", "{n} selected"), 13.0, 500).color(MUTED),
            super::small_button(t!("Xong", "Done"), Action::NoticePickEnd),
        ])
        .gap(8.0)
    } else {
        let mut kids = Vec::new();
        if unread > 0 {
            kids.push(super::small_button(t!("Đọc hết", "Read all"), Action::NoticesRead));
        }
        kids.push(super::small_button(t!("Chọn", "Select"), Action::NoticePickStart));
        row(kids).gap(8.0)
    };
    row([title_node.grow(), right])
        .justify(Align::Between)
        .align(Align::Center)
        .w(Len::Px(W))
        .pad(0.0, 0.0, 0.0, 12.0)
}

fn messages_pick_toolbar(cx: &Cx) -> Node<Action> {
    let scope = cx.app.notices_in_pick_scope();
    let picked = cx.app.notices_picked.as_ref().unwrap();
    let all_on = picked.len() == scope.len() && scope.iter().all(|id| picked.contains(id));
    let toggle_all = super::small_button(
        if all_on {
            t!("Bỏ chọn", "Select none")
        } else {
            t!("Chọn tất cả", "Select all")
        },
        Action::NoticePickAll,
    );
    let on = !picked.is_empty();
    let read = super::notice_pick::pick_btn(t!("Đã đọc", "Mark read"), Action::NoticesPickedRead, on);
    let dismiss = super::notice_pick::pick_btn(t!("Xoá", "Delete"), Action::NoticesPickedClose, on);
    row([toggle_all, read, dismiss])
        .gap(8.0)
        .justify(Align::Center)
        .w(Len::Px(W))
        .pad(0.0, 0.0, 0.0, 8.0)
}

fn wrapped(s: &str) -> Node<Action> {
    Node::new(Kind::Text(s.into(), TextStyle { lines: 6, line: 1.35, ..TextStyle::new(13.0, 500) })).color(MUTED).w(Len::Px(W))
}

fn blocks(cx: &Cx, id: WidgetId, face: &Face) -> Vec<Node<Action>> {
    let tab = cx.app.tab(id);
    let motion = if cx.app.back { Motion::PageBack } else { Motion::PageForward };
    // Từ hàng chọn trang con trở xuống trượt cùng nhau khi đổi trang.
    let split = face.card.iter().position(|b| matches!(b, Block::Choices(_))).map_or(0, |i| i + 1);
    let draw = |range: &[Block], from: usize| -> Vec<Node<Action>> {
        let mut out = Vec::new();
        for (i, b) in range.iter().enumerate() {
            let before = if i > 0 { Some(&range[i - 1]) } else { None };
            let top = space_before(before, b);
            if top > 0.0 {
                out.push(gap(top));
            }
            out.push(block(cx, id, from + i, b));
            if matches!(b, Block::Section(_))
                && let Some(Block::Month(m)) = before
                && let Some(d) = m.days.iter().find(|d| d.picked)
                && let Some(dn) = day_number(d)
            {
                out.extend(super::billing::details(cx, dn));
            }
        }
        out
    };
    let mut out = draw(&face.card[..split], 0);
    let rest = draw(&face.card[split..], split);
    if !rest.is_empty() {
        let top = if split > 0 { 12.0 } else { 0.0 };
        out.push(col(rest).pad(0.0, top, 0.0, 0.0).key(Key::at("widget-page", format!("{id}/{tab}")), motion));
    }
    out
}

fn space_before(before: Option<&Block>, b: &Block) -> f32 {
    match (before, b) {
        (None, _) => 0.0,
        // Tên phần đã có lề riêng ở trên và dưới.
        (_, Block::Section(_)) | (Some(Block::Section(_)), _) => 0.0,
        (Some(Block::Tiles(_)), Block::Tiles(_)) => GAP,
        (_, Block::Note(_)) => 10.0,
        _ => 13.0,
    }
}

fn block(cx: &Cx, id: WidgetId, i: usize, b: &Block) -> Node<Action> {
    let at = format!("{id}/{i}");
    match b {
        Block::Hero(h) => hero(cx, &at, h),
        Block::Tiles(t) => tiles(t),
        Block::Section(s) => heading(s.as_str()),
        Block::Lines(l) => {
            let rows = l
                .iter()
                .enumerate()
                .map(|(n, l)| {
                    if id == "messages" {
                        message_line(cx, &format!("{at}/{n}"), l)
                    } else {
                        line(cx, &format!("{at}/{n}"), l)
                    }
                })
                .collect::<Vec<_>>();
            col(rows)
        }
        Block::Chart(c) => chart(cx, c),
        Block::Heat(days) => super::library::heat(cx, days),
        Block::Strip(cells) => strip(cx, cells),
        Block::Month(m) => month(cx, &at, m),
        Block::Clock(h, m) => row([clock(cx, *h, *m, false)]).w(Len::Px(W)).justify(Align::Center),
        Block::Picture(p) => pic(p, W, W * p.0.h as f32 / p.0.w.max(1) as f32).radius(14.0),
        Block::Note(s) => wrapped(s),
        Block::Buttons(b) => buttons(cx, b),
        Block::Choices(c) => choices(cx, &at, c),
        Block::Field(f) => field(cx, &at, f),
    }
}

fn hero(cx: &Cx, at: &str, h: &Hero) -> Node<Action> {
    let theme = cx.theme();
    let ring = |v: f32, inside: Node<Action>, size: f32| {
        let r = shape(
            Shape::Ring { radius: size * 0.5 - 3.5, width: 6.0, value: v.clamp(0.0, 1.0), color: theme.accent, track: WHITE.alpha(0.12) },
            Len::Px(size),
            Len::Px(size),
        )
        .key(Key::at("hero-ring", at), Motion::Value);
        stack([r, row([inside]).size(size, size).center()]).size(size, size)
    };
    let mark = match &h.mark {
        Mark::None => None,
        Mark::Glyph(g) => Some(row([glyph(cx, g, 40.0)])),
        Mark::Ring(v, s) => Some(ring(*v, text(s, 16.0, 600), 62.0)),
        Mark::Bars(n) => {
            let bars = (1..=4u8).map(|i| {
                let c = if i <= *n { theme.accent } else { WHITE.alpha(0.18) };
                bar(c, 7.0, 34.0, f32::from(i) * 0.25)
            });
            Some(row(bars.collect::<Vec<_>>()).gap(4.0))
        }
        Mark::Arc(v) => Some(arc(cx, *v)),
    };
    let mut value = vec![ellipsis(&h.value, 27.0, 600)];
    if !h.unit.is_empty() {
        value.push(text(&h.unit, 16.0, 600).color(MUTED).pad(0.0, 8.0, 0.0, 0.0));
    }
    let mut lines = vec![row(value).gap(4.0)];
    if !h.note.is_empty() {
        lines.push(ellipsis(&h.note, 13.0, 500).color(MUTED));
    }
    let words = col(lines).grow();
    match mark {
        Some(m) => row([m, words]).gap(14.0).w(Len::Px(W)),
        None => row([words]).w(Len::Px(W)),
    }
}

/// Nửa vòng cung bằng các chấm, chấm sáng là chỗ hiện tại.
pub(super) fn arc(cx: &Cx, v: f32) -> Node<Action> {
    sun_arc(cx,v,44.,44.)
}

pub(super) fn sun_arc(cx:&Cx,v:f32,rx:f32,ry:f32)->Node<Action>{
    let count = if rx>100. {41} else {23};
    let accent = cx.theme().accent;
    let at = |t: f32| {
        let a = std::f32::consts::PI * (1.0 - t);
        (rx + 6.0 + rx * a.cos(), ry + 6.0 - ry * a.sin())
    };
    let dot = |t: f32, size: f32, c: Color| {
        let (x, y) = at(t);
        row([blank(Len::Px(size), size).bg(c).radius(size * 0.5)]).pad(x - size * 0.5, y - size * 0.5, 0.0, 0.0)
    };
    let mut dots: Vec<Node<Action>> = (0..count)
        .map(|i| {
            let t = i as f32 / (count - 1) as f32;
            dot(t, 3.0, if t <= v { accent } else { WHITE.alpha(0.2) })
        })
        .collect();
    if (0.0..=1.0).contains(&v) {
        dots.push(dot(v, 12.0, accent));
    }
    stack(dots).size(2.0 * rx + 12.0, ry + 12.0)
}

fn tiles(list: &[Tile]) -> Node<Action> {
    let per_row = if list.len() == 2 || list.len() == 4 { 2 } else { 3 };
    let rows = list.chunks(per_row).map(|chunk| {
        let mut cells: Vec<Node<Action>> = chunk
            .iter()
            .map(|t| {
                let mut kids = vec![ellipsis(&t.value, 16.0, 600), ellipsis(&t.label, 13.0, 500).color(MUTED)];
                if !t.note.is_empty() {
                    kids.push(ellipsis(&t.note, 12.0, 500).color(WHITE.alpha(0.55)));
                }
                col(kids).pad(12.0, 9.0, 12.0, 9.0).bg(TILE2).radius(13.0).grow()
            })
            .collect();
        // Hàng cuối thiếu ô thì các ô vẫn rộng bằng hàng trên.
        cells.extend((chunk.len()..per_row).map(|_| space()));
        row(cells).gap(GAP).align(Align::Stretch)
    });
    col(rows.collect::<Vec<_>>()).gap(GAP).w(Len::Px(W))
}

fn notice_id_from_action(a: &Action) -> Option<u32> {
    match a {
        Action::NoticeClick(id) | Action::NoticePick(id) | Action::NoticeHold(id) => Some(*id),
        _ => None,
    }
}

fn message_line(cx: &Cx, at: &str, l: &Line) -> Node<Action> {
    let Some(id) = l.action.as_ref().and_then(notice_id_from_action) else {
        return line(cx, at, l);
    };
    let tall = !l.sub.is_empty();
    let h = if tall { 46.0 } else { 38.0 };
    let picking = cx.app.notices_picked.is_some();
    if picking {
        let picked = cx.app.notices_picked.as_ref().is_some_and(|s| s.contains(&id));
        let mut plain = l.clone();
        plain.action = None;
        let inner = line(cx, at, &plain).grow();
        let check = super::notice_pick::pick_check(cx, picked);
        let name = if picked {
            tf!("Đã chọn: {}", "Selected: {}", l.title)
        } else {
            tf!("Chưa chọn: {}", "Not selected: {}", l.title)
        };
        let mut row_node = row([check, inner])
            .gap(10.0)
            .h(Len::Px(h))
            .w(Len::Px(W))
            .radius(10.0)
            .hover(HOVER)
            .key(Key::at("notice", id), Motion::Slide)
            .button(name, Action::NoticePick(id));
        if !cx.app.reduced_motion {
            row_node = row_node.wiggle(u64::from(id));
        }
        return row_node;
    }
    line(cx, at, l)
        .h(Len::Px(h))
        .key(Key::at("notice", id), Motion::Slide)
        .on_hold(Action::NoticeHold(id))
}

pub(super) fn event_chevron(cx: &Cx, key: u64, reminder: bool) -> Node<Action> {
    let open = cx.app.widgets.time.expanded_event == Some((key, reminder));
    let up = open ^ (reminder && cx.below());
    icon(if up { "f-chevron-up" } else { "f-chevron-down" }, 14.).color(MUTED)
}

pub(super) fn event_body(cx: &Cx, ev: &pilune_core::widget::ics::CalendarEvent, w: f32) -> Node<Action> {
    let wrap = |s: &str, weight| {
        Node::new(Kind::Text(s.into(), TextStyle { lines: 0, line: 1.35, ..TextStyle::new(13.5, weight) }))
            .w(Len::Px(w - 24.))
    };
    let date = |day| {
        let (y, m, d) = pilune_core::widget::time::date_of(day);
        fmt::month_day_year(y, m, d)
    };
    let mut when = date(ev.start_day);
    if ev.all_day {
        if ev.end_day > ev.start_day + 1 {
            when.push_str(&format!(" – {}", date(ev.end_day - 1)));
        }
        when.push_str(&format!(" · {}", t!("Cả ngày", "All day")));
    } else {
        let clock = &cx.app.config.clock;
        when.push_str(&format!(" · {}", clock.hm(ev.start_hm.0, ev.start_hm.1)));
        if ev.end_unix > ev.start_unix {
            if ev.end_day != ev.start_day {
                when.push_str(&format!(" – {} · ", date(ev.end_day)));
            } else {
                when.push('–');
            }
            when.push_str(&clock.hm(ev.end_hm.0, ev.end_hm.1));
        }
    }
    let mut rows = vec![wrap(&ev.title, 650), wrap(&when, 550).color(cx.theme().accent_light)];
    let place = [ev.location.as_str(), ev.source.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    if !place.is_empty() {
        rows.push(wrap(&place, 500).color(MUTED));
    }
    if !ev.description.is_empty() && *ev.description != ev.location {
        rows.push(wrap(&ev.description, 500));
    }
    if let Some(link) = &ev.meeting && !ev.description.contains(link) && !ev.location.contains(link) {
        rows.push(wrap(link, 500).color(MUTED));
    }
    col(rows).gap(5.).pad(12., 10., 12., 10.).w(Len::Px(w)).radius(11.).bg(WHITE.alpha(0.06))
}

fn line(cx: &Cx, at: &str, l: &Line) -> Node<Action> {
    let accent = cx.theme().accent;
    let mut kids = Vec::with_capacity(6);
    if let End::Check(on, action) = &l.end {
        let dot = if *on {
            row([icon("f-checkmark", 12.0).color(BLACK)]).size(20.0, 20.0).center().bg(accent).radius(10.0)
        } else {
            stack([shape(
                Shape::Ring { radius: 9.0, width: 1.6, value: 0.0, color: accent, track: WHITE.alpha(0.4) },
                Len::Px(20.0),
                Len::Px(20.0),
            )])
        };
        kids.push(row([dot]).size(28.0, 28.0).center().button(tf!("Xong {}", "Complete {}", l.title), action.clone()));
    }
    if let Some(Action::EventDetails { key, .. }) = &l.action {
        kids.push(event_chevron(cx, *key, false));
    }
    if let Some(g) = &l.mark {
        kids.push(glyph(cx, g, 19.0));
    }
    let title = ellipsis(&l.title, 14.0, if l.sub.is_empty() { 500 } else { 600 });
    kids.push(if l.sub.is_empty() { title.grow() } else { col([title, ellipsis(&l.sub, 13.0, 500).color(MUTED)]).grow() });
    if !l.spark.is_empty() {
        let color = if l.tone == Tone::Plain { accent } else { tone(cx, l.tone) };
        kids.push(shape(Shape::Line { points: l.spark.clone(), width: 1.8, color, area: None }, Len::Px(56.0), Len::Px(18.0)));
    }
    let value = |s: &str| {
        let weight = if matches!(l.tone, Tone::Muted) { 500 } else { 600 };
        ellipsis(s, 14.0, weight).color(tone(cx, l.tone)).max_w(210.0)
    };
    match l.track {
        // Thấp bên trái, cao bên phải, khoảng ở giữa.
        Track::Span(a, b) => {
            let (low, high) = l.value.split_once('/').unwrap_or((l.value.as_str(), ""));
            let (a, b) = (a.clamp(0.0, 1.0), b.clamp(0.0, 1.0));
            const FULL: f32 = 112.0;
            let on = ((b - a) * FULL).max(6.0);
            let x = (a * FULL).min(FULL - on);
            let bar = stack([
                blank(Len::Px(FULL), 6.0).bg(WHITE.alpha(0.12)).radius(3.0),
                row([blank(Len::Px(on), 6.0).bg(accent).radius(3.0)]).pad(x, 0.0, 0.0, 0.0),
            ])
            .size(FULL, 6.0);
            kids.push(value(low.trim()).color(MUTED).w(Len::Px(30.0)).justify(Align::End));
            kids.push(bar);
            kids.push(value(high.trim()).w(Len::Px(30.0)).justify(Align::End));
        }
        _ if !l.value.is_empty() => kids.push(match &l.badge {
            Some(g) => row([glyph(cx, g, 14.0).color(tone(cx, l.tone)), value(&l.value)]).gap(4.0),
            None => value(&l.value),
        }),
        _ => {}
    }
    if let Track::Side(v) = l.track {
        kids.push(meter(cx, v.clamp(0.0, 1.0), Key::at("line-side", at), Len::Px(56.0)));
    }
    match &l.end {
        End::Switch(on, action) => {
            let name = l.title.as_str();
            kids.push(row([switch(cx, &format!("{at}/{name}"), *on)]).center().size(42.0, 28.0).button(name, action.clone()).control(pilune_ui::node::Control::Toggle(*on)));
        }
        End::Remove(action) => kids.push(
            row([icon("f-dismiss", 12.0).color(MUTED)])
                .size(28.0, 28.0)
                .radius(9.0)
                .hover(CHIP)
                .center()
                .button(tf!("Bỏ {}", "Remove {}", l.title), action.clone()),
        ),
        End::Button(label,action) => kids.push(row([text(*label,12.,550)]).h(Len::Px(28.)).pad(8.,5.,8.,5.).radius(8.).bg(CHIP).button(*label,action.clone())),
        End::None | End::Check(..) => {}
    }
    let tall = !l.sub.is_empty();
    let mut body = row(kids).gap(10.0).h(Len::Px(if tall { 46.0 } else { 30.0 })).w(Len::Px(W));
    if l.dim {
        body = body.opacity(0.5);
    }
    if let Some(a) = &l.action {
        body = body.radius(10.0).hover(HOVER).button(&l.title, a.clone());
        if let Action::Snap(pilune_core::snap::Do::Reopen(path)) = a {
            body = body.drag_file(path);
        }
    }
    if let Some(Action::EventDetails { key, .. }) = &l.action
        && cx.app.widgets.time.expanded_event == Some((*key, false))
        && let Some(ev) = cx.app.calendar_detail(*key)
    {
        return col([body, event_body(cx, ev, W)]).gap(4.).pad(0., 0., 0., 6.);
    }
    match l.track {
        Track::Under(v) => {
            col([body, meter(cx, v.clamp(0.0, 1.0), Key::at("line-under", at), Len::Fill(1.0))]).pad(0.0, 0.0, 0.0, 6.0).w(Len::Px(W))
        }
        _ => body,
    }
}

fn chart(cx: &Cx, c: &Chart) -> Node<Action> {
    const H: f32 = 76.0;
    let accent = cx.theme().accent;
    let back = blank(Len::Px(W), H).bg(WHITE.alpha(0.04)).radius(12.0);
    let plot = if c.bars {
        let n = c.points.len().max(1) as f32;
        let inside = W - 20.0;
        let gap = if n > 14.0 { 3.0 } else { 6.0 };
        let w = ((inside - gap * (n - 1.0)) / n).max(2.0);
        let cols: Vec<Node<Action>> = c
            .points
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let color = match c.picked {
                    Some(p) if p != i => accent.alpha(0.32),
                    _ => accent,
                };
                let mut col_node = bar(color, w, H - 16.0, *v);
                if let Some(action) = c.actions.as_ref().and_then(|list| list.get(i)) {
                    let label = c.labels.get(i).cloned().unwrap_or_else(|| tf!("Cột {}", "Column {}", i + 1));
                    col_node = col_node.radius(6.0).hover(HOVER).button(label, action.clone()).on(Gesture::Enter, action.clone());
                }
                col_node
            })
            .collect();
        row(cols).gap(gap).pad(10.0, 8.0, 10.0, 8.0)
    } else {
        shape(
            Shape::Line { points: c.points.clone(), width: 2.0, color: accent, area: Some(accent.alpha(0.2)) },
            Len::Px(W),
            Len::Px(H),
        )
        .radius(12.0)
    };
    let mut out = vec![stack([back, plot]).size(W, H)];
    if !c.labels.is_empty() {
        // Mỗi cột một nhãn thì nhãn nằm giữa cột. Ít hơn thì rải từ mép này sang mép kia.
        let each = c.labels.len() == c.points.len();
        let mut cells = vec![];
        for (i, s) in c.labels.iter().enumerate() {
            let picked = each && c.picked == Some(i);
            let label = text(s, 12.0, if picked { 600 } else { 500 }).color(if picked { WHITE } else { MUTED });
            if each {
                cells.push(row([label]).justify(Align::Center).grow());
            } else {
                cells.extend((i > 0).then(space));
                cells.push(label);
            }
        }
        out.push(row(cells).pad(if c.bars { 10.0 } else { 0.0 }, 5.0, if c.bars { 10.0 } else { 0.0 }, 0.0));
    }
    col(out).w(Len::Px(W))
}

fn strip(cx: &Cx, cells: &[Cell]) -> Node<Action> {
    let accent = cx.theme().accent;
    let all = cells.iter().map(|c| {
        let mut kids = vec![text(&c.top, 12.0, if c.on { 600 } else { 500 }).color(if c.on { WHITE } else { MUTED })];
        if let Some(g) = &c.mark {
            kids.push(glyph(cx, g, 22.0));
        }
        if !c.bottom.is_empty() {
            let bottom = text(&c.bottom, 14.0, 600);
            // Ngày đang chọn nằm trong vòng tròn, như lịch tuần.
            kids.push(if c.on && c.mark.is_none() {
                row([bottom.color(BLACK)]).size(30.0, 30.0).center().bg(accent).radius(15.0)
            } else {
                row([bottom]).h(Len::Px(if c.mark.is_none() { 30.0 } else { 18.0 })).center()
            });
        }
        col(kids).align(Align::Center).gap(5.0).grow()
    });
    row(all.collect::<Vec<_>>()).align(Align::Start).w(Len::Px(W))
}

fn day_number(d: &Day) -> Option<i64> {
    use pilune_core::widget::time;
    match d.action {
        Action::Widget(WidgetDo::Time(time::Do::PickDay(y, m, d))) => Some(time::day_number(y, m, d)),
        _ => None,
    }
}

fn month(cx: &Cx, at: &str, m: &Month) -> Node<Action> {
    let names = cx.app.config.calendar.week_start.names();
    let accent = cx.theme().accent;
    let arrow = |name: &'static str, label: &str, a: &Action| {
        row([icon(name, 14.0)]).size(28.0, 28.0).center().radius(14.0).hover(CHIP).button(label, a.clone())
    };
    let head = row([
        text(&m.title, 16.0, 600).grow(),
        arrow("f-chevron-left", t!("Tháng trước", "Previous month"), &m.back),
        arrow("f-chevron-right", t!("Tháng sau", "Next month"), &m.next),
    ])
    .w(Len::Px(W));
    let names = row(names.map(|n| row([text(n, 12.0, 500)]).justify(Align::Center).grow())).color(MUTED).pad(0.0, 8.0, 0.0, 4.0);
    let cell = |d: &Day, height: f32| {
        let (fg, sub) = match (d.today, d.dim) {
            (true, _) => (BLACK, BLACK.alpha(0.7)),
            (_, true) => (WHITE.alpha(0.35), WHITE.alpha(0.25)),
            _ => (WHITE, WHITE.alpha(0.55)),
        };
        let mut kids = vec![text(d.day.to_string(), 14.0, if d.today { 600 } else { 500 }).color(fg)];
        if !d.sub.is_empty() {
            kids.push(text(&d.sub, 10.0, 500).color(sub));
        }
        if let Some(marks) = day_number(d).and_then(|day| super::billing::marks(cx, day, fg)) {
            kids.push(marks);
        }
        let mut n = col(kids).align(Align::Center).justify(Align::Center).size(42.0, height).radius(12.0);
        if d.today {
            n = n.bg(accent);
        } else if d.picked {
            n = n.bg(CHIP);
        }
        let dot = d.dot.then(|| {
            let c = if d.today { BLACK } else { accent };
            row([blank(Len::Px(4.0), 4.0).bg(c).radius(2.0)]).pad(33.0, 5.0, 0.0, 0.0)
        });
        let n = stack([n].into_iter().chain(dot).collect::<Vec<_>>()).size(42.0, height).radius(12.0);
        row([n.hover(HOVER).button(d.day.to_string(), d.action.clone())]).justify(Align::Center).grow()
    };
    let weeks = m.days.chunks(7).map(|w| {
        let plans = pilune_core::widget::billing::plans(cx.app);
        let marks = !plans.is_empty() && w.iter().filter_map(day_number).any(|dn| plans.iter().any(|p| p.on(dn)));
        let h = if marks && !w[0].sub.is_empty() { 50.0 } else { 38.0 };
        row(w.iter().map(|d| cell(d, h)).collect::<Vec<_>>())
    });
    let motion = if cx.app.back { Motion::PageBack } else { Motion::PageForward };
    let grid = col(weeks.collect::<Vec<_>>()).gap(2.0).key(Key::at("month", format!("{at}/{}", m.title)), motion);
    col([head, names, grid]).w(Len::Px(W))
}

/// `glass`: light hands on a clear dial, instead of dark ones on a white dial.
pub(super) fn clock(cx: &Cx, h: u8, m: u8, glass: bool) -> Node<Action> {
    const SIZE: f32 = 150.0;
    let mid = SIZE * 0.5;
    let at = |turn: f32, r: f32| {
        let a = turn * std::f32::consts::TAU;
        (mid + r * a.sin(), mid - r * a.cos())
    };
    let dot = |(x, y): (f32, f32), size: f32, c: Color| {
        row([blank(Len::Px(size), size).bg(c).radius(size * 0.5)]).pad(x - size * 0.5, y - size * 0.5, 0.0, 0.0)
    };
    let mut kids = vec![blank(Len::Px(SIZE), SIZE).bg(WHITE.alpha(if glass { 0.10 } else { 0.94 })).radius(mid)];
    let dark = if glass { WHITE } else { Color::rgb(0x1a1a1a) };
    kids.extend((0..12).map(|i| {
        let big = i % 3 == 0;
        dot(at(i as f32 / 12.0, mid - 12.0), if big { 7.0 } else { 4.0 }, if big { dark } else { dark.alpha(0.35) })
    }));
    // Kim là một hàng chấm sát nhau: bộ vẽ không có nét nghiêng.
    let hand = |turn: f32, long: f32, size: f32, c: Color| {
        let n = (long / 1.5) as usize;
        (0..=n).map(move |i| (turn, long * i as f32 / n as f32, size, c)).collect::<Vec<_>>()
    };
    let minute = f32::from(m) / 60.0;
    let parts = hand((f32::from(h % 12) + minute) / 12.0, 36.0, 7.0, dark)
        .into_iter()
        .chain(hand(minute, 56.0, 5.0, dark));
    kids.extend(parts.map(|(turn, r, size, c)| dot(at(turn, r), size, c)));
    kids.push(dot((mid, mid), 10.0, cx.theme().accent));
    stack(kids).size(SIZE, SIZE)
}

/// Các mục nối nhau, hết chỗ thì xuống hàng.
fn wrap(cx: &Cx, items: Vec<Node<Action>>, gap: f32) -> Node<Action> {
    let mut rows: Vec<Vec<Node<Action>>> = vec![vec![]];
    let mut used = 0.0;
    for n in items {
        let w = layout(cx.ink, &n, W, 100.0).rect.w;
        if used > 0.0 && used + gap + w > W + 0.01 {
            rows.push(vec![]);
            used = 0.0;
        }
        used += if used > 0.0 { gap + w } else { w };
        rows.last_mut().unwrap().push(n);
    }
    col(rows.into_iter().map(|r| row(r).gap(gap)).collect::<Vec<_>>()).gap(gap).w(Len::Px(W))
}

fn buttons(cx: &Cx, list: &[Button]) -> Node<Action> {
    let all = list.iter().map(|b| {
        let (bg, fg, hover) = if b.main { (cx.theme().accent, BLACK, WHITE.alpha(0.15)) } else { (CHIP, WHITE, CHIP_HOVER) };
        row([text(&b.label, 14.0, 600).color(fg)])
            .h(Len::Px(34.0))
            .pad(14.0, 0.0, 14.0, 0.0)
            .center()
            .bg(bg)
            .hover(hover)
            .radius(11.0)
            .button(&b.label, b.action.clone())
    });
    wrap(cx, all.collect(), GAP)
}

pub(super) fn choices(cx: &Cx, at: &str, list: &[Choice]) -> Node<Action> {
    let all = list.iter().map(|c| {
        let n = row([text(&c.label, 13.0, 600).color(if c.on { WHITE } else { MUTED })])
            .h(Len::Px(28.0))
            .pad(12.0, 0.0, 12.0, 0.0)
            .center()
            .radius(14.0)
            .hover(HOVER)
            .key(Key::at("choice", format!("{at}/{}", c.label)), Motion::Stretch);
        let n = if c.on { n.bg(WHITE.alpha(0.16)) } else { n };
        n.button(&c.label, c.action.clone())
    });
    wrap(cx, all.collect(), 4.0)
}

fn field(_cx: &Cx, at: &str, f: &Field) -> Node<Action> {
    input(at, &f.hint, W, f.make)
}

/// Ô gõ một dòng, dùng chung cho thẻ và cửa sổ Cài đặt.
pub(super) fn input(at: &str, hint: &str, w: f32, make: fn(String) -> Action) -> Node<Action> {
    let field = Node::new(Kind::Input { hint: hint.into(), style: TextStyle::new(14.0, 500), make, live: None, secret: false })
        .color(MUTED)
        .grow()
        .key(Key::at("field", at), Motion::Slide);
    row([field]).h(Len::Px(36.0)).w(Len::Px(w)).pad(12.0, 0.0, 12.0, 0.0).bg(WHITE.alpha(0.07)).radius(11.0)
}

pub(super) fn has(cx: &Cx, id: WidgetId) -> bool {
    if id == "habits" {
        return cx.app.saved.widgets.habits.visible(pilune_core::widget::habits::today(cx.app));
    }
    if id == "discord" {
        return cx.app.config.discord.enabled
            && !cx.app.voice_floating()
            && (!cx.app.voice_people().is_empty()
                || cx.app.sorting.as_ref().is_some_and(|s| s.id == "discord"));
    }
    if id == "downloads" {
        return cx.app.widgets.downloads.show_on_bar();
    }
    if id == "file_sort" {
        return cx.app.sort.pending_total() > 0;
    }
    find_tile(id).is_some() || cx.app.widgets.plugins.iter().any(|p| p.id == id)
}

// ---- Thẻ Tải xuống ----

fn dl_submit(s: String) -> Action {
    Action::Widget(WidgetDo::Downloads(DlDo::Submit(s)))
}

fn dl_type(s: String) -> Action {
    Action::Widget(WidgetDo::Downloads(DlDo::Type(s)))
}

fn downloads_card(cx: &Cx) -> Vec<Node<Action>> {
    let st = &cx.app.widgets.downloads;
    let accent = cx.theme().accent;

    let input_node = Node::new(Kind::Input {
        hint: t!("Dán liên kết http, https, magnet…", "Paste http, https or magnet link…").into(),
        style: TextStyle::new(13.5, 500),
        make: dl_submit,
        live: Some(Live {
            value: st.draft.clone(),
            turn: st.draft_turn,
            typed: dl_type,
            nav: |_| None,
        }),
        secret: false,
    })
    .color(WHITE)
    .grow()
    .key(Key::of("dl-link-input"), Motion::Slide);
    let input_box = row([input_node])
        .h(Len::Px(36.0))
        .grow()
        .pad(11.0, 0.0, 11.0, 0.0)
        .bg(WHITE.alpha(0.07))
        .radius(11.0);

    let has_draft = !st.draft.trim().is_empty();
    let (btn_bg, btn_fg, btn_hover) = if has_draft {
        (accent, BLACK, WHITE.alpha(0.15))
    } else {
        (CHIP, WHITE, CHIP_HOVER)
    };
    let start_btn = row([text(t!("Tải", "Get"), 13.5, 600).color(btn_fg)])
        .size(54.0, 36.0)
        .center()
        .bg(btn_bg)
        .hover(btn_hover)
        .radius(11.0)
        .button(t!("Bắt đầu tải", "Download"), Action::Widget(WidgetDo::Downloads(DlDo::StartDraft)));

    let mut out = vec![row([input_box, start_btn]).gap(GAP).w(Len::Px(W))];

    if let Some(msg) = &st.notice {
        out.push(gap(10.0));
        out.push(wrapped(msg).color(WARN));
    }

    if st.items.is_empty() {
        out.push(gap(12.0));
        out.push(wrapped(t!("Chưa có lượt tải nào. Dán liên kết rồi nhấn Enter để tải.", "No downloads. Paste a link and press Enter to start.")));
        if st.hyper_running {
            out.push(gap(6.0));
            out.push(note(t!("Đã nối với hyperdownload.", "Connected to hyperdownload.")));
        }
        return out;
    }

    let rows: Vec<Node<Action>> = st.items.iter().map(|item| download_row(cx, item)).collect();
    out.push(gap(12.0));
    let list = col(rows)
        .gap(GAP)
        .w(Len::Px(W))
        .max_h(380.0)
        .scroll()
        .key(Key::of("dl-list"), Motion::Slide);
    out.push(list);
    out
}

fn dl_icon_btn(ic: &'static str, tip: &str, action: Action) -> Node<Action> {
    row([icon(ic, 13.0).color(WHITE.alpha(0.85))])
        .size(28.0, 28.0)
        .radius(8.0)
        .hover(CHIP)
        .center()
        .button(tip, action)
        .tip(tip)
}

fn download_row(cx: &Cx, item: &DlItem) -> Node<Action> {
    let accent = cx.theme().accent;
    let id = item.id.clone();

    let mut top = vec![ellipsis(&item.name, 14.0, 600).color(WHITE).grow()];
    if item.origin == DlOrigin::HyperDownload {
        top.push(
            row([text("hyperdownload", 10.5, 600).color(MUTED)])
                .h(Len::Px(19.0))
                .pad(6.0, 0.0, 6.0, 0.0)
                .center()
                .bg(WHITE.alpha(0.10))
                .radius(6.0),
        );
    }

    match &item.status {
        DlStatus::Starting | DlStatus::Running => {
            top.push(dl_icon_btn("f-pause", t!("Tạm dừng", "Pause"), Action::Widget(WidgetDo::Downloads(DlDo::Pause(id.clone())))));
            top.push(dl_icon_btn("f-dismiss", t!("Thôi", "Cancel"), Action::Widget(WidgetDo::Downloads(DlDo::Cancel(id)))));
        }
        DlStatus::Paused | DlStatus::Failed(_) => {
            top.push(dl_icon_btn("f-play", t!("Tiếp tục", "Resume"), Action::Widget(WidgetDo::Downloads(DlDo::Resume(id.clone())))));
            top.push(dl_icon_btn("f-dismiss", t!("Thôi", "Cancel"), Action::Widget(WidgetDo::Downloads(DlDo::Cancel(id)))));
        }
        DlStatus::Done => {
            if item.can_open() {
                top.push(dl_icon_btn("f-open", t!("Mở", "Open"), Action::Widget(WidgetDo::Downloads(DlDo::Open(id.clone())))));
            }
            top.push(dl_icon_btn(
                "f-folder-open",
                t!("Mở thư mục", "Open folder"),
                Action::Widget(WidgetDo::Downloads(DlDo::OpenFolder(id.clone()))),
            ));
            top.push(dl_icon_btn("f-dismiss", t!("Thôi", "Cancel"), Action::Widget(WidgetDo::Downloads(DlDo::Cancel(id)))));
        }
    }

    let (bar_val, bar_col) = match &item.status {
        DlStatus::Done => (1.0, OK),
        DlStatus::Paused => (item.progress().unwrap_or(0.0), WARN),
        DlStatus::Failed(_) => (item.progress().unwrap_or(0.0), BAD),
        DlStatus::Starting | DlStatus::Running => (item.progress().unwrap_or(0.0), accent),
    };

    let bar = shape(
        Shape::Bar { value: bar_val, color: bar_col, track: WHITE.alpha(0.12) },
        Len::Fill(1.0),
        Len::Px(5.0),
    )
    .key(Key::at("dl-bar", &item.id), Motion::Value);

    let (detail, detail_col) = match &item.status {
        DlStatus::Starting => (t!("Đang kết nối…", "Connecting…").into(), MUTED),
        DlStatus::Running => {
            let mut parts = Vec::new();
            if let Some(pct) = item.percent() {
                parts.push(format!("{pct}%"));
            }
            match item.total {
                Some(t) if t > 0 => parts.push(format!("{} / {}", fmt::bytes(item.done), fmt::bytes(t))),
                _ => parts.push(fmt::bytes(item.done)),
            }
            if item.speed > 0 {
                parts.push(format_speed(item.speed));
            }
            if let Some(eta) = item.eta_secs.filter(|&s| s > 0) {
                parts.push(format_eta(eta));
            }
            (parts.join(" · "), MUTED)
        }
        DlStatus::Paused => {
            let mut parts = vec![t!("Tạm dừng", "Paused").into()];
            if let Some(pct) = item.percent() {
                parts.push(format!("{pct}%"));
            }
            match item.total {
                Some(t) if t > 0 => parts.push(format!("{} / {}", fmt::bytes(item.done), fmt::bytes(t))),
                _ => parts.push(fmt::bytes(item.done)),
            }
            (parts.join(" · "), WARN)
        }
        DlStatus::Done => {
            let lead = if item.seeding { t!("Đang chia sẻ", "Seeding") } else { t!("Đã xong", "Done") };
            let size = item.total.unwrap_or(item.done);
            (format!("{lead} · {}", fmt::bytes(size)), OK)
        }
        DlStatus::Failed(err) => (tf!("Lỗi · {err}", "Error · {err}"), BAD),
    };

    col([
        row(top).gap(4.0).align(Align::Center),
        bar,
        ellipsis(detail, 12.5, 500).color(detail_col),
    ])
    .gap(6.0)
    .pad(11.0, 9.0, 11.0, 9.0)
    .bg(TILE2)
    .radius(13.0)
    .w(Len::Px(W))
    .key(Key::at("dl-item", &item.id), Motion::Slide)
}

#[test]
fn touch_keyboard_is_a_direct_bar_button() {
    use pilune_core::config::Edge;
    let ink = pilune_ui::Ink::new().unwrap();
    let mut app = pilune_core::app::App::new(Default::default(), Default::default());
    for edge in [Edge::Left, Edge::Right, Edge::Top, Edge::Bottom] {
        app.config.bar.position = edge;
        let button = cluster(&Cx::new(&app, 0, &ink), "touch_keyboard").unwrap();
        assert!(button.on.iter().any(|(gesture, action)| *gesture == Gesture::Click
            && *action == Action::Widget(WidgetDo::Machine(pilune_core::widget::machine::Do::TouchKeyboard))));
    }
}
