//! Stable row numbers follow the approved placement inventory.
use super::Tab;
pub struct Row {
    pub tab: Tab,
    pub title: fn() -> &'static str,
    pub terms: &'static [&'static str],
    pub advanced: bool,
}
pub static ROWS: &[Row] = &[
    Row { tab: Tab::Bar, title: || crate::t!("Vị trí thanh", "Bar position"), terms: &["Vị trí thanh", "Bar position", "trái", "phải", "left", "right", "thanh dọc", "vertical bar"], advanced: false }, // 1
    Row { tab: Tab::Bar, title: || crate::t!("Chiều cao thanh", "Bar height"), terms: &["Chiều cao thanh", "Bar height"], advanced: false }, // 2
    Row { tab: Tab::Bar, title: || crate::t!("Độ đục nền thanh", "Bar background opacity"), terms: &["Độ đục nền thanh", "Bar background opacity", "transparent", "trong suot"], advanced: false }, // 3
    Row { tab: Tab::Bar, title: || crate::t!("Tự ẩn thanh", "Auto-hide bar"), terms: &["Tự ẩn thanh", "Auto-hide bar", "an thanh", "hide bar", "tu an thanh"], advanced: false }, // 4
    Row { tab: Tab::Bar, title: || crate::t!("Khi có ứng dụng toàn màn hình", "When an app is fullscreen"), terms: &["Khi có ứng dụng toàn màn hình", "When an app is fullscreen", "Khi app toàn màn hình", "Fullscreen apps"], advanced: false }, // 5
    Row { tab: Tab::Bar, title: || crate::t!("Lăn chuột chỉnh âm lượng", "Scroll for volume"), terms: &["Lăn chuột chỉnh âm lượng", "Scroll for volume"], advanced: false }, // 6
    Row { tab: Tab::Bar, title: || crate::t!("Bấm đôi vào chỗ trống", "Double-click empty space"), terms: &["Bấm đôi vào chỗ trống", "Double-click empty space"], advanced: false }, // 7
    Row { tab: Tab::Bar, title: || crate::t!("Bấm chuột giữa vào chỗ trống", "Middle-click empty space"), terms: &["Bấm chuột giữa vào chỗ trống", "Middle-click empty space", "Bấm giữa vào chỗ trống"], advanced: false }, // 8
    Row { tab: Tab::Bar, title: || crate::t!("Bấm góc phải để hiện màn hình nền", "Right corner shows desktop"), terms: &["Bấm góc phải để hiện màn hình nền", "Right corner shows desktop", "Góc phải hiện desktop"], advanced: false }, // 9
    Row { tab: Tab::Bar, title: super::spacing_name, terms: &["Độ rộng giãn cách", "Spacing", "Khoảng hở tới mép", "Edge gap", "hai bên", "side gap"], advanced: false }, // 10
    Row { tab: Tab::Bar, title: || crate::t!("Độ đậm bóng", "Shadow"), terms: &["Độ đậm bóng", "Shadow"], advanced: true }, // 11
    Row { tab: Tab::Bar, title: || crate::t!("Tốc độ trượt", "Slide speed"), terms: &["Tốc độ trượt", "Slide speed"], advanced: true }, // 12
    Row { tab: Tab::Bar, title: || crate::t!("Chờ trước khi hiện", "Show delay"), terms: &["Chờ trước khi hiện", "Show delay"], advanced: true }, // 13
    Row { tab: Tab::Apps, title: || crate::t!("Cỡ biểu tượng ứng dụng", "App icon size"), terms: &["Cỡ biểu tượng ứng dụng", "App icon size"], advanced: false }, // 14
    Row { tab: Tab::Apps, title: || crate::t!("Khoảng cách biểu tượng", "Icon spacing"), terms: &["Khoảng cách biểu tượng", "Icon spacing"], advanced: false }, // 15
    Row { tab: Tab::Apps, title: || crate::t!("Phóng to biểu tượng khi trỏ chuột", "Magnify icons on hover"), terms: &["Phóng to biểu tượng khi trỏ chuột", "Magnify icons on hover", "Icon phóng to theo chuột", "stop icons growing"], advanced: false }, // 16
    Row { tab: Tab::Apps, title: || crate::t!("Hiện tên cạnh ứng dụng đang mở", "Label open apps"), terms: &["Hiện tên cạnh ứng dụng đang mở", "Label open apps", "Tên cạnh icon app đang mở"], advanced: false }, // 17
    Row { tab: Tab::Apps, title: || crate::t!("Tách riêng từng cửa sổ trên thanh", "Separate icon for each window"), terms: &["Tách riêng từng cửa sổ trên thanh", "Separate icon for each window", "Không gộp cửa sổ", "Separate windows"], advanced: false }, // 18
    Row { tab: Tab::Apps, title: || crate::t!("Xem trước cửa sổ", "Window previews"), terms: &["Xem trước cửa sổ", "Window previews"], advanced: false }, // 19
    Row { tab: Tab::Apps, title: || crate::t!("Bấm chuột giữa vào biểu tượng", "Middle-click icon"), terms: &["Bấm chuột giữa vào biểu tượng", "Middle-click icon", "Bấm giữa trên icon"], advanced: false }, // 20
    Row { tab: Tab::Apps, title: || crate::t!("Tách nhóm", "Ungroup"), terms: &["Tách nhóm", "Ungroup"], advanced: false }, // 21
    Row { tab: Tab::Apps, title: || crate::t!("Ứng dụng đã ẩn khỏi thanh", "Apps hidden from bar"), terms: &["Ứng dụng đã ẩn khỏi thanh", "Apps hidden from bar", "App đang ẩn (Hiện lại)", "Hidden apps (Restore)"], advanced: false }, // 22
    Row { tab: Tab::Apps, title: || crate::t!("Ứng dụng đã đổi biểu tượng", "Custom app icons"), terms: &["Ứng dụng đã đổi biểu tượng", "Custom app icons", "App đã đổi icon (Về icon gốc)", "Custom icons (Reset icon)"], advanced: true }, // 23
    Row { tab: Tab::Widgets, title: || crate::t!("Kho tiện ích", "Widget gallery"), terms: &["Kho tiện ích", "Widget gallery", "Sắp xếp cụm trên thanh & Kho tiện ích", "Bar layout model & Widget gallery"], advanced: false }, // 24
    Row { tab: Tab::Widgets, title: || crate::t!("Số liệu trên cụm Máy tính", "Computer cluster stats"), terms: &["Số liệu trên cụm Máy tính", "Computer cluster stats", "Số liệu trên cụm Máy tính (CPU, GPU, RAM, Ổ đĩa)", "Computer cluster stats (CPU, GPU, RAM, Disk)", "CPU, GPU, RAM, Ổ đĩa", "CPU, GPU, RAM, Disk"], advanced: false }, // 25
    Row { tab: Tab::Widgets, title: || crate::t!("Công cụ trên cụm Hạn mức", "Quota cluster tools"), terms: &["Công cụ trên cụm Hạn mức", "Quota cluster tools", "Claude, Codex, Antigravity, Cursor, Command Code, OpenCode"], advanced: false }, // 26
    Row { tab: Tab::Status, title: || crate::t!("Bộ gõ", "Input"), terms: &["Bộ gõ", "Input"], advanced: false }, // 27
    Row { tab: Tab::Status, title: || crate::t!("Wi-Fi", "Wi-Fi"), terms: &["Wi-Fi", "Wi-Fi"], advanced: false }, // 28
    Row { tab: Tab::Status, title: || crate::t!("Loa", "Sound"), terms: &["Loa", "Sound"], advanced: false }, // 29
    Row { tab: Tab::Status, title: || crate::t!("Pin", "Battery"), terms: &["Pin", "Battery"], advanced: false }, // 30
    Row { tab: Tab::Status, title: || crate::t!("Phần trăm pin", "Battery percent"), terms: &["Phần trăm pin", "Battery percent", "phần trăm pin"], advanced: false }, // 31
    Row { tab: Tab::Status, title: || crate::t!("Ngày", "Date"), terms: &["Ngày", "Date"], advanced: false }, // 32
    Row { tab: Tab::Status, title: || crate::t!("Giờ", "Time"), terms: &["Giờ", "Time"], advanced: false }, // 33
    Row { tab: Tab::Status, title: || crate::t!("Mũi tên mở khay ứng dụng nền", "Hidden icons arrow"), terms: &["Mũi tên mở khay ứng dụng nền", "Hidden icons arrow", "Mũi tên khay", "Tray arrow"], advanced: false }, // 34
    Row { tab: Tab::Status, title: || crate::t!("Biểu tượng đã ẩn khỏi khay", "Hidden tray icons"), terms: &["Biểu tượng đã ẩn khỏi khay", "Hidden tray icons", "Biểu tượng đã ẩn khỏi khay (Hiện lại)", "Hidden tray icons (Restore)"], advanced: false }, // 35
    Row { tab: Tab::Pill, title: || crate::t!("Dáng Pill / Notch", "Pill / Notch shape"), terms: &["Dáng Pill / Notch", "Pill / Notch shape", "Dáng của pill", "Pill shape", "viên thuốc", "dynamic island", "notch", "chỉnh notch", "tai tho"], advanced: false }, // 36
    Row { tab: Tab::Pill, title: || crate::t!("Vị trí pill", "Pill position"), terms: &["Vị trí pill", "Pill position"], advanced: false }, // 37
    Row { tab: Tab::Pill, title: || crate::t!("Mở bảng chính khi", "Open panel on"), terms: &["Mở bảng chính khi", "Open panel on"], advanced: false }, // 38
    Row { tab: Tab::Pill, title: || crate::t!("Khi pill nằm khác mép với thanh", "Pill on opposite edge"), terms: &["Khi pill nằm khác mép với thanh", "Pill on opposite edge"], advanced: false }, // 39
    Row { tab: Tab::Pill, title: || crate::t!("Hiện pill khi phát nội dung", "Show pill during playback"), terms: &["Luôn hiện khi đang phát nhạc", "Keep visible while music plays", "media", "video", "playback"], advanced: false }, // 40
    Row { tab: Tab::Pill, title: || crate::t!("Có tin mới thì hiện trong", "Show new alerts for"), terms: &["Có tin mới thì hiện trong", "Show new alerts for"], advanced: false }, // 41
    Row { tab: Tab::Pill, title: || crate::t!("Lịch sử chép", "Clipboard history"), terms: &["Lịch sử chép", "Clipboard history", "Lịch sử chép (Kho tạm)", "Kho tạm", "Clipboard", "clipboard history"], advanced: false }, // 42
    Row { tab: Tab::Tiles, title: || crate::t!("Các trang của bảng", "Panel pages"), terms: &["Các trang của bảng", "Panel pages", "Quản lý các trang của bảng (+ Lời bài hát)", "Panel pages (+ Lyrics)", "+ Thêm trang, + Lời bài hát, Đổi tên, Xoá", "+ Add page, + Lyrics, Rename, Delete"], advanced: false }, // 43
    Row { tab: Tab::Tiles, title: || crate::t!("Sắp xếp ô trong bảng", "Arrange panel tiles"), terms: &["Sắp xếp ô trong bảng", "Arrange panel tiles", "Kéo thả các ô trong bảng chính", "Arrange tiles in panel", "Chưa có trong pill & Bỏ khỏi pill", "Outside pill & Remove from pill"], advanced: false }, // 44
    Row { tab: Tab::Music, title: || crate::t!("Hiện lời bài hát chạy theo nhạc", "Synced lyrics on the pill"), terms: &["Hiện lời bài hát chạy theo nhạc", "Synced lyrics on the pill", "Lời bài hát", "Lyrics", "tat nhac", "tat loi", "turn off music", "tắt lời bài hát"], advanced: false }, // 45
    Row { tab: Tab::Music, title: || crate::t!("Bìa album động", "Animated art"), terms: &["Bìa album động", "Animated art"], advanced: false }, // 46
    Row { tab: Tab::Music, title: || crate::t!("Bìa album làm nền", "Album background"), terms: &["Bìa album làm nền", "Album background"], advanced: false }, // 47
    Row { tab: Tab::Music, title: || crate::t!("Độ nét bìa album động", "Animated art quality"), terms: &["Độ nét bìa album động", "Animated art quality", "Độ nét", "Quality"], advanced: true }, // 48
    Row { tab: Tab::Look, title: || crate::t!("Bộ chủ đề có sẵn", "Preset themes"), terms: &["Bộ chủ đề có sẵn", "Preset themes", "Chủ đề & Xem thêm {N} chủ đề (Kho chủ đề)", "Theme & Browse {N} themes (Theme gallery)"], advanced: false }, // 49
    Row { tab: Tab::Look, title: || crate::t!("Đổi màu thanh theo ứng dụng đang mở", "Match active app"), terms: &["Đổi màu thanh theo ứng dụng đang mở", "Match active app", "Đổi màu theo ứng dụng"], advanced: false }, // 50
    Row { tab: Tab::Look, title: || crate::t!("Màu nhấn", "Accent"), terms: &["Màu nhấn", "Accent"], advanced: false }, // 51
    Row { tab: Tab::Look, title: || crate::t!("Lưu chủ đề hiện tại", "Save current theme"), terms: &["Lưu chủ đề hiện tại", "Save current theme"], advanced: false }, // 52
    Row { tab: Tab::Look, title: || crate::t!("Mã màu nhấn riêng", "Custom accent"), terms: &["Mã màu nhấn riêng", "Custom accent"], advanced: true }, // 53
    Row { tab: Tab::Look, title: || crate::t!("Màu nền trên", "Top color"), terms: &["Màu nền trên", "Top color"], advanced: true }, // 54
    Row { tab: Tab::Look, title: || crate::t!("Màu nền dưới", "Bottom color"), terms: &["Màu nền dưới", "Bottom color"], advanced: true }, // 55
    Row { tab: Tab::Look, title: || crate::t!("Màu nền đã chỉnh riêng", "Custom background"), terms: &["Màu nền đã chỉnh riêng", "Custom background"], advanced: true }, // 56
    Row { tab: Tab::Look, title: || crate::t!("Chia sẻ chủ đề", "Share theme"), terms: &["Chia sẻ chủ đề", "Share theme"], advanced: true }, // 57
    Row { tab: Tab::Glass, title: || crate::t!("Chất liệu nền", "Background"), terms: &["Chất liệu nền", "Background", "kính mờ", "kính", "frosted glass"], advanced: false }, // 58
    Row { tab: Tab::Glass, title: || crate::t!("Tuỳ chỉnh kính", "Adjust glass"), terms: &["Tuỳ chỉnh kính", "Adjust glass"], advanced: false }, // 59
    Row { tab: Tab::Glass, title: || crate::t!("Độ nhòe kính mờ", "Glass blur"), terms: &["Độ nhòe kính mờ", "Glass blur", "Độ mờ", "Blur"], advanced: false }, // 60
    Row { tab: Tab::Glass, title: || crate::t!("Độ phủ màu kính", "Glass tint"), terms: &["Độ phủ màu kính", "Glass tint"], advanced: false }, // 61
    Row { tab: Tab::Glass, title: || crate::t!("Độ rực màu trên kính", "Glass color intensity"), terms: &["Độ rực màu trên kính", "Glass color intensity", "Độ đậm màu", "Tint"], advanced: false }, // 62
    Row { tab: Tab::Glass, title: || crate::t!("Bo góc", "Corners"), terms: &["Bo góc", "Corners"], advanced: false }, // 63
    Row { tab: Tab::Glass, title: || crate::t!("Viền mảnh", "Outline"), terms: &["Viền mảnh", "Outline"], advanced: false }, // 64
    Row { tab: Tab::Text, title: || crate::t!("Cỡ chữ và giao diện", "Text and UI size"), terms: &["Cỡ chữ và giao diện", "Text and UI size", "Cỡ giao diện", "UI size", "to chu", "font size", "bigger text", "chu to"], advanced: false }, // 65
    Row { tab: Tab::Text, title: || crate::t!("Độ đậm chữ", "Text weight"), terms: &["Độ đậm chữ", "Text weight"], advanced: false }, // 66
    Row { tab: Tab::Text, title: || crate::t!("Kiểu chuyển động", "Motion style"), terms: &["Kiểu chuyển động", "Motion style"], advanced: false }, // 67
    Row { tab: Tab::Text, title: || crate::t!("Tốc độ chuyển động", "Motion speed"), terms: &["Tốc độ chuyển động", "Motion speed", "Tốc độ", "Speed"], advanced: false }, // 68
    Row { tab: Tab::Text, title: || crate::t!("Xem thử chuyển động", "Preview motion"), terms: &["Xem thử chuyển động", "Preview motion", "Xem thử", "Preview"], advanced: false }, // 69
    Row { tab: Tab::Walls, title: || crate::t!("Chọn màn hình nhận ảnh", "Target display"), terms: &["Chọn màn hình nhận ảnh", "Target display", "Ảnh trên máy", "Your own picture"], advanced: false }, // 70
    Row { tab: Tab::Walls, title: || crate::t!("Kho hình nền", "Wallpaper gallery"), terms: &["Kho hình nền", "Wallpaper gallery", "Gallery"], advanced: false }, // 71
    Row { tab: Tab::Walls, title: || crate::t!("Thư mục ảnh của tôi", "My pictures folder"), terms: &["Thư mục ảnh của tôi", "My pictures folder"], advanced: false }, // 72
    Row { tab: Tab::Alerts, title: || crate::t!("Chỉ hiện thông báo trên pill", "Notifications on the pill only"), terms: &["Chỉ hiện thông báo trên pill", "Notifications on the pill only", "thong bao", "notifications"], advanced: false }, // 73
    Row { tab: Tab::Alerts, title: || crate::t!("Thời gian hiện tin trên pill", "Pill alert duration"), terms: &["Thời gian hiện tin trên pill", "Pill alert duration"], advanced: false }, // 74
    Row { tab: Tab::Alerts, title: || crate::t!("Báo tải file trên pill", "Downloads on pill"), terms: &["Báo tải file trên pill", "Downloads on pill"], advanced: false }, // 75
    Row { tab: Tab::Alerts, title: || crate::t!("Ứng dụng không hiện thông báo", "Muted apps"), terms: &["Ứng dụng không hiện thông báo", "Muted apps", "Chặn ứng dụng", "Mute app", "chan app", "mute app", "chan thong bao", "tat thong bao zalo"], advanced: false }, // 76
    Row { tab: Tab::Focus, title: || crate::t!("Trang web chặn khi tập trung", "Websites blocked during focus"), terms: &["Trang web chặn khi tập trung", "Websites blocked during focus", "Thêm trang web", "Add website", "chặn facebook"], advanced: false }, // 77
    Row { tab: Tab::Focus, title: || crate::t!("Ứng dụng chặn khi tập trung", "Apps blocked during focus"), terms: &["Ứng dụng chặn khi tập trung", "Apps blocked during focus", "App đang mở hoặc đã cài", "Open or installed apps"], advanced: false }, // 78
    Row { tab: Tab::Focus, title: || crate::t!("Lịch sử tập trung", "Focus history"), terms: &["Lịch sử tập trung", "Focus history"], advanced: false }, // 79
    Row { tab: Tab::Focus, title: || crate::t!("Đếm thời gian dùng máy", "Track PC use"), terms: &["Đếm thời gian dùng máy", "Track PC use"], advanced: false }, // 80
    Row { tab: Tab::Focus, title: || crate::t!("Đếm thời gian code", "Track coding time"), terms: &["Đếm thời gian code", "Track coding time"], advanced: true }, // 81
    Row { tab: Tab::Focus, title: || crate::t!("Ứng dụng tính thêm vào giờ code", "Extra coding apps"), terms: &["Ứng dụng tính thêm vào giờ code", "Extra coding apps", "Tính thêm app", "Add app"], advanced: true }, // 82
    Row { tab: Tab::Start, title: || crate::t!("Phím Windows mở Start của Pilune", "Win key opens Pilune Start"), terms: &["Phím Windows mở Start của Pilune", "Win key opens Pilune Start", "Start (Win)"], advanced: false }, // 83
    Row { tab: Tab::Start, title: || crate::t!("Chỉ hiện ứng dụng đã ghim trên Start", "Pinned apps only"), terms: &["Chỉ hiện ứng dụng đã ghim trên Start", "Pinned apps only", "Chỉ hiện app đã ghim"], advanced: false }, // 84
    Row { tab: Tab::Start, title: || crate::t!("Ứng dụng đã ẩn khỏi Start", "Apps hidden from Start"), terms: &["Ứng dụng đã ẩn khỏi Start", "Apps hidden from Start", "App đã ẩn (Hiện lại)", "Hidden apps (Restore)"], advanced: false }, // 85
    Row { tab: Tab::Start, title: || crate::t!("Công cụ tìm kiếm web", "Search engines"), terms: &["Công cụ tìm kiếm web", "Search engines", "Công cụ tìm kiếm web (Google, Bing, Cốc Cốc…)", "Đặt mặc định (!g, !b, !ddg, !cc, !q, !k) & Thêm công cụ", "Set default & Add engine"], advanced: true }, // 86
    Row { tab: Tab::Start, title: || crate::t!("Địa chỉ tìm kiếm tự nhập", "Custom search URL"), terms: &["Địa chỉ tìm kiếm tự nhập", "Custom search URL", "Địa chỉ tìm kiếm tự nhập ({})", "Custom search URL ({})", "Trang tìm khác", "Other search URL"], advanced: true }, // 87
    Row { tab: Tab::Start, title: || crate::t!("Thư mục dự án", "Project folders"), terms: &["Thư mục dự án", "Project folders", "Thêm thư mục", "Add folder"], advanced: true }, // 88
    Row { tab: Tab::Switch, title: || crate::t!("Dùng bảng chuyển cửa sổ Alt+Tab của Pilune", "Use Pilune Alt+Tab window switcher"), terms: &["Dùng bảng chuyển cửa sổ Alt+Tab của Pilune", "Use Pilune Alt+Tab window switcher", "Chuyển cửa sổ (Alt+Tab)", "Switch windows (Alt+Tab)", "alt tab", "alt+tab"], advanced: false }, // 89
    Row { tab: Tab::Switch, title: || crate::t!("Kiểu Alt+Tab", "Alt+Tab style"), terms: &["Kiểu Alt+Tab", "Alt+Tab style", "xem truoc", "preview", "alt tab preview"], advanced: false }, // 90
    Row { tab: Tab::Switch, title: || crate::t!("Cỡ Alt+Tab", "Alt+Tab size"), terms: &["Cỡ Alt+Tab", "Alt+Tab size"], advanced: false }, // 91
    Row { tab: Tab::Switch, title: || crate::t!("Cửa sổ trong Alt+Tab", "Alt+Tab windows"), terms: &["Cửa sổ trong Alt+Tab", "Alt+Tab windows"], advanced: false }, // 92
    Row { tab: Tab::Switch, title: || crate::t!("Làm mờ nền phía sau Alt+Tab", "Dim unselected windows"), terms: &["Làm mờ nền phía sau Alt+Tab", "Dim unselected windows", "Làm mờ cửa sổ chưa chọn"], advanced: true }, // 93
    Row { tab: Tab::Switch, title: || crate::t!("Tiêu đề dưới ảnh xem trước", "Titles under previews"), terms: &["Tiêu đề dưới ảnh xem trước", "Titles under previews"], advanced: true }, // 94
    Row { tab: Tab::Switch, title: || crate::t!("Gợi ý phím tắt", "Keyboard hints"), terms: &["Gợi ý phím tắt", "Keyboard hints"], advanced: true }, // 95
    Row { tab: Tab::Switch, title: || crate::t!("Chờ trước khi hiện Alt+Tab", "Alt+Tab delay"), terms: &["Chờ trước khi hiện Alt+Tab", "Alt+Tab delay"], advanced: true }, // 96
    Row { tab: Tab::Keys, title: || crate::t!("Tắt phím Win khi chơi game", "Disable Win in games"), terms: &["Tắt phím Win khi chơi game", "Disable Win in games", "disable win key in game"], advanced: false }, // 97
    Row { tab: Tab::Keys, title: || crate::t!("Tìm kiếm (Win+S)", "Search (Win+S)"), terms: &["Tìm kiếm (Win+S)", "Search (Win+S)"], advanced: false }, // 98
    Row { tab: Tab::Keys, title: || crate::t!("Lịch sử chép (Win+V)", "Clipboard (Win+V)"), terms: &["Lịch sử chép (Win+V)", "Clipboard (Win+V)", "Kho tạm (Win+V)"], advanced: false }, // 99
    Row { tab: Tab::Keys, title: || crate::t!("Thông báo (Win+N)", "Notifications (Win+N)"), terms: &["Thông báo (Win+N)", "Notifications (Win+N)"], advanced: false }, // 100
    Row { tab: Tab::Keys, title: || crate::t!("Bảng điều khiển nhanh (Win+A)", "Quick settings (Win+A)"), terms: &["Bảng điều khiển nhanh (Win+A)", "Quick settings (Win+A)", "Control Center (Win+A)"], advanced: false }, // 101
    Row { tab: Tab::Keys, title: || crate::t!("Khay hệ thống (Win+B)", "System tray (Win+B)"), terms: &["Khay hệ thống (Win+B)", "System tray (Win+B)"], advanced: false }, // 102
    Row { tab: Tab::Keys, title: || crate::t!("Menu công cụ hệ thống (Win+X)", "System tools menu (Win+X)"), terms: &["Menu công cụ hệ thống (Win+X)", "System tools menu (Win+X)", "Menu nhanh (Win+X)", "Quick menu (Win+X)"], advanced: false }, // 103
    Row { tab: Tab::Keys, title: || crate::t!("Trình quản lý tác vụ (Ctrl+Shift+Esc)", "Task manager (Ctrl+Shift+Esc)"), terms: &["Trình quản lý tác vụ (Ctrl+Shift+Esc)", "Task manager (Ctrl+Shift+Esc)"], advanced: false }, // 104
    Row { tab: Tab::Keys, title: || crate::t!("Mở ứng dụng trên thanh (Win+1…9)", "Bar apps (Win+1…9)"), terms: &["Mở ứng dụng trên thanh (Win+1…9)", "Bar apps (Win+1…9)", "App trên thanh (Win+1…9)"], advanced: false }, // 105
    Row { tab: Tab::Keys, title: || crate::t!("Phím âm lượng hiện trên pill", "Volume keys on pill"), terms: &["Phím âm lượng hiện trên pill", "Volume keys on pill"], advanced: false }, // 106
    Row { tab: Tab::Capture, title: || crate::t!("Công cụ chụp màn hình", "Capture tool"), terms: &["Công cụ chụp màn hình", "Capture tool", "Công cụ chụp", "chup man hinh"], advanced: false }, // 107
    Row { tab: Tab::Capture, title: || crate::t!("Nhấn Print Screen để chụp bằng Pilune", "Print Screen opens Pilune"), terms: &["Nhấn Print Screen để chụp bằng Pilune", "Print Screen opens Pilune", "Phím Print Screen mở Pilune", "print screen"], advanced: false }, // 108
    Row { tab: Tab::Capture, title: || crate::t!("Phím tắt chụp màn hình", "Screenshot shortcut"), terms: &["Phím tắt chụp màn hình", "Screenshot shortcut", "Phím tắt riêng", "Custom shortcut", "Win+Shift+S"], advanced: false }, // 109
    Row { tab: Tab::Capture, title: || crate::t!("Thư mục lưu ảnh", "Save folder"), terms: &["Thư mục lưu ảnh", "Save folder"], advanced: false }, // 110
    Row { tab: Tab::Capture, title: || crate::t!("Tự đặt tên ảnh theo nội dung", "Name screenshots automatically"), terms: &["Tự đặt tên ảnh theo nội dung", "Name screenshots automatically"], advanced: true }, // 111
    Row { tab: Tab::Terminal, title: || crate::t!("Terminal nhanh", "Quick terminal"), terms: &["Terminal nhanh", "Quick terminal"], advanced: false }, // 112
    Row { tab: Tab::Terminal, title: || crate::t!("Phím mở Terminal", "Terminal shortcut"), terms: &["Phím mở Terminal", "Terminal shortcut"], advanced: false }, // 113
    Row { tab: Tab::Terminal, title: || crate::t!("Trình dòng lệnh", "Shell"), terms: &["Trình dòng lệnh", "Shell"], advanced: false }, // 114
    Row { tab: Tab::Terminal, title: || crate::t!("Mở terminal từ Start và Dự án bằng", "Open terminal from Start and Projects in"), terms: &["Mở terminal từ Start và Dự án bằng", "Open terminal from Start and Projects in", "Dự án và Start", "Projects and Start"], advanced: false }, // 115
    Row { tab: Tab::Terminal, title: || crate::t!("Luôn mở bằng quyền quản trị", "Always open as administrator"), terms: &["Luôn mở bằng quyền quản trị", "Always open as administrator"], advanced: true }, // 116
    Row { tab: Tab::Terminal, title: || crate::t!("Chiều cao khung Terminal", "Terminal height"), terms: &["Chiều cao khung Terminal", "Terminal height", "Chiều cao", "Height"], advanced: true }, // 117
    Row { tab: Tab::Terminal, title: || crate::t!("Phông chữ", "Font"), terms: &["Phông chữ", "Font"], advanced: true }, // 118
    Row { tab: Tab::Terminal, title: || crate::t!("Cỡ chữ", "Font size"), terms: &["Cỡ chữ", "Font size"], advanced: true }, // 119
    Row { tab: Tab::Clock, title: || crate::t!("Định dạng 12 giờ", "12-hour"), terms: &["Định dạng 12 giờ", "12-hour", "Định dạng 12 giờ (SA / CH)", "Dùng 12 giờ"], advanced: false }, // 120
    Row { tab: Tab::Clock, title: || crate::t!("Hiện giây", "Seconds"), terms: &["Hiện giây", "Seconds"], advanced: false }, // 121
    Row { tab: Tab::Clock, title: || crate::t!("Hiện thứ", "Weekday"), terms: &["Hiện thứ", "Weekday"], advanced: false }, // 122
    Row { tab: Tab::Clock, title: || crate::t!("Cách viết ngày", "Date format"), terms: &["Cách viết ngày", "Date format"], advanced: false }, // 123
    Row { tab: Tab::Clock, title: || crate::t!("Xếp giờ ở trên, ngày ở dưới", "Two lines"), terms: &["Xếp giờ ở trên, ngày ở dưới", "Two lines", "Hai dòng"], advanced: false }, // 124
    Row { tab: Tab::Clock, title: || crate::t!("Giờ thế giới", "World clock"), terms: &["Giờ thế giới", "World clock", "Giờ thế giới (Thêm thành phố)", "World clock (Add city)", "Thêm thành phố", "Add city"], advanced: false }, // 125
    Row { tab: Tab::Clock, title: || crate::t!("Mẫu ngày riêng", "Custom date"), terms: &["Mẫu ngày riêng", "Custom date"], advanced: true }, // 126
    Row { tab: Tab::Calendar, title: || crate::t!("Ngày âm lịch", "Lunar date"), terms: &["Ngày âm lịch", "Lunar date", "am lich"], advanced: false }, // 127
    Row { tab: Tab::Calendar, title: || crate::t!("Ngày bắt đầu tuần", "Week starts"), terms: &["Ngày bắt đầu tuần", "Week starts", "Đầu tuần", "Saturday", "Thứ Bảy"], advanced: false }, // 128
    Row { tab: Tab::Calendar, title: || crate::t!("Chuông nhắc họp", "Meeting chime"), terms: &["Chuông nhắc họp", "Meeting chime"], advanced: false }, // 129
    Row { tab: Tab::Calendar, title: || crate::t!("Nhắc trước (phút)", "First reminder (min)"), terms: &["Nhắc trước (phút)", "First reminder (min)"], advanced: false }, // 130
    Row { tab: Tab::Calendar, title: || crate::t!("Nhắc lần hai (phút)", "Second reminder (min)"), terms: &["Nhắc lần hai (phút)", "Second reminder (min)"], advanced: false }, // 131
    Row { tab: Tab::Calendar, title: || crate::t!("Nối lịch Google, Outlook hoặc iCal", "Add calendar"), terms: &["Nối lịch Google, Outlook hoặc iCal", "Add calendar", "Nối thêm lịch", "google calendar", "google lich", "lịch google"], advanced: false }, // 132
    Row { tab: Tab::Calendar, title: || crate::t!("Nhắc hạn gói đăng ký", "Subscription renewals"), terms: &["Nhắc hạn gói đăng ký", "Subscription renewals", "Gói đăng ký", "Subscriptions"], advanced: false }, // 133
    Row { tab: Tab::Mail, title: || crate::t!("Tài khoản thư", "Mail accounts"), terms: &["Tài khoản thư", "Mail accounts", "Danh sách hòm thư & Trình thêm hòm thư", "Mailboxes & Add mailbox", "Thêm hòm thư", "Add mailbox", "thêm gmail"], advanced: false }, // 134
    Row { tab: Tab::Weather, title: || crate::t!("Thành phố xem thời tiết", "Weather city"), terms: &["Thành phố xem thời tiết", "Weather city", "Nơi xem thời tiết", "Weather location", "Automatic location", "Vị trí tự động", "Otomatik konum"], advanced: false }, // 135
    Row { tab: Tab::Weather, title: || crate::t!("Tin tức", "News"), terms: &["Tin tức", "News", "Nguồn đọc tin (RSS / Atom)", "News feeds (RSS / Atom)", "Nguồn tin", "Thêm trang", "Add feed"], advanced: false }, // 136
    Row { tab: Tab::Memory, title: || crate::t!("Quét file rác", "Scan junk"), terms: &["Quét file rác", "Scan junk"], advanced: false }, // 137
    Row { tab: Tab::Memory, title: || crate::t!("Dự án coi là lâu không đụng", "Inactive projects"), terms: &["Dự án coi là lâu không đụng", "Inactive projects"], advanced: false }, // 138
    Row { tab: Tab::Memory, title: || crate::t!("Không dọn các thư mục này", "Exclude these folders"), terms: &["Không dọn các thư mục này", "Exclude these folders", "Thêm thư mục", "Add folder"], advanced: false }, // 139
    Row { tab: Tab::Memory, title: || crate::t!("Tự dọn khi RAM vượt 90%", "Auto-clean above 90% RAM"), terms: &["Tự dọn khi RAM vượt 90%", "Auto-clean above 90% RAM"], advanced: false }, // 140
    Row { tab: Tab::Memory, title: || crate::t!("Bộ nhớ của app chạy nền", "Background app memory"), terms: &["Bộ nhớ của app chạy nền", "Background app memory"], advanced: true }, // 141
    Row { tab: Tab::Memory, title: || crate::t!("Bộ đệm file của Windows", "Windows file cache"), terms: &["Bộ đệm file của Windows", "Windows file cache"], advanced: true }, // 142
    Row { tab: Tab::Memory, title: || crate::t!("File đang chờ ghi", "Pending writes"), terms: &["File đang chờ ghi", "Pending writes"], advanced: true }, // 143
    Row { tab: Tab::Memory, title: || crate::t!("Danh sách chờ, phần ít dùng", "Low-priority standby list"), terms: &["Danh sách chờ, phần ít dùng", "Low-priority standby list"], advanced: true }, // 144
    Row { tab: Tab::Memory, title: || crate::t!("Bộ đệm registry", "Registry cache"), terms: &["Bộ đệm registry", "Registry cache"], advanced: true }, // 145
    Row { tab: Tab::Memory, title: || crate::t!("Gộp các trang trùng nhau", "Combine duplicate pages"), terms: &["Gộp các trang trùng nhau", "Combine duplicate pages"], advanced: true }, // 146
    Row { tab: Tab::Memory, title: || crate::t!("Toàn bộ danh sách chờ", "Entire standby list"), terms: &["Toàn bộ danh sách chờ", "Entire standby list"], advanced: true }, // 147
    Row { tab: Tab::Memory, title: || crate::t!("Danh sách đã sửa", "Modified list"), terms: &["Danh sách đã sửa", "Modified list"], advanced: true }, // 148
    Row { tab: Tab::Memory, title: || crate::t!("Không đụng tới các app này", "Exclude these apps"), terms: &["Không đụng tới các app này", "Exclude these apps", "Thêm app", "Add app"], advanced: true }, // 149
    Row { tab: Tab::Sort, title: || crate::t!("Thư mục cần sắp xếp", "Folders to sort"), terms: &["Thư mục cần sắp xếp", "Folders to sort", "Thêm thư mục (+)", "Add folder (+)"], advanced: false }, // 150
    Row { tab: Tab::Sort, title: || crate::t!("File nào vào đâu", "What goes where"), terms: &["File nào vào đâu", "What goes where", "Luật sắp xếp", "Sorting rules", "Luật mới", "New rule", "sort downloads folder"], advanced: false }, // 151
    Row { tab: Tab::Sort, title: || crate::t!("Cách xếp", "How to sort"), terms: &["Cách xếp", "How to sort", "Theo loại", "By type", "Theo tháng", "By month", "Bộ luật có sẵn", "Rule presets"], advanced: false }, // 152
    Row { tab: Tab::Sort, title: || crate::t!("Bỏ qua mẫu tên file", "Skip file patterns"), terms: &["Bỏ qua mẫu tên file", "Skip file patterns", "Bỏ qua các mẫu tên file (ví dụ *.bak)", "Skip file patterns (e.g. *.bak)", "Không đụng tới", "Exclude"], advanced: false }, // 153
    Row { tab: Tab::Downloads, title: || crate::t!("Thư mục lưu file tải bằng Pilune", "Pilune download folder"), terms: &["Thư mục lưu file tải bằng Pilune", "Pilune download folder"], advanced: false }, // 154
    Row { tab: Tab::Downloads, title: || crate::t!("Tải qua hyperdownload", "Use hyperdownload"), terms: &["Tải qua hyperdownload", "Use hyperdownload"], advanced: true }, // 155
    Row { tab: Tab::Ai, title: || crate::t!("Lấy số liệu AI từ T3 Code", "Get AI usage from T3 Code"), terms: &["Lấy số liệu AI từ T3 Code", "Get AI usage from T3 Code", "Ứng dụng AI trên máy này", "AI apps on this PC", "Claude, ChatGPT, Codex, Antigravity"], advanced: false }, // 156
    Row { tab: Tab::Ai, title: || crate::t!("Hạn mức Cursor", "Cursor usage"), terms: &["Hạn mức Cursor", "Cursor usage", "hạn mức cursor"], advanced: false }, // 157
    Row { tab: Tab::Ai, title: || crate::t!("Hạn mức Command Code", "Command Code usage"), terms: &["Hạn mức Command Code", "Command Code usage", "command code"], advanced: false }, // 158
    Row { tab: Tab::Ai, title: || crate::t!("Báo khi agent xong hoặc chờ duyệt", "Agent done or needs approval"), terms: &["Báo khi agent xong hoặc chờ duyệt", "Agent done or needs approval", "Công tắc báo tin cho từng công cụ agent", "Per-agent notification switches"], advanced: false }, // 159
    Row { tab: Tab::Chat, title: || crate::t!("Bật khung Hỏi AI", "Enable Ask AI chat"), terms: &["Bật khung Hỏi AI", "Enable Ask AI chat", "Trò chuyện", "Chat"], advanced: false }, // 160
    Row { tab: Tab::Chat, title: || crate::t!("Phím tắt mở Hỏi AI", "Ask AI shortcut"), terms: &["Phím tắt mở Hỏi AI", "Ask AI shortcut", "Phím tắt", "Shortcuts"], advanced: false }, // 161
    Row { tab: Tab::Chat, title: || crate::t!("Nguồn trả lời AI", "AI provider"), terms: &["Nguồn trả lời AI", "AI provider", "Nguồn", "Provider"], advanced: false }, // 162
    Row { tab: Tab::Chat, title: || crate::t!("Kiểu API", "API type"), terms: &["Kiểu API", "API type"], advanced: false }, // 163
    Row { tab: Tab::Chat, title: || crate::t!("Địa chỉ máy chủ API", "API endpoint URL"), terms: &["Địa chỉ máy chủ API", "API endpoint URL", "Địa chỉ máy chủ API (HTTPS)", "API endpoint URL (HTTPS)", "Địa chỉ", "URL"], advanced: false }, // 164
    Row { tab: Tab::Chat, title: || crate::t!("Model", "Model"), terms: &["Model", "Model", "Claude Code", "Codex", "mô hình"], advanced: false }, // 165
    Row { tab: Tab::Chat, title: || crate::t!("Khoá API", "API key"), terms: &["Khoá API", "API key"], advanced: false }, // 166
    Row { tab: Tab::Developer, title: || crate::t!("Kết nối GitHub", "GitHub integration"), terms: &["Kết nối GitHub", "GitHub integration", "Kết nối GitHub (qua lệnh gh)", "GitHub integration (via gh)", "GitHub"], advanced: false }, // 167
    Row { tab: Tab::Developer, title: || crate::t!("Server cần theo dõi", "Servers to monitor"), terms: &["Server cần theo dõi", "Servers to monitor", "Thêm server", "Add server"], advanced: false }, // 168
    Row { tab: Tab::Developer, title: || crate::t!("Lệnh nhanh cho dự án", "Project quick commands"), terms: &["Lệnh nhanh cho dự án", "Project quick commands", "Thêm lệnh", "Add command"], advanced: false }, // 169
    Row { tab: Tab::Developer, title: || crate::t!("Cổng dev hiện thêm", "More dev ports"), terms: &["Cổng dev hiện thêm", "More dev ports", "Thêm chương trình", "Add program"], advanced: true }, // 170
    Row { tab: Tab::Plugins, title: || crate::t!("Thư mục plugin", "Plugins folder"), terms: &["Thư mục plugin", "Plugins folder", "Mở thư mục plugin & Đọc lại", "Open plugins folder & Reload"], advanced: false }, // 171
    Row { tab: Tab::Plugins, title: || crate::t!("Danh sách plugin", "Plugin list"), terms: &["Danh sách plugin", "Plugin list", "Của bạn & Các nhóm plugin có sẵn", "Yours & Bundled plugin groups"], advanced: false }, // 172
    Row { tab: Tab::Plugins, title: || crate::t!("Đăng nhập và kiểm tra", "Sign in and check"), terms: &["Đăng nhập và kiểm tra", "Sign in and check", "Đăng nhập {name}", "Dùng phiên {tool} / Kiểm tra / Sign in / Use session / Check"], advanced: false }, // 173
    Row { tab: Tab::Plugins, title: || crate::t!("Vị trí hiển thị plugin", "Plugin placement"), terms: &["Vị trí hiển thị plugin", "Plugin placement", "Hiện trên thanh & Hiện trong pill", "Show on bar & Show in pill"], advanced: false }, // 174
    Row { tab: Tab::Language, title: || crate::t!("Ngôn ngữ", "Language"), terms: &["Ngôn ngữ", "Language", "language", "ngon ngu", "doi ngon ngu", "tiếng anh"], advanced: false }, // 175
    Row { tab: Tab::Startup, title: || crate::t!("Chạy cùng Windows", "Start with Windows"), terms: &["Chạy cùng Windows", "Start with Windows", "khởi động cùng windows"], advanced: false }, // 176
    Row { tab: Tab::Startup, title: || crate::t!("Thanh tác vụ gốc của Windows", "Windows taskbar"), terms: &["Thanh tác vụ gốc của Windows", "Windows taskbar", "Taskbar của Windows", "hai thanh taskbar"], advanced: false }, // 177
    Row { tab: Tab::Startup, title: || crate::t!("Quyền quản trị", "Administrator rights"), terms: &["Quyền quản trị", "Administrator rights"], advanced: false }, // 178
    Row { tab: Tab::Startup, title: || crate::t!("Cho phần Windows đã thay nằm im", "Pause replaced Windows tools"), terms: &["Cho phần Windows đã thay nằm im", "Pause replaced Windows tools"], advanced: true }, // 179
    Row { tab: Tab::Startup, title: || crate::t!("Thoát Pilune", "Exit Pilune"), terms: &["Thoát Pilune", "Exit Pilune"], advanced: false }, // 180
    Row { tab: Tab::Displays, title: || crate::t!("Hiện thanh trên", "Show the bar on"), terms: &["Hiện thanh trên", "Show the bar on", "Hiện thanh Pilune trên màn hình phụ", "Show on other displays", "Chỉ màn hình phụ", "màn hình phụ", "second monitor only", "secondary monitor", "main display only"], advanced: false }, // 181
    Row { tab: Tab::Displays, title: || crate::t!("Sơ đồ màn hình", "Display map"), terms: &["Sơ đồ màn hình", "Display map", "Màn hình {N} có thanh", "Bar on display {N}"], advanced: false }, // 182
    Row { tab: Tab::Displays, title: || crate::t!("Tiện ích hiện trên màn hình đang chọn", "Widgets shown on selected display"), terms: &["Tiện ích hiện trên màn hình đang chọn", "Widgets shown on selected display", "{cluster_name}"], advanced: false }, // 183
    Row { tab: Tab::Displays, title: || crate::t!("Mỗi màn hình chỉ hiện ứng dụng đang mở ở đó", "Only show apps on this display"), terms: &["Mỗi màn hình chỉ hiện ứng dụng đang mở ở đó", "Only show apps on this display", "Chỉ hiện app có cửa sổ ở màn hình này"], advanced: false }, // 184
    Row { tab: Tab::Displays, title: || crate::t!("Hiện thông báo trên màn hình", "Show notifications on display"), terms: &["Hiện thông báo trên màn hình", "Show notifications on display", "Thông báo", "Notifications"], advanced: false }, // 185
    Row { tab: Tab::Privacy, title: || crate::t!("Các kết nối mạng đang hoạt động", "Active network connections"), terms: &["Các kết nối mạng đang hoạt động", "Active network connections", "Đang gửi ra mạng", "Network activity"], advanced: false }, // 186
    Row { tab: Tab::Privacy, title: || crate::t!("Ghi lịch sử tác vụ", "Record task history"), terms: &["Ghi lịch sử tác vụ", "Record task history"], advanced: false }, // 187
    Row { tab: Tab::Privacy, title: || crate::t!("Xoá lịch sử tác vụ", "Clear task history"), terms: &["Xoá lịch sử tác vụ", "Clear task history"], advanced: false }, // 188
    Row { tab: Tab::Privacy, title: || crate::t!("Bộ nhớ đệm bìa động", "Animated art cache"), terms: &["Bộ nhớ đệm bìa động", "Animated art cache", "Bộ nhớ đệm bìa động (Xoá bộ nhớ đệm)", "Animated art cache (Clear cache)"], advanced: false }, // 189
    Row { tab: Tab::Backup, title: || crate::t!("Xuất cấu hình", "Export settings"), terms: &["Xuất cấu hình", "Export settings", "backup settings"], advanced: false }, // 190
    Row { tab: Tab::Backup, title: || crate::t!("Nhập cấu hình", "Import settings"), terms: &["Nhập cấu hình", "Import settings"], advanced: false }, // 191
    Row { tab: Tab::Backup, title: || crate::t!("File cấu hình", "Config file"), terms: &["File cấu hình", "Config file", "Mở file cấu hình (config.toml)", "Open config file (config.toml)"], advanced: true }, // 192
    Row { tab: Tab::Backup, title: || crate::t!("Đặt lại từ đầu", "Reset settings"), terms: &["Đặt lại từ đầu", "Reset settings", "dat lai tu dau"], advanced: false }, // 193
    Row { tab: Tab::About, title: || crate::t!("Kiểm tra cập nhật", "Check for updates"), terms: &["Kiểm tra cập nhật", "Check for updates", "Kiểm tra và cài cập nhật", "Check for and install updates", "Pilune {version} (Tìm bản mới", "Cập nhật ngay) / Pilune {version} (Check for updates / Update now)"], advanced: false }, // 194
    Row { tab: Tab::About, title: || crate::t!("Tự cập nhật", "Update automatically"), terms: &["Tự cập nhật", "Update automatically"], advanced: false }, // 195
    Row { tab: Tab::About, title: || crate::t!("Báo lỗi", "Bug report"), terms: &["Báo lỗi", "Bug report", "Báo lỗi (Chép thông tin báo lỗi)", "Bug report (Copy bug report details)"], advanced: false }, // 196
    Row { tab: Tab::About, title: || crate::t!("Mã nguồn mở đã dùng", "Open source credits"), terms: &["Mã nguồn mở đã dùng", "Open source credits", "Pilune & Mã nguồn mở đã dùng", "Pilune & Open source credits"], advanced: false }, // 197
    Row { tab: Tab::Bar, title: || crate::t!("Chiều rộng thanh", "Bar width"), terms: &["Chiều rộng thanh", "Bar width", "thanh dọc", "sidebar width"], advanced: false }, // 198
    Row { tab: Tab::Bar, title: || crate::t!("Vị trí ứng dụng", "App alignment"), terms: &["Vị trí ứng dụng", "App alignment", "căn giữa", "center apps"], advanced: false }, // 199
    Row { tab: Tab::Displays, title: || crate::t!("Vị trí thanh", "Bar position"), terms: &["Vị trí từng màn hình", "Bar position per display"], advanced: false }, // 200
    Row { tab: Tab::Chat, title: || crate::t!("Đọc tệp", "Read files"), terms: &["Đọc tệp", "Read files", "Claude Code"], advanced: false }, // 201
    Row { tab: Tab::Chat, title: || crate::t!("Dùng web", "Use the web"), terms: &["Dùng web", "Use the web", "Claude Code"], advanced: false }, // 202
    Row { tab: Tab::Chat, title: || crate::t!("Sửa tệp", "Edit files"), terms: &["Sửa tệp", "Edit files", "Claude Code"], advanced: false }, // 203
    Row { tab: Tab::Chat, title: || crate::t!("Chạy lệnh", "Run commands"), terms: &["Chạy lệnh", "Run commands", "Claude Code"], advanced: false }, // 204
    Row { tab: Tab::Chat, title: || crate::t!("Thư mục làm việc", "Working folder"), terms: &["Thư mục làm việc", "Working folder", "Claude Code"], advanced: false }, // 205
    Row { tab: Tab::Chat, title: || crate::t!("Hồ sơ máy chủ MCP", "MCP server profile"), terms: &["MCP", "Hồ sơ máy chủ MCP", "MCP server profile"], advanced: false }, // 206
    Row { tab: Tab::Look, title: || crate::t!("Sáng tối", "Brightness"), terms: &["Sáng tối", "Brightness", "giao diện sáng", "chế độ tối", "light theme", "dark theme"], advanced: false }, // 207
    Row { tab: Tab::Calendar, title: || crate::t!("Hệ lịch", "Calendar system"), terms: &["Hệ lịch", "Calendar system", "Gregorian", "Jalali", "Persian", "Solar Hijri", "Jalali date", "Ba Tư", "Celali", "Şemsi Hicri", "Dương lịch", "Hijri", "Islamic", "Hồi giáo", "Umm al-Qura", "Hicri"], advanced: false }, // 208
    Row { tab: Tab::Capture, title: || crate::t!("Chụp cả cửa sổ Cài đặt Pilune", "Include Pilune settings in screenshots"), terms: &["Chụp cả cửa sổ Cài đặt Pilune", "Include Pilune settings in screenshots"], advanced: false }, // 209
    Row { tab: Tab::Music, title: || crate::t!("Chữ hiển thị lời bài hát", "Lyrics script"), terms: &["Chữ hiển thị lời bài hát", "Lyrics script", "Phiên âm", "Romanized", "Romanization", "Original", "Both"], advanced: false }, // 210
    Row { tab: Tab::Bar, title: || crate::t!("Độ bo góc", "Corner radius"), terms: &["Độ bo góc", "Corner radius", "bo góc thanh", "round bar"], advanced: false }, // 211
    Row { tab: Tab::Alerts, title: || crate::t!("Gom vào một icon trên thanh", "Collect behind a bar icon"), terms: &["Gom vào một icon trên thanh", "Collect behind a bar icon", "chuông", "bell"], advanced: false }, // 212
    Row { tab: Tab::Alerts, title: || crate::t!("Tự hiện thông báo mới", "Show new ones briefly"), terms: &["Tự hiện thông báo mới", "Show new ones briefly"], advanced: false }, // 213
    Row { tab: Tab::Pill, title: || crate::t!("Người trong phòng thoại Discord", "Discord voice channel"), terms: &["Người trong phòng thoại Discord", "Discord voice channel", "Discord voice", "phong thoai discord"], advanced: false }, // 214
    Row { tab: Tab::Look, title: || crate::t!("Tự đổi sáng tối", "Automatic dark mode"), terms: &["Tự đổi sáng tối", "Automatic dark mode", "lịch nền tối", "dark mode schedule", "sunset"], advanced: false }, // 215
    Row { tab: Tab::Alerts, title: || crate::t!("Báo Caps Lock trên pill", "Caps Lock on pill"), terms: &["Báo Caps Lock trên pill", "Caps Lock on pill", "Num Lock"], advanced: false }, // 216
    Row { tab: Tab::Alerts, title: || crate::t!("Giữ thông báo khi toàn màn hình", "Hold notifications in fullscreen apps"), terms: &["Giữ thông báo khi toàn màn hình", "Hold notifications in fullscreen apps", "tóm tắt", "summary"], advanced: false }, // 217
    Row { tab: Tab::Apps, title: || crate::t!("Bấm app có nhiều cửa sổ", "Click an app with several windows"), terms: &["Bấm app có nhiều cửa sổ", "Click an app with several windows", "thu nhỏ", "minimize", "restore"], advanced: false }, // 218
    Row { tab: Tab::Pill, title: || crate::t!("Căn pill", "Pill alignment"), terms: &["Căn pill", "Pill alignment", "align pill"], advanced: false }, // 219
    Row { tab: Tab::Desktop, title: || crate::t!("Kéo tiện ích đến mọi nơi", "Drag widgets anywhere"), terms: &["Kéo tiện ích đến mọi nơi", "Drag widgets anywhere", "desktop widgets", "Drag widgets to the desktop", "Kéo tiện ích ra màn hình nền"], advanced: false }, // 220
    Row { tab: Tab::Desktop, title: || crate::t!("Đặt trên màn hình nền", "Put on desktop"), terms: &["Đặt trên màn hình nền", "Put on desktop", "gallery", "kính mờ", "frosted glass", "liquid glass", "tuỳ chỉnh tiện ích", "customize widgets", "tilt", "nghiêng"], advanced: false }, // 221
    Row { tab: Tab::Privacy, title: || crate::t!("Ẩn Pilune khi chia sẻ màn hình", "Hide Pilune when sharing your screen"), terms: &["recording", "screenshots", "chia sẻ màn hình", "ghi màn hình"], advanced: false },
    Row { tab: Tab::Displays, title: || crate::t!("Góc màn hình", "Screen corners"), terms: &["Góc màn hình", "Screen corners", "hot corners"], advanced: false },
    Row { tab: Tab::Capture, title: || crate::t!("Khung hình mỗi giây", "Frames per second"), terms: &["Khung hình mỗi giây", "Frames per second", "Quay màn hình", "Screen recording", "record screen", "fps", "video"], advanced: false }, // 224
    Row { tab: Tab::Capture, title: || crate::t!("Quay cả âm thanh máy", "Record PC sound"), terms: &["Quay cả âm thanh máy", "Record PC sound", "system audio"], advanced: false }, // 225
    Row { tab: Tab::Capture, title: || crate::t!("Quay cả micro", "Record microphone"), terms: &["Quay cả micro", "Record microphone", "voice"], advanced: false }, // 226
    Row { tab: Tab::Capture, title: || crate::t!("Hiện con trỏ trong video", "Show the pointer in videos"), terms: &["Hiện con trỏ trong video", "Show the pointer in videos", "cursor", "mouse"], advanced: false }, // 227
    Row { tab: Tab::Capture, title: || crate::t!("Đếm ngược 3 giây", "Count down 3 seconds"), terms: &["Đếm ngược 3 giây", "Count down 3 seconds", "countdown"], advanced: false }, // 228
    Row { tab: Tab::Capture, title: || crate::t!("Phím tắt quay màn hình", "Recording shortcut"), terms: &["Phím tắt quay màn hình", "Recording shortcut", "Win+Shift+R"], advanced: false }, // 229
    Row { tab: Tab::Capture, title: || crate::t!("Thư mục lưu video", "Video folder"), terms: &["Thư mục lưu video", "Video folder", "Videos\\Pilune"], advanced: false }, // 230
    Row { tab: Tab::Focus, title: || crate::t!("Chế độ", "Modes"), terms: &["Chế độ", "Modes", "Chế độ làm việc", "Work mode", "Gaming mode", "Night mode"], advanced: false },
];
pub fn row(id: usize) -> &'static Row { &ROWS[id-1] }

pub fn search(query: &str) -> Vec<&'static Row> {
    let q = crate::search::bare(query.trim());
    let variants=crate::search::ways(query.trim());
    if q.is_empty() { return Vec::new(); }
    let mut hits = Vec::new();
    for entry in ROWS {
        let title = (entry.title)();
        let mut score = None;
        for (i, term) in entry.terms.iter().copied().chain([title]).enumerate() {
            let bare=crate::search::bare(term);
            if bare == q {
                score = Some(if i < 2 { f32::MAX } else { f32::MAX / 2. });
                break;
            }
            for variant in &variants {
                let v = crate::search::matches(&bare,"",variant);
                if v <= 0. { continue; }
                score = Some(score.map_or(v, |prev: f32| prev.max(v)));
            }
        }
        if let Some(value) = score {
            hits.push((value,entry));
        }
    }
    hits.sort_by(|a,b| b.0.total_cmp(&a.0));
    hits.into_iter().map(|(_,entry)|entry).collect()
}
