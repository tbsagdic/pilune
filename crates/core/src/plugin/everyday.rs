//! Service-specific projections for bundled cards. Only public fields reach this module's views.
use super::*;
use serde_json::json;

pub(super) fn wiki_lang(code: &str) -> &'static str {
    match code {
        "de" => "de",
        "es" => "es",
        "fr" => "fr",
        "it" => "it",
        "pt-br" => "pt",
        "ru" => "ru",
        "tr" => "tr",
        "zh-cn" | "zh-tw" => "zh",
        _ => "en",
    }
}

pub(super) fn local_server_url(address: &str, path: &str) -> Result<String, String> {
    let origin = address.trim_end_matches('/');
    let (scheme, authority) = origin.split_once("://").unwrap_or(("https", origin));
    let local = authority.split(':').next().unwrap_or("").parse::<std::net::Ipv4Addr>()
        .is_ok_and(|ip| ip.is_private() || ip.is_loopback());
    if !is_valid_host_authority(authority) || !(scheme == "https" || scheme == "http" && local) {
        return Err(crate::t!("tên miền cấu hình không hợp lệ", "invalid configured domain").into());
    }
    Ok(format!("{scheme}://{authority}{path}"))
}

#[cfg(test)]
pub(super) fn home_url(address: &str) -> Result<String, String> {
    local_server_url(address, "/api/states")
}

fn plain_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(pos) = rest.find(['<', '&']) {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        if let Some(after_lt) = tail.strip_prefix('<') {
            let Some(end) = after_lt.find('>') else { break };
            let tag = after_lt[..end].trim_start();
            if tag.get(..2).is_some_and(|t| t.eq_ignore_ascii_case("br") || t.eq_ignore_ascii_case("/p")) {
                out.push(' ');
            }
            rest = &after_lt[end + 1..];
        } else if let Some(after_amp) = tail.strip_prefix('&')
            && let Some(end) = after_amp.find(';').filter(|&n| n <= 12)
        {
            let entity = &after_amp[..end];
            match entity {
                "amp" => out.push('&'),
                "lt" => out.push('<'),
                "gt" => out.push('>'),
                "quot" => out.push('"'),
                "apos" => out.push('\''),
                "nbsp" => out.push(' '),
                s if s.starts_with("#x") || s.starts_with("#X") => {
                    if let Ok(n) = u32::from_str_radix(&s[2..], 16) && let Some(c) = char::from_u32(n) {
                        out.push(c);
                    }
                }
                s if let Some(num) = s.strip_prefix('#') => {
                    if let Ok(n) = num.parse::<u32>() && let Some(c) = char::from_u32(n) {
                        out.push(c);
                    }
                }
                _ => out.push_str(&tail[..end + 2]),
            }
            rest = &after_amp[end + 1..];
        } else {
            out.push('&');
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn clock_hm(secs: f64) -> String {
    let s = secs.round().max(0.0) as i64;
    format!("{}:{:02}", s / 3600, s / 60 % 60)
}

fn entities(input: &str) -> impl Iterator<Item = &str> {
    input.split(',').map(str::trim).filter(|s| !s.is_empty()).take(8)
}

fn switch_domain(key: &str) -> Option<&str> {
    let (domain, name) = key.split_once('.')?;
    (matches!(domain, "light" | "switch") && !name.is_empty()
        && name.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')).then_some(domain)
}

fn home(root: &Map<String, Value>) -> Value {
    let states = root.get("states").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    entities(root["field"]["entities"].as_str().unwrap_or("")).map(|key| {
        let state = states.iter().find(|v| v["entity_id"] == key).unwrap_or(&Value::Null);
        let attr = &state["attributes"];
        let label = attr["friendly_name"].as_str().unwrap_or(key);
        let raw = state["state"].as_str().unwrap_or("");
        let enabled = switch_domain(key).is_some() && matches!(raw, "on" | "off");
        let on = crate::t!("Bật", "On");
        let off = crate::t!("Tắt", "Off");
        let reading = match raw {
            "on" => on.into(),
            "off" => off.into(),
            "unknown" | "unavailable" | "" => crate::t!("Không đọc được", "Unavailable").into(),
            s => format!("{}{}", s.chars().take(12).collect::<String>(), attr["unit_of_measurement"].as_str().unwrap_or("")),
        };
        let hint = if !enabled { String::new() } else if raw == "on" {
            crate::tf!("Tắt {name}", "Turn off {name}", name = label)
        } else {
            crate::tf!("Bật {name}", "Turn on {name}", name = label)
        };
        json!({"label":label,"reading":reading,"hint":hint,"tone":if raw=="on" {"good"} else {""},
            "post":enabled.then_some(key)})
    }).collect()
}

fn items(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn local_time(ts: Unix, now: Now) -> String {
    let t = ts + now.tz;
    let (_, m, d) = time::date_of(t.div_euclid(86400));
    format!("{d:02}/{m:02}  {:02}:{:02}", t.div_euclid(3600).rem_euclid(24), t.div_euclid(60).rem_euclid(60))
}

fn matches_today(data: &Value, now: Now) -> Value {
    let mut games = Vec::new();
    for v in items(&data["matches"]) {
        let Some(ts) = v["utcDate"].as_str().and_then(parse_iso_unix) else { continue };
        let live = matches!(v["status"].as_str(), Some("IN_PLAY" | "PAUSED" | "LIVE"));
        if !live && ((ts + now.tz).div_euclid(86400) < (now.unix + now.tz).div_euclid(86400)
            || !matches!(v["status"].as_str(), Some("SCHEDULED" | "TIMED" | "FINISHED"))) { continue }
        let team = |side: &str| v[side]["shortName"].as_str().or(v[side]["name"].as_str()).unwrap_or("?");
        let title = format!("{} – {}", team("homeTeam"), team("awayTeam"));
        let score = &v["score"]["fullTime"];
        let result = match (score["home"].as_u64(), score["away"].as_u64()) {
            (Some(a), Some(b)) => format!("{a}–{b}"),
            _ => String::new(),
        };
        let date = local_time(ts, now);
        let value = if result.is_empty() { &date[7..] } else { &result };
        games.push((!live, ts, json!({"title":title, "date":date, "value":value, "live":live.then_some(result.clone())})));
    }
    games.sort_by_key(|g| (g.0, g.1));
    games.into_iter().take(6).map(|g| g.2).collect()
}

/// Today's part of the time entries, by what was worked on, and the one that still runs.
fn tracked(entries: &Value, now: Now) -> Value {
    let midnight = now.unix - (now.unix + now.tz).rem_euclid(86400);
    let clock = |secs: i64| format!("{}:{:02}", secs / 3600, secs / 60 % 60);
    let (mut total, mut running, mut note) = (0, "", crate::t!("Chưa bấm giờ việc nào", "No timer running").to_string());
    let mut rows: Vec<(&str, &str, i64)> = Vec::new();
    for v in items(entries) {
        let (Some(start), Some(length)) = (v["start"].as_str().and_then(parse_iso_unix), v["duration"].as_i64()) else { continue };
        // A running entry has a negative duration.
        let end = if length < 0 { now.unix } else { start + length };
        let project = v["project_name"].as_str().unwrap_or("");
        let (title, under) = match v["description"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
            Some(text) => (text, project),
            None if project.is_empty() => (crate::t!("Chưa đặt tên", "Untitled"), ""),
            None => (project, ""),
        };
        if length < 0 {
            running = title;
            let since = local_time(start, now);
            note = crate::tf!("{title} · từ {}", "{title} · since {}", &since[7..]);
        }
        let spent = end - start.max(midnight);
        if spent <= 0 { continue }
        total += spent;
        match rows.iter_mut().find(|r| (r.0, r.1) == (title, under)) {
            Some(row) => row.2 += spent,
            None => rows.push((title, under, spent)),
        }
    }
    rows.sort_by_key(|r| -r.2);
    let rows: Value = rows.into_iter().take(6).map(|(title, project, spent)|
        json!({"title":title, "project":project, "spent":clock(spent)})).collect();
    json!({"total":clock(total), "any":(total > 0).then_some("1"), "running":running, "note":note, "rows":rows})
}

pub(super) fn prepare(id: &str, root: &mut Map<String, Value>, now: Now) {
    if id == "codeforces" && let Some(all) = root.remove("contests") {
        let next = items(&all["result"]).iter().filter(|v| v["phase"] == "BEFORE")
            .filter_map(|v| Some((v["startTimeSeconds"].as_i64()?, v)))
            .filter(|(ts, _)| *ts > now.unix).min_by_key(|(ts, _)| *ts);
        if let Some((ts, v)) = next {
            root.insert("contest".into(), json!({"name":v["name"], "left":fmt::until(now.unix, ts), "date":local_time(ts, now)}));
        }
    }
    if id == "bluesky" {
        let profile = root.get("profile").unwrap_or(&Value::Null);
        let feed = root.get("feed").unwrap_or(&Value::Null);
        let posts: Value = items(&feed["feed"]).iter().map(|v| &v["post"])
            .filter(|p| p["author"]["did"] == profile["did"])
            .filter_map(|p| {
                let key = p["uri"].as_str()?.rsplit('/').next()?;
                let did = profile["did"].as_str()?;
                let text = p["record"]["text"].as_str()?.split_whitespace().collect::<Vec<_>>().join(" ");
                (!text.is_empty()).then(|| json!({"text":text,"likes":p["likeCount"],"date":p["record"]["createdAt"],
                    "link":format!("https://bsky.app/profile/{did}/post/{key}")}))
            }).take(5).collect();
        root.remove("feed");
        root.insert("posts".into(), posts);
    }
    if id == "lastfm" && let Some(recent) = root.get("recent") {
        let count = recent["recenttracks"]["@attr"]["total"].clone();
        root.insert("plays".into(), count);
    }
    if id == "holidays" {
        let today = (now.unix + now.tz).div_euclid(86400);
        let mut days = BTreeMap::new();
        for v in ["yearly", "next"].into_iter().filter_map(|k| root.get(k)).flat_map(items) {
            if v["nationalHoliday"] == true && items(&v["holidayTypes"]).iter().any(|t| t == "Public")
                && let Some((y, m, d)) = v["date"].as_str().and_then(parse_iso_date_prefix)
                && time::day_number(y, m, d) >= today
            {
                let left = time::day_number(y, m, d) - today;
                let label = if left == 0 { crate::t!("Hôm nay", "Today").to_string() } else { fmt::until(0, left * 86400) };
                days.insert((y,m,d), json!({"name":v["name"], "left":label, "date":format!("{d:02}/{m:02}")}));
            }
        }
        root.remove("yearly");
        root.remove("next");
        root.insert("days".into(), days.into_values().take(5).collect());
    }
    if id == "hacker-news" && let Some(hits) = root.get_mut("front").and_then(|v| v["hits"].as_array_mut()) {
        for story in hits {
            if !story["url"].as_str().is_some_and(is_safe_action_url)
                && let Some(id) = story["objectID"].as_str().filter(|s| s.bytes().all(|c| c.is_ascii_digit()))
            {
                story["url"] = format!("https://news.ycombinator.com/item?id={id}").into();
            }
        }
    }
    if id == "chess" {
        let user = root["field"]["user"].as_str().unwrap_or_default();
        let chess = root.contains_key("stats");
        let stats = root.get("stats").or(root.get("profile")).unwrap_or(&Value::Null);
        let ratings: Value = ["blitz", "rapid", "bullet"].into_iter().filter_map(|kind| {
            let score = if chess { &stats[format!("chess_{kind}")]["last"]["rating"] }
                else { &stats["perfs"][kind]["rating"] };
            Some(json!({"kind":kind, "score":score.as_u64()?}))
        }).collect();
        let games = root.get("games").unwrap_or(&Value::Null);
        let mut recent = Vec::new();
        if chess {
            for g in items(&games["games"]).iter().rev().take(4) {
                let white = g["white"]["username"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(user));
                let (me, them) = if white { ("white","black") } else { ("black","white") };
                let result = if g[me]["result"] == "win" { "1–0" } else if g[them]["result"] == "win" { "0–1" } else { "½–½" };
                recent.push(json!({"opponent":g[them]["username"],"result":result,"kind":g["time_class"]}));
            }
        } else {
            for g in items(games) {
                let players = &g["players"];
                let white = players["white"]["user"]["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(user));
                let (me, them) = if white { ("white","black") } else { ("black","white") };
                let result = if g["winner"] == me { "1–0" } else if g["winner"] == them { "0–1" } else { "½–½" };
                recent.push(json!({"opponent":players[them]["user"]["name"],"result":result,"kind":g["speed"]}));
            }
        }
        root.remove("games");
        root.remove("archive");
        root.insert("ratings".into(), ratings);
        root.insert("recent".into(), recent.into());
    }
    if id == "anilist" {
        let lists = &root.get("watching").unwrap_or(&Value::Null)["data"]["MediaListCollection"]["lists"];
        let mut upcoming = BTreeMap::new();
        for entry in items(lists).iter().flat_map(|list| items(&list["entries"])) {
            let media = &entry["media"];
            let airing = &media["nextAiringEpisode"];
            if let Some(ts) = airing["airingAt"].as_i64().filter(|t| *t > now.unix) {
                upcoming.insert((ts, media["id"].as_i64()), json!({"name":media["title"]["userPreferred"],
                    "episode":airing["episode"],"left":fmt::until(now.unix, ts),"time":local_time(ts, now)}));
            }
        }
        root.remove("watching");
        root.insert("episodes".into(), upcoming.into_values().take(6).collect());
    }
    if id == "formula-one" {
        let race = &root.get("weekend").unwrap_or(&Value::Null)["MRData"]["RaceTable"]["Races"][0];
        let next = [("FirstPractice","FP1"), ("SecondPractice","FP2"), ("ThirdPractice","FP3"),
            ("SprintQualifying","SQ"), ("SprintShootout","SQ"), ("Sprint","Sprint"), ("Qualifying","Q"), ("","GP")]
            .into_iter().filter_map(|(key, name)| {
                let s = if key.is_empty() { race } else { &race[key] };
                let ts = parse_iso_unix(&format!("{}T{}", s["date"].as_str()?, s["time"].as_str()?))?;
                (ts > now.unix).then_some((ts, name))
            }).min_by_key(|s| s.0);
        if let Some((ts, name)) = next {
            root.insert("session".into(), json!({"name":name,"time":local_time(ts, now),"left":fmt::until(now.unix, ts)}));
        }
    }
    if id == "toggl" {
        let track = tracked(root.get("entries").unwrap_or(&Value::Null), now);
        root.remove("entries");
        root.insert("track".into(), track);
    }
    if id == "football" {
        let games = matches_today(root.get("schedule").unwrap_or(&Value::Null), now);
        root.remove("schedule");
        root.insert("games".into(), games);
    }
    if id == "home-assistant" {
        root.insert("home".into(), home(root));
        root.remove("states");
    }
    if id == "tv-shows" {
        let today = (now.unix + now.tz).div_euclid(86400);
        let mut rows = Vec::new();
        for key in ["show0", "show1", "show2", "show3", "show4"] {
            let Some(show) = root.remove(key) else { continue };
            let Some(name) = show["name"].as_str().filter(|s| !s.is_empty()) else { continue };
            let network = show["network"]["name"].as_str()
                .or_else(|| show["webChannel"]["name"].as_str()).unwrap_or("");
            let ep = &show["_embedded"]["nextepisode"];
            let link = ep["url"].as_str().or_else(|| show["url"].as_str())
                .filter(|u| is_safe_action_url(u)).unwrap_or("https://www.tvmaze.com/");
            let code = match (ep["season"].as_u64(), ep["number"].as_u64()) {
                (Some(s), Some(n)) => format!("S{s:02}E{n:02}"),
                _ => String::new(),
            };
            let air = ep["airstamp"].as_str().and_then(parse_iso_unix)
                .map(|ts| {
                    let left = if ts > now.unix { fmt::until(now.unix, ts) } else { crate::t!("Hôm nay", "Today").into() };
                    (ts, local_time(ts, now), left)
                })
                .or_else(|| {
                    let (y, m, d) = ep["airdate"].as_str().and_then(parse_iso_date_prefix)?;
                    let day = time::day_number(y, m, d);
                    let left = if day > today { fmt::until(0, (day - today) * 86400) } else { crate::t!("Hôm nay", "Today").into() };
                    Some((day * 86400 - now.tz, format!("{d:02}/{m:02}"), left))
                });
            let (order, detail, right, left) = match air {
                Some((ts, when, left)) => {
                    let detail = [code.as_str(), when.as_str(), network].into_iter()
                        .filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                    ((0u8, ts), detail, left.clone(), left)
                }
                None => ((1u8, i64::MAX), network.to_string(), crate::t!("Chưa có ngày", "No date").into(), String::new()),
            };
            rows.push((order, name.to_string(), json!({"name":name, "detail":detail, "right":right, "left":left, "link":link})));
        }
        rows.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let next = rows.iter().find(|r| r.0.0 == 0).map(|r| r.2.clone()).unwrap_or(Value::Null);
        let list: Value = rows.into_iter().map(|r| r.2).collect();
        root.insert("tv".into(), json!({"next":next, "rows":list}));
    }
    if id == "on-this-day" {
        let day = root.remove("day").unwrap_or(Value::Null);
        let source = if !items(&day["selected"]).is_empty() { items(&day["selected"]) } else { items(&day["events"]) };
        let events: Vec<Value> = source.iter().filter_map(|v| {
            let text = v["text"].as_str()?.split_whitespace().collect::<Vec<_>>().join(" ");
            if text.is_empty() { return None; }
            let year = match v["year"].as_i64() {
                Some(y) if y < 0 => crate::tf!("{year} TCN", "{year} BCE", year = -y),
                Some(y) => y.to_string(),
                None => String::new(),
            };
            let page = v["pages"][0]["titles"]["normalized"].as_str().unwrap_or("");
            let link = v["pages"][0]["content_urls"]["desktop"]["page"].as_str()
                .filter(|u| is_safe_action_url(u)).unwrap_or("");
            Some(json!({"year":year, "text":text, "page":page, "link":link}))
        }).take(5).collect();
        let (_, m, d) = time::date_of((now.unix + now.tz).div_euclid(86400));
        let date = crate::t!(format!("{d}/{m}"), fmt::month_day(m, d));
        let first_year = events.first().and_then(|e| e["year"].as_str()).unwrap_or("").to_string();
        let first_text = events.first().and_then(|e| e["text"].as_str()).unwrap_or("").to_string();
        root.insert("otd".into(), json!({"date":date, "first_year":first_year, "first_text":first_text, "events":events}));
    }
    if id == "earthquakes" {
        let min_mag = root["field"]["min"].as_str().unwrap_or("4.5").trim().replace(',', ".")
            .parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(4.5);
        let feed = root.remove("feed").unwrap_or(Value::Null);
        let mut quakes: Vec<(i64, Value)> = items(&feed["features"]).iter().filter_map(|v| {
            let p = &v["properties"];
            let mag = as_f64(&p["mag"])?;
            if mag + 1e-6 < min_mag { return None; }
            let ts = parse_timestamp(&p["time"])?;
            let place = p["place"].as_str().map(str::trim).filter(|s| !s.is_empty()).unwrap_or("?");
            let strength = format!("M {}", format_vi(mag, 1));
            let when = fmt::ago(ts, now.unix);
            let clock = local_time(ts, now);
            let tone = if mag >= 6.0 { "bad" } else if mag >= 5.0 { "warn" } else { "" };
            let link = p["url"].as_str().filter(|u| is_safe_action_url(u))
                .unwrap_or("https://earthquake.usgs.gov/earthquakes/map/");
            Some((ts, json!({"strength":strength, "place":place, "when":when, "clock":clock, "tone":tone, "link":link})))
        }).collect();
        quakes.sort_by_key(|q| -q.0);
        root.insert("quakes".into(), quakes.into_iter().take(6).map(|q| q.1).collect());
    }
    if id == "game-deals" {
        let stores: BTreeMap<String, String> = items(&root.remove("stores").unwrap_or(Value::Null)).iter()
            .filter_map(|s| Some((s["storeID"].as_str()?.to_string(), s["storeName"].as_str()?.to_string())))
            .collect();
        let deals = root.remove("deals").unwrap_or(Value::Null);
        let offers: Value = items(&deals).iter().filter_map(|v| {
            let title = v["title"].as_str().map(str::trim).filter(|s| !s.is_empty())?;
            let deal_id = v["dealID"].as_str().map(str::trim)
                .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'%' | b'-' | b'_' | b'.' | b'~')))?;
            let sale = as_f64(&v["salePrice"])?;
            let normal = as_f64(&v["normalPrice"])?;
            let pct = as_f64(&v["savings"]).map(|s| s.round().clamp(0.0, 100.0) as u64).unwrap_or(0);
            let sale_text = if sale <= 0.004 { crate::t!("Miễn phí", "Free", "price").to_string() } else { format_money(sale, "USD") };
            let normal_text = format_money(normal, "USD");
            let store = v["storeID"].as_str().and_then(|id| stores.get(id)).map(String::as_str).unwrap_or("");
            let detail = if store.is_empty() {
                format!("{normal_text} → {sale_text}")
            } else {
                format!("{store} · {normal_text} → {sale_text}")
            };
            let cut = if pct > 0 { format!("-{pct}%") } else { sale_text.clone() };
            let link = format!("https://www.cheapshark.com/redirect?dealID={deal_id}");
            Some(json!({"title":title, "sale":sale_text, "store":store, "detail":detail, "cut":cut, "link":link}))
        }).take(6).collect();
        root.insert("offers".into(), offers);
    }
    if id == "mastodon" {
        let statuses = root.remove("statuses").unwrap_or(Value::Null);
        let profile = root.get("profile").unwrap_or(&Value::Null);
        let acct = profile["acct"].as_str().or_else(|| profile["username"].as_str()).unwrap_or("");
        let count = profile["statuses_count"].as_u64().unwrap_or(0);
        let n = format_compact(count as f64);
        let count_text = crate::tf!("{n} bài viết", "{n} posts" | "{n} post" if count == 1);
        let note = if acct.is_empty() { count_text } else { format!("@{acct} · {count_text}") };
        let posts: Value = items(&statuses).iter().filter_map(|v| {
            let body = v["content"].as_str().map(plain_html).unwrap_or_default();
            let cw = v["spoiler_text"].as_str().map(str::trim).unwrap_or("");
            let text = match (cw.is_empty(), body.is_empty()) {
                (false, false) => format!("{cw}: {body}"),
                (false, true) => cw.to_string(),
                (true, false) => body,
                (true, true) => return None,
            };
            let link = v["url"].as_str().filter(|u| is_safe_action_url(u)).unwrap_or("");
            Some(json!({"text":text, "likes":v["favourites_count"], "date":v["created_at"], "link":link}))
        }).take(5).collect();
        root.insert("masto".into(), json!({"note":note, "posts":posts}));
    }
    if id == "wakatime" {
        let today = root.remove("today").unwrap_or(Value::Null);
        let week = root.remove("week").unwrap_or(Value::Null);
        let today_secs = as_f64(&today["data"]["grand_total"]["total_seconds"]).unwrap_or(0.0);
        let week_secs = as_f64(&week["data"]["total_seconds_including_other_language"])
            .or_else(|| as_f64(&week["data"]["total_seconds"]))
            .unwrap_or(0.0);
        let total = clock_hm(week_secs);
        let week_note = crate::tf!("7 ngày qua: {total}", "Last 7 days: {total}");
        let pick = |key: &str| -> Value {
            let src = if !items(&week["data"][key]).is_empty() {
                items(&week["data"][key])
            } else {
                items(&today["data"][key])
            };
            src.iter().filter_map(|v| {
                let name = v["name"].as_str().map(str::trim).filter(|s| !s.is_empty())?;
                let secs = as_f64(&v["total_seconds"]).unwrap_or(0.0);
                let pct = as_f64(&v["percent"]).map(|p| format!("{}%", trim_decimal(&format_vi(p, 0)))).unwrap_or_default();
                Some(json!({"name":name, "spent":clock_hm(secs), "pct":pct}))
            }).take(3).collect()
        };
        root.insert("waka".into(), json!({
            "today": clock_hm(today_secs),
            "week": total,
            "week_note": week_note,
            "languages": pick("languages"),
            "projects": pick("projects"),
        }));
    }
    if id == "adguard-home" {
        let status = root.remove("status").unwrap_or(Value::Null);
        let stats = root.remove("stats").unwrap_or(Value::Null);
        let protection = status["protection_enabled"].as_bool();
        let (state, tone) = match protection {
            Some(true) => (crate::t!("Bật", "On"), "good"),
            Some(false) => (crate::t!("Tắt", "Off"), "bad"),
            None => (crate::t!("Không đọc được", "Unavailable"), "muted"),
        };
        let sum_tail = |key: &str, take: usize| -> u64 {
            let arr = items(&stats[key]);
            let skip = arr.len().saturating_sub(take);
            arr[skip..].iter().filter_map(Value::as_u64).sum()
        };
        let hour = ((now.unix + now.tz).div_euclid(3600).rem_euclid(24) + 1) as usize;
        let q_arr = items(&stats["dns_queries"]);
        let (q_num, b_num) = if stats["time_units"] == "hours" && !q_arr.is_empty() {
            let take = hour.min(q_arr.len());
            (
                sum_tail("dns_queries", take),
                sum_tail("blocked_filtering", take)
                    + sum_tail("replaced_safebrowsing", take)
                    + sum_tail("replaced_parental", take),
            )
        } else if stats["time_units"] == "days" && !q_arr.is_empty() {
            (
                sum_tail("dns_queries", 1),
                sum_tail("blocked_filtering", 1)
                    + sum_tail("replaced_safebrowsing", 1)
                    + sum_tail("replaced_parental", 1),
            )
        } else {
            (
                stats["num_dns_queries"].as_u64().unwrap_or(0),
                stats["num_blocked_filtering"].as_u64().unwrap_or(0)
                    + stats["num_replaced_safebrowsing"].as_u64().unwrap_or(0)
                    + stats["num_replaced_parental"].as_u64().unwrap_or(0),
            )
        };
        let pct = if q_num > 0 { b_num as f64 * 100.0 / q_num as f64 } else { 0.0 };
        let share = format!("{}%", trim_decimal(&format_vi(pct, 1)));
        let queries = format_compact(q_num as f64);
        let blocked = format_compact(b_num as f64);
        let note = crate::tf!("{queries} truy vấn · chặn {blocked}", "{queries} queries · {blocked} blocked");
        let (bar, bar_tone) = if protection == Some(false) { (state, "bad") } else { (share.as_str(), "") };
        let top: Value = items(&stats["top_blocked_domains"]).iter().filter_map(|entry| {
            let (domain, hits) = entry.as_object()?.iter().next()?;
            Some(json!({"domain":domain, "hits":format_compact(as_f64(hits)?)}))
        }).take(3).collect();
        root.insert("ag".into(), json!({
            "share": share,
            "queries": queries,
            "blocked": blocked,
            "note": note,
            "state": state,
            "tone": tone,
            "bar": bar,
            "bar_tone": bar_tone,
            "top": top,
        }));
    }
}

pub(super) fn actions(id: &str, root: &Value, card: &mut [Block]) {
    let rows = match id {
        "todoist" => &root["tasks"]["results"],
        "home-assistant" => &root["home"],
        _ => return,
    };
    let Some(rows) = rows.as_array() else { return };
    for block in card {
        if let Block::Lines(lines) = block {
            for (line, row) in lines.iter_mut().zip(rows) {
                if let Some(key) = row[if id == "todoist" { "id" } else { "post" }].as_str() {
                    line.action = Some(Action::PluginPost(intern(id), key.into()));
                }
            }
        }
    }
}

impl Spec {
    pub fn has_action(&self, face: &Face, key: &str) -> bool {
        face.card.iter().any(|b| matches!(b, Block::Lines(lines) if lines.iter().any(|line|
            matches!(&line.action, Some(Action::PluginPost(id, k)) if *id == self.id && k == key))))
    }

    /// Derive the destination and credentials from the same read request, never from a card URL.
    pub fn prepare_post(&self, key: &str, cfg: &BTreeMap<String, String>, secrets: &BTreeMap<String, String>, now: Now)
        -> Result<PreparedRequest, String>
    {
        let invalid = crate::t!("Không tìm thấy dữ liệu, hãy xem lại tên hoặc mã", "Not found. Check the name or ID");
        let mut req = self.prepare_request(0, &Map::new(), cfg, secrets, now)?.ok_or(invalid)?;
        match self.id.as_str() {
            "home-assistant" if cfg.get("entities").is_some_and(|s| entities(s).any(|id| id == key)) => {
                let domain = switch_domain(key).ok_or(invalid)?;
                let origin = req.url.strip_suffix("/api/states").ok_or(invalid)?;
                req.url = format!("{origin}/api/services/{domain}/toggle");
                req.body = Some(json!({"entity_id":key}).to_string());
            }
            "todoist" if !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric()) => {
                let (base, _) = req.url.split_once("/filter?").ok_or(invalid)?;
                req.url = format!("{base}/{key}/close");
            }
            _ => return Err(invalid.into()),
        }
        req.no_redirect = true;
        req.method = "POST".into();
        Ok(req)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(id: &str) -> (Spec, BTreeMap<String, String>, Value, Now) {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let toml = std::fs::read_to_string(dir.join(format!("../platform/plugin/{id}/plugin.toml"))).unwrap();
        let sample = std::fs::read(dir.join(format!("../app/tests/plugin/{id}.json"))).unwrap();
        let v: Value = serde_json::from_slice(&sample).unwrap();
        let fields = serde_json::from_value(v["field"].clone()).unwrap();
        (Spec::parse(id, &toml).unwrap(), fields, v["data"].clone(), Now { unix: 1_798_167_600, tz: 25200 })
    }

    #[test]
    fn football_fixture() {
        let (spec, cfg, data, now) = fixture("football");
        let face = spec.render(data.as_object().unwrap(), &cfg, now);
        assert!(matches!(face.card.first(), Some(Block::Hero(hero)) if hero.value == "2–1"), "{face:?}");
        assert!(!face.chip.is_empty());
        let read = spec.prepare_request(0, &Map::new(), &cfg, &BTreeMap::new(), now).unwrap().unwrap();
        assert!(read.url.contains("/competitions/PL/matches?dateFrom=2026-12-24"));
        let later = spec.render(data.as_object().unwrap(), &cfg, Now::utc(now.unix + 86400));
        assert!(later.card.len() > 1);
    }

    #[test]
    fn formula_one_fixture() {
        let (spec, cfg, data, now) = fixture("formula-one");
        let face = spec.render(data.as_object().unwrap(), &cfg, now);
        assert!(matches!(face.card.first(), Some(Block::Hero(hero)) if hero.value == fmt::until(0, 36000)), "{face:?}");
        assert!(matches!(&face.card[0], Block::Hero(hero) if hero.unit == "Q"));
    }

    #[test]
    fn anilist_fixture() {
        let (spec, cfg, data, now) = fixture("anilist");
        let face = spec.render(data.as_object().unwrap(), &cfg, now);
        assert!(matches!(face.card.first(), Some(Block::Hero(hero)) if hero.value == fmt::until(0, 32400)), "{face:?}");
        assert!(matches!(&face.card[1], Block::Lines(rows) if rows.len() == 3));
    }

    #[test]
    fn chess_fixture() {
        let (spec, cfg, data, now) = fixture("chess");
        let face = spec.render(data.as_object().unwrap(), &cfg, now);
        assert!(matches!(face.card.first(), Some(Block::Hero(hero)) if hero.value == "1675"), "{face:?}");
        let alt = json!({"stats":{"chess_rapid":{"last":{"rating":1501}}},"games":{"games":[
            {"white":{"username":"pine","result":"win"},"black":{"username":"mintrook","result":"resigned"}}]}});
        let other = spec.render(alt.as_object().unwrap(), &cfg, now);
        assert!(matches!(&other.card[0], Block::Hero(h) if h.value == "1501"));
        assert!(matches!(other.card.last(), Some(Block::Lines(rows)) if rows[0].value == "0–1"));
    }

    #[test]
    fn todoist_fixture() {
        let (spec, cfg, data, now) = fixture("todoist");
        let face = spec.render(data.as_object().unwrap(), &cfg, now);
        assert!(matches!(face.card.first(), Some(Block::Hero(hero)) if hero.value == "3"), "{face:?}");
        assert!(spec.has_action(&face, "2"));
        let post = spec.prepare_post("2", &cfg, &BTreeMap::new(), now).unwrap();
        assert_eq!(post.url, "https://api.todoist.com/api/v1/tasks/2/close");
        assert!(post.no_redirect && post.method == "POST");
        assert!(spec.prepare_post("../other", &cfg, &BTreeMap::new(), now).is_err());
    }

    #[test]
    fn toggl_fixture() {
        let (spec, cfg, data, now) = fixture("toggl");
        let face = spec.render(data.as_object().unwrap(), &cfg, now);
        // One hour, 45 minutes still running, and the half hour after midnight of an entry from last night.
        assert!(matches!(face.card.first(), Some(Block::Hero(hero)) if hero.value == "2:15" && hero.note.contains("09:15")), "{face:?}");
        assert!(matches!(&face.card[1], Block::Lines(rows) if rows.len() == 2 && rows[0].title == "Website" && rows[0].value == "1:45"));
        let secrets = BTreeMap::from([("key".into(), "sample".into())]);
        let get = spec.prepare_request(0, &Map::new(), &cfg, &secrets, now).unwrap().unwrap();
        assert!(get.uses_secret && get.url.ends_with("start_date=2026-12-24&end_date=2026-12-26"), "{}", get.url);
        assert_eq!(get.headers, [("Authorization".to_string(), "Basic c2FtcGxlOmFwaV90b2tlbg==".to_string())]);
        let idle = spec.render(json!({"entries":[]}).as_object().unwrap(), &cfg, now);
        assert!(idle.chip.is_empty(), "{idle:?}");
    }

    #[test]
    fn hacker_news_fixture() {
        let (spec, cfg, data, now) = fixture("hacker-news");
        let face = spec.render(data.as_object().unwrap(), &cfg, now);
        assert!(matches!(face.card.first(), Some(Block::Hero(hero)) if hero.value == "682"), "{face:?}");
        let mut text = data;
        text["front"]["hits"][0]["url"] = Value::Null;
        let card = spec.render(text.as_object().unwrap(), &cfg, now);
        assert!(matches!(&card.card[1], Block::Lines(rows) if matches!(&rows[0].action, Some(Action::Url(url)) if url.ends_with("item?id=0"))));
    }

    #[test]
    fn holidays_fixture() {
        let (spec, cfg, data, now) = fixture("holidays");
        let face = spec.render(data.as_object().unwrap(), &cfg, now);
        assert!(matches!(face.card.first(), Some(Block::Hero(hero)) if hero.value == fmt::until(0, 7 * 86400)), "{face:?}");
        assert!(matches!(&face.card[1], Block::Lines(rows) if rows[0].value == "06/01"));
    }

    #[test]
    fn lastfm_fixture() {
        let (spec, cfg, data, now) = fixture("lastfm");
        let face = spec.render(data.as_object().unwrap(), &cfg, now);
        assert!(matches!(face.card.first(), Some(Block::Hero(hero)) if hero.value == "32"), "{face:?}");
        let get = spec.prepare_request(0, &Map::new(), &cfg, &BTreeMap::new(), now).unwrap().unwrap();
        assert!(get.uses_secret && get.url.contains("from=1798131600"));
    }

    #[test]
    fn bluesky_fixture() {
        let (spec, cfg, data, now) = fixture("bluesky");
        let face = spec.render(data.as_object().unwrap(), &cfg, now);
        assert!(matches!(face.card.first(), Some(Block::Hero(hero)) if hero.value == "842"), "{face:?}");
        assert!(matches!(&face.card[1], Block::Lines(rows) if rows.len() == 3));
        assert_eq!(clean_input("bluesky", "username", "@mintfox.test"), "mintfox.test");
    }

    #[test]
    fn codeforces_fixture() {
        let (spec, cfg, data, now) = fixture("codeforces");
        let face = spec.render(data.as_object().unwrap(), &cfg, now);
        assert!(matches!(face.card.first(), Some(Block::Hero(hero)) if hero.value == "1642"), "{face:?}");
        assert!(matches!(&face.card[1], Block::Lines(rows) if rows[0].title == "Winter Round"));
    }

    #[test]
    fn tv_shows_fixture() {
        let (spec, cfg, data, now) = fixture("tv-shows");
        let face = spec.render(data.as_object().unwrap(), &cfg, now);
        assert!(matches!(face.card.first(), Some(Block::Hero(hero)) if hero.value == fmt::until(now.unix, 1_798_419_600)), "{face:?}");
        assert!(matches!(&face.card[1], Block::Lines(rows) if rows.len() == 3 && rows[0].title == "The Simpsons" && rows[0].sub.contains("FOX") && rows[2].value == crate::t!("Chưa có ngày", "No date")));
        let r0 = spec.prepare_request(1, &Map::new(), &cfg, &BTreeMap::new(), now).unwrap().unwrap();
        assert_eq!(r0.url, "https://api.tvmaze.com/singlesearch/shows?q=The%20Simpsons&embed=nextepisode");
        let r1 = spec.prepare_request(2, &Map::new(), &cfg, &BTreeMap::new(), now).unwrap().unwrap();
        assert_eq!(r1.url, "https://api.tvmaze.com/shows/44933?embed=nextepisode");
        assert_eq!(clean_input("tv-shows", "shows", "https://www.tvmaze.com/shows/83/the-simpsons"), "83");
    }

    #[test]
    fn on_this_day_fixture() {
        let (spec, cfg, data, now) = fixture("on-this-day");
        let face = spec.render(data.as_object().unwrap(), &cfg, now);
        assert!(matches!(face.card.first(), Some(Block::Hero(hero)) if hero.value == "1991"), "{face:?}");
        assert!(matches!(&face.card[1], Block::Lines(rows) if rows.len() == 4 && matches!(&rows[0].action, Some(Action::Url(u)) if u.contains("wikipedia.org"))));
        let req = spec.prepare_request(0, &Map::new(), &cfg, &BTreeMap::new(), now).unwrap().unwrap();
        assert_eq!(req.url, "https://api.wikimedia.org/feed/v1/wikipedia/en/onthisday/selected/12/25");
        assert!(req.headers.iter().any(|(k, v)| k == "User-Agent" && v.contains("Pilune")));
        for (app_lang, wiki) in [("vi", "en"), ("en", "en"), ("de", "de"), ("pt-br", "pt"), ("zh-cn", "zh"), ("zh-tw", "zh"), ("ja", "en"), ("ko", "en"), ("pl", "en"), ("id", "en")] {
            assert_eq!(wiki_lang(app_lang), wiki, "{app_lang}");
        }
    }

    #[test]
    fn earthquakes_fixture() {
        let (spec, cfg, data, now) = fixture("earthquakes");
        let face = spec.render(data.as_object().unwrap(), &cfg, now);
        assert!(matches!(face.card.first(), Some(Block::Hero(hero)) if hero.value == "M 6,1" || hero.value == "M 6.1"), "{face:?}");
        assert!(matches!(&face.card[1], Block::Lines(rows) if rows.len() == 3 && rows[0].title.contains("Miyako")));
        let comma = BTreeMap::from([("min".into(), "5,0".into())]);
        let req = spec.prepare_request(0, &Map::new(), &comma, &BTreeMap::new(), now).unwrap().unwrap();
        assert!(req.url.contains("minmagnitude=5.0&limit=8&orderby=time"), "{}", req.url);
        let filtered = spec.render(data.as_object().unwrap(), &comma, now);
        assert!(matches!(&filtered.card[1], Block::Lines(rows) if rows.len() == 2));
    }

    #[test]
    fn game_deals_fixture() {
        let (spec, cfg, data, now) = fixture("game-deals");
        let face = spec.render(data.as_object().unwrap(), &cfg, now);
        assert!(matches!(face.card.first(), Some(Block::Hero(hero)) if hero.unit == "-83%"), "{face:?}");
        assert!(matches!(&face.card[1], Block::Lines(rows) if rows.len() == 3
            && rows[0].sub.contains("Steam")
            && matches!(&rows[0].action, Some(Action::Url(u)) if u == "https://www.cheapshark.com/redirect?dealID=abc123%2Fdemo1%3D")));
    }

    #[test]
    fn mastodon_fixture() {
        let (spec, cfg, data, now) = fixture("mastodon");
        let face = spec.render(data.as_object().unwrap(), &cfg, now);
        assert!(matches!(face.card.first(), Some(Block::Hero(hero)) if hero.value == "1,4 N" || hero.value == "1.4K"), "{face:?}");
        assert!(matches!(&face.card[1], Block::Lines(rows) if rows.len() == 3
            && rows[0].title == "Clear winter sky over the studio & warm coffee."
            && rows[1].title == "Sketching new taskbar icons with fewer lines."));
        assert_eq!(clean_input("mastodon", "username", "@mintfox@mastodon.social"), "mintfox");
        assert_eq!(clean_input("mastodon", "username", "https://mastodon.social/@mintfox"), "mintfox");
        assert_eq!(clean_input("mastodon", "host", "https://mastodon.social/"), "mastodon.social");
        let req = spec.prepare_request(0, &Map::new(), &cfg, &BTreeMap::new(), now).unwrap().unwrap();
        assert_eq!(req.url, "https://mastodon.social/api/v1/accounts/lookup?acct=mintfox");
    }

    #[test]
    fn wakatime_fixture() {
        let (spec, cfg, data, now) = fixture("wakatime");
        let face = spec.render(data.as_object().unwrap(), &cfg, now);
        assert!(matches!(face.card.first(), Some(Block::Hero(hero)) if hero.value == "3:40" && hero.note.contains("18:45")), "{face:?}");
        assert!(matches!(&face.card[2], Block::Lines(rows) if rows.len() == 3 && rows[0].title == "Rust" && rows[0].value == "11:30"));
        assert!(matches!(&face.card[4], Block::Lines(rows) if rows.len() == 3 && rows[0].title == "pilune" && rows[0].value == "12:30"));
        let secrets = BTreeMap::from([("key".into(), "waka_tok_demo".into())]);
        let req = spec.prepare_request(0, &Map::new(), &cfg, &secrets, now).unwrap().unwrap();
        assert!(req.uses_secret && req.url == "https://api.wakatime.com/api/v1/users/current/status_bar/today");
        assert_eq!(req.headers, [("Authorization".to_string(), "Bearer waka_tok_demo".to_string())]);
    }

    #[test]
    fn adguard_home_fixture() {
        let (spec, cfg, data, now) = fixture("adguard-home");
        let face = spec.render(data.as_object().unwrap(), &cfg, now);
        assert!(matches!(face.card.first(), Some(Block::Hero(hero)) if hero.value.ends_with('%')), "{face:?}");
        assert!(matches!(&face.card[2], Block::Lines(rows) if rows.len() == 1 && rows[0].tone == Tone::Good));
        let secrets = BTreeMap::from([("password".into(), "secret".into())]);
        let status_req = spec.prepare_request(0, &Map::new(), &cfg, &secrets, now).unwrap().unwrap();
        assert_eq!(status_req.url, "http://192.168.1.2:3000/control/status");
        assert!(status_req.no_redirect && status_req.uses_secret);
        assert_eq!(status_req.headers, [("Authorization".to_string(), "Basic YWRtaW46c2VjcmV0".to_string())]);
        let stats_req = spec.prepare_request(1, &Map::new(), &cfg, &secrets, now).unwrap().unwrap();
        assert_eq!(stats_req.url, "http://192.168.1.2:3000/control/stats");
        assert!(stats_req.no_redirect && stats_req.uses_secret);
        let bad_host = BTreeMap::from([("host".into(), "http://example.org".into()), ("user".into(), "admin".into())]);
        assert!(spec.prepare_request(0, &Map::new(), &bad_host, &secrets, now).is_err());
        let mut paused = data;
        paused["status"]["protection_enabled"] = Value::Bool(false);
        let off = spec.render(paused.as_object().unwrap(), &cfg, now);
        assert!(matches!(&off.card[2], Block::Lines(rows) if rows[0].tone == Tone::Bad));
    }

    #[test]
    fn home_only_posts_selected_controls_to_the_configured_origin() {
        let spec = Spec::parse("home-assistant", include_str!("../../../platform/plugin/home-assistant/plugin.toml")).unwrap();
        let cfg = BTreeMap::from([("host".into(), "http://192.168.1.4:8123/".into()),
            ("entities".into(), "light.desk, sensor.room, switch.fan".into())]);
        let secrets = BTreeMap::from([("key".into(), "sample".into())]);
        let now = Now::utc(0);
        let get = spec.prepare_request(0, &Map::new(), &cfg, &secrets, now).unwrap().unwrap();
        assert_eq!(get.method, "GET");
        assert!(get.no_redirect && get.uses_secret);
        let post = spec.prepare_post("light.desk", &cfg, &secrets, now).unwrap();
        assert_eq!(post.url, "http://192.168.1.4:8123/api/services/light/toggle");
        assert!(post.no_redirect && post.method == "POST");
        assert_eq!(post.headers, get.headers);
        for key in ["sensor.room", "light.other", "switch.a/b"] {
            assert!(spec.prepare_post(key, &cfg, &secrets, now).is_err());
        }
        for address in ["http://example.org", "http://8.8.8.8", "http://10.0.0.1@evil.org", "https://x/y", "https://x?y"] {
            assert!(home_url(address).is_err());
        }
        let face = spec.render_json(&[("states",r#"[{"entity_id":"switch.fan","state":"off"},{"entity_id":"sensor.room","state":"on"}]"#)], &cfg, now).unwrap();
        assert!(spec.has_action(&face, "switch.fan"));
        assert!(!spec.has_action(&face, "sensor.room") && !spec.has_action(&face, "light.desk"));
    }
}
