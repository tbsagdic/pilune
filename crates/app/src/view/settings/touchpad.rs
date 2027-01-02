use super::*;
use pilune_core::touchpad::Binding;

fn preview(cx: &Cx, key: &str, count: usize, index: usize, active: bool) -> N {
    let (dx, dy) = if active {
        [(7., 0.), (0., -5.), (0., 5.), (0., 2.)][index]
    } else {
        (0., 0.)
    };
    let dots = row((0..count)
        .map(|_| row([]).size(4., 4.).radius(2.).bg(cx.theme().accent))
        .collect::<Vec<N>>())
    .gap(3.)
    .key(Key::of(key), Motion::Slide);
    let pad = stack(vec![row([dots]).pad(
        (45. - (count * 7) as f32) / 2. + dx,
        10. + dy,
        0.,
        0.,
    )])
    .size(42., 24.)
    .bg(CHIP)
    .radius(6.);
    row([
        pad,
        text(["↔", "↑", "↓", "•"][index], 15., 600).color(MUTED),
    ])
    .gap(7.)
    .w(Len::Px(68.))
}

pub(super) fn group_view(cx: &Cx, s: &Settings, win: [bool; 4]) -> N {
    use Binding::*;
    let cfg = cx.app.config.touchpad;
    let spaces = cx.app.config.dock.workspaces;
    let mut rows = vec![toggle(
        cx,
        t!("Dùng cử chỉ trong Pilune", "Use gestures in Pilune"),
        "",
        cfg.enabled,
        "touchpad",
        "enabled",
    )];
    let choices = [
        (Nothing, "nothing", t!("Không làm gì", "Nothing")),
        (Switch, "switch", t!("Chuyển ứng dụng", "Switch apps")),
        (Start, "start", t!("Start", "Start", "menu")),
        (Search, "search", t!("Tìm kiếm", "Search")),
        (
            Control,
            "control",
            t!("Trung tâm điều khiển", "Control Center"),
        ),
        (
            Notifications,
            "notifications",
            t!("Thông báo", "Notifications"),
        ),
        (Clipboard, "clipboard", t!("Lịch sử chép", "Clipboard")),
        (Tray, "tray", t!("Khay hệ thống", "System tray")),
        (
            Workspace,
            "workspace",
            t!("Không gian trước / sau", "Previous / next workspace"),
        ),
        (Play, "play", t!("Phát / tạm dừng", "Play / pause")),
        (
            Track,
            "track",
            t!("Bài trước / sau", "Previous / next track"),
        ),
        (Volume, "volume", t!("Âm lượng", "Volume")),
        (Screenshot, "screenshot", t!("Chụp màn hình", "Screenshot")),
        (Terminal, "terminal", t!("Terminal", "Terminal")),
        (
            TaskManager,
            "task_manager",
            t!("Trình quản lý tác vụ", "Task Manager"),
        ),
    ];
    if cfg.enabled {
        for four in [false, true] {
            let fingers = if four {
                t!("Bốn ngón", "Four fingers")
            } else {
                t!("Ba ngón", "Three fingers")
            };
            rows.push(line(vec![text(fingers, 13., 650).color(MUTED)]));
            if let Some(tap) = cfg.conflict(four, win, spaces) {
                let warning = match (four, tap) {
                    (false, 0) => t!(
                        "Windows cũng dùng vuốt ba ngón. Chọn Không làm gì trong Windows.",
                        "Windows also uses three-finger swipes. Set them to Nothing there."
                    ),
                    (true, 0) => t!(
                        "Windows cũng dùng vuốt bốn ngón. Chọn Không làm gì trong Windows.",
                        "Windows also uses four-finger swipes. Set them to Nothing there."
                    ),
                    (false, _) => t!(
                        "Windows cũng dùng chạm ba ngón. Chọn Không làm gì trong Windows.",
                        "Windows also uses three-finger taps. Set them to Nothing there."
                    ),
                    (true, _) => t!(
                        "Windows cũng dùng chạm bốn ngón. Chọn Không làm gì trong Windows.",
                        "Windows also uses four-finger taps. Set them to Nothing there."
                    ),
                };
                let style = TextStyle {
                    lines: 3,
                    line: 1.35,
                    ..TextStyle::new(13., 500)
                };
                rows.push(line(vec![
                    Node::new(Kind::Text(warning.into(), style))
                        .color(MUTED)
                        .grow(),
                    button(
                        t!("Cài đặt Windows", "Windows settings"),
                        act(Do::WindowsTouchpad),
                    ),
                ]));
            }
            for (i, (key, value)) in cfg.rows(four).into_iter().enumerate() {
                let name = [
                    t!("Vuốt trái / phải", "Swipe left / right"),
                    t!("Vuốt lên", "Swipe up"),
                    t!("Vuốt xuống", "Swipe down"),
                    t!("Chạm", "Tap"),
                ][i];
                let open = s.pad_menu == Some(key);
                let current = value.available(spaces);
                let label = choices.iter().find(|a| a.0 == current).unwrap().2;
                let trigger = row([
                    text(label, 13., 600),
                    icon(
                        if open {
                            "f-chevron-up"
                        } else {
                            "f-chevron-down"
                        },
                        13.,
                    )
                    .color(MUTED),
                ])
                .gap(8.)
                .pad(12., 0., 10., 0.)
                .h(Len::Px(32.))
                .center()
                .bg(CHIP)
                .radius(10.);
                let active = s.pad_preview == Some(key) && !cx.app.reduced_motion;
                let mut item = line(vec![
                    preview(cx, key, if four { 4 } else { 3 }, i, active),
                    words(name, ""),
                    trigger,
                ])
                .h(Len::Px(46.))
                .radius(10.)
                .hover(HOVER)
                .button(
                    format!("{fingers} · {name}: {label}"),
                    act(Do::PadMenu(key)),
                );
                if !cx.app.reduced_motion {
                    item = item
                        .on(Gesture::Enter, act(Do::PadPreview(Some(key))))
                        .on(Gesture::Leave, act(Do::PadPreview(None)));
                }
                #[cfg(test)]
                if active {
                    item = item.bg(HOVER);
                }
                rows.push(item);
                if open {
                    for (binding, token, title) in choices {
                        if binding == Workspace && !spaces {
                            continue;
                        }
                        let mut kids = vec![ellipsis(title, 13.5, 600).grow()];
                        if binding == current {
                            kids.push(icon("f-checkmark", 15.).color(cx.theme().accent));
                        }
                        rows.push(
                            line(kids)
                                .h(Len::Px(36.))
                                .radius(9.)
                                .hover(HOVER)
                                .button(title, choose("touchpad", key, token)),
                        );
                    }
                }
            }
        }
    }
    group(t!("Cử chỉ bàn di chuột", "Touchpad gestures"), rows)
}

#[test]
fn touchpad_pictures() {
    use pilune_ui::{Ink, layout, paint, sample_pic, save_png};
    let Some(dir) = std::env::var_os("PILUNE_TOUCHPAD_OUT") else {
        return;
    };
    let ink = Ink::new().unwrap();
    let mut app = pilune_core::sample::app(&|name| sample_pic(&ink, name));
    app.config.touchpad.enabled = true;
    app.config.dock.workspaces = true;
    for en in [false, true] {
        pilune_core::lang::set_english(en);
        for light in [false, true] {
            for mode in 0..4 {
                if mode >= 2 && (!en || light) {
                    continue;
                }
                let conflict = mode == 1;
                let settings = Settings {
                    pad_menu: (mode == 2).then_some("three_horizontal"),
                    pad_preview: (mode == 3).then_some("three_up"),
                    ..Default::default()
                };
                let cx = Cx::new(&app, 0, &ink);
                let mut node = col([group_view(&cx, &settings, [conflict; 4])])
                    .pad(20., 16., 20., 0.)
                    .color(WHITE);
                if light {
                    crate::frames::light_content(&mut node);
                }
                let node = node.bg(if light {
                    Color::rgb(0xf1f3f7)
                } else {
                    Color::rgb(0x191c24)
                });
                let laid = layout(&ink, &node, full_w() + 40., 1500.);
                let path = std::path::Path::new(&dir).join(format!(
                    "{}-{}-{}.png",
                    if en { "en" } else { "vi" },
                    if light { "light" } else { "dark" },
                    ["clear", "conflict", "menu", "hover"][mode]
                ));
                save_png(&paint(&ink, &node, &laid, 1.), &path).unwrap();
            }
        }
    }
    pilune_core::lang::set_english(false);
}
