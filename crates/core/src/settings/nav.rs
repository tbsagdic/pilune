//! Placement and reset ownership for the existing Settings destinations.
use super::Tab;
use crate::config::{Config, page::Field};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Overview,
    Bar,
    Panel,
    Appearance,
    Notifications,
    Windows,
    Time,
    Files,
    Ai,
    Plugins,
    System,
}
impl Category {
    pub const ALL: [Self; 11] = [
        Self::Overview,
        Self::Bar,
        Self::Panel,
        Self::Appearance,
        Self::Notifications,
        Self::Windows,
        Self::Time,
        Self::Files,
        Self::Ai,
        Self::Plugins,
        Self::System,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Overview => crate::t!("Tổng quan", "Overview"),
            Self::Bar => crate::t!("Thanh", "Bar"),
            Self::Panel => crate::t!("Pill và bảng chính", "Pill and panel"),
            Self::Appearance => crate::t!("Giao diện", "Appearance"),
            Self::Notifications => crate::t!("Thông báo và tập trung", "Notifications and focus"),
            Self::Windows => crate::t!("Start, cửa sổ và phím", "Start, windows and keys"),
            Self::Time => crate::t!("Lịch, giờ và thư", "Time, mail and weather"),
            Self::Files => crate::t!("Tệp và dọn máy", "Files and cleanup"),
            Self::Ai => crate::t!("AI và lập trình", "AI and coding"),
            Self::Plugins => crate::t!("Plugin và dịch vụ", "Plugins and services"),
            Self::System => crate::t!("Hệ thống", "System"),
        }
    }
    pub fn pages(self) -> impl Iterator<Item = Tab> {
        Tab::ALL_WITH_HELLO.into_iter().filter(move |tab| tab.page().category == self)
    }

    pub fn first(self) -> Tab {
        self.pages().next().expect("empty settings category")
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Area {
    Screen,
    Bar,
    Pill,
    Start,
    Apps,
    Clock,
    Panel,
    Windows,
    None,
    Desktop,
}

pub struct Page {
    pub category: Category,
    pub area: Area,
    pub icon: &'static str,
    pub name: fn() -> &'static str,
    pub about: fn() -> &'static str,
    pub parent: Option<Tab>,
    pub related: &'static [usize],
    pub fields: &'static [Field],
    pub changes: fn(&Config, &Config, &mut Vec<Field>),
}

// Compare typed fields only. Private data and bookkeeping never enter page resets.
macro_rules! pages {
    ($($tab:ident { $($name:ident: $value:expr,)* @fields $($section:ident { $($key:ident),+ })* }),+ $(,)?) => {
        pub const ALL_WITH_HELLO: [Self; 37] = [$(Self::$tab),+];
        pub const ALL: [Self; 36] = {
            let [Self::Hello, rest @ ..] = Self::ALL_WITH_HELLO else { panic!("Overview must be first") };
            rest
        };

        pub fn page(self) -> &'static Page {
            match self {
                $(Self::$tab => {
                    const PAGE: Page = Page {
                        $($name: $value,)*
                        fields: &[$($((stringify!($section), stringify!($key)),)+)*],
                        changes: |cfg, defaults, out| {
                            let _ = (&cfg, &defaults, &out);
                            $($(if cfg.$section.$key != defaults.$section.$key {
                                out.push((stringify!($section), stringify!($key)));
                            })+)*
                        },
                    };
                    &PAGE
                },)+
            }
        }
    };
}

impl Tab {
    pub fn name(self) -> &'static str {
        (self.page().name)()
    }
    pub fn about(self) -> &'static str {
        (self.page().about)()
    }

    pub fn path(self) -> String {
        let cat = self.page().category.name();
        let name = self.name();
        if cat == name { name.into() } else { format!("{cat} › {name}") }
    }

    pages! {
        Hello {
            category: Category::Overview, area: Area::Screen, icon: "k-w-sunrise",
            name: || crate::t!("Tổng quan", "Overview"),
            about: || crate::t!("Chỉnh nhanh các mục hay dùng, bản đồ màn hình và hoàn tác thay đổi gần đây", "Quick access to common settings, screen map and recent changes"),
            parent: None, related: &[],
            @fields
        },
        Bar {
            category: Category::Bar, area: Area::Bar, icon: "k-apps-list",
            name: || crate::t!("Vị trí và tự ẩn", "Position and hiding"),
            about: || crate::t!("Chọn cạnh màn hình, chỉnh cỡ, tự ẩn và thao tác chuột", "Choose a screen edge, size, auto-hide and mouse actions"),
            parent: None, related: &[181, 177, 58],
            @fields
            bar { app_alignment, auto_hide, background_opacity, desktop_corner, direct_status, double_click, fullscreen, gap, height, locked, middle_click, one_brightness, position, radius, reveal_delay, round_window_corners, shadow, side_gap, solid_maximized, slide, slider_numbers, touchpad_reverse, wheel, wheel_reverse, width }
        },
        Apps {
            category: Category::Bar, area: Area::Bar, icon: "k-apps-list",
            name: || crate::t!("Ứng dụng trên thanh", "Apps on the bar"),
            about: || crate::t!("Chỉnh cỡ biểu tượng, hiệu ứng phóng to, gộp cửa sổ và xem trước", "Adjust app icon size, hover zoom, window grouping and previews"),
            parent: None, related: &[184, 105, 89],
            @fields
            bar { icon_size, icon_spacing }
            dock { browser_profiles, click_minimizes, labels, magnify, middle_click_closes, peek, previews, split_windows,
                workspaces, workspace_source, workspace_keys, workspace_primary_only, workspace_other_screens, workspace_toggle, stage, stage_right, stage_desktop,
                workspace_names, workspace_keep, workspace_displays }
            tiling { enabled, gap, edge, edge_top, smart_edges, new_windows, center_floating, full_screen, border,
                border_width, cursor_jump, focus_follows_mouse, float_apps, ignore_apps, workspace_apps, keys }
            start { alt_tab_this_workspace }
            apps { hidden, icons }
        },
        Widgets {
            category: Category::Bar, area: Area::Bar, icon: "k-apps-list",
            name: || crate::t!("Tiện ích trên thanh", "Bar widgets"),
            about: || crate::t!("Thêm, bỏ và sắp xếp các cụm tiện ích hai bên thanh", "Add, remove and arrange widget clusters on the bar"),
            parent: None, related: &[44, 172, 183],
            @fields
            bar { left, left_edge, right, right_edge }
            machine { show, only_high, cpu_high, gpu_high, ram_high, disk_high }
            quota { show }
        },
        Status {
            category: Category::Bar, area: Area::Bar, icon: "k-apps-list",
            name: || crate::t!("Khay và trạng thái", "Status and tray"),
            about: || crate::t!("Chọn biểu tượng hiện ở góc phải và khôi phục biểu tượng khay đã ẩn", "Choose corner status icons and restore hidden tray icons"),
            parent: None, related: &[120, 102],
            @fields
            bar { hidden_status, status_order }
            tray { hidden }
        },
        Pill {
            category: Category::Panel, area: Area::Pill, icon: "k-clock-alarm",
            name: || crate::t!("Dáng và cách mở", "Shape and opening"),
            about: || crate::t!("Chọn dáng Pill nổi hoặc Notch, vị trí, cách mở bảng và lịch sử chép", "Choose floating Pill or Notch, position, how the panel opens and clipboard"),
            parent: None, related: &[1, 73, 99],
            @fields
            pill { alignment, edge, hide_after, open_by, panel_menu, reserve_space, reveal_for_music, shape, stay_for_music }
            clipboard { enabled }
        },
        Desktop {
            category: Category::Bar, area: Area::Desktop, icon: "f-desktop",
            name: || crate::t!("Màn hình nền", "Desktop"),
            about: || crate::t!("Đặt tiện ích ngay trên hình nền, ba cỡ", "Widgets right on your wallpaper, in three sizes"),
            parent: None, related: &[44],
            @fields
        },
        Tiles {
            category: Category::Panel, area: Area::Panel, icon: "k-clock-alarm",
            name: || crate::t!("Các ô trong bảng", "Panel tiles"),
            about: || crate::t!("Quản lý các trang và kéo thả ô tiện ích trong bảng chính", "Manage pages and arrange widget tiles inside the main panel"),
            parent: None, related: &[24, 172],
            @fields
            pill { lyrics_page_removed, pages, tiles }
        },
        Music {
            category: Category::Panel, area: Area::Pill, icon: "k-clock-alarm",
            name: || crate::t!("Nhạc và lời bài hát", "Music and lyrics"),
            about: || crate::t!("Bật lời bài hát chạy theo nhạc, bìa album động và nền theo nhạc", "Turn on synced lyrics, animated cover art and album background"),
            parent: None, related: &[40, 43, 189],
            @fields
            music { album_background, cover_quality, ignore_browser_previews, lyrics, lyrics_script, motion_cover, video_preview, videos_on_pill }
        },
        Look {
            category: Category::Appearance, area: Area::Screen, icon: "k-paint-brush",
            name: || crate::t!("Chủ đề và màu sắc", "Theme and colors"),
            about: || crate::t!("Chọn bộ chủ đề, màu nhấn, đổi màu theo ứng dụng và lưu chủ đề riêng", "Pick a theme, accent color, match active apps and save custom themes"),
            parent: None, related: &[58, 3, 71],
            @fields
            appearance { auto_dark, background_bottom, background_top, brightness, dark_from, dark_to, theme }
            color { accent, follow_app }
        },
        Glass {
            category: Category::Appearance, area: Area::Screen, icon: "k-paint-brush",
            name: || crate::t!("Kính mờ và khung", "Glass and borders"),
            about: || crate::t!("Chọn chất liệu kính mờ, chỉnh độ nhòe, độ bo góc và viền mảnh", "Choose frosted glass material, adjust blur, corner roundness and outline"),
            parent: None, related: &[3, 11, 49],
            @fields
            appearance { corners, glass, glass_blur, glass_saturation, glass_tint, material, thin_border }
        },
        Text {
            category: Category::Appearance, area: Area::Screen, icon: "k-paint-brush",
            name: || crate::t!("Cỡ chữ và chuyển động", "Text and motion"),
            about: || crate::t!("Đổi cỡ chữ, độ đậm chữ và tốc độ hiệu ứng chuyển động", "Adjust text and UI size, font weight and animation feel"),
            parent: None, related: &[175, 2, 14],
            @fields
            appearance { font_weight, motion, motion_speed, size }
        },
        Walls {
            category: Category::Appearance, area: Area::Desktop, icon: "k-paint-brush",
            name: || crate::t!("Hình nền", "Wallpaper"),
            about: || crate::t!("Đặt ảnh từ máy hoặc chọn trong kho hình nền cho từng màn hình", "Set a local picture or pick from the wallpaper gallery per display"),
            parent: None, related: &[49, 182],
            @fields
            wallpaper { folder }
        },
        Alerts {
            category: Category::Notifications, area: Area::Pill, icon: "f-alert",
            name: || crate::t!("Thông báo", "Notifications"),
            about: || crate::t!("Chỉnh cách hiện tin báo trên Pill, thời gian hiện và chặn ứng dụng làm phiền", "Control how alerts appear on the Pill, duration and muted apps"),
            parent: None, related: &[185, 159, 100],
            @fields
            pill { download_notices, hide_banners, hold_fullscreen, ignored_apps, lock_keys, notice_icon, notice_pop, notice_seconds }
        },
        Focus {
            category: Category::Notifications, area: Area::Windows, icon: "f-alert",
            name: || crate::t!("Tập trung và thời gian dùng", "Focus and screen time"),
            about: || crate::t!("Chọn trang web, ứng dụng cần chặn khi tập trung và theo dõi giờ dùng máy", "Block distracting websites and apps during focus and track PC time"),
            parent: None, related: &[76],
            @fields
            screen_time { enabled }
            coding_time { apps, enabled }
        },
        Start {
            category: Category::Windows, area: Area::Start, icon: "i-windows11",
            name: || crate::t!("Menu Start và tìm kiếm", "Start and search"),
            about: || crate::t!("Bật Start của Pilune, chọn công cụ tìm kiếm web và thư mục dự án", "Use Pilune Start, pick a default web search engine and project folders"),
            parent: None, related: &[98, 97, 115],
            @fields
            start { background, phone_link, hidden, pinned_only, project_folders, search_engines, web_search, win_key, from_button }
        },
        Switch {
            category: Category::Windows, area: Area::Windows, icon: "i-windows11",
            name: || crate::t!("Chuyển cửa sổ (Alt+Tab)", "Window switcher (Alt+Tab)"),
            about: || crate::t!("Đổi kiểu hiển thị, kích cỡ và màn hình của bảng chuyển cửa sổ Alt+Tab", "Customize style, size and display scope of the Alt+Tab window switcher"),
            parent: None, related: &[19, 18],
            @fields
            start { alt_tab, alt_tab_delay, alt_tab_dim, alt_tab_hints, alt_tab_size, alt_tab_stays, alt_tab_style, alt_tab_this_screen, alt_tab_titles }
        },
        Keys {
            category: Category::Windows, area: Area::None, icon: "i-windows11",
            name: || crate::t!("Phím tắt", "Keyboard shortcuts"),
            about: || crate::t!("Bật tắt các tổ hợp phím mở nhanh bảng của Pilune và chặn phím Win khi chơi game", "Toggle global shortcuts for Pilune panels and block Win key in games"),
            parent: None, related: &[83, 109, 113],
            @fields
            touchpad { enabled, three_horizontal, three_up, three_down, three_tap, four_horizontal, four_up, four_down, four_tap }
            keys { alt_space, block_win_in_games, ctrl_shift_esc, volume, win_a, win_b, win_n, win_s, win_v, win_x }
        },
        Capture {
            category: Category::Windows, area: Area::Screen, icon: "i-windows11",
            name: || crate::t!("Chụp và quay màn hình", "Screenshots and recording"),
            about: || crate::t!("Chọn công cụ chụp, phím tắt, âm thanh khi quay và thư mục lưu", "Choose the capture tool, shortcuts, sound in recordings and save folders"),
            parent: None, related: &[42],
            @fields
            screenshot { auto_name, folder, include_settings, print_screen, shortcut, tool }
            record { countdown, folder, fps, microphone, pointer, shortcut, sound }
        },
        Terminal {
            category: Category::Windows, area: Area::Windows, icon: "i-windows11",
            name: || crate::t!("Terminal nhanh", "Quick terminal"),
            about: || crate::t!("Chỉnh phím mở nhanh, trình dòng lệnh, phông chữ và chiều cao khung Terminal", "Configure shortcut, shell, font and height for the drop-down Terminal"),
            parent: None, related: &[88, 169, 178],
            @fields
            terminal { admin, enabled, font, font_size, height, shell, shortcut }
            start { terminal }
        },
        Clock {
            category: Category::Time, area: Area::Bar, icon: "k-calendar",
            name: || crate::t!("Đồng hồ và giờ thế giới", "Clock and world time"),
            about: || crate::t!("Đổi cách hiện giờ, ngày trên thanh và thêm thành phố vào giờ thế giới", "Format the bar clock and date, and add cities to the world clock"),
            parent: None, related: &[33, 127],
            @fields
            clock { date, pattern, seconds, twelve_hour, two_lines, weekday }
            world_clock { places }
        },
        Calendar {
            category: Category::Time, area: Area::Panel, icon: "k-calendar",
            name: || crate::t!("Lịch và nhắc hẹn", "Calendar and reminders"),
            about: || crate::t!("Bật lịch âm, chuông nhắc họp, nối lịch ngoài và nhắc hạn gói đăng ký", "Show lunar dates, meeting reminders, external calendars and renewals"),
            parent: None, related: &[123, 74],
            @fields
            calendar { mode, secondary_on_bar, chime, early_reminder, final_reminder, lunar, jalali, week_start }
        },
        Mail {
            category: Category::Time, area: Area::Bar, icon: "k-calendar",
            name: || crate::t!("Hòm thư", "Mail"),
            about: || crate::t!("Kết nối và quản lý các tài khoản email để xem thư mới trên thanh", "Connect and manage email accounts to check unread mail from the bar"),
            parent: None, related: &[24],
            @fields
        },
        Weather {
            category: Category::Time, area: Area::Panel, icon: "k-calendar",
            name: || crate::t!("Thời tiết và tin tức", "Weather and news"),
            about: || crate::t!("Chọn thành phố xem thời tiết và quản lý danh sách nguồn đọc tin RSS", "Choose your weather city and manage RSS or Atom news feeds"),
            parent: None, related: &[24, 44],
            @fields
            weather { latitude, longitude, place, auto_location }
            news { sources }
        },
        Memory {
            category: Category::Files, area: Area::None, icon: "k-document-text",
            name: || crate::t!("Dọn rác và RAM", "Clean up PC and RAM"),
            about: || crate::t!("Quét file rác, tự động giải phóng RAM khi đầy và chọn vùng bỏ qua", "Scan junk files, auto-clean high RAM usage and exclude folders or apps"),
            parent: None, related: &[178, 179, 189],
            @fields
            cleanup { ignored, project_days }
            ram { auto, excluded, zones }
        },
        Sort {
            category: Category::Files, area: Area::Panel, icon: "k-document-text",
            name: || crate::t!("Sắp xếp file", "Sort files"),
            about: || crate::t!("Chọn thư mục và đặt luật tự động phân loại file vào đúng nơi", "Pick folders and set rules to automatically organize files"),
            parent: None, related: &[154, 137],
            @fields
        },
        Downloads {
            category: Category::Files, area: Area::Pill, icon: "k-document-text",
            name: || crate::t!("Tải xuống", "Downloads"),
            about: || crate::t!("Chọn thư mục lưu file tải bằng Pilune và trình hỗ trợ tải ngoài", "Choose where Pilune saves downloaded files and external downloaders"),
            parent: None, related: &[75, 150],
            @fields
            downloads { folder, use_hyperdownload }
        },
        Ai {
            category: Category::Ai, area: Area::Bar, icon: "k-bot-sparkle",
            name: || crate::t!("Hạn mức AI và agent", "AI usage and agents"),
            about: || crate::t!("Chọn nguồn đọc hạn mức AI và bật báo tin khi agent làm xong hoặc chờ duyệt", "Choose AI quota sources and get notified when coding agents finish"),
            parent: None, related: &[26, 160],
            @fields
            quota { command_code, cursor, antigravity_app }
            t3code { enabled }
        },
        Chat {
            category: Category::Ai, area: Area::Panel, icon: "k-bot-sparkle",
            name: || crate::t!("Hỏi AI", "Ask AI"),
            about: || crate::t!("Bật khung trò chuyện nhanh với AI, chọn phím tắt và nguồn trả lời", "Enable quick Ask AI chat, set its shortcut and pick a provider"),
            parent: None, related: &[156],
            @fields
            chat { address, api, enabled, model, claude_model, codex_model, cursor_model, command_code_model, mcp_profile, provider, shortcut, read_files, use_web, codex_web, edit_files, run_commands, folder }
        },
        Developer {
            category: Category::Ai, area: Area::Bar, icon: "k-bot-sparkle",
            name: || crate::t!("GitHub, server và lệnh dev", "GitHub, servers and dev tools"),
            about: || crate::t!("Kết nối GitHub, theo dõi địa chỉ server, thêm lệnh nhanh và cổng dev", "Connect GitHub, monitor server URLs, add quick commands and dev ports"),
            parent: None, related: &[88, 81, 172],
            @fields
            github { enabled }
            sites { server }
            quick_commands { commands }
            dev_ports { extra }
        },
        Plugins {
            category: Category::Plugins, area: Area::Bar, icon: "k-puzzle-piece",
            name: || crate::t!("Plugin và dịch vụ", "Plugins and services"),
            about: || crate::t!("Gắn thêm dịch vụ web, bán hàng, tiền số và công cụ riêng lên thanh hoặc bảng", "Connect web, store, finance and custom plugins to the bar or panel"),
            parent: None, related: &[24, 44],
            @fields
            pill { steam_downloads, epic_downloads, cs2, league, rustcord }
        },
        Language {
            category: Category::System, area: Area::Screen, icon: "k-settings",
            name: || crate::t!("Ngôn ngữ", "Language"),
            about: || crate::t!("Chọn ngôn ngữ hiển thị cho toàn bộ giao diện Pilune", "Choose the display language for Pilune"),
            parent: None, related: &[27, 123, 65],
            @fields
            appearance { language }
        },
        Startup {
            category: Category::System, area: Area::Bar, icon: "k-settings",
            name: || crate::t!("Khởi động và Windows", "Startup and Windows"),
            about: || crate::t!("Chạy cùng Windows, ẩn hoặc hiện taskbar gốc, cấp quyền quản trị và thoát", "Start with Windows, hide or restore Windows taskbar, admin rights and exit"),
            parent: None, related: &[83, 104, 140],
            @fields
            ram { quiet_windows }
        },
        Displays {
            category: Category::System, area: Area::Bar, icon: "k-settings",
            name: || crate::t!("Màn hình", "Displays"),
            about: || crate::t!("Chọn màn hình hiện thanh Pilune, tiện ích, ứng dụng và thông báo", "Choose which displays show the bar, widgets, open apps and notifications"),
            parent: None, related: &[1, 92, 70],
            @fields
            bar { apps_per_screen, follow_display, hidden_clusters, hidden_screens, notices_on, other_screens, screen_edges, screen_corners }
        },
        Privacy {
            category: Category::System, area: Area::None, icon: "k-settings",
            name: || crate::t!("Riêng tư và dữ liệu", "Privacy and data"),
            about: || crate::t!("Xem các kết nối mạng đang hoạt động và xoá lịch sử hoặc bộ nhớ đệm trên máy", "Review active network connections and clear local history or caches"),
            parent: None, related: &[193, 80],
            @fields
            task_manager { history }
            screenshot { hide_pilune }
        },
        Backup {
            category: Category::System, area: Area::None, icon: "k-settings",
            name: || crate::t!("Sao lưu và đặt lại", "Backup and reset"),
            about: || crate::t!("Xuất hoặc nhập file cấu hình để chuyển máy, mở config.toml và đặt lại từ đầu", "Export or import settings for another PC, open config.toml or reset all"),
            parent: None, related: &[57, 188],
            @fields
        },
        About {
            category: Category::System, area: Area::None, icon: "k-settings",
            name: || crate::t!("Cập nhật và giới thiệu", "Updates and about"),
            about: || crate::t!("Kiểm tra bản cập nhật mới, chép thông tin báo lỗi và xem giấy phép mã nguồn mở", "Check for updates, copy bug report details and view open source credits"),
            parent: None, related: &[176, 190, 193],
            @fields
            updates { auto }
        },
    }
}
