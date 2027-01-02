//! Vẽ cây [`crate::node::Node`] ra [`Bitmap`] bằng Direct2D trên bitmap WIC.

use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI};
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use pilune_core::color::{Color, MUTED};
use pilune_core::data::{Bitmap, Pic};
use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_CLOSED,
    D2D1_FIGURE_END_OPEN, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE, D2D1_ARC_SIZE_SMALL,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_PROPERTIES, D2D1_CAP_STYLE_ROUND,
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_GAMMA_2_2,
    D2D1_LAYER_OPTIONS_NONE, D2D1_LAYER_PARAMETERS, D2D1_LINE_JOIN_ROUND,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1_SWEEP_DIRECTION_CLOCKWISE, ID2D1Bitmap, ID2D1Brush, ID2D1Factory, ID2D1Factory1,
    ID2D1Geometry, ID2D1PathGeometry, ID2D1RenderTarget, ID2D1StrokeStyle,
};
use windows::Win32::Graphics::DirectWrite::{DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapDecoder, IWICBitmapSource,
    IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnLoad,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::core::{HSTRING, Interface};

use crate::icons;
use crate::layout::{Laid, RectF};
use crate::node::{Align, Fill, INK, Icon, Kind, Node, Shape, TextStyle};
use crate::painter::{create_d2d_factory, render_wic};
use crate::svg::build_svg_geometry;

/// Phông, Direct2D và bộ nhớ đệm đường nét icon; dùng một cái cho mỗi luồng.
pub struct Ink {
    pub(crate) d2d: ID2D1Factory1,
    pub(crate) d2d_base: ID2D1Factory,
    pub(crate) wic: IWICImagingFactory,
    pub(crate) round_stroke: ID2D1StrokeStyle,
    pub(crate) mono_cache: RefCell<HashMap<&'static str, (f32, ID2D1PathGeometry)>>,
    #[cfg(any(test, feature = "sample"))]
    pub(crate) sample_cache: RefCell<HashMap<String, Pic>>,
}

impl Ink {
    pub fn new() -> windows::core::Result<Rc<Self>> {
        // SAFETY: Khởi tạo COM trên luồng hiện tại; bỏ qua S_FALSE hoặc RPC_E_CHANGED_MODE.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        crate::text::ensure_ready()?;
        let d2d = create_d2d_factory()?;
        let d2d_base: ID2D1Factory = d2d.cast()?;
        // SAFETY: Tạo WIC imaging factory trong tiến trình.
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };
        let stroke_props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 10.0,
            ..Default::default()
        };
        // SAFETY: Tạo stroke style bo tròn từ ID2D1Factory hợp lệ.
        let round_stroke = unsafe { d2d_base.CreateStrokeStyle(&stroke_props, None)? };
        Ok(Rc::new(Self {
            d2d,
            d2d_base,
            wic,
            round_stroke,
            mono_cache: RefCell::new(HashMap::new()),
            #[cfg(any(test, feature = "sample"))]
            sample_cache: RefCell::new(HashMap::new()),
        }))
    }

    fn mono_geometry(&self, name: &str) -> Option<(f32, ID2D1PathGeometry)> {
        if let Some(hit) = self.mono_cache.borrow().get(name) {
            return Some(hit.clone());
        }
        let idx = icons::MONO.binary_search_by_key(&name, |e| e.0).ok()?;
        let (key, vb, path, evenodd) = icons::MONO[idx];
        let geom = build_svg_geometry(&self.d2d_base, path, evenodd).ok()?;
        self.mono_cache
            .borrow_mut()
            .insert(key, (vb, geom.clone()));
        Some((vb, geom))
    }
}

/// Vẽ cả cây nút (kể cả con cháu có khoá) ở tỉ lệ `scale`.
pub fn paint<A>(ink: &Ink, n: &Node<A>, l: &Laid, scale: f32) -> Bitmap {
    paint_inner(ink, n, l, scale, false)
}

/// Vẽ nút và các con cháu không có khoá; bỏ qua con cháu có `key.is_some()`.
pub fn paint_layer<A>(ink: &Ink, n: &Node<A>, l: &Laid, scale: f32) -> Bitmap {
    paint_inner(ink, n, l, scale, true)
}

fn paint_inner<A>(ink: &Ink, n: &Node<A>, l: &Laid, scale: f32, skip_keyed: bool) -> Bitmap {
    let scale = if scale > 0.0 && scale.is_finite() {
        scale
    } else {
        1.0
    };
    let w = (l.rect.w * scale).ceil().max(1.0) as u32;
    let h = (l.rect.h * scale).ceil().max(1.0) as u32;
    let base = Matrix3x2::translation(-l.rect.x, -l.rect.y) * Matrix3x2::scale(scale, scale);

    render_wic(&ink.d2d, &ink.wic, w, h, &|rt| {
        // SAFETY: Đặt ma trận dịch gốc và phóng tỉ lệ DPI trước khi duyệt cây nút.
        unsafe { rt.SetTransform(&base) };
        let root_color = n.color.unwrap_or(INK);
        draw_node(ink, rt, n, l, scale, root_color, skip_keyed, true);
    })
    .unwrap_or_else(|_| Bitmap {
        w,
        h,
        px: vec![0; (w * h * 4) as usize],
    })
}

fn d2d_color(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: f32::from(c.r) / 255.0,
        g: f32::from(c.g) / 255.0,
        b: f32::from(c.b) / 255.0,
        a: c.a.clamp(0.0, 1.0),
    }
}

fn d2d_rect(r: RectF) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.x + r.w,
        bottom: r.y + r.h,
    }
}

fn d2d_rrect(r: RectF, rad: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: d2d_rect(r),
        radiusX: rad,
        radiusY: rad,
    }
}

fn inset_rect(r: RectF, pad: [f32; 4]) -> RectF {
    RectF {
        x: r.x + pad[0],
        y: r.y + pad[1],
        w: (r.w - pad[0] - pad[2]).max(0.0),
        h: (r.h - pad[1] - pad[3]).max(0.0),
    }
}

pub(crate) fn solid_brush(rt: &ID2D1RenderTarget, c: Color) -> Option<ID2D1Brush> {
    // SAFETY: `rt` hợp lệ trong phiên BeginDraw.
    unsafe { rt.CreateSolidColorBrush(&d2d_color(c), None).ok().map(Into::into) }
}

fn with_layer(
    rt: &ID2D1RenderTarget,
    bounds: D2D_RECT_F,
    mask: Option<ID2D1Geometry>,
    opacity: f32,
    f: impl FnOnce(),
) {
    let mut params = D2D1_LAYER_PARAMETERS {
        contentBounds: bounds,
        geometricMask: ManuallyDrop::new(mask),
        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
        maskTransform: Matrix3x2::identity(),
        opacity: opacity.clamp(0.0, 1.0),
        opacityBrush: ManuallyDrop::new(None),
        layerOptions: D2D1_LAYER_OPTIONS_NONE,
    };
    // SAFETY: PushLayer / PopLayer cân đối; giải phóng bản sao COM trong ManuallyDrop ngay sau PopLayer.
    unsafe {
        rt.PushLayer(&params, None);
        f();
        rt.PopLayer();
        ManuallyDrop::drop(&mut params.geometricMask);
        ManuallyDrop::drop(&mut params.opacityBrush);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_node<A>(
    ink: &Ink,
    rt: &ID2D1RenderTarget,
    n: &Node<A>,
    l: &Laid,
    scale: f32,
    inherited_color: Color,
    skip_keyed: bool,
    is_root: bool,
) {
    if !is_root && skip_keyed && (n.key.is_some() || matches!(n.kind, Kind::Input { .. })) {
        return;
    }
    let r = l.rect;
    // Độ mờ động chỉ áp lên Visual. Mặt chữ luôn đầy đủ kể cả lúc còn khuất.
    let opacity = if is_root && skip_keyed && matches!(n.motion, crate::node::Motion::Lyric(_)) { 1. } else { n.opacity };
    if opacity <= 0.0 || r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    let color = n.color.unwrap_or(inherited_color);
    let rad = n.radius.min(r.w * 0.5).min(r.h * 0.5).max(0.0);
    let has_kids = match &n.kind {
        Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) => !k.is_empty(),
        _ => false,
    };
    let needs_rounded_clip = rad > 0.0
        && (has_kids
            || matches!(n.fill, Some(Fill::Pic(_) | Fill::Mica(..) | Fill::Lens(..)))
            || matches!(n.kind, Kind::Pic(_) | Kind::Surface(_) | Kind::Shape(Shape::Line { .. }))
            || n.scroll);
    let needs_opacity = opacity < 0.999;

    let draw_body = |masked: bool| {
        if let Some(fill) = &n.fill {
            draw_fill(rt, r, if masked { 0.0 } else { rad }, fill, scale);
        }
        draw_kind(ink, rt, n, l, scale, color, skip_keyed);
        if !skip_keyed && n.scroll && r.h > 22. {
            let max = crate::hit::scroll_limit(n, l);
            if max > 0. {
                let grip = RectF { x: r.x + r.w - 6., y: r.y, w: 3., h: crate::hit::grip_height(r.h, max) };
                draw_fill(rt, grip, 1.5, &Fill::Color(pilune_core::color::WHITE.alpha(0.15)), scale);
            }
        }
    };

    if needs_rounded_clip || needs_opacity {
        let mask = if needs_rounded_clip {
            // SAFETY: Tạo hình chữ nhật bo góc làm mặt nạ cắt cho layer.
            unsafe {
                ink.d2d_base
                    .CreateRoundedRectangleGeometry(&d2d_rrect(r, rad))
                    .ok()
                    .and_then(|g| g.cast::<ID2D1Geometry>().ok())
            }
        } else {
            None
        };
        let bounds = if needs_rounded_clip || n.scroll {
            d2d_rect(r)
        } else {
            D2D_RECT_F {
                left: -1e6,
                top: -1e6,
                right: 1e6,
                bottom: 1e6,
            }
        };
        with_layer(rt, bounds, mask, opacity, || draw_body(needs_rounded_clip));
    } else if n.scroll {
        let clip = d2d_rect(r);
        // SAFETY: Cắt theo khung chữ nhật cuộn và luôn mở lại ngay sau khi vẽ xong.
        unsafe {
            rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            draw_body(false);
            rt.PopAxisAlignedClip();
        }
    } else {
        draw_body(false);
    }
}

fn draw_fill(rt: &ID2D1RenderTarget, r: RectF, rad: f32, fill: &Fill, scale: f32) {
    match fill {
        Fill::Color(c) => {
            if c.a <= 0.0 {
                return;
            }
            let Some(brush) = solid_brush(rt, *c) else {
                return;
            };
            // SAFETY: `rt` và `brush` hợp lệ.
            unsafe {
                if rad > 0.0 {
                    rt.FillRoundedRectangle(&d2d_rrect(r, rad), &brush);
                } else {
                    rt.FillRectangle(&d2d_rect(r), &brush);
                }
            }
        }
        Fill::Down(stops) => {
            if stops.is_empty() {
                return;
            }
            if stops.len() == 1 || (stops.last().unwrap().0 - stops[0].0).abs() < 1e-4 {
                draw_fill(rt, r, rad, &Fill::Color(stops.last().unwrap().1), scale);
                return;
            }
            let y0 = stops[0].0;
            let span = stops.last().unwrap().0 - y0;
            let d2d_stops: Vec<D2D1_GRADIENT_STOP> = stops
                .iter()
                .map(|(y, c)| D2D1_GRADIENT_STOP {
                    position: ((y - y0) / span).clamp(0.0, 1.0),
                    color: d2d_color(*c),
                })
                .collect();
            // SAFETY: Tạo gradient tuyến tính dọc với mốc theo pixel từ mép trên.
            unsafe {
                let Ok(col) = rt.CreateGradientStopCollection(
                    &d2d_stops,
                    D2D1_GAMMA_2_2,
                    D2D1_EXTEND_MODE_CLAMP,
                ) else {
                    return;
                };
                let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 { x: r.x, y: r.y + y0 },
                    endPoint: Vector2 {
                        x: r.x,
                        y: r.y + y0 + span,
                    },
                };
                let Ok(brush) = rt.CreateLinearGradientBrush(&props, None, &col) else {
                    return;
                };
                if rad > 0.0 {
                    rt.FillRoundedRectangle(&d2d_rrect(r, rad), &brush);
                } else {
                    rt.FillRectangle(&d2d_rect(r), &brush);
                }
            }
        }
        Fill::Fade(stops) => {
            let px = stops.iter().map(|&(t, c)| (t * r.h, c)).collect();
            draw_fill(rt, r, rad, &Fill::Down(px), scale);
        }
        Fill::Mica(pic, [x, y, w, h]) => {
            let b = &pic.0;
            let k = (w / b.w as f32).max(h / b.h as f32);
            let left = (b.w as f32 - w / k) * 0.5 - x / k;
            let top = (b.h as f32 - h / k) * 0.5 - y / k;
            let src = D2D_RECT_F { left, top, right: left + r.w / k, bottom: top + r.h / k };
            if let Some(bitmap) = upload_pbgra(rt, b.w, b.h, &b.px) {
                // SAFETY: Both rectangles and the bitmap belong to this draw call.
                unsafe { rt.DrawBitmap(&bitmap, Some(&d2d_rect(r)), 1., D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, Some(&src)); }
            }
        }
        Fill::Pic(pic) => draw_pic_cover(rt, pic, r, scale),
        Fill::Glass(inner) => draw_fill(rt, r, rad, inner, scale),
        Fill::Lens(lens, inner) => {
            draw_fill(rt, r, rad, &Fill::Mica(lens.pic.clone(), lens.bounds), scale);
            draw_fill(rt, r, rad, inner, scale);
        }
    }
}

/// Offset and strength of the copies that make up the shadow of text and glyphs on a clear bar.
const SOFT_SHADOW: [(f32, f32, f32); 9] = [
    (0.0, 1.0, 0.30),
    (-1.0, 0.0, 0.20), (1.0, 0.0, 0.20), (0.0, -1.0, 0.16), (0.0, 2.0, 0.14),
    (-1.0, 1.0, 0.16), (1.0, 1.0, 0.16), (-1.5, 1.5, 0.08), (1.5, 1.5, 0.08),
];

fn draw_kind<A>(
    ink: &Ink,
    rt: &ID2D1RenderTarget,
    n: &Node<A>,
    l: &Laid,
    scale: f32,
    color: Color,
    skip_keyed: bool,
) {
    let ir = inset_rect(l.rect, n.pad);
    // A soft shadow like the one under desktop labels. A hard edge makes glyphs look redrawn.
    let outline = |draw: &dyn Fn(RectF, Color)| {
        if n.outline && color.a > 0.0 {
            for (dx, dy, alpha) in SOFT_SHADOW {
                draw(RectF { x: ir.x + dx, y: ir.y + dy, ..ir }, pilune_core::color::BLACK.alpha(alpha));
            }
        }
    };
    match &n.kind {
        Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids) => {
            for (c, cl) in kids.iter().zip(l.kids.iter()) {
                draw_node(ink, rt, c, cl, scale, color, skip_keyed, false);
            }
        }
        Kind::Text(s, style) => {
            outline(&|r, c| draw_text_in(rt, s, *style, r, n.justify, n.align, c));
            let draw = |c| draw_text_in(rt, s, *style, ir, n.justify, n.align, c);
            // Ảnh tĩnh mô phỏng mặt nạ tại vị trí hiện hành. Khi chạy thật chỉ vẽ chữ một lần.
            if !skip_keyed && let Some(sweep) = &n.sweep {
                draw(color.alpha(crate::layer::SWEEP_DIM));
                for row in sweep.rows(s, *style, ir.w) {
                    let clip = d2d_rect(RectF { x: ir.x, y: ir.y + row.top, w: row.x, h: row.height });
                    // SAFETY: Khung cắt hợp lệ, gỡ ngay sau khi vẽ trên cùng đích.
                    unsafe {
                        rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                        draw(color);
                        rt.PopAxisAlignedClip();
                    }
                }
            } else { draw(color); }
        }
        Kind::Input { hint, style, live, secret, .. } => {
            let dots = live.as_ref().filter(|_| *secret).map(|l| "•".repeat(l.value.chars().count()));
            let (s, color) = match live {
                Some(l) if !l.value.is_empty() => (dots.as_ref().unwrap_or(&l.value), color),
                Some(_) if color.alpha(1.) == pilune_core::color::LIGHT_INK => (hint, color.alpha(0.72)),
                Some(_) => (hint, MUTED),
                None => (hint, color),
            };
            draw_text_in(rt, s, *style, ir, n.justify, n.align, color);
        }
        Kind::Icon(Icon(name), size) => {
            let ix = match n.justify {
                Align::Center => ir.x + (ir.w - *size) * 0.5,
                Align::End => ir.x + (ir.w - *size),
                _ => ir.x,
            };
            let iy = match n.align {
                Align::Center => ir.y + (ir.h - *size) * 0.5,
                Align::End => ir.y + (ir.h - *size),
                _ => ir.y,
            };
            if name.starts_with("f-") || name.starts_with("m-") {
                outline(&|r, c| draw_icon(ink, rt, name, ix + r.x - ir.x, iy + r.y - ir.y, *size, scale, c));
            }
            draw_icon(ink, rt, name, ix, iy, *size, scale, color);
        }
        Kind::Pic(pic) => {
            let centered = matches!((n.w, n.h), (crate::node::Len::Fill(_), crate::node::Len::Fill(_)));
            draw_cover_at(rt, pic, ir, scale, centered);
        }
        Kind::Surface(surf) => crate::surface::paint_preview(ink, rt, surf, ir, scale),
        Kind::Shape(shape) => draw_shape(ink, rt, shape, ir, n.radius),
        Kind::Space | Kind::Window(_) => {}
    }
}

/// Vẽ nút và con cháu thẳng lên `ID2D1RenderTarget` có sẵn (dùng cho `CompositionDrawingSurface`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_layer_to_target<A>(
    ink: &Ink,
    rt: &ID2D1RenderTarget,
    n: &Node<A>,
    l: &Laid,
    scale: f32,
    inherited_color: Color,
    skip_keyed: bool,
) {
    // SAFETY: Lưu và khôi phục transform của `rt` quanh việc vẽ lớp tại gốc (0, 0).
    unsafe {
        let mut prev = Matrix3x2::identity();
        rt.GetTransform(&mut prev);
        let xform = Matrix3x2::translation(-l.rect.x, -l.rect.y) * prev;
        rt.SetTransform(&xform);
        draw_node(ink, rt, n, l, scale, inherited_color, skip_keyed, true);
        rt.SetTransform(&prev);
    }
}

/// Vẽ mặt nạ hình chữ nhật bo bốn góc độc lập (trắng đục) cho `DropShadow`.
pub(crate) fn draw_rrect_mask(
    ink: &Ink,
    rt: &ID2D1RenderTarget,
    w: f32,
    h: f32,
    rad: [f32; 4],
) {
    let Some(white) = solid_brush(rt, INK) else {
        return;
    };
    let max_r = (w * 0.5).min(h * 0.5).max(0.0);
    let r = [
        rad[0].clamp(0.0, max_r),
        rad[1].clamp(0.0, max_r),
        rad[2].clamp(0.0, max_r),
        rad[3].clamp(0.0, max_r),
    ];
    let uniform = (r[0] - r[1]).abs() < 0.01
        && (r[1] - r[2]).abs() < 0.01
        && (r[2] - r[3]).abs() < 0.01;
    if uniform {
        // SAFETY: Vẽ hình chữ nhật bo góc đều lên `rt` hợp lệ.
        unsafe {
            rt.FillRoundedRectangle(
                &d2d_rrect(RectF { x: 0.0, y: 0.0, w, h }, r[0]),
                &white,
            );
        }
        return;
    }
    // SAFETY: Tạo PathGeometry 4 góc bo riêng cho mặt nạ đổ bóng (như chế độ notch).
    unsafe {
        let Ok(geom) = ink.d2d_base.CreatePathGeometry() else {
            return;
        };
        let Ok(sink) = geom.Open() else { return };
        sink.BeginFigure(Vector2 { x: r[0], y: 0.0 }, D2D1_FIGURE_BEGIN_FILLED);
        sink.AddLine(Vector2 { x: w - r[1], y: 0.0 });
        if r[1] > 0.0 {
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: Vector2 { x: w, y: r[1] },
                size: D2D_SIZE_F { width: r[1], height: r[1] },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
        }
        sink.AddLine(Vector2 { x: w, y: h - r[2] });
        if r[2] > 0.0 {
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: Vector2 { x: w - r[2], y: h },
                size: D2D_SIZE_F { width: r[2], height: r[2] },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
        }
        sink.AddLine(Vector2 { x: r[3], y: h });
        if r[3] > 0.0 {
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: Vector2 { x: 0.0, y: h - r[3] },
                size: D2D_SIZE_F { width: r[3], height: r[3] },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
        }
        sink.AddLine(Vector2 { x: 0.0, y: r[0] });
        if r[0] > 0.0 {
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: Vector2 { x: r[0], y: 0.0 },
                size: D2D_SIZE_F { width: r[0], height: r[0] },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
        }
        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
        if sink.Close().is_ok() {
            rt.FillGeometry(&geom, &white, None);
        }
    }
}

pub fn draw_text_in(
    rt: &ID2D1RenderTarget,
    s: &str,
    style: TextStyle,
    ir: RectF,
    justify: Align,
    align: Align,
    color: Color,
) {
    if s.is_empty() || ir.w <= 0.0 || ir.h <= 0.0 {
        return;
    }
    // Cộng trừ `pad` làm bề rộng hụt cỡ 1e-5 px. Không bù thì chữ vừa khít bị cắt thành dấu ba chấm.
    let Ok(shaped) = crate::text::shape(s, style, ir.w + 0.02) else {
        return;
    };
    let Some(brush) = solid_brush(rt, color) else {
        return;
    };
    // Nhiều dòng thì DirectWrite phải canh từng dòng. Bố cục nằm trong bộ nhớ đệm nên vẽ xong trả lại như cũ.
    let centered = justify == Align::Center && shaped.lines > 1;
    let align_lines = |to| {
        if centered {
            // SAFETY: `shaped.layout` là bố cục hợp lệ do `shape` vừa trả về, chỉ dùng trên luồng này.
            _ = unsafe { shaped.layout.SetTextAlignment(to) };
        }
    };
    align_lines(DWRITE_TEXT_ALIGNMENT_CENTER);
    let x = match justify {
        Align::Center if centered => ir.x,
        Align::Center => ir.x + (ir.w - shaped.width) * 0.5,
        Align::End => ir.x + (ir.w - shaped.width),
        _ => ir.x,
    };
    let y = match align {
        Align::Center => ir.y + (ir.h - shaped.height) * 0.5,
        Align::End => ir.y + (ir.h - shaped.height),
        _ => ir.y,
    };
    // SAFETY: `shaped.layout` và `brush` hợp lệ; bật emoji màu.
    unsafe {
        rt.DrawTextLayout(
            Vector2 { x, y },
            &shaped.layout,
            &brush,
            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
        );
    }
    align_lines(DWRITE_TEXT_ALIGNMENT_LEADING);
}

fn upload_pbgra(rt: &ID2D1RenderTarget, w: u32, h: u32, px: &[u8]) -> Option<ID2D1Bitmap> {
    if w == 0 || h == 0 || px.len() < (w * h * 4) as usize {
        return None;
    }
    let props = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
    };
    // SAFETY: `px` có ít nhất `w * h * 4` byte định dạng PBGRA32.
    unsafe {
        rt.CreateBitmap(
            D2D_SIZE_U { width: w, height: h },
            Some(px.as_ptr() as *const c_void),
            w * 4,
            &props,
        )
        .ok()
    }
}

/// Thu nhỏ vùng con của ảnh PBGRA theo trung bình diện tích để ảnh nhỏ không bị răng cưa.
fn downscale_area_region(
    src: &Bitmap,
    sx0: f32,
    sy0: f32,
    sw: f32,
    sh: f32,
    dst_w: u32,
    dst_h: u32,
) -> Bitmap {
    let dst_w = dst_w.max(1);
    let dst_h = dst_h.max(1);
    let mut out = vec![0u8; (dst_w * dst_h * 4) as usize];
    let rx = sw / dst_w as f32;
    let ry = sh / dst_h as f32;

    for dy in 0..dst_h {
        let y0 = (sy0 + dy as f32 * ry).clamp(0.0, src.h as f32);
        let y1 = (sy0 + (dy + 1) as f32 * ry).clamp(0.0, src.h as f32);
        let iy0 = y0.floor() as u32;
        let iy1 = (y1.ceil() as u32).min(src.h);
        for dx in 0..dst_w {
            let x0 = (sx0 + dx as f32 * rx).clamp(0.0, src.w as f32);
            let x1 = (sx0 + (dx + 1) as f32 * rx).clamp(0.0, src.w as f32);
            let ix0 = x0.floor() as u32;
            let ix1 = (x1.ceil() as u32).min(src.w);

            let mut acc = [0.0_f32; 4];
            let mut wsum = 0.0_f32;
            for sy in iy0..iy1 {
                let wy = (y1.min((sy + 1) as f32) - y0.max(sy as f32)).max(0.0);
                for sx in ix0..ix1 {
                    let wx = (x1.min((sx + 1) as f32) - x0.max(sx as f32)).max(0.0);
                    let w = wx * wy;
                    let si = ((sy * src.w + sx) * 4) as usize;
                    acc[0] += f32::from(src.px[si]) * w;
                    acc[1] += f32::from(src.px[si + 1]) * w;
                    acc[2] += f32::from(src.px[si + 2]) * w;
                    acc[3] += f32::from(src.px[si + 3]) * w;
                    wsum += w;
                }
            }
            let di = ((dy * dst_w + dx) * 4) as usize;
            if wsum > 0.0 {
                let inv = 1.0 / wsum;
                out[di] = (acc[0] * inv).round().clamp(0.0, 255.0) as u8;
                out[di + 1] = (acc[1] * inv).round().clamp(0.0, 255.0) as u8;
                out[di + 2] = (acc[2] * inv).round().clamp(0.0, 255.0) as u8;
                out[di + 3] = (acc[3] * inv).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    Bitmap {
        w: dst_w,
        h: dst_h,
        px: out,
    }
}

pub(crate) fn draw_pic_cover(rt: &ID2D1RenderTarget, pic: &Pic, r: RectF, scale: f32) {
    draw_cover_at(rt, pic, r, scale, false);
}

/// The `w` x `h` pixel area nearest to `r`, so a bitmap of that size is copied instead of resampled again.
fn on_pixels(rt: &ID2D1RenderTarget, r: RectF, w: u32, h: u32) -> D2D_RECT_F {
    let (mut m, mut dpi_x, mut dpi_y) = (Matrix3x2::identity(), 96.0, 96.0);
    // SAFETY: Both calls only read the state of a valid render target.
    unsafe {
        rt.GetTransform(&mut m);
        rt.GetDpi(&mut dpi_x, &mut dpi_y);
    }
    let (kx, ky) = (dpi_x / 96.0, dpi_y / 96.0);
    if m.m12 != 0.0 || m.m21 != 0.0 || m.m11 <= 0.0 || m.m22 <= 0.0 {
        return d2d_rect(r);
    }
    let left = ((r.x * m.m11 + m.m31) * kx).round();
    let top = ((r.y * m.m22 + m.m32) * ky).round();
    let x = |px: f32| (px / kx - m.m31) / m.m11;
    let y = |px: f32| (px / ky - m.m32) / m.m22;
    D2D_RECT_F { left: x(left), top: y(top), right: x(left + w as f32), bottom: y(top + h as f32) }
}

pub(crate) fn draw_cover_at(rt: &ID2D1RenderTarget, pic: &Pic, r: RectF, scale: f32, centered: bool) {
    let b = &pic.0;
    if b.w == 0 || b.h == 0 || r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    let sw = b.w as f32;
    let sh = b.h as f32;
    let ratio = (r.w / sw).max(r.h / sh);
    let vis_w = r.w / ratio;
    let vis_h = r.h / ratio;
    let sx = (sw - vis_w) * 0.5;
    // Hình nền neo trên, bìa album cắt giữa giống UniformToFill của Composition.
    let sy = if centered { (sh - vis_h) * 0.5 } else { 0.0 };

    let dst_px_w = (r.w * scale).round().max(1.0) as u32;
    let dst_px_h = (r.h * scale).round().max(1.0) as u32;
    let mut dst_rect = d2d_rect(r);

    // Khi thu nhỏ nhiều hơn 1,5 lần, dùng lọc trung bình diện tích để ảnh bìa mịn giống Chrome.
    if vis_w > dst_px_w as f32 * 1.5 || vis_h > dst_px_h as f32 * 1.5 {
        let small = downscale_area_region(b, sx, sy, vis_w, vis_h, dst_px_w, dst_px_h);
        dst_rect = on_pixels(rt, r, small.w, small.h);
        if let Some(bmp) = upload_pbgra(rt, small.w, small.h, &small.px) {
            // SAFETY: `bmp` hợp lệ trên `rt`.
            unsafe {
                rt.DrawBitmap(
                    &bmp,
                    Some(&dst_rect),
                    1.0,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
            }
        }
    } else if let Some(bmp) = upload_pbgra(rt, b.w, b.h, &b.px) {
        let src_rect = D2D_RECT_F {
            left: sx,
            top: sy,
            right: sx + vis_w,
            bottom: sy + vis_h,
        };
        // SAFETY: `bmp` hợp lệ và `src_rect` nằm trong kích thước ảnh nguồn.
        unsafe {
            rt.DrawBitmap(
                &bmp,
                Some(&dst_rect),
                1.0,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                Some(&src_rect),
            );
        }
    }
}

pub(crate) fn find_color_icon(name: &str, need_px: u32) -> Option<(u32, &'static [u8])> {
    let idx = icons::SIZES
        .iter()
        .position(|&s| s >= need_px)
        .unwrap_or(icons::SIZES.len() - 1);
    let sz = icons::SIZES[idx];
    let len = (sz * sz * 4) as usize;
    if let Ok(i) = icons::COLOR.binary_search_by_key(&name, |e| e.0) {
        let off = icons::COLOR[i].1[idx] as usize;
        return Some((sz, &icons::PIXELS[off..off + len]));
    }
    #[cfg(any(test, feature = "sample"))]
    if let Ok(i) = icons::sample::COLOR.binary_search_by_key(&name, |e| e.0) {
        let off = icons::sample::COLOR[i].1[idx] as usize;
        return Some((sz, &icons::sample::PIXELS[off..off + len]));
    }
    None
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_icon(
    ink: &Ink,
    rt: &ID2D1RenderTarget,
    name: &str,
    x: f32,
    y: f32,
    size: f32,
    scale: f32,
    color: Color,
) {
    if size <= 0.0 {
        return;
    }
    if name.starts_with("f-") || name.starts_with("m-") {
        let Some((vb, geom)) = ink.mono_geometry(name) else {
            return;
        };
        let Some(brush) = solid_brush(rt, color) else {
            return;
        };
        let s = size / vb;
        // SAFETY: Lưu và khôi phục transform của `rt` quanh lệnh FillGeometry.
        unsafe {
            let mut prev = Matrix3x2::identity();
            rt.GetTransform(&mut prev);
            let xform = Matrix3x2::scale(s, s) * Matrix3x2::translation(x, y) * prev;
            rt.SetTransform(&xform);
            rt.FillGeometry(&geom, &brush, None);
            rt.SetTransform(&prev);
        }
    } else {
        let need_px = (size * scale).ceil().max(1.0) as u32;
        let Some((sz, px)) = find_color_icon(name, need_px) else {
            return;
        };
        let Some(bmp) = upload_pbgra(rt, sz, sz, px) else {
            return;
        };
        let dst = D2D_RECT_F {
            left: x,
            top: y,
            right: x + size,
            bottom: y + size,
        };
        // SAFETY: `bmp` hợp lệ trên `rt`.
        unsafe {
            rt.DrawBitmap(
                &bmp,
                Some(&dst),
                1.0,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
        }
    }
}

fn draw_shape(ink: &Ink, rt: &ID2D1RenderTarget, shape: &Shape, r: RectF, radius: f32) {
    if r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    match shape {
        Shape::Terminal(line) => line.draw(rt,r),
        Shape::Qr(code) => {
            let [white, black] = [pilune_core::color::WHITE, pilune_core::color::BLACK].map(|c| solid_brush(rt, c));
            let (Some(white), Some(black)) = (white, black) else { return };
            // Whole pixels per square keep the edges sharp. Readers want four squares of white around the code.
            let n = f32::from(code.size);
            let pitch = r.w.min(r.h) / (n + 8.0);
            let pitch = if pitch >= 1.0 { pitch.floor() } else { pitch };
            let [left, top] = [r.x + (r.w - n * pitch) * 0.5, r.y + (r.h - n * pitch) * 0.5].map(f32::round);
            // SAFETY: The render target owns both live brushes.
            unsafe { rt.FillRoundedRectangle(&d2d_rrect(r, radius), &white) };
            for y in 0..code.size {
                let mut x = 0;
                while x < code.size {
                    let from = x;
                    while code.dark(x, y) { x += 1; }
                    if x > from {
                        let run = RectF { x: left + f32::from(from) * pitch, y: top + f32::from(y) * pitch,
                            w: f32::from(x - from) * pitch, h: pitch };
                        // SAFETY: The render target owns the live brush.
                        unsafe { rt.FillRectangle(&d2d_rect(run), &black) };
                    }
                    x += 1;
                }
            }
        }
        Shape::Dots { columns, total, elapsed, color, track, today } => {
            let cols = (*columns).max(1);
            let pitch = (r.w / f32::from(cols)).min(r.h / f32::from(total.div_ceil(cols).max(1)));
            let brushes = [*color, *today, *track].map(|c| solid_brush(rt,c));
            for day in 0..*total {
                let index = if day < *elapsed { 0 } else if day == *elapsed { 1 } else { 2 };
                if let Some(brush) = &brushes[index] {
                    let x = r.x + (f32::from(day % cols) + 0.5) * pitch;
                    let y = r.y + (f32::from(day / cols) + 0.5) * pitch;
                    let radius = pitch * if index == 1 { 0.49 } else { 0.35 };
                    let circle = D2D1_ELLIPSE { point: Vector2 { x, y }, radiusX: radius, radiusY: radius };
                    // SAFETY: The render target owns the live brush and the ellipse is in bounds.
                    unsafe { rt.FillEllipse(&circle, brush) };
                }
            }
        }
        Shape::Ring {
            radius,
            width,
            value,
            color,
            track,
        } => {
            if *radius <= 0.0 {
                return;
            }
            let cx = r.x + r.w * 0.5;
            let cy = r.y + r.h * 0.5;
            let ellipse = D2D1_ELLIPSE {
                point: Vector2 { x: cx, y: cy },
                radiusX: *radius,
                radiusY: *radius,
            };
            if track.a > 0.0
                && let Some(tb) = solid_brush(rt, *track)
            {
                // SAFETY: `rt` và `tb` hợp lệ.
                unsafe { rt.DrawEllipse(&ellipse, &tb, *width, None) };
            }
            let v = value.clamp(0.0, 1.0);
            if v <= 0.0 || color.a <= 0.0 {
                return;
            }
            let Some(cb) = solid_brush(rt, *color) else {
                return;
            };
            if v >= 0.9995 {
                // SAFETY: Vẽ đủ vòng tròn khi giá trị chạm 1.
                unsafe { rt.DrawEllipse(&ellipse, &cb, *width, None) };
                return;
            }
            let end_angle = -FRAC_PI_2 + v * 2.0 * PI;
            let p0 = Vector2 {
                x: cx,
                y: cy - *radius,
            };
            let p1 = Vector2 {
                x: cx + *radius * end_angle.cos(),
                y: cy + *radius * end_angle.sin(),
            };
            // SAFETY: Tạo path geometry một cung tròn theo chiều kim đồng hồ từ đỉnh.
            unsafe {
                let Ok(geom) = ink.d2d_base.CreatePathGeometry() else {
                    return;
                };
                let Ok(sink) = geom.Open() else { return };
                sink.BeginFigure(p0, D2D1_FIGURE_BEGIN_HOLLOW);
                let arc = D2D1_ARC_SEGMENT {
                    point: p1,
                    size: D2D_SIZE_F {
                        width: *radius,
                        height: *radius,
                    },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: if v > 0.5 {
                        D2D1_ARC_SIZE_LARGE
                    } else {
                        D2D1_ARC_SIZE_SMALL
                    },
                };
                sink.AddArc(&arc);
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                if sink.Close().is_ok() {
                    rt.DrawGeometry(&geom, &cb, *width, &ink.round_stroke);
                }
            }
        }
        Shape::Bar {
            value,
            color,
            track,
        } => {
            let rad = r.h * 0.5;
            if track.a > 0.0
                && let Some(tb) = solid_brush(rt, *track)
            {
                // SAFETY: Vẽ nền thanh số liệu hai đầu tròn.
                unsafe { rt.FillRoundedRectangle(&d2d_rrect(r, rad), &tb) };
            }
            let v = value.clamp(0.0, 1.0);
            let fw = r.w * v;
            if fw <= 0.0 || color.a <= 0.0 {
                return;
            }
            let Some(cb) = solid_brush(rt, *color) else {
                return;
            };
            // Cắt theo nền bo tròn để giá trị rất nhỏ vẫn không lòi góc khỏi thanh.
            // SAFETY: Tạo hình chữ nhật bo góc làm mặt nạ cắt cho phần tô.
            let mask = unsafe {
                ink.d2d_base
                    .CreateRoundedRectangleGeometry(&d2d_rrect(r, rad))
                    .ok()
                    .and_then(|g| g.cast::<ID2D1Geometry>().ok())
            };
            let fill_rect = RectF {
                x: r.x,
                y: r.y,
                w: fw,
                h: r.h,
            };
            let fill_rad = rad.min(fw * 0.5);
            with_layer(rt, d2d_rect(r), mask, 1.0, || {
                // SAFETY: `rt` và `cb` hợp lệ bên trong layer.
                unsafe { rt.FillRoundedRectangle(&d2d_rrect(fill_rect, fill_rad), &cb) };
            });
        }
        Shape::Line {
            points,
            width,
            color,
            area,
        } => {
            if points.len() < 2 {
                return;
            }
            // Khớp công thức mockup `ui.js`: `h - 1.5 - v * (h - 3)` khi `width = 2`.
            let pad = (*width * 0.75).min(r.h * 0.5);
            let span_y = (r.h - 2.0 * pad).max(0.0);
            let denom = (points.len() - 1) as f32;
            let pts: Vec<Vector2> = points
                .iter()
                .enumerate()
                .map(|(i, &v)| Vector2 {
                    x: r.x + (i as f32) * r.w / denom,
                    y: r.y + r.h - pad - v.clamp(0.0, 1.0) * span_y,
                })
                .collect();

            if let Some(area_col) = *area
                && area_col.a > 0.0
                && let Some(ab) = solid_brush(rt, area_col)
            {
                // SAFETY: Tạo đa giác đóng từ đường biểu đồ xuống đáy khung để tô màu nền.
                unsafe {
                    if let Ok(geom) = ink.d2d_base.CreatePathGeometry()
                        && let Ok(sink) = geom.Open()
                    {
                        sink.BeginFigure(pts[0], D2D1_FIGURE_BEGIN_FILLED);
                        for &p in &pts[1..] {
                            sink.AddLine(p);
                        }
                        sink.AddLine(Vector2 {
                            x: r.x + r.w,
                            y: r.y + r.h,
                        });
                        sink.AddLine(Vector2 {
                            x: r.x,
                            y: r.y + r.h,
                        });
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        if sink.Close().is_ok() {
                            rt.FillGeometry(&geom, &ab, None);
                        }
                    }
                }
            }

            if color.a > 0.0
                && let Some(lb) = solid_brush(rt, *color)
            {
                // SAFETY: Tạo đường gấp khúc hở và vẽ với đầu và khớp nối bo tròn.
                unsafe {
                    if let Ok(geom) = ink.d2d_base.CreatePathGeometry()
                        && let Ok(sink) = geom.Open()
                    {
                        sink.BeginFigure(pts[0], D2D1_FIGURE_BEGIN_HOLLOW);
                        for &p in &pts[1..] {
                            sink.AddLine(p);
                        }
                        sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        if sink.Close().is_ok() {
                            rt.DrawGeometry(&geom, &lb, *width, &ink.round_stroke);
                        }
                    }
                }
            }
        }
        Shape::Edge {
            width,
            value,
            color,
        } => {
            let v = value.clamp(0.0, 1.0);
            if v <= 0.0 || color.a <= 0.0 {
                return;
            }
            let Some(cb) = solid_brush(rt, *color) else {
                return;
            };
            let hw = *width * 0.5;
            let most = ((r.h - *width) * 0.5).min((r.w - *width) * 0.5).max(0.0);
            let rad = if radius > 0.0 { (radius - hw).clamp(0.0, most) } else { most };
            let inner = RectF {
                x: r.x + hw,
                y: r.y + hw,
                w: (r.w - *width).max(0.0),
                h: (r.h - *width).max(0.0),
            };
            if v >= 0.9995 {
                // SAFETY: Vẽ đủ viền quanh pill khi giá trị chạm 1.
                unsafe { rt.DrawRoundedRectangle(&d2d_rrect(inner, rad), &cb, *width, None) };
                return;
            }
            let lx = inner.x + rad;
            let rx = inner.x + inner.w - rad;
            let ty = inner.y + rad;
            let by = inner.y + inner.h - rad;
            let top_y = inner.y;
            let bot_y = inner.y + inner.h;
            let left_x = inner.x;
            let right_x = inner.x + inner.w;
            let mid_x = inner.x + inner.w * 0.5;

            let sw = (rx - lx).max(0.0);
            let sh = (by - ty).max(0.0);
            let q = FRAC_PI_2 * rad;
            let perim = 2.0 * sw + 2.0 * sh + 4.0 * q;
            if perim <= 0.0 {
                return;
            }
            let mut rem = v * perim;

            // SAFETY: Xây dựng đường viền theo chiều kim đồng hồ bắt đầu từ giữa cạnh trên.
            unsafe {
                let Ok(geom) = ink.d2d_base.CreatePathGeometry() else {
                    return;
                };
                let Ok(sink) = geom.Open() else { return };
                sink.BeginFigure(Vector2 { x: mid_x, y: top_y }, D2D1_FIGURE_BEGIN_HOLLOW);

                let add_line = |rem: &mut f32, x0: f32, y0: f32, dx: f32, dy: f32, len: f32| {
                    if *rem > 0.0 && len > 0.0 {
                        let t = (*rem).min(len);
                        sink.AddLine(Vector2 { x: x0 + dx * t, y: y0 + dy * t });
                        *rem -= t;
                    }
                };
                let add_arc = |rem: &mut f32, cx: f32, cy: f32, start: f32| {
                    if *rem > 0.0 && q > 0.0 {
                        let t = (*rem).min(q);
                        let ang = start + t / rad;
                        sink.AddArc(&D2D1_ARC_SEGMENT {
                            point: Vector2 { x: cx + rad * ang.cos(), y: cy + rad * ang.sin() },
                            size: D2D_SIZE_F { width: rad, height: rad },
                            rotationAngle: 0.0,
                            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                            arcSize: D2D1_ARC_SIZE_SMALL,
                        });
                        *rem -= t;
                    }
                };

                add_line(&mut rem, mid_x, top_y, 1.0, 0.0, (rx - mid_x).max(0.0));
                add_arc(&mut rem, rx, ty, -FRAC_PI_2);
                add_line(&mut rem, right_x, ty, 0.0, 1.0, sh);
                add_arc(&mut rem, rx, by, 0.0);
                add_line(&mut rem, rx, bot_y, -1.0, 0.0, sw);
                add_arc(&mut rem, lx, by, FRAC_PI_2);
                add_line(&mut rem, left_x, by, 0.0, -1.0, sh);
                add_arc(&mut rem, lx, ty, PI);
                add_line(&mut rem, lx, top_y, 1.0, 0.0, (mid_x - lx).max(0.0));

                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                if sink.Close().is_ok() {
                    rt.DrawGeometry(&geom, &cb, *width, &ink.round_stroke);
                }
            }
        }
    }
}

// ---- Giải mã ảnh bằng WIC và tạo nền làm mờ `.art` (chép từ Đợt 0 `pill/src/media.rs`) ----

/// Giải mã ảnh từ file bằng WIC về PBGRA32, thu nhỏ cho lọt trong `max` (giữ tỉ lệ, không phóng to).
pub fn load(path: &Path, max: (u32, u32)) -> windows::core::Result<Pic> {
    let _com = Com::init();
    let factory = wic()?;
    let wide = HSTRING::from(path);
    // SAFETY: Đường dẫn là chuỗi hợp lệ suốt lời gọi.
    let decoder = unsafe {
        factory.CreateDecoderFromFilename(&wide, None, GENERIC_READ, WICDecodeMetadataCacheOnLoad)?
    };
    let limit = |v: u32| if v == 0 { f64::MAX } else { f64::from(v) };
    decode(&factory, &decoder, |w, h| (limit(max.0) / w).min(limit(max.1) / h))
}

/// Giải mã ảnh bìa đã nằm trong bộ nhớ, thu nhỏ vừa đủ phủ kín ô vuông cạnh `side`.
pub fn load_cover(bytes: &[u8], side: u32) -> Option<Pic> {
    let _com = Com::init();
    let factory = wic().ok()?;
    // SAFETY: Stream đọc thẳng `bytes`, và chỉ được dùng tới khi hàm này trả về.
    let decoder = unsafe {
        let stream = factory.CreateStream().ok()?;
        stream.InitializeFromMemory(bytes).ok()?;
        factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad).ok()?
    };
    decode(&factory, &decoder, |w, h| f64::from(side) / w.min(h)).ok()
}

/// COM trên luồng hiện tại, trả lại đúng một lần. Khai báo trước các đối tượng WIC để được thả sau chúng.
struct Com(bool);

impl Com {
    fn init() -> Self {
        // SAFETY: Luồng đã ở chế độ COM khác thì hàm báo lỗi và không cần trả lại.
        Self(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: Cân với lần khởi tạo thành công trên chính luồng này.
            unsafe { CoUninitialize() };
        }
    }
}

fn wic() -> windows::core::Result<IWICImagingFactory> {
    // SAFETY: Bên gọi giữ `Com` cho tới khi dùng xong WIC.
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

/// Khung hình đầu tiên, thu nhỏ bằng Fant theo tỉ lệ `shrink(rộng, cao)`. Tỉ lệ trên 1 thì giữ cỡ gốc.
fn decode(
    factory: &IWICImagingFactory,
    decoder: &IWICBitmapDecoder,
    shrink: impl FnOnce(f64, f64) -> f64,
) -> windows::core::Result<Pic> {
    // SAFETY: Mọi đối tượng WIC còn sống trong hàm, bộ đệm đủ `stride * cao` byte.
    unsafe {
        let frame = decoder.GetFrame(0)?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h)?;
        let s = shrink(f64::from(w), f64::from(h));
        let source: IWICBitmapSource = if s < 1.0 {
            w = ((f64::from(w) * s).round() as u32).max(1);
            h = ((f64::from(h) * s).round() as u32).max(1);
            let scaler = factory.CreateBitmapScaler()?;
            scaler.Initialize(&frame, w, h, WICBitmapInterpolationModeFant)?;
            scaler.cast()?
        } else {
            frame.cast()?
        };

        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &source,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let stride = w * 4;
        let mut px = vec![0u8; (stride * h) as usize];
        converter.CopyPixels(std::ptr::null(), stride, &mut px)?;
        Ok(Pic(Arc::new(Bitmap { w, h, px })))
    }
}

fn sample_bilinear_rgb(src: &Bitmap, fx: f32, fy: f32) -> [f32; 3] {
    let x = fx.clamp(0.0, (src.w - 1) as f32);
    let y = fy.clamp(0.0, (src.h - 1) as f32);
    let x0 = x.floor() as u32;
    let y0 = y.floor() as u32;
    let x1 = (x0 + 1).min(src.w - 1);
    let y1 = (y0 + 1).min(src.h - 1);
    let tx = x - x0 as f32;
    let ty = y - y0 as f32;

    let at = |px: u32, py: u32| -> [f32; 3] {
        let i = ((py * src.w + px) * 4) as usize;
        [
            src.px[i + 2] as f32,
            src.px[i + 1] as f32,
            src.px[i] as f32,
        ]
    };
    let c00 = at(x0, y0);
    let c10 = at(x1, y0);
    let c01 = at(x0, y1);
    let c11 = at(x1, y1);
    let mut out = [0.0_f32; 3];
    for c in 0..3 {
        let top = c00[c] * (1.0 - tx) + c10[c] * tx;
        let bot = c01[c] * (1.0 - tx) + c11[c] * tx;
        out[c] = top * (1.0 - ty) + bot * ty;
    }
    out
}

fn box_blur_rgb(buf: &mut [[f32; 3]], tmp: &mut [[f32; 3]], w: usize, h: usize, radius: usize) {
    if radius == 0 || w == 0 || h == 0 {
        return;
    }
    let inv = 1.0 / (2 * radius + 1) as f32;
    for y in 0..h {
        let row = y * w;
        let mut acc = [0.0_f32; 3];
        for k in -(radius as isize)..=(radius as isize) {
            let sx = k.clamp(0, w as isize - 1) as usize;
            let p = buf[row + sx];
            acc[0] += p[0];
            acc[1] += p[1];
            acc[2] += p[2];
        }
        for x in 0..w {
            tmp[row + x] = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
            let sub_x = (x as isize - radius as isize).clamp(0, w as isize - 1) as usize;
            let add_x = (x as isize + radius as isize + 1).clamp(0, w as isize - 1) as usize;
            let ps = buf[row + sub_x];
            let pa = buf[row + add_x];
            acc[0] += pa[0] - ps[0];
            acc[1] += pa[1] - ps[1];
            acc[2] += pa[2] - ps[2];
        }
    }
    for x in 0..w {
        let mut acc = [0.0_f32; 3];
        for k in -(radius as isize)..=(radius as isize) {
            let sy = k.clamp(0, h as isize - 1) as usize;
            let p = tmp[sy * w + x];
            acc[0] += p[0];
            acc[1] += p[1];
            acc[2] += p[2];
        }
        for y in 0..h {
            buf[y * w + x] = [acc[0] * inv, acc[1] * inv, acc[2] * inv];
            let sub_y = (y as isize - radius as isize).clamp(0, h as isize - 1) as usize;
            let add_y = (y as isize + radius as isize + 1).clamp(0, h as isize - 1) as usize;
            let ps = tmp[sub_y * w + x];
            let pa = tmp[add_y * w + x];
            acc[0] += pa[0] - ps[0];
            acc[1] += pa[1] - ps[1];
            acc[2] += pa[2] - ps[2];
        }
    }
}

/// Reuse the wallpaper thumbnail. Only the sample picker needs a simulated live backdrop.
pub fn material_sample(src: &Pic, material: pilune_core::look::Material, light: bool) -> Pic {
    use pilune_core::look::Material;
    sample(src, material, light, 64, match material {
        Material::Mica | Material::MicaDark => 6,
        Material::LiquidGlass => 1,
        _ => 2,
    })
}

/// The wallpaper behind a glass widget on the desktop, with a blur from 0 to 100.
pub fn desktop_glass(src: &Pic, material: pilune_core::look::Material, light: bool, blur: u8) -> Pic {
    let liquid = material == pilune_core::look::Material::LiquidGlass;
    // Standard deviation on a screen 1920 pixels wide. A strong blur needs few pixels.
    let sigma = (4. + f32::from(blur.min(100)) * 0.8) * if liquid { 0.3 } else { 1. };
    let side = if sigma < 20. { 320 } else if sigma < 50. { 128 } else { 64 };
    let s = sigma * side as f32 / 1920.;
    sample(src, material, light, side, (((4. * s * s + 1.).sqrt() - 1.) / 2.).round() as usize)
}

fn sample(src: &Pic, material: pilune_core::look::Material, light: bool, side: u32, radius: usize) -> Pic {
    use pilune_core::look::Material;
    use std::sync::Weak;
    type Entry = (Weak<Bitmap>, Material, bool, (u32, usize), Weak<Bitmap>);
    thread_local! { static CACHE: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) }; }
    CACHE.with_borrow_mut(|cache| {
        cache.retain(|(source, .., result)| source.strong_count() != 0 && result.strong_count() != 0);
        if let Some(entry) = cache.iter().find(|(source, m, l, how, _)| {
            source.as_ptr() == Arc::as_ptr(&src.0) && *m == material && *l == light && *how == (side, radius)
        }) && let Some(pic) = entry.4.upgrade() {
            return Pic(pic);
        }
        let small = src.0.shrunk(side);
        if small.0.w == 0 || small.0.h == 0 || small.0.w > side || small.0.h > side
            || small.0.px.len() != (small.0.w * small.0.h * 4) as usize {
            let v = if light { 240 } else { 32 };
            return Pic(Arc::new(Bitmap { w: 1, h: 1, px: vec![v, v, v, 255] }));
        }
        let (w, h) = (small.0.w as usize, small.0.h as usize);
        let mut buf: Vec<_> = small.0.px.as_chunks::<4>().0.iter()
            .map(|&[b, g, r, _]| [b as f32, g as f32, r as f32]).collect();
        let mut tmp = vec![[0.; 3]; buf.len()];
        let (base, amount) = match material {
            Material::Mica => (if light { 246. } else { 32. }, 0.14),
            Material::MicaDark => (if light { 226. } else { 15. }, 0.11),
            _ => (0., 1.),
        };
        if radius > 0 {
            for _ in 0..3 { box_blur_rgb(&mut buf, &mut tmp, w, h, radius); }
        }
        let mut px = Vec::with_capacity(w * h * 4);
        for mut pixel in buf {
            if material == Material::Acrylic {
                let [b, g, r] = pixel;
                let luma = b * 0.11 + g * 0.59 + r * 0.30;
                let target = if light { 230. } else { 52. };
                // Keep hue while bringing out-of-gamut channels back into range.
                let spread = pixel.iter().fold(1.15_f32, |s, &v| {
                    if v < luma { s.min(target / (luma - v)) }
                    else if v > luma { s.min((255. - target) / (v - luma)) }
                    else { s }
                });
                pixel = pixel.map(|v| {
                    let lit = target + (v - luma) * spread;
                    let saturated = (luma + (v - luma) * 1.15).clamp(0., 255.);
                    saturated + (lit - saturated) * (160. / 255.)
                });
            }
            let [b, g, r] = pixel.map(|v| (base + (v - base) * amount).round() as u8);
            px.extend([b, g, r, 255]);
        }
        let result = Pic(Arc::new(Bitmap { w: w as u32, h: h as u32, px }));
        cache.push((Arc::downgrade(&src.0), material, light, (side, radius), Arc::downgrade(&result.0)));
        result
    })
}

/// Thu nhỏ và làm mờ ảnh khớp lớp `.art` trong mockup; ảnh đầu ra luôn không vượt quá `128×256`.
/// Dải tối phủ lên trên là [`Fill::Fade`] do bên gọi thêm, vì nó đi theo chiều cao của bảng.
pub fn backdrop(src: &Pic) -> Pic {
    let b = &src.0;
    if b.w == 0 || b.h == 0 {
        return Pic(Arc::new(Bitmap {
            w: 1,
            h: 1,
            px: vec![0, 0, 0, 255],
        }));
    }

    // Tỉ lệ 1/4 của bảng cao nhất (`438×755` -> `110×189`). Bảng thấp hơn thì dùng phần trên.
    const PANEL_W: f32 = 438.0;
    const PANEL_H: f32 = 755.0;
    /// Chiều cao bảng chính trong mockup, để đặt ảnh bìa đúng chỗ.
    const HOME_H: f32 = 475.0;
    const SCALE: f32 = 0.25;
    let pad = (70.0 * SCALE).round() as usize; // 18 px
    let out_w = ((PANEL_W * SCALE).round() as usize).min(128);
    let out_h = ((PANEL_H * SCALE).round() as usize).min(256);
    let work_w = out_w + 2 * pad;
    let work_h = out_h + 2 * pad;

    // Khớp CSS `.art::before`: `inset: -70px; background: var(--cover) 0 12% / 150% auto`.
    let box_w = PANEL_W + 140.0;
    let box_h = HOME_H + 140.0;
    let bg_w = box_w * 1.5;
    let bg_h = bg_w * (b.h as f32 / b.w as f32);
    let bg_y = (box_h - bg_h) * 0.12;

    let mut buf = vec![[0.0_f32; 3]; work_w * work_h];
    for wy in 0..work_h {
        let py = (wy as f32 + 0.5) / SCALE;
        let v = ((py - bg_y) / bg_h).rem_euclid(1.0);
        let fy = v * (b.h as f32 - 1.0);
        for wx in 0..work_w {
            let px = (wx as f32 + 0.5) / SCALE;
            let u = (px / bg_w).rem_euclid(1.0);
            let fx = u * (b.w as f32 - 1.0);
            buf[wy * work_w + wx] = sample_bilinear_rgb(b, fx, fy);
        }
    }

    let mut tmp = vec![[0.0_f32; 3]; work_w * work_h];
    for r in [15usize, 15, 14] {
        box_blur_rgb(&mut buf, &mut tmp, work_w, work_h, r);
    }

    let mut px = vec![0u8; out_w * out_h * 4];
    for y in 0..out_h {
        for x in 0..out_w {
            let [r, g, b_ch] = buf[(y + pad) * work_w + (x + pad)];
            // Ma trận CSS `saturate(1.5) brightness(0.44)`.
            let s = 1.5_f32;
            let sr =
                (0.213 + 0.787 * s) * r + (0.715 - 0.715 * s) * g + (0.072 - 0.072 * s) * b_ch;
            let sg =
                (0.213 - 0.213 * s) * r + (0.715 + 0.285 * s) * g + (0.072 - 0.072 * s) * b_ch;
            let sb =
                (0.213 - 0.213 * s) * r + (0.715 - 0.715 * s) * g + (0.072 + 0.928 * s) * b_ch;

            let br = (sr * 0.44).clamp(0.0, 255.0);
            let bg = (sg * 0.44).clamp(0.0, 255.0);
            let bb = (sb * 0.44).clamp(0.0, 255.0);

            let di = (y * out_w + x) * 4;
            px[di] = bb.round() as u8;
            px[di + 1] = bg.round() as u8;
            px[di + 2] = br.round() as u8;
            px[di + 3] = 255;
        }
    }

    Pic(Arc::new(Bitmap {
        w: out_w as u32,
        h: out_h as u32,
        px,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::layout;
    use crate::sample::{Diff, compare_with, repo_root, sample_pic};
    use crate::node::*;
    use pilune_core::app::Pill;
    use pilune_core::color::{BLACK, OK, WARN, WHITE};
    use pilune_core::sample;

    #[test]
    fn every_icon_can_be_found_and_drawn() {
        let ink = Ink::new().unwrap();
        for (name, ..) in icons::MONO { assert!(ink.mono_geometry(name).is_some(), "{name} is out of order or has a bad path"); }
        assert!(icons::COLOR.is_sorted_by_key(|e| e.0), "the color icons are looked up by name");
    }

    #[test]
    fn a_shrunk_picture_is_copied_to_whole_pixels() {
        let ink = Ink::new().unwrap();
        let px = (0..48 * 48).flat_map(|i| if (i % 48 / 3 + i / 48 / 3) % 2 == 0 { [255; 4] } else { [0, 0, 0, 255] }).collect();
        let pic = Pic(std::sync::Arc::new(Bitmap { w: 48, h: 48, px }));
        let node: Node<()> = row([crate::node::pic(&pic, 22.0, 22.0)]).pad(3.0, 3.0, 3.0, 3.0);
        for scale in [1.0_f32, 1.25] {
            let out = paint(&ink, &node, &layout(&ink, &node, 28.0, 28.0), scale);
            let side = (22.0 * scale).round() as u32;
            let small = downscale_area_region(&pic.0, 0.0, 0.0, 48.0, 48.0, side, side);
            let at = (3.0 * scale).round() as u32;
            for y in 0..side {
                let row = |b: &Bitmap, x: u32, y: u32| ((y * b.w + x) * 4) as usize;
                let (from, to) = (row(&out, at, at + y), row(&small, 0, y));
                let len = side as usize * 4;
                assert!(out.px[from..from + len].iter().zip(&small.px[to..to + len]).all(|(a, b)| a.abs_diff(*b) <= 1), "{scale} row {y}");
            }
        }
    }

    #[test]
    fn a_colored_icon_is_never_redrawn_with_an_edge() {
        let ink = Ink::new().unwrap();
        let px = (0..48 * 48).flat_map(|_| [40, 200, 90, 255]).collect();
        let pic = Pic(std::sync::Arc::new(Bitmap { w: 48, h: 48, px }));
        let draw = |outline| {
            let mut kid: Node<()> = crate::node::pic(&pic, 22.0, 22.0);
            kid.outline = outline;
            let node = row([kid]).pad(4.0, 4.0, 4.0, 4.0);
            paint(&ink, &node, &layout(&ink, &node, 30.0, 30.0), 1.0).px.clone()
        };
        assert_eq!(draw(true), draw(false));
    }

    #[test]
    fn an_invisible_digit_has_no_outline() {
        let ink = Ink::new().unwrap();
        let ghost = |alpha| {
            let mut node: Node<()> = text("0", 14.0, 600).color(WHITE.alpha(alpha));
            node.outline = true;
            paint(&ink, &node, &layout(&ink, &node, 40.0, 40.0), 1.0).px.iter().any(|&v| v != 0)
        };
        assert!(ghost(1.0));
        assert!(!ghost(0.0));
    }

    fn pill_music_node(ink: &Ink) -> Node<()> {
        let app = sample::app(&|name| sample_pic(ink, name));
        let theme = &app.themes[0];
        let Pill::Media(media) = &app.pill else {
            unreachable!();
        };
        let cover = media.cover.as_ref().unwrap();
        let bars: Vec<Node<()>> = (0..4)
            .map(|_| {
                Node::new(Kind::Space)
                    .size(2.5, 14.0)
                    .bg(theme.accent_light)
                    .radius(2.0)
            })
            .collect();
        let eq = row(bars).gap(2.5).h(Len::Px(14.0));
        row([
            pic(cover, 23.0, 23.0).radius(6.5),
            text(&media.title, 14.5, 600).grow(),
            eq,
        ])
        .size(288.0, 34.0)
        .pad(6.0, 0.0, 14.0, 0.0)
        .gap(9.0)
        .fill(Fill::Down(vec![(0.0, theme.top), (210.0, BLACK)]))
        .radius(17.0)
    }

    fn non_transparent_pixels(b: &Bitmap) -> usize {
        b.px.as_chunks::<4>().0.iter().filter(|p| p[3] > 0).count()
    }

    #[test]
    fn pill_music_matches_mockup() {
        let ink = Ink::new().unwrap();
        let node = pill_music_node(&ink);
        let laid = layout(&ink, &node, 440.0, 100.0);
        let bmp = paint(&ink, &node, &laid, 1.0);
        assert_eq!((bmp.w, bmp.h), (288, 34));
        let diff = compare_with("pill-music", &bmp, Diff { mean: 4.0, edge: 1.0 })
            .expect("pill-music phải khớp mockup trong ngưỡng sai số");
        assert!(diff.mean <= 4.0 && diff.edge <= 1.0);
    }

    #[test]
    fn paint_scales_round_up_dimensions() {
        let ink = Ink::new().unwrap();
        let node = Node::<()>::new(Kind::Space)
            .size(287.0, 33.0)
            .bg(BLACK)
            .radius(16.0);
        let laid = layout(&ink, &node, 400.0, 100.0);
        for scale in [1.25_f32, 1.5, 2.0] {
            let bmp = paint(&ink, &node, &laid, scale);
            assert_eq!(bmp.w, (287.0 * scale).ceil() as u32, "scale={scale}");
            assert_eq!(bmp.h, (33.0 * scale).ceil() as u32, "scale={scale}");
            assert_eq!(bmp.px.len(), (bmp.w * bmp.h * 4) as usize);
        }
    }

    #[test]
    fn paint_color_icons_and_all_shapes_draw_content() {
        let ink = Ink::new().unwrap();
        let scene: Node<()> = col([
            row([
                icon("k-cpu", 20.0),
                icon("i-claude", 20.0),
                icon("f-bot", 20.0),
                icon("m-openai", 20.0),
            ])
            .gap(8.0)
            .color(WHITE),
            shape(
                Shape::Ring {
                    radius: 30.0,
                    width: 6.0,
                    value: 0.62,
                    color: WARN,
                    track: WHITE.alpha(0.18),
                },
                Len::Px(76.0),
                Len::Px(76.0),
            ),
            shape(
                Shape::Bar {
                    value: 0.45,
                    color: OK,
                    track: WHITE.alpha(0.16),
                },
                Len::Px(120.0),
                Len::Px(6.0),
            ),
            shape(
                Shape::Line {
                    points: vec![0.1, 0.4, 0.25, 0.8, 0.5, 0.9],
                    width: 2.0,
                    color: WARN,
                    area: Some(WARN.alpha(0.2)),
                },
                Len::Px(160.0),
                Len::Px(48.0),
            ),
            shape(
                Shape::Edge {
                    width: 2.4,
                    value: 0.75,
                    color: WARN,
                },
                Len::Px(160.0),
                Len::Px(34.0),
            ),
        ])
        .gap(8.0)
        .pad(8.0, 8.0, 8.0, 8.0)
        .bg(BLACK);

        let laid = layout(&ink, &scene, 300.0, 400.0);
        let bmp = paint(&ink, &scene, &laid, 1.0);
        for (idx, kid) in laid.kids.iter().enumerate() {
            let x0 = kid.rect.x.floor().max(0.0) as u32;
            let y0 = kid.rect.y.floor().max(0.0) as u32;
            let x1 = (kid.rect.x + kid.rect.w).ceil().min(bmp.w as f32) as u32;
            let y1 = (kid.rect.y + kid.rect.h).ceil().min(bmp.h as f32) as u32;
            let mut lit = 0usize;
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = ((y * bmp.w + x) * 4) as usize;
                    if bmp.px[i] > 10 || bmp.px[i + 1] > 10 || bmp.px[i + 2] > 10 {
                        lit += 1;
                    }
                }
            }
            assert!(
                lit > 20,
                "phần tử thứ {idx} không vẽ được nội dung (lit={lit})"
            );
        }

        // Shape::Edge với radius nhỏ hơn h/2 (như Notch cao 50 px, bo góc 13 px) không tràn ra ngoài khung.
        let edge_scene: Node<()> = row([shape(
            Shape::Edge { width: 2.4, value: 0.8, color: WARN },
            Len::Px(200.0),
            Len::Px(50.0),
        )
        .radius(13.0)])
        .pad(8.0, 8.0, 8.0, 8.0)
        .bg(BLACK);
        let el = layout(&ink, &edge_scene, 240.0, 80.0);
        let eb = paint(&ink, &edge_scene, &el, 1.0);
        let is_lit = |x: u32, y: u32| {
            let i = ((y * eb.w + x) * 4) as usize;
            eb.px[i] > 20 || eb.px[i + 1] > 20 || eb.px[i + 2] > 20
        };
        assert!(!is_lit(4, 33) && !is_lit(212, 33), "Shape::Edge không được tràn ra ngoài khung");
        assert!((7..12).any(|x| is_lit(x, 33)), "Shape::Edge phải vẽ cạnh dọc bên trái");
        assert!((204..209).any(|x| is_lit(x, 33)), "Shape::Edge phải vẽ cạnh dọc bên phải");
    }

    #[test]
    fn all_mono_icons_parse_cleanly() {
        let ink = Ink::new().unwrap();
        for &(name, _, _, _) in icons::MONO {
            assert!(
                ink.mono_geometry(name).is_some(),
                "icon một màu '{name}' không phân tích được sang Direct2D"
            );
        }
    }

    #[test]
    fn mono_icon_geometry_is_built_once() {
        let ink = Ink::new().unwrap();
        let (_, g1) = ink.mono_geometry("f-bot").unwrap();
        let (_, g2) = ink.mono_geometry("f-bot").unwrap();
        assert_eq!(ink.mono_cache.borrow().len(), 1);
        assert_eq!(g1.as_raw(), g2.as_raw(), "icon một màu phải dùng lại cùng một ID2D1PathGeometry");
    }

    #[test]
    fn paint_layer_skips_keyed_descendants() {
        let ink = Ink::new().unwrap();
        let tree = row([
            Node::<()>::new(Kind::Space).size(20.0, 20.0).bg(OK),
            Node::<()>::new(Kind::Space)
                .size(20.0, 20.0)
                .bg(WARN)
                .key(Key::of("child"), Motion::Slide),
        ])
        .gap(10.0);
        let laid = layout(&ink, &tree, 200.0, 50.0);
        let full = paint(&ink, &tree, &laid, 1.0);
        let layer = paint_layer(&ink, &tree, &laid, 1.0);

        let left_i = ((10 * full.w + 10) * 4) as usize;
        assert!(full.px[left_i + 3] > 200);
        assert!(layer.px[left_i + 3] > 200);

        let right_i = ((10 * full.w + 40) * 4) as usize;
        assert!(full.px[right_i + 3] > 200);
        assert_eq!(layer.px[right_i + 3], 0);
        assert!(non_transparent_pixels(&full) > non_transparent_pixels(&layer));
    }

    #[test]
    fn load_and_backdrop_respect_size_limits() {
        let ink = Ink::new().unwrap();
        let cover = sample_pic(&ink, "cover");
        assert!(cover.0.w > 0 && cover.0.h > 0);
        let root = repo_root().unwrap();
        let scaled = load(
            &root.join("docs/mockup/assets/cover.png"),
            (64, 64),
        )
        .unwrap();
        assert_eq!((scaled.0.w, scaled.0.h), (64, 64));

        let art = backdrop(&cover);
        assert!(art.0.w <= 128 && art.0.h <= 256);
        // Phủ kín, không có điểm trong suốt.
        assert!(art.0.px.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    }

    #[test]
    fn truncated_200_char_text_renders_ellipsis_pixels() {
        let ink = Ink::new().unwrap();
        let long = "a".repeat(200);
        let short = "a".repeat(55);
        let n_long: Node<()> = text(long, 14.5, 600).max_w(440.0).color(WHITE);
        let n_short: Node<()> = text(short, 14.5, 600).w(Len::Px(440.0)).color(WHITE);
        let l_long = layout(&ink, &n_long, 800.0, 100.0);
        let l_short = layout(&ink, &n_short, 800.0, 100.0);
        assert_eq!(l_long.rect.w, 440.0);
        let b_long = paint(&ink, &n_long, &l_long, 1.0);
        let b_short = paint(&ink, &n_short, &l_short, 1.0);
        // Vùng 24 px cuối của ảnh cắt phải có điểm ảnh chữ (dấu ba chấm) khác với chuỗi ngắn.
        let tail_lit = (0..b_long.h)
            .flat_map(|y| (416..440).map(move |x| (x, y)))
            .filter(|&(x, y)| b_long.px[((y * b_long.w + x) * 4 + 3) as usize] > 40)
            .count();
        assert!(tail_lit > 10, "phải có điểm ảnh dấu ba chấm ở cuối dòng (tail_lit={tail_lit})");
        assert_ne!(b_long.px, b_short.px);
    }
}
