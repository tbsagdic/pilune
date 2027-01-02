//! Cửa sổ Trình quản lý tác vụ: Tiến trình, Hiệu năng, Lịch sử, Kết nối và Khởi động.
//! Giao diện theo phong cách của cửa sổ Cài đặt: nền tối ngả màu chủ đề, chữ trắng, chữ phụ xám,
//! một màu nhấn, không viền phát sáng, không gạch ngang dài.

mod pages;

use pilune_core::{t, tf};
use pilune_core::color::{BAD, BLACK, Color, MUTED, OK, TILE, TILE2, WARN, WHITE};
use pilune_core::data::{Rect, Unix};
use pilune_core::fmt;
use pilune_core::msg::Action;
use pilune_core::procs::shorten_home;
use pilune_core::taskmgr::{
    ConfirmKill, ContextMenu, ContextSub, CopyField, CoreKind, CpuPerf, DiskPerf, Do, GpuPerf,
    HISTORY_LEN, InspectState, NetPerf, Page, PerfTarget, ProcPriority, ROW_H, RamPerf, SigInfo,
    SortCol, SortDir, TaskMgrState, ViewMode, VisibleRow,
};
use pilune_ui::RectF;
use pilune_ui::node::{
    Align, Fill, Gesture, Key, Kind, Len, Live, Motion, Node, Shape, TextStyle, col, icon, pic,
    row, shape, space, stack, text,
};

use super::cards::blank;
use super::{Cx, ellipsis};

/// Cỡ mặc định 980×660, tự co theo màn hình thấp (kể cả 520 px).
pub const SIZE: (f32, f32) = (980.0, 660.0);
pub const SIDE_W: f32 = 200.0;
pub(super) const HEAD_H: f32 = 54.0;
pub(super) const PAD: f32 = 18.0;
const DETAIL_W: f32 = 300.0;
pub(super) const SCROLLBAR_W: f32 = 10.0;
const MB_F: f32 = 1_048_576.0;

pub(super) const HOVER: Color = WHITE.alpha(0.07);
pub(super) const CHIP: Color = WHITE.alpha(0.12);
pub(super) const CHIP_HOVER: Color = WHITE.alpha(0.18);
const MENU_BORDER: Color = WHITE.alpha(0.08);

type N = Node<Action>;

pub(super) fn act(what: Do) -> Action {
    Action::TaskMgr(what)
}

/// Cỡ cửa sổ thực tế vừa vặn màn hình hiện tại.
pub fn window_size(cx: &Cx) -> (f32, f32) {
    let max_w = (cx.screen_w() - 32.0).max(760.0);
    let max_h = (cx.screen_h() - 56.0).max(460.0);
    (SIZE.0.min(max_w), SIZE.1.min(max_h))
}

/// Khôi phục góc trên trái và tỉ lệ của Trình quản lý tác vụ trong vùng làm việc còn lại,
/// bảo đảm dải tiêu đề và nút Đóng luôn nhìn thấy được sau khi rút màn hình.
pub fn restore_pos(
    saved: Option<(i32, i32)>,
    monitors: &[(Rect, f32)],
    fallback_idx: usize,
    size: (f32, f32),
) -> (i32, i32, f32) {
    let idx = fallback_idx.min(monitors.len().saturating_sub(1));
    let (fb_work, fb_scale) =
        monitors.get(idx).copied().unwrap_or((Rect { x: 0, y: 0, w: 1920, h: 1080 }, 1.0));
    let center = |work: Rect, sc: f32| {
        let w_px = (size.0 * sc).ceil() as i32;
        let h_px = (size.1 * sc).ceil() as i32;
        (work.x + (work.w - w_px).max(0) / 2, work.y + (work.h - h_px).max(0) / 2, sc)
    };
    let Some((sx, sy)) = saved else {
        return center(fb_work, fb_scale);
    };
    let best = monitors
        .iter()
        .filter_map(|&(work, sc)| {
            let w_px = (size.0 * sc).ceil() as i32;
            let h_px = (size.1 * sc).ceil() as i32;
            let ix = (sx + w_px).min(work.x + work.w) - sx.max(work.x);
            let iy = (sy + h_px).min(work.y + work.h) - sy.max(work.y);
            (ix >= 80 && iy >= 80).then_some((i64::from(ix) * i64::from(iy), work, sc, w_px, h_px))
        })
        .max_by_key(|(area, ..)| *area);
    let Some((_, work, sc, w_px, h_px)) = best else {
        return center(fb_work, fb_scale);
    };
    let in_any = |px: i32, py: i32| {
        monitors.iter().any(|(r, _)| (r.x..r.x + r.w).contains(&px) && (r.y..r.y + r.h).contains(&py))
    };
    let head_px = ((HEAD_H * sc).ceil() as i32).max(1);
    let right_x = sx + w_px - 1;
    let head_bot = sy + head_px - 1;
    if in_any(sx, sy) && in_any(sx, head_bot) && in_any(right_x, sy) && in_any(right_x, head_bot) {
        return (sx, sy, sc);
    }
    let ox = sx.clamp(work.x, (work.x + work.w - w_px).max(work.x));
    let oy = sy.clamp(work.y, (work.y + work.h - h_px).max(work.y));
    (ox, oy, sc)
}

/// Vùng thanh cuộn của bảng đang hiển thị (toạ độ logic trong cửa sổ) để kéo thả trực tiếp từ `raw_input`.
pub fn scrollbar_rect(cx: &Cx, tm: &TaskMgrState) -> Option<RectF> {
    let (win_w, win_h) = window_size(cx);
    let inner_w = win_w - SIDE_W - PAD * 2.0;
    let (table_w, (list_y, list_h)) = match tm.page {
        Page::Processes => {
            let tw = if tm.detail_open { inner_w - DETAIL_W - 12.0 } else { inner_w };
            (tw, table_list_bounds(win_h, tm.confirm_kill.is_some()))
        }
        Page::Connections => (inner_w, pages::simple_list_bounds(win_h, tm.confirm_kill.is_some())),
        Page::Startup => (inner_w, pages::simple_list_bounds(win_h, tm.startup_confirm.is_some())),
        Page::Performance | Page::History => return None,
    };
    Some(RectF {
        x: SIDE_W + PAD + table_w - SCROLLBAR_W,
        y: list_y,
        w: SCROLLBAR_W,
        h: list_h,
    })
}

/// Chiều cao khả dụng cho khung danh sách ảo của trang Tiến trình.
pub fn list_viewport_height(win_h: f32, has_confirm: bool) -> f32 {
    table_list_bounds(win_h, has_confirm).1
}

/// Chiều cao khả dụng cho khung danh sách ảo theo từng trang.
pub fn list_viewport_height_for(win_h: f32, page: Page, has_confirm: bool) -> f32 {
    match page {
        Page::Processes => table_list_bounds(win_h, has_confirm).1,
        Page::Connections | Page::Startup => pages::simple_list_bounds(win_h, has_confirm).1,
        Page::Performance | Page::History => table_list_bounds(win_h, has_confirm).1,
    }
}

fn summary_tile_h(win_h: f32) -> f32 {
    if win_h <= 560.0 { 58.0 } else { 68.0 }
}

fn table_list_bounds(win_h: f32, has_confirm: bool) -> (f32, f32) {
    let tile_h = summary_tile_h(win_h);
    let toolbar_h = 34.0;
    let confirm_h = if has_confirm { 40.0 + 8.0 } else { 0.0 };
    let header_h = 30.0;
    // HEAD_H + tile_h + gap(10) + toolbar_h + gap(10) + confirm_h + header_h + gap(2)
    let top = HEAD_H + tile_h + 10.0 + toolbar_h + 10.0 + confirm_h + header_h + 4.0;
    let avail = (win_h - top - 12.0).max(ROW_H * 4.0);
    let rows = (avail / ROW_H).floor().max(4.0);
    (top, rows * ROW_H)
}

pub(super) fn decimal1(v: f32) -> String {
    if v < 0.05 {
        return "0".into();
    }
    let s = format!("{v:.1}");
    s.strip_suffix(".0").map_or_else(|| s.replace('.', pilune_core::lang::decimal()), str::to_string)
}

pub(super) fn pct1(v: f32) -> String {
    format!("{}%", decimal1(v))
}

pub(super) fn rate_text(bps: u64) -> String {
    if bps == 0 {
        return "0 B/s".into();
    }
    if bps >= 1 << 30 {
        format!("{} GB/s", decimal1(bps as f32 / (1u64 << 30) as f32))
    } else if bps >= 1 << 20 {
        format!("{} MB/s", decimal1(bps as f32 / MB_F))
    } else if bps >= 1 << 10 {
        format!("{} KB/s", (bps + 512) / 1024)
    } else {
        format!("{bps} B/s")
    }
}

fn link_speed_text(bps: u64) -> String {
    if bps == 0 {
        return t!("Không rõ", "Unknown").into();
    }
    if bps >= 1_000_000_000 {
        format!("{} Gbps", decimal1(bps as f32 / 1_000_000_000.0))
    } else if bps >= 1_000_000 {
        format!("{} Mbps", bps / 1_000_000)
    } else {
        format!("{} Kbps", bps / 1_000)
    }
}

fn ghz_text(mhz: u32) -> String {
    if mhz == 0 {
        return t!("Không rõ", "Unknown").into();
    }
    format!("{:.2} GHz", f64::from(mhz) / 1000.0).replace('.', pilune_core::lang::decimal())
}

fn uptime_text(secs: u64) -> String {
    if secs < 60 {
        return tf!("{secs} giây", "{secs}s");
    }
    let mins = secs / 60;
    if mins < 60 {
        return tf!("{mins} phút", "{mins} min");
    }
    let hours = mins / 60;
    let rem_m = mins % 60;
    if hours < 24 {
        return if rem_m == 0 {
            tf!("{hours} giờ", "{hours}h")
        } else {
            tf!("{hours} giờ {rem_m} phút", "{hours}h {rem_m}m")
        };
    }
    let days = hours / 24;
    let rem_h = hours % 24;
    if rem_h == 0 {
        tf!("{days} ngày", "{days}d")
    } else {
        tf!("{days} ngày {rem_h} giờ", "{days}d {rem_h}h")
    }
}

fn proc_uptime(now_unix: Unix, started_unix: Unix) -> String {
    if started_unix <= 0 || now_unix <= 0 {
        return t!("Không rõ", "Unknown").into();
    }
    uptime_text(now_unix.saturating_sub(started_unix) as u64)
}

pub(super) fn sparkline(accent: Color, data: &[f32], max_val: f32, h: f32, filled: bool) -> N {
    let top = max_val.max(1.0);
    let points: Vec<f32> = if data.is_empty() {
        vec![0.0, 0.0]
    } else if data.len() == 1 {
        vec![(data[0] / top).clamp(0.0, 1.0), (data[0] / top).clamp(0.0, 1.0)]
    } else {
        data.iter().map(|&v| (v / top).clamp(0.0, 1.0)).collect()
    };
    let span = (HISTORY_LEN.saturating_sub(1)).max(1) as f32;
    let have = (points.len().saturating_sub(1)).max(1) as f32;
    let line = shape(
        Shape::Line {
            points,
            width: if filled { 2.0 } else { 1.6 },
            color: accent,
            area: filled.then(|| accent.alpha(0.18)),
        },
        Len::Fill(have.min(span)),
        Len::Px(h),
    );
    if have >= span {
        row([line]).grow()
    } else {
        row([blank(Len::Fill(span - have), h), line]).grow()
    }
}

pub fn taskmgr(cx: &Cx, tm: &TaskMgrState) -> N {
    let (win_w, win_h) = window_size(cx);
    let theme = cx.theme();
    let content_w = win_w - SIDE_W;

    let body = match tm.page {
        Page::Processes => processes_page(cx, tm, content_w, win_h),
        Page::Performance => performance_page(cx, tm, content_w, win_h),
        Page::History => pages::history_page(cx, tm, content_w, win_h),
        Page::Connections => pages::connections_page(cx, tm, content_w, win_h),
        Page::Startup => pages::startup_page(cx, tm, content_w, win_h),
    };

    let main = row([
        sidebar(cx, tm, win_h),
        col([header(tm, content_w), body]).w(Len::Px(content_w)).h(Len::Px(win_h)),
    ])
    .align(Align::Start)
    .size(win_w, win_h);

    let mut layers = vec![main];
    if tm.header_menu {
        layers.push(header_menu_overlay(theme.surface.menu, win_w, win_h));
    }
    if let Some(menu) = &tm.context_menu {
        layers.push(context_menu_overlay(cx, tm, menu, win_w, win_h));
    }
    if let Some(menu) = &tm.conn_menu {
        layers.push(pages::conn_context_menu_overlay(cx, tm, menu, win_w, win_h));
    }
    if let Some(menu) = &tm.startup_menu {
        layers.push(pages::startup_context_menu_overlay(cx, tm, menu, win_w, win_h));
    }

    stack(layers)
        .size(win_w, win_h)
        .fill(Fill::Down(vec![(0.0, theme.top), (300.0, theme.surface.window_bottom)]))
}

// ---- Thanh bên trái (200 px) ----

fn sidebar(cx: &Cx, tm: &TaskMgrState, win_h: f32) -> N {
    const ITEM_H: f32 = 36.0;
    const TITLE_H: f32 = 54.0;
    let list = Page::ALL;
    let at = list.iter().position(|&p| p == tm.page).unwrap_or(0) as f32;
    let inner_w = SIDE_W - 24.0;

    let mark = blank(Len::Px(inner_w), ITEM_H)
        .bg(WHITE.alpha(0.13))
        .radius(10.0)
        .key(Key::of("tm-tab-mark"), Motion::Stretch);

    let tabs: Vec<N> = list
        .iter()
        .map(|&p| {
            let active = p == tm.page;
            let ic = match p {
                Page::Processes => "k-apps-list",
                Page::Performance => "k-data-trending",
                Page::History => "k-history",
                Page::Connections => "k-globe",
                Page::Startup => "k-plug",
            };
            row([icon(ic, 19.0), text(p.name(), 14.0, if active { 600 } else { 500 })])
                .gap(10.0)
                .pad(11.0, 0.0, 11.0, 0.0)
                .h(Len::Px(ITEM_H))
                .w(Len::Px(inner_w))
                .radius(10.0)
                .hover(HOVER)
                .button(p.name(), act(Do::Page(p)))
        })
        .collect();

    let nav = stack([row([mark]).pad(0.0, at * ITEM_H, 0.0, 0.0), col(tabs)]);
    let footer_summary = match tm.page {
        Page::Processes | Page::Performance => {
            if tm.loaded {
                tf!("{} tiến trình", "{} processes" | "{} process" if tm.procs.len() == 1, tm.procs.len())
            } else {
                t!("Đang đọc…", "Loading…").into()
            }
        }
        Page::History => {
            if !cx.app.config.task_manager.history {
                t!("Đang tắt ghi lịch sử", "History off").into()
            } else {
                tf!("{} mẫu đã ghi", "{} samples" | "{} sample" if tm.history.records.len() == 1, tm.history.records.len())
            }
        }
        Page::Connections => {
            if tm.conn_loaded {
                tf!("{} kết nối", "{} connections" | "{} connection" if tm.conn_rows().len() == 1, tm.conn_rows().len())
            } else {
                t!("Đang đọc…", "Loading…").into()
            }
        }
        Page::Startup => {
            if tm.startup_loaded {
                tf!("{} mục khởi động", "{} startup items", tm.startup_rows().len())
            } else {
                t!("Đang đọc…", "Loading…").into()
            }
        }
    };

    col([
        row([
            icon("f-desktop-pulse", 18.0).color(WHITE),
            text(t!("Tác vụ", "Tasks"), 16.0, 600),
        ])
        .gap(8.0)
        .h(Len::Px(TITLE_H))
        .pad(10.0, 0.0, 0.0, 0.0),
        nav,
        space(),
        row([ellipsis(footer_summary, 12.5, 500).color(MUTED)])
            .h(Len::Px(32.0))
            .pad(10.0, 0.0, 10.0, 0.0),
    ])
    .pad(12.0, 0.0, 12.0, 6.0)
    .w(Len::Px(SIDE_W))
    .h(Len::Px(win_h))
    .bg(BLACK.alpha(0.22))
}

fn header(tm: &TaskMgrState, content_w: f32) -> N {
    let round = |ic: &'static str, label: &str, a: Action| {
        row([icon(ic, 14.0)])
            .size(28.0, 28.0)
            .center()
            .radius(14.0)
            .bg(CHIP)
            .hover(CHIP_HOVER)
            .button(label, a)
    };
    let mut kids = vec![ellipsis(tm.page.name(), 20.0, 600).grow()];
    kids.push(
        round("f-more-horizontal", t!("Tuỳ chọn khác", "More options"), act(Do::ToggleHeaderMenu))
            .tip(t!("Tuỳ chọn khác", "More options")),
    );
    kids.push(round("f-subtract", t!("Thu nhỏ", "Minimize"), act(Do::Minimize)));
    kids.push(round("f-dismiss", t!("Đóng", "Close"), act(Do::Close)));
    row(kids)
        .gap(8.0)
        .h(Len::Px(HEAD_H))
        .pad(PAD, 0.0, 16.0, 0.0)
        .w(Len::Px(content_w))
}

fn header_menu_overlay(menu_bg: Color, win_w: f32, win_h: f32) -> N {
    let menu_w = 248.0;
    let x = (win_w - menu_w - 16.0).max(8.0);
    let y = HEAD_H - 4.0;
    let item = row([
        icon("f-open", 15.0).color(WHITE),
        text(t!("Mở Task Manager của Windows", "Open Windows Task Manager"), 13.0, 500),
    ])
    .gap(9.0)
    .h(Len::Px(32.0))
    .pad(10.0, 0.0, 10.0, 0.0)
    .radius(8.0)
    .hover(WHITE.alpha(0.10))
    .button(t!("Mở Task Manager của Windows", "Open Windows Task Manager"), act(Do::OpenWindowsTaskMgr));

    let card = col([item])
        .pad(6.0, 6.0, 6.0, 6.0)
        .w(Len::Px(menu_w))
        .bg(menu_bg)
        .radius(12.0);

    let backdrop = blank(Len::Px(win_w), win_h).on(Gesture::Click, act(Do::CloseContextMenu));
    stack([backdrop, row([card]).pad(x, y, 0.0, 0.0)])
        .size(win_w, win_h)
        .key(Key::of("tm-header-menu"), Motion::Jump)
        .over()
}

// ---- Trang Tiến trình ----

#[derive(Clone, Copy)]
struct ColWidths {
    cpu: f32,
    ram: f32,
    disk: f32,
    net: f32,
    gpu: f32,
}

fn col_widths(table_w: f32, net_supported: bool) -> ColWidths {
    if table_w < 520.0 {
        ColWidths {
            cpu: 60.0,
            ram: 64.0,
            disk: 68.0,
            net: if net_supported { 68.0 } else { 0.0 },
            gpu: 50.0,
        }
    } else {
        ColWidths {
            cpu: 64.0,
            ram: 78.0,
            disk: 84.0,
            net: if net_supported { 84.0 } else { 0.0 },
            gpu: 60.0,
        }
    }
}

fn processes_page(cx: &Cx, tm: &TaskMgrState, content_w: f32, win_h: f32) -> N {
    let inner_w = content_w - PAD * 2.0;
    let tile_h = summary_tile_h(win_h);
    let (_, list_h) = table_list_bounds(win_h, tm.confirm_kill.is_some());

    let mut kids = vec![summary_strip(cx, tm, inner_w, tile_h), toolbar(cx, tm, inner_w)];
    if let Some(conf) = &tm.confirm_kill {
        kids.push(confirm_bar(conf, inner_w));
    }

    let table_w = if tm.detail_open { inner_w - DETAIL_W - 12.0 } else { inner_w };
    let table = process_table(cx, tm, table_w, list_h);

    if tm.detail_open {
        let panel_h = list_h + 34.0;
        kids.push(
            row([table, detail_panel(cx, tm, DETAIL_W, panel_h)])
                .gap(12.0)
                .align(Align::Start)
                .w(Len::Px(inner_w)),
        );
    } else {
        kids.push(table);
    }

    col(kids)
        .gap(10.0)
        .pad(PAD, 0.0, PAD, 10.0)
        .w(Len::Px(content_w))
        .h(Len::Px(win_h - HEAD_H))
}

fn summary_strip(cx: &Cx, tm: &TaskMgrState, inner_w: f32, tile_h: f32) -> N {
    let gap = 8.0;
    let tile_w = (inner_w - gap * 4.0) / 5.0;
    let accent = cx.theme().accent;
    let s = tm.summary;
    let chart_h = if tile_h < 62.0 { 14.0 } else { 18.0 };

    let cpu_vec: Vec<f32> = tm.cpu_hist.iter().copied().collect();
    let ram_vec: Vec<f32> = tm.ram_hist.iter().copied().collect();
    let disk_vec: Vec<f32> = tm.disk_hist.iter().copied().collect();
    let net_vec: Vec<f32> = tm.net_hist.iter().copied().collect();
    let gpu_vec: Vec<f32> = tm.gpu_hist.iter().copied().collect();

    let disk_peak = disk_vec.iter().copied().fold(1.0 * MB_F, f32::max);
    let net_peak = net_vec.iter().copied().fold(512.0 * 1024.0, f32::max);

    let ram_sub = if s.ram_total > 0 {
        format!("{:.1} GB", s.ram_used as f64 / (1u64 << 30) as f64).replace('.', pilune_core::lang::decimal())
    } else {
        String::new()
    };
    let disk_sub = format!("{}%", s.disk_busy);
    let gpu_val = s.gpu.map_or_else(|| "0%".into(), |g| format!("{g}%"));

    let items = [
        (SortCol::Cpu, "CPU", format!("{}%", s.cpu), String::new(), cpu_vec.as_slice(), 100.0),
        (SortCol::Ram, "RAM", format!("{}%", s.ram_pct), ram_sub, ram_vec.as_slice(), 100.0),
        (SortCol::Disk, t!("Ổ đĩa", "Disk"), rate_text(s.disk_bps), disk_sub, disk_vec.as_slice(), disk_peak),
        (SortCol::Net, t!("Mạng", "Network"), rate_text(s.net_bps), String::new(), net_vec.as_slice(), net_peak),
        (SortCol::Gpu, "GPU", gpu_val, String::new(), gpu_vec.as_slice(), 100.0),
    ];

    let tiles: Vec<N> = items
        .into_iter()
        .map(|(col_sort, label, big, sub, hist, peak)| {
            let active = tm.sort == col_sort;
            let bg = if active { accent.alpha(0.18) } else { TILE2 };
            let head_row = if sub.is_empty() {
                row([text(label, 12.0, 600).color(MUTED)])
            } else {
                row([
                    text(label, 12.0, 600).color(MUTED),
                    space(),
                    ellipsis(sub, 11.5, 500).color(MUTED),
                ])
            };
            col([
                head_row,
                ellipsis(big, 16.0, 600).color(WHITE),
                sparkline(accent, hist, peak, chart_h, true),
            ])
            .gap(1.0)
            .size(tile_w, tile_h)
            .pad(10.0, 6.0, 10.0, 6.0)
            .bg(bg)
            .hover(WHITE.alpha(0.10))
            .radius(12.0)
            .key(Key::at("tm-tile", label), Motion::Jump)
            .button(label, act(Do::Sort(col_sort)))
        })
        .collect();

    row(tiles).gap(gap).w(Len::Px(inner_w)).h(Len::Px(tile_h))
}

fn toolbar(cx: &Cx, tm: &TaskMgrState, inner_w: f32) -> N {
    let accent = cx.theme().accent;

    // Ba kiểu xem: Theo app / Cây / Danh sách.
    let seg_w = 82.0;
    let picked = ViewMode::ALL.iter().position(|&v| v == tm.view).unwrap_or(0);
    let mark = blank(Len::Px(seg_w), 28.0)
        .bg(WHITE.alpha(0.18))
        .radius(8.0)
        .key(Key::of("tm-view-mark"), Motion::Stretch);
    let seg_btns: Vec<N> = ViewMode::ALL
        .iter()
        .map(|&v| {
            let on = v == tm.view;
            row([text(v.label(), 12.5, 600).color(if on { WHITE } else { MUTED })])
                .size(seg_w, 28.0)
                .center()
                .radius(8.0)
                .button(v.label(), act(Do::ViewMode(v)))
        })
        .collect();
    let mode_seg = stack([
        row([mark]).pad(2.0 + picked as f32 * (seg_w + 2.0), 2.0, 0.0, 0.0),
        row(seg_btns).gap(2.0).pad(2.0, 2.0, 2.0, 2.0),
    ])
    .size(seg_w * 3.0 + 8.0, 32.0)
    .bg(BLACK.alpha(0.30))
    .radius(10.0);

    // Ô tìm kiếm (Ctrl+F).
    let input = Node::new(Kind::Input {
        hint: t!("Tìm tên, PID, đường dẫn hoặc :cổng (Ctrl+F)", "Find name, PID, path or :port (Ctrl+F)").into(),
        style: TextStyle::new(13.0, 500),
        make: |s| act(Do::Query(s)),
        live: Some(Live {
            value: tm.query.clone(),
            turn: tm.query_turn,
            typed: |s| act(Do::Query(s)),
            nav: |_| None,
        }),
        secret: false,
    })
    .key(Key::of("tm-search"), Motion::Slide)
    .grow()
    .h(Len::Px(30.0))
    .align(Align::Center);

    let mut search_parts = vec![icon("f-search", 14.0).color(MUTED), input];
    if !tm.query.is_empty() {
        search_parts.push(
            row([icon("f-dismiss", 13.0).color(MUTED)])
                .size(28.0, 28.0)
                .center()
                .radius(7.0)
                .hover(HOVER)
                .button(t!("Xoá tìm kiếm", "Clear search"), act(Do::ClearQuery)),
        );
    }
    let search_box = row(search_parts)
        .gap(7.0)
        .h(Len::Px(32.0))
        .pad(10.0, 0.0, 4.0, 0.0)
        .bg(BLACK.alpha(0.32))
        .radius(10.0)
        .grow();

    let mut items = vec![mode_seg, search_box];
    if tm.frozen {
        items.push(
            row([
                icon("f-pause", 13.0).color(WARN),
                text(t!("Đang giữ (Ctrl)", "Paused (Ctrl)"), 12.0, 600).color(WARN),
            ])
            .gap(5.0)
            .h(Len::Px(30.0))
            .pad(9.0, 0.0, 9.0, 0.0)
            .bg(WARN.alpha(0.16))
            .radius(9.0),
        );
    }
    if tm.selected.len() > 1 {
        items.push(
            row([text(tf!("Đã chọn {}", "{} selected", tm.selected.len()), 12.0, 600).color(WHITE)])
                .h(Len::Px(30.0))
                .pad(9.0, 0.0, 9.0, 0.0)
                .bg(accent.alpha(0.22))
                .radius(9.0),
        );
    }
    items.push(
        row([icon("f-layout-column-two-split-right", 15.0)
            .color(if tm.detail_open { WHITE } else { MUTED })])
        .size(32.0, 32.0)
        .center()
        .bg(if tm.detail_open { accent.alpha(0.24) } else { CHIP })
        .hover(CHIP_HOVER)
        .radius(9.0)
        .button(t!("Khung chi tiết", "Details pane"), act(Do::ToggleDetail))
        .tip(t!("Đóng mở khung chi tiết (Enter)", "Toggle details (Enter)")),
    );

    row(items).gap(8.0).w(Len::Px(inner_w)).h(Len::Px(34.0))
}

pub(super) fn confirm_bar(conf: &ConfirmKill, inner_w: f32) -> N {
    let n = conf.targets.len();
    let mut msg = if conf.tree {
        tf!("Kết thúc cả cây ({n} tiến trình)?", "End tree ({n} processes)?" | "End tree ({n} process)?" if n == 1)
    } else if n == 1 {
        t!("Bấm Delete lần nữa hoặc xác nhận để kết thúc tiến trình này?", "Press Delete again or confirm to end this process?").into()
    } else {
        tf!("Kết thúc {n} tiến trình đã chọn?", "End {n} selected processes?")
    };
    if n == 0 {
        msg = t!("Windows hoặc Pilune cần tiến trình này để chạy nên không kết thúc được.", "Windows or Pilune needs this process, so it cannot be ended.").into();
    } else if conf.skipped_protected > 0 {
        msg.push_str(&tf!(" Đã bỏ qua {} tiến trình được bảo vệ.", " Skipped {} protected processes." | " Skipped {} protected process." if conf.skipped_protected == 1, conf.skipped_protected));
    }
    let mut kids = vec![icon("f-warning", 16.0).color(BAD), ellipsis(msg, 13.0, 600).color(WHITE).grow()];
    if n > 0 {
        kids.push(row([text(t!("Kết thúc", "End"), 12.5, 600).color(WHITE)])
            .h(Len::Px(28.0))
            .pad(12.0, 0.0, 12.0, 0.0)
            .center()
            .bg(BAD)
            .hover(BAD.alpha(0.85))
            .radius(8.0)
            .button(t!("Xác nhận kết thúc", "Confirm end"), act(Do::ConfirmKillNow)));
    }
    kids.push(
        row([text(if n > 0 { t!("Huỷ", "Cancel") } else { t!("Đóng", "Close") }, 12.5, 600).color(WHITE)])
            .h(Len::Px(28.0))
            .pad(10.0, 0.0, 10.0, 0.0)
            .center()
            .bg(CHIP)
            .hover(CHIP_HOVER)
            .radius(8.0)
            .button(t!("Huỷ kết thúc", "Cancel"), act(Do::CancelKill)),
    );
    row(kids)
    .gap(8.0)
    .h(Len::Px(40.0))
    .w(Len::Px(inner_w))
    .pad(12.0, 0.0, 10.0, 0.0)
    .bg(BAD.alpha(0.18))
    .radius(10.0)
    .key(Key::of("tm-confirm"), Motion::Jump)
}

fn process_table(cx: &Cx, tm: &TaskMgrState, table_w: f32, list_h: f32) -> N {
    let content_w = table_w - SCROLLBAR_W;
    let cw = col_widths(table_w, tm.net_supported);

    let header = table_header(tm, content_w, cw);
    let vw = tm.virtual_window(list_h);
    let rows = tm.rows();

    let mut row_nodes: Vec<N> = Vec::with_capacity(vw.end.saturating_sub(vw.start) + 1);
    if !tm.loaded {
        row_nodes.push(
            row([text(t!("Đang đọc danh sách tiến trình…", "Loading processes…"), 13.0, 500).color(MUTED)])
                .h(Len::Px(ROW_H))
                .pad(10.0, 0.0, 10.0, 0.0),
        );
    } else if rows.is_empty() {
        row_nodes.push(
            row([text(t!("Không có tiến trình phù hợp", "No matching processes"), 13.0, 500).color(MUTED)])
                .h(Len::Px(ROW_H))
                .pad(10.0, 0.0, 10.0, 0.0),
        );
    } else {
        let accent = cx.theme().accent;
        let ram_ref = (tm.summary.ram_total / 4).max(1 << 30) as f32;
        for (idx, r) in rows[vw.start..vw.end].iter().enumerate() {
            let abs_idx = vw.start + idx;
            row_nodes.push(process_row(
                tm,
                r,
                abs_idx,
                content_w,
                cw,
                accent,
                ram_ref,
            ));
        }
    }

    let list_col = col(row_nodes)
        .w(Len::Px(content_w))
        .h(Len::Px(list_h))
        .scroll()
        .wheel(|steps| act(Do::ScrollSteps(steps)))
        .on(Gesture::Enter, act(Do::HoverTable(true)))
        .on(Gesture::Leave, act(Do::HoverTable(false)))
        .key(Key::of("tm-vlist"), Motion::Jump);

    let scrollbar = virtual_scrollbar(list_h, vw.thumb_h, vw.thumb_y, vw.max_scroll > 0.0);

    col([
        header,
        row([list_col, scrollbar]).align(Align::Start).w(Len::Px(table_w)).h(Len::Px(list_h)),
    ])
    .gap(2.0)
    .w(Len::Px(table_w))
}

fn table_header(tm: &TaskMgrState, content_w: f32, cw: ColWidths) -> N {
    let sort_btn = |col_sort: SortCol, label: &str, w: Len, right: bool| {
        let active = tm.sort == col_sort;
        let arrow = if active {
            Some(if tm.sort_dir == SortDir::Desc { "f-chevron-down" } else { "f-chevron-up" })
        } else {
            None
        };
        let mut parts = Vec::new();
        if right {
            parts.push(space());
            if let Some(a) = arrow {
                parts.push(icon(a, 11.0).color(WHITE));
            }
            parts.push(text(label, 12.5, 600).color(if active { WHITE } else { MUTED }));
        } else {
            parts.push(text(label, 12.5, 600).color(if active { WHITE } else { MUTED }));
            if let Some(a) = arrow {
                parts.push(icon(a, 11.0).color(WHITE));
            }
        }
        row(parts)
            .gap(2.0)
            .w(w)
            .h(Len::Px(30.0))
            .pad(4.0, 0.0, 4.0, 0.0)
            .radius(7.0)
            .hover(HOVER)
            .button(tf!("Xếp theo {label}", "Sort by {label}"), act(Do::Sort(col_sort)))
    };

    let mut cols = vec![
        sort_btn(SortCol::Name, t!("Tên", "Name"), Len::Fill(1.0), false),
        sort_btn(SortCol::Cpu, "CPU", Len::Px(cw.cpu), true),
        sort_btn(SortCol::Ram, "RAM", Len::Px(cw.ram), true),
        sort_btn(SortCol::Disk, t!("Ổ đĩa", "Disk"), Len::Px(cw.disk), true),
    ];
    if tm.net_supported {
        cols.push(sort_btn(SortCol::Net, t!("Mạng", "Network"), Len::Px(cw.net), true));
    }
    cols.push(sort_btn(SortCol::Gpu, "GPU", Len::Px(cw.gpu), true));

    row(cols)
        .gap(2.0)
        .w(Len::Px(content_w))
        .h(Len::Px(30.0))
        .bg(WHITE.alpha(0.04))
        .radius(8.0)
}

fn heat_bg(accent: Color, ratio: f32) -> Color {
    let t = ratio.clamp(0.0, 1.0);
    if t < 0.01 {
        BLACK.alpha(0.0)
    } else {
        accent.alpha(t * 0.28)
    }
}

fn num_cell(val: String, w: f32, bg: Color, dim: bool) -> N {
    row([
        text(val, 13.0, 500)
            .color(if dim { MUTED } else { WHITE })
            .w(Len::Fill(1.0))
            .justify(Align::End),
    ])
    .size(w, 28.0)
    .pad(4.0, 0.0, 6.0, 0.0)
    .bg(bg)
    .radius(6.0)
}

pub(super) fn mini_badge(label: &str, fg: Color, bg: Color) -> N {
    row([text(label, 10.5, 600).color(fg)])
        .h(Len::Px(18.0))
        .pad(5.0, 0.0, 5.0, 0.0)
        .bg(bg)
        .radius(5.0)
}

fn process_row(
    tm: &TaskMgrState,
    r: &VisibleRow,
    abs_idx: usize,
    content_w: f32,
    cw: ColWidths,
    accent: Color,
    ram_ref: f32,
) -> N {
    let key = r.key;
    let mut name_parts: Vec<N> = Vec::new();
    let indent = f32::from(r.depth) * 14.0;
    if indent > 0.0 {
        name_parts.push(blank(Len::Px(indent), 1.0));
    }
    if r.has_children {
        let chev = if r.expanded { "f-chevron-down" } else { "f-chevron-right" };
        name_parts.push(
            row([icon(chev, 11.5).color(MUTED)])
                .size(28.0, 28.0)
                .center()
                .radius(6.0)
                .hover(WHITE.alpha(0.12))
                .button(t!("Mở rộng", "Extend"), act(Do::ToggleExpand(key))),
        );
    } else if tm.view != ViewMode::Flat {
        name_parts.push(blank(Len::Px(28.0), 1.0));
    }

    let img = match &r.icon {
        Some(p) => pic(p, 18.0, 18.0),
        None => blank(Len::Px(18.0), 18.0),
    };
    name_parts.push(img);

    let title = if tm.view == ViewMode::Grouped && r.group_count > 1 {
        format!("{} ({})", r.name, r.group_count)
    } else {
        r.name.clone()
    };
    name_parts.push(ellipsis(title, 13.0, if r.selected { 600 } else { 500 }).grow());

    // Nhãn nhỏ cạnh tên (chỉ hiện khi bề ngang đủ chỗ để không bóp nghẹt tên).
    if content_w >= 480.0 {
        if r.badges.hung {
            name_parts.push(mini_badge(t!("Không phản hồi", "Not responding"), WARN, WARN.alpha(0.18)));
        }
        if r.badges.eco {
            name_parts.push(mini_badge(t!("Tiết kiệm", "Saver"), OK, OK.alpha(0.16)));
        }
        if r.badges.elevated {
            name_parts.push(mini_badge(t!("Quản trị", "Admin"), WHITE.alpha(0.82), WHITE.alpha(0.11)));
        }
        if r.badges.handle_leak {
            name_parts.push(mini_badge(t!("Số handle tăng liên tục", "Handle count keeps rising"), BAD, BAD.alpha(0.20)));
        }
    }

    let left = row(name_parts).gap(6.0).grow().h(Len::Px(ROW_H)).pad(2.0, 0.0, 4.0, 0.0);

    let cpu_bg = heat_bg(accent, r.cpu / 50.0);
    let ram_bg = heat_bg(accent, r.ram as f32 / ram_ref);
    let disk_bg = heat_bg(accent, r.disk_bps as f32 / (20.0 * MB_F));
    let net_bg = heat_bg(accent, r.net_bps as f32 / (10.0 * MB_F));
    let gpu_bg = heat_bg(accent, r.gpu / 50.0);

    let mut cells = vec![
        left,
        num_cell(pct1(r.cpu), cw.cpu, cpu_bg, r.cpu < 0.05),
        num_cell(fmt::bytes(r.ram), cw.ram, ram_bg, r.ram == 0),
        num_cell(rate_text(r.disk_bps), cw.disk, disk_bg, r.disk_bps == 0),
    ];
    if tm.net_supported {
        cells.push(num_cell(rate_text(r.net_bps), cw.net, net_bg, r.net_bps == 0));
    }
    cells.push(num_cell(pct1(r.gpu), cw.gpu, gpu_bg, r.gpu < 0.05));

    let row_bg = if r.active {
        accent.alpha(0.22)
    } else if r.selected {
        accent.alpha(0.14)
    } else {
        BLACK.alpha(0.0)
    };

    row(cells)
        .gap(2.0)
        .w(Len::Px(content_w))
        .h(Len::Px(ROW_H))
        .pad(2.0, 0.0, 2.0, 0.0)
        .bg(row_bg)
        .hover(HOVER)
        .radius(8.0)
        .control(pilune_ui::node::Control::ListItem)
        .on(Gesture::Click, act(Do::RowClick { key, ctrl: false, shift: false }))
        .on(Gesture::Right, act(Do::OpenContextMenu { key, row_idx: abs_idx }))
        .on(Gesture::Double, act(Do::ToggleDetail))
        .on(Gesture::Enter, act(Do::HoverTable(true)))
        .key(Key::at("tm-row", r.row_id), Motion::Jump)
}

pub(super) fn virtual_scrollbar(list_h: f32, thumb_h: f32, thumb_y: f32, active: bool) -> N {
    let track = blank(Len::Px(4.0), list_h).bg(WHITE.alpha(0.06)).radius(2.0);
    if !active {
        return row([track]).size(SCROLLBAR_W, list_h).center();
    }
    let thumb = blank(Len::Px(4.0), thumb_h)
        .bg(WHITE.alpha(0.32))
        .radius(2.0)
        .key(Key::of("tm-scroll-thumb"), Motion::Jump);
    stack([
        row([track]).size(SCROLLBAR_W, list_h).justify(Align::Center),
        row([thumb]).pad(3.0, thumb_y, 0.0, 0.0).w(Len::Px(SCROLLBAR_W)),
    ])
    .size(SCROLLBAR_W, list_h)
}

// ---- Khung chi tiết bên phải (300 px, đóng mở được) ----

fn detail_panel(cx: &Cx, tm: &TaskMgrState, w: f32, h: f32) -> N {
    let Some(active_key) = tm.active else {
        return col([
            row([
                text(t!("Chi tiết", "Details"), 14.0, 600).grow(),
                row([icon("f-dismiss", 13.0).color(MUTED)])
                    .size(28.0, 28.0)
                    .center()
                    .radius(8.0)
                    .hover(HOVER)
                    .button(t!("Đóng chi tiết", "Close details"), act(Do::CloseDetail)),
            ]),
            text(t!("Chọn một tiến trình để xem chi tiết.", "Select a process for details."), 13.0, 500).color(MUTED),
        ])
        .gap(10.0)
        .pad(14.0, 12.0, 14.0, 12.0)
        .size(w, h)
        .bg(TILE)
        .radius(14.0);
    };

    let Some(p) = tm.find_proc(active_key) else {
        return col([text(t!("Tiến trình không còn chạy", "Process exited"), 13.0, 500).color(MUTED)])
            .pad(14.0, 12.0, 14.0, 12.0)
            .size(w, h)
            .bg(TILE)
            .radius(14.0);
    };

    let img = match &p.icon {
        Some(pic_data) => pic(pic_data, 22.0, 22.0),
        None => blank(Len::Px(22.0), 22.0),
    };
    let head = row([
        img,
        col([
            ellipsis(p.display_name(), 14.0, 600),
            ellipsis(&p.exe, 12.0, 500).color(MUTED),
        ])
        .gap(1.0)
        .grow(),
        row([icon("f-dismiss", 13.0).color(MUTED)])
            .size(28.0, 28.0)
            .center()
            .radius(8.0)
            .hover(HOVER)
            .button(t!("Đóng chi tiết", "Close details"), act(Do::CloseDetail)),
    ])
    .gap(8.0);

    let mut badge_nodes = Vec::new();
    if p.hung {
        badge_nodes.push(mini_badge(t!("Không phản hồi", "Not responding"), WARN, WARN.alpha(0.18)));
    }
    if p.eco {
        badge_nodes.push(mini_badge(t!("Tiết kiệm", "Saver"), OK, OK.alpha(0.16)));
    }
    if p.elevated {
        badge_nodes.push(mini_badge(t!("Quản trị", "Admin"), WHITE, WHITE.alpha(0.12)));
    }
    if tm.is_handle_leaking(active_key) {
        badge_nodes.push(mini_badge(t!("Số handle tăng liên tục", "Handle count keeps rising"), BAD, BAD.alpha(0.20)));
    }

    let kv = |k: &str, v: String| {
        row([
            text(k, 12.5, 500).color(MUTED),
            space(),
            ellipsis(v, 12.5, 600).justify(Align::End),
        ])
        .gap(8.0)
    };

    let parent_str = match tm.parent_proc(p) {
        Some(par) => format!("{} ({})", par.display_name(), par.pid),
        None if p.ppid > 0 => tf!("PID {} (đã thoát)", "PID {} (exited)", p.ppid),
        None => t!("Không có", "None").into(),
    };
    let disk_io = tf!("Đọc {} · Ghi {}", "Read {} · Write {}",
        rate_text(p.disk_read_bps),
        rate_text(p.disk_write_bps)
    );
    let disk_total = tf!("Tổng đọc {} · ghi {}", "Total read {} · write {}",
        fmt::bytes(p.disk_read_total),
        fmt::bytes(p.disk_write_total)
    );
    let ports_text = if p.ports.is_empty() {
        t!("Không có", "None").into()
    } else {
        p.ports
            .iter()
            .take(8)
            .map(|pp| format!("{} :{}", pp.proto.label(), pp.port))
            .collect::<Vec<_>>()
            .join(", ")
    };

    let (sig_icon, sig_color, sig_text) = match &tm.inspect {
        InspectState::Loading(k) if *k == active_key => ("f-hourglass", MUTED, t!("Đang kiểm tra…", "Checking…").into()),
        InspectState::Ready(info) if info.key == active_key => match &info.signature {
            SigInfo::Signed(who) => ("f-shield-checkmark", OK, tf!("Đã ký: {who}", "Signed by {who}")),
            SigInfo::Unsigned => ("f-warning", WARN, t!("Chưa ký số", "Unsigned").into()),
            SigInfo::Unknown => ("f-info", MUTED, t!("Không đọc được", "Unavailable").into()),
        },
        _ => ("f-info", MUTED, t!("Đang chờ đọc…", "Pending…").into()),
    };

    let cmd_text = match &tm.inspect {
        InspectState::Loading(k) if *k == active_key => t!("Đang đọc dòng lệnh…", "Reading command…").into(),
        InspectState::Ready(info) if info.key == active_key => {
            info.cmdline.clone().unwrap_or_else(|| t!("Không đủ quyền đọc dòng lệnh", "Cannot read command line").into())
        }
        _ => t!("Đang chờ đọc…", "Pending…").into(),
    };

    let short_path = if p.path.is_empty() {
        t!("Không đọc được đường dẫn", "Path unavailable").into()
    } else {
        shorten_home(&p.path, Some(&cx.app.home_dir))
    };

    let block_field = |label: &str, value: String, lines: u32| {
        col([
            text(label, 12.0, 600).color(MUTED),
            Node::new(Kind::Text(value, TextStyle { lines, ..TextStyle::new(12.5, 500) }))
                .color(WHITE.alpha(0.88)),
        ])
        .gap(3.0)
        .pad(8.0, 6.0, 8.0, 6.0)
        .bg(BLACK.alpha(0.24))
        .radius(8.0)
    };

    let mut body_items = Vec::new();
    if !badge_nodes.is_empty() {
        body_items.push(row(badge_nodes).gap(5.0));
    }
    body_items.extend([
        kv("PID", p.pid.to_string()),
        kv(t!("Tiến trình cha", "Parent"), parent_str),
        kv(t!("Thời gian chạy", "Uptime"), proc_uptime(cx.app.unix(), p.started_unix)),
        kv(t!("Số luồng", "Threads"), p.threads.to_string()),
        kv(t!("Số handle", "Handles"), p.handles.to_string()),
        kv(t!("Mức ưu tiên", "Priority"), p.priority.map_or(t!("Không rõ", "Unknown"), ProcPriority::label).into()),
        kv(t!("RAM riêng", "Private RAM"), fmt::bytes(p.ram)),
        kv(t!("Ổ đĩa", "Disk"), disk_io),
        row([text(disk_total, 11.5, 500).color(MUTED)]),
        row([
            icon(sig_icon, 14.0).color(sig_color),
            ellipsis(sig_text, 12.5, 600).color(sig_color).grow(),
        ])
        .gap(6.0)
        .pad(8.0, 6.0, 8.0, 6.0)
        .bg(BLACK.alpha(0.24))
        .radius(8.0),
        block_field(t!("Cổng đang mở", "Open ports"), ports_text, 2),
        block_field(t!("Đường dẫn", "Path"), short_path, 2),
        block_field(t!("Dòng lệnh", "Command line"), cmd_text, 3),
    ]);

    let body = col(body_items)
        .gap(6.0)
        .h(Len::Px((h - 104.0).max(120.0)))
        .scroll()
        .key(Key::at("tm-detail-scroll", active_key.pid), Motion::Jump);

    let can_kill = pilune_core::procs::can_kill_proc(p.pid, tm.self_pid, p.critical, &p.exe);
    let mut actions = Vec::new();
    if can_kill {
        actions.push(
            row([icon("f-error-circle", 13.0).color(BAD), text(t!("Kết thúc", "End"), 12.5, 600).color(BAD)])
                .gap(5.0)
                .h(Len::Px(30.0))
                .pad(9.0, 0.0, 9.0, 0.0)
                .center()
                .bg(BAD.alpha(0.16))
                .hover(BAD.alpha(0.28))
                .radius(8.0)
                .button(t!("Kết thúc", "End"), act(Do::KillSelected)),
        );
    }
    if p.pid > 4 && p.pid != tm.self_pid && !p.critical {
        actions.push(
            row([
                icon("f-leaf-two", 13.0).color(if p.eco { OK } else { MUTED }),
                text(t!("Tiết kiệm", "Saver"), 12.5, 600).color(if p.eco { OK } else { WHITE }),
            ])
            .gap(5.0)
            .h(Len::Px(30.0))
            .pad(9.0, 0.0, 9.0, 0.0)
            .center()
            .bg(if p.eco { OK.alpha(0.18) } else { CHIP })
            .hover(CHIP_HOVER)
            .radius(8.0)
            .button(t!("Tiết kiệm", "Saver"), act(Do::Eco(active_key, !p.eco))),
        );
    }
    if !p.path.is_empty() {
        actions.push(
            row([icon("f-folder-open", 13.0).color(MUTED)])
                .size(30.0, 30.0)
                .center()
                .bg(CHIP)
                .hover(CHIP_HOVER)
                .radius(8.0)
                .button(t!("Mở vị trí file", "Open file location"), act(Do::Reveal(p.path.clone())))
                .tip(t!("Mở vị trí file", "Open file location")),
        );
    }

    col([head, body, row(actions).gap(6.0)])
        .gap(8.0)
        .pad(14.0, 12.0, 14.0, 12.0)
        .size(w, h)
        .bg(TILE)
        .radius(14.0)
        .key(Key::of("tm-detail-panel"), Motion::Jump)
}

// ---- Menu bấm phải (mục nào cũng có icon) ----

pub(super) fn menu_rule() -> N {
    row([blank(Len::Fill(1.0), 1.0).bg(MENU_BORDER)]).pad(6.0, 3.0, 6.0, 3.0)
}

pub(super) fn menu_item(ic: &'static str, label: &str, fg: Color, trailing: Option<&'static str>, action: Action) -> N {
    let mut parts = vec![
        icon(ic, 15.0).color(fg),
        ellipsis(label, 13.0, 500).color(fg).grow(),
    ];
    if let Some(t) = trailing {
        parts.push(icon(t, 12.0).color(MUTED));
    }
    row(parts)
        .gap(9.0)
        .h(Len::Px(30.0))
        .pad(9.0, 0.0, 9.0, 0.0)
        .radius(8.0)
        .hover(WHITE.alpha(0.10))
        .button(label, action)
}

/// Góc trên bên trái của menu: cạnh con trỏ nếu biết, không thì cạnh hàng, luôn nằm gọn trong cửa sổ.
pub(super) fn menu_spot(tm: &TaskMgrState, fallback: (f32, f32), menu: (f32, f32), win: (f32, f32)) -> (f32, f32) {
    let (x, y) = tm.menu_at.unwrap_or(fallback);
    (
        x.clamp(8.0, (win.0 - menu.0 - 16.0).max(8.0)),
        y.clamp(HEAD_H + 8.0, (win.1 - menu.1 - 12.0).max(HEAD_H + 8.0)),
    )
}

fn context_menu_overlay(cx: &Cx, tm: &TaskMgrState, menu: &ContextMenu, win_w: f32, win_h: f32) -> N {
    let Some(p) = tm.find_proc(menu.target) else {
        return blank(Len::Px(0.0), 0.0);
    };
    let key = menu.target;
    let can_kill = pilune_core::procs::can_kill_proc(p.pid, tm.self_pid, p.critical, &p.exe);
    let (tree_targets, _) = tm.kill_tree_targets(key);
    let can_mod = p.pid > 4 && p.pid != tm.self_pid && !p.critical;

    let mut items = Vec::new();
    if can_kill || tm.selected.len() > 1 {
        let label = if tm.selected.len() > 1 {
            tf!("Kết thúc ({})", "End ({})", tm.selected.len())
        } else {
            t!("Kết thúc", "End").into()
        };
        items.push(menu_item("f-error-circle", &label, BAD, None, act(Do::KillSelected)));
    }
    if !tree_targets.is_empty() {
        items.push(menu_item(
            "f-delete",
            &tf!("Kết thúc cả cây ({})", "End tree ({})", tree_targets.len()),
            BAD,
            None,
            act(Do::KillTree(key)),
        ));
    }
    if !items.is_empty() {
        items.push(menu_rule());
    }
    if can_mod {
        items.push(menu_item(
            "f-leaf-two",
            t!("Tiết kiệm", "Saver"),
            if p.eco { OK } else { WHITE },
            p.eco.then_some("f-checkmark"),
            act(Do::Eco(key, !p.eco)),
        ));
        items.push(menu_item(
            "f-gauge",
            t!("Ưu tiên", "Priority"),
            WHITE,
            Some("f-chevron-right"),
            act(Do::ContextSub(Some(ContextSub::Priority))),
        ));
        items.push(menu_rule());
    }
    if !p.path.is_empty() {
        items.push(menu_item(
            "f-folder-open",
            t!("Mở vị trí file", "Open file location"),
            WHITE,
            None,
            act(Do::Reveal(p.path.clone())),
        ));
    }
    items.push(menu_item(
        "f-copy",
        t!("Chép", "Copy"),
        WHITE,
        Some("f-chevron-right"),
        act(Do::ContextSub(Some(ContextSub::Copy))),
    ));
    items.push(menu_item(
        "f-globe",
        t!("Tìm trên web", "Search web"),
        WHITE,
        None,
        act(Do::SearchWeb(key)),
    ));

    let menu_w = 214.0;
    let est_h = (items.len() as f32) * 30.0 + 18.0;
    let (list_top, list_h) = table_list_bounds(win_h, tm.confirm_kill.is_some());
    let vw = tm.virtual_window(list_h);
    let rel_row = menu.anchor_row.saturating_sub(vw.start) as f32;
    let fallback = (SIDE_W + PAD + 140.0, list_top + rel_row * ROW_H + 18.0);
    let (x, y) = menu_spot(tm, fallback, (menu_w, est_h), (win_w, win_h));

    let menu_bg = cx.theme().surface.menu;
    let main_card = col(items)
        .pad(6.0, 6.0, 6.0, 6.0)
        .w(Len::Px(menu_w))
        .bg(menu_bg)
        .radius(12.0);

    let backdrop = blank(Len::Px(win_w), win_h)
        .on(Gesture::Click, act(Do::CloseContextMenu))
        .on(Gesture::Right, act(Do::CloseContextMenu));

    let mut overlay_layers = vec![backdrop, row([main_card]).pad(x, y, 0.0, 0.0)];

    if let Some(sub) = menu.sub {
        let sub_w = 166.0;
        let sub_items: Vec<N> = match sub {
            ContextSub::Priority => ProcPriority::ALL
                .iter()
                .map(|&prio| {
                    let ic = match prio {
                        ProcPriority::Idle => "f-arrow-down",
                        ProcPriority::BelowNormal => "f-chevron-down",
                        ProcPriority::Normal => "f-subtract",
                        ProcPriority::AboveNormal => "f-chevron-up",
                        ProcPriority::High => "f-arrow-up",
                    };
                    let cur = p.priority == Some(prio);
                    menu_item(
                        ic,
                        prio.label(),
                        WHITE,
                        cur.then_some("f-checkmark"),
                        act(Do::Priority(key, prio)),
                    )
                })
                .collect(),
            ContextSub::Copy => vec![
                menu_item("f-text-t", t!("Tên", "Name"), WHITE, None, act(Do::Copy(key, CopyField::Name))),
                menu_item("f-number-symbol", "PID", WHITE, None, act(Do::Copy(key, CopyField::Pid))),
                menu_item("f-folder", t!("Đường dẫn", "Path"), WHITE, None, act(Do::Copy(key, CopyField::Path))),
                menu_item("f-window-console", t!("Dòng lệnh", "Command line"), WHITE, None, act(Do::Copy(key, CopyField::Cmdline))),
            ],
        };
        let sub_h = (sub_items.len() as f32) * 30.0 + 12.0;
        let sub_x = if x + menu_w + 6.0 + sub_w <= win_w - 8.0 {
            x + menu_w + 6.0
        } else {
            (x - sub_w - 6.0).max(8.0)
        };
        let sub_y = (y + 60.0).clamp(HEAD_H + 8.0, (win_h - sub_h - 12.0).max(HEAD_H + 8.0));
        let sub_card = col(sub_items)
            .pad(6.0, 6.0, 6.0, 6.0)
            .w(Len::Px(sub_w))
            .bg(menu_bg)
            .radius(12.0);
        overlay_layers.push(row([sub_card]).pad(sub_x, sub_y, 0.0, 0.0));
    }

    stack(overlay_layers)
        .size(win_w, win_h)
        .key(Key::of("tm-ctx-menu"), Motion::Jump)
        .over()
}

// ---- Trang Hiệu năng ----

fn performance_page(cx: &Cx, tm: &TaskMgrState, content_w: f32, win_h: f32) -> N {
    let inner_w = content_w - PAD * 2.0;
    let body_h = (win_h - HEAD_H - 14.0).max(320.0);
    let left_w = 224.0;
    let right_w = inner_w - left_w - 14.0;

    let left = perf_sidebar(cx, tm, left_w, body_h);
    let right = perf_detail(cx, tm, right_w, body_h);

    row([left, right])
        .gap(14.0)
        .align(Align::Start)
        .pad(PAD, 0.0, PAD, 14.0)
        .w(Len::Px(content_w))
        .h(Len::Px(win_h - HEAD_H))
}

fn perf_sidebar(cx: &Cx, tm: &TaskMgrState, w: f32, h: f32) -> N {
    let accent = cx.theme().accent;
    let p = &tm.perf;

    let mut cards: Vec<N> = Vec::new();
    let card = |target: PerfTarget, ic: &'static str, title: &str, val: String, sub: String, hist: &[f32], peak: f32| {
        let on = tm.perf_target == target;
        let bg = if on { accent.alpha(0.20) } else { TILE2 };
        row([
            col([
                row([icon(ic, 14.0).color(if on { WHITE } else { MUTED }), ellipsis(title, 13.0, 600).grow()]).gap(6.0),
                ellipsis(val, 14.0, 600).color(WHITE),
                ellipsis(sub, 11.5, 500).color(MUTED),
            ])
            .gap(1.0)
            .grow(),
            row([sparkline(accent, hist, peak, 34.0, true)])
                .size(64.0, 38.0)
                .pad(4.0, 2.0, 4.0, 2.0)
                .bg(BLACK.alpha(0.24))
                .radius(8.0),
        ])
        .gap(8.0)
        .w(Len::Px(w))
        .h(Len::Px(64.0))
        .pad(10.0, 8.0, 8.0, 8.0)
        .bg(bg)
        .hover(WHITE.alpha(0.10))
        .radius(12.0)
        .button(title, act(Do::PerfSelect(target)))
    };

    let cpu_hist: Vec<f32> = tm.cpu_hist.iter().copied().collect();
    cards.push(card(
        PerfTarget::Cpu,
        "f-developer-board",
        "CPU",
        format!("{}%", p.cpu.usage),
        ghz_text(p.cpu.mhz),
        &cpu_hist,
        100.0,
    ));

    let ram_hist: Vec<f32> = tm.ram_hist.iter().copied().collect();
    let ram_pct = if p.ram.total > 0 {
        ((p.ram.used as f64 / p.ram.total as f64) * 100.0).round() as u8
    } else {
        tm.summary.ram_pct
    };
    cards.push(card(
        PerfTarget::Ram,
        "f-ram",
        "RAM",
        format!("{ram_pct}%"),
        format!("{}/{}", fmt::bytes(p.ram.used), fmt::bytes(p.ram.total)),
        &ram_hist,
        100.0,
    ));

    for (i, d) in p.disks.iter().enumerate() {
        let hist: Vec<f32> = tm
            .disk_hists
            .get(&d.id)
            .map(|h| h.iter().copied().collect())
            .unwrap_or_default();
        cards.push(card(
            PerfTarget::Disk(i),
            "f-hard-drive",
            &d.name,
            pct1(d.busy),
            rate_text(d.read_bps.saturating_add(d.write_bps)),
            &hist,
            100.0,
        ));
    }

    for (i, n) in p.nets.iter().enumerate() {
        let hist: Vec<f32> = tm
            .net_hists
            .get(&n.luid)
            .map(|h| h.iter().copied().collect())
            .unwrap_or_default();
        let peak = hist.iter().copied().fold(512.0 * 1024.0, f32::max);
        cards.push(card(
            PerfTarget::Net(i),
            "f-wifi-1",
            &n.name,
            format!("↓ {}", rate_text(n.recv_bps)),
            format!("↑ {}", rate_text(n.sent_bps)),
            &hist,
            peak,
        ));
    }

    for (i, g) in p.gpus.iter().enumerate() {
        let hist: Vec<f32> = tm
            .gpu_hists
            .get(i)
            .map(|h| h.iter().copied().collect())
            .unwrap_or_default();
        let sub = match g.temp {
            Some(t) => format!("{t}°C · {}", fmt::bytes(g.mem_used)),
            None => format!("{}/{}", fmt::bytes(g.mem_used), fmt::bytes(g.mem_total)),
        };
        cards.push(card(
            PerfTarget::Gpu(i),
            "f-gpu",
            &format!("GPU {i}"),
            format!("{}%", g.usage),
            sub,
            &hist,
            100.0,
        ));
    }

    col(cards)
        .gap(6.0)
        .w(Len::Px(w))
        .h(Len::Px(h))
        .scroll()
        .key(Key::of("tm-perf-list"), Motion::Jump)
}

fn large_chart(accent: Color, data: &[f32], peak: f32, w: f32, h: f32, top_label: &str) -> N {
    let head_h = 24.0;
    let plot_h = (h - head_h).max(40.0);
    let lines = [0.25f32, 0.50, 0.75].map(|t| {
        row([blank(Len::Fill(1.0), 1.0).bg(WHITE.alpha(0.06))])
            .pad(0.0, head_h + plot_h * t, 0.0, 0.0)
            .w(Len::Px(w))
    });
    let mut layers = vec![blank(Len::Px(w), h).bg(WHITE.alpha(0.04)).radius(12.0)];
    layers.extend(lines);
    layers.push(
        row([sparkline(accent, data, peak, plot_h, true).w(Len::Px(w))])
            .pad(0.0, head_h, 0.0, 0.0)
            .w(Len::Px(w)),
    );
    layers.push(
        row([
            text(t!("60 giây", "60 s"), 11.5, 500).color(MUTED),
            space(),
            text(top_label, 11.5, 500).color(MUTED),
        ])
        .w(Len::Px(w))
        .h(Len::Px(head_h))
        .pad(10.0, 4.0, 10.0, 0.0),
    );
    stack(layers).size(w, h)
}

fn stat_cell(label: &str, value: String, w: f32) -> N {
    col([
        text(label, 12.0, 500).color(MUTED),
        ellipsis(value, 15.0, 600).color(WHITE),
    ])
    .gap(2.0)
    .w(Len::Px(w))
    .pad(12.0, 9.0, 12.0, 9.0)
    .bg(TILE2)
    .radius(10.0)
}

fn stat_grid(items: Vec<(&str, String)>, cols: usize, w: f32) -> N {
    let gap = 8.0;
    let cw = (w - gap * (cols.saturating_sub(1) as f32)) / cols.max(1) as f32;
    let rows: Vec<N> = items
        .chunks(cols.max(1))
        .map(|chunk| {
            row(chunk.iter().map(|(k, v)| stat_cell(k, v.clone(), cw)).collect::<Vec<_>>())
                .gap(gap)
                .w(Len::Px(w))
        })
        .collect();
    col(rows).gap(gap).w(Len::Px(w))
}

fn perf_detail(cx: &Cx, tm: &TaskMgrState, w: f32, h: f32) -> N {
    let accent = cx.theme().accent;
    let chart_h = if h < 460.0 { 96.0 } else { 126.0 };

    let content = match tm.perf_target {
        PerfTarget::Cpu => perf_cpu_body(accent, &tm.perf.cpu, &tm.cpu_hist, w, chart_h),
        PerfTarget::Ram => perf_ram_body(accent, &tm.perf.ram, &tm.ram_hist, w, chart_h),
        PerfTarget::Disk(i) => match tm.perf.disks.get(i) {
            Some(d) => {
                let hist: Vec<f32> = tm.disk_hists.get(&d.id).map(|q| q.iter().copied().collect()).unwrap_or_default();
                perf_disk_body(accent, d, &hist, w, chart_h)
            }
            None => col([text(t!("Không tìm thấy ổ đĩa", "No disks found"), 13.0, 500).color(MUTED)]),
        },
        PerfTarget::Net(i) => match tm.perf.nets.get(i) {
            Some(n) => {
                let hist: Vec<f32> = tm.net_hists.get(&n.luid).map(|q| q.iter().copied().collect()).unwrap_or_default();
                perf_net_body(accent, n, &hist, w, chart_h)
            }
            None => col([text(t!("Không tìm thấy card mạng", "No adapters found"), 13.0, 500).color(MUTED)]),
        },
        PerfTarget::Gpu(i) => match tm.perf.gpus.get(i) {
            Some(g) => {
                let hist: Vec<f32> = tm.gpu_hists.get(i).map(|q| q.iter().copied().collect()).unwrap_or_default();
                perf_gpu_body(accent, i, g, &hist, w, chart_h)
            }
            None => col([text(t!("Không tìm thấy GPU", "No GPU found"), 13.0, 500).color(MUTED)]),
        },
    };

    content
        .w(Len::Px(w))
        .h(Len::Px(h))
        .scroll()
        .key(Key::at("tm-perf-detail", format!("{:?}", tm.perf_target)), Motion::Jump)
}

fn perf_head(title: &str, model: &str, big: String) -> N {
    row([
        col([
            text(title, 18.0, 600),
            ellipsis(model, 13.0, 500).color(MUTED),
        ])
        .gap(2.0)
        .grow(),
        text(big, 22.0, 600).color(WHITE),
    ])
    .gap(10.0)
}

fn perf_cpu_body(
    accent: Color,
    cpu: &CpuPerf,
    hist: &std::collections::VecDeque<f32>,
    w: f32,
    chart_h: f32,
) -> N {
    let data: Vec<f32> = hist.iter().copied().collect();
    let mut kids = vec![
        perf_head("CPU", if cpu.name.is_empty() { t!("Bộ xử lý", "Processor") } else { &cpu.name }, format!("{}%", cpu.usage)),
        large_chart(accent, &data, 100.0, w, chart_h, "100%"),
    ];

    if !cpu.cores.is_empty() {
        let n = cpu.cores.len();
        let cols = if n <= 4 {
            n
        } else if n <= 12 {
            4
        } else if n <= 24 {
            6
        } else {
            8
        };
        let gap = 6.0;
        let cw = (w - gap * (cols - 1) as f32) / cols as f32;
        let e_color = Color::rgb(0x66c2a5);

        let mut head_parts = vec![text(tf!("Từng nhân ({n} luồng)", "Per core ({n} threads)" | "Per core ({n} thread)" if n == 1), 13.0, 600).color(MUTED)];
        if cpu.has_hybrid {
            head_parts.push(space());
            head_parts.push(mini_badge(t!("P · Nhân mạnh", "P · Performance"), accent, accent.alpha(0.18)));
            head_parts.push(mini_badge(t!("E · Nhân tiết kiệm", "E · Efficiency"), e_color, e_color.alpha(0.18)));
        }
        kids.push(row(head_parts).gap(6.0).w(Len::Px(w)));

        let grid_rows: Vec<N> = cpu
            .cores
            .chunks(cols)
            .map(|chunk| {
                let cells: Vec<N> = chunk
                    .iter()
                    .map(|c| {
                        let fill_c = match c.kind {
                            CoreKind::Efficiency => e_color,
                            CoreKind::Performance | CoreKind::Standard => accent,
                        };
                        let tag = match c.kind {
                            CoreKind::Performance => format!("P{}", c.id),
                            CoreKind::Efficiency => format!("E{}", c.id),
                            CoreKind::Standard => format!("#{}", c.id),
                        };
                        col([
                            row([
                                text(tag, 11.0, 600).color(MUTED),
                                space(),
                                text(format!("{}%", c.usage), 11.5, 600).color(WHITE),
                            ]),
                            shape(
                                Shape::Bar {
                                    value: f32::from(c.usage) / 100.0,
                                    color: fill_c,
                                    track: WHITE.alpha(0.10),
                                },
                                Len::Fill(1.0),
                                Len::Px(5.0),
                            ),
                        ])
                        .gap(4.0)
                        .w(Len::Px(cw))
                        .pad(7.0, 6.0, 7.0, 6.0)
                        .bg(TILE2)
                        .radius(8.0)
                    })
                    .collect();
                row(cells).gap(gap).w(Len::Px(w))
            })
            .collect();
        kids.push(col(grid_rows).gap(gap).w(Len::Px(w)));
    }

    let mut stats = vec![
        (t!("Xung nhịp", "Clock", "speed"), ghz_text(cpu.mhz)),
        (t!("Xung cơ sở", "Base clock"), ghz_text(cpu.max_mhz)),
        (t!("Tiến trình", "Processes"), cpu.processes.to_string()),
        (t!("Luồng", "Threads"), cpu.threads.to_string()),
        ("Handle", cpu.handles.to_string()),
        (t!("Thời gian máy chạy", "Uptime"), uptime_text(cpu.uptime_secs)),
    ];
    if let Some(temp) = cpu.temp {
        stats.push((t!("Nhiệt độ", "Temperature"), format!("{temp}°C")));
    }
    kids.push(stat_grid(stats, 3, w));
    col(kids).gap(10.0)
}

fn perf_ram_body(
    accent: Color,
    ram: &RamPerf,
    hist: &std::collections::VecDeque<f32>,
    w: f32,
    chart_h: f32,
) -> N {
    let data: Vec<f32> = hist.iter().copied().collect();
    let pct = if ram.total > 0 {
        ((ram.used as f64 / ram.total as f64) * 100.0).round() as u8
    } else {
        0
    };
    let subtitle = if ram.mem_type.is_empty() {
        fmt::bytes(ram.total)
    } else {
        format!("{} · {}", fmt::bytes(ram.total), ram.mem_type)
    };

    // Thanh phân bố RAM: Đang dùng / Để sẵn / Trống.
    let total_f = ram.total.max(1) as f32;
    let used_w = ((ram.used as f32 / total_f) * w).clamp(0.0, w);
    let standby_w = ((ram.standby as f32 / total_f) * w).clamp(0.0, (w - used_w).max(0.0));
    let free_w = (w - used_w - standby_w).max(0.0);
    let standby_c = Color::rgb(0x6ea8fe).alpha(0.55);
    let free_c = WHITE.alpha(0.10);

    let bar = row([
        blank(Len::Px(used_w), 14.0).bg(accent),
        blank(Len::Px(standby_w), 14.0).bg(standby_c),
        blank(Len::Px(free_w), 14.0).bg(free_c),
    ])
    .w(Len::Px(w))
    .h(Len::Px(14.0))
    .radius(7.0);

    let dot = |c: Color, label: &str, val: u64| {
        row([
            blank(Len::Px(9.0), 9.0).bg(c).radius(4.5),
            text(format!("{label}: {}", fmt::bytes(val)), 12.5, 500).color(MUTED),
        ])
        .gap(6.0)
    };
    let legend = row([
        dot(accent, t!("Đang dùng", "In use"), ram.used),
        dot(standby_c, t!("Để sẵn", "Standby"), ram.standby),
        dot(free_c, t!("Trống", "Free"), ram.free),
    ])
    .gap(16.0);

    let speed = if ram.speed_mts > 0 {
        format!("{} MT/s", ram.speed_mts)
    } else {
        t!("Không rõ", "Unknown").into()
    };
    let slots = if ram.slots_total > 0 {
        tf!("{} / {} khe", "{} / {} slots" | "{} / {} slot" if ram.slots_total == 1, ram.slots_used, ram.slots_total)
    } else {
        t!("Không rõ", "Unknown").into()
    };

    let stats = vec![
        (t!("Đang dùng", "In use"), fmt::bytes(ram.used)),
        (t!("Để sẵn", "Standby"), fmt::bytes(ram.standby)),
        (t!("Còn trống", "Available"), fmt::bytes(ram.free)),
        (t!("Cam kết", "Committed"), format!("{} / {}", fmt::bytes(ram.commit_used), fmt::bytes(ram.commit_limit))),
        (t!("Tốc độ", "Speed"), speed),
        (t!("Số khe", "Slots"), slots),
    ];

    col([
        perf_head(t!("Bộ nhớ (RAM)", "Memory (RAM)"), &subtitle, format!("{pct}%")),
        large_chart(accent, &data, 100.0, w, chart_h, &fmt::bytes(ram.total)),
        col([text(t!("Phân bố bộ nhớ", "Memory layout"), 13.0, 600).color(MUTED), bar, legend]).gap(7.0),
        stat_grid(stats, 3, w),
    ])
    .gap(10.0)
}

fn perf_disk_body(accent: Color, d: &DiskPerf, hist: &[f32], w: f32, chart_h: f32) -> N {
    let sub = if d.letters.is_empty() {
        t!("Ổ đĩa cố định", "Fixed disk").into()
    } else {
        tf!("Phân vùng {}", "Partition {}", d.letters.join(", "))
    };
    let stats = vec![
        (t!("Thời gian hoạt động", "Active time"), pct1(d.busy)),
        (t!("Tốc độ đọc", "Read speed"), rate_text(d.read_bps)),
        (t!("Tốc độ ghi", "Write speed"), rate_text(d.write_bps)),
        (t!("Độ trễ trung bình", "Avg. latency"), format!("{} ms", decimal1(d.latency_ms))),
        (t!("Còn trống", "Available"), fmt::bytes(d.free)),
        (t!("Tổng dung lượng", "Capacity"), fmt::bytes(d.total)),
    ];
    col([
        perf_head(&d.name, &sub, pct1(d.busy)),
        large_chart(accent, hist, 100.0, w, chart_h, "100%"),
        stat_grid(stats, 3, w),
    ])
    .gap(10.0)
}

fn perf_net_body(accent: Color, n: &NetPerf, hist: &[f32], w: f32, chart_h: f32) -> N {
    let raw_peak = hist.iter().copied().fold(512.0 * 1024.0, f32::max);
    let peak = raw_peak * 1.2;
    let dns = if n.dns.is_empty() { t!("Không có", "None").into() } else { n.dns.join(", ") };
    let stats = vec![
        (t!("Tải xuống", "Download"), rate_text(n.recv_bps)),
        (t!("Tải lên", "Upload"), rate_text(n.sent_bps)),
        (t!("Tốc độ kết nối", "Link speed"), link_speed_text(n.link_bps)),
        (t!("Tổng đã nhận", "Received"), fmt::bytes(n.rx_total)),
        (t!("Tổng đã gửi", "Sent"), fmt::bytes(n.tx_total)),
        (t!("Địa chỉ IPv4", "IPv4 address"), if n.ipv4.is_empty() { t!("Không có", "None").into() } else { n.ipv4.clone() }),
        (t!("Cổng mạng", "Gateway"), if n.gateway.is_empty() { t!("Không có", "None").into() } else { n.gateway.clone() }),
        ("DNS", dns),
    ];
    col([
        perf_head(&n.name, &n.desc, rate_text(n.recv_bps.saturating_add(n.sent_bps))),
        large_chart(accent, hist, peak, w, chart_h, &rate_text(peak.round() as u64)),
        stat_grid(stats, 3, w),
    ])
    .gap(10.0)
}

fn perf_gpu_body(accent: Color, idx: usize, g: &GpuPerf, hist: &[f32], w: f32, chart_h: f32) -> N {
    let mut stats = vec![
        (t!("Mức dùng", "Usage"), format!("{}%", g.usage)),
        (t!("Bộ nhớ GPU riêng", "Dedicated GPU RAM"), format!("{} / {}", fmt::bytes(g.mem_used), fmt::bytes(g.mem_total))),
    ];
    if let Some(t) = g.temp {
        stats.push((t!("Nhiệt độ", "Temperature"), format!("{t}°C")));
    }
    col([
        perf_head(&format!("GPU {idx}"), &g.name, format!("{}%", g.usage)),
        large_chart(accent, hist, 100.0, w, chart_h, "100%"),
        stat_grid(stats, 3, w),
    ])
    .gap(10.0)
}
