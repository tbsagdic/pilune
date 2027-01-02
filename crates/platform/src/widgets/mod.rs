//! Nguồn số liệu của các tiện ích. Chỉ nguồn có tiện ích đang nằm trên thanh hoặc đang mở thẻ mới chạy, còn lại
//! không tốn RAM hay CPU.

mod about;
pub use about::windows_build;
mod battery;
pub use battery::charge_minutes;
pub(crate) mod bin;
pub(crate) mod disks;
mod ping;
mod receiver;
mod speed;
mod traffic;

use std::path::PathBuf;

use pilune_core::config::Config;
use pilune_core::msg::Emit;
use pilune_core::widget::machine::Ask as MachineAsk;
use pilune_core::widget::{Ask, WidgetId};

use crate::worker::Worker;

pub(crate) mod calendar;
mod mail;
mod money;
mod news;
mod weather;

/// Thứ mọi nguồn đều cần.
pub struct Ctx {
    pub worker: Worker,
    pub emit: Emit,
    /// `%LOCALAPPDATA%\Pilune`, để giữ dữ liệu tải về.
    pub local: PathBuf,
    pub config: Config,
}

/// Một nguồn đang chạy. Bỏ đi là nguồn dừng hẳn và trả hết bộ nhớ.
pub trait Source {
    /// Thẻ của một trong các tiện ích dùng nguồn này vừa mở hoặc đóng.
    fn open(&mut self, _on: bool) {}
    /// Người dùng vừa đổi cấu hình.
    fn config(&mut self, _config: &Config) {}
    /// Người dùng vừa cất một khoá bí mật của `_owner`.
    fn secret(&mut self, _owner: &str) {}
}

struct Kind {
    /// Các tiện ích dùng chung nguồn này.
    ids: &'static [&'static str],
    start: fn(&Ctx) -> Box<dyn Source>,
}

static KINDS: &[Kind] = &[
    Kind { ids: &["network"], start: traffic::start },
    Kind { ids: &["ping"], start: ping::start },
    Kind { ids: &["disks","cleanup"], start: disks::start },
    Kind { ids: &["disk_busy"], start: disks::start_busy },
    Kind { ids: &["recycle_bin"], start: bin::start },
    Kind { ids: &["battery"], start: battery::start_battery },
    Kind { ids: &["device_batteries"], start: receiver::start },
    Kind { ids: &["device_batteries"], start: crate::control::radio::batteries },
    Kind { ids: &["uptime"], start: about::start },
    Kind { ids: &["calendar"], start: calendar::start_calendar },
    Kind { ids: &["world_clock"], start: calendar::start_zones },
    Kind { ids: &["breaks"], start: calendar::start_breaks },
    Kind {
        ids: &["weather", "air_quality", "sun"],
        start: |ctx| Box::new(weather::Weather::start(ctx)),
    },
    Kind {
        ids: &["currency"],
        start: |ctx| Box::new(money::Money::start(ctx)),
    },
    Kind {
        ids: &["news"],
        start: |ctx| Box::new(news::News::start(ctx)),
    },
];

pub struct Widgets {
    mail: mail::Mail,
    dl: crate::dl::manager::Manager,
    sounds: crate::sounds::Sounds,
    speed: Option<speed::Test>,
    ctx: Ctx,
    /// Cùng thứ tự với [`KINDS`].
    running: Vec<Option<(Box<dyn Source>, bool)>>,
}

impl Widgets {
    pub fn new(ctx: Ctx) -> Self {
        let dl = crate::dl::manager::Manager::new(ctx.worker.clone(), ctx.emit.clone(), &ctx.config);
        Self { mail: mail::Mail::new(&ctx), dl, sounds: crate::sounds::Sounds::new(ctx.emit.clone()), speed: None, ctx, running: KINDS.iter().map(|_| None).collect() }
    }

    /// `on` là các tiện ích trên thanh, `open` là tiện ích đang mở thẻ.
    pub fn want(&mut self, on: &[WidgetId], open: Option<WidgetId>) {
        let opened = open == Some("mail");
        self.mail.want(&self.ctx, opened || on.contains(&"mail"), opened);
        self.dl.want(open == Some("downloads"));
        for (kind, slot) in KINDS.iter().zip(&mut self.running) {
            let opened = open.is_some_and(|id| kind.ids.contains(&id));
            if !opened && !on.iter().any(|id| kind.ids.contains(id)) {
                *slot = None;
                continue;
            }
            let (source, was) = slot.get_or_insert_with(|| ((kind.start)(&self.ctx), false));
            if *was != opened {
                *was = opened;
                source.open(opened);
            }
        }
    }

    pub fn config(&mut self, config: &Config) {
        if self.ctx.config.mail != config.mail {
            self.mail.config(config);
        }
        if self.ctx.config.downloads != config.downloads {
            self.dl.config(config);
        }
        self.ctx.config = config.clone();
        for (source, _) in self.running.iter_mut().flatten() {
            source.config(config);
        }
    }

    pub fn cancel_mail(&mut self, id: u64) {
        self.mail.cancel(id);
    }

    pub fn save_mail(
        &mut self, files: &crate::files::Files, id: u64, job: pilune_core::settings::mail::Job,
        done: impl FnOnce(Result<(), pilune_core::settings::mail::Failure>) + Send + 'static,
    ) {
        self.mail.save(&self.ctx, files, id, job, done);
    }

    pub fn secret(&mut self, owner: &str) {
        for (source, _) in self.running.iter_mut().flatten() {
            source.secret(owner);
        }
    }

    pub fn ask(&mut self, what: Ask) {
        match what {
            Ask::Downloads(a) => self.dl.ask(a),
            Ask::Sounds(sound, volume) => self.sounds.play(sound, volume),
            Ask::Machine(a) => match a {
                MachineAsk::DeviceInfo => {
                    let emit = self.ctx.emit.clone();
                    self.ctx.worker.slow(move || receiver::device_info(&emit));
                }
                MachineAsk::PublicIp => traffic::lookup_public_ip(&self.ctx.worker, self.ctx.emit.clone()),
                MachineAsk::Speed(on) => self.speed = on.then(|| speed::start(self.ctx.emit.clone())),
                MachineAsk::OpenBin => bin::open(),
                MachineAsk::EmptyBin(snapshot) => bin::empty(snapshot, &self.ctx.worker, self.ctx.emit.clone()),
                MachineAsk::ShowDesktop => about::show_desktop(),
                MachineAsk::TouchKeyboard => about::touch_keyboard(),
                MachineAsk::OpenDownloads => about::open_downloads(),
                MachineAsk::Run(line) => about::run(line),
            },
            Ask::Online(a) => match a {
                pilune_core::widget::online::Ask::SearchCity(query) => {
                    weather::search_city(&self.ctx.emit, query);
                }
            },
            Ask::Time(pilune_core::widget::time::Ask::Quiet) => {
                use pilune_core::{msg::Event, widget::{Data, time}};
                let emit = self.ctx.emit.clone();
                self.ctx.worker.run(move || {
                    let quiet = crate::control::power::quiet().unwrap_or(false);
                    emit(Event::Widget(Data::Time(time::Data::Quiet(quiet))));
                });
            }
            Ask::Time(pilune_core::widget::time::Ask::Zones) => calendar::read_zones(&self.ctx),
            // Cần một lớp phủ của giao diện nên `app` tự làm.
            Ask::PickColor => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, mpsc};
    use std::time::Duration;

    #[test]
    fn want_starts_and_stops_sources_by_bar_and_open_card() {
        let worker = Worker::start();
        let (tx, rx) = mpsc::channel();
        let mut widgets = Widgets::new(Ctx {
            worker,
            emit: Arc::new(move |ev| {
                let _ = tx.send(ev);
            }),
            local: PathBuf::new(),
            config: Config::default(),
        });
        assert!(widgets.running.iter().all(Option::is_none));

        widgets.want(&["uptime"], None);
        assert_eq!(widgets.running.iter().filter(|s| s.is_some()).count(), 1);
        let ev = rx.recv_timeout(Duration::from_secs(2)).expect("nguồn may_chay phải gửi số liệu");
        assert!(matches!(ev, pilune_core::msg::Event::Widget(pilune_core::widget::Data::Machine(pilune_core::widget::machine::Data::About(_)))));

        widgets.want(&[], Some("disks"));
        assert_eq!(widgets.running.iter().filter(|s| s.is_some()).count(), 1);

        widgets.want(&[], None);
        assert!(widgets.running.iter().all(Option::is_none));
    }
}
