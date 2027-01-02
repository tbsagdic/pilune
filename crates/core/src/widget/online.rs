//! Tiện ích lấy dữ liệu từ mạng: thời tiết, không khí, mặt trời, tỷ giá, tin tức.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{Ask as WidgetAsk, Face};
use crate::app::App;
use crate::config::{Edit, Value};
use crate::data::{Ms, Unix};
use crate::msg::Effect;

pub mod money;
pub mod news;
pub mod weather;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WeatherReport {
    pub lat: f64,
    pub lon: f64,
    pub utc_offset: i32,
    pub read_at: Unix,
    /// Đang giữ bản cũ vì lần hỏi gần nhất không có mạng.
    pub stale: bool,
    pub forecast: Option<Forecast>,
    pub air: Option<AirQuality>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Forecast {
    pub temp: f32,
    pub feels_like: f32,
    pub humidity: u8,
    pub code: u8,
    pub is_day: bool,
    pub wind_speed: f32,
    pub wind_dir: u16,
    pub wind_gusts: f32,
    pub pressure: f32,
    pub visibility_m: f32,
    pub cloud_cover: u8,
    pub uv: f32,
    pub rain_prob: u8,
    /// 24 giờ tới, bắt đầu từ giờ hiện tại.
    pub hourly: Vec<HourWeather>,
    /// 7 ngày tới, bắt đầu từ hôm nay.
    pub daily: Vec<DayWeather>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HourWeather {
    pub time: Unix,
    pub temp: f32,
    pub code: u8,
    pub is_day: bool,
    pub rain_prob: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DayWeather {
    pub time: Unix,
    pub code: u8,
    pub temp_min: f32,
    pub temp_max: f32,
    pub rain_prob: u8,
    pub sunrise: Unix,
    pub sunset: Unix,
    pub uv_max: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AirQuality {
    pub us_aqi: u16,
    pub pm2_5: f32,
    pub pm10: f32,
    pub ozone: f32,
    pub no2: f32,
    pub so2: f32,
    pub co: f32,
    /// 12 giờ tới: thời điểm Unix và US AQI.
    pub hourly: Vec<(Unix, u16)>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CityHit {
    pub name: String,
    pub region: String,
    pub country: String,
    pub lat: f64,
    pub lon: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MoneyReport {
    /// Đồng gốc đã tải (chữ hoa, ví dụ `"USD"`).
    pub base: String,
    /// Ngày của bản tỷ giá (`"YYYY-MM-DD"`).
    pub date: String,
    pub read_at: Unix,
    pub stale: bool,
    /// Tỷ giá 1 `base` sang từng đồng, khoá chữ hoa.
    pub rates: BTreeMap<String, f64>,
    /// Tối đa 10 điểm trong 30 ngày, cũ nhất đứng trước.
    pub history: Vec<MoneyPoint>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MoneyPoint {
    pub date: String,
    pub rates: BTreeMap<String, f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NewsReport {
    pub read_at: Unix,
    pub stale: bool,
    /// Tối đa 8 tin mới nhất đã gộp từ mọi nguồn.
    pub items: Vec<NewsItem>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NewsItem {
    pub title: String,
    pub url: String,
    pub source: String,
    /// 0 nếu nguồn không ghi giờ đăng.
    pub published: Unix,
}

#[derive(Default)]
pub struct State {
    pub weather: Option<WeatherReport>,
    pub weather_err: Option<String>,
    pub picking_city: bool,
    pub city_searching: bool,
    pub city_searched: bool,
    pub city_hits: Vec<CityHit>,
    pub city_err: Option<String>,

    pub money: Option<MoneyReport>,
    pub money_err: Option<String>,
    pub money_from: Option<String>,
    pub money_to: Option<String>,
    pub money_amount: Option<f64>,

    pub news: Option<NewsReport>,
    pub news_err: Option<String>,
}

/// Số liệu từ `platform`.
#[derive(Clone, Debug)]
pub enum Data {
    Weather(Option<Box<WeatherReport>>, Option<String>),
    Cities(Result<Vec<CityHit>, String>),
    Money(Option<MoneyReport>, Option<String>),
    News(Option<NewsReport>, Option<String>),
}

/// Việc người dùng làm trong thẻ.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    CitySearch(String),
    CityPick(usize),
    CityChange(bool),
    MoneyAmount(String),
    MoneySwap,
    MoneyPick(String),
}

/// Việc `platform` phải làm.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    SearchCity(String),
}

/// Tóm tắt thời tiết cho thẻ ở đầu bảng chính: hiện tại và tối đa bốn giờ tới.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HomeWeather {
    pub city: String,
    pub icon: &'static str,
    pub temp: String,
    pub condition: &'static str,
    pub next_hours: Vec<(String, &'static str, String)>,
}

pub fn weather_place(app: &App) -> &str {
    let cfg = &app.config.weather;
    if cfg.auto_location && (cfg.place.trim().is_empty() || app.widgets.online.weather.as_ref()
        .is_none_or(|r| (r.lat - cfg.latitude).abs() > 0.000001 || (r.lon - cfg.longitude).abs() > 0.000001)) {
        return crate::t!("Vị trí hiện tại", "Current location");
    }
    cfg.place.trim()
}

/// `None` khi chưa chọn nơi hoặc chưa có số liệu dự báo.
pub fn home_weather(app: &App) -> Option<HomeWeather> {
    let city = weather_place(app);
    if city.is_empty() {
        return None;
    }
    let rep = app.widgets.online.weather.as_ref()?;
    let fc = rep.forecast.as_ref()?;
    let fmt_deg = |v: f32| format!("{}°", v.round() as i32);
    let now = app.unix();
    let mut future: Vec<&HourWeather> = if now > 0 {
        fc.hourly.iter().filter(|h| h.time > now).take(4).collect()
    } else {
        Vec::new()
    };
    if future.is_empty() {
        let skip = usize::from(fc.hourly.len() > 4);
        future = fc.hourly.iter().skip(skip).take(4).collect();
    }
    let next_hours = future
        .into_iter()
        .map(|h| {
            let sec = (h.time + i64::from(rep.utc_offset)).rem_euclid(86_400);
            let hour = (sec / 3_600) as u8;
            (weather::hour_label(app, hour), weather::wmo_icon(h.code, h.is_day), fmt_deg(h.temp))
        })
        .collect();
    Some(HomeWeather {
        city: city.to_string(),
        icon: weather::wmo_icon(fc.code, fc.is_day),
        temp: fmt_deg(fc.temp),
        condition: weather::wmo_label(fc.code),
        next_hours,
    })
}

/// `None` là tiện ích này không thuộc file này.
pub fn face(app: &App, id: &str) -> Option<Face> {
    match id {
        "weather" => Some(weather::weather_face(app)),
        "air_quality" => Some(weather::air_face(app)),
        "sun" => Some(weather::sun_face(app)),
        "currency" => Some(money::face(app)),
        "news" => Some(news::face(app)),
        _ => None,
    }
}

pub(crate) fn event(app: &mut App, _now: Ms, data: Data, _fx: &mut Vec<Effect>) {
    let st = &mut app.widgets.online;
    match data {
        Data::Weather(report, err) => {
            st.weather = report.map(|r| *r);
            st.weather_err = err;
        }
        Data::Cities(res) => {
            st.city_searching = false;
            st.city_searched = true;
            match res {
                Ok(hits) => {
                    st.city_hits = hits.into_iter().take(5).collect();
                    st.city_err = None;
                }
                Err(e) => {
                    st.city_hits.clear();
                    st.city_err = Some(e);
                }
            }
        }
        Data::Money(report, err) => {
            // Đổi đồng gốc trong cấu hình thì trả cặp trong thẻ về theo cấu hình mới.
            let base_changed = match (&st.money, &report) {
                (Some(old), Some(new)) => old.base != new.base,
                _ => false,
            };
            if base_changed {
                st.money_from = None;
                st.money_to = None;
            }
            st.money = report;
            st.money_err = err;
        }
        Data::News(report, err) => {
            st.news = report;
            st.news_err = err;
        }
    }
}

pub(crate) fn act(app: &mut App, _now: Ms, what: Do, fx: &mut Vec<Effect>) {
    match what {
        Do::CitySearch(query) => {
            let query = query.trim().to_string();
            if query.is_empty() {
                return;
            }
            let st = &mut app.widgets.online;
            st.city_searching = true;
            st.city_searched = false;
            st.city_err = None;
            st.city_hits.clear();
            fx.push(Effect::Widget(WidgetAsk::Online(Ask::SearchCity(query))));
        }
        Do::CityPick(idx) => {
            let Some(hit) = app.widgets.online.city_hits.get(idx).cloned() else {
                return;
            };
            let st = &mut app.widgets.online;
            st.picking_city = false;
            st.city_searching = false;
            st.city_searched = false;
            st.city_hits.clear();
            st.city_err = None;
            if st
                .weather
                .as_ref()
                .is_some_and(|w| (w.lat - hit.lat).abs() > 0.01 || (w.lon - hit.lon).abs() > 0.01)
            {
                st.weather = None;
                st.weather_err = None;
            }
            // Ghi toạ độ trước rồi mới ghi tên, để lần đọc cấu hình sau cùng đã có đủ cả ba giá trị.
            if app.config.weather.auto_location {
                fx.push(Effect::EditConfig(Edit::Put("weather".into(), "auto_location".into(), Value::Bool(false))));
            }
            fx.push(Effect::EditConfig(Edit::Put("weather".into(), "latitude".into(), Value::Number(hit.lat))));
            fx.push(Effect::EditConfig(Edit::Put("weather".into(), "longitude".into(), Value::Number(hit.lon))));
            fx.push(Effect::EditConfig(Edit::Put("weather".into(), "place".into(), Value::Text(hit.name))));
        }
        Do::CityChange(on) => {
            let st = &mut app.widgets.online;
            st.picking_city = on;
            st.city_searching = false;
            st.city_searched = false;
            st.city_hits.clear();
            st.city_err = None;
        }
        Do::MoneyAmount(text) => {
            if let Some(v) = money::parse_amount(&text) {
                app.widgets.online.money_amount = Some(v);
            }
        }
        Do::MoneySwap => {
            let (from, to) = money::active_pair(app);
            let st = &mut app.widgets.online;
            st.money_from = Some(to);
            st.money_to = Some(from);
        }
        Do::MoneyPick(code) => {
            let code = code.trim().to_ascii_uppercase();
            if code.is_empty() {
                return;
            }
            let (from, to) = money::active_pair(app);
            let st = &mut app.widgets.online;
            if code == to {
                st.money_from = Some(to);
                st.money_to = Some(from);
            } else {
                st.money_from = Some(code);
                st.money_to = Some(to);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::data::{Clock, Saved};

    #[test]
    fn home_weather_returns_current_and_four_next_hours() {
        let mut app = App::new(Config::default(), Saved::default());
        app.clock = Clock { unix: 1_798_095_900, year: 2026, month: 12, day: 24, weekday: 3, hour: 14, minute: 5 };
        assert!(home_weather(&app).is_none());

        app.config.weather.place = "Hà Nội".into();
        let base = 1_798_095_600; // 14:00
        app.widgets.online.weather = Some(WeatherReport {
            lat: 21.02,
            lon: 105.84,
            utc_offset: 7 * 3_600,
            read_at: base,
            stale: false,
            forecast: Some(Forecast {
                temp: 21.4,
                code: 1,
                is_day: true,
                hourly: (0..6)
                    .map(|i| HourWeather {
                        time: base + i * 3_600,
                        temp: 21.0 + i as f32,
                        code: 1,
                        is_day: true,
                        rain_prob: 0,
                    })
                    .collect(),
                ..Forecast::default()
            }),
            air: None,
        });
        let hw = home_weather(&app).expect("phải có tóm tắt thời tiết");
        assert_eq!(hw.city, "Hà Nội");
        assert_eq!(hw.temp, "21°");
        assert_eq!(hw.condition, "Ít mây");
        let hours: Vec<&str> = hw.next_hours.iter().map(|h| h.0.as_str()).collect();
        assert_eq!(hours, ["15h", "16h", "17h", "18h"]);
        app.config.clock.twelve_hour = true;
        assert_eq!(home_weather(&app).unwrap().next_hours[0].0, "03 CH");
    }
}
