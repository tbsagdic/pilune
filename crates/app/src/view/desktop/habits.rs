//! Desktop faces of the habits widget: the list of today, the last seven days, the last year.
use super::*;
use pilune_core::widget::{
    habits::{self, Do, Habit, action},
    time,
};

fn check(on: bool, side: f32, accent: Color) -> N {
    let fill = Node::new(Kind::Space).size(side, side).radius(side / 2.);
    if on {
        let tick = row([icon("f-checkmark", side * 0.66).color(accent)]).size(side, side).center();
        stack([fill.bg(accent).opacity(0.22), tick]).size(side, side)
    } else {
        let edge = Shape::Ring { radius: side / 2. - 2., width: 2., value: 0., color: accent, track: accent };
        shape(edge, Len::Px(side), Len::Px(side))
    }
}

fn cell(side: f32, color: Color) -> N {
    Node::new(Kind::Space).size(side, side).radius(side * 0.28).bg(color)
}

pub(super) fn body(cx: &Cx, header: N, size: Size, variant: u8) -> N {
    let app = cx.app;
    let [w, h] = size.dimensions().map(|v| v as f32);
    let (small, large) = (size == Size::Small, size == Size::Large);
    let accent = cx.theme().accent_light;
    let day = habits::today(app);
    let sample;
    let data = if !app.saved.desktop.contains_key("habits") && app.saved.widgets.habits.items.is_empty() {
        // The gallery shows what it will look like.
        let names = [t!("Đọc", "Reading"), t!("Viết", "Writing"), t!("Tập trung", "Focus")];
        sample = habits::Kept {
            items: (0i64..).zip(names).map(|(i, name)| Habit {
                id: i as u32, name: name.into(), days: 127, done: (day - 150..=day).filter(|d| (d * d + i * 3) % (5 + i) > 1).collect(),
            }).collect(),
            ..Default::default()
        };
        &sample
    } else {
        &app.saved.widgets.habits
    };
    let (done, total) = data.count(day);
    let header = row([header.grow(), text(format!("{done}/{total}"), 14., 600).color(MUTED)]).gap(6.).h(Len::Px(22.));
    let frame = |content: N| {
        let content = col([content]).grow().justify(if large { Align::Start } else { Align::Center });
        col([header, content]).size(w, h).pad(18., 16., 18., 16.).gap(if large { 16. } else { 6. })
    };
    if data.items.is_empty() {
        return frame(ellipsis(t!("Thêm thói quen", "Add habit"), 14., 500).color(MUTED));
    }
    let mark = |h: &Habit, side: f32, font: f32| {
        let on = h.done.contains(&day);
        let name = ellipsis(&h.name, font, 500).color(if on { MUTED } else { WHITE }).grow();
        row([check(on, side, accent), name]).gap(10.).button(&h.name, action(Do::Toggle(h.id)))
    };
    match variant {
        1 => {
            // Days a habit is not planned for stay faint, so a gap never looks like a miss.
            let tint = |h: &Habit, d: i64| match (h.done.contains(&d), h.due(d)) {
                (true, _) => accent,
                (false, true) => WHITE.alpha(0.2),
                (false, false) => WHITE.alpha(0.06),
            };
            let (side, gap, count) = if small { (14., 5., 5) } else if large { (19., 6., 10) } else { (15., 6., 4) };
            let week = |h: &Habit| row((day - 6..=day).map(|d| cell(side, tint(h, d))).collect::<Vec<_>>()).gap(gap);
            let rows = data.items.iter().take(count).map(|h| {
                if small {
                    return week(h);
                }
                row([ellipsis(&h.name, 14., 500).color(WHITE).grow(), week(h)]).gap(12.).h(Len::Px(side + 4.))
            });
            frame(col(rows.collect::<Vec<_>>()).gap(if large { 4. } else { 6. }))
        }
        2 => {
            let (weeks, gap, rows) = if small { (13, 1.9, 1) } else if large { (21, 2.3, 2) } else { (34, 1.7, 1) };
            let side = (w - 36. + gap) / weeks as f32 - gap;
            let monday = day - i64::from(time::weekday_of(day));
            let year = |r: i64| {
                let first = monday - 7 * (weeks * (rows - r) - 1);
                row((0..weeks).map(|w| {
                    col((0..7).map(|i| {
                        let d = first + w * 7 + i;
                        if d > day {
                            return Node::new(Kind::Space).size(side, side);
                        }
                        let (n, total) = data.count(d);
                        let share = n as f32 / total.max(1) as f32;
                        if n == 0 {
                            return cell(side, WHITE.alpha(0.12));
                        }
                        // The opacity sits on the node, so a chosen accent still reaches every cell.
                        cell(side, accent).opacity(0.3 + 0.7 * share)
                    }).collect::<Vec<_>>()).gap(gap)
                }).collect::<Vec<_>>()).gap(gap)
            };
            let mut parts: Vec<N> = (0..rows).map(year).collect();
            if large && let Some(best) = data.items.iter().max_by_key(|h| h.streak(day)) {
                parts.push(row([
                    icon("f-flash", 18.).color(accent),
                    ellipsis(&best.name, 15., 600).grow(),
                    text(habits::streak_label(best, day), 14., 500).color(MUTED),
                ]).gap(8.));
            }
            frame(col(parts).gap(14.))
        }
        _ => {
            let due = || data.items.iter().filter(|h| h.due(day));
            if small {
                let value = done as f32 / total.max(1) as f32;
                let next = due().find(|h| !h.done.contains(&day));
                let ring = everyday::ring(value, 84., accent, &format!("{done}/{total}"));
                let foot = next.map_or_else(|| ellipsis(t!("Xong", "Done"), 14., 600).color(MUTED), |h| mark(h, 18., 14.));
                return col([ring, foot.max_w(w - 28.)]).size(w, h).gap(10.).center().align(Align::Center);
            }
            // What is left comes first; finished habits stay below so a wrong tap can be undone.
            let mut list: Vec<&Habit> = due().collect();
            list.sort_by_key(|h| h.done.contains(&day));
            let rows = list.into_iter().take(if large { 8 } else { 3 }).map(|h| {
                if !large {
                    return mark(h, 20., 15.).h(Len::Px(31.));
                }
                row([mark(h, 22., 16.).grow(), text(habits::streak_label(h, day), 13., 500).color(MUTED)]).gap(8.).h(Len::Px(32.))
            });
            frame(col(rows.collect::<Vec<_>>()).gap(if large { 2. } else { 1. }))
        }
    }
}
