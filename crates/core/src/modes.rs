//! Only settings actually changed by a mode belong to its undo record.
use crate::{
    app::App,
    config::{AutoHide, Edit, Value},
    control::Awake,
    data::{PowerMode, Unix, WindowId},
    layout::{self, Spot},
    msg::{Action, Effect, Set},
    presets::Preset,
    search,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Mode {
    pub id: u32,
    pub name: String,
    pub icon: u8,
    pub quiet: Option<bool>,
    pub dark: Option<bool>,
    pub power: Option<PowerMode>,
    pub sound: Option<String>,
    pub awake: Option<bool>,
    pub layout: Option<u32>,
    pub hide: Option<bool>,
    pub apps: Vec<String>,
    pub shortcut: String,
    pub schedule: Option<Schedule>,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub quiet: Option<bool>,
    pub dark: Option<bool>,
    pub power: Option<PowerMode>,
    pub sound: Option<Preset>,
    pub spots: Vec<(WindowId, Spot)>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Active {
    pub id: u32,
    pub name: String,
    #[serde(default)]
    scheduled: bool,
    quiet: Option<(bool, bool)>,
    until: Option<Unix>,
    dark: Option<(bool, bool)>,
    power: Option<(PowerMode, PowerMode)>,
    sound: Option<(Preset, Preset)>,
    awake: Option<(Awake, Awake)>,
    hide: Option<(String, String)>,
    windows: Vec<(String, WindowId, Spot, Spot)>,
}

#[derive(Default, Debug, Clone)]
pub struct State {
    resumed: bool,
    pending: Option<Option<u32>>,
    automatic: bool,
}

fn change<T: PartialEq + Clone>(
    current: Option<T>,
    old: Option<(T, T)>,
    target: Option<T>,
    record: &mut Option<(T, T)>,
) -> Option<T> {
    let current = current?;
    let base = old
        .filter(|(_, set)| *set == current)
        .map_or_else(|| current.clone(), |(before, _)| before);
    let next = target.unwrap_or_else(|| base.clone());
    if next != base {
        *record = Some((base, next.clone()));
    }
    (next != current).then_some(next)
}

fn hide_key(h: AutoHide) -> String {
    match h {
        AutoHide::Never => "never",
        AutoHide::Always => "always",
        AutoHide::Touching => "touching",
        AutoHide::Maximized => "maximized",
    }
    .into()
}

fn same_spot(a: Spot, b: Spot) -> bool {
    a.monitor == b.monitor
        && a.max == b.max
        && (a.max
            || a.cell
                .iter()
                .zip(b.cell)
                .all(|(x, y)| (x - y).abs() < 0.002))
}

impl App {
    pub fn active_mode(&self) -> Option<u32> {
        self.saved.active_mode.as_ref().map(|m| m.id)
    }

    pub(crate) fn resume_mode(&mut self, fx: &mut Vec<Effect>) {
        if self.modes.resumed {
            return;
        }
        self.modes.resumed = true;
        if let Some(m) = self.saved.active_mode.as_ref() {
            if let Some((_, awake)) = m.awake {
                self.control.awake = awake;
                self.awake_check(fx);
            }
            if !self
                .config
                .modes
                .iter()
                .any(|v| Some(v.id) == self.active_mode())
            {
                self.request_mode(None, fx);
            }
        }
    }

    pub(crate) fn toggle_mode(&mut self, id: u32, fx: &mut Vec<Effect>) {
        if self.active_mode() == Some(id) {
            self.request_mode(None, fx)
        } else if self.config.modes.iter().any(|m| m.id == id) {
            self.request_mode(Some(id), fx)
        }
    }

    fn request_mode(&mut self, id: Option<u32>, fx: &mut Vec<Effect>) {
        if self.modes.pending.is_some() {
            return;
        }
        self.modes.pending = Some(id);
        let old = self.saved.active_mode.as_ref();
        let next = self.config.modes.iter().find(|m| Some(m.id) == id);
        let audio =
            old.is_some_and(|m| m.sound.is_some()) || next.is_some_and(|m| m.sound.is_some());
        let layout =
            old.is_some_and(|m| !m.windows.is_empty()) || next.is_some_and(|m| m.layout.is_some());
        let ids = if layout {
            self.apps
                .iter()
                .flat_map(|a| a.windows.iter().map(|w| w.id))
                .collect()
        } else {
            vec![]
        };
        fx.push(Effect::ReadMode(audio, ids));
    }

    pub(crate) fn apply_mode(&mut self, s: Snapshot, fx: &mut Vec<Effect>) {
        let Some(id) = self.modes.pending.take() else {
            return;
        };
        let next = self.config.modes.iter().find(|m| Some(m.id) == id).cloned();
        let mut old = *self.saved.active_mode.take().unwrap_or_default();
        let mut record = Active {
            scheduled: std::mem::take(&mut self.modes.automatic),
            ..Default::default()
        };
        let mut missing = Vec::new();
        let m = next.as_ref();
        if let Some(m) = m {
            record.id = m.id;
            record.name.clone_from(&m.name);
        }
        let mut actions = Vec::new();
        let mut set = |v| actions.push(Effect::Set(v));
        if m.is_some_and(|m| m.quiet.is_some()) && s.quiet.is_none() {
            missing.push(crate::t!("Yên lặng", "Quiet").to_string())
        }
        if m.is_some_and(|m| m.power.is_some()) && s.power.is_none() {
            missing.push(crate::t!("Nguồn", "Power").to_string())
        }
        if self.saved.quiet_until.is_some() {
            old.quiet = None
        }
        if old.until.is_some_and(|end| end <= self.unix()) {
            old.quiet = None;
            old.until = None;
        }
        let until = old
            .quiet
            .filter(|v| Some(v.1) == s.quiet)
            .map_or(self.saved.quiet_until, |_| old.until);
        if let Some(on) = change(
            s.quiet,
            old.quiet,
            m.and_then(|v| v.quiet),
            &mut record.quiet,
        ) {
            self.control.power.quiet = Some(on);
            self.saved.quiet_until = if record.quiet.is_some() { None } else { until };
            set(Set::Quiet(on));
        }
        if record.quiet.is_some() {
            record.until = until
        }
        if let Some(on) = change(s.dark, old.dark, m.and_then(|v| v.dark), &mut record.dark) {
            set(Set::Dark(on))
        }
        if let Some(p) = change(
            s.power,
            old.power,
            m.and_then(|v| v.power),
            &mut record.power,
        ) {
            self.control.power.mode = Some(p);
            set(Set::Mode(p))
        }
        let preset = m.and_then(|v| v.sound.as_ref()).and_then(|name| {
            let p = self
                .saved
                .sound_presets
                .iter()
                .find(|p| p.name == *name && s.sound.is_some());
            if p.is_none() {
                missing.push(name.clone())
            }
            p.cloned()
        });
        let mut current = s.sound;
        if let (Some(c), Some((before, applied))) = (&mut current, &mut old.sound) {
            c.name.clone_from(&applied.name);
            c.device.clone_from(&applied.device);
            if c.mic != applied.mic {
                before.mic = None;
                applied.mic = c.mic;
            }
            if c.output == applied.output {
                if c.level != applied.level {
                    before.level = c.level;
                    applied.level = c.level;
                }
                if c.muted != applied.muted {
                    before.muted = c.muted;
                    applied.muted = c.muted;
                }
            }
        }
        if let Some(p) = change(current, old.sound, preset, &mut record.sound) {
            set(Set::Preset(Box::new(p)))
        }
        let awake = m
            .and_then(|v| v.awake)
            .map(|on| if on { Awake::Always } else { Awake::Off });
        if let Some(a) = change(
            Some(self.control.awake),
            old.awake,
            awake,
            &mut record.awake,
        ) {
            self.control_do(0, Action::Awake(a), &mut actions)
        }
        let hide = m.and_then(|v| v.hide).map(|on| {
            hide_key(if on {
                AutoHide::Always
            } else {
                AutoHide::Never
            })
        });
        if let Some(h) = change(
            Some(hide_key(self.config.bar.auto_hide)),
            old.hide,
            hide,
            &mut record.hide,
        ) {
            actions.push(Effect::EditConfig(Edit::Put(
                "bar".into(),
                "auto_hide".into(),
                Value::Text(h),
            )));
        }
        let mut spots = s.spots;
        let mut restore = vec![];
        for (owner, id, before, after) in old.windows {
            if let Some((_, spot)) = spots.iter_mut().find(|v| v.0 == id)
                && same_spot(*spot, after)
                && self
                    .apps
                    .iter()
                    .any(|a| a.windows.iter().any(|w| w.id == id) && search::trace(&a.id) == owner)
            {
                restore.push((id, before));
                *spot = before;
            }
        }
        if !restore.is_empty() {
            actions.push(Effect::Layout(layout::Ask::Put(restore, true)))
        }
        if let Some(m) = m {
            if let Some(id) = m.layout {
                if self.saved.layouts.iter().any(|l| l.id == id) {
                    self.layout_do(self.now, 0, layout::Do::Use(id), &mut actions);
                    if let Some(Effect::Layout(layout::Ask::Put(list, _))) = actions
                        .iter()
                        .rev()
                        .find(|e| matches!(e, Effect::Layout(_)))
                    {
                        for &(id, after) in list {
                            if let Some(&(_, before)) = spots.iter().find(|v| v.0 == id)
                                && let Some(a) = self
                                    .apps
                                    .iter()
                                    .find(|a| a.windows.iter().any(|w| w.id == id))
                            {
                                record
                                    .windows
                                    .push((search::trace(&a.id), id, before, after));
                            }
                        }
                    }
                } else {
                    missing.push(format!("{} #{id}", crate::t!("Bố cục", "Layouts")))
                }
            }
            for id in &m.apps {
                if self.start.apps.iter().any(|a| a.id == *id)
                    || self.apps.iter().any(|a| a.id == *id)
                {
                    let launch = Effect::Launch(id.clone());
                    if !actions.contains(&launch) {
                        actions.push(launch)
                    }
                } else {
                    missing.push(crate::t!("Ứng dụng", "Apps").into())
                }
            }
            self.saved.active_mode = Some(Box::new(record));
        }
        if !missing.is_empty() {
            self.state.pill.show_said(
                self.now,
                crate::tf!("Không có: {}", "Unavailable: {}", missing.join(", ")),
                3500,
            );
        }
        fx.push(Effect::Save(Box::new(self.saved.clone())));
        fx.extend(actions);
    }
}

pub const MAX: usize = 16;
pub const ICONS: [&str; 6] = [
    "f-desktop",
    "f-gamepad",
    "f-weather-moon",
    "f-drink-coffee",
    "f-timer",
    "f-settings",
];

impl Mode {
    pub fn glyph(&self) -> &'static str {
        ICONS[usize::from(self.icon) % ICONS.len()]
    }
}
impl App {
    pub(crate) fn find_modes(&self, found: &mut Vec<search::Found>) {
        if self.config.modes.is_empty() {
            return;
        }
        let q = search::bare(self.start.query.trim());
        if q.is_empty() {
            return;
        }
        for m in self.config.modes.iter().rev() {
            let name = search::bare(&m.name);
            if !name.contains(&q) {
                continue;
            }
            let current = if self.active_mode() == Some(m.id) {
                crate::t!("Tắt chế độ", "End mode")
            } else {
                crate::t!("Bật chế độ", "Start mode")
            };
            let at = if name == q {
                0
            } else {
                found.len().saturating_sub(1).min(search::ROWS - 1)
            };
            found.insert(
                at,
                search::Found::Mode {
                    id: m.id,
                    title: m.name.clone(),
                    current: current.into(),
                },
            );
            if found.len() > search::ROWS + 1 {
                found.remove(search::ROWS);
            }
        }
    }
}

#[test]
fn named_mode_from_start_and_shortcut() {
    use crate::msg::{Hot, Msg};
    let mut a = App::new(Default::default(), Default::default());
    a.config.modes.push(Mode {
        id: 7,
        name: "Studio".into(),
        ..Default::default()
    });
    a.on(1, Msg::Do(0, Action::StartButton));
    a.on(2, Msg::Do(0, Action::StartType("studio".into())));
    assert!(
        a.on(3, Msg::Do(0, Action::StartRun(0)))
            .contains(&Effect::ReadMode(false, vec![]))
    );
    a.apply_mode(Default::default(), &mut vec![]);
    assert_eq!(a.active_mode(), Some(7));
    assert!(
        a.on(4, Msg::Do(0, Action::Hot(Hot::Mode(0))))
            .contains(&Effect::ReadMode(false, vec![]))
    );
}

/// Local minutes since midnight. Bit zero is Monday, including overnight starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Schedule {
    pub days: u8,
    pub start: u16,
    pub end: u16,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            days: 31,
            start: 9 * 60,
            end: 17 * 60,
        }
    }
}

impl Schedule {
    pub fn valid(self) -> bool {
        self.days > 0
            && self.days < 128
            && self.start < 1440
            && self.end < 1440
            && self.start != self.end
    }
    fn occurrence(self, c: &crate::data::Clock) -> Option<i64> {
        if !self.valid() {
            return None;
        }
        let minute = u16::from(c.hour) * 60 + u16::from(c.minute);
        let yesterday = self.start > self.end && minute < self.end;
        if !yesterday && (minute < self.start || (self.start < self.end && minute >= self.end)) {
            return None;
        }
        let weekday = (c.weekday + 7 - u8::from(yesterday)) % 7;
        (self.days & (1 << weekday) != 0)
            .then(|| (crate::focus::day(c) - i64::from(yesterday)) * 1440 + i64::from(self.start))
    }
}

impl App {
    /// Reuse Windows' minute and clock-change messages, including resume from sleep.
    pub(crate) fn schedule_modes(&mut self, fx: &mut Vec<Effect>) {
        if self.modes.pending.is_some() || self.clock.unix == 0 {
            return;
        }
        let due = self
            .config
            .modes
            .iter()
            .filter_map(|m| Some((m.id, m.schedule?.occurrence(&self.clock)?)))
            .max_by_key(|p| p.1);
        let active = self.saved.active_mode.as_ref();
        let removed = active.is_some_and(|a| !self.config.modes.iter().any(|m| m.id == a.id));
        if let Some((id, _)) = due
            && self.saved.mode_occurrence != due
        {
            self.saved.mode_occurrence = due;
            if self.active_mode() != Some(id) {
                self.modes.automatic = true;
                self.request_mode(Some(id), fx);
            } else {
                fx.push(Effect::Save(Box::new(self.saved.clone())))
            }
        } else if removed || active.is_some_and(|a| a.scheduled && due.map(|p| p.0) != Some(a.id)) {
            self.request_mode(None, fx)
        }
    }
}

#[test]
fn weekday_overnight_manual_stop_and_missed_end() {
    use crate::data::Clock;
    let mut a = App::new(Default::default(), Default::default());
    a.clock = Clock {
        year: 2027,
        month: 1,
        day: 1,
        weekday: 4,
        hour: 23,
        unix: 1,
        ..Default::default()
    };
    let mut fx = vec![];
    a.schedule_modes(&mut fx);
    assert!(fx.is_empty());
    a.config.modes.push(Mode {
        id: 1,
        schedule: Some(Schedule {
            days: 16,
            start: 1320,
            end: 420,
        }),
        ..Default::default()
    });
    a.schedule_modes(&mut fx);
    assert_eq!(fx, [Effect::ReadMode(false, vec![])]);
    a.apply_mode(Default::default(), &mut fx);
    a.clock.day = 2;
    a.clock.weekday = 5;
    a.clock.hour = 6;
    fx.clear();
    a.schedule_modes(&mut fx);
    assert!(fx.is_empty());
    let mut restart = App::new(a.config.clone(), a.saved.clone());
    restart.clock = a.clock;
    restart.clock.hour = 9;
    restart.schedule_modes(&mut fx);
    assert_eq!(fx, [Effect::ReadMode(false, vec![])]);
    restart.apply_mode(Default::default(), &mut fx);
    assert_eq!(restart.active_mode(), None);
    a.toggle_mode(1, &mut fx);
    a.apply_mode(Default::default(), &mut fx);
    fx.clear();
    a.schedule_modes(&mut fx);
    assert!(fx.is_empty());
}

#[derive(Clone, Debug, PartialEq)]
pub enum EditMode {
    Draft(Box<Mode>),
    Save,
    Cancel,
    Delete(u32),
}

pub(crate) fn validate(list: &[Mode]) -> Result<(), String> {
    for (i, m) in list.iter().enumerate() {
        if i >= MAX
            || m.name.trim().is_empty()
            || m.name.contains(char::is_control)
            || m.schedule.is_some_and(|v| !v.valid())
        {
            return Err(crate::t!("Cài đặt không hợp lệ", "Settings are not valid").into());
        }
        if list[..i]
            .iter()
            .any(|v| v.id == m.id || v.name.to_lowercase() == m.name.to_lowercase())
        {
            return Err(crate::t!("Tên đã được dùng", "Name is already taken").into());
        }
        if !m.shortcut.is_empty() {
            let key = crate::snap::parse_shortcut(&m.shortcut);
            if key.is_none()
                || list[..i]
                    .iter()
                    .any(|v| crate::snap::parse_shortcut(&v.shortcut) == key)
            {
                return Err(crate::t!("Thử tổ hợp phím khác", "Try another shortcut").into());
            }
        }
    }
    Ok(())
}
impl Schedule {
    pub fn time(self) -> String {
        format!(
            "{:02}:{:02} – {:02}:{:02}",
            self.start / 60,
            self.start % 60,
            self.end / 60,
            self.end % 60
        )
    }
    fn parse(self, text: &str) -> Option<Self> {
        let minute = |s: &str| {
            let (h, m) = s.trim().split_once(':')?;
            let (h, m) = (h.parse::<u16>().ok()?, m.parse::<u16>().ok()?);
            (h < 24 && m < 60).then(|| h * 60 + m)
        };
        let (start, end) = text.split_once(['-', '–'])?;
        let v = Self {
            start: minute(start)?,
            end: minute(end)?,
            ..self
        };
        (v.start != v.end).then_some(v)
    }
}
impl App {
    pub(crate) fn mode_text(&mut self, slot: crate::settings::Slot, text: &str) {
        use crate::settings::Slot;
        let Some(s) = &mut self.settings else { return };
        let Some(m) = &mut s.mode else { return };
        match slot {
            Slot::ModeName => m.name = text.trim().chars().take(48).collect(),
            Slot::ModeTime => {
                if let Some(v) = m.schedule.and_then(|v| v.parse(text)) {
                    m.schedule = Some(v)
                } else {
                    s.editing = Some(slot);
                    self.state.pill.show_said(
                        self.now,
                        crate::t!("Giờ không hợp lệ", "Invalid time").into(),
                        2500,
                    );
                }
            }
            _ => {}
        }
    }
    pub(crate) fn edit_mode(&mut self, edit: EditMode, fx: &mut Vec<Effect>) {
        let Some(s) = &mut self.settings else { return };
        if s.tab != crate::settings::Tab::Focus {
            return;
        }
        s.editing = None;
        let mut list = self.config.modes.clone();
        match edit {
            EditMode::Draft(m) => {
                s.mode = Some(*m);
                return;
            }
            EditMode::Cancel => {
                s.mode = None;
                return;
            }
            EditMode::Delete(id) => list.retain(|v| v.id != id),
            EditMode::Save => {
                let Some(m) = s.mode.clone() else { return };
                let c = &self.config;
                // These win over the key of a mode, which would never start.
                let taken = [
                    (true, &c.screenshot.shortcut),
                    (true, &c.record.shortcut),
                    (c.chat.enabled, &c.chat.shortcut),
                    (c.terminal.enabled, &c.terminal.shortcut),
                ];
                let key = crate::snap::parse_shortcut(&m.shortcut);
                if key.is_some()
                    && taken
                        .iter()
                        .any(|t| t.0 && crate::snap::parse_shortcut(t.1) == key)
                {
                    self.state.pill.show_said(
                        self.now,
                        crate::t!("Thử tổ hợp phím khác", "Try another shortcut").into(),
                        3000,
                    );
                    return;
                }
                if let Some(old) = list.iter_mut().find(|v| v.id == m.id) {
                    *old = m
                } else {
                    list.push(m)
                }
                if let Err(reason) = validate(&list) {
                    self.state.pill.show_said(self.now, reason, 3000);
                    return;
                }
            }
        }
        s.mode = None;
        // Let the config echo update the shell, including its shortcut registrations.
        fx.push(Effect::EditConfig(Edit::Modes(list)));
    }
}
#[test]
fn editor_and_shortcut_only_commit_on_save() {
    use crate::settings::{Do, Tab};
    let mut a = App::new(Default::default(), Default::default());
    let run = |a: &mut App, d| {
        let mut fx = vec![];
        a.settings_do(0, d, &mut fx);
        fx
    };
    run(&mut a, Do::Open(Tab::Focus));
    run(
        &mut a,
        Do::Mode(EditMode::Draft(Box::new(Mode {
            id: 1,
            name: "Work".into(),
            ..Default::default()
        }))),
    );
    run(&mut a, Do::RecordShortcut("mode"));
    for (vk, down) in [(0x11, true), (0x4b, true), (0x4b, false)] {
        run(&mut a, Do::ShortcutKey { vk, down });
    }
    assert!(a.config.modes.is_empty());
    a.config.record.shortcut = "Ctrl+K".into();
    assert!(run(&mut a, Do::Mode(EditMode::Save)).is_empty());
    a.config.record.shortcut.clear();
    let fx = run(&mut a, Do::Mode(EditMode::Save));
    let Some(Effect::EditConfig(Edit::Modes(list))) = fx.first() else {
        panic!()
    };
    assert_eq!(list[0].shortcut, "Ctrl+K");
    assert!(a.config.modes.is_empty());
    a.config.modes = list.clone();
    assert!(
        run(&mut a, Do::Mode(EditMode::Delete(1)))
            .contains(&Effect::EditConfig(Edit::Modes(vec![])))
    );
    assert!(Schedule::default().parse("09:00-24:30").is_none());
    assert_eq!(Schedule::default().parse("22:30-06:20").unwrap().end, 380);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config,
        data::Saved,
        msg::{Event, Msg},
    };
    fn run(a: &mut App, id: u32, s: Snapshot) -> Vec<Effect> {
        let fx = a.on(a.now + 1, Msg::Do(0, Action::ToggleMode(id)));
        assert!(fx.iter().any(|e| matches!(e, Effect::ReadMode(..))));
        a.on(a.now + 1, Msg::Event(Event::ModeSnapshot(Box::new(s))))
    }
    fn work() -> Mode {
        Mode {
            id: 1,
            name: "Work".into(),
            quiet: Some(true),
            dark: Some(true),
            awake: Some(true),
            power: Some(PowerMode::Saver),
            hide: Some(true),
            ..Default::default()
        }
    }
    #[test]
    fn config_round_trip_and_portable_files() {
        assert!(config::Config::default().modes.is_empty());
        let text = config::edit("[bar]\nheight=40", &Edit::Modes(vec![work()])).unwrap();
        assert_eq!(config::parse(&text).unwrap().modes, [work()]);
        assert!(
            config::parse(&config::export_portable(&text).unwrap().toml)
                .unwrap()
                .modes
                .is_empty()
        );
        assert!(
            config::parse(&config::imported_chat_defaults(text).unwrap())
                .unwrap()
                .modes
                .is_empty()
        );
    }
    #[test]
    fn switch_after_restart_preserves_manual_power_change() {
        let cfg = config::Config {
            modes: vec![
                work(),
                Mode {
                    id: 2,
                    name: "Play".into(),
                    dark: Some(true),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let mut a = App::new(cfg.clone(), Saved::default());
        let fx = run(
            &mut a,
            1,
            Snapshot {
                quiet: Some(false),
                dark: Some(false),
                power: Some(PowerMode::Balanced),
                ..Default::default()
            },
        );
        for e in [
            Effect::Set(Set::Quiet(true)),
            Effect::Set(Set::Dark(true)),
            Effect::Set(Set::Mode(PowerMode::Saver)),
            Effect::KeepAwake(true),
        ] {
            assert!(fx.contains(&e))
        }
        assert!(
            fx.iter().any(
                |e| matches!(e,Effect::EditConfig(Edit::Put(_,_,Value::Text(h))) if h=="always")
            )
        );
        let mut a = App::new(
            cfg,
            serde_json::from_str(&serde_json::to_string(&a.saved).unwrap()).unwrap(),
        );
        a.resume_mode(&mut vec![]);
        a.config.bar.auto_hide = AutoHide::Always;
        let fx = run(
            &mut a,
            2,
            Snapshot {
                quiet: Some(true),
                dark: Some(true),
                power: Some(PowerMode::Performance),
                ..Default::default()
            },
        );
        assert!(
            fx.contains(&Effect::Set(Set::Quiet(false))) && fx.contains(&Effect::KeepAwake(false))
        );
        assert!(
            !fx.iter()
                .any(|e| matches!(e, Effect::Set(Set::Mode(_) | Set::Dark(_))))
        );
        assert!(
            run(
                &mut a,
                2,
                Snapshot {
                    dark: Some(true),
                    ..Default::default()
                }
            )
            .contains(&Effect::Set(Set::Dark(false)))
        );
        assert!(a.saved.active_mode.is_none());
    }
    #[test]
    fn sound_layout_and_apps_preserve_user_edits() {
        use crate::data::{AppEntry, AppWindow};
        let mut a = App::new(Default::default(), Default::default());
        a.apps.push(AppEntry {
            id: "editor".into(),
            name: "Editor".into(),
            icon: None,
            windows: vec![AppWindow {
                id: 3,
                title: String::new(),
                monitor: 0,
                minimized: false,
                active: false,
                attention: false,
                used: 0,
            }],
        });
        let before = Spot {
            monitor: 0,
            cell: [0., 0., 1., 1.],
            max: false,
        };
        let after = Spot {
            cell: [0., 0., 0.5, 1.],
            ..before
        };
        a.saved.layouts.push(layout::Layout {
            id: 2,
            name: "Half".into(),
            seats: vec![layout::Seat {
                app: search::trace("editor"),
                spot: after,
            }],
        });
        let sound = Preset {
            name: "Studio".into(),
            device: "Speaker".into(),
            output: "a".into(),
            level: 28,
            muted: false,
            mic: Some((70, true)),
        };
        let original = Preset {
            level: 60,
            mic: Some((40, false)),
            ..sound.clone()
        };
        a.saved.sound_presets.push(sound.clone());
        a.config.modes.push(Mode {
            id: 1,
            name: "Studio".into(),
            sound: Some(sound.name.clone()),
            layout: Some(2),
            apps: vec!["editor".into()],
            ..Default::default()
        });
        for moved in [false, true] {
            let fx = run(
                &mut a,
                1,
                Snapshot {
                    sound: Some(original.clone()),
                    spots: vec![(3, before)],
                    ..Default::default()
                },
            );
            assert!(fx.contains(&Effect::Set(Set::Preset(Box::new(sound.clone())))));
            assert!(fx.contains(&Effect::Layout(layout::Ask::Put(vec![(3, after)], true))));
            assert!(fx.contains(&Effect::Launch("editor".into())));
            let fx = run(
                &mut a,
                1,
                Snapshot {
                    sound: Some(Preset {
                        level: 37,
                        ..sound.clone()
                    }),
                    spots: vec![(3, if moved { before } else { after })],
                    ..Default::default()
                },
            );
            assert!(fx.contains(&Effect::Set(Set::Preset(Box::new(Preset {
                level: 37,
                ..original.clone()
            })))));
            assert_eq!(
                fx.contains(&Effect::Layout(layout::Ask::Put(vec![(3, before)], true))),
                !moved
            );
        }
    }

    #[test]
    fn missing_items_are_reported() {
        let mut a = App::new(Default::default(), Default::default());
        a.config.modes.push(Mode {
            id: 3,
            sound: Some("Studio".into()),
            layout: Some(42),
            ..Default::default()
        });
        run(&mut a, 3, Snapshot::default());
        assert!(
            matches!(a.pill,crate::app::Pill::Said(ref text) if text.contains("Studio")&&text.contains("42"))
        );
    }
}
