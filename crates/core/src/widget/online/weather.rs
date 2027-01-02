//! Thời tiết, không khí và mặt trời từ Open-Meteo.

use super::super::{
    Bit, Block, Button, Cell, Chart, Choice, Do as WidgetDo, Face, Field, Glyph, Hero, Line, Mark, Tile, Tone, Track,
    intern, time,
};
use super::{AirQuality, DayWeather, Do, Forecast, WeatherReport};
use crate::app::App;
use crate::data::Unix;
use crate::fmt;
use crate::msg::Action;

/// Đổi mã thời tiết WMO trong tài liệu Open-Meteo sang tên icon của `pilune-ui`.
pub fn wmo_icon(code: u8, is_day: bool) -> &'static str {
    match code {
        0 => if is_day { "k-w-clear-day" } else { "k-w-clear-night" },
        1 => if is_day { "k-w-partly-cloudy-day" } else { "k-w-partly-cloudy-night" },
        2 => "k-w-cloudy",
        3 => "k-w-overcast",
        45 | 48 => "k-w-fog",
        51 | 53 | 55 => "k-w-drizzle",
        56 | 57 | 66 | 67 => "k-w-sleet",
        61 | 63 | 65 | 80 | 81 | 82 => "k-w-rain",
        71 | 73 | 75 | 77 | 85 | 86 => "k-w-snow",
        95 | 96 | 99 => "k-w-thunderstorms",
        _ => "k-w-cloudy",
    }
}

/// Mô tả ngắn bằng tiếng Việt cho mã WMO.
pub fn wmo_label(code: u8) -> &'static str {
    match code {
        0 => crate::t!("Trời quang", "Clear", "sky"),
        1 => crate::t!("Ít mây", "Mostly clear"),
        2 => crate::t!("Nhiều mây", "Cloudy"),
        3 => crate::t!("U ám", "Overcast"),
        45 => crate::t!("Sương mù", "Fog"),
        48 => crate::t!("Sương mù băng", "Rime fog"),
        51 => crate::t!("Mưa phùn nhẹ", "Light drizzle"),
        53 => crate::t!("Mưa phùn", "Drizzle"),
        55 => crate::t!("Mưa phùn dày", "Heavy drizzle"),
        56 | 57 => crate::t!("Mưa phùn lạnh", "Freezing drizzle"),
        61 => crate::t!("Mưa nhẹ", "Light rain"),
        63 => crate::t!("Mưa vừa", "Rain"),
        65 => crate::t!("Mưa to", "Heavy rain"),
        66 | 67 => crate::t!("Mưa đóng băng", "Freezing rain"),
        71 => crate::t!("Tuyết nhẹ", "Light snow"),
        73 => crate::t!("Tuyết rơi", "Snow"),
        75 => crate::t!("Tuyết dày", "Heavy snow"),
        77 => crate::t!("Tuyết hạt", "Snow grains"),
        80 => crate::t!("Mưa rào nhẹ", "Light showers"),
        81 => crate::t!("Mưa rào", "Showers"),
        82 => crate::t!("Mưa rào lớn", "Heavy showers"),
        85 => crate::t!("Mưa tuyết nhẹ", "Snow showers"),
        86 => crate::t!("Mưa tuyết lớn", "Heavy snow showers"),
        95 => crate::t!("Dông", "Thunder"),
        96 | 99 => crate::t!("Dông kèm mưa đá", "Thunder and hail"),
        _ => crate::t!("Không rõ", "Unknown"),
    }
}

/// Tên mức AQI kiểu Mỹ (US EPA) bằng tiếng Việt.
pub fn aqi_level(aqi: u16) -> (&'static str, Tone) {
    match aqi {
        0..=50 => (crate::t!("Tốt", "Good"), Tone::Good),
        51..=100 => (crate::t!("Trung bình", "Moderate"), Tone::Warn),
        101..=150 => (crate::t!("Kém", "Sensitive groups"), Tone::Warn),
        151..=200 => (crate::t!("Xấu", "Unhealthy"), Tone::Bad),
        201..=300 => (crate::t!("Rất xấu", "Very unhealthy"), Tone::Bad),
        _ => (crate::t!("Nguy hại", "Hazardous"), Tone::Bad),
    }
}

fn wind_dir(deg: u16) -> &'static str {
    const DIRS: [&str; 8] = ["B", "ĐB", "Đ", "ĐN", "N", "TN", "T", "TB"];
    let idx = (((deg % 360) as f32 + 22.5) / 45.0).floor() as usize % 8;
    if crate::lang::code() == "tr" { return ["K", "KD", "D", "GD", "G", "GB", "B", "KB"][idx]; }
    crate::t!(DIRS[idx], ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][idx])
}

fn uv_level(uv: f32) -> &'static str {
    if uv < 3.0 {
        crate::t!("thấp", "low")
    } else if uv < 6.0 {
        crate::t!("vừa", "moderate")
    } else if uv < 8.0 {
        crate::t!("cao", "high")
    } else if uv < 11.0 {
        crate::t!("rất cao", "very high")
    } else {
        crate::t!("cực cao", "extreme")
    }
}

fn local_hm(unix: Unix, utc_offset: i32) -> (u8, u8) {
    let sec = (unix + i64::from(utc_offset)).rem_euclid(86_400);
    ((sec / 3_600) as u8, ((sec % 3_600) / 60) as u8)
}

pub fn local_day(unix: Unix, utc_offset: i32) -> i64 {
    (unix + i64::from(utc_offset)).div_euclid(86_400)
}

fn fmt_hm(app: &App, unix: Unix, utc_offset: i32) -> String {
    let (h, m) = local_hm(unix, utc_offset);
    app.config.clock.hm(h, m)
}

fn fmt_deg(v: f32) -> String {
    format!("{}°", v.round() as i32)
}

fn fmt_dec1(v: f32) -> String {
    let r = (v * 10.0).round() / 10.0;
    if (r - r.round()).abs() < 0.05 {
        format!("{}", r.round() as i32)
    } else {
        format!("{r:.1}").replace('.', crate::lang::decimal())
    }
}

fn fmt_visibility(m: f32) -> String {
    if m >= 1000.0 {
        format!("{} km", fmt_dec1(m / 1000.0))
    } else {
        format!("{} m", m.round().max(0.0) as u32)
    }
}

pub fn day_title(day_unix: Unix, today_day: i64, utc_offset: i32) -> &'static str {
    let d = local_day(day_unix, utc_offset);
    if d == today_day {
        return crate::t!("Hôm nay", "Today");
    }
    match time::weekday_of(d) {
        0 => crate::t!("Thứ 2", "Mon"),
        1 => crate::t!("Thứ 3", "Tue"),
        2 => crate::t!("Thứ 4", "Wed"),
        3 => crate::t!("Thứ 5", "Thu"),
        4 => crate::t!("Thứ 6", "Fri"),
        5 => crate::t!("Thứ 7", "Sat"),
        _ => crate::t!("Chủ nhật", "Sun"),
    }
}

fn read_note(app: &App, rep: &WeatherReport, city: Option<&str>) -> String {
    let at = fmt::reset_time(&app.clock, &app.config.clock, rep.read_at);
    match (city, rep.stale) {
        (Some(place), true) => crate::tf!("{place} · mất mạng, đọc lúc {at}", "{place} · offline, as of {at}"),
        (Some(place), false) => crate::tf!("{place} · đọc lúc {at}", "{place} · as of {at}"),
        (None, true) => crate::tf!("Mất mạng · giữ số đọc lúc {at}", "Offline · as of {at}"),
        (None, false) => crate::tf!("Đọc lúc {at}", "As of {at}"),
    }
}

pub fn hour_label(app: &App, h: u8) -> String {
    if app.config.clock.twelve_hour {
        app.config.clock.hm(h, 0).replace(":00", "")
    } else if crate::lang::code() == "tr" { format!("{h:02}:00") } else { format!("{h}h") }
}

/// `n` nhãn giờ rải đều từ điểm đầu tới điểm cuối, khớp với cách [`Chart::labels`] được đặt.
fn hour_labels(app: &App, len: usize, n: usize, hour: impl Fn(usize) -> u8) -> Vec<String> {
    if n == 0 || len == 0 { return vec![]; }
    (0..n).map(|k| {
        let h = hour((k * (len - 1) + (n - 1) / 2) / (n - 1).max(1));
        hour_label(app, h)
    }).collect()
}

fn normalize_series(values: &[f32]) -> Vec<f32> {
    if values.is_empty() {
        return vec![];
    }
    let min = values.iter().copied().fold(f32::INFINITY, f32::min);
    let max = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let span = max - min;
    if span < 0.01 {
        return vec![0.5; values.len()];
    }
    values.iter().map(|&v| 0.15 + 0.7 * (v - min) / span).collect()
}

fn city_search_action(q: String) -> Action {
    Action::Widget(WidgetDo::Online(Do::CitySearch(q)))
}

fn change_city_button() -> Block {
    Block::Buttons(vec![Button::new(crate::t!("Đổi nơi", "Change location"), Action::Widget(WidgetDo::Online(Do::CityChange(true))))])
}

fn city_picker_card(app: &App, has_city: bool) -> Vec<Block> {
    let st = &app.widgets.online;
    let mut card = vec![Block::Field(Field { hint: crate::t!("Gõ tên thành phố, rồi Enter", "Enter a city and press Enter").into(), make: city_search_action })];
    if st.city_searching {
        card.push(Block::Note(crate::t!("Đang tìm thành phố…", "Finding cities…").into()));
    } else if let Some(err) = &st.city_err {
        card.push(Block::Note(crate::tf!("Không tìm được: {err}", "Search failed: {err}")));
    } else if !st.city_hits.is_empty() {
        let lines = st
            .city_hits
            .iter()
            .enumerate()
            .map(|(i, h)| {
                let sub = match (h.region.is_empty() || h.region == h.name, h.country.is_empty()) {
                    (false, false) => format!("{}, {}", h.region, h.country),
                    (false, true) => h.region.clone(),
                    (true, false) => h.country.clone(),
                    (true, true) => format!("{:.2}, {:.2}", h.lat, h.lon),
                };
                Line::new(h.name.clone(), "").under(sub).action(Action::Widget(WidgetDo::Online(Do::CityPick(i))))
            })
            .collect();
        card.push(Block::Lines(lines));
    } else if st.city_searched {
        card.push(Block::Note(crate::t!("Không tìm thấy nơi nào khớp.", "No matches").into()));
    } else if !has_city {
        card.push(Block::Note(crate::t!("Chọn nơi để xem thời tiết, không khí và giờ mặt trời.", "Choose a location for weather, air and sun data.").into()));
    }
    if has_city {
        card.push(Block::Buttons(vec![Button::new(crate::t!("Quay lại", "Back"), Action::Widget(WidgetDo::Online(Do::CityChange(false))))]));
    }
    card
}

fn missing_face(app: &App, empty_chip: &str) -> Face {
    let st = &app.widgets.online;
    let has_city = app.config.weather.enabled();
    if !has_city || st.picking_city {
        return Face {
            chip: vec![Bit::Text(empty_chip.into(), Tone::Muted)],
            card: city_picker_card(app, has_city),
        };
    }
    if let Some(err) = &st.weather_err {
        return Face {
            chip: vec![Bit::Text(crate::t!("Lỗi mạng", "Network error").into(), Tone::Warn)],
            card: vec![Block::Note(crate::tf!("Không đọc được dữ liệu ({err}).", "Could not load data ({err})")), change_city_button()],
        };
    }
    Face {
        chip: vec![Bit::Text(crate::t!("Đang đọc", "Loading").into(), Tone::Muted)],
        card: vec![Block::Note(crate::tf!("Đang tải dữ liệu cho {}…", "Loading data for {}…", super::weather_place(app))), change_city_button()],
    }
}

pub fn weather_face(app: &App) -> Face {
    let st = &app.widgets.online;
    let place = super::weather_place(app);
    if place.is_empty() || st.picking_city {
        return missing_face(app, crate::t!("Chọn nơi", "Set location"));
    }
    let Some(rep) = &st.weather else {
        return missing_face(app, crate::t!("Chọn nơi", "Set location"));
    };
    let Some(fc) = &rep.forecast else {
        return missing_face(app, crate::t!("Chọn nơi", "Set location"));
    };

    let chip = vec![Bit::Glyph(Glyph::Icon(wmo_icon(fc.code, fc.is_day))), Bit::Number(fmt_deg(fc.temp))];
    let tab = app.tab("weather").min(2);
    let tabs = [crate::t!("Bây giờ", "Now"), crate::t!("Từng giờ", "Hourly"), crate::t!("Bảy ngày", "7 days")]
        .iter()
        .enumerate()
        .map(|(i, label)| Choice {
            label: (*label).into(),
            on: i == tab,
            action: Action::Widget(WidgetDo::Tab(intern("weather"), i)),
        })
        .collect();

    let mut card = vec![Block::Choices(tabs)];
    match tab {
        0 => weather_now(app, &mut card, place, rep, fc),
        1 => weather_hourly(app, &mut card, rep, fc),
        _ => weather_daily(&mut card, rep, fc),
    }
    card.push(Block::Note(read_note(app, rep, (tab != 0).then_some(place))));
    card.push(change_city_button());
    Face { chip, card }
}

fn weather_now(app: &App, card: &mut Vec<Block>, place: &str, rep: &WeatherReport, fc: &Forecast) {
    card.push(Block::Hero(
        Hero::new(fmt_deg(fc.temp), format!("{place} · {}", wmo_label(fc.code)))
            .mark(Mark::Glyph(Glyph::Icon(wmo_icon(fc.code, fc.is_day)))),
    ));

    let hi_lo = fc
        .daily
        .first()
        .map(|d| format!("{} / {}", fmt_deg(d.temp_max), fmt_deg(d.temp_min)))
        .unwrap_or_else(|| "—".into());
    card.push(Block::Tiles(vec![
        Tile::new(fmt_deg(fc.feels_like), crate::t!("Cảm giác", "Feels like")),
        Tile::new(hi_lo, crate::t!("Cao / thấp", "High / low")),
        Tile::new(format!("{}%", fc.rain_prob), crate::t!("Khả năng mưa", "Rain chance")),
    ]));

    let strip: Vec<Cell> = fc
        .hourly
        .iter()
        .take(6)
        .enumerate()
        .map(|(i, h)| {
            let (hour, _) = local_hm(h.time, rep.utc_offset);
            Cell {
                top: hour_label(app, hour),
                mark: Some(Glyph::Icon(wmo_icon(h.code, h.is_day))),
                bottom: fmt_deg(h.temp),
                on: i == 0,
            }
        })
        .collect();
    if !strip.is_empty() {
        card.push(Block::Strip(strip));
    }

    let mut wind = Tile::new(format!("{} km/h", fc.wind_speed.round() as u32), crate::tf!("Gió {}", "Wind {}", wind_dir(fc.wind_dir)));
    if fc.wind_gusts > fc.wind_speed + 3.0 {
        wind = wind.note(crate::tf!("giật {}", "gusts {}", fc.wind_gusts.round() as u32));
    }
    card.push(Block::Tiles(vec![
        Tile::new(format!("{}%", fc.humidity), crate::t!("Độ ẩm", "Humidity")),
        wind,
        Tile::new(format!("{} hPa", fc.pressure.round() as u32), crate::t!("Áp suất", "Pressure")),
        Tile::new(fmt_visibility(fc.visibility_m), crate::t!("Tầm nhìn", "Visibility")),
        Tile::new(format!("{}%", fc.cloud_cover), crate::t!("Mây che", "Clouds")),
        Tile::new(fmt_dec1(fc.uv), crate::t!("Tia UV", "UV")).note(uv_level(fc.uv)),
    ]));
}

fn weather_hourly(app: &App, card: &mut Vec<Block>, rep: &WeatherReport, fc: &Forecast) {
    let hours: Vec<_> = fc.hourly.iter().take(24).collect();
    if hours.is_empty() {
        card.push(Block::Note(crate::t!("Chưa có dự báo từng giờ.", "No hourly forecast").into()));
        return;
    }
    let temps: Vec<f32> = hours.iter().map(|h| h.temp).collect();
    let min_t = temps.iter().copied().fold(f32::INFINITY, f32::min);
    let max_t = temps.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let labels = hour_labels(app, hours.len(), 5, |i| local_hm(hours[i].time, rep.utc_offset).0);

    card.push(Block::Section(crate::tf!("Nhiệt độ 24 giờ · {} – {}", "24 hr temperature · {} – {}", fmt_deg(min_t), fmt_deg(max_t))));
    card.push(Block::Chart(Chart {
        points: normalize_series(&temps),
        bars: false,
        labels: labels.clone(),
        picked: None,
        actions: None,
    }));

    let rain: Vec<f32> = hours.iter().map(|h| f32::from(h.rain_prob) / 100.0).collect();
    let max_rain = hours.iter().map(|h| h.rain_prob).max().unwrap_or(0);
    card.push(Block::Section(crate::tf!("Khả năng mưa · cao nhất {max_rain}%", "Rain chance · peak {max_rain}%")));
    card.push(Block::Chart(Chart { points: rain, bars: true, labels, picked: None, actions: None }));
}

fn weather_daily(card: &mut Vec<Block>, rep: &WeatherReport, fc: &Forecast) {
    let days: &[DayWeather] = &fc.daily[..fc.daily.len().min(7)];
    if days.is_empty() {
        card.push(Block::Note(crate::t!("Chưa có dự báo 7 ngày.", "No 7-day forecast").into()));
        return;
    }
    let min_all = days.iter().map(|d| d.temp_min).fold(f32::INFINITY, f32::min);
    let max_all = days.iter().map(|d| d.temp_max).fold(f32::NEG_INFINITY, f32::max);
    let span = (max_all - min_all).max(1.0);
    let today_day = local_day(days[0].time, rep.utc_offset);

    let lines = days
        .iter()
        .map(|d| {
            let name = day_title(d.time, today_day, rep.utc_offset);
            let title = if d.rain_prob >= 10 {
                format!("{name} · {}%", d.rain_prob)
            } else {
                name.into()
            };
            let a = (d.temp_min - min_all) / span;
            let b = (d.temp_max - min_all) / span;
            Line::new(title, format!("{}/{}", fmt_deg(d.temp_min), fmt_deg(d.temp_max)))
                .mark(Glyph::Icon(wmo_icon(d.code, true)))
                .track(Track::Span(a, b))
        })
        .collect();
    card.push(Block::Lines(lines));
}

pub fn air_face(app: &App) -> Face {
    let st = &app.widgets.online;
    let place = super::weather_place(app);
    if place.is_empty() || st.picking_city {
        return missing_face(app, crate::t!("Chọn nơi", "Set location"));
    }
    let Some(rep) = &st.weather else {
        return missing_face(app, crate::t!("Chọn nơi", "Set location"));
    };
    let Some(air) = &rep.air else {
        return missing_face(app, crate::t!("Chọn nơi", "Set location"));
    };

    let (level, tone) = aqi_level(air.us_aqi);
    let chip = vec![Bit::Text("AQI".into(), Tone::Muted), Bit::Number(air.us_aqi.to_string()), Bit::Text(level.into(), tone)];
    let mut card = vec![
        Block::Hero(
            Hero::new(air.us_aqi.to_string(), format!("{level} · {place}"))
                .unit("US AQI")
                .mark(Mark::Arc((f32::from(air.us_aqi) / 300.0).clamp(0.0, 1.0))),
        ),
        Block::Lines(air_pollutants(air)),
    ];

    let at = fmt::reset_time(&app.clock, &app.config.clock, rep.read_at);
    if !air.hourly.is_empty() {
        let slice = &air.hourly[..air.hourly.len().min(12)];
        let max_v = slice.iter().map(|&(_, v)| v).max().unwrap_or(50);
        let min_v = slice.iter().map(|&(_, v)| v).min().unwrap_or(0);
        let scale = f32::from(max_v.max(120));
        let points = slice.iter().map(|&(_, v)| f32::from(v) / scale).collect();
        let labels = hour_labels(app, slice.len(), 4, |i| local_hm(slice[i].0, rep.utc_offset).0);
        card.push(Block::Section(crate::tf!("12 giờ tới · {min_v} – {max_v}", "Next 12 hr · {min_v} – {max_v}")));
        card.push(Block::Chart(Chart { points, bars: true, labels, picked: None, actions: None }));
    }

    let footer = if rep.stale {
        crate::tf!("Mất mạng · giữ số đọc lúc {at}", "Offline · as of {at}")
    } else {
        crate::tf!("Dưới 50 tốt, trên 100 kém · đọc lúc {at}", "Under 50 good, over 100 poor · {at}")
    };
    card.push(Block::Note(footer));
    card.push(change_city_button());
    Face { chip, card }
}

fn air_pollutants(air: &AirQuality) -> Vec<Line> {
    let row = |name: &str, v: f32, cap: f32| {
        Line::new(name, format!("{} µg/m³", fmt_dec1(v))).track(Track::Under((v / cap).clamp(0.0, 1.0)))
    };
    vec![
        row(crate::t!("Bụi mịn PM2.5", "Fine dust PM2.5"), air.pm2_5, 75.0),
        row(crate::t!("Bụi thô PM10", "Coarse dust PM10"), air.pm10, 150.0),
        row(crate::t!("Ozon (O₃)", "Ozone (O₃)"), air.ozone, 180.0),
        row(crate::t!("Nitơ đioxit (NO₂)", "Nitrogen dioxide (NO₂)"), air.no2, 200.0),
        row(crate::t!("Lưu huỳnh đioxit (SO₂)", "Sulfur dioxide (SO₂)"), air.so2, 200.0),
        row(crate::t!("Cacbon monoxit (CO)", "Carbon monoxide (CO)"), air.co, 4_000.0),
    ]
}

pub fn sun_face(app: &App) -> Face {
    let st = &app.widgets.online;
    let place = super::weather_place(app);
    if place.is_empty() || st.picking_city {
        return missing_face(app, crate::t!("Chọn nơi", "Set location"));
    }
    let Some(rep) = &st.weather else {
        return missing_face(app, crate::t!("Chọn nơi", "Set location"));
    };
    let Some(fc) = &rep.forecast else {
        return missing_face(app, crate::t!("Chọn nơi", "Set location"));
    };
    if fc.daily.is_empty() {
        return missing_face(app, crate::t!("Chọn nơi", "Set location"));
    }

    let now = app.unix();
    let now_day = local_day(now, rep.utc_offset);
    let idx = fc.daily.iter().position(|d| local_day(d.time, rep.utc_offset) == now_day).unwrap_or(0);
    let today = &fc.daily[idx];
    let tomorrow = fc.daily.get(idx + 1);

    let (label, icon, next_at) = if now < today.sunrise {
        (crate::t!("Mọc", "Rise"), "k-w-sunrise", today.sunrise)
    } else if now < today.sunset {
        (crate::t!("Lặn", "Set"), "k-w-sunset", today.sunset)
    } else {
        (crate::t!("Mọc", "Rise"), "k-w-sunrise", tomorrow.map_or(today.sunrise + 86_400, |t| t.sunrise))
    };

    let progress = if now < today.sunrise {
        -0.1
    } else if now > today.sunset {
        1.1
    } else {
        (now - today.sunrise) as f32 / (today.sunset - today.sunrise).max(1) as f32
    };

    let next_hm = fmt_hm(app, next_at, rep.utc_offset);
    let chip = vec![Bit::Glyph(Glyph::Icon(icon)), Bit::Text(label.into(), Tone::Muted), Bit::Number(next_hm.clone())];

    let day_len = (today.sunset - today.sunrise).max(0);
    let day_text = crate::tf!("{}g {:02}p", "{}h {:02}m", day_len / 3_600, (day_len % 3_600) / 60);
    let until_text = if next_at > now {
        crate::tf!("{label} sau {}", "{label} in {}", fmt::until(now, next_at))
    } else {
        label.into()
    };

    let mut lines = vec![Line::new(crate::t!("Đỉnh trưa", "Solar noon"), fmt_hm(app, (today.sunrise + today.sunset) / 2, rep.utc_offset))];
    if let Some(tmr) = tomorrow {
        let diff = (tmr.sunset - tmr.sunrise) - day_len;
        let cmp = if diff.abs() < 5 {
            crate::t!("dài bằng hôm nay", "same as today").into()
        } else if diff.abs() < 60 {
            crate::tf!("{} hơn {} giây", "{1}s {0}", if diff > 0 { crate::t!("dài", "longer") } else { crate::t!("ngắn", "shorter") }, diff.abs())
        } else {
            let mins = (diff.abs() + 30) / 60;
            crate::tf!("{} hơn {mins} phút", "{mins} min {}", if diff > 0 { crate::t!("dài", "longer") } else { crate::t!("ngắn", "shorter") })
        };
        lines.push(Line::new(crate::t!("Ngày mai", "Tomorrow"), cmp));
    }
    lines.push(Line::new(crate::t!("UV cao nhất", "Peak UV"), format!("{} · {}", fmt_dec1(today.uv_max), uv_level(today.uv_max))));

    let card = vec![
        Block::Hero(Hero::new(next_hm, until_text).mark(Mark::Arc(progress))),
        Block::Tiles(vec![
            Tile::new(fmt_hm(app, today.sunrise, rep.utc_offset), crate::t!("Mọc", "Rise")),
            Tile::new(fmt_hm(app, today.sunset, rep.utc_offset), crate::t!("Lặn", "Set")),
            Tile::new(day_text, crate::t!("Ban ngày", "Daylight")),
        ]),
        Block::Lines(lines),
        Block::Note(read_note(app, rep, Some(place))),
        change_city_button(),
    ];
    Face { chip, card }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, Edit, Value};
    use crate::data::{Clock, Saved};
    use crate::msg::{Action, Effect, Event, Msg};
    use crate::widget::online::{self, AirQuality, CityHit, DayWeather, Forecast, HourWeather, WeatherReport};
    use crate::widget::{Ask, Bit, Block, Data, Do, Mark, Track};

    fn test_app() -> App {
        let mut app = App::new(Config::default(), Saved::default());
        app.clock = Clock { unix: 1_798_095_900, year: 2026, month: 12, day: 24, weekday: 3, hour: 14, minute: 5 };
        app
    }

    #[test]
    fn every_open_meteo_wmo_code_maps_to_expected_icon() {
        let cases: &[(u8, bool, &str)] = &[
            (0, true, "k-w-clear-day"),
            (0, false, "k-w-clear-night"),
            (1, true, "k-w-partly-cloudy-day"),
            (1, false, "k-w-partly-cloudy-night"),
            (2, true, "k-w-cloudy"),
            (2, false, "k-w-cloudy"),
            (3, true, "k-w-overcast"),
            (45, true, "k-w-fog"),
            (48, true, "k-w-fog"),
            (51, true, "k-w-drizzle"),
            (53, true, "k-w-drizzle"),
            (55, true, "k-w-drizzle"),
            (56, true, "k-w-sleet"),
            (57, true, "k-w-sleet"),
            (61, true, "k-w-rain"),
            (63, true, "k-w-rain"),
            (65, true, "k-w-rain"),
            (66, true, "k-w-sleet"),
            (67, true, "k-w-sleet"),
            (71, true, "k-w-snow"),
            (73, true, "k-w-snow"),
            (75, true, "k-w-snow"),
            (77, true, "k-w-snow"),
            (80, true, "k-w-rain"),
            (81, true, "k-w-rain"),
            (82, true, "k-w-rain"),
            (85, true, "k-w-snow"),
            (86, true, "k-w-snow"),
            (95, true, "k-w-thunderstorms"),
            (96, true, "k-w-thunderstorms"),
            (99, true, "k-w-thunderstorms"),
        ];
        for &(code, day, want) in cases {
            assert_eq!(wmo_icon(code, day), want, "WMO {code} day={day}");
            assert!(!wmo_label(code).is_empty(), "WMO {code} thiếu nhãn");
        }
        assert_eq!(wmo_icon(250, true), "k-w-cloudy");
    }

    #[test]
    fn aqi_levels_cover_all_us_epa_bands() {
        assert_eq!(aqi_level(25), ("Tốt", Tone::Good));
        assert_eq!(aqi_level(50), ("Tốt", Tone::Good));
        assert_eq!(aqi_level(75), ("Trung bình", Tone::Warn));
        assert_eq!(aqi_level(120), ("Kém", Tone::Warn));
        assert_eq!(aqi_level(175), ("Xấu", Tone::Bad));
        assert_eq!(aqi_level(250), ("Rất xấu", Tone::Bad));
        assert_eq!(aqi_level(350), ("Nguy hại", Tone::Bad));
    }

    #[test]
    fn empty_city_shows_picker_and_selecting_emits_three_config_edits() {
        let mut app = test_app();
        let f = weather_face(&app);
        assert!(f.card.iter().any(|b| matches!(b, Block::Field(_))), "thiếu ô gõ thành phố");

        let fx = app.on(1, Msg::Do(0, Action::Widget(Do::Online(online::Do::CitySearch("Hà Nội".into())))));
        assert!(fx.contains(&Effect::Widget(Ask::Online(online::Ask::SearchCity("Hà Nội".into())))));

        let hits = vec![
            CityHit { name: "Hà Nội".into(), region: "Hà Nội".into(), country: "Việt Nam".into(), lat: 21.0245, lon: 105.8412 },
            CityHit { name: "Hải Phòng".into(), region: "".into(), country: "Việt Nam".into(), lat: 20.8449, lon: 106.6881 },
        ];
        app.on(2, Msg::Event(Event::Widget(Data::Online(online::Data::Cities(Ok(hits))))));
        let f2 = weather_face(&app);
        assert!(f2.card.iter().any(|b| matches!(b, Block::Lines(l) if l.len() == 2)));

        let fx = app.on(3, Msg::Do(0, Action::Widget(Do::Online(online::Do::CityPick(0)))));
        assert!(fx.contains(&Effect::EditConfig(Edit::Put("weather".into(), "place".into(), Value::Text("Hà Nội".into())))));
        assert!(fx.contains(&Effect::EditConfig(Edit::Put("weather".into(), "latitude".into(), Value::Number(21.0245)))));
        assert!(fx.contains(&Effect::EditConfig(Edit::Put("weather".into(), "longitude".into(), Value::Number(105.8412)))));
    }

    #[test]
    fn automatic_weather_works_without_a_city_and_manual_selection_opts_out() {
        let mut app = test_app();
        assert!(!app.config.weather.auto_location);
        app.config.weather.auto_location = true;
        assert!(app.config.weather.enabled());
        assert!(!weather_face(&app).card.iter().any(|b| matches!(b, Block::Field(_))));
        let hits = vec![CityHit {
            name: "Ankara".into(), region: String::new(), country: "Türkiye".into(), lat: 39.93, lon: 32.86,
        }];
        app.on(1, Msg::Event(Event::Widget(Data::Online(online::Data::Cities(Ok(hits))))));
        let fx = app.on(2, Msg::Do(0, Action::Widget(Do::Online(online::Do::CityPick(0)))));
        assert!(fx.contains(&Effect::EditConfig(Edit::Put("weather".into(), "auto_location".into(), Value::Bool(false)))));
    }

    #[test]
    fn weather_air_sun_faces_render_all_required_blocks() {
        let mut app = test_app();
        app.config.weather.place = "Hà Nội".into();
        app.config.weather.latitude = 21.0245;
        app.config.weather.longitude = 105.8412;
        let base = 1_798_095_600;
        let hourly = (0..24)
            .map(|i| HourWeather {
                time: base + i * 3600,
                temp: 16.0 + (i % 8) as f32,
                code: if i < 6 { 1 } else { 3 },
                is_day: i < 5,
                rain_prob: (i as u8 * 4).min(90),
            })
            .collect();
        let daily = (0..7)
            .map(|i| DayWeather {
                time: 1_798_045_200 + i * 86_400,
                code: if i == 0 { 1 } else { 61 },
                temp_min: 13.0 + i as f32,
                temp_max: 21.0 + i as f32,
                rain_prob: (i as u8) * 15,
                sunrise: 1_798_068_600 + i * 86_400,
                sunset: 1_798_107_600 + i * 86_400 + i * 30,
                uv_max: 5.5,
            })
            .collect();
        let report = WeatherReport {
            lat: 21.0245,
            lon: 105.8412,
            utc_offset: 7 * 3600,
            read_at: app.clock.unix - 300,
            stale: false,
            forecast: Some(Forecast {
                temp: 21.4,
                feels_like: 20.1,
                humidity: 68,
                code: 1,
                is_day: true,
                wind_speed: 12.0,
                wind_dir: 90,
                wind_gusts: 20.0,
                pressure: 1018.0,
                visibility_m: 10_000.0,
                cloud_cover: 35,
                uv: 4.2,
                rain_prob: 20,
                hourly,
                daily,
            }),
            air: Some(AirQuality {
                us_aqi: 42,
                pm2_5: 8.4,
                pm10: 14.0,
                ozone: 61.0,
                no2: 9.0,
                so2: 2.0,
                co: 210.0,
                hourly: (0..12).map(|i| (base + i * 3600, 38 + i as u16 * 2)).collect(),
            }),
        };
        app.on(1, Msg::Event(Event::Widget(Data::Online(online::Data::Weather(Some(Box::new(report)), None)))));

        // Tab 0: Bây giờ
        let f0 = weather_face(&app);
        assert!(matches!(f0.chip.first(), Some(Bit::Glyph(_))));
        assert!(f0.card.iter().any(|b| matches!(b, Block::Choices(c) if c.len() == 3)));
        assert!(f0.card.iter().any(|b| matches!(b, Block::Hero(_))));
        assert!(f0.card.iter().any(|b| matches!(b, Block::Strip(s) if s.len() == 6)));
        assert!(f0.card.iter().any(|b| matches!(b, Block::Buttons(btns) if btns.iter().any(|b| b.label == "Đổi nơi"))));

        // Tab 1: Từng giờ
        app.widgets.tab.insert("weather", 1);
        let f1 = weather_face(&app);
        assert_eq!(f1.card.iter().filter(|b| matches!(b, Block::Chart(_))).count(), 2);

        // Tab 2: Bảy ngày
        app.widgets.tab.insert("weather", 2);
        let f2 = weather_face(&app);
        assert!(f2.card.iter().any(|b| matches!(b, Block::Lines(l) if l.len() == 7 && matches!(l[0].track, Track::Span(..)))));

        // Không khí
        let air = air_face(&app);
        assert!(air.card.iter().any(|b| matches!(b, Block::Hero(_))));
        assert!(air.card.iter().any(|b| matches!(b, Block::Lines(l) if l.len() == 6 && matches!(l[0].track, Track::Under(_)))));
        assert!(air.card.iter().any(|b| matches!(b, Block::Chart(c) if c.bars && c.points.len() == 12)));

        // Mặt trời
        let sun = sun_face(&app);
        assert!(sun.card.iter().any(|b| matches!(b, Block::Hero(h) if matches!(h.mark, Mark::Arc(_)))));
    }
}
