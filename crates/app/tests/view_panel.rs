//! Kiểm thử ảnh mẫu và hành vi của bảng chính và các trang con (Việc 15).

use pilune::view::panel::panel;
use pilune::view::Cx;
use pilune_core::app::App;
use pilune_core::config::Shape;
use pilune_core::data::{
    Agent, AgentState, Bitmap, MediaKey, MonitorInfo, Notice, Rect, Timer, TimerKind, Todo, Tool,
};
use pilune_core::msg::{Action, Card, Event, Msg, Page, Place};
use pilune_core::sample;
use pilune_core::widget::ics::CalendarEvent;
use pilune_core::widget::online::{Forecast, HourWeather, WeatherReport};
use pilune_core::widget::time::{self, SavedEvent, day_number};
use pilune_core::widget::{Data as WData, Do as WDo, intern};
use pilune_ui::layer::LayerOp;
use pilune_ui::node::{Key, Kind, Motion, Node, Shape as UiShape};
use pilune_ui::{Diff, Ink, Laid, changes, compare_with, layout, paint, sample_pic, save_png};

/// Ngưỡng đạt cho ảnh bảng (có chữ ClearType trong ảnh mẫu): mép <= 1 px, TB <= 6/255.
const PANEL_TOL: Diff = Diff { mean: 6.0, edge: 1.0 };

fn sample_app(ink: &Ink) -> App {
    let mut app = sample::app(&|name| sample_pic(ink, name));
    // Mockup vẽ trước khi có ô Bố cục, ô đó chỉ hiện khi đang mở nhiều cửa sổ.
    app.apps.iter_mut().flat_map(|a| &mut a.windows).for_each(|w| w.minimized = true);
    // The mockup is older than the menu buttons, which only show when hovering opens the panel.
    app.config.pill.open_by = pilune_core::config::OpenBy::Click;
    app
}

fn render_panel(ink: &Ink, app: &App, page: Page) -> (Node<Action>, Laid, Bitmap) {
    let cx = Cx::new(app, 0, ink);
    let node = panel(&cx, page);
    let laid = layout(ink, &node, 438.0, 2000.0);
    let bmp = paint(ink, &node, &laid, 1.0);
    (node, laid, bmp)
}

fn check_panel(ink: &Ink, app: &App, page: Page, name: &str) -> Diff {
    let (_, laid, bmp) = render_panel(ink, app, page);
    assert!(
        (laid.rect.w - 438.0).abs() < 0.01,
        "{name}: bảng phải rộng 438 px, thực tế {}",
        laid.rect.w
    );
    let diff = compare_with(name, &bmp, PANEL_TOL)
        .unwrap_or_else(|e| panic!("ảnh {name} lệch mockup: {e}"));
    eprintln!("PANEL {name:14}: mean={:.2}, edge={:.2}, size={}x{}", diff.mean, diff.edge, bmp.w, bmp.h);
    diff
}

fn walk_nodes<A>(n: &Node<A>, f: &mut impl FnMut(&Node<A>)) {
    f(n);
    match &n.kind {
        Kind::Row(ks) | Kind::Col(ks) | Kind::Stack(ks) => {
            for k in ks {
                walk_nodes(k, f);
            }
        }
        _ => {}
    }
}

fn walk_laid<A>(n: &Node<A>, l: &Laid, f: &mut impl FnMut(&Node<A>, &Laid)) {
    f(n, l);
    match &n.kind {
        Kind::Row(ks) | Kind::Col(ks) | Kind::Stack(ks) => {
            for (k, kl) in ks.iter().zip(l.kids.iter()) {
                walk_laid(k, kl, f);
            }
        }
        _ => {}
    }
}

fn collect_text<A>(n: &Node<A>) -> String {
    let mut out = String::new();
    walk_nodes(n, &mut |x| match &x.kind {
        Kind::Text(s, _) => {
            out.push_str(s);
            out.push('\n');
        }
        Kind::Input { hint, .. } => {
            out.push_str(hint);
            out.push('\n');
        }
        _ => {}
    });
    out
}

fn collect_actions(n: &Node<Action>) -> Vec<Action> {
    let mut out = Vec::new();
    walk_nodes(n, &mut |x| {
        for (_, a) in &x.on {
            out.push(a.clone());
        }
    });
    out
}

fn assert_all_hit_targets_at_least_28(ink: &Ink, n: &Node<Action>, ctx: &str) {
    let laid = layout(ink, n, 438.0, 2000.0);
    let mut count = 0usize;
    walk_laid(n, &laid, &mut |node, l| {
        let interactive = !node.on.is_empty()
            || node.hold.is_some()
            || node.wheel.is_some()
            || node.drag.is_some()
            || matches!(node.kind, Kind::Input { .. });
        if interactive {
            count += 1;
            assert!(
                l.rect.w >= 28.0 && l.rect.h >= 28.0,
                "{ctx}: vùng bấm nhỏ hơn 28 px ({:.2}x{:.2}), label={:?}",
                l.rect.w,
                l.rect.h,
                node.label
            );
        }
    });
    assert!(count > 0, "{ctx}: phải có ít nhất một vùng bấm");
}

#[test]
fn mockup_home_pages_match() {
    let ink = Ink::new().unwrap();

    // Ảnh mẫu Đợt 1 chưa có thẻ Hôm nay: tắt `today` riêng khi đối chiếu ảnh mẫu cũ.
    let mut app_home = sample_app(&ink);
    // Ba ảnh mốc có đúng một trang, không có dải chấm lật trang.
    app_home.config.pill.pages.clear();
    app_home.config.pill.today = false;
    // Ảnh đối chiếu cũ dùng nền theo chủ đề.
    app_home.config.music.album_background = pilune_core::config::AlbumBackground::Off;
    check_panel(&ink, &app_home, Page::Home, "panel-home");

    // bang-nhaimlang: không có nhạc.
    let mut app_muted = sample_app(&ink);
    app_muted.config.pill.pages.clear();
    app_muted.config.pill.today = false;
    app_muted.media = None;
    check_panel(&ink, &app_muted, Page::Home, "panel-home-muted");

    // bang-nhagio: đang chạy hẹn giờ còn 0:48.
    let mut app_timer = sample_app(&ink);
    app_timer.config.pill.pages.clear();
    app_timer.config.pill.today = false;
    // Ảnh đối chiếu cũ dùng nền theo chủ đề.
    app_timer.config.music.album_background = pilune_core::config::AlbumBackground::Off;
    app_timer.saved.timer = Some(Timer {
        kind: TimerKind::Timer,
        ends_at: sample::NOW + 48,
        total: 60,
    });
    check_panel(&ink, &app_timer, Page::Home, "panel-home-timer");
}

#[test]
fn mockup_agent_page_matches() {
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    app.config.t3code.enabled = true;
    check_panel(&ink, &app, Page::Agents, "panel-agent");
}

#[test]
fn mockup_timer_and_focus_pages_match() {
    let ink = Ink::new().unwrap();

    // bang-dat: đặt hẹn giờ (5, 10, 25 phút).
    let app_timer_set = sample_app(&ink);
    check_panel(&ink, &app_timer_set, Page::Timer, "panel-timer-set");

    // bang-dem: đang đếm ngược còn 8:02, vòng 80%, xong lúc 14:13.
    let mut app_timer_running = sample_app(&ink);
    app_timer_running.saved.timer = Some(Timer {
        kind: TimerKind::Timer,
        ends_at: sample::NOW + 482,
        total: 602,
    });
    check_panel(&ink, &app_timer_running, Page::Timer, "panel-timer-running");

    // Bảng mới có biểu đồ và tuỳ chọn nghỉ nên cao hơn ảnh mẫu cũ.
    let mut app_focus = sample_app(&ink);
    let today = pilune_core::focus::day(&app_focus.clock);
    let f = app_focus.saved.focus.get_or_insert_default();
    f.breaks = true;
    for (i, m) in [50, 25, 65, 0, 30, 90, 45].into_iter().enumerate() {
        f.history.push(pilune_core::focus::Record {
            start: 0, day: today - 6 + i as i64, seconds: m * 60, task: None, completed: true,
        });
    }
    let (node, _, bitmap) = render_panel(&ink, &app_focus, Page::Focus);
    assert_eq!(bitmap.w, 438);
    check_panel(&ink, &app_focus, Page::Focus, "panel-focus-running");
    let actions = collect_actions(&node);
    for mins in [15, 25, 50] {
        assert!(actions.contains(&Action::StartTimer(TimerKind::Focus, mins)));
    }
    assert!(actions.contains(&Action::FocusBreaks));
    assert!(collect_text(&node).contains("7 ngày"));
    assert_all_hit_targets_at_least_28(&ink, &node, "Page::Focus");
}

#[test]
fn mockup_todos_page_matches() {
    let ink = Ink::new().unwrap();
    let app = sample_app(&ink);
    let (node, laid, bmp) = render_panel(&ink, &app, Page::Todos);
    assert_eq!((bmp.w, bmp.h), (438, 268), "panel-todos phải đúng cỡ 438x268");

    // Kiểm tra vị trí các dòng việc, nút xoá và ô nhập khớp chính xác bang-viec.json.
    let mut row_ys = Vec::new();
    let mut del_xs = Vec::new();
    let mut input_y = None;
    walk_laid(&node, &laid, &mut |n, l| {
        if n.key == Some(Key::at("todo", 1))
            || n.key == Some(Key::at("todo", 2))
            || n.key == Some(Key::at("todo", 3))
        {
            assert!((l.rect.x - 18.0).abs() < 0.05 && (l.rect.w - 402.0).abs() < 0.05);
            assert!((l.rect.h - 44.0).abs() < 0.05);
            row_ys.push(l.rect.y);
        }
        if n.on.iter().any(|(_, a)| matches!(a, Action::TodoRemove(_))) {
            assert!((l.rect.w - 28.0).abs() < 0.05 && (l.rect.h - 28.0).abs() < 0.05);
            del_xs.push(l.rect.x);
        }
        if matches!(n.kind, Kind::Input { .. }) {
            input_y = Some(l.rect.y);
        }
    });
    assert_eq!(row_ys, vec![64.0, 108.0, 152.0]);
    assert_eq!(del_xs, vec![384.0, 384.0, 384.0]);
    assert_eq!(input_y, Some(206.0));

    check_panel(&ink, &app, Page::Todos, "panel-todos-typing");
}

#[test]
fn mockup_notices_page_matches() {
    let ink = Ink::new().unwrap();
    let app = sample_app(&ink);
    check_panel(&ink, &app, Page::Notices, "panel-notices");
}

#[test]
fn empty_states_and_optional_tiles() {
    let ink = Ink::new().unwrap();

    // 1. Trạng thái trống trên từng trang con và trên trang chủ.
    let mut app = sample_app(&ink);
    app.agents = Some(vec![]);
    app.saved.todos.clear();
    app.notices.clear();

    let home_text = collect_text(&panel(&Cx::new(&app, 0, &ink), Page::Home));
    assert!(home_text.contains("Chưa có agent nào"), "ô Agent trống phải ghi 'Chưa có agent nào'");
    assert!(home_text.contains("Chưa có việc nào"), "ô Việc cần làm trống phải ghi 'Chưa có việc nào'");
    assert!(home_text.contains("Không có thông báo"), "ô Thông báo trống phải ghi 'Không có thông báo'");

    let agents_text = collect_text(&panel(&Cx::new(&app, 0, &ink), Page::Agents));
    assert!(agents_text.contains("Chưa có agent nào"), "trang Agent trống phải ghi 'Chưa có agent nào'");

    let todos_text = collect_text(&panel(&Cx::new(&app, 0, &ink), Page::Todos));
    assert!(todos_text.contains("Chưa có việc nào"), "trang Việc cần làm trống phải ghi 'Chưa có việc nào'");

    let notices_text = collect_text(&panel(&Cx::new(&app, 0, &ink), Page::Notices));
    assert!(notices_text.contains("Không có thông báo"), "trang Thông báo trống phải ghi 'Không có thông báo'");

    // 2. agents = None -> không có ô Agent trên trang chủ.
    let mut app_no_agent = sample_app(&ink);
    app_no_agent.agents = None;
    let node_no_agent = panel(&Cx::new(&app_no_agent, 0, &ink), Page::Home);
    assert!(
        !collect_actions(&node_no_agent).contains(&Action::Open(Place::Panel(Page::Agents))),
        "agents = None thì không được hiện ô Agent"
    );

    // 3. quotas rỗng -> không có ô Hạn mức AI trên trang chủ.
    let mut app_no_quota = sample_app(&ink);
    app_no_quota.quotas.clear();
    let node_no_quota = panel(&Cx::new(&app_no_quota, 0, &ink), Page::Home);
    assert!(
        !collect_actions(&node_no_quota).contains(&Action::Open(Place::Panel(Page::Quota))),
        "chưa có công cụ AI nào thì không được hiện ô Hạn mức AI"
    );

    // 4. App::name rỗng -> chỉ ghi lời chào, không có dấu phẩy thừa.
    let mut app_no_name = sample_app(&ink);
    app_no_name.name.clear();
    let text_no_name = collect_text(&panel(&Cx::new(&app_no_name, 0, &ink), Page::Home));
    assert!(text_no_name.contains("Chào buổi chiều\n"), "tên rỗng phải chỉ ghi 'Chào buổi chiều'");
    assert!(!text_no_name.contains("Chào buổi chiều,"), "tên rỗng không được có dấu phẩy sau lời chào");

    // 5. Lời chào đổi theo giờ (sáng / trưa / chiều / tối).
    for (hour, want) in [(8, "Chào buổi sáng"), (11, "Chào buổi trưa"), (14, "Chào buổi chiều"), (20, "Chào buổi tối")] {
        let mut a = sample_app(&ink);
        a.clock.hour = hour;
        a.name.clear();
        let t = collect_text(&panel(&Cx::new(&a, 0, &ink), Page::Home));
        assert!(t.contains(want), "giờ {hour} phải chào '{want}', thực tế: {t}");
    }
}

#[test]
fn low_screen_caps_height_at_650_and_scrolls_body() {
    let ink = Ink::new().unwrap();

    // Kiểm tra cả tỉ lệ 100% (706 px) lẫn 150% (1059 / 1.5 = 706 px logic).
    for (phys_h, scale) in [(706, 1.0_f32), (1059, 1.5_f32)] {
        let mut app = sample_app(&ink);
        app.monitors = vec![MonitorInfo {
            rect: Rect { x: 0, y: 0, w: 1920, h: phys_h },
            scale,
            hz: 60,
        }];
        app.saved.todos = (1..=25)
            .map(|i| Todo { id: i, text: format!("Công việc số {i}"), done: false })
            .collect();
        app.notices = (1..=20)
            .map(|i| Notice {
                toast: Default::default(),
                id: i,
                app_id: "discord".into(),
                app: "Discord".into(),
                icon: None,
                title: format!("Người gửi {i}"),
                body: format!("Tin nhắn thử số {i}"),
                at: sample::NOW - i64::from(i) * 60,
            })
            .collect();

        for page in [Page::Todos, Page::Notices, Page::Home] {
            let cx = Cx::new(&app, 0, &ink);
            let node = panel(&cx, page);
            let laid = layout(&ink, &node, 438.0, 2000.0);
            assert!(
                laid.rect.h <= 650.0 + 0.01,
                "{page:?} (phys_h={phys_h}, scale={scale}): bảng cao {:.2} vượt 650 px",
                laid.rect.h
            );

            if matches!(page, Page::Todos | Page::Notices) {
                let mut scrollable_overflows = false;
                walk_laid(&node, &laid, &mut |n, l| {
                    if n.scroll {
                        assert!(n.key.is_some(), "{page:?}: nút cuộn phải có key");
                        let content_bottom = l
                            .kids
                            .iter()
                            .map(|k| k.rect.y + k.rect.h)
                            .fold(l.rect.y, f32::max);
                        if content_bottom > l.rect.y + l.rect.h + 1.0 {
                            scrollable_overflows = true;
                        }
                    }
                });
                assert!(
                    scrollable_overflows,
                    "{page:?} (phys_h={phys_h}, scale={scale}): phần dưới phải cuộn được khi vượt 650 px"
                );
            }
        }
    }
}

#[test]
fn custom_minutes_input_accepts_1_to_600_only() {
    let ink = Ink::new().unwrap();

    for (page, expected_kind) in [(Page::Timer, TimerKind::Timer), (Page::Focus, TimerKind::Focus)] {
        let base = sample_app(&ink);
        let node = panel(&Cx::new(&base, 0, &ink), page);

        let mut make_fn: Option<fn(String) -> Action> = None;
        walk_nodes(&node, &mut |n| {
            if let Kind::Input { hint, make, .. } = &n.kind
                && hint == "Số phút khác"
            {
                make_fn = Some(*make);
            }
        });
        let make = make_fn.unwrap_or_else(|| panic!("{page:?} phải có ô nhập 'Số phút khác'"));

        // Các giá trị không hợp lệ: không tạo timer, không đổi trạng thái.
        for bad in ["", "   ", "0", "-5", "601", "9999", "abc", "12.5", "10 phút"] {
            let mut app = sample_app(&ink);
            let act = make(bad.into());
            let fx = app.on(100, Msg::Do(0, act));
            assert!(
                app.saved.timer.is_none(),
                "{page:?}: nhập '{bad}' không được bật hẹn giờ"
            );
            assert!(
                !fx.iter().any(|e| matches!(e, pilune_core::msg::Effect::Save(_))),
                "{page:?}: nhập '{bad}' không được lưu trạng thái"
            );
        }

        // Các giá trị hợp lệ 1..=600: bật đúng loại và đúng số phút.
        for (raw, mins) in [("1", 1u32), (" 15 ", 15), ("600", 600)] {
            let mut app = sample_app(&ink);
            let act = make(raw.into());
            app.on(100, Msg::Do(0, act));
            let t = app
                .saved
                .timer
                .as_ref()
                .unwrap_or_else(|| panic!("{page:?}: nhập '{raw}' phải bật hẹn giờ"));
            assert_eq!(t.kind, expected_kind);
            assert_eq!(t.total, mins * 60);
        }
    }
}

#[test]
fn actions_keys_motions_notch_long_text_and_hit_targets() {
    let ink = Ink::new().unwrap();
    let app = sample_app(&ink);

    // 1. Mọi trang đều rộng 438, có vùng bấm >= 28 px và khoá trang đúng chiều.
    let mut page_keys = Vec::new();
    for page in [
        Page::Home,
        Page::Agents,
        Page::Quota,
        Page::Timer,
        Page::Focus,
        Page::Todos,
        Page::Notices,
    ] {
        let node = panel(&Cx::new(&app, 0, &ink), page);
        let laid = layout(&ink, &node, 438.0, 2000.0);
        assert!((laid.rect.w - 438.0).abs() < 0.01, "{page:?} phải rộng 438 px");
        assert_all_hit_targets_at_least_28(&ink, &node, &format!("{page:?}"));

        let want_motion = if page == Page::Home {
            Motion::PageBack
        } else {
            Motion::PageForward
        };
        let mut found_page_key = None;
        walk_nodes(&node, &mut |n| {
            if n.motion == want_motion && n.key.is_some() {
                found_page_key = n.key;
            }
        });
        let pk = found_page_key.unwrap_or_else(|| panic!("{page:?} phải có khoá chuyển trang {want_motion:?}"));
        assert!(!page_keys.contains(&pk), "khoá trang {page:?} phải khác các trang khác");
        page_keys.push(pk);

        if page != Page::Home {
            assert!(
                collect_actions(&node).contains(&Action::Back),
                "{page:?} phải có nút quay lại phát Action::Back"
            );
        }
    }

    // 2. Đồng hồ trang chủ có chữ số Motion::Roll, thanh nhạc Motion::Value, nút Media đầy đủ.
    let home = panel(&Cx::new(&app, 0, &ink), Page::Home);
    let mut roll_digits = Vec::new();
    let mut seek_value_bar = false;
    walk_nodes(&home, &mut |n| {
        if n.key.is_some()
            && n.motion == Motion::Roll
            && let Kind::Text(s, _) = &n.kind
        {
            roll_digits.push(s.clone());
        }
        if n.key.is_some()
            && n.motion == Motion::Value
            && matches!(n.kind, Kind::Shape(UiShape::Bar { .. }))
        {
            seek_value_bar = true;
        }
    });
    assert_eq!(roll_digits, vec!["1", "4", "0", "5"], "đồng hồ trang chủ phải có 4 chữ số Motion::Roll");
    assert!(seek_value_bar, "thanh tiến độ nhạc phải có khoá Motion::Value");
    let home_acts = collect_actions(&home);
    assert!(home_acts.contains(&Action::Media(MediaKey::Prev)));
    assert!(home_acts.contains(&Action::Media(MediaKey::Toggle)));
    assert!(home_acts.contains(&Action::Media(MediaKey::Next)));

    // 3. Trang đếm ngược: vòng Motion::Value, chữ số Motion::Roll, nút StopTimer.
    let mut app_timer_running = sample_app(&ink);
    app_timer_running.saved.timer = Some(Timer {
        kind: TimerKind::Timer,
        ends_at: sample::NOW + 482,
        total: 602,
    });
    let countdown = panel(&Cx::new(&app_timer_running, 0, &ink), Page::Timer);
    let mut ring_value = false;
    let mut countdown_digits = Vec::new();
    walk_nodes(&countdown, &mut |n| {
        if n.key.is_some()
            && n.motion == Motion::Value
            && matches!(n.kind, Kind::Shape(UiShape::Ring { .. }))
        {
            ring_value = true;
        }
        if n.key.is_some()
            && n.motion == Motion::Roll
            && let Kind::Text(s, _) = &n.kind
        {
            countdown_digits.push(s.clone());
        }
    });
    assert!(ring_value, "vòng đếm ngược phải có khoá Motion::Value");
    assert_eq!(countdown_digits, vec!["8", "0", "2"]);
    assert!(collect_actions(&countdown).contains(&Action::StopTimer));
    assert_all_hit_targets_at_least_28(&ink, &countdown, "Page::Timer running");

    // 3b. Phiên tập trung đang chạy hiện vòng đếm ngược trên Page::Focus và ô Tập trung trên Page::Home.
    let mut app_focus_run = sample_app(&ink);
    app_focus_run.saved.timer = Some(Timer {
        kind: TimerKind::Focus,
        ends_at: sample::NOW + 900,
        total: 1500,
    });
    let focus_run = panel(&Cx::new(&app_focus_run, 0, &ink), Page::Focus);
    assert!(collect_text(&focus_run).contains("Tập trung"));
    assert!(collect_actions(&focus_run).contains(&Action::StopTimer));
    assert_all_hit_targets_at_least_28(&ink, &focus_run, "Page::Focus running");
    let home_focus = panel(&Cx::new(&app_focus_run, 0, &ink), Page::Home);
    assert!(collect_actions(&home_focus).contains(&Action::StopTimer));
    assert!(collect_actions(&home_focus).contains(&Action::Open(Place::Panel(Page::Focus))));

    // 4. Dòng danh sách Agent / Todo / Notice có khoá Motion::Slide theo id và đủ Action.
    let agents_node = panel(&Cx::new(&app, 0, &ink), Page::Agents);
    assert!(collect_actions(&agents_node).contains(&Action::AgentClick("a".into())));
    assert!(collect_actions(&agents_node).contains(&Action::AgentClick("b".into())));
    assert!(collect_actions(&agents_node).contains(&Action::AgentClick("c".into())));

    let todos_node = panel(&Cx::new(&app, 0, &ink), Page::Todos);
    let todo_acts = collect_actions(&todos_node);
    assert!(todo_acts.contains(&Action::FocusTodo(1)));
    assert!(todo_acts.contains(&Action::TodoToggle(1)));
    assert!(todo_acts.contains(&Action::TodoRemove(1)));
    assert!(todo_acts.contains(&Action::TodoToggle(3)));
    assert!(todo_acts.contains(&Action::TodoRemove(3)));

    let mut todo_slide_keys = Vec::new();
    walk_nodes(&todos_node, &mut |n| {
        if n.motion == Motion::Slide
            && let Some(k) = n.key
            && (k == Key::at("todo", 1) || k == Key::at("todo", 2) || k == Key::at("todo", 3))
        {
            todo_slide_keys.push(k);
        }
    });
    assert_eq!(todo_slide_keys.len(), 3, "mỗi dòng việc phải có khoá Motion::Slide theo id");

    // 5. Notice icon = None để trống ô, không vẽ icon thay thế.
    let mut app_no_icon = sample_app(&ink);
    app_no_icon.notices[0].icon = None;
    let notices_node = panel(&Cx::new(&app_no_icon, 0, &ink), Page::Notices);
    assert!(collect_actions(&notices_node).contains(&Action::NoticeClick(1)));
    let mut first_notice_has_pic_or_icon = false;
    walk_nodes(&notices_node, &mut |n| {
        if n.key == Some(Key::at("notice", 1)) {
            walk_nodes(n, &mut |sub| {
                // Dấu nhân của nút đóng thì luôn có.
                if matches!(&sub.kind, Kind::Pic(_) | Kind::Icon(_, _)) && !matches!(&sub.kind, Kind::Icon(i, _) if i.0 == "f-dismiss") {
                    first_notice_has_pic_or_icon = true;
                }
            });
        }
    });
    assert!(
        !first_notice_has_pic_or_icon,
        "thông báo có icon None phải để trống ô, không vẽ icon thay thế"
    );

    // Mỗi tin có nút đóng riêng, đầu trang có nút đọc hết và cuối trang có nút xoá hết.
    let acts = collect_actions(&notices_node);
    assert!([Action::NoticeClose(1), Action::NoticesRead, Action::NoticesClear, Action::NoticePickStart]
        .iter()
        .all(|a| acts.contains(a)));
    let mut app_pick = sample_app(&ink);
    app_pick.notices_picked = Some([1, 2].into_iter().collect());
    let pick_node = panel(&Cx::new(&app_pick, 0, &ink), Page::Notices);
    let pick_acts = collect_actions(&pick_node);
    assert!(pick_acts.contains(&Action::NoticePick(1)));
    assert!(pick_acts.contains(&Action::NoticePickAll));
    assert!(pick_acts.contains(&Action::NoticePickEnd));
    assert!(!pick_acts.iter().any(|a| matches!(a, Action::NoticeClick(_))));
    assert!(collect_text(&pick_node).contains("Đã chọn 2"));
    let mut wiggle_rows = 0;
    walk_nodes(&pick_node, &mut |n| {
        if n.wiggle.is_some() {
            wiggle_rows += 1;
        }
    });
    assert_eq!(wiggle_rows, app_pick.notices.len(), "chế độ chọn phải lắc từng dòng");
    let mut normal_wiggles = 0;
    walk_nodes(&panel(&Cx::new(&sample_app(&ink), 0, &ink), Page::Notices), &mut |n| {
        if n.wiggle.is_some() {
            normal_wiggles += 1;
        }
    });
    assert_eq!(normal_wiggles, 0, "bình thường không được lắc");
    let mut app_still = sample_app(&ink);
    app_still.reduced_motion = true;
    app_still.notices_picked = Some([1].into_iter().collect());
    let mut still_wiggles = 0;
    walk_nodes(&panel(&Cx::new(&app_still, 0, &ink), Page::Notices), &mut |n| {
        if n.wiggle.is_some() {
            still_wiggles += 1;
        }
    });
    assert_eq!(still_wiggles, 0, "reduced motion không gắn wiggle trên cây");
    let mut app_read = sample_app(&ink);
    app_read.saved.notices_read = i64::MAX;
    let read_node = panel(&Cx::new(&app_read, 0, &ink), Page::Notices);
    assert!(!collect_actions(&read_node).contains(&Action::NoticesRead) && !collect_text(&read_node).contains("mới"));
    for (name, app) in [("new-notice", &sample_app(&ink)), ("read-notice", &app_read)] {
        if let Ok(dir) = std::env::var("PILUNE_OUT") {
            let node = panel(&Cx::new(app, 0, &ink), Page::Notices);
            let laid = layout(&ink, &node, 438.0, 700.0);
            save_png(&paint(&ink, &node, &laid, 1.5), &std::path::Path::new(&dir).join(format!("{name}.png"))).unwrap();
        }
    }

    // 6. Dáng Notch và chuỗi rất dài (300 ký tự, xuống dòng, emoji) không làm bảng vượt 438 px.
    let mut app_long = sample_app(&ink);
    app_long.config.pill.shape = Shape::Notch;
    app_long.name = "Tên người dùng rất dài ".repeat(15);
    if let Some(ref mut m) = app_long.media {
        m.title = "Bài hát siêu dài 🎵\nDòng hai ".repeat(15);
        m.artist = "Nghệ sĩ siêu dài ".repeat(15);
    }
    app_long.agents = Some(vec![Agent {
        id: "long".into(),
        title: "Tác vụ dài\r\nnhiều dòng ".repeat(15),
        project: "project-very-long-name-".repeat(10),
        tool: Tool::Codex,
        name: "Codex".into(),
        state: AgentState::WaitingInput,
        since: sample::NOW - 120,
        child: false,
    }]);
    app_long.saved.todos = vec![Todo {
        id: 9,
        text: "Việc dài 300 ký tự 🚀\n".repeat(15),
        done: false,
    }];
    app_long.notices = vec![Notice {
        toast: Default::default(),
        id: 9,
        app_id: "app".into(),
        app: "App".into(),
        icon: None,
        title: "Tiêu đề dài ".repeat(20),
        body: "Nội dung\nnhiều dòng ".repeat(20),
        at: sample::NOW - 60,
    }];

    for page in [Page::Home, Page::Agents, Page::Todos, Page::Notices] {
        let (_, laid, bmp) = render_panel(&ink, &app_long, page);
        assert!(
            (laid.rect.w - 438.0).abs() < 0.01 && bmp.w == 438,
            "Notch + chuỗi dài trên {page:?} phải giữ bề rộng 438 px, thực tế {} / {}",
            laid.rect.w,
            bmp.w
        );
    }
}

fn attach_sample_weather(app: &mut App) {
    app.config.weather.place = "Hà Nội".into();
    app.config.weather.latitude = 21.0245;
    app.config.weather.longitude = 105.8412;
    let base = 1_798_095_600; // 14:00, 24/12/2026 UTC+7
    app.widgets.online.weather = Some(WeatherReport {
        lat: 21.0245,
        lon: 105.8412,
        utc_offset: 7 * 3_600,
        read_at: sample::NOW - 120,
        stale: false,
        forecast: Some(Forecast {
            temp: 21.0,
            feels_like: 20.0,
            code: 2,
            is_day: true,
            hourly: vec![
                HourWeather { time: base, temp: 21.0, code: 2, is_day: true, rain_prob: 10 },
                HourWeather { time: base + 3_600, temp: 22.0, code: 1, is_day: true, rain_prob: 10 },
                HourWeather { time: base + 2 * 3_600, temp: 21.0, code: 2, is_day: true, rain_prob: 15 },
                HourWeather { time: base + 3 * 3_600, temp: 19.0, code: 3, is_day: false, rain_prob: 20 },
                HourWeather { time: base + 4 * 3_600, temp: 18.0, code: 61, is_day: false, rain_prob: 40 },
            ],
            ..Forecast::default()
        }),
        air: None,
    });
}

fn attach_sample_events(app: &mut App) {
    let today = day_number(2026, 12, 24);
    let off = 7 * 3_600;
    let at = |dn: i64, h: i64, m: i64| dn * 86_400 + h * 3_600 + m * 60 - off;

    // Một sự kiện từ lịch ICS + hai sự kiện của Pilune trong hôm nay, thêm vài sự kiện ở ngày khác trong tuần.
    app.on(
        10,
        Msg::Event(Event::Widget(WData::Time(time::Data::Calendar {
            events: vec![
                CalendarEvent {
                    description: Default::default(),
                    title: "Standup sáng".into(),
                    source: "Công việc".into(),
                    meeting: None,
                    location: String::new(),
                    all_day: false,
                    start_day: today,
                    end_day: today,
                    start_unix: at(today, 9, 30),
                    end_unix: at(today, 10, 0),
                    start_hm: (9, 30),
                    end_hm: (10, 0),
                },
                CalendarEvent {
                    description: Default::default(),
                    title: "Review cuối tuần".into(),
                    source: "Công việc".into(),
                    meeting: None,
                    location: String::new(),
                    all_day: false,
                    start_day: today + 1,
                    end_day: today + 1,
                    start_unix: at(today + 1, 10, 0),
                    end_unix: at(today + 1, 11, 0),
                    start_hm: (10, 0),
                    end_hm: (11, 0),
                },
            ],
            failed: false,
        }))),
    );
    app.saved.widgets.time.events = vec![
        SavedEvent { id: 1, title: "Khám răng".into(), day: today as i32, minute: 900, minutes: 60, all_day: false },
        SavedEvent { id: 2, title: "Ăn tối với Minh".into(), day: today as i32, minute: 1170, minutes: 90, all_day: false },
        SavedEvent { id: 3, title: "Chạy bộ Hồ Tây".into(), day: (today + 2) as i32, minute: 420, minutes: 60, all_day: false },
    ];
}

#[test]
fn home_weather_and_today_cards_render_three_scenes_and_interactions() {
    let ink = Ink::new().unwrap();
    let save_scene = |name: &str, bmp: &Bitmap| {
        if let Ok(dir) = std::env::var("PILUNE_OUT") {
            let dir = std::path::Path::new(&dir);
            let _ = std::fs::create_dir_all(dir);
            save_png(bmp, &dir.join(format!("{name}.png"))).unwrap();
        }
    };

    // Cảnh 1: chưa có gì (không nhạc, không thời tiết, không agent, không hạn mức, không sự kiện).
    let mut empty = sample_app(&ink);
    empty.media = None;
    empty.agents = None;
    empty.quotas.clear();
    empty.saved.todos.clear();
    empty.notices.clear();
    let (n1, l1, b1) = render_panel(&ink, &empty, Page::Home);
    assert!((l1.rect.w - 438.0).abs() < 0.01);
    assert_all_hit_targets_at_least_28(&ink, &n1, "cảnh 1 chưa có gì");
    let t1 = collect_text(&n1);
    assert!(t1.contains("Hôm nay") && t1.contains("Không có sự kiện"));
    assert!(t1.contains("Thêm: khám răng 15h, hoặc một việc"));
    assert!(!collect_actions(&n1).contains(&Action::Open(Place::Card(Card::Widget(intern("weather"))))));
    save_scene("panel5-empty", &b1);

    // Cảnh 2: có thời tiết và ba sự kiện hôm nay (gộp ICS + Pilune).
    let mut weather_events = sample_app(&ink);
    weather_events.media = None;
    attach_sample_weather(&mut weather_events);
    attach_sample_events(&mut weather_events);
    let (n2, l2, b2) = render_panel(&ink, &weather_events, Page::Home);
    assert!((l2.rect.w - 438.0).abs() < 0.01);
    assert_all_hit_targets_at_least_28(&ink, &n2, "cảnh 2 thời tiết và ba sự kiện");
    let t2 = collect_text(&n2);
    assert!(t2.contains("Hà Nội") && t2.contains("21°") && t2.contains("15h") && t2.contains("18h"));
    assert!(t2.contains("Standup sáng") && t2.contains("Khám răng") && t2.contains("Ăn tối với Minh"));
    let a2 = collect_actions(&n2);
    assert!(a2.contains(&Action::Open(Place::Card(Card::Widget(intern("weather"))))));
    assert!(a2.contains(&Action::Open(Place::Card(Card::Widget(intern("calendar"))))));
    assert!(a2.contains(&Action::Widget(WDo::Time(time::Do::EventRemove(1)))));
    assert!(a2.contains(&Action::Widget(WDo::Time(time::Do::EventRemove(2)))));
    save_scene("panel5-day", &b2);

    // Dư hơn 3 sự kiện trong ngày -> chỉ hiện 3 và ghi "còn 2 nữa".
    let today = day_number(2026, 12, 24);
    weather_events.saved.widgets.time.events.push(SavedEvent { id: 4, title: "Gọi điện".into(), day: today as i32, minute: 21 * 60, minutes: 30, all_day: false });
    weather_events.saved.widgets.time.events.push(SavedEvent { id: 5, title: "Đọc sách".into(), day: today as i32, minute: 22 * 60, minutes: 30, all_day: false });
    let t_extra = collect_text(&panel(&Cx::new(&weather_events, 0, &ink), Page::Home));
    assert!(t_extra.contains("còn 2 nữa"), "phải hiện 'còn 2 nữa', thực tế:\n{t_extra}");
    assert!(!t_extra.contains("Đọc sách"), "chỉ hiện tối đa 3 sự kiện");

    // Cảnh 3: có đủ phần coding + thời tiết + Hôm nay.
    let mut full = sample::coding(&|name| sample_pic(&ink, name));
    attach_sample_weather(&mut full);
    attach_sample_events(&mut full);
    let (n3, l3, b3) = render_panel(&ink, &full, Page::Home);
    assert!((l3.rect.w - 438.0).abs() < 0.01);
    assert_all_hit_targets_at_least_28(&ink, &n3, "cảnh 3 đủ phần coding");
    save_scene("panel5-coding", &b3);

    // Làm mới đồng hồ, thời tiết và số liệu dự án không được làm giật hay trượt lại khoá nào trên bảng chính.
    let mut updated = sample::coding(&|name| sample_pic(&ink, name));
    attach_sample_weather(&mut updated);
    attach_sample_events(&mut updated);
    updated.clock.minute += 1;
    updated.coding.project.as_mut().unwrap().repo.dirty += 1;
    updated.widgets.online.weather.as_mut().unwrap().forecast.as_mut().unwrap().temp = 23.0;
    let (n3_after, l3_after, _) = render_panel(&ink, &updated, Page::Home);
    assert_eq!((l3.rect.w, l3.rect.h), (l3_after.rect.w, l3_after.rect.h));
    let ops = changes(&ink, &n3, &n3_after, l3_after.rect.w, l3_after.rect.h);
    assert!(!ops.is_empty(), "số liệu mới phải làm vẽ lại bảng chính");
    for op in ops {
        let still = match &op {
            LayerOp::Repaint { .. } => true,
            LayerOp::Move { motion, .. } => matches!(motion, Motion::Jump | Motion::Stretch | Motion::Value | Motion::Roll),
            LayerOp::FadeIn { motion, .. } => *motion == Motion::Roll,
            _ => false,
        };
        assert!(still, "bảng chính bị giật khi làm mới: {op:?}");
    }

    // Tắt `[pill] today = false` -> không còn thẻ Hôm nay.
    full.config.pill.today = false;
    let t_off = collect_text(&panel(&Cx::new(&full, 0, &ink), Page::Home));
    assert!(!t_off.contains("Thêm: khám răng 15h, hoặc một việc"));
}

/// Danh sách dài tới đâu thì ô nhập cũng đứng yên dưới đáy bảng, và việc vừa thêm luôn hiện ra.
#[test]
fn the_todo_field_stays_put_however_long_the_list_is() {
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    app.on(0, Msg::Do(0, Action::Open(Place::Panel(Page::Todos))));
    let field = |app: &App| {
        let (node, laid, bmp) = render_panel(&ink, app, Page::Todos);
        let mut out = (f32::NAN, None);
        walk_laid(&node, &laid, &mut |n, l| {
            if matches!(n.kind, Kind::Input { .. }) {
                out.0 = laid.rect.h - (l.rect.y + l.rect.h);
            }
            if n.scroll {
                assert!(l.rect.y + l.rect.h <= laid.rect.h - 72.0 + 0.5, "danh sách không được tràn xuống ô nhập");
                out.1 = n.reveal.map(|r| r.key);
            }
        });
        assert!(laid.rect.h <= 1080.0);
        (out.0, out.1, bmp)
    };
    let (short, reveal, _) = field(&app);
    assert_eq!(reveal, None, "mới mở thì đứng ở đầu danh sách");
    for i in 0..69 {
        app.on(10 + i, Msg::Do(0, Action::TodoAdd(format!("việc {i}"))));
    }
    let (long, reveal, bmp) = field(&app);
    assert_eq!(short, long, "ô nhập phải cách đáy bảng như cũ");
    assert_eq!(reveal, Some(Key::at("todo", app.saved.todos.last().unwrap().id)));
    if let Ok(dir) = std::env::var("PILUNE_OUT") {
        save_png(&bmp, &std::path::Path::new(&dir).join("tasks-long.png")).unwrap();
    }
    app.on(100, Msg::Do(0, Action::Open(Place::Panel(Page::Todos))));
    assert_eq!(field(&app).1, None);
}

#[test]
fn long_todos_wrap_while_open_and_completed() {
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    app.saved.todos.clear();
    let title = format!("Follow up with the group about {}", "internationalization".repeat(12));
    app.on(0, Msg::Do(0, Action::TodoAdd(title.clone())));
    let id = app.saved.todos[0].id;

    for done in [false, true] {
        let node = panel(&Cx::new(&app, 0, &ink), Page::Todos);
        let laid = layout(&ink, &node, 438.0, 800.0);
        let mut label = None;
        walk_laid(&node, &laid, &mut |n, l| {
            if let Kind::Text(text, style) = &n.kind
                && text == &title
            {
                label = Some((l.rect.h, style.strikethrough));
            }
        });
        let (height, strikethrough) = label.expect("the full task must be laid out");
        assert!(height > 44.0, "long tasks must occupy more than one line");
        assert_eq!(strikethrough, done);
        assert!(collect_actions(&node).contains(&Action::TodoRemove(id)));
        if !done {
            app.on(1, Msg::Do(0, Action::TodoToggle(id)));
        }
    }
}


/// Dựng ảnh trong bộ nhớ. Không khởi động Shell hay gọi ứng dụng.
#[test]
#[ignore]
fn toast_gallery() {
    use pilune_core::data::{Activation, Toast, ToastButton, ToastInput};
    let dir = std::path::PathBuf::from(std::env::var_os("PILUNE_TOAST_SHOTS").unwrap());
    let ink = Ink::new().unwrap();
    let mut app = sample_app(&ink);
    let mut n = app.notices[0].clone();
    n.id = 900;
    n.title = "Minh Anh".into();
    n.body = "Hẹn cả nhóm lúc 3 giờ nhé?".into();
    n.at = app.unix();
    app.notices.clear();
    app.waiting = false;
    app.pill = pilune_core::app::Pill::Notice(n.clone());
    let node = pilune::view::pill(&Cx::new(&app,0,&ink));
    let laid = layout(&ink,&node,440.,100.);
    save_png(&paint(&ink,&node,&laid,1.),&dir.join("01-normal.png")).unwrap();
    let button = |label: &str,style: &str,input: Option<String>| ToastButton {
        label: label.into(),style:style.into(),input,
        target:Activation::Callback { clsid:0,args:String::new(),background:false },
    };
    n.toast = Toast {
        inputs:vec![ToastInput {id:"msg".into(),hint:"Nhập câu trả lời…".into(),..Default::default()}],
        buttons:vec![button("Gửi","Success",Some("msg".into())),button("Đã đọc","",None)],
        ..Default::default()
    }.into();
    let shot = |app: &App,page,name| {
        let node = panel(&Cx::new(app,0,&ink),page).bg(pilune_core::color::Color::rgb(0x17181d)).radius(24.);
        let laid = layout(&ink,&node,438.,800.);
        save_png(&paint(&ink,&node,&laid,1.),&dir.join(name)).unwrap();
    };
    app.notices.push(n.clone());
    app.on(0,Msg::Do(0,Action::Open(Place::Panel(Page::Reply(n.id)))));
    shot(&app,Page::Reply(n.id),"02-reply.png");
    app.on(1,Msg::Do(0,Action::NoticeEdit(0,"Ừ, mình sẽ đến sớm một chút.".into(),false)));
    shot(&app,Page::Reply(n.id),"03-typing.png");
    n.id+=1;
    n.title="Nhóm thiết kế".into();
    n.body="Cuộc gọi đến".into();
    n.toast = Toast {scenario:"incomingCall".into(),
        buttons:vec![button("Nghe máy","Success",None),button("Từ chối","Critical",None)],..Default::default()}.into();
    app.notices.insert(0,n.clone());
    app.on(2,Msg::Do(0,Action::Open(Place::Panel(Page::Reply(n.id)))));
    shot(&app,Page::Reply(n.id),"04-call.png");
    app.on(3,Msg::Do(0,Action::Open(Place::Panel(Page::Notices))));
    shot(&app,Page::Notices,"05-list.png");
}
