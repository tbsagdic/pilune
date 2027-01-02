//! Reminder to unplug once the battery reaches a level. Off until the user picks one.
use super::*;
use crate::data::Battery;
use crate::widget::Choice;

pub const LEVELS: [u8; 4] = [0, 80, 90, 100];

pub fn action(level: u8) -> Action {
    Action::Widget(super::super::Do::Machine(Do::ChargeAt(level)))
}

pub fn label() -> &'static str { crate::t!("Nhắc rút sạc khi pin đạt", "Remind me to unplug at") }

pub fn name(level: u8) -> String {
    if level == 0 { crate::t!("Tắt", "Off").into() } else { format!("{level}%") }
}

pub(super) fn choices(app: &App) -> [Block; 2] {
    let kept = app.saved.widgets.machine.charge_at;
    [
        Block::Section(label().into()),
        Block::Choices(LEVELS.map(|level| Choice { label: name(level), on: level == kept, action: action(level) }).into()),
    ]
}

/// Once per charge, when the level is crossed while plugged in.
pub(crate) fn check(app: &mut App, now: Ms, old: Option<Battery>, new: Option<Battery>) {
    let (Some(old), Some(new)) = (old, new) else { return };
    let at = app.saved.widgets.machine.charge_at;
    let told = &mut app.widgets.machine.charge_told;
    if !new.charging {
        *told = false;
    } else if at > 0 && !*told && old.percent < at && new.percent >= at {
        *told = true;
        app.state.pill.show_said(now, crate::tf!("Pin đã {}%, có thể rút sạc", "Battery at {}%. You can unplug", new.percent), 10_000);
    }
}
