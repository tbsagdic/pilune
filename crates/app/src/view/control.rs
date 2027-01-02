//! Control Center và các trang con.

use pilune_core::{t, tf};
use pilune_core::color::{BLACK, Color, MUTED, OK, TILE, WARN, WHITE};
use pilune_core::control::{Awake, Hotspot};
use pilune_core::data::{BtDevice, DeviceKind, Display, Layout, Net, PowerMode, Secret, Wifi, WifiAbout, WifiIssue, WifiNet};
use pilune_core::config::Value;
use pilune_core::fmt;
use pilune_core::settings;
use pilune_core::msg::{Action, Card, ControlPage, Nav, Place, Set, Sys};
use pilune_core::wifi::{Do, Joining, KeyView, band};
use pilune_ui::layout;
use pilune_ui::node::{
    Align, Fill, Key, Kind, Len, Live, Motion, Node, Shape, TextStyle, col, icon, pic, row, shape, space, stack, text,
};

use super::{Cx, ellipsis, single_line, small_button, speaker_icon, wifi_icon};

const W: f32 = 380.0;
const PAD: f32 = 12.0;
const GAP: f32 = 10.0;
/// Hai cột của trang chính.
const HALF: f32 = 173.0;
const FULL: f32 = W - 2.0 * PAD;
/// Lề trong của một ô.
const INNER: f32 = 13.0;
const CARD_TOP: f32 = 52.0;
const EDGE: f32 = 14.0;
/// Icon nằm trên phần trắng của thanh trượt.
/// Icon on the filled part of a thick slider.
pub(crate) const ON_WHITE: Color = Color::rgb(0x3a3a3c);
const SHADE: Color = WHITE.alpha(0.15);
const HOVER: Color = WHITE.alpha(0.07);

/// Rộng 380, bo 30. Nền và góc bo đặt ở nút gốc như các thẻ khác.
pub fn control(cx: &Cx, page: ControlPage) -> Node<Action> {
    let kids = match page {
        ControlPage::Main => main(cx),
        ControlPage::Hotspot => hotspot(cx),
        ControlPage::Wifi => wifi(cx),
        ControlPage::Bluetooth => bluetooth(cx),
        ControlPage::Batteries => batteries_page(cx),
        ControlPage::Sound => sound(cx),
        ControlPage::Display => display(cx),
        ControlPage::Power => power_page(cx),
        ControlPage::Awake => awake(cx),
    };
    let screen = cx.app.monitors.get(cx.monitor).map_or(1080.0, |m| m.rect.h as f32 / m.scale);
    let room = screen - CARD_TOP - EDGE - 2.0 * PAD;
    let motion = if cx.app.back { Motion::PageBack } else { Motion::PageForward };
    let mut right = PAD;
    let mut body = col(kids).key(Key::at("control", page as u8), motion);
    super::button_feedback(&mut body, Some("control-button"));
    if layout(cx.ink, &body, FULL, f32::INFINITY).rect.h > room {
        // As in the other cards: the right margin belongs to the scrolling area and holds the scrollbar.
        body = body.pad(0.0, 0.0, PAD, 0.0).max_h(room).scroll();
        right = 0.0;
    }
    col([body])
        .w(Len::Px(W))
        .pad(PAD, PAD, right, PAD)
        .fill(Fill::Down(vec![(0.0, cx.theme().top), (190.0, cx.theme().surface.bottom)]))
        .radius(30.0)
}

// ---- Mảnh dùng chung ----

fn blank(w: f32, h: f32) -> Node<Action> {
    Node::new(Kind::Space).size(w, h)
}

fn go(page: ControlPage) -> Action {
    Action::Open(Place::Card(Card::Control(page)))
}

/// Tên của ô, dòng thấp hơn chữ thường để hai dòng vừa 34 px.
fn tight(s: &str) -> Node<Action> {
    Node::new(Kind::Text(single_line(s), TextStyle { line: 1.2, ..TextStyle::new(14.0, 600) }))
}

fn tile(kids: Vec<Node<Action>>) -> Node<Action> {
    col(kids).pad(INNER, 12.0, INNER, 12.0).bg(TILE).radius(18.0)
}

/// Tiêu đề của ô. `more` là chữ bên phải và trang nó mở.
fn head(name: &str, right: Node<Action>) -> Node<Action> {
    row([text(name, 13.0, 600).color(MUTED), space(), right]).h(Len::Px(16.25)).pad(0.0, 0.0, 0.0, 0.0)
}

fn more(label: &str, page: ControlPage) -> Node<Action> {
    more_max(label, page, 190.0)
}

fn more_max(label: &str, page: ControlPage, max_w: f32) -> Node<Action> {
    // Vùng bấm rộng hơn chữ, nhưng chữ vẫn thẳng lề với ô.
    row([ellipsis(label, 13.0, 600).max_w(max_w), icon("f-chevron-right", 13.0).color(MUTED)])
        .h(Len::Px(32.25))
        .gap(3.0)
        .key(Key::at("control-more", page as u8), Motion::Slide)
        .button(label, go(page))
}

/// Nút tròn bật tắt. Màu nhấn nở ra từ giữa.
fn round(cx: &Cx, key: Key, image: &'static str, on: bool) -> Node<Action> {
    let d = if on { 34.0 } else { 0.0 };
    let glow = Node::new(Kind::Space).size(d, d).bg(cx.theme().accent).radius(17.0).key(key, Motion::Stretch);
    stack([
        blank(34.0, 34.0).bg(SHADE).radius(17.0),
        row([glow]).center().size(34.0, 34.0),
        row([icon(image, 18.0).color(if on { BLACK } else { WHITE })]).center().size(34.0, 34.0),
    ])
    .size(34.0, 34.0)
}

fn round_button(cx: &Cx, name: &str, image: &'static str, on: bool, action: Action) -> Node<Action> {
    round(cx, Key::at("control-round", name), image, on)
        .radius(17.0)
        .hover(HOVER)
        .key(Key::at("control-press", name), Motion::Slide)
        .button(name, action)
}

fn switch(cx: &Cx, name: &str, on: bool, action: Action) -> Node<Action> {
    // Vùng bấm cao 28 px, công tắc vẽ 25 px.
    row([super::cards::switch(cx, name, on)]).center().size(42.0, 28.0).radius(14.0).button(name, action).control(pilune_ui::node::Control::Toggle(on))
}

pub(super) struct Slider {
    pub name: String,
    pub value: u8,
    pub w: f32,
    pub slot: u64,
    pub make: fn(u64, f32) -> Action,
}

pub(super) fn percent(v: f32) -> u8 {
    (v * 100.0).round() as u8
}

impl Slider {
    /// Thanh dày có icon. Các phần động là lớp màu trơn riêng, nên kéo không phải vẽ lại gì.
    pub(super) fn thick(mut self, cx: &Cx, image: Node<Action>) -> Node<Action> {
        if !cx.app.config.bar.slider_numbers { return self.track(cx, image); }
        let (width, number) = (self.w, format!("{}%", self.value));
        self.w -= 46.;
        row([self.track(cx, image), text(number, 13., 600).color(MUTED).w(Len::Px(38.)).justify(Align::End)])
            .gap(8.).size(width, 32.).align(Align::Center)
    }

    fn track(mut self, cx: &Cx, image: Node<Action>) -> Node<Action> {
        if cx.theme().surface.light {
            // Reserve the icon's own space so the thumb never crosses it.
            let width = self.w;
            self.w -= 30.;
            return row([row([image]).size(22., 22.).center(), self.thin()])
                .gap(8.).size(width, 32.).align(Align::Center);
        }
        let at = 16.0 + (self.w - 32.0) * f32::from(self.value.min(100)) / 100.0;
        let part = |name: &str, w: f32, h: f32, c: Color| {
            blank(w, h).bg(c).color(c).radius(h * 0.5).key(Key::at(name, format!("{}/{}", self.name, self.slot)), Motion::Jump)
        };
        stack([
            blank(self.w, 32.0).bg(SHADE).radius(16.0),
            part("slider-fill", at + 16.0, 32.0, WHITE),
            row([part("slider-shade", 33.0, 32.0, BLACK.alpha(0.1))]).pad(at - 17.5, 0.0, 0.0, 0.0),
            row([part("slider-knob", 32.0, 32.0, WHITE)]).pad(at - 16.0, 0.0, 0.0, 0.0),
            row([row([image.color(ON_WHITE)]).center().size(18.0, 18.0)]).pad(10.0, 7.0, 0.0, 0.0),
        ])
        .size(self.w, 32.0)
        .radius(16.0)
        .hover(HOVER)
        .drag(self.slot, 16.0, self.make)
        .control(pilune_ui::node::Control::Slider { min: 0, max: 100, value: self.value })
        .tip_name(self.name)
    }

    pub fn thin(self) -> Node<Action> {
        let at = 10.0 + (self.w - 20.0) * f32::from(self.value.min(100)) / 100.0;
        let part = |name: &str, w: f32, h: f32| {
            let key = Key::at(name, format!("{}/{}", self.name, self.slot));
            blank(w, h).bg(WHITE).color(WHITE).radius(h * 0.5).key(key, Motion::Jump)
        };
        stack([
            row([blank(self.w, 6.0).bg(WHITE.alpha(0.18)).radius(3.0)]).pad(0.0, 11.0, 0.0, 0.0),
            row([part("thin-fill", at, 6.0)]).pad(0.0, 11.0, 0.0, 0.0),
            row([part("thin-knob", 16.0, 16.0)]).pad(at - 8.0, 6.0, 0.0, 0.0),
        ])
        .size(self.w, 28.0)
        .radius(14.0)
        .hover(HOVER)
        .drag(self.slot, 10.0, self.make)
        .control(pilune_ui::node::Control::Slider { min: 0, max: 100, value: self.value })
        .tip_name(self.name)
    }
}

trait Named {
    fn tip_name(self, name: String) -> Self;
}

impl Named for Node<Action> {
    /// Tên cho công cụ hỗ trợ, không hiện khi rê chuột.
    fn tip_name(mut self, name: String) -> Self {
        self.label = Some(name);
        self
    }
}

fn back(name: &str, right: Option<Node<Action>>) -> Node<Action> {
    let button = row([icon("f-chevron-left", 16.0)])
        .size(28.0, 28.0)
        .center()
        .radius(14.0)
        .bg(WHITE.alpha(0.12))
        .hover(WHITE.alpha(0.18))
        .button(t!("Quay lại", "Back"), Action::Back);
    let mut kids = vec![button, text(name, 16.0, 600).grow()];
    kids.extend(right);
    row(kids).gap(10.0).h(Len::Px(28.0)).pad(2.0, 0.0, 2.0, 0.0)
}

fn below(n: Node<Action>, top: f32) -> Node<Action> {
    col([n]).pad(0.0, top, 0.0, 0.0)
}

fn heading(s: &str, top: f32) -> Node<Action> {
    row([text(s, 13.0, 600).color(MUTED)]).pad(4.0, top, 4.0, 6.0)
}

fn note(s: &str) -> Node<Action> {
    row([text(s, 13.0, 500).color(MUTED)]).pad(4.0, 6.0, 4.0, 6.0)
}

/// Danh sách chỉ chọn được một dòng. Nền của dòng đang chọn trượt theo.
fn choices(cx: &Cx, key: &str, rows: Vec<(&'static str, String, bool, Action)>) -> Node<Action> {
    let picked = rows.iter().position(|r| r.2);
    let mark = picked.map(|i| {
        let back = blank(FULL, 38.0).bg(TILE).radius(12.0).key(Key::of(key), Motion::Stretch);
        row([back]).pad(0.0, i as f32 * 38.0, 0.0, 0.0)
    });
    let accent = cx.theme().accent;
    let lines = rows.into_iter().map(|(image, name, on, action)| {
        let mut kids = vec![icon(image, 18.0).color(MUTED), ellipsis(&name, 14.0, 600).grow()];
        if on {
            kids.push(icon("f-checkmark", 18.0).color(accent));
        }
        line(kids).button(name, action)
    });
    let list = col(lines.collect::<Vec<_>>());
    stack(mark.into_iter().chain([list]).collect::<Vec<_>>()).w(Len::Px(FULL))
}

fn line(kids: Vec<Node<Action>>) -> Node<Action> {
    row(kids).h(Len::Px(38.0)).gap(12.0).pad(10.0, 0.0, 10.0, 0.0).radius(12.0).hover(HOVER)
}

use pilune_core::widget::machine::{DeviceBattery, device_batteries, device_icon};

fn screen_name(monitor: usize) -> String {
    match monitor {
        0 => t!("Màn chính", "Main").into(),
        1 => t!("Màn phụ", "Second", "display").into(),
        n => tf!("Màn {}", "Display {}", n + 1),
    }
}

// ---- Trang chính ----

fn main(cx: &Cx) -> Vec<Node<Action>> {
    let mut rows = vec![top(cx)];
    if !cx.app.config.modes.is_empty() {
        rows.push(choices(cx, "control-modes", cx.app.config.modes.iter().map(|m| {
            (m.glyph(), m.name.clone(), cx.app.active_mode() == Some(m.id), Action::ToggleMode(m.id))
        }).collect()));
    }
    rows.extend(quiet(cx));
    rows.extend(screens(cx));
    rows.push(volume(cx));
    rows.extend(power(cx));
    rows.push(actions(cx));
    rows.extend(sharing(cx));
    rows.extend(sticks(cx));
    let mut out: Vec<Node<Action>> = Vec::with_capacity(rows.len());
    for (i, n) in rows.into_iter().enumerate() {
        out.push(if i == 0 { n } else { below(n, GAP) });
    }
    out
}

/// How long quiet mode stays, only while it is on.
fn quiet(cx: &Cx) -> Option<Node<Action>> {
    if cx.app.control.power.quiet != Some(true) { return None; }
    let until = cx.app.saved.quiet_until;
    let list = cx.app.quiet_choices();
    let picked = list.iter().position(|c| c.1 == until).unwrap_or(0);
    let accent = cx.theme().accent;
    let chips = list.into_iter().enumerate().map(|(i, (name, at))| {
        let on = i == picked;
        row([text(name, 12., 600).color(if on { BLACK } else { WHITE })]).h(Len::Px(28.)).pad(9., 0., 9., 0.).center().radius(14.)
            .bg(if on { accent } else { WHITE.alpha(0.08) }).hover(HOVER).button(name, Action::Quiet(at))
    });
    let end = until.map_or_else(String::new, |at| tf!("Tới {}", "Until {}", fmt::reset_time(&cx.app.clock, &cx.app.config.clock, at)));
    Some(tile(vec![
        row([text(t!("Yên lặng", "Quiet"), 13., 600).color(MUTED), space(), text(end, 13., 600).color(MUTED)]).h(Len::Px(16.25)),
        below(row(chips.collect::<Vec<_>>()).gap(5.), 9.),
    ]))
}

/// One row for every USB drive, only while one is plugged in.
fn sticks(cx: &Cx) -> Option<Node<Action>> {
    let c = &cx.app.control;
    let rows: Vec<_> = c.sticks.iter().map(|s| {
        let name = if s.name.is_empty() { format!("USB {}", s.letter) } else { format!("{} {}", s.name, s.letter) };
        let out = if c.ejecting.as_deref() == Some(&s.letter) {
            text(t!("Đang tháo…", "Ejecting…"), 13., 500).color(MUTED)
        } else {
            super::small_button(t!("Tháo", "Eject"), Action::Eject(s.letter.clone()))
        };
        let open = row([
            row([icon("f-usb-stick", 20.)]).size(36., 36.).center(),
            col([ellipsis(&name, 14., 600), subtitle(&fmt::bytes(s.total))]).grow(),
        ]).gap(10.).h(Len::Px(44.)).radius(10.).hover(HOVER).grow()
            .button(tf!("Mở {name}", "Open {name}"), Action::FileOpen(format!("{}\\", s.letter)));
        row([open, out]).gap(8.)
    }).collect();
    (!rows.is_empty()).then(|| col(rows).pad(12., 8., 12., 8.).bg(TILE).radius(18.))
}

fn hotspot_status(state: Hotspot) -> String {
    match state {
        Hotspot::Loading => t!("Đang kiểm tra…", "Checking…"),
        Hotspot::Starting => t!("Đang bật…", "Starting…"),
        Hotspot::Stopping => t!("Đang tắt…", "Stopping…"),
        Hotspot::Off => t!("Đang tắt", "Off"),
        Hotspot::On(None) => t!("Đang bật", "On"),
        Hotspot::On(Some(n)) => return tf!("Bật · {n} thiết bị", "On · {n} connected"),
        Hotspot::Blocked => t!("Windows chặn quyền", "Windows denied access"),
        Hotspot::Policy => t!("Bị giới hạn bởi chính sách", "Blocked by policy"),
        Hotspot::Offline => t!("Cần kết nối mạng", "No connection"),
        Hotspot::Hardware => t!("Không hỗ trợ", "Unsupported"),
        Hotspot::Unavailable => t!("Không khả dụng", "Unavailable"),
    }.into()
}

fn sharing(cx: &Cx) -> Option<Node<Action>> {
    let c = &cx.app.control;
    let s = &c.sharing;
    let name = t!("Điểm phát", "Hotspot");
    let toggle = match s.hotspot {
        Hotspot::On(_) => Action::Set(Set::Hotspot(false)),
        Hotspot::Off => Action::Set(Set::Hotspot(true)),
        Hotspot::Starting | Hotspot::Stopping | Hotspot::Loading => go(ControlPage::Hotspot),
        _ => Action::Sys(Sys::SettingsHotspot),
    };
    let tile = |n: Node<Action>| col([n]).pad(12., 8., 12., 8.).bg(TILE).radius(18.).grow();
    let mut items = vec![];
    if !matches!(s.hotspot, Hotspot::Loading | Hotspot::Hardware) {
        items.push(tile(radio(cx, name, &hotspot_status(s.hotspot), "f-router",
            matches!(s.hotspot, Hotspot::On(_)), toggle, Some(ControlPage::Hotspot))));
    }
    if let Some(on) = c.radios.mobile {
        let name = t!("Di động", "Mobile data");
        let mut parts = vec![];
        if on {
            if let Some(carrier) = &s.carrier { parts.push(carrier.clone()); }
            if let Some(generation) = s.generation { parts.push(generation.into()); }
            if let Some(bars) = s.signal { parts.push(format!("{bars}/5")); }
        }
        if parts.is_empty() { parts.push(if on { t!("Đang bật", "On") } else { t!("Đang tắt", "Off") }.into()); }
        let action = if s.mobile_allowed { Action::Set(Set::Mobile(!on)) } else { Action::Sys(Sys::SettingsCellular) };
        let mut status = parts.join(" · ");
        if !s.mobile_allowed { status = format!("{} · {status}", t!("Windows chặn", "Restricted")); }
        let row = row([round(cx, Key::of("mobile"), "f-cellular-data-1", on),
            col([tight(name), subtitle(&status)]).grow()])
            .gap(10.).h(Len::Px(44.)).hover(HOVER).radius(10.).button(name, action).tip(status);
        items.push(tile(row));
    }
    (!items.is_empty()).then(|| row(items).gap(GAP))
}

fn hotspot(cx: &Cx) -> Vec<Node<Action>> {
    let c = &cx.app.control;
    let s = &c.sharing;
    let name = t!("Điểm phát sóng di động", "Mobile hotspot");
    let toggle = matches!(s.hotspot, Hotspot::Off | Hotspot::On(_)).then(|| {
        let on = matches!(s.hotspot, Hotspot::On(_));
        switch(cx, name, on, Action::Set(Set::Hotspot(!on)))
    });
    let mut out = vec![back(name, toggle), below(note(&hotspot_status(s.hotspot)), 8.)];
    if let Some(ssid) = &s.name {
        out.push(heading(t!("Tên mạng", "Network name"), 8.));
        out.push(tile(vec![ellipsis(ssid, 14., 600)]));
        let reveal = c.hotspot_key.is_none();
        let label = if reveal { t!("Hiện", "Show") } else { t!("Ẩn", "Hide") };
        let mut fields = vec![row([tight(t!("Mật khẩu", "Password")).grow(),
            small_button(label, Action::Set(Set::HotspotKey(c.key_request)))])];
        if let Some(secret) = &c.hotspot_key {
            fields.push(below(Node::new(Kind::Text(secret.0.clone(), TextStyle { lines: 4, ..TextStyle::new(14., 500) })), 6.));
            fields.extend(join_code(ssid, &secret.0));
        }
        out.push(below(tile(fields), 10.));
    }
    out.push(below(small_button(t!("Mở cài đặt điểm phát", "Open hotspot settings"), Action::Sys(Sys::SettingsHotspot)), 14.));
    out
}

fn subtitle(s: &str) -> Node<Action> {
    let style = TextStyle { lines: 2, line: 1.1, ..TextStyle::new(12.0, 500) };
    Node::new(Kind::Text(single_line(s), style)).color(MUTED)
}

/// Reserve a second line for device names without moving the toggle or the chevron.
fn radio(cx: &Cx, name: &str, sub: &str, image: &'static str, on: bool, set: Action, page: Option<ControlPage>) -> Node<Action> {
    let words = col([tight(name), subtitle(sub)]).grow();
    let mut kids = vec![words];
    if page.is_some() {
        kids.push(icon("f-chevron-right", 13.0).color(MUTED));
    }
    let label = row(kids).h(Len::Px(44.0)).gap(4.0).radius(10.0).grow();
    let label = match page {
        Some(page) => {
            let action = tf!("Mở {name}", "Open {name}");
            let label = label.hover(HOVER).button(&action, go(page));
            // Exclude tile padding, the toggle, both gaps and the chevron.
            let room = HALF - 24.0 - 34.0 - 10.0 - 4.0 - 13.0;
            if layout(cx.ink, &subtitle(sub), f32::INFINITY, f32::INFINITY).rect.w > room {
                label.tip(format!("{action} · {}", single_line(sub)))
            } else {
                label
            }
        }
        None => label,
    };
    row([round_button(cx, name, image, on, set), label]).gap(10.0).h(Len::Px(44.0))
}

fn top(cx: &Cx) -> Node<Action> {
    let c = &cx.app.control;
    let mut nets = Vec::new();
    // Windows có thể báo kết nối trước khi đọc được công tắc Wi-Fi.
    let connected_without_radio = c.radios.wifi.is_none() && matches!(cx.app.net, Net::Wifi(_));
    if connected_without_radio {
        nets.push(radio(cx, "Wi-Fi", t!("Đã kết nối", "Connected"), wifi_icon(cx.app.net), true,
            go(ControlPage::Wifi), Some(ControlPage::Wifi)));
    } else if c.radios.wifi.is_none() && c.wifi.as_ref().is_some_and(|w| w.issue != Some(WifiIssue::NoAdapter)) {
        nets.push(radio(cx, "Wi-Fi", t!("Xem trạng thái", "View status"), "f-wifi-1", false, go(ControlPage::Wifi), Some(ControlPage::Wifi)));
    } else if let Some(on) = c.radios.wifi {
        let sub = match &c.wifi {
            _ if !on => t!("Đang tắt", "Off").to_string(),
            Some(w) if w.connected => w.name.clone().unwrap_or_else(|| t!("Đã kết nối", "Connected").into()),
            _ => t!("Chưa kết nối", "Offline").into(),
        };
        let image = if on { "f-wifi-1" } else { "f-wifi-off" };
        nets.push(radio(cx, "Wi-Fi", &sub, image, on, Action::Set(Set::Wifi(!on)), Some(ControlPage::Wifi)));
    }
    if let Some(on) = c.radios.bluetooth {
        let used: Vec<&BtDevice> = c.devices.iter().filter(|d| d.connected).collect();
        let sub = match used.as_slice() {
            _ if !on => t!("Đang tắt", "Off").to_string(),
            [] => t!("Chưa có thiết bị", "No devices").into(),
            [one] => one.name.clone(),
            many => tf!("{} thiết bị", "{} devices", many.len()),
        };
        nets.push(radio(cx, "Bluetooth", &sub, "f-bluetooth", on, Action::Set(Set::Bluetooth(!on)), Some(ControlPage::Bluetooth)));
    }
    if nets.is_empty() && c.radios.mobile.is_none() {
        let (name, sub) = match cx.app.net {
            Net::Offline | Net::Airplane => (t!("Mạng", "Network"), t!("Mất kết nối", "Disconnected")),
            _ => (t!("Mạng dây", "Ethernet"), t!("Đã kết nối", "Connected")),
        };
        let image = wifi_icon(cx.app.net);
        nets.push(radio(cx, name, sub, image, !matches!(cx.app.net, Net::Offline | Net::Airplane), Action::Sys(Sys::SettingsWifi), None));
    } else if !connected_without_radio || c.radios.bluetooth.is_some() {
        let flying = !connected_without_radio && c.radios.wifi != Some(true) && c.radios.bluetooth != Some(true) && c.radios.mobile != Some(true);
        let sub = if flying { t!("Đang bật", "On") } else { t!("Đang tắt", "Off") };
        nets.push(radio(cx, t!("Máy bay", "Airplane"), sub, "f-airplane", flying, Action::Set(Set::Airplane(!flying)), None));
    }
    let nets = col(nets)
        .size(HALF, 158.0)
        .pad(12.0, 7.0, 12.0, 7.0)
        .gap(6.0)
        .justify(Align::Center)
        .bg(TILE)
        .radius(18.0);

    let (on, sub) = awake_state(cx);
    let next = if on {
        Awake::Off
    } else if cx.app.agents_busy() {
        Awake::Agents
    } else {
        Awake::Always
    };
    let label = col([tight(t!("Giữ máy thức", "Stay awake")), subtitle(&sub)])
        .justify(Align::Center)
        .h(Len::Px(44.0))
        .radius(10.0)
        .hover(HOVER)
        .grow()
        .button(t!("Chọn cách giữ máy thức", "Choose how to stay awake"), go(ControlPage::Awake));
    let keep = row([round_button(cx, t!("Giữ máy thức", "Stay awake"), "f-drink-coffee", on, Action::Awake(next)), label])
        .size(HALF, 69.0)
        .gap(10.0)
        .pad(12.0, 0.0, 12.0, 0.0)
        .bg(TILE)
        .radius(18.0);

    let square = |name: &str, image, on: Option<bool>, set: fn(bool) -> Set| {
        let is_on = on == Some(true);
        col([
            row([round(cx, Key::at("control-round", name), image, is_on)]).justify(Align::Center),
            row([text(name, 12.0, 600)]).justify(Align::Center),
        ])
        .size(81.5, 79.0)
        .gap(6.0)
        .justify(Align::Center)
        .bg(TILE)
        .hover(HOVER)
        .radius(18.0)
        .key(Key::at("control-square", name), Motion::Slide)
        .button(name, Action::Set(set(!is_on)))
    };
    let pair = row([
        square(t!("Yên lặng", "Quiet"), "f-alert-off", c.power.quiet, Set::Quiet),
        square(t!("Ánh đêm", "Night light", "button"), "f-weather-moon", c.power.night, Set::Night),
    ])
    .gap(GAP);
    row([nets, col([keep, pair]).gap(GAP)]).gap(GAP).align(Align::Start)
}

fn awake_state(cx: &Cx) -> (bool, String) {
    match cx.app.control.awake {
        Awake::Off => (false, t!("Đang tắt", "Off").into()),
        Awake::Agents => (true, t!("Tới khi agent xong", "Until agent finishes").into()),
        Awake::Until(at) => (true, tf!("Tới {}", "Until {}", fmt::reset_time(&cx.app.clock, &cx.app.config.clock, at))),
        Awake::Always => (true, t!("Tới khi tắt", "Until disabled").into()),
    }
}

fn layout_name(l: Layout, laptop: bool) -> (&'static str, &'static str) {
    match l {
        Layout::Internal if laptop => ("f-laptop", t!("Chỉ laptop", "Laptop only")),
        Layout::Internal => ("f-desktop", t!("Chỉ màn chính", "Main only")),
        Layout::Clone => ("f-copy", t!("Nhân đôi", "Duplicate")),
        Layout::Extend => ("f-desktop-arrow-right", t!("Mở rộng", "Extend")),
        Layout::External if laptop => ("f-desktop", t!("Chỉ màn rời", "External only")),
        Layout::External => ("f-desktop", t!("Chỉ màn phụ", "Second only")),
    }
}

fn brightness(cx: &Cx, d: &Display, level: u8, w: f32) -> Node<Action> {
    let sun = icon("f-weather-sunny", 18.0 * (0.78 + f32::from(level) / 360.0));
    Slider {
        name: tf!("Độ sáng {}", "{} brightness", screen_name(d.monitor)),
        value: level,
        w,
        slot: d.monitor as u64,
        make: |slot, v| Action::Set(Set::Brightness(slot as usize, percent(v))),
    }
    .thick(cx, sun)
}

fn screens(cx: &Cx) -> Option<Node<Action>> {
    let d = cx.app.control.displays.as_ref()?;
    let label = d.layout.map_or(t!("Chi tiết", "Details"), |l| layout_name(l, d.laptop).1);
    let mut kids = vec![head(t!("Màn hình", "Display"), more(label, ControlPage::Display))];
    let bright: Vec<_> = d.list.iter().filter_map(|s| Some((s, s.brightness?))).collect();
    let one = cx.app.config.bar.one_brightness && bright.len() > 1;
    for (i, (s, level)) in bright.iter().take(if one { 1 } else { usize::MAX }).enumerate() {
        let line = if d.list.len() == 1 || one {
            row([brightness(cx, s, *level, FULL - 2.0 * INNER)])
        } else {
            row([brightness(cx, s, *level, 252.0), text(screen_name(s.monitor), 13.0, 500).color(MUTED)]).gap(12.0)
        };
        kids.push(below(line, 9.0).key(Key::at("control-bright", i), Motion::Slide));
    }
    Some(tile(kids))
}

fn main_volume(cx: &Cx, w: f32) -> Node<Action> {
    let vol = cx.app.volume;
    Slider {
        name: t!("Âm lượng", "Volume").into(),
        value: if vol.muted { 0 } else { vol.level },
        w,
        slot: 0,
        make: |_, v| Action::Set(Set::Volume(percent(v))),
    }
    .thick(cx, icon(speaker_icon(vol), 18.0))
    .wheel(Action::Scroll)
}

fn volume(cx: &Cx) -> Node<Action> {
    let sound = cx.app.control.sound.as_ref();
    let output = sound.and_then(|s| s.outputs.iter().find(|o| o.active)).map_or(t!("Chi tiết", "Details"), |o| &o.name);
    let mic = sound.and_then(|s| s.mic.as_ref());
    let line = match mic {
        Some(m) => {
            let image = if m.muted { "f-mic-off" } else { "f-mic" };
            let mic = round_button(cx, t!("Micro", "Mic"), image, !m.muted, Action::Set(Set::MicMute(!m.muted)));
            row([main_volume(cx, 284.0), mic]).gap(12.0).h(Len::Px(34.0))
        }
        None => row([main_volume(cx, FULL - 2.0 * INNER)]).h(Len::Px(34.0)),
    };
    tile(vec![head(t!("Âm thanh", "Sound"), more(output, ControlPage::Sound)), below(line, 9.0)])
}

fn batteries(cx: &Cx) -> Vec<DeviceBattery> {
    let mut list = device_batteries(cx.app);
    if let Some(b) = cx.app.battery {
        list.insert(0, DeviceBattery {
            id: "system".into(), name: t!("Máy tính", "Computer").into(), kind: DeviceKind::Laptop,
            percent: Some(b.percent), level: None, charging: b.charging,
        });
    }
    list
}

fn battery_status(d: &DeviceBattery) -> String {
    match (d.percent, d.level) {
        (Some(p), _) if d.charging => tf!("Đang sạc · {p}%", "Charging · {p}%"),
        (Some(p @ 0..20), _) => tf!("Sắp hết · {p}%", "Low · {p}%"),
        (Some(p), _) => format!("{p}%"),
        (None, Some(lvl)) if d.charging => tf!("Đang sạc · {}", "Charging · {}", lvl.label()),
        (None, Some(lvl)) => lvl.label().into(),
        (None, None) => t!("Không báo pin", "No battery data").into(),
    }
}

fn batteries_page(cx: &Cx) -> Vec<Node<Action>> {
    let mut out = vec![back(t!("Pin", "Batteries"), None)];
    let list = batteries(cx);
    if list.is_empty() {
        out.push(note(t!("Chưa có thiết bị", "No devices")));
    }
    for d in list {
        let color = if !d.charging && d.is_low() { WARN } else { MUTED };
        out.push(row([
            icon(device_icon(d.kind), 20.0),
            ellipsis(&d.name, 14.0, 600).grow().tip(&d.name),
            row(d.charging.then(|| icon("f-flash", 14.0).color(OK)).into_iter().chain([text(battery_status(&d), 13.0, 600).color(color)]).collect::<Vec<_>>()).gap(5.0),
        ]).gap(10.0).h(Len::Px(46.0)).key(Key::at("battery-line", &d.id), Motion::Slide));
    }
    out
}

fn power(cx: &Cx) -> Option<Node<Action>> {
    let c = &cx.app.control;
    let mode = c.power.mode;
    let batteries = batteries(cx);
    let mut known: Vec<_> = batteries.iter().filter(|d| d.has_reading()).collect();
    let w = if mode.is_some() && !known.is_empty() { HALF } else { FULL };

    let mode = mode.map(|now| {
        let all = [
            (PowerMode::Saver, "f-leaf-one", t!("Tiết kiệm", "Saver")),
            (PowerMode::Balanced, "f-scales", t!("Cân bằng", "Balanced")),
            (PowerMode::Performance, "f-rocket", t!("Hiệu suất", "Performance")),
        ];
        let picked = all.iter().position(|m| m.0 == now).unwrap_or(1);
        let name = t!("Nguồn điện", "Power");
        let room = w - 2.0 * INNER - text_width(cx, name, 13.0) - 24.0;
        let right = more_max(all[picked].2, ControlPage::Power, room.min(190.0));
        let options = all.map(|(m, image, name)| (Some(image), name.to_string(), Action::Set(Set::Mode(m))));
        let body = segments("control-mode", w - 2.0 * INNER, 46.0, picked, options.into());
        tile(vec![head(name, right), below(body, 9.0)]).size(w, 99.25)
    });
    let battery = (!known.is_empty()).then(|| {
        let title = if cx.app.battery.is_some() { t!("Pin", "Battery") } else { t!("Pin thiết bị", "Devices") };
        let limit = if w == HALF { 3 } else { 6 };
        // Không đủ chỗ thì thiết bị sắp hết pin đứng trước, chỉ sau pin của máy.
        if known.len() > limit {
            known.sort_by_key(|d| (d.id != "system", d.charging || !d.is_low()));
        }
        let left = batteries.len().saturating_sub(limit.min(known.len()));
        let right = match (left, cx.app.battery, c.power.left) {
            (1.., _, _) => format!("+{left}"),
            (_, Some(b), _) if b.charging => t!("Đang sạc", "Charging").into(),
            (_, Some(_), Some(minutes)) => fmt::until(0, i64::from(minutes) * 60),
            _ => String::new(),
        };
        let rings = known.iter().take(limit).map(|d| battery_ring(cx, d)).collect::<Vec<_>>();
        let align = if rings.len() < 3 { Align::Start } else { Align::Between };
        tile(vec![
            head(title, row([text(right, 13.0, 600).color(MUTED), icon("f-chevron-right", 13.0).color(MUTED)])),
            row(rings).gap(12.0).justify(align).pad(0.0, 6.0, 0.0, 0.0),
        ])
        .size(w, 99.25).hover(WHITE.alpha(0.12))
        .button(t!("Xem tất cả pin", "View all batteries"), go(ControlPage::Batteries))
    });
    let missing = (known.is_empty() && !batteries.is_empty()).then(|| {
        let n = batteries.len();
        let label = if n == 1 {
            t!("1 thiết bị không báo pin", "1 device without battery data").to_string()
        } else {
            tf!("{n} thiết bị không báo pin", "{n} devices without battery data")
        };
        small_button(label, go(ControlPage::Batteries))
    });
    let both: Vec<_> = mode.into_iter().chain(battery).collect();
    match (both.is_empty(), missing) {
        (true, button) => button,
        (false, Some(button)) => Some(col([row(both).gap(GAP), button]).gap(6.0)),
        (false, None) => Some(row(both).gap(GAP)),
    }
}

fn battery_ring(cx: &Cx, d: &DeviceBattery) -> Node<Action> {
    let image = device_icon(d.kind);
    let color = if d.is_low() && !d.charging { WARN } else { cx.theme().accent };
    let (value, label) = match (d.percent, d.level) {
        (Some(v), _) => (f32::from(v.min(100)) / 100.0, format!("{v}%")),
        (None, Some(lvl)) => (lvl.fill(), lvl.short_label().into()),
        (None, None) => (0.0, String::new()),
    };
    let ring = shape(
        Shape::Ring { radius: 17.5, width: 3.5, value, color, track: WHITE.alpha(0.16) },
        Len::Px(40.0),
        Len::Px(40.0),
    )
    .key(Key::at("control-battery", &d.id), Motion::Value);
    col([
        stack([ring, row([icon(image, 16.0)]).center().size(40.0, 40.0)]).size(40.0, 40.0),
        row(d.charging.then(|| icon("f-flash", 11.0).color(OK)).into_iter().chain([text(label, 12.0, 600)]).collect::<Vec<_>>())
            .gap(1.0)
            .justify(Align::Center)
            .pad(0.0, 1.0, 0.0, 0.0),
    ])
    .w(Len::Px(40.0))
    .tip(format!("{} · {}", d.name, battery_status(d)))
}

/// Nhiều nút hơn thì xuống hàng.
const PER_ROW: usize = 4;

/// Các nút cạnh nhau, chỉ chọn một. Nút không có icon thì hiện tên.
fn segments(key: &str, w: f32, h: f32, picked: usize, all: Vec<(Option<&'static str>, String, Action)>) -> Node<Action> {
    let rows = all.len().div_ceil(PER_ROW) as f32;
    let n = all.len().min(PER_ROW) as f32;
    let cell = (w - 4.0 - 2.0 * (n - 1.0)) / n;
    let mark = blank(cell, h).bg(WHITE.alpha(0.2)).radius(10.0).key(Key::of(key), Motion::Stretch);
    let buttons = all.into_iter().enumerate().map(|(i, (image, name, action))| {
        let color = if i == picked { WHITE } else { MUTED };
        let inside = match image {
            Some(image) => icon(image, 18.0),
            None => text(&name, 13.0, 600),
        };
        row([inside.color(color)])
            .center()
            .size(cell, h)
            .radius(10.0)
            .hover(HOVER)
            .key(Key::at(key, i), Motion::Slide)
            .button(name, action)
    });
    let at = |i: usize, size: f32| 2.0 + i as f32 * (size + 2.0);
    let buttons = buttons.collect::<Vec<_>>();
    stack([
        row([mark]).pad(at(picked % PER_ROW, cell), at(picked / PER_ROW, h), 0.0, 0.0),
        col(buttons.chunks(PER_ROW).map(|line| row(line.to_vec()).gap(2.0)).collect::<Vec<_>>()).gap(2.0).pad(2.0, 2.0, 2.0, 2.0),
    ])
    .size(w, rows * (h + 2.0) + 2.0)
    .bg(BLACK.alpha(0.28))
    .radius(12.0)
}

fn text_width(cx: &Cx, s: &str, size: f32) -> f32 {
    pilune_ui::layout(cx.ink, &text::<Action>(s, size, 600), f32::INFINITY, 20.0).rect.w
}

fn actions(cx: &Cx) -> Node<Action> {
    let sure = cx.app.control.confirm == Some(Sys::ShutDown);
    let all = [
        ("f-screenshot", t!("Chụp", "Capture"), Sys::Screenshot),
        ("f-clipboard", t!("Kho tạm", "Clipboard", "button"), Sys::Clipboard),
        ("f-settings", t!("Cài đặt", "Settings", "button"), Sys::Settings),
        ("f-lock-closed", t!("Khóa", "Lock", "button"), Sys::Lock),
        ("f-sleep", t!("Ngủ", "Sleep", "button"), Sys::Sleep),
        ("f-power", if sure { t!("Tắt máy?", "Shut down?") } else { t!("Tắt máy", "Shut down", "button") }, Sys::ShutDown),
    ];
    const CELL: f32 = FULL / 6.0;
    // Long words in some languages need smaller labels. All six stay the same size.
    let size: f32 = if all.iter().any(|(_, name, _)| text_width(cx, name, 12.0) > CELL - 4.0) { 10.5 } else { 12.0 };
    let cells = all.map(|(image, name, what)| {
        let warn = sure && what == Sys::ShutDown;
        col([
            row([icon(image, 20.0).color(if warn { WARN } else { WHITE })]).justify(Align::Center),
            row([ellipsis(name, if warn { size.min(11.0) } else { size }, 600).max_w(CELL - 4.0).color(if warn { WARN } else { MUTED })]).justify(Align::Center),
        ])
        .size(CELL, 50.0)
        .gap(5.0)
        .pad(0.0, 5.0, 0.0, 5.0)
        .radius(12.0)
        .hover(TILE)
        .key(Key::at("control-action", image), Motion::Slide)
        .button(name, Action::Sys(what))
    });
    row(Vec::from(cells)).pad(0.0, 4.0, 0.0, 2.0)
}

// ---- Trang Wi-Fi ----

/// Một dòng thiết bị hoặc mạng: icon tròn, tên, dòng phụ, nút.
fn entry(cx: &Cx, image: &'static str, on: bool, name: &str, sub: Node<Action>, button: Node<Action>) -> Node<Action> {
    row([
        round(cx, Key::at("control-entry", name), image, on),
        col([ellipsis(name, 14.0, 600).h(Len::Px(17.5)), sub]).grow(),
        button,
    ])
    .gap(11.0)
}

fn field(name: &str, value: &str, extra: Option<Node<Action>>) -> Node<Action> {
    let mut kids = vec![text(name, 14.0, 500).color(MUTED), space(), text(value, 14.0, 600)];
    kids.extend(extra);
    row(kids).h(Len::Px(32.0)).gap(10.0)
}

fn rate(bytes: u64) -> String {
    let mb = bytes as f64 / 1_048_576.0;
    if mb >= 0.1 { format!("{mb:.1} MB/s").replace('.', pilune_core::lang::decimal()) } else { format!("{} KB/s", bytes / 1_024) }
}

fn wifi(cx: &Cx) -> Vec<Node<Action>> {
    let c = &cx.app.control;
    let on = c.radios.wifi == Some(true);
    let issue = c.wifi.as_ref().and_then(|w| w.issue);
    let toggle = c.radios.wifi.filter(|_| !matches!(issue, Some(WifiIssue::Service | WifiIssue::NoAdapter)))
        .map(|_| switch(cx, t!("Bật Wi-Fi", "Turn on Wi-Fi"), on, Action::Set(Set::Wifi(!on))));
    let tools = toggle.map(|switch| row([
        super::icon_button("f-settings", 14., t!("Thêm hoặc quên mạng Wi-Fi", "Add or forget Wi-Fi networks"), Action::Sys(Sys::SettingsKnownNetworks)),
        switch,
    ]).gap(8.));
    let mut out = vec![back("Wi-Fi", tools)];
    if c.radios.wifi == Some(false) && issue.is_none() {
        out.push(below(note(t!("Wi-Fi đang tắt", "Wi-Fi is off")), 8.0));
        return out;
    }
    let joined = c.wifi.as_ref().filter(|w| w.connected);
    if let Some(w) = joined {
        out.push(below(tile(connected(cx, w)), 14.0));
    }
    if let Some(issue) = issue {
        let (reason, label, target) = match issue {
            WifiIssue::Location => (
                t!("Cần quyền Vị trí để xem mạng Wi-Fi xung quanh.", "Allow location access to see nearby Wi-Fi networks."),
                t!("Mở cài đặt Vị trí", "Open location settings"), Sys::SettingsLocation),
            WifiIssue::Service => (t!("Dịch vụ WLAN AutoConfig chưa chạy.", "WLAN AutoConfig is not running."),
                t!("Cài đặt Wi-Fi", "Wi-Fi settings"), Sys::SettingsWifi),
            WifiIssue::NoAdapter => (t!("Không tìm thấy bộ điều hợp Wi-Fi.", "No Wi-Fi adapter found."),
                t!("Cài đặt Wi-Fi", "Wi-Fi settings"), Sys::SettingsWifi),
            WifiIssue::Unavailable => (t!("Windows không thể đọc trạng thái Wi-Fi.", "Windows could not read Wi-Fi status."),
                t!("Cài đặt Wi-Fi", "Wi-Fi settings"), Sys::SettingsWifi),
        };
        out.push(below(note(reason), 10.0));
        out.push(row([small_button(label, Action::Sys(target))]).pad(4., 4., 4., 4.));
        if c.wifi.as_ref().is_none_or(|w| w.others.is_empty()) { return out; }
    }
    let others = c.wifi.as_ref().map_or(&[][..], |w| &w.others);
    out.push(heading(if joined.is_some() { t!("Mạng khác", "Other networks") } else { t!("Mạng quanh đây", "Nearby networks") }, if joined.is_some() { 15.0 } else { 14.0 }));
    if others.is_empty() {
        out.push(note(t!("Chưa thấy mạng nào", "No networks found")));
    }
    out.extend(others.iter().map(|n| network(cx, n)));
    out
}

fn connected(cx: &Cx, w: &Wifi) -> Vec<Node<Action>> {
    let ui = &cx.app.control.wifi_ui;
    let sub = match w.locked {
        Some(true) => t!("Đã kết nối, có mật khẩu", "Connected, secured"),
        Some(false) => t!("Đã kết nối, mạng mở", "Connected, open"),
        None => t!("Đã kết nối", "Connected"),
    };
    let name = w.name.as_deref().unwrap_or("Wi-Fi");
    let sub = text(sub, 13.0, 500).color(MUTED);
    let mut kids = vec![
        entry(cx, "f-wifi-1", true, name, sub, small_button(t!("Ngắt", "Disconnect"), Action::Set(Set::WifiLeave)))
            .h(Len::Px(41.0))
            .align(Align::Start),
    ];
    if w.about.as_ref().is_some_and(|a| a.saved) {
        let (value, eye) = match &ui.key {
            KeyView::Shown(key) => (key.0.as_str(), ("f-eye-off", t!("Che mật khẩu", "Hide password"))),
            KeyView::Denied => (t!("Windows không cho xem", "Blocked by Windows"), ("f-eye", t!("Hiện mật khẩu", "Show password"))),
            KeyView::Hidden | KeyView::Reading(_) => ("••••••••", ("f-eye", t!("Hiện mật khẩu", "Show password"))),
        };
        kids.push(
            row([
                text(t!("Mật khẩu", "Password"), 14.0, 500).color(MUTED),
                row([ellipsis(value, 14.0, 600)]).justify(Align::End).grow(),
                super::icon_button(eye.0, 16.0, eye.1, Action::Wifi(Do::ShowKey)),
                super::icon_button("f-copy", 16.0, t!("Chép mật khẩu", "Copy password"), Action::Wifi(Do::CopyKey)),
            ])
            .h(Len::Px(32.0))
            .gap(10.0),
        );
        if let (KeyView::Shown(key), Some(name)) = (&ui.key, &w.name) { kids.extend(join_code(name, &key.0)); }
    }
    if let Some(ip) = &w.ip {
        let copy = super::icon_button("f-copy", 16.0, t!("Chép địa chỉ IP", "Copy IP address"), Action::Wifi(Do::Copy(t!("địa chỉ IP", "IP address"), ip.clone())));
        kids.push(field(t!("Địa chỉ IP", "IP address"), ip, Some(copy)));
    }
    kids.push(field(t!("Tải xuống", "Download"), &rate(w.down), None));
    kids.push(field(t!("Tải lên", "Upload"), &rate(w.up), None));
    if let Some(a) = &w.about {
        let chevron = icon(if ui.more { "f-chevron-up" } else { "f-chevron-down" }, 14.0).color(MUTED);
        kids.push(
            row([text(t!("Thông tin chi tiết", "Details"), 14.0, 500).color(MUTED), space(), chevron])
                .h(Len::Px(32.0))
                .button(t!("Thông tin chi tiết", "Details"), Action::Wifi(Do::More)),
        );
        if ui.more {
            kids.extend(details(a));
        }
    }
    kids
}

/// A phone joins the network by scanning this. Only built while its password is on screen.
fn join_code(name: &str, password: &str) -> Option<Node<Action>> {
    let hint = TextStyle { lines: 4, line: 1.35, ..TextStyle::new(13.0, 500) };
    let code = super::qr_code(&pilune_core::qr::wifi(name, password), 148.0)?;
    Some(row([code, Node::new(Kind::Text(t!("Quét bằng camera điện thoại để vào mạng này", "Scan with a phone camera to join this network").into(), hint)).color(MUTED).grow()])
        .gap(14.0).pad(0.0, 6.0, 0.0, 8.0))
}

fn details(a: &WifiAbout) -> Vec<Node<Action>> {
    let mut signal = if a.bssid.is_empty() { String::new() } else { format!("{}%", a.quality) };
    if let Some(dbm) = a.dbm {
        signal += &format!(", {dbm} dBm");
    }
    let mut out: Vec<_> = [
        (t!("Bảo mật", "Security"), a.security.to_string()),
        (t!("Chuẩn", "Protocol"), a.standard.to_string()),
        (t!("Băng tần", "Band"), a.mhz.and_then(band).map_or(String::new(), |(name, channel)| tf!("{name}, kênh {channel}", "{name}, channel {channel}"))),
        (t!("Tín hiệu", "Signal"), signal),
        (t!("Tốc độ nhận", "Receive speed"), if a.rx > 0 { format!("{} Mb/s", a.rx) } else { String::new() }),
        (t!("Tốc độ gửi", "Send speed"), if a.tx > 0 { format!("{} Mb/s", a.tx) } else { String::new() }),
        (t!("Mặt nạ mạng", "Subnet mask"), a.prefix.map_or(String::new(), mask)),
    ]
    .into_iter()
    .filter(|(_, value)| !value.is_empty())
    .map(|(name, value)| field(name, &value, None))
    .collect();
    let gateway = a.gateway.clone().unwrap_or_default();
    let ipv6 = a.ipv6.clone().unwrap_or_default();
    out.extend(
        [
            (t!("Cổng mạng", "Gateway"), t!("cổng mạng", "gateway"), gateway),
            ("DNS", "DNS", a.dns.join(", ")),
            (t!("MAC máy này", "Local MAC"), t!("MAC máy này", "Local MAC"), a.mac.clone()),
            (t!("MAC bộ phát", "Router MAC"), t!("MAC bộ phát", "Router MAC"), a.bssid.clone()),
            ("IPv6", t!("địa chỉ IPv6", "IPv6 address"), ipv6),
        ]
        .into_iter()
        .filter(|(.., value)| !value.is_empty())
        .map(|(name, said, value)| address(name, said, value)),
    );
    out
}

fn mask(prefix: u8) -> String {
    let bits = u32::MAX.checked_shl(32 - u32::from(prefix.min(32))).unwrap_or(0);
    std::net::Ipv4Addr::from(bits).to_string()
}

/// Địa chỉ dài, bấm cả dòng để chép. Không vừa thì xuống dòng chứ không cắt.
fn address(name: &'static str, said: &'static str, value: String) -> Node<Action> {
    let label = text(name, 14.0, 500).color(MUTED);
    let copy = icon("f-copy", 14.0).color(MUTED);
    let line = if value.chars().count() > 24 {
        let words = col([label, Node::new(Kind::Text(value.clone(), TextStyle { lines: 3, ..TextStyle::new(13.0, 600) }))]).gap(2.0).grow();
        row([words, copy]).pad(0.0, 5.0, 0.0, 5.0)
    } else {
        row([label, space(), text(value.clone(), 14.0, 600), copy]).h(Len::Px(32.0))
    };
    line.gap(10.0).radius(9.0).hover(HOVER).button(tf!("Chép {said}", "Copy {said}"), Action::Wifi(Do::Copy(said, value)))
}

fn network(cx: &Cx, n: &WifiNet) -> Node<Action> {
    let joining = cx.app.control.wifi_ui.joining.as_ref().filter(|j| j.name == n.name);
    let mut kids = vec![
        icon(wifi_icon(Net::Wifi(n.bars)), 18.0).color(MUTED),
        ellipsis(&n.name, 14.0, 600).grow(),
    ];
    if joining.is_some_and(|j| j.busy) {
        kids.push(text(t!("Đang nối…", "Connecting…"), 13.0, 500).color(MUTED));
    }
    if n.locked {
        kids.push(icon("f-lock-closed", 14.0).color(MUTED));
    }
    let head = line(kids).button(tf!("Nối {}", "Join {}", n.name), Action::Wifi(Do::Pick(n.name.clone())));
    let Some(j) = joining else { return head };
    let mut kids = vec![head];
    if j.ask {
        kids.push(password(cx, j));
    }
    if let Some(error) = j.error {
        kids.push(row([text(error, 13.0, 500).color(WARN)]).pad(12.0, 0.0, 12.0, 10.0));
    }
    col(kids).bg(TILE).radius(12.0)
}

/// Ô mật khẩu, nút mắt để xem chữ đang gõ, và nút Nối.
fn password(cx: &Cx, j: &Joining) -> Node<Action> {
    let field = Node::new(Kind::Input {
        hint: t!("Mật khẩu Wi-Fi", "Wi-Fi password").into(),
        style: TextStyle::new(14.0, 500),
        make: |t| Action::Wifi(Do::Typed(Secret(t))),
        live: Some(Live {
            value: j.key.0.clone(),
            turn: 0,
            typed: |t| Action::Wifi(Do::Typed(Secret(t))),
            nav: |n| matches!(n, Nav::Enter { .. }).then_some(Action::Wifi(Do::Join)),
        }),
        secret: !j.shown,
    })
    .grow()
    .key(Key::at("wifi-password", &j.name), Motion::Slide);
    let (image, name) = if j.shown { ("f-eye-off", t!("Che mật khẩu", "Hide password")) } else { ("f-eye", t!("Hiện mật khẩu", "Show password")) };
    let eye = row([icon(image, 16.0).color(MUTED)])
        .size(28.0, 28.0)
        .center()
        .radius(8.0)
        .hover(WHITE.alpha(0.1))
        .button(name, Action::Wifi(Do::Reveal));
    let field = row([field, eye]).h(Len::Px(34.0)).pad(11.0, 0.0, 3.0, 0.0).bg(BLACK.alpha(0.35)).radius(10.0).grow();
    let join = row([text(t!("Nối", "Join", "network"), 13.0, 600).color(BLACK)])
        .h(Len::Px(34.0))
        .pad(15.0, 0.0, 15.0, 0.0)
        .center()
        .bg(cx.theme().accent)
        .hover(WHITE.alpha(0.15))
        .radius(10.0)
        .opacity(if j.busy { 0.5 } else { 1.0 })
        .button(t!("Nối mạng này", "Join network"), Action::Wifi(Do::Join));
    row([field, join]).gap(8.0).pad(10.0, 0.0, 10.0, 10.0)
}

// ---- Trang Bluetooth ----

use pilune_core::bluetooth::{Do as Bt, Failure, Pending, Prompt, Step};

fn bluetooth(cx: &Cx) -> Vec<Node<Action>> {
    let c = &cx.app.control;
    let ui = &c.bt;
    let on = c.radios.bluetooth == Some(true);
    let mut out = vec![back("Bluetooth", Some(switch(cx, t!("Bật Bluetooth", "Turn on Bluetooth"), on, Action::Set(Set::Bluetooth(!on)))))];
    if !on {
        out.push(below(note(t!("Bluetooth đang tắt", "Bluetooth is off")), 8.0));
    } else if let Some(pending) = &ui.pending {
        out.push(below(pairing(pending, ui.serial), 12.0));
    } else {
        if let Some(error) = ui.error {
            let message = match error {
                Failure::Timeout => t!("Đã hết giờ. Hãy thử ghép lại.", "Timed out. Try pairing again."),
                Failure::Rejected => t!("Ghép không thành công. Kiểm tra mã và thử lại.", "Pairing failed. Check the code and try again."),
                Failure::Forget => t!("Chưa quên được thiết bị. Hãy thử lại.", "Could not forget this device. Try again."),
                Failure::Audio => t!("Không đổi được kết nối. Thử trong Cài đặt.", "Could not change connection. Try Settings."),
            };
            out.push(below(text(message, 13.0, 500).color(WARN), 12.0));
        }
        out.push(heading(t!("Của bạn", "Your devices"), 14.0));
        if c.devices.is_empty() {
            out.push(note(t!("Chưa ghép đôi thiết bị nào", "No paired devices")));
        }
        for d in &c.devices {
            let audio = matches!(d.kind, DeviceKind::Headphones | DeviceKind::Speaker);
            let mut buttons = vec![];
            if audio {
                let label = if d.connected { t!("Ngắt", "Disconnect") } else { t!("Kết nối", "Connect") };
                buttons.push(small_button(label, Action::Set(Set::BtConnect(d.id.clone(), !d.connected))));
            }
            buttons.push(small_button(t!("Quên", "Forget"), Action::Bt(Bt::Forget(d.id.clone()))));
            let (status, color) = match (d.connected, d.battery) {
                (true, Some(p @ 0..20)) => (tf!("Sắp hết · {p}%", "Low · {p}%"), WARN),
                (true, Some(p)) => (tf!("Đã nối · {p}%", "Connected · {p}%"), MUTED),
                (true, None) => (t!("Đã nối", "Connected").into(), MUTED),
                _ if audio => (t!("Chưa nối", "Offline").into(), MUTED),
                _ if matches!(d.kind, DeviceKind::Mouse | DeviceKind::Keyboard | DeviceKind::Gamepad) =>
                    (t!("Bật thiết bị để tự nối", "Turn on to reconnect").into(), MUTED),
                _ => (t!("Nối từ thiết bị hoặc Cài đặt", "Connect via device or Settings").into(), MUTED),
            };
            out.push(device(cx, d, text(status, 12.5, 500).color(color), row(buttons).gap(5.0)));
        }
        out.push(heading(t!("Thiết bị khác", "Other devices"), 14.0));
        if ui.scan_failed {
            out.push(note(t!("Không quét được. Kiểm tra Cài đặt.", "Scan unavailable. Check Settings.")));
        } else {
            out.push(note(t!("Đang quét… Bật chế độ ghép đôi trên thiết bị.", "Scanning… Put your device in pairing mode.")));
        }
        for d in &ui.nearby {
            let pair = Action::Bt(Bt::Pair(d.id.clone()));
            out.push(device(cx, d, text(t!("Có thể ghép đôi", "Available"), 12.5, 500).color(MUTED),
                small_button(t!("Ghép", "Pair"), pair.clone())).hover(HOVER).radius(10.0).button(&d.name, pair));
        }
    }
    out.push(below(small_button(t!("Cài đặt Bluetooth", "Bluetooth settings"), Action::Sys(Sys::SettingsBluetooth)), 12.0));
    out
}

fn device(cx: &Cx, d: &BtDevice, status: Node<Action>, buttons: Node<Action>) -> Node<Action> {
    row([
        round(cx, Key::at("bt-icon", &d.id), device_icon(d.kind), d.connected),
        col([ellipsis(&d.name, 14.0, 600).tip(&d.name), status]).grow(),
        buttons,
    ]).gap(9.0).h(Len::Px(50.0)).key(Key::at("bt-device", &d.id), Motion::Slide)
}

fn pairing(p: &Pending, serial: u64) -> Node<Action> {
    let mut kids = vec![row([
        icon(device_icon(p.device.kind), 20.0),
        ellipsis(&p.device.name, 15.0, 600).grow().tip(&p.device.name),
    ]).gap(9.0)];
    let info = match &p.step {
        Step::Waiting => t!("Đang ghép đôi…", "Pairing…"),
        Step::ConfirmForget => t!("Quên thiết bị này? Bạn sẽ cần ghép lại.", "Forget this device? You’ll need to pair again."),
        Step::Forgetting => t!("Đang quên thiết bị…", "Forgetting device…"),
        Step::Ask(Prompt::Compare(_)) => t!("Mã trên hai thiết bị có giống nhau?", "Do both devices show this code?"),
        Step::Ask(Prompt::Confirm) => t!("Ghép đôi với thiết bị này?", "Pair with this device?"),
        Step::Ask(Prompt::Display(_)) => t!("Bấm Ghép, rồi gõ mã này trên thiết bị.", "Select Pair, then type this code on the device."),
        Step::TypingOnDevice(_) => t!("Gõ mã trên thiết bị rồi nhấn Enter.", "Type this code on the device and press Enter."),
        Step::Ask(Prompt::Enter(_)) => t!("Nhập mã PIN của thiết bị (1 tới 16 chữ số).", "Enter the device PIN (1 to 16 digits)."),
    };
    kids.push(text(info, 13.0, 500).color(MUTED));
    match &p.step {
        Step::Ask(Prompt::Compare(code) | Prompt::Display(code)) | Step::TypingOnDevice(code) => {
            kids.push(row([text(&code.0, 26.0, 600)]).center().h(Len::Px(46.0)).bg(SHADE).radius(10.0));
        }
        Step::Ask(Prompt::Enter(pin)) => {
            let input = Node::new(Kind::Input {
                hint: t!("Mã PIN", "PIN").into(), style: TextStyle::new(15.0, 500),
                make: |s| Action::Bt(Bt::Typed(Secret(s))),
                live: Some(Live {
                    value: pin.0.clone(), turn: serial as u32,
                    typed: |s| Action::Bt(Bt::Typed(Secret(s))),
                    nav: |n| matches!(n, Nav::Enter { .. }).then_some(Action::Bt(Bt::Accept)),
                }),
                secret: true,
            }).grow().key(Key::at("bt-pin", serial), Motion::Slide);
            kids.push(row([input]).pad(10.0, 0.0, 10.0, 0.0).h(Len::Px(38.0)).bg(SHADE).radius(10.0));
        }
        _ => {}
    }
    let mut actions = vec![space()];
    if p.step != Step::Forgetting {
        actions.push(small_button(t!("Huỷ", "Cancel"), Action::Bt(Bt::Cancel)));
    }
    let label = match &p.step {
        Step::ConfirmForget => Some(t!("Quên", "Forget")),
        Step::Ask(Prompt::Enter(value)) if !(1..=16).contains(&value.0.len()) || !value.0.bytes().all(|b| b.is_ascii_digit()) => None,
        Step::Ask(_) => Some(t!("Ghép", "Pair")),
        _ => None,
    };
    if let Some(label) = label {
        actions.push(small_button(label, Action::Bt(Bt::Accept)).bg(WHITE.alpha(0.24)));
    }
    kids.push(row(actions).gap(8.0));
    tile(kids).gap(12.0)
}

// ---- Trang âm thanh ----

fn sound_presets(cx: &Cx, out: &mut Vec<Node<Action>>) {
    use pilune_core::presets::Do;
    let c = &cx.app.control;
    out.push(heading(t!("Cấu hình âm thanh", "Sound presets"), 15.));
    if c.sound.iter().flat_map(|s| &s.outputs).any(|o| o.active) {
        let input = Node::new(Kind::Input {
            hint: t!("Tên", "Name").into(), style: TextStyle::new(14., 500),
            make: |s| Action::Preset(Do::Name(s)),
            live: Some(Live {
                value: c.preset_name.clone(), turn: c.preset_turn,
                typed: |s| Action::Preset(Do::Name(s)),
                nav: |n| matches!(n, Nav::Enter { .. }).then_some(Action::Preset(Do::Save)),
            }),
            secret: false,
        }).grow().key(Key::at("preset-name", 0), Motion::Slide);
        let field = row([input]).pad(10., 0., 10., 0.).h(Len::Px(36.)).bg(SHADE).radius(10.).grow();
        out.push(row([field, small_button(t!("Lưu", "Save"), Action::Preset(Do::Save))]).gap(8.));
    }
    for p in &cx.app.saved.sound_presets {
        let sub = format!("{}% · {}", if p.muted { 0 } else { p.level }, p.device);
        let apply = col([tight(&p.name), text(sub, 12., 500).color(MUTED)])
            .pad(10., 6., 10., 6.).grow().radius(10.).hover(HOVER)
            .button(&p.name, Action::Set(Set::Preset(Box::new(p.clone()))));
        let remove = small_button(t!("Xoá", "Remove"), Action::Preset(Do::Remove(p.name.clone())));
        out.push(below(row([apply, remove]).gap(8.), 4.));
    }
}

fn sound(cx: &Cx) -> Vec<Node<Action>> {
    let vol = cx.app.volume;
    let shown = if vol.muted { 0 } else { vol.level };
    let line = row([
        main_volume(cx, 320.0),
        row([text(shown.to_string(), 13.0, 500).color(MUTED)]).justify(Align::End).w(Len::Px(24.0)),
    ])
    .gap(12.0);
    let mut out = vec![back(t!("Âm thanh", "Sound"), None), below(line, 14.0)];
    let Some(s) = &cx.app.control.sound else {
        out.push(below(note(t!("Chưa đọc được thiết bị âm thanh", "Audio devices unavailable")), 8.0));
        sound_presets(cx, &mut out);
        return out;
    };
    if !s.outputs.is_empty() {
        let rows = s.outputs.iter().map(|o| {
            (device_icon(o.kind), o.name.clone(), o.active, Action::Set(Set::Output(o.id.clone())))
        });
        out.push(heading(t!("Phát ra", "Output", "sound"), 15.0));
        out.push(choices(cx, "control-output", rows.collect()));
    }
    if !s.apps.is_empty() {
        out.push(heading(t!("Từng ứng dụng", "By app"), 15.0));
    }
    for a in &s.apps {
        let image = match &a.icon {
            Some(p) => pic(p, 21.0, 21.0),
            None => blank(21.0, 21.0),
        };
        let slider = Slider {
            name: tf!("Âm lượng {}", "{} volume", a.name),
            value: if a.muted { 0 } else { a.level },
            w: 150.0,
            slot: a.id,
            make: |slot, v| Action::Set(Set::AppVolume(slot, percent(v))),
        };
        out.push(mix(image, 11.0, &a.name, slider));
    }
    if let Some(m) = &s.mic {
        let image = if m.muted { "f-mic-off" } else { "f-mic" };
        let button = round_button(cx, t!("Bật micro", "Unmute mic"), image, !m.muted, Action::Set(Set::MicMute(!m.muted)));
        let slider = Slider {
            name: t!("Độ nhạy micro", "Mic sensitivity").into(),
            value: m.level,
            w: 150.0,
            slot: 0,
            make: |_, v| Action::Set(Set::MicVolume(percent(v))),
        };
        out.push(heading(t!("Micro", "Mic"), 15.0));
        out.push(mix(button, 7.0, &m.name, slider).pad(1.0, 0.0, 6.0, 0.0));
    }
    sound_presets(cx, &mut out);
    out
}

fn mix(image: Node<Action>, gap: f32, name: &str, slider: Slider) -> Node<Action> {
    let value = slider.value.to_string();
    row([
        row([image, ellipsis(name, 14.0, 600).w(Len::Px(112.0))]).gap(gap).grow(),
        slider.thin(),
        row([text(value, 14.0, 600)]).justify(Align::End).w(Len::Px(24.0)),
    ])
    .h(Len::Px(38.0))
    .gap(11.0)
    .pad(10.0, 0.0, 6.0, 0.0)
}

// ---- Trang màn hình ----

fn display(cx: &Cx) -> Vec<Node<Action>> {
    let mut out = vec![back(t!("Màn hình", "Display"), None)];
    let Some(d) = &cx.app.control.displays else {
        out.push(below(note(t!("Chưa đọc được màn hình", "Display unavailable")), 8.0));
        return out;
    };
    if let Some(now) = d.layout {
        let all = [Layout::Internal, Layout::Clone, Layout::Extend, Layout::External];
        let picked = all.iter().position(|l| *l == now).unwrap_or(2);
        let accent = cx.theme().accent;
        let mark = blank(83.0, 66.0).bg(accent).radius(15.0).key(Key::of("control-layout"), Motion::Stretch);
        let back = all.map(|_| blank(83.0, 66.0).bg(TILE).radius(15.0));
        let cells = all.iter().enumerate().map(|(i, l)| {
            let (image, name) = layout_name(*l, d.laptop);
            let on = i == picked;
            col([
                row([icon(image, 20.0).color(if on { BLACK } else { WHITE })]).justify(Align::Center),
                row([text(name, 12.0, 600).color(if on { BLACK } else { MUTED })]).justify(Align::Center),
            ])
            .size(83.0, 66.0)
            .gap(6.0)
            .justify(Align::Center)
            .radius(15.0)
            .button(name, Action::Set(Set::Layout(*l)))
        });
        let four = stack([
            row(Vec::from(back)).gap(8.0),
            row([mark]).pad(picked as f32 * 91.0, 0.0, 0.0, 0.0),
            row(cells.collect::<Vec<_>>()).gap(8.0),
        ]);
        out.push(below(four, 14.0));
    }
    for (i, s) in d.list.iter().enumerate() {
        out.push(below(screen(cx, s), if i == 0 && d.layout.is_none() { 14.0 } else { GAP }));
    }
    let dark = switch(cx, t!("Nền tối cho ứng dụng", "Dark mode for apps"), d.dark, Action::Set(Set::Dark(!d.dark)));
    let line = row([text(t!("Nền tối cho ứng dụng", "Dark mode for apps"), 14.0, 500).color(MUTED).grow(), dark]).h(Len::Px(32.0));
    out.push(below(line, 12.0));
    if d.list.iter().filter(|s| s.brightness.is_some()).nth(1).is_some() {
        let (name, on) = (t!("Chỉnh độ sáng mọi màn hình cùng lúc", "Change brightness on all displays"), cx.app.config.bar.one_brightness);
        let change = settings::Do::Put("bar".into(), "one_brightness".into(), Value::Bool(!on));
        out.push(row([text(name, 14.0, 500).color(MUTED).grow(), switch(cx, name, on, Action::Settings(change))]).h(Len::Px(32.0)));
    }
    out
}

fn screen(cx: &Cx, s: &Display) -> Node<Action> {
    let inner = FULL - 2.0 * INNER;
    let size = text(format!("{} × {}", s.w, s.h), 13.0, 600).color(MUTED);
    let mut kids = vec![row([text(screen_name(s.monitor), 14.0, 600), space(), size]).h(Len::Px(17.5))];
    if let Some(level) = s.brightness {
        kids.push(below(brightness(cx, s, level, inner), 9.0));
    }
    if s.rates.len() > 1 {
        let picked = s.rates.iter().position(|r| *r == s.hz).unwrap_or(s.rates.len() - 1);
        let all = s.rates.iter().map(|r| (None, format!("{r} Hz"), Action::Set(Set::Rate(s.monitor, *r))));
        let key = format!("control-rate/{}", s.monitor);
        kids.push(below(segments(&key, inner, 34.0, picked, all.collect()), GAP));
    }
    // Tần số vẫn như cũ nghĩa là Windows chưa đổi, hoặc không đổi được.
    if let Some(r) = cx.app.control.rate_checks.iter().find(|r| r.monitor == s.monitor && r.old != s.hz) {
        let left = r.until.saturating_sub(cx.app.now).div_ceil(1_000);
        let ask = text(tf!("Giữ {} Hz? Trở lại sau {left} giây", "Keep {} Hz? Revert in {left}s", s.hz), 13.0, 500).grow();
        let keep = small_button(t!("Giữ", "Keep"), Action::Set(Set::KeepRate(s.monitor)));
        kids.push(below(row([ask, keep]).h(Len::Px(28.0)).gap(GAP), GAP));
    }
    tile(kids)
}

// ---- Trang nguồn ----

fn power_page(cx: &Cx) -> Vec<Node<Action>> {
    let c = &cx.app.control;
    let mut out = vec![back(t!("Nguồn điện", "Power"), None)];
    if let Some(now) = c.power.mode {
        let rows = vec![
            ("f-leaf-one", t!("Tiết kiệm", "Saver").into(), now == PowerMode::Saver, Action::Set(Set::Mode(PowerMode::Saver))),
            ("f-scales", t!("Cân bằng", "Balanced").into(), now == PowerMode::Balanced, Action::Set(Set::Mode(PowerMode::Balanced))),
            (
                "f-rocket",
                t!("Hiệu suất", "Performance").into(),
                now == PowerMode::Performance,
                Action::Set(Set::Mode(PowerMode::Performance)),
            ),
        ];
        out.push(heading(t!("Chế độ", "Mode"), 14.0));
        out.push(choices(cx, "control-power-mode", rows));
    } else {
        out.push(below(note(t!("Chưa đọc được chế độ nguồn", "Power mode unavailable")), 8.0));
    }
    if c.plans.len() > 1 {
        let rows = c
            .plans
            .iter()
            .map(|p| ("f-flash", p.name.clone(), p.active, Action::Set(Set::PowerPlan(p.id.clone()))))
            .collect();
        out.push(heading(t!("Kế hoạch nguồn", "Power plans"), 15.0));
        out.push(choices(cx, "control-power-plan", rows));
    }
    let more = row([text(t!("Thêm cài đặt nguồn", "More power settings"), 14.0, 600)])
        .center()
        .h(Len::Px(36.0))
        .bg(WHITE.alpha(0.12))
        .hover(WHITE.alpha(0.18))
        .radius(12.0)
        .button(t!("Thêm cài đặt nguồn", "More power settings"), Action::Sys(Sys::SettingsPower));
    out.push(below(more, 14.0));
    out
}

// ---- Trang giữ máy thức ----

fn awake(cx: &Cx) -> Vec<Node<Action>> {
    let now = cx.app.control.awake;
    let hour = cx.app.unix() + 3_600;
    let mut rows = vec![("f-dismiss", t!("Tắt", "Off").to_string(), now == Awake::Off, Action::Awake(Awake::Off))];
    if cx.app.agents.is_some() {
        rows.push(("f-bot", t!("Tới khi agent xong", "Until agent finishes").into(), now == Awake::Agents, Action::Awake(Awake::Agents)));
    }
    let until = match now {
        Awake::Until(at) => tf!("Tới {}", "Until {}", fmt::reset_time(&cx.app.clock, &cx.app.config.clock, at)),
        _ => t!("1 giờ", "1 hour").into(),
    };
    rows.push(("f-timer", until, matches!(now, Awake::Until(_)), Action::Awake(Awake::Until(hour))));
    rows.push(("f-drink-coffee", t!("Tới khi tắt", "Until disabled").into(), now == Awake::Always, Action::Awake(Awake::Always)));
    vec![
        back(t!("Giữ máy thức", "Stay awake"), None),
        below(choices(cx, "control-awake", rows), 14.0),
        note(t!("Máy và màn hình không tự ngủ. Bấm nút Ngủ thì vẫn ngủ.", "Stops auto-sleep. You can still choose Sleep.")),
    ]
}

#[test]
fn wifi_location_pictures() {
    use pilune_ui::{Ink, hit, paint, sample_pic, save_png};
    if std::env::var_os("PILUNE_OUT").is_some() {
        if let Ok(lang) = std::env::var("PILUNE_WIFI_LANG") {
            pilune_core::lang::set_english(lang == "en");
        } else {
            for lang in ["vi", "en"] {
                assert!(std::process::Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", "view::control::wifi_location_pictures"])
                    .env("PILUNE_WIFI_LANG", lang).status().unwrap().success());
            }
            return;
        }
    }
    let ink = Ink::new().unwrap();
    let mut app = pilune_core::sample::control(&|name| sample_pic(&ink, name), ControlPage::Wifi);
    let wifi = app.control.wifi.as_mut().unwrap();
    wifi.issue = Some(WifiIssue::Location);
    wifi.others.clear();
    wifi.name = None;
    wifi.locked = None;
    wifi.about = Some(Box::default());
    let cx = Cx::new(&app, 0, &ink);
    let node = control(&cx, ControlPage::Wifi).color(WHITE);
    let laid = layout(&ink, &node, W, f32::INFINITY);
    let targets = hit::build(&node, &laid, (0., 0.), &Default::default());
    assert!(targets.targets.iter().any(|t| t.on.iter().any(|(_, cmd)| *cmd == Action::Sys(Sys::SettingsLocation))));
    if let Some(dir) = std::env::var_os("PILUNE_OUT") {
        let lang = if pilune_core::lang::english() { "en" } else { "vi" };
        save_png(&paint(&ink, &node, &laid, 2.), &std::path::Path::new(&dir).join(format!("wifi-location-{lang}.png"))).unwrap();
    }
}
