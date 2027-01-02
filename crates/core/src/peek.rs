//! Resting on the preview of a window shows the whole window in its place, as long as the pointer stays.

use crate::app::{App, Open};
use crate::data::{Ms, WindowId};
use crate::msg::{Card, Effect, Place};

const WAIT_MS: Ms = 400;
/// Going on to the next preview within this time needs no new wait.
const NEXT_MS: Ms = 300;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct State {
    /// The preview under the pointer and when its window may show.
    over: Option<(WindowId, Ms)>,
    shown: Option<WindowId>,
    ended: Option<Ms>,
}

impl App {
    pub(crate) fn peek_over(&mut self, now: Ms, id: Option<WindowId>) {
        let soon = self.peek.shown.is_some() || self.peek.ended.is_some_and(|at| now.saturating_sub(at) <= NEXT_MS);
        let wait = if soon { 0 } else { WAIT_MS };
        self.peek.over = id.filter(|_| self.config.dock.peek).map(|id| (id, now + wait));
    }

    pub(crate) fn sync_peek(&mut self, now: Ms, fx: &mut Vec<Effect>) {
        let Some((id, at)) = self.peek.over.or(self.peek.shown.map(|id| (id, 0))) else { return };
        let listed = matches!(self.open, Some(Open { place: Place::Card(Card::Windows(_) | Card::Group(_)), .. }))
            && self.apps.iter().flat_map(|a| &a.windows).any(|w| w.id == id);
        if !listed { self.peek.over = None; }
        let next = self.peek.over.filter(|_| now >= at).map(|o| o.0);
        if next == self.peek.shown { return; }
        if next.is_none() { self.peek.ended = Some(now); }
        self.peek.shown = next;
        fx.push(Effect::Peek(next));
    }

    pub(crate) fn peek_deadline(&self, now: Ms) -> Option<Ms> {
        self.peek.over.map(|o| o.1).filter(|&at| at > now)
    }
}

#[cfg(test)]
mod tests {
    use crate::app::App;
    use crate::config::Config;
    use crate::data::{AppEntry, AppWindow, Ms, Saved, WindowId};
    use crate::msg::{Action, Card, Effect, Event, Msg, Place};

    fn app() -> App {
        let mut config = Config::default();
        config.dock.peek = true;
        let mut app = App::new(config, Saved::default());
        let window = |id| AppWindow {
            id, title: format!("{id}"), monitor: 0, minimized: false, active: false, attention: false, used: 0,
        };
        let entry = AppEntry { id: "a".into(), name: "A".into(), icon: None, windows: vec![window(1), window(2)] };
        app.on(0, Msg::Event(Event::Apps(vec![entry])));
        app.on(1, Msg::Do(0, Action::Open(Place::Card(Card::Windows("a".into())))));
        app
    }

    fn peeks(fx: Vec<Effect>) -> Vec<Option<WindowId>> {
        fx.into_iter().filter_map(|e| if let Effect::Peek(id) = e { Some(id) } else { None }).collect()
    }

    fn over(app: &mut App, at: Ms, id: Option<WindowId>) -> Vec<Option<WindowId>> {
        peeks(app.on(at, Msg::Do(0, Action::Peek(id))))
    }

    #[test]
    fn a_window_shows_after_a_rest_and_the_next_one_at_once() {
        let mut app = app();
        assert!(over(&mut app, 100, Some(1)).is_empty());
        assert_eq!(app.wake_deadlines(100).into_iter().flatten().min(), Some(500));
        assert_eq!(peeks(app.on(500, Msg::Event(Event::Wake))), [Some(1)]);
        assert_eq!(over(&mut app, 900, None), [None]);
        assert_eq!(over(&mut app, 910, Some(2)), [Some(2)], "no new wait");
        // A click that closes the previews ends it too.
        assert_eq!(peeks(app.on(1_000, Msg::Do(0, Action::Back))), [None]);
        assert!(peeks(app.on(3_000, Msg::Event(Event::Wake))).is_empty());
    }

    #[test]
    fn it_ends_with_its_window_and_is_on_by_default() {
        let mut app = app();
        over(&mut app, 100, Some(1));
        app.on(500, Msg::Event(Event::Wake));
        assert_eq!(peeks(app.on(600, Msg::Event(Event::Apps(vec![])))), [None]);
        assert!(Config::default().dock.peek, "the taskbar of Windows does it too");
    }
}
