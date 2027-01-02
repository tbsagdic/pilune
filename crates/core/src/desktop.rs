//! Desktop coordinates are logical pixels measured from the nearest work-area corner.
use crate::{
    app::App,
    data::MonitorId,
    look::Material,
    msg::Effect,
    settings::{self, Side},
    widget::{self, WidgetId},
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Size {
    Small,
    #[default]
    Medium,
    Large,
}

impl Size {
    pub fn dimensions(self) -> [i32; 2] {
        match self {
            Self::Small => [164, 164],
            Self::Medium => [344, 164],
            Self::Large => [344, 344],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Widget {
    pub display: String,
    pub size: Size,
    far: [bool; 2],
    inset: [i32; 2],
    /// Its own look instead of the shared one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<Style>,
    pub face: u8,
}

impl Widget {
    pub fn position(&self, room: [i32; 2]) -> [i32; 2] {
        [0, 1].map(|i| {
            let end = (room[i] - self.size.dimensions()[i]).max(0);
            let d = self.inset[i].clamp(0, end);
            if self.far[i] { end - d } else { d }
        })
    }

    fn anchor(&mut self, room: [i32; 2], at: [i32; 2]) {
        for i in 0..2 {
            let end = (room[i] - self.size.dimensions()[i]).max(0);
            let x = at[i].clamp(0, end);
            self.far[i] = x > end / 2;
            self.inset[i] = x.min(end - x);
        }
    }
}

/// What stands behind a widget.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Backing {
    #[default]
    Frosted,
    Liquid,
    Acrylic,
    /// The same background as the bar and its panels.
    Theme,
    Solid,
    /// Only the content, right on the wallpaper.
    Clear,
}

impl Backing {
    pub const ALL: [Self; 6] = [Self::Frosted, Self::Liquid, Self::Acrylic, Self::Solid, Self::Clear, Self::Theme];

    pub fn name(self) -> &'static str {
        match self {
            Self::Frosted => crate::t!("Kính mờ", "Frosted glass"),
            Self::Liquid => crate::t!("Kính lỏng", "Liquid glass"),
            Self::Acrylic => "Acrylic",
            Self::Theme => crate::t!("Theo chủ đề", "Theme"),
            Self::Solid => crate::t!("Màu đơn", "Solid"),
            Self::Clear => crate::t!("Trong suốt", "Clear", "look"),
        }
    }

    pub fn glass(self) -> Option<Material> {
        match self {
            Self::Frosted => Some(Material::FrostedGlass),
            Self::Liquid => Some(Material::LiquidGlass),
            Self::Acrylic => Some(Material::Acrylic),
            _ => None,
        }
    }
}

/// The color of the text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ink {
    /// Whichever reads better on the wallpaper below.
    #[default]
    Auto,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hover {
    Off,
    Lift,
    #[default]
    Tilt,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Typeface {
    #[default]
    Pilune,
    Segoe,
    Bahnschrift,
    Georgia,
    Consolas,
}

impl Typeface {
    pub const ALL: [Self; 5] = [Self::Pilune, Self::Segoe, Self::Bahnschrift, Self::Georgia, Self::Consolas];

    pub fn name(self) -> &'static str {
        match self {
            Self::Pilune => "Pilune",
            Self::Segoe => "Segoe UI",
            Self::Bahnschrift => "Bahnschrift",
            Self::Georgia => "Georgia",
            Self::Consolas => "Consolas",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Preset { Glass, Paper, Night, Ink, Clay, Mono }

impl Preset {
    pub const ALL: [Self; 6] = [Self::Glass, Self::Paper, Self::Night, Self::Ink, Self::Clay, Self::Mono];

    pub fn name(self) -> &'static str {
        match self {
            Self::Glass => crate::t!("Kính mờ", "Frosted glass"),
            Self::Paper => crate::t!("Giấy", "Paper"),
            Self::Night => crate::t!("Đêm", "Night"),
            Self::Ink => crate::t!("Mực", "Ink"),
            Self::Clay => crate::t!("Đất nung", "Clay"),
            Self::Mono => crate::t!("Kỹ thuật", "Technical"),
        }
    }

    pub fn style(self) -> Style {
        let solid = Style { backing: Backing::Solid, scene: false, border: false, ..Style::default() };
        match self {
            Self::Glass => Style { scene: false, ..Style::default() },
            Self::Paper => Style { color: Some(0xfff8e9), accent: Some(0x99502d), typeface: Typeface::Georgia, corners: 12, ..solid },
            Self::Night => Style { color: Some(0x10213b), accent: Some(0x8dcaff), typeface: Typeface::Segoe, corners: 36, ..solid },
            Self::Ink => Style { backing: Backing::Clear, shadow: false, typeface: Typeface::Bahnschrift, ..solid },
            Self::Clay => Style { color: Some(0x743b2d), accent: Some(0xffd59b), corners: 28, ..solid },
            Self::Mono => Style { color: Some(0x102824), accent: Some(0x78edc0), typeface: Typeface::Consolas, corners: 6, border: true, ..solid },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub accent: Option<u32>,
    pub typeface: Typeface,
    pub backing: Backing,
    pub ink: Ink,
    /// 0 to 100.
    pub blur: u8,
    /// How much of `color` covers the glass, 0 to 100.
    pub tint: u8,
    /// `0xRRGGBB`, or none for a shade that suits the text.
    pub color: Option<u32>,
    pub corners: u8,
    pub border: bool,
    pub shadow: bool,
    /// Sky colors behind the weather, and the colors of the cover behind the music.
    pub scene: bool,
}

pub const CORNERS: u8 = 40;

impl Default for Style {
    fn default() -> Self {
        Self {
            accent: None, typeface: Typeface::Pilune, backing: Backing::Frosted, ink: Ink::Auto, blur: 50, tint: 25, color: None, corners: 24,
            border: true, shadow: true, scene: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub style: Style,
    pub hover: Hover,
    /// Percent of the normal size.
    pub zoom: u8,
    pub titles: bool,
    pub locked: bool,
}

pub const ZOOM: (u8, u8) = (70, 150);

impl Default for Look {
    fn default() -> Self {
        Self { style: Style::default(), hover: Hover::default(), zoom: 100, titles: true, locked: false }
    }
}

/// One change on the page of the desktop widgets. It goes to the widget being edited, or to all of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Set {
    Preset(Preset),
    Accent(Option<u32>),
    Typeface(Typeface),
    Backing(Backing),
    Ink(Ink),
    Color(Option<u32>),
    Blur(u8),
    Tint(u8),
    Corners(u8),
    Border,
    Shadow,
    Scene,
    /// Drop the own style of this widget, or put the shared one back to the first look.
    Reset,
    Hover(Hover),
    Zoom(u8),
    Titles,
    Locked,
    Face(WidgetId, u8),
}

/// The other faces of a widget, the usual one first.
pub fn faces(id: &str) -> Vec<&'static str> {
    match id {
        "clock" => vec![
            crate::t!("Số", "Digital"), crate::t!("Kim", "Analog"), crate::t!("Hai tầng", "Stacked"), crate::t!("Vòng phút", "Minute ring"),
        ],
        "weather" => vec![crate::t!("Bây giờ", "Now"), crate::t!("Theo giờ", "Hourly"), crate::t!("Theo ngày", "Days"), crate::t!("Ban ngày", "Daylight")],
        "calendar" => vec![crate::t!("Ngày", "Day"), crate::t!("Tháng", "Month"), crate::t!("Lịch hẹn", "Agenda")],
        "world_clock" => vec![crate::t!("Số", "Digital"), crate::t!("Kim", "Analog")],
        "battery" | "device_batteries" | "timer" | "focus" => vec![crate::t!("Số", "Digital"), crate::t!("Vòng", "Rings")],
        "progress" => vec![crate::t!("Vòng", "Rings"), crate::t!("Chấm", "Dots")],
        "countdown" => vec![crate::t!("Ngày", "Days"), crate::t!("Danh sách", "List")],
        "machine" => vec![crate::t!("Vòng", "Rings"), crate::t!("Thanh", "Bars")],
        "habits" => vec![crate::t!("Hôm nay", "Today"), crate::t!("Lưới", "Grid"), crate::t!("Năm", "Year")],
        "lyrics" => vec![crate::t!("Bây giờ", "Now"), crate::t!("Danh sách", "List"), crate::t!("Bìa", "Cover")],
        "music" => vec![crate::t!("Bìa", "Cover"), crate::t!("Bìa tràn khung", "Full cover")],
        _ => vec![],
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Do {
    Hover(WidgetId, bool),
    Edit(Option<WidgetId>),
    Set(Set),
    Quick(WidgetId, Set),
    PickPhoto(bool),
    PhotoInterval(u16),
    ClearPhoto,
    ToggleDrag,
    Add(WidgetId),
    /// A first set for an empty desktop.
    Starter,
    Place(WidgetId, [i32; 2], [i32; 2]),
    Move(WidgetId, Source, Landing),
    Gallery(u64, crate::msg::Sorted),
    Resize(WidgetId, Size),
    Bar(WidgetId),
    Pill(WidgetId),
    Remove(WidgetId),
    Settings(WidgetId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source { Bar, Pill, Desktop, Gallery }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landing {
    Desktop([i32; 2], [i32; 2]),
    Bar(u64, bool),
    Pill(usize, Option<(u64, bool)>),
    Cancel,
}

impl App {
    pub fn accepts_widget(&self, id: WidgetId, target: Landing) -> bool {
        match target {
            Landing::Bar(..) => !widget::PILL_ONLY.iter().any(|w| w.id == id),
            Landing::Pill(page, _) => self.desktop_id(id).is_some()
                && (page == 0 || self.config.pill.pages.get(page - 1).is_some_and(|p| p.id.is_empty())),
            Landing::Desktop(..) => self.desktop_id(id).is_some()
                && !(self.saved.desktop_look.locked && self.saved.desktop.contains_key(id)),
            Landing::Cancel => false,
        }
    }

    // Roll back the live reorder before committing either half of the move.
    fn move_widget(&mut self, mon: MonitorId, id: WidgetId, from: Source, to: Landing, fx: &mut Vec<Effect>) {
        use crate::msg::Sorted;
        let code = settings::code(id);
        match from {
            Source::Bar if self.sorting.as_ref().is_some_and(|s| s.id == id && s.bar.is_some()) => {
                self.settings_do(mon, settings::Do::Sort { id: code, step: Sorted::Cancel, bar: true }, fx);
            }
            Source::Pill if self.tile_sorting.as_ref().is_some_and(|s| s.id == id) => {
                self.sort_tile(code, Sorted::Cancel, fx);
            }
            Source::Desktop if self.saved.desktop.contains_key(id) && !self.saved.desktop_look.locked => {}
            Source::Gallery if self.desktop_id(id).is_some() => {}
            _ => return,
        }
        if self.away || self.config.bar.locked || self.saved.disable_widget_drag || !self.accepts_widget(id, to) {
            return;
        }
        match from {
            Source::Bar => self.settings_do(mon, settings::Do::Place(id, None), fx),
            Source::Pill => self.put_tile(id, false, fx),
            Source::Desktop if !matches!(to, Landing::Desktop(..)) => {
                self.saved.desktop.remove(id);
                fx.push(Effect::Save(Box::new(self.saved.clone())));
            }
            _ => {}
        }
        match to {
            Landing::Desktop(room, at) => self.desktop_do(mon, Do::Place(id, room, at), fx),
            Landing::Bar(slot, after) => {
                self.insert_cluster(id, slot, after);
                self.put_bar(fx);
            }
            Landing::Pill(page, near) => self.place_tile(id, true, page, near, fx),
            Landing::Cancel => {}
        }
    }

    pub fn desktop_style(&self, id: &str) -> Style {
        self.saved.desktop.get(id).and_then(|w| w.style).unwrap_or(self.saved.desktop_look.style)
    }

    pub fn desktop_zoom(&self) -> f32 {
        f32::from(self.saved.desktop_look.zoom.clamp(ZOOM.0, ZOOM.1)) / 100.
    }

    /// The widget whose look is being edited. None: all of them.
    pub fn desktop_edited(&self) -> Option<WidgetId> {
        let id = self.settings.as_ref()?.desktop?;
        self.saved.desktop.contains_key(id).then_some(id)
    }

    fn desktop_set(&mut self, target: Option<WidgetId>, set: Set) {
        let shared = self.saved.desktop_look.style;
        let look = &mut self.saved.desktop_look;
        match set {
            Set::Hover(v) => return look.hover = v,
            Set::Zoom(v) => return look.zoom = v.clamp(ZOOM.0, ZOOM.1),
            Set::Titles => return look.titles ^= true,
            Set::Locked => return look.locked ^= true,
            Set::Face(id, face) => {
                if let Some(w) = self.saved.desktop.get_mut(id) { w.face = face; }
                return;
            }
            Set::Reset => {
                match target.and_then(|id| self.saved.desktop.get_mut(id)) {
                    Some(w) => w.style = None,
                    None => look.style = Style::default(),
                }
                return;
            }
            _ => {}
        }
        let s = match target.and_then(|id| self.saved.desktop.get_mut(id)) {
            Some(w) => w.style.get_or_insert(shared),
            None => &mut self.saved.desktop_look.style,
        };
        match set {
            Set::Preset(preset) => *s = preset.style(),
            Set::Accent(v) => s.accent = v,
            Set::Typeface(v) => s.typeface = v,
            Set::Backing(v) => s.backing = v,
            Set::Ink(v) => s.ink = v,
            Set::Color(v) => s.color = v,
            Set::Blur(v) => s.blur = v.min(100),
            Set::Tint(v) => s.tint = v.min(100),
            Set::Corners(v) => s.corners = v.min(CORNERS),
            Set::Border => s.border ^= true,
            Set::Shadow => s.shadow ^= true,
            Set::Scene => s.scene ^= true,
            _ => {}
        }
    }

    pub fn desktop_id(&self, id: &str) -> Option<WidgetId> {
        if matches!(id, "apps" | "wallpaper" | "workspaces") {
            return None;
        }
        widget::find_tile(id).map(|i| i.id).or_else(|| self.widgets.plugins.iter().find(|p| p.id == id).map(|p| p.id))
    }

    pub fn desktop_monitor(&self, w: &Widget) -> MonitorId {
        self.monitor_keys.iter().position(|k| k == &w.display).unwrap_or(0)
    }

    pub fn desktop_visible(&self, id: &str) -> bool {
        self.saved.desktop.get(id).is_some_and(|w| self.desktop_uncovered(self.desktop_monitor(w)))
    }

    pub fn desktop_position(&self, mon: MonitorId, id: WidgetId, room: [i32; 2], at: [i32; 2], snap: bool) -> [i32; 2] {
        let size = self.saved.desktop.get(id).map(|w| w.size).unwrap_or_default().dimensions();
        [0, 1].map(|i| {
            let end = (room[i] - size[i]).max(0);
            let x = at[i].clamp(0, end);
            if !snap {
                return x;
            }
            let mut best = x;
            let mut delta = 9;
            let mut consider = |target: i32| {
                let d = (x - target).abs();
                if d < delta && (0..=end).contains(&target) {
                    best = target;
                    delta = d;
                }
            };
            for target in [0, 16, end, end - 16] {
                consider(target);
            }
            for (other, w) in &self.saved.desktop {
                if other == id || self.desktop_monitor(w) != mon || self.desktop_id(other).is_none() {
                    continue;
                }
                let start = w.position(room)[i];
                let stop = start + w.size.dimensions()[i];
                for target in [start, stop - size[i], stop + 16, start - size[i] - 16, stop, start - size[i]] {
                    consider(target);
                }
            }
            best
        })
    }

    fn desktop_room(&self, mon: MonitorId) -> [i32; 2] {
        let Some(m) = self.monitors.get(mon) else { return [1280, 720] };
        let mut room = [m.rect.w, m.rect.h].map(|v| v as f32 / m.scale.max(0.5));
        for (edge, px) in self.config.reserved(self.bar_edge(mon)) { room[usize::from(!edge.vertical())] -= px; }
        room.map(|v| (v / self.desktop_zoom()) as i32)
    }

    /// Whether `w` keeps `gap` to every widget on this display but `id`.
    fn desktop_free(&self, mon: MonitorId, id: WidgetId, w: &Widget, gap: i32) -> bool {
        let room = self.desktop_room(mon);
        let ([left, top], [width, height]) = (w.position(room), w.size.dimensions());
        !self.saved.desktop.iter().any(|(other, o)| {
            if other == id || self.desktop_monitor(o) != mon || self.desktop_id(other).is_none() {
                return false;
            }
            let ([a, b], [ow, oh]) = (o.position(room), o.size.dimensions());
            a < left + width + gap && a + ow + gap > left && b < top + height + gap && b + oh + gap > top
        })
    }

    /// The first free places from the top right, column by column.
    fn desktop_places(&self, mon: MonitorId, id: WidgetId, size: Size) -> impl Iterator<Item = Widget> {
        let ([width, height], [w, h]) = (self.desktop_room(mon), size.dimensions());
        let step = if size == Size::Small { 180 } else { 360 };
        (16..(width - w + 1).max(17)).step_by(step).flat_map(move |x| (16..(height - h + 1).max(17)).step_by(180).map(move |y| [x, y]))
            .map(move |inset| Widget { size, far: [true, false], inset, ..Widget::default() })
            .filter(move |w| self.desktop_free(mon, id, w, 16))
    }

    fn free_widget(&self, mon: MonitorId, id: WidgetId) -> Widget {
        self.desktop_places(mon, id, Size::default()).next()
            .unwrap_or(Widget { far: [true, false], inset: [16, 16], ..Widget::default() })
    }

    pub(crate) fn desktop_do(&mut self, mon: MonitorId, action: Do, fx: &mut Vec<Effect>) {
        use settings::Do as S;
        match action {
            Do::Move(id, from, to) => return self.move_widget(mon, id, from, to, fx),
            Do::Gallery(..) => return,
            Do::Bar(id) if !self.accepts_widget(id, Landing::Bar(0, false)) => return,
            Do::Hover(id, on) => {
                if on || self.desktop_hover == Some(id) { self.desktop_hover = on.then_some(id); }
                return;
            }
            Do::Edit(id) => {
                if id.is_some() || self.settings.is_none() {
                    self.settings_do(mon, S::Open(settings::Tab::Desktop), fx);
                }
                if let Some(s) = &mut self.settings { s.desktop = id; }
                return;
            }
            Do::Set(set) => {
                self.desktop_set(self.desktop_edited(), set);
                fx.push(Effect::Save(Box::new(self.saved.clone())));
                return;
            }
            _ => {}
        }
        // The menu stays open to compare looks.
        if self.open.is_some() && !matches!(action, Do::Quick(..)) {
            self.set_open(None, fx);
        }
        match action {
            Do::Edit(_) | Do::Set(_) | Do::Hover(..) => return,
            Do::Quick(id, set) => {
                if !self.saved.desktop.contains_key(id) { return; }
                self.desktop_set(Some(id), set);
            }
            Do::PickPhoto(folder) => { fx.push(Effect::PickPhoto(folder)); return; }
            Do::PhotoInterval(minutes) => {
                if !crate::photo::INTERVALS.contains(&minutes) { return }
                let Some(source)=self.saved.photo.as_mut().filter(|s|s.folder) else { return };
                source.minutes=minutes;
                self.photo.clear();
            }
            Do::ClearPhoto => { self.saved.photo=None; self.photo.clear(); }
            Do::Settings("photo") => {
                self.settings_do(mon, S::Open(settings::Tab::Desktop), fx);
                if let Some(s) = &mut self.settings {
                    s.desktop = self.saved.desktop.contains_key("photo").then_some("photo");
                }
                return;
            }
            Do::Bar("photo") => return,
            Do::ToggleDrag => self.saved.disable_widget_drag ^= true,
            Do::Settings(id) => {
                if self.widgets.plugins.iter().any(|p| p.id == id) {
                    self.settings_do(mon, S::Plugin(Some(id)), fx);
                } else {
                    self.settings_do(mon, S::Open(settings::Tab::Widgets), fx);
                    self.settings_do(mon, S::Pick(Some(id)), fx);
                }
                return;
            }
            Do::Starter => {
                for id in ["clock", "weather", "music"] { self.desktop_do(mon, Do::Add(id), fx); }
                return;
            }
            Do::Gallery(..) | Do::Move(..) => unreachable!(),
            Do::Add(id) | Do::Place(id, ..) => {
                if self.desktop_id(id).is_none() {
                    return;
                }
                let display = self.monitor_keys.get(mon).cloned().unwrap_or_default();
                if !self.saved.desktop.contains_key(id) {
                    self.saved.desktop.insert(id.into(), self.free_widget(mon, id));
                }
                let Some(w) = self.saved.desktop.get_mut(id) else { return };
                w.display = display;
                if let Do::Place(_, room, at) = action {
                    w.anchor(room, at);
                }
            }
            Do::Resize(id, size) => {
                let Some(w) = self.saved.desktop.get(id) else { return };
                let (mon, mut next) = (self.desktop_monitor(w), Widget { size, ..w.clone() });
                // A larger one moves to the nearest free place instead of covering its neighbors.
                if self.desktop_free(mon, id, w, 0) && !self.desktop_free(mon, id, &next, 0) {
                    let room = self.desktop_room(mon);
                    let [x, y] = w.position(room);
                    let far = |w: &Widget| { let [a, b] = w.position(room); (a - x).pow(2) + (b - y).pow(2) };
                    if let Some(spot) = self.desktop_places(mon, id, size).min_by_key(far) {
                        (next.far, next.inset) = (spot.far, spot.inset);
                    }
                }
                self.saved.desktop.insert(id.into(), next);
            }
            Do::Bar(id) | Do::Pill(id) | Do::Remove(id) => {
                if self.saved.desktop.remove(id).is_none() {
                    return;
                }
                if action == Do::Bar(id) && self.side_of(id).is_none() {
                    self.settings_do(mon, S::Place(id, Some(Side::Right)), fx);
                } else if action == Do::Pill(id) && self.tile_page(id).is_none() {
                    self.put_tile(id, true, fx);
                }
            }
        }
        fx.push(Effect::Save(Box::new(self.saved.clone())));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Saved;

    #[test]
    fn preset_changes_only_the_edited_style_and_old_styles_keep_their_font() {
        let old: Style = serde_json::from_str(r#"{"corners":17}"#).unwrap();
        assert_eq!(old, Style { corners: 17, ..Style::default() });
        let mut app = App::new(Default::default(), Default::default());
        let set = |app: &mut App, d| app.desktop_do(0, d, &mut vec![]);
        set(&mut app, Do::Add("clock"));
        set(&mut app, Do::Set(Set::Preset(Preset::Paper)));
        set(&mut app, Do::Edit(Some("clock")));
        for preset in Preset::ALL {
            set(&mut app, Do::Set(Set::Preset(preset)));
            assert_eq!(app.desktop_style("clock"), preset.style());
            assert_eq!(app.saved.desktop_look.style, Preset::Paper.style());
        }
        set(&mut app, Do::Set(Set::Accent(Some(0xabcdef))));
        set(&mut app, Do::Set(Set::Typeface(Typeface::Bahnschrift)));
        let style = app.desktop_style("clock");
        assert_eq!((style.accent,style.typeface),(Some(0xabcdef),Typeface::Bahnschrift));
        assert_eq!(style, serde_json::from_str(&serde_json::to_string(&style).unwrap()).unwrap());
    }

    #[test]
    fn quick_menu_targets_its_widget_even_while_editing_another() {
        let mut app=App::new(Default::default(),Default::default());
        for d in [Do::Add("clock"),Do::Add("weather"),Do::Edit(Some("clock")),
            Do::Quick("weather",Set::Preset(Preset::Night)),Do::Quick("weather",Set::Accent(None)),
            Do::Quick("weather",Set::Face("weather",2))] {
            app.desktop_do(0,d,&mut vec![]);
        }
        assert_eq!(app.desktop_style("clock"), Style::default());
        assert_eq!(app.desktop_style("weather"), Style {accent:None,..Preset::Night.style()});
        assert_eq!(app.saved.desktop["weather"].face,2);
        assert_eq!(app.desktop_edited(),Some("clock"));
    }

    #[test]
    fn the_desktop_menu_stays_open_while_comparing_looks() {
        use crate::msg::{Menu, Place};
        let mut app = App::new(Default::default(), Default::default());
        app.desktop_do(0, Do::Add("clock"), &mut vec![]);
        app.set_open(Some(crate::app::Open { monitor: 0, place: Place::Menu(Menu::Desktop("clock")), held: true }), &mut vec![]);
        app.desktop_do(0, Do::Quick("clock", Set::Preset(Preset::Paper)), &mut vec![]);
        assert!(app.open.is_some());
        app.desktop_do(0, Do::Resize("clock", Size::Large), &mut vec![]);
        assert!(app.open.is_none());
    }

    #[test]
    fn a_widget_keeps_its_own_look_apart_from_the_shared_one() {
        let mut app = App::new(Default::default(), serde_json::from_str::<Saved>("{}").unwrap());
        assert_eq!(app.saved.desktop_look, Look::default());
        let set = |app: &mut App, d| app.desktop_do(0, d, &mut vec![]);
        for id in ["clock", "weather"] { set(&mut app, Do::Add(id)); }
        set(&mut app, Do::Set(Set::Backing(Backing::Liquid)));
        set(&mut app, Do::Edit(Some("clock")));
        assert_eq!(app.settings.as_ref().unwrap().tab, settings::Tab::Desktop);
        set(&mut app, Do::Set(Set::Color(Some(0x3366ff))));
        set(&mut app, Do::Set(Set::Zoom(3)));
        assert_eq!((app.desktop_style("clock").backing, app.desktop_style("clock").color), (Backing::Liquid, Some(0x3366ff)));
        assert_eq!((app.desktop_style("weather").color, app.saved.desktop_look.zoom), (None, ZOOM.0));
        let saved: Saved = serde_json::from_str(&serde_json::to_string(&app.saved).unwrap()).unwrap();
        assert_eq!((&saved.desktop, saved.desktop_look), (&app.saved.desktop, app.saved.desktop_look));
        set(&mut app, Do::Set(Set::Reset));
        assert!(app.saved.desktop["clock"].style.is_none() && app.saved.desktop_look.style.backing == Backing::Liquid);
        set(&mut app, Do::Remove("clock"));
        assert!(app.desktop_edited().is_none());
    }

    #[test]
    fn widgets_find_room_of_their_own() {
        let mut app = App::new(Default::default(), serde_json::from_str::<Saved>("{}").unwrap());
        app.desktop_do(0, Do::Starter, &mut vec![]);
        let places = |app: &App| ["clock", "weather", "music"].map(|id| app.saved.desktop[id].position([1280, 720]));
        assert_eq!(places(&app), [[920, 16], [920, 196], [920, 376]]);
        // No room below for a large one: it goes beside the column, the others stay.
        app.desktop_do(0, Do::Resize("clock", Size::Large), &mut vec![]);
        assert_eq!(places(&app), [[560, 16], [920, 196], [920, 376]]);
        app.desktop_do(0, Do::Resize("clock", Size::Small), &mut vec![]);
        assert_eq!(places(&app)[0], [740, 16]);
    }

    #[test]
    fn the_bar_takes_room_from_the_widgets() {
        use crate::{config::Edge, data::{MonitorInfo, Rect}};
        let mut app = App::new(Default::default(), serde_json::from_str::<Saved>("{}").unwrap());
        app.monitors = vec![MonitorInfo { rect: Rect { x: 0, y: 0, w: 1920, h: 740 }, scale: 1., hz: 60 }];
        let bar = app.config.reserved(Edge::Top)[0].1 as i32;
        assert!(bar > 20);
        assert_eq!(app.desktop_room(0), [1920, 740 - bar]);
        // Four fit under each other on the bare display, not under the bar.
        for id in ["clock", "weather", "music", "todos"] { app.desktop_do(0, Do::Add(id), &mut vec![]); }
        assert_eq!(app.saved.desktop["todos"].inset, [376, 16]);
        app.config.bar.position = Edge::Left;
        assert_eq!(app.desktop_room(0)[1], 740);
    }

    #[test]
    fn corners_survive_resize_and_disconnect() {
        let mut app = App::new(Default::default(), serde_json::from_str::<Saved>("{}").unwrap());
        assert!(!app.saved.disable_widget_drag && app.saved.desktop.is_empty());
        app.monitor_keys = vec!["main".into(), "second".into()];
        app.desktop_do(1, Do::Place("machine", [1000, 800], [640, 616]), &mut vec![]);
        let saved: Saved = serde_json::from_str(&serde_json::to_string(&app.saved).unwrap()).unwrap();
        let w = &saved.desktop["machine"];
        assert_eq!(w.position([1200, 900]), [840, 716]);
        assert_eq!(w.position([200, 100]), [0, 0]);
        assert_eq!(app.desktop_monitor(w), 1);
        app.monitor_keys.pop();
        assert_eq!(app.desktop_monitor(w), 0);
        assert_eq!(app.saved.desktop["machine"].display, "second");
        assert!(app.desktop_id("absent.plugin").is_none());
    }

    #[test]
    fn coverage_and_away_stop_desktop_sources() {
        use crate::{
            data::Rect,
            msg::{Event, Msg},
        };
        let mut app = App::new(Default::default(), Default::default());
        app.desktop_do(0, Do::Add("world_clock"), &mut vec![]);
        assert!(app.tile_visible("world_clock"));
        app.on(1, Msg::Event(Event::BarWindows(vec![(0, true, Rect { x: 0, y: 0, w: 1920, h: 1000 })])));
        app.on(1000, Msg::Event(Event::Wake));
        assert!(!app.tile_visible("world_clock"));
        app.on(1001, Msg::Event(Event::DesktopFront(true)));
        assert!(app.tile_visible("world_clock"));
        app.away = true;
        assert!(!app.tile_visible("world_clock"));
    }

    #[test]
    fn drag_out_defaults_on_and_requires_an_active_drag() {
        use crate::{
            msg::Sorted,
            settings::{Do as S, code},
        };
        let mut app = App::new(Default::default(), Default::default());
        let mut fx = vec![];
        let target = Landing::Desktop([1200, 800], [180, 120]);
        let drop = Do::Move("clock", Source::Bar, target);
        app.desktop_do(0, drop, &mut fx);
        assert!(app.saved.desktop.is_empty());
        app.settings_do(0, S::Place("clock", Some(Side::Left)), &mut fx);
        for step in [Sorted::Start, Sorted::Away] {
            app.settings_do(0, S::Sort { id: code("clock"), step, bar: true }, &mut fx);
        }
        app.desktop_do(0, drop, &mut fx);
        assert!(app.sorting.is_none() && app.side_of("clock").is_none());
        assert_eq!(app.saved.desktop["clock"].position([1200, 800]), [180, 120]);
        app.desktop_do(0, Do::Pill("clock"), &mut fx);
        for step in [Sorted::Start, Sorted::Away] {
            app.settings_do(0, S::TileSort { id: code("clock"), step }, &mut fx);
        }
        app.desktop_do(0, Do::Move("clock", Source::Pill, target), &mut fx);
        assert!(app.tile_sorting.is_none() && app.tile_page("clock").is_none());
        assert!(app.saved.desktop.contains_key("clock"));
    }

    #[test]
    fn old_false_is_not_an_opt_out_and_new_choice_survives_restart() {
        let saved: Saved = serde_json::from_str(r#"{"drag_to_desktop":false}"#).unwrap();
        assert!(!saved.disable_widget_drag);
        let mut app = App::new(Default::default(), saved);
        app.desktop_do(0, Do::ToggleDrag, &mut vec![]);
        let saved: Saved = serde_json::from_str(&serde_json::to_string(&app.saved).unwrap()).unwrap();
        assert!(saved.disable_widget_drag);
    }

    #[test]
    fn transfers_use_the_pointed_slot_once_and_reject_invalid_drops() {
        use crate::{msg::Sorted, settings::{Do as S, code}};
        let mut app = App::new(Default::default(), Default::default());
        let fx = &mut vec![];
        app.config.pill.pages.clear();
        app.config.pill.tiles = vec!["clock".into(), "music".into()];
        app.add_page(false, fx);
        app.put_tile("weather", true, fx);
        app.settings_do(0, S::Place("clock", Some(Side::Right)), fx);
        let bar = Landing::Bar(code("machine"), false);
        let pill = Landing::Pill(1, Some((code("weather"), false)));
        app.settings_do(0, S::Sort { id: code("clock"), step: Sorted::Start, bar: true }, fx);
        app.desktop_do(0, Do::Move("clock", Source::Bar, pill), fx);
        assert!(app.side_of("clock").is_none());
        assert_eq!(app.tiles(), ["clock", "weather"]);
        assert_eq!(app.config.pill.tiles, ["music"]);
        for z in settings::Zone::ALL {
            app.settings_do(0, S::Zone("machine", z), fx);
            app.sort_tile(code("clock"), Sorted::Start, fx);
            app.desktop_do(0, Do::Move("clock", Source::Pill, bar), fx);
            assert_eq!(app.tile_page("clock"), None);
            assert!(app.config.bar.zone_mut(z).windows(2).any(|v| v == ["clock", "machine"]));
            app.desktop_do(0, Do::Add("clock"), fx);
            app.desktop_do(0, Do::Move("clock", Source::Desktop, pill), fx);
            assert_eq!(app.tiles(), ["clock", "weather"]);
            app.desktop_do(0, Do::Add("clock"), fx);
            app.desktop_do(0, Do::Move("clock", Source::Desktop, bar), fx);
            assert!(!app.saved.desktop.contains_key("clock"));
            assert_eq!(app.config.bar.zones().into_iter().flatten().filter(|x| *x == "clock").count(), 1);
        }
        app.desktop_do(0, Do::Move("clock", Source::Gallery, Landing::Pill(0, None)), fx);
        assert_eq!(app.tile_page("clock"), Some(0));
        app.desktop_do(0, Do::Add("music"), fx);
        app.desktop_do(0, Do::Move("music", Source::Desktop, bar), fx);
        assert!(app.saved.desktop.contains_key("music"));
        app.saved.desktop_look.locked = true;
        app.desktop_do(0, Do::Move("music", Source::Desktop, pill), fx);
        assert!(app.saved.desktop.contains_key("music"));
        assert!(!app.accepts_widget("music", Landing::Desktop([900, 700], [0, 0])));
        app.saved.desktop_look.locked = false;
        for id in ["apps", "wallpaper", "workspaces"] {
            assert!(!app.accepts_widget(id, Landing::Desktop([900, 700], [0, 0])));
        }
        for (locked, disabled, away, target) in [
            (true, false, false, pill), (false, true, false, pill), (false, false, true, pill),
            (false, false, false, Landing::Cancel),
        ] {
            for step in [Sorted::Start, Sorted::Away] {
                app.settings_do(0, S::Sort { id: code("clock"), step, bar: true }, fx);
            }
            app.config.bar.locked = locked;
            app.saved.disable_widget_drag = disabled;
            app.away = away;
            app.desktop_do(0, Do::Move("clock", Source::Bar, target), fx);
            assert!(app.side_of("clock").is_some() && app.sorting.is_none());
            assert_eq!(app.tile_page("clock"), Some(0));
            app.config.bar.locked = false;
            app.saved.disable_widget_drag = false;
            app.away = false;
        }
    }

    #[test]
    fn snapping_and_transfers_preserve_other_places() {
        let mut app = App::new(Default::default(), Default::default());
        let room = [1400, 900];
        let mut fx = vec![];
        app.desktop_do(0, Do::Place("clock", room, [100, 100]), &mut fx);
        app.desktop_do(0, Do::Add("clock"), &mut fx);
        assert_eq!(app.saved.desktop.len(), 1);
        assert_eq!(app.desktop_position(0, "notes", room, [457, 104], true), [460, 100]);
        assert_eq!(app.desktop_position(0, "notes", room, [457, 104], false), [457, 104]);
        app.desktop_do(0, Do::Bar("clock"), &mut fx);
        assert!(app.saved.desktop.is_empty() && app.side_of("clock").is_some());
        app.desktop_do(0, Do::Add("clock"), &mut fx);
        app.desktop_do(0, Do::Pill("clock"), &mut fx);
        assert!(app.saved.desktop.is_empty() && app.tile_page("clock").is_some() && app.side_of("clock").is_some());
    }
}
