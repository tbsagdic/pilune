//! File cấu hình `%APPDATA%\Pilune\config.toml`. Tên mục và khoá bằng tiếng Việt không dấu, vì người dùng sửa tay.

pub mod page;

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::data::Zone;
use crate::look::{Corners, Material, WALLPAPER_ID};

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub modes: Vec<crate::modes::Mode>,
    pub bar: BarConfig,
    pub appearance: LookConfig,
    pub machine: MachineBar,
    pub quota: QuotaBar,
    pub color: ColorConfig,
    pub pill: PillConfig,
    pub dock: DockConfig,
    pub tiling: TilingConfig,
    pub music: MusicConfig,
    pub weather: WeatherConfig,
    pub calendar: CalendarConfig,
    pub clock: ClockConfig,
    pub world_clock: ClocksConfig,
    pub currency: MoneyConfig,
    pub news: NewsConfig,
    pub mail: MailConfig,
    pub quick_commands: QuickConfig,
    pub t3code: T3Config,
    pub discord: DiscordConfig,
    pub apps: AppsConfig,
    pub start: StartConfig,
    pub terminal: TerminalConfig,
    pub permissions: RightsConfig,
    pub keys: KeysConfig,
    pub touchpad: crate::touchpad::Bindings,
    pub screenshot: SnapConfig,
    pub record: RecordConfig,
    pub chat: ChatConfig,
    pub tray: TrayConfig,
    pub cleanup: crate::sweep::Config,
    pub ram: CleanConfig,
    pub github: Switch,
    pub dev_ports: PortsConfig,
    pub sites: SitesConfig,
    pub clipboard: Switch,
    pub coding_time: CodeConfig,
    pub screen_time: Switch,
    pub wallpaper: WallsConfig,
    pub downloads: DownloadsConfig,
    pub task_manager: TaskMgrConfig,
    pub updates: UpdateConfig,
    /// Ô người dùng điền cho từng plugin, theo tên thư mục của nó. Khoá bí mật không nằm ở đây.
    pub plugin: BTreeMap<String, BTreeMap<String, String>>,
}

/// Cụm nào nằm ở đâu trên thanh. Tên cụm là [`crate::widget::Info::id`] hoặc tên thư mục của plugin.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BarConfig {
    pub position: Edge,
    pub screen_edges: Vec<String>,
    pub screen_corners: Vec<String>,
    pub width: u8,
    pub app_alignment: Option<AppAlignment>,
    /// Màn hình phụ cũng có thanh.
    pub other_screens: bool,
    /// Only the display of the window in use shows its bar.
    pub follow_display: bool,
    pub desktop_corner: bool,
    /// Widgets on the bar stay where they are. Settings can still move them.
    pub locked: bool,
    pub gap: u8,
    pub shadow: u8,
    pub round_window_corners: bool,
    /// No glass on a display while a maximized window fills it.
    pub solid_maximized: bool,
    /// From the outer clusters to the left and right screen edges, for the floating bar.
    pub side_gap: u8,
    /// Corners of the floating clusters and pill. Half the bar height or more is fully round.
    pub radius: u8,
    pub hidden_screens: Vec<String>,
    pub hidden_clusters: Vec<String>,
    pub apps_per_screen: bool,
    pub notices_on: NoticeScreen,
    /// Khi có app toàn màn hình: `"an"` (ẩn hẳn) hoặc `"cham_mep"` (chạm mép 300 ms thì trượt ra).
    pub fullscreen: FullscreenBar,
    /// Thanh trượt khỏi màn hình khi không dùng, chạm mép thì hiện lại. Cửa sổ phóng to được cả màn hình.
    #[serde(deserialize_with = "hide_mode")]
    pub auto_hide: AutoHide,
    pub reveal_delay: u64,
    pub slide: u16,
    pub wheel: bool,
    /// Scrolling up makes it quieter or darker, for each device of its own.
    pub wheel_reverse: bool,
    pub touchpad_reverse: bool,
    /// One brightness slider for all displays.
    pub one_brightness: bool,
    /// The percentage next to the large sliders of the control center.
    pub slider_numbers: bool,
    /// Wi-Fi, sound, battery and the clock open their own page instead of the control center.
    pub direct_status: bool,
    pub double_click: BlankAction,
    pub middle_click: BlankAction,
    pub height: u8,
    pub icon_size: u8,
    pub icon_spacing: u8,
    pub background_opacity: u8,
    pub hidden_status: Vec<String>,
    /// The icons of the status cluster from left to right. Those it leaves out follow in their usual order.
    pub status_order: Vec<String>,
    /// Bên trái pill, từ trái sang phải. `wallpaper` luôn nằm ở góc.
    /// At the left screen edge, from the edge inwards.
    pub left_edge: Vec<String>,
    /// Next to the pill, on its left.
    pub left: Vec<String>,
    /// Bên phải pill, từ trái sang phải. Cụm trạng thái mặc định ở góc phải, kéo vào đây để đổi chỗ.
    pub right: Vec<String>,
    /// At the right screen edge, before the status cluster unless that has a place of its own.
    pub right_edge: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlankAction {
    #[default]
    None,
    Desktop,
    TaskManager,
    Mute,
    Screenshot,
    Start,
    HideBar,
}

impl BlankAction {
    pub const ALL: [Self; 7] = [
        Self::None,
        Self::Desktop,
        Self::TaskManager,
        Self::Mute,
        Self::Screenshot,
        Self::Start,
        Self::HideBar,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Desktop => "desktop",
            Self::TaskManager => "task_manager",
            Self::Mute => "mute",
            Self::Screenshot => "screenshot",
            Self::Start => "start",
            Self::HideBar => "hide_bar",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::None => crate::t!("Không làm gì", "Do nothing"),
            Self::Desktop => crate::t!("Hiện desktop", "Show desktop"),
            Self::TaskManager => crate::t!("Trình quản lý tác vụ", "Task manager"),
            Self::Mute => crate::t!("Tắt tiếng", "Mute"),
            Self::Screenshot => crate::t!("Chụp màn hình", "Screenshot"),
            Self::Start => crate::t!("Mở Start", "Open Start"),
            Self::HideBar => crate::t!("Ẩn thanh", "Hide bar"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoticeScreen { All, Main, Active }

pub const MIN_ICON_SPACING: u8 = 6;
pub const MAX_ICON_SPACING: u8 = 18;

impl BarConfig {
    pub fn override_for(&self, i: usize, key: &str) -> Option<&str> {
        let find = |id: &str| self.screen_edges.iter().find_map(|s| {
            let (screen, edge) = s.rsplit_once(':')?;
            (screen == id).then_some(edge)
        });
        if !key.is_empty() && let Some(edge) = find(key) { return Some(edge); }
        if self.screen_edges.is_empty() { return None; }
        find(&(i + 1).to_string())
    }

    pub fn edge_for(&self, i: usize, key: &str) -> Edge {
        match self.override_for(i, key) {
            Some("top") => Edge::Top,
            Some("bottom") => Edge::Bottom,
            Some("left") => Edge::Left,
            Some("right") => Edge::Right,
            _ => self.position,
        }
    }

    pub fn enabled_for(&self, i: usize, key: &str) -> bool {
        self.enabled_on(i) && (key.is_empty() || !self.hidden_screens.iter().any(|s| s == key))
    }

    pub fn enabled_on(&self, i: usize) -> bool {
        (i == 0 || self.other_screens) && !self.hidden_screens.iter().any(|s| s.parse::<usize>() == Ok(i + 1))
    }

    pub fn cluster_on(&self, i: usize, id: &str) -> bool {
        !self.hidden_clusters.iter().any(|s| s.split_once(':').is_some_and(|(n, key)| key == id && n.parse::<usize>() == Ok(i + 1)))
    }

    /// The four places on the bar, from left to right.
    pub fn zones(&self) -> [&Vec<String>; 4] {
        [&self.left_edge, &self.left, &self.right, &self.right_edge]
    }

    pub fn zone_mut(&mut self, zone: BarZone) -> &mut Vec<String> {
        match zone {
            BarZone::LeftEdge => &mut self.left_edge,
            BarZone::Left => &mut self.left,
            BarZone::Right => &mut self.right,
            BarZone::RightEdge => &mut self.right_edge,
        }
    }

    pub fn zone_of(&self, id: &str) -> Option<BarZone> {
        BarZone::ALL.into_iter().zip(self.zones()).find(|(_, list)| list.iter().any(|x| x == id)).map(|(zone, _)| zone)
    }

    /// Whether this cluster is on the bar.
    pub fn has(&self, id: &str) -> bool {
        self.zone_of(id).is_some()
    }

    /// Takes a cluster off the bar.
    pub fn take(&mut self, id: &str) {
        for zone in BarZone::ALL {
            self.zone_mut(zone).retain(|x| x != id);
        }
    }

    pub fn shows(&self, id: &str) -> bool {
        !self.hidden_status.iter().any(|item| item == id)
    }

    /// The parts of the status cluster from left to right.
    pub fn status_parts(&self) -> [&'static str; 6] {
        let mut all = ["bell", "input", "wifi", "sound", "battery", "clock"];
        all.sort_by_key(|id| self.status_order.iter().position(|o| o == id).unwrap_or(usize::MAX));
        all
    }
}

/// A place on the bar that keeps its own order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarZone {
    LeftEdge,
    /// Left of the pill, next to it.
    Left,
    Right,
    RightEdge,
}

impl BarZone {
    pub const ALL: [Self; 4] = [Self::LeftEdge, Self::Left, Self::Right, Self::RightEdge];
}

/// Bộ ô mà bản 0.1.0 và 0.1.1 tự ghi vào file lần đầu chạy.
const OLD_BAR: (&[&str], &[&str]) = (&["wallpaper", "project", "machine", "quota"], &["apps", "github"]);
const OLD_TILES: &[&str] = &[
    "music", "weather", "agent", "project", "quota", "timer", "focus", "todos", "notifications", "dev_ports",
    "clipboard", "shelf", "layouts", "coding_time", "server", "calendar",
];

impl Default for BarConfig {
    fn default() -> Self {
        let list = |v: &[&str]| v.iter().map(|s| s.to_string()).collect();
        Self {
            position: Edge::Top,
            screen_edges: vec![],
            screen_corners: vec![],
            width: 52,
            app_alignment: None,
            other_screens: true,
            follow_display: false,
            desktop_corner: true,
            locked: false,
            gap: 10,
            side_gap: 14,
            radius: 25,
            shadow: 18,
            round_window_corners: false,
            solid_maximized: false,
            hidden_screens: vec![],
            hidden_clusters: vec![],
            apps_per_screen: false,
            notices_on: NoticeScreen::All,
            fullscreen: FullscreenBar::Hidden,
            auto_hide: AutoHide::Never,
            reveal_delay: 200,
            slide: 100,
            wheel: true,
            wheel_reverse: false,
            touchpad_reverse: false,
            one_brightness: false,
            slider_numbers: false,
            direct_status: false,
            double_click: BlankAction::None,
            middle_click: BlankAction::None,
            height: 34,
            icon_size: 22,
            icon_spacing: 9,
            background_opacity: 100,
            hidden_status: vec![],
            status_order: vec![],
            left_edge: vec![],
            left: list(&["apps"]),
            right: vec![],
            right_edge: vec![],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoHide {
    #[default]
    Never,
    Always,
    Maximized,
    Touching,
}

impl AutoHide {
    pub fn enabled(self) -> bool { self != Self::Never }
    pub fn smart(self) -> bool { matches!(self, Self::Maximized | Self::Touching) }
}

// Tệp cũ lưu tu_an dưới dạng đúng/sai.
fn hide_mode<'de, D: serde::Deserializer<'de>>(d: D) -> Result<AutoHide, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Setting { Old(bool), Mode(AutoHide) }
    Ok(match Setting::deserialize(d)? {
        Setting::Old(false) => AutoHide::Never,
        Setting::Old(true) => AutoHide::Always,
        Setting::Mode(mode) => mode,
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FullscreenBar {
    #[default]
    Hidden,
    EdgeTouch,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LookConfig {
    pub brightness: crate::look::Brightness,
    /// Turn the dark mode of Windows on and off by itself.
    pub auto_dark: AutoDark,
    /// The hours for `auto_dark = "hours"`, 0 to 23.
    pub dark_from: u8,
    pub dark_to: u8,
    pub language: Language,
    pub size: UiSize,
    pub font_weight: FontWeight,
    pub motion: MotionFeel,
    pub motion_speed: MotionSpeed,
    /// Giữ tương thích với file cấu hình cũ (`kinh = true` tương đương `chat_lieu = "kinh_mo"`).
    pub glass: bool,
    /// Chủ đề đang dùng: `"wallpaper"`, `"pure_black"`, tên bộ có sẵn, `"store:<id>"` hoặc `"custom:<id>"`.
    pub theme: String,
    /// Chất liệu nền độc lập với chủ đề: `"theo_hinh_nen"`, `"hinh_nen_dam"`, `"kinh_mo"`, `"mau_don"` (chừa `"kinh_long"`).
    pub material: Material,
    /// Chỉnh thêm màu nền trên (`#RRGGBB`), trống là theo chủ đề.
    pub background_top: String,
    /// Chỉnh thêm màu nền dưới (`#RRGGBB`), trống là theo chủ đề.
    pub background_bottom: String,
    /// Mức bo góc khung: `"square"`, `"medium"`, `"round"`.
    pub corners: Corners,
    /// Viền mảnh 1 px quanh các khung nổi.
    pub thin_border: bool,
    /// Ba thanh kéo khi dùng Kính mờ (0–100): độ mờ, độ phủ màu, độ đậm màu.
    pub glass_blur: u8,
    pub glass_tint: u8,
    pub glass_saturation: u8,
}

impl Default for LookConfig {
    fn default() -> Self {
        Self {
            language: Language::default(),
            size: UiSize::default(),
            font_weight: FontWeight::default(),
            motion: MotionFeel::default(),
            motion_speed: MotionSpeed::default(),
            glass: false,
            theme: WALLPAPER_ID.into(),
            brightness: crate::look::Brightness::Dark,
            auto_dark: AutoDark::Off,
            dark_from: 19,
            dark_to: 7,
            material: Material::Wallpaper,
            background_top: String::new(),
            background_bottom: String::new(),
            corners: Corners::Medium,
            thin_border: false,
            glass_blur: 60,
            glass_tint: 65,
            glass_saturation: 50,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoDark {
    #[default]
    Off,
    Sun,
    Hours,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiSize {
    Small,
    #[default]
    Medium,
    Large,
    ExtraLarge,
}

impl UiSize {
    pub const fn factor(self) -> f32 {
        match self {
            Self::Small => 0.9,
            Self::Medium => 1.0,
            Self::Large => 1.12,
            Self::ExtraLarge => 1.25,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontWeight {
    Light,
    #[default]
    Regular,
    Bold,
}

impl FontWeight {
    pub const fn delta(self) -> i32 {
        match self {
            Self::Light => -100,
            Self::Regular => 0,
            Self::Bold => 100,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionFeel {
    #[default]
    Bouncy,
    Smooth,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionSpeed {
    Slow,
    #[default]
    Normal,
    Fast,
}

impl MotionSpeed {
    pub const fn factor(self) -> f32 {
        match self {
            Self::Slow => 1.35,
            Self::Normal => 1.0,
            Self::Fast => 0.72,
        }
    }
}

/// Số nào hiện trên cụm Máy tính: `cpu`, `gpu`, `ram`, `disk` (phần trăm bận của ổ cố định bận nhất).
/// Thẻ của cụm luôn có cpu, gpu và ram.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MachineBar {
    pub show: Vec<String>,
    /// Each number appears only while it is above its limit, in percent.
    pub only_high: bool,
    pub cpu_high: u8,
    pub gpu_high: u8,
    pub ram_high: u8,
    pub disk_high: u8,
}

impl MachineBar {
    /// In the order of [`crate::meters::LIMIT_KEYS`].
    pub fn limits(&self) -> [u8; 4] {
        [self.cpu_high, self.gpu_high, self.ram_high, self.disk_high]
            .map(|v| v.clamp(*crate::meters::LIMITS.start(), *crate::meters::LIMITS.end()))
    }
}

impl Default for MachineBar {
    fn default() -> Self {
        Self { show: vec!["cpu".into()], only_high: false, cpu_high: 80, gpu_high: 80, ram_high: 85, disk_high: 90 }
    }
}

/// Công cụ AI nào hiện trên cụm Hạn mức, theo [`crate::data::Tool::key`]. Trống là hai công cụ đầu tiên.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct QuotaBar {
    pub show: Vec<String>,
    /// Read the sign-in Cursor keeps on this PC and ask its server. Off until the user agrees.
    pub cursor: bool,
    /// The same for Command Code.
    pub command_code: bool,
    /// Ask the running Antigravity app when the CLI has no numbers. Nothing leaves this PC.
    pub antigravity_app: bool,
}

impl Default for QuotaBar {
    fn default() -> Self {
        Self { show: vec![], cursor: false, command_code: false, antigravity_app: true }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edge {
    #[default]
    Top,
    Bottom,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppAlignment {
    Start,
    Center,
    End,
    /// Percent of the way from the start to the end of the free space.
    At(u8),
}

impl<'de> serde::Deserialize<'de> for AppAlignment {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "snake_case")]
        enum Word { Start, Center, End }
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Given { Word(Word), Percent(i64) }
        Ok(match Given::deserialize(deserializer)? {
            Given::Word(Word::Start) => Self::Start,
            Given::Word(Word::Center) => Self::Center,
            Given::Word(Word::End) => Self::End,
            Given::Percent(n) => Self::At(n.clamp(0, 100) as u8),
        })
    }
}

impl Edge {
    pub fn vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ColorConfig {
    pub follow_app: bool,
    /// Màu nhấn dạng `#8ab4ff`. Trống là lấy theo hình nền.
    pub accent: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DockConfig {
    pub magnify: Magnify,
    pub middle_click_closes: bool,
    /// A click on an app with several windows minimizes or restores them instead of listing them.
    pub click_minimizes: bool,
    pub labels: bool,
    pub split_windows: bool,
    pub browser_profiles: bool,
    /// Dừng chuột trên app thì hiện hình các cửa sổ của nó.
    pub previews: bool,
    /// Resting on a preview shows the whole window in its place.
    pub peek: bool,
    /// Opt into the experimental workspace controller.
    pub workspaces: bool,
    pub workspace_source: WorkspaceSource,
    pub workspace_keys: WorkspaceKeys,
    /// Only the primary display has workspaces. Windows on the others are left alone.
    pub workspace_primary_only: bool,
    /// Bars on the other displays list workspaces too. Off, they keep the app icons.
    pub workspace_other_screens: bool,
    /// Picking the workspace in use goes back to the one before.
    pub workspace_toggle: bool,
    pub stage: bool,
    pub stage_right: bool,
    pub stage_desktop: bool,
    /// Lines like `1: Web`.
    pub workspace_names: Vec<String>,
    /// The numbers of workspaces that stay on the bar when they are empty.
    pub workspace_keep: Vec<String>,
    /// Lines like `3: 2`: an empty workspace 3 opens on the second display.
    pub workspace_displays: Vec<String>,
}

/// How Pilune's own workspaces share the screen between their windows. Lengths are in pixels at 100%.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TilingConfig {
    pub enabled: bool,
    pub gap: u16,
    pub edge: u16,
    /// Next to the bar when it is on top.
    pub edge_top: u16,
    /// A single window goes up to the edges.
    pub smart_edges: bool,
    pub new_windows: NewWindows,
    pub center_floating: bool,
    pub full_screen: FullScreen,
    /// Color of the frame around the window in use, like `#8ab4ff`. Empty leaves it to Windows.
    pub border: String,
    /// How thick the frame around the window in use is. The others keep the thin one of Windows.
    pub border_width: u16,
    pub cursor_jump: CursorJump,
    /// The window under the mouse gets the keyboard.
    pub focus_follows_mouse: bool,
    /// Apps that open floating, that Pilune leaves alone, and that open in one workspace. See [`crate::desks::AppRules`].
    pub float_apps: Vec<String>,
    pub ignore_apps: Vec<String>,
    pub workspace_apps: Vec<String>,
    /// Keys of the user's own, like `alt+g: toggle-floating`. See [`crate::binds`].
    pub keys: Vec<String>,
}

impl Default for TilingConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            gap: 5,
            edge: 5,
            edge_top: 5,
            smart_edges: false,
            new_windows: NewWindows::Tile,
            center_floating: true,
            full_screen: FullScreen::Maximize,
            border: String::new(),
            border_width: 3,
            cursor_jump: CursorJump::Off,
            focus_follows_mouse: false,
            float_apps: vec![],
            ignore_apps: vec![],
            workspace_apps: vec![],
            keys: vec![],
        }
    }
}

/// The part after `key:` of the first line about it.
pub fn about<'a>(lines: &'a [String], key: &str) -> Option<&'a str> {
    let part = |l: &'a String| l.split_once(':').filter(|l| l.0.trim() == key).map(|l| l.1.trim());
    lines.iter().find_map(part).filter(|s| !s.is_empty())
}

impl DockConfig {
    /// The display each workspace opens on, counted from 0.
    pub fn bound(&self) -> [Option<usize>; crate::desks::COUNT] {
        std::array::from_fn(|n| about(&self.workspace_displays, &(n + 1).to_string())?.parse::<usize>().ok()?.checked_sub(1))
    }
}

impl TilingConfig {
    pub fn apps(&self) -> crate::desks::AppRules {
        crate::desks::AppRules::parse(&self.float_apps, &self.ignore_apps, &self.workspace_apps)
    }

    pub fn binds(&self) -> Vec<crate::binds::Bind> {
        crate::binds::parse(&self.keys).into_iter()
            .filter(|b| b.acts.iter().all(|a| matches!(a, crate::binds::Act::Hot(_))))
            .collect()
    }

    pub fn rules(&self) -> Option<crate::desks::Rules> {
        // More than this leaves no room for windows.
        let px = |n: u16| i32::from(n.min(200));
        self.enabled.then(|| crate::desks::Rules {
            gap: px(self.gap),
            edge: px(self.edge),
            edge_top: px(self.edge_top),
            smart_edges: self.smart_edges,
            float_new: self.new_windows == NewWindows::Float,
            center: self.center_floating,
            cover: self.full_screen == FullScreen::Cover,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NewWindows {
    #[default]
    Tile,
    Float,
}

/// When the mouse pointer goes along with the keyboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CursorJump {
    #[default]
    Off,
    /// To the display being worked on.
    Display,
    /// To each window.
    Window,
}

/// What the key for full screen does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FullScreen {
    #[default]
    Maximize,
    /// Over the bar too.
    Cover,
}

/// Who manages the workspaces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceSource {
    /// Suspend Pilune while GlazeWM runs.
    #[default]
    Auto,
    Pilune,
    Glazewm,
}

/// What to hold with 1 to 9 and D for Pilune's own workspaces. Shift takes the window along.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceKeys {
    Alt,
    CtrlAlt,
    #[default]
    Off,
}

impl Default for DockConfig {
    fn default() -> Self {
        Self { magnify: Magnify::Large, previews: true, peek: true, middle_click_closes: false, click_minimizes: false, labels: false, split_windows: false, workspaces: false, workspace_source: WorkspaceSource::Auto, workspace_keys: WorkspaceKeys::Off, workspace_primary_only: false, workspace_other_screens: true, workspace_toggle: false, stage: false, stage_right: false, stage_desktop: true, workspace_names: vec![], workspace_keep: vec![], workspace_displays: vec![], browser_profiles: true }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Magnify {
    #[default]
    Large,
    Medium,
    /// Only the icon under the pointer grows, its neighbors stay where they are.
    Single,
    Off,
}

/// Độ nét bìa album động tải từ Apple Music.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverQuality {
    /// 360 px.
    Saver,
    /// 486 px.
    #[default]
    Medium,
    /// 768 px.
    Sharp,
}

impl CoverQuality {
    pub const fn height(self) -> u32 {
        match self {
            Self::Saver => 360,
            Self::Medium => 486,
            Self::Sharp => 768,
        }
    }

    pub const fn key(self) -> &'static str {
        match self {
            Self::Saver => "saver",
            Self::Medium => "medium",
            Self::Sharp => "sharp",
        }
    }
}

/// Ngôn ngữ giao diện, xem [`crate::lang`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    /// Tiếng Việt khi Windows có tiếng Việt trong danh sách ngôn ngữ, còn lại là tiếng Anh.
    #[default]
    Auto,
    Vi,
    En,
    Other(u8),
}

impl<'de> serde::Deserialize<'de> for Language {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let code = String::deserialize(deserializer)?;
        Ok(match code.as_str() {
            "auto" => Self::Auto,
            "vi" => Self::Vi,
            "en" => Self::En,
            _ => crate::lang::LANGUAGES.iter().position(|pair| pair.0 == code)
                .map_or(Self::En, |i| Self::Other(i as u8 + 2)),
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LyricsScript {
    Original,
    Romanized,
    #[default]
    Both,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlbumBackground {
    Off,
    AroundTile,
    #[default]
    WholePanel,
}

fn album_background<'de, D: serde::Deserializer<'de>>(d: D) -> Result<AlbumBackground, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Setting { Old(bool), Mode(AlbumBackground) }
    Ok(match Setting::deserialize(d)? {
        Setting::Old(false) => AlbumBackground::Off,
        Setting::Old(true) => AlbumBackground::WholePanel,
        Setting::Mode(mode) => mode,
    })
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MusicConfig {
    /// Lời bài hát chạy trên pill. Tìm lời qua Better Lyrics và LRCLIB.
    pub lyrics: bool,
    pub lyrics_script: LyricsScript,
    /// Show the window of the playing video in the music tile.
    pub video_preview: bool,
    /// Videos in a browser show on the pill like songs. The music tile always has them.
    pub videos_on_pill: bool,
    pub ignore_browser_previews: bool,
    /// Hiện bìa album động từ Apple Music trong ô Nhạc.
    pub motion_cover: bool,
    #[serde(deserialize_with = "album_background")]
    pub album_background: AlbumBackground,
    /// Độ nét bìa động: `"saver"` (360), `"vua"` (486), `"net"` (768).
    pub cover_quality: CoverQuality,
}

impl Default for MusicConfig {
    fn default() -> Self {
        Self {
            lyrics: true,
            lyrics_script: LyricsScript::Both,
            video_preview: false,
            videos_on_pill: true,
            ignore_browser_previews: false,
            motion_cover: true,
            album_background: AlbumBackground::WholePanel,
            cover_quality: CoverQuality::Medium,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WeatherConfig {
    pub auto_location: bool,
    /// Tên nơi xem thời tiết, để hiện. Trống là chưa chọn.
    pub place: String,
    pub latitude: f64,
    pub longitude: f64,
}

impl WeatherConfig {
    pub fn enabled(&self) -> bool { self.auto_location || !self.place.trim().is_empty() }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeekStart {
    #[default]
    Monday,
    Sunday,
    Saturday,
}

impl WeekStart {
    /// Số ngày kể từ đầu tuần cho một thứ chuẩn (`0 = Thứ 2 .. 6 = Chủ nhật`).
    pub const fn offset(self, weekday_mon0: u8) -> u8 {
        let w = weekday_mon0 % 7;
        match self {
            Self::Monday => w,
            Self::Sunday => (w + 1) % 7,
            Self::Saturday => (w + 2) % 7,
        }
    }

    pub fn names(self) -> [&'static str; 7] {
        if crate::lang::english() {
            let mut days = [0, 1, 2, 3, 4, 5, 6].map(crate::fmt::weekday);
            days.rotate_right(match self { Self::Monday => 0, Self::Sunday => 1, Self::Saturday => 2 });
            return days;
        }
        match self {
            Self::Monday => ["T2", "T3", "T4", "T5", "T6", "T7", "CN"],
            Self::Sunday => ["CN", "T2", "T3", "T4", "T5", "T6", "T7"],
            Self::Saturday => ["T7", "CN", "T2", "T3", "T4", "T5", "T6"],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ClockConfig {
    pub twelve_hour: bool,
    pub seconds: bool,
    pub weekday: bool,
    pub two_lines: bool,
    pub date: DateStyle,
    pub pattern: String,
}

impl Default for ClockConfig {
    fn default() -> Self {
        Self { twelve_hour: false, seconds: false, weekday: true, two_lines: false, date: DateStyle::Numeric, pattern: String::new() }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DateStyle { #[default] Numeric, Text, Year }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CalendarMode { #[default] Gregorian, Jalali, Hijri, /** Gregorian and Jalali. */ Both, HijriBoth }

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(from = "CalendarConfigInput")]
pub struct CalendarConfig {
    /// Calendar system shared by the card, home tile and bar date.
    pub mode: CalendarMode,
    pub secondary_on_bar: bool,
    pub early_reminder: u8,
    pub final_reminder: u8,
    pub chime: bool,
    /// Hiện ngày âm lịch.
    pub lunar: bool,
    /// Legacy preference, read only when mode is absent from the configuration.
    pub jalali: bool,
    /// First weekday: "monday", "sunday" or "saturday".
    pub week_start: WeekStart,
    /// Tên các lịch đã nối. Địa chỉ của chúng là bí mật nên nằm trong Credential Manager.
    pub sources: Vec<String>,
}

impl CalendarConfig {
    pub fn bar_mode(&self) -> CalendarMode {
        if self.mode.both() && !self.secondary_on_bar { CalendarMode::Gregorian } else { self.mode }
    }
}

impl Default for CalendarConfig {
    fn default() -> Self {
        Self { mode: CalendarMode::Gregorian, secondary_on_bar: true, early_reminder:5, final_reminder:1, chime:true, lunar: true, jalali: false, week_start: WeekStart::Monday, sources: vec![] }
    }
}

// Accept the previous boolean preference without letting it override an explicit mode.
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct CalendarConfigInput {
    mode: Option<CalendarMode>,
    secondary_on_bar: bool,
    early_reminder: u8,
    final_reminder: u8,
    chime: bool,
    lunar: bool,
    jalali: bool,
    week_start: WeekStart,
    sources: Vec<String>,
}

impl Default for CalendarConfigInput {
    fn default() -> Self {
        let c = CalendarConfig::default();
        Self { mode: None, secondary_on_bar: c.secondary_on_bar, early_reminder: c.early_reminder, final_reminder: c.final_reminder,
            chime: c.chime, lunar: c.lunar, jalali: c.jalali, week_start: c.week_start, sources: c.sources }
    }
}

impl From<CalendarConfigInput> for CalendarConfig {
    fn from(c: CalendarConfigInput) -> Self {
        Self { mode: c.mode.unwrap_or(if c.jalali { CalendarMode::Jalali } else { CalendarMode::Gregorian }),
            secondary_on_bar: c.secondary_on_bar,
            early_reminder: c.early_reminder, final_reminder: c.final_reminder, chime: c.chime,
            lunar: c.lunar, jalali: c.jalali, week_start: c.week_start, sources: c.sources }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ClocksConfig {
    /// Tên thành phố trong [`crate::widget::zones::CITIES`].
    pub places: Vec<String>,
}

impl Default for ClocksConfig {
    fn default() -> Self {
        Self { places: ["San Francisco", "London", "Tokyo"].map(str::to_string).into() }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MoneyConfig {
    pub from: String,
    pub to: String,
}

impl Default for MoneyConfig {
    fn default() -> Self {
        Self { from: "USD".into(), to: "VND".into() }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NewsConfig {
    /// Địa chỉ RSS hoặc Atom.
    pub sources: Vec<String>,
}

impl Default for NewsConfig {
    fn default() -> Self {
        Self { sources: vec!["https://hnrss.org/frontpage".into()] }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MailConfig {
    /// Địa chỉ hòm thư, ví dụ `"ten@gmail.com"` hoặc `"ten@congty.vn imap.congty.vn"` hoặc
    /// `"ten@nas.local nas starttls user=ten"` (tuỳ chọn `starttls`, `plain`, cổng và `user=tên đăng nhập`).
    /// Mật khẩu nằm trong Credential Manager; chủ là `mail`, khoá gồm email, máy chủ, bảo mật và đăng nhập khi khác mặc định.
    pub accounts: Vec<String>,
    pub microsoft_client_id: Option<String>,
    pub google_client_id: Option<String>,
    pub google_client_secret: Option<String>,
}

impl MailConfig {
    // Chỉ là thông tin định danh ứng dụng Desktop. Chuỗi rỗng tắt cả mã có sẵn khi biên dịch.
    pub fn microsoft(&self) -> Option<&str> {
        self.microsoft_client_id.as_deref().or(option_env!("PILUNE_MICROSOFT_CLIENT_ID"))
            .map(str::trim).filter(|id| !id.is_empty())
    }

    pub fn google(&self) -> Option<(&str, &str)> {
        let id = self.google_client_id.as_deref().or(option_env!("PILUNE_GOOGLE_CLIENT_ID"))?.trim();
        let secret = self.google_client_secret.as_deref().or(option_env!("PILUNE_GOOGLE_CLIENT_SECRET"))?.trim();
        (!id.is_empty() && !secret.is_empty()).then_some((id, secret))
    }
}

/// Lệnh riêng trong tiện ích Nút nhanh.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct QuickConfig {
    /// Mỗi dòng dạng `Tên = lệnh`. `{project}` trong lệnh là thư mục của dự án đang mở.
    pub commands: Vec<String>,
}

impl QuickConfig {
    /// Tên và lệnh. Dòng thiếu một trong hai thì bỏ qua.
    pub fn commands(&self) -> impl Iterator<Item = (&str, &str)> {
        let part = |l| str::split_once(l, '=').map(|(a, b): (&str, &str)| (a.trim(), b.trim()));
        self.commands.iter().filter_map(move |l| part(l.as_str())).filter(|(a, b)| !a.is_empty() && !b.is_empty())
    }
}

/// Một phần chỉ có bật và tắt.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Switch {
    pub enabled: bool,
}

impl Default for Switch {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PortsConfig {
    /// Tên file exe hiện thêm trong Cổng dev.
    pub extra: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SitesConfig {
    pub server: Vec<SiteConfig>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteConfig {
    pub name: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CodeConfig {
    pub enabled: bool,
    /// Tên app tính thêm vào thời gian code.
    pub apps: Vec<String>,
}

impl Default for CodeConfig {
    fn default() -> Self {
        Self { enabled: true, apps: vec![] }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WallsConfig {
    /// Thư mục của nhóm "Của tôi". Trống là thư mục Ảnh của Windows.
    pub folder: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DownloadsConfig {
    /// Thư mục lưu file tải về. Trống là thư mục Tải về của Windows.
    pub folder: String,
    /// Bật thì liên kết http/https thường cũng giao cho hyperdownload khi đang chạy.
    pub use_hyperdownload: bool,
}

fn default_true() -> bool {
    true
}

fn default_notice_seconds() -> u8 {
    6
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaReveal {
    #[default]
    Always,
    Peek,
    Never,
}

fn media_reveal<'de, D: serde::Deserializer<'de>>(d: D) -> Result<MediaReveal, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Setting { Old(bool), Mode(MediaReveal) }
    Ok(match Setting::deserialize(d)? {
        Setting::Old(true) => MediaReveal::Always,
        Setting::Old(false) => MediaReveal::Peek,
        Setting::Mode(mode) => mode,
    })
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PillConfig {
    pub name: String,
    #[serde(default)]
    pub pages: Vec<PillPage>,
    /// Phân biệt người đã xoá trang lời với cấu hình cũ chưa có trang này.
    pub lyrics_page_removed: bool,
    pub shape: Shape,
    pub open_by: OpenBy,
    pub panel_menu: bool,
    /// Mép màn hình của pill.
    #[serde(default)]
    pub edge: PillEdge,
    #[serde(default)]
    pub alignment: PillAlignment,
    /// Pill nằm khác mép với thanh thì luôn hiện và có chỗ riêng. Tắt thì nó đè lên app rồi tự thu vào mép.
    #[serde(default)]
    pub reserve_space: bool,
    /// Pill tự ẩn thì thu vào mép sau chừng này giây.
    #[serde(default = "default_hide")]
    pub hide_after: u8,
    /// How playback can reveal an auto-hidden pill.
    #[serde(default, deserialize_with = "media_reveal")]
    pub stay_for_music: MediaReveal,
    /// Các ô trong bảng chính, theo thứ tự. Xem [`crate::app::App::tiles`].
    #[serde(default = "default_tiles")]
    pub tiles: Vec<String>,
    /// Hiện thẻ Hôm nay, là ô `calendar` trong bảng chính.
    #[serde(default = "default_true")]
    pub today: bool,
    /// Thời gian một tin nằm trên pill (giây), 3 tới 15.
    #[serde(default = "default_notice_seconds")]
    pub notice_seconds: u8,
    /// Báo trên pill khi trình duyệt đang tải file và lúc tải xong.
    #[serde(default = "default_true")]
    pub download_notices: bool,
    #[serde(default = "default_true")]
    pub steam_downloads: bool,
    #[serde(default = "default_true")]
    pub epic_downloads: bool,
    pub cs2: bool,
    pub league: bool,
    pub rustcord: bool,
    /// Tell on the pill when Caps Lock or Num Lock changes.
    #[serde(default = "default_true")]
    pub lock_keys: bool,
    /// Tắt banner của Windows để một tin chỉ hiện trên pill.
    #[serde(default = "default_true")]
    pub hide_banners: bool,
    /// Notifications wait behind an icon on the bar instead of expanding the pill. Calls still do.
    #[serde(default)]
    pub notice_icon: bool,
    /// With the icon, a new notification still shows on the pill for `notice_seconds` before it waits there.
    #[serde(default = "default_true")]
    pub notice_pop: bool,
    #[serde(default)]
    pub hold_fullscreen: bool,
    /// AppUserModelID hoặc tên app không được hiện thông báo trên pill.
    pub ignored_apps: Vec<String>,
}

pub const MAX_PAGES: usize = 6;

#[derive(Clone, Default, Debug, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PillPage {
    pub name: String,
    pub tiles: Vec<String>,
    /// Rỗng là lưới ô thông thường, "lyrics" hay "app:…" dành cho trang đặc biệt.
    pub id: String,
}

impl PillPage {
    pub fn app(&self) -> Option<&str> {
        self.id.strip_prefix("app:")
    }
}

fn default_hide() -> u8 {
    5
}

fn default_tiles() -> Vec<String> {
    [
        "music", "weather", "timer", "focus", "todos", "notifications", "clipboard", "shelf", "calendar",
    ]
    .map(String::from)
    .into()
}

impl Default for PillConfig {
    fn default() -> Self {
        Self {
            shape: Shape::default(),
            open_by: OpenBy::default(),
            panel_menu: false,
            edge: PillEdge::default(),
            alignment: PillAlignment::Center,
            reserve_space: false,
            hide_after: default_hide(),
            stay_for_music: MediaReveal::Always,
            tiles: default_tiles(),
            name: String::new(),
            pages: vec![PillPage { id: "lyrics".into(), ..Default::default() }],
            lyrics_page_removed: false,
            today: true,
            notice_seconds: default_notice_seconds(),
            download_notices: true,
            steam_downloads: true,
            epic_downloads: true,
            cs2: false,
            league: false,
            rustcord: false,
            lock_keys: true,
            hide_banners: true,
            notice_icon: false,
            notice_pop: true,
            hold_fullscreen: false,
            ignored_apps: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PillEdge {
    #[default]
    Bar,
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PillAlignment {
    Left,
    #[default]
    Center,
    Right,
}

impl Config {
    pub fn bar_height_reserved(&self) -> f32 {
        self.reserved_at(Edge::Top)
    }

    pub fn reserved_at(&self, edge: Edge) -> f32 {
        let h = f32::from(if edge.vertical() { self.bar.width } else { self.bar.height });
        if self.pill.shape == Shape::Notch { h } else { h + f32::from(self.bar.gap.min(24)) + 4. }
    }

    /// Work area reservations in logical pixels of a display with its bar at `edge`. An attached pill shares the bar's space.
    pub fn reserved(&self, edge: Edge) -> Vec<(Edge, f32)> {
        let pill = self.pill_at(edge);
        let mut bands = Vec::new();
        if !self.bar.auto_hide.enabled() { bands.push((edge, self.reserved_at(edge))); }
        if edge != pill && self.pill.reserve_space { bands.push((pill, self.bar_height_reserved())); }
        bands
    }

    /// Thanh nằm ở mép dưới màn hình.
    pub fn bar_below(&self) -> bool {
        self.bar.position == Edge::Bottom
    }

    /// Pill nằm ở mép kia của màn hình, không ở giữa thanh.
    pub fn pill_apart(&self) -> bool {
        self.bar.position != self.pill_edge()
    }

    /// Pill tự thu vào mép khi không có gì mới. Nằm giữa thanh thì nó đi theo thanh.
    pub fn pill_hides(&self) -> bool {
        if self.pill_apart() { !self.pill.reserve_space } else { self.bar.auto_hide.enabled() }
    }

    /// Pill nằm ở mép dưới màn hình.
    pub fn pill_below(&self) -> bool {
        self.pill_edge() == Edge::Bottom
    }

    pub fn pill_edge(&self) -> Edge {
        self.pill_at(self.bar.position)
    }

    pub fn pill_at(&self, bar: Edge) -> Edge {
        match self.pill.edge {
            PillEdge::Bar if bar.vertical() => Edge::Top,
            PillEdge::Bar => bar,
            PillEdge::Top => Edge::Top,
            PillEdge::Bottom => Edge::Bottom,
        }
    }
}

impl PillConfig {
    /// Thời gian một tin nằm trên pill theo mili giây (luôn kẹp trong 3 tới 15 giây).
    pub fn notice_ms(&self) -> crate::data::Ms {
        crate::data::Ms::from(self.notice_seconds.clamp(3, 15)) * 1_000
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    /// Viên bo tròn cách mép trên 10 px.
    #[default]
    Floating,
    /// Dính mép trên như MacBook.
    Notch,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenBy {
    /// Trỏ chuột vào pill là bảng tự bung.
    #[default]
    Hover,
    /// Chỉ mở khi bấm.
    Click,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct T3Config {
    pub enabled: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DiscordConfig {
    pub enabled: bool,
    pub client_id: String,
    /// Top-left corner in physical pixels on the virtual screen; absent while on the bar.
    pub floating: Option<[i32; 2]>,
}

impl DiscordConfig {
    pub fn valid_client_id(s: &str) -> bool {
        let n = s.len();
        (17..=20).contains(&n) && s.bytes().all(|b| b.is_ascii_digit())
    }
}

pub const GROUP_PREFIX: &str = "group:";

pub fn group_key(index: usize) -> String {
    format!("{GROUP_PREFIX}{index}")
}

pub fn parse_group_key(key: &str) -> Option<usize> {
    key.strip_prefix(GROUP_PREFIX)?.parse().ok()
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AppGroup {
    pub name: String,
    pub apps: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AppsConfig {
    /// `None` là chưa chạy lần nào: chép từ taskbar của Windows.
    pub pinned: Option<Vec<String>>,
    /// Thứ tự các app và nhóm (`group:<số>`) trên thanh, gồm cả app chưa ghim.
    pub order: Vec<String>,
    /// Các nhóm app trên thanh.
    pub groups: Vec<AppGroup>,
    pub folders: Vec<String>,
    /// App ẩn khỏi thanh (vẫn có trong Start và Alt+Tab).
    pub hidden: Vec<String>,
    /// Icon riêng theo `id = "tên file"` trong `%LOCALAPPDATA%\Pilune\icon\`.
    pub icons: BTreeMap<String, String>,
}

impl AppsConfig {
    /// Mọi mã app cần nạp tên và icon sẵn: app ghim và app trong các nhóm.
    pub fn meta_ids(&self) -> Vec<String> {
        let mut out = Vec::new();
        for id in self.pinned.iter().flatten().chain(self.groups.iter().flat_map(|g| &g.apps)) {
            if !id.is_empty() && !out.iter().any(|x| x == id) {
                out.push(id.clone());
            }
        }
        out
    }

    pub fn sanitize_groups(&mut self) {
        enum Outcome {
            Drop,
            Single(String),
            Keep(usize),
        }
        let mut seen_apps = std::collections::HashSet::new();
        let mut outcomes = Vec::with_capacity(self.groups.len());
        let mut new_groups = Vec::with_capacity(self.groups.len());
        let mut app_to_new_group = std::collections::HashMap::new();

        for mut g in std::mem::take(&mut self.groups) {
            let mut cleaned = Vec::with_capacity(g.apps.len());
            for id in g.apps {
                if !id.is_empty() && seen_apps.insert(id.clone()) {
                    cleaned.push(id);
                }
            }
            g.name = g.name.trim().to_string();
            match cleaned.len() {
                0 => outcomes.push(Outcome::Drop),
                1 => outcomes.push(Outcome::Single(cleaned.pop().unwrap())),
                _ => {
                    let new_idx = new_groups.len();
                    for id in &cleaned {
                        app_to_new_group.insert(id.clone(), new_idx);
                    }
                    new_groups.push(AppGroup { name: g.name, apps: cleaned });
                    outcomes.push(Outcome::Keep(new_idx));
                }
            }
        }
        self.groups = new_groups;

        let mut explicit_groups = std::collections::HashSet::new();
        for tok in &self.order {
            if let Some(old_idx) = parse_group_key(tok)
                && let Some(Outcome::Keep(new_idx)) = outcomes.get(old_idx)
            {
                explicit_groups.insert(*new_idx);
            }
        }

        let mut new_order = Vec::with_capacity(self.order.len());
        let mut placed = std::collections::HashSet::new();
        for tok in std::mem::take(&mut self.order) {
            if tok.starts_with("folder:") && crate::folders::index(&tok).is_none_or(|i| i >= self.folders.len()) {
                continue;
            }
            if let Some(rest) = tok.strip_prefix(GROUP_PREFIX) {
                if let Ok(old_idx) = rest.parse::<usize>() {
                    match outcomes.get(old_idx) {
                        Some(Outcome::Keep(new_idx)) => {
                            let key = group_key(*new_idx);
                            if placed.insert(key.clone()) {
                                new_order.push(key);
                            }
                        }
                        Some(Outcome::Single(app_id)) if placed.insert(app_id.clone()) => {
                            new_order.push(app_id.clone());
                        }
                        _ => {}
                    }
                }
                continue;
            }
            if let Some(&new_idx) = app_to_new_group.get(&tok) {
                if !explicit_groups.contains(&new_idx) {
                    let key = group_key(new_idx);
                    if placed.insert(key.clone()) {
                        new_order.push(key);
                    }
                }
                continue;
            }
            if !tok.is_empty() && placed.insert(tok.clone()) {
                new_order.push(tok);
            }
        }
        self.order = new_order;
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TerminalConfig {
    pub admin: bool,
    pub enabled: bool,
    pub shortcut: String,
    pub shell: String,
    pub height: f32,
    pub font: String,
    pub font_size: u16,
}

impl Default for TerminalConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            admin: false,
            shortcut: "win+`".into(),
            shell: String::new(),
            height: 0.45,
            font: "Cascadia Mono".into(),
            font_size: 13,
        }
    }
}

impl TerminalConfig {
    pub fn hotkey(&self) -> u16 {
        if !self.enabled { return 0; }
        match self.shortcut.to_ascii_uppercase().strip_prefix("WIN+").map(str::as_bytes) {
            Some(b"`") => 192,
            Some([key @ b'A'..=b'Z']) => u16::from(*key),
            _ => 0,
        }
    }
}

impl Config {
    pub fn pilune_terminal(&self) -> bool {
        self.terminal.enabled && self.start.terminal == "pilune"
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AltTabStyle {
    Icons,
    List,
    #[default]
    #[serde(other)]
    Previews,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StartConfig {
    pub grid: bool,
    pub terminal: String,
    /// `None` là chưa chạy lần nào: chép từ Start của Windows.
    pub pinned: Option<Vec<String>>,
    pub folders: Vec<AppGroup>,
    /// App ẩn khỏi danh sách "Tất cả" và tìm kiếm trong Start.
    pub hidden: Vec<String>,
    /// Trang chính của Start chỉ hiện app đã ghim, bỏ dự án và file gần đây.
    pub pinned_only: bool,
    /// Thư mục chứa các dự án. Trống thì tự tìm từ lịch sử của VS Code và T3 Code.
    pub project_folders: Vec<String>,
    /// Pilune nhận phím Win. Tắt thì Start của Windows mở như cũ.
    pub win_key: bool,
    pub from_button: bool,
    pub alt_tab: bool,
    /// The switcher stays open after Alt is released.
    pub alt_tab_stays: bool,
    pub alt_tab_this_screen: bool,
    /// Only the windows of the workspace in use.
    pub alt_tab_this_workspace: bool,
    pub alt_tab_delay: u64,
    pub alt_tab_style: AltTabStyle,
    pub alt_tab_size: i64,
    pub alt_tab_dim: i64,
    pub background: String,
    pub phone_link: bool,
    pub alt_tab_titles: bool,
    pub alt_tab_hints: bool,
    /// Địa chỉ tìm trên web, `{}` là từ khoá.
    pub web_search: String,
    pub search_engines: Vec<String>,
}

pub const ENGINES: [(&str, &str, &str); 6] = [
    ("g", "Google", "https://www.google.com/search?q={}"),
    ("b", "Bing", "https://www.bing.com/search?q={}"),
    ("ddg", "DuckDuckGo", "https://duckduckgo.com/?q={}"),
    ("cc", "Cốc Cốc", "https://coccoc.com/search?query={}"),
    ("q", "Qwant", "https://www.qwant.com/?q={}"),
    ("k", "Kagi", "https://kagi.com/search?q={}"),
];

pub fn engine(line: &str) -> Option<(&str, &str, &str)> {
    let (prefix, rest) = line.trim().split_once(' ')?;
    let (name, url) = rest.trim().rsplit_once(' ')?;
    let host = url.strip_prefix("https://")?.split_once('/')?.0;
    (!host.is_empty() && !host.contains(['@', '{', '}', '\\']) && !url.contains(char::is_whitespace)
        && url.contains("{}") && !name.trim().is_empty() && !prefix.is_empty()
        && prefix.chars().all(char::is_alphanumeric)).then_some((prefix, name, url))
}

impl StartConfig {
    pub fn web_target<'a>(&'a self, query: &'a str) -> (&'a str, &'a str) {
        if let Some((p, q)) = query.strip_prefix('!').and_then(|s| s.split_once(' '))
            && !q.trim().is_empty()
            && let Some((_, _, url)) = ENGINES.into_iter().chain(self.search_engines.iter().filter_map(|s| engine(s)))
                .find(|e| e.0.eq_ignore_ascii_case(p))
        {
            return (url, q.trim());
        }
        (&self.web_search, query)
    }
}

impl Default for StartConfig {
    fn default() -> Self {
        Self {
            terminal: "windows".into(),
            pinned: None,
            folders: vec![],
            hidden: vec![],
            pinned_only: false,
            grid: false,
            project_folders: vec![],
            win_key: true,
            from_button: false,
            alt_tab: true,
            alt_tab_stays: false,
            alt_tab_this_screen: false,
            alt_tab_this_workspace: false,
            alt_tab_delay: 0,
            alt_tab_style: AltTabStyle::Previews,
            alt_tab_size: 100,
            alt_tab_dim: 0,
            background: String::new(),
            phone_link: false,
            alt_tab_titles: true,
            alt_tab_hints: false,
            search_engines: vec![],
            web_search: "https://www.google.com/search?q={}".into(),
        }
    }
}

/// Phím tắt bổ sung của Pilune.
/// Một công tắc cho mọi việc cần quyền quản trị. Tắt thì Windows hỏi quyền từng lần.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RightsConfig {
    pub admin: bool,
}

impl RightsConfig {
    /// Chỉ lưu khi Windows đã cho phép cài hoặc gỡ trợ thủ.
    pub fn change(&mut self, enable: bool, approved: bool) -> Option<Edit> {
        if !approved { return None; }
        self.admin = enable;
        Some(Edit::Put("permissions".into(), "admin".into(), Value::Bool(enable)))
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct KeysConfig {
    /// Bỏ qua Win riêng lẻ khi ứng dụng đang dùng chiếm toàn màn hình.
    pub block_win_in_games: bool,
    /// `Win+A` mở hoặc đóng Control Center.
    pub win_a: bool,
    /// `Win+B` mở bảng biểu tượng khay và đi bằng phím mũi tên.
    pub win_b: bool,
    /// `Win+V` mở kho tạm thay cho bảng clipboard của Windows.
    pub win_v: bool,
    /// `Win+N` mở thông báo của Pilune.
    pub win_n: bool,
    /// `Win+S` và `Win+Q` mở Start để tìm.
    pub win_s: bool,
    /// Alt+Space opens search too.
    pub alt_space: bool,
    /// `Win+X` mở menu nhanh của nút Windows.
    pub win_x: bool,
    /// `Ctrl+Shift+Esc` mở Trình quản lý tác vụ của Pilune thay cho của Windows.
    pub ctrl_shift_esc: bool,
    /// Pilune nhận phím âm lượng và hiện mức trên pill thay cho ô của Windows.
    pub volume: bool,
}

impl Default for KeysConfig {
    fn default() -> Self {
        Self {
            block_win_in_games: false,
            win_a: true,
            win_b: true,
            win_v: true,
            win_n: true,
            win_s: true,
            alt_space: false,
            win_x: true,
            ctrl_shift_esc: true,
            volume: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapTool {
    #[default]
    Pilune,
    Windows,
}

/// Chụp màn hình tích hợp trong Pilune.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SnapConfig {
    pub auto_name: bool,
    /// `"pilune"` dùng chụp của Pilune, `"windows"` mở công cụ của Windows như trước.
    pub tool: SnapTool,
    /// Bật thì phím Print Screen mở chụp của Pilune qua hook đang có.
    pub print_screen: bool,
    /// Keeps the bar, widgets and windows of Pilune in the picture.
    pub include_settings: bool,
    pub hide_pilune: bool,
    /// The key of the Windows tool by default. Empty is off.
    pub shortcut: String,
    /// Empty is Pictures\\Pilune.
    pub folder: String,
}

impl Default for SnapConfig {
    fn default() -> Self {
        Self {
            auto_name: false,
            tool: SnapTool::Pilune,
            print_screen: true,
            include_settings: true,
            hide_pilune: false,
            shortcut: "Win+Shift+S".into(),
            folder: String::new(),
        }
    }
}

impl SnapConfig {
    /// Files from before 0.2.6 name the old defaults, which left both keys to Windows and Pilune out of the picture.
    /// Returns what to write.
    pub fn take_keys(&mut self, print_screen_free: bool) -> Vec<(&'static str, Value)> {
        let usual = Self::default();
        let mut out = vec![];
        if self.shortcut.is_empty() {
            self.shortcut = usual.shortcut;
            out.push(("shortcut", Value::Text(self.shortcut.clone())));
        }
        if !self.print_screen && print_screen_free {
            self.print_screen = true;
            out.push(("print_screen", Value::Bool(true)));
        }
        if !self.include_settings {
            self.include_settings = true;
            out.push(("include_settings", Value::Bool(true)));
        }
        out
    }
}

/// Screen recording.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RecordConfig {
    /// 30 or 60 pictures a second.
    pub fps: u32,
    /// What the PC plays.
    pub sound: bool,
    pub microphone: bool,
    /// Show the pointer in the video.
    pub pointer: bool,
    /// Three seconds to get ready.
    pub countdown: bool,
    /// Starts and ends a recording. Empty is off.
    pub shortcut: String,
    /// Empty is Videos\\Pilune.
    pub folder: String,
}

impl RecordConfig {
    pub fn extras(&self) -> crate::record::Extras {
        crate::record::Extras { sound: self.sound, microphone: self.microphone, pointer: self.pointer }
    }
}

impl Default for RecordConfig {
    fn default() -> Self {
        Self { fps: 30, sound: true, microphone: false, pointer: true, countdown: true, shortcut: "Win+Shift+R".into(), folder: String::new() }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TrayConfig {
    pub hidden: Vec<String>,
    /// Khoá của icon luôn hiện trên thanh, theo thứ tự. `None` là chưa chạy lần nào.
    pub pinned: Option<Vec<String>>,
    /// Thứ tự các icon ẩn.
    pub order: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CleanConfig {
    /// Số thứ tự vùng, 1 tới 8, xem [`BarZone::ALL`].
    pub zones: Vec<u8>,
    /// Tên file exe không bị dọn.
    pub excluded: Vec<String>,
    pub auto: bool,
    /// Khoá cũ, nay là `[permissions] admin`. Giữ lại để đọc được file cấu hình đang có.
    pub skip_admin_prompt: bool,
    /// Đặt chế độ tiết kiệm cho Start, Tìm kiếm và Widgets của Windows khi Pilune đang ẩn taskbar.
    pub quiet_windows: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TaskMgrConfig {
    /// Ghi lịch sử CPU, RAM, ổ đĩa, GPU mỗi phút vào `%LOCALAPPDATA%\Pilune`. Tắt là dừng ghi hẳn.
    pub history: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UpdateConfig {
    /// Mỗi ngày hỏi GitHub một lần, có bản mới thì tải ở nền và cài khi mở Pilune lần sau.
    pub auto: bool,
}

impl Default for UpdateConfig {
    fn default() -> Self {
        Self { auto: true }
    }
}

impl Default for TaskMgrConfig {
    fn default() -> Self {
        Self { history: true }
    }
}

impl Default for CleanConfig {
    fn default() -> Self {
        Self {
            zones: vec![1, 2, 3, 6, 7, 8],
            excluded: vec![],
            auto: false,
            skip_admin_prompt: false,
            quiet_windows: false,
        }
    }
}

impl CleanConfig {
    pub fn zones(&self) -> Vec<Zone> {
        Zone::ALL.into_iter().filter(|z| self.zones.contains(&(*z as u8))).collect()
    }
}

/// Một thay đổi Pilune tự ghi vào file cấu hình. Phần còn lại của file, kể cả ghi chú, phải giữ nguyên.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    Modes(Vec<crate::modes::Mode>),
    Glaze(crate::glaze::Import),
    Change(page::Change, bool),
    Page(crate::settings::Tab, page::PageReset, bool),
    PillPages { first: Vec<String>, pages: Vec<PillPage>, removed: Option<usize> },
    PinnedApps(Vec<String>),
    AppOrder(Vec<String>),
    BarFolders { folders: Vec<String>, order: Vec<String> },
    AppGroups { groups: Vec<AppGroup>, order: Vec<String> },
    HiddenApps(Vec<String>),
    AppIcon(String, Option<String>),
    StartPins(Vec<String>),
    StartFolders { pins: Vec<String>, folders: Vec<AppGroup> },
    StartHidden(Vec<String>),
    Tray { pinned: Vec<String>, order: Vec<String> },
    CleanZones(Vec<u8>),
    AutoClean(bool),
    Sites(Vec<SiteConfig>),
    /// Một khoá bất kỳ, từ cửa sổ Cài đặt: tên mục, tên khoá, giá trị. Mục con viết `plugin.name`.
    Put(String, String, Value),
    /// Where the Discord item floats; `None` puts it back on the bar.
    DiscordPlace(Option<[i32; 2]>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Text(String),
    Int(i64),
    Number(f64),
    List(Vec<String>),
}

impl Value {
    fn toml(&self) -> toml_edit::Value {
        match self {
            Value::Bool(v) => (*v).into(),
            Value::Text(v) => v.as_str().into(),
            Value::Int(v) => (*v).into(),
            Value::Number(v) => (*v).into(),
            Value::List(v) => str_array(v),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    #[default]
    ClaudeCode,
    Codex,
    Antigravity,
    Cursor,
    CommandCode,
    ApiKey,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Api {
    #[default]
    Openai,
    Anthropic,
}
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ChatConfig {
    pub enabled: bool,
    pub shortcut: String,
    pub provider: Provider,
    pub api: Api,
    pub address: String,
    pub model: String,
    pub claude_model: String,
    pub codex_model: String,
    pub cursor_model: String,
    pub command_code_model: String,
    pub mcp_profile: String,
    pub read_files: bool,
    pub use_web: bool,
    pub codex_web: bool,
    pub edit_files: bool,
    pub run_commands: bool,
    pub folder: String,
}
impl ChatConfig {
    /// Claude Code may change something outside the chat.
    pub fn can_act(&self) -> bool {
        self.provider == Provider::ClaudeCode && (self.edit_files || self.run_commands || !self.mcp_profile.is_empty())
    }

    pub fn cli_model(&self) -> &str {
        match self.provider {
            Provider::ClaudeCode => &self.claude_model,
            Provider::Codex => &self.codex_model,
            Provider::Cursor => &self.cursor_model,
            Provider::CommandCode => &self.command_code_model,
            Provider::Antigravity | Provider::ApiKey => "",
        }
    }
}
impl Default for ChatConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            shortcut: "Alt+C".into(),
            provider: Provider::default(),
            api: Api::default(),
            address: String::new(),
            model: String::new(),
            claude_model: String::new(),
            codex_model: String::new(),
            mcp_profile: String::new(),
            read_files: false,
            use_web: false,
            codex_web: false,
            edit_files: false,
            run_commands: false,
            folder: String::new(),
            cursor_model: String::new(),
            command_code_model: String::new(),
        }
    }
}

pub const DEFAULT: &str = "\
# Pilune's settings (%APPDATA%\\Pilune\\config.toml).
# Save the file to apply it at once. After a mistake, Pilune keeps the old settings and tells you the line.
# Everything here is also in the Settings window: right-click the pill and choose Settings.

[bar]
# Top, bottom, left or right.
position = \"top\"
# Optional display overrides by screen id or number, for example [\"2:right\"].
screen_edges = []
screen_corners = []
# Side bar width, in px at 100%.
width = 52
# Optional alignment in the available space: start, center, end, or a percentage from 0 to 100.
# app_alignment = \"center\"
# Show the bar on the other screens too.
other_screens = true
# With several displays, show the bar only on the one with the window in use. Its space stays kept on the others.
follow_display = false
# Click the end of the bar to show the desktop, and again to bring the windows back.
desktop_corner = true
# Keep widgets in place, so a stray drag cannot move them.
locked = false
# Gap around the floating bar in px, and shadow strength in percent.
gap = 10
shadow = 18
# Click-through corner masks beside a floating bar.
round_window_corners = false
# A solid bar instead of glass on a display that a maximized window fills.
solid_maximized = false
# Space from the outer clusters of the floating bar to the left and right screen edges, 0 to 64 px.
side_gap = 14
# Corner radius of everything that floats on the bar, in px. Half the bar height or more is fully round.
radius = 25
# Hashed screen ids. Numbers counted from 1 work too.
hidden_screens = []
# Hide single clusters, for example [\"2:machine\"].
hidden_clusters = []
# Show an app only on the screen its window is on.
apps_per_screen = false
# Screens that show notifications: \"all\", \"main\" or \"active\".
notices_on = \"all\"
# When an app is full screen: \"hidden\", or \"edge_touch\" (touch the edge for 300 ms to slide it out).
fullscreen = \"hidden\"
# Auto-hide: \"never\", \"always\", \"maximized\" or \"touching\". false and true mean never and always.
auto_hide = false
# How long to wait at the edge before showing, in milliseconds.
reveal_delay = 200
# Slide time in percent of the default. 0 is instant.
slide = 100
# Scroll on the bar for volume, with Ctrl for brightness, with Shift in steps of 1%.
wheel = true
# One brightness slider in the control center for all displays.
one_brightness = false
# Show the percentage next to the large sliders.
slider_numbers = false
# Turn the direction around: scrolling up makes it quieter or darker.
wheel_reverse = false
touchpad_reverse = false
# Wi-Fi, sound, battery and the clock open their own page instead of the control center.
direct_status = false
# Double-click and middle-click on an empty part of the bar.
double_click = \"none\"
middle_click = \"none\"
# Height of the floating bar, in px at 100%. The notch is 2 px lower.
height = 34
# App icon size. It shrinks when the bar is too low.
icon_size = 22
# Gap between app icons (6 to 18 px). Buttons stay at least 28 px wide.
icon_spacing = 9
# Bar background, from transparent (0) to the original material (100).
background_opacity = 100
# Icons hidden from the status cluster.
hidden_status = []
# Order of the status icons: bell, input, wifi, sound, battery and clock. Empty is this order.
status_order = []
# Clusters in the four places of the bar, each from left to right: at the left screen edge, left and right of the pill,
# and at the right edge before the status cluster. The status cluster sits in the right corner by default.
left_edge = []
left = [\"apps\"]
right = []
right_edge = []

[appearance]
# \"auto\" (same as Windows), \"vi\" or \"en\".
language = \"auto\"
# \"wallpaper\", \"pure_black\", a built-in theme, \"store:<id>\" or \"custom:<id>\".
theme = \"wallpaper\"
brightness = \"dark\" # dark, light, system
# Turn the dark mode of Windows on by itself: \"off\", \"sun\" (from sunset to sunrise at the weather city)
# or \"hours\" (from dark_from to dark_to, 0 to 23).
auto_dark = \"off\"
dark_from = 19
dark_to = 7
# \"wallpaper\", \"wallpaper_vivid\", \"frosted_glass\", \"liquid_glass\" or \"solid\".
material = \"wallpaper\"
# Top and bottom background colors (#RRGGBB). Empty follows the theme.
background_top = \"\"
background_bottom = \"\"
# \"square\", \"medium\" or \"round\".
corners = \"medium\"
# A 1 px line around floating panels.
thin_border = false
# Glass, 0 to 100: blur, tint and color strength.
glass_blur = 60
glass_tint = 65
glass_saturation = 50
# \"small\" (0.9), \"medium\" (1), \"large\" (1.12) or \"extra_large\" (1.25).
size = \"medium\"
# \"light\", \"regular\" or \"bold\".
font_weight = \"regular\"
# \"bouncy\" (springs) or \"smooth\" (never overshoots).
motion = \"bouncy\"
# \"slow\", \"normal\" or \"fast\".
motion_speed = \"normal\"

[machine]
# Numbers on the Computer cluster: \"cpu\", \"gpu\", \"ram\", \"disk\" (busy % of the busiest fixed disk).
# Its card always shows cpu, gpu and ram.
show = [\"cpu\"]
# true shows a number only while it is high: after ten seconds above its limit (50 to 95 %),
# until thirty seconds well below it.
only_high = false
cpu_high = 80
gpu_high = 80
ram_high = 85
disk_high = 90

[quota]
# AIs on the Quota cluster: \"claude\", \"codex\", \"antigravity\", \"cursor\", \"commandcode\", \"opencode\". Empty shows the first two.
show = []
# Show Cursor or Command Code usage. Pilune then reads the sign-in file that app keeps on this PC
# and sends it only to that app's own server.
cursor = false
command_code = false
# Ask the running Antigravity app on this PC when its command-line tool has no numbers.
antigravity_app = true

[color]
# Tint the bar with the icon of the app in front, screen by screen.
follow_app = false
# Accent color, for example \"#8ab4ff\". Empty follows the wallpaper.
accent = \"\"

[dock]
# Middle-click closes the last used window instead of opening a new one.
middle_click_closes = false
# Click an app with several windows to minimize or restore them all instead of listing them.
click_minimizes = false
# Show the name next to the icon of a running app when there is room.
labels = false
# One slot on the bar for every window.
split_windows = false
# Show profile pictures for browsers with multiple profiles.
browser_profiles = true
# Icons grow under the pointer: \"large\", \"medium\", \"single\" (only that icon) or \"off\".
magnify = \"large\"
# Rest the pointer on an app to see its windows.
previews = true
# Rest the pointer on a preview to see the whole window in its place.
peek = true
# Enable experimental workspaces. This may hide windows.
workspaces = false
# Who manages them: \"auto\" (suspend while GlazeWM runs), \"pilune\" or \"glazewm\".
workspace_source = \"auto\"
# Hold this with 1-9 to switch Pilune's own workspaces, with D to go back, and add Shift to take the window along:
# \"alt\", \"ctrl_alt\" or \"off\".
workspace_keys = \"off\"
# Only the primary display has workspaces. Windows on the others are left alone.
workspace_primary_only = false
# List workspaces on the bars of the other displays too. When off, those bars show the app icons.
workspace_other_screens = true
# Picking the workspace in use goes back to the one before.
workspace_toggle = false
stage = false
stage_right = false
stage_desktop = true
# Names on the bar, like \"1: Web\", and workspaces that stay on the bar when they are empty, like \"1\".
workspace_names = []
workspace_keep = []
# The display on which an empty workspace opens, like \"3: 2\". 1 is the primary one. The others open where you are.
workspace_displays = []

[tiling]
# The windows of a workspace share the screen instead of covering each other. Only for Pilune's own workspaces.
enabled = false
# Pixels between windows, at the edges, and at the top edge.
gap = 5
edge = 5
edge_top = 5
# A single window goes up to the edges.
smart_edges = false
# New windows: \"tile\" or \"float\".
new_windows = \"tile\"
# A window that starts to float goes to the middle of the screen.
center_floating = true
# The key for full screen: \"maximize\" or \"cover\" (over the bar too).
full_screen = \"maximize\"
# Color of the frame around the window in use (overlay), like \"#8ab4ff\". Empty leaves it to Windows.
border = \"\"
# Pixels, for the window in use. 1 is the thin frame of Windows.
border_width = 3
# The mouse pointer goes along when a key goes to another display or window: \"off\", \"display\" or \"window\".
cursor_jump = \"off\"
# The window under the mouse gets the keyboard.
focus_follows_mouse = false
# Rules for new windows: the program, and if you like part of the title after a colon, like \"chrome: DevTools\".
# These float, these are left alone in every workspace.
float_apps = []
ignore_apps = []
# These open in one workspace, like \"telegram: 3\". They work without tiling too.
workspace_apps = []
# Your own keys: the key, a colon, and what to do as GlazeWM writes it, like \"alt+g: toggle-floating\" or
# \"alt+e: shell-exec notepad\". A semicolon goes between several commands. \"alt+f: none\" leaves a key to the app.
keys = []

[music]
# Lyrics on the pill. Better Lyrics receives title, artist, album and duration. LRCLIB receives title, artist and duration on fallback.
lyrics = true
# Show original, romanized or both when romanization is available.
lyrics_script = \"both\"
# Show browser videos on the pill too. The music tile always has them.
videos_on_pill = true
# Hide likely silent browser previews until the window title matches or audio starts.
ignore_browser_previews = false
# Moving album covers from Apple Music in the Music tile.
motion_cover = true
# Album cover as background: \"off\", \"around_tile\" or \"whole_panel\".
album_background = \"whole_panel\"
# Moving cover size: \"saver\" (360), \"medium\" (486) or \"sharp\" (768).
cover_quality = \"medium\"

[clock]
# 12-hour clock.
twelve_hour = false
# Show seconds while the bar is visible.
seconds = false
# Weekday before the date.
weekday = true
# Time above, date below.
two_lines = false
# \"numeric\", \"text\" or \"year\".
date = \"numeric\"
# Your own date: %a weekday, %d day, %m month, %Y year.
pattern = \"\"

[calendar]
# \"gregorian\" (default), \"jalali\" or \"hijri\". With Gregorian dates kept: \"both\" (Jalali) or \"hijri_both\". Applies to the calendar, tile and date pill.
mode = \"gregorian\"
# In dual calendar modes, also show the second date on the bar and date pill.
secondary_on_bar = true
# Vietnamese lunar dates in the Gregorian Calendar card.
lunar = true
# \"monday\", \"sunday\" or \"saturday\".
week_start = \"monday\"

[pill]
# \"floating\", or \"notch\" (joined to the screen edge like a MacBook).
shape = \"floating\"
# How the main panel opens: \"hover\" or \"click\".
open_by = \"hover\"
# Show menu buttons at the bottom of the hover panel.
panel_menu = false
# Screen edge of the pill: \"bar\" (same edge as the bar), \"top\" or \"bottom\".
edge = \"bar\"
# Horizontal pill alignment: \"left\", \"center\" or \"right\".
alignment = \"center\"
# When the pill is on another edge than the bar: false lays it over apps and tucks it away until you touch the edge,
# true keeps it visible with its own space, so maximized windows never cover it.
reserve_space = false
# Tuck it away after this many seconds, 2 to 60.
hide_after = 5
# Show on playback: true (always), false (peek on track changes), or \"never\".
stay_for_music = true
# Tiles in the main panel, in order. Besides widgets and plugins: music, agent, notifications, layouts.
# A tile with nothing to show hides itself.
tiles = [\"music\", \"weather\", \"timer\", \"focus\", \"todos\", \"notifications\", \"clipboard\", \"shelf\", \"calendar\"]
# Show the Today card, the \"calendar\" tile in the main panel.
today = true
# Seconds a notification stays on the pill, 3 to 15.
notice_seconds = 6
# Tell on the pill when a browser downloads a file and when it is done.
download_notices = true
steam_downloads = true
epic_downloads = true
cs2 = false
league = false
rustcord = false
# Tell on the pill when Caps Lock or Num Lock changes.
lock_keys = true
# Turn off Windows' own banners, so a notification shows only on the pill. Sounds and the list still work.
hide_banners = true
# Collect notifications behind an icon on the bar. Incoming calls stay on the pill until you act.
notice_icon = false
# With that icon, show a new notification on the pill for notice_seconds first. Never while an app is full screen.
notice_pop = true
# Hold ordinary notifications while any display is fullscreen and summarize unread ones after leaving.
hold_fullscreen = false
# AppUserModelIDs or names of apps that never notify on the pill.
ignored_apps = []

# Page 2 shows the lyrics. Set lyrics_page_removed = true to remove it.
# Up to 5 pages after the main one. A tile sits on one page only.
# [[pill.pages]]
# id = \"lyrics\"
#
# [[pill.pages]]
# name = \"Computer\"
# tiles = [\"machine\", \"network\", \"disks\"]

[t3code]
# Read AI quotas and agent status from T3 Code.
enabled = false

[discord]
# Discord voice on the bar (needs your own app Client ID in Settings).
enabled = false
client_id = \"\"
# Where it floats, in physical pixels. It rests at the nearer side edge at this height, e.g. floating = [100, 200]

[apps]
# Apps pinned to the bar (AppUserModelID, or the lowercase path of the exe).
# Leave this out on the first run to copy them from the Windows taskbar.
# pinned = []
# Order of apps, groups (group:0, ...) and folders (folder:0, ...) on the bar.
# folders = []
order = []
# App groups on the bar, for example: groups = [{ name = \"Work\", apps = [\"code\", \"terminal\"] }]
groups = []
# Apps hidden from the bar (still in Start and Alt+Tab).
hidden = []

[apps.icons]
# Your own icon for an app (a file name in %LOCALAPPDATA%\\Pilune\\icon\\).

[terminal]
admin = false
# The drop-down terminal and its shortcut (Win with the backquote or a letter).
enabled = true
shortcut = \"win+`\"
# Empty picks PowerShell 7 or Windows PowerShell. Also: cmd, git-bash, wsl.
shell = \"\"
# Part of the screen height, font and font size.
height = 0.45
font = \"Cascadia Mono\"
font_size = 13

[start]
# Open a terminal from Project and Start with \"windows\" or \"pilune\".
terminal = \"windows\"
# Apps pinned in Start. Leave this out on the first run to copy them from Windows Start.
# pinned = []
# Apps hidden from the list and search in Start.
hidden = []
# Show only pinned apps on the first page of Start, without projects and recent files.
pinned_only = false
# Folders that hold your projects. Empty finds them from the history of VS Code and T3 Code.
project_folders = []
# The Win key opens Pilune's Start. Off opens Windows Start.
win_key = true
from_button = false
# Pilune's Alt+Tab.
alt_tab = true
# Keep it open after Alt is released. Enter or a click chooses a window, Esc closes it.
alt_tab_stays = false
# List only windows on the screen the pointer is on when Alt+Tab starts.
alt_tab_this_screen = false
# Alt+Tab shows only the windows of the workspace in use.
alt_tab_this_workspace = false
# Delay before the Alt+Tab panel shows, in milliseconds.
alt_tab_delay = 0
# Window switcher layout: previews, icons or list.
alt_tab_style = \"previews\"
# Preferred size in percent (60 to 160). Shrinks to fit the screen.
alt_tab_size = 100
# Dim unselected windows by this percentage (0 to 60).
alt_tab_dim = 0
# Show titles under previews. Otherwise only the selected title appears.
alt_tab_titles = true
# Show keyboard shortcuts at the bottom.
alt_tab_hints = false
# Each line is a prefix, a name and an HTTPS address with {}.
search_engines = []
# Web search address. {} is what you typed.
web_search = \"https://www.google.com/search?q={}\"

[permissions]
# Shortcuts inside admin games, closing admin apps and deep RAM cleaning without asking again.
# Turn it on in Settings, so Windows can ask to install the helper.
admin = false

[keys]
# Block the Win key alone while the app in front is full screen.
block_win_in_games = false
# Win+A opens Control Center.
win_a = true
# Win+B opens the tray icons for the arrow keys.
win_b = true
# Win+V opens Pilune's clipboard instead of the one in Windows. Needs [clipboard].
win_v = true
# Win+N opens Pilune's notifications.
win_n = true
# Win+S and Win+Q open Start to search.
win_s = true
# Alt+Space opens it too, instead of the menu of the window.
alt_space = false
# Win+X opens the quick menu of the Windows button.
win_x = true
# Ctrl+Shift+Esc opens Pilune's Task Manager instead of the one in Windows.
ctrl_shift_esc = true
# Volume keys go through Pilune and show the level on the pill.
volume = true

[chat]
# Off by default. An empty shortcut turns it off. Provider: \"claude_code\", \"codex\", \"antigravity\", \"cursor\", \"command_code\" or \"api_key\".
enabled = false
shortcut = \"Alt+C\"
provider = \"claude_code\"
# With an API key: \"openai\" or \"anthropic\", the full HTTPS address and the model name.
api = \"openai\"
address = \"\"
model = \"\"
# Empty uses the tool default.
claude_model = \"\"
codex_model = \"\"
mcp_profile = \"\"
# Optional Claude Code tools. The folder is a starting point, not a sandbox.
read_files = false
use_web = false
codex_web = false
edit_files = false
run_commands = false
folder = \"\"
cursor_model = \"\"
command_code_model = \"\"

[screenshot]
# \"pilune\" or \"windows\".
tool = \"pilune\"
# Print Screen opens Pilune's screenshot tool.
print_screen = true
# Show Pilune itself in screenshots: the bar, widgets, panels and windows.
include_settings = true
hide_pilune = false
# Opens the screenshot tool. Empty leaves Win+Shift+S to Windows.
shortcut = \"Win+Shift+S\"
# Where screenshots go. Empty is Pictures\\Pilune.
folder = \"\"

[record]
# 30 or 60 pictures a second.
fps = 30
# What the PC plays, and your microphone.
sound = true
microphone = false
# Show the pointer in the video.
pointer = true
# Three seconds to get ready.
countdown = true
# Starts and ends a recording. Empty leaves Win+Shift+R to Windows.
shortcut = \"Win+Shift+R\"
# Where videos go. Empty is Videos\\Pilune.
folder = \"\"

[tray]
# Icons hidden from the tray panel too. Show them again in Apps.
hidden = []
# Tray icons always on the bar. Leave this out on the first run to copy them from Windows.
# pinned = []
# Order of the hidden icons in the tray panel.
order = []

[cleanup]
# Days a project must be idle, folders to skip, and choices that differ from the defaults.
project_days = 30
ignored = []
toggled = []

[ram]
# Memory areas to clean, 1 to 8. 4 and 5 are off because they can make the computer stutter.
zones = [1, 2, 3, 6, 7, 8]
# Exe names to skip in area 1.
excluded = []
# Clean by itself when RAM passes 90% (always skips 4 and 5).
auto = false
# Put Start, Search and Widgets of Windows in efficiency mode while Pilune hides the taskbar.
quiet_windows = false

[github]
# Needs the gh command, signed in.
enabled = true

[dev_ports]
# More exe names to list in Dev ports, besides node, python, java, postgres and other well-known tools.
extra = []

[sites]
# Servers to watch, asked once a minute. For example:
# server = [{ name = \"api\", url = \"https://api.example.com/health\" }]

[clipboard]
# Keeps the last 30 copies in RAM. Pinned ones (up to 50 texts) are saved encrypted on this computer.
enabled = true

[coding_time]
enabled = true
# More apps to count as coding.
apps = []

[screen_time]
# Counts how long you use each app. Only app names and seconds, kept on this computer for eight days.
enabled = true

[wallpaper]
# Folder of the My pictures group. Empty is the Pictures folder of Windows.
folder = \"\"

[downloads]
# Where downloads go. Empty is the Downloads folder of Windows.
folder = \"\"
# Hand normal links to hyperdownload too while it runs.
use_hyperdownload = false

[task_manager]
# Record CPU, RAM, disk and GPU every minute for up to 30 days. Only app names and numbers, on this computer.
history = true

[updates]
# Ask GitHub once a day. A new version downloads in the background and installs the next time Pilune starts.
auto = true
";

/// Đọc cấu hình từ chuỗi TOML. Mọi lỗi đều kèm số dòng để báo trên pill.
pub fn parse(text: &str) -> Result<Config, String> {
    let src = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut cfg = toml_edit::de::from_str::<Config>(src).map_err(|err| {
        let line = err
            .span()
            .map(|r| line_of(src, r.start))
            .or_else(|| find_unknown_field_line(src, err.message()))
            .unwrap_or(1);
        crate::tf!("dòng {line}: {}", "line {line}: {}", err.message())
    })?;
    crate::modes::validate(&cfg.modes)?;
    let mut keys = std::collections::HashSet::new();
    cfg.mail.accounts.retain(|entry| keys.insert(crate::widget::mail::entry_key(entry)));
    let t = &cfg.terminal;
    if !matches!(cfg.start.terminal.as_str(), "windows" | "pilune")
        || !matches!(t.shell.as_str(), "" | "cmd" | "git-bash" | "wsl")
        || !(0.15..=0.9).contains(&t.height) || !(8..=40).contains(&t.font_size)
        || t.font.trim().is_empty() || t.font.contains(char::is_control)
        || (t.enabled && t.hotkey() == 0)
    {
        return Err(crate::t!("Kiểm tra vỏ, phím Win, phông, cỡ chữ (8–40), chiều cao (0.15–0.9) và cách mở terminal.", "Check shell, Win key, font, size (8–40), height (0.15–0.9) and terminal command.").into());
    }
    // Ai chưa sửa bộ ô có sẵn của bản cũ thì nhận bộ gọn hiện nay.
    if cfg.bar.left == OLD_BAR.0 && cfg.bar.right == OLD_BAR.1
        && let Ok(doc) = src.parse::<toml_edit::DocumentMut>()
        && let Some(bar) = doc.get("bar").and_then(toml_edit::Item::as_table_like)
        && !bar.contains_key("left_edge") && !bar.contains_key("right_edge")
    {
        let new = BarConfig::default();
        (cfg.bar.left, cfg.bar.right) = (new.left, new.right);
    }
    // Mỗi cụm chỉ có một khoá khung. Bên phải được ưu tiên vì bên trái
    // mặc định đã có "apps" khi người dùng chỉ khai báo danh sách bên phải.
    let mut clusters = std::collections::HashSet::new();
    for zone in [BarZone::LeftEdge, BarZone::RightEdge, BarZone::Right, BarZone::Left] {
        cfg.bar.zone_mut(zone).retain(|id| clusters.insert(id.clone()));
    }
    if cfg.dock.workspaces && !cfg.bar.has("workspaces") {
        cfg.bar.left.insert(0, "workspaces".into());
    }
    if cfg.pill.tiles == OLD_TILES {
        cfg.pill.tiles = default_tiles();
    }
    cfg.start.alt_tab_size = cfg.start.alt_tab_size.clamp(60, 160);
    cfg.start.alt_tab_dim = cfg.start.alt_tab_dim.clamp(0, 60);
    cfg.bar.width = cfg.bar.width.clamp(40, 64);
    if !matches!(cfg.record.fps, 30 | 60) { cfg.record.fps = 30; }
    cfg.bar.height = cfg.bar.height.clamp(30, 50);
    cfg.bar.background_opacity = cfg.bar.background_opacity.min(100);
    cfg.appearance.dark_from = cfg.appearance.dark_from.min(23);
    cfg.appearance.dark_to = cfg.appearance.dark_to.min(23);
    cfg.bar.icon_spacing = cfg.bar.icon_spacing.clamp(MIN_ICON_SPACING, MAX_ICON_SPACING);
    cfg.bar.icon_size = cfg.bar.icon_size.clamp(16, 32);
    cfg.bar.reveal_delay = cfg.bar.reveal_delay.min(5000);
    cfg.bar.slide = cfg.bar.slide.min(300);
    cfg.pill.pages.truncate(MAX_PAGES - 1);
    let mut lyrics = false;
    let mut app_pages = std::collections::HashSet::new();
    cfg.pill.pages.retain(|p| {
        if let Some(app_id) = p.app() {
            return !app_id.is_empty() && app_pages.insert(app_id.to_string());
        }
        p.id.is_empty() || (p.id == "lyrics" && !std::mem::replace(&mut lyrics, true))
    });
    if lyrics {
        cfg.pill.lyrics_page_removed = false;
    } else if !cfg.pill.lyrics_page_removed && cfg.pill.pages.len() < MAX_PAGES - 1 {
        cfg.pill.pages.insert(0, PillPage { id: "lyrics".into(), ..Default::default() });
    }
    cfg.pill.notice_seconds = cfg.pill.notice_seconds.clamp(3, 15);
    cfg.appearance.glass_blur = cfg.appearance.glass_blur.min(100);
    cfg.appearance.glass_tint = cfg.appearance.glass_tint.min(100);
    cfg.appearance.glass_saturation = cfg.appearance.glass_saturation.min(100);
    // File cấu hình cũ chỉ có `kinh = true` thì tự hiểu thành chất liệu Kính mờ.
    if cfg.appearance.glass && cfg.appearance.material == Material::Wallpaper {
        cfg.appearance.material = Material::FrostedGlass;
    }
    cfg.apps.sanitize_groups();
    let pins = cfg.start.pinned.as_deref().unwrap_or_default();
    let mut seen = std::collections::HashSet::new();
    cfg.start.folders.retain_mut(|g| {
        g.apps.retain(|id| pins.contains(id) && seen.insert(id.clone()));
        g.apps.len() >= 2
    });
    Ok(cfg)
}

/// Sửa một mục trong chuỗi TOML mà giữ nguyên ghi chú, thứ tự và các khoá lạ.
pub fn edit(text: &str, e: &Edit) -> Result<String, String> {
    let (bom, src) = match text.strip_prefix('\u{feff}') {
        Some(rest) => ("\u{feff}", rest),
        None => ("", text),
    };
    let mut doc = src.parse::<toml_edit::DocumentMut>().map_err(|err| {
        let line = err.span().map(|r| line_of(src, r.start)).unwrap_or(1);
        crate::tf!("dòng {line}: {}", "line {line}: {}", err.message())
    })?;

    match e {
        Edit::Glaze(plan) => {
            for (section, key, value) in &plan.puts {
                set_value(table_mut(&mut doc, section)?, key, value.toml());
            }
        }
        Edit::Change(change, undo) => change.apply(&mut doc, *undo)?,
        Edit::Page(tab, backup, undo) => backup.apply(&mut doc, *tab, *undo)?,
        Edit::PillPages { first, pages, removed } => {
            let pill = table_mut(&mut doc, "pill")?;
            // Khi chỉ đổi tên hay thêm trang, giữ cả ghi chú giữa các phần tử của mảng cũ.
            let update_tiles = |t: &mut toml_edit::Table, ids: &[String]| {
                let same = t.get("tiles").and_then(toml_edit::Item::as_array).is_some_and(|arr| {
                    arr.iter().map(toml_edit::Value::as_str).eq(ids.iter().map(|s| Some(s.as_str())))
                });
                if !same {
                    set_value(t, "tiles", str_array(ids));
                }
            };
            update_tiles(pill, first);
            let mut tables = pill.remove("pages").and_then(|i| i.into_array_of_tables().ok()).unwrap_or_default();
            // Khớp chỉ số với trang mặc định vừa chèn khi đọc file cũ, giữ ghi chú theo đúng trang.
            let implicit = tables.len() < MAX_PAGES - 1
                && pill.get("lyrics_page_removed").and_then(toml_edit::Item::as_bool) != Some(true)
                && !tables.iter().any(|t| t.get("id").and_then(toml_edit::Item::as_str) == Some("lyrics"));
            if implicit {
                let mut first = toml_edit::Table::new();
                if let Some(pos) = tables.get(0).and_then(toml_edit::Table::position) {
                    first.set_position(pos);
                }
                tables = std::iter::once(first).chain(tables).collect();
            }
            if pages.iter().any(|p| p.id == "lyrics") {
                pill.remove("lyrics_page_removed");
            } else {
                set_value(pill, "lyrics_page_removed", true.into());
            }
            if let Some(i) = *removed && i < tables.len() {
                tables.remove(i);
            }
            for (i, page) in pages.iter().enumerate() {
                if i == tables.len() {
                    tables.push(toml_edit::Table::new());
                }
                let table = tables.get_mut(i).unwrap();
                set_value(table, "name", page.name.as_str().into());
                update_tiles(table, &page.tiles);
                if page.id.is_empty() {
                    table.remove("id");
                } else {
                    set_value(table, "id", page.id.as_str().into());
                }
            }
            while tables.len() > pages.len() {
                tables.remove(tables.len() - 1);
            }
            if !tables.is_empty() {
                pill.insert("pages", toml_edit::Item::ArrayOfTables(tables));
            }
        }
        Edit::PinnedApps(apps) => {
            let t = table_mut(&mut doc, "apps")?;
            set_value(t, "pinned", str_array(apps));
        }
        Edit::BarFolders { folders, order } => {
            let t = table_mut(&mut doc, "apps")?;
            set_value(t, "folders", str_array(folders));
            set_value(t, "order", str_array(order));
        }
        Edit::AppOrder(order) => {
            let t = table_mut(&mut doc, "apps")?;
            set_value(t, "order", str_array(order));
        }
        Edit::AppGroups { groups, order } | Edit::StartFolders { folders: groups, pins: order } => {
            let rows = groups.iter().map(|g| {
                let mut row = toml_edit::InlineTable::new();
                row.insert("name", g.name.as_str().into());
                row.insert("apps", str_array(&g.apps));
                row
            });
            let (section, groups_key, order_key) = if matches!(e, Edit::StartFolders { .. }) {
                ("start", "folders", "pinned")
            } else {
                ("apps", "groups", "order")
            };
            let t = table_mut(&mut doc, section)?;
            set_value(t, groups_key, toml_edit::Value::Array(toml_edit::Array::from_iter(rows)));
            set_value(t, order_key, str_array(order));
        }
        Edit::HiddenApps(hidden) => {
            let t = table_mut(&mut doc, "apps")?;
            set_value(t, "hidden", str_array(hidden));
        }
        Edit::AppIcon(id, file) => {
            let t = table_mut(&mut doc, "apps")?;
            match file {
                Some(file) => {
                    let item = t.entry("icons").or_insert_with(|| toml_edit::Item::Table(toml_edit::Table::new()));
                    let icons = as_table(item).ok_or_else(|| crate::t!("mục [apps.icons] không phải bảng", "[apps.icons] must be a table").to_string())?;
                    set_value(icons, id, file.as_str().into());
                }
                None => {
                    if let Some(icons) = t.get_mut("icons").and_then(as_table) {
                        icons.remove(id);
                    }
                }
            }
        }
        Edit::StartPins(apps) => {
            let t = table_mut(&mut doc, "start")?;
            set_value(t, "pinned", str_array(apps));
        }
        Edit::StartHidden(apps) => {
            let t = table_mut(&mut doc, "start")?;
            set_value(t, "hidden", str_array(apps));
        }
        Edit::Tray { pinned, order } => {
            let t = table_mut(&mut doc, "tray")?;
            set_value(t, "pinned", str_array(pinned));
            set_value(t, "order", str_array(order));
        }
        Edit::CleanZones(zones) => {
            let t = table_mut(&mut doc, "ram")?;
            set_value(t, "zones", u8_array(zones));
        }
        Edit::AutoClean(on) => {
            let t = table_mut(&mut doc, "ram")?;
            set_value(t, "auto", toml_edit::Value::from(*on));
        }
        Edit::Modes(list) => {
            doc.remove("modes");
            if !list.is_empty() {
                #[derive(serde::Serialize)]
                struct Modes<'a> { modes: &'a [crate::modes::Mode] }
                let mut modes = toml_edit::ser::to_document(&Modes { modes: list }).map_err(|e| e.to_string())?;
                doc["modes"] = modes.remove("modes").unwrap_or_default();
            }
        }
        Edit::Sites(list) => {
            let rows = list.iter().map(|s| {
                let mut row = toml_edit::InlineTable::new();
                row.insert("name", s.name.as_str().into());
                row.insert("url", s.url.as_str().into());
                row
            });
            let t = table_mut(&mut doc, "sites")?;
            set_value(t, "server", toml_edit::Value::Array(toml_edit::Array::from_iter(rows)));
        }
        Edit::Put(section, key, value) => {
            let value = value.toml();
            let (first, rest) = section.split_once('.').map_or((section.as_str(), None), |(a, b)| (a, Some(b)));
            let mut t = table_mut(&mut doc, first)?;
            if let Some(name) = rest {
                t.set_implicit(true);
                let item = t.entry(name).or_insert_with(|| toml_edit::Item::Table(toml_edit::Table::new()));
                t = as_table(item).ok_or_else(|| crate::tf!("mục [{section}] không phải bảng", "[{section}] must be a table"))?;
            }
            set_value(t, key, value);
        }
        Edit::DiscordPlace(at) => {
            let t = table_mut(&mut doc, "discord")?;
            match at {
                Some([x, y]) => set_value(t, "floating", toml_edit::Array::from_iter([i64::from(*x), i64::from(*y)]).into()),
                None => {
                    t.remove("floating");
                }
            }
        }
    }

    Ok(format!("{bom}{doc}"))
}

/// Kết quả xuất cấu hình sang máy khác (`.pilune`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExportReport {
    /// Nội dung TOML đã bỏ thông tin riêng của máy hiện tại.
    pub toml: String,
    /// Danh sách các mục đã bỏ khi xuất để báo rõ cho người dùng.
    pub stripped: Vec<String>,
}

impl ExportReport {
    /// Tóm tắt gọn những gì đã bỏ để hiện ngay trên trang Giới thiệu.
    pub fn summary(&self) -> String {
        if self.stripped.is_empty() {
            crate::t!("Đã xuất cấu hình. Khoá bí mật nằm trong Credential Manager nên không có trong file xuất.", "Settings exported. Secrets stay in Credential Manager.").into()
        } else {
            crate::tf!(
                "Đã xuất cấu hình. Đã bỏ: {}. Khoá bí mật trong Credential Manager không được xuất.", "Settings exported. Skipped: {}. Secrets stay in Credential Manager.",
                self.stripped.join(", ")
            )
        }
    }
}

/// Chuỗi là đường dẫn tuyệt đối gắn với máy này (ổ đĩa hoặc UNC), không phải AUMID hay `%LOCALAPPDATA%`.
fn is_machine_path(s: &str) -> bool {
    let b = s.as_bytes();
    s.starts_with("\\\\")
        || s.starts_with('/')
        || (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/'))
}

/// Lọc bỏ các phần tử là đường dẫn tuyệt đối của máy này trong một mảng TOML. Trả `true` nếu có bỏ bớt.
fn strip_paths_in_array(doc: &mut toml_edit::DocumentMut, section: &str, key: &str) -> bool {
    let Some(table) = doc.get_mut(section).and_then(as_table) else { return false };
    let Some(arr) = table.get_mut(key).and_then(|i| i.as_array_mut()) else { return false };
    let before = arr.len();
    arr.retain(|v| v.as_str().is_none_or(|s| !is_machine_path(s)));
    arr.len() != before
}

// File imports must never grant tools or select a local MCP profile.
fn strip_chat_access(doc: &mut toml_edit::DocumentMut) {
    if let Some(t) = doc.get_mut("chat").and_then(toml_edit::Item::as_table_like_mut) {
        for key in ["read_files", "use_web", "codex_web", "edit_files", "run_commands", "folder", "mcp_profile"] {
            t.remove(key);
        }
    }
}

pub fn imported_chat_defaults(text: String) -> Result<String, String> {
    let parsed = parse(&text)?;
    let c = parsed.chat;
    if !(c.read_files || c.use_web || c.codex_web || c.edit_files || c.run_commands)
        && c.folder.is_empty() && c.mcp_profile.is_empty() && parsed.modes.is_empty()
    {
        return Ok(text);
    }
    let mut doc = text.trim_start_matches('\u{feff}').parse::<toml_edit::DocumentMut>()
        .map_err(|_| crate::t!("Cấu hình không hợp lệ", "Settings are not valid").to_string())?;
    strip_chat_access(&mut doc);
    doc.remove("modes"); // Imported files cannot schedule app launches.
    Ok(doc.to_string())
}

/// Tạo bản TOML mang sang máy khác: bỏ địa chỉ thư, lịch đã nối, thư mục riêng, icon riêng và đường dẫn ổ đĩa.
pub fn export_portable(text: &str) -> Result<ExportReport, String> {
    // Kiểm tra bản gốc bằng đúng bộ đọc cấu hình trước khi xuất.
    parse(text)?;
    let (bom, src) = match text.strip_prefix('\u{feff}') {
        Some(rest) => ("\u{feff}", rest),
        None => ("", text),
    };
    let mut doc = src.parse::<toml_edit::DocumentMut>().map_err(|err| {
        let line = err.span().map(|r| line_of(src, r.start)).unwrap_or(1);
        crate::tf!("dòng {line}: {}", "line {line}: {}", err.message())
    })?;
    strip_chat_access(&mut doc);
    let mut stripped = Vec::new();
    if doc.remove("modes").is_some() { stripped.push(crate::t!("Chế độ", "Modes").into()); }

    if let Some(t) = doc.get_mut("mail").and_then(as_table) {
        for key in ["microsoft_client_id", "google_client_id", "google_client_secret"] {
            t.remove(key);
        }
    }
    if let Some(t) = doc.get_mut("mail").and_then(as_table)
        && t.get("accounts").and_then(|i| i.as_array()).is_some_and(|a| !a.is_empty())
    {
        set_value(t, "accounts", str_array(&[]));
        stripped.push(crate::t!("địa chỉ thư ([mail].accounts)", "email addresses ([mail].accounts)").into());
    }

    if let Some(t) = doc.get_mut("calendar").and_then(as_table)
        && t.get("sources").and_then(|i| i.as_array()).is_some_and(|a| !a.is_empty())
    {
        set_value(t, "sources", str_array(&[]));
        stripped.push(crate::t!("lịch đã nối ([calendar].sources)", "linked calendars ([calendar].sources)").into());
    }

    for (section, name) in [("wallpaper", crate::t!("hình nền", "wallpapers")), ("screenshot", crate::t!("ảnh chụp", "screenshots")), ("record", crate::t!("video quay màn hình", "screen recordings")), ("downloads", crate::t!("file tải xuống", "downloads"))] {
        if let Some(t) = doc.get_mut(section).and_then(as_table)
            && t.get("folder").and_then(|i| i.as_str()).is_some_and(|s| !s.trim().is_empty())
        {
            set_value(t, "folder", "".into());
            stripped.push(crate::tf!("thư mục {name} ([{section}].folder)", "{name} folder ([{section}].folder)"));
        }
    }

    if let Some(t) = doc.get_mut("start").and_then(as_table)
        && t.get("project_folders").and_then(|i| i.as_array()).is_some_and(|a| !a.is_empty())
    {
        set_value(t, "project_folders", str_array(&[]));
        stripped.push(crate::t!("thư mục dự án ([start].project_folders)", "project folder ([start].project_folders)").into());
    }

    if let Some(t) = doc.get_mut("apps").and_then(as_table)
        && let Some(icons) = t.get_mut("icons").and_then(as_table)
        && !icons.is_empty()
    {
        icons.clear();
        stripped.push(crate::t!("icon riêng của app ([apps.icons])", "custom app icons ([apps.icons])").into());
    }

    let mut dropped_app_paths = false;
    if let Some(t) = doc.get_mut("apps").and_then(as_table) {
        dropped_app_paths = t.remove("folders").is_some_and(|item| item.as_array().is_some_and(|a| !a.is_empty()));
        if let Some(order) = t.get_mut("order").and_then(|i| i.as_array_mut()) {
            order.retain(|v| v.as_str().is_none_or(|s| !s.starts_with("folder:")));
        }
    }
    for (sec, key) in [
        ("apps", "pinned"),
        ("apps", "order"),
        ("apps", "hidden"),
        ("start", "pinned"),
        ("start", "hidden"),
    ] {
        dropped_app_paths |= strip_paths_in_array(&mut doc, sec, key);
    }
    if let Some(t) = doc.get_mut("apps").and_then(as_table) {
        if let Some(arr) = t.get_mut("groups").and_then(|i| i.as_array_mut()) {
            for v in arr.iter_mut() {
                if let Some(tbl) = v.as_inline_table_mut()
                    && let Some(apps) = tbl.get_mut("apps").and_then(|i| i.as_array_mut())
                {
                    let before = apps.len();
                    apps.retain(|x| x.as_str().is_none_or(|s| !is_machine_path(s)));
                    dropped_app_paths |= apps.len() != before;
                }
            }
        } else if let Some(arr) = t.get_mut("groups").and_then(|i| i.as_array_of_tables_mut()) {
            for tbl in arr.iter_mut() {
                if let Some(apps) = tbl.get_mut("apps").and_then(|i| i.as_array_mut()) {
                    let before = apps.len();
                    apps.retain(|x| x.as_str().is_none_or(|s| !is_machine_path(s)));
                    dropped_app_paths |= apps.len() != before;
                }
            }
        }
    }
    if dropped_app_paths {
        stripped.push(crate::t!("đường dẫn app riêng trên máy này ([apps], [start])", "local app paths ([apps], [start])").into());
    }

    if let Some(keys) = doc.get_mut("tiling").and_then(as_table).and_then(|t| t.get_mut("keys")).and_then(|i| i.as_array_mut()) {
        let before = keys.len();
        // A key that starts a program from a folder of this computer.
        keys.retain(|x| x.as_str().is_none_or(|s| !s.contains(":\\") && !s.contains(":/") && !s.contains("\\\\")));
        if keys.len() != before {
            stripped.push(crate::t!("phím chạy file trên máy này ([tiling].keys)", "keys that start local files ([tiling].keys)").into());
        }
    }

    if let Some(plugins) = doc.get_mut("plugin").and_then(as_table) {
        let mut dropped_plugin_paths = false;
        for (_, item) in plugins.iter_mut() {
            if let Some(sub) = as_table(item) {
                for (_, val) in sub.iter_mut() {
                    if val.as_str().is_some_and(is_machine_path) {
                        *val = toml_edit::Item::Value("".into());
                        dropped_plugin_paths = true;
                    }
                }
            }
        }
        if dropped_plugin_paths {
            stripped.push(crate::t!("đường dẫn riêng trong cài đặt plugin ([plugin])", "local paths in plugin settings ([plugin])").into());
        }
    }

    let toml = format!("{bom}{doc}");
    parse(&toml)?;
    Ok(ExportReport { toml, stripped })
}

fn line_of(text: &str, byte_offset: usize) -> usize {
    let end = byte_offset.min(text.len());
    text[..end].bytes().filter(|&b| b == b'\n').count() + 1
}

/// Dự phòng khi lỗi từ `serde` (`deny_unknown_fields`) không trả về vị trí trong file.
fn find_unknown_field_line(src: &str, msg: &str) -> Option<usize> {
    let rest = msg.strip_prefix("unknown field `")?;
    let field = rest.split('`').next()?;
    for (i, line) in src.lines().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.starts_with('#') {
            continue;
        }
        if let Some(after) = trimmed.strip_prefix(field) {
            let after = after.trim_start();
            if after.starts_with('=') || after.starts_with('.') {
                return Some(i + 1);
            }
        }
        if trimmed == format!("[{field}]") || trimmed.starts_with(&format!("[{field}.")) {
            return Some(i + 1);
        }
    }
    None
}

fn table_mut<'a>(doc: &'a mut toml_edit::DocumentMut, name: &str) -> Result<&'a mut toml_edit::Table, String> {
    if !doc.contains_key(name) {
        doc.insert(name, toml_edit::Item::Table(toml_edit::Table::new()));
    }
    doc.get_mut(name).and_then(as_table).ok_or_else(|| crate::tf!("mục [{name}] không phải bảng", "[{name}] must be a table"))
}

/// Bảng để sửa. Bảng viết gọn trên một dòng (`thoi_tiet = { noi = "Huế" }`) được đổi thành bảng thường.
fn as_table(item: &mut toml_edit::Item) -> Option<&mut toml_edit::Table> {
    if item.is_inline_table() {
        *item = toml_edit::Item::Table(std::mem::take(item).into_table().ok()?);
    }
    item.as_table_mut()
}

fn set_value(table: &mut toml_edit::Table, key: &str, mut val: toml_edit::Value) {
    if let Some(toml_edit::Item::Value(existing)) = table.get_mut(key) {
        // Giữ nguyên khoảng trắng và ghi chú cuối dòng đang gắn trên giá trị cũ.
        *val.decor_mut() = existing.decor().clone();
        *existing = val;
    } else {
        table.insert(key, toml_edit::Item::Value(val));
    }
}

fn str_array(items: &[String]) -> toml_edit::Value {
    toml_edit::Value::Array(toml_edit::Array::from_iter(items.iter().map(String::as_str)))
}

fn u8_array(items: &[u8]) -> toml_edit::Value {
    toml_edit::Value::Array(toml_edit::Array::from_iter(items.iter().map(|&n| i64::from(n))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_members_must_be_unique_pins() {
        let c = parse("[start]\npinned=['a','b']\nfolders=[{name='Work',apps=['a','a','old','b']}]").unwrap();
        assert_eq!(c.start.folders[0].apps, ["a", "b"]);
    }

    #[test]
    fn uncommented_examples_load_together() {
        let mut text = String::new();
        for line in DEFAULT.lines() {
            let example = line.strip_prefix("# ").filter(|s| {
                s.starts_with("[[") || s.split_once(" = ").is_some_and(|(key, _)| !key.contains(' '))
            });
            text.push_str(example.unwrap_or(line));
            text.push('\n');
        }
        let cfg = parse(&text).unwrap();
        assert_eq!(cfg.pill.pages[0].id, "lyrics");
        assert_eq!(cfg.pill.pages[1].tiles, ["machine", "network", "disks"]);
        assert_eq!(cfg.apps.pinned, Some(vec![]));
        assert_eq!(cfg.start.pinned, Some(vec![]));
        assert_eq!(cfg.tray.pinned, Some(vec![]));
        assert_eq!(cfg.sites.server[0].name, "api");
    }

    #[test]
    fn ram_quiet_windows_defaults_false_and_keeps_old_config_valid() {
        assert!(!Config::default().ram.quiet_windows);
        assert!(!parse("[ram]\nauto = true\n").unwrap().ram.quiet_windows);
        assert!(!parse(DEFAULT).unwrap().ram.quiet_windows);
        assert!(DEFAULT.contains("quiet_windows = false"));
        let edited = edit(DEFAULT, &Edit::Put("ram".into(), "quiet_windows".into(), Value::Bool(true))).unwrap();
        assert!(parse(&edited).unwrap().ram.quiet_windows);
    }

    #[test]
    fn terminal_defaults_and_choices(){
        let old=parse("[start]\nwin_key = false").unwrap();
        assert_eq!(old.start.terminal,"windows");
        assert_eq!(old.terminal.shortcut,"win+\x60");
        assert_eq!(old.terminal.hotkey(),192);
        assert_eq!(parse(DEFAULT).unwrap().terminal,old.terminal);
        let c=parse("[terminal]\nshell='cmd'\nshortcut='win+t'\nheight=0.6\nfont_size=16\n[start]\nterminal='pilune'").unwrap();
        assert!(!c.terminal.admin);
        assert!(parse("[terminal]\nadmin=true").unwrap().terminal.admin);
        assert_eq!(c.terminal.hotkey(),84);
        assert_eq!(c.start.terminal,"pilune");
        assert!(parse("[terminal]\nshell='cmd /c echo'").is_err());
        assert!(parse("[terminal]\nheight=nan").is_err());
        assert!(parse("[terminal]\nla=true").is_err());
    }
    #[test]
    fn four_zone_layout_is_not_a_legacy_default() {
        let cfg = parse(r#"[bar]
left_edge = ["weather"]
left = ["wallpaper", "project", "machine", "quota"]
right = ["apps", "github"]
right_edge = ["status"]
"#).unwrap();
        assert_eq!(cfg.bar.left, OLD_BAR.0);
        assert_eq!(cfg.bar.right, OLD_BAR.1);
        assert_eq!(cfg.bar.left_edge, ["weather"]);
        assert_eq!(cfg.bar.right_edge, ["status"]);
        let empty_edges = parse(r#"[bar]
left_edge = []
left = ["wallpaper", "project", "machine", "quota"]
right = ["apps", "github"]
right_edge = []
"#).unwrap();
        assert_eq!(empty_edges.bar.left, OLD_BAR.0);
        assert_eq!(empty_edges.bar.right, OLD_BAR.1);
    }

    #[test]
    fn legacy_bar_keeps_its_order_and_appearance() {
        let config = parse("[bar]\nleft = ['wallpaper', 'machine']\nright = ['apps', 'status']\nheight = 50").unwrap();
        assert_eq!(config.bar.left, ["wallpaper", "machine"]);
        assert_eq!(config.bar.right, ["apps", "status"]);
        assert!(config.bar.left_edge.is_empty() && config.bar.right_edge.is_empty());
        assert_eq!((config.bar.side_gap, config.bar.radius), (14, 25));
        assert!(!config.pill.notice_icon);
        assert_eq!(config.pill.open_by, PillConfig::default().open_by);
    }

    #[test]
    fn side_bar_settings_keep_screen_identity_and_horizontal_height() {
        let c = parse(r#"[bar]
position = "left"
screen_edges = ["m2:right", "3:bottom"]
app_alignment = "center"
height = 38
"#).unwrap();
        assert_eq!(c.bar.width, 52);
        assert_eq!(c.bar.height, 38);
        assert_eq!(c.bar.edge_for(0, "m2"), Edge::Right);
        assert_eq!(c.bar.edge_for(1, "m1"), Edge::Left);
        assert_eq!(c.bar.edge_for(2, ""), Edge::Bottom);
        assert_eq!(c.pill_edge(), Edge::Top);
        assert!(c.pill_apart());
        assert_eq!(c.bar.app_alignment, Some(AppAlignment::Center));
        for (given, at) in [("35", 35), ("-4", 0), ("900", 100)] {
            let c = parse(&format!("[bar]\napp_alignment = {given}")).unwrap();
            assert_eq!(c.bar.app_alignment, Some(AppAlignment::At(at)));
        }
        assert!(parse("[bar]\napp_alignment = \"middle\"").is_err());
    }

    #[test]
    fn old_music_preferences_keep_their_meaning() {
        for (value, mode) in [("true", MediaReveal::Always), ("false", MediaReveal::Peek), ("\"never\"", MediaReveal::Never)] {
            let cfg = parse(&format!("[pill]\nstay_for_music = {value}")).unwrap();
            assert_eq!(cfg.pill.stay_for_music, mode);
        }
        assert!(parse("[pill]\nstay_for_music = \"invalid\"").is_err());
    }

    #[test]
    fn the_pill_follows_the_bar_unless_it_has_its_own_edge() {
        let edges = |text: &str| parse(text).map(|c| (c.bar_below(), c.pill_below())).unwrap();
        assert_eq!(edges(""), (false, false));
        assert_eq!(edges(DEFAULT), (false, false));
        assert_eq!(edges("[bar]\nposition = \"bottom\"\n"), (true, true));
        assert_eq!(edges("[bar]\nposition = \"bottom\"\n[pill]\nedge = \"top\"\n"), (true, false));
        assert_eq!(edges("[pill]\nedge = \"bottom\"\n"), (false, true));
        for text in ["", DEFAULT] {
            let pill = parse(text).unwrap().pill;
            assert_eq!((pill.reserve_space, pill.hide_after, pill.stay_for_music), (false, 5, MediaReveal::Always));
        }
    }

    #[test]
    fn pill_today_defaults_true_and_can_be_turned_off() {
        assert!(Config::default().pill.today);
        assert!(parse("").unwrap().pill.today);
        assert!(parse(DEFAULT).unwrap().pill.today);
        assert!(!parse("[pill]\ntoday = false\n").unwrap().pill.today);
    }

    #[test]
    fn win_game_default_and_opt_in() {
        assert!(!parse("").unwrap().keys.block_win_in_games);
        assert!(parse("[keys]\nblock_win_in_games = true").unwrap().keys.block_win_in_games);
        assert!(DEFAULT.contains("block_win_in_games = false"));
    }

    #[test]
    fn admin_switch_stays_off_on_denial() {
        let mut config = parse("").unwrap().permissions;
        assert!(!config.admin);
        assert!(parse("[permissions]\nadmin = true").unwrap().permissions.admin);
        assert!(parse("[ram]\nskip_admin_prompt = true").is_ok(), "file cấu hình cũ vẫn phải đọc được");
        assert!(config.change(true, false).is_none());
        assert!(!config.admin);
        assert!(config.change(true, true).is_some());
        assert!(config.admin);
    }

    #[test]
    fn keys_defaults_true_and_keeps_old_config_working() {
        let def = Config::default();
        assert!((def.keys.win_a, def.keys.win_b, def.keys.volume) == (true, true, true));
        let empty = parse("").unwrap();
        assert_eq!(empty.keys, def.keys);
        let from_default = parse(DEFAULT).unwrap();
        assert_eq!(from_default.keys, def.keys);
        assert!(DEFAULT.contains("[keys]"));
        let partial = parse("[keys]\nwin_a = false\nvolume = false\n").unwrap();
        assert!(!partial.keys.win_a && partial.keys.win_b && !partial.keys.volume);
    }

    #[test]
    fn recording_settings_have_defaults_and_odd_values_are_put_right() {
        let c = parse(DEFAULT).unwrap().record;
        assert_eq!(c, RecordConfig::default());
        assert_eq!(parse("").unwrap().record, c);
        assert!(c.sound && !c.microphone, "the microphone needs a choice");
        assert_eq!(parse("[record]\nfps = 60").unwrap().record.fps, 60);
        assert_eq!(parse("[record]\nfps = 1000").unwrap().record.fps, 30);
    }

    #[test]
    fn screenshot_defaults_and_preserves_old_configs() {
        let def = Config::default();
        assert_eq!(def.screenshot.tool, SnapTool::Pilune);
        assert!(def.screenshot.print_screen);
        assert!(def.screenshot.include_settings);
        assert!(!parse("[screenshot]\ninclude_settings = false").unwrap().screenshot.include_settings);
        assert_eq!(def.screenshot.shortcut, "Win+Shift+S");
        assert!(def.screenshot.folder.is_empty());
        assert_eq!(parse("").unwrap().screenshot, def.screenshot);
        assert_eq!(parse(DEFAULT).unwrap().screenshot, def.screenshot);
        assert!(DEFAULT.contains("[screenshot]"));
        let custom = parse("[screenshot]\ntool = \"windows\"\nprint_screen = true\nshortcut = \"Ctrl+Shift+S\"\nfolder = \"D:\\\\Anh\"\n").unwrap();
        assert_eq!(custom.screenshot.tool, SnapTool::Windows);
        assert!(custom.screenshot.print_screen);
        assert_eq!(custom.screenshot.shortcut, "Ctrl+Shift+S");
        assert_eq!(custom.screenshot.folder, "D:\\Anh");
    }

    #[test]
    fn old_files_take_the_capture_keys_once_and_keep_what_was_chosen() {
        let old = "[screenshot]\ntool = \"pilune\"\nprint_screen = false\ninclude_settings = false\nshortcut = \"\"\n";
        let mut c = parse(old).unwrap().screenshot;
        let mut text = old.to_string();
        for (key, value) in c.take_keys(true) {
            text = edit(&text, &Edit::Put("screenshot".into(), key.into(), value)).unwrap();
        }
        assert_eq!(parse(&text).unwrap().screenshot, c);
        assert!(c.print_screen && c.include_settings && c.shortcut == "Win+Shift+S");
        assert!(c.take_keys(true).is_empty());
        // Another capture tool has Print Screen, and the shortcut was chosen.
        let mut own = parse("[screenshot]\nprint_screen = false\nshortcut = \"Ctrl+Shift+S\"").unwrap().screenshot;
        assert!(own.take_keys(false).is_empty() && !own.print_screen && own.shortcut == "Ctrl+Shift+S");
    }

    #[test]
    fn switcher_defaults_and_limits() {
        let c = parse("[start]\nalt_tab_delay = 100").unwrap().start;
        assert_eq!(c.alt_tab_style, AltTabStyle::Previews);
        assert_eq!((c.alt_tab_size, c.alt_tab_dim, c.alt_tab_titles, c.alt_tab_hints), (100, 0, true, false));
        for (style, expected) in [("icons", AltTabStyle::Icons), ("list", AltTabStyle::List), ("unknown", AltTabStyle::Previews)] {
            let cfg = parse(&format!("[start]\nalt_tab_style='{style}'\nalt_tab_size=999\nalt_tab_dim=-1\nalt_tab_titles=false\nalt_tab_hints=true")).unwrap();
            let c = cfg.start;
            assert_eq!(c.alt_tab_style, expected);
            assert_eq!((c.alt_tab_size, c.alt_tab_dim, c.alt_tab_titles, c.alt_tab_hints), (160, 0, false, true));
        }
        let c = parse("[start]\nalt_tab_size=-5\nalt_tab_dim=1000").unwrap().start;
        assert_eq!((c.alt_tab_size, c.alt_tab_dim), (60, 60));
    }

    #[test]
    fn start_hidden_and_pinned_only_parse_and_round_trip() {
        // Cấu hình cũ không có `hidden` và `pinned_only` vẫn đọc bình thường.
        let old = parse("[start]\nwin_key = true\n").unwrap();
        assert!(old.start.hidden.is_empty());
        assert!(!old.start.pinned_only);
        assert!(!parse(DEFAULT).unwrap().start.pinned_only);

        let edited = edit(DEFAULT, &Edit::StartHidden(vec!["discord".into()])).unwrap();
        assert_eq!(parse(&edited).unwrap().start.hidden, vec!["discord"]);
        let pinned = parse("[start]\npinned_only = true\nhidden = [\"a\", \"b\"]\n").unwrap();
        assert!(pinned.start.pinned_only);
        assert_eq!(pinned.start.hidden, vec!["a", "b"]);
    }

    #[test]
    fn app_order_hidden_and_custom_icons_roundtrip_and_keep_old_configs_valid() {
        let old = "[apps]\npinned = [\"code\"]\n";
        let parsed = parse(old).unwrap();
        assert_eq!(parsed.apps.pinned, Some(vec!["code".into()]));
        assert!(parsed.apps.order.is_empty());
        assert!(parsed.apps.hidden.is_empty());
        assert!(parsed.apps.icons.is_empty());

        let s1 = edit(DEFAULT, &Edit::AppOrder(vec!["discord".into(), "code".into()])).unwrap();
        let s2 = edit(&s1, &Edit::HiddenApps(vec!["spotify".into()])).unwrap();
        let id = r"%LOCALAPPDATA%\programs\code\code.exe";
        let s3 = edit(&s2, &Edit::AppIcon(id.into(), Some("abcd1234.png".into()))).unwrap();
        let cfg = parse(&s3).unwrap();
        assert_eq!(cfg.apps.order, ["discord", "code"]);
        assert_eq!(cfg.apps.hidden, ["spotify"]);
        assert_eq!(cfg.apps.icons.get(id).map(String::as_str), Some("abcd1234.png"));

        let s4 = edit(&s3, &Edit::AppIcon(id.into(), None)).unwrap();
        assert!(parse(&s4).unwrap().apps.icons.is_empty());
    }

    #[test]
    fn pill_notice_seconds_defaults_6_clamps_3_to_15_and_edits_as_integer() {
        assert_eq!(Config::default().pill.notice_seconds, 6);
        assert_eq!(parse("").unwrap().pill.notice_seconds, 6);
        assert_eq!(parse(DEFAULT).unwrap().pill.notice_seconds, 6);
        assert!(DEFAULT.contains("notice_seconds = 6"));
        assert_eq!(parse("[pill]\nnotice_seconds = 1\n").unwrap().pill.notice_seconds, 3);
        assert_eq!(parse("[pill]\nnotice_seconds = 3\n").unwrap().pill.notice_seconds, 3);
        assert_eq!(parse("[pill]\nnotice_seconds = 15\n").unwrap().pill.notice_seconds, 15);
        assert_eq!(parse("[pill]\nnotice_seconds = 99\n").unwrap().pill.notice_seconds, 15);

        let edited = edit(DEFAULT, &Edit::Put("pill".into(), "notice_seconds".into(), Value::Int(11))).unwrap();
        assert!(edited.contains("notice_seconds = 11"), "{edited}");
        assert_eq!(parse(&edited).unwrap().pill.notice_seconds, 11);
    }

    #[test]
    fn pill_download_notices_defaults_true_and_can_be_disabled() {
        let pill = parse("[pill]\nsteam_downloads = false").unwrap().pill;
        assert!(!pill.steam_downloads && pill.epic_downloads);
        for pill in [Config::default().pill, parse("").unwrap().pill, parse(DEFAULT).unwrap().pill] {
            assert!(pill.steam_downloads && pill.epic_downloads);
            assert!(!pill.cs2 && !pill.league && !pill.rustcord);
        }
        assert!(Config::default().pill.download_notices);
        assert!(parse("").unwrap().pill.download_notices);
        assert!(parse(DEFAULT).unwrap().pill.download_notices);
        assert!(DEFAULT.contains("download_notices = true"));
        assert!(!parse("[pill]\ndownload_notices = false\n").unwrap().pill.download_notices);
    }

    #[test]
    fn appearance_defaults_and_old_config_still_parses() {
        let def = Config::default();
        assert_eq!(def.appearance.size, UiSize::Medium);
        assert_eq!(def.appearance.font_weight, FontWeight::Regular);
        assert_eq!(def.appearance.motion, MotionFeel::Bouncy);
        assert_eq!(def.appearance.motion_speed, MotionSpeed::Normal);
        assert_eq!(parse("").unwrap().appearance, def.appearance);
        assert_eq!(parse(DEFAULT).unwrap().appearance, def.appearance);
        assert!(DEFAULT.contains("[appearance]"));

        assert_eq!(UiSize::Small.factor(), 0.9);
        assert_eq!(UiSize::Medium.factor(), 1.0);
        assert_eq!(UiSize::Large.factor(), 1.12);
        assert_eq!(UiSize::ExtraLarge.factor(), 1.25);

        assert_eq!(FontWeight::Light.delta(), -100);
        assert_eq!(FontWeight::Regular.delta(), 0);
        assert_eq!(FontWeight::Bold.delta(), 100);

        assert_eq!(MotionSpeed::Slow.factor(), 1.35);
        assert_eq!(MotionSpeed::Normal.factor(), 1.0);
        assert_eq!(MotionSpeed::Fast.factor(), 0.72);

        let custom = parse(
            "[appearance]\nsize = \"extra_large\"\nfont_weight = \"bold\"\nmotion = \"smooth\"\nmotion_speed = \"fast\"\nglass = true\n",
        )
        .unwrap();
        assert_eq!(custom.appearance.size, UiSize::ExtraLarge);
        assert_eq!(custom.appearance.font_weight, FontWeight::Bold);
        assert_eq!(custom.appearance.motion, MotionFeel::Smooth);
        assert_eq!(custom.appearance.motion_speed, MotionSpeed::Fast);
        assert!(!def.appearance.glass);
        assert!(custom.appearance.glass);
        assert_eq!(custom.appearance.material, Material::FrostedGlass);
        assert!(DEFAULT.contains("theme = \"wallpaper\""));

        // Chất liệu Kính lỏng đọc được mà không lỗi.
        let liquid = parse("[appearance]\nmaterial = \"liquid_glass\"\ncorners = \"square\"\nthin_border = true\n").unwrap();
        assert_eq!(liquid.appearance.material, Material::LiquidGlass);
        assert_eq!(liquid.appearance.corners, Corners::Square);
        assert!(liquid.appearance.thin_border);
    }

    #[test]
    fn fullscreen_bar_and_week_start_defaults_and_parse() {
        let def = Config::default();
        assert_eq!(def.bar.fullscreen, FullscreenBar::Hidden);
        assert_eq!(def.calendar.week_start, WeekStart::Monday);
        assert_eq!(parse("").unwrap().bar.fullscreen, FullscreenBar::Hidden);
        assert_eq!(parse("").unwrap().calendar.week_start, WeekStart::Monday);
        assert_eq!(parse(DEFAULT).unwrap().bar.fullscreen, FullscreenBar::Hidden);
        assert_eq!(parse(DEFAULT).unwrap().calendar.week_start, WeekStart::Monday);
        assert!(DEFAULT.contains("fullscreen = \"hidden\""));
        assert!(DEFAULT.contains("week_start = \"monday\""));

        let cfg = parse("[bar]\nfullscreen = \"edge_touch\"\n[calendar]\nweek_start = \"sunday\"\n").unwrap();
        assert_eq!(cfg.bar.fullscreen, FullscreenBar::EdgeTouch);
        assert_eq!(cfg.calendar.week_start, WeekStart::Sunday);

        assert_eq!((0..7).map(|w| WeekStart::Monday.offset(w)).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5, 6]);
        assert_eq!((0..7).map(|w| WeekStart::Sunday.offset(w)).collect::<Vec<_>>(), [1, 2, 3, 4, 5, 6, 0]);
        assert_eq!(WeekStart::Sunday.names()[0], "CN");
        assert_eq!(WeekStart::Monday.names()[0], "T2");
        assert_eq!(parse("[calendar]\nweek_start = \"saturday\"\n").unwrap().calendar.week_start, WeekStart::Saturday);
        assert_eq!((0..7).map(|w| WeekStart::Saturday.offset(w)).collect::<Vec<_>>(), [2, 3, 4, 5, 6, 0, 1]);
        assert_eq!(WeekStart::Saturday.names(), ["T7", "CN", "T2", "T3", "T4", "T5", "T6"]);
    }

    #[test]
    fn export_portable_strips_emails_machine_paths_and_lists_what_was_removed() {
        let src = r#"
[appearance]
size = "large"
glass = true

[mail]
accounts = ["an@gmail.com", "bi@congty.vn imap.congty.vn"]
microsoft_client_id = "sample-client"
google_client_id = "sample-client"
google_client_secret = "sample-secret"

[calendar]
week_start = "sunday"
sources = ["Lịch việc"]

[wallpaper]
folder = "D:\\Anh\\Nen"

[screenshot]
folder = "D:\\Anh\\Chup"

[downloads]
folder = "D:\\Tai"

[start]
project_folders = ["E:\\code\\alpha", "C:\\Users\\demo\\work"]
pinned = ["Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", "D:\\Tools\\custom.exe"]

[apps]
pinned = ["%LOCALAPPDATA%\\programs\\code\\code.exe", "E:\\portable\\tool.exe", "Discord"]
hidden = ["C:\\Games\\game.exe"]

[apps.icons]
"Discord" = "abc123.png"
"#;
        let report = export_portable(src).expect("cấu hình hợp lệ phải xuất được");
        let parsed = parse(&report.toml).expect("file xuất ra phải đọc lại hợp lệ");

        // Cài đặt chung giữ nguyên.
        assert_eq!(parsed.appearance.size, UiSize::Large);
        assert!(parsed.appearance.glass);
        assert_eq!(parsed.calendar.week_start, WeekStart::Sunday);

        // Địa chỉ thư, lịch đã nối, thư mục riêng, icon riêng và đường dẫn ổ đĩa riêng đều bị bỏ.
        assert!(parsed.mail.accounts.is_empty());
        assert_eq!(parsed.mail.microsoft_client_id, None);
        assert_eq!(parsed.mail.google_client_id, None);
        assert_eq!(parsed.mail.google_client_secret, None);
        assert!(parsed.calendar.sources.is_empty());
        assert!(parsed.wallpaper.folder.is_empty());
        assert!(parsed.screenshot.folder.is_empty() && parsed.downloads.folder.is_empty());
        assert!(parsed.start.project_folders.is_empty());
        assert!(parsed.apps.icons.is_empty());
        assert_eq!(parsed.start.pinned.as_deref(), Some(&["Microsoft.WindowsTerminal_8wekyb3d8bbwe!App".to_string()][..]));
        assert_eq!(
            parsed.apps.pinned.as_deref(),
            Some(&["%LOCALAPPDATA%\\programs\\code\\code.exe".to_string(), "Discord".to_string()][..])
        );
        assert!(parsed.apps.hidden.is_empty());

        // Không còn sót email hay đường dẫn ổ đĩa trong văn bản xuất ra.
        assert!(!report.toml.contains("gmail.com"));
        assert!(!report.toml.contains("D:\\Anh\\Nen"));
        assert!(!report.toml.contains("E:\\code\\alpha"));
        assert!(!report.toml.contains("abc123.png"));

        // Ghi rõ đã bỏ những gì.
        let keys = r"[tiling]
keys = ['alt+e: shell-exec C:\\Users\\me\\a.exe', 'alt+w: shell-exec wt']";
        assert_eq!(parse(&export_portable(keys).unwrap().toml).unwrap().tiling.keys, ["alt+w: shell-exec wt"]);
        assert!(report.stripped.len() >= 5, "phải liệt kê đủ các mục đã bỏ: {:?}", report.stripped);
        let summary = report.summary();
        assert!(summary.contains("Credential Manager"), "{summary}");
        assert!(!summary.contains('—'), "không dùng gạch ngang dài: {summary}");
    }

    #[test]
    fn downloads_config_defaults_and_preserves_old_configs() {
        let def = Config::default();
        assert_eq!(def.downloads.folder, "");
        assert!(!def.downloads.use_hyperdownload);
        assert_eq!(parse("").unwrap().downloads, def.downloads);
        assert_eq!(parse(DEFAULT).unwrap().downloads, def.downloads);
        assert!(DEFAULT.contains("[downloads]"));

        let custom = parse("[downloads]\nfolder = \"D:/Tai\"\nuse_hyperdownload = true\n").unwrap();
        assert_eq!(custom.downloads.folder, "D:/Tai");
        assert!(custom.downloads.use_hyperdownload);
    }

    #[test]
    fn app_groups_old_config_parses_and_roundtrips() {
        let old = parse("[apps]\npinned = [\"code\"]\norder = [\"code\"]\n").unwrap();
        assert!(old.apps.groups.is_empty());
        assert!(DEFAULT.contains("groups = []"));
        assert!(parse(DEFAULT).unwrap().apps.groups.is_empty());

        let groups = vec![
            AppGroup { name: "Làm việc".into(), apps: vec!["code".into(), "term".into()] },
            AppGroup { name: "".into(), apps: vec!["edge".into(), "slack".into()] },
        ];
        let order = vec!["group:0".into(), "discord".into(), "group:1".into()];
        let edited = edit(DEFAULT, &Edit::AppGroups { groups: groups.clone(), order: order.clone() }).unwrap();
        let parsed = parse(&edited).unwrap();
        assert_eq!(parsed.apps.groups, groups);
        assert_eq!(parsed.apps.order, order);
    }

    #[test]
    fn untouched_old_layout_becomes_the_simple_one() {
        let new = Config::default();
        assert_eq!((new.bar.left.as_slice(), new.bar.right.len()), (["apps".to_string()].as_slice(), 0));
        let old = parse(r#"
[bar]
left = ["wallpaper", "project", "machine", "quota"]
right = ["apps", "github"]
[pill]
tiles = ["music", "weather", "agent", "project", "quota", "timer", "focus", "todos", "notifications", "dev_ports", "clipboard", "shelf", "layouts", "coding_time", "server", "calendar"]
"#).unwrap();
        assert_eq!((old.bar, old.pill.tiles), (new.bar, new.pill.tiles));

        let mine = parse("[bar]\nleft = [\"project\", \"machine\"]\nright = [\"apps\", \"github\"]\n[pill]\ntiles = [\"quota\"]").unwrap();
        assert_eq!(mine.bar.left, ["project", "machine"]);
        assert_eq!(mine.bar.right, ["apps", "github"]);
        assert_eq!(mine.pill.tiles, ["quota"]);
    }

    #[test]
    fn ask_ai_portable_settings_do_not_grant_access() {
        for text in ["[chat]\nread_files=true\nuse_web=true\nrun_commands=true\nedit_files=true\nfolder='private'\nmcp_profile='work'",
                     "chat = {run_commands=true, mcp_profile='work'}"] {
            for safe in [imported_chat_defaults(text.into()).unwrap(), export_portable(text).unwrap().toml] {
                assert_eq!(parse(&safe).unwrap().chat, ChatConfig::default());
            }
        }
    }

    #[test]
    fn ask_ai_models_follow_the_provider() {
        let mut c = parse("[chat]\nclaude_model = \"opus\"\ncodex_model = \"o3\"\n").unwrap();
        assert_eq!(c.chat.cli_model(), "opus");
        c.chat.provider = Provider::Codex;
        assert_eq!(c.chat.cli_model(), "o3");
        let old = parse("[chat]").unwrap().chat;
        assert_eq!(old.cli_model(), "");
        assert!(old.mcp_profile.is_empty());
        assert!(!parse("[chat]\nuse_web=true").unwrap().chat.codex_web);
        let imported = imported_chat_defaults("[chat]\ncodex_web=true".into()).unwrap();
        assert!(!parse(&imported).unwrap().chat.codex_web);
        assert!(!old.read_files && !old.edit_files && !old.use_web && !old.run_commands);
        assert_eq!(page::changed(crate::settings::Tab::Chat, &c).len(), 3);
    }

    #[test]
    fn app_groups_sanitizes_duplicates_empty_and_single_groups_without_failing() {
        let broken = r#"
[apps]
order = ["group:0", "group:1", "group:2", "group:3", "group:99", "group:abc", "code"]
groups = [
  { name = "Trong", apps = [] },
  { name = "G1", apps = ["code", "term", "code", ""] },
  { name = "G2", apps = ["term", "edge"] },
  { name = "G3", apps = ["code", "slack", "figma"] },
]
"#;
        let cfg = parse(broken).expect("file sửa tay bị sai một phần không được lỗi cả file");
        assert_eq!(
            cfg.apps.groups,
            vec![
                AppGroup { name: "G1".into(), apps: vec!["code".into(), "term".into()] },
                AppGroup { name: "G3".into(), apps: vec!["slack".into(), "figma".into()] },
            ]
        );
        // group:0 (trống) bị bỏ, group:1 -> group:0, group:2 còn 1 app ("edge") tự tan thành "edge",
        // group:3 -> group:1, group:99 & nhom:abc bị bỏ, "code" đã nằm trong group:0 nên không lặp ở thu_tu.
        assert_eq!(cfg.apps.order, vec!["group:0", "edge", "group:1"]);
    }

    #[test]
    fn discord_client_id_validation() {
        assert!(DiscordConfig::valid_client_id("12345678901234567"));
        assert!(DiscordConfig::valid_client_id("123456789012345678"));
        assert!(!DiscordConfig::valid_client_id("1234567890123456"));
        assert!(!DiscordConfig::valid_client_id("123456789012345678901"));
        assert!(!DiscordConfig::valid_client_id("12345678901234567a"));
    }

    #[test]
    fn discord_config_round_trip() {
        let src = r#"
[discord]
enabled = true
client_id = "123456789012345678"
"#;
        let cfg = parse(src).unwrap();
        assert!(cfg.discord.enabled);
        assert_eq!(cfg.discord.client_id, "123456789012345678");
        let edited = edit(DEFAULT, &Edit::Put("discord".into(), "enabled".into(), Value::Bool(false))).unwrap();
        let again = parse(&edited).unwrap();
        assert!(!again.discord.enabled);
        assert!(again.discord.client_id.is_empty());
    }
}

#[cfg(test)] mod calendar_mode_tests {
    use super::*;
    #[test] fn default_and_saved_modes() {
        assert_eq!(parse("").unwrap().calendar.mode, CalendarMode::Gregorian);
        for (name, mode) in [("gregorian", CalendarMode::Gregorian), ("jalali", CalendarMode::Jalali), ("both", CalendarMode::Both), ("hijri", CalendarMode::Hijri), ("hijri_both", CalendarMode::HijriBoth)] {
            assert_eq!(parse(&format!("[calendar]\nmode = \"{name}\"\n")).unwrap().calendar.mode, mode);
        }
        assert!(parse("[calendar]\nmode = \"unknown\"").is_err());
        let cfg = parse("[calendar]\nmode = \"hijri_both\"").unwrap();
        assert!(cfg.calendar.secondary_on_bar);
        let cfg = parse("[calendar]\nmode = \"hijri_both\"\nsecondary_on_bar = false").unwrap();
        assert_eq!(cfg.calendar.mode, CalendarMode::HijriBoth);
        assert_eq!(cfg.calendar.bar_mode(), CalendarMode::Gregorian);
        assert_eq!(parse("[calendar]\njalali = true").unwrap().calendar.mode, CalendarMode::Jalali);
        assert_eq!(parse("[calendar]\njalali = false").unwrap().calendar.mode, CalendarMode::Gregorian);
        assert_eq!(parse("[calendar]\njalali = true\nmode = \"gregorian\"").unwrap().calendar.mode, CalendarMode::Gregorian);
        assert_eq!(parse("[calendar]\njalali = true\nmode = \"both\"").unwrap().calendar.mode, CalendarMode::Both);
    }
}
