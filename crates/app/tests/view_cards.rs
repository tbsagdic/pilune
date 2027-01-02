//! So ảnh các thẻ và menu với mockup, và các trạng thái không có trong mockup.

use pilune::view::{self, Cx};
use pilune_core::app::App;
use pilune_core::data::{Bitmap, Detail, MonitorInfo, Quota, QuotaKind, QuotaState, QuotaWindow, Rect, Tool};
use pilune_core::msg::{Action, Card, Menu, Tab};
use pilune_core::sample;
use pilune_ui::node::{Kind, Node};
use pilune_ui::{Diff, Ink, Laid, compare_with, layout, paint, sample_pic, save_png};

/// Chữ của Chrome dùng ClearType, nên vùng chữ luôn lệch dù đúng chỗ.
fn tolerance(_name: &str) -> Diff {
    Diff { mean: 7.5, edge: 1.0 }
}

fn app(ink: &Ink) -> App {
    let mut app = sample::app(&|name| sample_pic(ink, name));
    app.monitors.push(MonitorInfo { rect: Rect { x: 1920, y: 0, w: 1920, h: 1080 }, scale: 1.0, hz: 60 });
    app
}

fn draw(ink: &Ink, node: &Node<Action>) -> (Laid, Bitmap) {
    let laid = layout(ink, node, 600.0, 2000.0);
    let bmp = paint(ink, node, &laid, 1.0);
    (laid, bmp)
}

fn words(n: &Node<Action>) -> Vec<String> {
    match &n.kind {
        Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) => k.iter().flat_map(words).collect(),
        Kind::Text(s, _) => vec![s.clone()],
        _ => vec![],
    }
}

fn all(n: &Node<Action>) -> String {
    words(n).join("|")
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

#[test]
fn every_context_menu_item_receives_its_own_click() {
    use pilune_ui::{hit, node::Gesture};
    let ink = Ink::new().unwrap();
    let mut app = app(&ink);
    app.config.apps.groups.push(pilune_core::config::AppGroup {
        name: "Work".into(),
        apps: vec!["vscode".into(), "t3".into()],
    });
    let cx = Cx::new(&app, 0, &ink);
    for menu in [
        Menu::App("vscode".into()), Menu::Group(0), Menu::Pill, Menu::Windows,
        Menu::Cluster(pilune_core::widget::intern("machine")), Menu::StatusIcon("wifi"),
        Menu::StartApp("vscode".into()), Menu::Tray(4),
    ] {
        let node = view::menu(&cx, &menu);
        let laid = layout(&ink, &node, 600., 2000.);
        let tree = hit::build(&node, &laid, (0., 0.), &Default::default());
        let mut checked = 0;
        for target in &tree.targets {
            if target.gesture(Gesture::Click).is_none() { continue; }
            let r = target.rect;
            let (x, y) = (r.x + r.w * 0.5, r.y + r.h * 0.5);
            if target.clip.is_some_and(|clip| !hit::rect_contains(clip, x, y)) { continue; }
            assert_eq!(hit::at(&tree, x, y).map(|t| t.id), Some(target.id), "{menu:?} {:?}", target.label);
            assert!(target.hover.is_some() && target.press < 1. && target.key.is_some(), "{menu:?} {:?}", target.label);
            checked += 1;
        }
        assert!(checked > 0, "{menu:?}");
    }
}

#[test]
fn bar_pill_start_and_panel_buttons_have_feedback() {
    use pilune::view::Cluster;
    use pilune_core::msg::Page;
    let ink = Ink::new().unwrap();
    let app = app(&ink);
    let cx = Cx::new(&app, 0, &ink);
    for node in [
        view::cluster(&cx, Cluster::Apps), view::cluster(&cx, Cluster::Status),
        view::cluster(&cx, Cluster::Machine), view::pill(&cx), view::start(&cx),
        view::panel(&cx, Page::Home), view::panel(&cx, Page::Notices), view::panel(&cx, Page::Shelf),
    ] {
        let laid = layout(&ink, &node, 1600., 2000.);
        let tree = pilune_ui::hit::build(&node, &laid, (0., 0.), &Default::default());
        for target in tree.targets.iter().filter(|t| t.press < 1.) {
            assert!(target.hover.is_some(), "{:?}", target.label);
        }
    }
}

#[test]
fn cards_match_the_mockup() {
    let ink = Ink::new().unwrap();
    let pic = |name: &str| sample_pic(&ink, name);
    let cases = [
        ("card-ai", None, Ok(Card::Quota)),
        ("card-pc-cpu", None, Ok(Card::Machine(Tab::Cpu))),
        ("card-pc-gpu", Some(sample::detail_gpu(&pic)), Ok(Card::Machine(Tab::Gpu))),
        ("card-pc-ram", Some(sample::detail_ram(&pic)), Ok(Card::Machine(Tab::Ram))),
        ("card-pc-clean", Some(sample::detail_clean()), Ok(Card::Machine(Tab::Clean))),
        ("card-tray", None, Ok(Card::Tray)),
        ("card-windows", None, Ok(Card::Windows("vscode".into()))),
        ("menu-app", None, Err(Menu::App("vscode".into()))),
        ("menu-pill", None, Err(Menu::Pill)),
    ];
    let mut bad = Vec::new();
    for (name, detail, what) in cases {
        let mut app = app(&ink);
        app.detail = detail.or(app.detail);
        app.config.apps.pinned = Some(vec!["vscode".into()]);
        let cx = Cx::new(&app, 0, &ink);
        let node = match what {
            Ok(card) => view::card(&cx, &card),
            Err(menu) => view::menu(&cx, &menu),
        };
        let (laid, bmp) = draw(&ink, &node);
        let result = compare_with(name, &bmp, tolerance(name));
        println!("{name}: {:.2}x{:.2} {result:?}", laid.rect.w, laid.rect.h);
        if let Err(e) = result {
            bad.push(format!("{name}: {e}"));
        }
        let mut hits = vec![];
        targets(&node, &laid, &mut hits);
        assert!(!hits.is_empty() || name == "card-ai", "{name}: không có vùng bấm");
        for (w, h, label) in hits {
            assert!(w >= 28.0 && h >= 28.0, "{name}: vùng bấm '{label}' nhỏ hơn 28 px: {w}x{h}");
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn machine_without_gpu_or_with_sleeping_gpu() {
    let ink = Ink::new().unwrap();
    let mut app = app(&ink);
    app.sample.gpu = None;
    let text = all(&view::card(&Cx::new(&app, 0, &ink), &Card::Machine(Tab::Cpu)));
    assert!(!text.contains("GPU"), "{text}");

    app.sample.gpu = Some(3);
    let Detail::Gpu { mut gpus, top } = sample::detail_gpu(&|n| sample_pic(&ink, n)) else { unreachable!() };
    gpus[1].percent = None;
    app.detail = Some(Detail::Gpu { gpus, top });
    let text = all(&view::card(&Cx::new(&app, 0, &ink), &Card::Machine(Tab::Gpu)));
    assert!(text.contains("đang ngủ"), "{text}");
}

#[test]
fn card_keeps_its_height_while_numbers_are_loading() {
    let ink = Ink::new().unwrap();
    let mut app = app(&ink);
    let height = |app: &App| draw(&ink, &view::card(&Cx::new(app, 0, &ink), &Card::Machine(Tab::Cpu))).0.rect.h;
    let full = height(&app);
    app.detail = None;
    assert_eq!(full, height(&app));
}

#[test]
fn quota_017_empty_card_names_the_apps_and_opens_ai_settings() {
    use pilune_core::settings::{Do, Tab};
    let ink = Ink::new().unwrap();
    let mut app = app(&ink);
    app.quotas.clear();
    let card = view::card(&Cx::new(&app, 0, &ink), &Card::Quota);
    let message = all(&card);
    assert!(["Claude", "ChatGPT", "Antigravity"].iter().all(|app| message.contains(app)) && !message.contains("CLI"), "{message}");
    assert!(has_action(&card, &|a| matches!(a, Action::Settings(Do::Open(Tab::Ai)))));
    if let Some(dir) = std::env::var_os("QUOTA_IMAGES") {
        save_png(&draw(&ink, &card).1, &std::path::Path::new(&dir).join("quota-empty.png")).unwrap();
    }
}

#[test]
fn quota_states_and_many_accounts_fit_a_small_screen() {
    let ink = Ink::new().unwrap();
    let mut app = app(&ink);
    app.monitors[0].rect = Rect { x: 0, y: 0, w: 1366, h: 706 };
    app.quotas[0].state = QuotaState::Stale;
    app.quotas[1].state = QuotaState::Unreadable;
    let one = app.quotas[0].clone();
    app.quotas.retain(|q| q.tool != Tool::Antigravity);
    app.quotas.extend((1..=4).map(|i| Quota {
        tool: Tool::Antigravity,
        account: format!("account-{i}"),
        state: if i == 4 { QuotaState::NotSignedIn } else { QuotaState::Ok },
        ..one.clone()
    }));
    let claude_gpt = QuotaWindow { kind: QuotaKind::ClaudeGptWeek, used: 37, resets_at: None };
    app.quotas.iter_mut().filter(|q| q.account != "account-4").filter(|q| q.tool == Tool::Antigravity).for_each(|q| q.windows.push(claude_gpt.clone()));
    app.quotas.extend([Quota { tool: Tool::OpenCode, windows: vec![], state: QuotaState::Unreadable, ..one.clone() }]);
    app.quotas.extend([Quota { tool: Tool::Other, ..one }]);
    let node = view::card(&Cx::new(&app, 0, &ink), &Card::Quota);
    let text = all(&node);
    for want in ["số lúc 14:02", "không đọc được, số lúc 14:02", "4 tài khoản", "chưa đăng nhập", "account-3", "Claude và GPT|Tuần 37%"] {
        assert!(text.contains(want), "thiếu '{want}': {text}");
    }
    let (laid, _) = draw(&ink, &node);
    assert!(laid.rect.h <= 706.0 - 52.0 - 14.0 + 0.5, "cao {}", laid.rect.h);

    app.quotas[0].state = QuotaState::Ok;
    app.quotas[0].read_at -= 600;
    let text = all(&view::card(&Cx::new(&app, 0, &ink), &Card::Quota));
    assert!(text.contains("Số mới nhất lúc 14:02"), "{text}");

    app.quotas.clear();
    assert!(all(&view::card(&Cx::new(&app, 0, &ink), &Card::Quota)).contains("Chưa thấy ứng dụng AI"));
}

#[test]
fn quota_card_hides_signed_out_when_others_have_numbers() {
    let ink = Ink::new().unwrap();
    let mut app = app(&ink);
    let window = QuotaWindow { kind: QuotaKind::Week, used: 12, resets_at: Some(sample::NOW + 86_400) };
    let live = Quota {
        tool: Tool::Cursor,
        plan: Some("Pro".into()),
        windows: vec![window],
        state: QuotaState::Ok,
        read_at: sample::NOW,
        ..app.quotas[0].clone()
    };
    let ghost = Quota {
        tool: Tool::CommandCode,
        windows: vec![],
        state: QuotaState::NotSignedIn,
        read_at: 0,
        ..live.clone()
    };
    app.quotas = vec![ghost, live];
    let text = all(&view::card(&Cx::new(&app, 0, &ink), &Card::Quota));
    assert!(text.contains("Cursor"));
    assert!(!text.contains("Command Code"));
    assert!(!text.contains("chưa đăng nhập"));
}

#[test]
fn signed_out_tools_offer_their_own_sign_in() {
    use pilune_core::{msg::{Effect, Event, Msg}, settings::{Do, Tab}};
    let ink = Ink::new().unwrap();
    let mut app = app(&ink);
    let out = |tool| Quota { tool, windows: vec![], state: QuotaState::NotSignedIn, read_at: 0, ..app.quotas[0].clone() };
    app.quotas = vec![out(Tool::Claude), out(Tool::Antigravity)];
    let card = |app: &App| all(&view::card(&Cx::new(app, 0, &ink), &Card::Quota));
    assert_eq!(card(&app).matches("Đăng nhập").count(), 1, "only Claude signs in with a browser alone: {}", card(&app));
    let fx = app.on(1_000, Msg::Do(0, Action::QuotaSignIn(Tool::Claude)));
    assert!(fx.contains(&Effect::QuotaSignIn(Tool::Claude)));
    assert!(card(&app).contains("Tiếp tục đăng nhập trong trình duyệt"));
    let again = app.on(1_100, Msg::Do(0, Action::QuotaSignIn(Tool::Claude)));
    assert!(!again.contains(&Effect::QuotaSignIn(Tool::Claude)), "one sign-in at a time");
    app.on(2_000, Msg::Event(Event::QuotaSignInDone(Tool::Claude)));
    assert!(card(&app).contains("Đăng nhập"));

    app.on(2_100, Msg::Do(0, Action::Settings(Do::Open(Tab::Ai))));
    let cx = Cx::new(&app, 0, &ink);
    let page = view::settings::settings(&cx, app.settings.as_ref().unwrap());
    let text = all(&page);
    for want in ["Ứng dụng AI trên máy này", "Claude|Đăng nhập một lần bằng trình duyệt để xem hạn mức|Đăng nhập", "Antigravity|Chưa đăng nhập", "Cài ứng dụng ChatGPT rồi đăng nhập"] {
        assert!(text.contains(want), "missing '{want}': {text}");
    }
    if let Some(dir) = std::env::var_os("QUOTA_IMAGES") {
        let dir = std::path::Path::new(&dir);
        let (w, h) = view::settings::window_size(&cx);
        save_png(&paint(&ink, &page, &layout(&ink, &page, w, h), 1.0), &dir.join("ai-settings.png")).unwrap();
        save_png(&draw(&ink, &view::card(&cx, &Card::Quota)).1, &dir.join("quota-sign-in.png")).unwrap();
    }
}

#[test]
fn quota_bar_fits_five_providers_at_1920() {
    let ink = Ink::new().unwrap();
    let mut app = app(&ink);
    let w = QuotaWindow { kind: QuotaKind::Week, used: 22, resets_at: Some(sample::NOW + 86_400) };
    let mk = |tool: Tool, n: u8| Quota {
        tool,
        plan: Some("Pro".into()),
        windows: vec![QuotaWindow { used: n, ..w.clone() }],
        state: QuotaState::Ok,
        read_at: sample::NOW,
        ..app.quotas[0].clone()
    };
    app.quotas = vec![
        mk(Tool::Claude, 10),
        mk(Tool::Codex, 20),
        mk(Tool::Antigravity, 30),
        mk(Tool::Cursor, 40),
        mk(Tool::CommandCode, 50),
    ];
    app.config.quota.show = ["claude", "codex", "antigravity", "cursor", "commandcode"]
        .into_iter()
        .map(String::from)
        .collect();
    let cx = Cx::new(&app, 0, &ink);
    let pill_w = layout(&ink, &view::pill(&cx), 440.0, 100.0).rect.w;
    let bar = view::bar(&cx, 1920.0, pill_w);
    let quota = bar.iter().find(|(c, _)| matches!(c, view::Cluster::Quota)).expect("quota cluster");
    assert!(quota.1.w < 400.0, "five providers too wide: {}", quota.1.w);
}

#[test]
fn empty_tray_and_overflowing_apps() {
    let ink = Ink::new().unwrap();
    let mut app = app(&ink);
    app.tray_hidden.clear();
    let card = view::card(&Cx::new(&app, 0, &ink), &Card::Tray);
    assert!(all(&card).contains("Không có biểu tượng ẩn"));
    assert!(card.accept.is_some(), "ghim hết icon vẫn phải có chỗ thả để ẩn lại");

    let one = app.apps[0].clone();
    app.apps = (0..15).map(|i| { let mut a = one.clone(); a.id = format!("a{i}"); a.name = format!("App {i}"); a }).collect();
    app.config.apps.pinned = Some(vec![]);
    let text = all(&view::card(&Cx::new(&app, 0, &ink), &Card::Windows(String::new())));
    assert_eq!(text, "Ứng dụng khác|App 12|App 13|App 14");
}

#[test]
fn tray_selected_and_kill_menu_render_cleanly() {
    let ink = Ink::new().unwrap();
    let mut app = app(&ink);
    app.tray_picked = Some(2);
    let card = view::card(&Cx::new(&app, 0, &ink), &Card::Tray);
    let (laid, bmp) = draw(&ink, &card);
    assert!(all(&card).contains("Docker: 2 container đang chạy"));
    assert_eq!(laid.rect.w, 236.0);

    // Trỏ vào icon nào thì dòng dưới nói về icon đó, dài ngắn thế nào thẻ cũng không đổi cỡ.
    app.tray_picked = None;
    let (rest, _) = draw(&ink, &view::card(&Cx::new(&app, 0, &ink), &Card::Tray));
    let (id, name) = (app.tray_hidden[3].id, app.tray_hidden[3].app.clone());
    app.tray_hidden[3].tip = "Bộ giám sát phần cứng\r\nCPU 54 °C, GPU 47 °C, quạt 1.200 vòng mỗi phút, nguồn 82 W".into();
    app.tray_over = Some(id);
    let card_over = view::card(&Cx::new(&app, 0, &ink), &Card::Tray);
    let (laid_over, bmp_over) = draw(&ink, &card_over);
    assert!(all(&card_over).contains("CPU 54 °C") && !all(&card_over).contains("Kéo lên thanh"));
    assert_eq!((laid.rect.h, laid_over.rect.h), (rest.rect.h, rest.rect.h));
    app.tray_hidden[3].tip.clear();
    assert!(all(&view::card(&Cx::new(&app, 0, &ink), &Card::Tray)).contains(&name), "app không ghi gì thì hiện tên của nó");
    app.tray_over = None;

    let menu_normal = view::menu(&Cx::new(&app, 0, &ink), &Menu::Tray(4));
    let (laid_mn, bmp_mn) = draw(&ink, &menu_normal);
    assert!(all(&menu_normal).contains("Docker|Ẩn khỏi khay|Tắt hẳn Docker"), "{}", all(&menu_normal));
    let mut hits = vec![];
    targets(&menu_normal, &laid_mn, &mut hits);
    assert_eq!(hits.len(), 2);
    assert!(hits.iter().all(|&(w, h, _)| w >= 28.0 && h >= 28.0));

    app.tray_kill_confirm = Some(4);
    let menu_sure = view::menu(&Cx::new(&app, 0, &ink), &Menu::Tray(4));
    let (_, bmp_ms) = draw(&ink, &menu_sure);
    assert!(all(&menu_sure).contains("Docker|Ẩn khỏi khay|Bấm lần nữa để tắt"), "{}", all(&menu_sure));

    // Tiến trình trong thư mục Windows (can_kill = false): không có dòng "Tắt hẳn".
    app.tray_hidden[12].can_kill = false;
    let menu_win = view::menu(&Cx::new(&app, 0, &ink), &Menu::Tray(14));
    let (_, bmp_mw) = draw(&ink, &menu_win);
    assert!(!all(&menu_win).contains("Tắt hẳn"), "{}", all(&menu_win));

    if let Ok(dir) = std::env::var("PILUNE_OUT") {
        let dir = std::path::Path::new(&dir);
        std::fs::create_dir_all(dir).unwrap();
        save_png(&bmp, &dir.join("card-tray-picked.png")).unwrap();
        save_png(&bmp_over, &dir.join("card-tray-hover.png")).unwrap();
        save_png(&bmp_mn, &dir.join("menu-tray-off.png")).unwrap();
        save_png(&bmp_ms, &dir.join("menu-tray-confirm.png")).unwrap();
        save_png(&bmp_mw, &dir.join("menu-tray-windows.png")).unwrap();
    }
}

fn has_color_text(n: &Node<Action>, want: &str, color: pilune_core::color::Color) -> bool {
    let mut found = false;
    fn walk(n: &Node<Action>, inherited: Option<pilune_core::color::Color>, want: &str, target: pilune_core::color::Color, found: &mut bool) {
        let cur = n.color.or(inherited);
        if let Kind::Text(s, _) = &n.kind
            && s == want
            && cur == Some(target)
        {
            *found = true;
        }
        if let Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) = &n.kind {
            for kid in k {
                walk(kid, cur, want, target, found);
            }
        }
    }
    walk(n, None, want, color, &mut found);
    found
}

fn has_action(n: &Node<Action>, pred: &impl Fn(&Action) -> bool) -> bool {
    if n.on.iter().any(|(_, a)| pred(a)) {
        return true;
    }
    if let Kind::Row(k) | Kind::Col(k) | Kind::Stack(k) = &n.kind {
        return k.iter().any(|kid| has_action(kid, pred));
    }
    false
}

#[test]
fn app_menu_shows_header_windows_hung_actions_and_force_kill_confirm() {
    use pilune_core::color::{BAD, WARN};
    use pilune_core::data::AppWindow;

    let ink = Ink::new().unwrap();
    let mut app = app(&ink);
    app.config.apps.pinned = Some(vec!["vscode".into()]);
    let entry = app.apps.iter_mut().find(|a| a.id == "vscode").unwrap();
    entry.windows = (1..=10)
        .map(|i| AppWindow {
            id: i as isize * 10,
            title: format!("Cửa sổ số {i} với tiêu đề rất dài để kiểm tra cắt bằng dấu ba chấm"),
            monitor: 0,
            minimized: false,
            active: i == 1,
            attention: false,
            used: 10 - i as u64,
        })
        .collect();
    app.menu_hung = vec![20];
    app.menu_top = vec![10];
    app.menu_tasks = vec!["New file".into()];

    let node = view::menu(&Cx::new(&app, 0, &ink), &Menu::App("vscode".into()));
    let txt = all(&node);
    for want in [
        "New file",
        "Visual Studio Code",
        "Cửa sổ số 1",
        "Cửa sổ số 8",
        "Không trả lời",
        "Cửa sổ mới",
        "Bỏ ghim khỏi thanh",
        "Ẩn khỏi thanh",
        "Đổi icon",
        "Đóng tất cả cửa sổ",
        "Buộc tắt",
    ] {
        assert!(txt.contains(want), "thiếu '{want}' trong: {txt}");
    }
    assert!(!txt.contains("Cửa sổ số 9"), "chỉ hiện tối đa 8 cửa sổ: {txt}");
    assert!(!txt.contains("Về icon gốc"), "chưa đổi icon thì chưa hiện Về icon gốc: {txt}");
    assert!(has_color_text(&node, "Không trả lời", WARN), "chữ treo phải màu WARN");
    assert!(has_color_text(&node, "Buộc tắt", BAD), "Buộc tắt phải chữ đỏ BAD");
    assert!(has_action(&node, &|a| *a == Action::AppTask("vscode".into(), "New file".into())));
    assert!(has_action(&node, &|a| *a == Action::WindowTo(10, 1)), "the window used last goes to the other display");
    assert!(!has_action(&node, &|a| matches!(a, Action::WindowTo(_, 0))), "it is there already");
    assert!(has_action(&node, &|a| *a == Action::WindowClick(20)));
    assert!(has_action(&node, &|a| *a == Action::AppHide("vscode".into(), true)));
    assert!(has_action(&node, &|a| *a == Action::AppPickIcon("vscode".into())));
    assert!(has_action(&node, &|a| *a == Action::AppKill("vscode".into())));

    let (laid, _) = draw(&ink, &node);
    assert!(laid.rect.w <= 300.0, "menu quá rộng: {}", laid.rect.w);
    let mut hits = vec![];
    targets(&node, &laid, &mut hits);
    for (w, h, label) in hits {
        assert!(w >= 28.0 && h >= 28.0, "vùng bấm '{label}' nhỏ hơn 28 px: {w}x{h}");
    }

    // Đã đổi icon và đang chờ xác nhận buộc tắt.
    app.config.apps.icons.insert("vscode".into(), "abc.png".into());
    app.app_kill_confirm = Some("vscode".into());
    let node2 = view::menu(&Cx::new(&app, 0, &ink), &Menu::App("vscode".into()));
    let txt2 = all(&node2);
    assert!(txt2.contains("Về icon gốc"), "{txt2}");
    assert!(txt2.contains("Bấm lần nữa để tắt"), "{txt2}");
    assert!(has_color_text(&node2, "Bấm lần nữa để tắt", BAD));
    assert!(has_action(&node2, &|a| *a == Action::AppResetIcon("vscode".into())));

    // App hệ thống không được phép buộc tắt -> ẩn hẳn mục Buộc tắt.
    app.menu_no_kill = true;
    let node3 = view::menu(&Cx::new(&app, 0, &ink), &Menu::App("vscode".into()));
    let txt3 = all(&node3);
    assert!(!txt3.contains("Buộc tắt") && !txt3.contains("Bấm lần nữa để tắt"), "{txt3}");
}

#[test]
fn settings_apps_tab_lists_hidden_apps_and_custom_icons() {
    use pilune_core::settings::{Settings, Tab as SetTab};
    let ink = Ink::new().unwrap();
    let mut app = app(&ink);
    app.config.apps.hidden = vec!["vscode".into()];
    app.config.apps.icons.insert("t3".into(), "icon123.png".into());
    let s = Settings { tab: SetTab::Apps, advanced: true, ..Settings::default() };
    let node = view::settings::settings(&Cx::new(&app, 0, &ink), &s);
    let txt = all(&node);
    for want in ["Ứng dụng đã ẩn khỏi thanh", "Visual Studio Code", "Hiện lại", "Ứng dụng đã đổi biểu tượng", "T3 Code", "Về icon gốc"] {
        assert!(txt.contains(want), "thiếu '{want}' trong: {txt}");
    }
    assert!(has_action(&node, &|a| *a == Action::AppHide("vscode".into(), false)));
    assert!(has_action(&node, &|a| *a == Action::AppResetIcon("t3".into())));
    let laid = layout(&ink, &node, view::settings::SIZE.0, view::settings::SIZE.1);
    assert_eq!((laid.rect.w, laid.rect.h), view::settings::SIZE);
}

#[test]
fn app_preview_fits_when_the_bar_is_at_the_bottom() {
    use pilune_core::settings::{Settings, Tab as SetTab};
    let ink = Ink::new().unwrap();
    let mut app = app(&ink);
    app.config.bar.position = pilune_core::config::Edge::Bottom;
    app.config.bar.height = 30;
    app.config.bar.icon_size = 23;
    let node = view::settings::settings(&Cx::new(&app, 0, &ink), &Settings { tab: SetTab::Apps, ..Settings::default() });
    let laid = layout(&ink, &node, view::settings::SIZE.0, view::settings::SIZE.1);
    if let Ok(dir) = std::env::var("PILUNE_OUT") {
        save_png(&paint(&ink, &node, &laid, 1.0), &std::path::Path::new(&dir).join("settings-apps-bottom-bar.png")).unwrap();
    }
    let mut tallest = 0f32;
    walk_model(&node, &laid, &mut tallest);
    assert!(tallest > 0. && tallest <= 30.5, "ô app cao {tallest}, tràn khỏi cụm");
}

/// Ô cao nhất trong cụm app mẫu: hàng cao đúng bằng thanh, bo tròn hai đầu, có từ năm ô.
fn walk_model(n: &pilune_ui::node::Node<Action>, l: &pilune_ui::Laid, tallest: &mut f32) {
    use pilune_ui::node::Kind;
    if let Kind::Row(kids) | Kind::Col(kids) | Kind::Stack(kids) = &n.kind {
        for (k, kl) in kids.iter().zip(&l.kids) {
            if kids.len() >= 5 && l.rect.h == 30. && n.radius == 15. {
                *tallest = tallest.max(kl.rect.h);
            }
            walk_model(k, kl, tallest);
        }
    }
}

#[test]
fn dot6_app_row_and_menu_scenes_render_cleanly() {
    use pilune_core::color::Color;
    use pilune_core::data::{AppEntry, AppWindow};
    use pilune_core::msg::{Msg, Sorted};
    use pilune_core::settings::{Settings, Tab as SetTab, code};
    use pilune_ui::node::{pic, row, stack};
    use pilune_ui::save_png;

    let ink = Ink::new().unwrap();
    let frame_on_bg = |node: Node<Action>, pad: f32| {
        let wrapped = row([node]).pad(pad, pad, pad, pad).bg(Color::rgb(0x121318));
        let laid = layout(&ink, &wrapped, 2000.0, 1200.0);
        paint(&ink, &wrapped, &laid, 2.0)
    };

    // 1. Hàng app có ô hổ phách (không còn chấm ở góc).
    let mut app_amber = app(&ink);
    app_amber.apps[3].windows[0].attention = true;
    let cx_amber = Cx::new(&app_amber, 0, &ink);
    let bmp_amber = frame_on_bg(view::cluster(&cx_amber, view::Cluster::Apps), 20.0);
    assert!(bmp_amber.w > 0 && bmp_amber.h > 0);

    // 2. Đang kéo một icon trong hàng app (ô nguồn mờ 0,3 + icon đang bám theo con trỏ).
    let mut app_drag = app(&ink);
    let dragged_icon = app_drag
        .apps
        .iter()
        .find(|a| a.id == "vscode")
        .and_then(|a| a.icon.clone())
        .unwrap();
    app_drag.on(10, Msg::Do(0, Action::AppSort(code("vscode"), Sorted::Start)));
    app_drag.on(20, Msg::Do(0, Action::AppSort(code("vscode"), Sorted::Near(code("t3"), true))));
    let cx_drag = Cx::new(&app_drag, 0, &ink);
    let drag_cluster = view::cluster(&cx_drag, view::Cluster::Apps);
    let floating = row([pic(&dragged_icon, 24.0, 24.0)]).pad(122.0, 2.0, 0.0, 0.0);
    let bmp_drag = frame_on_bg(stack([drag_cluster, floating]), 20.0);
    assert!(bmp_drag.w > 0 && bmp_drag.h > 0);

    // 3. Menu app có hai cửa sổ trong đó một cái treo ("Không trả lời" màu WARN).
    let mut app_menu = app(&ink);
    app_menu.config.apps.pinned = Some(vec!["vscode".into()]);
    app_menu.config.apps.icons.insert("vscode".into(), "color.png".into());
    let entry = app_menu.apps.iter_mut().find(|a| a.id == "vscode").unwrap();
    entry.windows = vec![
        AppWindow {
            id: 101,
            title: "pilune, crates/app/src/view/cards.rs (Visual Studio Code)".into(),
            monitor: 0,
            minimized: false,
            active: true,
            attention: false,
            used: 2,
        },
        AppWindow {
            id: 102,
            title: "Bản dựng rất dài đang đứng hình không nhận tín hiệu từ Windows".into(),
            monitor: 0,
            minimized: false,
            active: false,
            attention: false,
            used: 1,
        },
    ];
    app_menu.menu_hung = vec![102];
    let bmp_menu = frame_on_bg(view::menu(&Cx::new(&app_menu, 0, &ink), &Menu::App("vscode".into())), 24.0);
    assert!(bmp_menu.w > 0 && bmp_menu.h > 0);

    // 4. Hàng app nhiều app có nút "…" (và app tràn có attention nên nút "…" màu hổ phách).
    let mut app_more = app(&ink);
    let sample_icons: Vec<_> = app_more.apps.iter().filter_map(|a| a.icon.clone()).collect();
    app_more.config.apps.pinned = Some(vec!["a0".into(), "a1".into(), "a2".into()]);
    app_more.apps = (0..18)
        .map(|i| AppEntry {
            id: format!("a{i}"),
            name: format!("App {i}"),
            icon: Some(sample_icons[i % sample_icons.len()].clone()),
            windows: vec![AppWindow {
                id: i as isize + 1,
                title: format!("Cửa sổ {i}"),
                monitor: 0,
                minimized: false,
                active: i == 0,
                attention: i == 17,
                used: 0,
            }],
        })
        .collect();
    let cx_more = Cx { apps_cap: Some(12), ..Cx::new(&app_more, 0, &ink) };
    let bmp_more = frame_on_bg(view::cluster(&cx_more, view::Cluster::Apps), 20.0);
    assert!(bmp_more.w > 0 && bmp_more.h > 0);

    // 5. Trang Cài đặt -> Ứng dụng có app đang ẩn và app đã đổi icon.
    let mut app_set = app(&ink);
    app_set.config.apps.hidden = vec!["vscode".into()];
    app_set.config.apps.icons.insert("t3".into(), "icon123.png".into());
    let set_node = view::settings::settings(&Cx::new(&app_set, 0, &ink), &Settings { tab: SetTab::Apps, ..Settings::default() });
    let set_laid = layout(&ink, &set_node, view::settings::SIZE.0, view::settings::SIZE.1);
    let bmp_set = paint(&ink, &set_node, &set_laid, 1.5);
    assert!(bmp_set.w > 0 && bmp_set.h > 0);

    if let Ok(dir) = std::env::var("PILUNE_OUT") {
        let dir = std::path::Path::new(&dir);
        save_png(&bmp_amber, &dir.join("app-row-amber.png")).unwrap();
        save_png(&bmp_drag, &dir.join("app-row-dragging.png")).unwrap();
        save_png(&bmp_menu, &dir.join("menu-app-treo.png")).unwrap();
        save_png(&bmp_more, &dir.join("app-row-add.png")).unwrap();
        save_png(&bmp_set, &dir.join("settings-apps.png")).unwrap();
    }
}

/// A logo must stand out both on the dark bar and in the white box of the card.
#[test]
fn single_colour_logos_are_visible_on_the_bar_and_in_the_card() {
    use pilune::view::{tool_badge, tool_logo};
    let ink = Ink::new().unwrap();
    for tool in [Tool::Cursor, Tool::CommandCode] {
        let logo = tool_logo(tool, 24.0);
        let image = paint(&ink, &logo, &layout(&ink, &logo, 100.0, 100.0), 1.0);
        let light = image.px.as_chunks::<4>().0.iter().filter(|p| p[3] > 200 && p[0] > 200).count();
        assert!(light > 40, "{tool:?} on the bar: {light} light pixels");
        let badge = tool_badge(tool, false);
        let image = paint(&ink, &badge, &layout(&ink, &badge, 100.0, 100.0), 1.0);
        let dark = image.px.as_chunks::<4>().0.iter().filter(|p| p[3] > 200 && p[0] < 60).count();
        assert!(dark > 40, "{tool:?} in the card: {dark} dark pixels");
    }
}

#[test]
#[ignore = "requires a registered local Jump List; set PILUNE_TEST_TASK only to test launching"]
fn local_jump_menu() {
    use pilune_core::msg::{Effect, Event, Msg, Place};
    use pilune_platform::apps::jump;

    let id = std::env::var("PILUNE_TEST_APPID").unwrap();
    let ink = Ink::new().unwrap();
    let mut app = app(&ink);
    let menu = Menu::App(id.clone());
    let fx = app.on(1, Msg::Do(0, Action::Open(Place::Menu(menu.clone()))));
    assert!(fx.contains(&Effect::LoadAppTasks(id.clone(), vec![])));
    let tasks = jump::titles(&id, &[]);
    assert!(!tasks.is_empty());
    app.on(2, Msg::Event(Event::AppTasks(id.clone(), tasks.clone())));
    let node = view::menu(&Cx::new(&app, 0, &ink), &menu);
    let (laid, bitmap) = draw(&ink, &node);
    let mut hits = vec![];
    targets(&node, &laid, &mut hits);
    for title in &tasks {
        let click = Action::AppTask(id.clone(), title.clone());
        assert!(has_action(&node, &|a| *a == click));
        assert!(hits.iter().any(|(w, h, label)| label == title && *w >= 28. && *h >= 28.));
    }
    eprintln!("{} registered tasks with click targets", tasks.len());
    if let Some(path) = std::env::var_os("PILUNE_TEST_MENU_PNG") {
        save_png(&bitmap, std::path::Path::new(&path)).unwrap();
    }
    if let Ok(title) = std::env::var("PILUNE_TEST_TASK") {
        assert!(tasks.contains(&title));
        let fx = app.on(3, Msg::Do(0, Action::AppTask(id.clone(), title.clone())));
        assert!(fx.contains(&Effect::RunAppTask(id.clone(), vec![], title.clone())));
        jump::run(&id, &[], &title).unwrap();
    }
}
