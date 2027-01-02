//! Cây mô tả giao diện. Dữ liệu thuần, không gọi Windows. Mọi số đo là pixel ở tỉ lệ 100%.
//!
//! Hai lần dựng liên tiếp được so với nhau. Nút có [`Node::key`] nằm trên một lớp hình riêng: đổi chỗ hay đổi cỡ
//! thì lớp đó trượt tới bằng lò xo, đổi nội dung thì chỉ lớp đó được vẽ lại. Nút không có khoá vẽ chung vào lớp
//! của nút cha gần nhất có khoá.

// So hai hàm bị coi là khác nhau thì chỉ thừa một lần dựng lại vùng bấm, không sai hình.
#![allow(unpredictable_function_pointer_comparisons)]

use pilune_core::color::{Color, MUTED, WHITE};
use pilune_core::data::{Pic, WindowId};
use pilune_core::msg::{Nav, Sorted, TrayNav};

/// Tên icon, trùng tên class trong `docs/mockup/assets/icons.css`:
/// `f-…` là icon đặc một màu và `m-…` là logo một màu, tô theo [`Node::color`]. `k-…` là icon màu, `i-…` là logo.
/// Icon của app khác không nằm ở đây: luôn lấy từ chính app rồi hiện bằng [`Kind::Pic`], không vẽ lại.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Icon(pub &'static str);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Len {
    /// Vừa nội dung.
    #[default]
    Fit,
    Px(f32),
    /// Chia phần còn trống theo tỉ lệ.
    Fill(f32),
}

/// Chỗ đứng của con: theo chiều chính khi dùng cho `justify`, theo chiều kia khi dùng cho `align`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
    /// Chỉ cho `justify`: đẩy con đầu và con cuối ra hai mép.
    Between,
    /// Chỉ cho `align`: giãn hết chiều kia.
    Stretch,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fill {
    Color(Color),
    /// Chuyển màu từ trên xuống. Mốc tính bằng pixel từ mép trên, nên khung cao lên thì màu không bị kéo giãn.
    Down(Vec<(f32, Color)>),
    /// Chuyển màu từ trên xuống, mốc là tỉ lệ chiều cao từ 0 tới 1.
    Fade(Vec<(f32, Color)>),
    /// Ảnh phủ kín, giữ tỉ lệ. Thừa hai bên thì cắt đều, thừa chiều cao thì cắt phía dưới.
    Pic(Pic),
    /// Screen-aligned wallpaper, with the monitor bounds relative to the frame in DIPs.
    Mica(Pic, [f32; 4]),
    /// Nền kính mờ phía sau khung (`HostBackdropBrush` + Gaussian Blur), phủ lớp màu bán trong suốt bên trên.
    Glass(Box<Fill>),
    /// Glass over the wallpaper alone: a blurred piece of it under the tint. Needs nothing from Windows.
    Lens(Lens, Box<Fill>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lens {
    /// The blurred wallpaper and the bounds of the monitor, as in [`Fill::Mica`].
    pub pic: Pic,
    pub bounds: [f32; 4],
    /// With a bright rim, like the edge of thick glass.
    pub rim: bool,
}

impl Fill {
    /// The tint of a glass fill and its own lens, if any.
    pub fn glass(&self) -> Option<(Option<&Lens>, &Fill)> {
        match self {
            Fill::Glass(tint) => Some((None, tint)),
            Fill::Lens(lens, tint) => Some((Some(lens), tint)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Gesture {
    Click,
    Preview,
    DefaultPreview,
    SelectAll,
    Middle,
    Right,
    Double,
    DragEnd,
    DragOut,
    Enter,
    Leave,
}

/// Lớp đổi chỗ, đổi cỡ hay đổi nội dung thì chuyển động thế nào. Lò xo lấy ở mục 4.5 của bản thiết kế.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Motion {
    /// Đổi chỗ bằng lò xo Trượt. Đổi nội dung thì thay ngay tại chỗ.
    #[default]
    Slide,
    /// Use the shorter slide spring for the initial frame entrance.
    QuickOpen,
    /// Short selection glide. Repeated keystrokes snap to the latest target.
    Selection,
    /// Nền chọn: mép đi trước dùng lò xo Trượt, mép đi sau dùng lò xo Đuổi, nên nền giãn rồi co. Màu đổi dần.
    Stretch,
    /// Chữ số: đổi nội dung thì số cũ trượt lên, số mới trượt vào.
    Roll,
    /// Vòng và thanh số liệu: giá trị đổi bằng lò xo Đuổi.
    Value,
    /// Trang con: trang mới (khoá mới) vào từ bên phải. Trang đang xem đổi nội dung thì đứng yên.
    PageForward,
    /// Trang con: trang mới vào từ bên trái.
    PageBack,
    /// Đổi ngay, không chuyển động. Dùng cho thanh đang kéo và sóng nhạc.
    Jump,
    /// Dòng lời, độ trễ trượt tính bằng mili giây.
    Lyric(u16),
    /// Thanh tiến độ chạy tuyến tính đến cuối, còn bao nhiêu mili giây (0 khi dừng).
    Progress(u32),
    /// Bìa tĩnh trôi theo nhạc. Giữ nguyên khung khi dừng hoặc video đang phủ lên.
    Cover { playing: bool },
    /// Lớp cuối của nền chung đứng yên phía dưới nội dung lật trang.
    PageBackdrop,
    /// A full-height background that follows the viewport during page turns.
    PageShell,
    /// Chấm nhạc dạo sáng dần sau khoảng chờ, đơn vị mili giây.
    Interlude { delay: u32, duration: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key(pub u64);

impl Key {
    pub fn of(name: &str) -> Self {
        // FNV-1a, để khoá không đổi giữa các lần dựng.
        Self(name.bytes().fold(0xcbf29ce484222325, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)))
    }
    /// Nút mang khoá này chỉ hiện khi Windows không cho ảnh của cửa sổ đó. Đặt nó ngay dưới [`Kind::Window`].
    pub fn no_shot(window: WindowId) -> Self {
        Self::at("no-shot", window)
    }
    pub fn at(name: &str, i: impl std::fmt::Display) -> Self {
        Self::of(&format!("{name}/{i}"))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Font {
    #[default]
    Normal,
    Segoe,
    Bahnschrift,
    Georgia,
    Math,
    Code,
    Italic,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    pub font: Font,
    pub size: f32,
    pub weight: u32,
    /// Giãn chữ, pixel.
    pub spacing: f32,
    /// Chiều cao dòng, nhân với cỡ chữ. Mockup dùng 1,25.
    pub line: f32,
    /// Maximum line count. Zero wraps without a line limit.
    pub lines: u32,
    pub strikethrough: bool,
}

impl TextStyle {
    pub const fn new(size: f32, weight: u32) -> Self {
        Self {
            font: Font::Normal,
            size,
            weight,
            spacing: 0.0,
            line: 1.25,
            lines: 1,
            strikethrough: false,
        }
    }
}

/// Hình vẽ tay, toạ độ tính trong khung của nút. `Accent` không có ở đây: người gọi truyền màu thật.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// A dot per day. A single drawing avoids allocating hundreds of nodes on each update.
    Dots { columns: u16, total: u16, elapsed: u16, color: Color, track: Color, today: Color },
    Terminal(std::sync::Arc<crate::grid::Row>),
    /// Vòng số liệu: tâm giữa nút, bắt đầu từ đỉnh, theo chiều kim đồng hồ. `value` từ 0 tới 1.
    Ring { radius: f32, width: f32, value: f32, color: Color, track: Color },
    /// Thanh số liệu nằm ngang phủ kín nút, hai đầu tròn.
    Bar { value: f32, color: Color, track: Color },
    /// Đường biểu đồ. Giá trị từ 0 tới 1, từ trái sang phải. `area` là màu tô phía dưới.
    Line { points: Vec<f32>, width: f32, color: Color, area: Option<Color> },
    /// Viền chạy quanh nút, vẽ `value` phần chu vi, bắt đầu từ giữa cạnh trên. Hai đầu tròn như pill, trừ khi nút có
    /// [`Node::radius`].
    Edge { width: f32, value: f32, color: Color },
    /// Black on white in every theme, with its white border, so that a phone can read it.
    Qr(std::sync::Arc<pilune_core::qr::Qr>),
}

// Nội dung văn bản và ô nhập có thể là mã ghép đôi hoặc mật khẩu.
impl<A> std::fmt::Debug for Live<A> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Live").field("turn", &self.turn).finish_non_exhaustive()
    }
}

impl<A> std::fmt::Debug for Kind<A> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Row(_) => "Row", Self::Col(_) => "Col", Self::Stack(_) => "Stack",
            Self::Text(..) => "Text", Self::Icon(..) => "Icon", Self::Pic(_) => "Pic",
            Self::Shape(_) => "Shape", Self::Input { .. } => "Input", Self::Window(_) => "Window",
            Self::Surface(_) => "Surface", Self::Space => "Space",
        })
    }
}

#[derive(Clone, PartialEq)]
pub enum Kind<A> {
    Row(Vec<Node<A>>),
    Col(Vec<Node<A>>),
    /// Các con chồng lên nhau, con sau nằm trên.
    Stack(Vec<Node<A>>),
    Text(String, TextStyle),
    Icon(Icon, f32),
    Pic(Pic),
    Shape(Shape),
    /// Ô gõ một dòng. `make` tạo hành động khi nhấn Enter.
    /// `secret` là ô khoá bí mật: chữ hiện thành dấu chấm.
    Input { hint: String, style: TextStyle, make: fn(String) -> A, live: Option<Live<A>>, secret: bool },
    /// Ảnh trực tiếp của một cửa sổ, phủ kín nút và cắt phần thừa. Windows vẽ ảnh đè lên mọi thứ trong cùng cửa sổ,
    /// nên không đặt gì lên trên nút này. Độ mờ lấy theo [`Node::opacity`], góc bo theo [`Node::radius`].
    Window(WindowId),
    /// Mặt vẽ `CompositionSurfaceBrush` từ ngoài (ví dụ bìa album động), hỗ trợ bo góc, làm mờ GPU và mờ dần.
    Surface(crate::surface::Surface),
    Space,
}

/// Ô gõ báo từng thay đổi, và nhận nội dung từ bên ngoài.
#[derive(Clone, PartialEq)]
pub struct Live<A> {
    /// Nội dung bên ngoài đang biết. Ô chỉ lấy nó khi `turn` đổi, còn lại chữ trong ô là do người dùng gõ: tay gõ nhanh hơn
    /// vòng cập nhật nên hai bên lệch nhau là chuyện thường.
    pub value: String,
    pub turn: u32,
    pub typed: fn(String) -> A,
    /// Mũi tên lên xuống, Enter. Mũi tên trái phải chỉ gửi khi ô trống. Trả `None` thì ô tự xử lý như thường.
    pub nav: fn(Nav) -> Option<A>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Wheel<A> {
    /// Kéo dọc theo từng dòng, nhường con lăn cho thao tác lật trang.
    Pan(fn(i32) -> A),
    Plain(fn(i32) -> A),
    Named(String, fn(String, i32) -> A),
    /// A fixed header can forward the wheel to its scrolling list.
    Scroll(Key),
}

/// Đồng hồ và mốc ký tự của lớp chữ. Thay đổi chúng không làm bẩn mặt vẽ.
#[derive(Clone, Debug, PartialEq)]
pub struct Sweep {
    pub position: u64,
    pub playing: bool,
    pub marks: Vec<(u64, usize)>,
}

impl Sweep {
    /// Từng chữ trên hàng của nó, để nảy và sáng riêng. Mốc cuối câu không có chữ nên không sinh đoạn.
    pub(crate) fn words(&self, s: &str, style: TextStyle, width: f32) -> Vec<SweepWord> {
        let Ok(layout) = crate::text::shape(s, style, width + 0.02) else { return Vec::new() };
        let height = style.line * style.size;
        let place = |index| {
            let (x, y) = crate::text::caret_xy(s, style, width + 0.02, index);
            (x, ((y / height).round() as u32).min(layout.lines.saturating_sub(1)))
        };
        let count = s.chars().count();
        // Câu quá nhiều mốc thì gộp, để số lớp không theo dữ liệu từ mạng.
        let step = self.marks.len().div_ceil(MAX_WORDS).max(1);
        let marks: Vec<_> = self.marks.iter().copied().step_by(step)
            .chain(self.marks.last().copied().filter(|_| step > 1)).collect();
        let mut out = Vec::with_capacity(marks.len());
        for (i, &(start, at)) in marks.iter().enumerate() {
            if at >= count {
                break;
            }
            let (x, row) = place(at);
            let next = marks.get(i + 1);
            // Có nguồn chỉ ghi mốc bắt đầu từ cuối.
            let end = next.map_or(start + 400, |n| n.0).max(start + 1);
            let (to, last) = next.filter(|n| n.1 < count).map(|n| place(n.1))
                .unwrap_or((width, layout.lines.saturating_sub(1)));
            // Một từ dài hoặc nhóm mốc có thể phủ nhiều hàng. Chia cùng khoảng hát cho các hàng đó.
            let first = if i == 0 { 0 } else { row };
            let last = last.max(first);
            let pieces = u64::from(last - first) + u64::from(to > 0. || last == first);
            let time = |part: u64| start + (end - start) * part / pieces;
            for line in first..=last {
                let part = u64::from(line - first);
                if part == pieces { break; }
                let start = time(part);
                out.push(SweepWord {
                    x: if i != 0 && line == row { x } else { 0. },
                    to: if line == last { to } else { width },
                    top: line as f32 * height, height, start, end: time(part + 1).max(start + 1),
                });
            }
        }
        out
    }

    /// Đổi vị trí ký tự sang toạ độ từng hàng bằng chính bố cục DirectWrite dùng để vẽ.
    pub(crate) fn rows(&self, s: &str, style: TextStyle, width: f32) -> Vec<SweepRow> {
        let Ok(layout) = crate::text::shape(s, style, width + 0.02) else { return Vec::new() };
        let height = style.line * style.size;
        let mut rows: Vec<_> = (0..layout.lines).map(|i| SweepRow {
            top: i as f32 * height, height, points: Vec::new(), x: 0.,
        }).collect();
        for &(ms, index) in &self.marks {
            let (x, y) = crate::text::caret_xy(s, style, width + 0.02, index);
            // Đầu nét chữ có thể chênh vài pixel so với mép trên của hàng.
            let at = ((y / height).round() as usize).min(rows.len().saturating_sub(1));
            for (i, row) in rows.iter_mut().enumerate() {
                let to = if at < i { 0. } else if at > i { width } else { x };
                row.points.push((ms, to));
            }
        }
        for row in &mut rows {
            let i = row.points.partition_point(|&(t, _)| t <= self.position);
            if i == row.points.len() && i > 0 {
                // Có nguồn chỉ ghi mốc bắt đầu từ cuối. Tới đó bật trọn từ, không đoán thời lượng.
                row.x = width;
            } else if i != 0 {
                let (t, x) = row.points[i-1];
                row.x = row.points.get(i).map_or(x, |&(end, to)| {
                    x + (to - x) * ((self.position - t) as f32 / (end - t) as f32)
                });
            }
        }
        rows
    }
}

const MAX_WORDS: usize = 32;

pub(crate) struct SweepWord {
    pub x: f32,
    pub to: f32,
    pub top: f32,
    pub height: f32,
    pub start: u64,
    pub end: u64,
}

pub(crate) struct SweepRow {
    pub top: f32,
    pub height: f32,
    pub x: f32,
    pub points: Vec<(u64, f32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node<A> {
    pub kind: Kind<A>,
    pub w: Len,
    pub h: Len,
    pub max_w: Option<f32>,
    pub max_h: Option<f32>,
    /// Trái, trên, phải, dưới.
    pub pad: [f32; 4],
    pub gap: f32,
    pub justify: Align,
    pub align: Align,
    pub fill: Option<Fill>,
    /// Nền khi rê chuột, phủ lên `fill`.
    pub hover: Option<Color>,
    pub hover_width: Option<f32>,
    /// Top and bottom hit slop to exclude from hover paint and tooltip anchors.
    pub feedback_inset: [f32; 2],
    pub radius: f32,
    /// Màu chữ và màu icon một màu. Con không đặt thì lấy của cha.
    pub color: Option<Color>,
    pub opacity: f32,
    pub outline: bool,
    /// Its colors already suit its own background. Do not adapt them to the theme around it.
    pub own_ink: bool,
    pub key: Option<Key>,
    pub motion: Motion,
    /// Cuộn dọc khi nội dung cao hơn khung. Nút phải có `key` để nhớ vị trí cuộn.
    pub scroll: bool,
    /// Animate wheel steps using the compositor scroll spring.
    pub spring_wheel: bool,
    /// Chỉ cho nút `scroll`: cuộn tới một con.
    pub reveal: Option<Reveal>,
    /// Lún xuống còn tỉ lệ này khi nhấn.
    pub press: f32,
    pub on: Vec<(Gesture, A)>,
    /// Nhấn giữ trái (hoặc chạm) đủ lâu mà không kéo quá ngưỡng.
    pub hold: Option<A>,
    /// Lắc nhẹ quanh giữa lớp; giá trị là hạt giống để lệch pha.
    pub wiggle: Option<u64>,
    /// Lăn chuột, nhận số nấc.
    pub wheel: Option<Wheel<A>>,
    pub drag: Option<Drag<A>>,
    /// Kéo nút đi chỗ khác, thả ở đâu thì nút có cùng nhóm nhận: xem [`Drop`].
    pub carry: Option<u64>,
    pub accept: Option<Drop<A>>,
    /// Món trong một hàng kéo đổi chỗ được, xem [`Sort`].
    pub sort: Option<Sort<A>>,
    /// Lớp phủ như menu: mọi thứ bên trong nhận chuột trước phần nằm dưới, dù phần đó sâu hơn trong cây.
    pub over: bool,
    /// Kéo nút này ra ngoài để thả file vào ứng dụng khác (`DoDragDrop`, `CF_HDROP`).
    pub drag_file: Option<pilune_core::shelf::DragFiles>,
    /// Phóng to cả lớp của nút này, như icon trên Dock. Cần có khoá.
    pub zoom: Option<Zoom>,
    pub sweep: Option<Box<Sweep>>,
    /// Đặt ở nút gốc của khung: báo chỗ của chuột theo chiều ngang mỗi khi nó đi trên một nút bấm trong khung,
    /// và báo `None` một lần khi nó rời đi.
    pub follow: Option<Follow<A>>,
    /// Pointer and entry progress bits that drove this layout. None lets it settle.
    pub pointer_x: Option<(i32, u32)>,
    /// Đặt ở nút gốc của khung không có ô gõ: nhận phím mũi tên, Enter, `Shift+F10` hoặc phím Menu.
    pub on_nav: Option<fn(TrayNav) -> Option<A>>,
    /// Đặt ở nút gốc của khung không có ô gõ: nhận phím điều hướng mở rộng (như Dấu cách, Ctrl+P, Del trong xem trước).
    pub on_keys: Option<fn(Nav) -> Option<A>>,
    /// Tên đọc cho công cụ hỗ trợ. Rê chuột 0,4 giây thì hiện tên này khi `tip` bật.
    pub label: Option<String>,
    pub control: Control,
    pub tip: bool,
    /// Chú giải tức thời chỉ nhận đúng vùng vẽ, dùng cho ô dữ liệu nhỏ sát nhau.
    pub instant_tip: bool,
}

/// Cách hích một lớp, xem `Win::kick`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kick {
    /// Phồng nhẹ rồi về cỡ cũ, như icon vừa đón cửa sổ thu về.
    Swell,
    /// Nhảy khỏi mép màn hình một nhịp, như icon của app đang mở. `down` khi thanh ở trên.
    Hop { down: bool },
}

/// Hành động ứng với chỗ của chuột, xem [`Node::follow`].
pub type Follow<A> = fn(Option<f32>) -> A;

/// Lớp phóng to `by` lần quanh điểm giữa hàng `y` của nút, chỗ của nó trong bố cục không đổi. Có giá trị này thì lớp
/// được vẽ sẵn ở cỡ lớn, nên đổi `by` không phải vẽ lại và phóng to vẫn nét.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zoom {
    pub by: f32,
    pub y: f32,
}

/// Cuộn tới con có khoá `key` mỗi khi `turn` đổi. `turn` đứng yên thì người dùng cuộn đi đâu cũng được.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reveal {
    pub follow_end: bool,
    pub key: Key,
    pub turn: u32,
    /// Đưa con lên sát mép trên. Không thì chỉ cuộn vừa đủ để thấy trọn con đó, đang thấy trọn thì đứng yên.
    pub top: bool,
}

/// Kéo ngang trong nút, hoặc bấm vào một chỗ trong nút.
#[derive(Clone, Debug, PartialEq)]
pub struct Drag<A> {
    /// Nhận `slot` và vị trí từ 0 tới 1.
    pub make: fn(u64, f32) -> A,
    pub slot: u64,
    /// Khoảng cách từ mỗi đầu nút tới vị trí 0 và 1, bằng bán kính núm kéo.
    pub inset: f32,
    pub vertical: bool,
}

impl<A> Drag<A> {
    pub fn value(&self, x: f32, y: f32, w: f32, h: f32) -> A {
        if self.vertical { self.at(y, h) } else { self.at(x, w) }
    }

    /// Hành động khi chuột ở `x`, tính từ mép trái của nút rộng `w`.
    pub fn at(&self, x: f32, w: f32) -> A {
        (self.make)(self.slot, ((x - self.inset) / (w - 2.0 * self.inset).max(1.0)).clamp(0.0, 1.0))
    }
}

/// Nút nhận thứ đang được kéo. `make` nhận giá trị `carry` của nút bị kéo.
#[derive(Clone, Debug, PartialEq)]
pub struct Drop<A> {
    pub make: fn(u64, u64) -> A,
    /// Tham số thứ hai của `make`, để biết thả vào đâu.
    pub slot: u64,
}

/// Món trong một hàng ngang mà người dùng kéo để đổi chỗ. Trong lúc kéo, `make` được báo mỗi khi món tới gần một món khác,
/// nên bên ngoài xếp lại hàng ngay và các món kia dạt ra. Nút gốc của khung thì cả khung đi theo chuột, nút khác thì là
/// bóng của nó.
#[derive(Clone, Debug, PartialEq)]
pub struct Sort<A> {
    pub id: u64,
    /// Món đang kéo chỉ nhường chỗ với các món cùng nhóm (nhóm cụm và nhóm app tách riêng).
    pub group: u64,
    /// `None` là món đứng yên, chỉ làm mốc cho món khác.
    pub make: Option<fn(u64, Sorted) -> A>,
    /// Kéo lên phần giữa của món khác thì báo [`Sorted::Over`] thay vì đổi chỗ ngay.
    pub nest: bool,
    /// Khoảng cách rời khỏi hàng để báo [`Sorted::Away`]; `0` dùng mặc định.
    pub away: f32,
    /// Chỉ kéo đi được, không làm mốc cho món khác (như mục trong kho kéo vào pill).
    pub source: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    Plain,
    Toggle(bool),
    Slider { min: u8, max: u8, value: u8 },
    ListItem,
}

impl<A> Node<A> {
    pub fn new(kind: Kind<A>) -> Self {
        Self {
            kind,
            w: Len::Fit,
            h: Len::Fit,
            max_w: None,
            max_h: None,
            pad: [0.0; 4],
            gap: 0.0,
            justify: Align::Start,
            align: Align::Start,
            fill: None,
            hover: None,
            hover_width: None,
            feedback_inset: [0.; 2],
            radius: 0.0,
            color: None,
            opacity: 1.0,
            outline: false,
            own_ink: false,
            key: None,
            motion: Motion::Slide,
            scroll: false,
            spring_wheel: false,
            reveal: None,
            press: 1.0,
            on: vec![],
            hold: None,
            wiggle: None,
            wheel: None,
            drag: None,
            carry: None,
            accept: None,
            sort: None,
            over: false,
            drag_file: None,
            zoom: None,
            sweep: None,
            follow: None,
            pointer_x: None,
            on_nav: None,
            on_keys: None,
            label: None,
            control: Control::Plain,
            tip: false,
            instant_tip: false,
        }
    }
    pub fn size(self, w: f32, h: f32) -> Self {
        self.w(Len::Px(w)).h(Len::Px(h))
    }
    pub fn w(mut self, v: Len) -> Self {
        self.w = v;
        self
    }
    pub fn h(mut self, v: Len) -> Self {
        self.h = v;
        self
    }
    /// Chiếm hết phần còn trống theo chiều ngang.
    pub fn grow(self) -> Self {
        self.w(Len::Fill(1.0))
    }
    pub fn max_w(mut self, v: f32) -> Self {
        self.max_w = Some(v);
        self
    }
    pub fn max_h(mut self, v: f32) -> Self {
        self.max_h = Some(v);
        self
    }
    /// Trái, trên, phải, dưới.
    pub fn pad(mut self, l: f32, t: f32, r: f32, b: f32) -> Self {
        self.pad = [l, t, r, b];
        self
    }
    pub fn gap(mut self, v: f32) -> Self {
        self.gap = v;
        self
    }
    pub fn justify(mut self, v: Align) -> Self {
        self.justify = v;
        self
    }
    pub fn align(mut self, v: Align) -> Self {
        self.align = v;
        self
    }
    /// Con nằm giữa cả hai chiều.
    pub fn center(self) -> Self {
        self.justify(Align::Center).align(Align::Center)
    }
    pub fn fill(mut self, v: Fill) -> Self {
        self.fill = Some(v);
        self
    }
    pub fn bg(self, c: Color) -> Self {
        self.fill(Fill::Color(c))
    }
    pub fn hover(mut self, c: Color) -> Self {
        self.hover = Some(c);
        self
    }
    pub fn radius(mut self, v: f32) -> Self {
        self.radius = v;
        self
    }
    pub fn color(mut self, c: Color) -> Self {
        self.color = Some(c);
        self
    }
    pub fn opacity(mut self, v: f32) -> Self {
        self.opacity = v;
        self
    }
    pub fn key(mut self, k: Key, m: Motion) -> Self {
        self.key = Some(k);
        self.motion = m;
        self
    }
    pub fn scroll(mut self) -> Self {
        self.scroll = true;
        self
    }
    pub fn control(mut self, control: Control) -> Self {
        self.control = control;
        self
    }

    /// Nút bấm: nhận cú bấm trái, có tên, lún nhẹ khi nhấn.
    pub fn button(mut self, label: impl Into<String>, a: A) -> Self {
        self.label = Some(label.into());
        self.press = 0.96;
        self.on(Gesture::Click, a)
    }
    pub fn on(mut self, g: Gesture, a: A) -> Self {
        self.on.push((g, a));
        self
    }
    /// Nhấn giữ ~500 ms, không kéo quá ngưỡng, rồi thả không gửi thêm [`Gesture::Click`].
    pub fn on_hold(mut self, a: A) -> Self {
        self.hold = Some(a);
        self
    }
    pub fn wiggle(mut self, seed: u64) -> Self {
        self.wiggle = Some(seed);
        self
    }
    pub fn pan_lines(mut self, f: fn(i32) -> A) -> Self {
        self.wheel = Some(Wheel::Pan(f));
        self
    }
    pub fn wheel(mut self, f: fn(i32) -> A) -> Self {
        self.wheel = Some(Wheel::Plain(f));
        self
    }
    pub fn wheel_for(mut self, id: String, f: fn(String, i32) -> A) -> Self {
        self.wheel = Some(Wheel::Named(id, f));
        self
    }
    pub fn reveal(mut self, key: Key, turn: u32, top: bool) -> Self {
        self.reveal = Some(Reveal {
            key,
            turn,
            top,
            follow_end: false,
        });
        self
    }
    pub fn drag_y(mut self, slot: u64, inset: f32, make: fn(u64, f32) -> A) -> Self {
        self.drag = Some(Drag { make, slot, inset, vertical: true });
        self
    }

    pub fn drag(mut self, slot: u64, inset: f32, make: fn(u64, f32) -> A) -> Self {
        self.drag = Some(Drag { make, slot, inset, vertical: false });
        self
    }
    pub fn over(mut self) -> Self {
        self.over = true;
        self
    }
    pub fn sort(self, id: u64, make: Option<fn(u64, Sorted) -> A>) -> Self {
        self.sort_in(0, id, make)
    }
    pub fn sort_in(mut self, group: u64, id: u64, make: Option<fn(u64, Sorted) -> A>) -> Self {
        self.sort = Some(Sort { id, group, make, nest: false, away: 0.0, source: false });
        self
    }
    pub fn sort_source(mut self) -> Self {
        if let Some(s) = &mut self.sort {
            s.source = true;
        }
        self
    }
    pub fn sort_nest(mut self) -> Self {
        if let Some(s) = &mut self.sort {
            s.nest = true;
        }
        self
    }
    pub fn sort_away(mut self, px: f32) -> Self {
        if let Some(s) = &mut self.sort {
            s.away = px;
        }
        self
    }
    pub fn carry(mut self, id: u64) -> Self {
        self.carry = Some(id);
        self
    }
    pub fn accept(mut self, slot: u64, make: fn(u64, u64) -> A) -> Self {
        self.accept = Some(Drop { make, slot });
        self
    }
    /// Kéo nút này ra ngoài cửa sổ để thả file vào ứng dụng khác (`DoDragDrop`, `CF_HDROP`).
    pub fn drag_file(self, path: impl Into<String>) -> Self {
        self.drag_files(pilune_core::shelf::DragFiles { paths_only: false, path: path.into(), group: None })
    }

    pub fn drag_files(mut self, paths: pilune_core::shelf::DragFiles) -> Self {
        self.drag_file = Some(paths);
        if self.carry.is_none() {
            self.carry = Some(u64::MAX);
        }
        self
    }
    pub fn zoom(mut self, by: f32, y: f32) -> Self {
        self.zoom = Some(Zoom { by, y });
        self
    }
    pub fn follow(mut self, f: Follow<A>) -> Self {
        self.follow = Some(f);
        self
    }
    pub fn on_nav(mut self, f: fn(TrayNav) -> Option<A>) -> Self {
        self.on_nav = Some(f);
        self
    }
    pub fn on_keys(mut self, f: fn(Nav) -> Option<A>) -> Self {
        self.on_keys = Some(f);
        self
    }
    pub fn instant_tip(mut self, label: impl Into<String>) -> Self {
        self.instant_tip = true;
        self.tip(label)
    }
    pub fn tip(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self.tip = true;
        self
    }

    /// Nhân mọi số đo pixel của cả cây với `k` để thu nhỏ hoặc phóng đều.
    pub fn shrink(self, k: f32) -> Self {
        let Self {
            kind,
            w,
            h,
            max_w,
            max_h,
            pad,
            gap,
            justify,
            align,
            fill,
            hover,
            hover_width,
            feedback_inset,
            radius,
            color,
            opacity,
            outline,
            own_ink,
            key,
            motion,
            scroll,
            spring_wheel,
            reveal,
            press,
            on,
            hold,
            wiggle,
            wheel,
            drag,
            carry,
            accept,
            sort,
            over,
            drag_file,
            zoom,
            sweep,
            follow,
            pointer_x,
            on_nav,
            on_keys,
            label,
            control,
            tip,
            instant_tip,
        } = self;
        let kind = match kind {
            Kind::Row(kids) => Kind::Row(kids.into_iter().map(|c| c.shrink(k)).collect()),
            Kind::Col(kids) => Kind::Col(kids.into_iter().map(|c| c.shrink(k)).collect()),
            Kind::Stack(kids) => Kind::Stack(kids.into_iter().map(|c| c.shrink(k)).collect()),
            Kind::Text(s, style) => Kind::Text(s, scale_style(style, k)),
            Kind::Icon(ic, size) => Kind::Icon(ic, size * k),
            Kind::Pic(p) => Kind::Pic(p),
            Kind::Shape(sh) => Kind::Shape(scale_shape(sh, k)),
            Kind::Input { hint, style, make, live, secret } => {
                Kind::Input { hint, style: scale_style(style, k), make, live, secret }
            }
            Kind::Window(win) => Kind::Window(win),
            Kind::Surface(mut s) => {
                s.blur *= k;
                Kind::Surface(s)
            }
            Kind::Space => Kind::Space,
        };
        Self {
            kind,
            w: scale_len(w, k),
            h: scale_len(h, k),
            max_w: max_w.map(|v| v * k),
            max_h: max_h.map(|v| v * k),
            pad: pad.map(|v| v * k),
            gap: gap * k,
            justify,
            align,
            fill: fill.map(|f| scale_fill(f, k)),
            hover,
            hover_width,
            feedback_inset: feedback_inset.map(|v| v * k),
            radius: radius * k,
            color,
            opacity,
            outline,
            own_ink,
            key,
            motion,
            scroll,
            spring_wheel,
            reveal,
            press,
            on,
            hold,
            wiggle,
            wheel,
            drag: drag.map(|Drag { make, slot, inset, vertical }| Drag { make, slot, inset: inset * k, vertical }),
            carry,
            accept,
            over,
            sort: sort.map(|Sort { id, group, make, nest, away, source }| {
                Sort { id, group, make, nest, away: away * k, source }
            }),
            drag_file,
            sweep,
            zoom: zoom.map(|Zoom { by, y }| Zoom { by, y: y * k }),
            follow,
            pointer_x,
            on_nav,
            on_keys,
            label,
            control,
            tip,
            instant_tip,
        }
    }

    /// Bỏ hết cử chỉ, kéo, thả, cuộn, khoá, nhãn và nền rê chuột của cả cây; biến ô gõ thành chữ gợi ý mờ.
    pub fn inert(self) -> Self {
        let Self {
            kind,
            w,
            h,
            max_w,
            max_h,
            pad,
            gap,
            justify,
            align,
            fill,
            hover: _,
            hover_width: _,
            feedback_inset: _,
            radius,
            color,
            opacity,
            outline,
            own_ink,
            key: _,
            motion: _,
            scroll: _,
            spring_wheel: _,
            reveal: _,
            press: _,
            on: _,
            hold: _,
            wiggle: _,
            wheel: _,
            drag: _,
            carry: _,
            accept: _,
            sort: _,
            over: _,
            drag_file: _,
            zoom: _,
            sweep: _,
            follow: _,
            pointer_x: _,
            on_nav: _,
            on_keys: _,
            label: _,
            control: _,
            tip: _,
            instant_tip: _,
        } = self;
        let (kind, color) = match kind {
            Kind::Row(kids) => (Kind::Row(kids.into_iter().map(Self::inert).collect()), color),
            Kind::Col(kids) => (Kind::Col(kids.into_iter().map(Self::inert).collect()), color),
            Kind::Stack(kids) => (Kind::Stack(kids.into_iter().map(Self::inert).collect()), color),
            Kind::Input { hint, style, make: _, live: _, secret: _ } => (Kind::Text(hint, style), Some(MUTED)),
            Kind::Text(s, style) => (Kind::Text(s, style), color),
            Kind::Icon(ic, size) => (Kind::Icon(ic, size), color),
            Kind::Pic(p) => (Kind::Pic(p), color),
            Kind::Shape(sh) => (Kind::Shape(sh), color),
            Kind::Window(win) => (Kind::Window(win), color),
            Kind::Surface(s) => (Kind::Surface(s), color),
            Kind::Space => (Kind::Space, color),
        };
        Self {
            kind,
            w,
            h,
            max_w,
            max_h,
            pad,
            gap,
            justify,
            align,
            fill,
            hover: None,
            hover_width: None,
            feedback_inset: [0.; 2],
            radius,
            color,
            opacity,
            outline,
            own_ink,
            key: None,
            motion: Motion::Slide,
            scroll: false,
            spring_wheel: false,
            reveal: None,
            press: 1.0,
            on: vec![],
            hold: None,
            wiggle: None,
            wheel: None,
            drag: None,
            carry: None,
            accept: None,
            sort: None,
            over: false,
            drag_file: None,
            zoom: None,
            sweep: None,
            follow: None,
            pointer_x: None,
            on_nav: None,
            on_keys: None,
            label: None,
            control: Control::Plain,
            tip: false,
            instant_tip: false,
        }
    }
}

fn scale_len(len: Len, k: f32) -> Len {
    match len {
        Len::Fit => Len::Fit,
        Len::Px(v) => Len::Px(v * k),
        Len::Fill(v) => Len::Fill(v),
    }
}

fn scale_style(style: TextStyle, k: f32) -> TextStyle {
    TextStyle { size: style.size * k, spacing: style.spacing * k, ..style }
}

fn scale_fill(fill: Fill, k: f32) -> Fill {
    match fill {
        Fill::Color(c) => Fill::Color(c),
        Fill::Down(stops) => Fill::Down(stops.into_iter().map(|(y, c)| (y * k, c)).collect()),
        Fill::Fade(stops) => Fill::Fade(stops),
        Fill::Pic(p) => Fill::Pic(p),
        Fill::Mica(p, bounds) => Fill::Mica(p, bounds.map(|v| v * k)),
        Fill::Glass(inner) => Fill::Glass(Box::new(scale_fill(*inner, k))),
        Fill::Lens(lens, inner) => Fill::Lens(Lens { bounds: lens.bounds.map(|v| v * k), ..lens }, Box::new(scale_fill(*inner, k))),
    }
}

fn scale_shape(shape: Shape, k: f32) -> Shape {
    match shape {
        Shape::Dots { .. } | Shape::Qr(_) => shape,
        Shape::Terminal(row) => Shape::Terminal(row),
        Shape::Ring { radius, width, value, color, track } => {
            Shape::Ring { radius: radius * k, width: width * k, value, color, track }
        }
        Shape::Bar { value, color, track } => Shape::Bar { value, color, track },
        Shape::Line { points, width, color, area } => Shape::Line { points, width: width * k, color, area },
        Shape::Edge { width, value, color } => Shape::Edge { width: width * k, value, color },
    }
}

pub fn row<A>(c: impl Into<Vec<Node<A>>>) -> Node<A> {
    Node::new(Kind::Row(c.into())).align(Align::Center)
}
pub fn col<A>(c: impl Into<Vec<Node<A>>>) -> Node<A> {
    Node::new(Kind::Col(c.into())).align(Align::Stretch)
}
pub fn stack<A>(c: impl Into<Vec<Node<A>>>) -> Node<A> {
    Node::new(Kind::Stack(c.into()))
}
pub fn text<A>(s: impl Into<String>, size: f32, weight: u32) -> Node<A> {
    Node::new(Kind::Text(s.into(), TextStyle::new(size, weight)))
}
/// `size` là cạnh của ô chứa icon.
pub fn icon<A>(name: &'static str, size: f32) -> Node<A> {
    Node::new(Kind::Icon(Icon(name), size)).size(size, size)
}
pub fn pic<A>(p: &Pic, w: f32, h: f32) -> Node<A> {
    Node::new(Kind::Pic(p.clone())).size(w, h)
}
pub fn surface<A>(s: crate::surface::Surface, w: f32, h: f32) -> Node<A> {
    Node::new(Kind::Surface(s)).size(w, h)
}
pub fn shape<A>(s: Shape, w: Len, h: Len) -> Node<A> {
    Node::new(Kind::Shape(s)).w(w).h(h)
}
pub fn space<A>() -> Node<A> {
    Node::new(Kind::Space).grow()
}

/// Màu mặc định của chữ khi không nút nào đặt màu.
pub const INK: Color = WHITE;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn karaoke_keeps_all_wrapped_rows() {
        let _ink = crate::Ink::new().unwrap();
        let s = "Chở mùa qua ô cửa";
        let style = TextStyle { lines: 12, line: 1.26, ..TextStyle::new(24., 700) };
        let sweep = Sweep { position: 100, playing: false, marks: vec![(0, 0), (900, s.chars().count())] };
        let rows = sweep.rows(s, style, 110.);
        assert!(rows.len() > 1);
        let words = sweep.words(s, style, 110.);
        assert!(rows.iter().all(|row| words.iter().any(|w| w.top == row.top)));
    }

    #[test]
    fn karaoke_uses_real_text_positions() {
        let _ink = crate::Ink::new().unwrap();
        let s = "Chở mùa qua ô cửa";
        let style = TextStyle { lines: 12, line: 1.26, ..TextStyle::new(24., 700) };
        let sweep = Sweep { position: 11500, playing: false, marks: vec![(9000,0),(11000,8),(12000,12),(14000,17)] };
        let rows = sweep.rows(s, style, 386.);
        assert_eq!(rows.len(), 1);
        assert!((80.0..180.0).contains(&rows[0].x), "{:?}", rows[0].points);
        let last = Sweep { position: 12000, playing: false, marks: vec![(9000, 0), (12000, 12)] };
        assert_eq!(last.rows(s, style, 386.)[0].x, 386.);
        let wrapped = sweep.rows(s, style, 110.);
        assert!(wrapped.len() > 1 && wrapped[0].x > 80.);
    }

    #[test]
    fn keys_are_stable_and_distinct() {
        assert_eq!(Key::of("pill"), Key::of("pill"));
        assert_ne!(Key::at("tray", 1), Key::at("tray", 2));
    }

    #[test]
    fn shrink_scales_every_measurement_in_the_tree() {
        let style = TextStyle { font: Font::Code, spacing: -1.0, lines: 2, ..TextStyle::new(20.0, 700) };
        let tree: Node<()> = col([
            row([
                Node::new(Kind::Text("14:05".into(), style)).max_w(100.0).max_h(40.0),
                icon("f-play", 24.0),
                shape(
                    Shape::Ring { radius: 10.0, width: 3.0, value: 0.7, color: WHITE, track: MUTED },
                    Len::Px(24.0),
                    Len::Fill(1.0),
                ),
                shape(Shape::Line { points: vec![0.2, 0.8], width: 2.0, color: WHITE, area: None }, Len::Px(40.0), Len::Px(16.0)),
                shape(Shape::Edge { width: 2.0, value: 1.0, color: WHITE }, Len::Fill(1.0), Len::Fill(1.0)),
                Node::new(Kind::Input { hint: "Gõ".into(), style, make: |_| (), live: None, secret: false }),
            ])
            .gap(10.0)
            .pad(12.0, 8.0, 14.0, 6.0)
            .radius(18.0)
            .drag(1, 6.0, |_, _| ())
            .zoom(1.5, 20.0)
            .sort_in(2, 9, None)
            .sort_away(30.0)
            .sort_source(),
        ])
        .size(200.0, 100.0)
        .fill(Fill::Glass(Box::new(Fill::Down(vec![(0.0, WHITE), (200.0, MUTED)]))));

        let s = tree.shrink(0.5);
        assert_eq!((s.w, s.h), (Len::Px(100.0), Len::Px(50.0)));
        assert_eq!(
            s.fill,
            Some(Fill::Glass(Box::new(Fill::Down(vec![(0.0, WHITE), (100.0, MUTED)]))))
        );
        let Kind::Col(cols) = &s.kind else { panic!() };
        let r = &cols[0];
        assert_eq!((r.gap, r.pad, r.radius), (5.0, [6.0, 4.0, 7.0, 3.0], 9.0));
        assert_eq!(r.drag.as_ref().unwrap().inset, 3.0);
        assert_eq!(r.zoom, Some(Zoom { by: 1.5, y: 10.0 }));
        assert_eq!(r.sort.as_ref().map(|x| (x.away, x.source)), Some((15.0, true)));

        let Kind::Row(kids) = &r.kind else { panic!() };
        assert_eq!((kids[0].max_w, kids[0].max_h), (Some(50.0), Some(20.0)));
        assert_eq!(
            kids[0].kind,
            Kind::Text("14:05".into(), TextStyle { font: Font::Code, spacing: -0.5, lines: 2, ..TextStyle::new(10.0, 700) })
        );
        assert_eq!(kids[1].kind, Kind::Icon(Icon("f-play"), 12.0));
        assert_eq!((kids[1].w, kids[1].h), (Len::Px(12.0), Len::Px(12.0)));
        assert_eq!((kids[2].w, kids[2].h), (Len::Px(12.0), Len::Fill(1.0)));
        assert_eq!(
            kids[2].kind,
            Kind::Shape(Shape::Ring { radius: 5.0, width: 1.5, value: 0.7, color: WHITE, track: MUTED })
        );
        assert_eq!(
            kids[3].kind,
            Kind::Shape(Shape::Line { points: vec![0.2, 0.8], width: 1.0, color: WHITE, area: None })
        );
        assert_eq!(
            kids[4].kind,
            Kind::Shape(Shape::Edge { width: 1.0, value: 1.0, color: WHITE })
        );
        match &kids[5].kind {
            Kind::Input { style: st, .. } => assert_eq!((st.size, st.spacing, st.line), (10.0, -0.5, 1.25)),
            other => panic!("không phải Input: {other:?}"),
        }
    }

    #[test]
    fn inert_strips_all_interactions_keys_scroll_and_turns_input_into_muted_text() {
        let input = Node::new(Kind::Input {
            hint: "Thêm việc".into(),
            style: TextStyle::new(14.0, 500),
            make: |_| (),
            live: Some(Live { value: "abc".into(), turn: 2, typed: |_| (), nav: |_| None }),
            secret: true,
        })
        .color(WHITE)
        .key(Key::of("inp"), Motion::Slide);
        let child = row([input])
            .hover(WHITE.alpha(0.1))
            .button("Nút con", ())
            .tip("Gợi ý")
            .wheel(|_| ())
            .drag(1, 4.0, |_, _| ())
            .carry(5)
            .accept(6, |_, _| ())
            .sort_in(2, 7, Some(|_, _| ()))
            .drag_file("a.txt")
            .zoom(1.3, 10.0)
            .key(Key::of("child"), Motion::Roll);
        let root = col([child])
            .scroll()
            .reveal(Key::of("child"), 1, false)
            .follow(|_| ())
            .on_nav(|_| None)
            .on_keys(|_| None)
            .key(Key::of("root"), Motion::PageForward)
            .inert();

        assert!(root.key.is_none() && !root.scroll && root.reveal.is_none());
        assert!(root.follow.is_none() && root.on_nav.is_none() && root.on_keys.is_none());
        let Kind::Col(cols) = &root.kind else { panic!() };
        let c = &cols[0];
        assert!(c.on.is_empty() && c.hover.is_none() && c.label.is_none() && !c.tip);
        assert!(c.wheel.is_none() && c.drag.is_none() && c.carry.is_none() && c.accept.is_none());
        assert!(c.sort.is_none() && c.drag_file.is_none() && c.zoom.is_none() && c.key.is_none());
        assert_eq!(c.press, 1.0);
        let Kind::Row(kids) = &c.kind else { panic!() };
        assert_eq!(kids[0].kind, Kind::Text("Thêm việc".into(), TextStyle::new(14.0, 500)));
        assert_eq!(kids[0].color, Some(MUTED));
        assert!(kids[0].key.is_none());
    }
}

#[test]
fn vertical_drag_uses_height_and_scroll_grip_tracks_content() {
    let node = row([]).drag_y(0, 5., |_, v| v);
    let drag = node.drag.unwrap();
    assert_eq!(drag.value(0., 50., 10., 100.), 0.5);
    assert_eq!(drag.value(10., -20., 10., 100.), 0.);
    assert_eq!(drag.value(10., 120., 10., 100.), 1.);
    assert_eq!(crate::hit::grip_height(100., 100.), 50.);
    assert_eq!(crate::hit::grip_height(100., 900.), 22.);
}
