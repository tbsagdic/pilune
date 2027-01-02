//! Ba loại tin: nguồn báo [`Event`], người dùng tạo [`Action`], logic trả về [`Effect`].

use std::collections::HashMap;
use std::sync::Arc;

use crate::artwork::ArtKey;
use crate::color::Theme;
use crate::config::{Config, Edit};
use crate::control::Awake;
use crate::data::*;
use crate::lyrics::{Lyrics, TrackKey};
use crate::settings;
use crate::snap;
use crate::start;
use crate::widget::{self, WidgetId};
use crate::wifi;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartWall {
    Display(MonitorId),
    Gallery(String),
}

/// Hàm gửi sự kiện về luồng giao diện. Gọi được từ mọi luồng.
pub type Emit = Arc<dyn Fn(Event) + Send + Sync>;

#[derive(Clone, Debug)]
pub enum Event {
    ModeSnapshot(Box<crate::modes::Snapshot>),
    PhotoPicked(crate::photo::Source),
    PhotoLoaded(u64, Option<Pic>),
    FocusMatch(crate::focus::Probe, String),
    FocusBlocked(crate::focus::Probe, String),
    /// Mốc hẹn bằng [`Effect::Wake`] đã tới.
    Wake,
    /// Gửi khi phút đổi.
    Clock(Clock),
    Config(Box<Config>),
    /// File cấu hình sai. Giữ cấu hình đang dùng và báo trên pill.
    ConfigError(String),
    Recovered(Box<Saved>),
    Saved(Box<Saved>),
    Monitors(Vec<MonitorInfo>),
    Theme(MonitorId, Theme),
    /// Danh sách chủ đề riêng đọc từ `%APPDATA%\Pilune\themes.toml`.
    CustomThemes(Vec<crate::look::CustomTheme>),
    /// Windows tắt hiệu ứng động.
    ReducedMotion(bool),
    /// Khoá máy hoặc tắt màn hình.
    Away(bool),
    Suspended(bool),
    Fullscreen(MonitorId, bool),
    /// Danh sách đầy đủ, theo thứ tự mở. Đã gộp cửa sổ theo app.
    Apps(Vec<AppEntry>),
    Workspaces(Option<Vec<crate::data::Workspace>>),
    WorkspaceRest(Option<crate::data::WorkspaceRest>),
    GlazePreview(Option<crate::glaze::Import>),
    /// An app showed its own notification window. Carries the app id.
    AppPopup(String),
    FrontIcons(Vec<Option<Pic>>),
    /// Sharper app icons by app id, for places larger than the normal icon.
    LargeIcons(HashMap<String, Pic>),
    BrowserProfiles(HashMap<String, (String, Pic)>),
    /// Trạng thái treo và quyền buộc tắt cho menu chuột phải của một app.
    AppTasks(String, Vec<String>),
    AppMenuStatus { app_id: String, hung: Vec<WindowId>, top: Vec<WindowId>, can_kill: bool },
    /// Các icon riêng đã đọc từ `%LOCALAPPDATA%\Pilune\icon\`.
    CustomIcons(std::collections::HashMap<String, Pic>),
    /// Whether Windows shows black behind glass.
    BackdropBlack(bool),
    /// The background of Start with this file name, once read.
    StartBackground(String, Option<Pic>),
    StartBackgroundPicked(String),
    StartWallReady(StartWall, Option<String>),
    /// Người dùng vừa chọn file icon riêng cho một app.
    AppIconPicked(String, String, Pic),
    StartPicture(start::Picture, Option<Pic>),
    Net(Net),
    Volume(Volume),
    /// Built-in panel percentage. A resume invalidates the previous reading.
    Brightness(Option<u8>),
    BrightnessWheel(u8),
    WheelResult(Result<String, i32>),
    ChargeTime(u64, Option<u32>),
    DesktopFront(bool),
    /// The YouTube extension was set up, or taken away.
    YoutubeReady(bool),
    /// Drives plugged in over USB or a card reader.
    Sticks(Vec<crate::data::Stick>),
    /// A drive was let go, or the name of the app that still uses it.
    Ejected(String, Result<(), String>),
    /// Do not disturb of Windows went on or off, here or anywhere else.
    Quiet(bool),
    /// No speaker could play the background sound.
    SoundsFailed,
    ForegroundMaximized,
    BarWindows(Vec<(MonitorId, bool, Rect)>),
    Battery(Option<Battery>),
    Privacy(Privacy),
    /// Mã ngôn ngữ đang gõ. `None` khi Windows chỉ có một bàn phím.
    Keyboard(Option<String>),
    Tray(Vec<TrayIcon>),
    MediaApps(Vec<(String, bool)>),
    Media(Option<Media>),
    /// `None` khi không có nguồn nào.
    Contexts(Contexts),
    TreeCounts(Vec<String>, std::collections::HashMap<String, usize>),
    Trees(u64, Vec<Worktree>, bool),
    TreeSize(u64, String, u64),
    Agents(Option<Vec<Agent>>),
    /// Kết quả của một công cụ. Thay mọi [`Quota`] cùng `tool`.
    Quota(Tool, Vec<Quota>),
    /// The tool's own sign-in ended, whether it worked or not.
    QuotaSignInDone(Tool),
    Sample(Sample),
    Detail(Detail),
    Procs(crate::procs::Data),
    TaskMgr(crate::taskmgr::Data),
    Cleaned(Cleaned),
    CleanPartial(Cleaned),
    CleanFailed,
    SleepFailed,
    /// Thông báo mới tới.
    Notice(Notice),
    /// Thông báo đang nằm trong trung tâm thông báo của Windows, mới nhất đứng trước.
    Notices(Vec<Notice>),
    DigestQuiet(Ms, bool),
    NoticeResult(u32, bool),
    /// Không ẩn được taskbar, kèm lý do để hiện.
    TaskbarBusy(String),
    Autostart(bool),
    UpdateTiming { checked: Option<i64>, retry: Option<i64> },
    Update(crate::update::Update),
    /// Mọi app trên máy, xếp theo tên. Gửi lại khi có app cài thêm hoặc gỡ đi.
    Installed(Vec<Installed>),
    /// Icon đã hỏi bằng [`Effect::LoadIcons`]. App không có icon thì không có trong danh sách.
    Icons(Vec<(String, Pic)>),
    Repos(Vec<Repo>),
    Recent(Vec<FileHit>),
    /// Trả lời [`Effect::FindFiles`] cùng số.
    Files(u32, Vec<FileHit>),

    Radios(Radios),
    Sharing(crate::control::Sharing),
    HotspotKey(u64, Option<Secret>),
    Wifi(Option<Wifi>),
    Bluetooth(Vec<BtDevice>),
    Pairing(crate::bluetooth::Update),
    Sound(Option<Sound>),
    Displays(Option<Displays>),
    Power(Power),
    PowerPlans(Vec<PowerPlan>),

    /// `None` khi không có repo nào hoặc máy không có `git`.
    Project(Option<Project>),
    /// `None` khi máy không có `gh`.
    GitHub(Option<GitHub>),
    /// Commit mỗi ngày của người dùng trong các dự án trên máy, phần tử cuối là hôm nay.
    Commits(crate::data::LocalCommits),
    Ports(Vec<Port>),
    /// `None` khi Docker không chạy.
    Containers(Option<Vec<Container>>),
    /// Theo thứ tự trong file cấu hình.
    Sites(Vec<Site>),
    /// Mới nhất trước.
    Clips(Vec<Clip>),
    ClipUndoRestored(Option<String>),
    /// Nội dung đầy đủ của một mục kho tạm để xem trước.
    ClipBody(u32, Option<ClipBody>),
    Walls(Walls),
    Tokens(Option<Tokens>),
    /// Các công cụ đã cài. Trống khi đang lấy trạng thái agent từ T3 Code.
    Hooks(Vec<Hooked>),
    /// Không đụng tới chuột và bàn phím quá 2 phút.
    Idle(bool),
    /// Báo một câu ngắn trên pill, ví dụ khi không dừng được container.
    Say(String),
    /// Kết quả của [`Set::WifiJoin`].
    WifiTried(String, wifi::Tried),
    /// Mật khẩu của mạng đang nối, trả lời [`Effect::WifiKey`]. `None` là Windows không cho đọc.
    WifiKey(Option<Secret>),
    /// Kết quả của [`Effect::CopyText`], kèm chính mã đã chép.
    Copied(String, bool),
    Sweep(crate::sweep::Batch),
    Sort(crate::sort::Batch),
    Widget(widget::Data),
    /// Mọi plugin tìm thấy, kể cả cái đang tắt.
    Plugins(Vec<widget::Plugin>),
    PluginChecked(widget::WidgetId, crate::data::Ms, std::collections::BTreeMap<String, String>, Result<String, String>),
    FolderIcon(Pic),
    PinnedFolderIcon(String, Pic),
    PinFolders(Vec<String>),
    /// The section and key of a setting, and the folder chosen for it.
    FolderPicked(&'static str, &'static str, String),
    FolderRead(u64, Option<Vec<crate::folders::Entry>>),
    /// Danh sách file đang nằm trên Kệ file.
    Shelf(Vec<ShelfItem>, Vec<(String, String)>),
    FilePreview(u64, crate::shelf::Preview),
    /// Chỗ đứng của các cửa sổ, trả lời [`crate::layout::Ask::Read`].
    Spots(Vec<(WindowId, crate::layout::Spot)>),
    /// Kết quả tìm lời bài hát cho một bài.
    Lyrics(TrackKey, Option<Lyrics>),
    LyricsFailed(TrackKey),
    /// Kết quả tải bìa album động cho một bài (đường dẫn file `.mp4` cục bộ, hoặc `None`).
    Artwork(ArtKey, Option<String>),
    /// Bìa vuông từ cùng kết quả tìm album, khi trình phát không có ảnh đủ nét.
    ArtworkStill(ArtKey, Pic),
    /// Tai nghe hoặc loa Bluetooth vừa kết nối.
    Headset(Headset),
    /// Các file đang được trình duyệt tải về. Trống khi không còn file nào đang lớn dần.
    Downloads(Vec<ActiveDownload>),
    GameDownloads(Vec<ActiveDownload>),
    Game(crate::games::Game, Option<String>, Option<crate::games::Alert>),
    /// Một file vừa tải xong trong thư mục Tải về.
    DownloadDone(DownloadDone),
    /// Tin từ công cụ chụp màn hình.
    Chat(crate::ask::Update),
    Mcp(u64, crate::settings::McpData),
    Snap(snap::SnapEvent),
    Record(crate::record::Heard),
    Discord(crate::discord::Update),
    /// WinEvent MOVESIZESTART: shell should start move sampling (~30 ms).
    DrawerMoveBegin { window: crate::data::WindowId },
    /// WinEvent MOVESIZEEND (drop, resize, or unknown window): shell stops sampling.
    DrawerMoveEnd,
    DrawerMoveStart { window: crate::data::WindowId, app_id: String },
    DrawerOverPill(crate::data::MonitorId),
    DrawerOverPanel(bool),
    DrawerLeftPill,
    /// Foreground moved to the docked app (`inside`) or to another process (`!inside`).
    DrawerForeground { inside: bool },
    DrawerDropped { window: crate::data::WindowId, in_panel: bool },
    DrawerPlaced { window: crate::data::WindowId, min_w: i32, min_h: i32 },
    DrawerRefused { window: crate::data::WindowId, reason: DrawerRefuse },
    DrawerClosed(crate::data::WindowId),
    /// Docked window entered or left in-app fullscreen (e.g. video); not bar fullscreen.
    DrawerDockedFullscreen { window: crate::data::WindowId, on: bool },
    Settings(crate::settings::Data),
}

/// Nơi đang mở. Mỗi lúc chỉ mở một nơi, trên một màn hình.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// Bảng chính, pill giãn ra.
    Panel(Page),
    /// Start, pill giãn ra. Trang đang hiện nằm ở `App::start`.
    Start,
    Chat,
    /// Thẻ chảy ra từ cụm.
    Card(Card),
    Menu(Menu),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Image,
    Home,
    Lyrics,
    Agents,
    Quota,
    Timer,
    Focus,
    Todos,
    Notices,
    Reply(u32),
    Project,
    Ports,
    Sites,
    Sweep,
    Clips,
    Code,
    /// Chọn công cụ báo trạng thái agent, cho máy không dùng T3 Code.
    Hooks,
    /// File đã thả vào pill.
    Shelf,
    /// Xếp cửa sổ và các bố cục đã lưu.
    Layouts,
    /// Sắp xếp file trong thư mục theo luật.
    Sort,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Card {
    Machine(Tab),
    Quota,
    Tray,
    /// The notifications behind the icon on the bar.
    Notices,
    /// Danh sách cửa sổ của một app, theo `AppEntry::id`.
    Windows(String),
    /// Hàng app của một nhóm trên thanh, theo chỉ mục trong `config.ung_dung.groups`.
    Group(usize),
    Folder(usize),
    /// Control Center.
    Control(ControlPage),
    Project,
    GitHub,
    Walls(WallTab),
    Widget(WidgetId),
}

/// Những nguồn chỉ đọc khi có nơi đang hiện chúng.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    /// Dự án đang làm. `changes` là cần cả danh sách file.
    pub project: bool,
    pub changes: bool,
    pub github: bool,
    pub ports: bool,
    pub containers: bool,
    pub tokens: bool,
    pub walls: Option<WallAsk>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlPage {
    Main,
    Wifi,
    Bluetooth,
    Batteries,
    Sound,
    Display,
    Power,
    /// Chọn cách giữ máy thức.
    Awake,
    Hotspot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Cpu,
    Gpu,
    Ram,
    Procs,
    /// Chọn vùng dọn, vào từ ô RAM.
    Clean,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Menu {
    App(String),
    /// Bấm phải một nhóm app trên thanh.
    Group(usize),
    Folder(usize),
    Pill,
    /// Bấm phải nút Windows.
    Windows,
    /// Bấm phải một cụm trên thanh.
    Cluster(WidgetId),
    Desktop(WidgetId),
    Tile(WidgetId),
    StatusIcon(&'static str),
    /// Bấm phải một app trong Start. Chỉ dùng để dựng hình khi `Start::menu` có giá trị, không nằm trong `App::open`.
    StartApp(String),
    /// `Shift` + chuột phải một biểu tượng khay.
    Tray(TrayId),
}

/// Shared by dock slots, overflow rows and release hit testing.
pub const APP_SORT_GROUP: u64 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverflowDrop {
    pub id: u64,
    pub target: u64,
    pub after: bool,
    pub into_more: bool,
    pub capacity: usize,
}

/// Từng bước khi kéo một món trong hàng để đổi chỗ, xem `Node::sort` của `ui`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sorted {
    Start,
    /// Đang ở ngay trước (`false`) hoặc ngay sau (`true`) món có mã này.
    Near(u64, bool),
    /// Đang giữ chuột ở phần giữa món có mã này (dùng để gộp thành nhóm).
    Over(u64),
    /// Đã kéo hẳn ra khỏi hàng.
    Away,
    Drop,
    /// `Esc` hoặc chuột phải: trả về như lúc chưa kéo.
    Cancel,
}

/// Phím Pilune giành từ Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hot {
    Mode(usize),
    Terminal,
    /// Nhấn rồi thả phím Win, không kèm phím nào khác.
    Win,
    /// `Win` + số, đếm từ 0.
    Number(usize),
    /// `Win+A`: mở hoặc đóng Control Center.
    Control,
    /// `Win+B`: mở bảng biểu tượng khay.
    Tray,
    /// `Win+V`: mở kho tạm.
    Clips,
    /// `Win+N`: mở thông báo.
    Notices,
    /// `Win+S` hoặc `Win+Q`: mở Start để tìm.
    Search,
    /// `Win+X`: menu nhanh của nút Windows.
    Quick,
    /// `Ctrl+Shift+Esc`: mở hoặc thu nhỏ Trình quản lý tác vụ của Pilune.
    TaskManager,
    /// `Win+Shift` + số, đếm từ 0: mở thêm cửa sổ của app đó.
    NewWindow(usize),
    AppMenu(usize),
    LastActive(usize),
    Bar,
    /// Phím tăng, giảm, tắt âm lượng.
    VolumeUp,
    VolumeDown,
    VolumeMute,
    /// Caps Lock, or Num Lock with `num`, was just turned on or off.
    LockKey { num: bool, on: bool },
    /// Phím Print Screen hoặc phím chụp người dùng đặt.
    Snap,
    /// Chooses what to record, or ends the recording.
    Record,
    Chat,
    /// Go to one of Pilune's own workspaces, counted from 0.
    Workspace(usize),
    /// Take the window in use there.
    ToWorkspace(usize),
    /// Go back to the workspace before this one.
    LastWorkspace,
    /// A window of Pilune's own workspaces takes another place.
    Tile(crate::desks::Tile),
    /// A line of `[tiling] keys`, counted from 0. With `held` it goes on while the key is down.
    Own { line: usize, held: bool },
    /// Alt+Tab, hoặc Alt+Shift+Tab khi `back`. Lần đầu thì mở, những lần sau thì đi tiếp.
    Switch { back: bool },
    // Các phím dưới đây chỉ gửi khi đang giữ Alt để chọn cửa sổ.
    /// Phím 1 tới 9, đếm từ 0.
    Jump(usize),
    Type(char),
    Erase,
    /// `Del`: đóng cửa sổ đang chọn.
    Close,
    Cancel,
    /// Thả Alt.
    Commit,
}

/// Phím đi lại trong ô tìm (Start, Kho tạm). Chữ thì đi vào ô tìm, không qua đây.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Nav {
    Up,
    Down,
    Left,
    Right,
    Enter { ctrl: bool, shift: bool },
    /// Phím `1` tới `9` khi ô tìm đang trống.
    Digit(u8),
    /// `Ctrl+P`: ghim hoặc bỏ ghim mục đang chọn.
    Pin,
    /// `Del`: xoá mục đang chọn.
    Delete,
    /// `Dấu cách`: xem trước hoặc đóng xem trước.
    Space,
}

/// Phím đi lại trong bảng biểu tượng khay mở bằng `Win+B`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayNav {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Menu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Admin,
    /// Mở thư mục chứa app.
    Location,
    /// Open the registered uninstaller when the app can be identified.
    Uninstall,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepoIn {
    /// T3 Code khi đang bật, không thì VS Code.
    Default,
    Code,
    Terminal,
}

/// Việc của hệ thống, không có trạng thái để hiện.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sys {
    Lock,
    Sleep,
    Hibernate,
    SignOut,
    Restart,
    ShutDown,
    Screenshot,
    /// Record the screen with Pilune.
    Record,
    /// Kho tạm của Windows, như `Win+V`.
    Clipboard,
    Settings,
    /// Brings up the window of the Discord app, also from its tray icon.
    Discord,
    SettingsWifi,
    SettingsHotspot,
    SettingsCellular,
    SettingsLocation,
    SettingsKnownNetworks,
    SettingsBluetooth,
    SettingsQuiet,
    SettingsNight,
    SettingsSound,
    SettingsPower,
    /// Trang Màu sắc, có công tắc "Transparency effects".
    SettingsColors,
    Terminal,
    TerminalAdmin,
    TaskManager,
    Explorer,
    Disks,
    Devices,
}

impl Sys {
    /// These close every app, so they take a second press.
    pub fn closes_apps(self) -> bool {
        matches!(self, Self::SignOut | Self::Restart | Self::ShutDown)
    }
}

/// Một thay đổi trong Control Center.
#[derive(Clone, Debug, PartialEq)]
pub enum Set {
    Wifi(bool),
    Mobile(bool),
    Hotspot(bool),
    HotspotKey(u64),
    Bluetooth(bool),
    /// Tắt mọi sóng rồi nhớ lại, để bật lại đúng những sóng đó.
    Airplane(bool),
    /// Nối một mạng. Không kèm mật khẩu khi mạng mở hoặc Windows đã lưu. Trả lời bằng [`Event::WifiTried`].
    WifiJoin(String, Option<Secret>),
    WifiLeave,
    BtConnect(String, bool),
    Pairing(crate::bluetooth::Command),
    Brightness(MonitorId, u8),
    Layout(Layout),
    /// Đổi tần số quét tạm thời, chưa ghi vào Windows: hình có thể mất nếu dây không đủ băng thông.
    Rate(MonitorId, u32),
    /// Vẫn thấy hình: ghi tần số đang dùng vào Windows.
    KeepRate(MonitorId),
    Dark(bool),
    /// Âm lượng chung.
    Volume(u8),
    Mute(bool),
    Output(String),
    Preset(Box<crate::presets::Preset>),
    AppVolume(u64, u8),
    MicVolume(u8),
    MicMute(bool),
    Mode(PowerMode),
    PowerPlan(String),
    Quiet(bool),
    Night(bool),
}

#[derive(Clone, Debug, PartialEq)]
pub enum BarTarget {
    App(String),
    Window(WindowId),
}

/// Việc người dùng làm trên giao diện. Màn hình nằm trong [`Msg::Do`].
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    ToggleMode(u32),
    Corner(usize),
    Blank(crate::config::BlankAction),
    Preset(crate::presets::Do),
    QuickKey(u8),
    NameShot(String),
    UndoShot,
    Image(snap::Source),
    Resize(snap::Preset),
    Term(crate::term::Cmd),
    HidePill,
    PillEnter,
    PillLeave,
    VoiceEnter,
    VoiceLeave,
    /// Dragging the floating Discord item: `done` is false while moving, true on release.
    VoiceMoved { at: [i32; 2], done: bool },
    /// Put the floating Discord item back on the bar.
    VoiceDock,
    PillClick,
    EventDetails { key: u64, reminder: bool },
    RevealDownload,
    DismissDownload,
    Voice(crate::discord::Ask),
    /// Chuột vào hoặc rời mép màn hình có thanh tự ẩn, hay chính thanh đó.
    BarNear(bool),
    /// Bấm vào mép màn hình: thanh hiện ngay, khỏi chờ.
    BarShow,
    BlankBar(bool),
    Open(Place),
    /// Mở nếu đang đóng, đóng nếu đang mở đúng nơi đó. Dùng cho các cụm.
    Toggle(Place),
    /// `Esc`: từ trang con thì quay lại trang trước, từ trang gốc thì đóng.
    Back,
    /// Bấm ra ngoài hoặc `Esc` đóng bảng.
    Dismiss,
    /// Cửa sổ Pilune mất quyền gõ, thường vì tiêu điểm sang app khác.
    DismissFocusLost,

    BarNew(BarTarget),
    BarAdmin(BarTarget),
    BarCycle(BarTarget),
    AppClick(String),
    /// Bấm giữa, hoặc "Cửa sổ mới".
    AppTask(String, String),
    AppNew(String),
    AppMiddle(String),
    AppPin(String, bool),
    AppClose(String),
    /// Keep a window above the others, or stop that.
    WindowTop(WindowId, bool),
    /// Move the window to the same place on another display.
    WindowTo(WindowId, MonitorId),
    /// Kéo từng icon app đổi chỗ trong hàng app.
    AppSort(u64, Sorted),
    OverflowDrop(OverflowDrop),
    /// Ẩn khỏi thanh (`true`) hoặc hiện lại (`false`).
    AppHide(String, bool),
    PickStartBackground,
    /// Mở hộp thoại chọn icon riêng cho app.
    AppPickIcon(String),
    /// Trả app về icon gốc.
    AppResetIcon(String),
    /// Buộc tắt app: phải nhận hai lần trong 3 giây.
    AppKill(String),
    PickBarFolder,
    DropBarFolders(Vec<String>),
    UnpinFolder(usize),
    FolderEntry(usize),
    FolderBack,
    ExploreFolder(usize),
    /// Bấm vào icon nhóm trên thanh: mở hoặc đóng hàng app của nhóm.
    GroupClick(usize),
    /// Rê chuột vào icon nhóm trên thanh.
    GroupEnter(usize),
    /// Rê chuột vào một app trong hàng nhóm đang bung.
    GroupAppEnter(String),
    GroupAppLeave,
    GroupPreviewEnter,
    GroupPreviewLeave,
    /// Kéo app trong hàng nhóm để đổi chỗ hoặc kéo ra ngoài để bỏ khỏi nhóm.
    GroupAppSort(u64, Sorted),
    /// Bỏ một app khỏi nhóm (dùng từ Cài đặt hoặc khi kéo ra khỏi hàng nhóm).
    GroupRemoveApp(usize, String),
    /// Mở tất cả app trong nhóm.
    GroupOpenAll(usize),
    /// Tách nhóm thành các app lẻ trên thanh.
    GroupUngroup(usize),
    /// Bắt đầu đổi tên nhóm trong menu.
    GroupRenameStart(usize),
    /// Đang gõ tên nhóm.
    GroupRenameType(String),
    /// Lưu tên nhóm đang gõ.
    GroupRenameSave,
    WindowClick(WindowId),
    WindowClose(WindowId),
    /// Switch to the workspace with this name.
    Workspace(String),
    /// Chuột đi trên hàng app, theo chiều ngang của màn hình. `None` khi rời đi.
    Dock(Option<i32>),
    DragApp(String),
    DragWindow(WindowId),
    DragAway,
    AppEnter(String),
    AppLeave,
    PreviewEnter,
    PreviewLeave,
    /// Nút Windows trên thanh.
    StartButton,
    Hot(Hot),

    /// Ô tìm vừa đổi.
    StartType(String),
    StartNav(Nav),
    StartGo(start::View),
    StartGrid(bool),
    /// `false` while the edge is still held. No size: back to the default, or to the saved one while held.
    StartSize(u16, u16, bool),
    StartLetter(char),
    /// Rê chuột vào một dòng kết quả hoặc một ô, `None` là rời đi.
    StartPick(Option<usize>),
    /// Bấm vào dòng kết quả.
    StartRun(usize),
    /// Mở hoặc đóng menu bấm phải của một app.
    StartMenu(Option<String>),
    StartPicture(start::Picture),
    StartPin(String, bool),
    /// Ẩn (`true`) hoặc hiện lại (`false`) một app khỏi Start.
    StartHide(String, bool),
    /// Kéo app ghim từ ô này sang ô kia.
    StartMove(usize, usize),
    StartSort(usize, Sorted),
    StartFolder(crate::start::Folder),
    AppOpen(String),
    AppVerb(String, Verb),
    RepoOpen(String, RepoIn),
    FileOpen(String),
    /// Take out a USB drive safely, by letter.
    Eject(String),
    FileReveal(String),

    /// Bấm vào thẻ cửa sổ trong Alt+Tab.
    SwitchHover(Option<WindowId>),
    SwitchClick(WindowId),
    SwitchDesktop,

    /// Mở cổng này trên trình duyệt.
    PortOpen(u16),
    /// Tắt tiến trình đang giữ cổng. Phải nhận hai lần trong 3 giây.
    PortKill(u16),
    ContainerRun(String, bool),
    /// Mở địa chỉ web: PR, trang GitHub, server.
    PluginPost(crate::widget::WidgetId, String),
    Url(String),
    /// Chép một đoạn chữ, rồi báo "Đã chép" trên pill.
    Copy(String),
    ClipCopy(u32),
    ClipDrop(u32),
    ClipClear,
    Clip(crate::coding::ClipDo),
    WallSet(String),
    WallRandom,
    WallUndo,
    /// Chọn ảnh từ máy.
    WallPick,
    Hook(Tool, bool),
    /// Mở cửa sổ đăng nhập của `gh`.
    GitHubLogin,
    Sweep(crate::sweep::Do),
    Sort(crate::sort::Do),
    Widget(widget::Do),
    Settings(settings::Do),

    /// Đang kéo file qua pill (`true`) hoặc rời đi (`false`).
    ShelfDrag(bool),
    /// Vừa thả danh sách đường dẫn file lên pill.
    ShelfDrop(Vec<String>),
    ShelfOpen(String),
    ShelfSelect { path: String, ctrl: bool, shift: bool },
    ShelfSelectAll,
    PreviewFile(String),
    ClosePreview,
    /// The pointer rests on the preview of this window, or on none.
    Peek(Option<WindowId>),
    TogglePreview,
    ShelfReveal(String),
    ShelfRemove(String),
    ShelfClear,
    /// Mở hoặc đóng menu chuột phải của một file trên Kệ file.
    ShelfMenu(Option<String>),

    Layout(crate::layout::Do),
    Chat(crate::ask::Do),
    Snap(snap::Do),
    Record(crate::record::Do),

    Set(Set),
    Awake(Awake),
    /// Do not disturb until then. `None` is until it is turned off.
    Quiet(Option<Unix>),
    /// Khởi động lại và tắt máy phải nhận hai lần trong 3 giây.
    Sys(Sys),
    Wifi(wifi::Do),
    Bt(crate::bluetooth::Do),

    /// Bấm vào cụm trạng thái, ngoài mũi tên và icon ghim.
    StatusClick,
    /// Đổi sang bàn phím kế tiếp của Windows, như `Win+Cách`.
    NextKeyboard,
    /// Số nấc cuộn, dương là lên.
    Scroll(i32),
    /// App under the pointer, steps, Ctrl, Shift, and whether a touchpad sent it.
    BarWheel(Option<String>, i32, bool, bool, bool),

    TrayClick(TrayId, TrayClick, Rect),
    /// Điều hướng bàn phím trong bảng biểu tượng khay.
    TrayNav(TrayNav),
    /// Tắt hẳn ứng dụng sở hữu biểu tượng khay. Phải nhận hai lần trong 3 giây.
    TrayHide(String, bool),
    TrayPlace(String, Option<bool>, i8),
    TrayKill(TrayId),
    /// Thả icon: `pinned` là thả lên thanh, `before` là icon đứng ngay sau chỗ thả.
    TrayDrop { id: TrayId, pinned: bool, before: Option<TrayId> },

    AppMedia(String, MediaKey),
    Media(MediaKey),
    /// Kéo tới chỗ này của bài đang phát, tính theo phần nghìn.
    Seek(u16),
    Lyric(crate::lyrics::LyricDo),
    /// Stop the music after a while or with this song.
    MusicTimer(crate::music_timer::Do),
    /// Chuột vào hoặc rời thanh tua.
    SeekNear(bool),
    TreePage(Option<String>),
    TreeAsk(Option<String>),
    TreeCancel,
    TreeConfirm,
    TreeCreate(String),
    AgentClick(String),
    NoticeClick(u32),
    NoticeButton(u32, usize),
    NoticeEdit(usize, String, bool),
    NoticeSelect(usize),
    /// Bỏ một thông báo mà không mở app của nó.
    NoticeClose(u32),
    NoticesRead,
    NoticesClear,
    /// Vào chế độ chọn trên trang Thông báo (không chọn dòng nào).
    NoticePickStart,
    /// Giữ một dòng: vào chế độ chọn và chọn dòng đó.
    NoticeHold(u32),
    /// Bật/tắt chọn một dòng trong chế độ chọn.
    NoticePick(u32),
    /// Chọn tất cả hoặc bỏ chọn hết.
    NoticePickAll,
    /// Đóng các dòng đang chọn.
    NoticesPickedClose,
    /// Đánh dấu đã đọc các dòng đang chọn.
    NoticesPickedRead,
    /// Thoát chế độ chọn.
    NoticePickEnd,
    FocusTodo(u32),
    FocusAnswer(bool),
    FocusBreaks,
    ForgetFocus,
    FocusSite(String),
    FocusApp(String, String),
    FocusResume(bool),
    CancelPowerTimer,
    StartTimer(TimerKind, u32),
    Prompt,
    StopTimer,
    TodoAdd(String),
    TodoToggle(u32),
    TodoRemove(u32),
    PinTodo(TodoPin),
    UnpinTodo,

    ZoneToggle(Zone),
    AutoClean(bool),
    /// Sign in to a tool whose usage cannot be read yet.
    QuotaSignIn(Tool),
    Clean,
    Procs(crate::procs::Do),
    TaskMgr(crate::taskmgr::Do),

    OpenConfig,
    OpenLicenses,
    ShowAllWindows,
    ShowTaskbar,
    Autostart(bool),
    CheckUpdate,
    InstallUpdate,
    /// Ask before [`Action::Quit`] in the panel, or take the question back.
    QuitAsk(bool),
    Quit,
    DrawerBody(crate::data::MonitorId, crate::data::Rect),
    DrawerAppHover(bool),
    DrawerReturn,
    DrawerPickWindow(crate::data::WindowId),
    DrawerOpenApp,
    DrawerRestack,
    AppPageSort(u64, Sorted),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawerRefuse {
    Unsupported,
    Recovery,
    Administrator,
    NotResizable,
    Gone,
    MaxPages,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Event(Event),
    Do(MonitorId, Action),
}

/// Vì sao hỏi hạn mức. Nguồn tự quyết có hỏi thật hay không theo giãn cách ở mục 7.1 của bản thiết kế.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    CardOpened,
    AgentFinished,
    ResetPassed,
    Idle,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    ReadMode(bool, Vec<WindowId>),
    PickPhoto(bool),
    LoadPhoto(u64, crate::photo::Source, usize, (u32,u32)),
    FocusRead(crate::focus::Probe, Vec<String>),
    FocusMinimize(crate::focus::Probe, String),
    Resize(snap::Source,snap::Preset),
    /// Hẹn gửi lại [`Event::Wake`] vào mốc này. Thay cho lần hẹn trước, `None` là huỷ.
    Wake(Option<Ms>),
    CheckDigestQuiet(Ms),
    Activate(WindowId),
    Minimize(WindowId),
    /// Show this window in full over the others, or stop that.
    Peek(Option<WindowId>),
    CloseWindow(WindowId),
    FocusWorkspace(String),
    /// Move the window in use to one of Pilune's own workspaces, counted from 0.
    SendToWorkspace(usize),
    LastWorkspace,
    Tile(crate::desks::Tile),
    /// Đóng mọi cửa sổ của một app.
    CloseApp(Vec<WindowId>),
    KeepOnTop(WindowId, bool),
    /// Hỏi `IsHungAppWindow` và quyền buộc tắt cho các cửa sổ của app đang mở menu.
    LoadAppTasks(String, Vec<WindowId>),
    RunAppTask(String, Vec<WindowId>, String),
    InspectAppMenu(String, Vec<WindowId>),
    /// Tắt các tiến trình đang giữ cửa sổ của app này.
    ForceKillApp(String, Vec<WindowId>),
    PickStartBackground,
    /// Mở hộp thoại chọn file icon cho app này.
    PickAppIcon(String),
    StartPicture(start::Picture),
    /// Mở app theo `AppEntry::id`. Đang chạy rồi thì mở thêm cửa sổ.
    Launch(String),
    /// Start của Windows, dùng khi `win_key` tắt.
    OpenStart,
    /// Đọc lại dự án và file gần đây.
    LoadStart,
    /// Nạp icon của các app này, trả về bằng [`Event::Icons`].
    LoadIcons(Vec<String>),
    /// Tìm file, trả về bằng [`Event::Files`] cùng số. Lần tìm mới thay cho lần cũ.
    FindFiles(u32, String),
    AppVerb(String, Verb),
    OpenRepo(String, RepoIn),
    OpenFile(String),
    /// Mở trang cài đặt hoặc công cụ Windows theo chỉ mục trong bảng hằng [`crate::windows_pages::PAGES`].
    OpenWindowsPage(usize),
    /// Mở địa chỉ web bằng trình duyệt mặc định.
    OpenUrl(String),
    /// Đổi những gì cần đọc cho nơi đang mở.
    Look(Look),
    /// Tắt tiến trình đang giữ cổng, chỉ khi nó vẫn đúng là tiến trình này.
    KillPort(u16, u32),
    ContainerRun(String, bool),
    Eject(String),
    /// Type it into the window that was in front. The clipboard stays as it is.
    TypeText(String),
    ClipCopy(u32),
    /// Chép (hoặc chữ trơn khi `plain`) rồi trả tiêu điểm và gửi `Ctrl+V` vào cửa sổ trước đó.
    ClipPaste { id: u32, plain: bool },
    /// Bật hoặc tắt ghim cho một mục chữ.
    ClipPin(u32),
    ClipDrop(Vec<u32>),
    /// Khôi phục mục vừa xoá trong vòng 5 giây.
    ClipUndo,
    /// Hết hạn hoàn tác: thả hẳn mục đã xoá khỏi RAM.
    ClipCommitDrop,
    /// Đọc nội dung đầy đủ của một mục để xem trước, trả lời bằng [`Event::ClipBody`].
    ClipRead(u32),
    ClipDrag(Vec<u32>),
    ClipClear,
    /// Đặt hình nền cho một màn hình.
    /// `None` là mọi màn hình.
    StartWall(StartWall),
    WallSet(Option<MonitorId>, String),
    WallRandom(Option<MonitorId>, WallTab),
    WallUndo(Option<MonitorId>),
    WallPick(Option<MonitorId>),
    Hook(Tool, bool),
    GitHubLogin,
    /// Đọc trang này của Control Center, `None` là thôi.
    WatchControl(Option<ControlPage>),
    Set(Set),
    /// Tiện ích đang nằm trên thanh, và tiện ích đang mở thẻ. Chỉ những cái này được đọc số liệu.
    Widgets(Vec<WidgetId>, Option<WidgetId>),
    Sweep(crate::sweep::Ask),
    Sort(crate::sort::Ask),
    Widget(widget::Ask),
    Settings(settings::Ask),
    Discord(crate::discord::Ask),
    /// Discord left the bar: shell should read the pointer and answer with [`Action::VoiceMoved`].
    VoiceFloat,
    PickBarFolder,
    CheckBarFolders(Vec<String>),
    ExploreFolder(String),
    ReadFolder(u64, String, std::sync::Arc<()>),
    ShelfAdd(Vec<String>),
    ShelfRemove(String),
    ShelfClear,
    ShelfRefresh,
    ShelfHidden,
    PreviewFile(u64, String),
    Layout(crate::layout::Ask),
    Chat(Option<crate::ask::Request>),
    Prompt,
    Snap(snap::Ask),
    Record(crate::record::Ask),
    /// Mở thư mục chứa file và chọn sẵn file đó.
    RevealFile(String),
    FetchLyrics(TrackKey),
    CancelLyrics,
    /// Tìm và tải bìa album động cho bài đang phát (`None` là huỷ yêu cầu đang chờ).
    FetchArtwork(Option<ArtKey>),
    /// Giữ máy và màn hình không tự ngủ.
    KeepAwake(bool),
    Sys(Sys),
    SetVolume(u8),
    WheelApp(String, Vec<WindowId>, i32),
    ChargeTime(u64),
    WheelLight(MonitorId, i32),
    NextKeyboard,
    TrayClick(TrayId, TrayClick, Rect),
    /// Tắt hẳn ứng dụng sở hữu biểu tượng khay: gửi đóng cửa sổ trước, 2 giây sau còn chạy thì tắt tiến trình.
    KillTray(TrayId),
    AppMedia(String, MediaKey),
    Media(MediaKey),
    /// Nhảy tới chỗ này của bài đang phát.
    Seek(Ms),
    /// Đọc mật khẩu của mạng Wi-Fi đang nối. Trả lời bằng [`Event::WifiKey`].
    WifiKey,
    /// Chép mã đăng nhập hoặc mật khẩu: không vào lịch sử clipboard. Trả lời bằng [`Event::Copied`].
    CopyText(String),
    /// Chép như bình thường, ví dụ kết quả phép tính.
    Copy(String),
    TreeCounts(Vec<String>),
    Trees(u64, Option<String>, TreeJob),
    OpenAgent(String),
    /// Mở app gửi thông báo rồi bỏ thông báo đó khỏi Windows.
    OpenNotice(u32),
    InvokeNotice(Box<Notice>, usize, Vec<String>),
    /// Bỏ thông báo khỏi Windows, `None` là bỏ hết.
    CloseNotice(Option<u32>),
    RefreshQuota(Why),
    /// Runs the sign-in of the tool itself, which opens the browser.
    QuotaSignIn(Tool),
    /// Bắt đầu đọc chi tiết cho ô này, `None` là thôi.
    WatchDetail(Option<Tab>),
    Procs(crate::procs::Ask),
    TaskMgr(crate::taskmgr::Ask),
    Clean(Vec<Zone>),
    /// Kêu một tiếng lúc hết giờ hẹn.
    Chime,
    Save(Box<Saved>),
    EditConfig(Edit),
    OpenConfig,
    OpenLicenses,
    ShowAllWindows,
    ShowTaskbar,
    SetAutostart(bool),
    CheckUpdate,
    InstallUpdate,
    DrawerDock(crate::data::WindowId),
    DrawerPlace {
        window: crate::data::WindowId,
        monitor: crate::data::MonitorId,
        rect: crate::data::Rect,
    },
    DrawerHide(crate::data::WindowId),
    DrawerRelease { window: crate::data::WindowId, at_cursor: bool },
    DrawerReleaseAll,
    Quit,
}
