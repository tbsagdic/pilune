//! Ngữ cảnh dựng giao diện và các mảnh dùng chung cho thanh, pill, bảng và thẻ.

pub mod ask;
pub mod bar;
pub mod billing;
pub mod cards;
mod coding;
pub mod control;
mod library;
pub mod drawer;
pub(crate) mod desktop;
mod lyrics;
mod notice_pick;
pub use lyrics::lyrics;
mod math;
pub mod panel;
pub mod picker;
pub mod pill;
pub(crate) mod voice;
mod procs;
pub mod term;
pub mod settings;
pub mod snap;
mod sounds;
pub mod sort;
pub mod start;
pub mod switch;
pub mod taskmgr;
mod widget;

use pilune_core::app::App;
use pilune_core::color::{BLACK, Color, Theme, WHITE};
use pilune_core::config::{Edge, Shape};
use pilune_core::data::{MonitorId, Net, Tool, TrayIcon, Volume};
use pilune_core::msg::Action;
use pilune_ui::Ink;
use pilune_ui::node::{Align, Key, Kind, Len, Motion, Node, icon, pic, row, stack, text};

pub(crate) use bar::{bar_wheel, dock_height, free_sides};
pub use bar::{ARROW, BELL, Cluster, DOCK_H, apps_limit, bar, cluster, dock_pointer, lyric_room, movable, notch_bar, tray_key};
pub use cards::{card, menu, quotas};
pub use control::control;
pub use drawer::{BODY_KEY, panel_width};
pub use panel::{PANEL_RAD, PANEL_W, panel};
pub use pill::{LYRIC_W, NOTCH_RADIUS, SHOULDER_SZ, TUCKED, pill, pill_body, shoulders};
pub use start::{START_SEARCH_W, START_W, start, start_width};
pub use switch::switch;

/// Thông tin cần thiết để dựng cây giao diện cho một màn hình.
#[derive(Clone, Copy)]
pub struct Cx<'a> {
    pub app: &'a App,
    pub monitor: MonitorId,
    pub ink: &'a Ink,
    /// Độ cao tỉ lệ `0..=1` của bốn cột sóng nhạc; mặc định `1.0`.
    pub wave: [f32; 4],
    /// Chỗ của chuột trên hàng app, tính từ mép trái của ô đầu tiên lúc các icon đang ở cỡ thường.
    pub pointer: Option<f32>,
    /// Icon dưới chuột chỉ được to tới đây để hàng app không tràn chỗ, xem [`dock_pointer`].
    pub zoom: f32,
    /// Pill hiện lời bài hát được rộng tới đây mà không đẩy mất cụm nào, xem [`lyric_room`].
    pub lyric_room: f32,
    /// Số ô app tối đa trên thanh cho bề rộng hiện tại; `None` thì tự tính từ bề rộng màn hình.
    pub apps_cap: Option<usize>,
    pub preview_width: Option<f32>,
    /// Width reserved in the widget order and its resulting position on the bar.
    pub inline_width: Option<f32>,
    pub start_slot: Option<pilune_ui::RectF>,
    pub pill_slot: Option<pilune_ui::RectF>,
    /// Too little room for every cluster: the corner shows only the time.
    /// See [`bar::make_room`].
    pub tight: bool,
    /// Phần đang vẽ nằm ở mép dưới màn hình. Mặc định là mép của thanh, xem [`Cx::for_pill`].
    pub edge: Edge,
    /// Mặt vẽ bìa album động đang sẵn sàng cho bảng chính (`None` trên pill thu gọn và pill giả lập).
    pub video: Option<&'a pilune_ui::Surface>,
    pub art: Option<&'a pilune_ui::Surface>,
}

static FALLBACK_THEME: Theme = Theme {
    accent: Color::rgb(0x8ab4ff),
    accent_light: Color::rgb(0xbbd4ff),
    top: Color::rgb(0x202020),
    deep: Color::rgb(0x101010),
    backdrop: None,
    strip: None,
    thumb: None,
    surface: pilune_core::color::Surface::WALLPAPER_DEFAULT,
};

impl<'a> Cx<'a> {
    pub fn new(app: &'a App, monitor: MonitorId, ink: &'a Ink) -> Self {
        Self { app, monitor, ink, wave: [1.0; 4], pointer: None, zoom: f32::INFINITY, lyric_room: LYRIC_W, apps_cap: None, preview_width: None, inline_width: None, start_slot: None, pill_slot: None, tight: false, edge: app.bar_edge(monitor), video: None, art: None }
    }

    pub fn thickness(&self) -> f32 {
        if self.edge.vertical() { f32::from(self.app.side_width()) } else { self.app.bar_height() }
    }

    pub fn bar_gap(&self) -> f32 {
        if self.notch() { 0. } else { f32::from(self.app.bar_style(true)) }
    }

    /// From the outer clusters to the left and right screen edges.
    pub fn side_gap(&self) -> f32 {
        if self.notch() { 8.0 } else { self.app.bar_side_gap() }
    }

    /// Dáng Notch: thanh dính liền mép màn hình, ở dưới thì là hình lật lại của ở trên.
    pub fn notch(&self) -> bool {
        self.app.config.pill.shape == Shape::Notch
    }

    pub fn below(&self) -> bool {
        self.edge == Edge::Bottom
    }

    /// Ngữ cảnh để vẽ pill và những gì bung ra từ nó.
    pub fn for_pill(&self) -> Self {
        Self { edge: self.app.config.pill_at(self.app.bar_edge(self.monitor)), ..*self }
    }

    /// Pill nằm ở mép kia của màn hình, không ở giữa thanh.
    pub fn apart(&self) -> bool {
        self.app.apart_on(self.monitor)
    }

    /// A side-aligned pill leaves one continuous row for bar clusters.
    pub fn joined_row(&self) -> bool {
        self.apart() || self.inline_width.is_some() || self.app.config.pill.alignment != pilune_core::config::PillAlignment::Center
    }

    /// The app's icon at `size`, drawn from the source that stays sharp on this display.
    pub fn app_pic(&self, entry: &pilune_core::data::AppEntry, size: f32) -> Option<Node<Action>> {
        let scale = self.app.monitors.get(self.monitor).map_or(1.0, |m| m.scale);
        self.app.icon_at(entry, size * scale).map(|p| pic(p, size, size))
    }

    pub fn notice_pic(&self, n: &pilune_core::data::Notice, size: f32) -> Option<Node<Action>> {
        n.icon.as_ref().or_else(|| self.app.app_icon(&n.app_id)).map(|p| pic(p, size, size))
            .or_else(|| self.named_pic(&n.app, size))
    }

    pub fn named_pic(&self, name: &str, size: f32) -> Option<Node<Action>> {
        self.app.apps.iter().filter(|a| !name.is_empty() && a.name.eq_ignore_ascii_case(name))
            .find_map(|a| self.app_pic(a, size))
    }

    pub fn screen_w(&self) -> f32 {
        self.app.monitors.get(self.monitor).map_or(1920.0, |m| m.rect.w as f32 / m.scale)
    }

    pub fn screen_h(&self) -> f32 {
        self.app.monitors.get(self.monitor).map_or(1080.0, |m| m.rect.h as f32 / m.scale)
    }

    pub fn theme(&self) -> &Theme {
        self.app.themes.get(self.monitor).unwrap_or(&FALLBACK_THEME)
    }

    pub fn glass(&self) -> bool {
        self.app.glass()
    }
}

/// Tính khoá FNV-1a trong ngữ cảnh `const`, trùng hoàn toàn với [`Key::of`].
pub(crate) const fn key_const(name: &str) -> Key {
    let bytes = name.as_bytes();
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    let mut i = 0;
    while i < bytes.len() {
        h = (h ^ bytes[i] as u64).wrapping_mul(0x0000_0100_0000_01b3);
        i += 1;
    }
    Key(h)
}

/// Bỏ ký tự xuống dòng, gộp thành một dòng để không làm vỡ hàng.
pub fn single_line(s: &str) -> String {
    if !s.contains(['\n', '\r']) {
        return s.to_string();
    }
    s.split(['\r', '\n'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Một dòng chữ tự co gọn và cắt bằng dấu ba chấm khi thiếu chỗ.
pub fn ellipsis(s: impl AsRef<str>, size: f32, weight: u32) -> Node<Action> {
    text(single_line(s.as_ref()), size, weight)
}

/// Give ordinary buttons a press layer without changing layout or using translated labels as IDs.
/// Keep explicit keys, custom hover colours and controls that opt out of press feedback.
fn button_feedback(node: &mut Node<Action>, scope: Option<&str>) {
    // Long lists use the shared hover plate for press feedback instead of a surface per row.
    fn visit(n: &mut Node<Action>, scope: Option<&str>, index: &mut usize) {
        if n.press < 1.0 {
            n.hover.get_or_insert(WHITE.alpha(0.07));
            if n.key.is_none() && let Some(scope) = scope {
                n.key = Some(Key::at(scope, *index));
                n.motion = Motion::Jump;
            }
            *index += 1;
        }
        if let Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids) = &mut n.kind {
            for child in kids {
                visit(child, scope, index);
            }
        }
    }
    visit(node, scope, &mut 0);
}

/// Nút nhỏ dùng chung (kiểu `.sm`, cao 28 px, bo 9 px).
pub fn small_button(label: impl Into<String>, action: Action) -> Node<Action> {
    let label = label.into();
    row([text(&label, 13.0, 600)])
        .h(Len::Px(28.0))
        .pad(11.0, 0.0, 11.0, 0.0)
        .bg(WHITE.alpha(0.12))
        .hover(WHITE.alpha(0.18))
        .radius(9.0)
        .center()
        .button(label, action)
}

/// `None` when the text is empty or too long for a phone to read from the screen.
pub(crate) fn qr_code(text: &str, side: f32) -> Option<Node<Action>> {
    let code = pilune_core::qr::encode(text)?;
    Some(Node::new(Kind::Shape(pilune_ui::node::Shape::Qr(code))).size(side, side).radius(12.0))
}

/// Nút icon vuông nhỏ 28×28 px (kiểu `.sm.sq1`).
pub fn icon_button(
    name: &'static str,
    icon_size: f32,
    label: impl Into<String>,
    action: Action,
) -> Node<Action> {
    row([icon(name, icon_size)])
        .size(28.0, 28.0)
        .bg(WHITE.alpha(0.12))
        .hover(WHITE.alpha(0.18))
        .radius(9.0)
        .center()
        .button(label, action)
}

/// Tên icon theo công cụ AI. Logo chỉ có một màu thì dùng bản `m-` để tô theo nền.
pub fn tool_icon(tool: Tool) -> &'static str {
    match tool {
        Tool::Claude => "i-claude",
        Tool::Codex => "i-codex",
        Tool::Antigravity => "i-antigravity",
        Tool::Cursor => "m-cursor",
        Tool::CommandCode => "m-commandcode",
        Tool::OpenCode => "i-opencode",
        Tool::Other => "f-bot",
    }
}

/// Logo công cụ AI không có khung nền (dùng trên thanh và pill).
pub fn tool_logo(tool: Tool, size: f32) -> Node<Action> {
    let name = tool_icon(tool);
    let n = icon(name, size);
    if name.starts_with("i-") { n } else { n.color(WHITE) }
}

/// Logo công cụ AI nằm trong ô bo góc (kiểu `.lg` 27 px hoặc `.lg.xl` 38 px dùng cho bảng và thẻ).
pub fn tool_badge(tool: Tool, large: bool) -> Node<Action> {
    let (box_sz, rad, ic_sz) = if large { (38.0, 11.0, 25.0) } else { (27.0, 8.0, 19.0) };
    let (bg, inner) = match tool {
        Tool::Claude => (Color::rgb(0xd97757), icon("m-claude", ic_sz).color(WHITE)),
        Tool::Other => (WHITE.alpha(0.12), icon("f-bot", ic_sz).color(WHITE)),
        Tool::Cursor | Tool::CommandCode => (WHITE, icon(tool_icon(tool), ic_sz).color(BLACK)),
        _ => (WHITE, icon(tool_icon(tool), ic_sz)),
    };
    row([inner]).size(box_sz, box_sz).bg(bg).radius(rad).center()
}

/// The red bubble with the number of new messages, and its width.
fn count_bubble(count: usize) -> (Node<Action>, f32) {
    let (label, w) = match count {
        0..=9 => (count.to_string(), 14.0),
        10..=99 => (count.to_string(), 19.0),
        _ => ("99+".into(), 25.0),
    };
    (row([text(label, 10.0, 700).color(WHITE)]).size(w, 14.0).radius(7.0).bg(NEW_MARK).center(), w)
}

/// An icon with the number of new messages in its upper right corner. Takes [`NEW_MARK_ROOM`] more each way.
pub(crate) fn with_count(image: Node<Action>, size: f32, count: usize) -> Node<Action> {
    let side = size + NEW_MARK_ROOM;
    stack([
        row([image]).size(side, side).justify(Align::Center).align(Align::Center),
        row([count_bubble(count).0]).size(side, side).justify(Align::End).align(Align::Start),
    ])
    .size(side, side)
}

/// The same in a row of the bar: the bubble sticks out to the right, so that a long number leaves the icon visible.
pub(crate) fn with_count_beside(image: Node<Action>, size: f32, count: usize) -> Node<Action> {
    let (bubble, wide) = count_bubble(count);
    let (w, h) = (size + wide - 7.0, size + NEW_MARK_ROOM);
    stack([
        row([image]).size(w, h).justify(Align::Start).align(Align::Center),
        row([bubble]).size(w, h).justify(Align::End).align(Align::Start),
    ])
    .size(w, h)
}

#[test]
fn missing_tray_bitmap_has_a_visible_fallback() {
    let item = TrayIcon {
        id: 1, key: "discord.exe:1".into(), app: "Discord".into(),
        tip: String::new(), icon: None, can_kill: false,
    };
    assert!(!matches!(tray_image(&item, 20.).kind, Kind::Space));
}

pub(crate) const NEW_MARK_ROOM: f32 = 8.0;
/// Deeper than `BAD`, so that the white number on it is easy to see.
pub(crate) const NEW_MARK: Color = Color::rgb(0xe5322d);

/// Keep small images at native size. A failed copy must still leave a visible target.
pub(crate) fn tray_image(t: &TrayIcon, max: f32) -> Node<Action> {
    let Some(p) = &t.icon else {
        let initial = t.app.trim().chars().chain(t.tip.trim().chars()).next().unwrap_or('?');
        return row([text(initial.to_string(), max * 0.7, 700)]).size(max, max).center().bg(WHITE.alpha(0.16)).radius(5.);
    };
    let (w, h) = (p.0.w as f32, p.0.h as f32);
    let s = (max / w).min(max / h).min(1.0);
    pic(p, w * s, h * s).color(WHITE)
}

/// Icon mạng theo trạng thái và số vạch sóng Wi-Fi.
pub fn wifi_icon(net: Net) -> &'static str {
    match net {
        Net::Wifi(4..) => "f-wifi-1",
        Net::Wifi(3) => "f-wifi-2",
        Net::Wifi(2) => "f-wifi-3",
        Net::Wifi(0..=1) => "f-wifi-4",
        Net::Ethernet => "f-globe",
        Net::Airplane => "f-airplane",
        Net::Offline => "f-wifi-off",
    }
}

/// Icon loa theo mức âm lượng và trạng thái tắt tiếng.
pub fn speaker_icon(vol: Volume) -> &'static str {
    if vol.muted || vol.level == 0 {
        "f-speaker-mute"
    } else if vol.level < 40 {
        "f-speaker-1"
    } else {
        "f-speaker-2"
    }
}

/// Tách từng chữ số thành một nút có khoá với [`Motion::Roll`] để chỉ chữ số đổi mới trượt.
pub(crate) fn digits(prefix: &str, s: &str, size: f32, weight: u32, color: Color) -> Node<Action> {
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let nodes: Vec<Node<Action>> = chars
        .into_iter()
        .enumerate()
        .map(|(i, ch)| {
            let n = text(ch.to_string(), size, weight).color(color);
            if ch == ' ' { return n.w(Len::Px(size * 0.25)); }
            if ch.is_ascii_digit() {
                // Đánh chỉ số từ phải sang trái để hàng đơn vị giữ khoá khi số tăng/giảm chữ số.
                n.key(Key::at(prefix, len - 1 - i), Motion::Roll)
            } else {
                n
            }
        })
        .collect();
    row(nodes).gap(0.0)
}

