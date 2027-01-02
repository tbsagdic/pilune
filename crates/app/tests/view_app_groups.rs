//! Kiểm tra hình ảnh và cấu trúc giao diện của nhóm app trên thanh (Đợt 6, Việc 13).

use pilune::view::{self, Cx};
use pilune_core::app::App;
use pilune_core::color::{Color, WARN};
use pilune_core::config::AppGroup;
use pilune_core::data::{AppEntry, AppWindow, Bitmap, MonitorInfo, Rect};
use pilune_core::msg::{Action, Card, Menu, Msg, Place, Sorted};
use pilune_core::sample;
use pilune_core::settings::{Settings, Tab as SetTab, code};
use pilune_ui::node::{Kind, Node, pic, row, stack};
use pilune_ui::{Ink, Laid, layout, paint, sample_pic, save_png};

fn app(ink: &Ink) -> App {
    let mut app = sample::app(&|name| sample_pic(ink, name));
    app.monitors.push(MonitorInfo { rect: Rect { x: 1920, y: 0, w: 1920, h: 1080 }, scale: 1.0, hz: 60 });
    app
}

fn words(n: &Node<Action>) -> Vec<String> {
    match &n.kind {
        Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) => k.iter().flat_map(words).collect(),
        Kind::Text(s, _) => vec![s.clone()],
        Kind::Input { hint, .. } => vec![hint.clone()],
        _ => vec![],
    }
}

fn all_text(n: &Node<Action>) -> String {
    words(n).join("|")
}

fn has_action(n: &Node<Action>, pred: &dyn Fn(&Action) -> bool) -> bool {
    if n.on.iter().any(|(_, a)| pred(a)) {
        return true;
    }
    match &n.kind {
        Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) => k.iter().any(|c| has_action(c, pred)),
        _ => false,
    }
}

fn has_shape_edge(n: &Node<Action>) -> bool {
    if matches!(n.kind, Kind::Shape(pilune_ui::node::Shape::Edge { .. })) {
        return true;
    }
    match &n.kind {
        Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) => k.iter().any(has_shape_edge),
        _ => false,
    }
}

fn targets(n: &Node<Action>, l: &Laid, out: &mut Vec<(f32, f32, String)>) {
    if !n.on.is_empty() {
        out.push((l.rect.w, l.rect.h, n.label.clone().unwrap_or_default()));
    }
    if let Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) = &n.kind {
        for (n, l) in k.iter().zip(&l.kids) {
            targets(n, l, out);
        }
    }
}

fn four_app_group(ink: &Ink) -> App {
    let mut app = app(ink);
    let ids: Vec<String> = app.apps.iter().take(4).map(|a| a.id.clone()).collect();
    assert_eq!(ids.len(), 4);
    let rest: Vec<String> = app.apps.iter().skip(4).map(|a| a.id.clone()).collect();
    app.config.apps.groups = vec![AppGroup { name: "Làm việc".into(), apps: ids }];
    app.config.apps.order = std::iter::once("group:0".to_string()).chain(rest).collect();
    app
}

#[test]
fn group_bar_icon_expanded_row_preview_menu_and_settings_render_expected_nodes() {
    let ink = Ink::new().unwrap();
    let mut app = four_app_group(&ink);

    // 1. Cụm ứng dụng trên thanh có nút nhóm `GroupClick(0)` và menu phải `Menu::Group(0)`.
    let bar = view::cluster(&Cx::new(&app, 0, &ink), view::Cluster::Apps);
    assert!(has_action(&bar, &|a| *a == Action::GroupClick(0)));
    assert!(has_action(&bar, &|a| *a == Action::Open(Place::Menu(Menu::Group(0)))));

    // 2. Đang giữ 400 ms trên icon đích -> hiện vòng sáng `Shape::Edge`.
    let mut holding = self::app(&ink);
    let src = holding.apps[0].id.clone();
    let dst = holding.apps[1].id.clone();
    holding.on(10, Msg::Do(0, Action::AppSort(code(&src), Sorted::Start)));
    holding.on(20, Msg::Do(0, Action::AppSort(code(&src), Sorted::Over(code(&dst)))));
    holding.on(420, Msg::Event(pilune_core::msg::Event::Wake));
    let hold_bar = view::cluster(&Cx::new(&holding, 0, &ink), view::Cluster::Apps);
    assert!(has_shape_edge(&hold_bar), "giữ 400 ms phải hiện vòng sáng quanh icon đích");

    // 3. Hàng app của nhóm đang bung: bấm mở app, menu riêng của app, kéo ra ngoài, xem trước cửa sổ.
    let first_id = app.config.apps.groups[0].apps[0].clone();
    let row_card = view::card(&Cx::new(&app, 0, &ink), &Card::Group(0));
    assert!(all_text(&row_card).contains("Làm việc"));
    assert!(has_action(&row_card, &|a| *a == Action::AppClick(first_id.clone())));
    assert!(has_action(&row_card, &|a| *a == Action::Open(Place::Menu(Menu::App(first_id.clone())))));
    assert!(has_action(&row_card, &|a| *a == Action::GroupAppEnter(first_id.clone())));
    let laid = layout(&ink, &row_card, 800.0, 600.0);
    let mut hits = vec![];
    targets(&row_card, &laid, &mut hits);
    assert!(hits.len() >= 4);
    for (w, h, label) in hits {
        assert!(w >= 28.0 && h >= 28.0, "vùng bấm '{label}' quá nhỏ: {w}x{h}");
    }

    // Khi đang xem trước một app trong nhóm -> có thẻ cửa sổ bên dưới.
    let preview_id = app
        .config
        .apps
        .groups[0]
        .apps
        .iter()
        .find(|id| app.apps.iter().any(|a| &a.id == *id && !a.windows.is_empty()))
        .unwrap()
        .clone();
    app.group_preview = Some(preview_id.clone());
    let with_preview = view::card(&Cx::new(&app, 0, &ink), &Card::Group(0));
    let win_id = app.apps.iter().find(|a| a.id == preview_id).unwrap().windows[0].id;
    assert!(has_action(&with_preview, &|a| *a == Action::WindowClick(win_id)));
    assert!(has_action(&with_preview, &|a| *a == Action::GroupPreviewEnter));

    // 4. Menu nhóm: đổi tên, mở tất cả, tách nhóm; lúc đang đổi tên có ô nhập và nút Lưu.
    let menu = view::menu(&Cx::new(&app, 0, &ink), &Menu::Group(0));
    let mtxt = all_text(&menu);
    for want in ["Làm việc", "Đổi tên", "Mở tất cả", "Tách nhóm"] {
        assert!(mtxt.contains(want), "thiếu '{want}' trong menu nhóm: {mtxt}");
    }
    assert!(has_action(&menu, &|a| *a == Action::GroupRenameStart(0)));
    assert!(has_action(&menu, &|a| *a == Action::GroupOpenAll(0)));
    assert!(has_action(&menu, &|a| *a == Action::GroupUngroup(0)));

    app.group_rename = Some((0, "Làm việc".into(), 1));
    let menu_rename = view::menu(&Cx::new(&app, 0, &ink), &Menu::Group(0));
    assert!(all_text(&menu_rename).contains("Lưu"));
    assert!(has_action(&menu_rename, &|a| *a == Action::GroupRenameSave));

    // 5. Trang Ứng dụng trong Cài đặt liệt kê nhóm và có nút bỏ từng app ra.
    let set_node = view::settings::settings(&Cx::new(&app, 0, &ink), &Settings { tab: SetTab::Apps, ..Settings::default() });
    let stxt = all_text(&set_node);
    assert!(stxt.contains("Làm việc"), "Cài đặt phải liệt kê nhóm: {stxt}");
    assert!(stxt.contains("Bỏ ra"), "Cài đặt phải có nút bỏ app khỏi nhóm: {stxt}");
    assert!(has_action(&set_node, &|a| *a == Action::GroupRemoveApp(0, first_id.clone())));
}

#[test]
fn dot6_app_groups_scenes_render_cleanly() {
    let ink = Ink::new().unwrap();
    let frame_on_bg = |node: Node<Action>, pad: f32| -> Bitmap {
        let wrapped = row([node]).pad(pad, pad, pad, pad).bg(Color::rgb(0x121318));
        let laid = layout(&ink, &wrapped, 2000.0, 1200.0);
        paint(&ink, &wrapped, &laid, 2.0)
    };

    // 1. Nhóm bốn app trên thanh (kèm một nhóm thứ hai đang hổ phách).
    let mut app_four = four_app_group(&ink);
    let icon_extra = app_four.apps[0].icon.clone();
    app_four.apps.push(AppEntry {
        id: "chat-extra".into(),
        name: "Chat".into(),
        icon: icon_extra,
        windows: vec![AppWindow {
            id: 901,
            title: "Cần chú ý".into(),
            monitor: 0,
            minimized: false,
            active: false,
            attention: true,
            used: 1,
        }],
    });
    let g2 = vec![app_four.apps[4].id.clone(), "chat-extra".into()];
    app_four.config.apps.groups.push(AppGroup { name: "Trao đổi".into(), apps: g2 });
    app_four.config.apps.order = vec!["group:0".into(), "group:1".into()];
    let bmp_bar = frame_on_bg(view::cluster(&Cx::new(&app_four, 0, &ink), view::Cluster::Apps), 20.0);
    assert!(bmp_bar.w > 0 && bmp_bar.h > 0);
    let _ = WARN;

    // 2. Nhóm đang bung (hàng app gọn) và đang bung kèm hình xem trước cửa sổ.
    let mut app_open = four_app_group(&ink);
    let bmp_open = frame_on_bg(view::card(&Cx::new(&app_open, 0, &ink), &Card::Group(0)), 24.0);
    assert!(bmp_open.w > 0 && bmp_open.h > 0);

    let preview_id = app_open
        .config
        .apps
        .groups[0]
        .apps
        .iter()
        .find(|id| app_open.apps.iter().any(|a| &a.id == *id && !a.windows.is_empty()))
        .unwrap()
        .clone();
    app_open.group_preview = Some(preview_id);
    let bmp_preview = frame_on_bg(view::card(&Cx::new(&app_open, 0, &ink), &Card::Group(0)), 24.0);
    assert!(bmp_preview.w > 0 && bmp_preview.h > 0);

    // 3. Lúc đang giữ 400 ms để tạo nhóm (vòng sáng quanh icon đích + icon đang kéo nằm hơi lệch trên nó).
    let mut app_hold = app(&ink);
    let src = app_hold.apps[0].id.clone();
    let dst = app_hold.apps[1].id.clone();
    let dragged_icon = app_hold.apps[0].icon.clone().unwrap();
    app_hold.on(10, Msg::Do(0, Action::AppSort(code(&src), Sorted::Start)));
    app_hold.on(20, Msg::Do(0, Action::AppSort(code(&src), Sorted::Over(code(&dst)))));
    app_hold.on(420, Msg::Event(pilune_core::msg::Event::Wake));
    let hold_bar = view::cluster(&Cx::new(&app_hold, 0, &ink), view::Cluster::Apps);
    // Đặt bóng icon đang kéo hơi chếch trên ô đích (ô logo 31 + ô 0 31 + ô 1 31 -> tâm ô 1 quanh x = 84).
    let floating = row([pic(&dragged_icon, 22.0, 22.0)]).pad(78.0, 1.0, 0.0, 0.0);
    let bmp_hold = frame_on_bg(stack([hold_bar, floating]), 20.0);
    assert!(bmp_hold.w > 0 && bmp_hold.h > 0);

    // 4. Menu nhóm + lúc đang đổi tên + trang Cài đặt -> Ứng dụng.
    let mut app_menu = four_app_group(&ink);
    let bmp_menu = frame_on_bg(view::menu(&Cx::new(&app_menu, 0, &ink), &Menu::Group(0)), 24.0);
    app_menu.group_rename = Some((0, "Làm việc".into(), 1));
    let bmp_rename = frame_on_bg(view::menu(&Cx::new(&app_menu, 0, &ink), &Menu::Group(0)), 24.0);

    let set_node = view::settings::settings(
        &Cx::new(&app_menu, 0, &ink),
        &Settings { tab: SetTab::Apps, ..Settings::default() },
    );
    let set_laid = layout(&ink, &set_node, view::settings::SIZE.0, view::settings::SIZE.1);
    let bmp_set = paint(&ink, &set_node, &set_laid, 1.5);
    assert!(bmp_menu.w > 0 && bmp_rename.w > 0 && bmp_set.w > 0);

    if let Ok(dir) = std::env::var("PILUNE_OUT") {
        let dir = std::path::Path::new(&dir);
        std::fs::create_dir_all(dir).unwrap();
        save_png(&bmp_bar, &dir.join("group-four-apps.png")).unwrap();
        save_png(&bmp_open, &dir.join("group-expanding.png")).unwrap();
        save_png(&bmp_preview, &dir.join("group-expanding-preview.png")).unwrap();
        save_png(&bmp_hold, &dir.join("group-holding-to-create.png")).unwrap();
        save_png(&bmp_menu, &dir.join("group-menu.png")).unwrap();
        save_png(&bmp_rename, &dir.join("group-menu-rename.png")).unwrap();
        save_png(&bmp_set, &dir.join("group-settings-apps.png")).unwrap();
    }
    let _ = AppEntry { id: String::new(), name: String::new(), icon: None, windows: vec![] };
}

#[test]
fn pinned_folder_bar_menu_and_scrolling_card() {
    let ink = Ink::new().unwrap();
    let mut app = app(&ink);
    app.config.apps.folders = vec![r"C:\Projects".into()];
    app.config.apps.order = vec!["folder:0".into()];
    let toggle = Action::Toggle(Place::Card(Card::Folder(0)));
    use pilune_core::config::Edge;
    use pilune_ui::node::Gesture;
    app.config.bar.apps_per_screen = true;
    for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
        app.config.bar.position = edge;
        let cx = Cx::new(&app, 1, &ink);
        let bar = view::cluster(&cx, view::Cluster::Apps);
        assert!(has_action(&bar, &|a| *a == toggle));
        let laid = layout(&ink, &bar, 1920., 1080.);
        let tree = pilune_ui::hit::build(&bar, &laid, (0., 0.), &Default::default());
        let (x, y) = if edge.vertical() { (laid.rect.w / 2., 1.) } else { (1., laid.rect.h / 2.) };
        assert_eq!(pilune_ui::hit::at(&tree, x, y).and_then(|t| t.gesture(Gesture::Right)),
            Some(&Action::Open(Place::Menu(Menu::Cluster("apps")))));
    }
    let cx = Cx::new(&app, 1, &ink);
    let settings = view::settings::settings(&cx, &Settings { tab: SetTab::Apps, ..Settings::default() });
    assert!(has_action(&settings, &|a| *a == Action::PickBarFolder));
    let menu = view::menu(&cx, &Menu::Folder(0));
    assert!(has_action(&menu, &|a| *a == Action::UnpinFolder(0)));
    app.on(1, Msg::Do(1, toggle));
    let folder = pilune_platform::shelf::type_icon(pilune_core::sort::ICON_DIR);
    let file = pilune_platform::shelf::type_icon(".pdf");
    app.folder.entries = Some((0..100).map(|i| pilune_core::folders::Entry {
        path: if i == 0 { r"C:\Projects\Design".into() } else { format!(r"C:\Projects\Report {i}.pdf") },
        directory: i == 0,
        modified: Some(("01/01/2027".into(), 9, 30)),
        icon: if i == 0 { folder.clone() } else { file.clone() },
    }).collect());
    let card = view::card(&Cx::new(&app, 1, &ink), &Card::Folder(0));
    assert!(all_text(&card).contains("Projects|Design|01/01/2027 09:30|Report 1.pdf"));
    assert!(has_action(&card, &|a| *a == Action::ExploreFolder(0)));
    let laid = layout(&ink, &card, 440., 1080.);
    assert!(laid.rect.h < 550.);
    let image = paint(&ink, &card, &laid, 1.5);
    assert_eq!(image.w, 570);
    if let Ok(dir) = std::env::var("PILUNE_OUT") {
        std::fs::create_dir_all(&dir).unwrap();
        save_png(&image, &std::path::Path::new(&dir).join("pinned-folder.png")).unwrap();
    }
}
