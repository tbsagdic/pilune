//! Service-specific projections for bundled cards. Only public fields reach this module's views.
use super::*;
use serde_json::json;

pub(super) fn home_url(address: &str) -> Result<String, String> {
    let origin = address.trim_end_matches('/');
    let (scheme, authority) = origin.split_once("://").unwrap_or(("https", origin));
    let local = authority.split(':').next().unwrap_or("").parse::<std::net::Ipv4Addr>()
        .is_ok_and(|ip| ip.is_private() || ip.is_loopback());
    if !is_valid_host_authority(authority) || !(scheme == "https" || scheme == "http" && local) {
        return Err(crate::t!("tên miền cấu hình không hợp lệ", "invalid configured domain").into());
    }
    Ok(format!("{scheme}://{authority}/api/states"))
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
