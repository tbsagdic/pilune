//! Background sounds: which one plays, how loud, and when it stops. The sounds themselves are made in `platform`.

use super::{Bit, Face, Tone};
use crate::app::{App, Open};
use crate::data::Ms;
use crate::msg::{Action, Card, Effect, Place};
use serde::{Deserialize, Serialize};

pub const ID: &str = "background_sounds";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sound {
    #[default]
    Rain,
    Waves,
    Wind,
    Brown,
    Pink,
    White,
}

impl Sound {
    pub const ALL: [Self; 6] = [Self::Rain, Self::Waves, Self::Wind, Self::Brown, Self::Pink, Self::White];

    pub fn name(self) -> &'static str {
        match self {
            Self::Rain => crate::t!("Mưa", "Rain"),
            Self::Waves => crate::t!("Sóng biển", "Waves"),
            Self::Wind => crate::t!("Gió", "Wind"),
            Self::Brown => crate::t!("Ồn nâu", "Brown noise"),
            Self::Pink => crate::t!("Ồn hồng", "Pink noise"),
            Self::White => crate::t!("Ồn trắng", "White noise"),
        }
    }
}

/// When a sound ends by itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stop {
    #[default]
    Never,
    Minutes(u8),
    /// Together with the focus session that runs now or starts next.
    Focus,
}

impl Stop {
    pub const ALL: [Self; 5] = [Self::Never, Self::Minutes(15), Self::Minutes(30), Self::Minutes(60), Self::Focus];

    pub fn name(self) -> String {
        match self {
            Self::Never => crate::t!("Không", "Off").into(),
            Self::Minutes(n) => crate::tf!("{n} phút", "{n} min"),
            Self::Focus => crate::t!("Tập trung", "Focus timer").into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub sound: Sound,
    /// 0 to 100, apart from the volume of Windows.
    pub volume: u8,
    pub stop: Stop,
}

impl Default for Kept {
    fn default() -> Self { Self { sound: Sound::Rain, volume: 50, stop: Stop::Never } }
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub playing: bool,
    pub stop_at: Option<Ms>,
    /// A focus session was running at the last look.
    focus: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    /// Play this one, or stop it if it plays.
    Pick(Sound),
    Toggle,
    Volume(u8),
    /// The volume slider was let go.
    Keep,
    Stop(Stop),
}

pub fn action(d: Do) -> Action { Action::Widget(super::Do::Sounds(d)) }

impl App {
    /// The sound that plays, and its volume.
    pub fn background_sound(&self) -> Option<Sound> {
        self.widgets.sounds.playing.then_some(self.saved.widgets.sounds.sound)
    }

    fn send_sound(&self, fx: &mut Vec<Effect>) {
        fx.push(Effect::Widget(super::Ask::Sounds(self.background_sound(), self.saved.widgets.sounds.volume)));
    }

    fn plan_stop(&mut self, now: Ms) {
        let minutes = match self.saved.widgets.sounds.stop {
            Stop::Minutes(n) => Some(Ms::from(n) * 60_000),
            _ => None,
        };
        self.widgets.sounds.stop_at = minutes.filter(|_| self.widgets.sounds.playing).map(|m| now.saturating_add(m));
        self.widgets.sounds.focus = self.is_focus();
    }

    pub(crate) fn sounds_failed(&mut self, now: Ms) {
        if std::mem::take(&mut self.widgets.sounds.playing) {
            self.widgets.sounds.stop_at = None;
            self.state.pill.show_said(now, crate::t!("Không mở được loa", "Could not open the speakers").into(), 3_000);
        }
    }
}

pub(super) fn act(app: &mut App, now: Ms, what: Do, fx: &mut Vec<Effect>) {
    let (kept, state) = (&mut app.saved.widgets.sounds, &mut app.widgets.sounds);
    match what {
        Do::Pick(sound) => {
            state.playing = !state.playing || kept.sound != sound;
            kept.sound = sound;
            app.plan_stop(now);
            app.send_sound(fx);
        }
        Do::Toggle => {
            state.playing = !state.playing;
            app.plan_stop(now);
            return app.send_sound(fx);
        }
        Do::Volume(v) => {
            kept.volume = v.min(100);
            if state.playing { app.send_sound(fx); }
            return;
        }
        Do::Keep => {}
        Do::Stop(stop) => {
            kept.stop = stop;
            app.plan_stop(now);
        }
    }
    fx.push(Effect::Save(Box::new(app.saved.clone())));
}

pub(super) fn tick(app: &mut App, now: Ms, fx: &mut Vec<Effect>) {
    if !app.widgets.sounds.playing { return; }
    let focus = app.is_focus();
    let was = std::mem::replace(&mut app.widgets.sounds.focus, focus);
    let over = app.widgets.sounds.stop_at.is_some_and(|at| now >= at)
        || app.saved.widgets.sounds.stop == Stop::Focus && was && !focus;
    if over {
        app.widgets.sounds.playing = false;
        app.widgets.sounds.stop_at = None;
        app.send_sound(fx);
    }
}

/// The end, and each minute before it while the time left can be seen.
pub(super) fn wake(app: &App, now: Ms) -> Option<Ms> {
    let at = app.widgets.sounds.stop_at.filter(|at| *at > now)?;
    let seen = app.side_of(ID).is_some() || app.tile_visible(ID) || app.desktop_visible(ID)
        || matches!(app.open, Some(Open { place: Place::Card(Card::Widget(ID)), .. }));
    Some(if seen { at - (at - now - 1) / 60_000 * 60_000 } else { at })
}

/// Whole minutes until the sound stops.
pub fn minutes_left(app: &App) -> Option<u64> {
    app.widgets.sounds.stop_at.map(|at| at.saturating_sub(app.now).div_ceil(60_000))
}

/// Only what the bar and the pill show. The card and the desktop draw the sounds themselves.
pub(super) fn face(app: &App) -> Face {
    let mut chip = vec![];
    if let Some(sound) = app.background_sound() {
        chip.push(Bit::Text(sound.name().into(), Tone::Plain));
        chip.extend(minutes_left(app).map(|n| Bit::Text(crate::tf!("{n} phút", "{n} min"), Tone::Muted)));
    }
    Face { chip, card: vec![] }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::data::{Saved, TimerKind};
    use crate::msg::Msg;
    use crate::widget::Ask;

    fn run(app: &mut App, now: Ms, what: Do) -> Vec<Effect> { app.on(now, Msg::Do(0, action(what))) }

    fn asked(fx: &[Effect]) -> Option<(Option<Sound>, u8)> {
        fx.iter().find_map(|e| if let Effect::Widget(Ask::Sounds(s, v)) = e { Some((*s, *v)) } else { None })
    }

    #[test]
    fn a_sound_starts_changes_and_stops() {
        let mut app = App::new(Config::default(), Saved::default());
        assert_eq!(asked(&run(&mut app, 0, Do::Volume(30))), None, "a silent widget stays silent");
        assert_eq!(asked(&run(&mut app, 1, Do::Pick(Sound::Waves))), Some((Some(Sound::Waves), 30)));
        assert_eq!(asked(&run(&mut app, 2, Do::Pick(Sound::Brown))), Some((Some(Sound::Brown), 30)));
        assert_eq!(asked(&run(&mut app, 3, Do::Volume(80))), Some((Some(Sound::Brown), 80)));
        assert_eq!(asked(&run(&mut app, 4, Do::Pick(Sound::Brown))), Some((None, 80)));
        assert_eq!(asked(&run(&mut app, 5, Do::Toggle)), Some((Some(Sound::Brown), 80)));
        app.on(6, Msg::Event(crate::msg::Event::SoundsFailed));
        assert!(app.background_sound().is_none());
    }

    #[test]
    fn it_ends_after_its_minutes_or_with_the_focus_session() {
        let mut app = App::new(Config::default(), Saved::default());
        run(&mut app, 0, Do::Stop(Stop::Minutes(15)));
        run(&mut app, 1_000, Do::Pick(Sound::Rain));
        assert_eq!(minutes_left(&app), Some(15));
        assert!(asked(&app.on(900_999, Msg::Event(crate::msg::Event::Wake))).is_none());
        assert_eq!(asked(&app.on(901_000, Msg::Event(crate::msg::Event::Wake))), Some((None, 50)));
        // Without a session it simply goes on. The end of the next one stops it.
        run(&mut app, 902_000, Do::Stop(Stop::Focus));
        run(&mut app, 903_000, Do::Toggle);
        app.on(904_000, Msg::Do(0, Action::StartTimer(TimerKind::Focus, 25)));
        assert!(app.background_sound().is_some());
        let fx = app.on(905_000, Msg::Do(0, Action::StopTimer));
        assert!(asked(&fx).or_else(|| asked(&app.on(905_001, Msg::Event(crate::msg::Event::Wake)))) == Some((None, 50)));
    }
}
