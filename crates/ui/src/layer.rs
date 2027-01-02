//! So sánh hai cây lớp để chỉ di chuyển hoặc vẽ lại đúng lớp đổi, và điều khiển chuyển động lớp
//! bằng `Windows.UI.Composition` cho đủ 7 chế độ [`Motion`].

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use pilune_core::color::Color;
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Foundation::TimeSpan;
use windows::UI::Color as UiColor;
use windows::UI::Composition::{
    CompositionBorderMode, CompositionDrawingSurface, CompositionEllipseGeometry, CompositionObject,
    CompositionGeometricClip, CompositionPropertySet, CompositionRoundedRectangleGeometry,
    CompositionStretch, CompositionStrokeCap, CompositionSurfaceBrush, Compositor, ContainerVisual,
    KeyFrameAnimation, ScalarKeyFrameAnimation, ShapeVisual, SpriteVisual, Visual,
};
use windows::core::{Interface, h};

use crate::layout::{Laid, RectF};
use crate::node::{Fill, INK, Icon, Key, Kick, Kind, Motion, Node, Shape, TextStyle};
use crate::paint::{Ink, draw_layer_to_target, draw_text_in};
use crate::painter::WarpPainter;
use crate::spring::{Spring, TrackedSpring, TrackedSpring2};

/// Vùng đệm trong suốt 1 px quanh mỗi lớp mặt vẽ để không răng cưa khi trượt ở vị trí lẻ.
pub(crate) const LAYER_PAD_PX: i32 = 1;

#[derive(Clone, Debug, PartialEq)]
pub struct LayerSpec {
    pub key: Key,
    pub parent: Option<Key>,
    pub rect: RectF,
    pub motion: Motion,
    pub scroll: bool,
    pub content_hash: u64,
    pub opacity: f32,
    pub zoom: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayerTree {
    pub layers: Vec<LayerSpec>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LayerOp {
    FadeIn {
        key: Key,
        to: RectF,
        motion: Motion,
    },
    FadeOut {
        key: Key,
        motion: Motion,
    },
    Move {
        key: Key,
        from: RectF,
        to: RectF,
        motion: Motion,
    },
    Repaint {
        key: Key,
        motion: Motion,
    },
    Zoom {
        key: Key,
        to: f32,
    },
}

// ---- Băm nội dung hiển thị của từng lớp (FNV-1a 64-bit) ----

struct Hasher(u64);

impl Hasher {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn byte(&mut self, b: u8) {
        self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }

    fn bytes(&mut self, data: &[u8]) {
        for &b in data {
            self.byte(b);
        }
    }

    fn u32(&mut self, v: u32) {
        self.bytes(&v.to_le_bytes());
    }

    fn u64(&mut self, v: u64) {
        self.bytes(&v.to_le_bytes());
    }

    fn f32_q(&mut self, v: f32) {
        // Lượng tử 1/100 px để tránh nhiễu dấu phẩy động không làm vẽ lại thừa.
        let q = if v.is_finite() {
            (v * 100.0).round() as i32
        } else {
            i32::MAX
        };
        self.bytes(&q.to_le_bytes());
    }

    fn color(&mut self, c: Color) {
        self.byte(c.r);
        self.byte(c.g);
        self.byte(c.b);
        self.f32_q(c.a);
    }

    fn fill(&mut self, f: &Fill) {
        match f {
            Fill::Color(c) => {
                self.byte(1);
                self.color(*c);
            }
            Fill::Down(stops) => {
                self.byte(2);
                self.u32(stops.len() as u32);
                for &(y, c) in stops {
                    self.f32_q(y);
                    self.color(c);
                }
            }
            Fill::Fade(stops) => {
                self.byte(3);
                self.u32(stops.len() as u32);
                for &(t, c) in stops {
                    self.f32_q(t);
                    self.color(c);
                }
            }
            Fill::Pic(p) => {
                self.byte(4);
                self.u64(Arc::as_ptr(&p.0) as usize as u64);
                self.u32(p.0.w);
                self.u32(p.0.h);
            }
            Fill::Mica(pic, bounds) => {
                self.byte(6);
                self.u64(Arc::as_ptr(&pic.0) as usize as u64);
                for &v in bounds { self.f32_q(v); }
            }
            Fill::Lens(lens, inner) => {
                self.fill(&Fill::Mica(lens.pic.clone(), lens.bounds));
                self.byte(u8::from(lens.rim));
                self.fill(inner);
            }
            Fill::Glass(inner) => {
                self.byte(5);
                self.fill(inner);
            }
        }
    }

    fn style(&mut self, s: TextStyle) {
        self.byte(s.font as u8);
        self.f32_q(s.size);
        self.u32(crate::text::effective_weight(s.weight));
        self.f32_q(s.spacing);
        self.f32_q(s.line);
        self.u32(s.lines);
    }
}

/// Lớp sẽ phóng to thì vẽ sẵn gấp đôi cỡ, để lúc to vẫn nét.
fn fineness<A>(n: &Node<A>) -> f32 {
    if n.zoom.is_some() && !matches!(n.motion, Motion::Lyric(_)) { 2.0 } else { 1.0 }
}

/// Cạnh dài nhất của một mặt vẽ, pixel thật: giới hạn texture của Direct3D 11.
const MAX_SIDE_PX: f32 = 16384.0;

/// Nút cuộn vẽ hết phần nội dung của mình, kể cả phần đang khuất: lúc cuộn thì mặt vẽ chỉ trượt đi, còn cắt theo
/// khung nhìn là việc của `holder`. Con nào là lớp riêng thì tự có mặt vẽ, nên không tính vào đây.
fn unrolled<'a, A>(n: &Node<A>, l: &'a Laid, scale: f32) -> Cow<'a, Laid> {
    let bottom = if n.scroll { painted_bottom(n, l) } else { 0.0 };
    let h = (bottom - l.rect.y).min((MAX_SIDE_PX - 2.0 * LAYER_PAD_PX as f32) / scale);
    if h <= l.rect.h {
        return Cow::Borrowed(l);
    }
    Cow::Owned(Laid { rect: RectF { h, ..l.rect }, kids: l.kids.clone() })
}

/// Mép dưới của phần được vẽ vào mặt của nút này.
fn painted_bottom<A>(n: &Node<A>, l: &Laid) -> f32 {
    let own = if n.fill.is_some() { l.rect.y + l.rect.h } else { l.rect.y };
    match &n.kind {
        Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids) => kids
            .iter()
            .zip(&l.kids)
            .filter(|(k, _)| k.key.is_none() && !matches!(k.kind, Kind::Input { .. }))
            .map(|(k, l)| painted_bottom(k, l))
            .fold(own, f32::max),
        Kind::Space => own,
        _ => l.rect.y + l.rect.h,
    }
}

/// Khối màu đặc bo góc: Windows tự vẽ từ bốn mép, nên đổi chỗ hay đổi cỡ đều không phải vẽ lại.
fn is_pure_stretch<A>(n: &Node<A>) -> bool {
    matches!(n.motion, Motion::Stretch | Motion::Jump)
        && n.key.is_some()
        && matches!(n.kind, Kind::Space)
        && matches!(n.fill, Some(Fill::Color(_)))
}

/// Lớp luôn nằm trên phần không khoá của nút chứa nó. Nên trong một `Stack`, thứ nằm trên một lớp cũng phải là lớp,
/// không thì nền chọn hay thanh trượt che mất icon ở trên. Hàm này đặt khoá cho những nút đó, theo vị trí trong cây.
pub(crate) fn lift<A>(n: &mut Node<A>, path: Key) {
    let path = n.key.unwrap_or(path);
    let at = |i: usize| Key((path.0 ^ (i as u64 + 1)).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(23));
    let stacked = matches!(n.kind, Kind::Stack(_));
    let (Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids)) = &mut n.kind else { return };
    let mut under = false;
    for (i, c) in kids.iter_mut().enumerate() {
        if stacked && under && !is_layer_boundary(c) && node_draws_in_layer(c, false) {
            c.key = Some(at(i));
        }
        under = under || covers(c);
        lift(c, at(i));
    }
}

/// Trong nút có lớp nào che được thứ khác không. Vòng số liệu và viền thì rỗng ở giữa.
fn covers<A>(n: &Node<A>) -> bool {
    match &n.kind {
        Kind::Shape(Shape::Ring { .. } | Shape::Edge { .. }) => false,
        Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids) => n.key.is_some() || kids.iter().any(covers),
        _ => is_layer_boundary(n),
    }
}

fn is_layer_boundary<A>(n: &Node<A>) -> bool {
    n.key.is_some() || matches!(n.kind, Kind::Input { .. } | Kind::Surface(_))
}

pub(crate) fn synthetic_input_key(parent: Key, index: usize) -> Key {
    Key(parent.0 ^ ((index as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x51a7_beef_1234_5678))
}

fn node_draws_in_layer<A>(n: &Node<A>, is_root: bool) -> bool {
    if !is_root && is_layer_boundary(n) {
        return false;
    }
    if n.opacity <= 0.0 {
        return false;
    }
    if n.fill.is_some() {
        return true;
    }
    match &n.kind {
        Kind::Text(s, _) => !s.is_empty(),
        Kind::Icon(_, sz) => *sz > 0.0,
        Kind::Pic(_) | Kind::Shape(_) | Kind::Input { .. } | Kind::Surface(_) => true,
        Kind::Space | Kind::Window(_) => false,
        Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids) => {
            kids.iter().any(|c| node_draws_in_layer(c, false))
        }
    }
}

fn hash_node_content<A>(
    h: &mut Hasher,
    n: &Node<A>,
    l: &Laid,
    origin: (f32, f32),
    inherited_color: Color,
    is_root: bool,
) {
    if !is_root && is_layer_boundary(n) {
        return;
    }
    // Bỏ qua các nút bố cục/khoảng trống không vẽ điểm ảnh nào trong lớp này.
    if !node_draws_in_layer(n, is_root) {
        if is_root {
            h.byte(0);
        }
        return;
    }
    let color = n.color.unwrap_or(inherited_color);
    if !is_root {
        h.f32_q(l.rect.x - origin.0);
        h.f32_q(l.rect.y - origin.1);
        h.f32_q(l.rect.w);
        h.f32_q(l.rect.h);
        h.f32_q(n.opacity);
    } else if !is_pure_stretch(n) {
        h.f32_q(l.rect.w);
        h.f32_q(l.rect.h);
    }
    if is_root {
        h.byte(u8::from(n.zoom.is_some()));
    }
    h.f32_q(n.radius);
    h.color(color);
    for p in n.pad {
        h.f32_q(p);
    }
    h.byte(n.justify as u8);
    h.byte(n.align as u8);
    h.byte(u8::from(n.scroll));
    match &n.fill {
        Some(f) => {
            h.byte(1);
            h.fill(f);
        }
        None => h.byte(0),
    }

    match &n.kind {
        Kind::Row(kids) => {
            h.byte(10);
            for (c, cl) in kids.iter().zip(l.kids.iter()) {
                hash_node_content(h, c, cl, origin, color, false);
            }
        }
        Kind::Col(kids) => {
            h.byte(11);
            for (c, cl) in kids.iter().zip(l.kids.iter()) {
                hash_node_content(h, c, cl, origin, color, false);
            }
        }
        Kind::Stack(kids) => {
            h.byte(12);
            for (c, cl) in kids.iter().zip(l.kids.iter()) {
                hash_node_content(h, c, cl, origin, color, false);
            }
        }
        Kind::Text(s, st) => {
            h.byte(13);
            h.u32(s.len() as u32);
            h.bytes(s.as_bytes());
            h.style(*st);
        }
        Kind::Icon(Icon(name), sz) => {
            h.byte(14);
            h.bytes(name.as_bytes());
            h.f32_q(*sz);
        }
        Kind::Pic(p) => {
            h.byte(15);
            h.u64(Arc::as_ptr(&p.0) as usize as u64);
            h.u32(p.0.w);
            h.u32(p.0.h);
        }
        Kind::Shape(sh) => {
            h.byte(16);
            match sh {
                Shape::Ring {
                    radius,
                    width,
                    value,
                    color: c,
                    track,
                } => {
                    h.byte(1);
                    h.f32_q(*radius);
                    h.f32_q(*width);
                    h.f32_q(*value);
                    h.color(*c);
                    h.color(*track);
                }
                Shape::Bar {
                    value,
                    color: c,
                    track,
                } => {
                    h.byte(2);
                    // Đồng hồ tự chạy trên Composition, không dừng nó mỗi khi có sự kiện khác.
                    if !matches!(n.motion, Motion::Progress(_)) { h.f32_q(*value); }
                    h.color(*c);
                    h.color(*track);
                }
                Shape::Line {
                    points,
                    width,
                    color: c,
                    area,
                } => {
                    h.byte(3);
                    h.u32(points.len() as u32);
                    for &pt in points {
                        h.f32_q(pt);
                    }
                    h.f32_q(*width);
                    h.color(*c);
                    if let Some(a) = area {
                        h.byte(1);
                        h.color(*a);
                    } else {
                        h.byte(0);
                    }
                }
                Shape::Dots { columns, total, elapsed, color, track, today } => {
                    h.byte(6);
                    for v in [columns,total,elapsed] { h.u32(u32::from(*v)); }
                    for c in [color,track,today] { h.color(*c); }
                }
                Shape::Terminal(line) => { h.byte(5); h.u64(line.hash()); }
                Shape::Qr(code) => { h.byte(7); for dark in code.squares() { h.byte(u8::from(*dark)); } }
                Shape::Edge {
                    width,
                    value,
                    color: c,
                } => {
                    h.byte(4);
                    h.f32_q(*width);
                    h.f32_q(*value);
                    h.color(*c);
                }
            }
        }
        Kind::Input { hint, style, live, secret, .. } => {
            h.byte(if *secret { 19 } else { 17 });
            h.bytes(hint.as_bytes());
            h.bytes(live.as_ref().map_or(b"", |l| l.value.as_bytes()));
            h.style(*style);
        }
        Kind::Surface(s) => {
            h.byte(20);
            h.u64(s.id);
            h.f32_q(s.blur);
            h.f32_q(s.art_opacity);
            match s.base_tint {
                Some(c) => {
                    h.byte(1);
                    h.color(c);
                }
                None => h.byte(0),
            }
            h.byte(u8::from(s.edge_fade));
            h.u32(s.fade_ms);
            h.byte(u8::from(s.brush.is_some()));
        }
        Kind::Space | Kind::Window(_) => h.byte(18),
    }
}

/// Trích danh sách lớp từ cây nút đã bố cục.
pub fn extract<A>(root_key: Key, node: &Node<A>, laid: &Laid) -> LayerTree {
    #[cfg(feature = "measure")]
    let _span = crate::measure::span("hash");
    let mut layers = Vec::new();
    let mut input_seq = 0usize;
    extract_rec(
        node,
        laid,
        root_key,
        None,
        (0.0, 0.0),
        INK,
        1.0,
        true,
        &mut input_seq,
        &mut layers,
    );
    LayerTree { layers }
}

#[allow(clippy::too_many_arguments)]
fn extract_rec<A>(
    n: &Node<A>,
    l: &Laid,
    root_key: Key,
    scroll_parent: Option<Key>,
    scroll_origin: (f32, f32),
    inherited_color: Color,
    // Tích độ mờ của các nút cha: lớp con không nằm trong hình của cha nên phải tự mang theo.
    parent_opacity: f32,
    is_root: bool,
    input_seq: &mut usize,
    out: &mut Vec<LayerSpec>,
) {
    let color = n.color.unwrap_or(inherited_color);
    let mut next_scroll_parent = scroll_parent;
    let mut next_scroll_origin = scroll_origin;

    if is_root || is_layer_boundary(n) {
        let key = if let Some(k) = n.key {
            k
        } else if is_root {
            root_key
        } else {
            let idx = *input_seq;
            *input_seq += 1;
            synthetic_input_key(root_key, idx)
        };
        let mut h = Hasher::new();
        hash_node_content(&mut h, n, l, (l.rect.x, l.rect.y), color, true);
        let rel_rect = RectF {
            x: l.rect.x - scroll_origin.0,
            y: l.rect.y - scroll_origin.1,
            w: l.rect.w,
            h: l.rect.h,
        };
        out.push(LayerSpec {
            key,
            parent: scroll_parent,
            rect: rel_rect,
            motion: n.motion,
            scroll: n.scroll,
            content_hash: h.0,
            opacity: parent_opacity * n.opacity,
            zoom: n.zoom.map_or(1.0, |z| z.by),
        });
        if n.scroll {
            next_scroll_parent = Some(key);
            next_scroll_origin = (l.rect.x, l.rect.y);
        }
    }

    match &n.kind {
        Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids) => {
            for (c, cl) in kids.iter().zip(l.kids.iter()) {
                extract_rec(
                    c,
                    cl,
                    root_key,
                    next_scroll_parent,
                    next_scroll_origin,
                    color,
                    parent_opacity * n.opacity,
                    false,
                    input_seq,
                    out,
                );
            }
        }
        _ => {}
    }
}

fn rect_moved(a: RectF, b: RectF, motion: Motion) -> bool {
    let pos_diff = (a.x - b.x).abs() > 0.01 || (a.y - b.y).abs() > 0.01;
    if matches!(motion, Motion::Stretch | Motion::Jump) {
        pos_diff || (a.w - b.w).abs() > 0.01 || (a.h - b.h).abs() > 0.01
    } else {
        pos_diff
    }
}

/// So hai cây lớp: cùng khoá cùng nội dung khác chỗ -> chỉ `Move`; khác nội dung -> `Repaint` đúng lớp đó;
/// mất khoá -> `FadeOut`; khoá mới -> `FadeIn`; không đổi -> rỗng.
pub fn diff(old: &LayerTree, new: &LayerTree) -> Vec<LayerOp> {
    #[cfg(feature = "measure")]
    let _span = crate::measure::span("diff");
    let old_map: HashMap<Key, &LayerSpec> = old.layers.iter().map(|s| (s.key, s)).collect();
    let new_keys: HashSet<Key> = new.layers.iter().map(|s| s.key).collect();
    let mut ops = Vec::new();

    for spec in &old.layers {
        if !new_keys.contains(&spec.key) {
            ops.push(LayerOp::FadeOut {
                key: spec.key,
                motion: spec.motion,
            });
        }
    }

    for spec in &new.layers {
        match old_map.get(&spec.key) {
            None => ops.push(LayerOp::FadeIn {
                key: spec.key,
                to: spec.rect,
                motion: spec.motion,
            }),
            Some(prev) => {
                if rect_moved(prev.rect, spec.rect, spec.motion) {
                    ops.push(LayerOp::Move {
                        key: spec.key,
                        from: prev.rect,
                        to: spec.rect,
                        motion: spec.motion,
                    });
                }
                if prev.content_hash != spec.content_hash {
                    ops.push(LayerOp::Repaint {
                        key: spec.key,
                        motion: spec.motion,
                    });
                }
                if (prev.zoom - spec.zoom).abs() > 0.001 {
                    ops.push(LayerOp::Zoom { key: spec.key, to: spec.zoom });
                }
            }
        }
    }

    ops
}

/// Chỉ số các ký tự đổi giữa hai chuỗi khi dùng [`Motion::Roll`].
/// Nếu cùng độ dài ký tự, chỉ trả về các vị trí khác nhau (giữ yên chữ số và dấu `:` không đổi).
pub fn roll_changed_indices(old: &str, new: &str) -> Vec<usize> {
    if old == new {
        return Vec::new();
    }
    let a: Vec<char> = old.chars().collect();
    let b: Vec<char> = new.chars().collect();
    if a.len() == b.len() {
        a.iter()
            .zip(b.iter())
            .enumerate()
            .filter_map(|(i, (ca, cb))| (ca != cb).then_some(i))
            .collect()
    } else {
        (0..b.len()).collect()
    }
}

// ---- Tầng hiển thị Windows.UI.Composition cho cây lớp ----

pub(crate) fn to_ui_color(c: Color) -> UiColor {
    UiColor {
        A: (c.a.clamp(0.0, 1.0) * 255.0).round() as u8,
        R: c.r,
        G: c.g,
        B: c.b,
    }
}

fn ticks_ms(ms: u64) -> TimeSpan {
    TimeSpan {
        duration: (ms as i64) * 10_000,
    }
}

pub(crate) fn start_scalar_fade(
    comp: &Compositor,
    visual: &Visual,
    prop: &windows::core::HSTRING,
    from: Option<f32>,
    to: f32,
    duration_ms: u64,
    delay_ms: u64,
) {
    let Ok(anim) = comp.CreateScalarKeyFrameAnimation() else {
        return;
    };
    let _ = anim.SetDuration(ticks_ms(duration_ms.max(1)));
    if delay_ms > 0 {
        let _ = anim.SetDelayTime(ticks_ms(delay_ms));
    }
    if let Some(start) = from {
        let _ = anim.InsertKeyFrame(0.0, start);
    }
    let _ = anim.InsertKeyFrame(1.0, to);
    let _ = visual.StartAnimation(prop, &anim);
}

/// Đổi ngay một thuộc tính có thể đang chuyển động. Lò xo của Composition còn chạy ngầm một hai giây sau khi mắt thấy
/// đã đứng yên, và trong lúc đó `Set…` bị bỏ qua, kể cả sau `StopAnimation`: chữ số kẹt ở chỗ cũ, đè lên nhau.
/// Chỉ một chuyển động mới mới thay được chuyển động cũ, nên đi tới đích trong 1 ms.
///
/// It must also *start* at the target. An animation shows its first keyframe for a whole screen frame, and without one
/// that is the old value: a mouse that reports faster than the screen refreshes restarted it every time, so a dragged
/// item stood still for up to 0.8 s and then leapt.
pub(crate) trait Jump: Copy {
    fn anim(self, comp: &Compositor) -> windows::core::Result<KeyFrameAnimation>;
}

macro_rules! jump {
    ($value:ty, $create:ident) => {
        impl Jump for $value {
            fn anim(self, comp: &Compositor) -> windows::core::Result<KeyFrameAnimation> {
                let anim = comp.$create()?;
                anim.SetDuration(ticks_ms(1))?;
                anim.InsertKeyFrame(0.0, self)?;
                anim.InsertKeyFrame(1.0, self)?;
                anim.cast()
            }
        }
    };
}
jump!(f32, CreateScalarKeyFrameAnimation);
jump!(Vector2, CreateVector2KeyFrameAnimation);
jump!(Vector3, CreateVector3KeyFrameAnimation);

fn selection_animation(comp: &Compositor, end: Vector3, elapsed: Duration, reduced: bool) -> windows::core::Result<KeyFrameAnimation> {
    let ms = (90. * crate::spring::tune().1).round() as u64;
    if reduced || elapsed < Duration::from_millis(ms) {
        return end.anim(comp);
    }
    // The compositor moves the ring. Selection and Alt release never wait for it.
    let anim = comp.CreateVector3KeyFrameAnimation()?;
    anim.SetDuration(ticks_ms(ms))?;
    let ease = comp.CreateCubicBezierEasingFunction(Vector2 { x: 0.2, y: 0.8 }, Vector2 { x: 0.4, y: 1. })?;
    anim.InsertKeyFrameWithEasingFunction(1., end, &ease)?;
    anim.cast()
}

pub(crate) fn jump_to(
    comp: &Compositor,
    on: &impl Interface,
    prop: &windows::core::HSTRING,
    value: impl Jump,
) -> windows::core::Result<()> {
    on.cast::<CompositionObject>()?.StartAnimation(prop, &value.anim(comp)?)
}

struct OwnedSurface {
    visual: SpriteVisual,
    surface: CompositionDrawingSurface,
    brush: CompositionSurfaceBrush,
    phys_w: i32,
    phys_h: i32,
    sweep: Option<Box<LiveSweep>>,
    // None nếu không có hoạt ảnh Scale, false nếu giữ nguyên khung.
    drifting: Option<bool>,
}

/// Phần chưa hát tới.
pub(crate) const SWEEP_DIM: f32 = 0.68;
/// Overlapping copies soften the leading edge of the highlight.
const SWEEP_EDGE: [(f32, f32); 3] = [(10., 0.33), (5., 0.49), (0., 1.)];

struct LiveSweep {
    clock: crate::node::Sweep,
    started: Instant,
    words: Vec<ContainerVisual>,
}

impl LiveSweep {
    fn close(self, parent: &ContainerVisual) {
        for word in self.words {
            if let Ok(kids) = parent.Children() { let _ = kids.Remove(&word); }
            let _ = word.Close();
        }
    }
}

impl OwnedSurface {
    fn drift(&mut self, comp: &Compositor, playing: Option<bool>) -> windows::core::Result<()> {
        if self.drifting == playing { return Ok(()) }
        match playing {
            None => {
                self.visual.StopAnimation(h!("Scale"))?;
                self.visual.SetScale(Vector3 { x: 1., y: 1., z: 1. })?;
            }
            Some(true) if self.drifting.is_none() => {
                // Tâm lệch tạo độ trôi nhỏ với một hoạt ảnh, không dịch mép ảnh vào trong.
                self.visual.SetCenterPoint(Vector3 {
                    x: self.phys_w as f32 * 0.32, y: self.phys_h as f32 * 0.58, z: 0.,
                })?;
                let ease = comp.CreateCubicBezierEasingFunction(
                    Vector2 { x: 0.42, y: 0. }, Vector2 { x: 0.58, y: 1. },
                )?;
                let anim = comp.CreateVector3KeyFrameAnimation()?;
                anim.SetDuration(ticks_ms(24_000))?;
                anim.SetIterationBehavior(windows::UI::Composition::AnimationIterationBehavior::Forever)?;
                let scale = |s| Vector3 { x: s, y: s, z: 1. };
                anim.InsertKeyFrame(0., scale(1.))?;
                anim.InsertKeyFrameWithEasingFunction(0.5, scale(1.045), &ease)?;
                anim.InsertKeyFrameWithEasingFunction(1., scale(1.), &ease)?;
                self.visual.StartAnimation(h!("Scale"), &anim)?;
            }
            Some(false) if self.drifting.is_none() => return Ok(()),
            Some(play) => {
                let controller = self.visual.TryGetAnimationController(h!("Scale"))?;
                if play { controller.Resume()?; } else { controller.Pause()?; }
            }
        }
        self.drifting = playing;
        Ok(())
    }

    fn sync_sweep<A>(&mut self, comp: &Compositor, host: &ContainerVisual, n: &Node<A>, width: f32,
        scale: f32, now: Instant) -> windows::core::Result<()> {
        let wanted = n.sweep.as_deref();
        if let (Some(live), Some(next)) = (&self.sweep, wanted) {
            let elapsed = if live.clock.playing { now.duration_since(live.started).as_millis() as u64 } else { 0 };
            if next.playing == live.clock.playing && next.marks == live.clock.marks
                && next.position.abs_diff(live.clock.position.saturating_add(elapsed)) < 45 {
                return Ok(());
            }
        }
        if let Some(old) = self.sweep.take() {
            old.close(host);
            self.visual.SetOpacity(1.)?;
        }
        let (Some(clock), Kind::Text(s, style)) = (wanted, &n.kind) else { return Ok(()) };
        // Mỗi chữ là một nhóm bản sao cùng ảnh chữ, cắt đúng phần của mình. Tạo một lần lúc vào câu, sau đó compositor
        // tự chạy: chữ sáng dần từ trái sang với viền mềm và nảy nhẹ đúng lúc được hát.
        let mut words = Vec::new();
        let linear = comp.CreateLinearEasingFunction()?;
        let ease = comp.CreateCubicBezierEasingFunction(Vector2 { x: 0.33, y: 0. }, Vector2 { x: 0.3, y: 1. })?;
        let (size, origin) = (self.visual.Size()?, self.visual.Offset()?);
        let right = |x: f32| (self.phys_w as f32 - (n.pad[0] + x) * scale - 1.).max(0.);
        let pos = clock.position;
        let list = clock.words(s, *style, width);
        let fresh = clock.playing && list.first().is_some_and(|w| pos < w.start + 500);
        for word in list {
            let group = comp.CreateContainerVisual()?;
            group.SetSize(size)?;
            group.SetOffset(origin)?;
            let clip = comp.CreateInsetClip()?;
            let top = (word.top + n.pad[1]) * scale + 1.;
            clip.SetTopInset(top)?;
            clip.SetBottomInset((self.phys_h as f32 - top - word.height * scale).max(0.))?;
            clip.SetLeftInset(((n.pad[0] + word.x) * scale + 1.).round())?;
            clip.SetRightInset(right(word.to).round())?;
            group.SetClip(&clip)?;
            let kids = group.Children()?;
            let copy = |opacity: f32| -> windows::core::Result<SpriteVisual> {
                let copy = comp.CreateSpriteVisual()?;
                copy.SetBrush(&self.brush)?;
                copy.SetSize(size)?;
                copy.SetOpacity(opacity)?;
                kids.InsertAtTop(&copy)?;
                Ok(copy)
            };
            if pos >= word.end {
                copy(1.)?;
            } else {
                let dim = copy(SWEEP_DIM)?;
                if fresh {
                    // Câu vừa tới lượt: mờ dần từ mức đang thấy, không sụp tối một nhịp.
                    let fade = comp.CreateScalarKeyFrameAnimation()?;
                    fade.SetDuration(ticks_ms(260))?;
                    fade.InsertKeyFrame(0., 0.8)?;
                    fade.InsertKeyFrame(1., SWEEP_DIM)?;
                    dim.StartAnimation(h!("Opacity"), &fade)?;
                }
                let sung = (pos.saturating_sub(word.start) as f32 / (word.end - word.start) as f32).min(1.);
                let wait = word.start.saturating_sub(pos);
                let left = word.end - pos.max(word.start);
                for (lead, opacity) in SWEEP_EDGE {
                    let lit = copy(opacity)?;
                    let clip = comp.CreateInsetClip()?;
                    let at = |t: f32| right(word.x + (word.to + lead - word.x) * t);
                    // Chưa tới lượt thì giấu hẳn, kể cả nét chờm qua mép chữ.
                    clip.SetRightInset(if pos < word.start { size.x } else { at(sung) })?;
                    lit.SetClip(&clip)?;
                    if clock.playing {
                        let anim = comp.CreateScalarKeyFrameAnimation()?;
                        anim.SetDelayTime(ticks_ms(wait))?;
                        anim.SetDuration(ticks_ms(left.min(3_600_000)))?;
                        anim.InsertKeyFrame(0., at(sung))?;
                        anim.InsertKeyFrameWithEasingFunction(1., at(1.), &linear)?;
                        clip.StartAnimation(h!("RightInset"), &anim)?;
                    }
                }
                if clock.playing && pos <= word.start {
                    let hop = comp.CreateScalarKeyFrameAnimation()?;
                    hop.SetDelayTime(ticks_ms(wait))?;
                    hop.SetDuration(ticks_ms((word.end - word.start).clamp(420, 1_400)))?;
                    hop.InsertKeyFrame(0., origin.y)?;
                    hop.InsertKeyFrameWithEasingFunction(0.35, origin.y - style.size * 0.08 * scale, &ease)?;
                    hop.InsertKeyFrameWithEasingFunction(1., origin.y, &ease)?;
                    group.StartAnimation(h!("Offset.Y"), &hop)?;
                }
            }
            host.Children()?.InsertAtTop(&group)?;
            words.push(group);
        }
        self.visual.SetOpacity(if words.is_empty() { 1. } else { 0. })?;
        self.sweep = Some(Box::new(LiveSweep { clock: clock.clone(), started: now, words }));
        Ok(())
    }

    fn close(self, parent: &ContainerVisual) {
        if let Some(sweep) = self.sweep { sweep.close(parent); }
        if self.drifting.is_some() { let _ = self.visual.StopAnimation(h!("Scale")); }
        crate::painter::note_freed(self.phys_w as usize * self.phys_h as usize * 4);
        let _ = self.visual.StopAnimation(h!("Offset"));
        let _ = self.visual.StopAnimation(h!("Offset.X"));
        let _ = self.visual.StopAnimation(h!("Offset.Y"));
        let _ = self.visual.StopAnimation(h!("Opacity"));
        if let Ok(kids) = parent.Children() {
            let _ = kids.Remove(&self.visual);
        }
        let _ = self.visual.SetBrush(None::<&windows::UI::Composition::CompositionBrush>);
        let _ = self.brush.Close();
        let _ = self.surface.Close();
        let _ = self.visual.Close();
    }
}

struct FadingItem {
    container: Option<ContainerVisual>,
    clip: Option<windows::UI::Composition::InsetClip>,
    surfaces: Vec<OwnedSurface>,
    expires_at: Instant,
}

impl FadingItem {
    fn close(self, parent: &ContainerVisual) {
        if let Some(c) = self.container {
            for s in self.surfaces {
                s.close(&c);
            }
            let _ = c.SetClip(None::<&windows::UI::Composition::CompositionClip>);
            if let Some(cl) = self.clip {
                let _ = cl.Close();
            }
            if let Ok(kids) = parent.Children() {
                let _ = kids.Remove(&c);
            }
            let _ = c.Close();
        } else {
            for s in self.surfaces {
                s.close(parent);
            }
        }
    }
}

struct StretchVisual {
    shape_visual: ShapeVisual,
    geom: CompositionRoundedRectangleGeometry,
    props: CompositionPropertySet,
    wave: Option<ScalarKeyFrameAnimation>,
    l: TrackedSpring,
    t: TrackedSpring,
    r: TrackedSpring,
    b: TrackedSpring,
    color: Color,
    radius: f32,
}

impl StretchVisual {
    fn wave_edge(&mut self, comp: &Compositor, prop: &windows::core::HSTRING, to: f32) -> windows::core::Result<()> {
        // StartAnimation lấy bản sao, dùng chung khuôn cho cả hai mép cột.
        let anim = match &self.wave {
            Some(anim) => anim,
            None => {
                let anim = comp.CreateScalarKeyFrameAnimation()?;
                anim.SetDuration(ticks_ms(100))?;
                self.wave.insert(anim)
            }
        };
        anim.InsertKeyFrame(1., to)?;
        self.props.StartAnimation(prop, anim)
    }

    fn close(self, parent: &ContainerVisual) {
        let _ = self.geom.StopAnimation(h!("Offset"));
        let _ = self.geom.StopAnimation(h!("Size"));
        let _ = self.props.StopAnimation(h!("L"));
        let _ = self.props.StopAnimation(h!("T"));
        let _ = self.props.StopAnimation(h!("R"));
        let _ = self.props.StopAnimation(h!("B"));
        if let Ok(kids) = parent.Children() {
            let _ = kids.Remove(&self.shape_visual);
        }
        let _ = self.geom.Close();
        let _ = self.props.Close();
        let _ = self.shape_visual.Close();
    }

    fn is_settled(&self, now: Instant) -> bool {
        self.l.is_settled(now, 0.25, 2.0)
            && self.t.is_settled(now, 0.25, 2.0)
            && self.r.is_settled(now, 0.25, 2.0)
            && self.b.is_settled(now, 0.25, 2.0)
    }

    fn max_deadline(&self) -> Option<Instant> {
        [
            self.l.settle_deadline(),
            self.t.settle_deadline(),
            self.r.settle_deadline(),
            self.b.settle_deadline(),
        ]
        .into_iter()
        .flatten()
        .max()
    }
}

enum ValueVisualKind {
    Ring {
        shape_visual: ShapeVisual,
        track_geom: Option<CompositionEllipseGeometry>,
        value_geom: CompositionEllipseGeometry,
        radius: f32,
        width: f32,
        color: Color,
        track: Color,
    },
    Bar {
        track_visual: Option<ShapeVisual>,
        track_geom: Option<CompositionRoundedRectangleGeometry>,
        fill_geom: CompositionRoundedRectangleGeometry,
        clip_geom: CompositionRoundedRectangleGeometry,
        clip: CompositionGeometricClip,
        fill_visual: ShapeVisual,
        full_w: f32,
        ends_at: Option<Instant>,
        color: Color,
        track: Color,
    },
    Edge {
        shape_visual: ShapeVisual,
        geom: CompositionRoundedRectangleGeometry,
        width: f32,
        color: Color,
    },
}

struct ValueVisual {
    root: ContainerVisual,
    kind: ValueVisualKind,
    val_track: TrackedSpring,
    size_px: (f32, f32),
}

impl ValueVisual {
    fn close(self, parent: &ContainerVisual) {
        match self.kind {
            ValueVisualKind::Ring {
                shape_visual,
                track_geom,
                value_geom,
                ..
            } => {
                let _ = value_geom.StopAnimation(h!("TrimEnd"));
                if let Ok(sh) = shape_visual.Shapes() {
                    let _ = sh.Clear();
                }
                let _ = shape_visual.Close();
                if let Some(tg) = track_geom {
                    let _ = tg.Close();
                }
                let _ = value_geom.Close();
            }
            ValueVisualKind::Bar {
                track_visual,
                track_geom,
                fill_geom,
                clip_geom,
                clip,
                fill_visual,
                ..
            } => {
                let _ = fill_geom.StopAnimation(h!("Size.X"));
                let _ = fill_visual.SetClip(None::<&windows::UI::Composition::CompositionClip>);
                if let Ok(sh) = fill_visual.Shapes() {
                    let _ = sh.Clear();
                }
                let _ = fill_visual.Close();
                let _ = clip.Close();
                let _ = clip_geom.Close();
                let _ = fill_geom.Close();
                if let Some(tv) = track_visual {
                    if let Ok(sh) = tv.Shapes() {
                        let _ = sh.Clear();
                    }
                    let _ = tv.Close();
                }
                if let Some(tg) = track_geom {
                    let _ = tg.Close();
                }
            }
            ValueVisualKind::Edge {
                shape_visual, geom, ..
            } => {
                let _ = geom.StopAnimation(h!("TrimEnd"));
                if let Ok(sh) = shape_visual.Shapes() {
                    let _ = sh.Clear();
                }
                let _ = shape_visual.Close();
                let _ = geom.Close();
            }
        }
        if let Ok(kids) = self.root.Children() {
            let _ = kids.RemoveAll();
        }
        if let Ok(kids) = parent.Children() {
            let _ = kids.Remove(&self.root);
        }
        let _ = self.root.Close();
    }

    fn is_settled(&self, now: Instant) -> bool {
        self.val_track.is_settled(now, 0.002, 0.02)
    }

    fn deadline(&self) -> Option<Instant> {
        self.val_track.settle_deadline()
    }
}

enum LayerBody {
    Surface {
        current: Option<OwnedSurface>,
        fading: Vec<FadingItem>,
        roll_meta: Option<(String, TextStyle, Color)>,
        roll_finish_text: Option<(String, TextStyle, Color, crate::node::Align, RectF)>,
    },
    Stretch(StretchVisual),
    Value(ValueVisual),
    External(crate::surface::ExternalVisual),
}

struct LiveLayer {
    parent_key: Option<Key>,
    holder: ContainerVisual,
    scroll_inner: Option<ContainerVisual>,
    /// Chỗ vẽ của chính nút cuộn, luôn nằm dưới mọi lớp con trong `scroll_inner`.
    own: Option<ContainerVisual>,
    scroll_clip: Option<windows::UI::Composition::InsetClip>,
    /// Vị trí cuộn đang đặt, hoặc đang trượt tới.
    scroll_px: f32,
    /// Vừa trượt tới bằng lò xo, nên lần cuộn kế không đặt thẳng vị trí được, xem [`jump_to`].
    glided: bool,
    grip: Option<(SpriteVisual, f32, f32)>,
    /// Chưa vẽ vì còn cách khung nhìn xa, chờ cuộn tới gần.
    unpainted: bool,
    pos_track: TrackedSpring2,
    /// Cỡ đang hiện của cả lớp: `zoom` nhân `press`.
    press_track: TrackedSpring,
    zoom: f32,
    press: f32,
    /// Hàng đứng yên khi phóng to, tính bằng pixel thật. `None` thì là giữa lớp.
    zoom_y: Option<f32>,
    /// Câu hát phóng từ mép trái để chữ luôn thẳng hàng. `None` thì là giữa lớp.
    zoom_x: Option<f32>,
    opacity: f32,
    opacity_until: Option<Instant>,
    size_px: (f32, f32),
    /// Hạt giống lắc hiện tại; `None` là đứng yên.
    wiggle_seed: Option<u64>,
    body: LayerBody,
}

const WIGGLE_AMP: f32 = 0.6;
const WIGGLE_KEYFRAMES: usize = 9;

fn wiggle_period_ms(seed: u64) -> u64 {
    240 + seed % 61
}

fn wiggle_phase_turns(seed: u64) -> f32 {
    let mix = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (seed >> 32);
    (mix as f32 / u64::MAX as f32).fract()
}

fn wiggle_deg_at(seed: u64, t: f32) -> f32 {
    WIGGLE_AMP * (std::f32::consts::TAU * (wiggle_phase_turns(seed) + t)).sin()
}

fn wiggle_keyframe_values(seed: u64) -> [f32; WIGGLE_KEYFRAMES] {
    std::array::from_fn(|i| wiggle_deg_at(seed, i as f32 / (WIGGLE_KEYFRAMES - 1) as f32))
}

impl LiveLayer {
    /// Bỏ hình đã vẽ, tới gần thì vẽ lại. Trả `false` khi lớp này không có hình nào để bỏ.
    fn forget(&mut self) -> bool {
        let host = self.own.as_ref().unwrap_or(&self.holder);
        let LayerBody::Surface { current, fading, roll_finish_text, .. } = &mut self.body else { return false };
        *roll_finish_text = None;
        self.unpainted = true;
        let had = current.is_some() || !fading.is_empty();
        fading.drain(..).for_each(|f| f.close(host));
        if let Some(s) = current.take() {
            s.close(host);
        }
        had
    }

    /// Đưa cỡ của cả lớp về `zoom` nhân `press`, giữ đà đang có.
    fn scale_to(&mut self, comp: &Compositor, spring: Spring, reduced_motion: bool, now: Instant) {
        let to = self.zoom * self.press;
        let y = self.zoom_y.unwrap_or(self.size_px.1 * 0.5);
        let _ = self.holder.SetCenterPoint(Vector3 { x: self.zoom_x.unwrap_or(self.size_px.0 * 0.5), y, z: 0.0 });
        let full = Vector3 { x: to, y: to, z: 1.0 };
        if reduced_motion {
            self.press_track.snap(to);
            let _ = jump_to(comp, &self.holder, h!("Scale"), full);
            return;
        }
        let v = self.press_track.retarget(spring, to, now);
        if let Ok(anim) = spring.vector3(comp, full, Some(Vector3 { x: v, y: v, z: 0.0 })) {
            let _ = self.holder.StartAnimation(h!("Scale"), &anim);
        }
    }

    fn move_grip(&self, y: f32) {
        if let Some((grip, x, ratio)) = &self.grip {
            let _ = grip.SetOffset(Vector3 { x: *x, y: (-y * ratio).max(0.), z: 0. });
        }
    }

    fn sync_wiggle(
        &mut self,
        comp: &Compositor,
        seed: Option<u64>,
        reduced_motion: bool,
    ) -> windows::core::Result<()> {
        let want = if reduced_motion { None } else { seed };
        if let Some(seed) = want {
            let cx = self.size_px.0 * 0.5;
            let cy = self.size_px.1 * 0.5;
            self.holder.SetCenterPoint(Vector3 { x: cx, y: cy, z: 0. })?;
            if self.wiggle_seed == Some(seed) {
                return Ok(());
            }
        } else if self.wiggle_seed == want {
            return Ok(());
        }
        self.wiggle_seed = want;
        self.holder.StopAnimation(h!("RotationAngleInDegrees"))?;
        if let Some(seed) = want {
            let cx = self.size_px.0 * 0.5;
            let cy = self.size_px.1 * 0.5;
            self.holder.SetCenterPoint(Vector3 { x: cx, y: cy, z: 0. })?;
            let linear = comp.CreateLinearEasingFunction()?;
            let anim = comp.CreateScalarKeyFrameAnimation()?;
            anim.SetDuration(ticks_ms(wiggle_period_ms(seed)))?;
            anim.SetIterationBehavior(windows::UI::Composition::AnimationIterationBehavior::Forever)?;
            for (i, deg) in wiggle_keyframe_values(seed).into_iter().enumerate() {
                let t = i as f32 / (WIGGLE_KEYFRAMES - 1) as f32;
                anim.InsertKeyFrameWithEasingFunction(t, deg, &linear)?;
            }
            self.holder.StartAnimation(h!("RotationAngleInDegrees"), &anim)?;
        } else {
            self.holder.SetRotationAngleInDegrees(0.)?;
        }
        Ok(())
    }

    fn scroll_to(&mut self, y: f32) {
        self.move_grip(y);
        if let Some(inner) = &self.scroll_inner
            && self.scroll_px != y
        {
            let to = Vector3 { x: 0.0, y, z: 0.0 };
            if std::mem::take(&mut self.glided) && let Ok(comp) = inner.Compositor() {
                let _ = jump_to(&comp, inner, h!("Offset"), to);
            }
            let _ = inner.SetOffset(to);
            self.scroll_px = y;
        }
    }

    fn close(self, parent: &ContainerVisual) {
        let host = self.own.as_ref().unwrap_or(&self.holder);
        match self.body {
            LayerBody::Surface {
                current,
                fading,
                ..
            } => {
                if let Some(s) = current {
                    s.close(host);
                }
                for f in fading {
                    f.close(host);
                }
            }
            LayerBody::Stretch(sv) => sv.close(host),
            LayerBody::Value(vv) => vv.close(host),
            LayerBody::External(ev) => ev.close(host),
        }
        if let Some((grip, ..)) = self.grip {
            let _ = grip.Close();
        }
        if let Some(inner) = self.scroll_inner {
            let _ = self.holder.SetClip(None::<&windows::UI::Composition::CompositionClip>);
            if let Some(cl) = self.scroll_clip {
                let _ = cl.Close();
            }
            if let Some(own) = self.own {
                let _ = own.Close();
            }
            if let Ok(kids) = self.holder.Children() {
                let _ = kids.Remove(&inner);
            }
            let _ = inner.Close();
        }
        let _ = self.holder.StopAnimation(h!("Offset"));
        let _ = self.holder.StopAnimation(h!("Offset.X"));
        let _ = self.holder.StopAnimation(h!("Offset.Y"));
        let _ = self.holder.StopAnimation(h!("Scale"));
        let _ = self.holder.StopAnimation(h!("Opacity"));
        if let Ok(kids) = parent.Children() {
            let _ = kids.Remove(&self.holder);
        }
        let _ = self.holder.Close();
    }

    fn is_settled(&self, now: Instant) -> bool {
        if !self.pos_track.is_settled(now) {
            return false;
        }
        if !self.press_track.is_settled(now, 0.002, 0.02) {
            return false;
        }
        if self.opacity_until.is_some_and(|t| now < t) {
            return false;
        }
        match &self.body {
            LayerBody::Surface { fading, .. } => fading.iter().all(|f| now >= f.expires_at),
            LayerBody::Stretch(sv) => sv.is_settled(now),
            LayerBody::Value(vv) => vv.is_settled(now),
            LayerBody::External(_) => true,
        }
    }

    fn next_deadline(&self, now: Instant) -> Option<Instant> {
        let mut best: Option<Instant> = None;
        let mut consider = |d: Option<Instant>| {
            if let Some(t) = d
                && t > now
            {
                best = Some(best.map_or(t, |b| b.min(t)));
            }
        };
        if !self.pos_track.is_settled(now) {
            consider(self.pos_track.settle_deadline());
        }
        if !self.press_track.is_settled(now, 0.002, 0.02) {
            consider(self.press_track.settle_deadline());
        }
        consider(self.opacity_until);
        match &self.body {
            LayerBody::Surface { fading, .. } => {
                for f in fading {
                    consider(Some(f.expires_at));
                }
            }
            LayerBody::Stretch(sv) => {
                if !sv.is_settled(now) {
                    consider(sv.max_deadline());
                }
            }
            LayerBody::Value(vv) => {
                if !vv.is_settled(now) {
                    consider(vv.deadline());
                }
            }
            LayerBody::External(_) => {}
        }
        best
    }
}

struct ExitingLayer {
    parent_key: Option<Key>,
    layer: LiveLayer,
    expires_at: Instant,
}

/// Tham chiếu tới một nút trong cây kèm bố cục và màu kế thừa, để vẽ lớp theo khoá.
struct NodeRef<'a, A> {
    node: &'a Node<A>,
    laid: &'a Laid,
    color: Color,
}

fn index_layer_nodes<'a, A>(
    node: &'a Node<A>,
    laid: &'a Laid,
    root_key: Key,
    inherited_color: Color,
    is_root: bool,
    input_seq: &mut usize,
    out: &mut HashMap<Key, NodeRef<'a, A>>,
) {
    let color = node.color.unwrap_or(inherited_color);
    if is_root || is_layer_boundary(node) {
        let key = if let Some(k) = node.key {
            k
        } else if is_root {
            root_key
        } else {
            let idx = *input_seq;
            *input_seq += 1;
            synthetic_input_key(root_key, idx)
        };
        out.insert(key, NodeRef { node, laid, color });
    }
    match &node.kind {
        Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids) => {
            for (c, cl) in kids.iter().zip(laid.kids.iter()) {
                index_layer_nodes(c, cl, root_key, color, false, input_seq, out);
            }
        }
        _ => {}
    }
}

/// Lớp nằm trong một nút cuộn thì chỉ vẽ khi cách khung nhìn không quá một khung.
fn near(specs: &HashMap<Key, &LayerSpec>, spec: &LayerSpec, scrolls: &HashMap<Key, f32>) -> bool {
    let Some(view) = spec.parent.and_then(|p| specs.get(&p)) else { return true };
    let top = scrolls.get(&view.key).copied().unwrap_or(0.0);
    let h = view.rect.h;
    spec.rect.y < top + 2.0 * h && spec.rect.y + spec.rect.h > top - h
}

/// Tập lớp `Windows.UI.Composition` đang sống cho một nội dung khung.
pub(crate) struct LayerSet {
    pub(crate) root: ContainerVisual,
    pub(crate) root_key: Key,
    pub(crate) width_px: f32,
    pub(crate) height_px: f32,
    tree: LayerTree,
    pointer_x: Option<(i32, u32)>,
    layers: HashMap<Key, LiveLayer>,
    exiting: Vec<ExitingLayer>,
    scale: f32,
}

impl LayerSet {
    /// Include the start of a shrinking icon until its scale settles. No
    /// per-tick sampling: only model changes and the settle timer need this.
    pub(crate) fn zoomed_bounds(&self, now: Instant) -> impl Iterator<Item = RectF> + '_ {
        self.tree.layers.iter().filter_map(move |spec| {
            let live = self.layers.get(&spec.key)?;
            let pivot = live.zoom_y? / self.scale;
            let by = if live.press_track.is_settled(now, 0.002, 0.02) {
                live.zoom
            } else {
                live.zoom.max(live.press_track.x0)
            };
            if by <= 1.0 { return None; }
            let r = spec.rect;
            let x = if live.pos_track.is_settled(now) { r.x } else { live.pos_track.x0.x / self.scale };
            Some(RectF {
                x: r.x.min(x) - r.w * (by - 1.) * 0.5,
                y: r.y - pivot * (by - 1.),
                w: r.w * by + (r.x - x).abs(),
                h: r.h * by,
            })
        })
    }

    /// Các cột trang trí không nhận chuột, đổi chiều cao quanh tâm mà không
    /// thay đổi kích thước hàng. Cập nhật luôn mốc cho lần diff cây kế tiếp.
    pub(crate) fn centered_heights(
        &mut self,
        comp: &Compositor,
        heights: &[(Key, f32)],
    ) -> windows::core::Result<bool> {
        let now = Instant::now();
        for &(key, h) in heights {
            let Some(spec) = self.tree.layers.iter_mut().find(|s| s.key == key) else { return Ok(false) };
            let Some(live) = self.layers.get_mut(&key) else { return Ok(false) };
            if spec.motion != Motion::Jump || !matches!(live.body, LayerBody::Stretch(_)) {
                return Ok(false);
            }
            let from = spec.rect;
            let to = RectF { y: from.y + (from.h - h) * 0.5, h, ..from };
            if rect_moved(from, to, spec.motion) {
                Self::apply_move(comp, live, from, to, spec.motion, self.scale, false, now)?;
                spec.rect = to;
            }
        }
        Ok(true)
    }

    // Composite the incoming wallpaper and scrim as one unit, behind both page bodies.
    pub(crate) fn stage_backdrop(&self, comp: &Compositor, incoming: &Self) -> windows::core::Result<ContainerVisual> {
        let group = comp.CreateContainerVisual()?;
        group.SetOpacity(0.)?;
        let children = self.root.Children()?;
        if let Some(last) = self.backdrop_end() {
            children.InsertAbove(&group, &self.layers[&self.tree.layers[last].key].holder)?;
        } else {
            children.InsertAtBottom(&group)?;
        }
        if let Some(last) = incoming.backdrop_end() {
            for spec in &incoming.tree.layers[..=last] {
                let v = &incoming.layers[&spec.key].holder;
                incoming.root.Children()?.Remove(v)?;
                group.Children()?.InsertAtTop(v)?;
            }
        }
        Ok(group)
    }

    pub(crate) fn blend_backdrop(&self, group: &ContainerVisual, offset: (f32, f32), height: f32, progress: f32) {
        self.page_backdrop(offset, height, true);
        let _ = group.SetOpacity(progress);
    }

    pub(crate) fn restore_backdrop(&self, incoming: &Self, group: &ContainerVisual) {
        if let Ok(c) = self.root.Children() { let _ = c.Remove(group); }
        if let Ok(c) = group.Children() { let _ = c.RemoveAll(); }
        if let Some(last) = incoming.backdrop_end()
            && let Ok(c) = incoming.root.Children() {
            for spec in incoming.tree.layers[..=last].iter().rev() {
                let _ = c.InsertAtBottom(&incoming.layers[&spec.key].holder);
            }
        }
        incoming.page_backdrop((0., 0.), incoming.height_px / incoming.scale, true);
    }

    pub(crate) fn page_backdrop(&self, (x, y): (f32, f32), height: f32, visible: bool) {
        let Some(last) = self.backdrop_end() else { return };
        for spec in &self.tree.layers[..=last] {
            let Some(live) = self.layers.get(&spec.key) else { continue };
            let _ = live.holder.SetIsVisible(visible);
            if visible {
                let _ = live.holder.SetOffset(Vector3 {
                    x: (spec.rect.x * self.scale).round() - x,
                    y: (spec.rect.y * self.scale).round() - y, z: 0.,
                });
                // Chỉ kéo nền đặc. Bìa và lớp phủ có thể tình cờ cao đúng bằng bảng.
                if (spec.rect.h * self.scale - self.height_px).abs() < 2.
                    && (matches!(live.body, LayerBody::Stretch(_)) || spec.key == self.root_key || spec.motion == Motion::PageShell)
                {
                    let y = height / spec.rect.h.max(1.);
                    let _ = live.holder.SetScale(Vector3 { x: 1., y, z: 1. });
                }
            }
        }
    }

    fn backdrop_end(&self) -> Option<usize> {
        // Artwork can extend the fixed background above the shell, up to the page body.
        self.tree.layers.iter().take_while(|l| l.motion != Motion::PageBack)
            .enumerate().filter_map(|(i, l)| matches!(l.motion, Motion::PageShell | Motion::PageBackdrop).then_some(i)).last()
    }

    /// Windows giữ mặt vẽ một lúc sau khi ẩn. Không để vòng lặp chạy trong thời gian đó.
    pub(crate) fn cover_visible(&mut self, comp: &Compositor, visible: bool) {
        for spec in &self.tree.layers {
            if let Motion::Cover { playing } = spec.motion
                && let Some(live) = self.layers.get_mut(&spec.key)
                && let LayerBody::Surface { current: Some(s), .. } = &mut live.body
            {
                let _ = s.drift(comp, visible.then_some(playing));
            }
        }
        if !visible {
            for live in self.layers.values_mut() {
                let _ = live.sync_wiggle(comp, None, true);
            }
        }
    }

    pub(crate) fn pixel_bytes(&self) -> usize {
        self.layers.values().chain(self.exiting.iter().map(|e| &e.layer)).map(|layer| {
            let LayerBody::Surface { current, fading, .. } = &layer.body else { return 0 };
            current.iter().chain(fading.iter().flat_map(|f| &f.surfaces))
                .map(|s| s.phys_w as usize * s.phys_h as usize * 4).sum::<usize>()
        }).sum()
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new<A>(
        comp: &Compositor,
        painter: &WarpPainter,
        ink: &Ink,
        root_key: Key,
        node: &Node<A>,
        laid: &Laid,
        scale: f32,
        scrolls: &HashMap<Key, f32>,
    ) -> windows::core::Result<Self> {
        let root = comp.CreateContainerVisual()?;
        let w_px = (laid.rect.w * scale).ceil().max(1.0);
        let h_px = (laid.rect.h * scale).ceil().max(1.0);
        root.SetSize(Vector2 { x: w_px, y: h_px })?;

        let mut set = Self {
            root,
            root_key,
            width_px: w_px,
            height_px: h_px,
            tree: LayerTree::default(),
            pointer_x: None,
            layers: HashMap::new(),
            exiting: Vec::new(),
            scale,
        };
        set.sync(comp, painter, ink, node, laid, scale, scrolls, true, true)?;
        Ok(set)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn sync<A>(
        &mut self,
        comp: &Compositor,
        painter: &WarpPainter,
        ink: &Ink,
        node: &Node<A>,
        laid: &Laid,
        scale: f32,
        scrolls: &HashMap<Key, f32>,
        reduced_motion: bool,
        initial: bool,
    ) -> windows::core::Result<bool> {
        let now = Instant::now();
        #[cfg(feature = "measure")]
        let _span = crate::measure::span("sync");
        let scale_changed = (self.scale - scale).abs() > 1e-4;
        self.scale = scale;
        self.width_px = (laid.rect.w * scale).ceil().max(1.0);
        self.height_px = (laid.rect.h * scale).ceil().max(1.0);
        self.root.SetSize(Vector2 {
            x: self.width_px,
            y: self.height_px,
        })?;

        let new_tree = extract(self.root_key, node, laid);
        let tracking = node.follow.is_some() && node.pointer_x.is_some() && node.pointer_x != self.pointer_x;
        let direct = reduced_motion || tracking;

        // Khung cuộn vừa xuất hiện hoặc biến mất thì nó và các lớp trong nó đổi cha. Dựng lại ngay tại chỗ, không mờ.
        let mut moved = HashSet::new();
        for spec in &new_tree.layers {
            // Positions, spring targets, clips and zoom pivots are stored in pixels.
            // A repaint alone leaves them at the previous DPI even for unchanged logical bounds.
            let stays = |l: &LiveLayer| !scale_changed && l.parent_key == spec.parent && l.scroll_inner.is_some() == spec.scroll;
            if self.layers.get(&spec.key).is_some_and(|l| !stays(l))
                && let Some(live) = self.layers.remove(&spec.key)
            {
                let parent = self.parent_container(live.parent_key);
                live.close(&parent);
                moved.insert(spec.key);
            }
        }

        let mut ops = diff(&self.tree, &new_tree);
        ops.retain(|op| match op {
            LayerOp::Move { key, .. } | LayerOp::Repaint { key, .. } | LayerOp::Zoom { key, .. } => !moved.contains(key),
            LayerOp::FadeIn { .. } | LayerOp::FadeOut { .. } => true,
        });

        let mut node_refs = HashMap::new();
        let mut input_seq = 0usize;
        index_layer_nodes(node, laid, self.root_key, INK, true, &mut input_seq, &mut node_refs);

        let spec_map: HashMap<Key, &LayerSpec> = new_tree.layers.iter().map(|s| (s.key, s)).collect();
        let mut discarded_any = !moved.is_empty();

        // 1. Xử lý các lớp biến mất (`FadeOut`).
        for op in &ops {
            if let LayerOp::FadeOut { key, motion } = *op
                && let Some(mut live) = self.layers.remove(&key)
            {
                let parent_vis = self.parent_container(live.parent_key);
                // Mặt vẽ từ ngoài (MediaPlayer) tách ngay để không giữ brush sau khi bộ phát đóng.
                if reduced_motion
                    || matches!(motion, Motion::Jump | Motion::Lyric(_))
                    || initial
                    || matches!(live.body, LayerBody::External(_))
                {
                    live.close(&parent_vis);
                    discarded_any = true;
                } else {
                    let vis: Visual = live.holder.cast()?;
                    let dur = match motion {
                        Motion::PageForward | Motion::PageBack => {
                            let dx = if motion == Motion::PageForward {
                                -34.0 * scale
                            } else {
                                34.0 * scale
                            };
                            let (cur, _) = live.pos_track.current(now);
                            start_scalar_fade(comp, &vis, h!("Offset.X"), Some(cur.x), cur.x + dx, 200, 0);
                            200
                        }
                        _ => 150,
                    };
                    start_scalar_fade(comp, &vis, h!("Opacity"), None, 0.0, dur, 0);
                    live.opacity_until = Some(now + Duration::from_millis(dur + 20));
                    self.exiting.push(ExitingLayer {
                        parent_key: live.parent_key,
                        layer: live,
                        expires_at: now + Duration::from_millis(dur + 20),
                    });
                }
            }
        }

        // 2. Tạo mới các lớp (`FadeIn`) theo đúng thứ tự duyệt cây (để cha cuộn có trước con).
        // Lớp mới nằm ngay trên lớp đứng trước nó trong cây, không phải trên cùng: nền chọn hiện ra muộn không được che icon.
        let mut before: HashMap<Option<Key>, Visual> = HashMap::new();
        for spec in &new_tree.layers {
            if let Some(live) = self.layers.get(&spec.key) {
                before.insert(spec.parent, live.holder.cast()?);
                continue;
            }
            let Some(nref) = node_refs.get(&spec.key) else {
                continue;
            };
            let parent_vis = self.parent_container(spec.parent);
            let own = match spec.parent.and_then(|p| self.layers.get(&p)).and_then(|l| l.own.as_ref()) {
                Some(own) => Some(own.cast()?),
                None => None,
            };
            let live = self.create_layer(
                comp,
                painter,
                ink,
                spec,
                nref,
                scale,
                reduced_motion || initial || moved.contains(&spec.key),
                near(&spec_map, spec, scrolls),
                now,
                &parent_vis,
                before.get(&spec.parent).or(own.as_ref()),
            )?;
            before.insert(spec.parent, live.holder.cast()?);
            self.layers.insert(spec.key, live);
        }

        // 3. Di chuyển (`Move`) và vẽ lại (`Repaint`) cho các lớp còn sống.
        // Lưu ý: `Repaint` không bao giờ chạm vào `pos_track` hay `Offset` của `holder`, nên không mất đà.
        for op in &ops {
            match *op {
                LayerOp::Move {
                    key,
                    from,
                    to,
                    motion,
                } => {
                    if let Some(live) = self.layers.get_mut(&key) {
                        if tracking && !reduced_motion && motion == Motion::Slide && from.y == to.y {
                            // A horizontal sweep must not interrupt a launch bounce on Offset.Y.
                            let x = (to.x * scale).round();
                            live.pos_track.snap_x(x);
                            jump_to(comp, &live.holder, h!("Offset.X"), x)?;
                        } else {
                            Self::apply_move(comp, live, from, to, motion, scale, direct, now)?;
                        }
                    }
                }
                LayerOp::Repaint { key, motion } => {
                    if let (Some(spec), Some(nref)) = (spec_map.get(&key), node_refs.get(&key))
                        && let Some(live) = self.layers.get_mut(&key)
                    {
                        if !near(&spec_map, spec, scrolls) && matches!(live.body, LayerBody::Surface { .. }) {
                            discarded_any |= live.forget();
                            continue;
                        }
                        live.unpainted = false;
                        let dropped = Self::apply_repaint(
                            comp,
                            painter,
                            ink,
                            live,
                            spec,
                            nref,
                            motion,
                            scale,
                            reduced_motion,
                            now,
                        )?;
                        discarded_any |= dropped;
                    }
                }
                LayerOp::Zoom { key, to } => {
                    if let (Some(live), Some(nref)) = (self.layers.get_mut(&key), node_refs.get(&key)) {
                        live.zoom = to;
                        // Hết phóng to thì vẫn co về quanh đúng hàng cũ.
                        live.zoom_y = nref.node.zoom.map(|z| z.y * scale).or(live.zoom_y);
                        live.scale_to(comp, Spring::Slide, direct, now);
                    }
                }
                LayerOp::FadeIn { .. } | LayerOp::FadeOut { .. } => {}
            }
        }

        // 4. Cập nhật opacity và vị trí cuộn cho các lớp hiện tại.
        for spec in &new_tree.layers {
            if let Some(live) = self.layers.get_mut(&spec.key) {
                if let Motion::Interlude { delay, duration } = spec.motion {
                    live.opacity = spec.opacity;
                    jump_to(comp, &live.holder, h!("Opacity"), spec.opacity)?;
                    if !reduced_motion && duration > 0 {
                        start_scalar_fade(comp, &live.holder.cast()?, h!("Opacity"), Some(spec.opacity),
                            1., duration.into(), delay.into());
                    }
                } else if (live.opacity - spec.opacity).abs() > 1e-3 {
                    live.opacity = spec.opacity;
                    if reduced_motion || spec.motion == Motion::Jump || initial {
                        let _ = jump_to(comp, &live.holder, h!("Opacity"), spec.opacity);
                        live.opacity_until = None;
                    } else {
                        let vis: Visual = live.holder.cast()?;
                        start_scalar_fade(comp, &vis, h!("Opacity"), None, spec.opacity, 150, 0);
                        live.opacity_until = Some(now + Duration::from_millis(160));
                    }
                }
                // A scroll area that draws nothing itself is never painted again, but the holder's size is what clips it.
                let size = ((spec.rect.w * scale).ceil().max(1.0), (spec.rect.h * scale).ceil().max(1.0));
                if spec.scroll && live.size_px != size {
                    live.size_px = size;
                    live.holder.SetSize(Vector2 { x: size.0, y: size.1 })?;
                }
                let py = -(scrolls.get(&spec.key).copied().unwrap_or(0.0) * scale).round();
                if spec.scroll && let Some(n) = node_refs.get(&spec.key) {
                    let max = crate::hit::scroll_limit(n.node, n.laid);
                    if max > 0. && spec.rect.h > 22. {
                        let h = crate::hit::grip_height(spec.rect.h, max);
                        if live.grip.is_none() {
                            let grip = comp.CreateSpriteVisual()?;
                            let brush = comp.CreateColorBrushWithColor(to_ui_color(pilune_core::color::WHITE))?;
                            grip.SetBrush(&brush)?;
                            grip.SetOpacity(0.15)?;
                            live.holder.Children()?.InsertAtTop(&grip)?;
                            live.grip = Some((grip, 0., 0.));
                        }
                        if let Some((grip, x, ratio)) = &mut live.grip {
                            *x = (spec.rect.w - 6.) * scale;
                            *ratio = (spec.rect.h - h) / max;
                            let size = Vector2 { x: 3. * scale, y: h * scale };
                            if grip.Size()? != size {
                                grip.SetSize(size)?;
                                let geom = comp.CreateRoundedRectangleGeometry()?;
                                geom.SetSize(size)?;
                                geom.SetCornerRadius(Vector2 { x: size.x / 2., y: size.x / 2. })?;
                                grip.SetClip(&comp.CreateGeometricClipWithGeometry(&geom)?)?;
                            }
                        }
                    } else if let Some((grip, ..)) = live.grip.take() {
                        live.holder.Children()?.Remove(&grip)?;
                        grip.Close()?;
                    }
                }
                live.scroll_to(py);
            }
            if let (Some(live), Some(nref)) = (self.layers.get_mut(&spec.key), node_refs.get(&spec.key)) {
                let _ = live.sync_wiggle(comp, nref.node.wiggle, reduced_motion);
            }
        }

        drop(spec_map);
        self.pointer_x = node.pointer_x;
        self.tree = new_tree;
        discarded_any |= self.paint_near(comp, painter, ink, &node_refs, scrolls)?;
        for spec in &self.tree.layers {
            if let Motion::Progress(left) = spec.motion
                && let Some(live) = self.layers.get_mut(&spec.key)
                && let LayerBody::Value(vv) = &mut live.body
                && let ValueVisualKind::Bar { fill_geom, full_w, ends_at, .. } = &mut vv.kind
                && let Some(n) = node_refs.get(&spec.key)
                && let Kind::Shape(Shape::Bar { value, .. }) = &n.node.kind
            {
                // Thanh tua vẫn chạy ở đoạn không lời, không cần đánh thức luồng UI.
                let end = now + Duration::from_millis(u64::from(left));
                if left > 0 && ends_at.is_some_and(|t| t.max(end).duration_since(t.min(end)) < Duration::from_millis(45)) {
                    continue;
                }
                if left == 0 && ends_at.is_none() && (vv.val_track.target - *value).abs() < 0.00001 {
                    continue;
                }
                *ends_at = (left > 0).then_some(end);
                let x = *full_w * value.clamp(0., 1.);
                vv.val_track.snap(*value);
                if left == 0 {
                    jump_to(comp, &*fill_geom, h!("Size.X"), x)?;
                } else {
                    let anim = comp.CreateScalarKeyFrameAnimation()?;
                    anim.SetDuration(ticks_ms(u64::from(left)))?;
                    anim.InsertKeyFrame(0., x)?;
                    anim.InsertKeyFrameWithEasingFunction(1., *full_w, &comp.CreateLinearEasingFunction()?)?;
                    fill_geom.StartAnimation(h!("Size.X"), &anim)?;
                }
            }
            // Khi tắt hiệu ứng, câu cũ chuyển sang Jump nhưng vẫn cần gỡ lớp tô chữ.
            if let Some(live) = self.layers.get_mut(&spec.key)
                && let LayerBody::Surface { current: Some(surface), .. } = &mut live.body
                && let Some(n) = node_refs.get(&spec.key)
            {
                if surface.sweep.is_some() || n.node.sweep.is_some() {
                    surface.sync_sweep(comp, &live.holder, n.node, spec.rect.w - n.node.pad[0] - n.node.pad[2], scale, now)?;
                }
                if let Motion::Cover { playing } = spec.motion {
                    // Nếu Windows từ chối hoạt ảnh, vẫn hiện bìa đứng yên.
                    let _ = surface.drift(comp, Some(playing));
                } else if surface.drifting.is_some() {
                    let _ = surface.drift(comp, None);
                }
            }
        }
        Ok(discarded_any)
    }

    /// Vừa cuộn: vẽ những lớp sắp thấy, bỏ hình của những lớp đã ở xa.
    pub(crate) fn scrolled<A>(
        &mut self,
        comp: &Compositor,
        painter: &WarpPainter,
        ink: &Ink,
        node: &Node<A>,
        laid: &Laid,
        scrolls: &HashMap<Key, f32>,
    ) -> windows::core::Result<bool> {
        if !self.tree.layers.iter().any(|s| s.parent.is_some()) {
            return Ok(false);
        }
        let mut refs = HashMap::new();
        index_layer_nodes(node, laid, self.root_key, INK, true, &mut 0, &mut refs);
        self.paint_near(comp, painter, ink, &refs, scrolls)
    }

    fn paint_near<A>(
        &mut self,
        comp: &Compositor,
        painter: &WarpPainter,
        ink: &Ink,
        refs: &HashMap<Key, NodeRef<'_, A>>,
        scrolls: &HashMap<Key, f32>,
    ) -> windows::core::Result<bool> {
        let specs: HashMap<Key, &LayerSpec> = self.tree.layers.iter().map(|s| (s.key, s)).collect();
        let mut dropped = false;
        for spec in self.tree.layers.iter().filter(|s| s.parent.is_some()) {
            let (Some(live), Some(nref)) = (self.layers.get_mut(&spec.key), refs.get(&spec.key)) else { continue };
            if !near(&specs, spec, scrolls) {
                dropped |= live.forget();
            } else if live.unpainted {
                live.unpainted = false;
                if let LayerBody::Surface { current, roll_meta, .. } = &mut live.body
                    && node_draws_in_layer(nref.node, true)
                {
                    // Có thể đã đổi cỡ trong lúc còn ở xa.
                    let size = |v: f32| (v * self.scale).ceil().max(1.0);
                    live.size_px = (size(spec.rect.w), size(spec.rect.h));
                    live.holder.SetSize(Vector2 { x: live.size_px.0, y: live.size_px.1 })?;
                    let owned = Self::paint_node_surface(comp, painter, ink, nref, self.scale)?;
                    let host = live.own.as_ref().unwrap_or(&live.holder);
                    host.Children()?.InsertAtBottom(&owned.visual)?;
                    *current = Some(owned);
                    if let Kind::Text(s, st) = &nref.node.kind
                        && spec.motion == Motion::Roll
                    {
                        *roll_meta = Some((s.clone(), *st, nref.color));
                    }
                }
            }
        }
        Ok(dropped)
    }

    #[cfg(test)]
    pub(crate) fn holder_size(&self, key: Key) -> Option<(f32, f32)> {
        let size = self.layers.get(&key)?.holder.Size().ok()?;
        Some((size.x, size.y))
    }

    pub(crate) fn light_grip(&self, key: Key, lit: bool) {
        if let Some((grip, ..)) = self.layers.get(&key).and_then(|l| l.grip.as_ref()) {
            let _ = grip.SetOpacity(if lit { 0.48 } else { 0.15 });
        }
    }

    pub(crate) fn set_scroll(&mut self, key: Key, scroll_y: f32) {
        if let Some(live) = self.layers.get_mut(&key) {
            live.scroll_to(-(scroll_y * self.scale).round());
        }
    }

    /// Chiều cao khung nhìn của một nút cuộn.
    pub(crate) fn view_height(&self, key: Key) -> Option<f32> {
        self.tree.layers.iter().find(|s| s.key == key).map(|s| s.rect.h)
    }

    /// Như [`Self::set_scroll`] nhưng trượt tới nơi.
    pub(crate) fn glide_scroll(&mut self, comp: &Compositor, key: Key, scroll_y: f32) {
        let y = -(scroll_y * self.scale).round();
        if let Some(live) = self.layers.get_mut(&key)
            && let Some(inner) = &live.scroll_inner
            && let Ok(anim) = Spring::Slide.vector3(comp, Vector3 { x: 0.0, y, z: 0.0 }, None)
            && inner.StartAnimation(h!("Offset"), &anim).is_ok()
        {
            live.move_grip(y);
            live.scroll_px = y;
            live.glided = true;
        }
    }

    pub(crate) fn hover_lyric(&self, comp: &Compositor, key: Key, on: bool) {
        if let Some(live) = self.layers.get(&key)
            && self.tree.layers.iter().any(|s| s.key == key && matches!(s.motion, Motion::Lyric(_)))
        {
            let _ = jump_to(comp, &live.holder, h!("Opacity"), if on { 1. } else { live.opacity });
        }
    }

    pub(crate) fn set_layer_hidden(&self, key: Key, hidden: bool) {
        if let Some(live) = self.layers.get(&key) {
            let _ = live.holder.SetOpacity(if hidden { 0.0 } else { live.opacity });
        }
    }

    /// Khoá của các lớp nằm thẳng trong nút cuộn `parent` (hoặc ngoài cùng), từ dưới lên trên. `None` là hình của
    /// chính nút cuộn.
    #[cfg(test)]
    pub(crate) fn order(&self, parent: Option<Key>) -> Vec<Option<Key>> {
        let key = |v: Visual| {
            let same = |l: &LiveLayer| l.holder.cast::<Visual>().is_ok_and(|h| h == v);
            self.layers.iter().find(|(_, l)| same(l)).map(|(k, _)| *k)
        };
        self.parent_container(parent).Children().unwrap().into_iter().map(key).collect()
    }

    /// Chiều cao mặt vẽ riêng của một lớp, pixel thật.
    #[cfg(test)]
    pub(crate) fn surface_height(&self, key: Key) -> Option<i32> {
        match &self.layers.get(&key)?.body {
            LayerBody::Surface { current, .. } => current.as_ref().map(|s| s.phys_h),
            _ => None,
        }
    }

    #[cfg(test)]
    pub(crate) fn painted(&self) -> usize {
        self.layers.values().filter(|l| matches!(l.body, LayerBody::Surface { current: Some(_), .. })).count()
    }

    pub(crate) fn has_layer(&self, key: Key) -> bool {
        self.layers.contains_key(&key)
    }

    /// Sample the same springs and pixel-rounded scroll offset used by Composition.
    pub(crate) fn scrolled_rect(&self, key: Key, frame: RectF, now: Instant) -> Option<RectF> {
        let card = self.layers.get(&key)?;
        let view = self.layers.get(&card.parent_key?)?;
        let (origin, _) = view.pos_track.current(now);
        let (at, _) = card.pos_track.current(now);
        Some(RectF {
            x: frame.x + (origin.x + at.x) / self.scale,
            y: frame.y + (origin.y + view.scroll_px + at.y) / self.scale,
            w: card.size_px.0 / self.scale,
            h: card.size_px.1 / self.scale,
        })
    }

    // Existing layers retain their stacking order even when the layout order changes.
    pub(crate) fn above(&self, key: Key, other: Key) -> bool {
        let a = &self.layers[&key];
        let b = &self.layers[&other];
        let Ok(children) = self.parent_container(a.parent_key).Children() else { return false };
        for child in children {
            if a.holder.cast::<Visual>().is_ok_and(|v| v == child) { return false; }
            if b.holder.cast::<Visual>().is_ok_and(|v| v == child) { return true; }
        }
        false
    }

    #[cfg(test)]
    pub(crate) fn layer_bounds(&self, key: Key) -> (Vector2, (f32, f32)) {
        let layer = &self.layers[&key];
        (layer.pos_track.target, layer.size_px)
    }

    #[cfg(test)]
    pub(crate) fn layer_velocity(&self, key: Key, now: Instant) -> Option<Vector2> {
        self.layers.get(&key).map(|l| l.pos_track.current(now).1)
    }

    /// Cỡ đích của lớp và mặt vẽ nó đang dùng.
    #[cfg(test)]
    pub(crate) fn layer_zoom(&self, key: Key) -> Option<(f32, isize)> {
        let l = self.layers.get(&key)?;
        let paper = match &l.body {
            LayerBody::Surface { current: Some(s), .. } => windows::core::Interface::as_raw(&s.surface) as isize,
            _ => 0,
        };
        Some((l.press_track.target, paper))
    }

    #[cfg(test)]
    pub(crate) fn layer_settled(&self, key: Key, now: Instant) -> Option<bool> {
        self.layers.get(&key).map(|l| l.is_settled(now))
    }

    pub(crate) fn set_press(&mut self, comp: &Compositor, key: Key, scale_target: f32, reduced_motion: bool) {
        if let Some(live) = self.layers.get_mut(&key) {
            live.press = scale_target;
            live.scale_to(comp, Spring::Press, reduced_motion, Instant::now());
        }
    }

    /// Hích lớp này một cái, không vẽ lại gì. Trả `false` khi không có lớp đó.
    pub(crate) fn kick(&mut self, comp: &Compositor, key: Key, how: Kick, now: Instant) -> bool {
        let scale = self.scale;
        let Some(live) = self.layers.get_mut(&key) else { return false };
        match how {
            Kick::Swell => {
                let v = live.press_track.kick(Spring::Slide, 6.5, now);
                let to = live.press_track.target;
                let y = live.zoom_y.unwrap_or(live.size_px.1 * 0.5);
                let _ = live.holder.SetCenterPoint(Vector3 { x: live.size_px.0 * 0.5, y, z: 0.0 });
                if let Ok(anim) = Spring::Slide.vector3(comp, Vector3 { x: to, y: to, z: 1.0 }, Some(Vector3 { x: v, y: v, z: 0.0 })) {
                    let _ = live.holder.StartAnimation(h!("Scale"), &anim);
                }
            }
            Kick::Hop { down } => {
                let speed = 260.0 * scale * if down { 1.0 } else { -1.0 };
                let v = live.pos_track.kick_y(Spring::Open, speed, now);
                if let Ok(anim) = Spring::Open.scalar(comp, live.pos_track.target.y, Some(v)) {
                    let _ = live.holder.StartAnimation(h!("Offset.Y"), &anim);
                }
            }
        }
        true
    }

    /// Dọn các lớp/mặt vẽ đã mờ xong; trả `true` nếu có mặt vẽ bị bỏ.
    pub(crate) fn cleanup(&mut self, painter: &WarpPainter, now: Instant) -> bool {
        let mut discarded = false;

        let mut keep_exit = Vec::new();
        for item in std::mem::take(&mut self.exiting) {
            if now >= item.expires_at {
                let parent = self.parent_container(item.parent_key);
                item.layer.close(&parent);
                discarded = true;
            } else {
                keep_exit.push(item);
            }
        }
        self.exiting = keep_exit;

        let scale = self.scale;
        for live in self.layers.values_mut() {
            if live.opacity_until.is_some_and(|t| now >= t) {
                live.opacity_until = None;
            }
            let host = live.own.as_ref().unwrap_or(&live.holder);
            if let LayerBody::Surface {
                current,
                fading,
                roll_finish_text,
                ..
            } = &mut live.body
            {
                let mut keep = Vec::new();
                for f in fading.drain(..) {
                    if now >= f.expires_at {
                        f.close(host);
                        discarded = true;
                    } else {
                        keep.push(f);
                    }
                }
                *fading = keep;

                // Khi mọi chữ số đã trượt xong, vẽ lại toàn chuỗi vào đúng `current` tại chỗ (không cấp phát thêm surface).
                if fading.is_empty()
                    && let Some((txt, st, col, align, rect)) = roll_finish_text.take()
                    && let Some(cur) = current.as_ref()
                {
                    let _ = painter.repaint_surface(&cur.surface, LAYER_PAD_PX, scale, &|rt| {
                        draw_text_in(
                            rt,
                            &txt,
                            st,
                            RectF {
                                x: 0.0,
                                y: 0.0,
                                w: rect.w,
                                h: rect.h,
                            },
                            crate::node::Align::Start,
                            align,
                            col,
                        );
                    });
                }
            }
        }
        discarded
    }

    pub(crate) fn is_settled(&self, now: Instant) -> bool {
        self.exiting.is_empty() && self.layers.values().all(|l| l.is_settled(now))
    }

    pub(crate) fn next_deadline(&self, now: Instant) -> Option<Instant> {
        let mut best: Option<Instant> = None;
        for ex in &self.exiting {
            if ex.expires_at > now {
                best = Some(best.map_or(ex.expires_at, |b| b.min(ex.expires_at)));
            }
        }
        for l in self.layers.values() {
            if let Some(d) = l.next_deadline(now) {
                best = Some(best.map_or(d, |b| b.min(d)));
            }
        }
        best
    }

    pub(crate) fn close(mut self, parent: &ContainerVisual) {
        let _ = self.root.StopAnimation(h!("Offset"));
        let _ = self.root.StopAnimation(h!("Scale"));
        let _ = self.root.StopAnimation(h!("Scale.X"));
        let _ = self.root.StopAnimation(h!("Scale.Y"));
        let _ = self.root.StopAnimation(h!("Opacity"));
        for ex in self.exiting.drain(..) {
            ex.layer.close(&self.root);
        }
        for (_, l) in self.layers.drain() {
            l.close(&self.root);
        }
        if let Ok(kids) = parent.Children() {
            let _ = kids.Remove(&self.root);
        }
        let _ = self.root.Close();
    }

    /// Khung chứa lớp `key` và chỗ của lớp trong khung đó. Thứ đặt vào đây trượt và bị cắt cùng với lớp.
    pub(crate) fn place_of(&self, key: Key) -> Option<(ContainerVisual, RectF)> {
        let spec = self.tree.layers.iter().find(|s| s.key == key)?;
        Some((self.parent_container(spec.parent), spec.rect))
    }

    fn parent_container(&self, parent_key: Option<Key>) -> ContainerVisual {
        parent_key
            .and_then(|k| self.layers.get(&k))
            .and_then(|l| l.scroll_inner.clone())
            .unwrap_or_else(|| self.root.clone())
    }

    #[allow(clippy::too_many_arguments)]
    fn create_layer<A>(
        &self,
        comp: &Compositor,
        painter: &WarpPainter,
        ink: &Ink,
        spec: &LayerSpec,
        nref: &NodeRef<'_, A>,
        scale: f32,
        instant: bool,
        paint: bool,
        now: Instant,
        parent: &ContainerVisual,
        below: Option<&Visual>,
    ) -> windows::core::Result<LiveLayer> {
        let holder = comp.CreateContainerVisual()?;
        let px = (spec.rect.x * scale).round();
        let py = (spec.rect.y * scale).round();
        let pw = (spec.rect.w * scale).ceil().max(1.0);
        let ph = (spec.rect.h * scale).ceil().max(1.0);
        holder.SetSize(Vector2 { x: pw, y: ph })?;

        let pure_stretch = is_pure_stretch(nref.node);
        let pos_vec = if pure_stretch {
            Vector2::zero()
        } else {
            Vector2 { x: px, y: py }
        };
        holder.SetOffset(Vector3 {
            x: pos_vec.x,
            y: pos_vec.y,
            z: 0.0,
        })?;

        let mut pos_track = TrackedSpring2::settled(pos_vec);
        let mut opacity_until = None;

        if instant || spec.motion == Motion::Jump {
            holder.SetOpacity(spec.opacity)?;
        } else {
            holder.SetOpacity(0.0)?;
            let vis: Visual = holder.cast()?;
            match spec.motion {
                Motion::PageForward | Motion::PageBack => {
                    let dx = if spec.motion == Motion::PageForward {
                        34.0 * scale
                    } else {
                        -34.0 * scale
                    };
                    holder.SetOffset(Vector3 {
                        x: pos_vec.x + dx,
                        y: pos_vec.y,
                        z: 0.0,
                    })?;
                    pos_track.snap(Vector2 {
                        x: pos_vec.x + dx,
                        y: pos_vec.y,
                    });
                    pos_track.retarget(Spring::Slide, pos_vec, now);
                    let anim_x = Spring::Slide.scalar(comp, pos_vec.x, None)?;
                    holder.StartAnimation(h!("Offset.X"), &anim_x)?;
                    start_scalar_fade(comp, &vis, h!("Opacity"), Some(0.0), spec.opacity, 220, 30);
                    opacity_until = Some(now + Duration::from_millis(260));
                }
                _ => {
                    let dur = match &nref.node.kind {
                        Kind::Surface(s) if s.fade_ms > 0 => u64::from(s.fade_ms),
                        _ => 150,
                    };
                    start_scalar_fade(comp, &vis, h!("Opacity"), Some(0.0), spec.opacity, dur, 0);
                    opacity_until = Some(now + Duration::from_millis(dur + 10));
                }
            }
        }

        let (scroll_inner, own, scroll_clip) = if spec.scroll {
            let clip = comp.CreateInsetClip()?;
            holder.SetClip(&clip)?;
            let inner = comp.CreateContainerVisual()?;
            inner.SetSize(Vector2 { x: pw, y: ph })?;
            holder.Children()?.InsertAtTop(&inner)?;
            let own = comp.CreateContainerVisual()?;
            own.SetSize(Vector2 { x: pw, y: ph })?;
            inner.Children()?.InsertAtTop(&own)?;
            (Some(inner), Some(own), Some(clip))
        } else {
            (None, None, None)
        };

        let host = own.as_ref().unwrap_or(&holder);
        let body = if pure_stretch {
            let Fill::Color(color) = nref.node.fill.as_ref().unwrap() else {
                unreachable!()
            };
            let body = Self::create_stretch_visual(comp, host, spec.rect, *color, nref.node.radius, scale)?;
            if spec.motion == Motion::Jump {
                // Không trượt đi đâu nên khung chỉ cần vừa hình: `dwm` chỉ phải ghép lại đúng vùng nhỏ này.
                body.shape_visual.SetSize(Vector2 { x: body.r.target + 1.0, y: body.b.target + 1.0 })?;
            }
            LayerBody::Stretch(body)
        } else if matches!(spec.motion, Motion::Value | Motion::Progress(_))
            && let Kind::Shape(sh) = &nref.node.kind
            && let Some(vv) = Self::create_value_visual(comp, host, sh, (pw, ph), scale)?
        {
            LayerBody::Value(vv)
        } else if let Kind::Surface(surf) = &nref.node.kind {
            let ev = crate::surface::ExternalVisual::create(
                comp,
                painter,
                host,
                surf,
                (pw, ph),
                nref.node.radius,
                scale,
            )?;
            LayerBody::External(ev)
        } else if !paint || !node_draws_in_layer(nref.node, true) {
            LayerBody::Surface {
                current: None,
                fading: Vec::new(),
                roll_meta: None,
                roll_finish_text: None,
            }
        } else {
            let owned = Self::paint_node_surface(comp, painter, ink, nref, scale)?;
            host.Children()?.InsertAtTop(&owned.visual)?;
            let roll_meta = if spec.motion == Motion::Roll {
                if let Kind::Text(s, st) = &nref.node.kind {
                    Some((s.clone(), *st, nref.color))
                } else {
                    None
                }
            } else {
                None
            };
            LayerBody::Surface {
                current: Some(owned),
                fading: Vec::new(),
                roll_meta,
                roll_finish_text: None,
            }
        };

        match below {
            Some(v) => parent.Children()?.InsertAbove(&holder, v)?,
            None => parent.Children()?.InsertAtBottom(&holder)?,
        }
        let zoom_x = matches!(spec.motion, Motion::Lyric(_)).then_some(nref.node.pad[0] * scale);
        if spec.zoom != 1.0 {
            holder.SetCenterPoint(Vector3 { x: zoom_x.unwrap_or(pw * 0.5), y: nref.node.zoom.map_or(0.0, |z| z.y * scale), z: 0.0 })?;
            holder.SetScale(Vector3 { x: spec.zoom, y: spec.zoom, z: 1.0 })?;
        }
        Ok(LiveLayer {
            parent_key: spec.parent,
            holder,
            scroll_inner,
            own,
            scroll_clip,
            scroll_px: 0.0,
            glided: false,
            grip: None,
            unpainted: !paint,
            pos_track,
            press_track: TrackedSpring::settled(spec.zoom),
            zoom: spec.zoom,
            press: 1.0,
            zoom_y: nref.node.zoom.map(|z| z.y * scale),
            zoom_x,
            opacity: spec.opacity,
            opacity_until,
            size_px: (pw, ph),
            wiggle_seed: None,
            body,
        })
    }

    fn create_stretch_visual(
        comp: &Compositor,
        host: &ContainerVisual,
        rect: RectF,
        color: Color,
        radius: f32,
        scale: f32,
    ) -> windows::core::Result<StretchVisual> {
        let l0 = (rect.x * scale).round();
        let t0 = (rect.y * scale).round();
        let r0 = ((rect.x + rect.w) * scale).round().max(l0 + 1.0);
        let b0 = ((rect.y + rect.h) * scale).round().max(t0 + 1.0);

        let props = comp.CreatePropertySet()?;
        props.InsertScalar(h!("L"), l0)?;
        props.InsertScalar(h!("T"), t0)?;
        props.InsertScalar(h!("R"), r0)?;
        props.InsertScalar(h!("B"), b0)?;

        let geom = comp.CreateRoundedRectangleGeometry()?;
        let rad_px = (radius * scale).max(0.0);
        geom.SetCornerRadius(Vector2 {
            x: rad_px,
            y: rad_px,
        })?;
        geom.SetOffset(Vector2 { x: l0, y: t0 })?;
        geom.SetSize(Vector2 {
            x: (r0 - l0).max(1.0),
            y: (b0 - t0).max(1.0),
        })?;

        let expr_off = comp.CreateExpressionAnimationWithExpression(h!("Vector2(p.L, p.T)"))?;
        expr_off.SetReferenceParameter(h!("p"), &props)?;
        geom.StartAnimation(h!("Offset"), &expr_off)?;

        let expr_size = comp.CreateExpressionAnimationWithExpression(h!(
            "Vector2(Max(1.0, p.R - p.L), Max(1.0, p.B - p.T))"
        ))?;
        expr_size.SetReferenceParameter(h!("p"), &props)?;
        geom.StartAnimation(h!("Size"), &expr_size)?;

        let sprite = comp.CreateSpriteShapeWithGeometry(&geom)?;
        let brush = comp.CreateColorBrushWithColor(to_ui_color(color))?;
        sprite.SetFillBrush(&brush)?;

        let shape_visual = comp.CreateShapeVisual()?;
        shape_visual.SetSize(Vector2 {
            x: 4096.0,
            y: 4096.0,
        })?;
        shape_visual.SetBorderMode(CompositionBorderMode::Soft)?;
        shape_visual.Shapes()?.Append(&sprite)?;
        host.Children()?.InsertAtTop(&shape_visual)?;

        Ok(StretchVisual {
            shape_visual,
            geom,
            props,
            wave: None,
            l: TrackedSpring::settled(l0),
            t: TrackedSpring::settled(t0),
            r: TrackedSpring::settled(r0),
            b: TrackedSpring::settled(b0),
            color,
            radius,
        })
    }

    fn create_value_visual(
        comp: &Compositor,
        host: &ContainerVisual,
        shape: &Shape,
        size_px: (f32, f32),
        scale: f32,
    ) -> windows::core::Result<Option<ValueVisual>> {
        let (pw, ph) = size_px;
        let root = comp.CreateContainerVisual()?;
        root.SetSize(Vector2 { x: pw, y: ph })?;

        let (kind, init_val) = match shape {
            Shape::Ring {
                radius,
                width,
                value,
                color,
                track,
            } => {
                let sv = comp.CreateShapeVisual()?;
                sv.SetSize(Vector2 { x: pw, y: ph })?;
                sv.SetBorderMode(CompositionBorderMode::Soft)?;
                let cx = pw * 0.5;
                let cy = ph * 0.5;
                let rad = (*radius * scale).max(1.0);
                let thick = (*width * scale).max(1.0);

                let track_geom = if track.a > 0.0 {
                    let tg = comp.CreateEllipseGeometry()?;
                    tg.SetCenter(Vector2 { x: cx, y: cy })?;
                    tg.SetRadius(Vector2 { x: rad, y: rad })?;
                    let ts = comp.CreateSpriteShapeWithGeometry(&tg)?;
                    let tb = comp.CreateColorBrushWithColor(to_ui_color(*track))?;
                    ts.SetStrokeBrush(&tb)?;
                    ts.SetStrokeThickness(thick)?;
                    sv.Shapes()?.Append(&ts)?;
                    Some(tg)
                } else {
                    None
                };

                let vg = comp.CreateEllipseGeometry()?;
                vg.SetCenter(Vector2 { x: cx, y: cy })?;
                vg.SetRadius(Vector2 { x: rad, y: rad })?;
                let v = value.clamp(0.0, 1.0);
                vg.SetTrimStart(0.0)?;
                vg.SetTrimEnd(v)?;

                let vs = comp.CreateSpriteShapeWithGeometry(&vg)?;
                let vb = comp.CreateColorBrushWithColor(to_ui_color(*color))?;
                vs.SetStrokeBrush(&vb)?;
                vs.SetStrokeThickness(thick)?;
                vs.SetStrokeStartCap(CompositionStrokeCap::Round)?;
                vs.SetStrokeEndCap(CompositionStrokeCap::Round)?;
                // Ellipse mặc định bắt đầu ở góc 3 giờ; xoay -90 độ để bắt đầu từ đỉnh theo chiều kim đồng hồ.
                vs.SetCenterPoint(Vector2 { x: cx, y: cy })?;
                vs.SetRotationAngleInDegrees(-90.0)?;
                sv.Shapes()?.Append(&vs)?;

                root.Children()?.InsertAtTop(&sv)?;
                (
                    ValueVisualKind::Ring {
                        shape_visual: sv,
                        track_geom,
                        value_geom: vg,
                        radius: *radius,
                        width: *width,
                        color: *color,
                        track: *track,
                    },
                    v,
                )
            }
            Shape::Bar {
                value,
                color,
                track,
            } => {
                let rad = ph * 0.5;
                let v = value.clamp(0.0, 1.0);

                let (track_visual, track_geom) = if track.a > 0.0 {
                    let tg = comp.CreateRoundedRectangleGeometry()?;
                    tg.SetSize(Vector2 { x: pw, y: ph })?;
                    tg.SetCornerRadius(Vector2 { x: rad, y: rad })?;
                    let ts = comp.CreateSpriteShapeWithGeometry(&tg)?;
                    let tb = comp.CreateColorBrushWithColor(to_ui_color(*track))?;
                    ts.SetFillBrush(&tb)?;
                    let tv = comp.CreateShapeVisual()?;
                    tv.SetSize(Vector2 { x: pw, y: ph })?;
                    tv.SetBorderMode(CompositionBorderMode::Soft)?;
                    tv.Shapes()?.Append(&ts)?;
                    root.Children()?.InsertAtTop(&tv)?;
                    (Some(tv), Some(tg))
                } else {
                    (None, None)
                };

                let clip_geom = comp.CreateRoundedRectangleGeometry()?;
                clip_geom.SetSize(Vector2 { x: pw, y: ph })?;
                clip_geom.SetCornerRadius(Vector2 { x: rad, y: rad })?;
                let clip = comp.CreateGeometricClipWithGeometry(&clip_geom)?;

                let fill_geom = comp.CreateRoundedRectangleGeometry()?;
                fill_geom.SetSize(Vector2 {
                    x: (pw * v).max(0.0),
                    y: ph,
                })?;
                fill_geom.SetCornerRadius(Vector2 { x: rad, y: rad })?;
                let fs = comp.CreateSpriteShapeWithGeometry(&fill_geom)?;
                let fb = comp.CreateColorBrushWithColor(to_ui_color(*color))?;
                fs.SetFillBrush(&fb)?;

                let fill_visual = comp.CreateShapeVisual()?;
                fill_visual.SetSize(Vector2 { x: pw, y: ph })?;
                fill_visual.SetBorderMode(CompositionBorderMode::Soft)?;
                fill_visual.SetClip(&clip)?;
                fill_visual.Shapes()?.Append(&fs)?;
                root.Children()?.InsertAtTop(&fill_visual)?;

                (
                    ValueVisualKind::Bar {
                        track_visual,
                        track_geom,
                        fill_geom,
                        clip_geom,
                        clip,
                        fill_visual,
                        full_w: pw,
                        ends_at: None,
                        color: *color,
                        track: *track,
                    },
                    v,
                )
            }
            Shape::Edge {
                width,
                value,
                color,
            } => {
                let thick = (*width * scale).max(1.0);
                let hw = thick * 0.5;
                let iw = (pw - thick).max(1.0);
                let ih = (ph - thick).max(1.0);
                let rad = (ih * 0.5).min(iw * 0.5);
                let v = value.clamp(0.0, 1.0);

                let geom = comp.CreateRoundedRectangleGeometry()?;
                geom.SetOffset(Vector2 { x: hw, y: hw })?;
                geom.SetSize(Vector2 { x: iw, y: ih })?;
                geom.SetCornerRadius(Vector2 { x: rad, y: rad })?;
                geom.SetTrimStart(0.0)?;
                geom.SetTrimEnd(v)?;

                let ss = comp.CreateSpriteShapeWithGeometry(&geom)?;
                let sb = comp.CreateColorBrushWithColor(to_ui_color(*color))?;
                ss.SetStrokeBrush(&sb)?;
                ss.SetStrokeThickness(thick)?;
                ss.SetStrokeStartCap(CompositionStrokeCap::Round)?;
                ss.SetStrokeEndCap(CompositionStrokeCap::Round)?;

                let sv = comp.CreateShapeVisual()?;
                sv.SetSize(Vector2 { x: pw, y: ph })?;
                sv.SetBorderMode(CompositionBorderMode::Soft)?;
                sv.Shapes()?.Append(&ss)?;
                root.Children()?.InsertAtTop(&sv)?;

                (
                    ValueVisualKind::Edge {
                        shape_visual: sv,
                        geom,
                        width: *width,
                        color: *color,
                    },
                    v,
                )
            }
            Shape::Dots { .. } | Shape::Terminal(_) | Shape::Line { .. } | Shape::Qr(_) => {
                let _ = root.Close();
                return Ok(None);
            }
        };

        host.Children()?.InsertAtTop(&root)?;
        Ok(Some(ValueVisual {
            root,
            kind,
            val_track: TrackedSpring::settled(init_val),
            size_px,
        }))
    }

    fn paint_node_surface<A>(
        comp: &Compositor,
        painter: &WarpPainter,
        ink: &Ink,
        nref: &NodeRef<'_, A>,
        scale: f32,
    ) -> windows::core::Result<OwnedSurface> {
        let fine = fineness(nref.node);
        let scale = scale * fine;
        let laid = unrolled(nref.node, nref.laid, scale);
        let (surface, phys_w, phys_h) =
            painter.paint_surface(laid.rect.w, laid.rect.h, LAYER_PAD_PX, scale, &|rt| {
                draw_layer_to_target(ink, rt, nref.node, &laid, scale, nref.color, true);
            })?;
        let owned = Self::wrap_surface(comp, surface, phys_w, phys_h)?;
        if fine != 1.0 {
            let at = -(LAYER_PAD_PX as f32) / fine;
            owned.visual.SetScale(Vector3 { x: 1.0 / fine, y: 1.0 / fine, z: 1.0 })?;
            owned.visual.SetOffset(Vector3 { x: at, y: at, z: 0.0 })?;
        }
        Ok(owned)
    }

    fn wrap_surface(
        comp: &Compositor,
        surface: CompositionDrawingSurface,
        phys_w: i32,
        phys_h: i32,
    ) -> windows::core::Result<OwnedSurface> {
        let brush = comp.CreateSurfaceBrushWithSurface(&surface)?;
        brush.SetStretch(CompositionStretch::None)?;
        let visual = comp.CreateSpriteVisual()?;
        visual.SetSize(Vector2 {
            x: phys_w as f32,
            y: phys_h as f32,
        })?;
        // Dịch ngược đúng 1 px vùng đệm trong suốt để phần nội dung nằm đúng điểm ảnh nguyên.
        visual.SetOffset(Vector3 {
            x: -(LAYER_PAD_PX as f32),
            y: -(LAYER_PAD_PX as f32),
            z: 0.0,
        })?;
        visual.SetBrush(&brush)?;
        Ok(OwnedSurface {
            visual,
            surface,
            brush,
            phys_w,
            phys_h,
            sweep: None,
            drifting: None,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_move(
        comp: &Compositor,
        live: &mut LiveLayer,
        from: RectF,
        to: RectF,
        motion: Motion,
        scale: f32,
        reduced_motion: bool,
        now: Instant,
    ) -> windows::core::Result<()> {
        #[cfg(feature = "measure")]
        let _span = crate::measure::span("move");
        if let LayerBody::Stretch(sv) = &mut live.body {
            let l1 = (to.x * scale).round();
            let t1 = (to.y * scale).round();
            let r1 = ((to.x + to.w) * scale).round().max(l1 + 1.0);
            let b1 = ((to.y + to.h) * scale).round().max(t1 + 1.0);

            if reduced_motion || motion == Motion::Jump {
                let prev_l = sv.l.target;
                let prev_t = sv.t.target;
                let prev_r = sv.r.target;
                let prev_b = sv.b.target;
                let vertical_wave = !reduced_motion
                    && motion == Motion::Jump
                    && (l1 - prev_l).abs() < 0.5
                    && (r1 - prev_r).abs() < 0.5;

                sv.l.snap(l1);
                sv.t.snap(t1);
                sv.r.snap(r1);
                sv.b.snap(b1);

                if vertical_wave {
                    // Cột sóng nhạc: chuyển chiều cao mượt bằng hoạt ảnh Composition 100 ms, không vẽ lại mặt vẽ.
                    if b1 > prev_b {
                        sv.shape_visual.SetSize(Vector2 { x: r1 + 1.0, y: b1 + 1.0 })?;
                    }
                    if t1 != prev_t { sv.wave_edge(comp, h!("T"), t1)?; }
                    if b1 != prev_b { sv.wave_edge(comp, h!("B"), b1)?; }
                } else {
                    for (prop, to) in [(h!("L"), l1), (h!("T"), t1), (h!("R"), r1), (h!("B"), b1)] {
                        jump_to(comp, &sv.props, prop, to)?;
                    }
                    if motion == Motion::Jump {
                        sv.shape_visual.SetSize(Vector2 { x: r1 + 1.0, y: b1 + 1.0 })?;
                    }
                }
                return Ok(());
            }

            // Khớp `motion.js`: mép đi trước dùng Slide (0,34 / 0,74), mép đi sau dùng Follow (0,50 / 0,84).
            // Nếu hai mép trái-phải đi ngược chiều (nở ra hoặc co lại quanh tâm), dùng lò xo Mở/Đóng đều hai bên.
            let dx = to.x - from.x;
            let dr = (to.x + to.w) - (from.x + from.w);
            let dy = to.y - from.y;
            let (sl, sr, st, sb) = if dx * dr < -1.0 {
                let sp = if to.w > from.w { Spring::Open } else { Spring::Close };
                (sp, sp, sp, sp)
            } else if dx.abs() > 1.0 {
                if dx > 0.0 {
                    (Spring::Follow, Spring::Slide, Spring::Follow, Spring::Follow)
                } else {
                    (Spring::Slide, Spring::Follow, Spring::Follow, Spring::Follow)
                }
            } else if dy > 0.0 {
                (Spring::Follow, Spring::Follow, Spring::Follow, Spring::Slide)
            } else if dy < 0.0 {
                (Spring::Follow, Spring::Follow, Spring::Slide, Spring::Follow)
            } else {
                (Spring::Slide, Spring::Slide, Spring::Slide, Spring::Slide)
            };

            let vl = sv.l.retarget(sl, l1, now);
            let vr = sv.r.retarget(sr, r1, now);
            let vt = sv.t.retarget(st, t1, now);
            let vb = sv.b.retarget(sb, b1, now);

            sv.props.StartAnimation(h!("L"), &sl.scalar(comp, l1, Some(vl))?)?;
            sv.props.StartAnimation(h!("R"), &sr.scalar(comp, r1, Some(vr))?)?;
            sv.props.StartAnimation(h!("T"), &st.scalar(comp, t1, Some(vt))?)?;
            sv.props.StartAnimation(h!("B"), &sb.scalar(comp, b1, Some(vb))?)?;
            return Ok(());
        }

        let target = Vector2 {
            x: (to.x * scale).round(),
            y: (to.y * scale).round(),
        };
        if motion == Motion::Selection {
            let elapsed = now.saturating_duration_since(live.pos_track.started);
            live.pos_track.started = now;
            live.pos_track.snap(target);
            let end = Vector3 { x: target.x, y: target.y, z: 0. };
            let anim = selection_animation(comp, end, elapsed, reduced_motion)?;
            return live.holder.StartAnimation(h!("Offset"), &anim);
        }
        if reduced_motion || motion == Motion::Jump {
            live.pos_track.snap(target);
            jump_to(comp, &live.holder, h!("Offset.X"), target.x)?;
            jump_to(comp, &live.holder, h!("Offset.Y"), target.y)?;
            return Ok(());
        }

        if let Motion::Lyric(delay) = motion {
            let speed = crate::spring::tune().1;
            let anim = comp.CreateScalarKeyFrameAnimation()?;
            // Start moving immediately at the vocal onset, then settle gently.
            let curve = comp.CreateCubicBezierEasingFunction(Vector2 { x: 0.18, y: 0.7 }, Vector2 { x: 0.3, y: 1. })?;
            anim.SetDuration(ticks_ms((360. * speed).max(1.) as u64))?;
            anim.SetDelayTime(ticks_ms((f32::from(delay) * speed) as u64))?;
            anim.InsertKeyFrameWithEasingFunction(1., target.y, &curve)?;
            live.pos_track.snap(target);
            if (from.x - to.x).abs() > 0.01 { jump_to(comp, &live.holder, h!("Offset.X"), target.x)?; }
            live.holder.StartAnimation(h!("Offset.Y"), &anim)?;
            return Ok(());
        }

        let vel = live.pos_track.retarget(Spring::Slide, target, now);
        let anim_x = Spring::Slide.scalar(comp, target.x, Some(vel.x))?;
        let anim_y = Spring::Slide.scalar(comp, target.y, Some(vel.y))?;
        live.holder.StartAnimation(h!("Offset.X"), &anim_x)?;
        live.holder.StartAnimation(h!("Offset.Y"), &anim_y)?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_repaint<A>(
        comp: &Compositor,
        painter: &WarpPainter,
        ink: &Ink,
        live: &mut LiveLayer,
        spec: &LayerSpec,
        nref: &NodeRef<'_, A>,
        motion: Motion,
        scale: f32,
        reduced_motion: bool,
        now: Instant,
    ) -> windows::core::Result<bool> {
        let pw = (spec.rect.w * scale).ceil().max(1.0);
        let ph = (spec.rect.h * scale).ceil().max(1.0);
        live.size_px = (pw, ph);
        live.holder.SetSize(Vector2 { x: pw, y: ph })?;
        let host = live.own.clone().unwrap_or_else(|| live.holder.clone());

        // 1. Stretch màu/bo góc đổi -> cập nhật trực tiếp ShapeVisual.
        if let LayerBody::Stretch(sv) = &mut live.body {
            if let Some(Fill::Color(c)) = &nref.node.fill {
                if *c != sv.color {
                    sv.color = *c;
                    if let Ok(shapes) = sv.shape_visual.Shapes()
                        && let Ok(first) = shapes.GetAt(0)
                        && let Ok(ss) = first.cast::<windows::UI::Composition::CompositionSpriteShape>()
                        && let Ok(brush) = ss.FillBrush()
                    {
                        // Không đặt khung đầu, nên bấm liên tiếp thì màu đi tiếp từ chỗ đang dở.
                        let fade = comp.CreateColorKeyFrameAnimation()?;
                        fade.SetDuration(ticks_ms(if reduced_motion { 1 } else { 150 }))?;
                        fade.InsertKeyFrame(1.0, to_ui_color(*c))?;
                        brush.StartAnimation(h!("Color"), &fade)?;
                    }
                }
                if (nref.node.radius - sv.radius).abs() > 0.01 {
                    sv.radius = nref.node.radius;
                    let rad_px = (nref.node.radius * scale).max(0.0);
                    sv.geom.SetCornerRadius(Vector2 {
                        x: rad_px,
                        y: rad_px,
                    })?;
                }
            }
            return Ok(false);
        }

        // 2. Motion::Value -> giữ đà bằng lò xo Đuổi trực tiếp trên TrimEnd / Size.X.
        if let LayerBody::Value(vv) = &mut live.body {
            if let Kind::Shape(sh) = &nref.node.kind
                && Self::try_update_value_visual(comp, vv, sh, (pw, ph), scale, reduced_motion, now)?
            {
                return Ok(false);
            }
            // Hình hoặc màu thay đổi cấu trúc -> dựng lại ValueVisual.
            if let Kind::Shape(sh) = &nref.node.kind
                && let Some(next) = Self::create_value_visual(comp, &host, sh, (pw, ph), scale)?
            {
                let old = std::mem::replace(vv, next);
                old.close(&host);
                return Ok(false);
            }
        }

        // 2b. Mặt vẽ từ ngoài (`Kind::Surface`) -> dựng lại ExternalVisual khi cỡ/id/hiệu ứng đổi.
        if let LayerBody::External(ev) = &mut live.body {
            if let Kind::Surface(surf) = &nref.node.kind {
                let next = crate::surface::ExternalVisual::create(
                    comp,
                    painter,
                    &host,
                    surf,
                    (pw, ph),
                    nref.node.radius,
                    scale,
                )?;
                let old = std::mem::replace(ev, next);
                old.close(&host);
            }
            return Ok(false);
        }

        // 3. Lớp mặt vẽ Direct2D (`Surface`): KHÔNG đụng vào `live.holder` Offset/pos_track.
        let LayerBody::Surface {
            current,
            fading,
            roll_meta,
            roll_finish_text,
        } = &mut live.body
        else {
            return Ok(false);
        };

        // Lớp không còn vẽ điểm ảnh nào (chỉ chứa con có khoá) thì bỏ mặt vẽ cũ.
        if !node_draws_in_layer(nref.node, true) {
            let mut dropped = false;
            *roll_finish_text = None;
            for f in fading.drain(..) {
                f.close(&host);
                dropped = true;
            }
            if let Some(old) = current.take() {
                old.close(&host);
                dropped = true;
            }
            return Ok(dropped);
        }

        // 3a. Motion::Roll: chỉ trượt chữ số nào đổi.
        if motion == Motion::Roll
            && !reduced_motion
            && let Kind::Text(new_s, new_style) = &nref.node.kind
        {
            let prev = roll_meta.replace((new_s.clone(), *new_style, nref.color));
            if let Some((old_s, old_style, old_color)) = prev
                && old_s != *new_s
            {
                // Huỷ lớp mờ dở trước đó để không dồn mặt vẽ.
                let mut dropped = false;
                *roll_finish_text = None;
                for f in fading.drain(..) {
                    f.close(&host);
                    dropped = true;
                }

                let changed = roll_changed_indices(&old_s, new_s);
                let old_chars: Vec<char> = old_s.chars().collect();
                let new_chars: Vec<char> = new_s.chars().collect();
                let partial_digits = old_chars.len() == new_chars.len()
                    && !changed.is_empty()
                    && changed.len() < new_chars.len()
                    && new_style.lines == 1
                    && old_style == *new_style;

                if partial_digits {
                    let slots = crate::text::char_slots(new_s, *new_style, nref.laid.rect.w);
                    let changed_set: HashSet<usize> = changed.iter().copied().collect();

                    let draw_static = |rt: &windows::Win32::Graphics::Direct2D::ID2D1RenderTarget| {
                        for (i, &ch) in new_chars.iter().enumerate() {
                            if changed_set.contains(&i) {
                                continue;
                            }
                            if let Some(&(sx, sw_dip)) = slots.get(i) {
                                let mut buf = [0u8; 4];
                                let piece = ch.encode_utf8(&mut buf);
                                draw_text_in(
                                    rt,
                                    piece,
                                    *new_style,
                                    RectF {
                                        x: sx,
                                        y: 0.0,
                                        w: sw_dip.max(1.0) + 2.0,
                                        h: nref.laid.rect.h,
                                    },
                                    crate::node::Align::Start,
                                    nref.node.align,
                                    nref.color,
                                );
                            }
                        }
                    };

                    // Vẽ lại phần ký tự không đổi trực tiếp vào `current` (tái dùng surface, không cấp phát mới).
                    let want_w =
                        (nref.laid.rect.w * scale).ceil().max(1.0) as i32 + LAYER_PAD_PX * 2;
                    let want_h =
                        (nref.laid.rect.h * scale).ceil().max(1.0) as i32 + LAYER_PAD_PX * 2;
                    if let Some(cur) = current.as_ref()
                        && cur.phys_w == want_w
                        && cur.phys_h == want_h
                    {
                        painter.repaint_surface(&cur.surface, LAYER_PAD_PX, scale, &draw_static)?;
                    } else {
                        let (s, sw, sh) = painter.paint_surface(
                            nref.laid.rect.w,
                            nref.laid.rect.h,
                            LAYER_PAD_PX,
                            scale,
                            &draw_static,
                        )?;
                        let static_surf = Self::wrap_surface(comp, s, sw, sh)?;
                        host.Children()?.InsertAtTop(&static_surf.visual)?;
                        if let Some(old) = current.replace(static_surf) {
                            old.close(&host);
                            dropped = true;
                        }
                    }
                    *roll_finish_text = Some((
                        new_s.clone(),
                        *new_style,
                        nref.color,
                        nref.node.align,
                        nref.laid.rect,
                    ));

                    // Mỗi chữ số đổi có một ô cắt riêng trượt lên (không làm nhoè).
                    let roll_box = comp.CreateContainerVisual()?;
                    roll_box.SetSize(Vector2 { x: pw, y: ph })?;
                    let clip = comp.CreateInsetClip()?;
                    roll_box.SetClip(&clip)?;
                    let mut roll_surfs = Vec::new();
                    let shift = ph * 0.75;

                    for &idx in &changed {
                        let Some(&(sx, sw_dip)) = slots.get(idx) else {
                            continue;
                        };
                        let slot_w = sw_dip.max(4.0);
                        let slot_x_px = (sx * scale).round();

                        let mut obuf = [0u8; 4];
                        let old_piece = old_chars[idx].encode_utf8(&mut obuf);
                        let (os, osw, osh) = painter.paint_surface(
                            slot_w + 2.0,
                            nref.laid.rect.h,
                            LAYER_PAD_PX,
                            scale,
                            &|rt| {
                                draw_text_in(
                                    rt,
                                    old_piece,
                                    old_style,
                                    RectF {
                                        x: 0.0,
                                        y: 0.0,
                                        w: slot_w + 2.0,
                                        h: nref.laid.rect.h,
                                    },
                                    crate::node::Align::Start,
                                    nref.node.align,
                                    old_color,
                                );
                            },
                        )?;
                        let old_srf = Self::wrap_surface(comp, os, osw, osh)?;
                        let base_x = slot_x_px - LAYER_PAD_PX as f32;
                        let base_y = -(LAYER_PAD_PX as f32);
                        old_srf.visual.SetOffset(Vector3 {
                            x: base_x,
                            y: base_y,
                            z: 0.0,
                        })?;
                        roll_box.Children()?.InsertAtTop(&old_srf.visual)?;
                        let ov: Visual = old_srf.visual.cast()?;
                        start_scalar_fade(comp, &ov, h!("Offset.Y"), Some(base_y), base_y - shift, 160, 0);
                        start_scalar_fade(comp, &ov, h!("Opacity"), Some(1.0), 0.0, 160, 0);
                        roll_surfs.push(old_srf);

                        let mut nbuf = [0u8; 4];
                        let new_piece = new_chars[idx].encode_utf8(&mut nbuf);
                        let (ns, nsw, nsh) = painter.paint_surface(
                            slot_w + 2.0,
                            nref.laid.rect.h,
                            LAYER_PAD_PX,
                            scale,
                            &|rt| {
                                draw_text_in(
                                    rt,
                                    new_piece,
                                    *new_style,
                                    RectF {
                                        x: 0.0,
                                        y: 0.0,
                                        w: slot_w + 2.0,
                                        h: nref.laid.rect.h,
                                    },
                                    crate::node::Align::Start,
                                    nref.node.align,
                                    nref.color,
                                );
                            },
                        )?;
                        let new_srf = Self::wrap_surface(comp, ns, nsw, nsh)?;
                        new_srf.visual.SetOffset(Vector3 {
                            x: base_x,
                            y: base_y + shift,
                            z: 0.0,
                        })?;
                        new_srf.visual.SetOpacity(0.0)?;
                        roll_box.Children()?.InsertAtTop(&new_srf.visual)?;
                        let nv: Visual = new_srf.visual.cast()?;
                        let slide_y = Spring::Slide.scalar(comp, base_y, None)?;
                        new_srf.visual.StartAnimation(h!("Offset.Y"), &slide_y)?;
                        start_scalar_fade(comp, &nv, h!("Opacity"), Some(0.0), 1.0, 200, 0);
                        roll_surfs.push(new_srf);
                    }

                    host.Children()?.InsertAtTop(&roll_box)?;
                    fading.push(FadingItem {
                        container: Some(roll_box),
                        clip: Some(clip),
                        surfaces: roll_surfs,
                        expires_at: now + Duration::from_millis(540),
                    });
                    return Ok(dropped);
                }

                // Khác số ký tự -> trượt cả dòng.
                let next = Self::paint_node_surface(comp, painter, ink, nref, scale)?;
                let base_y = -(LAYER_PAD_PX as f32);
                let shift = ph * 0.75;
                next.visual.SetOffset(Vector3 {
                    x: -(LAYER_PAD_PX as f32),
                    y: base_y + shift,
                    z: 0.0,
                })?;
                next.visual.SetOpacity(0.0)?;
                host.Children()?.InsertAtTop(&next.visual)?;
                let nv: Visual = next.visual.cast()?;
                let slide_y = Spring::Slide.scalar(comp, base_y, None)?;
                next.visual.StartAnimation(h!("Offset.Y"), &slide_y)?;
                start_scalar_fade(comp, &nv, h!("Opacity"), Some(0.0), 1.0, 200, 0);

                if let Some(old) = current.replace(next) {
                    let ov: Visual = old.visual.cast()?;
                    start_scalar_fade(comp, &ov, h!("Offset.Y"), Some(base_y), base_y - shift, 160, 0);
                    start_scalar_fade(comp, &ov, h!("Opacity"), Some(1.0), 0.0, 160, 0);
                    fading.push(FadingItem {
                        container: None,
                        clip: None,
                        surfaces: vec![old],
                        expires_at: now + Duration::from_millis(180),
                    });
                }
                return Ok(dropped);
            }
        }

        // 3b. Còn lại: vẽ lại ngay tại chỗ. Số liệu tới vài giây một lần, mà mờ chéo thì chữ không đổi cũng tối đi
        // rồi sáng lại, còn trượt trang thì cả thẻ giật theo. Trang chỉ trượt khi đổi khoá.
        let mut dropped = false;
        *roll_finish_text = None;
        for f in fading.drain(..) {
            f.close(&host);
            dropped = true;
        }
        let fine = scale * fineness(nref.node);
        let laid = unrolled(nref.node, nref.laid, fine);
        let want_w = (laid.rect.w * fine).ceil().max(1.0) as i32 + LAYER_PAD_PX * 2;
        let want_h = (laid.rect.h * fine).ceil().max(1.0) as i32 + LAYER_PAD_PX * 2;
        if let Some(cur) = current.as_ref()
            && cur.phys_w == want_w
            && cur.phys_h == want_h
        {
            painter.repaint_surface(&cur.surface, LAYER_PAD_PX, fine, &|rt| {
                draw_layer_to_target(ink, rt, nref.node, &laid, fine, nref.color, true);
            })?;
        } else {
            let next = Self::paint_node_surface(comp, painter, ink, nref, scale)?;
            host.Children()?.InsertAtTop(&next.visual)?;
            if let Some(old) = current.replace(next) {
                old.close(&host);
                dropped = true;
            }
        }
        if let Kind::Text(s, st) = &nref.node.kind
            && motion == Motion::Roll
        {
            *roll_meta = Some((s.clone(), *st, nref.color));
        }
        Ok(dropped)
    }

    fn try_update_value_visual(
        comp: &Compositor,
        vv: &mut ValueVisual,
        shape: &Shape,
        size_px: (f32, f32),
        scale: f32,
        reduced_motion: bool,
        now: Instant,
    ) -> windows::core::Result<bool> {
        if (vv.size_px.0 - size_px.0).abs() > 0.5 || (vv.size_px.1 - size_px.1).abs() > 0.5 {
            return Ok(false);
        }
        match (&mut vv.kind, shape) {
            (
                ValueVisualKind::Ring {
                    value_geom,
                    radius,
                    width,
                    color,
                    track,
                    ..
                },
                Shape::Ring {
                    radius: r2,
                    width: w2,
                    value,
                    color: c2,
                    track: t2,
                },
            ) if (*radius - *r2).abs() < 0.01
                && (*width - *w2).abs() < 0.01
                && *color == *c2
                && *track == *t2 =>
            {
                let v = value.clamp(0.0, 1.0);
                if reduced_motion {
                    vv.val_track.snap(v);
                    jump_to(comp, &*value_geom, h!("TrimEnd"), v)?;
                } else {
                    let vel = vv.val_track.retarget(Spring::Follow, v, now);
                    let anim = Spring::Follow.scalar(comp, v, Some(vel))?;
                    value_geom.StartAnimation(h!("TrimEnd"), &anim)?;
                }
                Ok(true)
            }
            (
                ValueVisualKind::Bar {
                    fill_geom,
                    full_w,
                    color,
                    track,
                    ..
                },
                Shape::Bar {
                    value,
                    color: c2,
                    track: t2,
                },
            ) if *color == *c2 && *track == *t2 => {
                let v = value.clamp(0.0, 1.0);
                let target_w = (*full_w * v).max(0.0);
                if reduced_motion {
                    vv.val_track.snap(v);
                    jump_to(comp, &*fill_geom, h!("Size.X"), target_w)?;
                } else {
                    let vel = vv.val_track.retarget(Spring::Follow, v, now);
                    let anim = Spring::Follow.scalar(comp, target_w, Some(vel * *full_w))?;
                    fill_geom.StartAnimation(h!("Size.X"), &anim)?;
                }
                Ok(true)
            }
            (
                ValueVisualKind::Edge {
                    geom,
                    width,
                    color,
                    ..
                },
                Shape::Edge {
                    width: w2,
                    value,
                    color: c2,
                },
            ) if (*width - *w2).abs() < 0.01 && *color == *c2 => {
                let _ = scale;
                let v = value.clamp(0.0, 1.0);
                if reduced_motion {
                    vv.val_track.snap(v);
                    jump_to(comp, &*geom, h!("TrimEnd"), v)?;
                } else {
                    let vel = vv.val_track.retarget(Spring::Follow, v, now);
                    let anim = Spring::Follow.scalar(comp, v, Some(vel))?;
                    geom.StartAnimation(h!("TrimEnd"), &anim)?;
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::layout;
    use crate::node::*;
    use crate::paint::Ink;
    use pilune_core::color::{OK, WARN, WHITE};

    #[test]
    fn a_jump_shows_the_new_value_from_its_first_frame() {
        let ui = crate::win::Ui::new().unwrap();
        // One keyframe would mean it starts from the old value.
        assert_eq!(Vector3::zero().anim(ui.compositor()).unwrap().KeyFrameCount().unwrap(), 2);
    }

    #[test]
    fn page_turn_offsets_only_the_backdrop_and_never_stretches_the_cover() {
        let ui = crate::win::Ui::new().unwrap();
        let (comp, painter, ink) = (ui.compositor(), ui.painter(), ui.ink());
        let n = stack::<()>([
            space().size(110., 110.).fill(Fill::Fade(vec![(0., WHITE), (1., WARN)])).key(Key(6), Motion::PageShell),
            space().size(110., 110.).bg(WHITE).key(Key(2), Motion::Jump),
            space().size(110., 110.).bg(WHITE).key(Key(3), Motion::Cover { playing: false }),
            space().size(110., 110.).bg(WARN).key(Key(4), Motion::PageBackdrop),
            text("Lời", 12., 500).key(Key(5), Motion::Slide),
        ]).size(110., 110.);
        let l = layout(ink, &n, 110., 110.);
        let set = LayerSet::new(comp, painter, ink, Key(1), &n, &l, 1., &HashMap::new()).unwrap();
        for (x, y) in [(24., 0.), (0., -30.)] {
            set.page_backdrop((x, y), 165., true);
            for key in [Key(6), Key(2), Key(3), Key(4)] {
                let v = &set.layers[&key].holder;
                let offset = v.Offset().unwrap();
                assert_eq!((offset.x, offset.y), (-x, -y));
                assert_eq!(v.Scale().unwrap().y, if key == Key(2) || key == Key(6) { 1.5 } else { 1. });
            }
            assert_eq!(set.layers[&Key(5)].holder.Offset().unwrap(), Vector3::zero());
        }
        let other = LayerSet::new(comp, painter, ink, Key(9), &n, &l, 1., &HashMap::new()).unwrap();
        let group = set.stage_backdrop(comp, &other).unwrap();
        for progress in [0., 0.3, 0.9, 0.25, 1.] {
            other.blend_backdrop(&group, (21., 0.), 165., progress);
            assert_eq!(group.Opacity().unwrap(), progress);
            assert_eq!(other.layers[&Key(6)].holder.Scale().unwrap().y, 1.5);
            assert_eq!(other.layers[&Key(3)].holder.Scale().unwrap().y, 1.);
            assert_eq!(other.layers[&Key(5)].holder.Offset().unwrap(), Vector3::zero());
        }
        set.restore_backdrop(&other, &group);
        other.close(&comp.CreateContainerVisual().unwrap());
        set.page_backdrop((0., 0.), 110., false);
        assert!(!set.layers[&Key(6)].holder.IsVisible().unwrap());
        assert!(set.layers[&Key(5)].holder.IsVisible().unwrap());
        set.page_backdrop((0., 0.), 110., true);
        assert!(set.layers[&Key(6)].holder.IsVisible().unwrap());
        assert_eq!(set.layers[&Key(6)].holder.Scale().unwrap().y, 1.);
        set.close(&comp.CreateContainerVisual().unwrap());
    }

    #[test]
    fn selection_moves_on_the_compositor_without_repainting() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
        // SAFETY: Only this test thread attaches to the new desktop.
        unsafe {
            let desk = CreateDesktopW(windows::core::w!("PiluneSelection"), None, None, Default::default(), 0x1ff, None).unwrap();
            SetThreadDesktop(desk).unwrap();
        }
        use crate::painter::PAINTS;
        let ui = crate::win::Ui::new().unwrap();
        let (comp, painter, ink) = (ui.compositor(), ui.painter(), ui.ink());
        let scrolls = HashMap::new();
        for (ms, reduced, keys) in [(200, false, 1), (32, false, 2), (200, true, 2)] {
            let anim = selection_animation(comp, Vector3::zero(), Duration::from_millis(ms), reduced).unwrap();
            assert_eq!(anim.KeyFrameCount().unwrap(), keys);
        }
        let ring = |x| row([space::<()>().bg(WHITE).size(40., 40.).key(Key(7), Motion::Selection)])
            .pad(x, 0., 0., 0.).size(160., 40.);
        let n = ring(0.);
        let l = layout(ink, &n, 160., 40.);
        let mut layers = LayerSet::new(comp, painter, ink, Key(1), &n, &l, 1., &scrolls).unwrap();
        PAINTS.set(0);
        for (x, reduced) in [(44., false), (88., false), (0., true)] {
            let n = ring(x);
            let l = layout(ink, &n, 160., 40.);
            layers.sync(comp, painter, ink, &n, &l, 1., &scrolls, reduced, false).unwrap();
            let live = &layers.layers[&Key(7)];
            assert_eq!(live.pos_track.target.x, x);
            assert!(live.holder.TryGetAnimationController(h!("Offset")).is_ok());
        }
        assert_eq!(PAINTS.get(), 0);
        layers.close(&comp.CreateContainerVisual().unwrap());
    }

    #[test]
    fn cover_pauses_resumes_and_stops_without_repainting() {
        use crate::painter::PAINTS;
        let ui = crate::win::Ui::new().unwrap();
        let (comp, painter, ink) = (ui.compositor(), ui.painter(), ui.ink());
        let scrolls = HashMap::new();
        let mut n = Node::<()>::new(Kind::Space).bg(WHITE).size(110., 110.)
            .key(Key(7), Motion::Cover { playing: true });
        let l = layout(ink, &n, 110., 110.);
        let mut layers = LayerSet::new(comp, painter, ink, Key(1), &n, &l, 1., &scrolls).unwrap();
        let state = |set: &LayerSet| {
            let LayerBody::Surface { current: Some(s), .. } = &set.layers[&Key(7)].body else { panic!() };
            (s.drifting, s.visual.TryGetAnimationController(h!("Scale")).ok())
        };
        let (running, first) = state(&layers);
        assert_eq!(running, Some(true));
        assert!(first.is_some());
        PAINTS.set(0);
        for playing in [false, true, false] {
            n.motion = Motion::Cover { playing };
            layers.sync(comp, painter, ink, &n, &l, 1., &scrolls, false, false).unwrap();
            let (running, controller) = state(&layers);
            assert_eq!(running, Some(playing));
            assert_eq!(controller, first);
        }
        layers.cover_visible(comp, false);
        assert_eq!(state(&layers).0, None);
        n.motion = Motion::Cover { playing: true };
        layers.sync(comp, painter, ink, &n, &l, 1., &scrolls, false, false).unwrap();
        n.motion = Motion::Slide;
        layers.sync(comp, painter, ink, &n, &l, 1., &scrolls, false, false).unwrap();
        assert_eq!(state(&layers).0, None);
        assert_eq!(PAINTS.get(), 0);
        layers.close(&comp.CreateContainerVisual().unwrap());
    }

    #[test]
    fn progress_bar_runs_and_pauses_without_bitmaps() {
        use crate::painter::PAINTS;
        let ui = crate::win::Ui::new().unwrap();
        let (comp, painter, ink) = (ui.compositor(), ui.painter(), ui.ink());
        let scrolls = HashMap::new();
        let make = |value, ms| shape::<()>(Shape::Bar { value, color: WHITE, track: WARN },
            Len::Px(312.), Len::Px(5.)).key(Key(1), Motion::Progress(ms));
        let n = make(0., 180000);
        PAINTS.set(0);
        let mut set = LayerSet::new(comp, painter, ink, Key(1), &n, &layout(ink, &n, 312., 5.), 1., &scrolls).unwrap();
        for (v, ms) in [(0.5, 90000), (0.5, 0), (0.2, 0), (0.2, 144000)] {
            let n = make(v, ms);
            set.sync(comp, painter, ink, &n, &layout(ink, &n, 312., 5.), 1., &scrolls, false, false).unwrap();
            let LayerBody::Value(vv) = &set.layers[&Key(1)].body else { panic!() };
            let ValueVisualKind::Bar { ends_at, .. } = &vv.kind else { panic!() };
            assert_eq!(ends_at.is_some(), ms > 0);
            assert_eq!(vv.val_track.target, v);
        }
        assert_eq!(PAINTS.get(), 0);
        set.close(&comp.CreateContainerVisual().unwrap());
    }

    #[test]
    fn disabling_lyrics_animation_restores_the_base_text_after_pause() {
        let ui = crate::win::Ui::new().unwrap();
        let (comp, painter, ink) = (ui.compositor(), ui.painter(), ui.ink());
        let scrolls = HashMap::new();
        let mut n = text::<()>("Gió qua", 24., 700).size(300., 50.).key(Key(7), Motion::Lyric(0));
        let l = layout(ink, &n, 300., 50.);
        let mut layers = LayerSet::new(comp, painter, ink, Key(1), &n, &l, 1., &scrolls).unwrap();
        for playing in [Some(true), Some(false), Some(true), None] {
            n.sweep = playing.map(|playing| Box::new(Sweep {
                position: 200, playing, marks: vec![(0, 0), (1000, 4)],
            }));
            if playing.is_none() { n.motion = Motion::Jump; }
            layers.sync(comp, painter, ink, &n, &l, 1., &scrolls, false, false).unwrap();
            let LayerBody::Surface { current: Some(s), .. } = &layers.layers[&Key(7)].body else { panic!() };
            assert_eq!(s.sweep.as_ref().map(|s| s.clock.playing), playing);
            assert_eq!(s.visual.Opacity().unwrap(), if playing.is_some() { 0. } else { 1. });
        }
        layers.close(&comp.CreateContainerVisual().unwrap());
    }

    #[test]
    fn lyrics_composition_paints_once_per_line() {
        use crate::painter::PAINTS;
        let ui = crate::win::Ui::new().unwrap();
        let (comp, painter, ink) = (ui.compositor(), ui.painter(), ui.ink());
        let scrolls = HashMap::new();
        let make = |ms: u64| {
            let active = ms / 3000;
            let first = active.saturating_sub(4);
            let lines = (first..active + 7).map(|i| {
                let mut n = text::<()>(format!("Gấp mây thành phố {i}"), 24., 700)
                    .size(438., 49.).color(WHITE)
                    .key(Key::at("line", i), Motion::Lyric(15))
                    .opacity(if active == i { 1. } else { 0.4 })
                    .zoom(if active == i { 1. } else { 0.95 }, 24.);
                if active == i {
                    n.sweep = Some(Box::new(Sweep {
                        position: ms % 3000,
                        playing: true,
                        marks: vec![(0, 0), (1000, 4), (2000, 9), (3000, 17)],
                    }));
                }
                n
            }).collect::<Vec<_>>();
            let top = 105. - (active - first) as f32 * 49.;
            col(lines).size(438., 364.).pad(0., top, 0., 0.).scroll().wheel(|_| ()).key(Key(1), Motion::Jump)
        };
        let n = make(0);
        PAINTS.set(0);
        let mut layers = LayerSet::new(comp, painter, ink, Key(1), &n, &layout(ink, &n, 438., 364.), 1., &scrolls).unwrap();
        let mut peak = 0;
        for ms in (0..180_000).step_by(500) {
            let n = make(ms);
            layers.sync(comp, painter, ink, &n, &layout(ink, &n, 438., 364.), 1., &scrolls, false, false).unwrap();
            peak = peak.max(layers.pixel_bytes());
        }
        println!("Composition 180 s: {} lần vẽ, đỉnh {peak} byte", PAINTS.get());
        assert_eq!(PAINTS.get(), 66);
        assert_eq!(peak, 11 * 440 * 51 * 4);
        layers.close(&comp.CreateContainerVisual().unwrap());
    }

    #[test]
    fn diff_same_key_same_content_moved_emits_only_move() {
        let ink = Ink::new().unwrap();
        let k = Key::of("pill-ind");
        let a = row([
            Node::<()>::new(Kind::Space).size(20.0, 20.0).bg(OK).key(k, Motion::Slide),
            Node::<()>::new(Kind::Space).size(40.0, 20.0),
        ])
        .gap(8.0);
        let b = row([
            Node::<()>::new(Kind::Space).size(40.0, 20.0),
            Node::<()>::new(Kind::Space).size(20.0, 20.0).bg(OK).key(k, Motion::Slide),
        ])
        .gap(8.0);
        let la = layout(&ink, &a, 200.0, 40.0);
        let lb = layout(&ink, &b, 200.0, 40.0);
        let ta = extract(Key::of("root"), &a, &la);
        let tb = extract(Key::of("root"), &b, &lb);
        let ops = diff(&ta, &tb);
        assert_eq!(ops.len(), 1, "chỉ được phát một lệnh Move: {ops:?}");
        assert!(matches!(ops[0], LayerOp::Move { key, .. } if key == k));
    }

    #[test]
    fn diff_content_change_repaints_only_that_layer() {
        let ink = Ink::new().unwrap();
        let ka = Key::of("a");
        let kb = Key::of("b");
        let t1 = row([
            text::<()>("14:05", 16.0, 600).color(WHITE).key(ka, Motion::Roll),
            text::<()>("80%", 16.0, 600).color(WHITE).key(kb, Motion::Slide),
        ])
        .gap(8.0);
        let t2 = row([
            text::<()>("14:06", 16.0, 600).color(WHITE).key(ka, Motion::Roll),
            text::<()>("80%", 16.0, 600).color(WHITE).key(kb, Motion::Slide),
        ])
        .gap(8.0);
        let l1 = layout(&ink, &t1, 200.0, 40.0);
        let l2 = layout(&ink, &t2, 200.0, 40.0);
        let ops = diff(&extract(Key::of("root"), &t1, &l1), &extract(Key::of("root"), &t2, &l2));
        assert_eq!(
            ops,
            vec![LayerOp::Repaint {
                key: ka,
                motion: Motion::Roll
            }]
        );
    }

    #[test]
    fn diff_added_and_removed_keys_fade_in_and_out() {
        let ink = Ink::new().unwrap();
        let ka = Key::of("old");
        let kb = Key::of("new");
        let t1 = stack([Node::<()>::new(Kind::Space).size(30.0, 30.0).bg(OK).key(ka, Motion::Slide)]);
        let t2 = stack([Node::<()>::new(Kind::Space).size(30.0, 30.0).bg(WARN).key(kb, Motion::Slide)]);
        let l1 = layout(&ink, &t1, 100.0, 100.0);
        let l2 = layout(&ink, &t2, 100.0, 100.0);
        let ops = diff(&extract(Key::of("root"), &t1, &l1), &extract(Key::of("root"), &t2, &l2));
        assert!(ops.iter().any(|op| matches!(op, LayerOp::FadeOut { key, .. } if *key == ka)));
        assert!(ops.iter().any(|op| matches!(op, LayerOp::FadeIn { key, .. } if *key == kb)));
    }

    #[test]
    fn diff_unchanged_tree_is_empty() {
        let ink = Ink::new().unwrap();
        let k = Key::of("stay");
        let tree = row([
            text::<()>("Pilune", 14.5, 600).color(WHITE).key(k, Motion::Slide),
        ]);
        let l = layout(&ink, &tree, 200.0, 40.0);
        let snap = extract(Key::of("root"), &tree, &l);
        assert!(diff(&snap, &snap).is_empty());
    }

    #[test]
    fn wiggle_keyframes_swing_full_range_for_many_seeds() {
        let min_need = -0.9 * WIGGLE_AMP;
        let max_need = 0.9 * WIGGLE_AMP;
        for seed in 0..50_u64 {
            let vals = wiggle_keyframe_values(seed);
            let lo = vals.iter().copied().fold(f32::INFINITY, f32::min);
            let hi = vals.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            assert!(lo <= min_need, "seed {seed}: min {lo}");
            assert!(hi >= max_need, "seed {seed}: max {hi}");
            assert!((vals[0] - vals[WIGGLE_KEYFRAMES - 1]).abs() < 1e-5, "seed {seed}: loop mismatch");
        }
    }

    #[test]
    fn roll_only_slides_changed_digits() {
        assert_eq!(roll_changed_indices("14:05", "14:06"), vec![4]);
        assert_eq!(roll_changed_indices("09:59", "10:00"), vec![0, 1, 3, 4]);
        assert_eq!(roll_changed_indices("14:05", "14:05"), Vec::<usize>::new());
    }

    #[test]
    fn wave_jump_bars_move_without_surface_repaint() {
        let ink = Ink::new().unwrap();
        let make = |hs: [f32; 4]| {
            let bars: Vec<Node<()>> = hs
                .into_iter()
                .enumerate()
                .map(|(i, h)| {
                    Node::new(Kind::Space)
                        .size(2.5, h)
                        .bg(WHITE)
                        .radius(2.0)
                        .key(Key::at("wave", i), Motion::Jump)
                })
                .collect();
            row(bars).gap(2.5).h(crate::node::Len::Px(14.0)).align(crate::node::Align::Center)
        };
        let t1 = make([3.0, 10.0, 6.0, 12.0]);
        let t2 = make([11.0, 4.0, 13.0, 5.0]);
        let l1 = layout(&ink, &t1, 40.0, 14.0);
        let l2 = layout(&ink, &t2, 40.0, 14.0);
        let ops = diff(&extract(Key::of("pill"), &t1, &l1), &extract(Key::of("pill"), &t2, &l2));
        assert_eq!(ops.len(), 4);
        assert!(
            ops.iter().all(|op| matches!(op, LayerOp::Move { motion: Motion::Jump, .. })),
            "đổi chiều cao sóng nhạc chỉ được Move, không vẽ lại mặt vẽ: {ops:?}"
        );
    }
}

#[test]
fn changing_only_the_font_invalidates_the_text_layer() {
    let mut first = Hasher::new();
    let mut second = Hasher::new();
    let style = TextStyle::new(20., 600);
    first.style(style);
    second.style(TextStyle { font: crate::node::Font::Georgia, ..style });
    assert_ne!(first.0, second.0);
}
