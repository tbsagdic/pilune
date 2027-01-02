//! Stops the music by itself, after some minutes or when this song ends.

use crate::app::App;
use crate::data::{Media, MediaKey, Ms};
use crate::lyrics::media_position;
use crate::msg::Effect;

/// A little before the end, so the next song is never heard.
const EARLY_MS: Ms = 700;
/// A song that changes with more than this left was skipped, not finished.
const SKIPPED_MS: Ms = 3_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ends {
    At(Ms),
    Song,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    /// Show or hide the choices.
    Open,
    Minutes(u32),
    Song,
    Off,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct MusicTimer {
    pub open: bool,
    pub ends: Option<Ends>,
}

/// Time until this song is over. `None` when it does not play or has no known end, like a live stream.
fn song_left(media: Option<&Media>, now: Ms) -> Option<Ms> {
    let m = media.filter(|m| m.playing && m.length > 0)?;
    Some(m.length.saturating_sub(media_position(m, now)).saturating_mul(1_000) / Ms::from(m.rate_milli.max(1)))
}

impl App {
    /// Only a song with a known end can be waited for.
    pub fn song_can_end_music(&self) -> bool { self.media.as_ref().is_some_and(|m| m.length > 0) }

    /// Whole minutes until the music stops.
    pub fn music_minutes_left(&self) -> Option<u64> {
        match self.music_timer.ends? {
            Ends::At(at) => Some(at.saturating_sub(self.now).div_ceil(60_000)),
            Ends::Song => None,
        }
    }

    fn music_end(&self, now: Ms) -> Option<Ms> {
        match self.music_timer.ends? {
            Ends::At(at) => Some(at),
            Ends::Song => Some(now.saturating_add(song_left(self.media.as_ref(), now)?.saturating_sub(EARLY_MS))),
        }
    }

    pub(crate) fn set_music_timer(&mut self, now: Ms, what: Do) {
        let ends = match what {
            Do::Open => return self.music_timer.open ^= true,
            Do::Minutes(n) => Some(Ends::At(now.saturating_add(Ms::from(n) * 60_000))),
            Do::Song => Some(Ends::Song),
            Do::Off => None,
        };
        self.music_timer = MusicTimer { open: false, ends };
    }

    fn end_music(&mut self, now: Ms, fx: &mut Vec<Effect>) {
        self.music_timer = MusicTimer::default();
        if self.media.as_ref().is_some_and(|m| m.playing) {
            fx.push(Effect::Media(MediaKey::Toggle));
            self.state.pill.show_said(now, crate::t!("Đã dừng nhạc theo hẹn", "Sleep timer stopped the music").into(), 3_000);
        }
    }

    pub(crate) fn music_timer_tick(&mut self, now: Ms, fx: &mut Vec<Effect>) {
        if self.music_end(now).is_some_and(|at| now >= at) { self.end_music(now, fx); }
    }

    /// Called with the song that plays now and the one before it.
    pub(crate) fn music_timer_song(&mut self, now: Ms, before: Option<&Media>, fx: &mut Vec<Effect>) {
        if self.music_timer.ends != Some(Ends::Song) { return; }
        let name = |m: Option<&Media>| m.map(|m| (m.title.clone(), m.artist.clone()));
        if name(before) != name(self.media.as_ref()) && song_left(before, now).is_some_and(|left| left <= SKIPPED_MS) {
            self.end_music(now, fx);
        }
    }

    /// The end, and each minute before it while the time left can be seen.
    pub(crate) fn music_timer_wake(&self, now: Ms) -> Option<Ms> {
        let at = self.music_end(now)?;
        let minutes = self.panel_open() && self.music_timer.ends != Some(Ends::Song) && at > now;
        Some(if minutes { at - (at - now - 1) / 60_000 * 60_000 } else { at })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::data::Saved;
    use crate::msg::{Action, Event, Msg};

    fn song(title: &str, position: Ms, at: Ms) -> Msg {
        Msg::Event(Event::Media(Some(Media {
            title: title.into(), artist: String::new(), album: String::new(), cover: None, backdrop: None,
            playing: true, position, at, length: 200_000, rate_milli: 1_000,
            can_prev: true, can_next: true, can_seek: true, video: false,
        })))
    }

    fn pauses(fx: &[Effect]) -> usize {
        fx.iter().filter(|e| matches!(e, Effect::Media(MediaKey::Toggle))).count()
    }

    fn set(app: &mut App, now: Ms, what: Do) { app.on(now, Msg::Do(0, Action::MusicTimer(what))); }

    fn mk() -> App { App::new(Config::default(), Saved::default()) }

    #[test]
    fn music_stops_after_the_chosen_minutes() {
        let mut app = mk();
        app.on(0, song("One", 0, 0));
        set(&mut app, 0, Do::Open);
        assert!(app.music_timer.open);
        set(&mut app, 1_000, Do::Minutes(15));
        assert_eq!((app.music_timer.open, app.music_minutes_left()), (false, Some(15)));
        assert!(app.wake_deadlines(1_000).into_iter().flatten().min().is_some_and(|at| at <= 901_000));
        app.on(800_000, song("Two", 0, 800_000));
        assert_eq!(pauses(&app.on(900_999, Msg::Event(Event::Wake))), 0);
        assert_eq!(pauses(&app.on(901_000, Msg::Event(Event::Wake))), 1);
        assert_eq!(pauses(&app.on(902_000, Msg::Event(Event::Wake))), 0, "only once");

        // Music that already stopped is never started again.
        set(&mut app, 903_000, Do::Minutes(15));
        app.on(904_000, Msg::Event(Event::Media(None)));
        assert_eq!(pauses(&app.on(1_803_000, Msg::Event(Event::Wake))), 0);
        assert!(app.music_timer.ends.is_none());

        set(&mut app, 1_900_000, Do::Minutes(15));
        set(&mut app, 1_900_001, Do::Off);
        assert!(app.music_timer.ends.is_none());
    }

    #[test]
    fn music_stops_with_the_song_and_follows_a_skip() {
        let mut app = mk();
        app.on(0, song("One", 0, 0));
        set(&mut app, 0, Do::Song);
        // Skipped halfway: the next song counts instead.
        assert_eq!(pauses(&app.on(50_000, song("Two", 0, 50_000))), 0);
        assert_eq!(app.music_timer.ends, Some(Ends::Song));
        assert_eq!(pauses(&app.on(249_200, Msg::Event(Event::Wake))), 0);
        assert_eq!(pauses(&app.on(249_300, Msg::Event(Event::Wake))), 1);

        // The player was faster than the timer.
        app.on(300_000, song("Three", 199_000, 300_000));
        set(&mut app, 300_100, Do::Song);
        assert_eq!(pauses(&app.on(300_200, song("Four", 0, 300_200))), 1);
    }
}
