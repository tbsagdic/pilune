//! Chụp màn hình: chọn vùng trên nhiều màn hình, vẽ chú thích, hoàn tác và lịch sử.

use crate::app::App;
use crate::color::Color;
use crate::data::{Bitmap, MonitorInfo, Ms, Pic, Rect, Unix, WindowId};
use crate::fmt;
use crate::msg::{Action, Effect, Sys};
use crate::pill::{FEEDBACK_MS, News};
use crate::widget::{Block, Button, Face, Glyph, Line};

/// Số điểm ảnh tối thiểu khi kéo mới coi là kéo chọn vùng thay vì bấm chọn cửa sổ.
const DRAG_THRESHOLD_PX: i32 = 4;

/// Tổ hợp phím do người dùng đặt trong `[screenshot] shortcut`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    pub vk: u16,
}

/// Đọc chuỗi phím tắt như `"Ctrl+Shift+S"`, `"Alt+F2"`, `"PrintScreen"`.
/// Phím chữ/số đơn lẻ không kèm phím phụ bị từ chối để tránh chặn lúc gõ.
pub fn parse_shortcut(text: &str) -> Option<Shortcut> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut win = false;
    let mut vk: Option<(u16, bool)> = None;

    for raw in trimmed.split('+') {
        let tok = raw.trim().to_ascii_lowercase();
        if tok.is_empty() {
            return None;
        }
        match tok.as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" | "menu" => alt = true,
            "shift" => shift = true,
            "win" | "super" | "meta" => win = true,
            _ => {
                if vk.is_some() {
                    return None;
                }
                vk = Some(parse_key_token(&tok)?);
            }
        }
    }
    let (code, standalone_ok) = vk?;
    // Leave layout and IME shortcuts to Windows.
    if code == 0x20 && (win || (ctrl && !alt)) {
        return None;
    }
    if !standalone_ok && !(ctrl || alt || win) {
        return None;
    }
    Some(Shortcut { ctrl, alt, shift, win, vk: code })
}

/// Trả `(virtual_key, cho_phep_khong_can_phim_phu)`.
fn parse_key_token(tok: &str) -> Option<(u16, bool)> {
    if tok.len() == 1 {
        let b = tok.as_bytes()[0];
        if b.is_ascii_lowercase() {
            return Some((u16::from(b.to_ascii_uppercase()), false));
        }
        if b.is_ascii_digit() {
            return Some((u16::from(b), false));
        }
    }
    if let Some(rest) = tok.strip_prefix('f')
        && let Ok(n) = rest.parse::<u16>()
        && (1..=24).contains(&n)
    {
        return Some((0x70 + n - 1, true));
    }
    match tok {
        "printscreen" | "prtsc" | "prtscn" | "snapshot" => Some((0x2C, true)),
        "insert" | "ins" => Some((0x2D, false)),
        "delete" | "del" => Some((0x2E, false)),
        "home" => Some((0x24, false)),
        "end" => Some((0x23, false)),
        "space" => Some((0x20, false)),
        "enter" | "return" => Some((0x0D, false)),
        "pageup" | "page_up" => Some((0x21, false)),
        "pagedown" | "page_down" => Some((0x22, false)),
        "left" => Some((0x25, false)),
        "up" => Some((0x26, false)),
        "right" => Some((0x27, false)),
        "down" => Some((0x28, false)),
        // Where a US keyboard has them.
        ";" => Some((0xBA, false)),
        "=" => Some((0xBB, false)),
        "," => Some((0xBC, false)),
        "-" => Some((0xBD, false)),
        "." => Some((0xBE, false)),
        "/" => Some((0xBF, false)),
        "`" => Some((0xC0, false)),
        "[" => Some((0xDB, false)),
        "\\" => Some((0xDC, false)),
        "]" => Some((0xDD, false)),
        "'" => Some((0xDE, false)),
        _ => None,
    }
}

/// Hộp chữ theo pixel của ảnh gốc. Giữ thứ tự đọc do OCR trả về, kể cả chữ từ phải sang trái.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OcrWordBox {
    pub text: String,
    pub rect: Rect,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OcrLineBox {
    pub rect: Rect,
    pub words: Vec<OcrWordBox>,
}

pub type WordIndex = (usize, usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextSelection {
    pub anchor: WordIndex,
    pub active: WordIndex,
}

impl TextSelection {
    pub fn word(index: WordIndex) -> Self {
        Self { anchor: index, active: index }
    }

    pub fn contains(self, index: WordIndex) -> bool {
        (self.anchor.min(self.active)..=self.anchor.max(self.active)).contains(&index)
    }
}

#[derive(Default, Debug)]
pub struct OcrLayout {
    pub lines: Vec<OcrLineBox>,
}

impl OcrLayout {
    pub fn words(&self) -> impl DoubleEndedIterator<Item = (WordIndex, &OcrWordBox)> {
        self.lines.iter().enumerate().flat_map(|(i, line)| {
            line.words.iter().enumerate().map(move |(j, word)| ((i, j), word))
        })
    }

    fn closest(&self, x: i32, y: i32) -> Option<(WordIndex, i64)> {
        self.words().filter(|(_, word)| word.rect.w > 0 && word.rect.h > 0).map(|(idx, word)| {
            let r = word.rect;
            let dx = i64::from(x) - i64::from(x.clamp(r.x, r.x + r.w - 1));
            let dy = i64::from(y) - i64::from(y.clamp(r.y, r.y + r.h - 1));
            (idx, dx * dx + dy * dy)
        }).min_by_key(|&(_, d)| d)
    }

    pub fn hit(&self, x: i32, y: i32) -> Option<WordIndex> {
        // Ưu tiên điểm nằm trong chữ, cho phép lệch tối đa ba pixel.
        self.closest(x, y).filter(|&(_, d)| d <= 9).map(|(idx, _)| idx)
    }

    pub fn nearest(&self, x: i32, y: i32) -> Option<WordIndex> {
        self.closest(x, y).map(|(idx, _)| idx)
    }

    pub fn select_line(&self, i: usize) -> Option<TextSelection> {
        let last = self.lines.get(i)?.words.len().checked_sub(1)?;
        Some(TextSelection { anchor: (i, 0), active: (i, last) })
    }

    pub fn select_all(&self) -> Option<TextSelection> {
        Some(TextSelection { anchor: self.words().next()?.0, active: self.words().next_back()?.0 })
    }

    pub fn extract(&self, selection: TextSelection) -> String {
        let mut text = String::new();
        let mut previous = None;
        for (idx, word) in self.words().filter(|(idx, _)| selection.contains(*idx)) {
            if let Some(line) = previous {
                if line != idx.0 {
                    text.push_str("\r\n");
                } else if !(text.ends_with(unspaced) && word.text.starts_with(unspaced)) {
                    text.push(' ');
                }
            }
            text.push_str(&word.text);
            previous = Some(idx.0);
        }
        text
    }
}

/// Chinese and Japanese put no space between words, but Windows OCR returns them as separate words.
fn unspaced(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}'
        | '\u{f900}'..='\u{faff}' | '\u{ff00}'..='\u{ff9f}')
}

/// Preserve lines even if Windows returned only some of the word boxes.
pub fn ocr_full_text(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == ' ' && result.ends_with(unspaced) && chars.peek().is_some_and(|&next| unspaced(next)) {
            continue;
        }
        result.push(c);
    }
    result
}

/// Không cho dữ liệu QR điều khiển hướng chữ hay ngắt dòng trong nhãn.
pub fn qr_hidden_char(c: char) -> bool {
    c.is_control() || matches!(c, '\u{00ad}' | '\u{034f}' | '\u{115f}' | '\u{1160}' | '\u{3164}' | '\u{ffa0}'
        | '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

/// Chỉ trao cho Shell URL web tường minh, không có thông tin đăng nhập hay ký tự đánh lừa.
pub fn safe_qr_url(text: &str) -> Option<&str> {
    let (scheme, rest) = text.split_once("://")?;
    if !(scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
        || text.chars().any(|c| qr_hidden_char(c) || c.is_whitespace() || matches!(c, '\\' | '"' | '<' | '>'))
    {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    let port = if let Some(addr) = authority.strip_prefix('[') {
        let (ip, tail) = addr.split_once(']')?;
        ip.parse::<std::net::Ipv6Addr>().ok()?;
        tail
    } else {
        let (host, tail) = authority.split_at(authority.find(':').unwrap_or(authority.len()));
        if host.strip_suffix('.').unwrap_or(host).split('.').any(|label| {
            label.is_empty() || !label.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_')
        }) {
            return None;
        }
        tail
    };
    if !port.is_empty() {
        let digits = port.strip_prefix(':')?;
        if !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse::<u16>().ok()?;
    }
    Some(text)
}

/// Ảnh đã đóng băng của một màn hình theo toạ độ pixel thật.
pub struct MonitorShot {
    pub info: MonitorInfo,
    pub bitmap: Bitmap,
}

/// Một cửa sổ thấy được trên màn hình, theo thứ tự từ trên xuống dưới (z-order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowBox {
    pub hwnd: WindowId,
    pub rect: Rect,
}

/// Giai đoạn của phiên chụp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Đang rê chuột hoặc kéo để chọn vùng.
    Selecting,
    /// Đã chốt vùng, sẵn sàng vẽ chú thích và xuất ảnh.
    Editing,
}

/// Hành động từ giao diện gửi cho `App`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Do {
    /// Mở lại một ảnh đã lưu trong lịch sử để vẽ tiếp.
    Reopen(String),
}

/// Việc `platform` / `app` cần làm cho tính năng chụp.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Rename(String,Option<String>),
    /// Freezes every display, then lets an area be chosen. True keeps the panel that was open in the picture.
    Start(bool),
    /// Mở lại ảnh từ đường dẫn lịch sử để vẽ.
    Reopen(String),
    /// Đọc lại danh sách 20 ảnh gần nhất từ `%LOCALAPPDATA%\Pilune\chup\`.
    LoadHistory,
}

// ---- Vẽ chú thích và hoàn tác ----

/// Sáu màu vẽ cố định: Đỏ, Vàng, Xanh lá, Xanh dương, Trắng, Đen.
pub const PALETTE: [Color; 6] = [
    Color::rgb(0xef4444),
    Color::rgb(0xfacc15),
    Color::rgb(0x22c55e),
    Color::rgb(0x3b82f6),
    Color::rgb(0xf8fafc),
    Color::rgb(0x18181b),
];

/// Bảy công cụ vẽ trực tiếp lên vùng chọn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolKind {
    #[default]
    Arrow,
    Rect,
    Pen,
    Text,
    Number,
    Mosaic,
    Highlighter,
}

impl ToolKind {
    pub const ALL: [ToolKind; 7] = [
        ToolKind::Arrow,
        ToolKind::Rect,
        ToolKind::Pen,
        ToolKind::Text,
        ToolKind::Number,
        ToolKind::Mosaic,
        ToolKind::Highlighter,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ToolKind::Arrow => crate::t!("Mũi tên", "Arrow"),
            ToolKind::Rect => crate::t!("Khung", "Box"),
            ToolKind::Pen => crate::t!("Bút", "Pen"),
            ToolKind::Text => crate::t!("Chữ", "Text"),
            ToolKind::Number => crate::t!("Số thứ tự", "Number"),
            ToolKind::Mosaic => crate::t!("Làm mờ", "Blur"),
            ToolKind::Highlighter => crate::t!("Bút dạ", "Marker"),
        }
    }
}

/// Ba cỡ nét vẽ.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StrokeSize {
    Thin,
    #[default]
    Medium,
    Thick,
}

impl StrokeSize {
    pub const ALL: [StrokeSize; 3] = [StrokeSize::Thin, StrokeSize::Medium, StrokeSize::Thick];

    pub fn line_width(self) -> f32 {
        match self {
            StrokeSize::Thin => 2.5,
            StrokeSize::Medium => 4.5,
            StrokeSize::Thick => 8.0,
        }
    }

    pub fn highlighter_width(self) -> f32 {
        match self {
            StrokeSize::Thin => 14.0,
            StrokeSize::Medium => 22.0,
            StrokeSize::Thick => 32.0,
        }
    }

    pub fn mosaic_block(self) -> u32 {
        match self {
            StrokeSize::Thin => 10,
            StrokeSize::Medium => 16,
            StrokeSize::Thick => 24,
        }
    }

    pub fn font_size(self) -> f32 {
        match self {
            StrokeSize::Thin => 18.0,
            StrokeSize::Medium => 24.0,
            StrokeSize::Thick => 34.0,
        }
    }

    pub fn number_radius(self) -> f32 {
        match self {
            StrokeSize::Thin => 13.0,
            StrokeSize::Medium => 17.0,
            StrokeSize::Thick => 22.0,
        }
    }
}

/// Một hình vẽ theo toạ độ pixel cục bộ của vùng đã cắt.
#[derive(Clone, Debug, PartialEq)]
pub enum Annotation {
    Arrow { from: (f32, f32), to: (f32, f32), color: Color, width: f32 },
    Rect { x: f32, y: f32, w: f32, h: f32, color: Color, width: f32 },
    Pen { points: Vec<(f32, f32)>, color: Color, width: f32 },
    Highlighter { points: Vec<(f32, f32)>, color: Color, width: f32 },
    Mosaic { x: f32, y: f32, w: f32, h: f32, block: u32 },
    Number { x: f32, y: f32, n: u32, color: Color, radius: f32 },
    Text { x: f32, y: f32, content: String, color: Color, size: f32 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextDraft {
    pub x: f32,
    pub y: f32,
    pub content: String,
    pub color: Color,
    pub size: f32,
}

/// Trạng thái vẽ và hoàn tác/làm lại (`Ctrl+Z`, `Ctrl+Y`).
#[derive(Clone, Debug, Default)]
pub struct Editor {
    pub tool: ToolKind,
    pub color_idx: usize,
    pub stroke: StrokeSize,
    pub items: Vec<Annotation>,
    pub undone: Vec<Annotation>,
    pub draft: Option<Annotation>,
    pub typing: Option<TextDraft>,
}

impl Editor {
    pub fn color(&self) -> Color {
        PALETTE[self.color_idx.min(PALETTE.len() - 1)]
    }

    pub fn can_undo(&self) -> bool {
        !self.items.is_empty() || self.draft.is_some() || self.typing.is_some()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    pub fn next_number(&self) -> u32 {
        self.items
            .iter()
            .filter_map(|a| match a {
                Annotation::Number { n, .. } => Some(*n),
                _ => None,
            })
            .max()
            .unwrap_or(0)
            + 1
    }

    pub fn pointer_down(&mut self, x: f32, y: f32) {
        if self.typing.is_some() {
            self.commit_text();
        }
        let color = self.color();
        match self.tool {
            ToolKind::Number => {
                let n = self.next_number();
                self.items.push(Annotation::Number {
                    x,
                    y,
                    n,
                    color,
                    radius: self.stroke.number_radius(),
                });
                self.undone.clear();
            }
            ToolKind::Text => {
                self.typing = Some(TextDraft {
                    x,
                    y,
                    content: String::new(),
                    color,
                    size: self.stroke.font_size(),
                });
            }
            ToolKind::Arrow => {
                self.draft = Some(Annotation::Arrow {
                    from: (x, y),
                    to: (x, y),
                    color,
                    width: self.stroke.line_width(),
                });
            }
            ToolKind::Rect => {
                self.draft = Some(Annotation::Rect {
                    x,
                    y,
                    w: 0.0,
                    h: 0.0,
                    color,
                    width: self.stroke.line_width(),
                });
            }
            ToolKind::Mosaic => {
                self.draft = Some(Annotation::Mosaic {
                    x,
                    y,
                    w: 0.0,
                    h: 0.0,
                    block: self.stroke.mosaic_block(),
                });
            }
            ToolKind::Pen => {
                self.draft = Some(Annotation::Pen {
                    points: vec![(x, y)],
                    color,
                    width: self.stroke.line_width(),
                });
            }
            ToolKind::Highlighter => {
                self.draft = Some(Annotation::Highlighter {
                    points: vec![(x, y)],
                    color,
                    width: self.stroke.highlighter_width(),
                });
            }
        }
    }

    pub fn pointer_move(&mut self, x: f32, y: f32) {
        let Some(draft) = &mut self.draft else { return };
        match draft {
            Annotation::Arrow { to, .. } => *to = (x, y),
            Annotation::Rect { x: ox, y: oy, w, h, .. } | Annotation::Mosaic { x: ox, y: oy, w, h, .. } => {
                *w = x - *ox;
                *h = y - *oy;
            }
            Annotation::Pen { points, .. } | Annotation::Highlighter { points, .. } => {
                if let Some(&(lx, ly)) = points.last()
                    && (x - lx).hypot(y - ly) < 1.5
                {
                    return;
                }
                points.push((x, y));
            }
            Annotation::Number { .. } | Annotation::Text { .. } => {}
        }
    }

    pub fn pointer_up(&mut self, x: f32, y: f32) {
        self.pointer_move(x, y);
        let Some(mut item) = self.draft.take() else { return };
        let valid = match &mut item {
            Annotation::Arrow { from, to, .. } => (to.0 - from.0).hypot(to.1 - from.1) >= 4.0,
            Annotation::Rect { x, y, w, h, .. } | Annotation::Mosaic { x, y, w, h, .. } => {
                if *w < 0.0 {
                    *x += *w;
                    *w = -*w;
                }
                if *h < 0.0 {
                    *y += *h;
                    *h = -*h;
                }
                *w >= 3.0 && *h >= 3.0
            }
            Annotation::Pen { points, .. } | Annotation::Highlighter { points, .. } => !points.is_empty(),
            Annotation::Number { .. } | Annotation::Text { .. } => true,
        };
        if valid {
            self.items.push(item);
            self.undone.clear();
        }
    }

    pub fn type_char(&mut self, ch: char) {
        if let Some(t) = &mut self.typing
            && !ch.is_control()
        {
            t.content.push(ch);
        }
    }

    pub fn backspace(&mut self) {
        if let Some(t) = &mut self.typing {
            t.content.pop();
        }
    }

    pub fn commit_text(&mut self) {
        if let Some(t) = self.typing.take() {
            let trimmed = t.content.trim_end();
            if !trimmed.is_empty() {
                self.items.push(Annotation::Text {
                    x: t.x,
                    y: t.y,
                    content: trimmed.to_string(),
                    color: t.color,
                    size: t.size,
                });
                self.undone.clear();
            }
        }
    }

    pub fn cancel_text(&mut self) {
        self.typing = None;
    }

    pub fn undo(&mut self) -> bool {
        if self.typing.take().is_some() || self.draft.take().is_some() {
            return true;
        }
        if let Some(last) = self.items.pop() {
            self.undone.push(last);
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.undone.pop() {
            self.items.push(next);
            true
        } else {
            false
        }
    }

    pub fn all_annotations(&self) -> Vec<Annotation> {
        let mut out = self.items.clone();
        if let Some(d) = &self.draft {
            out.push(normalize_box_annotation(d));
        }
        if let Some(t) = &self.typing
            && !t.content.is_empty()
        {
            out.push(Annotation::Text {
                x: t.x,
                y: t.y,
                content: t.content.clone(),
                color: t.color,
                size: t.size,
            });
        }
        out
    }
}

fn normalize_box_annotation(a: &Annotation) -> Annotation {
    let mut c = a.clone();
    if let Annotation::Rect { x, y, w, h, .. } | Annotation::Mosaic { x, y, w, h, .. } = &mut c {
        if *w < 0.0 {
            *x += *w;
            *w = -*w;
        }
        if *h < 0.0 {
            *y += *h;
            *h = -*h;
        }
    }
    c
}

/// Kết xuất toàn bộ hình vẽ (và xoá hẳn pixel gốc ở vùng làm mờ) lên bản sao của ảnh nền.
/// `stamp_text` cho phép tầng `app` vẽ chữ tiếng Việt bằng DirectWrite; nếu trả `None` sẽ dùng font điểm ảnh dự phòng.
pub fn render_annotated<F>(base: &Bitmap, items: &[Annotation], mut stamp_text: F) -> Bitmap
where
    F: FnMut(&str, f32, Color) -> Option<Bitmap>,
{
    let mut out = Bitmap { w: base.w, h: base.h, px: base.px.clone() };
    if out.w == 0 || out.h == 0 || out.px.len() < (out.w as usize) * (out.h as usize) * 4 {
        return out;
    }
    for item in items {
        match item {
            Annotation::Mosaic { x, y, w, h, block } => {
                apply_mosaic(&mut out, *x, *y, *w, *h, *block);
            }
            Annotation::Highlighter { points, color, width } => {
                draw_highlighter(&mut out, points, *color, *width);
            }
            Annotation::Rect { x, y, w, h, color, width } => {
                draw_rect_outline(&mut out, *x, *y, *w, *h, *color, *width);
            }
            Annotation::Pen { points, color, width } => {
                draw_polyline(&mut out, points, *color, *width);
            }
            Annotation::Arrow { from, to, color, width } => {
                draw_arrow(&mut out, *from, *to, *color, *width);
            }
            Annotation::Number { x, y, n, color, radius } => {
                draw_number(&mut out, *x, *y, *n, *color, *radius, &mut stamp_text);
            }
            Annotation::Text { x, y, content, color, size } => {
                draw_text(&mut out, *x, *y, content, *color, *size, &mut stamp_text);
            }
        }
    }
    out
}

pub fn render_annotated_plain(base: &Bitmap, items: &[Annotation]) -> Bitmap {
    render_annotated(base, items, |_, _, _| None)
}

fn blend_pixel(dst: &mut Bitmap, x: i32, y: i32, color: Color, alpha: f32) {
    if x < 0 || y < 0 || x >= dst.w as i32 || y >= dst.h as i32 || alpha <= 0.0 {
        return;
    }
    let a = alpha.clamp(0.0, 1.0);
    let i = ((y as usize) * (dst.w as usize) + (x as usize)) * 4;
    let inv = 1.0 - a;
    dst.px[i] = (f32::from(color.b) * a + f32::from(dst.px[i]) * inv).round().clamp(0.0, 255.0) as u8;
    dst.px[i + 1] = (f32::from(color.g) * a + f32::from(dst.px[i + 1]) * inv).round().clamp(0.0, 255.0) as u8;
    dst.px[i + 2] = (f32::from(color.r) * a + f32::from(dst.px[i + 2]) * inv).round().clamp(0.0, 255.0) as u8;
    dst.px[i + 3] = 255;
}

/// Blit ảnh BGRA nhân sẵn alpha (`stamp`) lên `dst` tại `(ox, oy)`.
fn blit_premul(dst: &mut Bitmap, stamp: &Bitmap, ox: i32, oy: i32) {
    let dw = dst.w as i32;
    let dh = dst.h as i32;
    let sw = stamp.w as i32;
    let sh = stamp.h as i32;
    let x0 = ox.max(0);
    let y0 = oy.max(0);
    let x1 = (ox + sw).min(dw);
    let y1 = (oy + sh).min(dh);
    for y in y0..y1 {
        let sy = (y - oy) as usize;
        let dy = y as usize;
        for x in x0..x1 {
            let sx = (x - ox) as usize;
            let dx = x as usize;
            let si = (sy * stamp.w as usize + sx) * 4;
            let a = u32::from(stamp.px[si + 3]);
            if a == 0 {
                continue;
            }
            let di = (dy * dst.w as usize + dx) * 4;
            let inv = 255 - a;
            for c in 0..3 {
                let s = u32::from(stamp.px[si + c]);
                let d = u32::from(dst.px[di + c]);
                dst.px[di + c] = (s + (d * inv + 127) / 255).min(255) as u8;
            }
            dst.px[di + 3] = 255;
        }
    }
}

/// Làm mờ ô vuông phá huỷ hoàn toàn dữ liệu pixel gốc bên trong từng khối `block × block`.
fn apply_mosaic(dst: &mut Bitmap, x: f32, y: f32, w: f32, h: f32, block: u32) {
    let bw = dst.w as i32;
    let bh = dst.h as i32;
    let x0 = x.floor().clamp(0.0, bw as f32) as i32;
    let y0 = y.floor().clamp(0.0, bh as f32) as i32;
    let x1 = (x + w).ceil().clamp(0.0, bw as f32) as i32;
    let y1 = (y + h).ceil().clamp(0.0, bh as f32) as i32;
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let step = block.max(4) as i32;
    let mut ty = y0;
    while ty < y1 {
        let by1 = (ty + step).min(y1);
        let mut tx = x0;
        while tx < x1 {
            let bx1 = (tx + step).min(x1);
            let mut sum = [0u64; 3];
            let mut count = 0u64;
            for py in ty..by1 {
                let row = (py as usize) * (dst.w as usize) * 4;
                for px in tx..bx1 {
                    let i = row + (px as usize) * 4;
                    sum[0] += u64::from(dst.px[i]);
                    sum[1] += u64::from(dst.px[i + 1]);
                    sum[2] += u64::from(dst.px[i + 2]);
                    count += 1;
                }
            }
            if let Some(avg_b) = (sum[0] + count / 2).checked_div(count)
                && let Some(avg_g) = (sum[1] + count / 2).checked_div(count)
                && let Some(avg_r) = (sum[2] + count / 2).checked_div(count)
            {
                let mean = [avg_b as u8, avg_g as u8, avg_r as u8, 255];
                for py in ty..by1 {
                    let row = (py as usize) * (dst.w as usize) * 4;
                    for px in tx..bx1 {
                        let i = row + (px as usize) * 4;
                        dst.px[i..i + 4].copy_from_slice(&mean);
                    }
                }
            }
            tx = bx1;
        }
        ty = by1;
    }
}

fn dist_point_segment(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let len2 = dx * dx + dy * dy;
    if len2 <= 1e-6 {
        return (px - a.0).hypot(py - a.1);
    }
    let t = (((px - a.0) * dx + (py - a.1) * dy) / len2).clamp(0.0, 1.0);
    (px - (a.0 + t * dx)).hypot(py - (a.1 + t * dy))
}

fn draw_capsule(dst: &mut Bitmap, a: (f32, f32), b: (f32, f32), radius: f32, color: Color) {
    let pad = radius + 1.5;
    let x0 = (a.0.min(b.0) - pad).floor().max(0.0) as i32;
    let y0 = (a.1.min(b.1) - pad).floor().max(0.0) as i32;
    let x1 = (a.0.max(b.0) + pad).ceil().min(dst.w as f32) as i32;
    let y1 = (a.1.max(b.1) + pad).ceil().min(dst.h as f32) as i32;
    for y in y0..y1 {
        let py = y as f32 + 0.5;
        for x in x0..x1 {
            let px = x as f32 + 0.5;
            let d = dist_point_segment(px, py, a, b);
            let cov = (radius + 0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_pixel(dst, x, y, color, cov);
            }
        }
    }
}

pub fn draw_polyline(dst: &mut Bitmap, points: &[(f32, f32)], color: Color, width: f32) {
    let r = (width * 0.5).max(0.75);
    match points {
        [] => {}
        [p] => draw_capsule(dst, *p, *p, r, color),
        many => {
            for seg in many.windows(2) {
                draw_capsule(dst, seg[0], seg[1], r, color);
            }
        }
    }
}

/// Bút dạ: dùng mặt nạ vùng bao để một nét kéo dài không bị chồng alpha đậm lên chính nó.
fn draw_highlighter(dst: &mut Bitmap, points: &[(f32, f32)], color: Color, width: f32) {
    if points.is_empty() {
        return;
    }
    let r = (width * 0.5).max(4.0);
    let pad = r + 2.0;
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
    for &(x, y) in points {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    let x0 = (min_x - pad).floor().max(0.0) as i32;
    let y0 = (min_y - pad).floor().max(0.0) as i32;
    let x1 = (max_x + pad).ceil().min(dst.w as f32) as i32;
    let y1 = (max_y + pad).ceil().min(dst.h as f32) as i32;
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let mw = (x1 - x0) as usize;
    let mh = (y1 - y0) as usize;
    let mut mask = vec![0u8; mw * mh];
    let mut mark_seg = |a: (f32, f32), b: (f32, f32)| {
        let sx0 = (a.0.min(b.0) - pad).floor().max(x0 as f32) as i32;
        let sy0 = (a.1.min(b.1) - pad).floor().max(y0 as f32) as i32;
        let sx1 = (a.0.max(b.0) + pad).ceil().min(x1 as f32) as i32;
        let sy1 = (a.1.max(b.1) + pad).ceil().min(y1 as f32) as i32;
        for y in sy0..sy1 {
            let py = y as f32 + 0.5;
            for x in sx0..sx1 {
                let px = x as f32 + 0.5;
                let d = dist_point_segment(px, py, a, b);
                let cov = ((r + 0.5 - d).clamp(0.0, 1.0) * 255.0).round() as u8;
                if cov > 0 {
                    let idx = (y - y0) as usize * mw + (x - x0) as usize;
                    if cov > mask[idx] {
                        mask[idx] = cov;
                    }
                }
            }
        }
    };
    if points.len() == 1 {
        mark_seg(points[0], points[0]);
    } else {
        for seg in points.windows(2) {
            mark_seg(seg[0], seg[1]);
        }
    }
    for y in 0..mh {
        for x in 0..mw {
            let m = mask[y * mw + x];
            if m > 0 {
                let alpha = (f32::from(m) / 255.0) * 0.38;
                blend_pixel(dst, x0 + x as i32, y0 + y as i32, color, alpha);
            }
        }
    }
}

fn draw_rect_outline(dst: &mut Bitmap, x: f32, y: f32, w: f32, h: f32, color: Color, width: f32) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let tl = (x, y);
    let tr = (x + w, y);
    let br = (x + w, y + h);
    let bl = (x, y + h);
    let r = (width * 0.5).max(0.75);
    draw_capsule(dst, tl, tr, r, color);
    draw_capsule(dst, tr, br, r, color);
    draw_capsule(dst, br, bl, r, color);
    draw_capsule(dst, bl, tl, r, color);
}

fn draw_arrow(dst: &mut Bitmap, from: (f32, f32), to: (f32, f32), color: Color, width: f32) {
    let dx = to.0 - from.0;
    let dy = to.1 - from.1;
    let len = dx.hypot(dy);
    if len < 1.0 {
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    let head_len = (width * 4.2).max(14.0).min(len * 0.65);
    let head_w = head_len * 0.58;
    let base = (to.0 - ux * head_len, to.1 - uy * head_len);
    let shaft_end = (to.0 - ux * (head_len * 0.72), to.1 - uy * (head_len * 0.72));
    draw_capsule(dst, from, shaft_end, (width * 0.5).max(1.0), color);

    // Đầu mũi tên tam giác đặc khử răng cưa.
    let left = (base.0 - uy * head_w, base.1 + ux * head_w);
    let right = (base.0 + uy * head_w, base.1 - ux * head_w);
    fill_triangle(dst, to, left, right, color);
}

fn fill_triangle(dst: &mut Bitmap, a: (f32, f32), b: (f32, f32), c: (f32, f32), color: Color) {
    let min_x = a.0.min(b.0).min(c.0).floor().max(0.0) as i32 - 1;
    let min_y = a.1.min(b.1).min(c.1).floor().max(0.0) as i32 - 1;
    let max_x = a.0.max(b.0).max(c.0).ceil().min(dst.w as f32) as i32 + 1;
    let max_y = a.1.max(b.1).max(c.1).ceil().min(dst.h as f32) as i32 + 1;

    let edge = |p: (f32, f32), v0: (f32, f32), v1: (f32, f32)| -> f32 {
        (p.0 - v0.0) * (v1.1 - v0.1) - (p.1 - v0.1) * (v1.0 - v0.0)
    };
    let area = edge(c, a, b);
    if area.abs() < 1e-4 {
        return;
    }
    let sign = area.signum();
    let e_ab = (b.0 - a.0).hypot(b.1 - a.1).max(1.0);
    let e_bc = (c.0 - b.0).hypot(c.1 - b.1).max(1.0);
    let e_ca = (a.0 - c.0).hypot(a.1 - c.1).max(1.0);

    for y in min_y.max(0)..max_y.min(dst.h as i32) {
        let py = y as f32 + 0.5;
        for x in min_x.max(0)..max_x.min(dst.w as i32) {
            let px = x as f32 + 0.5;
            let p = (px, py);
            let d0 = edge(p, a, b) * sign / e_ab;
            let d1 = edge(p, b, c) * sign / e_bc;
            let d2 = edge(p, c, a) * sign / e_ca;
            let dist = d0.min(d1).min(d2);
            let cov = (dist + 0.5).clamp(0.0, 1.0);
            if cov > 0.0 {
                blend_pixel(dst, x, y, color, cov);
            }
        }
    }
}

fn contrast_ink(bg: Color) -> Color {
    let luma = 0.299 * f32::from(bg.r) + 0.587 * f32::from(bg.g) + 0.114 * f32::from(bg.b);
    if luma > 165.0 { Color::rgb(0x18181b) } else { Color::rgb(0xffffff) }
}

fn draw_number<F>(dst: &mut Bitmap, cx: f32, cy: f32, n: u32, color: Color, radius: f32, stamp_text: &mut F)
where
    F: FnMut(&str, f32, Color) -> Option<Bitmap>,
{
    let r = radius.max(10.0);
    let x0 = (cx - r - 2.0).floor().max(0.0) as i32;
    let y0 = (cy - r - 2.0).floor().max(0.0) as i32;
    let x1 = (cx + r + 2.0).ceil().min(dst.w as f32) as i32;
    let y1 = (cy + r + 2.0).ceil().min(dst.h as f32) as i32;
    let rim = contrast_ink(color);
    for y in y0..y1 {
        let py = y as f32 + 0.5;
        for x in x0..x1 {
            let px = x as f32 + 0.5;
            let d = (px - cx).hypot(py - cy);
            let outer = (r + 1.5 - d).clamp(0.0, 1.0);
            if outer > 0.0 {
                let inner = (r - 0.5 - d).clamp(0.0, 1.0);
                if outer > inner {
                    blend_pixel(dst, x, y, rim, (outer - inner) * 0.65);
                }
                if inner > 0.0 {
                    blend_pixel(dst, x, y, color, inner);
                }
            }
        }
    }
    let label = n.to_string();
    let ink = contrast_ink(color);
    let font_sz = (r * 1.15).clamp(11.0, 26.0);
    if let Some(bmp) = stamp_text(&label, font_sz, ink) {
        let ox = (cx - bmp.w as f32 * 0.5).round() as i32;
        let oy = (cy - bmp.h as f32 * 0.5).round() as i32;
        blit_premul(dst, &bmp, ox, oy);
    } else {
        let scale = (r / 7.5).round().max(1.0) as i32;
        let tw = (label.chars().count() as i32 * 6 - 1).max(1) * scale;
        let th = 7 * scale;
        draw_fallback_text(dst, cx.round() as i32 - tw / 2, cy.round() as i32 - th / 2, &label, ink, scale);
    }
}

fn draw_text<F>(dst: &mut Bitmap, x: f32, y: f32, content: &str, color: Color, size: f32, stamp_text: &mut F)
where
    F: FnMut(&str, f32, Color) -> Option<Bitmap>,
{
    if content.is_empty() {
        return;
    }
    if let Some(bmp) = stamp_text(content, size, color) {
        blit_premul(dst, &bmp, x.round() as i32, y.round() as i32);
    } else {
        let scale = (size / 9.0).round().max(1.0) as i32;
        draw_fallback_text(dst, x.round() as i32, y.round() as i32, content, color, scale);
    }
}

/// Font điểm ảnh 5×7 gọn dùng khi chạy test thuần trong `pilune-core` không có DirectWrite.
fn glyph_5x7(c: char) -> [u8; 7] {
    match c.to_ascii_uppercase() {
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b11110, 0b10001, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        ' ' => [0; 7],
        _ => [0b11111, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11111],
    }
}

fn draw_fallback_text(dst: &mut Bitmap, ox: i32, oy: i32, text: &str, color: Color, scale: i32) {
    let mut cx = ox;
    for ch in text.chars() {
        let rows = glyph_5x7(ch);
        for (ry, &bits) in rows.iter().enumerate() {
            for rx in 0..5 {
                if (bits >> (4 - rx)) & 1 != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            blend_pixel(dst, cx + rx * scale + sx, oy + (ry as i32) * scale + sy, color, 1.0);
                        }
                    }
                }
            }
        }
        cx += 6 * scale;
    }
}

/// Một mục trong lịch sử 20 ảnh chụp gần nhất.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryItem {
    pub path: String,
    pub name: String,
    pub w: u32,
    pub h: u32,
    pub at: Unix,
    pub thumb: Option<Pic>,
}

#[derive(Clone,Debug,PartialEq)]
pub enum Source {File(String),Clip(Pic)}
#[derive(Clone,Copy,Debug,PartialEq)]
pub enum Preset {Send,Large,Small,Jpeg,Png}

#[derive(Clone, Debug, PartialEq)]
pub enum CopiedShot {
    History(String, Pic),
    Clip(u32, Pic),
}

impl CopiedShot {
    pub fn thumb(&self) -> &Pic {
        match self { Self::History(_, p) | Self::Clip(_, p) => p }
    }
}

/// Screenshot events.
#[derive(Clone, Debug, PartialEq)]
pub enum SnapEvent {
    Renamed(Option<(String,String)>),
    Converted(String,String),
    Copied(CopiedShot),
    /// Đã lưu ảnh ra thư mục người dùng, kèm đường dẫn bản lịch sử (nếu có).
    Saved { path: String, history: Option<String> },
    /// Lỗi hoặc thông báo ngắn (ví dụ máy chưa có gói ngôn ngữ OCR).
    Notice(String),
    /// Danh sách 20 ảnh gần nhất đã đọc từ ổ đĩa.
    History(Vec<HistoryItem>),
}

/// Trạng thái chọn vùng (tách khỏi Windows để kiểm thử trên nhiều màn hình, DPI và toạ độ âm).
#[derive(Clone, Debug)]
pub struct SelectionState {
    pub bounds: Rect,
    pub monitors: Vec<MonitorInfo>,
    pub windows: Vec<WindowBox>,
    pub phase: Phase,
    pub cursor: (i32, i32),
    pub drag_origin: Option<(i32, i32)>,
    pub dragged: bool,
    pub hovered_window: Option<Rect>,
    pub region: Option<Rect>,
}

impl SelectionState {
    pub fn new(monitors: Vec<MonitorInfo>, windows: Vec<WindowBox>) -> Self {
        let bounds = virtual_bounds(&monitors);
        Self {
            bounds,
            monitors,
            windows,
            phase: Phase::Selecting,
            cursor: (bounds.x, bounds.y),
            drag_origin: None,
            dragged: false,
            hovered_window: None,
            region: None,
        }
    }

    pub fn pointer_move(&mut self, x: i32, y: i32) {
        self.cursor = (x, y);
        if self.phase != Phase::Selecting {
            return;
        }
        if let Some((ox, oy)) = self.drag_origin {
            if (x - ox).abs() >= DRAG_THRESHOLD_PX || (y - oy).abs() >= DRAG_THRESHOLD_PX {
                self.dragged = true;
            }
            if self.dragged {
                self.region = Some(rect_from_points((ox, oy), (x, y), self.bounds));
            }
        } else {
            self.hovered_window = self.window_at(x, y);
        }
    }

    pub fn pointer_down(&mut self, x: i32, y: i32) {
        if self.phase != Phase::Selecting {
            return;
        }
        self.cursor = (x, y);
        self.drag_origin = Some((x, y));
        self.dragged = false;
        self.hovered_window = self.window_at(x, y);
    }

    /// Trả `true` nếu đã chốt được vùng hợp lệ và chuyển sang `Phase::Editing`.
    pub fn pointer_up(&mut self, x: i32, y: i32) -> bool {
        if self.phase != Phase::Selecting {
            return false;
        }
        self.cursor = (x, y);
        let origin = self.drag_origin.take();
        let chosen = if self.dragged {
            origin.map(|o| rect_from_points(o, (x, y), self.bounds))
        } else {
            self.window_at(x, y).or(self.hovered_window)
        };
        self.dragged = false;
        if let Some(r) = chosen.filter(|r| r.w >= 2 && r.h >= 2) {
            self.region = Some(r);
            self.phase = Phase::Editing;
            true
        } else {
            self.region = None;
            false
        }
    }

    /// Phím `F`: chọn trọn màn hình đang chứa con trỏ chuột.
    pub fn select_current_monitor(&mut self) -> bool {
        if self.phase != Phase::Selecting {
            return false;
        }
        let m = self
            .monitor_at(self.cursor.0, self.cursor.1)
            .or_else(|| self.monitors.first())
            .map(|m| m.rect);
        let Some(r) = m.filter(|r| r.w > 0 && r.h > 0) else {
            return false;
        };
        self.drag_origin = None;
        self.dragged = false;
        self.region = Some(r);
        self.phase = Phase::Editing;
        true
    }

    /// Vùng đang sáng lên trong lúc chọn (vùng kéo hiện tại hoặc cửa sổ đang trỏ).
    pub fn active_rect(&self) -> Option<Rect> {
        match self.phase {
            Phase::Editing => self.region,
            Phase::Selecting => {
                if self.dragged {
                    self.region
                } else {
                    self.hovered_window
                }
            }
        }
    }

    /// Màn hình chứa điểm `(x, y)` theo pixel thật.
    pub fn monitor_at(&self, x: i32, y: i32) -> Option<&MonitorInfo> {
        self.monitors.iter().find(|m| rect_contains(m.rect, x, y))
    }

    /// Tỉ lệ DPI của màn hình chứa điểm `(x, y)`.
    pub fn scale_at(&self, x: i32, y: i32) -> f32 {
        self.monitor_at(x, y)
            .or_else(|| self.monitors.first())
            .map_or(1.0, |m| m.scale.max(1.0))
    }

    fn window_at(&self, x: i32, y: i32) -> Option<Rect> {
        self.windows
            .iter()
            .find(|w| rect_contains(w.rect, x, y))
            .and_then(|w| rect_intersect(w.rect, self.bounds))
    }
}

pub fn rect_contains(r: Rect, x: i32, y: i32) -> bool {
    x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
}

/// Khung bao quanh mọi màn hình theo pixel thật (hỗ trợ toạ độ âm).
pub fn virtual_bounds(monitors: &[MonitorInfo]) -> Rect {
    let Some(first) = monitors.first() else {
        return Rect { x: 0, y: 0, w: 0, h: 0 };
    };
    let mut left = first.rect.x;
    let mut top = first.rect.y;
    let mut right = first.rect.x + first.rect.w;
    let mut bottom = first.rect.y + first.rect.h;
    for m in &monitors[1..] {
        left = left.min(m.rect.x);
        top = top.min(m.rect.y);
        right = right.max(m.rect.x + m.rect.w);
        bottom = bottom.max(m.rect.y + m.rect.h);
    }
    Rect { x: left, y: top, w: (right - left).max(0), h: (bottom - top).max(0) }
}

/// Chuẩn hoá hai điểm thành hình chữ nhật có bề rộng và chiều cao không âm, kẹp trong `bounds`.
pub fn rect_from_points(a: (i32, i32), b: (i32, i32), bounds: Rect) -> Rect {
    let min_x = bounds.x;
    let min_y = bounds.y;
    let max_x = bounds.x + bounds.w;
    let max_y = bounds.y + bounds.h;
    let x0 = a.0.min(b.0).clamp(min_x, max_x);
    let y0 = a.1.min(b.1).clamp(min_y, max_y);
    let x1 = a.0.max(b.0).clamp(min_x, max_x);
    let y1 = a.1.max(b.1).clamp(min_y, max_y);
    Rect { x: x0, y: y0, w: (x1 - x0).max(0), h: (y1 - y0).max(0) }
}

/// Giao của hai hình chữ nhật, `None` nếu không giao nhau.
pub fn rect_intersect(a: Rect, b: Rect) -> Option<Rect> {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.w).min(b.x + b.w);
    let y1 = (a.y + a.h).min(b.y + b.h);
    (x1 > x0 && y1 > y0).then_some(Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 })
}

/// Cắt một vùng theo toạ độ màn hình ảo từ các ảnh màn hình đã đóng băng (hỗ trợ nhiều màn hình, DPI khác nhau, toạ độ âm).
pub fn crop_virtual(shots: &[MonitorShot], region: Rect) -> Bitmap {
    let w = region.w.max(0) as u32;
    let h = region.h.max(0) as u32;
    if w == 0 || h == 0 {
        return Bitmap { w: 0, h: 0, px: Vec::new() };
    }
    let mut px = vec![0u8; (w as usize) * (h as usize) * 4];
    // Phần trống ngoài màn hình vẫn có alpha 255 để không tạo vết trong suốt khi ghép nhiều màn khác cỡ.
    for p in px.as_chunks_mut::<4>().0 {
        p[3] = 255;
    }
    let dst_stride = (w as usize) * 4;
    for shot in shots {
        let Some(hit) = rect_intersect(region, shot.info.rect) else {
            continue;
        };
        let src_w = shot.bitmap.w as usize;
        let src_h = shot.bitmap.h as usize;
        if shot.bitmap.px.len() < src_w * src_h * 4 {
            continue;
        }
        let src_x = (hit.x - shot.info.rect.x) as usize;
        let src_y = (hit.y - shot.info.rect.y) as usize;
        let dst_x = (hit.x - region.x) as usize;
        let dst_y = (hit.y - region.y) as usize;
        let copy_w = (hit.w as usize).min(src_w.saturating_sub(src_x));
        let copy_h = (hit.h as usize).min(src_h.saturating_sub(src_y));
        let row_bytes = copy_w * 4;
        for row in 0..copy_h {
            let s_off = ((src_y + row) * src_w + src_x) * 4;
            let d_off = (dst_y + row) * dst_stride + dst_x * 4;
            px[d_off..d_off + row_bytes].copy_from_slice(&shot.bitmap.px[s_off..s_off + row_bytes]);
        }
    }
    Bitmap { w, h, px }
}

/// Đọc ô vuông `side × side` BGRA quanh điểm `(x, y)` trên ảnh đã đóng băng để dùng cho kính lúp `picker.rs`.
pub fn sample_loupe(shots: &[MonitorShot], x: i32, y: i32, side: usize) -> Vec<u8> {
    let half = side as i32 / 2;
    let mut out = vec![0u8; side * side * 4];
    for dy in 0..side {
        let py = y - half + dy as i32;
        for dx in 0..side {
            let px = x - half + dx as i32;
            let Some(shot) = shots.iter().find(|s| rect_contains(s.info.rect, px, py)) else {
                continue;
            };
            let sx = (px - shot.info.rect.x) as usize;
            let sy = (py - shot.info.rect.y) as usize;
            let sw = shot.bitmap.w as usize;
            let sh = shot.bitmap.h as usize;
            if sx < sw && sy < sh {
                let s_off = (sy * sw + sx) * 4;
                if s_off + 4 <= shot.bitmap.px.len() {
                    let d_off = (dy * side + dx) * 4;
                    out[d_off..d_off + 4].copy_from_slice(&shot.bitmap.px[s_off..s_off + 4]);
                }
            }
        }
    }
    out
}

/// Mặt thẻ của tiện ích "Ảnh chụp": nút chụp nhanh và 20 ảnh gần nhất để bấm mở lại phần vẽ.
pub fn face(app: &App) -> Face {
    let mut card = vec![Block::Buttons(vec![
        Button::new(crate::t!("Chụp màn hình", "Screenshot"), Action::Sys(Sys::Screenshot)).main(),
        Button::new(crate::t!("Quay màn hình", "Record screen"), Action::Sys(Sys::Record)),
    ])];
    if app.undo_shot.is_some(){
        card.push(Block::Buttons(vec![Button::new(crate::t!("Hoàn tác đổi tên","Undo rename"),Action::UndoShot)]));
    }
    if app.snap_history.is_empty() {
        card.push(Block::Note(
            crate::t!("Chưa có ảnh chụp nào. 20 ảnh gần nhất sẽ hiện ở đây để mở lại phần vẽ.", "No screenshots yet. Your last 20 will appear here for editing.").into(),
        ));
    } else {
        card.push(Block::Section(crate::tf!("Gần đây ({})", "Recent ({})", app.snap_history.len())));
        let now = app.unix();
        let lines = app
            .snap_history
            .iter()
            .take(20)
            .flat_map(|item| {
                let sub = if item.at > 0 && now > 0 {
                    fmt::ago(item.at, now)
                } else {
                    item.name.clone()
                };
                let size = format!("{} × {}", item.w, item.h);
                let mut line = Line::new(&item.name, "")
                    .under(format!("{size} · {sub}"))
                    .end(crate::widget::End::Button(crate::t!("Thu nhỏ ảnh","Resize"),Action::Image(Source::File(item.path.clone()))))
                    .action(Action::Snap(Do::Reopen(item.path.clone())));
                if let Some(thumb) = &item.thumb {
                    line = line.mark(Glyph::Pic(thumb.clone()));
                } else {
                    line = line.mark(Glyph::Icon("f-image"));
                }
                [line,Line::new(crate::t!("Đặt tên theo nội dung","Name from content"),"").action(Action::NameShot(item.path.clone()))]
            })
            .collect();
        card.push(Block::Lines(lines));
    }
    Face { chip: vec![], card }
}

impl App {
    pub(crate) fn on_snap_event(&mut self, now: Ms, ev: SnapEvent, fx: &mut Vec<Effect>) {
        match ev {
            SnapEvent::Renamed(pair) => {
                self.undo_shot=pair.map(Box::new);
                fx.push(Effect::Snap(Ask::LoadHistory));
                self.state.pill.show_said(now,crate::t!("Đã đổi tên ảnh","Screenshot renamed").into(),FEEDBACK_MS);
            }
            SnapEvent::Converted(label,path) => self.state.pill.push(now, News::Converted(label,path), false),
            SnapEvent::Copied(shot) => {
                // Người dùng vừa chủ động chụp nên luôn hiện phản hồi trên pill, kể cả đang tập trung.
                self.state.pill.retain_shots(|_| false);
                self.state.pill.push(now, News::SnapCopied(shot), false);
            }
            SnapEvent::Saved { .. } => {
                self.state.pill.show_said(now, crate::t!("Đã lưu ảnh", "Image saved").into(), FEEDBACK_MS * 2);
            }
            SnapEvent::Notice(msg) => {
                self.state.pill.show_said(now, msg, FEEDBACK_MS * 2);
            }
            SnapEvent::History(items) => {
                self.snap_history = items;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ocr_selects_in_reading_order_in_both_directions() {
        let line = |y, labels: [&str; 2]| OcrLineBox {
            rect: Rect { x: 0, y, w: 23, h: 10 },
            words: labels.into_iter().enumerate().map(|(i, label)| OcrWordBox {
                text: label.into(), rect: Rect { x: i as i32 * 13, y, w: 10, h: 10 },
            }).collect(),
        };
        let layout = OcrLayout { lines: vec![line(0, ["Xin", "chào"]), line(30, ["thế", "giới"])] };
        assert_eq!(layout.hit(13, 4), Some((0, 1)));
        assert_eq!(layout.hit(11, 5), Some((0, 0)));
        assert_eq!(layout.hit(3, 20), None);
        let mut selection = TextSelection::word(layout.hit(14, 2).unwrap());
        assert_eq!(layout.extract(selection), "chào");
        selection.active = layout.nearest(-50, 80).unwrap();
        assert_eq!(layout.extract(selection), "chào\r\nthế");
        std::mem::swap(&mut selection.anchor, &mut selection.active);
        assert_eq!(layout.extract(selection), "chào\r\nthế");
        assert_eq!(layout.extract(layout.select_line(1).unwrap()), "thế giới");
        assert_eq!(layout.extract(layout.select_all().unwrap()), "Xin chào\r\nthế giới");
        assert_eq!(OcrLayout::default().select_all(), None);
    }

    #[test]
    fn copied_chinese_and_japanese_words_stay_together() {
        assert_eq!(ocr_full_text("中 文\r\n日 本 語\r\nHello, world!"), "中文\r\n日本語\r\nHello, world!");
        let words = ["窓", "辺", "で", "Pilune", "を", "開く", "。", "한국", "어"];
        let layout = OcrLayout { lines: vec![OcrLineBox {
            rect: Rect { x: 0, y: 0, w: 90, h: 10 },
            words: words.iter().map(|w| OcrWordBox {
                text: (*w).into(), rect: Rect { x: 0, y: 0, w: 10, h: 10 },
            }).collect(),
        }] };
        assert_eq!(layout.extract(layout.select_all().unwrap()), "窓辺で Pilune を開く。 한국 어");
    }

    #[test]
    fn qr_links_require_an_unambiguous_web_host() {
        for url in ["https://pilune.io/a?x=1", "http://localhost:8080", "HTTPS://[::1]:443/#abc"] {
            assert_eq!(safe_qr_url(url), Some(url));
        }
        for bad in ["javascript:alert(1)", "file:///c:/", "cmd://x", "ms-settings://x", "/path", "//host",
            "https://", "https:///path", "https://:443", "http://?q=x", "http://#x", "http://[bad]",
            "https://a@b", "https://a b", "https://a\nb", "https://a/\0", "https://a/\u{202e}txt",
            "http://\\evil", "https://a:bad", "https://.", "https://a/\u{ad}", "https://\u{3164}.org"] {
            assert_eq!(safe_qr_url(bad), None, "{bad:?}");
        }
    }

    fn mon(x: i32, y: i32, w: i32, h: i32, scale: f32) -> MonitorInfo {
        MonitorInfo { rect: Rect { x, y, w, h }, scale, hz: 60 }
    }

    fn solid_shot(info: MonitorInfo, bgra: [u8; 4]) -> MonitorShot {
        let n = (info.rect.w * info.rect.h) as usize;
        let mut px = Vec::with_capacity(n * 4);
        for _ in 0..n {
            px.extend_from_slice(&bgra);
        }
        MonitorShot { info: info.clone(), bitmap: Bitmap { w: info.rect.w as u32, h: info.rect.h as u32, px } }
    }

    #[test]
    fn parses_custom_shortcuts_and_rejects_bare_letters() {
        assert_eq!(
            parse_shortcut("Ctrl+Shift+S"),
            Some(Shortcut { ctrl: true, alt: false, shift: true, win: false, vk: 0x53 })
        );
        assert_eq!(
            parse_shortcut(" alt + f2 "),
            Some(Shortcut { ctrl: false, alt: true, shift: false, win: false, vk: 0x71 })
        );
        assert_eq!(
            parse_shortcut("PrintScreen"),
            Some(Shortcut { ctrl: false, alt: false, shift: false, win: false, vk: 0x2C })
        );
        for reserved in ["Win+Space", "Win+Shift+Space", "Ctrl+Space", "Ctrl+Shift+Space"] {
            assert_eq!(parse_shortcut(reserved), None);
        }
        assert!(parse_shortcut("Ctrl+Alt+Space").is_some());
        assert_eq!(parse_shortcut("S"), None);
        assert_eq!(parse_shortcut("Alt+Left").map(|s| s.vk), Some(0x25));
        assert_eq!(parse_shortcut("Alt+,").map(|s| s.vk), Some(0xBC));
        assert_eq!((parse_shortcut("Enter"), parse_shortcut("Shift+,")), (None, None), "still typed text");
        assert_eq!(parse_shortcut(""), None);
        assert_eq!(parse_shortcut("Ctrl+"), None);
    }

    #[test]
    fn virtual_bounds_and_crop_across_negative_coords_and_mixed_dpi() {
        let left = mon(-100, -20, 100, 80, 1.5);
        let right = mon(0, 0, 120, 100, 1.0);
        let vb = virtual_bounds(&[right.clone(), left.clone()]);
        assert_eq!(vb, Rect { x: -100, y: -20, w: 220, h: 120 });

        let shots = vec![
            solid_shot(left, [10, 20, 200, 255]),
            solid_shot(right, [220, 50, 30, 255]),
        ];
        // Vùng chọn bắc ngang mép giữa màn hình trái (toạ độ âm, 150%) và màn chính (0,0, 100%).
        let cropped = crop_virtual(&shots, Rect { x: -20, y: 10, w: 40, h: 20 });
        assert_eq!((cropped.w, cropped.h), (40, 20));
        // Cột 0..20 nằm trên màn hình trái (x = -20..-1).
        assert_eq!(&cropped.px[0..4], &[10, 20, 200, 255]);
        // Cột 20..40 nằm trên màn hình phải (x = 0..19).
        let mid = 20 * 4;
        assert_eq!(&cropped.px[mid..mid + 4], &[220, 50, 30, 255]);
    }

    #[test]
    fn sample_loupe_reads_across_negative_seam_and_zero_fills_outside() {
        let left = mon(-10, 0, 10, 20, 1.25);
        let right = mon(0, 0, 10, 20, 1.0);
        let shots = vec![
            solid_shot(left, [1, 2, 3, 255]),
            solid_shot(right, [4, 5, 6, 255]),
        ];
        let area = sample_loupe(&shots, 0, 5, 5);
        assert_eq!(area.len(), 5 * 5 * 4);
        // Hàng giữa (dy=0, y=5): x = -2,-1 lấy từ trái; x = 0,1,2 lấy từ phải.
        let row = 2 * 5 * 4;
        assert_eq!(&area[row..row + 4], &[1, 2, 3, 255]);
        assert_eq!(&area[row + 4..row + 8], &[1, 2, 3, 255]);
        assert_eq!(&area[row + 8..row + 12], &[4, 5, 6, 255]);
        // Ngoài màn hình (y < 0) phải là 0.
        let edge = sample_loupe(&shots, 0, 0, 5);
        assert_eq!(&edge[0..4], &[0, 0, 0, 0]);
    }

    #[test]
    fn selection_supports_window_click_reverse_drag_and_f_full_monitor() {
        let left = mon(-1920, 0, 1920, 1080, 1.5);
        let main = mon(0, 0, 2560, 1440, 1.0);
        let wins = vec![
            WindowBox { hwnd: 1, rect: Rect { x: -1600, y: 100, w: 800, h: 600 } },
            WindowBox { hwnd: 2, rect: Rect { x: -1700, y: 50, w: 1200, h: 900 } },
        ];
        let mut st = SelectionState::new(vec![main, left], wins);
        assert_eq!(st.scale_at(-500, 200), 1.5);
        assert_eq!(st.scale_at(100, 200), 1.0);

        // Trỏ vào vùng giao hai cửa sổ: chọn cửa sổ nằm trên (hwnd 1).
        st.pointer_move(-1200, 300);
        assert_eq!(st.hovered_window, Some(Rect { x: -1600, y: 100, w: 800, h: 600 }));
        st.pointer_down(-1200, 300);
        assert!(st.pointer_up(-1200, 300));
        assert_eq!(st.phase, Phase::Editing);
        assert_eq!(st.region, Some(Rect { x: -1600, y: 100, w: 800, h: 600 }));

        // Kéo ngược từ dưới-phải lên trên-trái qua ranh giới hai màn hình.
        let mut st2 = SelectionState::new(
            vec![mon(0, 0, 2560, 1440, 1.0), mon(-1920, 0, 1920, 1080, 1.5)],
            vec![],
        );
        st2.pointer_down(100, 200);
        st2.pointer_move(-50, 50);
        assert!(st2.pointer_up(-50, 50));
        assert_eq!(st2.region, Some(Rect { x: -50, y: 50, w: 150, h: 150 }));

        // Phím F lấy trọn màn hình chứa con trỏ.
        let mut st3 = SelectionState::new(
            vec![mon(0, 0, 2560, 1440, 1.0), mon(-1920, 0, 1920, 1080, 1.5)],
            vec![],
        );
        st3.pointer_move(-500, 400);
        assert!(st3.select_current_monitor());
        assert_eq!(st3.phase, Phase::Editing);
        assert_eq!(st3.region, Some(Rect { x: -1920, y: 0, w: 1920, h: 1080 }));
    }

    #[test]
    fn entry_points_route_pilune_vs_windows_and_pill_reopens_snap() {
        use crate::app::Pill;
        use crate::config::{Config, SnapTool};
        use crate::data::Saved;
        use crate::msg::{Card, Event, Hot, Msg, Place};
        use crate::search::{Found, Setting};

        let mut app = App::new(Config::default(), Saved::default());

        // Mặc định dung = "pilune": Sys::Screenshot mở chụp của Pilune.
        let fx = app.on(10, Msg::Do(0, Action::Sys(Sys::Screenshot)));
        assert!(fx.contains(&Effect::Snap(Ask::Start(false))));
        assert!(!fx.contains(&Effect::Sys(Sys::Screenshot)));

        // Tìm "chụp" trong Start ra kết quả đầu tiên là Chụp màn hình và chạy được.
        app.on(20, Msg::Do(0, Action::StartButton));
        app.on(30, Msg::Do(0, Action::StartType("chụp".into())));
        assert_eq!(app.start.found.first(), Some(&Found::Setting(Setting::Screenshot)));
        let fx = app.on(40, Msg::Do(0, Action::StartRun(0)));
        assert!(fx.contains(&Effect::Snap(Ask::Start(false))));

        // Đổi sang dung = "windows": dùng công cụ của Windows như cũ.
        app.config.screenshot.tool = SnapTool::Windows;
        let fx = app.on(50, Msg::Do(0, Action::Sys(Sys::Screenshot)));
        assert!(fx.contains(&Effect::Sys(Sys::Screenshot)));
        assert!(!fx.iter().any(|f| matches!(f, Effect::Snap(Ask::Start(_)))));

        // Phím nóng Hot::Snap luôn gọi chụp Pilune, and keeps an open panel in the picture.
        let fx = app.on(60, Msg::Do(0, Action::Hot(Hot::Snap)));
        assert!(fx.contains(&Effect::Snap(Ask::Start(true))));

        // Chép xong -> pill hiện SnapCopied, bấm vào pill mở lại phần vẽ.
        let thumb = Bitmap { w: 1, h: 1, px: vec![255; 4] }.shrunk(1);
        let shot = CopiedShot::History(r"C:\tmp\a.png".into(), thumb);
        app.on(70, Msg::Event(Event::Snap(SnapEvent::Copied(shot.clone()))));
        assert_eq!(app.pill, Pill::SnapCopied(shot));
        let fx = app.on(80, Msg::Do(0, Action::PillClick));
        assert!(fx.contains(&Effect::Snap(Ask::Reopen(r"C:\tmp\a.png".into()))));

        // Mở thẻ "screenshot" nạp lịch sử đúng lúc mở (không đọc lúc rảnh).
        let fx = app.on(90, Msg::Do(0, Action::Open(Place::Card(Card::Widget("screenshot")))));
        assert!(fx.contains(&Effect::Snap(Ask::LoadHistory)));
    }

    #[test]
    fn editor_undo_redo_and_auto_incrementing_numbers() {
        let mut ed = Editor::default();
        assert_eq!(ed.next_number(), 1);

        // Chấm 3 số thứ tự 1, 2, 3.
        ed.tool = ToolKind::Number;
        ed.pointer_down(20.0, 20.0);
        ed.pointer_down(60.0, 20.0);
        ed.pointer_down(100.0, 20.0);
        assert_eq!(ed.items.len(), 3);
        assert_eq!(ed.next_number(), 4);

        // Ctrl+Z bỏ số 3 -> số tiếp theo quay về 3; Ctrl+Y khôi phục số 3.
        assert!(ed.undo());
        assert_eq!(ed.items.len(), 2);
        assert_eq!(ed.next_number(), 3);
        assert!(ed.redo());
        assert_eq!(ed.items.len(), 3);
        assert_eq!(ed.next_number(), 4);

        // Undo rồi vẽ mới -> xoá nhánh redo.
        assert!(ed.undo());
        ed.tool = ToolKind::Rect;
        ed.pointer_down(10.0, 10.0);
        ed.pointer_move(80.0, 60.0);
        ed.pointer_up(80.0, 60.0);
        assert!(!ed.can_redo());
        assert_eq!(ed.items.len(), 3);

        // Gõ chữ rồi xác nhận.
        ed.tool = ToolKind::Text;
        ed.pointer_down(30.0, 90.0);
        for c in "ABC".chars() {
            ed.type_char(c);
        }
        ed.backspace();
        ed.type_char('D');
        ed.commit_text();
        assert!(matches!(ed.items.last(), Some(Annotation::Text { content, .. }) if content == "ABD"));
    }

    #[test]
    fn export_draws_all_seven_tools_and_mosaic_destroys_original_pixels() {
        let (w, h) = (320u32, 240u32);
        // Nền caro hai màu tương phản mạnh ở vùng làm mờ (20..100, 20..100), phần còn lại màu xám đậm.
        let mut px = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                let bgra = if (20..100).contains(&x) && (20..100).contains(&y) {
                    if (x + y) % 2 == 0 { [0, 0, 255, 255] } else { [255, 255, 0, 255] }
                } else {
                    [40, 40, 40, 255]
                };
                px[i..i + 4].copy_from_slice(&bgra);
            }
        }
        let base = Bitmap { w, h, px };

        let items = vec![
            Annotation::Mosaic { x: 20.0, y: 20.0, w: 80.0, h: 80.0, block: 16 },
            Annotation::Arrow { from: (120.0, 30.0), to: (220.0, 30.0), color: PALETTE[0], width: 4.5 },
            Annotation::Rect { x: 120.0, y: 60.0, w: 90.0, h: 50.0, color: PALETTE[2], width: 4.5 },
            Annotation::Pen { points: vec![(20.0, 140.0), (80.0, 160.0), (140.0, 140.0)], color: PALETTE[3], width: 4.5 },
            Annotation::Highlighter { points: vec![(20.0, 190.0), (160.0, 190.0)], color: PALETTE[1], width: 20.0 },
            Annotation::Number { x: 250.0, y: 80.0, n: 1, color: PALETTE[0], radius: 16.0 },
            Annotation::Text { x: 180.0, y: 180.0, content: "HI".into(), color: PALETTE[4], size: 24.0 },
        ];
        let out = render_annotated_plain(&base, &items);
        assert_eq!((out.w, out.h), (w, h));

        let at = |x: u32, y: u32| -> [u8; 4] {
            let i = ((y * w + x) * 4) as usize;
            [out.px[i], out.px[i + 1], out.px[i + 2], out.px[i + 3]]
        };

        // 1. Vùng làm mờ: mọi điểm ảnh trong cùng một ô 16×16 phải đồng nhất (không còn caro gốc 0/255).
        let block_col = at(20, 20);
        for y in 20..36 {
            for x in 20..36 {
                assert_eq!(at(x, y), block_col, "ô làm mờ không đồng nhất tại ({x},{y})");
            }
        }
        assert_ne!(block_col, [0, 0, 255, 255], "không được còn điểm ảnh gốc màu đỏ");
        assert_ne!(block_col, [255, 255, 0, 255], "không được còn điểm ảnh gốc màu lơ");

        // 2. Các vùng có hình vẽ đều khác nền xám [40, 40, 40, 255].
        let has_diff = |x0: u32, y0: u32, x1: u32, y1: u32| {
            (y0..y1).any(|y| (x0..x1).any(|x| at(x, y) != [40, 40, 40, 255]))
        };
        assert!(has_diff(120, 20, 225, 45), "thiếu mũi tên");
        assert!(has_diff(118, 58, 212, 112), "thiếu khung");
        assert!(has_diff(20, 135, 145, 165), "thiếu nét bút");
        assert!(has_diff(20, 180, 160, 205), "thiếu bút dạ");
        assert!(has_diff(235, 65, 265, 95), "thiếu số thứ tự");
        assert!(has_diff(178, 178, 260, 220), "thiếu chữ");
    }
}
