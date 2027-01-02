//! Dựng lớp phủ chụp màn hình: nền tối, vùng sáng đang chọn, kích thước vùng, kính lúp từ `picker.rs`
//! và thanh công cụ vẽ chú thích ngay dưới vùng chọn.

use pilune_core::{t, tf};
use std::collections::HashMap;

use pilune_core::color::{BAD, BLACK, Color, MUTED, WHITE, mix_color};
use pilune_core::data::{Bitmap, Rect};
use pilune_core::msg::Action;
use pilune_core::record::Extras;
use pilune_core::snap::{
    Editor, MonitorShot, OcrLayout, PALETTE, Phase, SelectionState, StrokeSize, TextSelection, ToolKind,
    crop_virtual, draw_polyline, qr_hidden_char, rect_intersect, render_annotated, safe_qr_url, sample_loupe,
};
use pilune_platform::{picker, snap::QrHit};
use pilune_ui::hit::{self, HitTree};
use pilune_ui::node::{Align, Gesture, Key, Kind, Len, Motion, Node, TextStyle, col, icon, row, text};
use pilune_ui::{Ink, layout, paint};

use super::picker as picker_view;

const DARK: Color = Color::rgb(0x18181b);
const SURFACE: Color = Color::rgb(0x232329);
const HOVER: Color = WHITE.alpha(0.14);
const ACTIVE_BG: Color = WHITE.alpha(0.2);

/// Các nút trên thanh công cụ vẽ chú thích.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolbarCmd {
    Tool(ToolKind),
    Color(usize),
    Stroke(StrokeSize),
    Undo,
    Redo,
    Copy,
    Save,
    Ocr,
    Qr,
    CopySelection,
    CopyAll,
    SelectAll,
    OpenLink,
    NextQr,
    ExitScan,
    Pin,
    Cancel,
    /// From a picture to a video of the same area, and back.
    Video,
    Record,
    Sound,
    Microphone,
    Pointer,
}

/// What lies below the chosen area.
#[derive(Clone, Copy)]
pub enum Bar<'a> {
    /// A picture from the history has no place on the screen that could be recorded.
    Draw { record: bool },
    Scan(&'a Scan, Option<&'a str>),
    Video(Extras),
}

/// Vùng bấm của thanh công cụ theo toạ độ màn hình ảo (pixel thật).
pub struct ToolbarHit {
    pub rect: Rect,
    pub tree: HitTree<ToolbarCmd>,
    pub scale: f32,
}

impl ToolbarHit {
    pub fn contains(&self, vx: i32, vy: i32) -> bool {
        vx >= self.rect.x && vx < self.rect.x + self.rect.w && vy >= self.rect.y && vy < self.rect.y + self.rect.h
    }

    pub fn hit_at(&self, vx: i32, vy: i32) -> Option<ToolbarCmd> {
        if !self.contains(vx, vy) {
            return None;
        }
        let lx = (vx - self.rect.x) as f32 / self.scale;
        let ly = (vy - self.rect.y) as f32 / self.scale;
        hit::at(&self.tree, lx, ly)?.gesture(Gesture::Click).copied()
    }
}

/// Nhãn kích thước vùng đang chọn, ví dụ `640 × 360`.
pub fn size_badge(w: i32, h: i32) -> Node<Action> {
    row([text(format!("{w} × {h}"), 13.0, 600).color(WHITE)])
        .h(Len::Px(26.0))
        .pad(10.0, 0.0, 10.0, 0.0)
        .bg(DARK.alpha(0.92))
        .radius(8.0)
        .center()
        .key(Key::of("snap-size"), Motion::Jump)
}

/// Dải hướng dẫn ngắn ở mép trên trong lúc chọn vùng.
pub fn hint_badge(video: bool) -> Node<Action> {
    let title = if video { t!("Kéo chọn vùng quay", "Drag to select the area to record") } else { t!("Kéo chọn vùng", "Drag to select") };
    row([
        text(title, 13.0, 600).color(WHITE),
        text(t!("· Bấm chọn cửa sổ · F cả màn hình · Esc thôi", "· Click window · F full screen · Esc cancel"), 13.0, 500).color(MUTED),
    ])
    .gap(6.0)
    .h(Len::Px(32.0))
    .pad(14.0, 0.0, 14.0, 0.0)
    .bg(DARK.alpha(0.92))
    .radius(16.0)
    .align(Align::Center)
    .key(Key::of("snap-hint"), Motion::Jump)
}

fn tool_icon(t: ToolKind) -> &'static str {
    match t {
        ToolKind::Arrow => "f-arrow-up",
        ToolKind::Rect => "f-window",
        ToolKind::Pen => "f-eyedropper",
        ToolKind::Text => "f-text-t",
        ToolKind::Number => "f-number-symbol",
        ToolKind::Mosaic => "f-grid",
        ToolKind::Highlighter => "f-color",
    }
}

fn divider() -> Node<ToolbarCmd> {
    Node::new(Kind::Space).size(1.0, 20.0).bg(WHITE.alpha(0.14))
}

// Thanh chụp luôn có nền tối, kể cả khi giao diện sáng dùng màu nhấn đậm.
fn toolbar_accent(accent: Color) -> Color {
    if pilune_core::look::contrast_ratio(accent, DARK) < 4.5 {
        mix_color(accent, WHITE, 0.58)
    } else {
        accent
    }
}

fn action_button(
    ic: &'static str, label: &str, cmd: ToolbarCmd, primary: bool, accent: Color, hovered: Option<ToolbarCmd>,
) -> Node<ToolbarCmd> {
    let bg = if primary {
        if hovered == Some(cmd) { accent.alpha(0.88) } else { accent }
    } else if hovered == Some(cmd) {
        ACTIVE_BG
    } else {
        SURFACE
    };
    let fg = if primary { BLACK } else { WHITE };
    row([icon(ic, 14.0).color(fg), text(label, 12.5, 600).color(fg)])
        .gap(5.0)
        .h(Len::Px(30.0))
        .pad(10.0, 0.0, 10.0, 0.0)
        .center()
        .bg(bg)
        .radius(8.0)
        .button(label, cmd)
}

/// Thanh công cụ nổi ngay dưới vùng chọn: bảy công cụ vẽ, hoàn tác/làm lại, nút xuất, sáu màu và ba nét.
pub fn toolbar(editor: &Editor, accent: Color, hovered: Option<ToolbarCmd>, record: bool) -> Node<ToolbarCmd> {
    let accent = toolbar_accent(accent);
    let icon_btn = |name: &'static str, label: &str, cmd: ToolbarCmd, active: bool, enabled: bool| {
        let bg = if active {
            accent.alpha(0.28)
        } else if hovered == Some(cmd) && enabled {
            HOVER
        } else {
            WHITE.alpha(0.0)
        };
        let fg = if !enabled {
            MUTED.alpha(0.45)
        } else if active {
            accent
        } else {
            WHITE
        };
        let node = row([icon(name, 16.0).color(fg)])
            .size(30.0, 30.0)
            .center()
            .bg(bg)
            .radius(8.0);
        if enabled { node.button(label, cmd) } else { node }
    };

    let pill_btn = |ic, label: &str, cmd, primary| action_button(ic, label, cmd, primary, accent, hovered);

    // Hàng trên: 7 công cụ vẽ | Hoàn tác / Làm lại | Chép, Lưu, Lấy chữ, Quét QR, Ghim, Thôi.
    let mut top: Vec<Node<ToolbarCmd>> = ToolKind::ALL
        .into_iter()
        .map(|t| icon_btn(tool_icon(t), t.name(), ToolbarCmd::Tool(t), editor.tool == t, true))
        .collect();
    top.push(divider());
    top.push(icon_btn("f-previous", t!("Hoàn tác (Ctrl+Z)", "Undo (Ctrl+Z)"), ToolbarCmd::Undo, false, editor.can_undo()));
    top.push(icon_btn("f-next", t!("Làm lại (Ctrl+Y)", "Redo (Ctrl+Y)"), ToolbarCmd::Redo, false, editor.can_redo()));
    top.push(divider());
    top.push(pill_btn("f-copy", t!("Chép", "Copy"), ToolbarCmd::Copy, true));
    top.push(pill_btn("f-arrow-download", t!("Lưu", "Save"), ToolbarCmd::Save, false));
    top.push(pill_btn("f-document", t!("Lấy chữ", "Get text"), ToolbarCmd::Ocr, false));
    top.push(pill_btn("f-grid", t!("Quét QR", "Scan QR"), ToolbarCmd::Qr, false));
    top.push(pill_btn("f-pin", t!("Ghim", "Pin"), ToolbarCmd::Pin, false));
    if record {
        top.push(pill_btn("f-video", t!("Quay", "Record", "screen"), ToolbarCmd::Video, false));
    }
    top.push(icon_btn("f-dismiss", t!("Thôi (Esc)", "Cancel (Esc)"), ToolbarCmd::Cancel, false, true));

    // Hàng dưới: 6 màu | 3 cỡ nét | tên công cụ đang chọn.
    let mut bottom: Vec<Node<ToolbarCmd>> = PALETTE
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            let selected = editor.color_idx == i;
            let cmd = ToolbarCmd::Color(i);
            let ring_bg = if selected {
                WHITE.alpha(0.9)
            } else if hovered == Some(cmd) {
                WHITE.alpha(0.35)
            } else {
                WHITE.alpha(0.14)
            };
            let dot = Node::new(Kind::Space).size(16.0, 16.0).bg(c).radius(8.0);
            let rim = row([dot]).size(20.0, 20.0).center().bg(ring_bg).radius(10.0);
            row([rim]).size(28.0, 28.0).center().radius(8.0).button(tf!("Màu {}", "Color {}", i + 1), cmd)
        })
        .collect();
    bottom.push(divider());
    for (sz, diam, label) in [
        (StrokeSize::Thin, 6.0_f32, t!("Nét mảnh", "Thin")),
        (StrokeSize::Medium, 10.0_f32, t!("Nét vừa", "Medium")),
        (StrokeSize::Thick, 14.0_f32, t!("Nét đậm", "Thick")),
    ] {
        let selected = editor.stroke == sz;
        let cmd = ToolbarCmd::Stroke(sz);
        let bg = if selected {
            accent.alpha(0.28)
        } else if hovered == Some(cmd) {
            HOVER
        } else {
            WHITE.alpha(0.0)
        };
        let dot = Node::new(Kind::Space)
            .size(diam, diam)
            .bg(if selected { accent } else { WHITE })
            .radius(diam * 0.5);
        bottom.push(row([dot]).size(28.0, 28.0).center().bg(bg).radius(8.0).button(label, cmd));
    }
    bottom.push(divider());
    let mode_text = if editor.typing.is_some() {
        t!("Đang gõ chữ · Enter xong · Esc huỷ", "Typing · Enter done · Esc cancel")
    } else {
        editor.tool.name()
    };
    bottom.push(text(mode_text, 12.5, 500).color(MUTED));

    col([
        row(top).gap(4.0).align(Align::Center),
        row(bottom).gap(4.0).align(Align::Center),
    ])
    .gap(6.0)
    .pad(10.0, 8.0, 10.0, 8.0)
    .bg(DARK.alpha(0.95))
    .radius(14.0)
    .key(Key::of("snap-toolbar"), Motion::Jump)
}

fn video_bar(extras: Extras, hovered: Option<ToolbarCmd>) -> Node<ToolbarCmd> {
    let plain = |image: &'static str, label: &str, cmd: ToolbarCmd| {
        row([icon(image, 16.0).color(WHITE)]).size(30.0, 30.0).center().radius(8.0)
            .bg(if hovered == Some(cmd) { HOVER } else { WHITE.alpha(0.0) })
            .button(label, cmd).tip(label)
    };
    let choice = |image: &'static str, label: &str, cmd: ToolbarCmd, on: bool| {
        let bg = WHITE.alpha(if on { 0.18 } else { 0.0 } + if hovered == Some(cmd) { 0.08 } else { 0.0 });
        let color = if on { WHITE } else { MUTED };
        row([icon(image, 15.0).color(color), text(label, 12.5, 600).color(color)])
            .gap(6.0).h(Len::Px(30.0)).pad(10.0, 0.0, 10.0, 0.0).center().bg(bg).radius(8.0)
            .button(label, cmd)
    };
    let dot = Node::new(Kind::Space).size(10.0, 10.0).bg(WHITE).radius(5.0);
    let record = row([dot, text(t!("Bắt đầu quay", "Start recording"), 12.5, 650).color(WHITE)])
        .gap(7.0).h(Len::Px(30.0)).pad(11.0, 0.0, 12.0, 0.0).center().radius(8.0)
        .bg(mix_color(BAD, BLACK, if hovered == Some(ToolbarCmd::Record) { 0.14 } else { 0.24 }))
        .button(t!("Bắt đầu quay", "Start recording"), ToolbarCmd::Record);
    row([
        record,
        divider(),
        choice(if extras.sound { "f-speaker-2" } else { "f-speaker-mute" }, t!("Âm thanh máy", "PC sound"), ToolbarCmd::Sound, extras.sound),
        choice(if extras.microphone { "f-mic" } else { "f-mic-off" }, t!("Micro", "Microphone"), ToolbarCmd::Microphone, extras.microphone),
        choice("f-cursor", t!("Con trỏ", "Pointer"), ToolbarCmd::Pointer, extras.pointer),
        divider(),
        plain("f-screenshot", t!("Chụp màn hình", "Screenshot"), ToolbarCmd::Video),
        plain("f-dismiss", t!("Thôi (Esc)", "Cancel (Esc)"), ToolbarCmd::Cancel),
    ])
    .gap(5.0)
    .pad(10.0, 8.0, 10.0, 8.0)
    .align(Align::Center)
    .bg(DARK.alpha(0.97))
    .radius(14.0)
    .key(Key::of("snap-video"), Motion::Jump)
}

/// Chỉ dùng khi xem ảnh gốc. Không ghi lớp đánh dấu vào ảnh xuất.
pub enum Scan {
    Message(String),
    Text { layout: OcrLayout, selection: Option<TextSelection>, full: String },
    Qr { hits: Vec<QrHit>, active: usize },
}

fn scan_bar(scan: &Scan, notice: Option<&str>, accent: Color, hovered: Option<ToolbarCmd>, width: f32) -> Node<ToolbarCmd> {
    let accent = toolbar_accent(accent);
    let button = |ic, label: &str, cmd, primary| action_button(ic, label, cmd, primary, accent, hovered);
    let mut actions = Vec::new();
    let mut rows = Vec::new();
    match scan {
        Scan::Message(message) => actions.push(text(message, 13.0, 500).color(WHITE)),
        Scan::Text { selection, .. } => {
            let hint = t!("Kéo để chọn · Nhấp đúp chọn dòng", "Drag to select · Double-click for a line");
            rows.push(text(notice.unwrap_or(hint), 12.5, 500).color(if notice.is_some() { accent } else { MUTED }));
            if selection.is_some() {
                actions.push(button("f-copy", t!("Chép phần chọn", "Copy selected"), ToolbarCmd::CopySelection, true));
            }
            actions.push(button("f-copy", t!("Chép tất cả", "Copy all"), ToolbarCmd::CopyAll, selection.is_none()));
        }
        Scan::Qr { hits, active } => {
            if let Some(hit) = hits.get(*active) {
                let label: String = hit.text.chars().map(|c| if qr_hidden_char(c) { '�' } else { c }).collect();
                let style = TextStyle { lines: 2, ..TextStyle::new(13.0, 500) };
                rows.push(Node::new(Kind::Text(label, style)).w(Len::Px((width - 24.0).clamp(150.0, 412.0))).color(WHITE));
                if hits.len() > 1 {
                    let index = format!("{}/{}", active + 1, hits.len());
                    actions.push(button("f-next", &index, ToolbarCmd::NextQr, false));
                }
                actions.push(button("f-copy", t!("Chép", "Copy"), ToolbarCmd::CopySelection, true));
                if safe_qr_url(&hit.text).is_some() {
                    actions.push(button("f-open", t!("Mở liên kết", "Open link"), ToolbarCmd::OpenLink, false));
                }
                if let Some(status) = notice {
                    rows.push(text(status, 12.5, 500).color(accent));
                }
            }
        }
    }
    actions.push(button("f-dismiss", t!("Thoát (Esc)", "Exit (Esc)"), ToolbarCmd::ExitScan, false));
    // Wrap the controls before shrinking the entire toolbar on narrow displays.
    if width < 380.0 && actions.len() >= 3 {
        let second = actions.split_off(2);
        rows.push(row(actions).gap(5.0).align(Align::Center));
        actions = second;
    }
    rows.push(row(actions).gap(5.0).align(Align::Center));
    col(rows).gap(7.0).pad(12.0, 10.0, 12.0, 10.0).align(Align::Center)
        .bg(DARK.alpha(0.97)).radius(14.0)
}

fn mark_scan(bmp: &mut Bitmap, region: Rect, view: Rect, scan: &Scan, accent: Color, scale: f32) {
    let (ox, oy) = (region.x - view.x, region.y - view.y);
    match scan {
        Scan::Message(_) => {}
        Scan::Text { layout, selection, .. } => {
            for (index, word) in layout.words() {
                let rect = Rect { x: region.x + word.rect.x, y: region.y + word.rect.y, ..word.rect };
                let Some(r) = rect_intersect(view, rect) else { continue };
                let selected = selection.is_some_and(|s| s.contains(index));
                let alpha = if selected { 110_u16 } else { 32 };
                for y in r.y - view.y..r.y - view.y + r.h {
                    let i = (y as usize * bmp.w as usize + (r.x - view.x) as usize) * 4;
                    for p in bmp.px[i..i + r.w as usize * 4].as_chunks_mut::<4>().0 {
                        for (c, tint) in p.iter_mut().zip([accent.b, accent.g, accent.r]) {
                            *c = ((u16::from(*c) * (256 - alpha) + u16::from(tint) * alpha) >> 8) as u8;
                        }
                    }
                }
                if selected {
                    stroke_rect(bmp, view, rect, accent, 1);
                }
            }
        }
        Scan::Qr { hits, active } => {
            for (i, hit) in hits.iter().enumerate() {
                let [a, b, c, d] = hit.quad.map(|(x, y)| (x + ox as f32, y + oy as f32));
                let path = [a, b, c, d, a];
                draw_polyline(bmp, &path, BLACK, 4.0 * scale);
                draw_polyline(bmp, &path, if i == *active { accent } else { WHITE }, 2.0 * scale);
            }
        }
    }
}

/// Dựng chữ tiếng Việt bằng DirectWrite (`pilune-ui`) thành ảnh BGRA nhân sẵn alpha để ghép lên ảnh xuất.
pub fn stamp_text(ink: &Ink, content: &str, size: f32, color: Color) -> Option<Bitmap> {
    if content.is_empty() {
        return None;
    }
    let style = TextStyle { lines: 8, line: 1.25, ..TextStyle::new(size, 650) };
    let node: Node<Action> = Node::new(Kind::Text(content.to_string(), style)).color(color);
    let laid = layout(ink, &node, 1200.0, 600.0);
    if laid.rect.w < 1.0 || laid.rect.h < 1.0 {
        return None;
    }
    Some(paint(ink, &node, &laid, 1.0))
}

/// Xuất ảnh vùng chọn đã vẽ trọn vẹn mọi chú thích và xoá dữ liệu gốc ở vùng làm mờ.
pub fn render_export(base: &Bitmap, editor: &Editor, ink: &Ink) -> Bitmap {
    let all = editor.all_annotations();
    render_annotated(base, &all, |s, sz, c| stamp_text(ink, s, sz, c))
}

/// Phủ ảnh BGRA nhân sẵn alpha (`src`, đầu ra của `pilune_ui::paint`) lên ảnh nền BGRA đục (`dst`).
pub fn alpha_blit(dst: &mut Bitmap, src: &Bitmap, dst_x: i32, dst_y: i32) {
    let dw = dst.w as i32;
    let dh = dst.h as i32;
    let sw = src.w as i32;
    let sh = src.h as i32;
    if dw <= 0 || dh <= 0 || sw <= 0 || sh <= 0 {
        return;
    }
    let x0 = dst_x.max(0);
    let y0 = dst_y.max(0);
    let x1 = (dst_x + sw).min(dw);
    let y1 = (dst_y + sh).min(dh);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    for y in y0..y1 {
        let sy = (y - dst_y) as usize;
        let dy = y as usize;
        for x in x0..x1 {
            let sx = (x - dst_x) as usize;
            let dx = x as usize;
            let si = (sy * src.w as usize + sx) * 4;
            let a = u32::from(src.px[si + 3]);
            if a == 0 {
                continue;
            }
            let di = (dy * dst.w as usize + dx) * 4;
            if a == 255 {
                dst.px[di..di + 3].copy_from_slice(&src.px[si..si + 3]);
                dst.px[di + 3] = 255;
            } else {
                let inv = 255 - a;
                for c in 0..3 {
                    let s = u32::from(src.px[si + c]);
                    let d = u32::from(dst.px[di + c]);
                    dst.px[di + c] = (s + (d * inv + 127) / 255).min(255) as u8;
                }
                dst.px[di + 3] = 255;
            }
        }
    }
}

/// Chép ảnh BGRA đục (`src`) vào `dst` tại `(dst_x, dst_y)`.
fn copy_opaque(dst: &mut Bitmap, src: &Bitmap, dst_x: i32, dst_y: i32) {
    let dw = dst.w as i32;
    let dh = dst.h as i32;
    let sw = src.w as i32;
    let sh = src.h as i32;
    let x0 = dst_x.max(0);
    let y0 = dst_y.max(0);
    let x1 = (dst_x + sw).min(dw);
    let y1 = (dst_y + sh).min(dh);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let row_bytes = ((x1 - x0) as usize) * 4;
    for y in y0..y1 {
        let sy = (y - dst_y) as usize;
        let dy = y as usize;
        let sx = (x0 - dst_x) as usize;
        let s_off = (sy * src.w as usize + sx) * 4;
        let d_off = (dy * dst.w as usize + x0 as usize) * 4;
        dst.px[d_off..d_off + row_bytes].copy_from_slice(&src.px[s_off..s_off + row_bytes]);
    }
}

/// Tô tối vùng nằm ngoài `lit` (nếu có) với độ phủ ~45%, làm vùng chọn nổi bật lên.
fn dim_outside(bmp: &mut Bitmap, view: Rect, lit: Option<Rect>) {
    let w = bmp.w as i32;
    let h = bmp.h as i32;
    let local = lit.and_then(|r| rect_intersect(r, view)).map(|r| Rect {
        x: r.x - view.x,
        y: r.y - view.y,
        w: r.w,
        h: r.h,
    });
    for y in 0..h {
        let row = (y as usize) * (bmp.w as usize) * 4;
        let in_y = local.is_some_and(|r| y >= r.y && y < r.y + r.h);
        if !in_y {
            for p in bmp.px[row..row + (bmp.w as usize) * 4].as_chunks_mut::<4>().0 {
                p[0] = ((u16::from(p[0]) * 140) >> 8) as u8;
                p[1] = ((u16::from(p[1]) * 140) >> 8) as u8;
                p[2] = ((u16::from(p[2]) * 140) >> 8) as u8;
            }
        } else if let Some(r) = local {
            let left_end = r.x.clamp(0, w) as usize;
            let right_start = (r.x + r.w).clamp(0, w) as usize;
            for p in bmp.px[row..row + left_end * 4].as_chunks_mut::<4>().0 {
                p[0] = ((u16::from(p[0]) * 140) >> 8) as u8;
                p[1] = ((u16::from(p[1]) * 140) >> 8) as u8;
                p[2] = ((u16::from(p[2]) * 140) >> 8) as u8;
            }
            for p in bmp.px[row + right_start * 4..row + (bmp.w as usize) * 4].as_chunks_mut::<4>().0 {
                p[0] = ((u16::from(p[0]) * 140) >> 8) as u8;
                p[1] = ((u16::from(p[1]) * 140) >> 8) as u8;
                p[2] = ((u16::from(p[2]) * 140) >> 8) as u8;
            }
        }
    }
}

/// Vẽ viền mảnh màu nhấn quanh hình chữ nhật chọn (toạ độ trong `view`).
fn stroke_rect(bmp: &mut Bitmap, view: Rect, rect: Rect, color: Color, thickness: i32) {
    let bw = bmp.w as i32;
    let bh = bmp.h as i32;
    let t = thickness.max(1);
    let x0 = rect.x - view.x;
    let y0 = rect.y - view.y;
    let x1 = x0 + rect.w;
    let y1 = y0 + rect.h;
    let bgr = [color.b, color.g, color.r, 255];

    let mut fill = |rx0: i32, ry0: i32, rx1: i32, ry1: i32| {
        let cx0 = rx0.clamp(0, bw);
        let cy0 = ry0.clamp(0, bh);
        let cx1 = rx1.clamp(0, bw);
        let cy1 = ry1.clamp(0, bh);
        for y in cy0..cy1 {
            let row = (y as usize) * (bmp.w as usize) * 4;
            for x in cx0..cx1 {
                let i = row + (x as usize) * 4;
                bmp.px[i..i + 4].copy_from_slice(&bgr);
            }
        }
    };
    fill(x0, y0, x1, y0 + t);
    fill(x0, y1 - t, x1, y1);
    fill(x0, y0, x0 + t, y1);
    fill(x1 - t, y0, x1, y1);
}

fn render_node<A>(ink: &Ink, node: &Node<A>, scale: f32) -> Bitmap {
    let laid = layout(ink, node, 1200.0, 400.0);
    paint(ink, node, &laid, scale)
}

/// Kết xuất khung lớp phủ khi đang chọn vùng.
pub fn compose_selection(
    shots: &[MonitorShot],
    sel: &SelectionState,
    ink: &Ink,
    accent: Color,
    view: Rect,
    scale: f32,
    video: bool,
) -> Bitmap {
    let accent = if video { BAD } else { accent };
    let mut bmp = crop_virtual(shots, view);
    let active = sel.active_rect();
    dim_outside(&mut bmp, view, active);

    let border_px = (2.0 * scale).round() as i32;
    if let Some(r) = active {
        stroke_rect(&mut bmp, view, r, accent, border_px);
        let badge = render_node(ink, &size_badge(r.w, r.h), scale);
        let pad = (8.0 * scale).round() as i32;
        let bx = (r.x - view.x).clamp(pad, (view.w - badge.w as i32 - pad).max(pad));
        let above = r.y - view.y - badge.h as i32 - pad;
        let by = if above >= pad { above } else { (r.y - view.y + pad).max(pad) };
        alpha_blit(&mut bmp, &badge, bx, by);
    }

    if sel.phase == Phase::Selecting {
        let (cx, cy) = sel.cursor;
        if cx >= view.x && cx < view.x + view.w && cy >= view.y && cy < view.y + view.h {
            let hint = render_node(ink, &hint_badge(video), scale);
            let hx = (view.w - hint.w as i32) / 2;
            let hy = (18.0 * scale).round() as i32;
            alpha_blit(&mut bmp, &hint, hx, hy);

            // Kính lúp dùng lại trực tiếp `view::picker::loupe` và `picker::middle`.
            let area = sample_loupe(shots, cx, cy, picker::SIDE);
            let loupe_node = picker_view::loupe(&area, picker::middle(&area));
            let loupe_bmp = render_node(ink, &loupe_node, scale);
            let away = (22.0 * scale).round() as i32;
            let lx_local = cx - view.x;
            let ly_local = cy - view.y;
            let lx = if lx_local + away + loupe_bmp.w as i32 > view.w {
                lx_local - away - loupe_bmp.w as i32
            } else {
                lx_local + away
            };
            let ly = if ly_local + away + loupe_bmp.h as i32 > view.h {
                ly_local - away - loupe_bmp.h as i32
            } else {
                ly_local + away
            };
            alpha_blit(&mut bmp, &loupe_bmp, lx, ly);
        }
    }

    bmp
}

/// Kết xuất khung lớp phủ khi đã chọn xong vùng và đang vẽ: vùng ảnh có chú thích trực tiếp,
/// nhãn kích thước và thanh công cụ nổi ngay dưới vùng chọn.
#[allow(clippy::too_many_arguments)]
pub fn compose_editing(
    shots: &[MonitorShot],
    region: Rect,
    annotated: &Bitmap,
    editor: &Editor,
    hovered: Option<ToolbarCmd>,
    ink: &Ink,
    accent: Color,
    view: Rect,
    scale: f32,
    place_toolbar: bool,
) -> (Bitmap, Option<ToolbarHit>) {
    compose_frame(shots, region, annotated, editor, hovered, ink, accent, view, scale, place_toolbar, Bar::Draw { record: true })
}

#[allow(clippy::too_many_arguments)]
pub fn compose_frame(
    shots: &[MonitorShot],
    region: Rect,
    annotated: &Bitmap,
    editor: &Editor,
    hovered: Option<ToolbarCmd>,
    ink: &Ink,
    accent: Color,
    view: Rect,
    scale: f32,
    place_toolbar: bool,
    bar: Bar,
) -> (Bitmap, Option<ToolbarHit>) {
    let accent = if matches!(bar, Bar::Video(_)) { BAD } else { accent };
    let mut bmp = crop_virtual(shots, view);
    dim_outside(&mut bmp, view, Some(region));
    copy_opaque(&mut bmp, annotated, region.x - view.x, region.y - view.y);

    // Nếu đang gõ chữ, hiện con trỏ nháy mảnh cuối chuỗi để người dùng biết chỗ đang nhập.
    if let Some(t) = &editor.typing {
        let w_px = stamp_text(ink, &t.content, t.size, t.color).map_or(0, |b| b.w as i32);
        let cx = region.x - view.x + t.x.round() as i32 + w_px + 2;
        let cy = region.y - view.y + t.y.round() as i32;
        let ch = (t.size * 1.2).round() as i32;
        let caret = Rect { x: view.x + cx, y: view.y + cy, w: 2, h: ch.max(14) };
        stroke_rect(&mut bmp, view, caret, t.color, 2);
    }

    let border_px = (2.0 * scale).round() as i32;
    stroke_rect(&mut bmp, view, region, accent, border_px);

    let pad = (8.0 * scale).round() as i32;
    if let Bar::Scan(scan, _) = bar {
        mark_scan(&mut bmp, region, view, scan, accent, scale);
    } else {
        let badge = render_node(ink, &size_badge(region.w, region.h), scale);
        let bx = (region.x - view.x).clamp(pad, (view.w - badge.w as i32 - pad).max(pad));
        let above = region.y - view.y - badge.h as i32 - pad;
        let by = if above >= pad { above } else { (region.y - view.y + pad).max(pad) };
        alpha_blit(&mut bmp, &badge, bx, by);
    }

    let mut hit_out = None;
    if place_toolbar {
        let tb_node = match bar {
            Bar::Scan(scan, notice) => scan_bar(scan, notice, accent, hovered, (view.w - 2 * pad) as f32 / scale),
            Bar::Draw { record } => toolbar(editor, accent, hovered, record),
            Bar::Video(extras) => video_bar(extras, hovered),
        };
        let tb_laid = layout(ink, &tb_node, 1200.0, 200.0);
        let scale = scale.min((view.w - 2 * pad).max(1) as f32 / tb_laid.rect.w.max(1.0));
        let tb_bmp = paint(ink, &tb_node, &tb_laid, scale);
        let tw = tb_bmp.w as i32;
        let th = tb_bmp.h as i32;
        let gap = (10.0 * scale).round() as i32;

        // Căn giữa ngay dưới vùng chọn; sát đáy màn hình thì lật lên trên hoặc đặt trong mép dưới.
        let center_x = region.x - view.x + (region.w - tw) / 2;
        let tx = center_x.clamp(pad, (view.w - tw - pad).max(pad));
        let below_y = region.y - view.y + region.h + gap;
        let above_y = region.y - view.y - th - gap;
        let ty = if below_y + th + pad <= view.h {
            below_y
        } else if above_y >= pad {
            above_y
        } else {
            (view.h - th - pad).max(pad)
        };
        alpha_blit(&mut bmp, &tb_bmp, tx, ty);

        let tree = hit::build(&tb_node, &tb_laid, (0.0, 0.0), &HashMap::new());
        hit_out = Some(ToolbarHit {
            rect: Rect { x: view.x + tx, y: view.y + ty, w: tw, h: th },
            tree,
            scale,
        });
    }

    (bmp, hit_out)
}
