//! Plugin kèm sẵn: dựng cụm và thẻ của từng dịch vụ bằng dữ liệu mẫu đúng cấu trúc trong tài liệu API của họ.
//!
//! Đặt biến môi trường `PILUNE_OUT` là một thư mục thì ảnh được ghi vào đó.

use std::collections::BTreeMap;
use std::path::Path;

use pilune::view::{self, Cluster, Cx};
use pilune_core::msg::{Action, Card};
use pilune_core::plugin::{Now, Spec};
use pilune_core::sample;
use pilune_core::settings::{Settings, Tab};
use pilune_core::widget::*;
use pilune_ui::node::{Kind, Node};
use pilune_ui::{Ink, Laid, layout, paint, sample_pic, save_png};
use serde_json::Value;

/// 10:00 ngày 25/12/2026 ở Hà Nội, cùng mốc với dữ liệu mẫu.
const NOW: Now = Now { unix: 1_798_167_600, tz: 7 * 3_600 };

fn texts(n: &Node<Action>, l: &Laid, out: &mut Vec<String>) {
    match &n.kind {
        Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) => k.iter().zip(&l.kids).for_each(|(c, l)| texts(c, l, out)),
        Kind::Text(t, _) => out.push(t.clone()),
        _ => {}
    }
}

#[test]
fn every_service_draws_from_its_documented_reply() {
    let ink = Ink::new().unwrap();
    use pilune_core::look::Brightness;
    for (language, brightness, folder) in [
        ("vi", Brightness::Dark, "vi-dark"),
        ("vi", Brightness::Light, "vi-light"),
        ("en", Brightness::Dark, "en-dark"),
        ("en", Brightness::Light, "en-light"),
        ("de", Brightness::Dark, "de-dark"),
        ("de", Brightness::Light, "de-light"),
    ] {
        let mut app = sample::app(&|name| sample_pic(&ink, name));
        pilune_core::lang::set(language);
        app.config.appearance.brightness = brightness;
        app.themes[0] = app.themes[0].clone().with(&app.look());
        let output = std::env::var_os("PILUNE_OUT").map(|base| Path::new(&base).join(folder));
        if let Some(dir) = &output { std::fs::create_dir_all(dir).unwrap(); }
        draw(&ink, app, output.as_deref());
    }
}

fn draw(ink: &Ink, mut app: pilune_core::app::App, output: Option<&Path>) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut ids = vec![];
    for dir in std::fs::read_dir(root.join("../platform/plugin")).unwrap() {
        let id = dir.unwrap().file_name().into_string().unwrap();
        let toml = std::fs::read_to_string(root.join("../platform/plugin").join(&id).join("plugin.toml")).unwrap();
        let spec = Spec::parse(&id, &toml).unwrap_or_else(|e| panic!("{id}: {e}"));
        let Ok(sample) = std::fs::read(root.join("tests/plugin").join(format!("{id}.json"))) else { continue };
        let sample: Value = serde_json::from_slice(&sample).unwrap();
        let mut fields: BTreeMap<String, String> = spec.fields.iter().map(|f| (f.key.clone(), f.default.clone())).collect();
        fields.extend(sample["field"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().into())));
        let face = spec.render(sample["data"].as_object().unwrap(), &fields, NOW);
        assert!(!face.chip.is_empty() && face.card.len() > 1, "{id}: mặt trống");
        app.widgets.plugins.push(Plugin {
            id: intern(&id),
            name: spec.name.clone(),
            about: spec.about.clone(),
            group: spec.group.clone(),
            icon: Some(Glyph::Icon(intern(&spec.icon))),
            bundled: true,
            hosts: spec.hosts(&fields),
            command: String::new(),
            fields: spec
                .fields
                .iter()
                .map(|f| PluginField { detail: f.detail.clone(), key: f.key.clone(), name: f.name.clone(), hint: f.hint.clone(), secret: f.secret, value: f.default.clone() })
                .collect(),
            steps: spec.steps.clone(),
            login: None,
            key_page: spec.key_page.clone(),
            help: spec.help.clone(),
            state: PluginState::Ok(NOW.unix),
            face,
        });
        ids.push(id);
    }
    for id in ["home-assistant", "football", "formula-one", "anilist", "chess", "todoist",
        "hacker-news", "holidays", "lastfm", "bluesky", "codeforces", "toggl",
        "tv-shows", "on-this-day", "earthquakes", "game-deals", "mastodon", "wakatime", "adguard-home"] {
        assert!(ids.iter().any(|name| name == id), "{id}");
    }
    assert!(ids.len() >= 45, "{ids:?}");
    for required in ["search-console", "google-analytics", "x", "instagram"] {
        assert!(ids.iter().any(|id| id == required), "thiếu plugin {required} trong {ids:?}");
    }
    let cx = Cx::new(&app, 0, ink);
    // Danh sách và trang chi tiết trong cửa sổ Cài đặt.
    for plugin in [None, Some(intern("stripe")), Some(intern("plausible")), Some(intern("search-console"))] {
        let s = Settings { tab: Tab::Plugins, plugin, ..Settings::default() };
        let f = pilune::frames::settings(&cx, &s);
        let n = f.content.fill(f.fill);
        let laid = layout(ink, &n, 1200.0, 3000.0);
        if let Some(dir) = output {
            let name = format!("settings-plugin-{}.png", plugin.unwrap_or("all"));
            save_png(&paint(ink, &n, &laid, 1.0), &dir.join(name)).unwrap();
        }
    }
    for id in &ids {
        for (name, mut n) in [
            (format!("service-{id}"), view::card(&cx, &Card::Widget(intern(id)))),
            (format!("chip-service-{id}"), view::cluster(&cx, Cluster::Widget(intern(id)))),
        ] {
            // Raw card and chip nodes bypass frame decoration.
            if cx.theme().surface.light {
                pilune::frames::light_content(&mut n);
            }
            let laid = layout(ink, &n, 1200.0, 3000.0);
            if let Some(dir) = output {
                save_png(&paint(ink, &n, &laid, 1.0), &dir.join(format!("{name}.png"))).unwrap();
            }
            let mut seen = vec![];
            texts(&n, &laid, &mut seen);
            assert!(!seen.iter().any(|t| t.contains('{') && t.contains('|')), "{name}: mẫu chưa thay {seen:?}");
        }
    }
}
