//! Numbers of the Computer cluster that come onto the bar only while they are high.

use crate::app::App;
use crate::data::Ms;
use crate::msg::Tab;
use crate::settings::Part;

/// How long a value has to stay above its limit before it appears.
const WAIT_MS: Ms = 10_000;
/// How long it has to stay well below the limit before it goes.
const REST_MS: Ms = 30_000;
/// A value this far below its limit counts as well below.
const BELOW: u8 = 10;

/// Keys of the limits in `[machine]`, in the order of [`slot`].
pub const LIMIT_KEYS: [&str; 4] = ["cpu_high", "gpu_high", "ram_high", "disk_high"];
pub const LIMITS: std::ops::RangeInclusive<u8> = 50..=95;

pub fn slot(part: Part) -> usize {
    match part {
        Part::Machine(Tab::Gpu) => 1,
        Part::Machine(Tab::Ram) => 2,
        Part::Disk => 3,
        _ => 0,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Meter {
    shown: bool,
    /// Since when the value has asked for the other state.
    since: Option<Ms>,
}

impl Meter {
    fn step(&mut self, now: Ms, value: u8, limit: u8, held: bool) {
        let asks = if self.shown { value.saturating_add(BELOW) <= limit } else { value >= limit };
        if !asks {
            self.since = None;
            return;
        }
        let waited = now.saturating_sub(*self.since.get_or_insert(now));
        if waited >= if self.shown { REST_MS } else { WAIT_MS } && !(self.shown && held) {
            *self = Self { shown: !self.shown, since: None };
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Meters {
    all: [Meter; 4],
    /// The last sample showed or hid one of them.
    pub changed: bool,
}

impl App {
    /// The numbers the Computer cluster shows right now.
    pub fn meters_on_bar(&self) -> Vec<Part> {
        let quiet = self.config.machine.only_high;
        self.bar_parts("machine").into_iter()
            .filter(|&(part, on)| on && (!quiet || self.meters.all[slot(part)].shown))
            .map(|(part, _)| part).collect()
    }

    pub(crate) fn watch_meters(&mut self, now: Ms, held: bool) {
        if !self.config.machine.only_high {
            self.meters = Meters::default();
            return;
        }
        let s = self.sample;
        let values = [s.cpu, s.gpu.unwrap_or(0), s.ram.percent().min(100), self.widgets.machine.disk_busy.unwrap_or(0)];
        let before = self.meters.all.map(|m| m.shown);
        for ((meter, value), limit) in self.meters.all.iter_mut().zip(values).zip(self.config.machine.limits()) {
            meter.step(now, value, limit, held);
        }
        self.meters.changed = before != self.meters.all.map(|m| m.shown);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::data::{Ram, Sample};
    use crate::msg::{Action, Card, Event, Msg, Place};

    fn app() -> App {
        let mut config = Config::default();
        config.machine.only_high = true;
        config.machine.show = vec!["cpu".into(), "ram".into()];
        App::new(config, crate::data::Saved::default())
    }

    fn run(app: &mut App, seconds: std::ops::Range<u64>, cpu: u8) {
        for s in seconds {
            let ram = Ram { total: 100, used: 20, ..Ram::default() };
            app.on(s * 1000, Msg::Event(Event::Sample(Sample { cpu, ram, gpu: None })));
        }
    }

    #[test]
    fn a_number_comes_after_ten_seconds_and_goes_after_thirty() {
        let mut app = app();
        let cpu = Part::Machine(Tab::Cpu);
        run(&mut app, 0..10, 92);
        assert!(app.meters_on_bar().is_empty());
        run(&mut app, 10..11, 92);
        assert_eq!(app.meters_on_bar(), [cpu], "RAM stays away, it is not high");
        assert!(app.meters.changed);
        // Just below the limit is not calm yet.
        run(&mut app, 11..60, 75);
        assert_eq!(app.meters_on_bar(), [cpu]);
        run(&mut app, 60..90, 20);
        assert_eq!(app.meters_on_bar(), [cpu]);
        run(&mut app, 90..91, 20);
        assert!(app.meters_on_bar().is_empty());
        // A short spike never brings it back.
        run(&mut app, 91..96, 99);
        run(&mut app, 96..97, 10);
        run(&mut app, 97..102, 99);
        assert!(app.meters_on_bar().is_empty());
    }

    #[test]
    fn it_stays_while_something_is_open_and_always_shows_without_the_option() {
        let mut app = app();
        run(&mut app, 0..11, 92);
        app.on(11_000, Msg::Do(0, Action::Open(Place::Card(Card::Machine(Tab::Cpu)))));
        run(&mut app, 11..80, 5);
        assert_eq!(app.meters_on_bar().len(), 1);
        app.on(80_000, Msg::Do(0, Action::Close));
        run(&mut app, 80..81, 5);
        assert!(app.meters_on_bar().is_empty());
        app.config.machine.only_high = false;
        assert_eq!(app.meters_on_bar().len(), 2);
    }
}
