//! Local match data for the taskbar and temporary pill alerts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Game {
    Cs2,
    League,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Alert {
    Win,
    Loss,
    Draw,
    Round,
    Planted,
    Defused,
    Exploded,
    Respawn(u32),
    Kill(u32),
    Assist(u32),
    Ace,
    Restart,
    SetupError,
}

impl Game {
    pub fn enabled(self, pill: &crate::config::PillConfig) -> bool {
        match self {
            Self::Cs2 => pill.cs2,
            Self::League => pill.league,
        }
    }
    pub fn identify(entry: &crate::data::AppEntry) -> Option<Self> {
        if entry.windows.is_empty() {
            return None;
        }
        let exe = entry.id.rsplit(['/', '\\']).next()?;
        if exe.eq_ignore_ascii_case("cs2.exe")
            || entry.id == "steam:730"
            || entry.name.eq_ignore_ascii_case("Counter-Strike 2")
            || entry.windows.iter().any(|w| w.title == "Counter-Strike 2")
        {
            Some(Self::Cs2)
        } else if exe.eq_ignore_ascii_case("League of Legends.exe")
            || entry.windows.iter().any(|w| w.title.starts_with("League of Legends (TM)"))
        {
            Some(Self::League)
        } else {
            None
        }
    }
}

impl Alert {
    pub fn text(self) -> String {
        use Alert::*;
        match self {
            Win => crate::t!("Chiến thắng!", "Victory!").into(),
            Loss => crate::t!("Thất bại", "Defeat").into(),
            Draw => crate::t!("Hoà", "Draw").into(),
            Round => crate::t!("Vòng mới", "New round").into(),
            Planted => crate::t!("Đã đặt bom", "Bomb planted").into(),
            Defused => crate::t!("Đã gỡ bom", "Bomb defused").into(),
            Exploded => crate::t!("Bom nổ", "Bomb exploded").into(),
            Respawn(n) => format!("{} {n} s", crate::t!("Hồi sinh sau", "Respawn in")),
            Kill(n) => format!("{} · {n}", crate::t!("Hạ gục", "Kills")),
            Assist(n) => format!("{} · {n}", crate::t!("Hỗ trợ", "Assists")),
            Ace => "ACE!".into(),
            Restart => crate::t!("Khởi động lại game", "Restart the game").into(),
            SetupError => crate::t!("Kiểm tra thiết lập GSI", "Check GSI setup").into(),
        }
    }
}
