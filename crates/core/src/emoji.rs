//! The emoji tab of the clipboard panel. Names and search words come from Unicode CLDR and are read only while it is open.

use crate::coding::ClipUi;
use crate::msg::{Effect, Nav};
use serde::{Deserialize, Serialize};

const LIST: &str = include_str!("emoji/list.tsv");
/// How many cells a row of the grid has.
pub const COLUMNS: usize = 8;
const RECENT: usize = 32;
/// A search shows its best matches only.
const FOUND: usize = 96;

/// Tells whether this Windows can draw an emoji. The app sets it once at the start.
pub static DRAWS: std::sync::OnceLock<fn(&str) -> bool> = std::sync::OnceLock::new();

/// The first tab is what was used last, the others are the groups of Unicode.
pub const GROUPS: crate::lang::Table<(&'static str, &'static str)> = crate::lang::table!(label, [
    ("🕘", label("Dùng gần đây", "Recently used")),
    ("😀", label("Mặt cười", "Smileys")),
    ("👋", label("Người", "People")),
    ("🐻", label("Động vật và thiên nhiên", "Animals and nature")),
    ("🍔", label("Đồ ăn", "Food")),
    ("🚗", label("Đi lại", "Travel")),
    ("⚽", label("Hoạt động", "Activities")),
    ("💡", label("Đồ vật", "Objects")),
    ("🔣", label("Ký hiệu", "Symbols")),
    ("🏁", label("Cờ", "Flags")),
]);

fn names(code: &str) -> &'static str {
    match code {
        "vi" => include_str!("emoji/vi.txt"),
        "de" => include_str!("emoji/de.txt"),
        "es" => include_str!("emoji/es.txt"),
        "fr" => include_str!("emoji/fr.txt"),
        "id" => include_str!("emoji/id.txt"),
        "it" => include_str!("emoji/it.txt"),
        "ja" => include_str!("emoji/ja.txt"),
        "ko" => include_str!("emoji/ko.txt"),
        "pl" => include_str!("emoji/pl.txt"),
        "pt-br" => include_str!("emoji/pt-br.txt"),
        "ru" => include_str!("emoji/ru.txt"),
        "tr" => include_str!("emoji/tr.txt"),
        "zh-cn" => include_str!("emoji/zh-cn.txt"),
        "zh-tw" => include_str!("emoji/zh-tw.txt"),
        _ => include_str!("emoji/en.txt"),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub recent: Vec<String>,
    /// 0 is the yellow default, 1 to 5 go from light to dark.
    pub tone: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Emoji {
    pub text: &'static str,
    pub name: &'static str,
    group: u8,
    tones: bool,
    words: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    list: Vec<Emoji>,
    /// Places in `list`, in the order of the grid.
    pub shown: Vec<u16>,
    pub group: u8,
    pub at: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Do { Open(bool), Group(u8), Tone(u8), Pick(u16, bool) }

fn toned(text: &str, tone: u8) -> String {
    let mut chars = text.chars();
    let Some(first) = chars.next() else { return String::new() };
    let skin = char::from_u32(0x1F3FA + u32::from(tone));
    skin.filter(|_| (1..=5).contains(&tone)).map_or_else(|| text.into(), |skin| {
        let rest = chars.as_str();
        format!("{first}{skin}{}", rest.strip_prefix('\u{fe0f}').unwrap_or(rest))
    })
}

fn untoned(text: &str) -> String {
    text.chars().filter(|c| !('\u{1F3FB}'..='\u{1F3FF}').contains(c) && *c != '\u{fe0f}').collect()
}

impl State {
    fn new(kept: &Kept) -> Self {
        let code = crate::lang::code();
        let list = LIST.lines().zip(names(code).lines()).zip(names("en").lines()).map(|((row, local), english)| {
            let mut row = row.split('\t');
            let text = row.next().unwrap_or_default();
            let group = row.next().and_then(|g| g.parse::<u8>().ok()).unwrap_or_default() + 1;
            let name = [local, english].into_iter().find(|s| !s.is_empty()).unwrap_or(text);
            Emoji {
                text,
                name: name.split('|').next().unwrap_or(text),
                group,
                tones: row.next() == Some("1"),
                words: crate::search::bare(&if code == "en" { english.into() } else { format!("{local}|{english}") }),
            }
        }).filter(|e| DRAWS.get().is_none_or(|draws| draws(e.text))).collect();
        let mut state = Self { list, shown: vec![], group: u8::from(kept.recent.is_empty()), at: 0 };
        state.show("", kept);
        state
    }

    fn show(&mut self, query: &str, kept: &Kept) {
        let query = crate::search::bare(query.trim().trim_start_matches(':'));
        self.at = 0;
        let all = || self.list.iter().enumerate();
        self.shown = if !query.is_empty() {
            // A word that starts with the query comes before one that only holds it.
            let rank = |e: &Emoji| {
                let words = || e.words.split('|');
                if words().next() == Some(&query) { 0 }
                else if words().any(|w| w == query) { 1 }
                else if words().any(|w| w.split(' ').any(|w| w.starts_with(&query))) { 2 }
                else { 3 }
            };
            let mut found: Vec<_> = all().filter(|(_, e)| query.split_whitespace().all(|w| e.words.contains(w)))
                .map(|(i, e)| (rank(e), i as u16)).collect();
            found.sort_unstable();
            found.into_iter().take(FOUND).map(|(_, i)| i).collect()
        } else if self.group == 0 {
            kept.recent.iter().filter_map(|r| {
                let plain = untoned(r);
                self.list.iter().position(|e| e.text.chars().filter(|c| *c != '\u{fe0f}').eq(plain.chars())).map(|i| i as u16)
            }).collect()
        } else {
            all().filter(|(_, e)| e.group == self.group).map(|(i, _)| i as u16).collect()
        };
    }

    pub fn get(&self, i: u16) -> &Emoji { &self.list[usize::from(i)] }

    /// As it is typed and drawn, in the chosen skin tone.
    pub fn text(&self, i: u16, tone: u8) -> String {
        let e = self.get(i);
        if e.tones { toned(e.text, tone) } else { e.text.into() }
    }
}

/// Typing `:` first in the clipboard search opens the tab as well.
pub(crate) fn typed(ui: &mut ClipUi, kept: &Kept) {
    if ui.emoji.is_none() && ui.query.starts_with(':') {
        ui.emoji = Some(Box::new(State::new(kept)));
    }
    if let Some(state) = &mut ui.emoji {
        state.show(&ui.query, kept);
        ui.scroll_turn = ui.scroll_turn.wrapping_add(1);
    }
}

impl crate::app::App {
    pub(crate) fn emoji_do(&mut self, what: Do, fx: &mut Vec<Effect>) {
        let (ui, kept) = (&mut self.coding.clip_ui, &mut self.saved.emoji);
        match what {
            Do::Open(on) => {
                ui.scroll_turn = ui.scroll_turn.wrapping_add(1);
                ui.emoji = on.then(|| Box::new(State::new(kept)));
                ui.query.clear();
                ui.query_turn = ui.query_turn.wrapping_add(1);
                if !on { self.coding.sync_clip_selection(); }
            }
            Do::Group(group) => if let Some(state) = &mut ui.emoji {
                ui.scroll_turn = ui.scroll_turn.wrapping_add(1);
                state.group = group;
                ui.query.clear();
                ui.query_turn = ui.query_turn.wrapping_add(1);
                state.show("", kept);
            },
            Do::Tone(tone) => {
                kept.tone = tone.min(5);
                fx.push(Effect::Save(Box::new(self.saved.clone())));
            }
            Do::Pick(i, copy) => {
                let Some(text) = ui.emoji.as_ref().filter(|s| usize::from(i) < s.list.len()).map(|s| s.text(i, kept.tone)) else { return };
                let plain = untoned(&text);
                kept.recent.retain(|r| untoned(r) != plain);
                kept.recent.insert(0, text.clone());
                kept.recent.truncate(RECENT);
                fx.push(Effect::Save(Box::new(self.saved.clone())));
                self.set_open(None, fx);
                fx.push(if copy { Effect::Copy(text) } else { Effect::TypeText(text) });
            }
        }
    }

    pub(crate) fn emoji_nav(&mut self, nav: Nav, fx: &mut Vec<Effect>) {
        let searching = !self.coding.clip_ui.query.is_empty();
        let Some(state) = &mut self.coding.clip_ui.emoji else { return };
        let (at, last) = (state.at, state.shown.len().saturating_sub(1));
        // The search box keeps Left and Right for its own text.
        let row = if searching { 1 } else { COLUMNS };
        let next = match nav {
            Nav::Up => at.saturating_sub(row),
            Nav::Down => (at + row).min(last),
            Nav::Left if at == 0 => return self.emoji_do(Do::Open(false), fx),
            Nav::Left => at - 1,
            Nav::Right => (at + 1).min(last),
            Nav::Enter { ctrl, .. } => {
                if let Some(&i) = state.shown.get(at) { self.emoji_do(Do::Pick(i, ctrl), fx); }
                return;
            }
            _ => return,
        };
        state.at = next;
        self.coding.clip_ui.scroll_turn = self.coding.clip_ui.scroll_turn.wrapping_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_names_every_emoji_and_search_ignores_accents() {
        let rows = LIST.lines().count();
        assert!(rows > 1_800);
        for code in crate::lang::LANGUAGES.iter().map(|l| l.0).chain(["vi", "en"]) {
            assert_eq!(names(code).lines().count(), rows, "{code}");
        }
        let mut state = State::new(&Kept::default());
        assert_eq!(state.group, 1, "nothing used yet, so it starts at the smileys");
        for (query, want) in [(":mèo", "🐈"), ("meo", "🐈"), ("cat", "🐈"), ("pizza", "🍕"), ("viet nam", "🇻🇳")] {
            state.show(query, &Kept::default());
            assert!(state.shown.iter().take(24).any(|&i| state.get(i).text == want), "{query}");
        }
        state.show("zzzz", &Kept::default());
        assert!(state.shown.is_empty());
    }

    #[test]
    fn a_pick_keeps_its_tone_and_moves_to_the_front() {
        let mut app = crate::app::App::new(Default::default(), Default::default());
        let mut fx = vec![];
        app.emoji_do(Do::Open(true), &mut fx);
        app.emoji_do(Do::Tone(5), &mut fx);
        app.emoji_do(Do::Group(2), &mut fx);
        let wave = app.coding.clip_ui.emoji.as_ref().unwrap().shown[0];
        app.emoji_do(Do::Pick(wave, false), &mut fx);
        assert!(fx.contains(&Effect::TypeText("👋🏿".into())), "{fx:?}");
        for turn in 0..2 {
            app.emoji_do(Do::Open(true), &mut fx);
            let state = app.coding.clip_ui.emoji.as_ref().unwrap();
            assert_eq!((state.group, state.shown.len()), (0, 1), "{turn}");
            app.emoji_nav(Nav::Enter { ctrl: true, shift: false }, &mut fx);
        }
        assert!(fx.contains(&Effect::Copy("👋🏿".into())));
        assert_eq!(app.saved.emoji.recent, ["👋🏿"]);
        assert_eq!(toned("✌️", 1), "✌🏻");
    }
}
