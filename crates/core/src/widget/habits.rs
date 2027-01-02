//! Local daily habits. Dates are civil days, independent of DST and UTC offsets.
use super::{Bit, Block, Button, Choice, End, Face, Field, Line};
use crate::{app::App, msg::{Action, Effect}, t, tf};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Habit {
    pub id: u32,
    pub name: String,
    pub days: u8,
    pub done: BTreeSet<i64>,
}

impl Habit {
    pub fn due(&self, day: i64) -> bool {
        self.days & (1 << super::time::weekday_of(day)) != 0
    }

    // Today is still open. Only missed scheduled days before today break the streak.
    pub fn streak(&self, today: i64) -> usize {
        if self.days & 127 == 0 { return 0; }
        let mut day = today;
        let mut n = 0;
        while n < self.done.len() {
            if self.due(day) {
                if self.done.contains(&day) { n += 1; }
                else if day != today { break; }
            }
            day -= 1;
        }
        n
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub items: Vec<Habit>,
    pub hide_done: bool,
}

pub fn today(app: &App) -> i64 {
    let c = app.clock;
    super::time::day_number(c.year, c.month, c.day)
}

impl Kept {
    pub fn count(&self, day: i64) -> (usize, usize) {
        self.items.iter().filter(|h| h.due(day)).fold((0, 0), |(n, total), h| {
            (n + usize::from(h.done.contains(&day)), total + 1)
        })
    }

    pub fn visible(&self, day: i64) -> bool {
        let (n, total) = self.count(day);
        !self.hide_done || self.items.is_empty() || n != total
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Add(String), Edit(Option<u32>), Rename(String), Remove(u32),
    Move(u32, bool), Toggle(u32), Day(u32, u8), Hide,
}

pub fn action(d: Do) -> Action { Action::Widget(super::Do::Habit(d)) }

pub(super) fn act(app: &mut App, d: Do, fx: &mut Vec<Effect>) {
    let day = today(app);
    let data = &mut app.saved.widgets.habits;
    let items = &mut data.items;
    let clean = |s: String| s.trim().chars().take(64).collect::<String>();
    match d {
        Do::Edit(id) => { app.widgets.edit_habit = id; return; }
        Do::Add(s) => {
            let name = clean(s);
            if name.is_empty() || items.len() >= 32 { return; }
            let id = (1..).find(|id| items.iter().all(|h| h.id != *id)).unwrap();
            items.push(Habit { id, name, days: 127, done: BTreeSet::new() });
        }
        Do::Rename(s) => {
            let name = clean(s);
            let Some(h) = items.iter_mut().find(|h| Some(h.id) == app.widgets.edit_habit) else { return };
            if name.is_empty() { return; }
            h.name = name;
        }
        Do::Hide => data.hide_done ^= true,
        Do::Remove(id) => {
            items.retain(|h| h.id != id);
            app.widgets.edit_habit = None;
        }
        Do::Move(id, up) => {
            let Some(i) = items.iter().position(|h| h.id == id) else { return };
            let j = if up { i.saturating_sub(1) } else { (i + 1).min(items.len() - 1) };
            items.swap(i, j);
        }
        Do::Toggle(id) => {
            let Some(h) = items.iter_mut().find(|h| h.id == id && h.due(day)) else { return };
            if !h.done.insert(day) { h.done.remove(&day); }
        }
        Do::Day(id, i) => {
            let Some(h) = items.iter_mut().find(|h| h.id == id) else { return };
            if i >= 7 || h.days == 1 << i { return; }
            h.days ^= 1 << i;
        }
    }
    fx.push(Effect::Save(Box::new(app.saved.clone())));
}

pub fn streak_label(h: &Habit, day: i64) -> String {
    match h.streak(day) {
        0 => String::new(),
        n => tf!("Chuỗi {n}", "Streak {n}"),
    }
}

pub(super) fn face(app: &App) -> Face {
    let data = &app.saved.widgets.habits;
    let day = today(app);
    let (n, total) = data.count(day);
    let chip = vec![Bit::Number(format!("{n}/{total}"))];
    let mut card = vec![];
    if let Some((i, h)) = data.items.iter().enumerate().find(|(_, h)| Some(h.id) == app.widgets.edit_habit) {
        let id = h.id;
        card.push(Block::Section(h.name.clone()));
        card.push(Block::Field(Field { hint: t!("Đổi tên", "Rename").into(), make: |s| action(Do::Rename(s)) }));
        card.push(Block::Choices((0..7).map(|i| Choice {
            label: crate::fmt::weekday(i).into(), on: h.days & (1 << i) != 0, action: action(Do::Day(id, i)),
        }).collect()));
        let mut buttons = vec![];
        if i > 0 { buttons.push(Button::new(t!("Lên", "Up"), action(Do::Move(id, true)))); }
        if i + 1 < data.items.len() { buttons.push(Button::new(t!("Xuống", "Down"), action(Do::Move(id, false)))); }
        buttons.push(Button::new(t!("Bỏ", "Remove"), action(Do::Remove(id))));
        buttons.push(Button::new(t!("Xong", "Done"), action(Do::Edit(None))).main());
        card.push(Block::Buttons(buttons));
    } else {
        if data.items.len() < 32 {
            card.push(Block::Field(Field { hint: t!("Thêm thói quen", "Add habit").into(), make: |s| action(Do::Add(s)) }));
        }
        let mut lines = vec![];
        for h in &data.items {
            let mut line = Line::new(&h.name, streak_label(h, day)).action(action(Do::Edit(Some(h.id))));
            if h.due(day) {
                line.end = End::Check(h.done.contains(&day), action(Do::Toggle(h.id)));
            } else {
                line.sub = (0..7).filter(|i| h.days & (1 << i) != 0).map(crate::fmt::weekday).collect::<Vec<_>>().join(" · ");
            }
            lines.push(line);
        }
        lines.push(Line::new(t!("Ẩn trên thanh khi đã xong", "Hide on bar when done"), "")
            .end(End::Switch(data.hide_done, action(Do::Hide))));
        card.push(Block::Lines(lines));
    }
    Face { chip, card }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_midnight_and_scheduled_streak() {
        let mut app = App::new(Default::default(), Default::default());
        app.clock.year = 2027;
        app.clock.month = 1;
        app.clock.day = 1;
        let mut fx = vec![];
        act(&mut app, Do::Add(" Read ".into()), &mut fx);
        act(&mut app, Do::Add("Walk".into()), &mut fx);
        act(&mut app, Do::Edit(Some(1)), &mut fx);
        act(&mut app, Do::Rename("Book".into()), &mut fx);
        act(&mut app, Do::Move(1, false), &mut fx);
        assert_eq!(app.saved.widgets.habits.items[1].name, "Book");
        act(&mut app, Do::Remove(2), &mut fx);
        act(&mut app, Do::Hide, &mut fx);
        for i in [5, 6] { act(&mut app, Do::Day(1, i), &mut fx); }
        act(&mut app, Do::Toggle(1), &mut fx);
        assert!(!app.saved.widgets.habits.visible(today(&app)));
        app.clock.day = 2;
        act(&mut app, Do::Toggle(1), &mut fx);
        assert_eq!(app.saved.widgets.habits.count(today(&app)), (0, 0));
        app.clock.day = 4;
        assert!(app.saved.widgets.habits.visible(today(&app)));
        assert_eq!(app.saved.widgets.habits.items[0].streak(today(&app)), 1);
        act(&mut app, Do::Toggle(1), &mut fx);
        assert_eq!(app.saved.widgets.habits.items[0].streak(today(&app)), 2);
        app.clock.day = 6;
        assert_eq!(app.saved.widgets.habits.items[0].streak(today(&app)), 0);
        let encoded = serde_json::to_string(&app.saved).unwrap();
        let old = serde_json::from_str(&encoded).unwrap();
        let mut restored = crate::data::Saved::default();
        restored.recover(old);
        assert_eq!(restored.widgets.habits, app.saved.widgets.habits);
        assert!(matches!(fx.last(), Some(Effect::Save(_))));
    }
}
