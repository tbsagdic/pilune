//! Kiểm thử bố cục, vùng bấm và ảnh dựng của Kho tạm (Đợt 6 việc 12).
//!
//! Đặt biến môi trường `PILUNE_OUT` là một thư mục thì các ảnh PNG được ghi vào đó để soi bằng mắt.

use std::path::Path;

use pilune::view::Cx;
use pilune::view::panel::panel;
use pilune_core::app::App;
use pilune_core::clip_fix::Fix;
use pilune_core::clip_kind::{FILTERS, Filter};
use pilune_core::coding::ClipDo;
use pilune_core::color::{Color, MUTED, WHITE};
use pilune_core::data::{Clip, ClipBody, ClipKind};
use pilune_core::msg::{Action, Event, Msg, Page, Place};
use pilune_core::sample;
use pilune_ui::node::{Fill, Kind, Node};
use pilune_ui::{Ink, Laid, layout, paint, sample_pic, save_png};

fn walk_laid<A>(n: &Node<A>, l: &Laid, f: &mut impl FnMut(&Node<A>, &Laid)) {
    f(n, l);
    if let Kind::Row(ks) | Kind::Col(ks) | Kind::Stack(ks) = &n.kind {
        for (k, kl) in ks.iter().zip(l.kids.iter()) {
            walk_laid(k, kl, f);
        }
    }
}

fn check_and_save(ink: &Ink, app: &App, name: &str) -> (Node<Action>, Laid) {
    let node = panel(&Cx::new(app, 0, ink), Page::Clips);
    let laid = layout(ink, &node, 438.0, 2000.0);
    assert!((laid.rect.w - 438.0).abs() < 0.05, "{name}: bảng phải rộng 438 px, thực tế {}", laid.rect.w);
    let mut hits = 0usize;
    walk_laid(&node, &laid, &mut |n, l| {
        assert!(
            l.rect.x >= -0.1 && l.rect.x + l.rect.w <= 438.1,
            "{name}: nút {:?} tràn ngang {:?}",
            n.label,
            l.rect
        );
        let interactive = !n.on.is_empty()
            || n.wheel.is_some()
            || n.drag.is_some()
            || matches!(n.kind, Kind::Input { .. });
        if interactive {
            hits += 1;
            assert!(
                l.rect.w >= 28.0 && l.rect.h >= 28.0,
                "{name}: vùng bấm nhỏ hơn 28 px ({:.2}x{:.2}), label={:?}",
                l.rect.w,
                l.rect.h,
                n.label
            );
        }
    });
    assert!(hits > 0, "{name}: phải có vùng bấm");
    if let Ok(dir) = std::env::var("PILUNE_OUT") {
        let bmp = paint(ink, &node, &laid, 1.0);
        save_png(&bmp, &Path::new(&dir).join(format!("{name}.png"))).unwrap();
    }
    (node, laid)
}

fn rich_clips_app(ink: &Ink) -> App {
    let mut app = sample::coding(&|name| sample_pic(ink, name));
    let clip = |id, kind, line: &str, thumb, mins: i64, pinned| Clip {
        id,
        kind,
        line: line.into(),
        thumb,
        at: sample::NOW - mins * 60,
        pinned,
    };
    let clips = vec![
        clip(10, ClipKind::Json, r#"{"ten":"Pilune","cong":[5173,8000],"bat":true}"#, None, 2, true),
        clip(9, ClipKind::Link, "github.com/tokio-rs/tokio/pull/7012", None, 4, true),
        clip(8, ClipKind::Color(Color::rgb(0xdd9f7e)), "#dd9f7e", None, 7, false),
        clip(7, ClipKind::Color(Color::rgb(0x22c55e)), "hsl(142, 71%, 45%)", None, 9, false),
        clip(6, ClipKind::Code, "fn main() { println!(\"Xin chào Pilune\"); }", None, 12, false),
        clip(5, ClipKind::Command, "cargo test -p pilune-core", None, 15, false),
        clip(4, ClipKind::Image(1920, 1080), "Ảnh 1920 × 1080", Some(sample_pic(ink, "bierstadt-small")), 18, false),
        clip(3, ClipKind::Text, "Cảm ơn bạn, mình đã nhận được bản sửa và sẽ xem trong hôm nay", None, 32, false),
        clip(2, ClipKind::Files(3), "login.tsx và 2 file khác", None, 60, false),
        clip(1, ClipKind::Image(1926, 1080), "Ảnh 1926 × 1080", Some(sample_pic(ink, "bierstadt-small")), 62, false),
        clip(11, ClipKind::Text, "Họp nhóm lúc 9 giờ sáng thứ Hai", None, 65, false),
    ];
    app.on(0, Msg::Event(Event::Clips(clips)));
    app.on(10, Msg::Do(0, Action::Open(Place::Panel(Page::Clips))));
    app
}

#[test]
fn emoji_grid_opens_from_an_empty_clipboard_and_releases_search_on_close() {
    use pilune_core::{emoji::{COLUMNS, Do}, msg::{Effect, Nav}};
    let ink = Ink::new().unwrap();
    let _ = pilune_core::emoji::DRAWS.set(pilune_ui::text::draws_emoji);
    let mut app = rich_clips_app(&ink);
    app.on(11, Msg::Event(Event::Clips(vec![])));
    let (empty, laid) = check_and_save(&ink, &app, "store-empty");
    let mut button = None;
    walk_laid(&empty, &laid, &mut |n, _| {
        for (_, action) in &n.on {
            if matches!(action, Action::Clip(ClipDo::Emoji(Do::Open(true)))) {
                button = Some(action.clone());
            }
        }
    });
    let start = std::time::Instant::now();
    app.on(12, Msg::Do(0, button.unwrap()));
    let opened = start.elapsed();
    let (grid, laid) = check_and_save(&ink, &app, "store-emoji");
    eprintln!("Emoji index {opened:?}, through layout and optional PNG {:?}", start.elapsed());
    let mut cells = vec![];
    walk_laid(&grid, &laid, &mut |n, l| {
        if n.on.iter().any(|(_, a)| matches!(a, Action::Clip(ClipDo::Emoji(Do::Pick(..))))) {
            cells.push(l.rect);
        }
    });
    assert!(cells.len() > COLUMNS);
    assert_eq!(cells[0].y, cells[COLUMNS - 1].y);
    assert!(cells[COLUMNS].y > cells[0].y);
    let clip = |action| Msg::Do(0, Action::Clip(action));
    for t in 13..23 { app.on(t, clip(ClipDo::Nav(Nav::Down))); }
    assert_eq!(app.coding.clip_ui.emoji.as_ref().unwrap().at, 10 * COLUMNS);
    let turn = app.coding.clip_ui.scroll_turn;
    app.on(23, clip(ClipDo::Emoji(Do::Group(2))));
    assert!(app.coding.clip_ui.scroll_turn > turn);
    let fx = app.on(24, clip(ClipDo::Nav(Nav::Enter { ctrl: false, shift: false })));
    assert!(fx.iter().any(|e| matches!(e, Effect::TypeText(_))));
    assert!(!fx.iter().any(|e| matches!(e, Effect::Copy(_) | Effect::ClipCopy(_) | Effect::ClipPaste { .. })));
    assert!(app.open.is_none() && app.coding.clip_ui.emoji.is_none());
    app.on(25, Msg::Do(0, Action::Open(Place::Panel(Page::Clips))));
    app.on(26, clip(ClipDo::Query(":pizza".into())));
    assert!(!app.coding.clip_ui.emoji.as_ref().unwrap().shown.is_empty());
    app.on(27, Msg::Do(0, Action::Open(Place::Start)));
    assert!(app.coding.clip_ui.emoji.is_none());
}

#[test]
fn renders_all_clip_states_and_checks_layout() {
    let ink = Ink::new().unwrap();
    let mut app = rich_clips_app(&ink);

    // 1. Danh sách đủ loại: kiểm tra đủ 7 nút lọc, tên miền đậm + phần sau nhạt.
    let (list_node, list_laid) = check_and_save(&ink, &app, "store-list");
    let mut saw_host = false;
    let mut saw_rest = false;
    let mut filters_found = 0usize;
    walk_laid(&list_node, &list_laid, &mut |n, _| {
        if let Kind::Text(s, st) = &n.kind {
            if s == "github.com" && st.weight >= 600 && n.color == Some(WHITE) {
                saw_host = true;
            }
            if s == "/tokio-rs/tokio/pull/7012" && n.color == Some(MUTED) {
                saw_rest = true;
            }
        }
        if n.on.iter().any(|(_, a)| matches!(a, Action::Clip(ClipDo::Filter(_)))) {
            filters_found += 1;
        }
    });
    assert!(saw_host && saw_rest, "liên kết phải tách tên miền đậm và phần sau nhạt");
    assert_eq!(filters_found, FILTERS.len());

    // Mục chữ không có icon file, chữ bắt đầu đúng chỗ ảnh của các hàng khác, kể cả từ mục 10 không có số.
    let left = |want: &dyn Fn(&Node<Action>) -> bool| {
        let mut x = Vec::new();
        walk_laid(&list_node, &list_laid, &mut |n, l| if want(n) { x.push(l.rect.x) });
        x
    };
    let texts = left(&|n| matches!(&n.kind, Kind::Text(s, _) if s.starts_with("Cảm ơn bạn") || s.starts_with("Họp nhóm")));
    let shots = left(&|n| n.radius == 9.0 && matches!(n.fill, Some(Fill::Pic(_))));
    assert_eq!((texts.len(), shots.len()), (2, 2));
    assert!(texts.iter().chain(&shots).all(|x| (x - texts[0]).abs() < 0.5), "{texts:?} {shots:?}");

    // 2. Trang Đã ghim: chỉ hiện 2 mục ghim.
    app.on(20, Msg::Do(0, Action::Clip(ClipDo::Filter(Filter::Pinned))));
    let (pin_node, pin_laid) = check_and_save(&ink, &app, "store-pinned");
    let mut row_count = 0usize;
    walk_laid(&pin_node, &pin_laid, &mut |n, _| {
        if n.on.iter().any(|(_, a)| matches!(a, Action::ClipCopy(_))) {
            row_count += 1;
        }
    });
    assert_eq!(row_count, 2, "lọc Đã ghim phải chỉ hiện đúng 2 mục đã ghim");

    // 3. Xem trước JSON với kết quả định dạng hiện trước rồi mới chép.
    app.on(30, Msg::Do(0, Action::Clip(ClipDo::Filter(Filter::All))));
    app.on(40, Msg::Do(0, Action::Clip(ClipDo::Preview(10))));
    app.on(
        50,
        Msg::Event(Event::ClipBody(
            10,
            Some(ClipBody::Text {
                text: r#"{"ten":"Pilune","cong":[5173,8000],"bat":true,"ghichu":"Tiếng Việt có dấu"}"#.into(),
                cut: false,
            }),
        )),
    );
    app.on(60, Msg::Do(0, Action::Clip(ClipDo::Fix(Fix::JsonPretty))));
    let (json_node, json_laid) = check_and_save(&ink, &app, "store-preview-json");
    let mut has_copy_result = false;
    let mut fix_btns = 0usize;
    walk_laid(&json_node, &json_laid, &mut |n, _| {
        for (_, a) in &n.on {
            if *a == Action::Clip(ClipDo::CopyResult) {
                has_copy_result = true;
            }
            if matches!(a, Action::Clip(ClipDo::Fix(_))) {
                fix_btns += 1;
            }
        }
    });
    assert!(has_copy_result, "xem trước kết quả biến đổi phải có nút Chép kết quả");
    assert_eq!(fix_btns, 11, "xem trước chữ phải có đủ 11 nút biến đổi");

    // 4. Xem trước ảnh phóng 150%.
    app.on(70, Msg::Do(0, Action::Clip(ClipDo::Preview(4))));
    app.on(80, Msg::Event(Event::ClipBody(4, Some(ClipBody::Image(sample_pic(&ink, "bierstadt-small"))))));
    app.on(90, Msg::Do(0, Action::Clip(ClipDo::Zoom(1))));
    check_and_save(&ink, &app, "store-preview-image");

    // 5. Thanh hoàn tác 5 giây sau khi xoá một mục.
    app.on(100, Msg::Do(0, Action::Clip(ClipDo::ClosePreview)));
    app.on(110, Msg::Do(0, Action::ClipDrop(5)));
    check_and_save(&ink, &app, "store-undo");
}

#[test]
fn image_and_file_rows_and_their_preview_can_be_dragged_out() {
    use pilune_core::msg::Effect;
    use pilune_ui::node::Gesture;
    let ink = Ink::new().unwrap();
    let mut app = rich_clips_app(&ink);
    let drags = |app: &App| {
        let (node, laid) = check_and_save(&ink, app, "drag-images");
        let mut ids = vec![];
        walk_laid(&node, &laid, &mut |n, _| {
            for (g, a) in &n.on {
                if let (Gesture::DragOut, Action::Clip(ClipDo::Drag(id))) = (g, a) {
                    assert_eq!(n.carry, Some(u64::from(*id)));
                    ids.push(*id);
                }
            }
        });
        ids
    };
    assert_eq!(drags(&app), [4, 2, 1]);
    app.on(20, Msg::Do(0, Action::Clip(ClipDo::Preview(4))));
    app.on(30, Msg::Event(Event::ClipBody(4, Some(ClipBody::Image(sample_pic(&ink, "bierstadt-small"))))));
    assert_eq!(drags(&app), [4]);
    for id in [4, 2, 5, 999] {
        let fx = app.on(40, Msg::Do(0, Action::Clip(ClipDo::Drag(id))));
        assert_eq!(fx.contains(&Effect::ClipDrag(vec![id])), id == 4 || id == 2);
    }
}

#[test]
fn external_shot_lands_on_a_draggable_pill_and_expires_with_its_clip() {
    use pilune_core::app::Pill;
    use pilune_core::snap::{CopiedShot, SnapEvent};
    use pilune_ui::node::{Gesture, Key};
    use pilune_ui::{Ui, Win};

    let ui = Ui::new().unwrap();
    let mut app = rich_clips_app(ui.ink());
    app.on(12, Msg::Do(0, Action::Dismiss));
    let shot = CopiedShot::Clip(4, sample_pic(ui.ink(), "bierstadt-small"));
    app.on(20, Msg::Event(Event::Snap(SnapEvent::Copied(shot.clone()))));
    let frames = pilune::frames::pill(&Cx::new(&app, 0, ui.ink()), 1920.);
    assert!(frames[0].content.on.contains(&(Gesture::DragOut, Action::Clip(ClipDo::Drag(4)))));
    let win = Win::new(&ui, false, |_| {}).unwrap();
    win.set(frames);
    let rect = win.rect_of(Key::of("shot-thumb")).unwrap();
    assert!(rect.w > 0. && rect.h > 0.);
    app.on(30, Msg::Event(Event::Clips(vec![])));
    assert!(!matches!(app.pill, Pill::SnapCopied(_)));
    app.on(40, Msg::Event(Event::Clips(rich_clips_app(ui.ink()).coding.clips)));
    app.on(50, Msg::Event(Event::Snap(SnapEvent::Copied(shot))));
    app.on(60, Msg::Do(0, Action::PillClick));
    assert_eq!(app.open.unwrap().place, Place::Panel(Page::Clips));
}

#[test]
fn download_rows_open_and_drag_without_changing_clipboard_shortcuts() {
    let ink = Ink::new().unwrap();
    let mut app = rich_clips_app(&ink);
    app.coding.clips.clear();
    let path = r"C:\Downloads\report.pdf";
    app.on(11, Msg::Event(Event::DownloadDone(pilune_core::data::DownloadDone {
        name: "report.pdf".into(), path: path.into(),
    })));
    for filter in [Filter::All, Filter::Files, Filter::Pinned] {
        app.on(12, Msg::Do(0, Action::Clip(ClipDo::Filter(filter))));
        let (node, laid) = check_and_save(&ink, &app, "recent-download");
        let mut found = false;
        walk_laid(&node, &laid, &mut |n, _| {
            if let Some(drag) = &n.drag_file {
                assert_eq!(drag.paths(), [path]);
                assert!(n.on.iter().any(|(_, a)| a == &Action::FileOpen(path.into())));
                found = true;
            }
        });
        assert_eq!(found, filter != Filter::Pinned);
        assert!(app.coding.shown_clips().is_empty());
    }
}
