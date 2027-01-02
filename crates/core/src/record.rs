//! Screen recording: what is being recorded and what the pill shows about it. The pictures never pass through here.

use crate::app::App;
use crate::config::{Edit, Value};
use crate::data::{DownloadDone, MonitorId, MonitorInfo, Ms, Rect};
use crate::msg::Effect;
use crate::pill::{FEEDBACK_MS, News};
use crate::snap::rect_intersect;

pub const COUNTDOWN_MS: Ms = 3_000;
/// Encoders refuse smaller pictures.
const SMALLEST: i32 = 160;

/// What goes into the video besides the picture.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Extras {
    pub sound: bool,
    pub microphone: bool,
    pub pointer: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub monitor: MonitorId,
    /// In the coordinates of the whole desktop, inside one display.
    pub area: Rect,
    pub extras: Extras,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Off,
    /// Counting down.
    Soon { at: Ms, plan: Plan },
    /// `since` is missing until the first picture is in the file.
    On { since: Option<Ms>, paused: Option<Ms>, lost: Ms },
    /// The file is being closed.
    Saving,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    /// Choose an area. While recording, this ends the recording.
    Toggle,
    Stop,
    Pause,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Open the capture window for a video.
    Choose,
    /// Show the frame around the area.
    Frame(Plan),
    Start(Plan),
    Pause(bool),
    Stop,
    /// Nothing runs any more: the frame and the recorder go away.
    Clear,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    Chosen(Plan),
    Started,
    Say(String),
    Ended(Result<DownloadDone, String>),
}

/// The part of a selection that lies on one display: the one with most of it. Small selections grow.
pub fn area(region: Rect, monitors: &[MonitorInfo]) -> Option<(MonitorId, Rect)> {
    let size = |r: Rect| i64::from(r.w) * i64::from(r.h);
    let (i, r) = monitors.iter().enumerate()
        .filter_map(|(i, m)| Some((i, rect_intersect(m.rect, region)?)))
        .max_by_key(|&(i, r)| (size(r), std::cmp::Reverse(i)))?;
    let on = monitors[i].rect;
    let grow = |at: i32, length: i32, from: i32, room: i32| {
        let new = (length.max(SMALLEST).min(room)) & !1;
        ((at - (new - length) / 2).clamp(from, from + room - new), new)
    };
    let (x, w) = grow(r.x, r.w, on.x, on.w);
    let (y, h) = grow(r.y, r.h, on.y, on.h);
    Some((i, Rect { x, y, w, h }))
}

impl State {
    pub fn is_on(&self) -> bool { matches!(self, Self::Soon { .. } | Self::On { .. }) }

    /// Recorded time.
    pub fn elapsed(&self, now: Ms) -> Ms {
        match *self {
            Self::On { since: Some(since), paused, lost } => paused.unwrap_or(now).saturating_sub(since).saturating_sub(lost),
            _ => 0,
        }
    }

    /// The next moment another second is shown.
    fn second(&self, now: Ms) -> Option<Ms> {
        match self {
            Self::Soon { at, .. } => Some(at - at.saturating_sub(now + 1) / 1_000 * 1_000),
            Self::On { since: Some(_), paused: None, .. } => Some(now + 1_000 - self.elapsed(now) % 1_000),
            _ => None,
        }
    }
}

impl App {
    pub(crate) fn record_do(&mut self, now: Ms, what: Do, fx: &mut Vec<Effect>) {
        match (what, self.record) {
            (Do::Toggle, State::Off) => {
                self.set_open(None, fx);
                fx.push(Effect::Record(Ask::Choose));
            }
            (Do::Toggle | Do::Stop, State::Soon { .. }) => {
                self.record = State::Off;
                fx.push(Effect::Record(Ask::Clear));
                self.state.pill.show_said(now, crate::t!("Đã huỷ quay", "Recording cancelled").into(), FEEDBACK_MS);
            }
            (Do::Toggle | Do::Stop, State::On { .. }) => {
                self.record = State::Saving;
                fx.push(Effect::Record(Ask::Stop));
            }
            (Do::Pause, State::On { since, paused, lost }) => {
                self.record = match paused {
                    Some(at) => State::On { since, paused: None, lost: lost + now.saturating_sub(at) },
                    None => State::On { since, paused: Some(now), lost },
                };
                fx.push(Effect::Record(Ask::Pause(paused.is_none())));
            }
            _ => {}
        }
    }

    pub(crate) fn record_heard(&mut self, now: Ms, heard: Heard, fx: &mut Vec<Effect>) {
        match heard {
            Heard::Chosen(plan) if self.record == State::Off => {
                // The choices on the toolbar are there again next time.
                let (old, new) = (self.config.record.extras(), plan.extras);
                for (key, old, new) in [
                    ("sound", old.sound, new.sound), ("microphone", old.microphone, new.microphone), ("pointer", old.pointer, new.pointer),
                ] {
                    if old != new { fx.push(Effect::EditConfig(Edit::Put("record".into(), key.into(), Value::Bool(new)))); }
                }
                let wait = if self.config.record.countdown { COUNTDOWN_MS } else { 0 };
                self.record = State::Soon { at: now + wait, plan };
                fx.push(Effect::Record(Ask::Frame(plan)));
                self.record_tick(now, fx);
            }
            Heard::Chosen(_) => {}
            Heard::Started => {
                if let State::On { since: since @ None, paused, .. } = &mut self.record {
                    *since = Some(now);
                    if let Some(at) = paused { *at = now; }
                }
            }
            Heard::Say(text) => self.state.pill.show_said(now, text, 4_000),
            Heard::Ended(result) => {
                self.record = State::Off;
                fx.push(Effect::Record(Ask::Clear));
                match result {
                    Ok(file) => self.state.pill.push(now, News::Recorded(file), false),
                    Err(why) => self.state.pill.show_said(now, why, 6_000),
                }
            }
        }
    }

    pub(crate) fn record_tick(&mut self, now: Ms, fx: &mut Vec<Effect>) {
        if let State::Soon { at, plan } = self.record && now >= at {
            self.record = State::On { since: None, paused: None, lost: 0 };
            fx.push(Effect::Record(Ask::Start(plan)));
        }
    }

    /// The file is finished before the PC sleeps.
    pub(crate) fn record_sleep(&mut self, now: Ms, fx: &mut Vec<Effect>) {
        if self.record.is_on() { self.record_do(now, Do::Stop, fx); }
    }

    pub(crate) fn record_wake(&self, now: Ms) -> Option<Ms> {
        // Only the end of the countdown matters while nobody can see the seconds.
        let seen = !self.away && self.pill == crate::app::Pill::Recording;
        match self.record {
            State::Soon { at, .. } if !seen => Some(at),
            _ if seen => self.record.second(now),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Pill;
    use crate::msg::{Action, Event, Hot, Msg, Sys};

    fn app() -> App { App::new(crate::config::Config::default(), Default::default()) }
    fn plan() -> Plan {
        let extras = Extras { sound: true, microphone: false, pointer: true };
        Plan { monitor: 0, area: Rect { x: 0, y: 0, w: 400, h: 300 }, extras }
    }
    fn act(app: &mut App, now: Ms, what: Do) -> Vec<Ask> { asks(app.on(now, Msg::Do(0, Action::Record(what)))) }
    fn hear(app: &mut App, now: Ms, heard: Heard) -> Vec<Ask> { asks(app.on(now, Msg::Event(Event::Record(heard)))) }
    fn asks(fx: Vec<Effect>) -> Vec<Ask> {
        fx.into_iter().filter_map(|e| if let Effect::Record(a) = e { Some(a) } else { None }).collect()
    }

    #[test]
    fn a_selection_ends_up_on_one_display() {
        let on = |x, w| MonitorInfo { rect: Rect { x, y: 0, w, h: 1_080 }, scale: 1.0, hz: 60 };
        let two = [on(0, 1_920), on(-1_280, 1_280)];
        let r = |x, y, w, h| Rect { x, y, w, h };
        assert_eq!(area(r(100, 100, 801, 601), &two), Some((0, r(100, 100, 800, 600))));
        assert_eq!(area(r(-900, 0, 1_000, 500), &two), Some((1, r(-900, 0, 900, 500))));
        assert_eq!(area(two[1].rect, &two), Some((1, two[1].rect)));
        assert_eq!(area(r(1_900, 1_070, 20, 10), &two), Some((0, r(1_760, 920, 160, 160))));
        assert_eq!(area(r(9_000, 0, 50, 50), &two), None);
    }

    #[test]
    fn a_recording_counts_down_pauses_and_ends_with_its_file() {
        let mut app = app();
        assert_eq!(act(&mut app, 0, Do::Toggle), [Ask::Choose]);
        assert_eq!(app.record, State::Off, "nothing runs while the area is chosen");
        assert_eq!(hear(&mut app, 1_000, Heard::Chosen(plan())), [Ask::Frame(plan())]);
        assert_eq!(app.pill, Pill::Recording);
        assert_eq!(app.record_wake(1_000), Some(2_000));
        assert_eq!(app.record_wake(3_500), Some(4_000));
        assert!(asks(app.on(3_999, Msg::Event(Event::Wake))).is_empty());
        assert_eq!(asks(app.on(4_000, Msg::Event(Event::Wake))), [Ask::Start(plan())]);
        assert_eq!(app.record.elapsed(4_200), 0, "the time starts with the first picture");
        hear(&mut app, 4_300, Heard::Started);
        assert_eq!(app.record.elapsed(6_300), 2_000);
        assert_eq!(app.record_wake(6_400), Some(7_300));
        assert_eq!(act(&mut app, 7_300, Do::Pause), [Ask::Pause(true)]);
        assert_eq!((app.record.elapsed(60_000), app.record_wake(60_000)), (3_000, None));
        assert_eq!(act(&mut app, 60_000, Do::Pause), [Ask::Pause(false)]);
        assert_eq!(app.record.elapsed(61_000), 4_000);
        assert_eq!(act(&mut app, 61_000, Do::Toggle), [Ask::Stop], "the same key ends it");
        assert!(act(&mut app, 61_010, Do::Toggle).is_empty(), "not again while the file is written");
        let file = DownloadDone { name: "a.mp4".into(), path: r"C:\Videos\a.mp4".into() };
        assert_eq!(hear(&mut app, 61_500, Heard::Ended(Ok(file.clone()))), [Ask::Clear]);
        assert_eq!((app.record, &app.pill), (State::Off, &Pill::Recorded(file.clone())));
        let fx = app.on(62_000, Msg::Do(0, Action::PillClick));
        assert!(fx.contains(&Effect::OpenFile(file.path)));
    }

    #[test]
    fn choices_on_the_toolbar_are_kept() {
        let mut app = app();
        let mut plan = plan();
        plan.extras = Extras { sound: false, microphone: true, pointer: true };
        let mut text = String::new();
        for effect in app.on(0, Msg::Event(Event::Record(Heard::Chosen(plan)))) {
            if let Effect::EditConfig(edit) = effect { text = crate::config::edit(&text, &edit).unwrap(); }
        }
        assert_eq!(crate::config::parse(&text).unwrap().record.extras(), plan.extras);
    }

    #[test]
    fn it_can_be_cancelled_and_is_finished_before_sleep() {
        let mut app = app();
        hear(&mut app, 0, Heard::Chosen(plan()));
        assert_eq!(act(&mut app, 500, Do::Stop), [Ask::Clear]);
        assert!(asks(app.on(9_000, Msg::Event(Event::Wake))).is_empty());
        app.config.record.countdown = false;
        assert_eq!(hear(&mut app, 10_000, Heard::Chosen(plan())), [Ask::Frame(plan()), Ask::Start(plan())]);
        hear(&mut app, 10_100, Heard::Started);
        assert_eq!(asks(app.on(12_000, Msg::Event(Event::Suspended(true)))), [Ask::Stop]);
        hear(&mut app, 12_200, Heard::Ended(Err("full".into())));
        assert_eq!((app.record, &app.pill), (State::Off, &Pill::Said("full".into())));
    }

    #[test]
    fn every_way_in_opens_the_choice() {
        let mut app = app();
        for action in [Action::Sys(Sys::Record), Action::Hot(Hot::Record), Action::Record(Do::Toggle)] {
            assert_eq!(asks(app.on(0, Msg::Do(0, action))), [Ask::Choose]);
        }
        for text in ["quay man hinh", "record screen"] {
            app.on(1, Msg::Do(0, Action::StartButton));
            app.on(2, Msg::Do(0, Action::StartType(text.into())));
            assert_eq!(app.start.found.first(), Some(&crate::search::Found::Setting(crate::search::Setting::Record)), "{text}");
            assert_eq!(asks(app.on(3, Msg::Do(0, Action::StartRun(0)))), [Ask::Choose], "{text}");
        }
    }
}
