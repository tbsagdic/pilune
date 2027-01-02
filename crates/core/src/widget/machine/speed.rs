//! Speed test in the network card. It sends nothing until its button is pressed.
use super::*;

const KEPT: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Ping,
    Down,
    Up,
}

/// Speeds are in kilobits per second, the ping in milliseconds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    Live(Stage, u32),
    Done { ping: u32, down: u32, up: u32 },
    Failed(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reading {
    pub at: crate::data::Unix,
    pub ping: u32,
    pub down: u32,
    pub up: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    #[default]
    Idle,
    /// The speed of the finished download stays visible during the upload.
    Running { stage: Option<Stage>, down: u32, up: u32 },
    Failed(String),
}

fn mbps(kbps: u32) -> String {
    let value = f64::from(kbps) / 1_000.;
    if value >= 100. { format!("{value:.0} Mbps") } else { format!("{} Mbps", fmt_decimal1(value)) }
}

/// Starts a test, or stops the one that runs.
pub(super) fn toggle(app: &mut App, fx: &mut Vec<Effect>) {
    let state = &mut app.widgets.machine.speed;
    let on = !matches!(state, State::Running { .. });
    *state = if on { State::Running { stage: None, down: 0, up: 0 } } else { State::Idle };
    fx.push(Effect::Widget(super::super::Ask::Machine(Ask::Speed(on))));
}

pub(super) fn news(app: &mut App, news: News) {
    let at = app.unix();
    let state = &mut app.widgets.machine.speed;
    // Stopped meanwhile.
    let State::Running { stage, down, up } = state else { return };
    match news {
        News::Live(now, speed) => {
            *stage = Some(now);
            match now {
                Stage::Ping => {}
                Stage::Down => *down = speed,
                Stage::Up => *up = speed,
            }
        }
        News::Done { ping, down, up } => {
            *state = State::Idle;
            let kept = &mut app.saved.widgets.machine.speeds;
            kept.insert(0, Reading { at, ping, down, up });
            kept.truncate(KEPT);
            app.unsaved = true;
        }
        News::Failed(why) => *state = State::Failed(why),
    }
}

pub(super) fn section(app: &App, card: &mut Vec<Block>) {
    let state = &app.widgets.machine.speed;
    let results = &app.saved.widgets.machine.speeds;
    card.push(Block::Section(crate::t!("Đo tốc độ mạng", "Speed test").into()));
    let tiles = |ping: String, down: u32, up: u32| {
        let speed = |v: u32| if v == 0 { "…".into() } else { mbps(v) };
        Block::Tiles(vec![
            Tile::new(speed(down), crate::t!("Tải xuống", "Download")),
            Tile::new(speed(up), crate::t!("Tải lên", "Upload")),
            Tile::new(ping, crate::t!("Độ trễ", "Latency")),
        ])
    };
    match (state, results.first()) {
        (State::Running { down, up, .. }, _) => card.push(tiles("…".into(), *down, *up)),
        (State::Failed(why), _) => card.push(Block::Note(why.clone())),
        (State::Idle, Some(last)) => card.push(tiles(format!("{} ms", last.ping), last.down, last.up)),
        (State::Idle, None) => card.push(Block::Note(crate::t!(
            "Đo với speed.cloudflare.com, dùng tối đa 200 MB dữ liệu", "Tests against speed.cloudflare.com and uses up to 200 MB of data"
        ).into())),
    }
    let now = app.unix();
    let older = results.iter().map(|r| {
        Line::new(crate::fmt::ago(r.at, now), format!("↓ {}   ↑ {}", mbps(r.down), mbps(r.up)))
    });
    if results.len() > 1 { card.push(Block::Lines(older.collect())); }
    let label = match state {
        State::Running { .. } => crate::t!("Dừng đo", "Stop test"),
        _ if results.is_empty() => crate::t!("Đo tốc độ", "Test speed"),
        _ => crate::t!("Đo lại", "Test again"),
    };
    card.push(Block::Buttons(vec![Button::new(label, Action::Widget(super::super::Do::Machine(Do::Speed)))]));
}
