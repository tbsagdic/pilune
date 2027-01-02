//! Đo và dựng chữ bằng DirectWrite với phông Hanken Grotesk nhúng sẵn.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
use windows::Win32::Globalization::{NormalizationC, NormalizeString};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_AXIS_TAG_WEIGHT, DWRITE_FONT_AXIS_VALUE,
    DWRITE_FONT_FAMILY_MODEL_TYPOGRAPHIC, DWRITE_FONT_FEATURE,
    DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, DWRITE_FONT_LINE_GAP_USAGE_DEFAULT,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL, IDWriteFont,
    DWRITE_GRID_FIT_MODE_DEFAULT, DWRITE_HIT_TEST_METRICS, DWRITE_LINE_METRICS,
    DWRITE_LINE_SPACING, DWRITE_LINE_SPACING_METHOD_UNIFORM, DWRITE_PIXEL_GEOMETRY_FLAT,
    DWRITE_RENDERING_MODE1_NATURAL_SYMMETRIC, DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_UNICODE_RANGE,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP, DWriteCreateFactory, IDWriteFactory,
    IDWriteFactory3, IDWriteFactory5, IDWriteFactory6, IDWriteFontCollection,
    IDWriteFontCollection2, IDWriteFontFallback, IDWriteInMemoryFontFileLoader,
    IDWriteRenderingParams, IDWriteTextFormat3, IDWriteTextLayout, IDWriteTextLayout1,
    IDWriteTextLayout2, IDWriteTextLayout4, IDWriteTypography,
};
use windows::core::{Interface, PCWSTR, w};

use crate::node::{Font, TextStyle};

static HANKEN_LATIN_TTF: &[u8] = include_bytes!("../assets/hanken-grotesk-latin.ttf");
static HANKEN_VIETNAMESE_TTF: &[u8] = include_bytes!("../assets/hanken-grotesk-vietnamese.ttf");

const HANKEN_FAMILY: PCWSTR = w!("Hanken Grotesk");
const SEGOE_VAR_FAMILY: PCWSTR = w!("Segoe UI Variable Text");
const SEGOE_UI_FAMILY: PCWSTR = w!("Segoe UI");
const EMOJI_FAMILY: PCWSTR = w!("Segoe UI Emoji");
const LOCALE_VI: PCWSTR = w!("vi-VN");
const MAX_DW_DIM: f32 = 1_000_000.0;
/// Layouts kept for drawing, about 37 KB each.
const SHAPE_CACHE_MAX: usize = 256;
/// Sizes kept for laying out, a few hundred bytes each. Must hold every text of the longest page: with fewer, each pass
/// over the page pushes out the texts the next pass asks for first.
const SIZE_CACHE_MAX: usize = 4096;
const FORMAT_CACHE_MAX: usize = 128;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct FormatKey {
    size_bits: u32,
    weight: u32,
    line_bits: u32,
    wrap: bool,
    with_ellipsis: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct StyleKey {
    font: Font,
    size_bits: u32,
    weight: u32,
    spacing_bits: u32,
    line_bits: u32,
    lines: u32,
    strikethrough: bool,
}

impl StyleKey {
    fn from_style(style: TextStyle) -> Self {
        Self {
            font: style.font,
            size_bits: style.size.to_bits(),
            weight: style.weight,
            spacing_bits: style.spacing.to_bits(),
            line_bits: style.line.to_bits(),
            lines: style.lines,
            strikethrough: style.strikethrough,
        }
    }
}

struct CachedShape {
    style: StyleKey,
    dw_max_w: f32,
    /// `None` once newer texts needed the room. The size stays.
    layout: Option<IDWriteTextLayout>,
    width: f32,
    height: f32,
    trimmed: bool,
    lines: u32,
    last_used: u64,
    used_at: Instant,
}

impl CachedShape {
    /// Khớp chính xác max_w hoặc một dòng chưa cắt mà vẫn lọt gọn trong max_w mới.
    fn fits(&self, style: StyleKey, dw_max_w: f32) -> bool {
        self.style == style
            && (self.dw_max_w.to_bits() == dw_max_w.to_bits()
                || (style.lines == 1 && !self.trimmed && self.width <= dw_max_w))
    }

    fn width(&self, max_w: f32) -> f32 {
        if self.trimmed && max_w.is_finite() { max_w.max(0.0) } else { self.width }
    }
}

struct TextCache {
    formats: HashMap<FormatKey, IDWriteTextFormat3>,
    shapes: HashMap<String, Vec<CachedShape>>,
    total_sizes: usize,
    total_shapes: usize,
    tick: u64,
}

impl TextCache {
    fn new() -> Self {
        Self {
            formats: HashMap::new(),
            shapes: HashMap::new(),
            total_sizes: 0,
            total_shapes: 0,
            tick: 0,
        }
    }

    fn next_tick(&mut self) -> u64 {
        self.tick = self.tick.wrapping_add(1);
        self.tick
    }

    fn find_mut(&mut self, s: &str, style: StyleKey, dw_max_w: f32) -> Option<&mut CachedShape> {
        let tick = self.next_tick();
        let entries = self.shapes.get_mut(s)?;
        let idx = entries.iter().position(|e| e.fits(style, dw_max_w))?;
        entries[idx].last_used = tick;
        entries[idx].used_at = Instant::now();
        Some(&mut entries[idx])
    }

    fn insert(&mut self, s: &str, entry: CachedShape) {
        if self.total_shapes >= SHAPE_CACHE_MAX {
            let cutoff = self.median_use(|e| e.layout.is_some());
            for e in self.shapes.values_mut().flatten().filter(|e| e.last_used < cutoff) {
                e.layout = None;
            }
            self.count();
        }
        if self.total_sizes >= SIZE_CACHE_MAX {
            let cutoff = self.median_use(|_| true);
            self.keep(|e| e.last_used >= cutoff);
        }
        let entries = self.shapes.entry(s.to_string()).or_default();
        // Shaped again because the layout was dropped: the old size gives way.
        let before = entries.len();
        entries.retain(|e| e.layout.is_some() || !e.fits(entry.style, entry.dw_max_w));
        entries.push(entry);
        self.total_sizes = self.total_sizes + entries.len() - before;
        self.total_shapes += 1;
    }

    fn median_use(&self, pick: impl Fn(&CachedShape) -> bool) -> u64 {
        let mut stamps: Vec<u64> = self.shapes.values().flatten().filter(|e| pick(e)).map(|e| e.last_used).collect();
        let mid = stamps.len() / 2;
        *stamps.select_nth_unstable(mid).1
    }

    fn keep(&mut self, keep: impl Fn(&CachedShape) -> bool) {
        self.shapes.retain(|_, v| {
            v.retain(&keep);
            !v.is_empty()
        });
        self.count();
    }

    fn count(&mut self) {
        self.total_sizes = self.shapes.values().map(Vec::len).sum();
        self.total_shapes = self.shapes.values().flatten().filter(|e| e.layout.is_some()).count();
    }
}

thread_local! {
    static TEXT_CACHE: RefCell<TextCache> = RefCell::new(TextCache::new());
    /// Độ lệch độ đậm chữ (-100, 0, +100) áp cho mọi chữ trên luồng này.
    static WEIGHT_SHIFT: Cell<i32> = const { Cell::new(0) };
}

/// Đặt độ dịch độ đậm chữ (-100 cho Mảnh, 0 cho Thường, +100 cho Đậm).
pub fn set_weight_shift(delta: i32) {
    WEIGHT_SHIFT.with(|w| w.set(delta));
}

/// Bỏ bố cục của văn bản riêng tư khi đóng trình soạn.
pub fn forget_text(text:&str) {
    TEXT_CACHE.with(|c|{
        let mut cache=c.borrow_mut();
        if cache.shapes.remove(text).is_some() { cache.count(); }
    });
}

/// Dung lượng phía Rust, không kể bộ nhớ nội bộ của DirectWrite.
pub fn cache_bytes() -> usize {
    TEXT_CACHE.with_borrow(|c| {
        c.formats.capacity() * size_of::<(FormatKey, IDWriteTextFormat3)>()
            + c.shapes.capacity() * size_of::<(String, Vec<CachedShape>)>()
            + c.shapes.iter().map(|(k, v)| k.capacity() + v.capacity() * size_of::<CachedShape>()).sum::<usize>()
    })
}

pub fn weight_shift() -> i32 {
    WEIGHT_SHIFT.with(Cell::get)
}

/// Áp độ dịch độ đậm chữ và chặn trong khoảng 300 tới 800.
pub fn effective_weight(weight: u32) -> u32 {
    let delta = weight_shift();
    if delta == 0 {
        weight
    } else {
        (weight as i32 + delta).clamp(300, 800) as u32
    }
}

/// Bỏ các bố cục chữ không dùng tới suốt `age`, trả về số bố cục đã bỏ. Mỗi cái giữ chừng 37 KB.
pub(crate) fn forget_unused(age: Duration) -> usize {
    TEXT_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        let before = cache.total_shapes;
        cache.keep(|e| e.used_at.elapsed() < age);
        before - cache.total_shapes
    })
}

/// Dải Unicode khớp `@font-face` tiếng Việt trong `docs/mockup/index.html`.
const VIETNAMESE_RANGES: &[DWRITE_UNICODE_RANGE] = &[
    DWRITE_UNICODE_RANGE { first: 0x0102, last: 0x0103 },
    DWRITE_UNICODE_RANGE { first: 0x0110, last: 0x0111 },
    DWRITE_UNICODE_RANGE { first: 0x0128, last: 0x0129 },
    DWRITE_UNICODE_RANGE { first: 0x0168, last: 0x0169 },
    DWRITE_UNICODE_RANGE { first: 0x01A0, last: 0x01A1 },
    DWRITE_UNICODE_RANGE { first: 0x01AF, last: 0x01B0 },
    DWRITE_UNICODE_RANGE { first: 0x0300, last: 0x0301 },
    DWRITE_UNICODE_RANGE { first: 0x0303, last: 0x0304 },
    DWRITE_UNICODE_RANGE { first: 0x0308, last: 0x0309 },
    DWRITE_UNICODE_RANGE { first: 0x0323, last: 0x0323 },
    DWRITE_UNICODE_RANGE { first: 0x0329, last: 0x0329 },
    DWRITE_UNICODE_RANGE { first: 0x1EA0, last: 0x1EF9 },
    DWRITE_UNICODE_RANGE { first: 0x20AB, last: 0x20AB },
];

const ALL_UNICODE: &[DWRITE_UNICODE_RANGE] = &[DWRITE_UNICODE_RANGE {
    first: 0x0000,
    last: 0x10_FFFF,
}];

struct TextEngine {
    factory: IDWriteFactory6,
    _loader: IDWriteInMemoryFontFileLoader,
    latin_collection: IDWriteFontCollection,
    fallback: IDWriteFontFallback,
    tabular_typography: IDWriteTypography,
    rendering_params: IDWriteRenderingParams,
    /// Chiều cao và đường chân chữ tự nhiên của Hanken Grotesk trên mỗi 1 em.
    natural_height_em: f32,
    natural_baseline_em: f32,
}

// SAFETY: IDWriteFactory6 tạo bằng DWRITE_FACTORY_TYPE_SHARED và mọi đối tượng giữ trong TextEngine
// đều bất biến sau khởi tạo nên chia sẻ an toàn giữa các luồng trong OnceLock.
unsafe impl Send for TextEngine {}
// SAFETY: Như trên, chỉ đọc đồng thời các COM interface an toàn luồng của DirectWrite.
unsafe impl Sync for TextEngine {}

static ENGINE: OnceLock<TextEngine> = OnceLock::new();

/// Kết quả dựng một đoạn chữ để đo bố cục và vẽ.
pub struct ShapedText {
    pub layout: IDWriteTextLayout,
    pub width: f32,
    pub height: f32,
    pub trimmed: bool,
    pub lines: u32,
}

fn build_font_collection(
    factory: &IDWriteFactory6,
    loader: &IDWriteInMemoryFontFileLoader,
    bytes: &'static [u8],
) -> windows::core::Result<IDWriteFontCollection2> {
    let base: IDWriteFactory = factory.cast()?;
    // SAFETY: `bytes` sống suốt tiến trình ('static); ownerObject = None để DirectWrite tự quản lý bản sao.
    let font_file = unsafe {
        loader.CreateInMemoryFontFileReference(
            &base,
            bytes.as_ptr() as *const c_void,
            bytes.len() as u32,
            None,
        )?
    };
    let f5: IDWriteFactory5 = factory.cast()?;
    // SAFETY: Tạo font set từ một font file hợp lệ vừa nạp.
    unsafe {
        let builder = f5.CreateFontSetBuilder()?;
        builder.AddFontFile(&font_file)?;
        let font_set = builder.CreateFontSet()?;
        factory.CreateFontCollectionFromFontSet(&font_set, DWRITE_FONT_FAMILY_MODEL_TYPOGRAPHIC)
    }
}

fn init_engine() -> windows::core::Result<TextEngine> {
    // SAFETY: Tạo IDWriteFactory6 dùng chung (an toàn nhiều luồng).
    let factory: IDWriteFactory6 = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
    let f5: IDWriteFactory5 = factory.cast()?;
    // SAFETY: Tạo và đăng ký InMemoryFontFileLoader; loader sống mãi trong OnceLock.
    let loader = unsafe {
        let l = f5.CreateInMemoryFontFileLoader()?;
        factory.RegisterFontFileLoader(&l)?;
        l
    };

    let latin_collection: IDWriteFontCollection =
        build_font_collection(&factory, &loader, HANKEN_LATIN_TTF)?.cast()?;
    let vietnamese_collection: IDWriteFontCollection =
        build_font_collection(&factory, &loader, HANKEN_VIETNAMESE_TTF)?.cast()?;

    // SAFETY: Chuỗi dự phòng: Hanken Việt -> Hanken Latin -> Segoe UI Variable / Segoe UI -> hệ thống (emoji, CJK, Ả Rập).
    let fallback = unsafe {
        let fb = factory.CreateFontFallbackBuilder()?;
        let hanken = [HANKEN_FAMILY.as_ptr()];
        fb.AddMapping(
            VIETNAMESE_RANGES,
            &hanken,
            &vietnamese_collection,
            LOCALE_VI,
            PCWSTR::null(),
            1.0,
        )?;
        fb.AddMapping(
            ALL_UNICODE,
            &hanken,
            &latin_collection,
            LOCALE_VI,
            PCWSTR::null(),
            1.0,
        )?;
        let segoe = [SEGOE_VAR_FAMILY.as_ptr(), SEGOE_UI_FAMILY.as_ptr()];
        fb.AddMapping(ALL_UNICODE, &segoe, None, LOCALE_VI, PCWSTR::null(), 1.0)?;
        let sys = factory.GetSystemFontFallback()?;
        fb.AddMappings(&sys)?;
        fb.CreateFontFallback()?
    };

    // SAFETY: Bật chữ số rộng đều (`tnum`) cho đồng hồ và số liệu.
    let tabular_typography = unsafe {
        let typo = factory.CreateTypography()?;
        typo.AddFontFeature(DWRITE_FONT_FEATURE {
            nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
            parameter: 1,
        })?;
        typo
    };

    // SAFETY: Tham số vẽ chữ thang xám tăng độ nét cho chữ trắng trên nền tối.
    let rendering_params: IDWriteRenderingParams = unsafe {
        let f3: IDWriteFactory3 = factory.cast()?;
        let p3 = f3.CreateCustomRenderingParams(
            1.8,
            1.0,
            1.0,
            0.0,
            DWRITE_PIXEL_GEOMETRY_FLAT,
            DWRITE_RENDERING_MODE1_NATURAL_SYMMETRIC,
            DWRITE_GRID_FIT_MODE_DEFAULT,
        )?;
        p3.cast()?
    };

    // SAFETY: Đo chiều cao và đường chân chữ tự nhiên của Hanken Grotesk bằng layout mẫu trên factory hợp lệ.
    let (natural_height_em, natural_baseline_em) = unsafe {
        let axes = [DWRITE_FONT_AXIS_VALUE {
            axisTag: DWRITE_FONT_AXIS_TAG_WEIGHT,
            value: 500.0,
        }];
        let probe_fmt = factory.CreateTextFormat(
            HANKEN_FAMILY,
            &latin_collection,
            &axes,
            100.0,
            LOCALE_VI,
        )?;
        let sample = [b'H' as u16, b'g' as u16];
        let probe = factory.CreateTextLayout(&sample, &probe_fmt, 1000.0, 1000.0)?;
        let mut lm = [DWRITE_LINE_METRICS::default(); 2];
        let mut count = 0u32;
        if probe.GetLineMetrics(Some(&mut lm), &mut count).is_ok() && count >= 1 && lm[0].height > 0.0
        {
            (lm[0].height / 100.0, lm[0].baseline / 100.0)
        } else {
            (1.30, 1.00)
        }
    };

    Ok(TextEngine {
        factory,
        _loader: loader,
        latin_collection,
        fallback,
        tabular_typography,
        rendering_params,
        natural_height_em,
        natural_baseline_em,
    })
}

pub(crate) fn ensure_ready() -> windows::core::Result<()> {
    let _ = engine()?;
    Ok(())
}

pub(crate) fn rendering_params() -> Option<IDWriteRenderingParams> {
    engine().ok().map(|e| e.rendering_params.clone())
}

fn engine() -> windows::core::Result<&'static TextEngine> {
    if let Some(e) = ENGINE.get() {
        return Ok(e);
    }
    let created = init_engine()?;
    let _ = ENGINE.set(created);
    Ok(ENGINE.get().expect("TextEngine vừa được khởi tạo"))
}

/// Whether the emoji font of this Windows has every part of `text`. New emoji come with Windows updates.
pub fn draws_emoji(text: &str) -> bool {
    thread_local! {
        static FONT: Option<IDWriteFont> = emoji_font().ok();
    }
    FONT.with(|font| font.as_ref().is_none_or(|font| {
        // SAFETY: Only asks the font about one character.
        text.chars().filter(|c| !matches!(c, '\u{fe0f}' | '\u{200d}')).all(|c| unsafe { font.HasCharacter(c as u32) }.is_ok_and(|b| b.as_bool()))
    }))
}

fn emoji_font() -> windows::core::Result<IDWriteFont> {
    let (mut fonts, mut index, mut found) = (None, 0, windows::core::BOOL(0));
    // SAFETY: Plain DirectWrite calls that fill in local values. An unknown family fails in `GetFontFamily`.
    unsafe {
        engine()?.factory.cast::<IDWriteFactory>()?.GetSystemFontCollection(&mut fonts, false)?;
        let fonts = fonts.ok_or_else(windows::core::Error::empty)?;
        fonts.FindFamilyName(EMOJI_FAMILY, &mut index, &mut found)?;
        fonts.GetFontFamily(index)?.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL)
    }
}

/// Ghép dấu rời vào chữ.
pub(crate) fn joined(s: &str) -> String {
    String::from_utf16_lossy(&to_nfc_utf16(s, false))
}

fn to_nfc_utf16(s: &str, single_line: bool) -> Vec<u16> {
    let src: Vec<u16> = if single_line && s.contains(['\n', '\r']) {
        s.chars()
            .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
            .collect::<String>()
            .encode_utf16()
            .collect()
    } else {
        s.encode_utf16().collect()
    };
    if src.is_empty() {
        return src;
    }
    // SAFETY: Ước lượng độ dài bộ đệm đầu ra cho chuẩn hoá NFC.
    let est = unsafe { NormalizeString(NormalizationC, &src, None) };
    if est <= 0 {
        return src;
    }
    let mut cap = est as usize + 8;
    for _ in 0..4 {
        let mut dst = vec![0u16; cap];
        // SAFETY: `src` và `dst` là lát cắt UTF-16 hợp lệ trên bộ nhớ cục bộ.
        let written = unsafe { NormalizeString(NormalizationC, &src, Some(&mut dst)) };
        if written > 0 {
            dst.truncate(written as usize);
            return dst;
        }
        let err = windows::core::Error::from_thread();
        if err.code() == ERROR_INSUFFICIENT_BUFFER.to_hresult() {
            cap = (written.unsigned_abs() as usize).max(cap * 2);
            continue;
        }
        break;
    }
    src
}

fn make_format(
    eng: &TextEngine,
    style: TextStyle,
    wrap: bool,
    with_ellipsis: bool,
) -> windows::core::Result<(IDWriteTextFormat3, [DWRITE_FONT_AXIS_VALUE; 1], f32)> {
    let weight = (style.weight as f32).clamp(100.0, 900.0);
    let axes = [DWRITE_FONT_AXIS_VALUE {
        axisTag: DWRITE_FONT_AXIS_TAG_WEIGHT,
        value: weight,
    }];
    let line_h = (style.size * style.line).max(1.0);
    let nat_h = style.size * eng.natural_height_em;
    let nat_b = style.size * eng.natural_baseline_em;
    let baseline = (nat_b + (line_h - nat_h) * 0.5).clamp(0.0, line_h);

    // SAFETY: Tạo TextFormat3 với phông Hanken Grotesk, chiều cao dòng đều khớp CSS và chuỗi font dự phòng.
    let format3 = unsafe {
        let fmt = eng.factory.CreateTextFormat(
            HANKEN_FAMILY,
            &eng.latin_collection,
            &axes,
            style.size.max(1.0),
            LOCALE_VI,
        )?;
        fmt.SetWordWrapping(if wrap {
            DWRITE_WORD_WRAPPING_WRAP
        } else {
            DWRITE_WORD_WRAPPING_NO_WRAP
        })?;
        let spacing = DWRITE_LINE_SPACING {
            method: DWRITE_LINE_SPACING_METHOD_UNIFORM,
            height: line_h,
            baseline,
            leadingBefore: 0.0,
            fontLineGapUsage: DWRITE_FONT_LINE_GAP_USAGE_DEFAULT,
        };
        fmt.SetLineSpacing(&spacing)?;
        if with_ellipsis {
            let ellipsis = eng.factory.CreateEllipsisTrimmingSign(&fmt)?;
            let trimming = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                delimiter: 0,
                delimiterCount: 0,
            };
            fmt.SetTrimming(&trimming, &ellipsis)?;
        }
        fmt.SetFontFallback(&eng.fallback)?;
        fmt
    };
    Ok((format3, axes, line_h))
}

fn han_locale() -> Option<PCWSTR> {
    Some(match pilune_core::lang::code() {
        "zh-cn" => w!("zh-Hans"),
        "zh-tw" => w!("zh-Hant"),
        "ja" => w!("ja"),
        "ko" => w!("ko"),
        _ => return None,
    })
}

/// Chinese and Japanese share code points but not shapes, and Windows picks the font by locale.
/// Text with kana is Japanese and keeps the default.
fn han_runs(utf16: &[u16]) -> Vec<(usize, usize)> {
    if utf16.iter().any(|c| matches!(c, 0x3040..=0x30ff)) {
        return Vec::new();
    }
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for (i, c) in utf16.iter().enumerate() {
        if matches!(c, 0x2e80..=0x9fff | 0xf900..=0xfaff | 0xff00..=0xffef) {
            match runs.last_mut() {
                Some(run) if run.1 == i => run.1 = i + 1,
                _ => runs.push((i, i + 1)),
            }
        }
    }
    runs
}

fn make_layout(
    eng: &TextEngine,
    utf16: &[u16],
    format3: &IDWriteTextFormat3,
    axes: &[DWRITE_FONT_AXIS_VALUE; 1],
    style: TextStyle,
    dw_max_w: f32,
) -> windows::core::Result<IDWriteTextLayout> {
    #[cfg(feature = "measure")]
    let _span = crate::measure::span("DirectWrite");
    // SAFETY: Tạo IDWriteTextLayout hợp lệ từ format3 đã cấu hình và áp trục weight/tnum/letter-spacing.
    unsafe {
        let layout = eng
            .factory
            .CreateTextLayout(utf16, format3, dw_max_w, MAX_DW_DIM)?;
        let range = DWRITE_TEXT_RANGE {
            startPosition: 0,
            length: utf16.len() as u32,
        };
        if range.length > 0 {
            let spacing = style.spacing;
            match style.font {
                Font::Math | Font::Code | Font::Segoe | Font::Bahnschrift | Font::Georgia => {
                    let fonts = eng
                        .factory
                        .GetSystemFontCollection(false, DWRITE_FONT_FAMILY_MODEL_TYPOGRAPHIC)?;
                    layout.SetFontCollection(&fonts, range)?;
                    layout.SetFontFamilyName(
                        match style.font {
                            Font::Math => w!("Cambria Math"),
                            Font::Segoe => w!("Segoe UI Variable Display"),
                            Font::Bahnschrift => w!("Bahnschrift"),
                            Font::Georgia => w!("Georgia"),
                            _ => w!("Consolas"),
                        },
                        range,
                    )?;
                }
                Font::Italic => {
                    layout.SetFontStyle(windows::Win32::Graphics::DirectWrite::DWRITE_FONT_STYLE_ITALIC, range)?
                }
                Font::Normal => {}
            }
            // U+FE0F asks for the color picture of a sign that the text font has as well.
            for end in utf16.iter().enumerate().filter(|c| *c.1 == 0xfe0f && c.0 > 0).map(|c| c.0) {
                let start = if end > 1 && (0xdc00..0xe000).contains(&utf16[end - 1]) { end - 2 } else { end - 1 };
                let sign = DWRITE_TEXT_RANGE { startPosition: start as u32, length: (end + 1 - start) as u32 };
                let fonts = eng.factory.GetSystemFontCollection(false, DWRITE_FONT_FAMILY_MODEL_TYPOGRAPHIC)?;
                layout.SetFontCollection(&fonts, sign)?;
                layout.SetFontFamilyName(EMOJI_FAMILY, sign)?;
            }
            layout.SetTypography(&eng.tabular_typography, range)?;
            if style.strikethrough {
                layout.SetStrikethrough(true, range)?;
            }
            if let Ok(layout4) = layout.cast::<IDWriteTextLayout4>() {
                let _ = layout4.SetFontAxisValues(axes, range);
            }
            if let Ok(layout2) = layout.cast::<IDWriteTextLayout2>() {
                layout2.SetFontFallback(&eng.fallback)?;
            }
            if let Some(locale) = han_locale() {
                for (start, end) in han_runs(utf16) {
                    layout.SetLocaleName(locale, DWRITE_TEXT_RANGE { startPosition: start as u32, length: (end - start) as u32 })?;
                }
            }
            if spacing.abs() > 1e-4
                && let Ok(layout1) = layout.cast::<IDWriteTextLayout1>()
            {
                layout1.SetCharacterSpacing(0.0, spacing, 0.0, range)?;
            }
        }
        Ok(layout)
    }
}

fn metrics(layout: &IDWriteTextLayout) -> DWRITE_TEXT_METRICS {
    let mut m = DWRITE_TEXT_METRICS::default();
    // SAFETY: `layout` hợp lệ và `m` là vùng ghi hợp lệ.
    unsafe {
        let _ = layout.GetMetrics(&mut m);
    }
    m
}

fn line_metrics(layout: &IDWriteTextLayout, expected: u32) -> Vec<DWRITE_LINE_METRICS> {
    let mut buf = vec![DWRITE_LINE_METRICS::default(); expected.max(1) as usize];
    let mut actual = 0u32;
    // SAFETY: `layout` hợp lệ; nếu buf chưa đủ thì cấp phát lại theo `actual`.
    unsafe {
        if layout.GetLineMetrics(Some(&mut buf), &mut actual).is_err() && actual > 0 {
            buf.resize(actual as usize, DWRITE_LINE_METRICS::default());
            let _ = layout.GetLineMetrics(Some(&mut buf), &mut actual);
        }
    }
    buf.truncate(actual as usize);
    buf
}

fn snap_utf16_boundary(utf16: &[u16], mut idx: usize) -> usize {
    idx = idx.min(utf16.len());
    // Tránh cắt giữa cặp surrogate UTF-16.
    while idx > 0 && utf16.get(idx).is_some_and(|c| (0xDC00..=0xDFFF).contains(c)) {
        idx -= 1;
    }
    idx
}

/// Dựng bố cục DirectWrite cho chuỗi với `style` trong giới hạn ngang `max_w` (dùng bộ nhớ đệm).
pub fn shape(s: &str, style: TextStyle, max_w: f32) -> windows::core::Result<ShapedText> {
    let style = TextStyle { weight: effective_weight(style.weight), ..style };
    let dw_max_w = if max_w.is_finite() {
        max_w.clamp(0.0, MAX_DW_DIM)
    } else {
        MAX_DW_DIM
    };
    let skey = StyleKey::from_style(style);

    if let Some(hit) = TEXT_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        let e = cache.find_mut(s, skey, dw_max_w)?;
        Some(ShapedText {
            layout: e.layout.clone()?,
            width: e.width(max_w),
            height: e.height,
            trimmed: e.trimmed,
            lines: e.lines,
        })
    }) {
        return Ok(hit);
    }

    let shaped = shape_uncached(s, style, max_w, dw_max_w)?;
    TEXT_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        let tick = cache.next_tick();
        cache.insert(
            s,
            CachedShape {
                style: skey,
                dw_max_w,
                layout: Some(shaped.layout.clone()),
                width: shaped.width,
                height: shaped.height,
                trimmed: shaped.trimmed,
                lines: shaped.lines,
                last_used: tick,
                used_at: Instant::now(),
            },
        );
    });
    Ok(shaped)
}

/// Đo nhanh `(width, height)` từ bộ nhớ đệm mà không cần nhân bản `IDWriteTextLayout`.
pub(crate) fn measure(s: &str, style: TextStyle, max_w: f32) -> windows::core::Result<(f32, f32)> {
    let dw_max_w = if max_w.is_finite() {
        max_w.clamp(0.0, MAX_DW_DIM)
    } else {
        MAX_DW_DIM
    };
    let skey = StyleKey::from_style(TextStyle { weight: effective_weight(style.weight), ..style });

    if let Some(hit) = TEXT_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        cache.find_mut(s, skey, dw_max_w).map(|e| (e.width(max_w), e.height))
    }) {
        return Ok(hit);
    }

    let shaped = shape(s, style, max_w)?;
    Ok((shaped.width, shaped.height))
}

/// Toạ độ ngang (DIP) của con trỏ tại vị trí ký tự `char_idx` (tính theo `char`).
pub(crate) fn caret_x(s: &str, style: TextStyle, max_w: f32, char_idx: usize) -> f32 {
    caret_xy(s, style, max_w, char_idx).0
}

pub(crate) fn caret_xy(s: &str, style: TextStyle, max_w: f32, char_idx: usize) -> (f32, f32) {
    if s.is_empty() || char_idx == 0 {
        return (0.0, 0.0);
    }
    let Ok(shaped) = shape(s, style, max_w) else {
        return (0.0, 0.0);
    };
    let prefix: String = s.chars().take(char_idx).collect();
    let utf16_pos = to_nfc_utf16(&prefix, style.lines == 1).len() as u32;
    let mut px = 0.0f32;
    let mut py = 0.0f32;
    let mut hm = DWRITE_HIT_TEST_METRICS::default();
    // SAFETY: `shaped.layout` hợp lệ; các con trỏ đầu ra trỏ tới biến cục bộ hợp lệ.
    let ok = unsafe {
        shaped
            .layout
            .HitTestTextPosition(utf16_pos, false, &mut px, &mut py, &mut hm)
            .is_ok()
    };
    if ok { (px, py) } else { (shaped.width, 0.0) }
}

/// Đo từng ký tự của một dòng chữ: trả về `(x, width)` cho từng `char` trong `s`.
pub(crate) fn char_slots(s: &str, style: TextStyle, max_w: f32) -> Vec<(f32, f32)> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::with_capacity(chars.len());
    let mut prev_x = 0.0f32;
    for i in 0..chars.len() {
        let next_x = caret_x(s, style, max_w, i + 1);
        out.push((prev_x, (next_x - prev_x).max(0.0)));
        prev_x = next_x;
    }
    out
}

/// Tìm chỉ số `char` gần nhất với hoành độ `x` (DIP) trong ô gõ một dòng.
pub(crate) fn char_index_at_x(s: &str, style: TextStyle, max_w: f32, x: f32) -> usize {
    if s.is_empty() || x <= 0.0 {
        return 0;
    }
    let len = s.chars().count();
    let mut prev_x = 0.0f32;
    for i in 0..len {
        let next_x = caret_x(s, style, max_w, i + 1);
        if x < (prev_x + next_x) * 0.5 {
            return i;
        }
        prev_x = next_x;
    }
    len
}

fn cached_format(
    eng: &TextEngine,
    style: TextStyle,
    wrap: bool,
    with_ellipsis: bool,
) -> windows::core::Result<(IDWriteTextFormat3, [DWRITE_FONT_AXIS_VALUE; 1], f32)> {
    let weight = (style.weight as f32).clamp(100.0, 900.0);
    let axes = [DWRITE_FONT_AXIS_VALUE {
        axisTag: DWRITE_FONT_AXIS_TAG_WEIGHT,
        value: weight,
    }];
    let line_h = (style.size * style.line).max(1.0);
    let fkey = FormatKey {
        size_bits: style.size.to_bits(),
        weight: style.weight,
        line_bits: style.line.to_bits(),
        wrap,
        with_ellipsis,
    };
    if let Some(fmt) = TEXT_CACHE.with(|c| c.borrow().formats.get(&fkey).cloned()) {
        return Ok((fmt, axes, line_h));
    }
    let (fmt, axes, line_h) = make_format(eng, style, wrap, with_ellipsis)?;
    TEXT_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        if cache.formats.len() >= FORMAT_CACHE_MAX {
            cache.formats.clear();
        }
        cache.formats.insert(fkey, fmt.clone());
    });
    Ok((fmt, axes, line_h))
}

fn shape_uncached(
    s: &str,
    style: TextStyle,
    max_w: f32,
    dw_max_w: f32,
) -> windows::core::Result<ShapedText> {
    #[cfg(test)]
    SHAPED.with(|n| n.set(n.get() + 1));
    let eng = engine()?;
    let single_line = style.lines == 1;
    let utf16 = to_nfc_utf16(s, single_line);
    let (format3, axes, line_h) = cached_format(eng, style, !single_line, single_line)?;
    let mut layout = make_layout(eng, &utf16, &format3, &axes, style, dw_max_w)?;

    if utf16.is_empty() {
        return Ok(ShapedText {
            layout,
            width: 0.0,
            height: line_h,
            trimmed: false,
            lines: 1,
        });
    }

    let mut m = metrics(&layout);
    let mut trimmed = false;

    if single_line {
        let lines = line_metrics(&layout, m.lineCount);
        trimmed = lines.first().is_some_and(|l| l.isTrimmed.as_bool());
        let width = if trimmed && max_w.is_finite() {
            max_w.max(0.0)
        } else {
            m.width
        };
        return Ok(ShapedText {
            layout,
            width,
            height: line_h,
            trimmed,
            lines: 1,
        });
    }

    // Nhiều dòng có giới hạn: nếu vượt quá `style.lines` thì cắt cuối dòng cuối bằng dấu ba chấm.
    if style.lines > 0 && m.lineCount > style.lines {
        trimmed = true;
        let lines = line_metrics(&layout, m.lineCount);
        let limit = style.lines as usize;
        let prefix: usize = lines.iter().take(limit.saturating_sub(1)).map(|l| l.length as usize).sum();
        let hi_raw: usize = lines.iter().take(limit).map(|l| l.length as usize).sum();
        let mut lo = prefix.min(utf16.len());
        let mut hi = hi_raw.min(utf16.len());
        let mut best = lo;

        while lo <= hi {
            // `mid` không được lùi theo chỗ cắt, nếu không thì gặp emoji là khoảng tìm không hẹp lại nữa.
            let mid = lo + (hi - lo) / 2;
            let mut trimmed_end = snap_utf16_boundary(&utf16, mid);
            while trimmed_end > prefix && utf16[trimmed_end - 1] == b' ' as u16 {
                trimmed_end -= 1;
            }
            let mut cand = Vec::with_capacity(trimmed_end + 1);
            cand.extend_from_slice(&utf16[..trimmed_end]);
            cand.push(0x2026); // '…'
            let test = make_layout(eng, &cand, &format3, &axes, style, dw_max_w)?;
            let tm = metrics(&test);
            if tm.lineCount <= style.lines && tm.width <= dw_max_w + 0.5 {
                best = trimmed_end;
                lo = mid + 1;
            } else if mid == 0 {
                break;
            } else {
                hi = mid - 1;
            }
        }

        let mut final_buf = Vec::with_capacity(best + 1);
        final_buf.extend_from_slice(&utf16[..best]);
        final_buf.push(0x2026);
        layout = make_layout(eng, &final_buf, &format3, &axes, style, dw_max_w)?;
        m = metrics(&layout);
    }

    let line_count = if style.lines > 0 {
        m.lineCount.clamp(1, style.lines)
    } else {
        m.lineCount.max(1)
    };
    let width = if trimmed && max_w.is_finite() {
        max_w.max(0.0)
    } else {
        m.width
    };
    Ok(ShapedText {
        layout,
        width,
        height: line_count as f32 * line_h,
        trimmed,
        lines: line_count,
    })
}

#[cfg(test)]
thread_local! {
    static SHAPED: Cell<usize> = const { Cell::new(0) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_page_is_shaped_once() {
        let st = TextStyle::new(14.0, 500);
        let page: Vec<String> = (0..900).map(|i| format!("Setting number {i}")).collect();
        let pass = || page.iter().map(|s| measure(s, st, 300.0).unwrap()).collect::<Vec<_>>();
        let first = pass();
        assert_eq!(SHAPED.get(), page.len());
        assert_eq!(pass(), first);
        assert_eq!(SHAPED.get(), page.len(), "the second pass must only read sizes");

        // Text on the screen is shaped again once at most, then drawn from the cache.
        let draw = || page[..60].iter().for_each(|s| _ = shape(s, st, 300.0).unwrap());
        draw();
        let drawn = SHAPED.get();
        assert!(drawn <= page.len() + 60);
        for _ in 0..3 {
            assert_eq!(pass(), first);
            draw();
        }
        assert_eq!(SHAPED.get(), drawn);
    }

    #[test]
    fn only_emoji_of_this_windows_are_offered() {
        assert!(["😀", "☺️", "👩‍💻", "🇻🇳"].into_iter().all(draws_emoji));
        assert!(!draws_emoji("\u{1FAFF}"), "not assigned yet");
    }

    #[test]
    fn long_text_with_emoji_is_cut_without_hanging() {
        // Mọi cách xếp lệch của cặp surrogate, để chỗ cắt rơi vào giữa một emoji.
        for pad in 0..6 {
            for text in ["🚀".repeat(80), "tên 🚀 ".repeat(40)] {
                let (send, done) = std::sync::mpsc::channel();
                let text = format!("{}{text}", "a".repeat(pad));
                std::thread::spawn(move || {
                    let t = shape(&text, TextStyle { lines: 2, ..TextStyle::new(12.0, 500) }, 95.0).unwrap();
                    _ = send.send((t.lines, t.trimmed));
                });
                let got = done.recv_timeout(std::time::Duration::from_secs(5));
                assert_eq!(got, Ok((2, true)), "lệch {pad}");
            }
        }
    }

    #[test]
    fn long_title_is_cut_to_fit() {
        let s = "Sửa lỗi đăng nhập khi phiên hết hạn ".repeat(9);
        let t = shape(&s, TextStyle::new(14.5, 600), 440.0).unwrap();
        assert!(t.trimmed);
        assert_eq!(t.lines, 1);
        assert!((t.width - 440.0).abs() < 0.01);
    }

    #[test]
    fn vietnamese_variable_weights_differ() {
        let light = shape("Chào buổi chiều, Hào", TextStyle::new(20.0, 400), 400.0).unwrap();
        let bold = shape("Chào buổi chiều, Hào", TextStyle::new(20.0, 700), 400.0).unwrap();
        assert!(bold.width > light.width);
    }

    #[test]
    fn unused_text_is_forgotten() {
        let st = TextStyle::new(14.0, 500);
        measure("Chữ của một thẻ đã đóng", st, 300.0).unwrap();
        assert_eq!(forget_unused(Duration::from_secs(60)), 0, "vừa dùng thì còn giữ");
        assert_eq!(forget_unused(Duration::ZERO), 1);
        assert_eq!(TEXT_CACHE.with(|c| c.borrow().total_shapes), 0);
        assert_eq!(TEXT_CACHE.with(|c| c.borrow().total_sizes), 0);
    }

    #[test]
    fn cache_is_bounded_and_matches_exact_metrics() {
        let st = TextStyle::new(14.0, 500);
        let first = measure("Đo chữ lặp lại nhiều lần", st, 300.0).unwrap();
        let second = measure("Đo chữ lặp lại nhiều lần", st, 300.0).unwrap();
        assert_eq!(first, second);

        for i in 0..(SIZE_CACHE_MAX + 120) {
            let s = format!("Mục kiểm thử bộ nhớ đệm số {i}");
            let _ = measure(&s, st, 300.0).unwrap();
        }
        let total = TEXT_CACHE.with(|c| c.borrow().total_shapes);
        assert!(
            total <= SHAPE_CACHE_MAX,
            "bộ nhớ đệm chữ không được vượt quá {SHAPE_CACHE_MAX} mục, thực tế: {total}"
        );
        assert!(TEXT_CACHE.with(|c| c.borrow().total_sizes) <= SIZE_CACHE_MAX);
    }

    #[test]
    fn weight_shift_clamps_to_300_800_and_changes_shaped_width() {
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                set_weight_shift(0);
            }
        }
        let _reset = Reset;

        set_weight_shift(-100);
        assert_eq!(effective_weight(300), 300);
        assert_eq!(effective_weight(400), 300);
        assert_eq!(effective_weight(500), 400);
        assert_eq!(effective_weight(600), 500);
        let thin = shape("Chào buổi chiều, Hào", TextStyle::new(20.0, 500), 400.0).unwrap();

        set_weight_shift(0);
        assert_eq!(effective_weight(500), 500);
        let normal = shape("Chào buổi chiều, Hào", TextStyle::new(20.0, 500), 400.0).unwrap();

        set_weight_shift(100);
        assert_eq!(effective_weight(500), 600);
        assert_eq!(effective_weight(700), 800);
        assert_eq!(effective_weight(800), 800);
        let bold = shape("Chào buổi chiều, Hào", TextStyle::new(20.0, 500), 400.0).unwrap();

        assert!(thin.width < normal.width && normal.width < bold.width);
    }
}

#[test]
fn only_chinese_text_gets_chinese_shapes() {
    let runs = |s: &str| han_runs(&s.encode_utf16().collect::<Vec<_>>());
    assert_eq!(runs("Pilune 设置, 5 小时"), [(7, 9), (13, 15)]);
    assert_eq!(runs("Cài đặt"), []);
    assert_eq!(runs("日本語の直骨"), []);
}
