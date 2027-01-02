//! Named snapshots of the current audio settings.
use crate::{app::App, msg::{ControlPage, Effect, Set}, search::{Found, ROWS, bare}};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    pub output: String,
    pub device: String,
    pub level: u8,
    pub muted: bool,
    pub mic: Option<(u8, bool)>,
}

impl Preset {
    pub fn matches_output(&self, id: Option<&str>) -> bool {
        !self.output.is_empty() && id == Some(self.output.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Do {
    Name(String),
    Save,
    Remove(String),
}

impl App {
    pub(crate) fn preset(&mut self, action: Do, fx: &mut Vec<Effect>) {
        if self.control_page() != Some(ControlPage::Sound) { return; }
        let c = &mut self.control;
        let presets = &mut self.saved.sound_presets;
        match action {
            Do::Name(s) => {
                c.preset_name = s;
                return;
            }
            Do::Save => {
                let name = c.preset_name.trim();
                if name.is_empty() || name.contains(char::is_control) { return; }
                let Some(sound) = &c.sound else { return };
                let Some(o) = sound.outputs.iter().find(|o| o.active) else { return };
                presets.retain(|p| p.name != name);
                presets.insert(0, Preset {
                    name: name.into(), output: o.id.clone(), device: o.name.clone(),
                    level: self.volume.level, muted: self.volume.muted,
                    mic: sound.mic.as_ref().map(|m| (m.level, m.muted)),
                });
                c.preset_name.clear();
                c.preset_turn = c.preset_turn.wrapping_add(1);
            }
            Do::Remove(name) => presets.retain(|p| p.name != name),
        }
        fx.push(Effect::Save(Box::new(self.saved.clone())));
    }

    pub(crate) fn find_presets(&self, found: &mut Vec<Found>) {
        if self.saved.sound_presets.is_empty() { return; }
        let q = bare(self.start.query.trim());
        if q.is_empty() { return; }
        for p in self.saved.sound_presets.iter().rev() {
            let name = bare(&p.name);
            if !name.contains(&q) { continue; }
            let at = if name == q { 0 } else { (found.len() - 1).min(ROWS - 1) };
            found.insert(at, Found::Control {
                set: Set::Preset(Box::new(p.clone())), title: p.name.clone(),
                current: format!("{} · {}", crate::t!("Cấu hình âm thanh", "Sound presets"), p.device),
            });
            if found.len() > ROWS + 1 { found.remove(ROWS); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{sample, msg::{Action, Msg}};
    #[test]
    fn sound_preset_round_trip_and_start() {
        let mut app = sample::control(&|_| crate::data::Pic(std::sync::Arc::new(crate::data::Bitmap {
            w: 1, h: 1, px: vec![0; 4],
        })), ControlPage::Sound);
        let action = |a| Msg::Do(0, Action::Preset(a));
        app.on(1, action(Do::Save));
        assert!(app.saved.sound_presets.is_empty());
        app.on(2, action(Do::Name(" Studio ".into())));
        assert!(app.on(3, action(Do::Save)).iter().any(|e| matches!(e, Effect::Save(_))));
        let p = app.saved.sound_presets[0].clone();
        assert_eq!(p.name, "Studio");
        assert!(p.matches_output(Some(&p.output)));
        assert!(!p.matches_output(Some("another endpoint")));
        assert!(!p.matches_output(None));
        let sound = app.control.sound.as_ref().unwrap();
        assert_eq!(p.output, sound.outputs.iter().find(|o| o.active).unwrap().id);
        assert_eq!(p.mic, sound.mic.as_ref().map(|m| (m.level, m.muted)));
        assert_eq!((p.level, p.muted), (app.volume.level, app.volume.muted));
        app.on(4, action(Do::Remove(p.name.clone())));
        assert!(app.saved.sound_presets.is_empty());
        app.saved.sound_presets.push(p.clone());
        app.on(5, Msg::Do(0, Action::StartButton));
        app.on(6, Msg::Do(0, Action::StartType("studio".into())));
        assert!(app.on(7, Msg::Do(0, Action::StartRun(0))).contains(&Effect::Set(Set::Preset(Box::new(p)))));
    }
}
