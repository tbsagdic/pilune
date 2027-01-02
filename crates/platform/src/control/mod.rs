//! Control Center: đọc và đổi các thiết đặt của Windows. Trang nào đang mở thì chỉ đọc phần của trang đó.

pub mod display;
pub mod power;
pub mod radio;
mod sharing;
pub mod sound;
pub mod wifi;

use pilune_core::msg::{ControlPage, Emit, Set};

use crate::screens::Screen;
use crate::status;
use crate::worker::Worker;

pub fn mode_snapshot(audio: bool) -> pilune_core::modes::Snapshot {
    crate::icons::ensure_worker_com();
    let power = power::read();
    pilune_core::modes::Snapshot {
        quiet: power.quiet, power: power.mode, dark: Some(display::dark()),
        sound: audio.then(sound::mode_sound).flatten(), spots: Vec::new(),
    }
}

pub struct ControlCenter {
    radio: radio::Radio,
    display: display::Display,
    sound: sound::Mixer,
    power: power::PowerPlan,
}

impl ControlCenter {
    pub fn start(worker: &Worker, screens: &[Screen], emit: Emit) -> Self {
        Self {
            radio: radio::Radio::start(worker, emit.clone()),
            display: display::Display::start(worker, screens, emit.clone()),
            sound: sound::Mixer::start(worker, emit.clone()),
            power: power::PowerPlan::start(worker, emit),
        }
    }

    pub fn screens(&self, screens: &[Screen]) {
        self.display.screens(screens);
    }

    pub fn watch(&self, page: Option<ControlPage>) {
        self.radio.watch(page);
        self.display.watch(page);
        self.sound.watch(page);
        self.power.watch(page);
    }

    pub fn wheel_light(&self, mon: usize, delta: i32) {
        self.display.wheel(mon, delta);
    }

    pub fn set(&self, set: Set) {
        match set {
            Set::Mobile(_) | Set::Hotspot(_) | Set::HotspotKey(_) | Set::Wifi(_) | Set::Bluetooth(_) | Set::Airplane(_) | Set::WifiJoin(..) | Set::WifiLeave | Set::BtConnect(..) | Set::Pairing(_) => {
                self.radio.set(set);
            }
            Set::Brightness(..) | Set::Layout(_) | Set::Rate(..) | Set::KeepRate(_) | Set::Dark(_) => {
                self.display.set(set);
            }
            Set::Preset(p) => self.sound.preset(*p),
            Set::Volume(v) => status::set_volume(v),
            Set::Mute(on) => status::set_mute(on),
            Set::Output(_) | Set::AppVolume(..) | Set::MicVolume(_) | Set::MicMute(_) => {
                self.sound.set(set);
            }
            Set::Mode(_) | Set::PowerPlan(_) | Set::Quiet(_) | Set::Night(_) => self.power.set(set),
        }
    }
}
