//! Thử điểm bấm chuột (nới vùng < 28 px, cắt theo vùng cuộn) và điều hướng bàn phím.

use std::collections::HashMap;

use pilune_core::color::Color;

use crate::layout::{Laid, RectF};
use crate::node::{Drag, Drop, Gesture, Key, Kind, Live, Node, Sort, TextStyle};

/// Vùng bấm tối thiểu theo tiêu chuẩn hình ảnh mục 4.6.
pub const MIN_HIT_PX: f32 = 28.0;

pub(crate) fn grip_height(h: f32, max: f32) -> f32 {
    (h * h / (h + max).max(1.)).max(22.).min(h)
}

/// Quãng cuộn được của khung. Khung tự lo con lăn là danh sách ảo: chỉ cắt mép, không tự cuộn hay vẽ thanh cuộn.
pub(crate) fn scroll_limit<A>(n: &Node<A>, l: &Laid) -> f32 {
    if n.wheel.is_some() {
        return 0.;
    }
    let pad = n.pad;
    let bottom = l.kids.iter().map(|k| k.rect.y + k.rect.h).fold(l.rect.y + pad[1], f32::max);
    (bottom - l.rect.y - l.rect.h + pad[3]).max(0.)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Debug)]
pub struct Target<A> {
    pub id: usize,
    pub key: Option<Key>,
    pub rect: RectF,
    pub clip: Option<RectF>,
    pub depth: usize,
    pub radius: f32,
    pub hover: Option<Color>,
    pub hover_width: Option<f32>,
    pub feedback_inset: [f32; 2],
    pub press: f32,
    pub on: Vec<(Gesture, A)>,
    pub hold: Option<A>,
    pub wheel: Option<crate::node::Wheel<A>>,
    pub drag: Option<Drag<A>>,
    pub carry: Option<u64>,
    pub accept: Option<Drop<A>>,
    pub sort: Option<Sort<A>>,
    pub label: Option<String>,
    pub tip: bool,
    pub instant_tip: bool,
    pub is_input: bool,
    pub input_layer_key: Option<Key>,
    pub input_color: Option<Color>,
    pub input_hint: Option<String>,
    pub input_secret: bool,
    pub input_style: Option<TextStyle>,
    pub input_make: Option<fn(String) -> A>,
    pub input_live: Option<Live<A>>,
    pub input_pad: [f32; 4],
    pub scroll_key: Option<Key>,
    pub spring_wheel: bool,
    pub scroll_max: f32,
}

pub(crate) fn is_target<A>(n: &Node<A>) -> bool {
    !n.on.is_empty()
        || n.hold.is_some()
        || n.wheel.is_some()
        || n.drag.is_some()
        || n.carry.is_some()
        || n.accept.is_some()
        || n.sort.is_some()
        || (n.tip && n.label.is_some())
        || n.hover.is_some()
        || matches!(n.kind, Kind::Input { .. })
        || n.scroll
}

impl<A> Target<A> {
    pub fn has_pointer_action(&self) -> bool {
        !self.on.is_empty()
            || self.hold.is_some()
            || self.drag.is_some()
            || self.carry.is_some()
            || self.sort.as_ref().is_some_and(|s| s.make.is_some())
            || (self.tip && self.label.is_some())
            || self.is_input
            || self.hover.is_some()
    }

    pub fn is_focusable(&self) -> bool {
        self.is_input || self.on.iter().any(|(g, _)| *g == Gesture::Click)
    }

    /// The painted slot can be smaller than the hit area reserved for magnification.
    pub fn feedback_rect(&self) -> RectF {
        let [top, bottom] = self.feedback_inset;
        RectF { y: self.rect.y + top, h: (self.rect.h - top - bottom).max(0.), ..self.rect }
    }

    pub fn hover_rect(&self) -> RectF {
        let w = self.hover_width.unwrap_or(self.rect.w).min(self.rect.w);
        RectF { x: self.rect.x + (self.rect.w - w) * 0.5, w, ..self.feedback_rect() }
    }

    pub fn gesture(&self, g: Gesture) -> Option<&A> {
        self.on.iter().find(|(k, _)| *k == g).map(|(_, a)| a)
    }

    pub fn is_clickable(&self) -> bool {
        self.on.iter().any(|(g, _)| *g == Gesture::Click)
            || self.drag.is_some()
            || self.carry.is_some()
    }
}

#[derive(Clone, Debug)]
pub struct HitTree<A> {
    pub targets: Vec<Target<A>>,
}

impl<A> Default for HitTree<A> {
    fn default() -> Self {
        Self {
            targets: Vec::new(),
        }
    }
}

pub fn rect_contains(r: RectF, x: f32, y: f32) -> bool {
    x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h
}

pub fn rect_intersect(a: RectF, b: RectF) -> Option<RectF> {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.w).min(b.x + b.w);
    let y1 = (a.y + a.h).min(b.y + b.h);
    if x1 > x0 && y1 > y0 {
        Some(RectF {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        })
    } else {
        None
    }
}

/// Nới vùng bấm về tối thiểu 28×28 px quanh tâm của nút.
pub fn expanded_rect(r: RectF) -> RectF {
    let w = r.w.max(MIN_HIT_PX);
    let h = r.h.max(MIN_HIT_PX);
    let dx = (w - r.w) * 0.5;
    let dy = (h - r.h) * 0.5;
    RectF {
        x: r.x - dx,
        y: r.y - dy,
        w,
        h,
    }
}

pub fn build<A: Clone>(
    node: &Node<A>,
    laid: &Laid,
    offset: (f32, f32),
    scrolls: &HashMap<Key, f32>,
) -> HitTree<A> {
    build_with_root(Key(0), node, laid, offset, scrolls)
}

pub(crate) fn build_with_root<A: Clone>(
    root_key: Key,
    node: &Node<A>,
    laid: &Laid,
    offset: (f32, f32),
    scrolls: &HashMap<Key, f32>,
) -> HitTree<A> {
    let mut targets = Vec::new();
    let mut input_seq = 0usize;
    collect(
        root_key,
        node,
        laid,
        offset,
        None,
        0,
        scrolls,
        &mut input_seq,
        &mut targets,
    );
    HitTree { targets }
}

#[allow(clippy::too_many_arguments)]
fn collect<A: Clone>(
    root_key: Key,
    n: &Node<A>,
    l: &Laid,
    offset: (f32, f32),
    clip: Option<RectF>,
    depth: usize,
    scrolls: &HashMap<Key, f32>,
    input_seq: &mut usize,
    out: &mut Vec<Target<A>>,
) {
    if n.opacity <= 0.0 || l.rect.w <= 0.0 || l.rect.h <= 0.0 {
        return;
    }
    let depth = if n.over { depth + 1000 } else { depth };
    let rect = RectF {
        x: l.rect.x + offset.0,
        y: l.rect.y + offset.1,
        w: l.rect.w,
        h: l.rect.h,
    };

    let (scroll_key, scroll_max, scroll_y) = if n.scroll {
        let max_scroll = scroll_limit(n, l);
        let sk = n.key;
        let cur = sk
            .and_then(|k| scrolls.get(&k).copied())
            .unwrap_or(0.0)
            .clamp(0.0, max_scroll);
        (sk, max_scroll, cur)
    } else {
        (None, 0.0, 0.0)
    };

    let (is_input, input_layer_key, input_hint, input_style, input_make, input_live) = match &n.kind {
        Kind::Input { hint, style, make, live, .. } => {
            let lk = n.key.unwrap_or_else(|| {
                let idx = *input_seq;
                *input_seq += 1;
                crate::layer::synthetic_input_key(root_key, idx)
            });
            (true, Some(lk), Some(hint.clone()), Some(*style), Some(*make), live.clone())
        }
        _ => (false, None, None, None, None, None),
    };

    if is_target(n) {
        let id = out.len();
        out.push(Target {
            id,
            key: n.key.or_else(|| zoomed(n)),
            rect,
            clip,
            depth,
            radius: n.radius,
            hover: n.hover,
            hover_width: n.hover_width,
            feedback_inset: n.feedback_inset,
            press: n.press,
            on: n.on.clone(),
            hold: n.hold.clone(),
            wheel: n.wheel.clone(),
            drag: n.drag.clone(),
            carry: n.carry,
            accept: n.accept.clone(),
            sort: n.sort.clone(),
            label: n.label.clone(),
            tip: n.tip,
            instant_tip: n.instant_tip,
            is_input,
            input_layer_key,
            input_color: n.color,
            input_hint,
            input_secret: matches!(n.kind, Kind::Input { secret: true, .. }),
            input_style,
            input_make,
            input_live,
            input_pad: n.pad,
            scroll_key,
            spring_wheel: n.spring_wheel,
            scroll_max,
        });
    }

    let child_clip = if n.scroll {
        match clip {
            Some(c) => rect_intersect(c, rect),
            None => Some(rect),
        }
    } else {
        clip
    };

    // Nếu vùng cuộn hoàn toàn ngoài vùng cắt cha thì con bên trong cũng không nhìn thấy.
    if n.scroll && child_clip.is_none() {
        return;
    }

    let child_offset = (offset.0, offset.1 - scroll_y);
    match &n.kind {
        Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids) => {
            for (c, cl) in kids.iter().zip(l.kids.iter()) {
                collect(
                    root_key,
                    c,
                    cl,
                    child_offset,
                    child_clip,
                    depth + 1,
                    scrolls,
                    input_seq,
                    out,
                );
            }
        }
        _ => {}
    }
}

fn visible_in_clip(rect: RectF, clip: Option<RectF>) -> bool {
    match clip {
        Some(c) => rect_intersect(rect, c).is_some(),
        None => true,
    }
}

/// Trả nút sâu nhất có cử chỉ tại `(x, y)`. Vùng nhỏ hơn 28 px được nới ra 28; con ngoài vùng cuộn bị bỏ qua.
pub fn at<'a, A>(tree: &'a HitTree<A>, x: f32, y: f32) -> Option<&'a Target<A>> {
    // Duyệt ngược thứ tự vẽ: nút vẽ sau (nằm trên trong Stack) và sâu hơn được ưu tiên.
    let mut best_exact: Option<&'a Target<A>> = None;
    let mut best_expanded: Option<(&'a Target<A>, f32)> = None;

    for t in tree.targets.iter().rev() {
        if !t.has_pointer_action() {
            continue;
        }
        if let Some(c) = t.clip
            && (!rect_contains(c, x, y) || rect_intersect(t.rect, c).is_none())
        {
            continue;
        }
        if rect_contains(t.rect, x, y) {
            let replace = match best_exact {
                None => true,
                Some(prev) => t.depth > prev.depth,
            };
            if replace {
                best_exact = Some(t);
            }
            continue;
        }
        if t.instant_tip { continue; }
        let exp = expanded_rect(t.rect);
        if rect_contains(exp, x, y) {
            let cx = t.rect.x + t.rect.w * 0.5;
            let cy = t.rect.y + t.rect.h * 0.5;
            let dist_sq = (x - cx) * (x - cx) + (y - cy) * (y - cy);
            let replace = match best_expanded {
                None => true,
                Some((prev, prev_d)) => {
                    t.depth > prev.depth || (t.depth == prev.depth && dist_sq < prev_d)
                }
            };
            if replace {
                best_expanded = Some((t, dist_sq));
            }
        }
    }

    best_exact.or_else(|| best_expanded.map(|(t, _)| t))
}

/// Nút sâu nhất chứa `(x, y)` mà `want` nhận, kể cả khi trên nó còn nút con khác.
pub fn holding<A>(tree: &HitTree<A>, x: f32, y: f32, want: impl Fn(&Target<A>) -> bool) -> Option<&Target<A>> {
    let seen = |t: &&Target<A>| rect_contains(t.rect, x, y) && t.clip.is_none_or(|c| rect_contains(c, x, y));
    tree.targets.iter().filter(|t| want(t)).filter(seen).max_by_key(|t| t.depth)
}

pub(crate) fn grip_at<A>(tree: &HitTree<A>, scrolls: &HashMap<Key, f32>, x: f32, y: f32) -> Option<(Key, f32)> {
    let t = at_wheel(tree, x, y)?;
    if !rect_contains(t.rect, x, y) { return None; }
    let key = t.scroll_key?;
    let dx = t.rect.x + t.rect.w - x;
    if t.scroll_max <= 0. || t.rect.h <= 22. || dx > 10. { return None; }
    let h = grip_height(t.rect.h, t.scroll_max);
    let pos = scrolls.get(&key).copied().unwrap_or(0.) / t.scroll_max;
    let offset = y - t.rect.y - pos * (t.rect.h - h);
    let inside = (0.0..=h).contains(&offset);
    if !(inside && (3.0..=6.).contains(&dx)) && at(tree, x, y).is_some() { return None; }
    Some((key, if inside { offset } else { h / 2. }))
}

/// Tìm nút sâu nhất nhận cuộn chuột (`wheel` hoặc `scroll`) tại `(x, y)`.
pub fn at_wheel<'a, A>(tree: &'a HitTree<A>, x: f32, y: f32) -> Option<&'a Target<A>> {
    let mut best: Option<&'a Target<A>> = None;
    for t in tree.targets.iter().rev() {
        if t.wheel.is_none() && t.scroll_key.is_none() {
            continue;
        }
        if let Some(c) = t.clip
            && (!rect_contains(c, x, y) || rect_intersect(t.rect, c).is_none())
        {
            continue;
        }
        if rect_contains(t.rect, x, y) {
            let replace = match best {
                None => true,
                Some(prev) => t.depth > prev.depth,
            };
            if replace {
                best = Some(t);
            }
        }
    }
    if let Some(crate::node::Wheel::Scroll(key)) = &best?.wheel {
        return tree.targets.iter().find(|t| t.scroll_key == Some(*key));
    }
    best
}

/// Tìm nút sâu nhất nhận thả (`accept`) tại `(x, y)`.
pub fn at_accept<'a, A>(tree: &'a HitTree<A>, x: f32, y: f32) -> Option<&'a Target<A>> {
    let mut best: Option<&'a Target<A>> = None;
    for t in tree.targets.iter().rev() {
        if t.accept.is_none() {
            continue;
        }
        if let Some(c) = t.clip
            && (!rect_contains(c, x, y) || rect_intersect(t.rect, c).is_none())
        {
            continue;
        }
        if rect_contains(t.rect, x, y) {
            let replace = match best {
                None => true,
                Some(prev) => t.depth > prev.depth,
            };
            if replace {
                best = Some(t);
            }
        }
    }
    best
}

/// Danh sách chỉ số các nút nhận tiêu điểm bàn phím theo thứ tự duyệt cây.
pub fn focusables<A>(tree: &HitTree<A>) -> Vec<usize> {
    tree.targets
        .iter()
        .enumerate()
        .filter(|(_, t)| t.is_focusable() && visible_in_clip(t.rect, t.clip))
        .map(|(i, _)| i)
        .collect()
}

/// `Tab` / `Shift+Tab` đi lần lượt qua các nút.
pub fn next_tab<A>(tree: &HitTree<A>, current: Option<usize>, reverse: bool) -> Option<usize> {
    let list = focusables(tree);
    if list.is_empty() {
        return None;
    }
    let Some(cur) = current else {
        return Some(if reverse {
            *list.last().unwrap()
        } else {
            list[0]
        });
    };
    let Some(pos) = list.iter().position(|&id| id == cur) else {
        return Some(list[0]);
    };
    let next_pos = if reverse {
        if pos == 0 { list.len() - 1 } else { pos - 1 }
    } else {
        (pos + 1) % list.len()
    };
    Some(list[next_pos])
}

/// Phím mũi tên đi tới nút gần nhất theo hướng `dir`.
pub fn next_arrow<A>(tree: &HitTree<A>, current: Option<usize>, dir: Dir) -> Option<usize> {
    let list = focusables(tree);
    if list.is_empty() {
        return None;
    }
    let Some(cur_id) = current else {
        return Some(list[0]);
    };
    let Some(cur) = tree.targets.get(cur_id) else {
        return Some(list[0]);
    };
    let cx = cur.rect.x + cur.rect.w * 0.5;
    let cy = cur.rect.y + cur.rect.h * 0.5;

    let mut best: Option<(usize, f32)> = None;
    for &id in &list {
        if id == cur_id {
            continue;
        }
        let cand = &tree.targets[id];
        let nx = cand.rect.x + cand.rect.w * 0.5;
        let ny = cand.rect.y + cand.rect.h * 0.5;
        let dx = nx - cx;
        let dy = ny - cy;

        let (primary, secondary) = match dir {
            Dir::Right if dx > 0.5 => (dx, dy.abs()),
            Dir::Left if dx < -0.5 => (-dx, dy.abs()),
            Dir::Down if dy > 0.5 => (dy, dx.abs()),
            Dir::Up if dy < -0.5 => (-dy, dx.abs()),
            _ => continue,
        };
        let score = primary + secondary * 2.5;
        if best.is_none_or(|(_, s)| score < s) {
            best = Some((id, score));
        }
    }
    best.map(|(id, _)| id).or(Some(cur_id))
}

/// Nhấn `Enter` vào nút đang chọn thì trả hành động bấm của nút đó.
pub fn activate<A: Clone>(tree: &HitTree<A>, current: usize) -> Option<A> {
    tree.targets
        .get(current)
        .and_then(|t| t.gesture(Gesture::Click))
        .cloned()
}

/// Ô trên Dock không có lớp riêng, thứ lún xuống khi nhấn là icon phóng to nằm trong nó.
fn zoomed<A>(n: &Node<A>) -> Option<Key> {
    match &n.kind {
        Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids) => {
            kids.iter().find_map(|k| k.zoom.and(k.key).or_else(|| zoomed(k)))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::layout;
    use crate::node::*;
    use crate::paint::Ink;

    #[test]
    fn hit_returns_deepest_interactive_node() {
        let ink = Ink::new().unwrap();
        let tree = row([
            Node::new(Kind::Space).size(40.0, 40.0).button("child", "child"),
        ])
        .pad(10.0, 10.0, 10.0, 10.0)
        .button("cha", "parent");
        let laid = layout(&ink, &tree, 200.0, 200.0);
        let h = build(&tree, &laid, (0.0, 0.0), &HashMap::new());

        let inner = at(&h, 30.0, 30.0).expect("phải trúng nút con");
        assert_eq!(inner.on[0].1, "child");

        let outer = at(&h, 4.0, 4.0).expect("phải trúng nút cha ở phần lề");
        assert_eq!(outer.on[0].1, "parent");
    }

    #[test]
    fn a_virtual_list_has_no_second_scrollbar() {
        let ink = Ink::new().unwrap();
        let list = |n: Node<&'static str>| col([n.size(100.0, 400.0)]).h(Len::Px(100.0)).scroll().key(Key(7), Motion::Jump);
        let own = list(Node::new(Kind::Space)).wheel(|_| "wheel");
        let native = list(Node::new(Kind::Space));
        assert_eq!(scroll_limit(&own, &layout(&ink, &own, 100.0, 100.0)), 0.0);
        assert_eq!(scroll_limit(&native, &layout(&ink, &native, 100.0, 100.0)), 300.0);
    }

    #[test]
    fn an_overlay_wins_over_deeper_rows_behind_it() {
        let ink = Ink::new().unwrap();
        let cell = || Node::new(Kind::Space).size(100.0, 40.0).button("dòng", "row");
        let menu = || Node::new(Kind::Space).size(100.0, 40.0).button("menu", "menu");
        let tree = stack([col([row([row([cell()])])]), stack([menu()]).over()]);
        let laid = layout(&ink, &tree, 200.0, 200.0);
        let h = build(&tree, &laid, (0.0, 0.0), &HashMap::new());
        assert_eq!(at(&h, 50.0, 20.0).map(|t| t.on[0].1), Some("menu"));
    }

    #[test]
    fn hit_expands_small_target_to_at_least_28px() {
        let ink = Ink::new().unwrap();
        let tree = row([
            Node::new(Kind::Space).size(12.0, 12.0).button("small", "small"),
        ])
        .pad(20.0, 20.0, 20.0, 20.0);
        let laid = layout(&ink, &tree, 200.0, 200.0);
        let h = build(&tree, &laid, (0.0, 0.0), &HashMap::new());

        // Nút ở [20..32, 20..32], tâm (26, 26), nới 28x28 thành [12..40, 12..40].
        assert_eq!(at(&h, 14.0, 26.0).map(|t| t.on[0].1), Some("small"));
        assert_eq!(at(&h, 38.0, 26.0).map(|t| t.on[0].1), Some("small"));
        assert!(at(&h, 8.0, 26.0).is_none());
    }

    #[test]
    fn hit_ignores_child_outside_scroll_viewport() {
        let ink = Ink::new().unwrap();
        let k = Key::of("list");
        let items: Vec<Node<&'static str>> = vec![
            Node::new(Kind::Space).size(100.0, 40.0).button("1", "one"),
            Node::new(Kind::Space).size(100.0, 40.0).button("2", "two"),
            Node::new(Kind::Space).size(100.0, 40.0).button("3", "three"),
        ];
        let tree = col(items).scroll().max_h(50.0).key(k, Motion::Slide);
        let laid = layout(&ink, &tree, 200.0, 200.0);
        let h = build(&tree, &laid, (0.0, 0.0), &HashMap::new());

        assert_eq!(at(&h, 50.0, 20.0).map(|t| t.on[0].1), Some("one"));
        // Mục thứ 3 nằm ở y=[80..120], ngoài vùng cuộn max_h=50.
        assert!(at(&h, 50.0, 95.0).is_none());

        // Cuộn xuống 70 px thì mục thứ 3 đi vào vùng nhìn thấy [10..50].
        let mut scrolls = HashMap::new();
        scrolls.insert(k, 70.0);
        let h2 = build(&tree, &laid, (0.0, 0.0), &scrolls);
        assert_eq!(at(&h2, 50.0, 25.0).map(|t| t.on[0].1), Some("three"));
        assert!(at(&h2, 50.0, 60.0).is_none());
    }

    #[test]
    fn keyboard_arrows_tab_and_enter_navigate_buttons() {
        let ink = Ink::new().unwrap();
        let grid = col([
            row([
                Node::new(Kind::Space).size(60.0, 32.0).button("A", "a"),
                Node::new(Kind::Space).size(60.0, 32.0).button("B", "b"),
            ])
            .gap(10.0),
            row([
                Node::new(Kind::Space).size(60.0, 32.0).button("C", "c"),
                Node::new(Kind::Space).size(60.0, 32.0).button("D", "d"),
            ])
            .gap(10.0),
        ])
        .gap(10.0);
        let laid = layout(&ink, &grid, 300.0, 200.0);
        let h = build(&grid, &laid, (0.0, 0.0), &HashMap::new());

        let f0 = next_tab(&h, None, false).expect("Tab chọn nút đầu tiên");
        assert_eq!(activate(&h, f0), Some("a"));
        let f1 = next_tab(&h, Some(f0), false).unwrap();
        assert_eq!(activate(&h, f1), Some("b"));
        let f2 = next_tab(&h, Some(f1), false).unwrap();
        assert_eq!(activate(&h, f2), Some("c"));
        let back = next_tab(&h, Some(f0), true).unwrap();
        assert_eq!(activate(&h, back), Some("d"));

        // Mũi tên từ A sang phải -> B, từ A xuống dưới -> C, từ B xuống dưới -> D, từ D lên -> B.
        let right = next_arrow(&h, Some(f0), Dir::Right).unwrap();
        assert_eq!(activate(&h, right), Some("b"));
        let down = next_arrow(&h, Some(f0), Dir::Down).unwrap();
        assert_eq!(activate(&h, down), Some("c"));
        let down_right = next_arrow(&h, Some(right), Dir::Down).unwrap();
        assert_eq!(activate(&h, down_right), Some("d"));
        let up_back = next_arrow(&h, Some(down_right), Dir::Up).unwrap();
        assert_eq!(activate(&h, up_back), Some("b"));
    }

    #[test]
    fn holding_picks_nested_app_sort_over_enclosing_cluster_sort() {
        use pilune_core::msg::Sorted;
        #[derive(Clone, Copy, Debug, PartialEq)]
        enum A {
            Cluster(u64, Sorted),
            App(u64, Sorted),
        }
        let ink = Ink::new().unwrap();
        let logo = Node::new(Kind::Space).size(31.0, 34.0);
        let app1 = Node::new(Kind::Space).size(31.0, 34.0).sort_in(1, 11, Some(A::App));
        let island = row([logo, app1]).pad(6.0, 0.0, 6.0, 0.0).sort(99, Some(A::Cluster));
        let laid = layout(&ink, &island, 200.0, 40.0);
        let h = build(&island, &laid, (0.0, 0.0), &HashMap::new());
        let movable = |t: &Target<A>| t.sort.as_ref().is_some_and(|s| s.make.is_some());

        // Phần lề trống và logo Windows trả về nhóm cụm (0, id 99).
        let at_pad = holding(&h, 3.0, 17.0, movable).unwrap().sort.as_ref().unwrap();
        assert_eq!((at_pad.group, at_pad.id), (0, 99));
        let at_logo = holding(&h, 20.0, 17.0, movable).unwrap().sort.as_ref().unwrap();
        assert_eq!((at_logo.group, at_logo.id), (0, 99));

        // Icon app trả về nhóm app (1, id 11).
        let at_app = holding(&h, 50.0, 17.0, movable).unwrap().sort.as_ref().unwrap();
        assert_eq!((at_app.group, at_app.id), (1, 11));
    }
}
