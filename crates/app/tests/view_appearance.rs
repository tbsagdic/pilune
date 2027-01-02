//! Kiểm tra Việc 4 (Đợt 6): cỡ giao diện, độ đậm chữ, chuyển động và các ảnh kiểm tra.
//!
//! Đặt `PILUNE_OUT=<thư mục>` để lưu các ảnh PNG ra đĩa khi cần soi bằng mắt.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use pilune::frames;
use pilune::view::{self, Cluster, Cx};
use pilune_core::app::Open;
use pilune_core::color::{BLACK, Color, Theme};
use pilune_core::config::{AutoDark, FontWeight, UiSize};
use pilune_core::data::{Bitmap, GlassBlock, MonitorInfo, Rect};
use pilune_core::msg::{Action, Card, ControlPage, Menu, Page, Place, Sys};
use pilune_core::sample;
use pilune_core::settings::{Settings, Tab};
use pilune_ui::hit;
use pilune_ui::node::{Fill, Key, Kind, Len, Node};
use pilune_ui::{Frame, Ink, Laid, RectF, Ui, Win, layout, paint, sample_pic, save_png};

struct WeightReset;
impl Drop for WeightReset {
    fn drop(&mut self) {
        pilune_ui::text::set_weight_shift(0);
    }
}

fn save_if_ra(name: &str, bmp: &Bitmap) {
    if let Ok(dir) = std::env::var("PILUNE_OUT") {
        let out = std::path::Path::new(&dir);
        std::fs::create_dir_all(out).unwrap();
        save_png(bmp, &out.join(format!("{name}.png"))).unwrap();
    }
}

fn compose_frames(ink: &Ink, frames: &[Frame<Action>], w: f32, h: f32, scale: f32, bg: Color) -> Bitmap {
    let pw = (w * scale).ceil().max(1.0) as u32;
    let ph = (h * scale).ceil().max(1.0) as u32;
    let mut px = vec![0u8; (pw * ph * 4) as usize];
    for chunk in px.as_chunks_mut::<4>().0 {
        chunk[0] = bg.b;
        chunk[1] = bg.g;
        chunk[2] = bg.r;
        chunk[3] = 255;
    }
    for f in frames {
        let mut node = f.content.clone();
        if node.fill.is_none() && !frames::is_clear(&f.fill) {
            node.fill = Some(f.fill.clone());
        }
        if node.radius == 0.0 {
            node.radius = f.radius[0].max(f.radius[2]);
        }
        let laid = layout(ink, &node, f.rect.w, f.rect.h);
        let sub = paint(ink, &node, &laid, scale);
        let ox = (f.rect.x * scale).round() as i32;
        let oy = (f.rect.y * scale).round() as i32;
        for sy in 0..sub.h {
            let dy = oy + sy as i32;
            if dy < 0 || dy >= ph as i32 {
                continue;
            }
            for sx in 0..sub.w {
                let dx = ox + sx as i32;
                if dx < 0 || dx >= pw as i32 {
                    continue;
                }
                let si = ((sy * sub.w + sx) * 4) as usize;
                let di = ((dy as u32 * pw + dx as u32) * 4) as usize;
                let sa = sub.px[si + 3] as u32;
                let inv = 255 - sa;
                for c in 0..3 {
                    let v = sub.px[si + c] as u32 + (px[di + c] as u32 * inv + 127) / 255;
                    px[di + c] = v.min(255) as u8;
                }
                px[di + 3] = 255;
            }
        }
    }
    Bitmap { w: pw, h: ph, px }
}

fn walk<A>(n: &Node<A>, l: &Laid, f: &mut impl FnMut(&Node<A>, &Laid)) {
    f(n, l);
    if let Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) = &n.kind {
        k.iter().zip(&l.kids).for_each(|(c, l)| walk(c, l, f));
    }
}

#[test]
fn layout_at_all_four_sizes_and_three_dpis_does_not_overflow_and_hits_match() {
    let ink = Ink::new().unwrap();
    let sizes = [UiSize::Small, UiSize::Medium, UiSize::Large, UiSize::ExtraLarge];
    let dpis = [1.0_f32, 1.25, 1.5];

    // Vùng làm việc chừa cho thanh phải tăng dần theo cỡ.
    let mut prev_res = 0.0_f32;
    for sz in sizes {
        let mut cfg = pilune_core::config::Config::default();
        cfg.appearance.size = sz;
        let res = cfg.reserved(cfg.bar.position)[0].1 * sz.factor();
        assert!(res > prev_res, "chỗ chừa phải tăng theo cỡ: {sz:?} => {res}");
        prev_res = res;
    }

    for &dpi in &dpis {
        for sz in sizes {
            let eff_scale = dpi * sz.factor();
            let mut app = sample::app(&|n| sample_pic(&ink, n));
            app.config.appearance.size = sz;
            app.monitors = vec![MonitorInfo {
                rect: Rect { x: 0, y: 0, w: 1920, h: 1080 },
                scale: eff_scale,
                hz: 60,
            }];
            let cx = Cx::new(&app, 0, &ink);
            let screen_w = cx.screen_w();
            let screen_h = cx.screen_h();

            // 1. Thanh và pill không tràn màn hình, không chồng lấn, vùng bấm khớp hình.
            let (bar_frames, clusters) = frames::bar(&cx, screen_w);
            let pill_frames = frames::pill(&cx, screen_w);
            let pill_rect = pill_frames[0].rect;
            assert!(
                pill_rect.x >= 0.0 && pill_rect.x + pill_rect.w <= screen_w + 0.5,
                "pill tràn ngang ở dpi={dpi}, sz={sz:?}: {pill_rect:?} trong {screen_w}"
            );
            for (c, r) in &clusters {
                assert!(
                    r.x >= -0.5 && r.x + r.w <= screen_w + 0.5 && r.y >= -0.5 && r.y + r.h <= screen_h + 0.5,
                    "cụm {c:?} tràn ở dpi={dpi}, sz={sz:?}: {r:?} trong {screen_w}x{screen_h}"
                );
                assert!(
                    r.x + r.w <= pill_rect.x + 0.5 || r.x >= pill_rect.x + pill_rect.w - 0.5,
                    "cụm {c:?} đè pill ở dpi={dpi}, sz={sz:?}: {r:?} vs {pill_rect:?}"
                );
            }
            for f in &bar_frames {
                let laid = layout(&ink, &f.content, f.rect.w, f.rect.h);
                let tree = hit::build(&f.content, &laid, (f.rect.x, f.rect.y), &HashMap::new());
                for t in &tree.targets {
                    if t.is_clickable() {
                        let px = t.rect.x + t.rect.w * 0.5;
                        let py = t.rect.y + t.rect.h * 0.5;
                        let got = hit::at(&tree, px, py);
                        assert!(
                            got.is_some(),
                            "vùng bấm không khớp hình ở dpi={dpi}, sz={sz:?}, khung {:?}, nút {:?}",
                            f.id,
                            t.label
                        );
                    }
                }
            }

            // 2. Bảng chính không tràn màn hình.
            app.open = Some(Open { monitor: 0, place: Place::Panel(Page::Home), held: true });
            let cx_p = Cx::new(&app, 0, &ink);
            let panel_frames = frames::pill(&cx_p, screen_w);
            let pr = panel_frames[0].rect;
            assert!(
                pr.x >= -0.5 && pr.x + pr.w <= screen_w + 0.5 && pr.y >= -0.5 && pr.y + pr.h <= screen_h + 0.5,
                "bảng chính tràn ở dpi={dpi}, sz={sz:?}: {pr:?} trong {screen_w}x{screen_h}"
            );
            app.open = None;
            let cx = Cx::new(&app, 0, &ink);

            // 3. Control Center không tràn màn hình.
            let status_anchor = clusters
                .iter()
                .find(|(c, _)| *c == Cluster::Status)
                .map_or(RectF { x: screen_w - 140.0, y: 10.0, w: 126.0, h: 34.0 }, |(_, r)| *r);
            let cc = frames::pop(&cx, &Place::Card(Card::Control(ControlPage::Main)), screen_w, status_anchor)
                .expect("Control Center phải có khung");
            assert!(
                cc.rect.x >= -0.5
                    && cc.rect.x + cc.rect.w <= screen_w + 0.5
                    && cc.rect.y >= -0.5
                    && cc.rect.y + cc.rect.h <= screen_h + 0.5,
                "Control Center tràn ở dpi={dpi}, sz={sz:?}: {:?} trong {screen_w}x{screen_h}",
                cc.rect
            );

            // 4. Cửa sổ Cài đặt (trang Giao diện) không tràn màn hình, mọi nút bấm khớp vùng bấm.
            for tab in [Tab::Look, Tab::Text] {
                let set = Settings { tab, advanced: true, ..Settings::default() };
                let sf = frames::settings(&cx, &set);
                assert!(
                    sf.rect.w <= screen_w + 0.5 && sf.rect.h <= screen_h + 0.5,
                    "Cài đặt tràn ở dpi={dpi}, sz={sz:?}, {tab:?}: {:?} trong {screen_w}x{screen_h}",
                    sf.rect
                );
                let laid = layout(&ink, &sf.content, sf.rect.w, sf.rect.h);
                walk(&sf.content, &laid, &mut |n, l| {
                    if let Kind::Text(s, _) = &n.kind {
                        assert!(!s.contains('—'), "không dùng gạch ngang dài: {s}");
                    }
                    assert!(
                        l.rect.x + l.rect.w <= laid.rect.w + 0.5,
                        "Cài đặt tràn ngang ở dpi={dpi}, sz={sz:?}, {tab:?}: {:?} {:?}",
                        n.label,
                        l.rect
                    );
                });
                if tab == Tab::Text {
                    // Màn hình thấp thì ô xem thử nằm dưới mép cửa sổ, phải cuộn tới mới bấm được.
                    let mut down = 0.0f32;
                    walk(&sf.content, &laid, &mut |n, l| {
                        if n.label.as_deref() == Some("Xem thử chuyển động") {
                            down = (l.rect.y + l.rect.h + 20.0 - laid.rect.h).max(0.0);
                        }
                    });
                    let scrolls = HashMap::from([(Key::at("settings-page", "Text"), down)]);
                    let tree = hit::build(&sf.content, &laid, (0.0, 0.0), &scrolls);
                    let mut found_preview = false;
                    for t in &tree.targets {
                        if t.label.as_deref() == Some("Xem thử chuyển động") {
                            found_preview = true;
                            let cx_pt = t.rect.x + t.rect.w * 0.5;
                            let cy_pt = t.rect.y + t.rect.h * 0.5;
                            let got = hit::at(&tree, cx_pt, cy_pt).expect("ô xem thử phải bấm được");
                            assert_eq!(got.label.as_deref(), Some("Xem thử chuyển động"));
                        }
                    }
                    assert!(found_preview, "trang Cỡ chữ và chuyển động phải có ô xem thử chuyển động");
                }
            }
        }
    }
}

#[test]
fn render_size_weight_and_look_tab_snapshots() {
    let ink = Ink::new().unwrap();
    let _reset = WeightReset;

    // 1. Thanh + bảng ở cỡ Nhỏ và Rất lớn.
    for (tag, sz) in [("size-small", UiSize::Small), ("size-huge", UiSize::ExtraLarge)] {
        let mut app = sample::app(&|n| sample_pic(&ink, n));
        app.config.appearance.size = sz;
        app.open = Some(Open { monitor: 0, place: Place::Panel(Page::Home), held: true });
        let scale = sz.factor();
        app.monitors = vec![MonitorInfo {
            rect: Rect { x: 0, y: 0, w: 1920, h: 1080 },
            scale,
            hz: 60,
        }];
        let cx = Cx::new(&app, 0, &ink);
        let w = cx.screen_w();
        let (mut all, _) = frames::bar(&cx, w);
        all.extend(frames::pill(&cx, w));
        let bmp = compose_frames(&ink, &all, w, 620.0, scale, Color::rgb(0x1b2333));
        save_if_ra(tag, &bmp);
        assert!(bmp.px.iter().any(|&b| b != 0));
    }

    // 2. Chữ Mảnh và chữ Đậm trên cùng thanh + bảng, ảnh phải khác rõ ràng.
    let render_weight = |fw: FontWeight| -> Bitmap {
        pilune_ui::text::set_weight_shift(fw.delta());
        let mut app = sample::app(&|n| sample_pic(&ink, n));
        app.config.appearance.font_weight = fw;
        app.open = Some(Open { monitor: 0, place: Place::Panel(Page::Home), held: true });
        let cx = Cx::new(&app, 0, &ink);
        let w = cx.screen_w();
        let (mut all, _) = frames::bar(&cx, w);
        all.extend(frames::pill(&cx, w));
        compose_frames(&ink, &all, w, 580.0, 1.0, Color::rgb(0x1b2333))
    };
    let thin = render_weight(FontWeight::Light);
    let bold = render_weight(FontWeight::Bold);
    pilune_ui::text::set_weight_shift(0);
    save_if_ra("text-thin", &thin);
    save_if_ra("text-bold", &bold);
    let diff_px = thin
        .px
        .as_chunks::<4>()
        .0
        .iter()
        .zip(bold.px.as_chunks::<4>().0.iter())
        .filter(|(a, b)| a != b)
        .count();
    assert!(diff_px > 500, "ảnh chữ Mảnh và Đậm phải khác rõ ràng, chỉ khác {diff_px} điểm ảnh");

    for mode in [AutoDark::Sun, AutoDark::Hours] {
        let mut app = sample::app(&|n| sample_pic(&ink, n));
        app.config.appearance.auto_dark = mode;
        let page = frames::settings(&Cx::new(&app, 0, &ink), &Settings { tab: Tab::Look, ..Settings::default() });
        save_if_ra(&format!("auto-dark-{mode:?}"), &compose_frames(&ink, &[page], 1100.0, 800.0, 1.0, Color::rgb(0x1b2333)));
    }

    // 3. Trang Giao diện (nghỉ và đang nở viên thuốc xem thử).
    let app = sample::app(&|n| sample_pic(&ink, n));
    let cx = Cx::new(&app, 0, &ink);
    let look_rest = Settings { tab: Tab::Text, advanced: true, ..Settings::default() };
    let f_rest = frames::settings(&cx, &look_rest);
    // Trang dài hơn cửa sổ, nên vẽ riêng cả trang như đã kéo hết xuống.
    let whole = |f: &Frame<Action>| {
        let mut page = None;
        walk(&f.content, &layout(&ink, &f.content, f.rect.w, f.rect.h), &mut |n, _| {
            if n.key.is_some_and(|k| ["Text", "Glass"].iter().any(|&page| k == Key::at("settings-page", page))) {
                page = Some(n.clone().h(Len::Fit));
            }
        });
        let page = page.expect("trang Giao diện");
        let h = layout(&ink, &page, 660.0, f32::INFINITY).rect.h.ceil();
        let page = frames::loupe(RectF { x: 0.0, y: 0.0, w: 660.0, h }, page.h(Len::Px(h)));
        compose_frames(&ink, &[page], 660.0, h, 1.0, BLACK)
    };
    let bmp_rest = whole(&f_rest);
    save_if_ra("page-appearance", &bmp_rest);

    // Bật kính mờ mà Windows đang chặn: trang nói rõ vì sao, có nút mở đúng trang của Windows.
    let mut blocked = sample::app(&|n| sample_pic(&ink, n));
    let mut help = |glass_on: bool, why: Option<GlassBlock>| {
        (blocked.config.appearance.glass, blocked.glass_block) = (glass_on, why);
        let f = frames::settings(&Cx::new(&blocked, 0, &ink), &Settings { tab: Tab::Glass, ..Default::default() });
        let mut opens = None;
        walk(&f.content, &layout(&ink, &f.content, f.rect.w, f.rect.h), &mut |n, _| {
            if n.label.as_deref() == Some("Mở cài đặt Windows") {
                opens = n.on.first().map(|(_, a)| a.clone());
            }
        });
        (opens, whole(&f))
    };
    assert_eq!(help(true, None).0, None);
    let (opens, page) = help(true, Some(GlassBlock::Unsupported));
    assert_eq!(opens, None);
    save_if_ra("glass-unsupported", &page);
    assert_eq!(help(false, Some(GlassBlock::Transparency)).0, None);
    assert_eq!(help(true, Some(GlassBlock::Saver)).0, Some(Action::Sys(Sys::SettingsPower)));
    let (opens, page) = help(true, Some(GlassBlock::Transparency));
    assert_eq!(opens, Some(Action::Sys(Sys::SettingsColors)));
    save_if_ra("page-appearance-glass", &page);

    let look_pulse = Settings { tab: Tab::Text, advanced: true, motion_pulse_until: Some(500), ..Settings::default() };
    let f_pulse = frames::settings(&cx, &look_pulse);
    let bmp_pulse = whole(&f_pulse);
    save_if_ra("page-appearance-solid", &bmp_pulse);
    assert_ne!(bmp_rest.px, bmp_pulse.px, "viên thuốc xem thử phải nở ra khác trạng thái nghỉ");
    let _ = Fill::Color(BLACK);
}

fn srgb_to_linear(v: f32) -> f32 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

fn contrast_white_over_glass_on_white(tint: Color) -> f32 {
    // Tổng hợp lớp phủ tối `tint` (alpha `a`) lên nền trắng tinh (1, 1, 1).
    let a = tint.a.clamp(0.0, 1.0);
    let blend = |ch: u8| (f32::from(ch) / 255.0) * a + (1.0 - a);
    let r = srgb_to_linear(blend(tint.r));
    let g = srgb_to_linear(blend(tint.g));
    let b = srgb_to_linear(blend(tint.b));
    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    (1.0 + 0.05) / (lum + 0.05)
}

#[test]
fn glass_contrast_meets_wcag_aa_across_all_hues_and_frames() {
    let ink = Ink::new().unwrap();
    let mut app = sample::app(&|n| sample_pic(&ink, n));
    app.config.appearance.glass = true;
    app.glass_block = None;

    // Kiểm tra mọi màu chủ đạo quanh vòng màu 360 độ: độ đục trong [0,55; 0,75] và tương phản >= 4,5 trên nền trắng.
    for step in 0..36 {
        let hue = step * 10;
        let (r, g, b) = match hue / 60 {
            0 => (255u8, ((hue % 60) * 255 / 60) as u8, 40u8),
            1 => (((60 - hue % 60) * 255 / 60) as u8, 255, 40),
            2 => (40, 255, ((hue % 60) * 255 / 60) as u8),
            3 => (40, ((60 - hue % 60) * 255 / 60) as u8, 255),
            4 => (((hue % 60) * 255 / 60) as u8, 40, 255),
            _ => (255, 40, ((60 - hue % 60) * 255 / 60) as u8),
        };
        let mut px = Vec::with_capacity(16 * 16 * 4);
        for _ in 0..(16 * 16) {
            px.extend_from_slice(&[b, g, r, 255]);
        }
        let theme: Theme = pilune_core::color::theme(&Bitmap { w: 16, h: 16, px }, None);
        app.themes = vec![theme];
        let cx = Cx::new(&app, 0, &ink);
        for sample_fill in [
            Fill::Color(BLACK),
            Fill::Down(vec![(0.0, cx.theme().top), (210.0, BLACK)]),
            Fill::Fade(vec![(0.0, cx.theme().top), (1.0, cx.theme().deep)]),
        ] {
            let Fill::Glass(inner) = frames::glass_fill(&cx, sample_fill) else {
                panic!("phải bọc thành Fill::Glass khi kính bật");
            };
            let check_color = |c: Color| {
                assert!((0.55..=0.75).contains(&c.a), "alpha kính phải ở 0,55..=0,75, thực tế {}", c.a);
                let cr = contrast_white_over_glass_on_white(c);
                assert!(cr >= 4.5, "hue={hue}: tương phản chữ trắng trên nền trắng chỉ đạt {cr:.2} (< 4,5)");
            };
            match *inner {
                Fill::Color(c) => check_color(c),
                Fill::Down(stops) | Fill::Fade(stops) => stops.into_iter().for_each(|(_, c)| check_color(c)),
                _ => panic!("lớp phủ kính phải là màu hoặc chuyển màu"),
            }
        }
    }

    // Mọi khung (đảo trên thanh, pill, bảng, thẻ, menu, Start) đều mang Fill::Glass khi bật và về đặc khi không hỗ trợ.
    let cx = Cx::new(&app, 0, &ink);
    let w = cx.screen_w();
    let (bar_f, clusters) = frames::bar(&cx, w);
    assert!(bar_f.iter().any(|f| matches!(f.fill, Fill::Glass(_))), "đảo trên thanh phải có nền kính");
    assert!(matches!(frames::pill(&cx, w)[0].fill, Fill::Glass(_)), "pill phải có nền kính");
    let anchor = clusters[0].1;
    assert!(
        matches!(frames::pop(&cx, &Place::Card(Card::Control(ControlPage::Main)), w, anchor).unwrap().fill, Fill::Glass(_)),
        "thẻ Control Center phải có nền kính"
    );
    assert!(
        matches!(frames::pop(&cx, &Place::Menu(Menu::Pill), w, anchor).unwrap().fill, Fill::Glass(_)),
        "menu phải có nền kính"
    );

    app.open = Some(Open { monitor: 0, place: Place::Panel(Page::Home), held: true });
    assert!(matches!(frames::pill(&Cx::new(&app, 0, &ink), w)[0].fill, Fill::Glass(_)), "bảng chính phải có nền kính");
    app.open = Some(Open { monitor: 0, place: Place::Start, held: true });
    assert!(matches!(frames::pill(&Cx::new(&app, 0, &ink), w)[0].fill, Fill::Glass(_)), "Start phải có nền kính");

    // Windows shows black behind glass: every frame takes the piece of the wallpaper that is behind it.
    app.saved.backdrop_black = true;
    app.themes[0].thumb = Some(sample_pic(&ink, "cole-small"));
    let broken = Cx::new(&app, 0, &ink);
    let start = frames::pill(&broken, w).remove(0);
    let Fill::Lens(lens, tint) = &start.fill else { panic!("Start: {:?}", start.fill) };
    assert_eq!(lens.bounds, [-start.rect.x, -start.rect.y, broken.screen_w(), broken.screen_h()]);
    let Fill::Glass(same) = frames::glass_fill(&broken, Fill::Down(vec![(0., BLACK), (1., BLACK)])) else { panic!() };
    assert_eq!(std::mem::discriminant(tint.as_ref()), std::mem::discriminant(same.as_ref()), "the tint stays");
    app.open = None;
    let broken = Cx::new(&app, 0, &ink);
    let all = frames::bar(&broken, w).0.into_iter().chain(frames::pill(&broken, w))
        .chain(frames::pop(&broken, &Place::Menu(Menu::Pill), w, anchor));
    assert_eq!(all.filter(|f| matches!(f.fill, Fill::Glass(_))).count(), 0);
    app.saved.backdrop_black = false;

    // Khi môi trường Windows không hỗ trợ thì tự về nền đặc.
    app.glass_block = Some(GlassBlock::Transparency);
    app.open = None;
    let cx_off = Cx::new(&app, 0, &ink);
    let (bar_off, _) = frames::bar(&cx_off, w);
    assert!(bar_off.iter().all(|f| !matches!(f.fill, Fill::Glass(_))), "không hỗ trợ thì về nền đặc");
    assert!(!matches!(frames::pill(&cx_off, w)[0].fill, Fill::Glass(_)));
}

#[test]
#[ignore = "hiện cửa sổ thử của chính mình trong vài giây để chụp ảnh kính mờ và đo RAM/CPU/GPU"]
fn live_glass_capture_and_benchmark() {
    use std::mem::size_of;
    use windows::Win32::Foundation::{FILETIME, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, FillRect, GetDC, GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
        RegisterClassExW, SW_SHOWNOACTIVATE, ShowWindow, TranslateMessage, WNDCLASSEXW, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    };
    use windows::core::w;

    fn pump_for(ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        let mut msg = MSG::default();
        while Instant::now() < end {
            // SAFETY: Bơm hàng đợi tin của chính luồng thử nghiệm để Composition dựng khung.
            unsafe {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(Duration::from_millis(16));
        }
    }

    fn process_private_mb() -> f64 {
        let mut pmc = PROCESS_MEMORY_COUNTERS_EX::default();
        // SAFETY: Đọc bộ nhớ riêng của chính tiến trình thử nghiệm.
        let ok = unsafe {
            GetProcessMemoryInfo(
                GetCurrentProcess(),
                (&raw mut pmc).cast(),
                size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            )
        };
        if ok.is_ok() { pmc.PrivateUsage as f64 / (1024.0 * 1024.0) } else { 0.0 }
    }

    fn process_cpu_100ns() -> u64 {
        let (mut c, mut e, mut k, mut u) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        // SAFETY: Đọc thời gian CPU của chính tiến trình thử nghiệm.
        if unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) }.is_ok() {
            let kt = (u64::from(k.dwHighDateTime) << 32) | u64::from(k.dwLowDateTime);
            let ut = (u64::from(u.dwHighDateTime) << 32) | u64::from(u.dwLowDateTime);
            kt + ut
        } else {
            0
        }
    }

    fn capture_rect(x: i32, y: i32, w: i32, h: i32) -> Bitmap {
        // SAFETY: Chỉ chụp đúng vùng chữ nhật của cửa sổ thử do chính hàm này tạo ra.
        unsafe {
            let screen = GetDC(None);
            let mem = CreateCompatibleDC(Some(screen));
            let bmp = CreateCompatibleBitmap(screen, w, h);
            let old = SelectObject(mem, bmp.into());
            let _ = BitBlt(mem, 0, 0, w, h, Some(screen), x, y, SRCCOPY);
            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut px = vec![0u8; (w * h * 4) as usize];
            GetDIBits(mem, bmp, 0, h as u32, Some(px.as_mut_ptr().cast()), &mut bmi, DIB_RGB_COLORS);
            for p in px.as_chunks_mut::<4>().0 {
                p[3] = 255;
            }
            SelectObject(mem, old);
            let _ = DeleteObject(bmp.into());
            let _ = DeleteDC(mem);
            let _ = ReleaseDC(None, screen);
            Bitmap { w: w as u32, h: h as u32, px }
        }
    }

    unsafe extern "system" fn bg_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        // SAFETY: Cửa sổ nền mẫu thuần GDI của chính bài thử.
        unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
    }

    fn make_backdrop_window(x: i32, y: i32, w: i32, h: i32, light: bool) -> HWND {
        // SAFETY: Tạo cửa sổ nền mẫu không cướp tiêu điểm (`WS_EX_NOACTIVATE`) tại `(x, y)` để thử kính mờ.
        unsafe {
            let hinst = GetModuleHandleW(None).unwrap().into();
            let cls = w!("PiluneGlassBgTest");
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(bg_proc),
                hInstance: hinst,
                lpszClassName: cls,
                ..Default::default()
            };
            RegisterClassExW(&wc);
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                cls,
                w!(""),
                WS_POPUP,
                x,
                y,
                w,
                h,
                None,
                None,
                Some(hinst),
                None,
            )
            .unwrap();
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let dc = GetDC(Some(hwnd));
            // Vẽ các dải màu sắc nét phía sau để kiểm chứng Gaussian Blur thật.
            let base = CreateSolidBrush(windows::Win32::Foundation::COLORREF(if light { 0x00F8_F8FA } else { 0x0024_1814 }));
            let full = windows::Win32::Foundation::RECT { left: 0, top: 0, right: w, bottom: h };
            let _ = FillRect(dc, &full, base);
            let _ = DeleteObject(base.into());
            let stripes: [u32; 4] = if light {
                [0x00FF_D0A0, 0x00C0_E8FF, 0x00D8_FFC8, 0x00FF_D4F0]
            } else {
                [0x0090_4020, 0x0020_7090, 0x0040_8848, 0x0088_3878]
            };
            for i in 0..14 {
                let br = CreateSolidBrush(windows::Win32::Foundation::COLORREF(stripes[i % stripes.len()]));
                let rx = (i as i32) * 38;
                let r = windows::Win32::Foundation::RECT { left: rx, top: 0, right: rx + 18, bottom: h };
                let _ = FillRect(dc, &r, br);
                let _ = DeleteObject(br.into());
            }
            let _ = ReleaseDC(Some(hwnd), dc);
            hwnd
        }
    }

    let ui = Ui::new().unwrap();
    let ink = ui.ink();
    let mut app = sample::app(&|n| sample_pic(ink, n));
    println!("DO_KINH glass_block={:?}", pilune_ui::win::glass_block());
    // Bắt buộc bật đường dẫn kính mờ trong cửa sổ thử của chính bài kiểm tra để chụp và đo thật.
    app.glass_block = None;
    app.monitors = vec![MonitorInfo { rect: Rect { x: 0, y: 0, w: 520, h: 640 }, scale: 1.0, hz: 60 }];

    let win = Win::<Action>::new(&ui, false, |_| {}).unwrap();
    win.origin(60, 60, 1.0);

    // 1. Chụp kính bật trên nền sáng và nền tối (cửa sổ thử của chính mình).
    app.config.appearance.glass = true;
    app.open = Some(Open { monitor: 0, place: Place::Panel(Page::Home), held: true });
    let mut panel_frames = frames::pill(&Cx::new(&app, 0, ink), 520.0);
    panel_frames[0].rect.x = 40.0;
    panel_frames[0].rect.y = 20.0;
    let mut idle_frames = {
        app.open = None;
        let mut pf = frames::pill(&Cx::new(&app, 0, ink), 520.0);
        pf[0].rect.x = 140.0;
        pf[0].rect.y = 20.0;
        pf
    };
    let _ = &mut idle_frames;

    for (tag, light) in [("glass-background-light", true), ("glass-background-dark", false)] {
        let bg = make_backdrop_window(60, 60, 520, 640, light);
        win.set(panel_frames.clone());
        win.visible(true);
        // Đưa cửa sổ kính lên ngay trên cửa sổ nền thử.
        // SAFETY: Cả hai cửa sổ đều thuộc chính tiến trình thử này.
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowPos(
                win.hwnd(),
                Some(windows::Win32::UI::WindowsAndMessaging::HWND_TOPMOST),
                0,
                0,
                0,
                0,
                windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE
                    | windows::Win32::UI::WindowsAndMessaging::SWP_NOSIZE
                    | windows::Win32::UI::WindowsAndMessaging::SWP_NOACTIVATE,
            );
        }
        pump_for(450);
        let shot = capture_rect(60, 60, 520, 640);
        save_if_ra(tag, &shot);
        win.visible(false);
        // SAFETY: Hủy cửa sổ nền thử ngay sau khi chụp xong.
        unsafe {
            let _ = DestroyWindow(bg);
        }
    }

    // 2. Đo bộ nhớ riêng, % CPU và % GPU lúc đứng yên và lúc mở bảng, có và không có kính.
    fn gpu_percent_for_pid(pid: u32) -> f64 {
        use windows::Win32::System::Performance::{
            PDH_FMT, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
            PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW, PdhOpenQueryW,
        };
        let mut query = PDH_HQUERY::default();
        // SAFETY: Khởi tạo truy vấn PDH đọc bộ đếm GPU Engine của chính tiến trình thử.
        if unsafe { PdhOpenQueryW(windows::core::PCWSTR::null(), 0, &mut query) } != 0 {
            return 0.0;
        }
        let mut counter = PDH_HCOUNTER::default();
        // SAFETY: `query` hợp lệ; chuỗi bộ đếm là chuỗi tĩnh kết thúc NUL.
        let added = unsafe { PdhAddEnglishCounterW(query, w!(r"\GPU Engine(*)\Utilization Percentage"), 0, &mut counter) };
        if added != 0 {
            // SAFETY: Đóng truy vấn PDH vừa mở.
            unsafe { let _ = PdhCloseQuery(query); }
            return 0.0;
        }
        // SAFETY: Lấy mẫu lần đầu cho truy vấn PDH hợp lệ.
        let _ = unsafe { PdhCollectQueryData(query) };
        std::thread::sleep(Duration::from_millis(250));
        // SAFETY: Lấy mẫu lần hai cho truy vấn PDH hợp lệ.
        let _ = unsafe { PdhCollectQueryData(query) };
        let (mut bytes, mut count) = (0u32, 0u32);
        let fmt = PDH_FMT(PDH_FMT_DOUBLE.0 | 0x8000);
        // SAFETY: Hỏi kích thước bộ đệm rồi đọc mảng giá trị bộ đếm PDH.
        let total = unsafe {
            if PdhGetFormattedCounterArrayW(counter, fmt, &mut bytes, &mut count, None) != PDH_MORE_DATA {
                0.0
            } else {
                let n = (bytes as usize).div_ceil(size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>());
                let mut buf = vec![PDH_FMT_COUNTERVALUE_ITEM_W::default(); n];
                let mut sum = 0.0;
                if PdhGetFormattedCounterArrayW(counter, fmt, &mut bytes, &mut count, Some(buf.as_mut_ptr())) == 0 {
                    let needle = format!("pid_{pid}_");
                    for item in buf.iter().take(count as usize) {
                        if item.FmtValue.CStatus <= 1 && !item.szName.is_null() {
                            let name = item.szName.to_string().unwrap_or_default();
                            if name.contains(&needle) {
                                sum += item.FmtValue.Anonymous.doubleValue.max(0.0);
                            }
                        }
                    }
                }
                sum
            }
        };
        // SAFETY: Đóng truy vấn PDH.
        unsafe { let _ = PdhCloseQuery(query); }
        total
    }

    let pid = std::process::id();
    let cores = std::thread::available_parallelism().map_or(1, usize::from) as f64;
    let mut measure = |label: &str, glass_on: bool, open_panel: bool| {
        app.config.appearance.glass = glass_on;
        app.open = open_panel.then_some(Open { monitor: 0, place: Place::Panel(Page::Home), held: true });
        if !glass_on {
            ui.release_glass();
        }
        let mut fs = frames::pill(&Cx::new(&app, 0, ink), 520.0);
        fs[0].rect.x = 40.0;
        fs[0].rect.y = 20.0;
        win.set(fs);
        win.visible(true);
        pump_for(350);
        let cpu0 = process_cpu_100ns();
        let t0 = Instant::now();
        pump_for(1000);
        let dt_100ns = t0.elapsed().as_secs_f64() * 10_000_000.0;
        let cpu_pct = ((process_cpu_100ns().saturating_sub(cpu0)) as f64 / (dt_100ns * cores)) * 100.0;
        let gpu_pct = gpu_percent_for_pid(pid);
        let ram_mb = process_private_mb();
        println!("DO_KINH {label}: private_mb={ram_mb:.2}, cpu_pct={cpu_pct:.3}, gpu_pct={gpu_pct:.2}");
    };

    measure("no_glass_still", false, false);
    measure("no_glass_panel_open", false, true);
    measure("glass_still", true, false);
    measure("glass_panel_open", true, true);
    win.visible(false);
}

#[test]
fn status_cluster_works_in_corner_left_and_right_with_clamped_popups_and_menu() {
    use pilune_core::settings::{STATUS_ID, code};

    let ink = Ink::new().unwrap();
    let collect_labels = |n: &Node<Action>| -> Vec<String> {
        let laid = layout(&ink, n, 1200.0, 1200.0);
        let mut out = Vec::new();
        walk(n, &laid, &mut |node, _| {
            if let Kind::Text(s, _) = &node.kind {
                out.push(s.clone());
            }
        });
        out
    };

    let cases: [(&str, Vec<&str>, Vec<&str>, bool); 3] = [
        ("corner-right", vec!["wallpaper", "machine", "quota"], vec!["apps", "github"], false),
        ("left", vec!["status", "machine", "quota"], vec!["apps", "github"], true),
        ("right", vec!["wallpaper", "machine", "quota"], vec!["status", "apps"], true),
    ];

    for (tag, left_img, right_img, expect_back_to_corner) in cases {
        let mut app = sample::app(&|n| sample_pic(&ink, n));
        app.config.bar.left = left_img.into_iter().map(String::from).collect();
        app.config.bar.right = right_img.into_iter().map(String::from).collect();
        let cx = Cx::new(&app, 0, &ink);
        let w = cx.screen_w();
        let (_, clusters) = frames::bar(&cx, w);
        let pill = frames::pill(&cx, w)[0].rect;

        let (_, sr) = clusters
            .iter()
            .find(|(c, _)| *c == Cluster::Status)
            .unwrap_or_else(|| panic!("{tag}: thiếu cụm trạng thái"));
        match tag {
            "corner-right" => assert!(sr.x + sr.w >= w - 20.0, "{tag}: phải nằm góc phải: {sr:?}"),
            "left" => assert!(sr.x + sr.w <= pill.x, "{tag}: phải nằm bên trái pill: {sr:?} vs {pill:?}"),
            "right" => assert!(sr.x >= pill.x + pill.w && sr.x + sr.w < w - 50.0, "{tag}: phải nằm sát bên phải pill: {sr:?}"),
            _ => unreachable!(),
        }

        // Control Center và bảng khay mở ngay dưới cụm trạng thái, không tràn hai mép.
        for card in [Card::Control(ControlPage::Main), Card::Tray] {
            let pop = frames::pop(&cx, &Place::Card(card), w, *sr).expect("phải có khung thẻ");
            assert!(
                pop.rect.x >= 13.5 && pop.rect.x + pop.rect.w <= w - 13.5,
                "{tag}: thẻ tràn mép màn hình: {:?} trong {w}",
                pop.rect
            );
            let anchor_mid = sr.x + sr.w * 0.5;
            let pop_mid = pop.rect.x + pop.rect.w * 0.5;
            assert!(
                (pop_mid - anchor_mid).abs() <= pop.rect.w * 0.6,
                "{tag}: thẻ mở xa cụm trạng thái: pop={:?}, anchor={sr:?}",
                pop.rect
            );
        }

        // Menu chuột phải: có "Mép phải" chỉ khi ở chỗ khác, không bao giờ có "Bỏ khỏi thanh".
        let menu_texts = collect_labels(&view::menu(&cx, &Menu::Cluster(STATUS_ID)));
        assert_eq!(menu_texts.iter().any(|s| s == "Mép phải"), expect_back_to_corner, "{tag}: {menu_texts:?}");
        assert!(!menu_texts.iter().any(|s| s == "Bỏ khỏi thanh"), "{tag}: không được cho bỏ cụm trạng thái");

        // Mô hình thanh trong Cài đặt phải cho kéo cụm trạng thái ở mọi vị trí.
        let sf = frames::settings(&cx, &Settings { tab: Tab::Widgets, arrange: true, ..Settings::default() });
        let laid = layout(&ink, &sf.content, sf.rect.w, sf.rect.h);
        let mut status_draggable = false;
        walk(&sf.content, &laid, &mut |n, _| {
            if let Some(sort) = &n.sort
                && sort.id == code(STATUS_ID)
                && sort.make.is_some()
            {
                status_draggable = true;
            }
        });
        assert!(status_draggable, "{tag}: mô hình thanh phải kéo được cụm trạng thái");
    }
}

#[test]
fn week_start_sunday_applies_to_month_strip_and_seven_day_chart() {
    use pilune_core::config::WeekStart;
    use pilune_core::widget::intern;

    let ink = Ink::new().unwrap();
    let collect_texts = |n: &Node<Action>| -> Vec<String> {
        let laid = layout(&ink, n, 1200.0, 2000.0);
        let mut out = Vec::new();
        walk(n, &laid, &mut |node, _| {
            if let Kind::Text(s, _) = &node.kind {
                out.push(s.clone());
            }
        });
        out
    };

    let mut app = sample::coding(&|n| sample_pic(&ink, n));
    // Đưa thêm 3 giờ vào Chủ nhật ngay trước thứ Hai tuần này để phân biệt rõ tổng "tuần này".
    let today_dn = pilune_core::widget::time::day_number(app.clock.year, app.clock.month, app.clock.day);
    let sun_dn = today_dn - i64::from(app.clock.weekday % 7) - 1;
    app.saved.code.retain(|d| d.day != sun_dn);
    app.saved.code.push(pilune_core::data::CodeDay {
        day: sun_dn,
        apps: vec![("Visual Studio Code".into(), 3 * 3_600)],
    });

    app.config.calendar.week_start = WeekStart::Monday;
    let cx_mon = Cx::new(&app, 0, &ink);
    let home_mon = collect_texts(&view::panel(&cx_mon, Page::Home));
    let i_t2 = home_mon.iter().position(|s| s == "T2").unwrap();
    let i_cn = home_mon.iter().position(|s| s == "CN").unwrap();
    assert!(i_t2 < i_cn, "dải tuần Thứ Hai phải xếp T2 trước CN");
    let cal_mon = collect_texts(&view::card(&cx_mon, &Card::Widget(intern("calendar"))));
    assert!(cal_mon.iter().position(|s| s == "T2").unwrap() < cal_mon.iter().position(|s| s == "CN").unwrap());
    let code_mon = collect_texts(&view::panel(&cx_mon, Page::Code));
    let week_mon = code_mon.iter().find(|s| s.starts_with("tuần này ")).cloned().unwrap();

    app.config.calendar.week_start = WeekStart::Sunday;
    let cx_sun = Cx::new(&app, 0, &ink);
    let home_sun = collect_texts(&view::panel(&cx_sun, Page::Home));
    assert!(
        home_sun.iter().position(|s| s == "CN").unwrap() < home_sun.iter().position(|s| s == "T2").unwrap(),
        "dải tuần Chủ nhật phải xếp CN trước T2"
    );
    let cal_sun = collect_texts(&view::card(&cx_sun, &Card::Widget(intern("calendar"))));
    assert!(
        cal_sun.iter().position(|s| s == "CN").unwrap() < cal_sun.iter().position(|s| s == "T2").unwrap(),
        "lịch tháng Chủ nhật phải xếp CN trước T2"
    );
    let code_sun = collect_texts(&view::panel(&cx_sun, Page::Code));
    let week_sun = code_sun.iter().find(|s| s.starts_with("tuần này ")).cloned().unwrap();
    assert_ne!(week_mon, week_sun, "tổng tuần này của biểu đồ 7 ngày phải tính thêm Chủ nhật: {week_mon} vs {week_sun}");
}

#[test]
fn settings_find_searches_accentless_telex_jumps_and_renders_snapshot() {
    let ink = Ink::new().unwrap();
    let app = sample::app(&|n| sample_pic(&ink, n));
    let cx = Cx::new(&app, 0, &ink);

    // 1. Tìm không dấu "am luong" ra dòng trên trang Start và phím.
    let hits_vol = view::settings::search_index_hits(&cx, "am luong");
    assert!(
        hits_vol.contains(&(Tab::Keys, "Phím âm lượng hiện trên pill".into())),
        "tìm 'am luong' phải ra 'Phím âm lượng hiện trên pill': {hits_vol:?}"
    );

    // 2. Tìm có dấu "kính" ra "Kính mờ" ở trang Giao diện; luật Telex của search.rs ("stảt", "tảskbar") vẫn khớp.
    let hits_glass = view::settings::search_index_hits(&cx, "kính");
    assert_eq!(
        hits_glass.first(),
        Some(&(Tab::Glass, "Chất liệu nền".into())),
        "tìm 'kính' phải đưa 'Kính mờ' lên đầu: {hits_glass:?}"
    );
    let hits_telex = view::settings::search_index_hits(&cx, "tảskbar");
    assert!(
        hits_telex.contains(&(Tab::Startup, "Thanh tác vụ gốc của Windows".into())),
        "luật Telex 'tảskbar' phải tìm ra 'Taskbar của Windows': {hits_telex:?}"
    );
    let hits_start = view::settings::search_index_hits(&cx, "stảt");
    assert!(
        hits_start.iter().any(|(t, _)| *t == Tab::Start),
        "luật Telex 'stảt' phải tìm ra các dòng trang Start: {hits_start:?}"
    );

    // 3. Tìm "pill" ra dòng trên trang Pill và Start.
    let hits_pill = view::settings::search_index_hits(&cx, "pill");
    assert!(hits_pill.contains(&(Tab::Pill, "Dáng Pill / Notch".into())), "{hits_pill:?}");
    assert!(hits_pill.contains(&(Tab::Keys, "Phím âm lượng hiện trên pill".into())), "{hits_pill:?}");
    assert!(hits_pill.iter().any(|(t, _)| *t == Tab::Pill), "{hits_pill:?}");

    // 4. Dựng giao diện trang tìm kiếm: không tràn, không dùng gạch ngang dài, có nút nhảy đúng trang + dòng.
    let s_find = Settings { tab: Tab::Bar, find: "pill".into(), ..Settings::default() };
    let sf = frames::settings(&cx, &s_find);
    let laid = layout(&ink, &sf.content, sf.rect.w, sf.rect.h);
    walk(&sf.content, &laid, &mut |n, l| {
        if let Kind::Text(s, _) = &n.kind {
            assert!(!s.contains('—'), "không dùng gạch ngang dài: {s}");
        }
        assert!(l.rect.x + l.rect.w <= laid.rect.w + 0.5, "trang tìm tràn ngang: {:?} {:?}", n.label, l.rect);
    });
    let tree = hit::build(&sf.content, &laid, (0.0, 0.0), &HashMap::new());
    let has_jump = tree.targets.iter().any(|t| {
        t.on.iter().any(|(_, a)| {
            matches!(
                a,
                Action::Settings(pilune_core::settings::Do::Jump { tab: Tab::Pill, row }) if row == "Dáng Pill / Notch"
            )
        })
    });
    assert!(has_jump, "bấm kết quả tìm phải phát Do::Jump tới đúng trang và dòng");

    let bmp_find = compose_frames(&ink, &[sf], view::settings::SIZE.0, view::settings::SIZE.1, 1.0, BLACK);
    save_if_ra("page-search", &bmp_find);

    // 5. Khi dòng được làm sáng sau khi nhảy, hình vẽ trang đích khác rõ với khi không làm sáng.
    let s_plain = Settings { tab: Tab::Keys, ..Settings::default() };
    let s_hi = Settings {
        tab: Tab::Keys,
        highlight: Some("Tắt phím Win khi chơi game".into()),
        highlight_until: Some(1_200),
        ..Settings::default()
    };
    let bmp_plain = compose_frames(&ink, &[frames::settings(&cx, &s_plain)], view::settings::SIZE.0, view::settings::SIZE.1, 1.0, BLACK);
    let bmp_hi = compose_frames(&ink, &[frames::settings(&cx, &s_hi)], view::settings::SIZE.0, view::settings::SIZE.1, 1.0, BLACK);
    assert_ne!(bmp_plain.px, bmp_hi.px, "dòng vừa nhảy tới phải sáng lên");
}

#[test]
fn backup_tab_has_export_import_controls_and_note() {
    let ink = Ink::new().unwrap();
    let app = sample::app(&|n| sample_pic(&ink, n));
    let cx = Cx::new(&app, 0, &ink);

    // Hai mục Xuất/Nhập cấu hình tìm thấy được ngay từ ô tìm Cài đặt.
    assert!(view::settings::search_index_hits(&cx, "xuat cau hinh").contains(&(Tab::Backup, "Xuất cấu hình".into())));
    assert!(view::settings::search_index_hits(&cx, "nhap cau hinh").contains(&(Tab::Backup, "Nhập cấu hình".into())));

    let s = Settings {
        tab: Tab::Backup,
        io_note: Some((
            "Đã xuất cấu hình. Đã bỏ: địa chỉ thư ([thu].hop). Khoá bí mật trong Credential Manager không được xuất.".into(),
            false,
        )),
        ..Settings::default()
    };
    let sf = frames::settings(&cx, &s);
    let laid = layout(&ink, &sf.content, sf.rect.w, sf.rect.h);
    walk(&sf.content, &laid, &mut |n, l| {
        if let Kind::Text(t, _) = &n.kind {
            assert!(!t.contains('—'), "không dùng gạch ngang dài: {t}");
        }
        assert!(l.rect.x + l.rect.w <= laid.rect.w + 0.5, "trang Giới thiệu tràn ngang: {:?} {:?}", n.label, l.rect);
    });
    let tree = hit::build(&sf.content, &laid, (0.0, 0.0), &HashMap::new());
    let has_export = tree.targets.iter().any(|t| {
        t.on.iter().any(|(_, a)| matches!(a, Action::Settings(pilune_core::settings::Do::ExportConfig)))
    });
    let has_import = tree.targets.iter().any(|t| {
        t.on.iter().any(|(_, a)| matches!(a, Action::Settings(pilune_core::settings::Do::ImportConfig)))
    });
    assert!(has_export && has_import, "trang Giới thiệu phải có cả hai nút Xuất và Nhập cấu hình");

    let bmp = compose_frames(&ink, &[sf], view::settings::SIZE.0, view::settings::SIZE.1, 1.0, BLACK);
    save_if_ra("page-about", &bmp);
}

#[test]
#[ignore = "đo % CPU của sóng nhạc chạy 100 ms bằng hoạt ảnh Composition so với tắt hiệu ứng"]
fn live_wave_cpu_benchmark() {
    use std::mem::size_of;
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    use windows::Win32::UI::WindowsAndMessaging::{MSG, PM_REMOVE, PeekMessageW, DispatchMessageW, TranslateMessage};

    fn cpu_100ns() -> u64 {
        let (mut c, mut e, mut k, mut u) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        // SAFETY: Đọc thời gian CPU của chính tiến trình thử nghiệm.
        if unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) }.is_ok() {
            ((u64::from(k.dwHighDateTime) << 32) | u64::from(k.dwLowDateTime))
                + ((u64::from(u.dwHighDateTime) << 32) | u64::from(u.dwLowDateTime))
        } else {
            0
        }
    }

    let _ = size_of::<FILETIME>();
    let ui = Ui::new().unwrap();
    let ink = ui.ink();
    let app = sample::app(&|n| sample_pic(ink, n));
    let win = Win::<Action>::new(&ui, false, |_| {}).unwrap();
    win.origin(60, 60, 1.0);
    win.visible(true);

    let cores = std::thread::available_parallelism().map_or(1, usize::from) as f64;
    let steps: [[f32; 4]; 6] = [
        [0.2, 0.9, 0.5, 0.8],
        [0.8, 0.3, 1.0, 0.4],
        [0.4, 0.7, 0.3, 0.9],
        [0.9, 0.5, 0.8, 0.2],
        [0.3, 1.0, 0.6, 0.7],
        [0.7, 0.4, 0.9, 0.5],
    ];

    for (label, reduced) in [("no_animation_snap", true), ("animation_composition_100ms", false)] {
        ui.reduced_motion(reduced);
        let cpu0 = cpu_100ns();
        let t0 = Instant::now();
        for tick in 0..25 {
            let cx = Cx { wave: steps[tick % steps.len()], ..Cx::new(&app, 0, ink) };
            win.set(frames::pill(&cx, 1920.0));
            let until = Instant::now() + Duration::from_millis(100);
            let mut msg = MSG::default();
            while Instant::now() < until {
                // SAFETY: Bơm hàng đợi tin của chính luồng thử nghiệm.
                unsafe {
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        let dt_100ns = t0.elapsed().as_secs_f64() * 10_000_000.0;
        let cpu_pct = ((cpu_100ns().saturating_sub(cpu0)) as f64 / (dt_100ns * cores)) * 100.0;
        println!("DO_SONG {label}: cpu_pct={cpu_pct:.3}");
    }
    win.visible(false);
}

/// Thanh ở dưới, pill ở trên: pill đứng một mình cho lời bài hát, thanh gom lại thành một hàng giữa màn hình như Dock.
#[test]
fn the_pill_can_sit_on_the_other_edge_from_the_bar() {
    use pilune_core::config::{Edge, PillEdge, Shape};
    use pilune_core::data::Media;
    use pilune_core::lyrics::{parse_lrc, track_key};
    use pilune_core::msg::{Event, Msg};

    let ink = Ink::new().unwrap();
    let mut app = sample::coding(&|n| sample_pic(&ink, n));
    app.monitors = vec![MonitorInfo { rect: Rect { x: 0, y: 0, w: 1920, h: 1080 }, scale: 1.0, hz: 60 }];
    app.config.bar.position = Edge::Bottom;
    let media = Media {
        title: "Đêm Mưa Thành Phố".into(),
        artist: "Minh Quân".into(),
        album: String::new(),
        cover: Some(sample_pic(&ink, "k-image")),
        backdrop: None,
        playing: true,
        position: 10_500,
        at: app.now,
        length: 210_000,
        rate_milli: 1000,
        can_prev: true,
        can_next: true,
        can_seek: true,
        video: false,
    };
    let key = track_key(&media).unwrap();
    let now = app.now;
    let lrc = parse_lrc("[00:10.00] Và vì đã trót yêu thương, trái tim chẳng tiếc đôi lời, dù ngoài kia thành phố đã lên đèn từ lâu\n[00:60.00]");
    app.on(now, Msg::Event(Event::Media(Some(media))));
    app.on(now, Msg::Event(Event::Lyrics(key, Some(lrc))));
    let (w, h) = (1920.0, 1080.0);

    for (shape, tag, thick) in [(Shape::Floating, "floating", 48.0), (Shape::Notch, "notch", 34.0)] {
        app.config.pill.shape = shape;
        app.open = None;
        // Cùng mép với thanh: như trước, pill nằm giữa thanh ở dưới.
        app.config.pill.edge = PillEdge::Bar;
        assert_eq!(app.config.reserved(app.bar_edge(0)), [(Edge::Bottom, thick)]);
        let cx = Cx::new(&app, 0, &ink);
        assert!(frames::pill(&cx, w)[0].rect.y > h * 0.9);

        app.config.pill.edge = PillEdge::Top;
        assert_eq!(app.config.reserved(app.bar_edge(0)), [(Edge::Bottom, thick)], "tự ẩn thì không chiếm chỗ của app");
        app.config.pill.reserve_space = true;
        assert_eq!(app.config.reserved(app.bar_edge(0)), [(Edge::Bottom, thick), (Edge::Top, thick)]);
        app.config.pill.reserve_space = false;

        // Đã thu vào: còn một vạch mảnh sát mép trên, chạm vào thì gọi pill ra.
        app.tucked = true;
        let handle = frames::pill(&Cx::new(&app, 0, &ink), w);
        app.tucked = false;
        assert_eq!(handle.len(), 1);
        assert!(handle[0].rect.y == 0.0 && handle[0].rect.h <= 4.0 && handle[0].rect.w < 130.0, "{:?}", handle[0].rect);
        assert_eq!(handle[0].enter, Some(Action::PillEnter));

        let base = Cx::new(&app, 0, &ink);
        let cx = Cx { lyric_room: view::lyric_room(&base, w), ..base };
        let (bar, places) = frames::bar(&cx, w);
        let pill = frames::pill(&cx, w);
        assert!(pill[0].rect.y < 20.0, "pill phải ở trên: {:?}", pill[0].rect);
        assert!(pill[0].rect.w > 440.0, "câu dài phải có chỗ rộng: {:?}", pill[0].rect);
        assert!(places.iter().all(|p| p.1.y > h * 0.9), "thanh phải ở dưới");
        // Các cụm liền nhau, không chồng nhau, và nằm giữa màn hình.
        let row: Vec<RectF> =
            places.iter().filter(|p| !matches!(p.0, Cluster::Walls | Cluster::Status)).map(|p| p.1).collect();
        assert!(row.len() >= 5, "{places:?}");
        for two in row.windows(2) {
            let gap = two[1].x - two[0].x - two[0].w;
            assert!((0.0..=12.0).contains(&gap), "hai cụm cách nhau {gap}");
        }
        let (left, right) = (row[0].x, row[row.len() - 1].x + row[row.len() - 1].w);
        assert!(((left + right) * 0.5 - w * 0.5).abs() < 1.0, "hàng phải nằm giữa: {left}..{right}");

        let mut all = bar.clone();
        all.extend(pill);
        save_if_ra(&format!("tach-{tag}"), &compose_frames(&ink, &all, w, h, 1.0, Color::rgb(0x33465c)));

        // Trỏ vào hàng app: icon phóng to mà các cụm vẫn không đè lên nhau.
        app.on(app.now, Msg::Do(0, Action::Dock(Some(left as i32 + 400))));
        let cx = Cx { lyric_room: 700.0, ..Cx::new(&app, 0, &ink) };
        let (_, zoomed) = frames::bar(&cx, w);
        for two in zoomed.windows(2) {
            assert!(two[1].1.x - two[0].1.x - two[0].1.w >= -0.5, "phóng to thì đè nhau: {two:?}");
        }

        app.dock = None;

        // Bảng mở ra từ pill ở trên và không chạm thanh ở dưới; thẻ của cụm vẫn nằm sát thanh.
        app.open = Some(Open { monitor: 0, place: Place::Panel(Page::Home), held: true });
        let cx = Cx::new(&app, 0, &ink);
        let panel = frames::pill(&cx, w)[0].rect;
        assert!(panel.y < 20.0 && panel.y + panel.h <= h - thick, "{panel:?}");
        let (bar, places) = frames::bar(&cx, w);
        assert!(places.iter().any(|p| (p.1.x - left).abs() < 1.0), "mở bảng ở trên thì thanh ở dưới đứng yên");
        let mut all = bar;
        all.extend(frames::pill(&cx, w));
        save_if_ra(&format!("tach-{tag}-panel"), &compose_frames(&ink, &all, w, h, 1.0, Color::rgb(0x33465c)));
        let at = places.iter().find(|p| p.0 == Cluster::Machine).unwrap().1;
        let card = |anchor| frames::pop(&cx, &Place::Card(Card::Quota), w, anchor).unwrap().rect;
        assert!(card(at).y > h * 0.4, "thẻ của cụm ở dưới");
        assert!(card(RectF { x: 900.0, y: 10.0, w: 120.0, h: 34.0 }).y < 100.0, "thẻ mở từ pill ở trên");

        // Start trượt lên từ thanh, chỗ có nút Windows.
        app.open = Some(Open { monitor: 0, place: Place::Start, held: true });
        let start = frames::pill(&Cx::new(&app, 0, &ink), w);
        assert_eq!(start.len(), 1);
        let r = start[0].rect;
        assert!(r.y > 0.0 && r.y + r.h <= h - thick + 6.0, "{r:?}");
        assert!(start[0].from.is_some_and(|f| f.y >= h));
    }

    // Màn hình hẹp: cụm không đủ chỗ thì ẩn, hàng app và cụm trạng thái ở lại, không gì tràn ra ngoài.
    app.open = None;
    for w in [1280.0, 960.0, 760.0] {
        app.monitors[0].rect.w = w as i32;
        let (_, places) = frames::bar(&Cx::new(&app, 0, &ink), w);
        assert!(places.iter().any(|p| p.0 == Cluster::Apps) && places.iter().any(|p| p.0 == Cluster::Status), "{w}: {places:?}");
        for two in places.windows(2) {
            assert!(two[1].1.x >= two[0].1.x + two[0].1.w - 0.5, "{w}: chồng nhau {two:?}");
        }
        assert!(places.iter().all(|p| p.1.x >= -0.5 && p.1.x + p.1.w <= w + 0.5), "{w}: tràn {places:?}");
    }

    // Trang Pill vẽ đúng chỗ của pill và cho chọn mép.
    app.monitors[0].rect.w = 1920;
    let cx = Cx::new(&app, 0, &ink);
    let look = frames::settings(&cx, &Settings { tab: Tab::Pill, ..Settings::default() });
    save_if_ra("split-settings", &compose_frames(&ink, &[look], 900.0, 640.0, 1.0, BLACK));

    // Bật tự ẩn thanh: trang Pill có thêm phần của pill, tắt hết thì không có gì để chỉnh.
    let says = |app: &pilune_core::app::App, name: &str| {
        let look = frames::settings(&Cx::new(app, 0, &ink), &Settings { tab: Tab::Pill, ..Settings::default() });
        let mut found = false;
        walk(&look.content, &layout(&ink, &look.content, 900.0, 640.0), &mut |n, _| found |= n.label.as_deref() == Some(name));
        found
    };
    app.config.pill.edge = PillEdge::Bar;
    assert!(view::settings::search_index_hits(&Cx::new(&app, 0, &ink), "Tự ẩn thanh")
        .contains(&(Tab::Bar, "Tự ẩn thanh".into())));
    assert!(!says(&app, "Hiện pill khi phát nội dung: Luôn"));
    app.config.bar.auto_hide = pilune_core::config::AutoHide::Always;
    assert!(says(&app, "Hiện pill khi phát nội dung: Luôn"));
    let cx = Cx::new(&app, 0, &ink);
    let look = frames::settings(&cx, &Settings { tab: Tab::Pill, ..Settings::default() });
    save_if_ra("auto-hide-settings", &compose_frames(&ink, &[look], 900.0, 640.0, 1.0, BLACK));
    let mut all = frames::bar(&cx, 1920.0).0;
    all.extend(frames::pill(&cx, 1920.0));
    save_if_ra("auto-hide-music", &compose_frames(&ink, &all, 1920.0, 1080.0, 1.0, Color::rgb(0x33465c)));
}

#[test]
fn app_tint_snapshots() {
    use pilune_core::msg::{Event, Msg};
    let ink = Ink::new().unwrap();
    for preset in &pilune_core::look::PRESETS[..3] {
        for name in ["vscode", "spotify", "discord", "edge", "ytm"] {
            let mut app = sample::app(&|n| sample_pic(&ink, n));
            app.config.appearance.theme = preset.id.into();
            app.config.color.follow_app = true;
            let icon = sample_pic(&ink, &format!("i-app-{name}"));
            assert!(icon.0.w > 1);
            let now = app.now;
            app.on(now, Msg::Event(Event::FrontIcons(vec![Some(icon)])));
            app.on(now + 150, Msg::Event(Event::Wake));
            let cx = Cx::new(&app, 0, &ink);
            let w = cx.screen_w();
            let mut all = frames::bar(&cx, w).0;
            all.extend(frames::pill(&cx, w));
            let bmp = compose_frames(&ink, &all, w, 80., 1., Color::rgb(0x1b2333));
            save_if_ra(&format!("bar-{}-{name}", preset.id), &bmp);
        }
    }
}


#[test]
fn side_bar_pictures_and_bounds() {
    use pilune_core::config::Edge;
    let ink = Ink::new().unwrap();
    let mut app = sample::app(&|n| sample_pic(&ink, n));
    let old = pilune_core::lang::english();
    for (w, h) in [(1920, 1080), (2560, 1440)] {
        app.monitors[0] = MonitorInfo { rect: Rect { x: 0, y: 0, w, h }, scale: 1., hz: 60 };
        for width in [40, 52, 64] {
            app.config.bar.width = width;
            for (light, bg) in [("light", Color::rgb(0xe8edf4)), ("dark", Color::rgb(0x162035))] {
                for (language, english) in [("vi", false), ("en", true)] {
                    if std::env::var_os("PILUNE_OUT").is_some() { pilune_core::lang::set_english(english); }
                    for edge in [Edge::Left, Edge::Right] {
                        app.config.bar.position = edge;
                        app.config.pill.shape = if light == "light" { pilune_core::config::Shape::Floating } else { pilune_core::config::Shape::Notch };
                        let cx = Cx::new(&app, 0, &ink);
                        let (mut frames, places) = frames::bar(&cx, w as f32);
                        assert!(places.iter().any(|p| p.0 == Cluster::Apps));
                        assert!(places.iter().any(|p| p.0 == Cluster::Status));
                        assert!(places.windows(2).all(|p| p[0].1.y + p[0].1.h <= p[1].1.y));
                        for (_, r) in places {
                            assert!(r.x >= 0. && r.y >= 0. && r.x + r.w <= w as f32 && r.y + r.h <= h as f32);
                            assert_eq!(r.w, f32::from(width));
                        }
                        frames.extend(frames::pill(&cx, w as f32));
                        if std::env::var_os("PILUNE_OUT").is_some() {
                            save_if_ra(&format!("side-{edge:?}-{width}-{h}-{light}-{language}"),
                                &compose_frames(&ink, &frames, w as f32, h as f32, 1., bg));
                        }
                    }
                }
            }
        }
    }
    if std::env::var_os("PILUNE_OUT").is_some() { pilune_core::lang::set_english(old); }
}

#[test]
fn side_clock_shows_seconds_and_period() {
    use pilune_core::config::Edge;
    let ink = Ink::new().unwrap();
    let mut app = sample::app(&|n| sample_pic(&ink, n));
    app.config.clock.seconds = true;
    app.config.clock.twelve_hour = true;
    app.config.bar.width = 40;
    for edge in [Edge::Left, Edge::Right] {
        app.config.bar.position = edge;
        let cx = Cx::new(&app, 0, &ink);
        let status = view::cluster(&cx, Cluster::Status);
        let laid = layout(&ink, &status, cx.thickness(), cx.screen_h());
        if std::env::var_os("PILUNE_OUT").is_some() {
            save_if_ra(&format!("side-clock-{edge:?}"), &paint(&ink, &status, &laid, 2.));
        }
        let mut labels = Vec::new();
        walk(&status, &laid, &mut |node, _| {
            if let Kind::Text(s, _) = &node.kind { labels.push(s.clone()); }
        });
        let clock = app.bar_time();
        let parts = clock.split([':', ' ']).collect::<Vec<_>>();
        assert!(labels.windows(parts.len()).any(|w| w == parts.as_slice()));
    }
}

#[test]
fn side_dock_zoom_and_overflow() {
    use pilune_core::{config::{Edge, Magnify}, dock::Dock};
    // Static paint skips compositor transforms. Scale each icon about its centre for the sample.
    fn bake(n: &mut Node<Action>) {
        if let Some(z) = n.zoom.take() {
            let side = z.y * 2.;
            let pad = z.y * (1. - z.by);
            *n = pilune_ui::node::row([n.clone().shrink(z.by)]).pad(pad, pad, pad, pad).size(side, side);
        } else if let Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) = &mut n.kind {
            k.iter_mut().for_each(bake);
        }
    }
    let ink = Ink::new().unwrap();
    let mut app = sample::app(&|n| sample_pic(&ink, n));
    app.config.bar.width = 40;
    app.config.bar.icon_size = 22;
    app.config.bar.icon_spacing = 10;
    for i in 0..40 {
        let mut extra = app.apps[i % 4].clone();
        extra.id = format!("sample-{i}");
        app.apps.push(extra);
    }
    app.config.dock.labels = false;
    app.config.pill.shape = pilune_core::config::Shape::Floating;
    for edge in [Edge::Left, Edge::Right] {
        app.config.bar.position = edge;
        for scale in [1., 1.25, 1.5, 2.] {
            app.monitors[0] = MonitorInfo { rect: Rect { x: 0, y: 0, w: 1440, h: 800 }, scale, hz: 60 };
            app.dock = None;
            let bar = |app: &pilune_core::app::App| {
                let cx = Cx::new(app, 0, &ink);
                frames::bar(&cx, cx.screen_w())
            };
            for (mode, expected) in [(Magnify::Large, 1.65), (Magnify::Medium, 1.3575), (Magnify::Single, 34. / 22.), (Magnify::Off, 1.)] {
                app.config.dock.magnify = mode;
                app.dock = None;
                let (_, rest) = bar(&app);
                let base = rest.iter().find(|p| p.0 == Cluster::Apps).unwrap().1;
                let y = (base.y + 8. + 48.).round();
                app.dock = Some(Dock { monitor: 0, x: Some(y as i32) });
                let (mut all, places) = bar(&app);
                assert_eq!(places.len(), rest.len());
                assert!(places.windows(2).all(|p| p[0].1.y + p[0].1.h <= p[1].1.y + 0.01));
                assert!(places.iter().all(|(_, r)| r.y >= -0.01 && r.y + r.h <= 800. / scale - 12. + 0.01));
                let island = places.iter().find(|p| p.0 == Cluster::Apps).unwrap().1;
                let dock = all.iter().find(|f| f.id == Key::of("dock")).unwrap();
                let laid = layout(&ink, &dock.content, dock.rect.w, dock.rect.h);
                assert!((laid.rect.h - island.h).abs() < 0.01);
                let tree = hit::build(&dock.content, &laid, (dock.rect.x, dock.rect.y), &Default::default());
                let mut more = false;
                let mut peak = 1_f32;
                walk(&dock.content, &laid, &mut |n, l| {
                    more |= n.key == Some(Key::of("app-more"));
                    let Some(z) = n.zoom else { return };
                    if z.by <= peak { return; }
                    peak = z.by;
                    let r = l.rect;
                    let extra = r.w * (peak - 1.) * 0.5;
                    assert!(r.x >= extra - 0.01 && r.x + r.w + extra <= dock.rect.w + 0.01);
                    if peak > 1.64 {
                        let x = dock.rect.x + r.x;
                        let protrusion = if edge == Edge::Left { x + r.w + extra - 1. } else { x - extra + 1. };
                        let center = hit::at(&tree, island.x + island.w * 0.5, y).unwrap();
                        assert_eq!(hit::at(&tree, protrusion, y).unwrap().id, center.id);
                        assert!(!center.on.is_empty());
                        assert!(if edge == Edge::Left { x + r.w + extra > island.x + island.w } else { x - extra < island.x });
                        assert!((dock.rect.y + r.y + r.h * 0.5 - y).abs() < 1.);
                    }
                });
                assert!(more);
                assert!((peak - expected).abs() < 0.001, "{edge:?} {scale} {peak}");
                assert_eq!(island.h > base.h, matches!(mode, Magnify::Medium | Magnify::Large));
                if mode == Magnify::Single { assert_eq!(rest, places); }
                if scale == 1. && matches!(mode, Magnify::Large | Magnify::Single) && std::env::var_os("PILUNE_OUT").is_some() {
                    for f in &mut all {
                        bake(&mut f.content);
                        if edge == Edge::Right { f.rect.x -= 1440. - 112.; }
                    }
                    save_if_ra(&format!("dock-{edge:?}-{mode:?}"), &compose_frames(&ink, &all, 112., 800., 2., Color::rgb(0x456080)));
                }
            }
        }
    }
}
