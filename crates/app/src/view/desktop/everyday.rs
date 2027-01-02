//! Size-specific layouts shared by the desktop and the gallery.
use super::*;

fn caption(s: &str) -> N {
    ellipsis(s, 14., 500).color(MUTED)
}

pub(super) fn ring(value: f32, side: f32, color: Color, label: &str) -> N {
    let width = (side * 0.0625).min(12.);
    let arc =
        Shape::Ring { radius: (side - width) / 2. - 1., width, value: value.clamp(0., 1.), color, track: WHITE.alpha(0.16) };
    let font = side * (1.25 / label.chars().count().max(1) as f32).min(0.28);
    let inner = row([text(label, font, 600)]).size(side, side).center();
    stack([shape(arc, Len::Px(side), Len::Px(side)), inner]).size(side, side)
}

pub(super) fn body(cx: &Cx, id: WidgetId, size: Size, variant: u8) -> N {
    let app = cx.app;
    let [w, h] = size.dimensions().map(|v| v as f32);
    let small = size == Size::Small;
    let large = size == Size::Large;
    let accent = cx.theme().accent_light;
    let center = |n| col([n]).size(w, h).pad(14., 10., 14., 10.).center();
    let empty = |label: &str| {
        center(col([super::super::widget::badge(cx, id, 28.), wrapped(label, 14., 2).color(MUTED)]).gap(12.).align(Align::Center))
    };
    let pair = |a: N, b: N| {
        if size == Size::Medium {
            col([row([a, b.grow()]).gap(20.).align(Align::Center)]).size(w, h).pad(18., 10., 18., 10.).center()
        } else {
            center(col([a, b]).gap(if large { 20. } else { 6. }).align(Align::Center))
        }
    };
    let gauge = |s: &str, v| {
        if variant == 1 {
            ring(
                v,
                if large {
                    224.
                } else if small {
                    104.
                } else {
                    130.
                },
                accent,
                s,
            )
        } else {
            let width = if large {
                306.
            } else if small {
                134.
            } else {
                180.
            };
            let font = (width / (s.chars().count().max(1) as f32 * 0.63)).min(if large { 96. } else { 62. });
            col([
                text(s, font, 600),
                shape(Shape::Bar { value: v, color: accent, track: WHITE.alpha(0.15) }, Len::Px(width), Len::Px(5.)),
            ])
            .gap(8.)
            .align(Align::Center)
        }
    };
    let name = app.cluster_name(id);
    match id {
        "battery" => {
            let Some(b) = &app.battery else {
                return empty(t!("Không có pin", "No battery"));
            };
            let value = gauge(&format!("{}%", b.percent), b.percent as f32 / 100.);
            if small {
                return pair(value, caption(if b.charging { t!("Đang sạc", "Charging") } else { name }));
            }
            let face = app.face(id).unwrap_or_default();
            let note = match face.card.first() {
                Some(Block::Hero(hero)) => hero.note.as_str(),
                _ if b.charging => t!("Đang sạc", "Charging"),
                _ => t!("đang dùng pin", "on battery"),
            };
            pair(value, col([caption(name), wrapped(note, 16., 2)]).gap(4.))
        }
        "timer" | "focus" => {
            let focus = id == "focus";
            let timer = app.saved.timer.as_ref().filter(|t| (t.kind == TimerKind::Focus) == focus);
            let time = timer.map_or_else(
                || if focus { "25:00" } else { "05:00" }.into(),
                |t| panel::fmt_mmss(t.ends_at.saturating_sub(app.unix()).clamp(0, i64::from(t.total)) as u32),
            );
            let left = timer.map_or(1., |t| (t.ends_at.saturating_sub(app.unix()) as f32 / t.total.max(1) as f32).clamp(0., 1.));
            let kind = if focus { TimerKind::Focus } else { TimerKind::Timer };
            let control = |glyph, label: &str, action| {
                row([icon(glyph, 16.), ellipsis(label, 14., 600)])
                    .gap(6.)
                    .center()
                    .pad(10., 0., 10., 0.)
                    .h(Len::Px(30.))
                    .radius(15.)
                    .bg(WHITE.alpha(0.13))
                    .hover(WHITE.alpha(0.24))
                    .button(label, action)
            };
            let controls = if timer.is_some() {
                control("f-dismiss", t!("Dừng", "Stop"), Action::StopTimer)
            } else if small {
                control("f-play", t!("Bắt đầu", "Start"), Action::StartTimer(kind, if focus { 25 } else { 5 }))
            } else {
                let choices = if focus { [15, 25, 50] } else { [5, 10, 25] };
                let buttons =
                    choices.map(|m| control("f-play", &format!("{m} {}", t!("phút", "min")), Action::StartTimer(kind, m)));
                if large { row(buttons).gap(6.) } else { col(buttons).gap(8.).align(Align::Center) }
            };
            pair(gauge(&time, left), controls)
        }
        "device_batteries" | "world_clock" | "progress" if id != "progress" || variant == 0 => {
            if large && id == "world_clock" && variant == 0 {
                let mut cities = vec![caption(name)];
                for city in &app.config.world_clock.places {
                    let Some(((h, m), note)) = time::city_now(app, city) else { continue };
                    let city = col([ellipsis(time::zones::display_name(city), 17., 600), caption(&note)]).grow();
                    cities.push(row([city, text(app.config.clock.hm(h, m), if app.config.clock.twelve_hour { 26. } else { 32. }, 600)]).gap(8.).h(Len::Px(45.)));
                    if cities.len() == 6 {
                        break;
                    }
                }
                if cities.len() == 1 {
                    return empty(t!("Thêm thành phố", "Add city"));
                }
                return col(cities).size(w, h).pad(18., 18., 18., 18.).gap(12.);
            }
            let mut items = vec![];
            let side = if small {
                110.
            } else if large {
                118.
            } else {
                84.
            };
            let limit = if small {
                1
            } else if large {
                4
            } else if id == "world_clock" {
                2
            } else {
                3
            };
            let item = |n, label: &str| col([n, caption(label)]).gap(7.).align(Align::Center).grow();
            if id == "world_clock" {
                for city in &app.config.world_clock.places {
                    let Some(((hour, minute), _)) = time::city_now(app, city) else {
                        continue;
                    };
                    let face = if variant == 1 {
                        super::super::widget::clock(cx, hour, minute, true).shrink(side / 150.)
                    } else {
                        text(app.config.clock.hm(hour, minute), if app.config.clock.twelve_hour { 26. } else if large || small { 40. } else { 32. }, 600)
                    };
                    items.push(item(face, time::zones::display_name(city)));
                    if items.len() == limit {
                        break;
                    }
                }
                if items.is_empty() {
                    return empty(t!("Thêm thành phố", "Add city"));
                }
            } else if id == "progress" {
                if let Some(Block::Lines(lines)) = app.face(id).unwrap_or_default().card.first() {
                    for line in lines.iter().take(limit) {
                        if let widget::Track::Under(v) = line.track {
                            items.push(item(ring(v, side, accent, &format!("{}%", (v * 100.) as u32)), &line.title));
                        }
                    }
                }
            } else {
                let devices = machine::device_batteries(app);
                for d in &devices {
                    // Some devices only tell a rough level.
                    let (label, part) = match (d.percent, d.level) {
                        (Some(v), _) => (format!("{v}%"), v as f32 / 100.),
                        (None, Some(level)) => (level.short_label().into(), level.fill()),
                        _ => continue,
                    };
                    let n = if variant == 1 {
                        ring(part, side, accent, &label)
                    } else {
                        let size = match (d.percent, small || large) {
                            (Some(_), true) => 42.,
                            (Some(_), false) => 30.,
                            (None, _) => 24.,
                        };
                        col([
                            icon(machine::device_icon(d.kind), 24.).color(accent),
                            text(label, size, 600),
                        ])
                        .gap(6.)
                        .align(Align::Center)
                    };
                    items.push(item(n, &d.name));
                    if items.len() == limit {
                        break;
                    }
                }
                if items.is_empty() {
                    // The bar says why there is no reading, such as a mouse that sleeps.
                    let why = app.face(id).into_iter().flat_map(|f| f.chip).find_map(|b| match b {
                        widget::Bit::Text(why, _) => Some(why),
                        _ => None,
                    });
                    return match (devices.first(), why) {
                        (Some(d), Some(why)) => empty(&format!("{}: {why}", d.name)),
                        _ => empty(t!("Không có thiết bị", "No devices")),
                    };
                }
            }
            if large && items.len() > 2 {
                let last = items.split_off(2);
                center(col([row(items).gap(10.), row(last).gap(10.)]).gap(12.))
            } else {
                center(row(items).gap(8.))
            }
        }
        "progress" => {
            let c = app.clock;
            if c.month == 0 {
                return empty(name);
            }
            let first = time::day_number(c.year, 1, 1);
            let elapsed = time::day_number(c.year, c.month, c.day) - first;
            let count = time::day_number(c.year + 1, 1, 1) - first;
            let cols = if small {
                21
            } else if large {
                20
            } else {
                31
            };
            let pitch: f32 = if small {
                5.5
            } else if large {
                14.5
            } else {
                8.
            };
            let total = count as u16;
            let dots = shape(
                Shape::Dots {
                    columns: cols,
                    total,
                    elapsed: elapsed as u16,
                    color: accent,
                    today: WHITE,
                    track: WHITE.alpha(0.19),
                },
                Len::Px(f32::from(cols) * pitch),
                Len::Px(f32::from(total.div_ceil(cols)) * pitch),
            );
            let title = row([text(c.year.to_string(), 17., 600), caption(&format!("{}%", elapsed * 100 / count))]).gap(14.);
            center(col([title, dots]).gap(10.).align(Align::Center))
        }
        "countdown" => {
            let face = app.face(id).unwrap_or_default();
            if variant == 1
                && let Some(Block::Lines(lines)) = face.card.iter().find(|b| matches!(b, Block::Lines(_)))
            {
                let list = lines
                    .iter()
                    .take(if large {
                        5
                    } else if small {
                        2
                    } else {
                        3
                    })
                    .map(|line| {
                        let value = ellipsis(&line.value, 15., 600).color(accent);
                        if small {
                            col([ellipsis(&line.title, 14., 600), value])
                        } else {
                            row([col([ellipsis(&line.title, 15., 600), caption(&line.sub)]).grow(), value]).gap(8.)
                        }
                    })
                    .collect::<Vec<_>>();
                return center(col(list).gap(if large { 16. } else { 6. }).w(Len::Px(w - 36.)));
            }
            let Some(Block::Hero(hero)) = face.card.first() else {
                return empty(name);
            };
            let font = (if small { 130. } else { 180. } / (hero.value.chars().count().max(1) as f32 * 0.65)).min(if large {
                92.
            } else {
                50.
            });
            pair(
                col([ellipsis(&hero.value, font, 600).color(accent), caption(&hero.unit)]).align(Align::Center),
                wrapped(&hero.note, 15., 2),
            )
        }
        "calendar" if variant == 1 => {
            let face = app.face(id).unwrap_or_default();
            let Some(Block::Month(m)) = face.card.first() else {
                return empty(name);
            };
            let height = if large { 38. } else { 16. };
            let cell = |s: &str, color, today| {
                let n = row([text(s, if large { 15. } else { 11. }, 500).color(color)])
                    .size(if large { height } else { 18. }, height)
                    .center();
                row([if today { n.bg(accent).radius(height / 2.) } else { n }]).grow().center()
            };
            let arrow = |glyph, label: &str, action| {
                row([icon(glyph, 14.)]).size(28., 28.).center().radius(14.).hover(WHITE.alpha(0.16)).button(label, action)
            };
            let mut rows = vec![
                row([
                    arrow("f-chevron-left", t!("Tháng trước", "Previous month"), m.back.clone()),
                    row([ellipsis(&m.title, if small { 11. } else { 17. }, 600)]).center().grow(),
                    arrow("f-chevron-right", t!("Tháng sau", "Next month"), m.next.clone()),
                ])
                .h(Len::Px(28.)),
            ];
            rows.push(row(app.config.calendar.week_start.names().map(|s| cell(s, MUTED, false))));
            rows.extend(m.days.chunks(7).map(|week| {
                row(week
                    .iter()
                    .map(|d| {
                        cell(
                            &d.day.to_string(),
                            if d.today {
                                BLACK
                            } else if d.dim {
                                WHITE.alpha(0.38)
                            } else {
                                WHITE
                            },
                            d.today,
                        )
                    })
                    .collect::<Vec<_>>())
            }));
            center(col(rows).w(Len::Px(w - 28.)))
        }
        "calendar" => {
            let c = app.clock;
            if c.month == 0 {
                return empty(name);
            }
            let day = col([text(c.day.to_string(), 58., 600).color(accent), caption(&app.bar_date())]).align(Align::Center);
            if small && variant == 0 {
                return center(day);
            }
            let events = days::merged_events(app);
            let dn = time::day_number(c.year, c.month, c.day);
            let mut next = vec![];
            let limit = if large { if variant == 0 { 4 } else { 6 } } else { 2 };
            for offset in 0..if variant == 0 { 1 } else { 7 } {
                for e in days::events_on_day(&events, dn + offset) {
                    if offset == 0 && !e.all_day && e.start_hm < (c.hour, c.minute) {
                        continue;
                    }
                    let (_, m, d) = time::date_of(dn + offset);
                    let date = if offset == 0 { t!("Hôm nay", "Today").into() } else { pilune_core::fmt::month_day(m, d) };
                    let at = if e.all_day { date } else { format!("{date}  {}", app.config.clock.hm(e.start_hm.0, e.start_hm.1)) };
                    let mut item = col([ellipsis(at, 13., 600).color(accent), ellipsis(&e.title, 15., 600)]);
                    if let Some(key) = e.remote.and_then(|ev| ev.detail_key()) {
                        item = item.hover(WHITE.alpha(0.08)).button(&e.title, Action::EventDetails { key, reminder: false });
                    }
                    next.push(item);
                    if next.len() == limit {
                        break;
                    }
                }
                if next.len() == limit {
                    break;
                }
            }
            if next.is_empty() {
                next.push(caption(t!("Không có sự kiện", "No events")))
            }
            let agenda = col(next).gap(10.);
            if large {
                let title = if variant == 0 {
                    col([text(c.day.to_string(), 76., 600).color(accent), caption(&app.bar_date())])
                } else {
                    caption(name)
                };
                return col([title, agenda]).size(w, h).pad(18., 18., 18., 18.).gap(16.);
            }
            if variant == 0 {
                pair(day.align(Align::Start), agenda.align(Align::Center))
            } else {
                center(col([caption(name), agenda]).gap(10.).w(Len::Px(w - 36.)))
            }
        }
        "weather" => {
            let Some(data) = online::home_weather(app) else {
                return empty(name);
            };
            let city = row([icon(data.icon, 21.).color(accent), caption(&data.city).grow()]).gap(6.);
            if large && variant != 3 {
                return large_weather(cx, city, &data, variant);
            }
            let now = col([text(&data.temp, 46., 600), caption(data.condition)]).align(Align::Center);
            let forecast = |at: &str, glyph, temp: &str| {
                if small {
                    row([ellipsis(at, 13., 500).grow(), icon(glyph, 18.).color(accent), text(temp, 13., 600)]).gap(5.)
                } else {
                    col([caption(at), icon(glyph, if large { 32. } else { 24. }).color(accent), text(temp, 15., 600)])
                        .gap(6.)
                        .align(Align::Center)
                        .grow()
                }
            };
            let details = match variant {
                3 => {
                    let sun = app.face("sun").unwrap_or_default();
                    let [Block::Hero(widget::Hero { mark: widget::Mark::Arc(v), .. }), Block::Tiles(times), ..] =
                        sun.card.as_slice()
                    else {
                        return empty(name);
                    };
                    if !small
                        && let [rise, set, ..] = times.as_slice()
                        && let Block::Hero(hero) = &sun.card[0]
                    {
                        let end = |t: &widget::Tile| col([text(&t.value, 16., 600), caption(&t.label)]).align(Align::Center);
                        let note = col([wrapped(&hero.note, 14., 2)]).center().grow();
                        let labels = row([end(rise), note, end(set)]).gap(6.).w(Len::Px(308.));
                        let arc = super::super::widget::sun_arc(cx, *v, 128., if large { 128. } else { 48. });
                        let mut rows = vec![city];
                        if large && let Some(length) = times.get(2) {
                            rows.push(col([caption(&length.label), ellipsis(&length.value, 32., 600)]).gap(2.));
                        }
                        rows.push(col([arc, labels]).gap(6.).align(Align::Center));
                        return col(rows).size(w, h).pad(18., 14., 18., 14.).justify(Align::Between);
                    }
                    let times = row(times
                        .iter()
                        .take(2)
                        .map(|t| {
                            col([text(&t.value, 15., 600), ellipsis(&t.label, 12., 500).color(MUTED)])
                                .w(Len::Px(62.))
                                .align(Align::Center)
                        })
                        .collect::<Vec<_>>())
                    .gap(4.);
                    col([super::super::widget::arc(cx, *v).shrink(if large { 2.2 } else { 1. }), times])
                        .gap(5.)
                        .align(Align::Center)
                }
                0 if small => now.clone(),
                _ => {
                    let mut cells = vec![];
                    if variant == 2 {
                        use online::weather::{day_title, local_day, wmo_icon};
                        if let Some(rep) = &app.widgets.online.weather
                            && let Some(fc) = &rep.forecast
                        {
                            let today = local_day(app.unix(), rep.utc_offset);
                            for d in fc.daily.iter().filter(|d| local_day(d.time, rep.utc_offset) > today).take(if small {
                                3
                            } else {
                                4
                            }) {
                                cells.push(forecast(
                                    day_title(d.time, today, rep.utc_offset),
                                    wmo_icon(d.code, true),
                                    &format!("{:.0}°/{:.0}°", d.temp_min, d.temp_max),
                                ));
                            }
                        }
                    } else {
                        for (at, glyph, temp) in data.next_hours.iter().take(if small || variant == 0 { 3 } else { 4 }) {
                            cells.push(forecast(at, glyph, temp));
                        }
                    }
                    if cells.is_empty() {
                        caption(t!("Mở để xem", "Open to view"))
                    } else if small {
                        col(cells).gap(10.)
                    } else {
                        row(cells).gap(4.)
                    }
                }
            };
            let body = if variant == 0 && !small { row([now.w(Len::Px(116.)), details.grow()]).gap(10.) } else { details };
            center(col([city, body]).w(Len::Px(w - 36.)).gap(if large { 24. } else { 11. }).align(Align::Center))
        }
        _ => empty(name),
    }
}
fn large_weather(cx: &Cx, city: N, data: &online::HomeWeather, variant: u8) -> N {
    use online::weather::{day_title, local_day, wmo_icon};
    let accent = cx.theme().accent_light;
    let report = cx.app.widgets.online.weather.as_ref().unwrap();
    let fc = report.forecast.as_ref().unwrap();
    let today = local_day(cx.app.unix(), report.utc_offset);
    let mut rows = vec![city];
    let degree = |v: f32| text(format!("{v:.0}°"), 16., 600);
    match variant {
        1 => {
            let hours = fc.hourly.iter().filter(|h| h.time > cx.app.unix()).take(5).collect::<Vec<_>>();
            if hours.len() >= 2 {
                let min = hours.iter().map(|h| h.temp).fold(f32::INFINITY, f32::min);
                let max = hours.iter().map(|h| h.temp).fold(f32::NEG_INFINITY, f32::max);
                let n = hours.len() as f32;
                let cells = hours
                    .iter()
                    .map(|h| {
                        let hour = (h.time + i64::from(report.utc_offset)).rem_euclid(86400) / 3600;
                        col([caption(&online::weather::hour_label(cx.app, hour as u8)), icon(wmo_icon(h.code, h.is_day), 30.)])
                            .align(Align::Center)
                            .gap(12.)
                            .grow()
                    })
                    .collect::<Vec<_>>();
                rows.push(row(cells));
                let values = hours.iter().map(|h| (h.temp - min + 1.) / (max - min + 2.)).collect::<Vec<_>>();
                let mut points = vec![];
                for p in values.windows(2) {
                    for j in 0..12 {
                        let t = j as f32 / 12.;
                        points.push(p[0] + (p[1] - p[0]) * t * t * (3. - 2. * t));
                    }
                }
                points.push(*values.last().unwrap());
                let line = shape(
                    Shape::Line { points, width: 2.5, color: accent, area: Some(accent.alpha(0.10)) },
                    Len::Px(308. - 308. / n),
                    Len::Px(112.),
                );
                rows.push(row([line]).w(Len::Px(308.)).center());
                rows.push(row(hours.iter().map(|h| row([degree(h.temp)]).grow().center()).collect::<Vec<_>>()));
            }
        }
        2 => {
            let days = fc.daily.iter().filter(|d| local_day(d.time, report.utc_offset) > today).take(6).collect::<Vec<_>>();
            let min = days.iter().map(|d| d.temp_min).fold(f32::INFINITY, f32::min);
            let max = days.iter().map(|d| d.temp_max).fold(f32::NEG_INFINITY, f32::max);
            let scale = 96. / (max - min).max(1.);
            for d in days {
                let track = Node::new(Kind::Space).size(102., 6.).radius(3.).bg(WHITE.alpha(0.14));
                let bar = Node::new(Kind::Space).size(6. + (d.temp_max - d.temp_min).max(0.) * scale, 6.).radius(3.).bg(accent);
                let range = stack([track, row([bar]).pad((d.temp_min - min) * scale, 0., 0., 0.)]).size(102., 6.);
                rows.push(
                    row([
                        caption(day_title(d.time, today, report.utc_offset)).grow(),
                        icon(wmo_icon(d.code, true), 24.),
                        row([degree(d.temp_min)]).w(Len::Px(40.)).center(),
                        range,
                        row([degree(d.temp_max)]).w(Len::Px(40.)).center(),
                    ])
                    .gap(6.)
                    .h(Len::Px(30.)),
                );
            }
        }
        _ => {
            let temp = col([text(&data.temp, 92., 600), ellipsis(data.condition, 20., 600)]).gap(2.);
            rows.push(row([temp.grow(), icon(data.icon, 80.)]).gap(8.));
            let stat = |label: &str, value: String| col([caption(label), text(value, 22., 600)]).gap(5.).grow();
            let mut stats = vec![];
            if let Some(day) = fc.daily.iter().find(|d| local_day(d.time, report.utc_offset) == today) {
                stats.push(stat(t!("Thấp", "Low"), format!("{:.0}°", day.temp_min)));
                stats.push(stat(t!("Cao", "High"), format!("{:.0}°", day.temp_max)));
            }
            if fc.humidity > 0 {
                stats.push(stat(t!("Độ ẩm", "Humidity"), format!("{}%", fc.humidity)));
            }
            if !stats.is_empty() {
                rows.push(row(stats).gap(6.));
            }
        }
    }
    if rows.len() == 1 {
        rows.push(caption(t!("Mở để xem", "Open to view")));
    }
    let spread = rows.len() > 2 && variant != 2;
    col(rows).size(344., 344.).pad(18., 18., 18., 22.).gap(15.).justify(if spread { Align::Between } else { Align::Start })
}
