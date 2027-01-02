//! Quản lý hàng đợi tin tức thời, ưu tiên và lớp phản hồi ngắn trên pill (mục 4.2).

use crate::app::Pill;
use crate::data::{
    ActiveDownload, Agent, DownloadDone, Headset, Media, Ms, Notice, Pull, Site, Timer, TimerKind,
    Unix, Volume,
};

/// Sự kiện lịch sắp bắt đầu (trong vòng 30 phút) hiện trên pill ở mức ưu tiên ngang mục 6.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CalendarPill {
    pub details: Option<u64>,
    pub title: String,
    pub starts_at: Unix,
}

pub(crate) const CODE_MS: Ms = 60_000;
pub(crate) const TIME_UP_MS: Ms = 60_000;
pub(crate) const AGENT_WAITING_MS: Ms = 10_000;
pub(crate) const NOTICE_MS: Ms = 6_000;
pub(crate) const QUEUE_TTL_MS: Ms = 30_000;
pub(crate) const FEEDBACK_MS: Ms = 1_300;
pub(crate) const ERROR_MS: Ms = 6_000;
pub(crate) const RESUME_MIN_MS: Ms = 1_000;
pub(crate) const HEADSET_MS: Ms = 5_000;
/// File đang tải đứng trước nhạc trong 5 giây đầu rồi nhường nhạc.
pub(crate) const DOWNLOAD_BEFORE_MEDIA_MS: Ms = 5_000;

#[derive(Clone, Debug)]
pub(crate) enum News {
    Renewal(u32, i32),
    Code { app: String, code: String, ends: Ms },
    TimeUp(TimerKind),
    AgentWaiting(Agent),
    AgentDone(Agent),
    Notice(Notice),
    Digest(Notice),
    Ci(Pull),
    Site(Site),
    Headset(Headset),
    DownloadDone(DownloadDone),
    /// Đã chép ảnh chụp: bấm vào pill để mở lại phần vẽ từ file lịch sử.
    Meeting(CalendarPill),
    Converted(String,String),
    SnapCopied(crate::snap::CopiedShot),
    Recorded(DownloadDone),
}

impl News {
    pub(crate) fn priority(&self) -> u8 {
        match self {
            News::Notice(n) if n.toast.scenario == "incomingCall" => 0,
            News::Notice(n) if n.toast.persistent() => 3,
            News::Code { .. } => 1,
            News::TimeUp(_) => 2,
            News::AgentWaiting(_) => 3,
            News::AgentDone(_) => 4,
            News::Renewal(..) | News::Digest(_) | News::Notice(_)
            | News::Ci(_)
            | News::Site(_)
            | News::Headset(_)
            | News::DownloadDone(_)
            | News::Meeting(_) | News::Converted(..) | News::SnapCopied(_) | News::Recorded(_) => 5,
        }
    }

    /// `brief` is on while an icon on the bar keeps the notifications, so only calls stay until the user acts.
    pub(crate) fn duration(&self, notice_ms: Ms, brief: bool) -> Ms {
        match self {
            News::Notice(n) if n.toast.call() || !brief && n.toast.persistent() => Ms::MAX,
            News::Code { .. } => CODE_MS,
            News::TimeUp(_) => TIME_UP_MS,
            News::AgentWaiting(_) => AGENT_WAITING_MS,
            News::AgentDone(_) => notice_ms,
            News::Renewal(..) | News::Digest(_) | News::Notice(_) | News::Ci(_) | News::Site(_) | News::DownloadDone(_) | News::Meeting(_) | News::Converted(..) | News::SnapCopied(_) | News::Recorded(_) => notice_ms,
            News::Headset(_) => HEADSET_MS,
        }
    }

    fn to_pill(&self, active_ends: Option<Ms>) -> Pill {
        match self {
            News::Code { app, code, ends } => {
                Pill::Code { app: app.clone(), code: code.clone(), ends: active_ends.unwrap_or(*ends) }
            }
            News::TimeUp(k) => Pill::TimeUp(*k),
            News::AgentWaiting(a) => Pill::AgentWaiting(a.clone()),
            News::AgentDone(a) => Pill::AgentDone(a.clone()),
            News::Renewal(id, day) => Pill::Renewal(*id, *day),
            News::Notice(n) | News::Digest(n) => Pill::Notice(n.clone()),
            News::Ci(p) => Pill::Ci(p.clone()),
            News::Site(s) => Pill::Site(s.clone()),
            News::Headset(h) => Pill::Headset(h.clone()),
            News::DownloadDone(d) => Pill::DownloadDone(d.clone()),
            News::Meeting(ev) => Pill::Calendar(ev.clone()),
            News::Converted(label,_) => Pill::Converted(label.clone()),
            News::SnapCopied(shot) => Pill::SnapCopied(shot.clone()),
            News::Recorded(file) => Pill::Recorded(file.clone()),
        }
    }
}

struct Active {
    news: News,
    /// Thời lượng còn lại cho mục 2–5 khi tạm dừng do rê chuột.
    remaining: Ms,
    /// Mốc hết hạn hiện tại; `None` khi đang tạm dừng do rê chuột.
    ends: Option<Ms>,
}

struct Queued {
    news: News,
    remaining: Ms,
    queued_at: Ms,
}

enum OverlayKind {
    Game(crate::games::Game, crate::games::Alert),
    Volume(Volume),
    Brightness(u8),
    Said(String),
    Wheel(String),
}

struct Overlay {
    kind: OverlayKind,
    ends: Ms,
}

pub(crate) struct PillBox {
    active: Option<Active>,
    queue: Vec<Queued>,
    overlay: Option<Overlay>,
    notice_ms: Ms,
    brief: bool,
}

impl Default for PillBox {
    fn default() -> Self {
        Self { active: None, queue: Vec::new(), overlay: None, notice_ms: NOTICE_MS, brief: false }
    }
}

impl PillBox {
    pub(crate) fn idle(&self) -> bool { self.active.is_none() && self.overlay.is_none() && self.queue.is_empty() }
    pub(crate) fn set_notices(&mut self, ms: Ms, brief: bool) {
        (self.notice_ms, self.brief) = (ms, brief);
    }
    pub(crate) fn tick(&mut self, now: Ms, focus: bool) {
        if self.overlay.as_ref().is_some_and(|o| now >= o.ends) {
            self.overlay = None;
        }
        self.prune_queue(now, focus);
        if let Some(active) = &self.active {
            let drop_focus = focus && active.news.priority() >= 4;
            let expired = active.ends.is_some_and(|e| now >= e);
            if drop_focus || expired {
                self.active = None;
            }
        }
        if self.active.is_none() && self.overlay.is_none() {
            self.promote_next(now);
        }
    }

    pub(crate) fn push(&mut self, now: Ms, news: News, focus: bool) {
        self.tick(now, focus);
        if focus && news.priority() >= 4 {
            return;
        }
        if matches!(news, News::Code { ends, .. } if now >= ends) {
            return;
        }
        let duration = news.duration(self.notice_ms, self.brief);
        if let Some(cur) = self.active.take() {
            if news.priority() < cur.news.priority() {
                let was_paused = cur.ends.is_none();
                let cur_rem = match cur.ends {
                    Some(e) => e.saturating_sub(now),
                    None => cur.remaining,
                };
                let cur_alive = match &cur.news {
                    News::Code { ends, .. } => now < *ends,
                    _ => cur_rem > 0,
                };
                if cur_alive {
                    self.queue.push(Queued { news: cur.news, remaining: cur_rem, queued_at: now });
                }
                self.activate(now, news, duration, was_paused);
            } else {
                self.active = Some(cur);
                self.queue.push(Queued { news, remaining: duration, queued_at: now });
            }
        } else if self.overlay.is_some() {
            self.queue.push(Queued { news, remaining: duration, queued_at: now });
        } else {
            self.activate(now, news, duration, false);
        }
    }

    pub(crate) fn pause_active(&mut self, now: Ms) {
        if let Some(cur) = &mut self.active
            && let Some(ends) = cur.ends.take()
        {
            cur.remaining = ends.saturating_sub(now);
        }
    }

    pub(crate) fn resume_active(&mut self, now: Ms) {
        if let Some(cur) = &mut self.active
            && cur.ends.is_none()
        {
            match &mut cur.news {
                News::Code { ends, .. } => {
                    let next = (*ends).max(now.saturating_add(RESUME_MIN_MS));
                    *ends = next;
                    cur.ends = Some(next);
                }
                _ => {
                    let rem = cur.remaining.max(RESUME_MIN_MS);
                    cur.remaining = rem;
                    cur.ends = Some(now.saturating_add(rem));
                }
            }
        }
    }

    pub(crate) fn retain_notices(&mut self, keep: impl Fn(&Notice) -> bool) {
        let drop = |news: &News| matches!(news, News::Notice(n) if !keep(n));
        self.queue.retain(|q| !drop(&q.news));
        if self.active.as_ref().is_some_and(|a| drop(&a.news)) { self.active = None; }
    }

    // Retire the visible alert and hold only notices that are still waiting their turn.
    pub(crate) fn enter_fullscreen(&mut self, held: &mut std::collections::HashMap<u32, Unix>) {
        let ordinary = |news: &News| matches!(news, News::Digest(_))
            || matches!(news, News::Notice(n) if !n.toast.persistent());
        if self.active.as_ref().is_some_and(|a| ordinary(&a.news)) { self.active = None; }
        self.queue.retain(|q| {
            if !ordinary(&q.news) { return true; }
            if let News::Notice(n) = &q.news && n.id != crate::data::POPUP_NOTICE {
                held.insert(n.id, n.at);
            }
            false
        });
    }

    pub(crate) fn retain_shots(&mut self, keep: impl Fn(&crate::snap::CopiedShot) -> bool) {
        let discard = |news: &News| matches!(news, News::SnapCopied(shot) if !keep(shot));
        self.queue.retain(|q| !discard(&q.news));
        if self.active.as_ref().is_some_and(|a| discard(&a.news)) { self.active = None; }
    }

    pub(crate) fn clear_downloads(&mut self) {
        self.queue.retain(|q| !matches!(q.news, News::DownloadDone(_)));
        if self.active.as_ref().is_some_and(|a| matches!(a.news, News::DownloadDone(_))) {
            self.active = None;
        }
    }

    pub(crate) fn take_active(&mut self) -> Option<News> {
        self.active.take().map(|a| a.news)
    }

    /// Mã đăng nhập đang hiện trên pill.
    pub(crate) fn code(&self) -> Option<&str> {
        match &self.active.as_ref()?.news {
            News::Code { code, .. } => Some(code),
            _ => None,
        }
    }

    pub(crate) fn drop_focus_filtered(&mut self) {
        self.queue.retain(|q| q.news.priority() < 4);
        if self.active.as_ref().is_some_and(|a| a.news.priority() >= 4) {
            self.active = None;
        }
    }

    pub(crate) fn remove_waiting_agent(&mut self, id: &str, now: Ms, focus: bool) {
        self.queue.retain(|q| !matches!(&q.news, News::AgentWaiting(a) if a.id == id));
        if self.active.as_ref().is_some_and(|a| matches!(&a.news, News::AgentWaiting(ag) if ag.id == id)) {
            self.active = None;
            self.tick(now, focus);
        }
    }

    pub(crate) fn clear_waiting_agents(&mut self, now: Ms, focus: bool) {
        self.queue.retain(|q| !matches!(q.news, News::AgentWaiting(_)));
        if self.active.as_ref().is_some_and(|a| matches!(a.news, News::AgentWaiting(_))) {
            self.active = None;
            self.tick(now, focus);
        }
    }

    pub(crate) fn feedback(&self) -> bool {
        matches!(self.overlay, Some(Overlay { kind: OverlayKind::Volume(_) | OverlayKind::Brightness(_) | OverlayKind::Wheel(_) | OverlayKind::Game(..), .. }))
    }

    pub(crate) fn clear_league(&mut self) {
        if matches!(self.overlay, Some(Overlay { kind: OverlayKind::Game(crate::games::Game::League, _), .. })) {
            self.overlay = None;
        }
    }

    pub(crate) fn show_game(&mut self, now: Ms, game: crate::games::Game, alert: crate::games::Alert) {
        use crate::games::Alert::*;
        let duration = match alert {
            Win | Loss | Draw => 4200,
            Respawn(0) => {
                if matches!(&self.overlay, Some(Overlay { kind: OverlayKind::Game(g, Respawn(_)), .. }) if *g == game) {
                    self.overlay = None;
                }
                return;
            }
            Respawn(seconds) => seconds as Ms * 1000,
            _ => 2100,
        };
        self.overlay = Some(Overlay { kind: OverlayKind::Game(game, alert), ends: now.saturating_add(duration) });
    }

    pub(crate) fn show_wheel(&mut self, now: Ms, text: String) {
        self.overlay = Some(Overlay { kind: OverlayKind::Wheel(text), ends: now.saturating_add(1500) });
    }

    pub(crate) fn show_volume(&mut self, now: Ms, vol: Volume) {
        self.show_meter(now, OverlayKind::Volume(vol));
    }

    pub(crate) fn show_brightness(&mut self, now: Ms, level: u8) {
        self.show_meter(now, OverlayKind::Brightness(level));
    }

    fn show_meter(&mut self, now: Ms, kind: OverlayKind) {
        self.overlay = Some(Overlay { kind, ends: now.saturating_add(FEEDBACK_MS) });
    }

    pub(crate) fn clear_brightness(&mut self) {
        if matches!(self.overlay, Some(Overlay { kind: OverlayKind::Brightness(_), .. })) {
            self.overlay = None;
        }
    }

    pub(crate) fn show_said(&mut self, now: Ms, text: String, dur: Ms) {
        self.overlay = Some(Overlay { kind: OverlayKind::Said(text), ends: now.saturating_add(dur) });
    }

    pub(crate) fn clear_said(&mut self) {
        if matches!(self.overlay, Some(Overlay { kind: OverlayKind::Said(_) | OverlayKind::Wheel(_), .. })) {
            self.overlay = None;
        }
    }

    pub(crate) fn clear_meter(&mut self) {
        if matches!(self.overlay, Some(Overlay { kind: OverlayKind::Volume(_) | OverlayKind::Brightness(_), .. })) {
            self.overlay = None;
        }
    }

    pub(crate) fn next_deadline(&self) -> Option<Ms> {
        match (self.overlay.as_ref().map(|o| o.ends), self.active.as_ref().and_then(|a| a.ends)) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) | (None, Some(a)) => Some(a),
            (None, None) => None,
        }
    }

    pub(crate) fn resolve(
        &self,
        now: Ms,
        power: Option<Pill>,
        timer: Option<&Timer>,
        calendar: Option<CalendarPill>,
        downloads: Option<(&[ActiveDownload], Ms)>,
        media: Option<&Media>,
    ) -> Pill {
        if let Some(ov) = &self.overlay {
            return match &ov.kind {
                OverlayKind::Volume(v) => Pill::Volume(*v),
                OverlayKind::Brightness(v) => Pill::Brightness(*v),
                OverlayKind::Game(game, alert) => Pill::Game(*game, *alert),
                OverlayKind::Said(s) | OverlayKind::Wheel(s) => Pill::Said(s.clone()),
            };
        }
        if let Some(a) = &self.active && !matches!(power, Some(Pill::PowerTimer { warning: true, .. })) {
            return a.news.to_pill(a.ends);
        }
        if let Some(power) = power { return power; }
        if let Some(t) = timer {
            return Pill::Timer(t.clone());
        }
        if let Some(ev) = calendar {
            return Pill::Calendar(ev);
        }
        let playing = media.filter(|m| m.playing);
        if let Some((list, started_at)) = downloads
            && !list.is_empty()
        {
            let yield_to_media =
                playing.is_some() && now >= started_at.saturating_add(DOWNLOAD_BEFORE_MEDIA_MS);
            if !yield_to_media {
                return Pill::Download(list.to_vec());
            }
        }
        if let Some(m) = playing {
            return Pill::Media(m.clone());
        }
        Pill::Date
    }

    fn activate(&mut self, now: Ms, news: News, remaining: Ms, paused: bool) {
        let ends = if paused {
            None
        } else {
            Some(match &news {
                News::Code { ends, .. } => *ends,
                _ => now.saturating_add(remaining),
            })
        };
        self.active = Some(Active { news, remaining, ends });
    }

    fn prune_queue(&mut self, now: Ms, focus: bool) {
        self.queue.retain(|q| {
            if focus && q.news.priority() >= 4 {
                return false;
            }
            match &q.news {
                News::Code { ends, .. } => now < *ends && now.saturating_sub(q.queued_at) <= QUEUE_TTL_MS,
                // Agent chờ duyệt không bị bỏ theo hạn 30 giây.
                News::Notice(n) if n.toast.persistent() => true,
                News::AgentWaiting(_) => q.remaining > 0,
                _ => q.remaining > 0 && now.saturating_sub(q.queued_at) <= QUEUE_TTL_MS,
            }
        });
    }

    fn promote_next(&mut self, now: Ms) {
        let mut best: Option<(usize, u8)> = None;
        for (idx, q) in self.queue.iter().enumerate() {
            let p = q.news.priority();
            if best.is_none_or(|(_, bp)| p < bp) {
                best = Some((idx, p));
            }
        }
        if let Some((idx, _)) = best {
            let q = self.queue.remove(idx);
            // Hàng tin vẫn đang tiến thì tin sau không bị mất vì thời lượng của các tin trước.
            if matches!(q.news, News::Notice(_)) {
                for waiting in &mut self.queue {
                    if matches!(waiting.news, News::Notice(_)) { waiting.queued_at = now; }
                }
            }
            self.activate(now, q.news, q.remaining, false);
        }
    }
}
