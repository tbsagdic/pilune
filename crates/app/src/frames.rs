//! Đặt thanh, pill, bảng, thẻ và menu vào màn hình. Hàm thuần: cùng trạng thái thì ra cùng danh sách khung.

use pilune_core::t;
use pilune_core::color::{BLACK, Color, WHITE, adjust_chroma};
use pilune_core::config::Edge;
use pilune_core::data::TodoPin;
use pilune_core::msg::{Action, Card, Menu, Page, Place};
use pilune_core::settings;
use pilune_ui::node::{Fill, Gesture, Key, Kind, Len, Lens, Motion, Node, Shape as UiShape, row, shape, stack};
use pilune_ui::{Frame, Laid, RectF, Shadow, layout};

use crate::view::{self, Cluster, Cx};

const CLEAR: Fill = Fill::Color(BLACK.alpha(0.0));
const EDGE: f32 = 14.0;

fn bar_shadow(cx: &Cx) -> Shadow {
    match cx.app.bar_style(false) {
        0 => Shadow::None,
        18 => Shadow::Small,
        percent => Shadow::Bar(percent),
    }
}

/// Mọi chỗ đứng được tính như khi thanh ở trên, thanh ở dưới thì lật lại qua giữa màn hình.
fn at_edge(cx: &Cx, r: RectF) -> RectF {
    if cx.below() { RectF { y: cx.screen_h() - r.y - r.h, ..r } } else { r }
}

/// Góc bo của khung dính mép màn hình: chỉ bo hai góc phía trong.
fn against_edge(cx: &Cx, r: f32) -> [f32; 4] {
    if cx.below() { [r, r, 0.0, 0.0] } else { [0.0, 0.0, r, r] }
}

pub(crate) fn widget_hint(cx: &Cx, [x, y]: [f32; 2], label: &str, target: Option<(RectF, Option<RectF>)>) -> Vec<Frame<Action>> {
    use pilune_ui::node::text;
    let light = cx.theme().surface.light;
    let (bg, ink) = if light { (Color::rgb(0xf9fafc), Color::rgb(0x161923)) } else { (Color::rgb(0x191c23), WHITE) };
    let accent = cx.theme().accent;
    let mut frames = Vec::with_capacity(3);
    if let Some((r, gap)) = target {
        let radius = (r.h.min(r.w) * 0.32).min(20.);
        let ring = shape(UiShape::Edge { width: 2., value: 1., color: accent }, Len::Fill(1.), Len::Fill(1.)).radius(radius);
        frames.push(frame(Key::of("landing"), r, stack([ring]).size(r.w, r.h).radius(radius).bg(accent.alpha(0.16))));
        if let Some(g) = gap {
            frames.push(frame(Key::of("gap"), g, row([]).size(g.w, g.h).radius(1.5).bg(accent)));
        }
    }
    let n = row([text(label, 13., 600).color(ink)]).pad(14., 8., 14., 8.).center().radius(16.).bg(bg);
    let mut r = layout(cx.ink, &n, cx.screen_w() - 16., 100.).rect;
    r.x = (x - r.w / 2.).clamp(8., (cx.screen_w() - r.w - 8.).max(8.));
    r.y = if y > r.h + 32. { y - r.h - 20. } else { y + 24. };
    frames.push(Frame { shadow: Shadow::Small, radius: [16.; 4], ..frame(Key::of("drop-label"), r, n) });
    frames
}

pub(crate) fn shot_flight(pic: pilune_core::data::Pic, at: [i32; 2], screen: &pilune_core::data::MonitorInfo, to: RectF) -> Frame<Action> {
    let r = screen.rect;
    let scale = screen.scale;
    let (width, height) = (r.w as f32 / scale, r.h as f32 / scale);
    let aspect = (pic.0.w as f32 / pic.0.h.max(1) as f32).clamp(0.35, 3.);
    let w = 192_f32.min(width / 3.).min(aspect * (height / 3.).min(144.));
    let h = w / aspect;
    let x = ((at[0] - r.x) as f32 / scale - w * 0.5).clamp(0., width - w);
    let y = ((at[1] - r.y) as f32 / scale - h * 0.5).clamp(0., height - h);
    Frame {
        from: Some(RectF { x, y, w, h }),
        fill: Fill::Pic(pic),
        shadow: Shadow::Small,
        radius: [7.; 4],
        ..frame(Key::of("shot-flight"), to, row([]))
    }
}

#[test]
fn shot_flight_stays_on_the_scaled_monitor_and_lands_on_the_thumbnail() {
    use pilune_core::data::{Bitmap, MonitorInfo, Rect};
    let monitor = MonitorInfo { rect: Rect { x: -1800, y: -300, w: 1800, h: 1200 }, scale: 1.5, hz: 60 };
    let to = RectF { x: 550., y: 4., w: 48., h: 26. };
    let pic = Bitmap { w: 3, h: 2, px: vec![255; 24] }.shrunk(3);
    for at in [[-1800, -300], [-900, 300], [-1, 899]] {
        let frame = shot_flight(pic.clone(), at, &monitor, to);
        let from = frame.from.unwrap();
        assert!(from.x >= 0. && from.y >= 0. && from.x + from.w <= 1200. && from.y + from.h <= 800.);
        assert!(from.w > to.w && from.h > to.h);
        assert_eq!(frame.rect, to);
        if at == [-900, 300] { assert_eq!((from.x + from.w / 2., from.y + from.h / 2.), (600., 400.)); }
    }
}

fn frame(id: Key, rect: RectF, content: Node<Action>) -> Frame<Action> {
    Frame {
        id,
        rect,
        radius: [0.0; 4],
        fill: CLEAR,
        shadow: Shadow::None,
        background_opacity: 1.,
        opacity: 1.0,
        from: None,
        into: None,
        content,
        enter: None,
        leave: None,
    }
}

/// Khi bật kính mờ, đổi nền đặc thành `Fill::Glass` phủ màu tối của theme theo ba thanh kéo kính mờ
/// (mặc định 0,62–0,68 để chữ trắng luôn đạt tương phản >= 4,5 kể cả trên nền trắng hoàn toàn phía sau).
pub fn glass_fill(cx: &Cx, fill: Fill) -> Fill {
    tinted_glass(cx, fill, None)
}

fn tinted_glass(cx: &Cx, fill: Fill, album: Option<(Color, Color)>) -> Fill {
    // Tránh yêu cầu DWM lấy mẫu nền game khi vừa chuyển từ independent flip sang ghép hình.
    if !cx.glass() || is_clear(&fill) || cx.app.fullscreen.get(cx.monitor) == Some(&true) {
        return fill;
    }
    glass_tint(cx.theme(), fill, album)
}

pub(crate) fn glass_tint(t: &pilune_core::color::Theme, fill: Fill, album: Option<(Color, Color)>) -> Fill {
    let tune = t.surface.glass;
    let mut base_a = tune.wash_alpha();
    let chroma = tune.chroma_scale();
    let tone = |c: Color| {
        if (chroma - 1.0).abs() < 0.01 { c } else { adjust_chroma(c, chroma) }
    };
    let (top, deep) = album.unwrap_or((t.top, t.deep));
    let top_c = tone(top);
    let deep_c = tone(deep);
    if album.is_none() && t.surface.light {
        // Even a black backdrop must leave enough light for secondary ink.
        base_a = 0.72 + f32::from(tune.opacity.min(100)) * 0.0024;
    } else if album.is_none() {
        // Dark glass must still work on a white document. Leave the previous
        // opacity untouched whenever both endpoints already meet the target.
        let readable = |a: f32| [top_c, deep_c].into_iter().all(|c| {
            pilune_core::look::bg_contrast_ok(pilune_core::look::blend_over(c.alpha(a), WHITE))
        });
        if !readable(base_a) {
            let mut hi = 1.;
            for _ in 0..8 {
                let mid = (base_a + hi) * 0.5;
                if readable(mid) { hi = mid; } else { base_a = mid; }
            }
            base_a = hi;
        }
    } else {
        // Bound every sRGB channel against white so the entire gradient, not just
        // its stops, stays dark enough for white text even on a bright desktop.
        let max_channel = |c: Color| c.r.max(c.g).max(c.b);
        let peak = max_channel(top_c).max(max_channel(deep_c));
        let floor = (255. - 115.) / (255. - f32::from(peak)).max(1.);
        base_a = base_a.max(floor.min(1.));
    }
    let tint = match fill {
        Fill::Down(_) => Fill::Down(vec![
            (0.0, top_c.alpha((base_a + 0.06).min(1.0))),
            (210.0, deep_c.alpha(base_a)),
        ]),
        Fill::Fade(_) => Fill::Fade(vec![
            (0.0, top_c.alpha((base_a + 0.04).min(1.0))),
            (1.0, deep_c.alpha(base_a)),
        ]),
        Fill::Color(_) | Fill::Pic(_) => Fill::Color(deep_c.alpha(base_a)),
        Fill::Glass(_) | Fill::Lens(..) | Fill::Mica(..) => return fill,
    };
    Fill::Glass(Box::new(tint))
}

/// Nhân hệ số bo góc khung; hình tròn và viên thuốc (`r >= min(w, h) / 2`) luôn giữ tròn.
pub fn scale_frame_radius(r: RectF, rad: [f32; 4], factor: f32) -> [f32; 4] {
    if (factor - 1.0).abs() < 0.001 {
        return rad;
    }
    let half = (r.w * 0.5).min(r.h * 0.5);
    rad.map(|v| if v > 0.0 && v < half - 0.5 { (v * factor).min(half) } else { v })
}

fn scale_node_radii(n: &mut Node<Action>, l: &Laid, factor: f32) {
    let half = (l.rect.w * 0.5).min(l.rect.h * 0.5);
    if n.radius > 0.0 && n.radius < half - 0.5 {
        n.radius = (n.radius * factor).min(half);
    }
    if let Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids) = &mut n.kind {
        for (c, cl) in kids.iter_mut().zip(&l.kids) {
            scale_node_radii(c, cl, factor);
        }
    }
}

/// Only template images opt in. Never recolor multicolor tray icons or application artwork.
fn dark_template(pic: &mut pilune_core::data::Pic) {
    use pilune_core::data::{Bitmap, Pic};
    use std::sync::{Arc, Weak};
    type Cache = std::collections::VecDeque<(Weak<Bitmap>, Option<Pic>)>;
    thread_local! { static CACHE: std::cell::RefCell<Cache> = const { std::cell::RefCell::new(Cache::new()) }; }
    if pic.0.px.len() > 256 * 256 * 4 { return; }
    CACHE.with_borrow_mut(|cache| {
        if let Some((_, value)) = cache.iter().find(|(src, _)| src.as_ptr() == Arc::as_ptr(&pic.0)) {
            if let Some(p) = value { *pic = p.clone(); }
            return;
        }
        let template = pic.0.px.as_chunks::<4>().0.iter().all(|&[b,g,r,a]| {
            a < 12 || (b.min(g).min(r) >= a.saturating_sub(12))
        });
        let result = template.then(|| {
            let mut px = pic.0.px.clone();
            for p in px.as_chunks_mut::<4>().0 {
                let a = u16::from(p[3]);
                for (dst, v) in p[..3].iter_mut().zip([37u16, 27, 21]) { *dst = (a * v / 255) as u8; }
            }
            Pic(Arc::new(Bitmap { w: pic.0.w, h: pic.0.h, px }))
        });
        if cache.len() >= 48 { cache.pop_front(); }
        cache.push_back((Arc::downgrade(&pic.0), result.clone()));
        if let Some(p) = result { *pic = p; }
    });
}

/// Resolve semantic colors once, before the tree is shared by the painter and compositor.
/// Keep picture pixels, terminal cells, and opaque swatches in their original color space.
pub(crate) fn light_content<A>(node: &mut Node<A>) {
    dark_ink(node, true, BLACK);
}

// Transparent bars can also request dark ink in the dark theme.
// Preserve their existing wallpaper-dependent palette.
pub(crate) fn dark_ink<A>(node: &mut Node<A>, light_theme: bool, accent: Color) {
    use pilune_core::color::{BAD, INFO, LIGHT_INK, OK, WARN};

    fn ink(c: Color, light_theme: bool) -> Color {
        let base = c.alpha(1.);
        let color = if base == WHITE { LIGHT_INK }
            else if base == BLACK || base == crate::view::control::ON_WHITE { WHITE }
            else if base == OK { Color::rgb(0x00633f) }
            else if base == WARN { Color::rgb(0x854200) }
            else if base == BAD { Color::rgb(0xb22530) }
            else if base == INFO { Color::rgb(0x005b9e) }
            else if light_theme && pilune_core::look::luminance(base) > 0.38 {
                pilune_core::color::mix_color(base, BLACK, 0.48)
            } else { return c };
        let alpha = if light_theme && c.a > 0. { c.a.max(if color == WHITE { 0.82 } else { 0.74 }) }
            else if (0.4..0.8).contains(&c.a) { c.a.max(0.72) }
            else { c.a };
        color.alpha(alpha)
    }

    fn fill(c: Color, light_theme: bool) -> Color {
        if c.alpha(1.) == WHITE && c.a < 0.9 {
            if c == pilune_core::color::TILE { WHITE.alpha(0.64) }
            else if c == pilune_core::color::TILE2 { LIGHT_INK.alpha(0.052) }
            else { LIGHT_INK.alpha((c.a * 0.68).min(if light_theme { 0.22 } else { 1. })) }
        } else if c.alpha(1.) == BLACK && c.a < if light_theme { 0.65 } else { 0.5 } {
            LIGHT_INK.alpha(c.a * 0.32)
        } else {
            c
        }
    }

    fn resolve<A>(n: &mut Node<A>, inherited: Color, in_control: bool, light_theme: bool, accent: Color) {
        if n.own_ink {
            n.color.get_or_insert(WHITE);
            return;
        }
        let ink = |c| ink(c, light_theme);
        let fill = |c| fill(c, light_theme);
        let in_control = light_theme && (in_control || n.drag.is_some()
            || matches!(n.control, pilune_ui::node::Control::Toggle(_)));
        // Muted buttons still need legible captions against paper.
        if light_theme && !n.on.is_empty() && (0.3..0.9).contains(&n.opacity) {
            n.opacity = 0.9;
        }
        let mut fg = n.color.map_or(inherited, |c| {
            if inherited == WHITE && c.alpha(1.) == WHITE { c } else { ink(c) }
        });
        if let Kind::Pic(p) = &mut n.kind && n.color == Some(WHITE) { dark_template(p); }
        if let Some(Fill::Color(c)) = &mut n.fill {
            if c.a >= 0.65 && !matches!(n.kind, Kind::Space) {
                fg = if pilune_core::look::luminance(*c) < 0.16 { WHITE } else { LIGHT_INK };
            }
            // Sliders and switches share a pale rail and a white thumb.
            // An inset rim separates the thumb from both the rail and paper.
            if in_control && matches!(n.kind, Kind::Space) {
                if n.w == n.h && *c == WHITE {
                    n.kind = Kind::Shape(UiShape::Edge { width: 1.5, value: 1., color: accent });
                    n.color = None;
                    return;
                }
                if c.alpha(1.) == WHITE && (0.15..=0.2).contains(&c.a) {
                    *c = LIGHT_INK.alpha(0.16);
                    if matches!(n.h, Len::Px(h) if h > 20.) {
                        n.kind = Kind::Shape(UiShape::Edge { width: 1.25, value: 1., color: Color::rgb(0x646c78) });
                    }
                    return;
                }
            }
            *c = if in_control && matches!(n.kind, Kind::Space) && c.a == 1.
                && matches!(n.h, Len::Px(h) if h <= 6.)
            {
                accent
            } else if matches!(n.kind, Kind::Space) && n.color == Some(*c) {
                ink(*c)
            } else {
                fill(*c)
            };
        }
        if n.color.is_some() || fg != inherited || matches!(n.kind, Kind::Input { .. }) {
            n.color = Some(fg);
        }
        n.hover = n.hover.map(|c| if c.alpha(1.) == WHITE {
            LIGHT_INK.alpha((c.a * 0.62).min(0.15))
        } else { c });
        match &mut n.kind {
            Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids) => {
                for child in kids { resolve(child, fg, in_control, light_theme, accent); }
            }
            Kind::Shape(UiShape::Ring { color, track, .. } | UiShape::Bar { color, track, .. }) => {
                *color = if light_theme && *color == WHITE { accent } else { ink(*color) };
                *track = fill(*track);
            }
            Kind::Shape(UiShape::Dots { color, track, today, .. }) => {
                *color = ink(*color);
                *track = fill(*track);
                *today = ink(*today);
            }
            Kind::Shape(UiShape::Line { color, area, .. }) => {
                *color = ink(*color);
                *area = area.map(fill);
            }
            // Decorative outlines should remain subtler than glyphs.
            Kind::Shape(UiShape::Edge { color, .. }) => {
                let mapped = ink(*color);
                *color = if light_theme { mapped.alpha(color.a) } else { mapped };
            }
            _ => {}
        }
    }
    node.color.get_or_insert(WHITE);
    resolve(node, LIGHT_INK, false, light_theme, accent);
}

/// Áp hệ số bo góc chung và viền mảnh 1 px tại một điểm duy nhất khi dựng khung.
fn decorate(cx: &Cx, f: Frame<Action>, allow_border: bool) -> Frame<Action> {
    decorate_frame(cx, f, allow_border, cx.theme().surface.light)
}

// Only these frames use monitor-relative coordinates. Standalone windows keep their own backgrounds.
fn decorate_overlay(cx: &Cx, mut f: Frame<Action>, allow_border: bool) -> Frame<Action> {
    apply_mica(cx, &mut f);
    decorate(cx, f, allow_border)
}

fn decorate_frame(cx: &Cx, mut f: Frame<Action>, allow_border: bool, light: bool) -> Frame<Action> {
    let s = cx.theme().surface;
    let factor = s.corners.factor();
    if (factor - 1.0).abs() >= 0.001 {
        f.radius = scale_frame_radius(f.rect, f.radius, factor);
        let laid = layout(cx.ink, &f.content, f.rect.w, f.rect.h);
        scale_node_radii(&mut f.content, &laid, factor);
    }
    if allow_border && s.thin_border && !is_clear(&f.fill) {
        let edge_r = f.radius[0].max(f.radius[2]);
        let border = shape(
            UiShape::Edge { width: 1.0, value: 1.0, color: WHITE.alpha(0.14 * f.background_opacity) },
            Len::Px(f.rect.w),
            Len::Px(f.rect.h),
        )
        .radius(edge_r);
        f.content = stack([f.content, border]).size(f.rect.w, f.rect.h);
    }
    let album = light && !matches!(f.fill, Fill::Mica(..)) && f.id == Key::of("pill") && match open_place(cx) {
        Some(Place::Start | Place::Chat | Place::Panel(_)) => false,
        _ => view::pill::album_colors(cx).is_some(),
    };
    if f.id == Key::of("pill") && start_picture(cx).is_some() {
        // The photo has its own dark scrim. Keep light ink regardless of the desktop theme.
        fn photo_ink(node: &mut Node<Action>, accent: Color) {
            let bright = pilune_core::color::mix_color(accent, WHITE, 0.66);
            if let Some(color) = &mut node.color {
                if *color == pilune_core::color::MUTED {
                    *color = WHITE.alpha(0.93);
                } else if *color == accent && *color != BLACK {
                    *color = bright;
                }
            }
            if let Some(Fill::Color(c)) = &mut node.fill && *c == accent { *c = bright; }
            if let Kind::Row(children) | Kind::Col(children) | Kind::Stack(children) = &mut node.kind {
                for child in children { photo_ink(child, accent); }
            }
        }
        photo_ink(&mut f.content, cx.theme().accent);
    } else if album {
        // Album art keeps its dark palette. Lift the light theme's dark accent.
        fn on_album(n: &mut Node<Action>, accent: Color) {
            if let Some(Fill::Color(c)) = &mut n.fill && *c == accent {
                *c = pilune_core::color::mix_color(accent, WHITE, 0.65);
            }
            if let Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) = &mut n.kind {
                for child in k { on_album(child, accent); }
            }
        }
        on_album(&mut f.content, cx.theme().accent_light);
    } else if light {
        dark_ink(&mut f.content, s.light, cx.theme().accent);
    }
    f
}

/// Điểm trượt ra từ mép màn hình khi thanh tự ẩn, hoặc khi nó hiện đè lên app toàn màn hình (`cham_mep`).
fn off_edge(cx: &Cx, r: RectF) -> Option<RectF> {
    let peeking = cx.app.fullscreen.get(cx.monitor).copied().unwrap_or(false);
    (peeking || cx.app.bar_slides()).then(|| beyond(cx, r))
}

/// Dải nhận chuột của thanh tự ẩn. Thanh đang ẩn thì chỉ là một vạch trong suốt sát mép; đang hiện thì phủ hết
/// chiều cao của thanh, để chuột đi qua khoảng trống giữa các cụm vẫn tính là còn ở trên thanh.
fn edge_strip(cx: &Cx, screen_w: f32, tucked: bool) -> Frame<Action> {
    let h = if tucked { 2.0 } else { cx.app.config.reserved_at(cx.edge) + 6.0 };
    let rect = if cx.edge.vertical() { side_band(cx, h) } else { at_edge(cx, RectF { x: 0., y: 0., w: screen_w, h }) };
    let area = row([]).size(rect.w, rect.h);
    let area = if tucked { area.button(t!("Hiện thanh", "Show bar"), Action::BarShow) } else { blank_area(cx, area) };
    // The tucked line stays above apps, like the one Windows keeps for its own hidden taskbar.
    let id = if tucked { "bar-reveal" } else { BAR_SPACE[2] };
    frame(Key::of(id), rect, area)
}

/// The frames that hold the empty parts of the bar: floating, notch and auto-hiding.
pub const BAR_SPACE: [&str; 3] = ["bar-space", "notch-band", "bar-edge"];

/// Empty gestures belong below app windows. The painted notch band stays on top.
pub fn desktop_spaces() -> [Key; 3] {
    [BAR_SPACE[0], BAR_SPACE[2], "desktop-corner"].map(Key::of)
}

pub fn dock_clip(clusters: &[(Cluster, RectF)]) -> Option<(Key, RectF)> {
    clusters.iter().find(|(c, _)| *c == Cluster::Apps)
        .map(|(_, rect)| (Key::of("dock"), *rect))
}

pub fn near_bar(frames: &[Frame<Action>], x: f32, y: f32) -> bool {
    let Some(strip) = frames.first().filter(|f| f.id == Key::of(BAR_SPACE[2])) else { return false };
    let r = strip.rect;
    x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
}

fn blank_area(cx: &Cx, mut n: Node<Action>) -> Node<Action> {
    use pilune_core::config::BlankAction;
    let bar = &cx.app.config.bar;
    n = n.on(Gesture::Right, Action::Open(Place::Menu(Menu::Windows)));
    if bar.double_click != BlankAction::None {
        n = n.on(Gesture::Double, Action::BlankBar(false));
    }
    if bar.middle_click != BlankAction::None {
        n = n.on(Gesture::Middle, Action::BlankBar(true));
    }
    if bar.wheel { n = n.wheel(view::bar_wheel); }
    n
}

/// Chỗ của `r` khi đã trượt hẳn ra ngoài mép màn hình.
fn beyond(cx: &Cx, r: RectF) -> RectF {
    match cx.edge {
        Edge::Left => RectF { x: -r.w - 4., ..r },
        Edge::Right => RectF { x: cx.screen_w() + 4., ..r },
        Edge::Bottom => RectF { y: cx.screen_h() + 4., ..r },
        Edge::Top => RectF { y: -r.h - 4., ..r },
    }
}

/// Nền và góc bo của nút gốc chuyển sang cho khung, để khung tự co giãn mà không phải vẽ lại.
fn lift(content: &mut Node<Action>) -> (Fill, f32) {
    // A clickable root still paints its own hover after the background moves to the frame.
    let radius = content.radius;
    if content.hover.is_none() {
        content.radius = 0.;
    }
    (content.fill.take().unwrap_or(CLEAR), radius)
}

fn aligned_pill(cx: &Cx, width: f32, y: f32, size: (f32, f32), shoulder: f32) -> RectF {
    use pilune_core::config::PillAlignment;
    let mut r = centered(width, y, size);
    if !cx.apart() && cx.app.config.bar.has(settings::PILL_ID) {
        let slot = cx.pill_slot.or_else(|| {
            let w = bar_pill_width(cx, width);
            let sized = view::bar::make_room(cx, width, w);
            row_layout(&sized, width, w).1.into_iter().find(|p| p.0.id() == settings::PILL_ID).map(|p| p.1)
        });
        if let Some(slot) = slot {
            r.x = (slot.x + (slot.w - r.w) * 0.5).clamp(shoulder, (width - r.w - shoulder).max(shoulder));
            return r;
        }
    }
    let bar = cx.app.bar_edge(cx.monitor);
    let inset = |edge| if bar == edge { cx.app.side_width() as f32 + cx.bar_gap() } else { 0. };
    let gap = cx.side_gap() + shoulder;
    let left = gap + inset(Edge::Left);
    let right = width - r.w - gap - inset(Edge::Right);
    if left <= right {
        r.x = match cx.app.config.pill.alignment {
            PillAlignment::Left => left,
            PillAlignment::Center => r.x,
            PillAlignment::Right => right,
        };
    }
    r
}

fn centered(screen_w: f32, y: f32, (w, h): (f32, f32)) -> RectF {
    RectF { x: (screen_w - w) * 0.5, y, w, h }
}

fn cluster_key(c: Cluster) -> Key {
    Key::at("cluster", c.id())
}

/// Nơi đang mở trên màn hình này.
fn open_place<'a>(cx: &Cx<'a>) -> Option<&'a Place> {
    cx.app.open.as_ref().filter(|o| o.monitor == cx.monitor).map(|o| &o.place)
}

pub fn tucked_strip(cx: &Cx, screen_w: f32) -> Frame<Action> {
    let mut strip = edge_strip(cx, screen_w, true);
    (strip.enter, strip.leave) = (Some(Action::BarNear(true)), Some(Action::BarNear(false)));
    strip
}

pub(crate) fn bar_pill_width(cx: &Cx, screen_w: f32) -> f32 {
    match open_place(cx) {
        _ if cx.apart() => 0.0,
        Some(Place::Panel(Page::Home)) => view::drawer::panel_width(cx),
        Some(Place::Panel(_)) => view::PANEL_W,
        Some(Place::Chat) => view::ask::width(cx),
        Some(Place::Start) if !cx.app.config.start.from_button => view::start_width(cx),
        _ => layout(cx.ink, &view::pill(cx), screen_w, 100.0).rect.w,
    }
}

fn row_layout<'a>(cx: &Cx<'a>, screen_w: f32, pill_w: f32) -> (Cx<'a>, Vec<(Cluster, RectF)>) {
    let cap = view::apps_limit(cx, screen_w, pill_w);
    let sized = Cx { apps_cap: Some(cap), ..*cx };
    let dock = view::dock_pointer(&sized, screen_w, pill_w);
    let cx = Cx { pointer: dock.map(|d| d.0), zoom: dock.map_or(sized.zoom, |d| d.1), ..sized };
    let places = view::bar(&cx, screen_w, pill_w);
    let missing_apps = !places.iter().any(|p| p.0 == Cluster::Apps) && cx.app.config.bar.has("apps")
        && Cluster::Apps.shows(&cx) && !cx.app.bar_tucked(cx.monitor);
    // On a narrow screen or with a wide panel, fall back to the user's fixed alignment.
    if cx.inline_width.is_some() && (missing_apps || !places.iter().any(|p| p.0.id() == settings::PILL_ID)
        || places.windows(2).any(|p| p[0].1.x + p[0].1.w > p[1].1.x + 0.01)) {
        return row_layout(&Cx { inline_width: None, pointer: None, apps_cap: None, ..cx }, screen_w, pill_w);
    }
    // A crowded status corner can leave no room even for Start and More apps.
    // Use the opposite side of a centered pill before giving up those buttons.
    if missing_apps {
        let compact = Cx { apps_cap: Some(0), pointer: None, ..cx };
        let h = cx.app.bar_height();
        let w = layout(cx.ink, &view::cluster(&compact, Cluster::Apps), screen_w, h).rect.w;
        let (x, end) = view::bar::row_bounds(&cx, screen_w, pill_w);
        let limit = if cx.joined_row() { end } else { (screen_w - pill_w.ceil()) * 0.5 - 14. };
        if x + w <= limit {
            let mut places = places;
            let after = x + w + 6.;
            places.retain_mut(|(c, r)| {
                if r.x >= after { return true; }
                if *c != Cluster::Status { return false; }
                r.w = (r.x + r.w - after).max(0.);
                r.x = after;
                r.w > 0.
            });
            places.insert(0, (Cluster::Apps, RectF { x, y: cx.bar_gap(), w, h }));
            return (compact, places);
        }
    }
    (cx, places)
}

/// Các khung của cửa sổ thanh, và chỗ của từng cụm.
pub fn bar(cx: &Cx, screen_w: f32) -> (Vec<Frame<Action>>, Vec<(Cluster, RectF)>) {
    // Pill bung ra tới đâu thì các cụm hai bên dạt ra tới đó.
    let pill_w = bar_pill_width(cx, screen_w);
    let cx = &view::bar::make_room(cx, screen_w, pill_w);
    if cx.edge.vertical() { return side_bar(cx); }
    let (sized, mut places) = row_layout(cx, screen_w, pill_w);
    let cx = &sized;
    let mut zones = vec![];
    let carried = cx.app.sorting.as_ref().filter(|s| s.bar == Some(cx.monitor));
    if let Some(s) = carried {
        let (y, h) = places.last().map_or((0.0, 0.0), |p| (p.1.y, p.1.h));
        let c = Cluster::of(s.id);
        zones = drop_zones(cx, &places, s.id, screen_w, pill_w, (y, h));
        if s.id != settings::PILL_ID && !places.iter().any(|p| p.0 == c) {
            // Đã ra khỏi hàng, hoặc nơi định thả không đủ chỗ: cụm vẫn nằm dưới chuột.
            let w = layout(cx.ink, &view::cluster(cx, c), screen_w, h).rect.w;
            places.push((c, RectF { x: cx.side_gap(), y, w, h }));
        }
    }
    let mut frames = Vec::with_capacity(places.len() + 2);
    let tucked = cx.app.bar_tucked(cx.monitor);
    let hides = cx.app.bar_visits(cx.monitor) || tucked;
    if hides {
        frames.push(edge_strip(cx, screen_w, tucked));
    }
    let bar = &cx.app.config.bar;
    if !hides && !cx.notch() {
        // Up to the screen edge, so a pointer pushed against it still lands here.
        let rect = at_edge(cx, RectF { x: 0., y: 0., w: screen_w, h: cx.bar_gap() + cx.app.bar_height() });
        frames.push(frame(Key::of(BAR_SPACE[0]), rect, blank_area(cx, row([]).size(rect.w, rect.h))));
    }
    if cx.notch() && !tucked {
        let mut band = blank_area(cx, view::notch_bar(cx, screen_w));
        let rect = RectF { x: 0.0, y: 0.0, w: screen_w, h: layout(cx.ink, &band, screen_w, 100.0).rect.h };
        let rect = at_edge(cx, rect);
        let (fill, _) = lift(&mut band);
        let slide = off_edge(cx, rect);
        frames.push(bar_background(cx, Frame { fill, from: slide, into: slide, ..frame(Key::of("notch-band"), rect, band) }));
    }
    let places: Vec<_> = places.into_iter().map(|(c, r)| (c, at_edge(cx, r))).collect();
    // Thanh đang ẩn vẫn cho biết chỗ của từng cụm, để thẻ mở bằng phím biết chảy ra từ đâu.
    let spread = cx.pointer.and_then(|_| {
        places.iter().find(|p| p.0 == Cluster::Apps)?;
        Some(((cx.app.dock?.x?, cx.app.dock_progress().to_bits()), view::bar::beside_apps(cx)))
    });
    for &(c, rect) in places.iter().filter(|p| !tucked && p.0.id() != settings::PILL_ID) {
        let pointer_x = spread.as_ref().filter(|(_, moves)| moves(&(c, rect))).map(|(x, _)| *x);
        let mut content = view::cluster(cx, c);
        let (fill, radius) = lift(&mut content);
        if cx.app.background_opacity() < 100 && !cx.app.bar_solid(cx.monitor) { bar_contrast(&mut content); }
        // Icon phóng to thò ra ngoài cụm, nên hàng icon có khung riêng nằm trên nền của cụm.
        let dock = (c == Cluster::Apps).then(|| {
            let mut icons = std::mem::replace(&mut content, view::movable(cx, row([]), c.id()));
            if bar_dark_ink(cx, rect) { dark_ink(&mut icons, cx.theme().surface.light, cx.theme().accent); }
            let h = view::dock_height(cx);
            let y = if cx.below() { rect.y + rect.h - h } else { rect.y };
            let rect = RectF { y, h, ..rect };
            let follow = |x: Option<f32>| Action::Dock(x.map(|x| x as i32));
            let icons = icons.h(Len::Px(rect.h));
            let mut icons = icons.follow(follow);
            icons.pointer_x = pointer_x;
            frame(Key::of("dock"), rect, icons)
        });
        let away = carried.is_some_and(|s| s.away && s.id == c.id());
        let mut f = cluster_frame(cx, c, rect, content, fill, radius);
        f.content.pointer_x = pointer_x;
        if away { f.opacity = 0.5; }
        frames.push(f);
        frames.extend(dock.map(|d| Frame { opacity: if away { 0.5 } else { 1.0 }, from: off_edge(cx, d.rect), into: off_edge(cx, d.rect), ..d }));
    }
    if bar.desktop_corner && !tucked {
        // Never over the last cluster, and always wide enough to hit by pushing the pointer into the corner.
        let w = cx.side_gap().clamp(2.0, 14.0);
        let h = cx.app.bar_height() + cx.bar_gap();
        let rect = at_edge(cx, RectF { x: screen_w - w, y: 0.0, w, h });
        let slide = off_edge(cx, rect);

        let action = Action::Widget(pilune_core::widget::Do::Machine(pilune_core::widget::machine::Do::ShowDesktop));
        let mut area = row([]).size(w, h).hover(WHITE.alpha(0.42)).button(t!("Hiện desktop", "Show desktop"), action);
        area.hover_width = Some(1.5);
        frames.push(Frame { from: slide, into: slide, ..frame(Key::of("desktop-corner"), rect, area) });
    }
    frames.extend(zones);
    if hides {
        for f in &mut frames {
            (f.enter, f.leave) = (Some(Action::BarNear(true)), Some(Action::BarNear(false)));
        }
    }
    (frames, places)
}

/// A visible slot in each of the four places that has nothing in it, while a cluster is being dragged.
fn drop_zones(cx: &Cx, places: &[(Cluster, RectF)], carried: pilune_core::widget::WidgetId, screen_w: f32, pill_w: f32, (y, h): (f32, f32)) -> Vec<Frame<Action>> {
    use pilune_core::settings::{STATUS_ID, Zone, zone_mark, zone_name};
    const W: f32 = 46.0;
    let bar = &cx.app.config.bar;
    let (edge, end) = view::bar::row_bounds(cx, screen_w, pill_w);
    let half = pill_w * 0.5 + 14.0;
    let filled = |zone| places.iter().any(|p| p.0 != Cluster::Walls && bar.zone_of(p.0.id()) == Some(zone));
    let walls = places.iter().find(|p| p.0 == Cluster::Walls).map_or(edge, |p| p.1.x + p.1.w + 6.0);
    // The status cluster stands in the corner when no list has it.
    let corner = places.iter().find(|p| p.0 == Cluster::Status && !bar.has(STATUS_ID)).map(|p| p.1.x);
    let mut out: Vec<Frame<Action>> = vec![];
    for zone in Zone::ALL {
        let x = match zone {
            Zone::LeftEdge => walls,
            // Without the pill in the middle there is one row there, so one slot is enough.
            Zone::Left if cx.joined_row() => (screen_w - W) * 0.5,
            Zone::Right if cx.joined_row() => continue,
            Zone::Left => screen_w * 0.5 - half - W,
            Zone::Right => screen_w * 0.5 + half,
            Zone::RightEdge => corner.map_or(end, |x| x - 6.0) - W,
        };
        let taken = filled(zone) || cx.joined_row() && zone == Zone::Left && filled(Zone::Right);
        // Dropped on the corner, the status cluster goes back to its default place even when others stand there.
        let home = zone == Zone::RightEdge && carried == STATUS_ID && bar.has(STATUS_ID);
        let r = RectF { x, y, w: W, h };
        let covered = places.iter().any(|p| p.1.x < r.x + r.w && r.x < p.1.x + p.1.w);
        if (taken && !home) || (covered && !home) {
            continue;
        }
        let ring = shape(UiShape::Edge { width: 1.5, value: 1.0, color: cx.theme().accent.alpha(0.8) }, Len::Fill(1.0), Len::Fill(1.0))
            .radius(cx.app.bar_radius());
        let slot = stack([ring]).size(W, h).radius(cx.app.bar_radius()).bg(BLACK.alpha(0.35))
            .sort(zone_mark(zone), None).tip(zone_name(zone));
        out.push(frame(Key::at("drop-zone", zone_mark(zone)), at_edge(cx, r), slot));
    }
    out
}

fn beside(cx: &Cx, r: RectF, center: f32) -> RectF {
    let gap = cx.thickness() + cx.bar_gap() + 8.;
    let x = if cx.edge == Edge::Left { gap } else { cx.screen_w() - gap - r.w };
    RectF {
        x: x.clamp(0., (cx.screen_w() - r.w).max(0.)),
        y: (center - r.h * 0.5).clamp(EDGE, (cx.screen_h() - EDGE - r.h).max(EDGE)),
        ..r
    }
}

fn side_band(cx: &Cx, w: f32) -> RectF {
    RectF { x: if cx.edge == Edge::Left { 0. } else { cx.screen_w() - w }, y: 0., w, h: cx.screen_h() }
}

fn side_bar(cx: &Cx) -> (Vec<Frame<Action>>, Vec<(Cluster, RectF)>) {
    let (cap, mut places) = view::bar::side_layout(cx);
    let dock = view::bar::side_dock(cx, &mut places);
    let pointer = dock.map(|d| d.0);
    let cx = &Cx { apps_cap: Some(cap), pointer, zoom: dock.map_or(cx.zoom, |d| d.1), ..*cx };
    let tracking = pointer.and_then(|_| Some((cx.app.dock?.x?, cx.app.dock_progress().to_bits())));
    let tucked = cx.app.bar_tucked(cx.monitor);
    let hides = tucked || cx.app.bar_visits(cx.monitor);
    let mut out = Vec::new();
    if hides { out.push(edge_strip(cx, cx.screen_w(), tucked)); }
    let band = side_band(cx, cx.thickness() + cx.bar_gap());
    if !tucked && (cx.notch() || !hides) {
        let area = blank_area(cx, row([]).size(band.w, band.h));
        let mut base = frame(Key::of(BAR_SPACE[usize::from(cx.notch())]), band, area);
        if cx.notch() {
            base.fill = Fill::Color(cx.theme().surface.notch_strip);
            base.from = off_edge(cx, band);
            base.into = base.from;
            base = bar_background(cx, base);
        }
        out.push(base);
    }
    if let Some(s) = cx.app.sorting.as_ref().filter(|s| s.bar == Some(cx.monitor)) {
        let c = Cluster::of(s.id);
        if s.id != settings::PILL_ID && !places.iter().any(|p| p.0 == c) {
            let w = cx.thickness();
            let h = layout(cx.ink, &view::cluster(cx, c), w, f32::INFINITY).rect.h;
            let x = if cx.edge == Edge::Left { cx.bar_gap() } else { cx.screen_w() - band.w };
            places.push((c, RectF { x, y: 14., w, h }));
        }
    }
    for &(c, rect) in places.iter().filter(|p| !tucked && p.0.id() != settings::PILL_ID) {
        let mut content = view::cluster(cx, c);
        let (fill, radius) = lift(&mut content);
        if cx.app.background_opacity() < 100 && !cx.app.bar_solid(cx.monitor) { bar_contrast(&mut content); }
        let icons = (c == Cluster::Apps).then(|| {
            let base = view::movable(cx, row([]).size(rect.w, rect.h), c.id());
            let mut icons = std::mem::replace(&mut content, base);
            if bar_dark_ink(cx, rect) { dark_ink(&mut icons, cx.theme().surface.light, cx.theme().accent); }
            let w = view::dock_height(cx);
            let x = if cx.edge == Edge::Left { rect.x } else { rect.x + rect.w - w };
            let bounds = RectF { x, w, ..rect };
            icons.pointer_x = tracking;
            let icons = icons.follow(|y| Action::Dock(y.map(|v| v as i32)));
            let slide = off_edge(cx, bounds);
            Frame { from: slide, into: slide, ..frame(Key::of("dock"), bounds, icons) }
        });
        let mut f = cluster_frame(cx, c, rect, content, fill, radius);
        f.content.pointer_x = tracking;
        if c == Cluster::Apps {
            // Pointer tracking is read from the frame root, including any border wrapper.
            f.content = f.content.follow(|y| Action::Dock(y.map(|v| v as i32)));
        }
        if cx.app.sorting.as_ref().is_some_and(|s| s.bar == Some(cx.monitor) && s.away && s.id == c.id()) {
            f.opacity = 0.5;
        }
        let opacity = f.opacity;
        out.push(f);
        out.extend(icons.map(|d| Frame { opacity, ..d }));
    }
    if let Some(s) = cx.app.sorting.as_ref().filter(|s| s.bar == Some(cx.monitor) && !cx.app.config.bar.locked) {
        // A side bar has a separate horizontal pill. Its two lists meet in the
        // open interval between the upper and lower clusters.
        let bar = &cx.app.config.bar;
        let mut top = EDGE;
        let mut bottom = band.h - EDGE;
        let mut taken = [false; 2];
        for &(c, r) in &places {
            if s.away && c.id() == s.id { continue; }
            let upper = matches!(bar.zone_of(c.id()), Some(settings::Zone::LeftEdge | settings::Zone::Left));
            if upper { top = top.max(r.y + r.h); } else { bottom = bottom.min(r.y); }
            if c != Cluster::Walls && (c != Cluster::Status || cx.app.side_of(c.id()).is_some()) {
                taken[usize::from(!upper)] = true;
            }
        }
        let mid = (band.h * 0.5).clamp(top, bottom.max(top));
        let mut zone = |id, key, y, h| {
            if h > 0. {
                let r = RectF { y, h, ..band };
                out.push(frame(Key::of(key), r, row([]).size(r.w, r.h).sort(id, None)));
            }
        };
        if !taken[0] {
            let h = (mid - top).min(46.);
            zone(settings::LEFT_END, "left-end", mid - h, h);
        }
        if s.id == settings::STATUS_ID && cx.app.side_of(s.id).is_some() {
            zone(settings::RIGHT_EDGE, "right-end", band.h - 60., 46.);
        } else if !taken[1] {
            zone(settings::RIGHT_END, "right-end", mid, (bottom - mid).min(46.));
        }
    }
    if !tucked && cx.app.config.bar.desktop_corner {
        let h = view::bar::side_corner(cx);
        let r = RectF { y: band.h - h, h, ..band };
        let action = Action::Widget(pilune_core::widget::Do::Machine(pilune_core::widget::machine::Do::ShowDesktop));
        let area = row([]).size(r.w, r.h).hover(WHITE.alpha(0.42)).button(t!("Hiện desktop", "Show desktop"), action);
        out.push(frame(Key::of("desktop-corner"), r, area));
    }
    if hides {
        for f in &mut out {
            (f.enter, f.leave) = (Some(Action::BarNear(true)), Some(Action::BarNear(false)));
        }
    }
    (out, places)
}

/// Text and glyphs with a soft shadow, for content right on a wallpaper.
pub(crate) fn outlined(node: &mut Node<Action>) {
    match &mut node.kind {
        // Words on a colored patch and small app icons read well without it.
        _ if matches!(node.fill, Some(Fill::Color(c)) if c.a > 0.5) => {}
        Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids) => kids.iter_mut().for_each(outlined),
        Kind::Icon(_, size) if *size < 13. => {}
        Kind::Text(..) | Kind::Icon(..) => {
            node.outline = true;
            if let Some(c) = &mut node.color && (0.6..0.9).contains(&c.a) { c.a = 0.9; }
        }
        _ => {}
    }
}

fn bar_contrast(node: &mut Node<Action>) {
    match &mut node.kind {
        Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids) => kids.iter_mut().for_each(bar_contrast),
        Kind::Text(..) | Kind::Icon(..) => {
            node.outline = true;
            if let Some(c) = &mut node.color && c.alpha(1.) == WHITE && c.a >= 0.5 {
                c.a = 1.;
            }
        }
        _ => {}
    }
}

fn apply_mica(cx: &Cx, frame: &mut Frame<Action>) {
    let t = cx.theme();
    let mat = t.surface.material;
    let bounds = [-frame.rect.x, -frame.rect.y, cx.screen_w(), cx.screen_h()];
    if cx.app.saved.backdrop_black && let Some(src) = &t.thumb && let Fill::Glass(tint) = &mut frame.fill {
        let lens = Lens {
            pic: pilune_ui::paint::desktop_glass(src, mat, t.surface.light, t.surface.glass.blur),
            bounds,
            rim: mat == pilune_core::look::Material::LiquidGlass,
        };
        frame.fill = Fill::Lens(lens, std::mem::replace(tint, Box::new(CLEAR)));
    }
    if mat.is_mica() && !is_clear(&frame.fill) {
        frame.fill = match &t.thumb {
            Some(src) => Fill::Mica(
                pilune_ui::paint::material_sample(src, mat, t.surface.light),
                bounds,
            ),
            None => Fill::Color(t.deep),
        };
    }
}

fn bar_background(cx: &Cx, mut frame: Frame<Action>) -> Frame<Action> {
    let opacity = cx.app.background_opacity();
    if cx.app.bar_solid(cx.monitor) {
        frame.background_opacity = 1.;
    } else if opacity == 0 {
        frame.fill = CLEAR;
        frame.shadow = Shadow::None;
    } else {
        frame.background_opacity = f32::from(opacity) / 100.;
        frame.fill = glass_fill(cx, frame.fill);
        apply_mica(cx, &mut frame);
    }
    frame
}

/// Sample the cached wallpaper thumbnail at the cluster, never the desktop.
#[test]
fn solid_bar_uses_theme_ink_only_on_the_maximized_display() {
    use pilune_core::msg::{Event, Msg};
    let ink = pilune_ui::Ink::new().unwrap();
    let mut app = pilune_core::sample::app(&|name| pilune_ui::sample_pic(&ink, name));
    app.config.bar.solid_maximized = true;
    app.config.bar.background_opacity = 0;
    let area = app.monitors[0].rect;
    let rect = RectF { x: 0., y: 0., w: 200., h: 40. };
    let check = |app: &pilune_core::app::App, solid| {
        let cx = Cx::new(app, 0, &ink);
        let fill = Fill::Color(cx.theme().deep);
        let f = bar_background(&cx, Frame { fill: fill.clone(), ..frame(Key::of("test"), rect, row([])) });
        assert_eq!(app.bar_solid(0), solid);
        assert!(!app.bar_solid(1));
        if solid {
            assert_eq!(f.fill, fill);
            assert_eq!(bar_dark_ink(&cx, rect), cx.theme().surface.light);
        } else {
            assert!(is_clear(&f.fill));
        }
    };
    check(&app, false);
    app.on(1, Msg::Event(Event::BarWindows(vec![(0, true, area)])));
    app.on(201, Msg::Event(Event::Wake));
    check(&app, true);
    app.on(202, Msg::Event(Event::BarWindows(vec![])));
    app.on(402, Msg::Event(Event::Wake));
    check(&app, false);
}

fn bar_dark_ink(cx: &Cx, rect: RectF) -> bool {
    let Some(here) = bar_ground(cx, rect) else { return cx.theme().surface.light };
    // Both inks read at about 3:1 on a middle tone. The whole bar picks one there, so neighbors never differ.
    if !(0.10..0.30).contains(&here) { return here > 0.19; }
    let bar = RectF { x: 0., y: 0., w: cx.screen_w(), h: cx.screen_h() };
    bar_ground(cx, bar).is_some_and(|all| all > 0.24)
}

/// Luminance under a part of the bar, or None when the theme alone decides.
fn bar_ground(cx: &Cx, rect: RectF) -> Option<f32> {
    let t = cx.theme();
    let opacity = f32::from(cx.app.background_opacity()) / 100.;
    if opacity >= 1. || cx.app.bar_solid(cx.monitor) { return None; }
    let pic = t.thumb.as_ref()?;
    let (w, h) = (pic.0.w as usize, pic.0.h as usize);
    if w == 0 || h == 0 || pic.0.px.len() / 4 < w * h { return None; }
    let mut rgb = [0u32; 3];
    for i in 0..12 {
        let fraction = (i as f32 + 0.5) / 12.;
        let (x, y) = if cx.edge.vertical() {
            let y = (rect.y + rect.h * fraction) / cx.screen_h().max(1.);
            (if cx.edge == Edge::Left { 0 } else { w - 1 }, ((y * h as f32) as usize).min(h - 1))
        } else {
            let x = (rect.x + rect.w * fraction) / cx.screen_w().max(1.);
            (((x * w as f32) as usize).min(w - 1), if cx.below() { h - 1 } else { 0 })
        };
        let offset = (y * w + x) * 4;
        for (sum, channel) in rgb.iter_mut().zip(&pic.0.px[offset..]) { *sum += u32::from(*channel); }
    }
    let [b,g,r] = rgb.map(|v| (v / 12) as u8);
    let wash = if !cx.glass() { 1. } else if t.surface.light {
        0.72 + f32::from(t.surface.glass.opacity.min(100)) * 0.0024
    } else { t.surface.glass.wash_alpha() };
    let ground = pilune_core::look::blend_over(t.deep.alpha(opacity * wash), Color { r, g, b, a: 1. });
    Some(pilune_core::look::luminance(ground))
}

fn cluster_frame(cx: &Cx, c: Cluster, rect: RectF, mut content: Node<Action>, fill: Fill, radius: f32) -> Frame<Action> {
    if radius == 0.0 && content.hover.is_some() {
        // The notch band has no islands, so the hover light brings its own corners.
        content.radius = 9.0;
    }
    let slide = off_edge(cx, rect);
    let f = bar_background(cx, Frame {
        fill,
        radius: [radius; 4],
        shadow: if cx.notch() { Shadow::None } else { bar_shadow(cx) },
        from: slide,
        into: slide,
        ..frame(cluster_key(c), rect, content)
    });
    let dark_ink = bar_dark_ink(cx, rect);

    decorate_frame(cx, f, !cx.notch(), dark_ink)
}

/// Nếu cụm đổi bề rộng (ví dụ CPU lên 100%) thì cần tính lại cả hàng.
pub(crate) fn update_machine(cx: &Cx, screen_w: f32, bar: &pilune_ui::Win<Action>, cache: &mut [Frame<Action>]) -> bool {
    let c = Cluster::Machine;
    if !cx.app.cluster_enabled(cx.monitor, c.id()) || cx.app.bar_tucked(cx.monitor) {
        return true;
    }
    update_cluster(cx, screen_w, bar, cache, c)
}

pub(crate) fn update_clock(cx: &Cx, screen_w: f32, bar: &pilune_ui::Win<Action>, cache: &mut [Frame<Action>]) -> bool {
    if cx.app.bar_tucked(cx.monitor) { return true; }
    !cx.edge.vertical() && update_cluster(cx, screen_w, bar, cache, Cluster::Status)
}

fn update_cluster(cx: &Cx, screen_w: f32, bar: &pilune_ui::Win<Action>, cache: &mut [Frame<Action>], c: Cluster) -> bool {
    let Some(old) = cache.iter_mut().find(|f| f.id == cluster_key(c)) else { return false };
    let mut content = view::cluster(cx, c);
    if layout(cx.ink, &content, screen_w, old.rect.h).rect.w != old.rect.w {
        return false;
    }
    let (fill, radius) = lift(&mut content);
    if cx.app.background_opacity() < 100 && !cx.app.bar_solid(cx.monitor) { bar_contrast(&mut content); }
    let mut next = cluster_frame(cx, c, old.rect, content, fill, radius);
    next.enter.clone_from(&old.enter);
    next.leave.clone_from(&old.leave);
    if *old != next {
        if !bar.replace_fixed(next.clone()) { return false; }
        *old = next;
    }
    true
}

/// Chỗ cho pill hiện lời bài hát. Các cụm hai bên to nhỏ vài pixel theo số liệu, nên chỉ đổi khi không còn đủ chỗ
/// hoặc dư ra hẳn, để pill khỏi co giãn liên tục.
pub fn steady_room(old: f32, room: f32) -> f32 {
    if (old..=old + 48.0).contains(&room) { old } else { ((room / 8.0).floor() * 8.0 - 8.0).max(view::LYRIC_W) }
}

/// Các khung của cửa sổ pill: pill, hoặc bảng chính khi đang mở trên màn hình này. Khung đầu là pill.
pub fn pill(cx: &Cx, screen_w: f32) -> Vec<Frame<Action>> {
    if (cx.apart() || cx.app.config.start.from_button) && matches!(open_place(cx), Some(Place::Start)) {
        let y = cx.app.bar_height() + 8. + cx.bar_gap();
        let mut start = grown(cx, view::start(cx), screen_w, y);
        if cx.edge.vertical() && cx.start_slot.is_none() {
            let y = view::bar::side_layout(cx).1.into_iter().find(|p| p.0 == Cluster::Apps).map_or(EDGE, |p| p.1.y);
            start.rect = beside(cx, start.rect, y + 24.);
        }
        let away = if let Some(slot) = cx.start_slot {
            start.radius = [view::PANEL_RAD; 4];
            if cx.edge.vertical() {
                start.rect = beside(cx, start.rect, slot.y + slot.h * 0.5);
            } else {
                start.rect.x = slot.x.clamp(EDGE, (screen_w - EDGE - start.rect.w).max(EDGE));
            }
            slot
        } else {
            beyond(cx, start.rect)
        };
        (start.id, start.from, start.into) = (Key::of("start"), Some(away), Some(away));
        (start.enter, start.leave) = (Some(Action::PillEnter), Some(Action::PillLeave));
        let mut frames = vec![start];
        if cx.app.config.start.from_button {
            frames.extend(pill_content(cx, screen_w, None));
        }
        return frames;
    }
    pill_content(cx, screen_w, open_place(cx))
}

fn pill_content(cx: &Cx, screen_w: f32, place: Option<&Place>) -> Vec<Frame<Action>> {
    let cx = &cx.for_pill();
    if cx.app.pill_tucked(cx.monitor) && cx.app.terminal_alert.is_none() {
        // Thu lại còn một vạch sát mép: chạm vào là pill hiện ra, mà gần như không chắn gì của app bên dưới.
        let rect = at_edge(cx, aligned_pill(cx, screen_w, 0.0, view::TUCKED, 0.));
        let handle = row([])
            .size(rect.w, rect.h)
            .button(t!("Hiện pill", "Show pill"), Action::PillClick)
            .on(Gesture::Right, Action::Open(Place::Menu(Menu::Pill)));
        return vec![Frame {
            fill: Fill::Color(BLACK.alpha(0.6)),
            radius: against_edge(cx, rect.h * 0.7),
            enter: Some(Action::PillEnter),
            leave: Some(Action::PillLeave),
            ..frame(Key::of("pill"), rect, handle)
        }];
    }
    let notch = cx.notch();
    let y = cx.bar_gap();
    let mut out = match place {
        Some(Place::Panel(page)) => {
            // Opened by hovering, the panel covers the pill, so it takes the pill's right-click too.
            let panel = view::panel(cx, *page).on(Gesture::Right, Action::Open(Place::Menu(Menu::Pill)));
            vec![grown(cx, panel, screen_w, y)]
        }
        Some(Place::Chat) => vec![grown(cx, view::ask::panel(cx), screen_w, y)],
        Some(Place::Start) => vec![grown(cx, view::start(cx), screen_w, y)],
        _ => {
            let mut body = view::pill_body(cx).wheel(view::bar_wheel);
            let size = layout(cx.ink, &body, screen_w, 100.0).rect;
            let shoulder = if notch { view::SHOULDER_SZ } else { 0. };
            let rect = at_edge(cx, aligned_pill(cx, screen_w, y, (size.w, size.h), shoulder));
            let (fill, radius) = lift(&mut body);
            let mut main = frame(Key::of("pill"), rect, body);
            let slide = off_edge(cx, rect);
            (main.from, main.into) = (slide, slide);
            let album = view::pill::album_colors(cx);
            if notch {
                let bg = album.map_or(cx.theme().surface.notch, |c| c.0);
                (main.fill, main.radius) = (tinted_glass(cx, Fill::Color(bg), album), against_edge(cx, view::NOTCH_RADIUS));
            } else {
                (main.fill, main.radius, main.shadow) = (tinted_glass(cx, fill, album), [radius; 4], bar_shadow(cx));
            }
            let mut main = decorate_overlay(cx, main, !notch);
            if !cx.apart() && !cx.edge.vertical() {
                main.content = view::movable(cx, main.content, settings::PILL_ID);
            }
            let mut frames = vec![main];
            if notch && !cx.glass() && !matches!(frames[0].fill, Fill::Mica(..)) {
                let (left, right) = view::shoulders(cx);
                let s = view::SHOULDER_SZ;
                let at = |x| at_edge(cx, RectF { x, y: 0.0, w: s, h: s });
                frames.push(frame(Key::of("shoulder-left"), at(rect.x - s), left));
                frames.push(frame(Key::of("shoulder-right"), at(rect.x + rect.w), right));
            }
            frames
        }
    };
    out[0].enter = Some(Action::PillEnter);
    out[0].leave = Some(Action::PillLeave);
    out
}

/// The picture chosen for Start, while Start is open.
fn start_picture<'a>(cx: &Cx<'a>) -> Option<&'a pilune_core::data::Pic> {
    cx.app.start_background.as_ref().filter(|_| matches!(open_place(cx), Some(Place::Start)))
}

/// Pill đã giãn ra thành bảng chính hoặc Start.
fn grown(cx: &Cx, mut content: Node<Action>, screen_w: f32, y: f32) -> Frame<Action> {
    let max_w = if matches!(open_place(cx), Some(Place::Start)) {
        view::start_width(cx)
    } else if matches!(open_place(cx), Some(Place::Panel(Page::Home))) {
        view::panel_width(cx)
    } else {
        view::START_W
    };
    let size = layout(cx.ink, &content, max_w, f32::INFINITY).rect;
    let (_, _) = lift(&mut content);
    let r = view::PANEL_RAD;
    let fill = glass_fill(cx, view::panel::panel_fill(cx, 1.0));
    let radius = if cx.notch() { against_edge(cx, r) } else { [r; 4] };
    let picture = start_picture(cx);
    if picture.is_some() { content = content.color(WHITE); }
    // The chosen picture replaces the background of the theme, whatever its material.
    let finish = if picture.is_some() { decorate } else { decorate_overlay };
    finish(
        cx,
        Frame {
            fill: picture.map_or(fill, |p| Fill::Lens(
                Lens { pic: p.clone(), bounds: [0., 0., size.w, size.h], rim: false },
                Box::new(Fill::Fade(vec![(0., BLACK.alpha(0.68)), (0.45, BLACK.alpha(0.59)), (1., BLACK.alpha(0.66))])),
            )),
            radius,
            shadow: Shadow::Large,
            ..frame(Key::of("pill"), at_edge(cx, if (cx.apart() || cx.app.config.start.from_button) && matches!(open_place(cx), Some(Place::Start)) {
                centered(screen_w, y, (size.w, size.h))
            } else { aligned_pill(cx, screen_w, y, (size.w, size.h), 0.) }), content)
        },
        !cx.notch(),
    )
}

/// Cụm trên thanh mà thẻ này thuộc về.
pub fn home(app: &pilune_core::app::App, c: &Card) -> Cluster {
    match c {
        Card::Machine(_) => Cluster::Machine,
        Card::Quota => Cluster::Quota,
        Card::Tray | Card::Notices | Card::Control(_) => Cluster::Status,
        Card::Windows(_) | Card::Group(_) | Card::Folder(_) => Cluster::Apps,
        Card::Project => Cluster::Project,
        Card::GitHub => Cluster::GitHub,
        Card::Walls(_) => Cluster::Walls,
        Card::Widget("disks") if app.side_of("disks").is_none() => Cluster::Machine,
        Card::Widget(id) => Cluster::Widget(id),
    }
}

/// Vẫn là thẻ đang mở, chỉ đổi trang hay số liệu. Khi đó thẻ giữ chỗ cũ dù cụm trên thanh có xê dịch.
pub fn same_spot(a: &Place, b: &Place) -> bool {
    match (a, b) {
        (Place::Card(Card::Windows(a)), Place::Card(Card::Windows(b))) => a == b,
        (Place::Card(Card::Folder(a)), Place::Card(Card::Folder(b))) => a == b,
        (Place::Card(Card::Group(a)), Place::Card(Card::Group(b))) => a == b,
        (Place::Card(Card::Widget(a)), Place::Card(Card::Widget(b))) => a == b,
        (Place::Card(a), Place::Card(b)) => std::mem::discriminant(a) == std::mem::discriminant(b),
        _ => a == b,
    }
}

/// The Discord item pulled off the bar, in a window of its own whose corner is the item's.
pub fn voice_float(cx: &Cx) -> Frame<Action> {
    let mut content = view::voice::bubble(cx);
    let rect = layout(cx.ink, &content, cx.screen_w(), cx.screen_h()).rect;
    let (_, radius) = lift(&mut content);
    let theme = cx.theme();
    // Any window can be behind it, so it is solid even when the bar is see-through or a notch.
    let fill = Fill::Fade(vec![(0.0, theme.top), (1.0, theme.deep)]);
    decorate(cx, Frame { fill, radius: [radius; 4], shadow: Shadow::Small, ..frame(Key::of("voice-float"), rect, content) }, true)
}

/// `at`: where it stands, in units of the widget from the corner of the screen.
pub fn desktop(cx: &Cx, id: pilune_core::widget::WidgetId, size: pilune_core::desktop::Size, at: [f32; 2]) -> Frame<Action> {
    let cx = &cx.for_pill();
    let [w, h] = size.dimensions().map(|v| v as f32);
    let screen = [cx.screen_w(), cx.screen_h()].map(|v| v.max(1.) / cx.app.desktop_zoom());
    let (content, fill, style) = view::desktop::dressed(cx, id, size, [at[0] / screen[0], at[1] / screen[1], w / screen[0], h / screen[1]]);
    let hover = |on| Action::Settings(pilune_core::settings::Do::Desktop(pilune_core::desktop::Do::Hover(id, on)));
    let content = if cx.app.desktop_hover == Some(id) {
        use pilune_ui::node::{icon, row, stack};
        let button = row([icon("f-more-horizontal", 17.)]).size(28., 28.).center().radius(14.)
            .bg(pilune_core::color::BLACK.alpha(0.76)).color(pilune_core::color::WHITE)
            .button(pilune_core::t!("Tuỳ chọn khác", "More options"), Action::Open(Place::Menu(pilune_core::msg::Menu::Desktop(id))));
        stack([content, row([button]).pad(w - 36., if id == "calendar" { h - 36. } else { 8. }, 0., 0.)]).size(w,h)
    } else { content };
    let rect = RectF { x: 0., y: 0., w, h };
    let mut f = Frame {
        enter: Some(hover(true)),
        leave: Some(hover(false)),
        radius: [f32::from(style.corners); 4],
        shadow: Shadow::Tile(if style.shadow && !is_clear(&fill) { 82 } else { 0 }),
        // It grows out of its middle the first time.
        from: Some(RectF { x: w * 0.08, y: h * 0.08, w: w * 0.84, h: h * 0.84 }),
        fill,
        ..frame(Key::at("desktop", id), rect, content)
    };
    if style.backing == pilune_core::desktop::Backing::Theme && !matches!(f.fill, Fill::Fade(_)) {
        f.fill = glass_fill(cx, f.fill);
        apply_mica(cx, &mut f);
        if let Fill::Mica(_, bounds) | Fill::Lens(Lens { bounds, .. }, _) = &mut f.fill { *bounds = [-at[0], -at[1], screen[0], screen[1]]; }
    }
    f
}

pub fn pinned_todo(cx: &Cx, pin: TodoPin, width: f32, max_h: f32) -> Option<Frame<Action>> {
    let cx = &cx.for_pill();
    let content = view::panel::pinned_todo(cx, pin, width, max_h)?;
    let rect = layout(cx.ink, &content, width, max_h).rect;
    let frame = Frame {
        fill: glass_fill(cx, view::panel::panel_fill(cx, 1.0)),
        radius: [view::PANEL_RAD; 4],
        shadow: Shadow::Large,
        ..frame(Key::of("pinned-todo"), rect, content)
    };
    Some(decorate_overlay(cx, frame, true))
}

/// Khung của thẻ hoặc menu, chảy ra từ `anchor` và nằm trọn trong màn hình.
pub fn pop(cx: &Cx, place: &Place, screen_w: f32, anchor: RectF) -> Option<Frame<Action>> {
    // Pill và thanh ở hai mép khác nhau thì thẻ đi theo thứ nó chảy ra.
    let low = anchor.y + anchor.h * 0.5 > cx.screen_h() * 0.5;
    let floats = matches!(place, Place::Menu(Menu::Desktop(_) | Menu::Tile(_)))
        || matches!(place, Place::Card(Card::Widget("discord"))) && cx.app.voice_floating();
    let side = !floats && cx.edge.vertical() && !matches!(place, Place::Menu(Menu::Pill | Menu::StartApp(_)));
    let cx = &Cx { edge: if floats { Edge::Top } else if side || !cx.apart() { cx.edge } else if low { Edge::Bottom } else { Edge::Top }, ..*cx };
    let (id, mut content, grows) = match place {
        Place::Card(c) => {
            let key = match c {
                // Lướt sang app hoặc nhóm khác thì nội dung mờ chéo sang nhau.
                Card::Windows(id) if !id.is_empty() => Key::at("card", id.as_str()),
                Card::Folder(i) => Key::at("card-folder", *i),
                Card::Group(i) => Key::at("card-group", *i),
                Card::Machine(_) => Key::at("card", "machine"),
                Card::Quota => Key::at("card", "quota"),
                Card::Tray => Key::at("card", "tray"),
                Card::Notices => Key::at("card", "notices"),
                Card::Windows(_) => Key::at("card", "windows"),
                Card::Control(_) => Key::at("card", "control"),
                Card::Project => Key::at("card", "project"),
                Card::GitHub => Key::at("card", "github"),
                Card::Walls(_) => Key::at("card", "walls"),
                Card::Widget(id) => Key::at("card", id),
            };
            // Cùng một khung cho mọi thẻ, nên bấm sang cụm khác thì thẻ trượt sang và mờ chéo nội dung.
            ("card", view::card(cx, c).key(key, Motion::Slide), true)
        }
        Place::Menu(m) => {
            let key = match m {
                Menu::App(id) | Menu::StartApp(id) => Key::at("menu", id.as_str()),
                Menu::Folder(i) => Key::at("menu-folder", *i),
                Menu::Group(i) => Key::at("menu-group", *i),
                Menu::Pill => Key::at("menu", ""),
                Menu::Windows => Key::at("menu", "windows"),
                Menu::Cluster(id) | Menu::Tile(id) | Menu::Desktop(id) | Menu::StatusIcon(id) => Key::at("menu", id),
                Menu::Tray(_) => Key::at("menu", "tray"),
            };
            ("menu", view::menu(cx, m).key(key, Motion::Slide), false)
        }
        Place::Panel(_) | Place::Chat | Place::Start => return None,
    };
    let previewing = matches!(place, Place::Card(Card::Windows(id)) if !id.is_empty())
        || matches!(place, Place::Card(Card::Group(_)));
    let hover = match place {
        _ if previewing => Some((Action::PreviewEnter, Action::PreviewLeave)),
        Place::Card(Card::Widget("discord")) => Some((Action::VoiceEnter, Action::VoiceLeave)),
        _ => None,
    };
    let (enter, leave) = hover.unzip();
    let room = if previewing { screen_w - 2.0 * EDGE } else { 440.0 };
    let size = layout(cx.ink, &content, room, f32::INFINITY).rect;
    let (fill, radius) = lift(&mut content);
    let x = (anchor.x + (anchor.w - size.w) * 0.5).clamp(EDGE, (screen_w - EDGE - size.w).max(EDGE));
    let x = match () {
        () if !floats => x,
        () if anchor.x + anchor.w * 0.5 < screen_w * 0.5 => anchor.x + anchor.w + 8.0,
        () => anchor.x - size.w - 8.0,
    };
    let y = match place {
        // Menu của app trong Start nằm sát ô của app đó.
        Place::Menu(Menu::StartApp(_)) => {
            (anchor.y + anchor.h - 12.0).min(cx.screen_h() - EDGE - size.h).max(EDGE)
        }
        // Dưới một icon trên Dock thì chừa chỗ cho icon phóng to.
        Place::Card(Card::Windows(_) | Card::Group(_) | Card::Folder(_)) | Place::Menu(Menu::App(_) | Menu::Group(_) | Menu::Folder(_)) => {
            view::dock_height(cx) + cx.bar_gap()
        }
        // Beside the floating item, and off a bar at the top or bottom.
        _ if floats => {
            let bar = cx.app.bar_edge(cx.monitor);
            let taken = |edge| if bar == edge { cx.app.bar_height() + 8. + cx.bar_gap() } else { EDGE };
            let top = taken(Edge::Top);
            (anchor.y + (anchor.h - size.h) * 0.5).clamp(top, (cx.screen_h() - taken(Edge::Bottom) - size.h).max(top))
        }
        _ => cx.app.bar_height() + 8. + cx.bar_gap(),
    };
    let x = if floats { x.clamp(EDGE, (screen_w - size.w - EDGE).max(EDGE)) } else { x };
    let rect = RectF { x, y, w: size.w, h: size.h };
    let in_start = matches!(place, Place::Menu(Menu::StartApp(_)));
    let mut popup = decorate_overlay(
        cx,
        Frame {
            enter,
            leave,
            fill: glass_fill(cx, fill),
            radius: [radius; 4],
            shadow: Shadow::Large,
            from: (grows || !cx.app.reduced_motion).then_some(anchor),
            into: grows.then_some(anchor),
            ..frame(Key::of(id), if side {
                let mut r = beside(cx, rect, anchor.y + anchor.h * 0.5);
                if cx.app.config.dock.magnify != pilune_core::config::Magnify::Off
                    && cx.app.dock.is_some_and(|d| d.monitor == cx.monitor && d.x.is_some())
                    && matches!(place, Place::Card(Card::Windows(_) | Card::Group(_) | Card::Folder(_)) | Place::Menu(Menu::App(_) | Menu::Group(_) | Menu::Folder(_) | Menu::Windows))
                {
                    let extra = view::dock_height(cx) - cx.thickness();
                    r.x = (r.x + if cx.edge == Edge::Left { extra } else { -extra }).clamp(0., (screen_w - r.w).max(0.));
                }
                r
            } else if in_start { rect } else { at_edge(cx, rect) }, content)
        },
        true,
    );
    if matches!(place, Place::Card(Card::Control(_))) {
        popup.content.motion = Motion::QuickOpen;
    }
    Some(popup)
}

/// Khung Alt+Tab, giữa mép trên màn hình, kể cả khi thanh ở dưới.
pub fn switch(cx: &Cx, screen_w: f32) -> Frame<Action> {
    // Chừa chỗ cho bóng để bảng không lấn sang màn hình chạy trên GPU khác.
    let margin = Shadow::Large.margin();
    let room = screen_w - (2.0 * EDGE).max(margin[0] + margin[2]);
    let mut content = view::switch(cx, room);
    let size = layout(cx.ink, &content, room, f32::INFINITY).rect;
    let (fill, radius) = lift(&mut content);
    decorate_overlay(
        cx,
        Frame {
            fill: glass_fill(cx, fill),
            radius: [radius; 4],
            shadow: Shadow::Large,
            ..frame(Key::of("switch"), centered(screen_w, 10.0, (size.w, size.h)), content)
        },
        true,
    )
}

/// Khung duy nhất của cửa sổ Cài đặt. Bóng và góc bo do Windows lo.
pub fn settings(cx: &Cx, s: &pilune_core::settings::Settings) -> Frame<Action> {
    let mut content = view::settings::settings(cx, s);
    let (fill, _) = lift(&mut content);
    let (w, h) = view::settings::window_size(cx);
    decorate(cx, Frame { fill, ..frame(Key::of("settings"), RectF { x: 0.0, y: 0.0, w, h }, content) }, false)
}

/// Khung duy nhất của cửa sổ Trình quản lý tác vụ. Bóng và góc bo do Windows lo.
pub fn taskmgr(cx: &Cx, tm: &pilune_core::taskmgr::TaskMgrState) -> Frame<Action> {
    let mut content = view::taskmgr::taskmgr(cx, tm);
    let (fill, _) = lift(&mut content);
    let (w, h) = view::taskmgr::window_size(cx);
    decorate(cx, Frame { fill, ..frame(Key::of("taskmgr"), RectF { x: 0.0, y: 0.0, w, h }, content) }, false)
}

/// Kính lúp lúc lấy màu.
pub fn loupe(rect: RectF, content: Node<Action>) -> Frame<Action> {
    frame(Key::of("loupe-frame"), rect, content)
}

/// Màu trong suốt vẫn là nền hợp lệ, dùng cho khung không có nền riêng.
pub fn is_clear(f: &Fill) -> bool {
    matches!(f, Fill::Color(Color { a, .. }) if *a == 0.0)
}
