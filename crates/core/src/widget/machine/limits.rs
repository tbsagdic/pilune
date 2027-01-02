use super::*;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Limit {
    pub minutes: u32,
    day: i64,
    extra: u32,
    skip: bool,
    warned: bool,
    reached: bool,
}

impl Limit {
    pub fn minutes_on(&self, day: i64) -> u32 {
        if self.day == day && self.skip {
            return 0;
        }
        self.minutes.min(1440)
            + if self.day == day {
                self.extra.min(1440)
            } else {
                0
            }
    }
}

pub fn action(do_it: Do) -> Action {
    Action::Widget(super::super::Do::Machine(do_it))
}

pub fn label() -> &'static str {
    crate::t!("Giới hạn mỗi ngày", "Daily limit")
}

pub fn skip_label() -> &'static str {
    crate::t!("Bỏ giới hạn hôm nay", "No limit today")
}

pub fn controls(app: &App, name: &str) -> (String, Vec<Button>) {
    let mins = app
        .saved
        .widgets
        .machine
        .limits
        .get(name)
        .map_or(0, |l| l.minutes.min(1440));
    let value = if mins == 0 {
        crate::t!("Tắt", "Off").into()
    } else {
        fmt_hm_mins(mins)
    };
    let set = |s: &str, n| Button::new(s, action(Do::SetLimit(name.into(), n)));
    (
        value,
        vec![
            set(crate::t!("Tắt", "Off"), 0),
            set("−5", mins.saturating_sub(5)),
            set("+5", mins + 5),
            set("+30", mins + 30),
        ],
    )
}

pub(super) fn editor(app: &App, card: &mut Vec<Block>) {
    if let Some(name) = &app.widgets.machine.editing_limit {
        let (value, buttons) = controls(app, name);
        card.push(Block::Lines(vec![Line::new(name, value).under(label())]));
        card.push(Block::Buttons(buttons));
    } else {
        card.push(Block::Note(
            crate::t!(
                "Chọn ứng dụng để đặt giới hạn mỗi ngày",
                "Pick an app to set a daily limit"
            )
            .into(),
        ));
    }
}

pub(super) fn set(app: &mut App, name: String, minutes: u32) {
    let limits = &mut app.saved.widgets.machine.limits;
    if minutes == 0 {
        limits.remove(&name);
    } else {
        limits.insert(
            name,
            Limit {
                minutes: minutes.min(1440),
                ..Limit::default()
            },
        );
    }
    app.unsaved = true;
}

pub(super) fn check(app: &mut App, name: &str, day: i64, used: u32, now: Ms) {
    let Some(l) = app.saved.widgets.machine.limits.get_mut(name) else {
        return;
    };
    if l.day != day {
        *l = Limit {
            minutes: l.minutes,
            day,
            ..Limit::default()
        };
    }
    let end = l.minutes_on(day) * 60;
    if end == 0 || l.reached {
        return;
    }
    if used >= end {
        l.reached = true;
        let msg = crate::tf!("{name} · Hết giờ", "{name} · Time is up");
        app.widgets.machine.limit_prompt = Some((name.into(), msg.clone(), day));
        app.state.pill.show_said(now, msg, 15_000);
    } else if !l.warned && used >= end.saturating_sub(300) && end - used > 240 {
        l.warned = true;
        app.state.pill.show_said(
            now,
            crate::tf!("{name} · Còn 5 phút", "{name} · 5 min left"),
            6_000,
        );
    }
}

pub fn prompt<'a>(app: &'a App, msg: &str) -> Option<(&'a str, i64)> {
    let (name, text, day) = app.widgets.machine.limit_prompt.as_ref()?;
    (msg == text
        && *day == usage_today_num(app)
        && app.saved.widgets.machine.limits.get(name)?.reached)
        .then_some((name, *day))
}

pub(super) fn extend(app: &mut App, name: String, day: i64, skip: bool) {
    if day != usage_today_num(app) {
        return;
    }
    let Some(l) = app.saved.widgets.machine.limits.get_mut(&name) else {
        return;
    };
    if !l.reached || l.day != day {
        return;
    }
    l.skip = skip;
    l.extra = l.extra.saturating_add(15);
    l.warned = false;
    l.reached = false;
    app.widgets.machine.limit_prompt = None;
    app.state.pill.clear_said();
    app.unsaved = true;
}
