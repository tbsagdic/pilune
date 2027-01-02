//! Ba trang mở rộng của Trình quản lý tác vụ: Lịch sử, Kết nối và Khởi động.
//! Tái sử dụng chung kiểu vẽ, bảng ảo, thanh cuộn, ô tìm kiếm và menu chuột phải từ `view/taskmgr.rs`.

use pilune_core::{t, tf};
use pilune_core::color::{BAD, BLACK, Color, MUTED, OK, TILE, TILE2, WARN, WHITE};
use pilune_core::data::{Clock, Unix};
use pilune_core::fmt;
use pilune_core::msg::Action;
use pilune_core::procs::can_kill_proc;
use pilune_core::taskmgr::history::{
    HistoryMetric, HistoryRange, HistoryRecord, SampleKind,
};
use pilune_core::taskmgr::{
    ConnContextMenu, ConnEntry, ConnFilter, ConnSortCol, ConnState, DnsLookup, Do, ROW_H,
    SortDir, StartupContextMenu, StartupFilter, StartupItem, TaskMgrState,
};
use pilune_core::widget::time::{date_of, day_number};
use pilune_ui::node::{
    Align, Gesture, Key, Kind, Len, Live, Motion, Node, Shape, TextStyle, col, icon, pic, row,
    shape, space, stack, text,
};

use super::{
    CHIP, CHIP_HOVER, HEAD_H, HOVER, PAD, SCROLLBAR_W, act, confirm_bar, menu_item,
    menu_rule, mini_badge, pct1, rate_text, virtual_scrollbar,
};
use crate::view::cards::blank;
use crate::view::{Cx, ellipsis};

type N = Node<Action>;

// ---- Định dạng mốc giờ địa phương cho trục thời gian Lịch sử ----

fn clock_offset_secs(c: &Clock) -> i64 {
    if c.year == 0 || c.month == 0 || c.day == 0 || c.unix == 0 {
        return 7 * 3_600;
    }
    let local_secs = day_number(c.year, c.month, c.day) * 86_400
        + i64::from(c.hour) * 3_600
        + i64::from(c.minute) * 60;
    let utc_min = c.unix - c.unix.rem_euclid(60);
    let diff = local_secs - utc_min;
    if (-12 * 3_600..=14 * 3_600).contains(&diff) { diff } else { 7 * 3_600 }
}

fn format_local_time(ts: Unix, offset_secs: i64, show_date: bool, cfg: &pilune_core::config::ClockConfig) -> String {
    let local = ts.saturating_add(offset_secs);
    let dn = local.div_euclid(86_400);
    let rem = local.rem_euclid(86_400);
    let time = cfg.hm((rem / 3_600) as u8, (rem % 3_600 / 60) as u8);
    if show_date {
        let (_, mon, day) = date_of(dn);
        let month = fmt::month(mon);
        let wd = fmt::weekday(pilune_core::widget::time::weekday_of(dn));
        tf!("{day:02}/{mon:02} {time}", "{wd}, {month} {day} {time}")
    } else {
        time
    }
}

fn format_gap_duration(mins: u16) -> String {
    if mins == 0 {
        return t!("Vừa ghi nhận", "Just recorded").into();
    }
    if mins < 60 {
        return tf!("{mins} phút", "{mins} min");
    }
    let h = mins / 60;
    let m = mins % 60;
    if m == 0 { tf!("{h} giờ", "{h}h") } else { tf!("{h} giờ {m} phút", "{h}h {m}m") }
}

fn format_metric_total(rec: &HistoryRecord, metric: HistoryMetric) -> String {
    match metric {
        HistoryMetric::Cpu => pct1(f32::from(rec.cpu_x10) / 10.0),
        HistoryMetric::Ram => pct1(f32::from(rec.ram_pct_x10) / 10.0),
        HistoryMetric::Disk => rate_text(u64::from(rec.disk_kbs).saturating_mul(1024)),
        HistoryMetric::Gpu => rec
            .gpu_x10
            .map_or_else(|| t!("Không có", "None").into(), |v| pct1(f32::from(v) / 10.0)),
    }
}

fn format_top_value(metric: HistoryMetric, value: u32) -> String {
    match metric {
        HistoryMetric::Cpu | HistoryMetric::Gpu => pct1(f32::from(value as u16) / 10.0),
        HistoryMetric::Ram => fmt::bytes(u64::from(value).saturating_mul(1024)),
        HistoryMetric::Disk => rate_text(u64::from(value).saturating_mul(1024)),
    }
}

fn segmented<T: Copy + PartialEq>(
    items: &[T],
    active: T,
    seg_w: f32,
    mark_key: &'static str,
    label: fn(T) -> &'static str,
    action: fn(T) -> Do,
) -> N {
    let picked = items.iter().position(|&v| v == active).unwrap_or(0);
    let mark = blank(Len::Px(seg_w), 28.0)
        .bg(WHITE.alpha(0.18))
        .radius(8.0)
        .key(Key::of(mark_key), Motion::Stretch);
    let btns: Vec<N> = items
        .iter()
        .map(|&v| {
            let on = v == active;
            row([text(label(v), 12.5, 600).color(if on { WHITE } else { MUTED })])
                .size(seg_w, 28.0)
                .center()
                .radius(8.0)
                .button(label(v), act(action(v)))
        })
        .collect();
    stack([
        row([mark]).pad(2.0 + picked as f32 * (seg_w + 2.0), 2.0, 0.0, 0.0),
        row(btns).gap(2.0).pad(2.0, 2.0, 2.0, 2.0),
    ])
    .size(seg_w * items.len() as f32 + 2.0 * (items.len().saturating_sub(1) as f32) + 4.0, 32.0)
    .bg(BLACK.alpha(0.30))
    .radius(10.0)
}

fn search_field(
    hint: &str,
    value: &str,
    turn: u32,
    on_change: fn(String) -> Action,
    clear_act: Action,
) -> N {
    let input = Node::new(Kind::Input {
        hint: hint.into(),
        style: TextStyle::new(13.0, 500),
        make: on_change,
        live: Some(Live {
            value: value.to_string(),
            turn,
            typed: on_change,
            nav: |_| None,
        }),
        secret: false,
    })
    .key(Key::of("tm-search"), Motion::Slide)
    .grow()
    .h(Len::Px(30.0))
    .align(Align::Center);

    let mut parts = vec![icon("f-search", 14.0).color(MUTED), input];
    if !value.is_empty() {
        parts.push(
            row([icon("f-dismiss", 13.0).color(MUTED)])
                .size(28.0, 28.0)
                .center()
                .radius(7.0)
                .hover(HOVER)
                .button(t!("Xoá tìm kiếm", "Clear search"), clear_act),
        );
    }
    row(parts)
        .gap(7.0)
        .h(Len::Px(32.0))
        .pad(10.0, 0.0, 4.0, 0.0)
        .bg(BLACK.alpha(0.32))
        .radius(10.0)
        .grow()
}

// ============================================================================
// 1. TRANG LỊCH SỬ
// ============================================================================

pub(super) fn history_page(cx: &Cx, tm: &TaskMgrState, content_w: f32, win_h: f32) -> N {
    let inner_w = content_w - PAD * 2.0;
    let body_h = (win_h - HEAD_H - 12.0).max(320.0);
    let accent = cx.theme().accent;
    let recording_on = cx.app.config.task_manager.history;
    let offset = clock_offset_secs(&cx.app.clock);

    // Thanh công cụ trên cùng: 1 giờ / 24 giờ / 7 ngày / 30 ngày + chú thích Ngủ / Tắt máy.
    let range_seg = segmented(
        &HistoryRange::ALL,
        tm.history_range,
        66.0,
        "tm-hist-range",
        HistoryRange::label,
        Do::HistoryRange,
    );
    let legend_dot = |c: Color, label: &str| {
        row([
            blank(Len::Px(8.0), 8.0).bg(c).radius(4.0),
            text(label, 12.0, 500).color(MUTED),
        ])
        .gap(5.0)
    };
    let mut bar_parts = vec![range_seg, space()];
    if !recording_on {
        bar_parts.push(mini_badge(t!("Đang tắt ghi lịch sử", "History off"), WARN, WARN.alpha(0.16)));
    }
    bar_parts.push(legend_dot(WARN, t!("Máy ngủ", "Asleep")));
    bar_parts.push(legend_dot(BAD, t!("Tắt máy", "Shut down")));
    let top_bar = row(bar_parts).gap(10.0).w(Len::Px(inner_w)).h(Len::Px(34.0));

    let anchor_now = tm
        .history
        .records
        .last()
        .map_or(cx.app.unix(), |r| r.ts.max(cx.app.unix()));
    let slice = tm.history.slice_range(tm.history_range, anchor_now);

    if slice.is_empty() {
        let sub = if recording_on {
            t!("Pilune ghi một mẫu mỗi phút và tự gộp khung 10 phút sau 24 giờ. Sau phút đầu tiên, biểu đồ sẽ hiện ở đây.", "Pilune samples every minute and combines samples into 10-minute intervals after 24 hours. The chart appears after a minute.")
        } else {
            t!("Ghi lịch sử đang tắt trong Cài đặt → Riêng tư. Bật lại mục này để theo dõi CPU, RAM, ổ đĩa và GPU.", "Enable history in Settings → Privacy to track CPU, RAM, disk and GPU.")
        };
        let empty = col([
            icon("f-history", 28.0).color(MUTED),
            text(t!("Chưa có dữ liệu lịch sử", "No history yet"), 15.0, 600).color(WHITE),
            Node::new(Kind::Text(sub.into(), TextStyle { lines: 3, line: 1.4, ..TextStyle::new(13.0, 500) }))
                .color(MUTED)
                .justify(Align::Center)
                .w(Len::Px((inner_w - 80.0).min(460.0))),
        ])
        .gap(8.0)
        .center()
        .size(inner_w, (body_h - 46.0).max(200.0))
        .bg(TILE2)
        .radius(14.0);

        return col([top_bar, empty])
            .gap(10.0)
            .pad(PAD, 0.0, PAD, 10.0)
            .w(Len::Px(content_w))
            .h(Len::Px(win_h - HEAD_H));
    }

    // Chọn bản ghi đang xem chi tiết: ưu tiên `history_selected_ts`, mặc định bản ghi mới nhất.
    let selected = tm
        .history_selected_ts
        .and_then(|ts| slice.iter().copied().find(|r| r.ts == ts))
        .or_else(|| slice.iter().rev().copied().find(|r| r.kind == SampleKind::Normal))
        .unwrap_or_else(|| *slice.last().unwrap());

    let compact = win_h <= 560.0;
    let card_h = if compact { 54.0 } else { 64.0 };
    let chart_h = if compact { 118.0 } else { 154.0 };
    let top_h = (body_h - 34.0 - card_h - chart_h - 30.0).max(168.0);

    // 4 ô số liệu CPU, RAM, Ổ đĩa, GPU đều có đường cong trong khoảng đang chọn.
    let gap = 8.0;
    let tile_w = (inner_w - gap * 3.0) / 4.0;
    let mini_h = if compact { 12.0 } else { 16.0 };
    let normal_series = |m: HistoryMetric| -> Vec<f32> {
        slice
            .iter()
            .filter(|r| r.kind == SampleKind::Normal)
            .map(|r| r.value_for(m))
            .collect()
    };

    let mini_spark = |series: &[f32], peak: f32| -> N {
        let top = peak.max(1.0);
        let pts: Vec<f32> = if series.is_empty() {
            vec![0.0, 0.0]
        } else if series.len() == 1 {
            let y = (series[0] / top).clamp(0.0, 1.0);
            vec![y, y]
        } else {
            series.iter().map(|&v| (v / top).clamp(0.0, 1.0)).collect()
        };
        shape(
            Shape::Line {
                points: pts,
                width: 1.8,
                color: accent,
                area: Some(accent.alpha(0.18)),
            },
            Len::Fill(1.0),
            Len::Px(mini_h),
        )
    };

    let metric_cards: Vec<N> = HistoryMetric::ALL
        .into_iter()
        .map(|m| {
            let active = tm.history_metric == m;
            let series = normal_series(m);
            let peak = match m {
                HistoryMetric::Disk => series.iter().copied().fold(1024.0, f32::max),
                _ => 100.0,
            };
            let val = if selected.kind == SampleKind::Normal {
                format_metric_total(selected, m)
            } else {
                let peak_v = series.iter().copied().fold(0.0f32, f32::max);
                match m {
                    HistoryMetric::Disk => rate_text((peak_v.round() as u64).saturating_mul(1024)),
                    _ => pct1(peak_v),
                }
            };
            let peak_sub = match m {
                HistoryMetric::Disk => {
                    let p = series.iter().copied().fold(0.0f32, f32::max);
                    tf!("Đỉnh {}", "Peak {}", rate_text((p.round() as u64).saturating_mul(1024)))
                }
                _ => {
                    let p = series.iter().copied().fold(0.0f32, f32::max);
                    tf!("Đỉnh {}", "Peak {}", pct1(p))
                }
            };
            col([
                row([
                    text(m.label(), 12.0, 600).color(MUTED),
                    space(),
                    ellipsis(peak_sub, 11.0, 500).color(MUTED),
                ]),
                ellipsis(val, 15.5, 600).color(WHITE),
                mini_spark(&series, peak),
            ])
            .gap(1.0)
            .size(tile_w, card_h)
            .pad(10.0, 6.0, 10.0, 5.0)
            .bg(if active { accent.alpha(0.18) } else { TILE2 })
            .hover(WHITE.alpha(0.10))
            .radius(12.0)
            .button(m.label(), act(Do::HistoryMetric(m)))
        })
        .collect();
    let cards_row = row(metric_cards).gap(gap).w(Len::Px(inner_w)).h(Len::Px(card_h));

    // Biểu đồ lớn tương tác: chia thành tối đa 24 cột bấm >= 30 px để chọn thời điểm không chồng nút.
    let chart = history_interactive_chart(
        accent,
        tm.history_metric,
        tm.history_range,
        &slice,
        selected.ts,
        offset,
        &cx.app.config.clock,
        inner_w,
        chart_h,
    );

    // Bảng 5 app dùng nhiều nhất tại thời điểm đang chọn.
    let top_panel = history_top_panel(accent, tm, selected, offset, &cx.app.config.clock, inner_w, top_h);

    col([top_bar, cards_row, chart, top_panel])
        .gap(10.0)
        .pad(PAD, 0.0, PAD, 10.0)
        .w(Len::Px(content_w))
        .h(Len::Px(win_h - HEAD_H))
}

#[allow(clippy::too_many_arguments)]
fn history_interactive_chart(
    accent: Color,
    metric: HistoryMetric,
    range: HistoryRange,
    slice: &[&HistoryRecord],
    selected_ts: Unix,
    offset_secs: i64,
    cfg: &pilune_core::config::ClockConfig,
    w: f32,
    h: f32,
) -> N {
    let head_h = 24.0;
    let axis_h = 20.0;
    let plot_h = (h - head_h - axis_h).max(52.0);
    let show_date = matches!(range, HistoryRange::Days7 | HistoryRange::Days30);

    let raw_pts: Vec<f32> = slice
        .iter()
        .map(|r| if r.kind == SampleKind::Normal { r.value_for(metric) } else { 0.0 })
        .collect();
    let peak = match metric {
        HistoryMetric::Disk => raw_pts.iter().copied().fold(1024.0, f32::max) * 1.15,
        _ => 100.0,
    };
    let top_label = match metric {
        HistoryMetric::Disk => rate_text((peak.round() as u64).saturating_mul(1024)),
        _ => "100%".into(),
    };
    let norm_pts: Vec<f32> = if raw_pts.len() == 1 {
        let y = (raw_pts[0] / peak).clamp(0.0, 1.0);
        vec![y, y]
    } else {
        raw_pts.iter().map(|&v| (v / peak).clamp(0.0, 1.0)).collect()
    };

    // Chia thành các cột bấm rộng >= 30 px (tối đa 24 cột) phủ đều chiều ngang vùng đồ thị.
    let max_bins = ((w / 30.0).floor() as usize).clamp(1, 24);
    let bins = slice.len().min(max_bins).max(1);
    let bin_w = w / bins as f32;

    let mut slot_nodes = Vec::with_capacity(bins);
    for b in 0..bins {
        let lo = (b * slice.len()) / bins;
        let hi = (((b + 1) * slice.len()) / bins).max(lo + 1).min(slice.len());
        let group = &slice[lo..hi];

        // Ưu tiên chọn bản ghi trùng `selected_ts`, rồi đến marker Ngủ/Tắt, rồi đỉnh lớn nhất trong nhóm.
        let picked = group
            .iter()
            .copied()
            .find(|r| r.ts == selected_ts)
            .or_else(|| group.iter().copied().find(|r| r.kind != SampleKind::Normal))
            .or_else(|| {
                group.iter().copied().max_by(|a, b| {
                    a.value_for(metric)
                        .total_cmp(&b.value_for(metric))
                        .then_with(|| a.ts.cmp(&b.ts))
                })
            })
            .unwrap_or(group[0]);

        let is_sel = group.iter().any(|r| r.ts == selected_ts);
        let has_sleep = group.iter().any(|r| r.kind == SampleKind::Sleep);
        let has_shutdown = group.iter().any(|r| r.kind == SampleKind::Shutdown);

        let mut layers = Vec::new();
        if has_shutdown {
            layers.push(blank(Len::Px(bin_w), plot_h).bg(BAD.alpha(0.14)));
            layers.push(row([blank(Len::Px(bin_w), 3.0).bg(BAD)]).w(Len::Px(bin_w)));
        } else if has_sleep {
            layers.push(blank(Len::Px(bin_w), plot_h).bg(WARN.alpha(0.14)));
            layers.push(row([blank(Len::Px(bin_w), 3.0).bg(WARN)]).w(Len::Px(bin_w)));
        }
        if is_sel {
            layers.push(
                row([blank(Len::Px(2.0), plot_h).bg(accent)])
                    .size(bin_w, plot_h)
                    .justify(Align::Center),
            );
        }
        let tip_time = format_local_time(picked.ts, offset_secs, show_date, cfg);
        let tip = match picked.kind {
            SampleKind::Sleep => tf!("Máy ngủ lúc {tip_time}", "Asleep at {tip_time}"),
            SampleKind::Shutdown => tf!("Tắt máy lúc {tip_time}", "Shutdown at {tip_time}"),
            SampleKind::Normal => {
                format!("{tip_time} · {} {}", metric.label(), format_metric_total(picked, metric))
            }
        };
        let slot = stack(layers)
            .size(bin_w, plot_h)
            .hover(WHITE.alpha(0.07))
            .button(tip.clone(), act(Do::HistoryPick(picked.ts)))
            .tip(tip);
        slot_nodes.push(slot);
    }

    let guides = [0.25f32, 0.50, 0.75].map(|t| {
        col([
            blank(Len::Px(w), plot_h * t),
            blank(Len::Px(w), 1.0).bg(WHITE.alpha(0.06)),
        ])
        .size(w, plot_h)
    });

    let line = shape(
        Shape::Line {
            points: norm_pts,
            width: 2.0,
            color: accent,
            area: Some(accent.alpha(0.16)),
        },
        Len::Px(w),
        Len::Px(plot_h),
    );

    let mut plot_layers: Vec<N> = guides.into_iter().collect();
    plot_layers.push(line);
    plot_layers.push(row(slot_nodes).size(w, plot_h));
    let plot_area = stack(plot_layers).size(w, plot_h);

    let head_row = row([
        text(
            tf!("{} theo {} · Bấm vào mốc để xem 5 app đứng đầu", "{} by {} · Click a point for the top 5 apps", metric.label(), range.label()),
            11.5,
            500,
        )
        .color(MUTED),
        space(),
        text(top_label, 11.5, 500).color(MUTED),
    ])
    .w(Len::Px(w))
    .h(Len::Px(head_h))
    .pad(10.0, 2.0, 10.0, 0.0);

    let t_start = format_local_time(slice.first().unwrap().ts, offset_secs, show_date, cfg);
    let t_mid = format_local_time(slice[slice.len() / 2].ts, offset_secs, show_date, cfg);
    let t_end = format_local_time(slice.last().unwrap().ts, offset_secs, show_date, cfg);
    let axis_row = row([
        text(t_start, 11.0, 500).color(MUTED),
        space(),
        text(t_mid, 11.0, 500).color(MUTED),
        space(),
        text(t_end, 11.0, 500).color(MUTED),
    ])
    .w(Len::Px(w))
    .h(Len::Px(axis_h))
    .pad(10.0, 0.0, 10.0, 0.0);

    col([head_row, plot_area, axis_row])
        .size(w, h)
        .bg(WHITE.alpha(0.04))
        .radius(12.0)
}

fn history_top_panel(
    accent: Color,
    tm: &TaskMgrState,
    rec: &HistoryRecord,
    offset_secs: i64,
    cfg: &pilune_core::config::ClockConfig,
    w: f32,
    h: f32,
) -> N {
    let time_s = format_local_time(rec.ts, offset_secs, true, cfg);
    if rec.kind != SampleKind::Normal {
        let (ic, c, title, desc) = match rec.kind {
            SampleKind::Sleep => (
                "f-sleep",
                WARN,
                tf!("Máy ngủ lúc {time_s} ({})", "Asleep at {time_s} ({})", format_gap_duration(rec.span_mins)),
                t!("Không ghi số liệu ứng dụng trong lúc máy đang ngủ.", "App data is not recorded during sleep."),
            ),
            SampleKind::Shutdown => (
                "f-power",
                BAD,
                tf!("Tắt máy lúc {time_s} ({})", "Shutdown at {time_s} ({})", format_gap_duration(rec.span_mins)),
                t!("Máy tắt hoặc khởi động lại trong khoảng thời gian này.", "The PC shut down or restarted during this time."),
            ),
            SampleKind::Normal => unreachable!(),
        };
        return col([
            row([icon(ic, 16.0).color(c), ellipsis(title, 14.0, 600).color(WHITE).grow()]).gap(8.0),
            text(desc, 13.0, 500).color(MUTED),
        ])
        .gap(8.0)
        .pad(14.0, 12.0, 14.0, 12.0)
        .size(w, h)
        .bg(TILE)
        .radius(12.0);
    }

    let span_note = if rec.span_mins >= 10 {
        tf!(" · Trung bình {} phút", " · {} min average", rec.span_mins)
    } else {
        String::new()
    };
    let gpu_s = rec
        .gpu_x10
        .map_or_else(|| "0%".into(), |v| pct1(f32::from(v) / 10.0));
    let totals = tf!("CPU {} · RAM {} · Ổ đĩa {} · GPU {}", "CPU {} · RAM {} · Disk {} · GPU {}",
        pct1(f32::from(rec.cpu_x10) / 10.0),
        pct1(f32::from(rec.ram_pct_x10) / 10.0),
        rate_text(u64::from(rec.disk_kbs).saturating_mul(1024)),
        gpu_s
    );
    let head = row([
        ellipsis(
            tf!("Top 5 {} lúc {time_s}{span_note}", "Top 5 {} at {time_s}{span_note}", tm.history_metric.label()),
            13.5,
            600,
        )
        .color(WHITE)
        .grow(),
        ellipsis(totals, 12.0, 500).color(MUTED),
    ])
    .gap(10.0);

    let apps = tm.history.top_apps(rec, tm.history_metric);
    let mut rows: Vec<N> = Vec::with_capacity(apps.len().max(1));
    if apps.is_empty() {
        rows.push(
            row([text(t!("Không có ứng dụng nào dùng đáng kể ở thời điểm này", "No significant app activity at this time"), 13.0, 500).color(MUTED)])
                .h(Len::Px(30.0)),
        );
    } else {
        let max_v = apps.iter().map(|a| a.value).max().unwrap_or(1).max(1) as f32;
        let bar_w = (w * 0.28).clamp(110.0, 220.0);
        for (i, a) in apps.iter().enumerate() {
            let ratio = (a.value as f32 / max_v).clamp(0.0, 1.0);
            rows.push(
                row([
                    text(format!("{}", i + 1), 12.0, 600).color(MUTED).w(Len::Px(18.0)),
                    tm.procs.iter()
                        .find(|p| p.display_name() == a.name || p.exe.eq_ignore_ascii_case(&a.name))
                        .and_then(|p| p.icon.as_ref())
                        .or_else(|| pilune_platform::procs::cached_program_icon())
                        .map_or_else(|| blank(Len::Px(18.0), 18.0), |p| pic(p, 18.0, 18.0)),
                    ellipsis(&a.name, 13.0, 500).color(WHITE).grow(),
                    shape(
                        Shape::Bar { value: ratio, color: accent, track: WHITE.alpha(0.10) },
                        Len::Px(bar_w),
                        Len::Px(6.0),
                    ),
                    text(format_top_value(tm.history_metric, a.value), 13.0, 600)
                        .color(WHITE)
                        .w(Len::Px(82.0))
                        .justify(Align::End),
                ])
                .gap(10.0)
                .h(Len::Px(28.0))
                .pad(6.0, 0.0, 6.0, 0.0)
                .bg(if i % 2 == 0 { WHITE.alpha(0.03) } else { BLACK.alpha(0.0) })
                .radius(6.0),
            );
        }
    }

    let list_h = (h - 46.0).max(60.0);
    col([head, col(rows).gap(3.0).h(Len::Px(list_h)).scroll()])
        .gap(8.0)
        .pad(14.0, 11.0, 14.0, 10.0)
        .size(w, h)
        .bg(TILE)
        .radius(12.0)
}

// ============================================================================
// 2. TRANG KẾT NỐI
// ============================================================================

pub(super) fn simple_list_bounds(win_h: f32, has_confirm: bool) -> (f32, f32) {
    let toolbar_h = 34.0;
    let confirm_h = if has_confirm { 40.0 + 10.0 } else { 0.0 };
    let header_h = 30.0;
    let top = HEAD_H + toolbar_h + 10.0 + confirm_h + header_h + 4.0;
    let avail = (win_h - top - 12.0).max(ROW_H * 4.0);
    let rows = (avail / ROW_H).floor().max(4.0);
    (top, rows * ROW_H)
}

pub(super) fn connections_page(cx: &Cx, tm: &TaskMgrState, content_w: f32, win_h: f32) -> N {
    let inner_w = content_w - PAD * 2.0;
    let (_, list_h) = simple_list_bounds(win_h, tm.confirm_kill.is_some());
    let table_w = inner_w;
    let row_w = table_w - SCROLLBAR_W;

    let filter_seg = segmented(
        &ConnFilter::ALL,
        tm.conn_filter,
        82.0,
        "tm-conn-filter",
        ConnFilter::label,
        Do::ConnFilter,
    );
    let search = search_field(
        t!("Tìm cổng, địa chỉ, tên miền hoặc tên app (Ctrl+F)", "Find port, address, domain or app (Ctrl+F)"),
        &tm.conn_query,
        tm.conn_query_turn,
        |s| act(Do::ConnQuery(s)),
        act(Do::ConnClearQuery),
    );
    let toolbar = row([filter_seg, search]).gap(8.0).w(Len::Px(inner_w)).h(Len::Px(34.0));

    let mut kids = vec![toolbar];
    if let Some(conf) = &tm.confirm_kill {
        kids.push(confirm_bar(conf, inner_w));
    }

    let proto_w = 58.0;
    let local_w = 152.0;
    let remote_w = 196.0;
    let state_w = 92.0;

    let sort_btn = |c: ConnSortCol, label: &str, w: Len| {
        let active = tm.conn_sort == c;
        let mut parts = vec![text(label, 12.5, 600).color(if active { WHITE } else { MUTED })];
        if active {
            parts.push(
                icon(
                    if tm.conn_sort_dir == SortDir::Desc { "f-chevron-down" } else { "f-chevron-up" },
                    11.0,
                )
                .color(WHITE),
            );
        }
        row(parts)
            .gap(3.0)
            .w(w)
            .h(Len::Px(30.0))
            .pad(6.0, 0.0, 4.0, 0.0)
            .radius(7.0)
            .hover(HOVER)
            .button(tf!("Xếp theo {label}", "Sort by {label}"), act(Do::ConnSort(c)))
    };

    let header = row([
        sort_btn(ConnSortCol::App, t!("Ứng dụng", "Apps"), Len::Fill(1.0)),
        sort_btn(ConnSortCol::Proto, t!("Loại", "Type"), Len::Px(proto_w)),
        sort_btn(ConnSortCol::Local, t!("Địa chỉ máy", "Local address"), Len::Px(local_w)),
        sort_btn(ConnSortCol::Remote, t!("Địa chỉ bên kia", "Remote address"), Len::Px(remote_w)),
        sort_btn(ConnSortCol::State, t!("Trạng thái", "Status"), Len::Px(state_w)),
    ])
    .gap(2.0)
    .w(Len::Px(row_w))
    .h(Len::Px(30.0))
    .bg(WHITE.alpha(0.04))
    .radius(8.0);

    let vw = tm.page_virtual_window(list_h);
    let visible = tm.conn_rows();
    let accent = cx.theme().accent;

    let mut row_nodes = Vec::with_capacity(vw.end.saturating_sub(vw.start) + 1);
    if !tm.conn_loaded {
        row_nodes.push(
            row([text(t!("Đang đọc kết nối TCP và UDP…", "Loading TCP and UDP…"), 13.0, 500).color(MUTED)])
                .h(Len::Px(ROW_H))
                .pad(10.0, 0.0, 10.0, 0.0),
        );
    } else if visible.is_empty() {
        let msg = if tm.connections.is_empty() {
            t!("Chưa có kết nối nào", "No connections yet")
        } else {
            t!("Không có kết nối phù hợp", "No matching connections")
        };
        row_nodes.push(
            row([text(msg, 13.0, 500).color(MUTED)])
                .h(Len::Px(ROW_H))
                .pad(10.0, 0.0, 10.0, 0.0),
        );
    } else {
        for (i, &ci) in visible[vw.start..vw.end].iter().enumerate() {
            let abs_idx = vw.start + i;
            row_nodes.push(conn_row(
                tm,
                &tm.connections[ci],
                abs_idx,
                row_w,
                proto_w,
                local_w,
                remote_w,
                state_w,
                accent,
            ));
        }
    }

    let list_col = col(row_nodes)
        .w(Len::Px(row_w))
        .h(Len::Px(list_h))
        .scroll()
        .wheel(|steps| act(Do::ScrollSteps(steps)))
        .key(Key::of("tm-conn-vlist"), Motion::Jump);

    let sb = virtual_scrollbar(list_h, vw.thumb_h, vw.thumb_y, vw.max_scroll > 0.0);
    let table = col([
        header,
        row([list_col, sb]).align(Align::Start).w(Len::Px(table_w)).h(Len::Px(list_h)),
    ])
    .gap(2.0)
    .w(Len::Px(table_w));

    kids.push(table);
    col(kids)
        .gap(10.0)
        .pad(PAD, 0.0, PAD, 10.0)
        .w(Len::Px(content_w))
        .h(Len::Px(win_h - HEAD_H))
}

#[allow(clippy::too_many_arguments)]
fn conn_row(
    tm: &TaskMgrState,
    c: &ConnEntry,
    abs_idx: usize,
    row_w: f32,
    proto_w: f32,
    local_w: f32,
    remote_w: f32,
    state_w: f32,
    accent: Color,
) -> N {
    let img = match &c.icon {
        Some(p) => pic(p, 18.0, 18.0),
        None => blank(Len::Px(18.0), 18.0),
    };
    let app_cell = row([
        img,
        ellipsis(&c.app, 13.0, if tm.conn_selected == Some(c.id) { 600 } else { 500 }).grow(),
        text(format!("{}", c.pid), 11.5, 500).color(MUTED),
    ])
    .gap(6.0)
    .grow()
    .h(Len::Px(ROW_H))
    .pad(6.0, 0.0, 4.0, 0.0);

    let proto_cell = row([mini_badge(c.proto.label(), WHITE.alpha(0.86), WHITE.alpha(0.10))])
        .w(Len::Px(proto_w))
        .h(Len::Px(ROW_H))
        .pad(4.0, 0.0, 4.0, 0.0);

    let local_cell = row([ellipsis(c.local_endpoint(), 12.5, 500).color(WHITE)])
        .w(Len::Px(local_w))
        .h(Len::Px(ROW_H))
        .pad(4.0, 0.0, 4.0, 0.0);

    let remote_text = if !c.has_remote() {
        "*".into()
    } else {
        match tm.dns_cache.get(&c.remote_addr) {
            Some(DnsLookup::Resolved(host)) => format!("{host}:{}", c.remote_port),
            Some(DnsLookup::Pending) => tf!("{} (đang tra…)", "{} (lookup…)", c.remote_endpoint()),
            Some(DnsLookup::NotFound) => tf!("{} (không tên)", "{} (unnamed)", c.remote_endpoint()),
            None => c.remote_endpoint(),
        }
    };
    let remote_dim = !c.has_remote();
    let remote_cell = row([ellipsis(remote_text, 12.5, 500).color(if remote_dim { MUTED } else { WHITE })])
        .w(Len::Px(remote_w))
        .h(Len::Px(ROW_H))
        .pad(4.0, 0.0, 4.0, 0.0);

    let (st_fg, st_bg) = match c.state {
        ConnState::Listen | ConnState::Udp => (OK, OK.alpha(0.16)),
        ConnState::Established => (accent, accent.alpha(0.18)),
        _ => (MUTED, WHITE.alpha(0.08)),
    };
    let state_cell = row([mini_badge(c.state.label(), st_fg, st_bg)])
        .w(Len::Px(state_w))
        .h(Len::Px(ROW_H))
        .pad(4.0, 0.0, 4.0, 0.0);

    let bg = if tm.conn_selected == Some(c.id) {
        accent.alpha(0.20)
    } else {
        BLACK.alpha(0.0)
    };

    row([app_cell, proto_cell, local_cell, remote_cell, state_cell])
        .gap(2.0)
        .w(Len::Px(row_w))
        .h(Len::Px(ROW_H))
        .pad(2.0, 0.0, 2.0, 0.0)
        .bg(bg)
        .hover(HOVER)
        .radius(8.0)
        .on(Gesture::Click, act(Do::ConnSelect(c.id)))
        .on(Gesture::Right, act(Do::ConnContextMenu { id: c.id, row_idx: abs_idx }))
        .key(Key::at("tm-conn", c.id), Motion::Jump)
}

pub(super) fn conn_context_menu_overlay(
    cx: &Cx,
    tm: &TaskMgrState,
    menu: &ConnContextMenu,
    win_w: f32,
    win_h: f32,
) -> N {
    let Some(c) = tm.find_conn(menu.id) else {
        return blank(Len::Px(0.0), 0.0);
    };
    let mut items = Vec::new();
    if can_kill_proc(c.pid, tm.self_pid, c.critical, &c.exe) {
        items.push(menu_item(
            "f-error-circle",
            t!("Kết thúc tiến trình", "End process"),
            BAD,
            None,
            act(Do::ConnKill(c.id)),
        ));
        items.push(menu_rule());
    }
    if c.state == ConnState::Listen && c.local_port > 0 {
        items.push(menu_item(
            "f-open",
            &tf!("Mở http://localhost:{}", "Open http://localhost:{}", c.local_port),
            WHITE,
            None,
            act(Do::ConnOpenLocalhost(c.local_port)),
        ));
    }
    items.push(menu_item(
        "f-copy",
        t!("Chép địa chỉ của máy", "Copy local address"),
        WHITE,
        None,
        act(Do::ConnCopyAddr(c.local_endpoint())),
    ));
    if c.has_remote() {
        items.push(menu_item(
            "f-copy",
            t!("Chép địa chỉ bên kia", "Copy remote address"),
            WHITE,
            None,
            act(Do::ConnCopyAddr(c.remote_endpoint())),
        ));
        items.push(menu_item(
            "f-globe",
            t!("Tra tên", "Resolve"),
            WHITE,
            None,
            act(Do::ConnResolve(c.remote_addr.clone())),
        ));
    }

    let menu_w = 236.0;
    let est_h = (items.len() as f32) * 30.0 + 18.0;
    let (list_top, list_h) = simple_list_bounds(win_h, tm.confirm_kill.is_some());
    let vw = tm.page_virtual_window(list_h);
    let rel_row = menu.anchor_row.saturating_sub(vw.start) as f32;
    let fallback = (super::SIDE_W + PAD + 180.0, list_top + rel_row * ROW_H + 18.0);
    let (x, y) = super::menu_spot(tm, fallback, (menu_w, est_h), (win_w, win_h));

    let card = col(items)
        .pad(6.0, 6.0, 6.0, 6.0)
        .w(Len::Px(menu_w))
        .bg(cx.theme().surface.menu)
        .radius(12.0);
    let backdrop = blank(Len::Px(win_w), win_h)
        .on(Gesture::Click, act(Do::CloseContextMenu))
        .on(Gesture::Right, act(Do::CloseContextMenu));

    stack([backdrop, row([card]).pad(x, y, 0.0, 0.0)])
        .size(win_w, win_h)
        .key(Key::of("tm-conn-menu"), Motion::Jump)
        .over()
}

// ============================================================================
// 3. TRANG KHỞI ĐỘNG (chỉ bật tắt và Mở vị trí file, không có nút xoá)
// ============================================================================

pub(super) fn startup_page(cx: &Cx, tm: &TaskMgrState, content_w: f32, win_h: f32) -> N {
    let inner_w = content_w - PAD * 2.0;
    let (_, list_h) = simple_list_bounds(win_h, tm.startup_confirm.is_some());
    let table_w = inner_w;
    let row_w = table_w - SCROLLBAR_W;

    let filter_seg = segmented(
        &StartupFilter::ALL,
        tm.startup_filter,
        78.0,
        "tm-startup-filter",
        StartupFilter::label,
        Do::StartupFilter,
    );
    let search = search_field(
        if inner_w < 640.0 { t!("Tìm…", "Find…") } else { t!("Tìm ứng dụng (Ctrl+F)", "Find app (Ctrl+F)") },
        &tm.startup_query,
        tm.startup_query_turn,
        |s| act(Do::StartupQuery(s)),
        act(Do::StartupClearQuery),
    );
    let refresh = row([icon("f-arrow-clockwise", 15.0).color(WHITE)])
        .size(32.0, 32.0)
        .center()
        .bg(CHIP)
        .hover(CHIP_HOVER)
        .radius(9.0)
        .button(t!("Làm mới", "Refresh"), act(Do::StartupRefresh))
        .tip(t!("Đọc lại danh sách khởi động", "Reload startup list"));

    let mut tools = vec![filter_seg, search];
    let broken: Vec<_> = tm.startup_rows().iter()
        .map(|&i| &tm.startup[i])
        .filter(|s| tm.can_delete_startup(s))
        .map(|s| s.id.clone()).collect();
    let n = broken.len();
    if n > 0 {
        let label = tf!("Xoá mục hỏng ({n})", "Remove broken ({n})");
        let mut parts = vec![icon("f-delete", 15.0).color(BAD)];
        if inner_w >= 640.0 {
            parts.push(text(&label, 12.0, 600).color(WHITE));
        }
        tools.push(row(parts).gap(6.0).h(Len::Px(32.0)).pad(9.0, 0.0, 9.0, 0.0)
            .center().bg(CHIP).hover(CHIP_HOVER).radius(9.0)
            .button(label.clone(), act(Do::StartupDelete(broken))).tip(label));
    }
    tools.push(refresh);
    let toolbar = row(tools)
        .gap(8.0)
        .w(Len::Px(inner_w))
        .h(Len::Px(34.0));

    let src_w = 186.0;
    let status_w = 128.0;
    let open_w = 34.0;

    let header = row([
        row([text(t!("Ứng dụng", "Apps"), 12.5, 600).color(MUTED)])
            .w(Len::Fill(1.0))
            .h(Len::Px(30.0))
            .pad(8.0, 0.0, 4.0, 0.0),
        row([text(t!("Nơi khai báo", "Source"), 12.5, 600).color(MUTED)])
            .w(Len::Px(src_w))
            .h(Len::Px(30.0))
            .pad(4.0, 0.0, 4.0, 0.0),
        row([text(t!("Trạng thái", "Status"), 12.5, 600).color(MUTED)])
            .w(Len::Px(status_w))
            .h(Len::Px(30.0))
            .pad(4.0, 0.0, 4.0, 0.0),
        blank(Len::Px(open_w), 30.0),
    ])
    .gap(2.0)
    .w(Len::Px(row_w))
    .h(Len::Px(30.0))
    .bg(WHITE.alpha(0.04))
    .radius(8.0);

    let vw = tm.page_virtual_window(list_h);
    let visible = tm.startup_rows();
    let _accent = cx.theme().accent;

    let mut row_nodes = Vec::with_capacity(vw.end.saturating_sub(vw.start) + 1);
    if !tm.startup_loaded {
        row_nodes.push(
            row([text(t!("Đang đọc danh sách khởi động cùng Windows…", "Loading startup items…"), 13.0, 500).color(MUTED)])
                .h(Len::Px(ROW_H))
                .pad(10.0, 0.0, 10.0, 0.0),
        );
    } else if visible.is_empty() {
        let msg = if tm.startup.is_empty() {
            t!("Chưa có mục khởi động nào", "No startup items")
        } else {
            t!("Không có mục phù hợp", "No matches")
        };
        row_nodes.push(
            row([text(msg, 13.0, 500).color(MUTED)])
                .h(Len::Px(ROW_H))
                .pad(10.0, 0.0, 10.0, 0.0),
        );
    } else {
        for (i, &si) in visible[vw.start..vw.end].iter().enumerate() {
            let abs_idx = vw.start + i;
            row_nodes.push(startup_row(
                tm,
                &tm.startup[si],
                abs_idx,
                row_w,
                src_w,
                status_w,
                open_w,
            ));
        }
    }

    let list_col = col(row_nodes)
        .w(Len::Px(row_w))
        .h(Len::Px(list_h))
        .scroll()
        .wheel(|steps| act(Do::ScrollSteps(steps)))
        .key(Key::of("tm-startup-vlist"), Motion::Jump);

    let sb = virtual_scrollbar(list_h, vw.thumb_h, vw.thumb_y, vw.max_scroll > 0.0);
    let table = col([
        header,
        row([list_col, sb]).align(Align::Start).w(Len::Px(table_w)).h(Len::Px(list_h)),
    ])
    .gap(2.0)
    .w(Len::Px(table_w));

    let mut parts = vec![toolbar];
    if let Some(ids) = &tm.startup_confirm {
        let n = ids.len();
        let msg = if inner_w < 600.0 {
            tf!("Xoá {n} mục thiếu file?", "Remove broken entries ({n})?")
        } else {
            tf!("Xoá {n} mục khởi động mà file không còn?", "Remove startup entries with missing files ({n})?")
        };
        let button = |label, bg: Color, action| row([text(label, 12.5, 600).color(WHITE)])
            .h(Len::Px(28.0)).pad(12.0, 0.0, 12.0, 0.0).center()
            .bg(bg).hover(bg.alpha(0.85)).radius(8.0).button(label, act(action));
        parts.push(row([
            icon("f-warning", 16.0).color(BAD),
            ellipsis(msg, 13.0, 600).color(WHITE).grow(),
            button(t!("Xoá", "Remove"), BAD, Do::StartupDeleteNow),
            button(t!("Huỷ", "Cancel"), CHIP, Do::StartupDeleteCancel),
        ]).gap(8.0).size(inner_w, 40.0).pad(12.0, 0.0, 10.0, 0.0)
            .bg(BAD.alpha(0.18)).radius(10.0).key(Key::of("tm-startup-confirm"), Motion::Jump));
    }
    parts.push(table);
    col(parts)
        .gap(10.0)
        .pad(PAD, 0.0, PAD, 10.0)
        .w(Len::Px(content_w))
        .h(Len::Px(win_h - HEAD_H))
}

fn startup_row(
    tm: &TaskMgrState,
    s: &StartupItem,
    abs_idx: usize,
    row_w: f32,
    src_w: f32,
    status_w: f32,
    open_w: f32,
) -> N {
    let img = match &s.icon {
        Some(p) => pic(p, 18.0, 18.0),
        None => blank(Len::Px(18.0), 18.0),
    };
    let mut left_parts = vec![img, ellipsis(&s.name, 13.0, 500).grow()];
    if s.missing {
        left_parts.push(mini_badge(t!("File không còn", "Missing file"), WARN, WARN.alpha(0.18)));
    }
    let name_cell = row(left_parts)
        .gap(7.0)
        .grow()
        .h(Len::Px(ROW_H))
        .pad(6.0, 0.0, 4.0, 0.0);

    let mut src_parts = Vec::new();
    if s.needs_admin {
        src_parts.push(icon("f-shield-checkmark", 12.5).color(MUTED));
    }
    src_parts.push(ellipsis(s.source.label(), 12.0, 500).color(MUTED).grow());
    let src_cell = row(src_parts)
        .gap(5.0)
        .w(Len::Px(src_w))
        .h(Len::Px(ROW_H))
        .pad(4.0, 0.0, 4.0, 0.0);

    let busy = tm.startup_busy.contains(&s.id);
    let status_cell = if s.policy_locked {
        row([mini_badge(
            if s.enabled { t!("Bật (chính sách)", "On (policy)") } else { t!("Tắt (chính sách)", "Off (policy)") },
            MUTED,
            WHITE.alpha(0.08),
        )])
        .w(Len::Px(status_w))
        .h(Len::Px(ROW_H))
        .pad(4.0, 0.0, 4.0, 0.0)
    } else {
        let (lbl, fg, bg) = if busy {
            (t!("Đang đổi…", "Changing…"), MUTED, CHIP)
        } else if s.enabled {
            (t!("Đang bật", "On"), OK, OK.alpha(0.18))
        } else {
            (t!("Đang tắt", "Off"), MUTED, CHIP)
        };
        let btn_label = if s.enabled {
            tf!("Tắt {}", "Disable {}", s.name)
        } else {
            tf!("Bật {}", "Enable {}", s.name)
        };
        let btn = row([
            blank(Len::Px(7.0), 7.0)
                .bg(if s.enabled && !busy { OK } else { MUTED })
                .radius(3.5),
            text(lbl, 12.0, 600).color(fg),
        ])
        .gap(6.0)
        .size(116.0, 28.0)
        .center()
        .bg(bg)
        .hover(CHIP_HOVER)
        .radius(8.0)
        .button(btn_label, act(Do::StartupToggle(s.id.clone())))
        .tip(if s.needs_admin {
            t!("Cần quyền quản trị (qua pilune-clean)", "Needs administrator rights (pilune-clean)")
        } else {
            t!("Bật hoặc tắt chạy cùng Windows", "Toggle startup with Windows")
        });
        row([btn])
            .w(Len::Px(status_w))
            .h(Len::Px(ROW_H))
            .pad(4.0, 0.0, 4.0, 0.0)
    };

    let open_cell = if tm.can_delete_startup(s) {
        let label = tf!("Xoá {} khỏi khởi động", "Remove {} from startup", s.name);
        row([icon("f-delete", 15.0).color(BAD)])
            .size(28.0, 28.0).center().radius(7.0).hover(CHIP_HOVER)
            .button(label.clone(), act(Do::StartupDelete(vec![s.id.clone()])))
            .tip(label)
    } else if !s.path.is_empty() && !s.missing {
        row([icon("f-folder-open", 14.0).color(MUTED)])
            .size(28.0, 28.0)
            .center()
            .radius(7.0)
            .hover(CHIP_HOVER)
            .button(tf!("Mở vị trí file {}", "Open location of {}", s.name), act(Do::Reveal(s.path.clone())))
            .tip(t!("Mở vị trí file", "Open file location"))
    } else {
        blank(Len::Px(28.0), 28.0)
    };
    let open_wrap = row([open_cell])
        .w(Len::Px(open_w))
        .h(Len::Px(ROW_H))
        .center();

    row([name_cell, src_cell, status_cell, open_wrap])
        .gap(2.0)
        .w(Len::Px(row_w))
        .h(Len::Px(ROW_H))
        .pad(2.0, 0.0, 2.0, 0.0)
        .hover(HOVER)
        .radius(8.0)
        .on(Gesture::Right, act(Do::StartupContextMenu { row_id: s.row_id, anchor_row: abs_idx }))
        .key(Key::at("tm-start", s.row_id), Motion::Jump)
}

pub(super) fn startup_context_menu_overlay(
    cx: &Cx,
    tm: &TaskMgrState,
    menu: &StartupContextMenu,
    win_w: f32,
    win_h: f32,
) -> N {
    let Some(s) = tm.find_startup_by_row(menu.row_id) else {
        return blank(Len::Px(0.0), 0.0);
    };
    let mut items = Vec::new();
    if !s.policy_locked {
        items.push(menu_item(
            if s.enabled { "f-pause" } else { "f-play" },
            if s.enabled { t!("Tắt khởi động cùng Windows", "Disable startup") } else { t!("Bật khởi động cùng Windows", "Enable startup") },
            WHITE,
            None,
            act(Do::StartupToggle(s.id.clone())),
        ));
    }
    if tm.can_delete_startup(s) {
        items.push(menu_item(
            "f-delete",
            t!("Xoá khỏi khởi động", "Remove from startup"),
            BAD,
            None,
            act(Do::StartupDelete(vec![s.id.clone()])),
        ));
    } else if !s.path.is_empty() && !s.missing {
        items.push(menu_item(
            "f-folder-open",
            t!("Mở vị trí file", "Open file location"),
            WHITE,
            None,
            act(Do::Reveal(s.path.clone())),
        ));
    }
    if items.is_empty() {
        return blank(Len::Px(0.0), 0.0);
    }

    let menu_w = 246.0;
    let est_h = (items.len() as f32) * 30.0 + 16.0;
    let (list_top, list_h) = simple_list_bounds(win_h, tm.startup_confirm.is_some());
    let vw = tm.page_virtual_window(list_h);
    let rel_row = menu.anchor_row.saturating_sub(vw.start) as f32;
    let fallback = (super::SIDE_W + PAD + 180.0, list_top + rel_row * ROW_H + 18.0);
    let (x, y) = super::menu_spot(tm, fallback, (menu_w, est_h), (win_w, win_h));

    let card = col(items)
        .pad(6.0, 6.0, 6.0, 6.0)
        .w(Len::Px(menu_w))
        .bg(cx.theme().surface.menu)
        .radius(12.0);
    let backdrop = blank(Len::Px(win_w), win_h)
        .on(Gesture::Click, act(Do::CloseContextMenu))
        .on(Gesture::Right, act(Do::CloseContextMenu));

    stack([backdrop, row([card]).pad(x, y, 0.0, 0.0)])
        .size(win_w, win_h)
        .key(Key::of("tm-startup-menu"), Motion::Jump)
        .over()
}
